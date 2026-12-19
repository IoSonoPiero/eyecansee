//! What goes down the folders of a server: deleting a folder with everything inside it, and
//! `walk`, everything below a folder.
//!
//! A server may show a link to a folder as the folder itself, in MLSD and in LIST alike (ProFTPD
//! with `ShowSymlinks off`, 16/12, FTL). Going down it, a deletion deleted the files of the folder
//! it leads to, and a copy brought them, again and again for a link to a folder above. Such a link
//! is told without touching it where MLSD gives the `unique` facts (19/12, FCU, seen on ProFTPD
//! 1.3.8): the ".." of a folder reached through a link is the folder above the one it leads to,
//! not the folder it was listed in (`link_by_dots`); a link to the folder itself, to one above or
//! to one walked already has the `unique` of a folder seen; of a folder and a link to it side by
//! side, only the link has a `size` fact (`by_unique`). Where MLSD gives none of that, a deletion
//! tells a link by DELE (`dele_told`), as before.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use super::listing::{Dots, Item};
use super::{Conn, Server, abs, after, error, waited};
use crate::source::{Error, NOT_FOUND, parent};

/// A folder of a listing told by `unique` (`by_unique`): a link for sure, or one that cannot be
/// told from a link.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Told {
    Link,
    Unsure,
}

/// Whether the folder whose listing gave `dots`, found in the folder whose `unique` is `above`,
/// is a link to a folder: its ".." is not that folder. `None`: it cannot be told (no `unique`, no
/// ".." line, or `above` not known).
fn link_by_dots(dots: &Dots, above: Option<&str>) -> Option<bool> {
    Some(dots.above.as_deref()? != above?)
}

/// The folders of a listing (`items`) told by their `unique`: one with the `unique` of a folder of
/// `seen` (the folder listed, one above it, one walked already) is a link; of two or more with one
/// `unique` (a folder and links to it side by side), those with a `size` fact are links when one
/// alone has none, and every one of them is unsure otherwise. The others are not here.
fn by_unique<'a>(items: &'a [Item], seen: &HashSet<String>) -> HashMap<&'a str, Told> {
    let folders = || items.iter().filter(|f| f.dir && !f.link).filter_map(|f| Some((f, f.unique.as_deref()?)));
    // For each `unique`: how many folders have it, and how many of them have no `size` fact.
    let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for (f, u) in folders() {
        let c = counts.entry(u).or_default();
        c.0 += 1;
        c.1 += usize::from(!f.sized);
    }
    let mut told = HashMap::new();
    for (f, u) in folders() {
        let (all, bare) = counts[u];
        let t = match () {
            _ if seen.contains(u) => Told::Link,
            _ if all < 2 => continue,
            _ if bare == 1 && !f.sized => continue,
            _ if bare == 1 => Told::Link,
            _ => Told::Unsure,
        };
        told.insert(f.name.as_str(), t);
    }
    told
}

impl Server {
    /// Deletes a file, or a folder with everything inside it.
    pub async fn delete(&self, path: &str) -> Result<(), Error> {
        if !path.ends_with('/') {
            return with!(self, path, |c| c.s.rm(abs(path)).await);
        }
        self.delete_but(path, &[]).await.map(|_| ())
    }

    /// Deletes a folder with everything inside it but the items `kept` (paths as `walk` gives
    /// them: the links to folders a move left out, #183) and the folders that hold one; whether
    /// the folder went. A link to a folder the server shows as a folder: only the link goes.
    pub async fn delete_but(&self, path: &str, kept: &[String]) -> Result<bool, Error> {
        let above = self.unique(&parent(path)).await;
        self.delete_below(path, kept, above.as_deref(), None).await
    }

    /// `delete_but` of `path`, found in the folder whose `unique` is `above`; `told`: what its
    /// listing in that folder told (`by_unique`).
    async fn delete_below(&self, path: &str, kept: &[String], above: Option<&str>, told: Option<Told>) -> Result<bool, Error> {
        if told == Some(Told::Link) {
            // Not listed first: the folder it leads to may have gone already (`zsib` beside `sib`).
            return self.remove_link(path).await.map(|()| true);
        }
        let (items, dots) = self.entries_below(path).await?;
        let link = match told {
            Some(_) => None,
            None => link_by_dots(&dots, above),
        };
        let gone = match link {
            Some(true) => self.remove_link(path).await.map(|()| true)?,
            Some(false) => false,
            None => self.dele_told(path).await?,
        };
        if gone {
            return Ok(true);
        }
        let seen = dots.here.iter().cloned().collect();
        let told = by_unique(&items, &seen);
        let mut emptied = true;
        for f in &items {
            let child = format!("{path}{}", f.name);
            if kept.contains(&child) {
                emptied = false;
            } else if f.dir && !f.link {
                // A symlink is removed, never followed.
                let folder = format!("{child}/");
                let below = Box::pin(self.delete_below(&folder, kept, dots.here.as_deref(), told.get(f.name.as_str()).copied()));
                emptied &= below.await?;
            } else {
                with!(self, &child, |c| c.s.rm(abs(&child)).await)?;
            }
        }
        if emptied {
            self.remove_dir(path).await?;
        }
        Ok(emptied)
    }

