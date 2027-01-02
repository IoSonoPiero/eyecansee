//! What a folder holds, each link with what it leads to: the listings. Split from `ftp.rs` on
//! 2027-01-02.

use std::collections::HashMap;

use suppaftp::{FtpError, Status};

use super::listing::Item;
use super::{Conn, Server, abs, after, error, stopped, waited};
use crate::source::{Error, Listing};

/// Whether `e` is the server's own no, not an answer that never came: 421 is a connection closing, as
/// for `broken`.
fn refused(e: &FtpError) -> bool {
    matches!(e, FtpError::UnexpectedResponse(r) if r.status != Status::NotAvailable)
}

/// Whether `path` is an item of the folder `dir`, not one further down.
fn directly_in(dir: &str, path: &str) -> bool {
    path.strip_prefix(dir).is_some_and(|name| !name.trim_end_matches('/').contains('/'))
}

impl Server {
    /// Whether `path` is a folder (CWD), a link followed. An error where no answer came, on a new
    /// connection neither, or none could be made: whoever asks stops too, and no link to a folder is
    /// taken for a file (audit 0.80.0 E.56, FTPCOL; on SFTP `Server::answer`).
    pub(super) async fn told_dir(&self, path: &str) -> Result<bool, Error> {
        with!(self, path, |c| match c.s.cwd(abs(path)).await {
            Err(e) if refused(&e) => Ok(false),
            r => r.map(|()| true),
        })
    }

    /// What the server answers of the size of `path` (SIZE), a no too, as an answer that is no number;
    /// the error outside as for `told_dir`.
    pub(super) async fn told_size(&self, path: &str) -> Result<Result<u64, Error>, Error> {
        with!(self, path, |c| match c.s.size(abs(path)).await {
            Err(e) if refused(&e) || matches!(e, FtpError::BadResponse) => Ok(Err(error(e, path, &self.label()))),
            r => r.map(|n| Ok(n as u64)),
        })
    }

    /// Is this entry a folder? A symlink is followed.
    pub(super) async fn entry_is_dir(&self, path: &str, f: &Item) -> Result<bool, Error> {
        if f.link { self.told_dir(path).await } else { Ok(f.dir) }
    }

    /// The size of a file listed: of a link to a file the size of the file, asked (SIZE), not
    /// the length of the path the link holds, which the listing gives (a copy would be cut short).
    async fn file_size(&self, path: &str, f: &Item) -> Result<u64, Error> {
        if !f.link {
            return Ok(f.size);
        }
        Ok(self.told_size(path).await?.unwrap_or_else(|e| {
            log!("ftp: size of the link {path:?} not known: {e:?}");
            f.size
        }))
    }

    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        let (mut listing, mut links) = (Listing::default(), Vec::new());
        let items = self.entries(dir).await?;
        self.saw_dates(dir, &items);
        for f in items {
            let at = format!("{dir}{}", f.name);
            let is_dir = self.entry_is_dir(&at, &f).await?;
            let size = if is_dir { f.size } else { self.file_size(&at, &f).await? };
            let path = format!("{at}{}", if is_dir { "/" } else { "" });
            let modified = f.seconds().map(|s| s.to_string()).unwrap_or_default();
            if f.link {
                links.push(path.clone());
            }
            // A trash that is a link is none (audit of 30/12, S30b.4).
            let linked = is_dir && f.link && f.name == crate::source::TRASH_DIR;
            listing.add(path, &f.name, is_dir, size, modified, !linked);
        }
        self.saw_links(dir, links);
        listing.sort();
        Ok(listing)
    }

    /// The links the listing of `dir` showed, in place of those it showed before.
    fn saw_links(&self, dir: &str, links: Vec<String>) {
        let mut known = self.links.lock().unwrap();
        known.retain(|l| !directly_in(dir, l));
        known.extend(links);
    }

    /// The paths that the listing of `dir` (`items`) gave to a link and to another item, in place of those
    /// it gave before: the name of one of the two was not read whole (LISTLN). Each with the name to be
    /// said (`stopped::odd_name`). Not the same name given twice to files alone: that path is theirs.
    pub(super) fn saw_twice(&self, dir: &str, items: &[Item]) {
        let mut named: HashMap<&str, Vec<&Item>> = HashMap::new();
        for f in items.iter().filter(|f| !f.sure) {
            named.entry(&f.name).or_default().push(f);
        }
        let mut twice = self.twice.lock().unwrap();
        twice.retain(|path, _| !directly_in(dir, path));
        for (name, same) in named.into_iter().filter(|(_, same)| same.len() > 1 && same.iter().any(|f| f.link)) {
            twice.insert(format!("{dir}{name}"), stopped::odd_name(same.into_iter()).unwrap_or_else(|| name.to_string()));
        }
    }

    /// Whether the folder or file `path` is a link, as the last listing of its folder showed:
    /// Duplicates does not go down it (16/12, FTL), as `walk` does not, nor takes a link to a file
    /// for a copy of it (23/12, FTPDUP).
    pub fn is_known_link(&self, path: &str) -> bool {
        self.links.lock().unwrap().contains(path)
    }

    /// `names`, each with whether it is a folder (`Store::entries`); a link is followed.
    pub async fn kinds(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        let mut kinds = Vec::new();
        for f in self.entries(dir).await? {
            let folder = self.entry_is_dir(&format!("{dir}{}", f.name), &f).await?;
            kinds.push((f.name, folder));
        }
        Ok(kinds)
    }
}
