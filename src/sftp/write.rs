//! Writing a file on an SFTP server, its pieces sent together, gone on with on a new connection
//! when one drops. Split from `sftp.rs` on 2026-12-24.

use std::collections::BTreeMap;
use std::time::SystemTime;

use bytes::Bytes;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileAttributes, OpenFlags};

use super::{IN_FLIGHT, Opened, Server, error};
use crate::replace::{Made, taken};
use crate::source::{ChunksIn, Error, NOT_FOUND};

impl Server {
    /// Writes a file from the chunks of a copy, replacing one with the same name; removed if the
    /// chunks end with an error or a write fails. A connection that drops is replaced once per
    /// piece of progress: the pieces it had not confirmed go again on the new one (`Pending`).
    /// `new`: a name the caller saw free, created only if still free (`EXCLUDE`); an item there
    /// stays and the answer is "already exists" (Q42). Servers say only "failure" (SFTP v3):
    /// asked then whether the name is there. `modified`: the date of the file (`fill`).
    pub async fn write_chunks(&self, path: &str, mut chunks: ChunksIn, new: bool, modified: Option<SystemTime>) -> Result<(), Error> {
        let only = if new { OpenFlags::EXCLUDE } else { OpenFlags::TRUNCATE };
        let mut asked = 0;
        let f = match self.open_counted(path, OpenFlags::WRITE | OpenFlags::CREATE | only, &mut asked).await {
            Ok(f) => f,
            // Made, and the answer lost with the connection: asked again, its name was taken, by
            // itself (as `hide`; audit 30/12 T30c.4). With no connection lost an empty file is not ours.
            Err(_) if new && asked > 1 && self.size(path).await == Ok(0) => self.open_file(path, OpenFlags::WRITE).await?,
            Err(_) if new && self.exists(path).await => return Err(("error-exists", crate::source::name(path).to_string())),
            Err(e) => return Err(e),
        };
        crate::save_stop::opened(path);
        self.fill(f, path, &mut chunks, None, modified).await.map(drop)
    }

    /// A new file pasted as `path`, a name seen free, written as `hidden` and renamed once whole
    /// (D16D, `replace::fresh`); an item that took the name stays, "already exists". The name is
    /// asked with the opening and with the closing, so that it costs no time: SFTP v3 says that a
    /// rename does not replace, and OpenSSH does not, but some servers do.
    pub(crate) async fn write_hidden(&self, path: &str, hidden: &str, mut chunks: ChunksIn, modified: Option<SystemTime>) -> Result<Made, Error> {
        let Some(free) = self.hide(path, hidden, &mut chunks, modified).await? else { return Ok(Made::Not(chunks)) };
        match self.name_hidden(path, hidden, free).await {
            Ok(None) => Ok(Made::Named),
            Ok(Some(e)) => Ok(Made::Hidden(e)),
            Err(e) => {
                let gone = self.delete(hidden).await;
                log!("new file {path:?}: not renamed ({e:?}), the hidden file deleted: {gone:?}");
                Err(e)
            }
        }
    }

    /// The first half of `write_hidden`: `hidden` written whole for `path`, and whether that name was
    /// still free at the end; `None` when it could not be made, nothing read of the chunks.
    pub(crate) async fn hide(&self, path: &str, hidden: &str, chunks: &mut ChunksIn, modified: Option<SystemTime>) -> Result<Option<bool>, Error> {
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
        let (there, mut opened) = tokio::join!(self.lstat(path), self.open_file(hidden, flags));
        // Made, and the answer lost with the connection: asked again, its name was taken, by itself.
        // Any other file there is not ours, and is never deleted.
        let ours = opened.is_ok() || self.size(hidden).await == Ok(0);
        if ours && opened.is_err() {
            opened = self.open_file(hidden, OpenFlags::WRITE).await;
        }
        if ours {
            crate::save_stop::opened(hidden);
        }
        let f = match (there, opened) {
            (Err((NOT_FOUND, _)), Ok(f)) => f,
            (there, opened) => {
                log!("paste {path:?}: name {there:?}, hidden file {:?}", opened.as_ref().err());
                if ours {
                    drop(opened);
                    let _ = self.delete(hidden).await;
                }
                return if there.is_ok() { Err(taken(path)) } else { Ok(None) };
            }
        };
        self.fill(f, hidden, chunks, Some(path), modified).await.map(Some)
    }

