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

/// A pretend engine: says hello, reads each request (its path in `$path`, after the query for
/// `find`; its first number in `$a`) and runs `body`.
#[cfg(unix)]
fn fake(name: &str, hello: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = scratch(name).join("engine");
    let text = format!(
        "#!/bin/sh\n[ -n \"$1\" ] && exit 0\necho '{hello}'\nwhile read -r cmd rest; do\n  a=${{rest%% *}}; len=${{rest##* }}\n  path=$(head -c \"$len\")\n  {body}\ndone\n"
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
// printf, not echo: the sh of Debian and Ubuntu (dash) turns the "\n" of echo into a new line.
const OLD: &str = r#"case $cmd in pages) echo "pages 3";; render) echo "image 2 1 fake"; printf '\377\000\000\377\000\000\377\377';; *) printf 'error request unknown request "%s %s\\n"\n' "$cmd" "$a";; esac"#;

fn engine(wait: Duration, idle: Duration) -> &'static Engine {
    Box::leak(Box::new(Engine::new(wait, idle)))
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// Waits up to five seconds for `f`.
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

/// An engine before 1.2 (add-on 8193-2) has no text: it says so and goes on, not started again.
#[cfg(unix)]
#[test]
fn an_older_engine_has_no_text() {
    let program = fake("old-text", HELLO, OLD);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let pid = e.pid().unwrap();
    assert_eq!(e.chars(&program, file, 0), Ok(None));
    assert_eq!(e.text(&program, file, (0, 0), (2, 0)), Ok(None));
    assert_eq!(e.find(&program, file, 0, 50, 7, "perché"), Ok(None));
    assert_eq!(e.pid(), Some(pid));
    assert_eq!(e.count(&program, file).unwrap(), 3, "the query was read with the path");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// `find` sends its query before the path, counted in the length; too long, it is not sent.
#[cfg(unix)]
#[test]
fn the_query_goes_before_the_path() {
    let program = fake("query", HELLO, r#"echo "error read [$cmd $a $path]""#);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/a b/c.pdf");
    let said = e.find(&program, file, 4, 50, 7, "l'è").unwrap_err();
    assert_eq!(said, ("pdf-error-read".to_string(), "[find 4 l'è/a b/c.pdf]".to_string()));
    let starts = e.starts.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(e.find(&program, file, 0, 50, 7, &"x".repeat(1025)).unwrap_err().0, "pdf-error-read");
    let long = PathBuf::from(format!("/{}", "p".repeat(65_000)));
    assert_eq!(e.find(&program, &long, 0, 50, 7, &"x".repeat(1000)).unwrap_err().1, "query or path too long");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), starts, "not sent");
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
    // An engine without PDFium: no text, as an engine before 1.2 (PM.1, audit 8/12).
    assert_eq!(e.chars(&program, Path::new("/x/pdfium.pdf"), 0), Ok(None));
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

/// An engine that ends before its hello with its number for "no protection here" (`UNSAFE_CODE`):
/// an error of its own, and it is not started again at every PDF; another program is tried, and
/// one that ends with any other number is an engine that does not work, tried again.
#[cfg(unix)]
#[test]
fn an_engine_without_protection_is_started_once() {
    let ends = |name: &str, how: &str| {
        let program = fake(name, HELLO, GOOD);
        let count = program.with_file_name("starts");
        std::fs::write(&program, format!("#!/bin/sh\necho x >> '{}'\n{how}\n", count.display())).unwrap();
        (program, move || std::fs::read_to_string(&count).map_or(0, |s| s.lines().count()))
    };
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    let (program, starts) = ends("unsafe", "exit 20");
    for _ in 0..3 {
        assert_eq!(e.count(&program, file), Err((UNSAFE.to_string(), String::new())));
        assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, UNSAFE);
    }
    assert_eq!(starts(), 1, "started again for nothing");
    assert!(e.refused(&program));
    let (broken, starts) = ends("ends-at-once", "exit 1");
    for _ in 0..2 {
        assert_eq!(e.count(&broken, file).unwrap_err().0, FAILED);
    }
    assert_eq!(starts(), 2);
    // Any other signal is an engine that broke.
    let (broken, starts) = ends("killed", "kill -KILL $$");
    for _ in 0..2 {
        assert_eq!(e.count(&broken, file).unwrap_err().0, FAILED);
    }
    assert_eq!(starts(), 2);
    // Ended by a sandbox as it asked for its protection.
    let (forbidden, starts) = ends("forbidden", "kill -SYS $$");
    for _ in 0..2 {
        assert_eq!(e.count(&forbidden, file).unwrap_err().0, UNSAFE);
    }
    assert_eq!(starts(), 1);
    assert_eq!(e.count(&fake("updated", HELLO, GOOD), file), Ok(3), "the add-on updated");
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
    assert_eq!(error_id("size", "1288490188 bytes".into()), ("pdf-error-size".to_string(), "1288490188 bytes".to_string()));
}

/// The messages say the cause (PM.4, audit 8/12): a PDF past the engine's 1 GB is too large, not
/// damaged; a time out is the PDF's, whatever was asked (opening it, its text, a page).
#[test]
fn a_pdf_too_large_and_one_too_slow_said_as_they_are() {
    let en = crate::i18n::I18n::new("en");
    assert_eq!(en.error("pdf-error-size", "x"), "The PDF is larger than 1 GB: the PDF engine does not open files this large.");
    assert_eq!(en.error("pdf-error-timeout", "30"), "The PDF took too long to answer.");
    let it = crate::i18n::I18n::new("it");
    assert_eq!(it.error("pdf-error-size", "x"), "Il PDF è più grande di 1 GB: il motore PDF non apre file così grandi.");
    assert_eq!(it.error("pdf-error-timeout", "30"), "Il PDF ci ha messo troppo a rispondere.");
    // An error about the file: the engine stays.
    assert!(FILE_ERRORS.contains(&"pdf-error-size"));
}

/// PDFE (Piero 7/12): a PDF that does not open is said without the engine's words, which go to
/// the log; the engine stopped keeps them in brackets, a PDF not read after a colon (blocco 4,
/// voce 9; PDT, Piero 8/12: the message of a file that does not open already brackets its line).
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
    assert_eq!(it.error("pdf-error-read", "gone"), "Non si riesce a leggere il PDF: gone.");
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
    // Engine 1.4 (PST): printing allowed or not; anything else is not an answer.
    let (tx, rx) = std::sync::mpsc::channel();
    listen(&b"eyecansee-pdf-engine 1\npermissions 0 1\npermissions 1 0\npermissions 2 1\n"[..], &tx);
    let said: Vec<Said> = rx.try_iter().collect();
    assert!(matches!(said[1], Said::Answer(Answer::Permissions { print: false })));
    assert!(matches!(said[2], Said::Answer(Answer::Permissions { print: true })));
    assert!(matches!(&said[3], Said::Gone(why) if why.contains("bad answer")));
    let (tx, rx) = std::sync::mpsc::channel();
    listen(&b"eyecansee-pdf-engine 1\nimage 2 2 x\n\x00"[..], &tx);
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Gone(why)) if why.contains("cut short")));
}

