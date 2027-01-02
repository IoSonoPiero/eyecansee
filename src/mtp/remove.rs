//! The removal of a folder of a phone left empty (by a move, an emptied trash; 16/12, D18). MTP
//! has no "remove only if empty": `DeleteObject` takes a folder whole (Android; on Windows WPD is
//! asked to go down into it), so a photo that arrived after the folder was found empty (the
//! camera, another app) went with it. The folder now first steps aside under a hidden name that
//! keeps its own (`ASIDE` and its name), out of the way of what writes by its path; it is read
//! there and goes only if still empty, otherwise it takes its name back. Still open: something
//! that already holds the folder and writes into it between that reading and `DeleteObject`
//! [Unverified: not seen]. A folder left aside (the phone unplugged, EyeCanSee closed in
//! between) is put right at the next listing of its parent (`put_right`).

use super::{Error, NOT_FOUND, Phone};
use crate::source;

/// The start of the hidden name of a folder set aside to be removed; its own name follows.
const ASIDE: &str = ".EyeCanSee-removing-";

impl Phone {
    /// Removes the folder `dir` if it is empty, never what it holds (`Store::remove_empty_dir`).
    /// Under the lock every move into a trash of the phone takes (`to_trash_folder`), so nothing
    /// deleted meanwhile goes with it (audit 6/12, F.2). A phone that does not rename (or a name
    /// aside taken) has the folder looked into and deleted, as before.
    pub async fn remove_empty_dir(&self, dir: &str) -> Result<(), Error> {
        let _trash = self.trash_turn.lock().await;
        #[cfg(test)]
        source::removing();
        let name = source::name(dir);
        let aside = format!("{}{ASIDE}{name}/", source::parent(dir));
        match self.rename(dir, &format!("{ASIDE}{name}")).await {
            Ok(()) => {}
            Err(e) if e.0 == NOT_FOUND => return Err(e),
            Err(e) => {
                log!("phone {}: {dir:?} not set aside to be removed ({e:?}): looked into, then deleted", self.serial);
                if !self.names(dir).await?.is_empty() {
                    return Err(("error-detail", format!("{dir}: not empty")));
                }
                return self.delete(dir).await;
            }
        }
        if self.names(&aside).await?.is_empty() {
            return self.delete(&aside).await;
        }
        log!("phone {}: {dir:?} not empty once set aside: it stays", self.serial);
        self.put_back(&aside, name).await?;
        Err(("error-detail", format!("{dir}: not empty")))
    }

    /// The folder `aside`, or a hidden file (`tidy_parts`), at `name`, or at "name (2)"… if that is
    /// taken; whether it moved.
    pub(super) async fn put_back(&self, aside: &str, name: &str) -> Result<(), Error> {
        let taken = self.names(&source::parent(aside)).await?;
        let free = crate::trash::free_name_by(crate::trash::Count::Phone, |n| crate::trash::is_taken(&taken, n), name);
        self.rename(aside, &free).await.inspect_err(|e| log!("phone {}: {aside:?} stays aside: {e:?}", self.serial))
    }

    /// The folders of `dir` among `names` left aside by a removal broken off: deleted if empty,
    /// back at their names otherwise; whether any changed. Not while a removal or a move into a
    /// trash of this process is going on (a phone talks to one program at a time).
    pub(super) async fn put_right(&self, dir: &str, names: &[String]) -> bool {
        let aside: Vec<_> = names.iter().filter_map(|n| n.strip_prefix(ASIDE).filter(|own| !own.is_empty()).map(|own| (n, own))).collect();
        if aside.is_empty() {
            return false;
        }
        let Ok(_trash) = self.trash_turn.try_lock() else { return false };
        let mut changed = false;
        for (hidden, own) in aside {
            let path = format!("{dir}{hidden}/");
            let r = match self.names(&path).await {
                Ok(inside) if inside.is_empty() => self.delete(&path).await,
                Ok(_) => self.put_back(&path, own).await,
                Err(e) => Err(e),
            };
            log!("phone {}: {path:?} left aside by a removal broken off, put right: {r:?}", self.serial);
            changed |= r.is_ok();
        }
        changed
    }
}

/// The names of the folders among `found` (a listing's paths and handles) set aside to be removed.
pub(super) fn left_aside(found: &[(String, mtp_rs::mtp::ObjectHandle)]) -> Vec<String> {
    found.iter().filter(|(p, _)| p.ends_with('/')).map(|(p, _)| source::name(p)).filter(|n| n.starts_with(ASIDE)).map(String::from).collect()
}
