//! A file of this computer that a paste replaces (Replace, in the window of a name already there;
//! a drop too) goes to the trash instead of being deleted for good, and Undo of the paste puts it
//! back (#377, Piero, 30/11). It goes as Delete sends a file of that place: to the system trash, or
//! to `.EyeCanSee-trash` in its folder where there is none (a USB stick on Windows). The new file
//! is whole under its hidden name first (#90), then the old one goes, then the new one takes the
//! name; a trash that refuses stops the paste of that file, the old one left as it was. Phones,
//! servers and gvfs have no trash: there the file is deleted for good, as before.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::file_undo::{Half, Why};
use crate::source::{Deletion, Error, Store, TRASH_DIR, name};
use crate::transfer::Progress;

/// What a paste does with a file of this computer it replaces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Replaced {
    /// Deleted for good, as up to 0.78.0: unless the app says otherwise (`Trash`), so that a test
    /// never sends anything to the trash of the user.
    #[default]
    Deleted,
    /// To the trash, as Delete sends a file of that place: the app's pastes.
    Trash,
    /// That way: the tests (`TrashFolder`, never the system trash).
    #[cfg(test)]
    Into(Deletion),
}

impl Replaced {
    /// How the file `path` of `to` goes when a paste replaces it; `None`: deleted for good (also
    /// on a phone, a server or through gvfs).
    pub fn how(self, to: &Store, path: &str) -> Option<Deletion> {
        to.local_file(path).filter(|_| !to.gvfs(path))?;
        let how = match self {
            Replaced::Deleted => return None,
            Replaced::Trash => to.deletion(path, false, crate::settings::RemoteDelete::default(), crate::recycle_bin::Check::Keep),
            #[cfg(test)]
            Replaced::Into(how) => how,
        };
        (how != Deletion::Permanent).then_some(how)
    }
}

/// Where a replaced file went, to come back from there.
#[derive(Clone, Debug, PartialEq)]
pub enum Away {
    /// The system trash: its place (its folder's links resolved, as the trash keeps it), its size,
    /// and the seconds (since 1970) between which it went.
    System { place: PathBuf, size: u64, from: i64, to: i64 },
    /// The `.EyeCanSee-trash` of its folder, as `held`, with its size and time of change.
    Folder { place: PathBuf, held: PathBuf, size: u64, modified: Option<SystemTime> },
}

impl Away {
    /// Where it was, and goes back to.
    pub fn place(&self) -> &Path {
        match self {
            Away::System { place, .. } | Away::Folder { place, .. } => place,
        }
    }
}

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// `file` as the trash writes its place: the links of its folder resolved, without the "\\?\" of
/// Windows (the Recycle Bin gives "C:\…").
pub(crate) fn as_kept(file: &Path) -> PathBuf {
    let (Some(dir), Some(own)) = (file.parent(), file.file_name()) else { return file.to_path_buf() };
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    PathBuf::from(&*crate::source::shown_path(&dir.to_string_lossy())).join(own)
}

/// The file (or link) `file` sent `how`: to the system trash, or to the `.EyeCanSee-trash` of its
/// folder under a free name. Refused: `fault::REPLACED_TRASH`, and the file stays where it is; its disk
/// unplugged is why, with `stick::GONE` (D459), and the paste goes on as with any other refusal.
pub fn put_away(file: &Path, how: Deletion) -> Result<Away, Error> {
    let own = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let failed = |e: &dyn std::fmt::Display| {
        let raw = e.to_string();
        log!("paste: {file:?} refused by the trash: {raw}");
        let why = if crate::stick::out(file, &raw) { crate::stick::GONE } else { &raw };
        (crate::fault::REPLACED_TRASH, format!("{own}\u{1}{why}"))
    };
    let meta = file.symlink_metadata().map_err(|e| failed(&e))?;
    if how == Deletion::TrashFolder {
        let trash = file.with_file_name(TRASH_DIR);
        // As `Store::to_trash_folder`.
        if trash.is_symlink() {
            return Err(failed(&std::io::Error::from_raw_os_error(if cfg!(windows) { 183 } else { 17 })));
        }
        crate::source::fat_names::create_dirs(&trash).map_err(|e| failed(&e))?;
        // Each name asked by itself: the trash grows, and it was read whole for each file of the paste. One that cannot be
        // asked, or taken meanwhile, is refused by the rename.
        let taken = |own: &str| trash.join(own).symlink_metadata().is_ok();
        let held = trash.join(crate::trash::free_name_by(crate::trash::Count::HERE, taken, &own));
        crate::source::rename_free(file, &held).map_err(|e| failed(&e))?;
        #[cfg(test)]
        crate::source::arrived::late(&file.join("away"));
        return Ok(Away::Folder { place: file.to_path_buf(), held, size: meta.len(), modified: meta.modified().ok() });
    }
    let (place, from) = (as_kept(file), now());
    crate::trash::system::delete(file).map_err(|e| failed(&e))?;
    log!("paste: {file:?}, replaced, sent to the trash");
    #[cfg(test)]
    crate::source::arrived::late(&file.join("away"));
    Ok(Away::System { place, size: meta.len(), from, to: now() })
}

