//! A request that changes something, sent on a connection that then dropped: it goes once more on
//! a new one, and may have been done already, its answer lost. The second try then finds the item
//! gone, and said "no such file" for a deletion or a rename that was made (24/12: a server that
//! went silent in the middle of a folder being deleted left it half deleted). Here what the second
//! try's "no such file" means, for each request. At the first try it is the error it always was.
//! (A folder made twice is seen by `Server::create_dir`, which asks whether it is there.)

use russh_sftp::protocol::FileAttributes;

use super::{Conn, Server, abs, error, is_gone, posix_rename};
use crate::source::Error;

impl Server {
    /// The file or link `path` removed, or the empty folder (`folder`). After a connection that
    /// dropped, "no such file" is the item gone, which is what was asked.
    pub(super) async fn remove(&self, path: &str, folder: bool) -> Result<(), Error> {
        let mut again = false;
        loop {
            let c = self.session().await?;
            let r = if folder { c.ask(c.raw.rmdir(abs(path))).await } else { c.ask(c.raw.remove(abs(path))).await };
            match r {
                Ok(_) => return Ok(()),
                Err(e) if again && is_gone(&e) => {
                    log!("sftp: a deletion found done at the second try, its answer lost: taken as done");
                    return Ok(());
                }
                Err(e) if !again && self.dropped(&c, &e).await => again = true,
                Err(e) => return self.checked(&c, Err(e), path).await,
            }
        }
    }

    /// `from` renamed `to`, over a file there with `over` (`posix-rename@openssh.com`). After a
    /// connection that dropped, "no such file" counts as renamed only when that is sure: what
    /// `from` was (asked together with the first request, so that it costs no time) is at `to`
    /// now, the same kind, size and date, and nothing is at `from`. Anything less stays the error
    /// it was: a move never says done what it is not sure of.
    pub(super) async fn renamed(&self, from: &str, to: &str, over: bool) -> Result<(), Error> {
        let c = self.session().await?;
        let (was, r) = tokio::join!(c.ask(c.raw.lstat(abs(from))), rename(&c, from, to, over));
        let Err(e) = r else { return Ok(()) };
        if !self.dropped(&c, &e).await {
            return Err(error(e, from, &self.target.host));
        }
        let c = self.session().await?;
        match (rename(&c, from, to, over).await, was) {
            (Err(e), Ok(was)) if is_gone(&e) && self.moved(from, to, &was.attrs).await => {
                log!("sftp: a rename found done at the second try, its answer lost: taken as done");
                Ok(())
            }
            (r, _) => self.checked(&c, r, from).await,
        }
    }

    /// Whether the item that was at `from`, with the attributes `was`, is at `to` and no longer at
    /// `from`: the same kind, and a size and a date both told and the same.
    async fn moved(&self, from: &str, to: &str, was: &FileAttributes) -> bool {
        let Ok(now) = self.lstat(to).await else { return false };
        let kind = |a: &FileAttributes| (a.file_type().is_dir(), a.file_type().is_symlink());
        let same = kind(&now) == kind(was) && was.size.is_some() && now.size == was.size && was.mtime.is_some() && now.mtime == was.mtime;
        same && self.absent(from).await
    }
}

async fn rename(c: &Conn, from: &str, to: &str, over: bool) -> Result<(), russh_sftp::client::error::Error> {
    if over { posix_rename(c, from, to).await } else { c.ask(c.raw.rename(abs(from), abs(to))).await.map(|_| ()) }
}
