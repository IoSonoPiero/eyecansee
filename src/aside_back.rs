//! The items put aside for a new one that takes their place (`source::aside_name`) by a paste, a
//! move or a restore with Replace, and left there: the program closed halfway, or a deletion
//! refused. At the first listing of their folder (`Store::recover`) they are seen again (D328):
//! under their name when it is free, otherwise, the new item in its place already, under the free
//! one Keep both would give, "a (2).jpg", a photo with its sidecars ("a (2).CR2" and
//! "a (2).CR2.xmp"). Nothing is deleted by itself; up to 0.79.0 such a file stayed hidden for good,
//! or was deleted by the next paste over the same name.
//!
//! Not those of a job on its way: of this window (`SAVING`), of another one of this computer
//! (`save_lock::being_saved_at`), or of another computer on a server or a share of the network. A
//! job of this computer cut short is told there by the mark it left (`save_lock::cut_short`); what
//! has none waits until it has stayed as it is for a while (`Store::quiet`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Instant;

use crate::source::{self, Error, File, SAVING, Store, aside_name, free_name, is_taken, name, parent};

/// `originals` in groups that go together, a photo first and its sidecars after it.
fn groups(originals: impl IntoIterator<Item = String>) -> Vec<Vec<String>> {
    let mut left: HashSet<String> = originals.into_iter().collect();
    let mut own: Vec<String> = left.iter().cloned().collect();
    own.sort_by_cached_key(|n| (n.to_lowercase().ends_with(".xmp"), !crate::decode::is_raw(n), n.clone()));
    let mut all = Vec::new();
    for photo in own {
        if left.remove(&photo) {
            let sides = crate::sidecar::among(&photo, &left);
            left.retain(|n| !sides.contains(n));
            all.push([vec![photo], sides].concat());
        }
    }
    all
}

/// The names the items `group` (a photo first, its sidecars after it) take to be seen among
/// `names`: their own when all of them are free, otherwise free ones, together.
pub(crate) fn shown_as(names: &HashSet<String>, group: &[String]) -> Vec<String> {
    let Some((own, sides)) = group.split_first() else { return Vec::new() };
    let chosen = crate::sidecar::free_pair(|n| is_taken(names, n), own, sides);
    let sides = sides.iter().map(|s| crate::sidecar::renamed(own, s, &chosen));
    std::iter::once(chosen.clone()).chain(sides).collect()
}

/// What was left under the hidden name of `own`, which another item is about to step aside to:
/// its hidden name and the free one it is to be seen under, its sidecars left with it after it.
fn in_the_way(names: &HashSet<String>, own: &str) -> Vec<(String, String)> {
    let hidden: HashSet<String> = names.iter().filter(|n| source::leftover(n) && **n == aside_name(source::saved_image(n))).map(|n| source::saved_image(n).to_string()).collect();
    // Those of a photo already aside for this very job are not looked for from its sidecar.
    let group = groups(hidden).into_iter().find(|g| g[0] == own).unwrap_or_else(|| vec![own.to_string()]);
    let mut taken = names.clone();
    taken.insert(own.to_string());
    group.iter().map(|n| aside_name(n)).zip(shown_as(&taken, &group)).collect()
}

/// The item left as `aside_name(path)` seen again, that name free for the one at `path`
/// (`replace::aside`).
pub(crate) async fn make_way(op: &Store, path: &str) -> Result<(), Error> {
    let dir = parent(path);
    for (old, new) in in_the_way(&op.names(&dir).await?, name(path)) {
        let r = op.rename(&format!("{dir}{old}"), &new).await;
        log!("aside: {old:?}, left there before, now {new:?}: {r:?}");
        r?;
    }
    Ok(())
}

/// `make_way` for the file `real` of this computer (`replace::local::put_over` on Windows).
#[cfg(any(windows, test))]
pub(crate) fn make_way_here(real: &std::path::Path) -> std::io::Result<()> {
    let own = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = real.parent().unwrap_or(std::path::Path::new(""));
    if dir.join(aside_name(&own)).symlink_metadata().is_err() {
        return Ok(());
    }
    let names = std::fs::read_dir(dir)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    for (old, new) in in_the_way(&names, &own) {
        let r = std::fs::rename(dir.join(&old), dir.join(&new));
        log!("aside: {old:?}, left there before, now {new:?}: {r:?}");
        r?;
    }
    Ok(())
}

impl Store {
    /// The hidden items `asides` of `dir`, whose names are `names`, seen again (see the top): whether
    /// any was. `now` by this computer's clock.
    pub(crate) async fn asides_back(&self, dir: &str, asides: Vec<(String, &File)>, names: &HashSet<String>, now: Instant) -> bool {
        let mut names = names.clone();
        let files: BTreeMap<String, &File> = asides.into_iter().collect();
        let mut any = false;
        for group in groups(files.keys().cloned()) {
            let at = |n: &String| format!("{dir}{n}");
            if group.iter().any(|n| self.on_its_way(dir, &at(n))) {
                log!("aside: {group:?} of {dir:?} on their way: left");
                continue;
            }
            let new = if group.iter().any(|n| names.contains(n)) {
                // Each asked, to be remembered from now.
                let waiting: BTreeSet<&String> = group.iter().filter(|n| !self.quiet(files[*n], now)).collect();
                if !waiting.is_empty() && !group.iter().any(|n| crate::save_lock::cut_short(self, &at(n))) {
                    log!("aside: {waiting:?} of {dir:?} may be another computer's, on their way: left");
                    continue;
                }
                shown_as(&names, &group)
            } else {
                group.clone()
            };
            for (own, new) in group.iter().zip(new) {
                let mut r = self.rename(&files[own].path, &new).await.map(|_| new.clone());
                // Its own name with other capitals, where those do not count.
                if r.is_err() && new == *own && is_taken(&names, own) {
                    let free = free_name(&names, own);
                    r = self.rename(&files[own].path, &free).await.map(|_| free);
                }
                log!("aside: {:?} seen again: {r:?}", files[own].path);
                if let Ok(new) = r {
                    crate::save_lock::settled(self, &at(own));
                    names.insert(new);
                    any = true;
                }
            }
        }
        any
    }

    /// Whether the item aside of `path`, in `dir`, belongs to a job of this computer not over yet.
    fn on_its_way(&self, dir: &str, path: &str) -> bool {
        SAVING.lock().unwrap().contains(path) || crate::save_lock::being_saved_at(self, path) || crate::restore_over::still_left(self, dir, path)
    }
}

#[cfg(test)]
pub(crate) mod tests;
