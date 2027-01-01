//! The engine's side in EyeCanSee, with pretend engines (`tests/fake_engine.rs`) that answer,
//! fail, hang or end; and, `#[ignore]`, with the real engine built from `pdf-engine/` (`tests/live.rs`).

use super::ahead::Ahead;
use super::*;

mod fake_engine;
mod first_start;
mod protocol_2;
mod live;
mod ocr;
mod ocr_live;
mod write;

/// `said::listen`, what it says kept in the channel until it is looked at.
fn listen(output: impl std::io::BufRead, tx: &std::sync::mpsc::Sender<Said>) {
    super::said::listen(output, |s| tx.send(s).is_ok());
}

/// A folder of the test's own, in the temporary folder, removed at the end of the test (TD24).
fn scratch(name: &str) -> crate::test_folders::Scratch {
    crate::test_folders::Scratch::new(&format!("ecs-pdf-engine-{name}"))
}

/// The folder of the pretend engines, beside this test program: a hard link to it there takes no
/// room. Those of an hour ago go, as a link would keep a test program built since on the disk.
fn fakes() -> PathBuf {
    static CLEARED: std::sync::Once = std::sync::Once::new();
    let dir = std::env::current_exe().unwrap().with_file_name("fake-pdf-engines");
    CLEARED.call_once(|| {
        for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > Duration::from_secs(3600))) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
    });
    dir
}

/// The error of starting a program that is still being written: ETXTBSY, ERROR_SHARING_VIOLATION.
const BUSY: i32 = if cfg!(windows) { 32 } else { 26 };

/// A pretend engine of its own (`tests/fake_engine.rs`): this test program, which says `hello`
/// and answers as `mode` says when it has a `fake.txt` beside it; each start is a line in `starts`.
fn fake(name: &str, hello: &str, mode: &str) -> PathBuf {
    let dir = fakes().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fake.txt"), format!("{hello}\n{mode}\n")).unwrap();
    let program = dir.join(format!("engine{}", std::env::consts::EXE_SUFFIX));
    let me = std::env::current_exe().unwrap();
    if std::fs::hard_link(&me, &program).is_err() {
        std::fs::copy(&me, &program).unwrap();
    }
    // A program just copied can be "busy" for a moment while another test's thread starts a
    // program: wait until it runs.
    let wait = crate::test_wait::Wait::within(60);
    loop {
        wait.check(|| format!("{} not busy any more", program.display()));
        match Command::new(&program).arg(fake_engine::PROBE).status() {
            Ok(status) => {
                assert_eq!(status.code(), Some(fake_engine::PROBED), "{} is not the pretend engine: fake_engine::BEFORE_MAIN did not run", program.display());
                break;
            }
            Err(e) if e.raw_os_error() == Some(BUSY) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => panic!("{e}"),
        }
    }
    program
}

/// How many times the pretend engine `program` was started.
fn starts_of(program: &Path) -> usize {
    std::fs::read_to_string(program.with_file_name("starts")).map_or(0, |s| s.lines().count())
}

/// Answers a count of 3, a picture of two pixels (red, blue) and the sizes of three pages.
const GOOD: &str = "good";

/// As engine 1.0 (add-on 8193-1), which does not know `sizes`: it answers what it does not know
/// with an error and goes on.
const OLD: &str = "old";

/// An engine that waits for the pretend ones as long as a busy computer may need: every time is
/// `test_wait::limit(60)`, a safety net, and it is never closed for being idle. A test about one of
/// the times makes that one short. Started without the box (`container::unboxed`): in it they could
/// not write their `starts` beside themselves. The box has tests of its own (`appcontainer_tests.rs`).
fn patient() -> Engine {
    let long = crate::test_wait::limit(60);
    Engine { place: container::unboxed, rebuild_wait: long, first_start: long, later_start: long, ..Engine::new(long, Duration::from_secs(24 * 3600)) }
}