/// The engine's answers about the text, as its `text_answers_are_written` writes them.
const TEXT_ANSWERS: &str = "chars 3 1 595 841.89\n65 0 10 20.13 17.33 44\n32 1 17.5 30 17.5 30\n2 2 0 0 1000 2\nchars 0 0 100 50\n\
                            text 2 0\n3 8\nperché\n4 0\nfound 2 9\n7 120 2\n3 5 1 2 3 4 5.5 6 7 8.25\n40 2\n8 0 0\n";

#[test]
fn text_answers_are_read() {
    use crate::pdf_text::{FoundBlock, FoundPage, Hit, PageText, TextBlock, TextChar};
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\n{TEXT_ANSWERS}").as_bytes(), &tx);
    let said: Vec<Said> = rx.try_iter().collect();
    assert_eq!(said.len(), 6, "hello, four answers, the end");
    let ch = |code, flags, rect| TextChar { code, flags, rect };
    let chars = vec![ch(65, 0, [10.0, 20.13, 17.33, 44.0]), ch(32, 1, [17.5, 30.0, 17.5, 30.0]), ch(2, 2, [0.0, 0.0, 1000.0, 2.0])];
    assert!(matches!(&said[1], Said::Answer(Answer::Chars(p)) if *p == PageText { copy: true, size: [595.0, 841.89], chars }));
    assert!(matches!(&said[2], Said::Answer(Answer::Chars(p)) if *p == PageText { copy: false, size: [100.0, 50.0], chars: Vec::new() }));
    let text = TextBlock { copy: false, pages: vec![(3, "perché\n".into()), (4, String::new())] };
    assert!(matches!(&said[3], Said::Answer(Answer::Text(t)) if *t == text));
    let hits = vec![Hit { first: 3, count: 5, boxes: vec![[1.0, 2.0, 3.0, 4.0], [5.5, 6.0, 7.0, 8.25]] }, Hit { first: 40, count: 2, boxes: Vec::new() }];
    let found = FoundBlock { pages: vec![FoundPage { page: 7, chars: 120, hits }, FoundPage { page: 8, chars: 0, hits: Vec::new() }], total: 9 };
    assert!(matches!(&said[4], Said::Answer(Answer::Found(f)) if *f == found));
    assert!(matches!(&said[5], Said::Gone(_)));
}

