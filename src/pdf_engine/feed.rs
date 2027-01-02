//! What the engine is sent, written by a thread of its own and waited for with a limit: one that does
//! not read its input (tampered with) would hold for ever who writes to it, and every PDF asked for
//! after it (audit 30/12 E.33). The thread ends with the engine: its pipe closes, or nobody waits.

use std::fs::File;
use std::io::{Error, ErrorKind, Result, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// The engine's input.
pub(super) struct Feed {
    pieces: Sender<Vec<u8>>,
    written: Receiver<Result<()>>,
    /// How late the engine may be in reading what it is sent (`allow`): past it `ErrorKind::TimedOut`,
    /// whose words are these seconds, and nothing more can be sent to it.
    wait: Duration,
    /// How late it is, since `allow` (`late`).
    late: Duration,
}

/// How late the engine is, once it has read `len` bytes more in `took`: it has a second for each MB, far more
/// than it takes, so that none is given up on a slow or busy PC while it goes on. What it reads sooner is
/// not put by: one that stops is given up after the same wait, whatever it had read and however much there
/// is to read (PDFLEN: 17 minutes for 1 GB).
fn late(before: Duration, took: Duration, len: usize) -> Duration {
    (before + took).saturating_sub(Duration::from_micros(len as u64))
}

impl Feed {
    /// The engine may be `wait` late in reading all that is sent from now on, until the next `allow`: not
    /// each piece, or one that reads a piece just in time would hold every PDF for hours (R23.1). Only the
    /// time the engine takes counts, not that of reading the file here, from a slow disk.
    pub(super) fn allow(&mut self, wait: Duration) {
        (self.wait, self.late) = (wait, Duration::ZERO);
    }

    pub(super) fn new(mut input: File, wait: Duration) -> Result<Feed> {
        let (pieces, to_write) = channel::<Vec<u8>>();
        let (done, written) = channel();
        let write = move || {
            for piece in to_write {
                if done.send(input.write_all(&piece)).is_err() {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("pdf-engine-writer".into()).spawn(write)?;
        Ok(Feed { pieces, written, wait, late: Duration::ZERO })
    }
}

impl Write for Feed {
    fn write(&mut self, piece: &[u8]) -> Result<usize> {
        let ended = || Error::from(ErrorKind::BrokenPipe);
        self.pieces.send(piece.to_vec()).map_err(|_| ended())?;
        let start = Instant::now();
        let read = self.written.recv_timeout(self.wait.saturating_sub(self.late));
        self.late = late(self.late, start.elapsed(), piece.len());
        match read {
            Ok(r) => r.map(|()| piece.len()),
            Err(RecvTimeoutError::Timeout) => Err(Error::new(ErrorKind::TimedOut, self.wait.as_secs().to_string())),
            Err(RecvTimeoutError::Disconnected) => Err(ended()),
        }
    }

    /// A pipe holds nothing back.
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R23.1: what is waited for elsewhere, as a slow disk the file is read from, takes nothing of the
    /// engine's time: at most what the writes took is counted. Made-up bytes, into a file.
    #[test]
    fn r23_1_only_the_engine_s_time_counts() {
        let dir = crate::test_folders::Scratch::new("pdf-feed-time");
        let mut feed = Feed::new(File::create(dir.join("sent")).unwrap(), crate::test_wait::limit(60)).unwrap();
        let mut writing = Duration::ZERO;
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(20));
            let start = Instant::now();
            feed.write_all(b"made up").unwrap();
            writing += start.elapsed();
        }
        assert!(feed.late <= writing, "{:?} counted, {writing:?} writing", feed.late);
        feed.allow(Duration::from_secs(1));
        assert_eq!(feed.late, Duration::ZERO);
    }

    /// PDFLEN: an engine that goes on, a second for each MB or faster, is never late but for the piece it is
    /// reading, however long the whole takes; what it read sooner gives it no more time once it stops, and one
    /// slower than that is later with each piece.
    #[test]
    fn an_engine_is_late_only_when_it_does_not_go_on() {
        const PIECE: usize = 64 << 10;
        let after = |pieces: usize, each: Duration| (0..pieces).fold(Duration::ZERO, |l, _| late(l, each, PIECE));
        // 1 GB in 16 minutes.
        assert_eq!(after(16 << 10, Duration::from_millis(60)), Duration::ZERO);
        assert_eq!(late(after(1000, Duration::ZERO), Duration::from_secs(5), 0), Duration::from_secs(5));
        // 70 ms a piece are 4.464 too many.
        assert_eq!(after(1000, Duration::from_millis(70)), Duration::from_millis(4464));
    }
}