    /// The link to a folder `dir`, shown as a folder, removed (DELE): what it leads to is not
    /// touched. A refusal stops here.
    async fn remove_link(&self, dir: &str) -> Result<(), Error> {
        log!("ftp: {dir:?} is a link, listed as a folder: removed, what it leads to not touched");
        with!(self, dir, |c| c.s.rm(abs(dir)).await)
    }

    /// `dir`, listed as a folder, removed if it is a link to a folder: whether it went, so it was
    /// one. Told by its listing (`link_by_dots`); where that cannot tell, by DELE (`dele_told`).
    pub(crate) async fn link_gone(&self, dir: &str) -> Result<bool, Error> {
        let above = self.unique(&parent(dir)).await;
        let (_, dots) = self.entries_below(dir).await?;
        match link_by_dots(&dots, above.as_deref()) {
            Some(true) => self.remove_link(dir).await.map(|()| true),
            Some(false) => Ok(false),
            None => self.dele_told(dir).await,
        }
    }

    /// `dir`, listed as a folder, deleted with DELE, where it goes anyway and its listing does not
    /// tell a link: whether it went, so it was a link. DELE takes a link away, never a folder
    /// ("550 Is a directory"): a folder refused so is one, to go down. Any other answer (no
    /// permission, the connection lost) stops here, before anything below it goes.
    async fn dele_told(&self, dir: &str) -> Result<bool, Error> {
        match with!(self, dir, |c| c.s.rm(abs(dir)).await) {
            Ok(()) => {
                log!("ftp: {dir:?} was a link, listed as a folder: removed, what it leads to not touched");
                Ok(true)
            }
            Err((NOT_FOUND, _)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The links to folders in `dir` that its listing shows as links (`dir` and their names, "/" at
    /// the end): where the move of a folder onto `dir` writes through one, it may lead into the
    /// folder moved (`transfer::originals`, FCU, 19/12).
    pub(crate) async fn folder_links(&self, dir: &str) -> Result<Vec<String>, Error> {
        let mut links = Vec::new();
        for f in self.entries(dir).await?.into_iter().filter(|f| f.link) {
            let path = format!("{dir}{}", f.name);
            if self.entry_is_dir(&path, &f).await {
                links.push(format!("{path}/"));
            }
        }
        Ok(links)
    }

    /// Removes an empty folder; the server refuses one that is not.
    pub async fn remove_dir(&self, path: &str) -> Result<(), Error> {
        with!(self, path, |c| c.s.rmdir(abs(path)).await)
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too
    /// (`transfer::place`), folders before what they contain: path and size (folders end in "/",
    /// size 0).
    /// A link to a folder is left out, not gone down (nor do `cp -r` and rsync): FTP cannot tell
    /// where it leads, and one to the folder itself or to a folder above brought the same files
    /// again and again (#183). So too one the server shows as a folder, where it can be told, and
    /// one that cannot be told from the folder it leads to (`by_unique`).
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        let mut found = Vec::new();
        // The `unique` of the folders walked.
        let mut seen = HashSet::new();
        // A folder to list, with the `unique` of the folder it was found in (`None`: `dir`).
        let mut todo: Vec<(String, Option<Option<String>>)> = vec![(dir.to_string(), None)];
        while let Some((d, above)) = todo.pop() {
            if p.cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            crate::source::too_deep(dir, &d)?;
            *p.current.lock().unwrap() = d.clone();
            let (items, dots) = self.entries_below(&d).await?;
            if let Some(above) = above {
                let walked = dots.here.as_ref().is_some_and(|h| seen.contains(h));
                if walked || link_by_dots(&dots, above.as_deref()) == Some(true) {
                    left_out(p, &d);
                    continue;
                }
                found.push((d.clone(), 0));
                p.found.fetch_add(1, Ordering::Relaxed);
            }
            seen.extend(dots.here.clone());
            let told = by_unique(&items, &seen);
            for f in &items {
                let path = format!("{d}{}", f.name);
                if self.entry_is_dir(&path, f).await {
                    if f.link || told.contains_key(f.name.as_str()) {
                        left_out(p, &path);
                    } else {
                        todo.push((format!("{path}/"), Some(dots.here.clone())));
                    }
                } else {
                    let size = self.file_size(&path, f).await;
                    found.push((path, size));
                    p.found.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }
}

/// The link to a folder `path` left out of a walk, named at the end (`Progress::links_skipped`).
fn left_out(p: &crate::transfer::Progress, path: &str) {
    let path = path.trim_end_matches('/');
    log!("ftp: {path:?} left out of the walk: a link to a folder");
    p.links_skipped.lock().unwrap().push(path.to_string());
}
