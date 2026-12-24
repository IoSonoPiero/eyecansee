//! `writable` and `rebuild` (engine 1.5), with pretend engines (`fake_engine`); with the real one in
//! `live.rs`. The PDFs and the plans are made up.

use super::super::write::NOT_MADE;
use super::*;

/// What `listen` makes of `answer`, said after the hello.
fn heard(answer: &[u8]) -> Vec<Said> {
    let (tx, rx) = std::sync::mpsc::channel();
    listen(&[HELLO.as_bytes(), b"\n", answer].concat()[..], &tx);
    rx.try_iter().skip(1).collect()
}

/// An engine for the pretend ones that waits `rebuild_wait` for a new PDF and `wait` for the rest.
fn patient(wait: Duration, rebuild_wait: Duration) -> &'static Engine {
    Box::leak(Box::new(Engine { place: container::unboxed, rebuild_wait, ..Engine::new(wait, Duration::from_secs(60)) }))
}

#[test]
fn the_answers_of_engine_1_5_are_read() {
    let said = heard(b"writable 1 0 2 200\nwritable 0 1 0 1\npdf 3 5 0\n%P\nF\xffpdf 1 1 1\nxpdf 1 1 2\nxpdf 1 1 3\nxpages 4\n");
    assert!(matches!(said[0], Said::Answer(Answer::Writable(Writable { pdfium: true, change: false, signatures: 2, pages: 200 }))));
    assert!(matches!(said[1], Said::Answer(Answer::Writable(Writable { pdfium: false, change: true, signatures: 0, pages: 1 }))));
    assert!(matches!(&said[2], Said::Answer(Answer::Pdf { pages: 3, new: NewPdf { bytes, stuck: false, words: false } }) if bytes == b"%P\nF\xff"));
    assert!(matches!(&said[3], Said::Answer(Answer::Pdf { pages: 1, new: NewPdf { bytes, stuck: true, words: false } }) if bytes == b"x"));
    assert!(matches!(&said[4], Said::Answer(Answer::Pdf { new: NewPdf { stuck: false, words: true, .. }, .. })), "protocol 3");
    assert!(matches!(&said[5], Said::Answer(Answer::Pdf { new: NewPdf { stuck: true, words: true, .. }, .. })), "protocol 3");
    assert!(matches!(said[6], Said::Answer(Answer::Pages(4))));
}

/// What is not in the protocol ends the engine: cut short, too large, numbers missing, wrong or
/// too many. Of a PDF too large nothing is read.
#[test]
fn wrong_answers_of_engine_1_5_end_the_engine() {
    let large = format!("pdf 3 {} 0\nabc", MAX_FILE + 1);
    let many = format!("pdf {} 3 0\nabc", MAX_PAGES + 1);
    let many_there = format!("writable 1 1 0 {}\n", MAX_PAGES + 1);
    let wrong = [
        "pdf 3 5 0\nabcd", "pdf 3 5 0\n", "pdf 0 3 0\nabc", "pdf 3 0 0\n", "pdf 3\nabc", "pdf 3 3\nabc", "pdf 3 -3 0\nabc", "pdf 3 3 4\nabc", "pdf 3 3 0 0\nabc", "pdf x 3 0\nabc", "pdf\n",
        &large, "pdf 3 99999999999 0\nabc", &many, "writable 1 1 0\n", "writable 1 1 0 3 4\n", "writable 2 1 0 3\n", "writable 1 2 0 3\n", "writable 1 1 -1 3\n", "writable\n", &many_there,
    ];
    for w in wrong {
        let said = heard(w.as_bytes());
        assert!(matches!(said[..], [Said::Gone(_)]), "{w:?}");
    }
    assert!(gone(heard(b"pdf 3 5 0\nabcd").first()).unwrap().contains("4 bytes of 5"));
    assert!(gone(heard(large.as_bytes()).first()).unwrap().starts_with("bad answer"), "read before it is refused");
    // The largest is not refused for its size (here it is cut short).
    assert!(gone(heard(format!("pdf 3 {MAX_FILE} 0\nabc").as_bytes()).first()).unwrap().contains("cut short"));
}

