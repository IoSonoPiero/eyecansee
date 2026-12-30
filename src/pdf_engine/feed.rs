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
    /// How long the engine may take to read what it is sent (`allow`): past it `ErrorKind::TimedOut`,
    /// whose words are these seconds, and nothing more can be sent to it.
    wait: Duration,
    /// How much of `wait` went by, in all the pieces since `allow`.
    taken: Duration,
}

impl Feed {
    /// The engine has `wait` to read all that is sent from now on, until the next `allow`: not each
    /// piece, or one that reads a piece just in time would hold every PDF for hours (R23.1). Only the
    /// time the engine takes counts, not that of reading the file here, from a slow disk.
    pub(super) fn allow(&mut self, wait: Duration) {
        (self.wait, self.taken) = (wait, Duration::ZERO);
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
        Ok(Feed { pieces, written, wait, taken: Duration::ZERO })
    }
}

impl Write for Feed {
    fn write(&mut self, piece: &[u8]) -> Result<usize> {
        let ended = || Error::from(ErrorKind::BrokenPipe);
        self.pieces.send(piece.to_vec()).map_err(|_| ended())?;
        let start = Instant::now();
        let read = self.written.recv_timeout(self.wait.saturating_sub(self.taken));
        self.taken += start.elapsed();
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
        assert!(feed.taken <= writing, "{:?} counted, {writing:?} writing", feed.taken);
        feed.allow(Duration::from_secs(1));
        assert_eq!(feed.taken, Duration::ZERO);
    }
}
