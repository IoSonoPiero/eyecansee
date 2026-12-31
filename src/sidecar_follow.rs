//! The sidecar of a RAW photo (`sidecar`, #24) follows the photo when it is deleted, put back from
//! EyeCanSee's trash folder or renamed, as in Lightroom, darktable and digiKam: it is not shown
//! in the grid, and left behind it would be lost to the photo or describe another photo that
//! takes the name later. Copy and move take it along in `transfer`. A sidecar keeps its pattern
//! (`a.CR2.xmp` or `a.xmp`) under the photo's new name (`sidecar::renamed`), and a name is free
//! only when it is free for the photo and its sidecars together (`sidecar::free_pair`).

use std::collections::{HashMap, HashSet};

use crate::sidecar::{among, free_pair, renamed};
use crate::trash::Count;
use crate::source::{Conflict, Deletion, Error, Store, TRASH_DIR, given_back, is_taken, name, parent, same_name, taken_as};

/// The sidecars that follow the photo `path`, as paths, among `names` (those of its folder): a
/// `foo.xmp` only if it is its own (`sidecar::is_its`, read from the file), and not one it
/// shares with another photo of its name (`sidecar::shared`, TD13), which stays for that one.
pub async fn following(op: &Store, path: &str, names: &HashSet<String>) -> Vec<String> {
    its_sidecars(op, path, names).await.into_iter().filter(|(_, shared)| !shared).map(|(p, _)| p).collect()
}

/// The sidecars of the photo `path` among `names` (`following`), those shared with another photo
/// too, each with whether it is (`sidecar::shared`): a copy takes them all.
pub async fn its_sidecars(op: &Store, path: &str, names: &HashSet<String>) -> Vec<(String, bool)> {
    found(op, path, names).await.into_iter().filter(|s| s.unread.is_none()).map(|s| (s.path, s.shared)).collect()
}

/// What `along` found.
#[derive(Debug, Default, PartialEq)]
pub struct Along {
    /// The sidecars that go with the photos.
    pub with: Vec<String>,
    /// Those that stay, being also of a photo not among them.
    pub stay: Vec<String>,
    /// Those that cannot be read, each with why: they may be of another photo.
    pub unread: Vec<(String, String)>,
}

/// The sidecars that go with `photos` when they leave their folders together (encrypted, D263), as
/// the deletion of one after the other takes them (`delete`): one shared by two photos goes with the
/// last of them, and stays when one of them does. One that cannot be read, which a deletion leaves
/// without a word, is told.
pub async fn along(op: &Store, photos: &[String]) -> Along {
    let mut folders = Folders::new();
    let (mut out, mut stay) = (Along::default(), std::collections::BTreeSet::new());
    for photo in photos.iter().filter(|p| !crate::sidecar::names(p).is_empty()) {
        let dir = parent(photo);
        if !folders.contains_key(&dir) {
            folders.insert(dir.clone(), op.names(&dir).await.unwrap_or_default());
        }
        let Some(names) = folders.get_mut(&dir) else { continue };
        for side in found(op, photo, names).await {
            if side.unread.is_none() && side.shared {
                stay.insert(side.path);
                continue;
            }
            names.remove(name(&side.path));
            stay.remove(&side.path);
            match side.unread {
                Some(why) => out.unread.push((side.path, why)),
                None => out.with.push(side.path),
            }
        }
        names.remove(name(photo));
    }
    out.stay = stay.into_iter().collect();
    out
}

/// A sidecar of a photo.
struct Side {
    path: String,
    /// Also of another photo (`sidecar::shared`).
    shared: bool,
    /// Why it cannot be read: whose it is goes by its name alone, as if it named no extension.
    unread: Option<String>,
}

/// The sidecars of the photo `path` among `names`, those that cannot be read too.
async fn found(op: &Store, path: &str, names: &HashSet<String>) -> Vec<Side> {
    let dir = parent(path);
    let mut out = Vec::new();
    for side in among(name(path), names) {
        let full = format!("{dir}{side}");
        if let Some(sure) = crate::sidecar::surely(path, &full) {
            if sure {
                out.push(Side { path: full, shared: false, unread: None });
            }
            continue;
        }
        let read = match op.size(&full).await {
            // Larger than any sidecar: not one, and not read to know it (audit L30.5).
            Ok(size) if size > crate::sidecar::MAX => continue,
            Ok(_) => op.read(&full).await,
            // An FTP server without SIZE (R16.1): read, no further than what tells that it is too large.
            Err(e) if matches!(op, Store::Ftp(_)) && e.0 == "error-detail" => match op.read_range(&full, 0, crate::sidecar::MAX + 1).await {
                Ok(xmp) if xmp.len() as u64 > crate::sidecar::MAX => continue,
                read => read,
            },
            Err(e) => Err(e),
        };
        let (xmp, unread) = match read {
            Ok(xmp) => (xmp, None),
            Err((_, why)) => (Default::default(), Some(why)),
        };
        if crate::sidecar::is_its(op, path, &full, &xmp, Some(names)).await {
            let shared = crate::sidecar::shared(path, &full, &xmp, names);
            out.push(Side { path: full, shared, unread });
        }
    }
    out
}

/// The sidecars of `path` there are in its folder, by the names of `cache` if read already (a deletion of many files
/// reads each folder once), otherwise read now, and kept there.
async fn of(op: &Store, path: &str, cache: &mut Folders) -> Vec<String> {
    if crate::sidecar::names(path).is_empty() {
        return Vec::new();
    }
    match names_near(op, path, cache).await {
        Some(names) => following(op, path, names).await,
        None => Vec::new(),
    }
}

/// The names in the folder of `path`, from `cache` if read already, never copied: a folder may have many, and they are
/// asked for each file. `None`: it could not be read; not kept as empty, the next file reads it again.
async fn names_near<'a>(op: &Store, path: &str, cache: &'a mut Folders) -> Option<&'a HashSet<String>> {
    let dir = parent(path);
    if !cache.contains_key(&dir) {
        cache.insert(dir.clone(), op.names(&dir).await.ok()?);
    }
    cache.get(&dir)
}

/// Whether there is something that may be a sidecar of `path`, also of another photo: it is not deleted together with
/// others (`Loader::delete_each`), but by `delete`. `cache`: as there.
pub async fn may_have(op: &Store, path: &str, cache: &mut Folders) -> bool {
    !crate::sidecar::names(path).is_empty() && names_near(op, path, cache).await.is_some_and(|names| !among(name(path), names).is_empty())
}

/// New names for the photos among the files `files` of the folder `dir` (names) and for their
/// sidecars, all going where `taken` are the names and `count` tells how long one can be (TD13): a photo whose name, or a sidecar's, is
/// taken there takes a new name with them (`free_pair`, "a (2).CR2" with "a (2).CR2.xmp"), free
/// of the other files too; two photos sharing a sidecar (`sidecar::shared`) take one together
/// ("a (2).CR2", "a (2).NEF", "a (2).xmp"). Each took a free name by itself before, "a.CR2.xmp"
/// becoming "a.CR2 (2).xmp", no longer the photo's. A sidecar is read only for a photo in the way
/// of something. The names given go into `taken`. By item: its new name; the others go their way.
pub(crate) async fn new_pair_names(op: &Store, (dir, count): (&str, Count), files: &HashSet<String>, taken: &mut HashSet<String>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut photos: Vec<&String> = files.iter().filter(|n| !among(n, files).is_empty()).collect();
    photos.sort();
    for photo in photos {
        let raws: Vec<&String> = crate::sidecar::photos_named(photo, files).filter(|r| *r != photo).collect();
        let mut near = std::iter::once(photo).chain(raws.iter().copied()).flat_map(|p| std::iter::once(p.clone()).chain(among(p, files)));
        if out.contains_key(photo) || !near.any(|n| is_taken(taken, &n)) {
            continue;
        }
        let group = group(op, dir, photo, &raws, files).await;
        let group: Vec<String> = group.into_iter().filter(|n| !out.contains_key(n)).collect();
        if group.is_empty() {
            continue;
        }
        let own = |n: &str| same_name(n, photo) || group.iter().any(|s| same_name(n, s));
        let chosen = free_pair(count, |n| is_taken(taken, n) || (!own(n) && is_taken(files, n)), photo, &group);
        for (item, new) in std::iter::once((photo.clone(), chosen.clone())).chain(group.iter().map(|s| (s.clone(), renamed(photo, s, &chosen)))) {
            taken.insert(new.clone());
            out.insert(item, new);
        }
    }
    out
}

