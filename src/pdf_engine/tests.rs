//! The engine's side in EyeCanSee, with pretend engines (shell scripts) that answer, fail, hang
//! or end; and, `#[ignore]`, with the real engine built from `pdf-engine/`.

use super::*;

/// A folder of the test's own, in the temporary folder.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("eyecansee-pdf-engine-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A pretend engine: says hello, reads each request (its path in `$path`) and runs `body`.
#[cfg(unix)]
fn fake(name: &str, hello: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = scratch(name).join("engine");
    let text = format!(
        "#!/bin/sh\n[ -n \"$1\" ] && exit 0\necho '{hello}'\nwhile read -r cmd a b c; do\n  case $cmd in pages|sizes) len=$a;; *) len=$c;; esac\n  path=$(head -c \"$len\")\n  {body}\ndone\n"
    );
    std::fs::write(&script, text).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A script just written can be "busy" for a moment while another test's thread starts a
    // program: wait until it runs.
    for _ in 0..100 {
        match Command::new(&script).arg("probe").status() {
            Ok(_) => break,
            Err(e) if e.raw_os_error() == Some(26) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => panic!("{e}"),
        }
    }
    script
}

/// Answers a count of 3, a picture of two pixels (red, blue) and the sizes of three pages.
#[cfg(unix)]
const GOOD: &str = r#"case $cmd in pages) echo "pages 3";; render) echo "image 2 1 fake"; printf '\377\000\000\377\000\000\377\377';; sizes) printf 'sizes 3\n595 842\n842 595\n0.5 0\n';; esac"#;

/// As engine 1.0 (add-on 8193-1), which does not know `sizes`: it answers what it does not know
/// with an error and goes on.
#[cfg(unix)]
const OLD: &str = r#"case $cmd in pages) echo "pages 3";; render) echo "image 2 1 fake"; printf '\377\000\000\377\000\000\377\377';; *) echo "error request unknown request \"$cmd $a\\n\"";; esac"#;

fn engine(wait: Duration, idle: Duration) -> &'static Engine {
    Box::leak(Box::new(Engine::new(wait, idle)))
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// Waits up to five seconds for `f`.
#[cfg(unix)]
fn soon(f: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f()
}

