//! What a folder holds, each link with what it leads to: the listings and the walk. Split from
//! `sftp.rs` on 2026-12-30.

use std::sync::atomic::Ordering;

use russh_sftp::protocol::FileAttributes;

use super::{IN_FLIGHT, Server};
use crate::source::{Error, Listing};

/// An item of a folder: its name, its attributes, and what the server says of what it leads to (`led_to`).
type Led = (String, FileAttributes, Result<FileAttributes, Error>);

impl Server {
    /// The attributes `a` of the entry `path`, those of what it leads to for a symlink: asked, one
    /// request. The listing has those of the link itself, its size the few bytes of the path it
    /// holds (24/12, SPL). The error outside: the server has stopped (`answer`), and whoever asks stops
    /// too, with no waiting again for each link after it (audit 30/12 N48.d2).
    async fn led_to(&self, path: &str, a: &FileAttributes) -> Result<Result<FileAttributes, Error>, Error> {
        if a.file_type().is_symlink() { self.answer(path).await } else { Ok(Ok(a.clone())) }
    }

    /// The `entries` of `dir`, in their order, each with what it leads to (`led_to`): the links asked
    /// about `IN_FLIGHT` at a time (audit 30/12 N03.d1).
    fn led_all(&self, dir: &str, entries: Vec<(String, FileAttributes)>) -> impl futures_util::Stream<Item = Result<Led, Error>> {
        use futures_util::StreamExt;
        let ask = move |(name, a): (String, FileAttributes)| {
            let path = format!("{dir}{name}");
            async move {
                let real = self.led_to(&path, &a).await?;
                Ok((name, a, real))
            }
        };
        futures_util::stream::iter(entries).map(ask).buffered(IN_FLIGHT)
    }

    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        use futures_util::StreamExt;
        let mut listing = Listing::default();
        let mut entries = std::pin::pin!(self.led_all(dir, self.entries(dir).await?));
        while let Some(led) = entries.next().await {
            let (name, a, real) = led?;
            let is_dir = real.as_ref().is_ok_and(|r| r.file_type().is_dir());
            let path = format!("{dir}{name}{}", if is_dir { "/" } else { "" });
            let modified = a.mtime.map(|t| t.to_string()).unwrap_or_default();
            let size = real.map_or(a.size, |r| r.size).unwrap_or(0);
            // A trash that is a link is none (audit of 30/12, S30b.4).
            let linked = is_dir && name == crate::source::TRASH_DIR && a.file_type().is_symlink();
            listing.add(path, &name, is_dir, size, modified, !linked);
        }
        listing.sort();
        Ok(listing)
    }

    /// `names`, each with whether it is a folder (`Store::entries`); a link is followed.
    pub async fn kinds(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        use futures_util::TryStreamExt;
        let entries = self.led_all(dir, self.entries(dir).await?);
        entries.map_ok(|(n, _, real)| (n, real.is_ok_and(|r| r.file_type().is_dir()))).try_collect().await
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too
    /// (`transfer::place`), folders before what they contain: path and size (folders end in "/",
    /// size 0).
    /// A link to a folder is followed only when it leads out of every folder walked so far: one to
    /// the folder itself, to a folder above or to a folder inside is left out, so the same files
    /// do not come again and again (#183).
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        let mut found = Vec::new();
        let mut todo = vec![dir.to_string()];
        // The real paths of the folders walked from the top: the first one and each link followed.
        let mut roots = vec![self.real_path(dir).await?];
        while let Some(d) = todo.pop() {
            if p.cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            crate::source::too_deep(dir, &d)?;
            *p.current.lock().unwrap() = d.clone();
            for (name, a) in self.entries(&d).await? {
                let path = format!("{d}{name}");
                let real = match self.led_to(&path, &a).await? {
                    Ok(real) => real,
                    // Never copied by the size of the link: cut there without a word, and a move
                    // would then delete the link (24/12, SPL; on FTP `ftp::tree`).
                    Err(e) => {
                        log!("sftp: {path:?} left out of the walk, what it leads to not known: {e:?}");
                        p.failed.lock().unwrap().push((path, e));
                        continue;
                    }
                };
                if real.file_type().is_dir() {
                    if a.file_type().is_symlink() && !self.new_root(&path, &mut roots).await {
                        log!("sftp: {path:?} left out of the walk: a link to a folder walked anyway");
                        p.links_skipped.lock().unwrap().push(path.clone());
                        continue;
                    }
                    found.push((format!("{path}/"), 0));
                    todo.push(format!("{path}/"));
                } else {
                    if let Some(date) = real.mtime {
                        p.last.dated(&path, date.into());
                        p.dates.saw(&path, &date.to_string());
                    }
                    found.push((path, real.size.unwrap_or(0)));
                }
                p.found.fetch_add(1, Ordering::Relaxed);
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }

    /// Whether the link `path` leads out of every folder in `roots` and around none of them; if
    /// so, its real path joins them. A link that cannot be resolved is not followed.
    async fn new_root(&self, path: &str, roots: &mut Vec<String>) -> bool {
        let Ok(real) = self.real_path(path).await else { return false };
        if roots.iter().any(|r| within(&real, r) || within(r, &real)) {
            return false;
        }
        roots.push(real);
        true
    }
}

/// Whether the absolute path `path` is `folder` or lies below it.
pub(super) fn within(path: &str, folder: &str) -> bool {
    let (path, folder) = (path.trim_end_matches('/'), folder.trim_end_matches('/'));
    path == folder || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}