fn engine() -> &'static Engine {
    Box::leak(Box::new(patient()))
}

/// `engine`, closed after `idle` without requests.
fn closing_after(idle: Duration) -> &'static Engine {
    Box::leak(Box::new(Engine { idle, ..patient() }))
}

/// The engine `e` has open handed to another that waits `wait` for its answers (`rebuild_wait` too):
/// a test about a time out makes one request with it, and only that one can take too long.
fn hurried(e: &Engine, wait: Duration) -> &'static Engine {
    let running = Mutex::new(e.running.lock().unwrap().take());
    Box::leak(Box::new(Engine { running, wait, rebuild_wait: wait, ..patient() }))
}

/// An engine for the real one, started as EyeCanSee starts it: in its box on Windows.
fn real(wait: Duration, idle: Duration) -> &'static Engine {
    Box::leak(Box::new(Engine::new(wait, idle)))
}

/// Whether the process `pid` has ended: gone, or ended and not yet waited for (a zombie).
#[cfg(unix)]
fn ended(pid: u32) -> bool {
    !std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z"))
}

/// Whether the process `pid` has ended: gone, or ended and its handle still open.
#[cfg(windows)]
fn ended(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    // SAFETY: a handle opened here only to look whether the process has ended, closed before returning.
    unsafe {
        let process = OpenProcess(SYNCHRONIZE, 0, pid);
        if process.is_null() {
            return true;
        }
        let ended = WaitForSingleObject(process, 0) == WAIT_OBJECT_0;
        CloseHandle(process);
        ended
    }
}