/// The plan goes before the path, counted in the length; the bytes come back as they are.
#[test]
fn a_new_pdf_comes_back() {
    let program = fake("write", HELLO, "write 200");
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/a b/è.pdf");
    assert_eq!(e.writable(&program, file), Ok(Some(Writable { pdfium: true, change: true, signatures: 0, pages: 201 })));
    let made = e.rebuild(&program, file, 201, "0-9 12r1 11 13-200").unwrap().unwrap();
    assert_eq!((String::from_utf8(made.bytes).unwrap().as_str(), made.stuck), ("[201 18 0-9 12r1 11 13-200/a b/è.pdf]", false));
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A new PDF whose pages are not those of the plan is not given to who asked; the engine stays.
#[test]
fn a_new_pdf_of_other_pages_is_refused() {
    let program = fake("write-other", HELLO, "write 2");
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    for plan in ["0", "0-2", "0 1r3 2-3"] {
        assert_eq!(e.rebuild(&program, file, 5, plan).unwrap_err().0, NOT_MADE, "{plan}");
    }
    for plan in ["0 1", "3-4r2", "4 0r1"] {
        assert!(e.rebuild(&program, file, 5, plan).unwrap().is_some_and(|new| new.stuck == (plan == "0 1")), "{plan}");
    }
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// What is not a plan, and one too long, are not sent; a page not in the file is for the engine to
/// say.
#[test]
fn a_wrong_plan_is_not_sent() {
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let nobody = scratch("no-engine").join("engine");
    let ask = |plan: &str| e.rebuild(&nobody, Path::new("/x/a.pdf"), 5, plan).unwrap_err();
    for plan in ["", " ", "0 ", "0  1", "2-2", "3-1", "1-", "-1", "+1", "0r0", "0r4", "0r", "r1", "0r1r1", "0-1-2", "a", "0,1", "99999999999", "0-4294967295"] {
        assert_eq!(ask(plan), failed("bad plan"), "{plan:?}");
    }
    assert_eq!(ask(&["0"; MAX_PATH / 2].join(" ")), (NOT_MADE.to_string(), "plan or path too long".to_string()));
    // Sent: here there is no engine to answer.
    for plan in ["0", "5"] {
        let (id, why) = ask(plan);
        assert!(id == FAILED && why != "bad plan", "{plan}: {why}");
    }
}

/// An engine before 1.5 says it does not know the requests, and goes on.
#[test]
fn an_older_engine_writes_nothing() {
    let program = fake("old-write", HELLO, OLD);
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let file = Path::new("/x/a.pdf");
    assert_eq!(e.writable(&program, file), Ok(None));
    assert_eq!(e.rebuild(&program, file, 3, "2 0-1r1"), Ok(None));
    assert_eq!(e.count(&program, file), Ok(3), "the plan was read with the path");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// `error write` is about the file: an id of its own, and the engine stays. Said without the
/// engine's words.
#[test]
fn a_pdf_that_cannot_be_written() {
    let program = fake("write-error", HELLO, "errors");
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let (id, detail) = e.rebuild(&program, Path::new("/x/write.pdf"), 3, "0").unwrap_err();
    assert_eq!((id.as_str(), detail.as_str()), ("pdf-error-write", "why"));
    assert_eq!(e.rebuild(&program, Path::new("/x/page.pdf"), 3, "0").unwrap_err().0, "pdf-error-page");
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(e.pid().is_some());
    assert_eq!(crate::i18n::I18n::new("en").error(&id, &detail), "The PDF engine could not make the new PDF. The original is as it was.");
    assert_eq!(crate::i18n::I18n::new("it").error(&id, &detail), "Il motore PDF non è riuscito a fare il PDF nuovo. L'originale è rimasto com'era.");
}

/// Only a new PDF is waited for longer: the same delay is a timeout for a page.
#[test]
fn only_a_new_pdf_is_waited_for_longer() {
    let program = fake("write-late", HELLO, "write-late 3000 1");
    let e = patient(Duration::from_secs(1), Duration::from_secs(120));
    let file = Path::new("/x/a.pdf");
    assert!(e.rebuild(&program, file, 3, "2").unwrap().is_some());
    assert_eq!(e.draw(&program, file, 0, 100), Err(("pdf-error-timeout".to_string(), "1".to_string())));
    assert_eq!(e.writable(&program, file).unwrap_err().0, "pdf-error-timeout");
    let real = Engine::new(WAIT, IDLE);
    assert!(real.rebuild_wait > Duration::from_secs(120) && real.wait == WAIT, "the engine gives up on a new PDF after 120 s");
}

/// A new PDF that takes too long ends the engine; the next one gets the password again.
#[test]
fn after_a_new_pdf_too_slow_the_password_comes_back() {
    let program = fake("write-locked", HELLO, LOCKED);
    let e = patient(crate::test_wait::limit(10), Duration::from_secs(3));
    let file = Path::new("/x/locked.pdf");
    assert_eq!(e.rebuild(&program, file, 2, "1").unwrap_err().0, PASSWORD);
    assert_eq!(e.unlock(&program, file, &Password::new("pässwörd €")), Ok(Unlocked::Open));
    let pid = e.pid().unwrap();
    // The pretend engine never answers this plan.
    assert_eq!(e.rebuild(&program, file, 2, "0r3 1r3"), Err(("pdf-error-timeout".to_string(), "3".to_string())));
    assert_eq!(e.pid(), None);
    assert!(ended(pid), "the slow engine is ended");
    assert!(e.rebuild(&program, file, 2, "1").unwrap().is_some(), "the password not given again");
    assert_eq!(e.count(&program, file), Ok(2));
    assert_eq!(starts_of(&program), 2);
}