#[cfg(unix)]
#[test]
fn answers_come_back() {
    let program = fake("good", HELLO, GOOD);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/some folder/a file.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let image = e.draw(&program, file, 0, 100).unwrap();
    assert_eq!(image.dimensions(), (2, 1));
    assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(image.get_pixel(1, 0).0, [0, 0, 255, 255]);
    // Started once for both.
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[cfg(unix)]
#[test]
fn sizes_come_back() {
    let program = fake("sizes", HELLO, GOOD);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    let size = |width, height| PageSize { width, height };
    assert_eq!(e.sizes(&program, file).unwrap(), Some(vec![size(595.0, 842.0), size(842.0, 595.0), size(0.5, 0.0)]));
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[cfg(unix)]
#[test]
fn an_older_engine_does_not_know_sizes() {
    let program = fake("old", HELLO, OLD);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let pid = e.pid().unwrap();
    assert_eq!(e.sizes(&program, file), Ok(None));
    // Still open, and it still answers: not started again.
    assert_eq!(e.pid(), Some(pid));
    assert_eq!(e.draw(&program, file, 0, 100).unwrap().dimensions(), (2, 1));
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[cfg(unix)]
#[test]
fn wrong_sizes_end_the_engine() {
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    for (name, said) in [("sizes-word", "sizes 2\\n1 2\\nx y\\n"), ("sizes-minus", "sizes 1\\n-1 2\\n"), ("sizes-three", "sizes 1\\n1 2 3\\n"), ("sizes-n", "sizes many\\n")] {
        let program = fake(name, HELLO, &format!("printf '{said}'"));
        assert_eq!(e.sizes(&program, file).unwrap_err().0, FAILED, "{name}");
        assert_eq!(e.pid(), None, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn the_path_arrives_whole() {
    let program = fake("path", HELLO, r#"echo "error read [$path]""#);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let odd = Path::new("/a b/c\td/è ü.pdf");
    assert_eq!(e.count(&program, odd), Err(("pdf-error-read".to_string(), "[/a b/c\td/è ü.pdf]".to_string())));
    // An error about the file leaves the engine open.
    let pid = e.pid().unwrap();
    assert!(e.count(&program, odd).is_err());
    assert_eq!(e.pid(), Some(pid));
}

#[cfg(unix)]
#[test]
fn errors_have_their_ids() {
    let program = fake("errors", HELLO, r#"echo "error $(basename "$path" .pdf) why""#);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let ask = |name: &str| e.count(&program, Path::new(&format!("/x/{name}.pdf"))).unwrap_err();
    assert_eq!(ask("password"), ("pdf-error-password".to_string(), "why".to_string()));
    assert_eq!(ask("page"), ("pdf-error-page".to_string(), "why".to_string()));
    assert_eq!(ask("open"), ("pdf-error-open".to_string(), "open: why".to_string()));
    // Something a newer engine says: still an error about the file.
    assert_eq!(ask("panic").0, "pdf-error-open");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    // A request it did not understand: the engine is started again.
    assert_eq!(ask("request").0, FAILED);
    assert_eq!(e.pid(), None);
}

#[cfg(unix)]
#[test]
fn a_crash_is_an_error_and_the_engine_comes_back() {
    // Ends on drawing, answers counts.
    let program = fake("crash", HELLO, r#"case $cmd in pages) echo "pages 3";; render) exit 1;; esac"#);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, FAILED);
    // Not asked again on its own: the same file would end it again.
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[cfg(unix)]
#[test]
fn an_engine_ended_while_idle_is_started_again() {
    let program = fake("once", HELLO, &format!("{GOOD}; exit 0"));
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let pid = e.pid().unwrap();
    // The script ends after its answer; the handle keeps it as a zombie until waited for.
    assert!(soon(|| std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.contains(") Z"))));
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[cfg(unix)]
#[test]
fn a_hang_is_a_timeout_and_the_engine_is_ended() {
    let program = fake("hang", HELLO, r#"case $cmd in pages) echo "pages 3";; render) exec sleep 60;; esac"#);
    let e = engine(Duration::from_secs(3), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let pid = e.pid().unwrap();
    let t = Instant::now();
    assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, "pdf-error-timeout");
    assert!(t.elapsed() < Duration::from_secs(10));
    assert_eq!(e.pid(), None);
    assert!(!alive(pid), "the hung engine is ended");
    assert_eq!(e.count(&program, file).unwrap(), 3);
}

#[cfg(unix)]
#[test]
fn a_wrong_program_is_refused() {
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    let other = fake("other", "eyecansee-pdf-engine 2", GOOD);
    let (id, detail) = e.count(&other, file).unwrap_err();
    assert_eq!(id, FAILED);
    assert!(detail.contains("eyecansee-pdf-engine 2"), "{detail}");
    assert_eq!(e.pid(), None);
    let missing = scratch("missing").join("engine");
    assert_eq!(e.count(&missing, file).unwrap_err().0, FAILED);
}

#[cfg(unix)]
#[test]
fn a_wrong_answer_ends_the_engine() {
    let program = fake("nonsense", HELLO, r#"case $cmd in pages) echo "pages 3";; render) echo "image 99999 1 fake";; esac"#);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, FAILED);
    assert_eq!(e.pid(), None);
    assert_eq!(e.count(&program, file).unwrap(), 3);
}

#[cfg(unix)]
#[test]
fn an_idle_engine_is_closed() {
    let program = fake("idle", HELLO, GOOD);
    let e = engine(Duration::from_secs(5), Duration::from_millis(400));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert!(soon(|| e.pid().is_none()), "closed after the idle time");
    // And opened again when asked.
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[cfg(unix)]
#[test]
fn requests_from_many_threads_take_turns() {
    let program = fake("turns", HELLO, &format!("sleep 0.02; {GOOD}"));
    let e = engine(Duration::from_secs(10), Duration::from_secs(60));
    let threads: Vec<_> = (0..6)
        .map(|i| {
            let program = program.clone();
            std::thread::spawn(move || if i % 2 == 0 { e.count(&program, Path::new("/x/a.pdf")).map(|_| ()) } else { e.draw(&program, Path::new("/x/a.pdf"), 0, 10).map(|_| ()) })
        })
        .collect();
    for t in threads {
        t.join().unwrap().unwrap();
    }
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn engine_errors_become_ids() {
    assert_eq!(error_id("read", "gone".into()), ("pdf-error-read".to_string(), "gone".to_string()));
    assert_eq!(error_id("timeout", "20 s".into()).0, "pdf-error-timeout");
    assert_eq!(error_id("size", String::new()), ("pdf-error-open".to_string(), "size".to_string()));
}

/// PDFE (Piero 7/12): a PDF that does not open is said without the engine's words, which go to
/// the log; the engine stopped and a PDF not read keep theirs in brackets (blocco 4, voce 9).
#[test]
fn pdfe_damaged_pdf_said_without_the_engine_words() {
    let raw = "PDFium: PdfiumLibraryInternalError(FormatError)";
    let (id, detail) = error_id("open", raw.into());
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        let shown = i18n.cannot_load("broken-truncated.pdf", &format!("{id}\u{1}{detail}"));
        assert!(shown.contains("broken-truncated.pdf") && shown.contains(&i18n.t("pdf-error-open")), "{lang}: {shown}");
        assert!(!shown.contains("Pdfium") && !shown.contains("open:"), "{lang}: {shown}");
    }
    let it = crate::i18n::I18n::new("it");
    assert_eq!(it.error("pdf-error-open", &detail), "Il PDF non si apre: forse è rovinato, o non è un PDF.");
    assert_eq!(it.error("pdf-engine-failed", "the engine ended"), "Il motore PDF ha smesso di funzionare (the engine ended).");
    assert_eq!(it.error("pdf-error-read", "gone"), "Non si riesce a leggere il PDF (gone).");
}

#[test]
fn what_the_engine_says_is_read() {
    let (tx, rx) = std::sync::mpsc::channel();
    let talk: &[u8] = b"eyecansee-pdf-engine 1\npages 4\nimage 1 1 hayro\n\x01\x02\x03\x04error page 9\nsizes 2\n595 841.89\n0 0\nsizes 0\nsizes 3\n1 1\n";
    listen(talk, &tx);
    let said: Vec<Said> = rx.try_iter().collect();
    assert!(matches!(said[0], Said::Ready));
    assert!(matches!(said[1], Said::Answer(Answer::Pages(4))));
    assert!(matches!(&said[2], Said::Answer(Answer::Image(i)) if i.as_raw() == &[1, 2, 3, 4]));
    assert!(matches!(&said[3], Said::Error(c, d) if c == "page" && d == "9"));
    let a4 = [PageSize { width: 595.0, height: 841.89 }, PageSize { width: 0.0, height: 0.0 }];
    assert!(matches!(&said[4], Said::Answer(Answer::Sizes(s)) if s == &a4));
    assert!(matches!(&said[5], Said::Answer(Answer::Sizes(s)) if s.is_empty()));
    assert!(matches!(&said[6], Said::Gone(why) if why.contains("cut short")));
    assert_eq!(said.len(), 7);
    let (tx, rx) = std::sync::mpsc::channel();
    listen(&b"eyecansee-pdf-engine 1\nimage 2 2 x\n\x00"[..], &tx);
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Gone(why)) if why.contains("cut short")));
}

/// A PDF of `n` A4 pages, blank.
fn blank_pdf(n: usize) -> Vec<u8> {
    pdf_of(&vec![(595.0, 842.0, 0); n])
}

/// A PDF of blank pages of these widths and heights in points, and /Rotate.
fn pdf_of(pages: &[(f32, f32, u32)]) -> Vec<u8> {
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i)).collect();
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(), format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" "))];
    objects.extend(pages.iter().map(|(w, h, r)| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Rotate {r} >>")));
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    pdf
}

#[test]
#[ignore = "needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    let dir = scratch("live");
    let pdf = dir.join("two pages.pdf");
    std::fs::write(&pdf, blank_pdf(2)).unwrap();
    let e = engine(WAIT, IDLE);
    assert_eq!(e.count(&program, &pdf).unwrap(), 2);
    let page = e.draw(&program, &pdf, 1, 300).unwrap();
    assert_eq!(page.dimensions(), (212, 300));
    assert!(page.pixels().all(|p| p.0 == [255, 255, 255, 255]), "a blank page is white");
    assert_eq!(e.draw(&program, &pdf, 2, 300).unwrap_err().0, "pdf-error-page");
    std::fs::write(dir.join("junk.pdf"), b"not a PDF").unwrap();
    assert_eq!(e.count(&program, &dir.join("junk.pdf")).unwrap_err().0, "pdf-error-open");
    assert_eq!(e.count(&program, &dir.join("none.pdf")).unwrap_err().0, "pdf-error-read");
    // The sizes, without drawing: pages of three sizes, two turned.
    let mixed = dir.join("mixed.pdf");
    std::fs::write(&mixed, pdf_of(&[(595.0, 842.0, 0), (842.0, 595.0, 0), (595.0, 842.0, 90), (612.5, 1008.25, 270)])).unwrap();
    let size = |width, height| PageSize { width, height };
    let want = vec![size(595.0, 842.0), size(842.0, 595.0), size(842.0, 595.0), size(1008.25, 612.5)];
    assert_eq!(e.sizes(&program, &mixed).unwrap(), Some(want));
    assert_eq!(e.sizes(&program, &dir.join("none.pdf")).unwrap_err().0, "pdf-error-read");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Many pages, through the engine, with the time: the first request opens the file.
    let many = dir.join("many.pdf");
    let list: Vec<(f32, f32, u32)> = (0..500).map(|i| (400.0 + (i % 4) as f32 * 100.0, 800.0, if i % 3 == 0 { 90 } else { 0 })).collect();
    std::fs::write(&many, pdf_of(&list)).unwrap();
    let t = Instant::now();
    let sizes = e.sizes(&program, &many).unwrap().unwrap();
    let first = t.elapsed();
    let t = Instant::now();
    assert_eq!(e.sizes(&program, &many).unwrap().unwrap(), sizes);
    eprintln!("500 pages: sizes in {first:?} (file opened), {:?} again", t.elapsed());
    let turned = |(i, &(w, h, r)): (usize, &(f32, f32, u32))| if r == 90 { (i, size(h, w)) } else { (i, size(w, h)) };
    assert!(sizes.iter().copied().enumerate().eq(list.iter().enumerate().map(turned)));
}

#[test]
#[ignore = "needs the PDF engine 1.0 (add-on 8193-1): EYECANSEE_PDF_ENGINE_OLD=<its program>"]
fn pdf_engine_old_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE_OLD").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE_OLD");
        return;
    };
    let dir = scratch("old-live");
    let pdf = dir.join("two pages.pdf");
    std::fs::write(&pdf, blank_pdf(2)).unwrap();
    let e = engine(WAIT, IDLE);
    assert_eq!(e.sizes(&program, &pdf), Ok(None));
    assert_eq!(e.count(&program, &pdf).unwrap(), 2);
    assert_eq!(e.draw(&program, &pdf, 1, 300).unwrap().dimensions(), (212, 300));
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// PDF35: a thumbnail waits while a page of the viewer is asked for, and goes once it is answered;
/// a request of the viewer that panics does not leave the thumbnails waiting.
#[test]
fn the_viewer_s_pages_before_the_thumbnails() {
    let ahead: &'static Ahead = Box::leak(Box::new(Ahead::new()));
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let (asking, asked) = std::sync::mpsc::channel::<()>();
    let viewer = std::thread::spawn(move || {
        ahead.first(|| {
            asking.send(()).unwrap();
            wait.recv().unwrap();
        })
    });
    asked.recv().unwrap();
    let start = Instant::now();
    let thumbnail = std::thread::spawn(move || {
        ahead.after(Duration::from_secs(20));
        start.elapsed()
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(!thumbnail.is_finished(), "the thumbnail before the viewer's page");
    go.send(()).unwrap();
    viewer.join().unwrap();
    let waited = thumbnail.join().unwrap();
    assert!(waited >= Duration::from_millis(200) && waited < Duration::from_secs(10), "{waited:?}");

    let failed = std::thread::spawn(move || ahead.first(|| panic!("a request that fails")));
    assert!(failed.join().is_err());
    let start = Instant::now();
    ahead.after(Duration::from_secs(20));
    assert!(start.elapsed() < Duration::from_secs(1), "a thumbnail waiting for a request gone");
}
