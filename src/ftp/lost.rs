//! A command that changes something, sent on a connection of the pool that turned out broken: it
//! goes once more on a new one (`with!`), and may have been done already, its answer lost. The
//! second try then finds the item gone, and said "not found" for a deletion or a rename that was
//! made (24/12, as on SFTP: `sftp/lost.rs`). Here what the second try's "not found" means. At the
//! first try it is the error it always was. (A folder made twice is seen by `Server::create_dir`,
//! which asks whether it is there.)

use suppaftp::Status;

use super::{Conn, Server, abs, after, error, waited};
use crate::source::{Error, NOT_FOUND, name, parent};

impl Server {
    /// DELE of the file or link `path`, or RMD of the empty folder (`folder`). FTP says "not
    /// there" for a refusal too (a folder not empty): after a connection that broke it is the
    /// item gone, which is what was asked, only when the server says nothing is there (`gone`).
    pub(super) async fn remove(&self, path: &str, folder: bool) -> Result<(), Error> {
        let mut tries = 0;
        let r = with!(self, path, |c| {
            tries += 1;
            if folder { c.s.rmdir(abs(path)).await } else { c.s.rm(abs(path)).await }
        });
        match r {
            Err((NOT_FOUND, _)) if tries > 1 && self.gone(path, folder).await => {
                log!("ftp: a deletion found done at the second try, its answer lost: taken as done");
                Ok(())
            }
            r => r,
        }
    }

    /// Whether nothing is at `path`: the server says so of the item itself (a folder by CWD, a
    /// file by SIZE; an answer that does not come is not "nothing") and the listing of its folder
    /// does not show it (a link that leads nowhere has no size either).
    async fn gone(&self, path: &str, folder: bool) -> bool {
        let asked = if folder { self.check_dir(path).await } else { self.size(path).await.map(drop) };
        matches!(asked, Err((NOT_FOUND, _))) && self.names(&parent(path)).await.is_ok_and(|n| !n.contains(name(path)))
    }

    /// After a rename of `from` to `to`, a name the server said free just before, sent again on a
    /// new connection that found no `from`: whether it was made and its answer lost. Sure when
    /// `to` is there now and `from` is gone; anything less stays the error it was.
    pub(super) async fn renamed(&self, from: &str, to: &str) -> bool {
        let folder = from.ends_with('/');
        let there = if folder { self.is_dir(to).await } else { self.size(to).await.is_ok() };
        let made = there && self.gone(from, folder).await;
        if made {
            log!("ftp: a rename found done at the second try, its answer lost: taken as done");
        }
        made
    }

    /// What `rename_over` makes of its answer, `refused` with a status, after `tries` tries. A
    /// refusal on a second try, with `from` gone, is not taken as "this server does not rename
    /// over a file": the first try may have renamed, its answer lost, and `from` is not there to
    /// rename. It stays an error, "not found", and is not said done: what was at `to` before is
    /// not known here, so that `to` holds the new file now is likely, not sure. The caller tries
    /// no other way, which would move the new file aside as if it were the old one.
    pub(super) async fn refused_over(&self, from: &str, refused: Option<Status>, tries: u32) -> Result<Option<Status>, Error> {
        match refused {
            Some(Status::FileUnavailable) if tries > 1 && self.gone(from, false).await => {
                log!("ftp: a rename over a file not answered, nothing to rename at the second try: an error as before");
                Err((NOT_FOUND, from.to_string()))
            }
            refused => Ok(refused),
        }
    }
}
