//! Protocol 2 (REC, #396): EyeCanSee reads each PDF and gives the engine its bytes, so that the
//! engine needs to open no file of its own (on Windows it can then be shut where the user's files
//! cannot be read). Asked once after the hello (`speaks_2`); an engine before it answers as to a
//! request it has not got, and is given the paths as before. What they say: `pdf-engine/src/protocol.rs`.
//!
//! A file is given before the first request about its path, and again when it changed on disk
//! (its length or time, `Stamp`) or when the engine let it go (`error absent`, `ABSENT`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, SystemTime};

use super::feed::Feed;
use super::ocr::PROTOCOL;
use super::{Answer, Said, UNKNOWN_REQUEST, failed, fits};

/// How an engine speaking protocol 2 answers a request about a path it was not given, or let go.
pub(super) const ABSENT: &str = "absent";

/// What a file was like when it was given: given again when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

/// The files given to an engine that speaks protocol 2, as they were then.
pub(super) type Given = HashMap<PathBuf, Stamp>;

/// Whether the engine speaks protocol 2 or later, asked once after its hello: which, and whether its
/// PDFium is loaded (an engine that does not say has it). `None`: an engine before it, which answers as
/// to a request it has not got: protocol 1, the paths. Protocol 3 only adds to the answer of `rebuild`
/// (`write::NewPdf::words`), 4 the requests of `ocr`: an engine of protocol 2 says 2, and answers as before.
pub(super) fn speaks_2(input: &mut Feed, said: &Receiver<Said>, wait: Duration) -> Result<Option<(u32, bool)>, (String, String)> {
    input.allow(wait);
    input.write_all(format!("protocol {PROTOCOL} 0\n").as_bytes()).and_then(|()| input.flush()).map_err(|e| failed(format!("protocol: {e}")))?;
    match said.recv_timeout(wait) {
        Ok(Said::Answer(Answer::Protocol(n, pdfium))) if n >= 2 => Ok(Some((n, pdfium != Some(false)))),
        Ok(Said::Answer(Answer::Protocol(..))) => Ok(None),
        Ok(Said::Error(code, detail)) if code == "request" && detail.starts_with(UNKNOWN_REQUEST) => Ok(None),
        Ok(Said::Gone(why)) => Err(failed(why)),
        Err(RecvTimeoutError::Timeout) => Err(failed("no answer to protocol")),
        _ => Err(failed("not an answer to protocol")),
    }
}

/// Why a file was not given.
#[derive(Debug)]
pub(super) enum NotGiven {
    /// The file cannot be read here (missing, not a file, too large): nothing was sent, the engine
    /// is fine.
    File((String, String)),
    /// The engine did not take it (it has ended): a new one is started.
    Gone,
    /// Sent in part, or answered wrong: the engine is out of step and ended.
    OutOfStep((String, String)),
}

impl NotGiven {
    /// The engine was not sent something, with `e`: it did not read it in time (`Feed`), said as one that
    /// does not answer in time, or as `otherwise` says.
    pub(super) fn sent(e: std::io::Error, otherwise: impl FnOnce(std::io::Error) -> NotGiven) -> NotGiven {
        if e.kind() == std::io::ErrorKind::TimedOut { NotGiven::OutOfStep(("pdf-error-timeout".to_string(), e.to_string())) } else { otherwise(e) }
    }
}

/// Gives the file at `path` (`raw`: its path as sent, within `MAX_PATH`: `ask_once`) to the engine,
/// unless it has it as it is now (`again`: the engine said it has it no longer), and waits for its
/// `given`.
pub(super) fn give(input: &mut Feed, said: &Receiver<Said>, given: &mut Given, path: &Path, raw: &[u8], again: bool, wait: Duration) -> Result<(), NotGiven> {
    let (file, stamp) = open(path).map_err(NotGiven::File)?;
    if !again && given.get(path) == Some(&stamp) {
        return Ok(());
    }
    given.remove(path);
    input.allow(wait);
    send(input, file, stamp.len, raw)?;
    match said.recv_timeout(wait) {
        Ok(Said::Answer(Answer::Given(n))) if n == stamp.len => {
            given.insert(path.to_path_buf(), stamp);
            Ok(())
        }
        Ok(Said::Error(code, detail)) => Err(NotGiven::OutOfStep(failed(format!("file: {code} {detail}")))),
        _ => Err(NotGiven::OutOfStep(failed("not an answer to file"))),
    }
}

/// The file at `path`, open, and what it is like. What is not a file (a device, a FIFO, also through
/// a link) is not opened, as the engine did not: a FIFO with no one writing waits for ever already to
/// be opened, a device may never end. Past the engine's largest file, said as the engine says it.
fn open(path: &Path) -> Result<(File, Stamp), (String, String)> {
    let read = |e: std::io::Error| ("pdf-error-read".to_string(), e.to_string());
    if !std::fs::metadata(path).map_err(read)?.is_file() {
        return Err(("pdf-error-read".to_string(), "not a file".to_string()));
    }
    let file = File::open(path).map_err(read)?;
    let meta = file.metadata().map_err(read)?;
    if !meta.is_file() {
        return Err(("pdf-error-read".to_string(), "not a file".to_string()));
    }
    fits(meta.len())?;
    Ok((file, Stamp { len: meta.len(), modified: meta.modified().ok() }))
}