/// The items of the system trash, read once for an undo, before anything of it goes there: the
/// copy undone may go there under the same place, in the same second, as the file it replaced.
#[derive(Default)]
pub struct Trash(Vec<::trash::TrashItem>);

impl Trash {
    /// Read only when one of `away` is in the system trash.
    pub fn read<'a>(mut away: impl Iterator<Item = &'a Away>) -> Trash {
        if !away.any(|a| matches!(a, Away::System { .. })) {
            return Trash::default();
        }
        Trash(::trash::os_limited::list().unwrap_or_else(|e| {
            log!("undo: the trash could not be read: {e}");
            Vec::new()
        }))
    }

    /// The item `away` became: at its place (capitals apart on Windows), gone between its times
    /// (a second either side, as the trash of Linux writes them), not of another size; the last.
    fn find(&self, away: &Away) -> Option<::trash::TrashItem> {
        let Away::System { place, size, from, to } = away else { return None };
        // A size the trash cannot tell does not count against it.
        let same_size = |i: &::trash::TrashItem| !matches!(::trash::os_limited::metadata(i).map(|m| m.size), Ok(::trash::TrashItemSize::Bytes(s)) if s != *size);
        self.0.iter().filter(|i| from_place(i, place) && (from - 1..=to + 1).contains(&i.time_deleted) && same_size(i)).max_by_key(|i| i.time_deleted).cloned()
    }
}

/// Whether the item `i` of the trash was at `place` (capitals apart on Windows).
fn from_place(i: &::trash::TrashItem, place: &Path) -> bool {
    let (was, place) = (i.original_path(), place.to_string_lossy());
    let was = was.to_string_lossy();
    let was = crate::source::shown_path(&was);
    if cfg!(windows) { was.to_lowercase() == place.to_lowercase() } else { Path::new(&*was) == Path::new(&*place) }
}

/// Where the trash of the system keeps the items that were at `file`, whenever they went there.
pub(crate) fn trashed_from(file: &Path) -> Vec<PathBuf> {
    let place = as_kept(file);
    let items = ::trash::os_limited::list().unwrap_or_else(|e| {
        log!("save: the trash could not be read: {e}");
        Vec::new()
    });
    items.iter().filter(|i| from_place(i, &place)).filter_map(|i| held_as(Path::new(&i.id))).collect()
}

/// On Windows an item of the trash is told by its own path there.
#[cfg(windows)]
fn held_as(id: &Path) -> Option<PathBuf> {
    Some(id.to_path_buf())
}

/// By its note, `info/<name>.trashinfo`, the item being `files/<name>`.
#[cfg(not(windows))]
fn held_as(id: &Path) -> Option<PathBuf> {
    Some(id.parent()?.with_file_name("files").join(id.file_stem()?))
}

/// Whether the file `away` is still in the trash as it went there.
pub(crate) fn there(away: &Away, trash: &Trash) -> bool {
    match away {
        Away::Folder { held, size, modified, .. } => held.symlink_metadata().is_ok_and(|m| m.len() == *size && m.modified().ok() == *modified),
        Away::System { .. } => trash.find(away).is_some(),
    }
}

