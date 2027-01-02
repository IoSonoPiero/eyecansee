//! The size and the date of one file (`Store::stamp`).

use super::Server;
use crate::source::stamp::{Listed, Stamp};
use crate::source::{Error, NOT_FOUND};

impl Server {
    /// `names`, each with the size and the date of that listing (`Store::listed`).
    pub(crate) async fn listed(&self, dir: &str) -> Result<Vec<Listed>, Error> {
        let listed = |(name, a): (String, russh_sftp::protocol::FileAttributes)| {
            let stamp = Stamp { size: a.size, modified: a.mtime.map(|t| t.to_string()).unwrap_or_default() };
            (name, a.file_type().is_dir(), stamp)
        };
        Ok(self.entries(dir).await?.into_iter().map(listed).collect())
    }

    pub(crate) async fn size_and_date(&self, path: &str) -> Result<(u64, String), Error> {
        let a = self.stat(path).await?;
        Ok((a.size.unwrap_or(0), a.mtime.map(|t| t.to_string()).unwrap_or_default()))
    }

    /// The item at `path`, itself and not what it leads to: `None`, nothing is there; `Some(None)`, no plain
    /// file, or one whose size the server does not tell; otherwise its size and date.
    pub(crate) async fn item(&self, path: &str) -> Result<Option<Option<(u64, String)>>, Error> {
        match self.lstat(path).await {
            Ok(a) => Ok(Some(a.size.filter(|_| a.file_type().is_file()).map(|size| (size, a.mtime.map(|t| t.to_string()).unwrap_or_default())))),
            Err((NOT_FOUND, _)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether it is connected now (a busy connection is).
    pub(crate) fn is_connected(&self) -> bool {
        self.conn.try_lock().map_or(true, |c| c.as_ref().is_some_and(|c| !c.handle.is_closed()))
    }
}