/// What goes with the photo `photo` of `dir` (`new_pair_names`): its sidecars and, when it shares
/// one, the other photos of its name (`raws`) with theirs; names.
async fn group(op: &Store, dir: &str, photo: &str, raws: &[&String], files: &HashSet<String>) -> Vec<String> {
    let mine = its_sidecars(op, &format!("{dir}{photo}"), files).await;
    let shares = mine.iter().any(|(_, shared)| *shared);
    let mut out: Vec<String> = mine.into_iter().map(|(p, _)| name(&p).to_string()).collect();
    for raw in raws.iter().filter(|_| shares) {
        out.push(raw.to_string());
        for (p, _) in its_sidecars(op, &format!("{dir}{raw}"), files).await {
            if !out.iter().any(|n| n == name(&p)) {
                out.push(name(&p).to_string());
            }
        }
    }
    out
}

/// The names of the folders read, by folder.
pub type Folders = std::collections::HashMap<String, HashSet<String>>;

fn names_of(paths: &[String]) -> Vec<String> {
    paths.iter().map(|p| name(p).to_string()).collect()
}

/// Deletes `path` as `how` says, and its sidecars after it. Into a trash folder they go under
/// the same name pattern as the photo, "a (2).CR2" with "a (2).CR2.xmp" when "a.CR2" is there
/// already, so that Restore finds them together. `cache`: the folders read for the deletions
/// before, which it keeps up to date.
pub async fn delete(op: &Store, path: &str, how: Deletion, cache: &mut Folders) -> Result<(), Error> {
    let sides = of(op, path, cache).await;
    let r = if how == Deletion::TrashFolder && !matches!(op, Store::Mtp(_)) && !op.gvfs(path) {
        to_known_trash(op, path, &sides, cache).await
    } else if sides.is_empty() {
        op.delete(path, how).await
    } else {
        delete_with(op, path, how, &sides, cache.get(&parent(path))).await
    };
    // What went is not there for the next deletion, whatever stopped it.
    if let Some(left) = cache.get_mut(&parent(path)) {
        for p in std::iter::once(path).chain(sides.iter().map(String::as_str)) {
            if r.is_ok() || !op.exists(p).await {
                left.remove(name(p));
            }
        }
    }
    r
}

/// `path` and its sidecars `sides` moved into the trash folder of their folder (`delete`), whose names are read once and
/// kept in `cache`: read for each file, a trash that grows slowed a long deletion more and more. What may have come there
/// meanwhile is asked name by name (`surely_absent`); where that is a listing (FTP), or a name is not surely free, the
/// trash is read again. Not on a phone, which has its own way (`Store::to_trash_folder`), nor through gvfs.
async fn to_known_trash(op: &Store, path: &str, sides: &[String], cache: &mut Folders) -> Result<(), Error> {
    let (trash, own, side_names) = (format!("{}{TRASH_DIR}/", parent(path)), name(path), names_of(sides));
    op.trash_is_there(path, &trash).await?;
    let mut read = false;
    let moves: Vec<(&str, String)> = loop {
        if !cache.contains_key(&trash) {
            cache.insert(trash.clone(), op.trash_names(&trash).await?);
            read = true;
        }
        let taken = &cache[&trash];
        // A name with other capitals is taken too.
        let chosen = free_pair(op.count(), |n| is_taken(taken, n), own, &side_names);
        let with = sides.iter().zip(&side_names).map(|(s, n)| (s.as_str(), renamed(own, n, &chosen)));
        let moves: Vec<_> = std::iter::once((path, chosen.clone())).chain(with).collect();
        let mut free = true;
        for (_, new) in moves.iter().filter(|_| !read) {
            free = free && surely_absent(op, &format!("{trash}{new}")).await;
        }
        if free {
            break moves;
        }
        cache.remove(&trash);
    };
    for (from, new) in moves {
        if let Err(e) = op.move_into(from, &trash, &new).await {
            cache.remove(&trash);
            return Err(e);
        }
        if let Some(names) = cache.get_mut(&trash) {
            names.insert(new);
        }
    }
    Ok(())
}

/// `names`: those of the folder of `path`.
async fn delete_with(op: &Store, path: &str, how: Deletion, sides: &[String], names: Option<&HashSet<String>>) -> Result<(), Error> {
    let own = name(path);
    let side_names = names_of(sides);
    if how != Deletion::TrashFolder {
        op.delete(path, how).await?;
        // With the photo gone they follow it, also after Cancel.
        for s in sides {
            crate::trash::system::stopped_by(Default::default(), op.delete(s, how)).await?;
        }
        return Ok(());
    }
    let trash = format!("{}{TRASH_DIR}/", parent(path));
    let mut taken = op.trash_names(&trash).await?;
    // On a phone an item is renamed in its folder before it moves (`to_trash_folder`).
    if let Store::Mtp(_) = op {
        taken.extend(names.into_iter().flatten().filter(|n| *n != own && !side_names.contains(n)).cloned());
    }
    // A name with other capitals is taken: `to_trash_folder` would give the photo another name.
    let chosen = free_pair(op.count(), |n| is_taken(&taken, n), own, &side_names);
    op.to_trash_folder(path, &chosen).await?;
    for (s, n) in sides.iter().zip(&side_names) {
        op.to_trash_folder(s, &renamed(own, n, &chosen)).await?;
    }
    Ok(())
}

/// Puts `path` back from a trash folder (`Store::restore`), its sidecars in the trash with it,
/// under the name pattern the photo gets there. A conflict counts for the photo and its sidecars
/// together: Replace replaces them all, Keep both gives them all the same new name.
///
/// `run`: the folders read for the items of the same Restore all before it, kept up to date
/// (`Loader::restore`). Read for each item, the trash and the folder it goes back to were two
/// listings for each photo, 600 for 300 photos on a phone (audit 28/11, R8). The trash is read
/// once: only EyeCanSee writes in it, and a deletion empties `run`. The folder it goes back to is
/// read for each item, as before, unless a name the items before left free is free on the disk
/// too (`free_on_disk`). After any error both are read again.
pub async fn restore(op: &Store, path: &str, conflict: Conflict, run: &mut Folders) -> Result<String, Error> {
    let r = restore_in(op, path, conflict, run).await;
    if r.is_err() || path.ends_with('/') {
        run.clear();
    }
    r
}