/// The replaced file back at its place from the trash, never over another item: `Taken` when its
/// place has one, `Gone` when it is no longer in the trash as it went there.
pub fn bring_back(away: &Away, trash: &Trash) -> Result<(), Why> {
    bring_back_told(away, trash, &Default::default(), crate::source::rename_back_free)
}

/// `bring_back`, the hidden copy it makes from another disk told in `half` while it is made; `rename`:
/// out of the trash folder.
fn bring_back_told(away: &Away, trash: &Trash, half: &Half, rename: fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), Why> {
    if away.place().symlink_metadata().is_ok() {
        return Err(Why::Taken);
    }
    match away {
        Away::Folder { place, held, size, modified } => {
            let meta = held.symlink_metadata().map_err(|_| Why::Gone)?;
            if meta.len() != *size || meta.modified().ok() != *modified {
                return Err(Why::Gone);
            }
            #[cfg(test)]
            crate::source::arrived::late(&place.join("back"));
            rename(held, place).map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => Why::Taken,
                _ => Why::Failed(e.to_string()),
            })?;
            // The trash folder goes when nothing else is in it.
            if let Some(dir) = held.parent() {
                let _ = std::fs::remove_dir(dir);
            }
            Ok(())
        }
        Away::System { place, .. } => restore(trash.find(away).ok_or(Why::Gone)?, place, half),
    }
}

/// `item` to put back at `place`, the path of the file as the app has it (`as_kept`). The Recycle Bin says a
/// long one with "\\?\", and the call of the `trash` crate that opens its folder takes no such path ("the
/// parameter is incorrect", Windows 11, 23/12); the same place without it does (LUNANN).
#[cfg(any(windows, test))]
fn item_at(item: ::trash::TrashItem, place: &Path) -> ::trash::TrashItem {
    match (place.parent(), place.file_name()) {
        (Some(dir), Some(name)) => ::trash::TrashItem { original_parent: dir.into(), name: name.into(), ..item },
        _ => item,
    }
}

/// Windows puts back what its Recycle Bin has.
#[cfg(windows)]
fn restore(item: ::trash::TrashItem, place: &Path, _: &Half) -> Result<(), Why> {
    match ::trash::os_limited::restore_all([item_at(item, place)]) {
        Ok(()) => Ok(()),
        Err(::trash::Error::RestoreCollision { .. }) => Err(Why::Taken),
        Err(e) => Err(Why::Failed(e.to_string())),
    }
}

/// Tests: the trash is on another disk than the place of its items.
#[cfg(all(test, target_os = "linux"))]
pub(crate) static OTHER_DISK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The file or folder `item` back at `place`, then its note gone. Not by the `trash` crate (5.4.2), which
/// takes the place with an empty file and then renames the item onto it: killed between the two, an empty
/// photo stayed there, the real one in the trash; so did it where the trash is on another disk, as the
/// rename fails. Here the place is never had by something not whole (`file_undo::back_with`).
#[cfg(not(windows))]
fn restore(item: ::trash::TrashItem, place: &Path, half: &Half) -> Result<(), Why> {
    let note = Path::new(&item.id);
    let held = held_as(note).filter(|h| h.symlink_metadata().is_ok()).ok_or(Why::Gone)?;
    let rename = |from: &Path, to: &Path| {
        #[cfg(all(test, target_os = "linux"))]
        if OTHER_DISK.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(std::io::ErrorKind::CrossesDevices.into());
        }
        crate::source::rename_free(from, to)
    };
    // ponytail: a copy from another disk is not counted in the window of the undo, nor stopped by its
    // Cancel: "stays in the trash, what replaced it left as it is" would not be true of it.
    let u = crate::file_undo::Undoing { own: true, half: half.clone(), ..Default::default() };
    crate::file_undo::back_with(place, &held, &u, rename).map_err(|why| why.unwrap_or(Why::Failed(String::new())))?;
    // Something still there (it changed as it was copied) can only be found by its note.
    if held.symlink_metadata().is_err()
        && let Err(e) = crate::source::fat_names::remove(note)
    {
        log!("undo: {place:?} back from the trash, its note left there: {e}");
    }
    Ok(())
}