/// Answers about the text that are not in the protocol end the engine, as wrong sizes do.
#[test]
fn wrong_text_answers_end_the_engine() {
    let wrong: [&[u8]; 9] = [
        b"chars 1 1 10 10\nx 0 1 2 3 4\n",
        b"chars 1 2 10 10\n65 0 1 2 3 4\n",
        b"chars 1 1 10 10\n65 0 1 2 inf 4\n",
        b"chars 2 1 10 10\n65 0 1 2 3 4\n",
        b"text 1 1\n0 99\nab",
        b"text 1 1\n0 2\n\xff\xfe",
        b"found 1 3\n0 5 1\n1 2 3\n",
        b"found 1 3\n0 5 10001\n",
        b"found x 3\n",
    ];
    for w in wrong {
        let (tx, rx) = std::sync::mpsc::channel();
        listen(&[format!("{HELLO}\n").as_bytes(), w].concat()[..], &tx);
        assert!(matches!(rx.try_iter().nth(1), Some(Said::Gone(_))), "{:?}", String::from_utf8_lossy(w));
    }
}

/// A page of more characters than any page of a real PDF (`text::MAX_CHARS`) is a page without
/// text: its lines read and let go, not kept, and what comes after read as always.
#[test]
fn a_page_of_too_many_characters_has_no_text() {
    use crate::pdf_text::PageText;
    let n = text::MAX_CHARS + 1;
    let mut talk = format!("{HELLO}\nchars {n} 1 595 842\n");
    talk.push_str(&"65 0 1 2 3 4\n".repeat(n as usize));
    talk.push_str("pages 2\n");
    let (tx, rx) = std::sync::mpsc::channel();
    listen(talk.as_bytes(), &tx);
    let said: Vec<Said> = rx.try_iter().collect();
    assert!(matches!(&said[1], Said::Answer(Answer::Chars(p)) if *p == PageText { copy: true, size: [595.0, 842.0], chars: Vec::new() }), "the characters kept");
    assert!(matches!(said[2], Said::Answer(Answer::Pages(2))), "the answer after it");
    // Its lines are read as the others: a wrong one ends the engine.
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\nchars {n} 1 595 842\n65 0 1 2 3\n").as_bytes(), &tx);
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Gone(_))));
}