async fn restore_in(op: &Store, path: &str, conflict: Conflict, run: &mut Folders) -> Result<String, Error> {
    if crate::source::android_trashed(name(path)).is_some() {
        let to = op.restore(path, conflict).await?;
        moved(run, &[(path.to_string(), to.clone())]);
        return Ok(to);
    }
    let (dest, own) = crate::source::restore_place(path);
    let sides = of(op, path, run).await;
    let side_names = names_of(&sides);
    if let Some(known) = run.get(&dest)
        && !path.ends_with('/')
        && free_on_disk(op, &dest, own, &side_names, known).await
    {
        return move_back(op, path, (&dest, own), (&sides, &side_names), own, run).await;
    }
    let taken = op.names(&dest).await?;
    run.insert(dest.clone(), taken.clone());
    if sides.is_empty() {
        let to = op.restore_among(path, conflict, taken).await?;
        moved(run, &[(path.to_string(), to.clone())]);
        return Ok(to);
    }
    // A name with other capitals is taken: where it is the same file the move replaced it.
    let target = match free_pair(op.count(), |n| is_taken(&taken, n), own, &side_names) {
        free if free == own => own.to_string(),
        _ if conflict == Conflict::Ask => return Err(("error-exists", there(&taken, own, &side_names))),
        _ if conflict == Conflict::Replace => return replaced(op, path, (&dest, own), (&sides, &side_names), &taken, run).await,
        _ => {
            let mut all = taken;
            all.extend(run.get(&parent(path)).into_iter().flatten().filter(|n| *n != own && !side_names.contains(n)).cloned());
            free_pair(op.count(), |n| is_taken(&all, n), own, &side_names)
        }
    };
    move_back(op, path, (&dest, own), (&sides, &side_names), &target, run).await
}

/// The item in the way of the photo `own` or of its sidecars, by its name as it is there, for the
/// question: the photo's first, else the first sidecar's ("R.CR2.XMP" for "r.CR2.xmp").
fn there(taken: &HashSet<String>, own: &str, side_names: &[String]) -> String {
    let mut names = std::iter::once(own.to_string()).chain(side_names.iter().map(|s| renamed(own, s, own)));
    names.find_map(|n| taken_as(taken, &n).map(str::to_string)).unwrap_or_else(|| own.to_string())
}

/// The photo and its sidecars put back in place of what is in the way among `taken`, the names of
/// `dest` (`restore_over`). Each item in the way goes by its name as it is there, and the photo
/// takes its name ("R.CR2" for "r.CR2"), as a paste does (#434).
async fn replaced(op: &Store, path: &str, (dest, own): (&str, &str), (sides, side_names): (&[String], &[String]), taken: &HashSet<String>, run: &mut Folders) -> Result<String, Error> {
    let target = taken_as(taken, own).unwrap_or(own);
    let asked = std::iter::once(own.to_string()).chain(side_names.iter().flat_map(|s| [renamed(own, s, own), renamed(own, s, target)]));
    let mut in_way: Vec<String> = Vec::new();
    for there in asked.filter_map(|n| taken_as(taken, &n).map(|t| format!("{dest}{t}"))) {
        if !in_way.contains(&there) {
            in_way.push(there);
        }
    }
    let moves: Vec<(&str, String)> = std::iter::once((path, target.to_string())).chain(sides.iter().zip(side_names).map(|(s, n)| (s.as_str(), renamed(own, n, target)))).collect();
    let to = crate::restore_over::put(op, dest, in_way, &moves, taken).await?;
    let done: Vec<(String, String)> = moves.iter().zip(to).map(|((from, _), to)| (from.to_string(), to)).collect();
    moved(run, &done);
    Ok(done[0].1.clone())
}

/// The photo and its sidecars moved back into `dest` under `target`'s name pattern.
async fn move_back(op: &Store, path: &str, (dest, own): (&str, &str), (sides, side_names): (&[String], &[String]), target: &str, run: &mut Folders) -> Result<String, Error> {
    let to = op.move_into(path, dest, target).await?;
    let mut done = vec![(path.to_string(), to.clone())];
    for (s, n) in sides.iter().zip(side_names) {
        done.push((s.clone(), op.move_into(s, dest, &renamed(own, n, target)).await?));
    }
    moved(run, &done);
    Ok(to)
}

/// Whether the photo `own` and its sidecars are free in `dest`: not among the names `known` there
/// from the items before, nor on the disk, where a file may have arrived meanwhile and a move
/// replaces it (`Store::move_into`).
async fn free_on_disk(op: &Store, dest: &str, own: &str, side_names: &[String], known: &HashSet<String>) -> bool {
    #[cfg(test)]
    if AS_ON_A_PHONE.with(|p| p.get()) {
        return false;
    }
    if free_pair(op.count(), |n| is_taken(known, n), own, side_names) != own {
        return false;
    }
    for n in std::iter::once(own.to_string()).chain(side_names.iter().map(|s| renamed(own, s, own))) {
        if !surely_absent(op, &format!("{dest}{n}")).await {
            return false;
        }
    }
    true
}

/// Whether the disk says nothing is at `path`, asked where that is not a listing: on this
/// computer and on an SFTP server. An error is not "nothing" (before, the folder's listing
/// stopped the item). On a phone and on FTP asking is a listing (`Phone::exists`,
/// `ftp::Server::exists`), so there the folder is read for each item, as before.
async fn surely_absent(op: &Store, path: &str) -> bool {
    match op {
        Store::Dal(dal) => matches!(crate::source::dal_is_folder(dal, path).await, Err((crate::source::NOT_FOUND, _))),
        Store::Sftp(server) => server.absent(path).await,
        Store::Mtp(_) | Store::Ftp(_) => false,
    }
}