/// `bring_back` for an undo, off the async threads; `half`: its `Undoing::half`, for the log of a close
/// that does not wait (it said "no copy left halfway" with one there, 25/12).
pub async fn back_from_trash(away: &Away, trash: &Arc<Trash>, half: &Half) -> Result<(), Why> {
    let (away, trash, half) = (away.clone(), trash.clone(), half.clone());
    tokio::task::spawn_blocking(move || bring_back_told(&away, &trash, &half, crate::source::rename_free)).await.unwrap_or_else(|e| Err(Why::Failed(e.to_string())))
}

/// A replaced file whose new one could not take its name after all: back at once. When it does not
/// come back: `InTrash` if it is still in the trash (looked at again), otherwise `Gone`.
pub fn back_now(away: &Away) -> Result<(), Why> {
    let trash = || Trash::read(std::iter::once(away));
    let r = bring_back(away, &trash());
    log!("paste: {:?} back from the trash, the new file not in its place: {r:?}", away.place());
    r.map_err(|_| if there(away, &trash()) { Why::InTrash } else { Why::Gone })
}

/// `back_now`, the new file refused its name with the system's words `why`: the error that stops the
/// paste when the file replaced stays in the trash, nothing in its place (RIMSOS). `None`: it is back,
/// or no longer in the trash.
pub(crate) fn not_back(away: &Away, why: &str) -> Option<Error> {
    let own = away.place().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    (back_now(away) == Err(Why::InTrash)).then(|| (crate::fault::REPLACED_NOT_BACK, format!("{own}\u{1}{why}")))
}

/// What is at the place of a rename over a file (`renamed`).
enum Aside {
    /// Nothing to send (no file there, or a folder: merged, not renamed over).
    Nothing,
    /// The rename would go to another disk: not tried, the item is copied (`write_replacing` then).
    OtherDisk,
    Trashed(Away),
}

/// What `renamed` did.
#[derive(Debug, PartialEq)]
pub(crate) enum Renamed {
    Moved,
    /// Not moved: copied after (another disk, or the rename failed).
    Copy,
    /// Left where it is: the trash refused the file it would replace (`Progress::not_replaced`).
    Kept,
}

/// A move on the same device: `src` of `from` renamed `dest` (in `to_dir` of `to`); `there`: an
/// item is there, which a rename on this computer replaces. When the paste sends replaced files to
/// the trash (`Progress::replaced`) that file goes there first, and comes back if the rename fails;
/// across disks the rename is not tried. `Err`: also a phone gone, or answering nothing, meanwhile, and
/// a file that did not come back (`not_back`): the move stops, `src` where it was.
pub(crate) async fn renamed(from: &Store, src: &str, (to, to_dir, dest): (&Store, &str, &str), there: bool, p: &Progress) -> Result<Renamed, Error> {
    let aside = match p.replaced.how(to, dest).filter(|_| there) {
        Some(how) => match aside(from, src, to, dest, how).await {
            Err(e) if e.0 == crate::fault::REPLACED_TRASH => {
                p.not_replaced.lock().unwrap().push((src.to_string(), dest.to_string(), e));
                return Ok(Renamed::Kept);
            }
            r => r?,
        },
        None => Aside::Nothing,
    };
    let away = match aside {
        Aside::OtherDisk => return Ok(Renamed::Copy),
        Aside::Trashed(a) => Some(a),
        Aside::Nothing => None,
    };
    if let Err(e) = from.move_into(src, to_dir, name(dest)).await {
        // It went, but the disk did not write it (`fat_names`): nothing is left here to copy. Not
        // there any more before it was renamed (2), it is said by the copy.
        let at = |op: &Store, path| op.local_file(path).filter(|_| !op.gvfs(path)).map(|f| f.symlink_metadata().is_ok());
        if crate::fault::os_code(&e.1) != Some(2) && (at(from, src), at(to, dest)) == (Some(false), Some(true)) {
            return Err(e);
        }
        if let Some(a) = away {
            let why = e.1.clone();
            if let Ok(Some(e)) = tokio::task::spawn_blocking(move || not_back(&a, &why)).await {
                return Err(e);
            }
        }
        // With the phone gone or answering nothing the copy would only wait for it again (P267).
        return match crate::mtp::stops(&[from], &e).await {
            Some(gone) => Err(gone),
            None => Ok(Renamed::Copy),
        };
    }
    if let Some(a) = away {
        p.went(dest, a);
    }
    Ok(Renamed::Moved)
}

