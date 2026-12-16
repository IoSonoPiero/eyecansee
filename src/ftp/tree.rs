//! What goes down the folders of a server: deleting a folder with everything inside it, and
//! `walk`, everything below a folder.

use std::sync::atomic::Ordering;

use super::{Conn, Server, abs, after, error, waited};
use crate::source::{Error, NOT_FOUND};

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
    /// the folder went.
    pub async fn delete_but(&self, path: &str, kept: &[String]) -> Result<bool, Error> {
        if self.link_gone(path).await? {
            return Ok(true);
        }
        let mut emptied = true;
        for f in self.entries_below(path).await? {
            let child = format!("{path}{}", f.name);
            if kept.contains(&child) {
                emptied = false;
            } else if f.dir && !f.link {
                // A symlink is removed, never followed.
                emptied &= Box::pin(self.delete_but(&format!("{child}/"), kept)).await?;
            } else {
                with!(self, &child, |c| c.s.rm(abs(&child)).await)?;
            }
        }
        if emptied {
            self.remove_dir(path).await?;
        }
        Ok(emptied)
    }

    /// `dir`, listed as a folder, deleted with DELE, where it goes anyway: whether it went, so it
    /// was a link. A server may show a link to a folder as the folder itself, in MLSD and in LIST
    /// alike (ProFTPD with `ShowSymlinks off`, 16/12, FTL), and going down it deleted the files of
    /// the folder it leads to. DELE takes a link away, never a folder ("550 Is a directory"): a
    /// folder refused so is one, to go down. Any other answer (no permission, the connection
    /// lost) stops here, before anything below it goes.
    pub(crate) async fn link_gone(&self, dir: &str) -> Result<bool, Error> {
        match with!(self, dir, |c| c.s.rm(abs(dir)).await) {
            Ok(()) => {
                log!("ftp: {dir:?} was a link, listed as a folder: removed, what it leads to not touched");
                Ok(true)
            }
            Err((NOT_FOUND, _)) => Ok(false),
            Err(e) => Err(e),
        }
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
    /// again and again (#183).
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        let mut found = Vec::new();
        let mut todo = vec![dir.to_string()];
        while let Some(d) = todo.pop() {
            if p.cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            crate::source::too_deep(dir, &d)?;
            *p.current.lock().unwrap() = d.clone();
            for f in self.entries_below(&d).await? {
                let path = format!("{d}{}", f.name);
                if self.entry_is_dir(&path, &f).await {
                    if f.link {
                        log!("ftp: {path:?} left out of the walk: a link to a folder");
                        p.links_skipped.lock().unwrap().push(path.clone());
                        continue;
                    }
                    found.push((format!("{path}/"), 0));
                    todo.push(format!("{path}/"));
                } else {
                    let size = self.file_size(&path, &f).await;
                    found.push((path, size));
                }
                p.found.fetch_add(1, Ordering::Relaxed);
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }
}