    /// The other half: `hidden` renamed `path`, a name just seen `free`; or why it could not be, though
    /// the name is free. At an error, "already exists" too, `hidden` is left as it is.
    pub(crate) async fn name_hidden(&self, path: &str, hidden: &str, free: bool) -> Result<Option<Error>, Error> {
        if free {
            crate::save_stop::naming();
        }
        let Err(e) = (if free { self.rename(hidden, path).await } else { Err(taken(path)) }) else { return Ok(None) };
        match self.lstat(path).await {
            // The rename was done, its answer lost with the connection.
            Ok(_) if self.absent(hidden).await => Ok(None),
            Err((NOT_FOUND, _)) => Ok(Some(e)),
            Ok(_) => Err(taken(path)),
            Err(_) => Err(e),
        }
    }

    /// The chunks written in `f`, just opened as `path`, and `f` closed; deleted at any failure.
    /// Whether nothing is at `asked`, as the server says, asked with the closing. Just before it, in the
    /// same trip, the file, whole by then, is given the date `modified` (DATSRV): on the open file, so
    /// never through a link. A server that refuses it changes nothing: the date is that of the copy.
    async fn fill(&self, mut f: Opened, path: &str, chunks: &mut ChunksIn, asked: Option<&str>, modified: Option<SystemTime>) -> Result<bool, Error> {
        let mut w = Pending::default();
        let failed = loop {
            match write_all(&f, chunks, &mut w).await {
                Ok(()) => break None,
                // Opened again without truncating it: what got through stays.
                Err(Ok(e)) if self.dropped(&f.conn, &e).await && w.again() => match self.open_file(path, OpenFlags::WRITE).await {
                    Ok(again) => f = again,
                    Err(e) => break Some(e),
                },
                Err(Ok(e)) => break Some(error(e, path, &self.target.host)),
                Err(Err(_)) if crate::paste_stop::asked() => break Some(crate::paste_stop::CANCELLED),
                Err(Err(e)) => break Some(("error-detail", e.to_string())),
            }
        };
        let r = match failed {
            // The handle is closed in the background: on a connection that stopped, waiting for
            // the answer would only add the silence again.
            Some(e) => Err(e),
            None => {
                let handle = std::mem::take(&mut f.handle);
                let look = async {
                    match asked {
                        Some(p) => self.absent(p).await,
                        None => true,
                    }
                };
                let date = modified.and_then(crate::source::stamp::server_seconds).map(|t| (handle.clone(), t));
                let dated = async {
                    let Some((handle, t)) = date else { return };
                    // SFTP v3 writes the two dates together.
                    let dates = FileAttributes { atime: Some(t), mtime: Some(t), ..Default::default() };
                    if let Err(e) = f.conn.ask(f.conn.raw.fsetstat(handle, dates)).await {
                        log!("sftp: a file keeps the date of its copy: {e}");
                    }
                };
                // Each sends at its first poll, in this order: the date before the closing.
                let ((), closed, free) = futures_util::future::join3(dated, f.conn.ask(f.conn.raw.close(handle)), look).await;
                self.checked(&f.conn, closed, path).await.map(|_| free)
            }
        };
        if r.is_err() {
            if r.as_ref() == Err(&crate::paste_stop::CANCELLED) && self.delete_ahead(&f, path).await {
                return r;
            }
            drop(f);
            if let Err(left) = self.delete(path).await {
                log!("write {path:?} stopped, what was written is left: {left:?}");
            }
        }
        r
    }

    /// `path`, half written in `f` and cancelled, deleted on a new connection: on the one of `f` the
    /// request waits behind the pieces on their way, 20 s and more on a slow line (ANNSRV). Whether
    /// it is gone; if not (no second connection let in, a file that gets its name only once closed,
    /// or that is not deleted while open), the old connection is in use again, as if not tried.
    async fn delete_ahead(&self, f: &Opened, path: &str) -> bool {
        let old = self.conn.lock().await.take_if(|now| std::sync::Arc::ptr_eq(now, &f.conn));
        let gone = self.delete(path).await;
        if let (Err(e), Some(old)) = (&gone, old) {
            log!("sftp: {path:?} cancelled, not deleted on a new connection ({e:?})");
            *self.conn.lock().await = Some(old);
        }
        gone.is_ok()
    }
}

