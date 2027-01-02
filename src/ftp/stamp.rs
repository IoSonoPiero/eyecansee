//! The size and the date of one file (`Store::stamp`), without listing its folder.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;

use suppaftp::{FtpError, Status};

use super::listing::{Item, fact};
use super::{Conn, Server, abs, after, error, waited};
use crate::source::stamp::{Listed, Stamp};
use crate::source::{Error, SILENT, name, parent};

/// The dates (Unix seconds) of the items of the last `FOLDERS` folders listed, by name, the last
/// one in front.
#[derive(Default)]
pub(super) struct Dates(VecDeque<(String, HashMap<String, i64>)>);

const FOLDERS: usize = 8;

impl Server {
    /// The dates the listing of `dir` gave, in place of those it gave before.
    pub(super) fn saw_dates(&self, dir: &str, items: &[Item]) {
        let dates = items.iter().filter_map(|f| Some((f.name.clone(), f.seconds()?))).collect();
        let all = &mut self.dates.lock().unwrap().0;
        all.retain(|(d, _)| d != dir);
        all.push_front((dir.to_string(), dates));
        all.truncate(FOLDERS);
    }

    /// `names`, each with the size and the date of that listing (`Store::listed`).
    pub(crate) async fn listed(&self, dir: &str) -> Result<Vec<Listed>, Error> {
        let items = self.entries(dir).await?;
        self.saw_dates(dir, &items);
        let stamp = |f: &Item| Stamp { size: Some(f.size), modified: f.seconds().map(|s| s.to_string()).unwrap_or_default() };
        Ok(items.into_iter().map(|f| (f.name.clone(), f.dir, stamp(&f))).collect())
    }

    /// The date the grid shows of the file `path`, where one of the last listings had it.
    pub(crate) fn listed_date(&self, path: &str) -> Option<i64> {
        self.dates.lock().unwrap().0.iter().find(|(d, _)| *d == parent(path))?.1.get(name(path)).copied()
    }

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