/// Waits for `f`, up to the tests' usual limit (`test_wait`, longer on the CI).
fn soon(f: impl Fn() -> bool) -> bool {
    let wait = crate::test_wait::Wait::new();
    while !wait.over() {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f()
}

#[test]
fn answers_come_back() {
    let program = fake("good", HELLO, GOOD);
    let e = engine();
    let file = Path::new("/some folder/a file.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let image = e.draw(&program, file, 0, 100).unwrap();
    assert_eq!(image.dimensions(), (2, 1));
    assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(image.get_pixel(1, 0).0, [0, 0, 255, 255]);
    // Started once for both.
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn sizes_come_back() {
    let program = fake("sizes", HELLO, GOOD);
    let e = engine();
    let file = Path::new("/x/a.pdf");
    let size = |width, height| PageSize { width, height };
    assert_eq!(e.sizes(&program, file).unwrap(), Some(vec![size(595.0, 842.0), size(842.0, 595.0), size(0.5, 0.0)]));
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn an_older_engine_does_not_know_sizes() {
    let program = fake("old", HELLO, OLD);
    let e = engine();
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
#[test]
fn an_older_engine_has_no_text() {
    let program = fake("old-text", HELLO, OLD);
    let e = engine();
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
#[test]
fn the_query_goes_before_the_path() {
    let program = fake("query", HELLO, "query");
    let e = engine();
    let file = Path::new("/a b/c.pdf");
    let said = e.find(&program, file, 4, 50, 7, "l'è").unwrap_err();
    assert_eq!(said, ("pdf-error-read".to_string(), "[find 4 l'è/a b/c.pdf]".to_string()));
    let starts = e.starts.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(e.find(&program, file, 0, 50, 7, &"x".repeat(1025)).unwrap_err().0, "pdf-error-read");
    let long = PathBuf::from(format!("/{}", "p".repeat(65_000)));
    assert_eq!(e.find(&program, &long, 0, 50, 7, &"x".repeat(1000)).unwrap_err().1, "query or path too long");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), starts, "not sent");
}

#[test]
fn wrong_sizes_end_the_engine() {
    let e = engine();
    let file = Path::new("/x/a.pdf");
    for (name, said) in [("sizes-word", "sizes 2\\n1 2\\nx y\\n"), ("sizes-minus", "sizes 1\\n-1 2\\n"), ("sizes-three", "sizes 1\\n1 2 3\\n"), ("sizes-n", "sizes many\\n")] {
        let program = fake(name, HELLO, &format!("say {said}"));
        assert_eq!(e.sizes(&program, file).unwrap_err().0, FAILED, "{name}");
        assert_eq!(e.pid(), None, "{name}");
    }
}

#[test]
fn the_path_arrives_whole() {
    let program = fake("path", HELLO, "path");
    let e = engine();
    let odd = Path::new("/a b/c\td/è ü.pdf");
    // Said again by the engine as an error's words: the tab as a space (M30.d7, audit 30/12).
    assert_eq!(e.count(&program, odd), Err(("pdf-error-read".to_string(), "[/a b/c d/è ü.pdf]".to_string())));
    // An error about the file leaves the engine open.
    let pid = e.pid().unwrap();
    assert!(e.count(&program, odd).is_err());
    assert_eq!(e.pid(), Some(pid));
}

#[test]
fn errors_have_their_ids() {
    let program = fake("errors", HELLO, "errors");
    let e = engine();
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

#[test]
fn a_crash_is_an_error_and_the_engine_comes_back() {
    // Ends on drawing, answers counts.
    let program = fake("crash", HELLO, "crash");
    let e = engine();
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, FAILED);
    // Not asked again on its own: the same file would end it again.
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn an_engine_ended_while_idle_is_started_again() {
    let program = fake("once", HELLO, "once");
    let e = engine();
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let pid = e.pid().unwrap();
    // It ends after its answer; the handle keeps it (a zombie on Linux) until waited for.
    assert!(soon(|| ended(pid)));
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn a_hang_is_a_timeout_and_the_engine_is_ended() {
    let program = fake("hang", HELLO, "hang");
    let e = engine();
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    let pid = e.pid().unwrap();
    // The time of the page only: the engine that hangs says nothing for ten minutes.
    let hurried = hurried(e, Duration::from_secs(1));
    assert_eq!(hurried.draw(&program, file, 0, 100).unwrap_err().0, "pdf-error-timeout");
    assert_eq!(hurried.pid(), None);
    assert!(ended(pid), "the hung engine is ended");
    assert_eq!(e.count(&program, file).unwrap(), 3);
}

#[test]
fn a_wrong_program_is_refused() {
    let e = engine();
    let file = Path::new("/x/a.pdf");
    let other = fake("other", "eyecansee-pdf-engine 2", GOOD);
    let (id, detail) = e.count(&other, file).unwrap_err();
    assert_eq!(id, FAILED);
    assert!(detail.contains("eyecansee-pdf-engine 2"), "{detail}");
    assert_eq!(e.pid(), None);
    let dir = scratch("missing");
    let missing = dir.join("engine");
    assert_eq!(e.count(&missing, file).unwrap_err().0, FAILED);
}

/// An engine that ends before its hello with its number for "no protection here" (`UNSAFE_CODE`):
/// an error of its own, and it is not started again at every PDF; another program is tried, and
/// one that ends with any other number is an engine that does not work, tried again.
#[test]
fn an_engine_without_protection_is_started_once() {
    let ends = |name: &str, how: &str| {
        let program = fake(name, HELLO, how);
        (program.clone(), move || starts_of(&program))
    };
    let e = engine();
    let file = Path::new("/x/a.pdf");
    let (program, starts) = ends("unsafe", "end 20");
    for _ in 0..3 {
        assert_eq!(e.count(&program, file), Err((UNSAFE.to_string(), String::new())));
        assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, UNSAFE);
    }
    assert_eq!(starts(), 1, "started again for nothing");
    assert!(e.refused(&program));
    let (broken, starts) = ends("ends-at-once", "end 1");
    for _ in 0..2 {
        assert_eq!(e.count(&broken, file).unwrap_err().0, FAILED);
    }
    assert_eq!(starts(), 2);
    // Any other signal is an engine that broke.
    #[cfg(unix)]
    {
        let (broken, starts) = ends("killed", "signal 9");
        for _ in 0..2 {
            assert_eq!(e.count(&broken, file).unwrap_err().0, FAILED);
        }
        assert_eq!(starts(), 2);
        // Ended by a sandbox as it asked for its protection.
        let (forbidden, starts) = ends("forbidden", &format!("signal {}", libc::SIGSYS));
        for _ in 0..2 {
            assert_eq!(e.count(&forbidden, file).unwrap_err().0, UNSAFE);
        }
        assert_eq!(starts(), 1);
    }
    assert_eq!(e.count(&fake("updated", HELLO, GOOD), file), Ok(3), "the add-on updated");
}

/// On Windows `Engine::start` puts the engine in a job of one process before it asks it anything
/// (`win_job`): the engine it started cannot start another program (P.3, audit 15/12). On Linux
/// EyeCanSee adds nothing: the engine shuts itself in (its fence, tested in `pdf-engine/`).
#[test]
fn the_engine_is_shut_in_before_it_is_asked() {
    let program = fake("spawn", HELLO, "spawn");
    let e = engine();
    let (_, said) = e.count(&program, Path::new("/x/a.pdf")).unwrap_err();
    assert_eq!(said, if cfg!(windows) { "refused" } else { "started" });
}

#[test]
fn a_wrong_answer_ends_the_engine() {
    let program = fake("nonsense", HELLO, "nonsense");
    let e = engine();
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.draw(&program, file, 0, 100).unwrap_err().0, FAILED);
    assert_eq!(e.pid(), None);
    assert_eq!(e.count(&program, file).unwrap(), 3);
}

#[test]
fn an_idle_engine_is_closed() {
    let program = fake("idle", HELLO, GOOD);
    let e = closing_after(Duration::from_millis(400));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert!(soon(|| e.pid().is_none()), "closed after the idle time");
    // And opened again when asked.
    assert_eq!(e.count(&program, file).unwrap(), 3);
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn requests_from_many_threads_take_turns() {
    let program = fake("turns", HELLO, "slow");
    let e = engine();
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
/// the log; so are the engine stopped and a PDF not read (INGMOT, 22/12), which had them in
/// brackets and after a colon.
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
}

/// The English of the engine, and ours about it, is never shown (INGMOT, 22/12): the sentence alone,
/// or with why under it when the system's error is one said in the user's language.
#[test]
fn ingmot_no_english_under_the_sentence() {
    let (en, it) = (crate::i18n::I18n::new("en"), crate::i18n::I18n::new("it"));
    let stopped = ["the engine did not say hello", "no answer to protocol", "request: bad path length", "made up (x)", ""];
    for detail in stopped {
        let (id, detail) = failed(detail);
        assert_eq!(it.error(&id, &detail), "Il motore PDF ha smesso di funzionare.");
        assert_eq!(en.error(&id, &detail), "The PDF engine stopped working.");
        assert_eq!(it.error_md(&id, &detail), "Il motore PDF ha smesso di funzionare.");
        assert_eq!(it.cannot_load("a.pdf", &format!("{id}\u{1}{detail}")), "Impossibile aprire a.pdf\nIl motore PDF ha smesso di funzionare.");
    }
    for detail in ["path too long", "query or path too long", "not a file", "1 bytes of 2: the file changed while it was read", ""] {
        assert_eq!(it.error("pdf-error-read", detail), "Non si riesce a leggere il PDF.");
        assert_eq!(en.error("pdf-error-read", detail), "The PDF cannot be read.");
    }
    // Gone meanwhile: 2 is "not found" on Linux and on Windows.
    let gone = std::io::Error::from_raw_os_error(2).to_string();
    assert_eq!(it.error("pdf-error-read", &gone), format!("Non si riesce a leggere il PDF.\n({})", it.error("error-detail", &gone)));
    assert!(!it.error("pdf-error-read", &gone).contains("os error"));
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
    // Read, and cut (N09.1, audit 30/12).
    assert!(matches!(rx.try_iter().nth(1), Some(Said::Answer(Answer::Layers(l))) if l.rows[0].name.chars().count() == 200));
}

/// M30.1 (audit 30/12): an engine that goes on talking with nobody asking is read no further than
/// one answer, which waits; that answer is not what the next request asked, and the engine is closed.
#[test]
fn what_nobody_asked_is_not_heaped_up() {
    let program = fake("flood", HELLO, "flood");
    let e = engine();
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.count(&program, file), Ok(3));
    let pid = e.pid().unwrap();
    assert_eq!(e.count(&program, file).unwrap_err().0, FAILED, "a picture for a count");
    assert_eq!(e.pid(), None, "out of step, and still open");
    assert!(soon(|| ended(pid)));
    let taken = std::fs::read_to_string(program.with_file_name("flooded")).unwrap().lines().count();
    assert!(taken <= 2, "{taken} pictures taken from it");
    // An answer of another kind ends it whatever was asked.
    let program = fake("other-kind", HELLO, "say pages 3\\n");
    assert_eq!(e.sizes(&program, file).unwrap_err().0, FAILED);
    assert_eq!(e.pid(), None);
}

/// M30.3 (audit 30/12): a picture larger than the side asked is not taken, and ends the engine; a
/// pixel more is a rounding.
#[test]
fn a_picture_larger_than_asked_ends_the_engine() {
    let program = fake("large", HELLO, "say image 5 1 x\\n....,,,,....,,,,....");
    let e = engine();
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.draw(&program, file, 0, 4).unwrap().dimensions(), (5, 1));
    assert!(e.pid().is_some());
    assert_eq!(e.draw(&program, file, 0, 3).unwrap_err().0, FAILED);
    assert_eq!(e.pid(), None);
    // With layers hidden too.
    let hiding = |side: u32| e.ask(&program, &format!("render 0 {side} hide 1 2"), file).map(|_| ());
    assert_eq!(hiding(4), Ok(()));
    assert_eq!(hiding(3).unwrap_err().0, FAILED);
    assert_eq!(e.pid(), None);
}

/// M30.d7 (audit 30/12): what the engine says of an error, which may be a file's words, goes in the
/// log on one line and not whole. Made up, with a new line's and a terminal's control characters.
#[test]
fn the_engine_s_words_are_cut() {
    let (tx, rx) = std::sync::mpsc::channel();
    listen(format!("{HELLO}\nerror open a\rb\u{1b}[31m{}\n{}\n", "è".repeat(5000), "x".repeat(5000)).as_bytes(), &tx);
    let said: Vec<Said> = rx.try_iter().collect();
    let Said::Error(code, detail) = &said[1] else { panic!("not an error") };
    assert_eq!(code, "open");
    assert!(detail.starts_with("a b [31mè") && detail.chars().count() <= 400 && !detail.contains(char::is_control), "{} characters", detail.chars().count());
    assert!(gone(said.get(2)).is_some_and(|why| why.chars().count() <= 400), "a wrong answer said whole");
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
    // M30.1 (audit 30/12): the boxes of the results too, 200,000 in all.
    let boxes = |n: usize| format!("found 1 3\n0 10 {n}\n{}", format!("0 1{}\n", " 0 0 1 1".repeat(50_000)).repeat(n));
    let found = |n: usize| {
        let (tx, rx) = std::sync::mpsc::channel();
        listen(format!("{HELLO}\n{}", boxes(n)).as_bytes(), &tx);
        matches!(rx.try_iter().nth(1), Some(Said::Answer(Answer::Found(_))))
    };
    assert_eq!([found(4), found(5)], [true, false], "the boxes of an answer without a ceiling");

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

/// A PDF of these objects, numbered from 1, the first its catalog.
pub(super) fn pdf_from(objects: &[String]) -> Vec<u8> {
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

/// PDF35: a thumbnail waits while a page of the viewer is asked for, and goes once it is answered;
/// a request of the viewer that panics does not leave the thumbnails waiting.
#[test]
fn the_viewer_s_pages_before_the_thumbnails() {
    let ahead: &'static Ahead = Box::leak(Box::new(Ahead::new()));
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let (asking, asked) = std::sync::mpsc::channel::<()>();
    let answered: &'static std::sync::atomic::AtomicBool = Box::leak(Box::default());
    let viewer = std::thread::spawn(move || {
        ahead.first(|| {
            asking.send(()).unwrap();
            wait.recv().unwrap();
            answered.store(true, std::sync::atomic::Ordering::SeqCst);
        })
    });
    asked.recv().unwrap();
    // Longer than any wait of this test: neither ends for its time.
    let long = 2 * crate::test_wait::limit(60);
    let thumbnail = std::thread::spawn(move || {
        let start = Instant::now();
        ahead.after(long);
        (answered.load(std::sync::atomic::Ordering::SeqCst), start.elapsed())
    });
    crate::test_wait::Wait::within(60).until("the thumbnail waiting for the viewer's page", || ahead.waiting.load(std::sync::atomic::Ordering::SeqCst) > 0);
    assert!(!thumbnail.is_finished(), "the thumbnail before the viewer's page");
    go.send(()).unwrap();
    viewer.join().unwrap();
    let (after_it, waited) = thumbnail.join().unwrap();
    assert!(after_it, "the thumbnail before the viewer's page");
    assert!(waited < long, "the thumbnail went for its time, not for the page answered");

    let failed = std::thread::spawn(move || ahead.first(|| panic!("a request that fails")));
    assert!(failed.join().is_err());
    let start = Instant::now();
    ahead.after(long);
    assert!(start.elapsed() < long, "a thumbnail waiting for a request gone");
}

/// A PDF that asks the password `pässwörd €` (PDFPW): `unlock` reads the password before the
/// path, and the engine (this process) keeps it; `error password` otherwise.
const LOCKED: &str = "locked";

/// Set on the copy of the test program `the_password_of_a_pdf` starts, with the log in a file.
const PASSWORD_CHILD: &str = "EYECANSEE_TEST_PDF_PASSWORD_CHILD";

/// PDFPW: wrong passwords (empty, nearly right, with a NUL, too long) said as wrong and not kept;
/// the right one opens the PDF and is kept for it; an engine started since (the one before closed
/// when idle) gets it again at the first `error password` and the request is asked again; a wrong
/// one after it leaves it; forgotten, the PDF asks again. An engine before 1.4 takes none. Run in
/// a copy of the test program with the log in a file: neither password is in it, nor in what the
/// errors say.
#[test]
fn the_password_of_a_pdf() {
    let secret_wrong = "s3cret-wrông";
    if std::env::var_os(PASSWORD_CHILD).is_none() {
        let dir = scratch("password-log");
        let log = dir.join("log.txt");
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
    let e = closing_after(Duration::from_millis(300));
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
    // Closed when idle; the next engine gets the password again. Counted from the close: a pause of
    // this thread longer than the idle time may have closed an engine before (TW15, audit 15/12).
    assert!(soon(|| e.pid().is_none()), "not closed when idle");
    let closed = e.starts.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(e.count(&program, file), Ok(2));
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), closed + 1, "not started again");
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
    let o = engine();
    assert_eq!(o.unlock(&old, file, &pw("pässwörd €")), Ok(Unlocked::OldEngine));
    assert!(!o.has_password(file));
    assert_eq!(o.count(&old, file), Ok(3));
    assert_eq!(o.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(format!("{:?}", pw(secret_wrong)), "Password(…)");
}