/// The pieces of a write sent and not yet confirmed, by their place in the file. When the
/// connection drops they go again on a new one, at the same places, in the file opened without
/// truncating it: a piece written twice holds the same bytes, so the file cannot come out wrong,
/// whatever the old connection still delivers (#75).
#[derive(Default)]
struct Pending {
    /// Where the next piece goes.
    at: u64,
    parts: BTreeMap<u64, Bytes>,
    /// What is left to send of the chunk got last.
    rest: Bytes,
    /// A new connection taken, and no piece confirmed since.
    tried: bool,
}

impl Pending {
    /// `part` goes next in the file: its place.
    fn sent(&mut self, part: Bytes) -> u64 {
        let at = self.at;
        self.at += part.len() as u64;
        self.parts.insert(at, part);
        at
    }

    /// The piece at `at` written: its length.
    fn confirmed(&mut self, at: u64) -> u64 {
        self.tried = false;
        self.parts.remove(&at).map_or(0, |p| p.len() as u64)
    }

    /// Once more on a new connection? Not twice in a row without a piece getting through.
    fn again(&mut self) -> bool {
        !std::mem::replace(&mut self.tried, true)
    }
}

/// Writes the chunks of a copy in pieces, the ones left by a dropped connection first, at most
/// `IN_FLIGHT` sent and not yet confirmed, however long a chunk is: the next one goes out while the server confirms the
/// previous one. Errors: the server's, or the one that ended the chunks. Cancel (`paste_stop`) ends
/// it at once: no piece goes after it, not even one read before; once all are confirmed it is late.
async fn write_all(f: &Opened, chunks: &mut tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>, w: &mut Pending) -> Result<(), Result<SftpError, std::io::Error>> {
    use futures_util::StreamExt;
    let mut sent = futures_util::stream::FuturesUnordered::new();
    for (&at, part) in &w.parts {
        sent.push(write_part(f, at, part.clone()));
    }
    let mut ended = false;
    while !ended || !w.rest.is_empty() || !sent.is_empty() {
        if crate::paste_stop::asked() {
            return Err(Err(std::io::ErrorKind::Interrupted.into()));
        }
        while sent.len() < IN_FLIGHT && !w.rest.is_empty() {
            let part = w.rest.split_to(f.conn.write_len.min(w.rest.len()));
            sent.push(write_part(f, w.sent(part.clone()), part));
        }
        tokio::select! {
            biased;
            Some((at, r)) = sent.next(), if !sent.is_empty() => {
                r.map_err(Ok)?;
                crate::place_watch::arrived(w.confirmed(at));
            }
            chunk = chunks.recv(), if !ended && w.rest.is_empty() && sent.len() < IN_FLIGHT => match chunk {
                None => ended = true,
                Some(chunk) => w.rest = chunk.map_err(Err)?,
            },
            // Seen above.
            () = crate::paste_stop::wait() => {}
        }
    }
    Ok(())
}

/// One piece at its place, and the place back with the answer.
async fn write_part(f: &Opened, at: u64, part: Bytes) -> (u64, Result<(), SftpError>) {
    (at, f.conn.ask(f.conn.raw.write(&f.handle, at, part.to_vec())).await.map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pieces a dropped connection did not confirm, sent again at their places over what got
    /// through, give the whole file; a new connection only after some progress.
    #[test]
    fn pending_pieces_sent_again() {
        let data: Vec<u8> = (0..100u8).collect();
        let mut w = Pending::default();
        let places: Vec<u64> = data.chunks(30).map(|p| w.sent(Bytes::copy_from_slice(p))).collect();
        assert_eq!(places, [0, 30, 60, 90]);
        // The server wrote the pieces at 0 and 60 and confirmed the first; then nothing more.
        let mut file = vec![0u8; 100];
        file[..30].copy_from_slice(&data[..30]);
        file[60..90].copy_from_slice(&data[60..90]);
        w.confirmed(0);
        assert!(w.again());
        assert_eq!(w.parts.keys().copied().collect::<Vec<_>>(), [30, 60, 90]);
        for (&at, part) in &w.parts {
            file[at as usize..at as usize + part.len()].copy_from_slice(part);
        }
        assert_eq!(file, data);
        // The new connection drops too before any piece got through: no third one.
        assert!(!w.again());
        w.confirmed(30);
        assert!(w.again());
    }
}