/// Numbers no PDF has end the engine, as wrong sizes do: a count of pages past `MAX_PAGES` (a
/// list of sizes that large would end the memory), a page of a search not in the document, a
/// page of the text past `MAX_PAGES` (the next page asked would be past the largest number).
#[test]
fn numbers_no_pdf_has_end_the_engine() {
    let wrong = [
        format!("pages {}\n", MAX_PAGES + 1),
        "pages 4000000000\n".to_string(),
        format!("found 1 {}\n0 0 0\n", MAX_PAGES + 1),
        "found 1 3\n3 0 0\n".to_string(),
        format!("found 1 3\n{} 0 0\n", u32::MAX),
        format!("text 1 1\n{} 0\n", MAX_PAGES),
    ];
    for w in wrong {
        let (tx, rx) = std::sync::mpsc::channel();
        listen(format!("{HELLO}\n{w}").as_bytes(), &tx);
        assert!(matches!(rx.try_iter().nth(1), Some(Said::Gone(_))), "{w:?}");
    }
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\npages {MAX_PAGES}\nfound 1 {MAX_PAGES}\n{} 0 0\ntext 1 1\n{} 0\n", MAX_PAGES - 1, MAX_PAGES - 1).as_bytes(), &tx);
    let said: Vec<Said> = rx.try_iter().collect();
    assert!(matches!(said[1], Said::Answer(Answer::Pages(MAX_PAGES))));
    assert!(matches!(said[2], Said::Answer(Answer::Found(_))));
    assert!(matches!(said[3], Said::Answer(Answer::Text(_))));
}

/// Why the engine is taken for gone, or nothing when it is not.
fn gone(said: Option<&Said>) -> Option<&str> {
    if let Some(Said::Gone(why)) = said { Some(why) } else { None }
}

/// C.1 (audit 15/12): a count of lines past `MAX_PAGES` in `sizes`, `text` or `found` ends the
/// engine before its lines are read, also when they all come (an engine taken by a file made on
/// purpose could send them until the wait is over, gigabytes in 30 s); `MAX_PAGES` itself is
/// read.
#[test]
fn counts_past_max_pages_end_the_engine_before_their_lines() {
    let n = MAX_PAGES as usize + 1;
    let answers = [format!("sizes {n}\n{}", "1 1\n".repeat(n)), format!("text {n} 1\n{}", "0 0\n".repeat(n)), format!("found {n} 1\n{}", "0 0 0\n".repeat(n))];
    for a in answers {
        let (tx, rx) = std::sync::mpsc::channel();
        listen(format!("{HELLO}\n{a}").as_bytes(), &tx);
        let said: Vec<Said> = rx.try_iter().collect();
        assert!(gone(said.get(1)).is_some_and(|why| why.starts_with("bad")), "{}: taken", &a[..13]);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\nsizes {MAX_PAGES}\n{}", "1 1\n".repeat(MAX_PAGES as usize)).as_bytes(), &tx);
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Answer(Answer::Sizes(s))) if s.len() == MAX_PAGES as usize));
}

/// C.1 (audit 15/12): a line of the engine's longer than `MAX_LINE` ends the engine once that much
/// is read, not at its end: the hello, the first line of an answer, a line of sizes, of a search
/// and of the layers. A long line within it, a layer's name, is read as always.
#[test]
fn a_line_too_long_ends_the_engine_when_it_passes_the_ceiling() {
    let long = "1".repeat(4 * MAX_LINE as usize);
    let talks = [
        format!("{long}\n"),
        format!("{HELLO}\npages {long}\n"),
        format!("{HELLO}\nsizes 1\n{long}\n"),
        format!("{HELLO}\nfound 1 3\n{long}\n"),
        format!("{HELLO}\nlayers 1 0 0\n0 1 1 0 {long}\n"),
    ];
    for (i, talk) in talks.iter().enumerate() {
        let mut input = std::io::Cursor::new(talk.as_bytes());
        let (tx, rx) = std::sync::mpsc::channel();
        listen(&mut input, &tx);
        assert!(input.position() <= 100 + MAX_LINE, "talk {i}: {} bytes read", input.position());
        let said: Vec<Said> = rx.try_iter().collect();
        assert!(gone(said.last()).is_some(), "talk {i}: not gone");
    }
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\nlayers 1 0 0\n0 1 1 0 {}\n", "n".repeat(100_000)).as_bytes(), &tx);
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Answer(Answer::Layers(l))) if l.rows[0].name.len() == 100_000));
}

