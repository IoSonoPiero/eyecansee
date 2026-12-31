//! The items put aside for a new one that takes their place (`source::aside_name`) by a paste, a
//! move or a restore with Replace, and left there: the program closed halfway, or a deletion
//! refused. At the first listing of their folder (`Store::recover`) they are seen again (D328):
//! under their name when it is free, otherwise, the new item in its place already, under the free
//! one Keep both would give, "a (2).jpg", a photo with its sidecars ("a (2).CR2" and
//! "a (2).CR2.xmp"). Nothing is deleted by itself; up to 0.79.0 such a file stayed hidden for good,
//! or was deleted by the next paste over the same name.
//!
//! Not those of a job on its way: of this window (`save_lock::saving_now`), of another one of this computer
//! (`save_lock::being_saved_at`), or of another computer on a server or a share of the network. A
//! job of this computer cut short is told there by the mark it left (`save_lock::cut_short`); what
//! has none waits until it has stayed as it is for a while (`Store::quiet`).
//!
//! The sidecars of a photo step aside with it, only while the new one takes its place (`Sides`):
//! closed by force then, they are seen again together. A sidecar beside the new photo is left
//! where it is: nothing tells any more whether it came with it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Instant;

use crate::source::{self, Error, File, Store, aside_name, is_taken, name, parent};
use crate::trash::Count;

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
/// `names`, counted as `count` says: their own when all of them are free, otherwise free ones, together.
pub(crate) fn shown_as(count: Count, names: &HashSet<String>, group: &[String]) -> Vec<String> {
    let Some((own, sides)) = group.split_first() else { return Vec::new() };
    let chosen = crate::sidecar::free_pair(count, |n| is_taken(names, n), own, sides);
    let sides = sides.iter().map(|s| crate::sidecar::renamed(own, s, &chosen));
    std::iter::once(chosen.clone()).chain(sides).collect()
}

/// What was left under the hidden name of `own`, which another item is about to step aside to:
/// its hidden name and the free one it is to be seen under, its sidecars left with it after it.
fn in_the_way(count: Count, names: &HashSet<String>, own: &str) -> Vec<(String, String)> {
    let mut hidden: HashSet<String> = names.iter().filter(|n| source::leftover(n) && **n == aside_name(source::saved_image(n))).map(|n| source::saved_image(n).to_string()).collect();
    // Names too long for their hidden one, which has only their beginning.
    hidden.extend(crate::sidecar::names(own).into_iter().chain([own.to_string()]).filter(|n| names.contains(&aside_name(n))));
    // Those of a photo already aside for this very job are not looked for from its sidecar.
    let group = groups(hidden).into_iter().find(|g| g[0] == own).unwrap_or_else(|| vec![own.to_string()]);
    let mut taken = names.clone();
    taken.insert(own.to_string());
    group.iter().map(|n| aside_name(n)).zip(shown_as(count, &taken, &group)).collect()
}

