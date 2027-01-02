//! Protocol 2 (REC, #396), with pretend engines (`fake_engine::given`): EyeCanSee reads the files and
//! gives the engine their bytes; an engine before protocol 2 is given the paths, as before. And the
//! start of the engine outside its box (`container`), which goes on behind its own fence.

use std::process::Stdio;

use super::*;

/// An engine of protocol 2 is given each file before its first request, and again when it changed
/// on disk; one that cannot be read here is said so, by EyeCanSee, and the engine stays.
#[test]
fn files_are_given_to_an_engine_of_protocol_2() {
    let program = fake("given", HELLO, "given");
    let e = engine();
    let dir = scratch("given");
    // Made-up bytes: the pretend engine counts them as pages.
    let pdf = dir.join("a file.pdf");
    std::fs::write(&pdf, b"12345").unwrap();
    assert_eq!(e.count(&program, &pdf).unwrap(), 5);
    assert_eq!(e.count(&program, &pdf).unwrap(), 5);
    std::fs::write(&pdf, b"1234567").unwrap();
    assert_eq!(e.count(&program, &pdf).unwrap(), 7, "changed: given again");
    assert_eq!(e.count(&program, &dir.join("none.pdf")).unwrap_err().0, "pdf-error-read");
    assert!(e.running.lock().unwrap().as_ref().unwrap().given.is_some(), "it speaks protocol 2");
    assert_eq!(starts_of(&program), 1);
}

/// An engine before protocol 2 answers `protocol` as a request it has not got, and is asked about
/// the paths, which EyeCanSee does not read.
#[test]
fn an_older_engine_is_given_the_paths() {
    let program = fake("paths", HELLO, "path");
    let e = engine();
    let err = e.count(&program, Path::new("/nowhere at all/a.pdf")).unwrap_err();
    assert_eq!(err, ("pdf-error-read".to_string(), "[/nowhere at all/a.pdf]".to_string()), "the path, as it was asked");
    assert!(e.running.lock().unwrap().as_ref().unwrap().given.is_none());
    assert_eq!(starts_of(&program), 1);
}

/// A file the engine let go (`error absent`) is given again, and the request asked again, once.
#[test]
fn a_file_let_go_is_given_again() {
    let program = fake("given-forgets", HELLO, "given-forgets");
    let e = engine();
    let dir = scratch("given-forgets");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"123").unwrap();
    for _ in 0..3 {
        assert_eq!(e.count(&program, &pdf).unwrap(), 3);
    }
    assert_eq!(starts_of(&program), 1);
}

/// An engine that never keeps the file given is wrong: an error, and a new engine at the next request.
#[test]
fn an_engine_that_never_has_the_file_is_started_again() {
    let program = fake("given-never", HELLO, "given-never");
    let e = engine();
    let dir = scratch("given-never");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"123").unwrap();
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, FAILED);
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, FAILED);
    assert_eq!(starts_of(&program), 2);
}

/// A path past `MAX_PATH` is not sent, given or asked about (the engine would take what follows its
/// length for requests): refused as too long, and the engine goes on, in step. Paths made up: the
/// long one is nowhere.
#[test]
fn a_path_too_long_is_not_sent() {
    let long = PathBuf::from(format!("/x/{}.pdf", "a".repeat(MAX_PATH)));
    let too_long = ("pdf-error-read".to_string(), "path too long".to_string());
    let dir = scratch("long");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"12345").unwrap();
    // Protocol 2 counts the bytes given; protocol 1 answers with the path it was asked about.
    let before_2 = Err(("pdf-error-read".to_string(), format!("[{}]", pdf.display())));
    for (mode, short) in [("given", Ok(5)), ("path", before_2)] {
        let program = fake(&format!("long-{mode}"), HELLO, mode);
        let e = engine();
        assert_eq!(e.count(&program, &pdf), short, "{mode}");
        assert_eq!(e.count(&program, &long).unwrap_err(), too_long, "{mode}");
        assert_eq!(e.count(&program, &pdf), short, "{mode}: in step");
        assert_eq!(starts_of(&program), 1, "{mode}");
    }
}

/// An engine that ends while it is given a file is one that crashed (as on drawing,
/// `a_crash_is_an_error_and_the_engine_comes_back`), not a file that cannot be read: its error,
/// and a new engine at the next request. Made-up bytes, more than a pipe holds.
#[test]
fn an_engine_ended_while_given_a_file_crashed() {
    let program = fake("given-ends", HELLO, "given-ends");
    let e = engine();
    let dir = scratch("given-ends");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, vec![b'1'; 4 << 20]).unwrap();
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, FAILED);
    assert!(e.running.lock().unwrap().is_none(), "a new engine at the next request");
    assert_eq!(starts_of(&program), 1, "not asked again on its own");
}