async fn aside(from: &Store, src: &str, to: &Store, dest: &str, how: Deletion) -> Result<Aside, Error> {
    let (Some(src), Some(dest)) = (from.local_file(src), to.local_file(dest)) else { return Ok(Aside::Nothing) };
    tokio::task::spawn_blocking(move || match dest.symlink_metadata() {
        Ok(m) if !m.is_dir() && !same_disk(&src, &dest) => Ok(Aside::OtherDisk),
        Ok(m) if !m.is_dir() => put_away(&dest, how).map(Aside::Trashed),
        _ => Ok(Aside::Nothing),
    })
    .await
    .map_err(|e| ("error-detail", e.to_string()))?
}

/// Whether a rename of `src` to `dest` stays on one disk: the same device on Linux; on Windows the
/// same drive (a disk mounted in a folder of another passes: its rename fails, and the file
/// replaced comes back from the trash at once).
#[cfg(unix)]
fn same_disk(src: &Path, dest: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &Path| p.symlink_metadata().map(|m| m.dev()).ok();
    dest.parent().is_some_and(|dir| dev(src).is_some() && dev(src) == dev(dir))
}

#[cfg(windows)]
fn same_disk(src: &Path, dest: &Path) -> bool {
    let drive = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
    drive(src).is_some() && drive(src) == drive(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LUNANN: the Recycle Bin says the folder of a file with a long path with "\\?\", which the call that
    /// puts it back refuses: it is given the place as the app has it. Made-up paths.
    #[test]
    fn put_back_at_a_place_without_its_prefix() {
        let item = ::trash::TrashItem { id: "made-up".into(), name: "x.jpg".into(), original_parent: r"\\?\C:\made-up".into(), time_deleted: 7 };
        let back = item_at(item, Path::new("made-up-folder/x.jpg"));
        assert_eq!((back.id, back.name, back.original_parent, back.time_deleted), ("made-up".into(), "x.jpg".into(), PathBuf::from("made-up-folder"), 7));
    }

    /// A file in the `.EyeCanSee-trash` of its folder comes back only to a free place: with an item
    /// there, `Taken` and it stays in the trash; once the place is free, back, and the trash goes.
    /// One changed in the trash, or gone from it: `Gone`.
    #[test]
    fn back_only_to_a_free_place() {
        let dir = std::env::temp_dir().join(format!("eyecansee-replaced-back-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("x.jpg");
        std::fs::write(&file, b"old").unwrap();
        let away = put_away(&file, Deletion::TrashFolder).unwrap();
        let none = Trash::default();
        std::fs::write(&file, b"another").unwrap();
        assert_eq!(bring_back(&away, &none), Err(Why::Taken));
        assert_eq!(std::fs::read(dir.join(TRASH_DIR).join("x.jpg")).unwrap(), b"old");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(bring_back(&away, &none), Ok(()));
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        assert!(!dir.join(TRASH_DIR).exists());
        // Changed in the trash (another size), then gone from it.
        let away = put_away(&file, Deletion::TrashFolder).unwrap();
        std::fs::write(dir.join(TRASH_DIR).join("x.jpg"), b"longer").unwrap();
        assert_eq!(bring_back(&away, &none), Err(Why::Gone));
        std::fs::remove_file(dir.join(TRASH_DIR).join("x.jpg")).unwrap();
        assert_eq!(bring_back(&away, &none), Err(Why::Gone));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that comes to the place just as the replaced one is brought back stays as it is, and the other in the trash.
    #[test]
    fn a_file_born_as_it_comes_back_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("eyecansee-replaced-born-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("x.jpg");
        for now in [true, false] {
            std::fs::write(&file, b"old").unwrap();
            let away = put_away(&file, Deletion::TrashFolder).unwrap();
            let born = file.clone();
            crate::source::arrived::LATE.lock().unwrap().push((file.join("back"), Box::new(move || std::fs::write(born, b"born").unwrap())));
            let back = if now { bring_back(&away, &Trash::default()) } else { tokio::runtime::Runtime::new().unwrap().block_on(back_from_trash(&away, &Arc::default(), &Half::default())) };
            assert_eq!((back, std::fs::read(&file).unwrap()), (Err(Why::Taken), b"born".to_vec()));
            assert_eq!(std::fs::read(dir.join(TRASH_DIR).join("x.jpg")).unwrap(), b"old");
            std::fs::remove_dir_all(dir.join(TRASH_DIR)).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The trash folder is not read for each file replaced: a name is asked by itself, so one that cannot be listed takes
    /// the file too, never over what is in it.
    #[cfg(unix)]
    #[test]
    fn the_trash_folder_is_not_listed_for_each_file() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-replaced-unlisted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join(TRASH_DIR);
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::write(trash.join("x.jpg"), "there before").unwrap();
        std::fs::write(dir.join("x.jpg"), "replaced").unwrap();
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o300)).unwrap();
        let away = put_away(&dir.join("x.jpg"), Deletion::TrashFolder);
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o700)).unwrap();
        let there = ["x.jpg", "x (2).jpg"].map(|own| std::fs::read_to_string(trash.join(own)).unwrap_or_default());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(away.is_ok(), "{away:?}");
        assert_eq!(there, ["there before", "replaced"]);
    }

    /// D459: a file to replace on a stick pulled out: the refusal is of the disk, in the list of the files
    /// not replaced and in Copy; one that is not there with the disk there is still that.
    #[test]
    fn a_file_to_replace_on_a_stick_pulled_out_says_the_disk() {
        for pulled in [true, false] {
            let dir = std::env::temp_dir().join(format!("eyecansee-replaced-stick-{pulled}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("stick")).unwrap();
            if pulled {
                crate::stick::pretend::pull(&dir.join("stick"));
            }
            let (id, detail) = put_away(&dir.join("stick/x.jpg"), Deletion::TrashFolder).unwrap_err();
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!((id, detail == format!("x.jpg\u{1}{}", crate::stick::GONE)), (crate::fault::REPLACED_TRASH, pulled), "{detail}");
            let p = Progress::default();
            p.not_replaced.lock().unwrap().push(("a/x.jpg".into(), "b/x.jpg".into(), (id, detail)));
            for (lang, disk, missing) in [("en", "the disk was disconnected", "fault-not-found-brief"), ("it", "il disco è stato scollegato", "fault-not-found-brief")] {
                let i18n = crate::i18n::I18n::new(lang);
                let n = crate::transfer_end::transfer_notice(&i18n, false, ["/b/"; 2], &Ok(()), &p).unwrap();
                let (said, text, copy) = (if pulled { disk.to_string() } else { i18n.t(missing) }, crate::save_dialogs::plain(&n.text), n.copy.unwrap());
                assert!(text.contains(&format!("- b/x.jpg: {said}")) && copy.contains(&said), "{text}\n{copy}");
            }
        }
    }

    /// D459: a paste whose first file to replace is refused by the trash, its disk gone a moment later: it
    /// goes on and tells the same files as with a disk that stays, only why changes. A copy and a move.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_paste_goes_on_as_before_after_a_refusal_of_a_disk_gone() {
        use crate::stick::pretend;
        for (cut, goes) in [(false, true), (false, false), (true, true), (true, false)] {
            let dir = std::env::temp_dir().join(format!("eyecansee-replaced-soon-{cut}-{goes}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for d in ["a", "b"] {
                std::fs::create_dir_all(dir.join(d)).unwrap();
                std::fs::write(dir.join(d).join("x.jpg"), d).unwrap();
            }
            let dir = dir.canonicalize().unwrap();
            std::fs::write(dir.join("a/y.jpg"), "y").unwrap();
            std::fs::write(dir.join("b").join(TRASH_DIR), "a file where the trash folder goes").unwrap();
            pretend::on_disk(&dir.join("b"), move |sys| {
                if goes && sys.join("dev/block/8:17").exists() {
                    pretend::gone_from(sys);
                }
            });
            let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
            let clip = crate::transfer::Clip { op: op.clone(), base: "/".into(), paths: vec!["a/x.jpg".into(), "a/y.jpg".into()], cut, text: String::new() };
            let p = Progress { replaced: Replaced::Into(Deletion::TrashFolder), ..Default::default() };
            let choices = std::collections::HashMap::from([("a/x.jpg".to_string(), crate::transfer::Choice::Replace)]);
            let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(crate::transfer::run(&clip, &op, "/", "b/", &choices, &p));
            let there = ["a/x.jpg", "b/x.jpg", "b/y.jpg"].map(|f| std::fs::read_to_string(dir.join(f)).unwrap());
            std::fs::remove_dir_all(&dir).unwrap();
            let kept = p.not_replaced.lock().unwrap().clone();
            assert_eq!((r, there), (Ok(()), ["a", "b", "y"].map(String::from)), "cut {cut}, goes {goes}");
            assert_eq!(kept.iter().map(|(src, dest, e)| (src.as_str(), dest.as_str(), e.0, e.1.ends_with(crate::stick::GONE))).collect::<Vec<_>>(), [("a/x.jpg", "b/x.jpg", crate::fault::REPLACED_TRASH, goes)]);
        }
    }

    /// RIMSOS: a move whose rename fails (a folder took the place) with the file it replaces already in the
    /// trash, which cannot come back: the move stops there and says so, the original where it was. With
    /// that file no longer in the trash the sentence would be false: the copy is tried, as before.
    #[test]
    fn a_file_that_does_not_come_back_is_told() {
        for in_trash in [true, false] {
            let dir = std::env::temp_dir().join(format!("eyecansee-replaced-not-back-{in_trash}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for d in ["a", "b"] {
                std::fs::create_dir_all(dir.join(d)).unwrap();
                std::fs::write(dir.join(d).join("x.jpg"), d).unwrap();
            }
            let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
            let place = op.local_file("b/x.jpg").unwrap();
            let taken = place.clone();
            crate::source::arrived::LATE.lock().unwrap().push((place.join("away"), Box::new(move || {
                std::fs::create_dir(&taken).unwrap();
                if !in_trash {
                    std::fs::remove_dir_all(taken.with_file_name(TRASH_DIR)).unwrap();
                }
            })));
            let clip = crate::transfer::Clip { op: op.clone(), base: "/".into(), paths: vec!["a/x.jpg".into()], cut: true, text: String::new() };
            let p = Progress { replaced: Replaced::Into(Deletion::TrashFolder), ..Default::default() };
            let choices = std::collections::HashMap::from([("a/x.jpg".to_string(), crate::transfer::Choice::Replace)]);
            let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(crate::transfer::run(&clip, &op, "/", "b/", &choices, &p));
            let (original, held) = (std::fs::read(dir.join("a/x.jpg")), std::fs::read(dir.join("b").join(TRASH_DIR).join("x.jpg")));
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(original.unwrap(), b"a", "in the trash: {in_trash}");
            assert_eq!(held.ok(), in_trash.then(|| b"b".to_vec()));
            assert_eq!(r.as_ref().unwrap_err().0 == crate::fault::REPLACED_NOT_BACK, in_trash, "{r:?}");
            let sentences = [("en", "\"x.jpg\" could be neither replaced nor put back in its place: it is in the trash."), ("it", "\"x.jpg\" non si è potuto né sostituire né rimettere al suo posto: è nel cestino.")];
            for (lang, sentence) in sentences {
                let said = crate::transfer_end::quiet_copy(&crate::i18n::I18n::new(lang), true, ["b", "b"], &r, &p).copy;
                assert_eq!(said.contains(sentence), in_trash, "{said}");
            }
        }
    }

    /// 25/12: the hidden copy that brings a replaced item back from a trash on another disk is told in the
    /// undo's `half` while it is made, and no more once it is whole: the log of a close that did not wait
    /// for it said "no copy left halfway". A FIFO in the item holds the copy at a known point.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_copy_back_from_the_trash_is_told() {
        if crate::audit_family_1::own_folder("replaced::tests::a_copy_back_from_the_trash_is_told") {
            return;
        }
        let root = crate::audit_family_1::guard();
        let (item, trash) = (root.join("work/folder"), root.join("data/Trash"));
        std::fs::create_dir_all(&item).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(item.join("gate")).status().unwrap().success());
        let away = put_away(&item, Deletion::SystemTrash).unwrap();
        OTHER_DISK.store(true, std::sync::atomic::Ordering::Relaxed);
        let (half, all) = (Half::default(), Arc::new(Trash::read(std::iter::once(&away))));
        let (task_half, place) = (half.clone(), away.place().to_path_buf());
        let back = std::thread::spawn(move || tokio::runtime::Runtime::new().unwrap().block_on(back_from_trash(&away, &all, &task_half)));
        // Open for writing: back once the copy opened it for reading.
        let gate = std::fs::OpenOptions::new().write(true).open(trash.join("files/folder/gate")).unwrap();
        assert_eq!(*half.lock().unwrap(), Some(crate::trash::back_name(&place, 0)));
        drop(gate);
        assert_eq!(back.join().unwrap(), Ok(()));
        assert_eq!(*half.lock().unwrap(), None);
        assert!(item.join("gate").exists());
    }

    /// A file, a folder and a link back from the trash of the system, also from another disk: whole, never
    /// over an item there, and nothing of them left in the trash; one gone from it, its note still there
    /// (closed by force as it came back): `Gone`, and nothing made in its place.
    #[cfg(target_os = "linux")]
    #[test]
    fn back_from_the_trash_of_the_system() {
        if crate::audit_family_1::own_folder("replaced::tests::back_from_the_trash_of_the_system") {
            return;
        }
        let root = crate::audit_family_1::guard();
        let (dir, trash) = (root.join("work"), root.join("data/Trash"));
        let held = |d: &str| std::fs::read_dir(trash.join(d)).unwrap().count();
        for other in [false, true] {
            OTHER_DISK.store(other, std::sync::atomic::Ordering::Relaxed);
            std::fs::create_dir_all(dir.join("folder/below")).unwrap();
            std::fs::write(dir.join("folder/below/in.jpg"), b"in").unwrap();
            std::fs::write(dir.join("x.jpg"), b"old").unwrap();
            // PERANN (25/12): not those of a new one.
            let private = |n: &str, mode| std::fs::set_permissions(dir.join(n), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
            private("x.jpg", 0o600);
            private("folder", 0o700);
            let mode = |n: &str| std::os::unix::fs::PermissionsExt::mode(&dir.join(n).metadata().unwrap().permissions()) & 0o777;
            std::os::unix::fs::symlink("x.jpg", dir.join("link.jpg")).unwrap();
            let away = ["folder", "link.jpg", "x.jpg"].map(|n| put_away(&dir.join(n), Deletion::SystemTrash).unwrap());
            assert_eq!((held("files"), held("info"), std::fs::read_dir(&dir).unwrap().count()), (3, 3, 0));
            let back = |a: &Away| bring_back(a, &Trash::read(std::iter::once(a)));
            std::fs::write(dir.join("x.jpg"), b"another").unwrap();
            assert_eq!(back(&away[2]), Err(Why::Taken));
            assert_eq!((std::fs::read(dir.join("x.jpg")).unwrap(), held("files")), (b"another".to_vec(), 3));
            std::fs::remove_file(dir.join("x.jpg")).unwrap();
            // Its folder gone too: made again.
            std::fs::remove_dir(&dir).unwrap();
            assert_eq!(away.each_ref().map(back), [Ok(()), Ok(()), Ok(())], "another disk: {other}");
            assert_eq!(std::fs::read(dir.join("folder/below/in.jpg")).unwrap(), b"in");
            assert_eq!((mode("x.jpg"), mode("folder")), (0o600, 0o700), "another disk: {other}");
            assert_eq!(std::fs::read_link(dir.join("link.jpg")).unwrap(), Path::new("x.jpg"));
            assert_eq!(std::fs::read(dir.join("x.jpg")).unwrap(), b"old");
            assert_eq!((held("files"), held("info"), std::fs::read_dir(&dir).unwrap().count()), (0, 0, 3), "another disk: {other}");
            let gone = put_away(&dir.join("x.jpg"), Deletion::SystemTrash).unwrap();
            std::fs::remove_file(trash.join("files/x.jpg")).unwrap();
            assert_eq!((back(&gone), dir.join("x.jpg").exists()), (Err(Why::Gone), false));
            std::fs::remove_file(trash.join("info/x.jpg.trashinfo")).unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