/// The item left as `aside_name(path)` seen again, that name free for the one at `path`
/// (`replace::aside`).
pub(crate) async fn make_way(op: &Store, path: &str) -> Result<(), Error> {
    let dir = parent(path);
    for (old, new) in in_the_way(op.count(), &op.names(&dir).await?, name(path)) {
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
    for (old, new) in in_the_way(Count::HERE, &names, &own) {
        let r = source::rename_patient(&dir.join(&old), &dir.join(&new));
        log!("aside: {old:?}, left there before, now {new:?}: {r:?}");
        r?;
    }
    Ok(())
}

tokio::task_local! {
    /// The names in the folders a paste replaces photos in, each read once (`Sides::of`).
    static FOLDERS: RefCell<HashMap<String, HashSet<String>>>;
}

/// The paste `job`, its folders read once for `Sides::of`.
pub(crate) async fn folders_once<T>(job: impl Future<Output = T>) -> T {
    FOLDERS.scope(RefCell::default(), job).await
}

/// The names of `dir`, read already by the paste on its way (`folders_once`).
pub(crate) fn folder_read(dir: &str, names: &HashSet<String>) {
    let _ = FOLDERS.try_with(|f| f.borrow_mut().insert(dir.to_string(), names.clone()));
}

/// The sidecars that are surely of the photo `path` alone, among `names`, those of its folder
/// (`sidecar_follow::following`): not an `a.xmp` where another photo is called `a` too, a JPEG
/// shot with its RAW included.
pub(crate) async fn sides_of(op: &Store, path: &str, names: &HashSet<String>) -> Vec<String> {
    let stem = |n: &str| n.rsplit_once('.').map_or(n, |(s, _)| s).to_string();
    let alone = !names.iter().any(|n| n != name(path) && stem(n) == stem(name(path)) && crate::decode::is_image(n));
    let mut sides = crate::sidecar_follow::following(op, path, names).await;
    sides.retain(|s| alone || crate::sidecar::surely(path, s) == Some(true));
    sides
}

/// The sidecars of a photo that another one replaces, aside for as long as the photo is.
#[derive(Default)]
pub(crate) struct Sides {
    paths: Vec<String>,
    /// `Store::recover`, at a listing meanwhile, would give them their names back.
    saving: Option<crate::save_lock::Saving>,
}

impl Sides {
    /// Those of the photo `path` (`sides_of`), still under their names. The folder is read for them only when it had a sidecar with a name
    /// for this photo as the paste first read it: one come since is not of the photo replaced.
    pub(crate) async fn of(op: &Store, path: &str) -> Sides {
        let (dir, own) = (parent(path), name(path));
        if crate::sidecar::names(own).is_empty() {
            return Sides::default();
        }
        let none = |names: &HashSet<String>| crate::sidecar::among(own, names).is_empty();
        if let Ok(Some(true)) = FOLDERS.try_with(|f| f.borrow().get(&dir).map(none)) {
            return Sides::default();
        }
        let Ok(names) = op.names(&dir).await else { return Sides::default() };
        let _ = FOLDERS.try_with(|f| f.borrow_mut().entry(dir).or_insert_with(|| names.clone()).len());
        if none(&names) {
            return Sides::default();
        }
        Sides { paths: sides_of(op, path, &names).await, saving: None }
    }

    /// Aside, after their photo: one that cannot stays where it is.
    pub(crate) async fn aside(&mut self, op: &Store) {
        if self.paths.is_empty() {
            return;
        }
        self.saving = Some(crate::save_lock::saving(op, self.paths.clone()));
        for path in std::mem::take(&mut self.paths) {
            let old = aside_name(&path);
            match crate::replace::aside(op, &path, &old).await {
                Ok(true) => self.paths.push(path),
                Ok(false) => {}
                Err(e) => {
                    log!("aside: {path:?} not aside with its photo: {e:?}");
                    op.left_aside(&old);
                }
            }
        }
    }

    /// Under their names again: their photo is gone, or has its own.
    pub(crate) async fn back(self, op: &Store) {
        for path in &self.paths {
            let old = aside_name(path);
            if let Err(e) = source::given_back(crate::replace::raw_rename(op, &old, path)).await {
                log!("aside: {path:?} still {old:?}, its name given back at the next listing: {e:?}");
                op.left_aside(&old);
            }
        }
    }

    /// `back`, unless their photo is still aside, as `old`: then they wait for the next listing
    /// with it, which shows them together.
    pub(crate) async fn back_or_with(self, op: &Store, old: &str) {
        if self.paths.is_empty() {
            return;
        }
        if !op.exists(old).await && !op.unlisted(old).await {
            return self.back(op).await;
        }
        log!("aside: {:?} stay with {old:?}", self.paths);
        op.left_aside(old);
        self.paths.iter().for_each(|p| op.left_aside(&aside_name(p)));
    }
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
            group.iter().for_each(|n| crate::save_lock::unsure(self, &at(n)));
            let mut new = if group.iter().any(|n| names.contains(n)) {
                // Each asked, to be remembered from now.
                let waiting: BTreeSet<&String> = group.iter().filter(|n| !self.quiet(files[*n], now)).collect();
                if !waiting.is_empty() && !group.iter().any(|n| crate::save_lock::cut_short(self, &at(n))) {
                    log!("aside: {waiting:?} of {dir:?} may be another computer's, on their way: left");
                    continue;
                }
                shown_as(self.count(), &names, &group)
            } else {
                group.clone()
            };
            // Longer than 255 bytes, which a phone may refuse after all: the longest name first, and
            // if that is refused all of them shorter.
            let mut shorter = new.iter().any(|n| !Count::Bytes.fits("", n)).then(|| shown_as(Count::Bytes, &names, &group));
            let mut order: Vec<usize> = (0..group.len()).collect();
            order.sort_by_key(|i| std::cmp::Reverse(if shorter.is_some() { new[*i].len() } else { 0 }));
            for i in order {
                let own = &group[i];
                let mut r = self.rename(&files[own].path, &new[i]).await.map(|_| new[i].clone());
                if let Some(short) = shorter.take().filter(|_| r.is_err()) {
                    new = short;
                    r = self.rename(&files[own].path, &new[i]).await.map(|_| new[i].clone());
                }
                // Its own name with other capitals, where those do not count.
                if r.is_err() && new[i] == *own && is_taken(&names, own) {
                    let free = self.free_name(&names, own);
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
        crate::save_lock::saving_now(self, path) || crate::save_lock::being_saved_at(self, path) || crate::restore_over::still_left(self, dir, path)
    }
}

#[cfg(test)]
pub(crate) mod tests;
