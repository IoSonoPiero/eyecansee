//! The sidecar of a RAW photo (`sidecar`, #24) follows the photo when it is deleted, put back from
//! EyeCanSee's trash folder or renamed, as in Lightroom, darktable and digiKam: it is not shown
//! in the grid, and left behind it would be lost to the photo or describe another photo that
//! takes the name later. Copy and move take it along in `transfer`. A sidecar keeps its pattern
//! (`a.CR2.xmp` or `a.xmp`) under the photo's new name (`sidecar::renamed`), and a name is free
//! only when it is free for the photo and its sidecars together (`sidecar::free_pair`).

use std::collections::HashSet;

use crate::sidecar::{among, free_pair, renamed};
use crate::source::{Conflict, Deletion, Error, Store, TRASH_DIR, is_taken, name, parent, taken_as};

/// The sidecars that follow the photo `path`, as paths, among `names` (those of its folder): a
/// `foo.xmp` only if it is its own (`sidecar::is_its`, read from the file).
pub async fn following(op: &Store, path: &str, names: &HashSet<String>) -> Vec<String> {
    let dir = parent(path);
    let mut out = Vec::new();
    for side in among(name(path), names) {
        let full = format!("{dir}{side}");
        let its = match crate::sidecar::surely(path, &full) {
            Some(sure) => sure,
            None => match op.read(&full).await {
                Ok(x) => crate::sidecar::is_its(op, path, &full, &x, Some(names)).await,
                Err(_) => false,
            },
        };
        if its {
            out.push(full);
        }
    }
    out
}

/// The sidecars of `path` there are in its folder, with the folder's names: from `cache` if read
/// already (a deletion of many files reads each folder once), otherwise read now.
async fn of(op: &Store, path: &str, cache: &mut Folders) -> (Vec<String>, HashSet<String>) {
    if crate::sidecar::names(path).is_empty() {
        return (Vec::new(), HashSet::new());
    }
    let dir = parent(path);
    let names = match cache.get(&dir) {
        Some(names) => names.clone(),
        // A folder that could not be read is not kept as empty: the next file reads it again.
        None => match op.names(&dir).await {
            Ok(names) => cache.entry(dir).or_insert(names).clone(),
            Err(_) => HashSet::new(),
        },
    };
    (following(op, path, &names).await, names)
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
    let (sides, names) = of(op, path, cache).await;
    let r = if sides.is_empty() { op.delete(path, how).await } else { delete_with(op, path, how, &sides, names).await };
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

async fn delete_with(op: &Store, path: &str, how: Deletion, sides: &[String], names: HashSet<String>) -> Result<(), Error> {
    let own = name(path);
    let side_names = names_of(sides);
    if how != Deletion::TrashFolder {
        op.delete(path, how).await?;
        for s in sides {
            op.delete(s, how).await?;
        }
        return Ok(());
    }
    let trash = format!("{}{TRASH_DIR}/", parent(path));
    let mut taken = op.trash_names(&trash).await?;
    // On a phone an item is renamed in its folder before it moves (`to_trash_folder`).
    if let Store::Mtp(_) = op {
        taken.extend(names.into_iter().filter(|n| n != own && !side_names.contains(n)));
    }
    // A name with other capitals is taken: `to_trash_folder` would give the photo another name.
    let chosen = free_pair(|n| is_taken(&taken, n), own, &side_names);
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
    let (sides, in_trash) = of(op, path, run).await;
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
    let target = match free_pair(|n| is_taken(&taken, n), own, &side_names) {
        free if free == own => own.to_string(),
        _ if conflict == Conflict::Ask => return Err(("error-exists", there(&taken, own, &side_names))),
        // Each item in the way goes by its name as it is there, and the photo takes its name
        // ("R.CR2" for "r.CR2"), as a paste does (#434).
        _ if conflict == Conflict::Replace => {
            for n in std::iter::once(own.to_string()).chain(side_names.iter().map(|s| renamed(own, s, own))) {
                if let Some(t) = taken_as(&taken, &n) {
                    op.delete(&format!("{dest}{t}"), Deletion::Permanent).await?;
                }
            }
            taken_as(&taken, own).unwrap_or(own).to_string()
        }
        _ => {
            let mut all = taken;
            all.extend(in_trash.into_iter().filter(|n| n != own && !side_names.contains(n)));
            free_pair(|n| is_taken(&all, n), own, &side_names)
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
    if free_pair(|n| is_taken(known, n), own, side_names) != own {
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
        Store::Dal(dal) => matches!(dal.exists(path).await, Ok(false)),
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
    let (sides, names) = of(op, path, &mut Folders::new()).await;
    let (dir, own) = (parent(path), name(path));
    let mut names = if names.is_empty() { op.names(&dir).await? } else { names };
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
                let _ = op.rename(t, s).await;
            }
            let back = op.rename(&to, own).await;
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

    /// On a server: copied there and moved back with their photos, renamed, into the trash folder
    /// and back. `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test sidecars_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
    fn sidecars_live() {
        use crate::transfer::{Clip, Progress, run};
        let url = std::env::var("EYECANSEE_SFTP").expect("EYECANSEE_SFTP not set");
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
            op.create_dir(&dir).await.unwrap();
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
            op.delete(&dir, Deletion::Permanent).await.unwrap();
            println!("server: all as expected");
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
        let f = Folder::new("unread");
        f.put("d/a.CR2", "raw");
        f.put("d/a.CR2.xmp", "dt");
        f.put(&format!("d/{TRASH_DIR}/a.CR2"), "old raw");
        f.put(&format!("d/{TRASH_DIR}/a.CR2.xmp"), "old dt");
        let trash = f.root.join("d").join(TRASH_DIR);
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o300)).unwrap();
        let readable = std::fs::read_dir(&trash).is_ok();
        let r = (!readable).then(|| f.rt.block_on(delete(&f.op, "d/a.CR2", Deletion::TrashFolder, &mut Folders::new())));
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
        if let Some(r) = r {
            assert!(r.is_err(), "the trash taken for empty: {r:?}");
            assert_eq!(f.files(&format!("d/{TRASH_DIR}")), s(&[("a.CR2", "old raw"), ("a.CR2.xmp", "old dt")]));
        }
    }
}
