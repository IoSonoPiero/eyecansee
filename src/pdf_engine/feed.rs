//! What the engine is sent, written by a thread of its own and waited for with a limit: one that does
//! not read its input (tampered with) would hold for ever who writes to it, and every PDF asked for
//! after it (audit 30/12 E.33). The thread ends with the engine: its pipe closes, or nobody waits.

use std::fs::File;
use std::io::{Error, ErrorKind, Result, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// The engine's input.
pub(super) struct Feed {
    pieces: Sender<Vec<u8>>,
    written: Receiver<Result<()>>,
    /// How long the engine may take to read each piece: past it `ErrorKind::TimedOut`, whose words are
    /// the seconds waited, and nothing more can be sent to it.
    pub(super) wait: Duration,
}

impl Feed {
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
        Ok(Feed { pieces, written, wait })
    }
}

impl Write for Feed {
    fn write(&mut self, piece: &[u8]) -> Result<usize> {
        let ended = || Error::from(ErrorKind::BrokenPipe);
        self.pieces.send(piece.to_vec()).map_err(|_| ended())?;
        match self.written.recv_timeout(self.wait) {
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
