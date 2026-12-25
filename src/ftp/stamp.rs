//! The size and the date of one file (`Store::stamp`), without listing its folder.

use std::sync::atomic::Ordering;

use suppaftp::{FtpError, Status};

use super::listing::fact;
use super::{Conn, Server, abs, after, error, waited};
use crate::source::{Error, SILENT};

impl Server {
    /// The size and the date (`size_and_date`) MLST gives in one answer; `None` without
    /// both. An error only when nothing answers at all: SIZE would wait as long again.
    pub(crate) async fn facts(&self, path: &str) -> Result<Option<(u64, String)>, Error> {
        if self.no_mlst.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let line = match self.mlst(path).await {
            Err(e) if e.0 == SILENT => return Err(e),
            line => line.ok().flatten(),
        };
        let both = |line: String| Some((fact(&line, "size")?.parse().ok()?, fact(&line, "modify")?.to_string()));
        Ok(line.and_then(both))
    }

    /// One command (MLST), or SIZE and MDTM where the server has not that one. No size where it
    /// does not know SIZE either, no date where it gives none; an error when the file is not there.
    pub(crate) async fn size_and_date(&self, path: &str) -> Result<(Option<u64>, String), Error> {
        if !self.no_mlst.load(Ordering::Relaxed)
            && let Some(line) = self.mlst(path).await?
            && let Some(size) = fact(&line, "size").and_then(|s| s.parse().ok())
        {
            return Ok((Some(size), fact(&line, "modify").unwrap_or_default().to_string()));
        }
        let unknown = |r: &suppaftp::types::Response| matches!(r.status, Status::NotImplemented | Status::BadCommand);
        let size = with!(self, path, |c| match c.s.size(abs(path)).await {
            Ok(n) => Ok(Some(n as u64)),
            Err(FtpError::UnexpectedResponse(r)) if unknown(&r) => Ok(None),
            Err(FtpError::BadResponse) => Ok(None),
            Err(e) => Err(e),
        })?;
        let modified = with!(self, path, |c| match c.s.mdtm(abs(path)).await {
            Ok(date) => Ok(date.to_string()),
            Err(FtpError::UnexpectedResponse(_) | FtpError::BadResponse) => Ok(String::new()),
            Err(e) => Err(e),
        })?;
        Ok((size, modified))
    }
}
