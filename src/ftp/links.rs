//! What a folder holds, each link with what it leads to: the listings. Split from `ftp.rs` on
//! 2027-01-02.

use super::Server;
use super::listing::Item;
use crate::source::{Error, Listing};

impl Server {
    /// Is this entry a folder? A symlink is followed.
    pub(super) async fn entry_is_dir(&self, path: &str, f: &Item) -> bool {
        if f.link { self.is_dir(path).await } else { f.dir }
    }

    /// The size of a file listed: of a link to a file the size of the file, asked (SIZE), not
    /// the length of the path the link holds, which the listing gives (a copy would be cut short).
    async fn file_size(&self, path: &str, f: &Item) -> u64 {
        if !f.link {
            return f.size;
        }
        self.size(path).await.unwrap_or_else(|e| {
            log!("ftp: size of the link {path:?} not known: {e:?}");
            f.size
        })
    }

    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        let (mut listing, mut links) = (Listing::default(), Vec::new());
        let items = self.entries(dir).await?;
        self.saw_dates(dir, &items);
        for f in items {
            let at = format!("{dir}{}", f.name);
            let is_dir = self.entry_is_dir(&at, &f).await;
            let size = if is_dir { f.size } else { self.file_size(&at, &f).await };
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
        known.retain(|l| l.strip_prefix(dir).is_none_or(|name| name.trim_end_matches('/').contains('/')));
        known.extend(links);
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
            let folder = self.entry_is_dir(&format!("{dir}{}", f.name), &f).await;
            kinds.push((f.name, folder));
        }
        Ok(kinds)
    }
}