/// C.1 (audit 15/12): one answer about the text holds at most what the engine ever sends at once:
/// `found` at most twice `MAX_HITS` results (the engine stops past `MAX_HITS` at the end of a
/// page), `text` at most `MOST_TEXT` bytes (here a smaller ceiling); past it the engine ends,
/// before the rest is read.
#[test]
fn an_answer_about_the_text_has_a_ceiling_on_the_whole() {
    let hits = |n: usize| "0 1\n".repeat(n);
    let pages = |counts: &[usize]| counts.iter().enumerate().map(|(p, n)| format!("{p} 10 {n}\n{}", hits(*n))).collect::<String>();
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\nfound 3 3\n{}", pages(&[10_000, 10_000, 10_000])).as_bytes(), &tx);
    assert!(gone(rx.try_iter().nth(1).as_ref()).is_some(), "30,000 results in one answer taken");
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\nfound 2 3\n{}", pages(&[9_999, 10_000])).as_bytes(), &tx);
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Answer(Answer::Found(f))) if f.pages[1].hits.len() == 10_000), "the most the engine sends");

    let mut big = std::io::Cursor::new(b"0 6\nabcdef1 6\nabcdef2 6\nabcdef".to_vec());
    assert!(text::text_within("3 1", &mut big, 12).is_err(), "18 bytes in an answer of at most 12");
    assert_eq!(big.position(), 24, "read past the ceiling");
    let mut within = std::io::Cursor::new(b"0 6\nabcdef1 6\nabcdef".to_vec());
    assert!(matches!(text::text_within("2 1", &mut within, 12), Ok(Answer::Text(t)) if t.pages.len() == 2));
}

/// A file larger than the engine opens is refused as the engine refuses it, with its words.
#[test]
fn a_file_too_large_for_the_engine() {
    assert_eq!(fits(MAX_FILE), Ok(()));
    assert_eq!(fits(MAX_FILE + 1), Err(error_id("size", format!("{} bytes", MAX_FILE + 1))));
    assert_eq!(fits(MAX_FILE + 1).unwrap_err().0, "pdf-error-size");
}

/// A PDF of `n` A4 pages, blank.
pub(super) fn blank_pdf(n: usize) -> Vec<u8> {
    pdf_of(&vec![(595.0, 842.0, 0); n])
}

/// A PDF of blank pages of these widths and heights in points, and /Rotate.
fn pdf_of(pages: &[(f32, f32, u32)]) -> Vec<u8> {
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i)).collect();
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(), format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" "))];
    objects.extend(pages.iter().map(|(w, h, r)| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Rotate {r} >>")));
    pdf_from(&objects)
}

/// A PDF of one page, 600 × 800 points, with these lines `(x, y, text)` in Helvetica of 20 points.
fn text_pdf(lines: &[(f32, f32, &str)]) -> Vec<u8> {
    let content: String = lines.iter().map(|(x, y, t)| format!("BT /F1 20 Tf {x} {y} Td ({t}) Tj ET\n")).collect();
    pdf_from(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
    ])
}