/// Audit 30/12 E.33: an engine that does not read what it is given (one tampered with) is waited for as long as
/// one that does not answer, then ended: what does not fit in the pipe was written for ever, and every PDF after
/// it waited too. Made-up bytes, more than a pipe holds.
#[test]
fn an_engine_that_does_not_read_is_not_waited_for_without_end() {
    let program = fake("given-deaf", HELLO, "given-deaf");
    let e = engine();
    let dir = scratch("given-deaf");
    let (small, large) = (dir.join("small.pdf"), dir.join("large.pdf"));
    std::fs::write(&small, b"123").unwrap();
    std::fs::write(&large, vec![b'1'; 1 << 20]).unwrap();
    assert_eq!(e.count(&program, &small).unwrap(), 3);
    let pid = e.pid().unwrap();
    let hurried = hurried(e, Duration::from_secs(1));
    let (tx, rx) = std::sync::mpsc::channel();
    // In a thread of its own, left there if it never comes back.
    std::thread::spawn(move || tx.send(hurried.count(&program, &large)));
    let count = rx.recv_timeout(crate::test_wait::limit(60));
    if count.is_err() {
        // SAFETY: the pretend engine this test started, which would stay there with the thread.
        #[cfg(unix)]
        unsafe {
            libc::kill(pid as i32, libc::SIGKILL)
        };
    }
    // A second, and none for the MB that it does not read (PDFLEN).
    assert_eq!(count.expect("still writing"), Err(("pdf-error-timeout".to_string(), "1".to_string())));
    assert!(soon(|| ended(pid)), "the engine left there");
}

/// What the engine would not open is not read by EyeCanSee either: a FIFO (with no one writing it
/// would wait for ever) and a file past the engine's largest, which is not read at all. Not on
/// Windows, which has no FIFO, and where a file made so long takes its room on the disk.
#[cfg(unix)]
#[test]
fn what_the_engine_would_not_open_is_not_read() {
    let program = fake("given-limits", HELLO, "given");
    let e = engine();
    let dir = scratch("given-limits");
    let large = dir.join("large.pdf");
    // Sparse: it takes no room on the disk.
    std::fs::File::create(&large).unwrap().set_len(MAX_FILE + 1).unwrap();
    assert_eq!(e.count(&program, &large).unwrap_err().0, "pdf-error-size");
    let fifo = dir.join("fifo.pdf");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    assert_eq!(e.count(&program, &fifo).unwrap_err(), ("pdf-error-read".to_string(), "not a file".to_string()));
    assert_eq!(starts_of(&program), 1);
}

/// The engine that cannot be put in its box starts all the same, behind its own fence (REC step 4,
/// Piero's choice as advised); one that can is the boxed one; where there is no box, a plain start.
#[test]
fn outside_its_box_the_engine_starts_all_the_same() {
    // This test program, which runs no test of that name and ends at once.
    let program = || {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.arg(fake_engine::PROBE).stdout(Stdio::null()).stderr(Stdio::null());
        c
    };
    let mut child = container::spawn(&mut program(), |_| Some(Err("refused, made up for the test".into()))).unwrap();
    assert!(child.wait().unwrap().success(), "started outside its box");
    let mut boxed_id = None;
    let mut child = container::spawn(&mut program(), |c| {
        let child = c.spawn().unwrap();
        boxed_id = Some(child.id());
        Some(Ok(container::Process::from(child)))
    })
    .unwrap();
    assert_eq!(Some(child.id()), boxed_id, "the boxed one, not another");
    child.wait().unwrap();
    // Where there is no box. Windows' is tried with programs that need nothing outside it
    // (`appcontainer_tests.rs`): this one does not start in it (seen on Windows 11, 21/12).
    #[cfg(not(windows))]
    assert!(container::spawn(&mut program(), container::boxed).unwrap().wait().unwrap().success());
}

/// A pretend box: the program as it is, its process said to be boxed.
pub(super) fn pretend_box(cmd: &mut Command) -> container::Boxed {
    Some(
        cmd.spawn()
            .map(|c| {
                let mut p = container::Process::from(c);
                p.boxed = true;
                p
            })
            .map_err(|e| e.to_string()),
    )
}

/// An engine that does not work in its box (its PDFium does not start there, or it speaks protocol 1
/// and reads the paths) is started again outside it, once, and works there; one that works in it
/// stays (Piero, 19/12 20:09: the protection of 0.79.0 rather than no PDF).
#[test]
fn an_engine_that_does_not_work_in_its_box_is_started_again_outside_it() {
    let dir = scratch("box-again");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"12345").unwrap();
    for (name, mode, starts, boxed) in [("box-nopdfium", "given-nopdfium", 2, false), ("box-paths", "path", 2, false), ("box-given", "given", 1, true)] {
        let program = fake(name, HELLO, mode);
        let e: &'static Engine = Box::leak(Box::new(Engine { place: pretend_box, ..patient() }));
        let count = e.count(&program, &pdf);
        assert!(mode == "path" || count == Ok(5), "{mode}: {count:?}");
        assert_eq!(starts_of(&program), starts, "{mode}");
        assert_eq!(e.running.lock().unwrap().as_ref().unwrap().child.boxed, boxed, "{mode}");
    }
}