/// `file <len> <path length>\n<path>` and the `len` bytes of `file`, read as they are sent: not held
/// in EyeCanSee's memory. A file shorter than it was, or one that cannot be read on, is out of
/// step: its bytes cannot be made up. An engine that ends while it takes them is one that crashed.
fn send(input: &mut Feed, file: File, len: u64, raw: &[u8]) -> Result<(), NotGiven> {
    let mut head = format!("file {len} {}\n", raw.len()).into_bytes();
    head.extend_from_slice(raw);
    input.write_all(&head).map_err(|e| NotGiven::sent(e, |_| NotGiven::Gone))?;
    let unread = |why: String| NotGiven::OutOfStep(("pdf-error-read".to_string(), why));
    let crashed = |e: std::io::Error| NotGiven::sent(e, |e| NotGiven::OutOfStep(failed(format!("file: {e}"))));
    let (mut file, mut buf, mut sent) = (file.take(len), vec![0; 64 * 1024], 0);
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(unread(e.to_string())),
        };
        input.write_all(&buf[..n]).map_err(crashed)?;
        sent += n as u64;
    }
    if sent < len {
        return Err(unread(format!("{sent} bytes of {len}: the file changed while it was read")));
    }
    input.flush().map_err(crashed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The end of the pipe an engine reads from, and its `Feed`.
    fn fed(wait: Duration) -> (std::io::PipeReader, Feed) {
        let (engine, input) = std::io::pipe().unwrap();
        #[cfg(unix)]
        let input = File::from(std::os::fd::OwnedFd::from(input));
        #[cfg(windows)]
        let input = File::from(std::os::windows::io::OwnedHandle::from(input));
        (engine, Feed::new(input, wait).unwrap())
    }

    /// PDFLEN: an engine that no longer reads is given up after the wait of any request, whatever the size of the
    /// file and however much of it was read at once: it held every PDF a second for each MB (17 minutes with
    /// 1 GB). Here a wait of 1 s, as the error says, and a made-up file of 20 MB, 21 s before.
    #[test]
    fn an_engine_that_stops_reading_is_not_waited_for_by_the_size_of_the_file() {
        let dir = crate::test_folders::Scratch::new("pdf-given-stopped");
        let path = dir.join("a.pdf");
        File::create(&path).unwrap().set_len(20 << 20).unwrap();
        for read in [0, 10 << 20] {
            let wait = Duration::from_secs(1);
            let (mut engine, mut feed) = fed(wait);
            // It reads `read` bytes, then holds the pipe without reading.
            let reader = std::thread::spawn(move || {
                std::io::copy(&mut (&mut engine).take(read), &mut std::io::sink()).unwrap();
                engine
            });
            let (_said, listened) = std::sync::mpsc::channel();
            let sent = give(&mut feed, &listened, &mut Given::new(), &path, b"a.pdf", false, wait);
            drop(reader.join().unwrap());
            assert!(matches!(&sent, Err(NotGiven::OutOfStep((id, secs))) if id == "pdf-error-timeout" && secs == "1"), "{read} bytes read: {sent:?}");
        }
    }

    /// R23.1: an engine that reads each piece just within the limit (one tampered with) held every PDF
    /// for hours: the limit is of the whole file. Here one that takes 200 ms for each of the 32
    /// pieces of made-up bytes, 6 s and more in all however fast the computer is, with 1 s and what 2 MB may take.
    #[test]
    fn r23_1_an_engine_that_reads_slowly_is_not_waited_for_piece_by_piece() {
        let dir = crate::test_folders::Scratch::new("pdf-given-slowly");
        let path = dir.join("a.pdf");
        std::fs::write(&path, vec![b'1'; 2 << 20]).unwrap();
        let wait = Duration::from_secs(1);
        let (mut engine, mut feed) = fed(wait);
        // It ends when `feed` goes, with the pipe.
        let reader = std::thread::spawn(move || {
            let mut piece = vec![0; 64 * 1024];
            while engine.read(&mut piece).is_ok_and(|n| n > 0) {
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        // Nothing is ever said: it is given up while it is sent the file.
        let (_said, listened) = std::sync::mpsc::channel();
        let sent = give(&mut feed, &listened, &mut Given::new(), &path, b"a.pdf", false, wait);
        drop(feed);
        reader.join().unwrap();
        assert!(matches!(&sent, Err(NotGiven::OutOfStep((id, _))) if id == "pdf-error-timeout"), "{sent:?}");
    }
}