/// A PDF of these objects, numbered from 1, the first its catalog.
fn pdf_from(objects: &[String]) -> Vec<u8> {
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

/// The text through the engine 1.2 (#425): the characters with their boxes, the text to copy
/// (the same as `pdf_text::text` says of the characters), what `find` finds.
#[test]
#[ignore = "needs the PDF engine 1.2 built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_text_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    let pdf = scratch("text-live").join("words.pdf");
    std::fs::write(&pdf, text_pdf(&[(72.0, 700.0, "La cooperazione inter-"), (72.0, 676.0, "nazionale \\350 Perch\\351 no"), (72.0, 652.0, "fine")])).unwrap();
    let e = engine(WAIT, IDLE);
    let page = e.chars(&program, &pdf, 0).unwrap().expect("engine 1.2");
    assert!(page.copy);
    assert_eq!(page.size, [600.0, 800.0]);
    let whole = "La cooperazione internazionale è Perché no\nfine";
    assert_eq!(page.text(0..page.chars.len()), whole);
    let text = e.text(&program, &pdf, (0, 0), (0, u32::MAX)).unwrap().unwrap();
    assert_eq!(text.pages, [(0, whole.to_string())], "the engine's text and ours");
    assert_eq!(page.text(page.word_at(18)), "internazionale");
    let found = e.find(&program, &pdf, 0, 10, crate::pdf_text::FIND_FLAGS, "INTERNAZIONALE").unwrap().unwrap();
    assert_eq!(found.total, 1);
    let hit = &found.pages[0].hits[0];
    assert_eq!(page.text(hit.first as usize..(hit.first + hit.count) as usize), "internazionale");
    assert_eq!(hit.boxes.len(), 2, "on two lines");
    let found = e.find(&program, &pdf, 0, 10, crate::pdf_text::FIND_FLAGS, "perche").unwrap().unwrap();
    assert_eq!(found.pages[0].hits.len(), 1, "accents and case ignored");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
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
#[ignore = "needs the PDF engine 1.0 or 1.1 (add-on 8193-1 or 8193-2): EYECANSEE_PDF_ENGINE_OLD=<its program>"]
fn pdf_engine_old_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE_OLD").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE_OLD");
        return;
    };
    let dir = scratch("old-live");
    let pdf = dir.join("two pages.pdf");
    std::fs::write(&pdf, blank_pdf(2)).unwrap();
    let e = engine(WAIT, IDLE);
    // 1.0 does not know the sizes, 1.1 does; neither the text (#425).
    let sizes = e.sizes(&program, &pdf).unwrap();
    assert!(sizes.as_ref().is_none_or(|s| s.len() == 2), "{sizes:?}");
    assert_eq!(e.chars(&program, &pdf, 0), Ok(None));
    assert_eq!(e.text(&program, &pdf, (0, 0), (1, 0)), Ok(None));
    assert_eq!(e.find(&program, &pdf, 0, 2, 7, "perché"), Ok(None));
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
    assert!(start.elapsed() < crate::test_wait::limit(1), "a thumbnail waiting for a request gone");
}

/// A PDF that asks the password `pässwörd €` (PDFPW): `unlock` reads the password before the
/// path, and the engine (this process) keeps it; `error password` otherwise.
#[cfg(unix)]
const LOCKED: &str = r#"case $cmd in unlock) pw=$(printf %s "$path" | head -c "$a"); if [ "$pw" = "pässwörd €" ]; then ok=1; echo "pages 2"; else echo "error password "; fi;; pages) if [ -n "$ok" ]; then echo "pages 2"; else echo "error password "; fi;; *) printf 'error request unknown request "%s %s\\n"\n' "$cmd" "$a";; esac"#;

/// Set on the copy of the test program `the_password_of_a_pdf` starts, with the log in a file.
#[cfg(unix)]
const PASSWORD_CHILD: &str = "EYECANSEE_TEST_PDF_PASSWORD_CHILD";

