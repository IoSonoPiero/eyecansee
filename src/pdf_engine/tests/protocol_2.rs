//! Protocol 2 (REC, #396), with pretend engines (`fake_engine::given`): EyeCanSee reads the files and
//! gives the engine their bytes; an engine before protocol 2 is given the paths, as before. And the
//! start of the engine outside its box (`container`), which goes on behind its own fence.

use super::*;

/// An engine of protocol 2 is given each file before its first request, and again when it changed
/// on disk; one that cannot be read here is said so, by EyeCanSee, and the engine stays.
#[test]
fn files_are_given_to_an_engine_of_protocol_2() {
    let program = fake("given", HELLO, "given");
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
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
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let err = e.count(&program, Path::new("/nowhere at all/a.pdf")).unwrap_err();
    assert_eq!(err, ("pdf-error-read".to_string(), "[/nowhere at all/a.pdf]".to_string()), "the path, as it was asked");
    assert!(e.running.lock().unwrap().as_ref().unwrap().given.is_none());
    assert_eq!(starts_of(&program), 1);
}

/// A file the engine let go (`error absent`) is given again, and the request asked again, once.
#[test]
fn a_file_let_go_is_given_again() {
    let program = fake("given-forgets", HELLO, "given-forgets");
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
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
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
    let dir = scratch("given-never");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"123").unwrap();
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, FAILED);
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, FAILED);
    assert_eq!(starts_of(&program), 2);
}

/// What the engine would not open is not read by EyeCanSee either: a FIFO (with no one writing it
/// would wait for ever) and a file past the engine's largest, which is not read at all. Not on
/// Windows, which has no FIFO, and where a file made so long takes its room on the disk.
#[cfg(unix)]
#[test]
fn what_the_engine_would_not_open_is_not_read() {
    let program = fake("given-limits", HELLO, "given");
    let e = engine(Duration::from_secs(5), Duration::from_secs(60));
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
        Some(Ok(child))
    })
    .unwrap();
    assert_eq!(Some(child.id()), boxed_id, "the boxed one, not another");
    child.wait().unwrap();
    let mut child = container::spawn(&mut program(), container::boxed).unwrap();
    assert!(child.wait().unwrap().success());
}