#[cfg(test)]
thread_local! {
    /// `free_on_disk` as on a phone or FTP, where asking a name is a listing: never.
    pub static AS_ON_A_PHONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The folders of `run` after the moves `done` (from, to): a name leaves one, another comes.
fn moved(run: &mut Folders, done: &[(String, String)]) {
    for (from, to) in done {
        if let Some(names) = run.get_mut(&parent(from)) {
            names.remove(name(from));
        }
        if let Some(names) = run.get_mut(&parent(to)) {
            names.insert(name(to).to_string());
        }
    }
}

/// Renames `path` to `new_name`, its sidecars with it. A new name taken by another item stops it
/// before anything is renamed, also with other capitals where the folder takes them for one name
/// or where that cannot be known (#434, `name_case::taken`); a sidecar's, with other capitals
/// anywhere. A sidecar that cannot be renamed puts back what was.
pub async fn rename(op: &Store, path: &str, new_name: &str) -> Result<String, Error> {
    let mut near = Folders::new();
    let sides = of(op, path, &mut near).await;
    let (dir, own) = (parent(path), name(path));
    let mut names = match near.remove(&dir) {
        Some(names) if !names.is_empty() => names,
        _ => op.names(&dir).await?,
    };
    let side_names = names_of(&sides);
    // A name with other capitals is taken, but not by the photo's own sidecars (a rename of the
    // capitals only).
    names.retain(|n| !side_names.contains(n));
    // The message names the item in the way as it is there ("b.jpg" for "B.JPG").
    let folds = crate::transfer::folds(op, &dir, Some(&names)).await;
    if let Some(t) = crate::name_case::taken(names.iter().map(String::as_str), new_name, Some(own), folds) {
        return Err(("error-exists", format!("{dir}{t}")));
    }
    if sides.is_empty() {
        return op.rename(path, new_name).await;
    }
    let targets: Vec<String> = side_names.iter().map(|s| renamed(own, s, new_name)).collect();
    // The message names the file in the way as it is there ("SKY.ARW.xmp" for "sky.ARW.xmp").
    if let Some(t) = targets.iter().find_map(|t| taken_as(&names, t)) {
        return Err(("error-exists", format!("{dir}{t}")));
    }
    let to = op.rename(path, new_name).await?;
    let mut done: Vec<(String, &str)> = Vec::new();
    for (s, t) in sides.iter().zip(&targets) {
        if name(s) == t {
            continue;
        }
        if let Err(e) = op.rename(s, t).await {
            for (t, s) in done.iter().rev() {
                let _ = given_back(op.rename(t, s)).await;
            }
            let back = given_back(op.rename(&to, own)).await;
            log!("rename {path:?}: sidecar {s:?} not renamed ({e:?}), put back: {back:?}");
            return Err(e);
        }
        done.push((format!("{dir}{t}"), name(s)));
    }
    Ok(to)
}

/// `paths` to restore all at once, without the sidecars of a photo among them: they go back with
/// it (`restore`).
pub fn without_sidecars(paths: Vec<String>) -> Vec<String> {
    let mut by_dir: std::collections::HashMap<String, HashSet<String>> = std::collections::HashMap::new();
    for p in &paths {
        by_dir.entry(parent(p)).or_default().insert(name(p).to_string());
    }
    let sides: HashSet<String> = paths.iter().flat_map(|p| among(name(p), &by_dir[&parent(p)]).into_iter().map(move |s| format!("{}{s}", parent(p)))).collect();
    paths.into_iter().filter(|p| !sides.contains(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder {
        root: std::path::PathBuf,
        op: Store,
        rt: tokio::runtime::Runtime,
    }

    impl Folder {
        fn new(tag: &str) -> Folder {
            let root = std::env::temp_dir().join(format!("eyecansee-follow-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("d")).unwrap();
            let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap());
            Folder { root, op, rt: tokio::runtime::Runtime::new().unwrap() }
        }

        fn put(&self, rel: &str, text: &str) {
            let p = self.root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        /// The files below `rel`, sorted, with their content.
        fn files(&self, rel: &str) -> Vec<(String, String)> {
            let mut out: Vec<(String, String)> = std::fs::read_dir(self.root.join(rel)).map_or_else(|_| Vec::new(), |d| d.flatten().filter(|e| e.path().is_file()).map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap())).collect());
            out.sort();
            out
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    const FOR_JPG: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" photoshop:SidecarForExtension="JPG"/></rdf:RDF></x:xmpmeta>"#;

    fn s(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    /// Into the trash folder and back: the sidecars follow under the photo's name pattern, also when
    /// the trash has a photo of that name already; a `foo.xmp` of the JPEG beside stays.
    #[test]
    fn deleted_and_restored() {
        let f = Folder::new("trash");
        f.put("d/a.CR2", "raw");
        f.put("d/a.CR2.xmp", "dt");
        f.put("d/a.JPG", "jpg");
        f.put("d/a.xmp", FOR_JPG);
        f.put(&format!("d/{TRASH_DIR}/a.CR2"), "old raw");
        f.rt.block_on(delete(&f.op, "d/a.CR2", Deletion::TrashFolder, &mut Folders::new())).unwrap();
        assert_eq!(f.files("d"), s(&[("a.JPG", "jpg"), ("a.xmp", FOR_JPG)]));
        assert_eq!(f.files(&format!("d/{TRASH_DIR}")), s(&[("a (2).CR2", "raw"), ("a (2).CR2.xmp", "dt"), ("a.CR2", "old raw")]));
        // A photo of its name in the trash came meanwhile: Ask says so, Keep both moves the pair to
        // a new name.
        f.put("d/a (2).CR2", "new raw");
        let trashed = format!("d/{TRASH_DIR}/a (2).CR2");
        assert_eq!(f.rt.block_on(restore(&f.op, &trashed, Conflict::Ask, &mut Folders::new())).unwrap_err().0, "error-exists");
        assert_eq!(f.rt.block_on(restore(&f.op, &trashed, Conflict::KeepBoth, &mut Folders::new())).unwrap(), "d/a (2) (2).CR2");
        assert_eq!(f.files("d"), s(&[("a (2) (2).CR2", "raw"), ("a (2) (2).CR2.xmp", "dt"), ("a (2).CR2", "new raw"), ("a.JPG", "jpg"), ("a.xmp", FOR_JPG)]));
        // Only its sidecar in the way: Replace replaces it, with the photo.
        f.rt.block_on(delete(&f.op, "d/a (2) (2).CR2", Deletion::TrashFolder, &mut Folders::new())).unwrap();
        f.put("d/a (2) (2).CR2.xmp", "stray");
        let trashed = format!("d/{TRASH_DIR}/a (2) (2).CR2");
        assert_eq!(f.rt.block_on(restore(&f.op, &trashed, Conflict::Ask, &mut Folders::new())).unwrap_err().0, "error-exists");
        f.rt.block_on(restore(&f.op, &trashed, Conflict::Replace, &mut Folders::new())).unwrap();
        assert_eq!(f.files("d")[..2], s(&[("a (2) (2).CR2", "raw"), ("a (2) (2).CR2.xmp", "dt")])[..]);
        assert_eq!(f.files(&format!("d/{TRASH_DIR}")), s(&[("a.CR2", "old raw")]));
    }

    /// Prova W5 (RN): a RAW photo put back next to the same name with other capitals is asked
    /// about, and the question names the photo that is there.
    #[test]
    fn a_taken_photo_is_told_as_it_is_there() {
        let f = Folder::new("restore-case");
        f.put("d/R.CR2", "there");
        f.put(&format!("d/{TRASH_DIR}/r.CR2"), "raw");
        f.put(&format!("d/{TRASH_DIR}/r.CR2.xmp"), "dt");
        let trashed = format!("d/{TRASH_DIR}/r.CR2");
        let r = f.rt.block_on(restore(&f.op, &trashed, Conflict::Ask, &mut Folders::new()));
        assert_eq!(r, Err(("error-exists", "R.CR2".to_string())));
    }

    /// Prova W5 (RN): only the sidecar's name taken, with other capitals: the question names the
    /// sidecar that is there, not the photo, which is not.
    #[test]
    fn a_taken_sidecar_is_told_as_it_is_there() {
        let f = Folder::new("restore-side-case");
        f.put("d/R.CR2.XMP", "stray");
        f.put(&format!("d/{TRASH_DIR}/r.CR2"), "raw");
        f.put(&format!("d/{TRASH_DIR}/r.CR2.xmp"), "dt");
        let trashed = format!("d/{TRASH_DIR}/r.CR2");
        let r = f.rt.block_on(restore(&f.op, &trashed, Conflict::Ask, &mut Folders::new()));
        assert_eq!(r, Err(("error-exists", "R.CR2.XMP".to_string())));
    }

    /// Deleted for good: the sidecars too; a photo without one as before.
    #[test]
    fn deleted_for_good() {
        let f = Folder::new("gone");
        f.put("d/a.NEF", "raw");
        f.put("d/a.NEF.xmp", "dt");
        f.put("d/a.xmp", "lr");
        f.put("d/b.NEF", "raw");
        f.put("d/c.jpg", "jpg");
        f.put("d/c.jpg.xmp", "dt of a jpg");
        f.put("d/e.png", "png");
        f.put("d/e.xmp", "digikam");
        // One reading of the folder for them all, kept up to date.
        let mut cache = Folders::new();
        for p in ["d/a.NEF", "d/b.NEF", "d/c.jpg", "d/e.png"] {
            f.rt.block_on(delete(&f.op, p, Deletion::Permanent, &mut cache)).unwrap();
        }
        assert!(f.files("d").is_empty(), "{:?}", f.files("d"));
        assert!(cache["d/"].is_empty(), "{cache:?}");
    }

    /// Many files into the trash folder: its names are read once, not for each; one that another program puts there
    /// meanwhile keeps its name. All made up.
    #[test]
    fn the_trash_is_read_once_for_many_files() {
        use crate::source::FOLDERS_READ;
        let f = Folder::new("trash-once");
        (0..100).for_each(|n| f.put(&format!("d/{n:03}.jpg"), "photo"));
        f.put("d/050.jpg.xmp", "dt");
        f.put(&format!("d/{TRASH_DIR}/000.jpg"), "there before");
        // The counts are of one thread.
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut cache = Folders::new();
        FOLDERS_READ.set(0);
        for n in 0..100 {
            if n == 50 {
                f.put(&format!("d/{TRASH_DIR}/050.jpg.xmp"), "put meanwhile");
            }
            rt.block_on(delete(&f.op, &format!("d/{n:03}.jpg"), Deletion::TrashFolder, &mut cache)).unwrap();
        }
        // The folder, the trash, and the trash again after what came.
        assert_eq!(FOLDERS_READ.get(), 3);
        assert!(f.files("d").is_empty(), "{:?}", f.files("d"));
        let held = f.files(&format!("d/{TRASH_DIR}"));
        assert_eq!(held.len(), 103);
        for (own, text) in [("000.jpg", "there before"), ("000 (2).jpg", "photo"), ("050.jpg.xmp", "put meanwhile"), ("050 (2).jpg", "photo"), ("050 (2).jpg.xmp", "dt"), ("099.jpg", "photo")] {
            assert!(held.contains(&(own.to_string(), text.to_string())), "{own}: {held:?}");
        }
    }

    /// The names of a folder read already are looked at where they are, not copied for each file.
    #[test]
    fn the_names_of_a_folder_are_not_copied_for_each_file() {
        let f = Folder::new("names-once");
        let mut cache = Folders::from([("d/".to_string(), (0..2000).map(|n| format!("made-up-{n:04}.jpg")).collect())]);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (sides, _, asked) = crate::test_alloc::peak_and_asked(|| rt.block_on(may_have(&f.op, "d/made-up-0001.jpg", &mut cache)));
        assert!(!sides && asked < 20_000, "{asked} bytes asked for");
    }

    /// Renamed with the photo, each sidecar in its pattern; a name taken by another file stops it
    /// before anything changes.
    #[test]
    fn renamed_together() {
        let f = Folder::new("rename");
        f.put("d/a.ARW", "raw");
        f.put("d/a.ARW.xmp", "dt");
        f.put("d/a.xmp", "lr");
        assert_eq!(f.rt.block_on(rename(&f.op, "d/a.ARW", "sea.ARW")).unwrap(), "d/sea.ARW");
        assert_eq!(f.files("d"), s(&[("sea.ARW", "raw"), ("sea.ARW.xmp", "dt"), ("sea.xmp", "lr")]));
        f.put("d/sky.xmp", "other");
        assert_eq!(f.rt.block_on(rename(&f.op, "d/sea.ARW", "sky.ARW")).unwrap_err().0, "error-exists");
        assert_eq!(f.files("d"), s(&[("sea.ARW", "raw"), ("sea.ARW.xmp", "dt"), ("sea.xmp", "lr"), ("sky.xmp", "other")]));
    }

    /// Audit 28/11, R8 (SC): into the trash folder, a photo of its name with other capitals there
    /// takes the name for the pair. `to_trash_folder` gives the photo "a (2).CR2" for "A.CR2" (on a
    /// disk that does not tell capitals apart it is the same name); its sidecar went in as
    /// "a.CR2.xmp", and Restore did not find them together.
    #[test]
    fn audit_sc_into_the_trash_a_name_with_other_capitals_is_taken() {
        let f = Folder::new("sc-trash");
        f.put("d/a.CR2", "raw");
        f.put("d/a.CR2.xmp", "dt");
        f.put(&format!("d/{TRASH_DIR}/A.CR2"), "old raw");
        f.rt.block_on(delete(&f.op, "d/a.CR2", Deletion::TrashFolder, &mut Folders::new())).unwrap();
        assert_eq!(f.files(&format!("d/{TRASH_DIR}")), s(&[("A.CR2", "old raw"), ("a (2).CR2", "raw"), ("a (2).CR2.xmp", "dt")]));
    }

    /// Audit 28/11, R8 (SC): the new name of a sidecar taken by another file with other capitals
    /// stops the rename before anything changes (on a disk that does not tell capitals apart the
    /// sidecar would replace it). A rename of the photo's capitals only still takes its sidecars.
    #[test]
    fn audit_sc_rename_a_sidecar_name_with_other_capitals_is_taken() {
        let f = Folder::new("sc-rename");
        f.put("d/sea.ARW", "raw");
        f.put("d/sea.ARW.xmp", "dt");
        assert_eq!(f.rt.block_on(rename(&f.op, "d/sea.ARW", "SEA.ARW")).unwrap(), "d/SEA.ARW");
        assert_eq!(f.files("d"), s(&[("SEA.ARW", "raw"), ("SEA.ARW.xmp", "dt")]));
        f.put("d/SKY.ARW.xmp", "other");
        let r = f.rt.block_on(rename(&f.op, "d/SEA.ARW", "sky.ARW"));
        // The message names the file that is there (prova W5, RN).
        assert_eq!(r, Err(("error-exists", "d/SKY.ARW.xmp".to_string())));
        assert_eq!(f.files("d"), s(&[("SEA.ARW", "raw"), ("SEA.ARW.xmp", "dt"), ("SKY.ARW.xmp", "other")]));
    }

    /// TD13 (Piero, 19/12): a `foo.xmp` naming no extension beside two RAW photos named `foo`
    /// counts for both. A folder with "a.CR2", "a.NEF" and their "a.xmp", made up for the tests.
    fn shared_xmp(tag: &str, dirs: &[&str]) -> Folder {
        let f = Folder::new(tag);
        for d in dirs {
            f.put(&format!("{d}/a.CR2"), "cr2");
            f.put(&format!("{d}/a.NEF"), "nef");
            f.put(&format!("{d}/a.xmp"), "<x:xmpmeta/>");
        }
        f
    }

    /// Pastes `paths` of `f` into `to` (`cut`: a move; `base`: the source's, another one for a
    /// move between devices), with the answers `choices`.
    fn paste(f: &Folder, paths: &[&str], to: &str, cut: bool, base: &str, choices: &[(&str, crate::transfer::Choice)]) {
        use crate::transfer::{Clip, Progress, run};
        let clip = Clip { op: f.op.clone(), base: base.into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
        let choices = choices.iter().map(|(p, c)| (p.to_string(), *c)).collect();
        std::fs::create_dir_all(f.root.join(to)).unwrap();
        f.rt.block_on(run(&clip, &f.op, "local-td13://", to, &choices, &Progress::default())).1.unwrap();
    }

    fn names(f: &Folder, rel: &str) -> Vec<String> {
        f.files(rel).into_iter().map(|(n, _)| n).collect()
    }

    /// A copy of one of the two takes a copy of the shared sidecar; a copy of both takes it once,
    /// with the first not left out by Skip; with Keep both it takes the new name of the first.
    #[test]
    fn td13_a_shared_sidecar_copied() {
        use crate::transfer::Choice;
        let f = shared_xmp("td13-copy", &["d"]);
        paste(&f, &["d/a.NEF"], "c1/", false, "local-td13://", &[]);
        assert_eq!(names(&f, "c1"), ["a.NEF", "a.xmp"]);
        paste(&f, &["d/a.CR2", "d/a.NEF"], "c2/", false, "local-td13://", &[]);
        assert_eq!(names(&f, "c2"), ["a.CR2", "a.NEF", "a.xmp"]);
        f.put("c3/a.CR2", "there");
        paste(&f, &["d/a.CR2", "d/a.NEF"], "c3/", false, "local-td13://", &[("d/a.CR2", Choice::Skip)]);
        assert_eq!(names(&f, "c3"), ["a.CR2", "a.NEF", "a.xmp"]);
        f.put("c4/a.CR2", "there");
        paste(&f, &["d/a.CR2", "d/a.NEF"], "c4/", false, "local-td13://", &[("d/a.CR2", Choice::KeepBoth)]);
        assert_eq!(names(&f, "c4"), ["a (2).CR2", "a (2).xmp", "a.CR2", "a.NEF"]);
        assert_eq!(names(&f, "d"), ["a.CR2", "a.NEF", "a.xmp"], "the originals stay");
    }

    /// Moving one of the two leaves the shared sidecar for the other, on the same device and to
    /// another one; moving both takes it along, but not when one of them is left out by Skip;
    /// with one RAW photo left it follows that one.
    #[test]
    fn td13_a_shared_sidecar_moved() {
        use crate::transfer::Choice;
        let f = shared_xmp("td13-move", &["d", "e", "g", "h"]);
        paste(&f, &["d/a.CR2"], "m1/", true, "local-td13://", &[]);
        assert_eq!((names(&f, "m1"), names(&f, "d")), (vec!["a.CR2".to_string()], vec!["a.NEF".to_string(), "a.xmp".to_string()]));
        paste(&f, &["d/a.NEF"], "m2/", true, "local-td13://", &[]);
        assert_eq!((names(&f, "m2"), names(&f, "d")), (vec!["a.NEF".to_string(), "a.xmp".to_string()], vec![]), "one RAW photo left: it follows");
        paste(&f, &["e/a.CR2"], "m3/", true, "elsewhere-td13://", &[]);
        assert_eq!((names(&f, "m3"), names(&f, "e")), (vec!["a.CR2".to_string()], vec!["a.NEF".to_string(), "a.xmp".to_string()]), "to another device");
        paste(&f, &["g/a.CR2", "g/a.NEF"], "m4/", true, "local-td13://", &[]);
        assert_eq!((names(&f, "m4"), names(&f, "g")), (vec!["a.CR2".to_string(), "a.NEF".to_string(), "a.xmp".to_string()], vec![]), "moved together");
        f.put("m5/a.CR2", "there");
        paste(&f, &["h/a.CR2", "h/a.NEF"], "m5/", true, "local-td13://", &[("h/a.CR2", Choice::Skip)]);
        assert_eq!((names(&f, "m5"), names(&f, "h")), (vec!["a.CR2".to_string(), "a.NEF".to_string()], vec!["a.CR2".to_string(), "a.xmp".to_string()]), "one left out by Skip");
    }

    /// Renaming one of the two leaves the shared sidecar for the other.
    #[test]
    fn td13_a_shared_sidecar_renamed() {
        let f = shared_xmp("td13-rename", &["d"]);
        assert_eq!(f.rt.block_on(rename(&f.op, "d/a.CR2", "b.CR2")).unwrap(), "d/b.CR2");
        assert_eq!(names(&f, "d"), ["a.NEF", "a.xmp", "b.CR2"]);
    }

    /// Deleting one of the two leaves the shared sidecar for the other; the last one takes it
    /// into the trash. Put back one at a time, it stays in the trash for the other, then follows
    /// the last.
    #[test]
    fn td13_a_shared_sidecar_deleted_and_restored() {
        let f = shared_xmp("td13-delete", &["d"]);
        let mut cache = Folders::new();
        f.rt.block_on(delete(&f.op, "d/a.CR2", Deletion::TrashFolder, &mut cache)).unwrap();
        assert_eq!(names(&f, "d"), ["a.NEF", "a.xmp"]);
        f.rt.block_on(delete(&f.op, "d/a.NEF", Deletion::TrashFolder, &mut cache)).unwrap();
        assert!(names(&f, "d").is_empty());
        let t = format!("d/{TRASH_DIR}");
        assert_eq!(names(&f, &t), ["a.CR2", "a.NEF", "a.xmp"]);
        let mut run = Folders::new();
        f.rt.block_on(restore(&f.op, &format!("{t}/a.CR2"), Conflict::Ask, &mut run)).unwrap();
        assert_eq!(names(&f, &t), ["a.NEF", "a.xmp"]);
        f.rt.block_on(restore(&f.op, &format!("{t}/a.NEF"), Conflict::Ask, &mut run)).unwrap();
        assert_eq!(names(&f, "d"), ["a.CR2", "a.NEF", "a.xmp"]);
    }

    /// D263: the sidecars encrypted with some photos are those a deletion of the same photos takes: the
    /// photo's own, a shared one with the last of its photos, that of a RAW photo not with the
    /// "a.JPG" beside it.
    #[test]
    fn along_as_a_deletion() {
        let jpeg = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><r xmlns:p="http://ns.adobe.com/photoshop/1.0/" p:SidecarForExtension="JPG"/></x:xmpmeta>"#;
        type Names = &'static [&'static str];
        let cases: [(Names, &str, Names, Names); 9] = [
            (&["a.CR2"], "", &["a.CR2"], &["a.xmp"]),
            (&["a.CR2", "a.CR2.xmp"], "", &["a.CR2"], &["a.CR2.xmp", "a.xmp"]),
            (&["a.CR2", "a.JPG"], "", &["a.CR2"], &["a.xmp"]),
            (&["a.CR2", "a.JPG"], "", &["a.JPG"], &[]),
            (&["a.CR2", "a.JPG"], "", &["a.JPG", "a.CR2"], &["a.xmp"]),
            (&["a.CR2", "a.JPG"], jpeg, &["a.CR2"], &[]),
            (&["a.CR2", "a.NEF"], "", &["a.CR2"], &[]),
            (&["a.CR2", "a.NEF"], "", &["a.CR2", "a.NEF"], &["a.xmp"]),
            (&["b.CR2"], "", &["b.CR2"], &[]),
        ];
        for (there, xmp, chosen, wanted) in cases {
            let f = Folder::new("d263");
            there.iter().for_each(|n| f.put(&format!("d/{n}"), "made up"));
            f.put("d/a.xmp", if xmp.is_empty() { "<x:xmpmeta/>" } else { xmp });
            let chosen: Vec<String> = chosen.iter().map(|n| format!("d/{n}")).collect();
            let Along { with, stay, unread } = f.rt.block_on(along(&f.op, &chosen));
            assert!(unread.is_empty());
            let mut with: Vec<String> = with.iter().map(|p| name(p).to_string()).collect();
            with.sort();
            // Said to stay: only one that is also of a photo left behind.
            let shared = there == ["a.CR2", "a.NEF"] && chosen.len() == 1;
            assert_eq!(stay, if shared { vec!["d/a.xmp"] } else { Vec::new() }, "{there:?}, {chosen:?}");
            assert_eq!(with, wanted, "{there:?}, {chosen:?}");
            let mut cache = Folders::new();
            chosen.iter().for_each(|p| f.rt.block_on(delete(&f.op, p, Deletion::Permanent, &mut cache)).unwrap());
            let left = names(&f, "d");
            assert!(with.iter().all(|n| !left.contains(n)) && left.contains(&"a.xmp".to_string()) == !with.contains(&"a.xmp".to_string()), "a deletion leaves {left:?}");
        }
    }

    /// One that cannot be read may be of the "a.JPG" there: it does not go with the RAW photo, and is
    /// told, once; a deletion leaves it, as before. "a.CR2.xmp" goes by its name.
    #[cfg(unix)]
    #[test]
    fn along_with_one_not_readable() {
        crate::test_skip::as_a_user();
        let f = Folder::new("d263-unread");
        for name in ["a.CR2", "a.NEF", "a.JPG", "a.xmp", "a.CR2.xmp"] {
            f.put(&format!("d/{name}"), "<x:xmpmeta/>");
        }
        let mode = |name: &str, mode| std::fs::set_permissions(f.root.join("d").join(name), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        mode("a.xmp", 0o000);
        mode("a.CR2.xmp", 0o000);
        for chosen in [&["d/a.CR2"][..], &["d/a.CR2", "d/a.NEF"], &["d/a.JPG", "d/a.CR2"]] {
            let found = f.rt.block_on(along(&f.op, &chosen.iter().map(|p| p.to_string()).collect::<Vec<_>>()));
            assert_eq!((found.with, found.stay), (vec!["d/a.CR2.xmp".to_string()], Vec::new()), "{chosen:?}");
            assert_eq!(found.unread.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["d/a.xmp"], "{chosen:?}");
        }
        for photo in ["d/a.NEF", "d/a.CR2"] {
            f.rt.block_on(delete(&f.op, photo, Deletion::Permanent, &mut Folders::new())).unwrap();
        }
        mode("a.xmp", 0o600);
        assert_eq!(names(&f, "d"), ["a.JPG", "a.xmp"]);
    }

    /// The same without RAW photos (Piero, 19/12): "a.jpg" and "a.png" share "a.xmp".
    #[test]
    fn td13_a_sidecar_shared_without_raw_photos() {
        let f = Folder::new("td13-noraw");
        f.put("d/a.jpg", "jpg");
        f.put("d/a.png", "png");
        f.put("d/a.xmp", "<x:xmpmeta/>");
        paste(&f, &["d/a.jpg", "d/a.png"], "c/", false, "local-td13://", &[]);
        assert_eq!(names(&f, "c"), ["a.jpg", "a.png", "a.xmp"]);
        paste(&f, &["d/a.jpg"], "m/", true, "local-td13://", &[]);
        assert_eq!((names(&f, "m"), names(&f, "d")), (vec!["a.jpg".to_string()], vec!["a.png".to_string(), "a.xmp".to_string()]));
        f.rt.block_on(delete(&f.op, "c/a.jpg", Deletion::TrashFolder, &mut Folders::new())).unwrap();
        assert_eq!(names(&f, "c"), ["a.png", "a.xmp"]);
    }

    /// On a server: copied there and moved back with their photos, renamed, into the trash folder
    /// and back. `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test sidecars_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
    fn sidecars_live() {
        use crate::transfer::{Clip, Progress, run};
        let url = crate::test_live::address("EYECANSEE_SFTP");
        let f = Folder::new("live");
        f.put("d/a.CR2", "raw");
        f.put("d/a.CR2.xmp", "dt");
        f.put("d/a.xmp", "lr");
        f.put("d/b.jpg", "jpg");
        f.put("d/b.jpg.xmp", "dk");
        std::fs::create_dir_all(f.root.join("e")).unwrap();
        f.rt.block_on(async {
            let server = crate::source::open(&url).unwrap();
            let op = &server.op;
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let dir = format!("{}eyecansee-xmp-{secs}/", server.dir);
            crate::test_live::in_a_folder(op, &dir, async {
                let names = |d: String| async move {
                    let mut v: Vec<String> = op.names(&d).await.unwrap_or_default().into_iter().collect();
                    v.sort();
                    v
                };
                let clip = Clip { op: f.op.clone(), base: "local-test://".into(), paths: vec!["d/a.CR2".into(), "d/b.jpg".into()], cut: false, text: String::new() };
                run(&clip, op, &server.base, &dir, &Default::default(), &Progress::default()).await.1.unwrap();
                assert_eq!(names(dir.clone()).await, ["a.CR2", "a.CR2.xmp", "a.xmp", "b.jpg", "b.jpg.xmp"]);
                rename(op, &format!("{dir}a.CR2"), "sea.CR2").await.unwrap();
                assert_eq!(names(dir.clone()).await, ["b.jpg", "b.jpg.xmp", "sea.CR2", "sea.CR2.xmp", "sea.xmp"]);
                // #434: the capitals only, with its sidecars, through a free name on the server.
                rename(op, &format!("{dir}sea.CR2"), "SEA.CR2").await.unwrap();
                assert_eq!(names(dir.clone()).await, ["SEA.CR2", "SEA.CR2.xmp", "SEA.xmp", "b.jpg", "b.jpg.xmp"]);
                rename(op, &format!("{dir}SEA.CR2"), "sea.CR2").await.unwrap();
                delete(op, &format!("{dir}sea.CR2"), Deletion::TrashFolder, &mut Folders::new()).await.unwrap();
                let trash = format!("{dir}{TRASH_DIR}/");
                assert_eq!(names(trash.clone()).await, ["sea.CR2", "sea.CR2.xmp", "sea.xmp"]);
                restore(op, &format!("{trash}sea.CR2"), Conflict::Ask, &mut Folders::new()).await.unwrap();
                assert_eq!(names(dir.clone()).await, [TRASH_DIR, "b.jpg", "b.jpg.xmp", "sea.CR2", "sea.CR2.xmp", "sea.xmp"]);
                let back = Clip { op: op.clone(), base: server.base.clone(), paths: vec![format!("{dir}b.jpg")], cut: true, text: String::new() };
                let (gone, r) = run(&back, &f.op, "local-test://", "e/", &Default::default(), &Progress::default()).await;
                r.unwrap();
                assert_eq!(gone, [format!("{dir}b.jpg")]);
                assert_eq!(f.files("e"), s(&[("b.jpg", "jpg"), ("b.jpg.xmp", "dk")]));
                assert_eq!(names(dir.clone()).await, [TRASH_DIR, "sea.CR2", "sea.CR2.xmp", "sea.xmp"]);
                println!("server: all as expected");
            })
            .await;
        });
    }

    /// #434 on this computer: onto the name of another item with other capitals ("B.JPG" where
    /// "b.jpg" is), refused where the disk takes them for one name (Windows), naming the item as
    /// it is there; where it surely tells them apart (a temporary folder of Linux) both names stay
    /// possible, as before (Piero, 11/12). The capitals of the item itself change everywhere.
    #[test]
    fn renamed_onto_a_name_with_other_capitals() {
        let f = Folder::new("rename-capitals");
        f.put("d/a.jpg", "a");
        f.put("d/b.jpg", "b");
        f.put("d/Album/x.jpg", "x");
        let r = |from: &str, to: &str| f.rt.block_on(rename(&f.op, from, to));
        assert_eq!(r("d/a.jpg", "A.JPG"), Ok("d/A.JPG".to_string()));
        assert_eq!(r("d/Album/", "ALBUM"), Ok("d/ALBUM/".to_string()));
        assert_eq!((f.files("d"), f.files("d/ALBUM")), (s(&[("A.JPG", "a"), ("b.jpg", "b")]), s(&[("x.jpg", "x")])));
        if cfg!(windows) {
            assert_eq!(r("d/A.JPG", "B.JPG"), Err(("error-exists", "d/b.jpg".to_string())));
            assert_eq!(r("d/A.JPG", "album"), Err(("error-exists", "d/ALBUM".to_string())));
        } else {
            assert_eq!(r("d/A.JPG", "B.JPG"), Ok("d/B.JPG".to_string()));
            assert_eq!(f.files("d"), s(&[("B.JPG", "a"), ("b.jpg", "b")]));
        }
    }

    /// #434 on an FTP server that does not tell capitals apart (`ftp::tests::fake`, `caps-ren`,
    /// whose RNTO replaces the file found with other capitals): "a.jpg" renamed "B.JPG" took the
    /// place of "b.jpg"; "a.jpg" renamed "A.JPG" found itself there and was lost. Now the first is
    /// refused and the second goes through a free name.
    #[test]
    fn renamed_on_an_ftp_server_that_ignores_capitals() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = || {
            let mut n = seen.names("caps-ren");
            n.sort();
            n
        };
        assert_eq!(rt.block_on(rename(&op, "caps-ren/a.jpg", "B.JPG")), Err(("error-exists", "caps-ren/b.jpg".to_string())));
        assert!(!seen.deleted("caps-ren", "b.jpg"), "b.jpg replaced");
        assert_eq!(rt.block_on(rename(&op, "caps-ren/a.jpg", "A.JPG")), Ok("caps-ren/A.JPG".to_string()));
        assert_eq!(names(), ["A.JPG", "b.jpg"]);
    }

    /// #434 (Piero, 11/12): a rename of the capitals only whose second step fails (`caps-stuck`,
    /// whose server refuses it) gives the item its name back: it never stays under the hidden name
    /// of the step.
    #[test]
    fn a_rename_of_the_capitals_that_fails_gives_the_name_back() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(rename(&op, "caps-stuck/a.jpg", "A.JPG"));
        assert!(r.is_err(), "{r:?}");
        assert_eq!(seen.names("caps-stuck"), ["a.jpg"]);
    }

    /// #434 (Piero, 11/12): a rename of the capitals only whose way back fails too
    /// (`caps-stuck-back`) leaves the item under the hidden name of the step; the error says so,
    /// with that name, which the folder shows.
    #[test]
    fn a_rename_of_the_capitals_left_under_the_hidden_name_says_it() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(rename(&op, "caps-stuck-back/a.jpg", "A.JPG"));
        let there = seen.names("caps-stuck-back");
        assert!(there.len() == 1 && there[0].starts_with(".eyecansee-rename-"), "{there:?}");
        let (id, detail) = r.expect_err("renamed");
        assert_eq!(id, "error-rename-left");
        for (lang, said) in [("en", format!("is now called \"{}\"", there[0])), ("it", format!("ora si chiama «{}»", there[0]))] {
            let text = crate::i18n::I18n::new(lang).error(id, &detail);
            assert!(text.contains(&said), "{lang}: {text}");
        }
    }

    /// Audit 15/12 F.1: the same for a folder (`caps-stuck-dir/album/`), on a server: the error
    /// said "the file is intact" of a folder.
    #[test]
    fn a_folder_left_under_the_hidden_name_is_said_a_folder() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(rename(&op, "caps-stuck-dir/album/", "ALBUM"));
        let there = seen.names("caps-stuck-dir");
        assert!(there.len() == 1 && there[0].starts_with(".eyecansee-rename-"), "{there:?}");
        let (id, detail) = r.expect_err("renamed");
        for (lang, said) in [("en", format!("the folder is intact and is now called \"{}\"", there[0])), ("it", format!("la cartella è intera e ora si chiama «{}»", there[0]))] {
            let text = crate::i18n::I18n::new(lang).error(id, &detail);
            assert!(text.contains(&said), "{lang}: {text}");
        }
    }

    /// #434 on a phone (mtp-rs's virtual phone, made of folders of this computer): "a.jpg"
    /// renamed "B.JPG" beside "b.jpg" went on (Android's storage takes them for one name
    /// [Inference]); now refused, and the capitals of the file itself still change.
    #[test]
    fn renamed_on_a_phone_onto_a_name_with_other_capitals() {
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let f = Folder::new("rename-capitals-phone");
        f.put("d/a.jpg", "a");
        f.put("d/b.jpg", "b");
        let serial = format!("eyecansee-test-rename-caps-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: f.root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (taken, own) = rt.block_on(async {
            let taken = rename(&op, "Internal storage/d/a.jpg", "B.JPG").await;
            (taken, rename(&op, "Internal storage/d/a.jpg", "A.JPG").await)
        });
        drop(op);
        drop(rt);
        unregister_virtual_device(device.location_id);
        assert_eq!(taken, Err(("error-exists", "Internal storage/d/b.jpg".to_string())));
        assert_eq!(own, Ok("Internal storage/d/A.JPG".to_string()));
        assert_eq!(f.files("d"), s(&[("A.JPG", "a"), ("b.jpg", "b")]));
    }

    /// #434: Replace, where the item there has the name with other capitals ("A.JPG" for "a.jpg"
    /// coming back), deleted "a.jpg", a name not there: where capitals count, both stayed (or the
    /// deletion failed). Now the item the question names goes, and the one back takes its name
    /// as it is there, as a paste does (#433); a photo with its sidecars too. Merge goes into the
    /// folder there, not a second one.
    #[test]
    fn replaced_onto_the_name_there() {
        let f = Folder::new("restore-replace-capitals");
        let t = format!("d/{TRASH_DIR}/");
        f.put("d/A.JPG", "there");
        f.put(&format!("{t}a.jpg"), "back");
        f.put("d/R.CR2", "old raw");
        f.put("d/R.CR2.XMP", "old dt");
        f.put(&format!("{t}r.CR2"), "raw");
        f.put(&format!("{t}r.CR2.xmp"), "dt");
        f.put("d/F/x.jpg", "x");
        f.put(&format!("{t}f/y.jpg"), "y");
        let back = |n: &str, c| f.rt.block_on(restore(&f.op, &format!("{t}{n}"), c, &mut Folders::new()));
        assert_eq!(back("a.jpg", Conflict::Ask), Err(("error-exists", "A.JPG".to_string())));
        assert_eq!(back("a.jpg", Conflict::Replace), Ok("d/A.JPG".to_string()));
        assert_eq!(back("r.CR2", Conflict::Replace), Ok("d/R.CR2".to_string()));
        assert_eq!(f.files("d"), s(&[("A.JPG", "back"), ("R.CR2", "raw"), ("R.CR2.xmp", "dt")]));
        assert_eq!(back("f/", Conflict::Merge), Ok("d/F/".to_string()));
        assert_eq!(f.files("d/F"), s(&[("x.jpg", "x"), ("y.jpg", "y")]));
        assert!(!f.root.join("d/f").exists() || cfg!(windows), "a second folder");
        assert!(f.files(&format!("d/{TRASH_DIR}")).is_empty());
    }

    #[test]
    fn restore_all_without_sidecars() {
        let t = format!("d/{TRASH_DIR}/");
        let all = ["a.CR2", "a.CR2.xmp", "a.xmp", "b.xmp", "c.jpg"].map(|n| format!("{t}{n}")).to_vec();
        assert_eq!(without_sidecars(all), ["a.CR2", "b.xmp", "c.jpg"].map(|n| format!("{t}{n}")));
    }

    /// Audit 2.23 (b): with its sidecars too, a trash folder that cannot be listed (Linux, no
    /// permission to read it, but to write into it) stops the deletion: the pair of the same name
    /// in the trash is not replaced.
    #[cfg(unix)]
    #[test]
    fn audit_2_23_trash_not_listed_is_not_empty() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let f = Folder::new("unread");
        f.put("d/a.CR2", "raw");
        f.put("d/a.CR2.xmp", "dt");
        f.put(&format!("d/{TRASH_DIR}/a.CR2"), "old raw");
        f.put(&format!("d/{TRASH_DIR}/a.CR2.xmp"), "old dt");
        let trash = f.root.join("d").join(TRASH_DIR);
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o300)).unwrap();
        let r = f.rt.block_on(delete(&f.op, "d/a.CR2", Deletion::TrashFolder, &mut Folders::new()));
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(r.is_err(), "the trash taken for empty: {r:?}");
        assert_eq!(f.files(&format!("d/{TRASH_DIR}")), s(&[("a.CR2", "old raw"), ("a.CR2.xmp", "old dt")]));
    }

    /// Audit L30.5: a `foo.xmp` larger than any sidecar is not one, and is not read to know it (a
    /// file of many GB filled the memory).
    #[test]
    fn a_file_too_large_is_not_read_as_a_sidecar() {
        let f = Folder::new("large");
        f.put("d/a.jpg", "jpg");
        // Sparse: it takes no room on the disk.
        std::fs::File::create(f.root.join("d/a.xmp")).unwrap().set_len(9 << 20).unwrap();
        let names = f.rt.block_on(f.op.names("d/")).unwrap();
        crate::source::BYTES_READ.with(|n| n.set(0));
        let found = f.rt.block_on(following(&f.op, "d/a.jpg", &names));
        assert_eq!((found, crate::source::BYTES_READ.with(std::cell::Cell::get)), (vec![], 0));
        let _ = std::fs::remove_dir_all(&f.root);
    }
}