/// PDFPW: wrong passwords (empty, nearly right, with a NUL, too long) said as wrong and not kept;
/// the right one opens the PDF and is kept for it; an engine started since (the one before closed
/// when idle) gets it again at the first `error password` and the request is asked again; a wrong
/// one after it leaves it; forgotten, the PDF asks again. An engine before 1.4 takes none. Run in
/// a copy of the test program with the log in a file: neither password is in it, nor in what the
/// errors say.
#[cfg(unix)]
#[test]
fn the_password_of_a_pdf() {
    let secret_wrong = "s3cret-wrông";
    if std::env::var_os(PASSWORD_CHILD).is_none() {
        let log = scratch("password-log").join("log.txt");
        let name = format!("{}::the_password_of_a_pdf", module_path!().split_once("::").unwrap().1);
        let out = Command::new(std::env::current_exe().unwrap()).args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"]).env(PASSWORD_CHILD, "1").env("EYECANSEE_LOG", &log).output().unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        let log = std::fs::read_to_string(&log).unwrap();
        assert!(log.contains("pdf engine: error password"), "the log has not the engine's lines:\n{log}");
        for secret in ["pässwörd", secret_wrong] {
            assert!(!log.contains(secret) && !said.contains(secret), "{secret:?} said:\n{log}\n{said}");
        }
        return;
    }
    let program = fake("locked", HELLO, LOCKED);
    let e = engine(Duration::from_secs(5), Duration::from_millis(300));
    let file = Path::new("/some folder/locked.pdf");
    let pw = Password::new;
    let err = e.count(&program, file).unwrap_err();
    assert_eq!(err.0, PASSWORD);
    let long = "p".repeat(MAX_PASSWORD + 1);
    for wrong in ["", "pässwörd", "pässwörd €\0", long.as_str(), secret_wrong] {
        assert_eq!(e.unlock(&program, file, &pw(wrong)), Ok(Unlocked::Wrong), "{}", wrong.len());
        assert!(!e.has_password(file));
    }
    assert_eq!(e.unlock(&program, file, &pw("pässwörd €")), Ok(Unlocked::Open));
    assert!(e.has_password(file));
    assert_eq!(e.count(&program, file), Ok(2));
    // Closed when idle; the next engine gets the password again.
    assert!(soon(|| e.pid().is_none()), "not closed when idle");
    assert_eq!(e.count(&program, file), Ok(2));
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(e.unlock(&program, file, &pw(secret_wrong)), Ok(Unlocked::Wrong));
    assert!(e.has_password(file), "the right one dropped by a wrong one");
    assert_eq!(e.count(&program, file), Ok(2));
    e.passwords().remove(file);
    assert!(soon(|| e.pid().is_none()));
    assert_eq!(e.count(&program, file).unwrap_err().0, PASSWORD, "forgotten");
    // Another file: not opened by it.
    assert_eq!(e.count(&program, Path::new("/x/other.pdf")).unwrap_err().0, PASSWORD);
    // An engine before 1.4: no password taken, none kept; it goes on.
    let old = fake("old-password", HELLO, OLD);
    let o = engine(Duration::from_secs(5), Duration::from_secs(60));
    assert_eq!(o.unlock(&old, file, &pw("pässwörd €")), Ok(Unlocked::OldEngine));
    assert!(!o.has_password(file));
    assert_eq!(o.count(&old, file), Ok(3));
    assert_eq!(o.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(format!("{:?}", pw(secret_wrong)), "Password(…)");
}

/// PDFPW with the real engine 1.4 (add-on 8193-5 or later, or a build of `pdf-engine/`) and the locked
/// file of its tests (AES-256, two pages, printing and copying forbidden): asked without the
/// password, a wrong one said, the right one opens it; the owner's rules hold after it; the
/// engine closed when idle and started again gets the password again.
#[test]
#[ignore = "needs the PDF engine 1.4: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_password_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    let pdf = scratch("password-live").join("locked.pdf");
    std::fs::write(&pdf, include_bytes!("../../pdf-engine/src/fixtures/locked-r6.pdf")).unwrap();
    let e = engine(WAIT, Duration::from_millis(300));
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, PASSWORD);
    assert_eq!(e.unlock(&program, &pdf, &Password::new("wrong")), Ok(Unlocked::Wrong));
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, PASSWORD, "opened by a wrong password");
    assert_eq!(e.unlock(&program, &pdf, &Password::new("pässwörd€")), Ok(Unlocked::Open));
    assert_eq!(e.count(&program, &pdf), Ok(2));
    let page = e.draw(&program, &pdf, 1, 200).unwrap();
    assert_eq!(page.width().max(page.height()), 200);
    assert!(!e.chars(&program, &pdf, 0).unwrap().expect("engine 1.2").copy, "copying allowed after the password");
    assert!(matches!(e.ask(&program, "permissions", &pdf), Ok(Answer::Permissions { print: false })), "printing allowed after the password");
    assert!(soon(|| e.pid().is_none()), "not closed when idle");
    assert_eq!(e.count(&program, &pdf), Ok(2), "the password not given again to the new engine");
}
