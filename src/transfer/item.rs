//! One item of a paste copied (`copy_item`), file by file (`copy_file`), and the names already where
//! a merge puts them (`Present`).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::across::Went;
use super::left_out::{Fail, make_folder, not_copied, not_to_come};
use super::{Clip, Error, Names, Planned, Progress, Store, across, keep_thumbnail, name, parent, through_pc};
use crate::paste_stop::CANCELLED;
use crate::replace::rights::{Rights, given};
use crate::thumbcache;

/// Copies one item of the plan, `list`: everything of it (`paste`), the photo's sidecars last.
/// Returns what of it was copied, its sidecars apart: the item, and below a folder each folder and
/// file found, as `originals::delete` wants them, with where to; not the files the phone moved
/// (`across::file`).
pub(super) async fn copy_item(clip: &Clip, to: &Store, item: &Planned, list: Vec<(String, String, u64)>, there: &mut Present, p: &Progress) -> Result<Vec<(String, String)>, Error> {
    let (src, _, exists, sides) = item;
    let merging = src.ends_with('/') && *exists;
    let (mut couples, list) = across::Couples::new(clip, to, item, list);
    let photos = list.len() - sides.len();
    p.in_order(&list[..photos]);
    let mut copied = Vec::new();
    // The folders whose name the phone does not take: nothing below them is copied.
    let mut without: Vec<String> = Vec::new();
    let of_sides: u64 = list[photos..].iter().map(|(_, _, size)| size).sum();
    // The item `i` left out, a photo with its sidecars.
    let left = |i: usize, from: &str, size, was| not_to_come(p, i < photos && !from.ends_with('/'), if i < photos { size + of_sides } else { size }, was);
    // Cancel, pressed while a phone was given a file: the paste stops after it and its `.xmp`.
    let mut stopping = false;
    for (i, (from, dest, size)) in list.into_iter().enumerate() {
        if stopping && !couples.follows(&from, i >= photos) {
            return Err(CANCELLED);
        }
        let was = p.done.load(Ordering::Relaxed);
        p.to_come.fetch_sub(usize::from(i < photos && !from.ends_with('/')), Ordering::Relaxed);
        if without.iter().any(|dir| from.starts_with(dir)) {
            left(i, &from, size, was);
            continue;
        }
        let moved = if from.ends_with('/') {
            if !make_folder((&clip.op, to), (&from, &dest), merging.then_some((&mut *there, i > 0)), p).await? {
                without.push(from);
                continue;
            }
            false
        } else {
            let Some(way) = couples.way(&from, i >= photos, p) else {
                left(i, &from, size, was);
                continue;
            };
            if p.cancel.load(Ordering::Relaxed) && !way.follows {
                return Err(CANCELLED);
            }
            *p.current.lock().unwrap() = name(&from).to_string();
            // Whether a file is already where it goes: a file pasted over one, or one of a
            // folder that merges into another; in a new folder nothing is there.
            let existed = match i.checked_sub(photos) {
                Some(side) => Some(sides[side].2),
                None if merging => there.has(to, &dest).await,
                None => Some(*exists),
            };
            p.last.read_now(clip, &from).await;
            let went = match across::file(clip, &from, (to, &dest, existed), size, way, p).await {
                Ok(went) => went,
                Err(fail) => {
                    // The `.xmp` of a photo that has just arrived: whether one was there is known already.
                    let parted = existed.filter(|_| couples.follows(&from, i >= photos));
                    not_copied(&clip.op, &from, (to, &dest), fail, p).await.inspect_err(|_| match parted {
                        Some(true) => p.old_xmp.store(1, Ordering::Relaxed),
                        Some(false) => p.without_xmp.store(1, Ordering::Relaxed),
                        None => {}
                    })?;
                    left(i, &from, size, was);
                    // A photo not copied: its sidecars stay with it, not copied either.
                    if i < photos && !sides.is_empty() {
                        break;
                    }
                    continue;
                }
            };
            stopping |= went == Went::Last;
            couples.arrived(&from);
            let alone = merging || !src.ends_with('/') && went != Went::Moved;
            arrived(clip, to, (&from, &dest, size), (existed, went == Went::Moved), (alone, i >= photos), p);
            went == Went::Moved
        };
        p.touched.lock().unwrap().push(parent(&dest));
        p.came_into(parent(&dest));
        if moved {
            p.in_place.lock().unwrap().insert(from);
        } else if i < photos {
            copied.push((from, dest));
        }
    }
    if stopping { Err(CANCELLED) } else { Ok(copied) }
}

/// The file `from` of `size` bytes is whole as `dest` (`existed`: whether something may have been
/// there), copied or `moved` by the phone: told to the counts, to what deletes the originals and to
/// Undo. `side`: a sidecar of the photo of the plan.
fn arrived(clip: &Clip, to: &Store, (from, dest, size): (&str, &str, u64), (existed, moved): (Option<bool>, bool), (alone, side): (bool, bool), p: &Progress) {
    p.cut_in_a_row.store(0, Ordering::Relaxed);
    if clip.cut && !moved {
        p.last.sent(from, size, (to, dest, existed != Some(false)));
    }
    keep_thumbnail(thumbcache::stored(&clip.base, from), dest, Some(size));
    // Undo (#377): the files of a merge one by one, and a photo before its sidecars: stopped between them, it
    // goes back all the same (SPANN).
    if alone || side {
        p.arrived(from, dest);
    }
    if !side {
        p.files.fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(test)]
    crate::source::arrived::late(&std::path::Path::new(dest).join("arrived"));
}

/// The names already in the destination folders of a merge, each folder read once, when its first
/// file is copied: asking for every file whether it is there cost a request each (#90 follow-up).
/// A folder the merge makes is empty.
pub(super) struct Present(HashMap<String, Names>);

impl Present {
    /// Starting with the names of `dir`, read already.
    pub(super) fn new(dir: &str, names: Names) -> Self {
        Present(HashMap::from([(dir.to_string(), names)]))
    }

    /// Is there an item at `path`, as the destination tells names (`Names`)? `None` if its folder
    /// cannot be read (`write_file` asks then).
    pub(super) async fn has(&mut self, to: &Store, path: &str) -> Option<bool> {
        let dir = parent(path);
        if !self.0.contains_key(&dir) {
            self.0.insert(dir.clone(), Names::read(to, &dir).await.ok()?);
        }
        Some(self.0[&dir].contains(name(path)))
    }

    /// The folder `dir` is about to be made, if it is not there: it starts empty.
    pub(super) async fn made(&mut self, to: &Store, dir: &str) {
        if self.has(to, dir).await == Some(false) {
            let empty = self.0[&parent(dir)].empty();
            self.0.insert(dir.to_string(), empty);
        }
    }
}

/// A file of this computer being written: kept out of the listing and of the folder watcher
/// until it is whole, as for conversions (`batch::Writing`); half written, its thumbnail was tried
/// every 0.3 s and showed the error mark (Windows, phone to computer, 2026-10-31). The folder is
/// read again once a second during the copy (`Progress::touched`), so it shows up then.
pub(super) fn writing_guard(to: &Store, dest: &str) -> Option<crate::batch::Writing> {
    to.local_file(dest).map(crate::batch::Writing::start)
}

/// A file of `size` bytes from `src` of `from` to `dest` of `to`; `existed`: whether something is
/// already there (`replace::write_file`): a copy that fails leaves nothing, and a file it was
/// replacing as it was (#90). `cancel`: the Cancel it heeds, not that of the paste for an `.xmp`
/// whose photo is there already (`across::file`).
pub(super) async fn copy_until(from: &Store, src: &str, (to, dest, existed): (&Store, &str, Option<bool>), size: u64, cancel: &Arc<AtomicBool>, p: &Progress) -> Result<Went, Fail> {
    super::fat::fits(to, dest, size, p)?;
    // Inside the same phone: copied by the phone itself. Through the computer the upload would
    // hold the phone while waiting for the download of the same file from it.
    if let (Store::Mtp(a), Store::Mtp(b)) = (from, to)
        && std::sync::Arc::ptr_eq(a, b)
    {
        // A big one through the computer, with a bar and Cancel (`through_pc`).
        if through_pc::by_computer(size, src, dest, a.alone_limit(dest)) {
            return through_pc::copy(from, src, (to, dest, existed), size, cancel, p).await;
        }
        p.by_phone.begin(name(src), size);
        // Cancel while the phone copies inside one storage: the phone ends the file, then the copy
        // it made goes and the paste stops there (`by_phone::undone`, #354).
        let never = AtomicBool::new(false);
        let cancel: &AtomicBool = if p.by_phone.undone(src, dest) { cancel } else { &never };
        let r = match existed {
            Some(false) => a.copy_inside_new(src, dest, cancel).await,
            _ => a.copy_inside(src, dest, cancel).await,
        };
        // The file there may be another one now: the copy kept of a picture opened is no longer
        // it (#357; audit 6/12 T.4, as `replace::write_replacing`). Also after an error: the copy
        // over may have stopped once the file had taken the place.
        crate::open_copy::forget(to, dest);
        r.map_err(Fail::Stop)?;
        p.by_phone.end(size);
        p.done.fetch_add(size, Ordering::Relaxed);
        return Ok(Went::Copied);
    }
    // A phone must receive a file whole: an upload broken off halfway left it answering nothing
    // ("operation timed out" for every listing, POCO X7 Pro, 2026-10-22). There Cancel waits for
    // the end of the file being copied, which stays, and of its `.xmp` (`Went::Last`).
    let to_phone = matches!(to, Store::Mtp(_));
    let never = AtomicBool::new(false);
    let reading: &AtomicBool = if to_phone { &never } else { cancel };
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    let writing = writing_guard(to, dest);
    // A file replaced on this computer goes to the trash (#377, `crate::replaced`).
    let away = p.replaced.how(to, dest).filter(|_| existed != Some(false));
    // A phone takes the date only with the file, a server before it has its name; here after it (`keep_date`).
    let dated = if matches!(to, Store::Dal(_)) { None } else { original_date(from, src, p).await };
    let rights = rights(from, src, (to, dest)).await;
    let write = crate::paste_stop::heeded(cancel, given(rights, crate::replace::write_replacing(to, dest, size, rx, existed, away, dated)));
    let (read, write) = futures_util::future::join(from.send_whole(src, size, tx, &p.done, reading), write).await;
    let write = write.map(|gone| gone.into_iter().for_each(|a| p.went(dest, a)));
    if read.is_ok() && write.is_ok() {
        keep_date(from, src, (to, dest), p).await;
    }
    drop(writing);
    #[cfg(test)]
    if to_phone {
        crate::source::arrived::late(std::path::Path::new(dest));
    }
    outcome(read, write, cancel)?;
    Ok(if to_phone { Went::to_a_phone(p) } else { Went::Copied })
}

/// The permissions of the item `src` of `from` for its copy `dest` of `to`, both on this computer's disks (`Rights::of`).
pub(super) async fn rights(from: &Store, src: &str, (to, dest): (&Store, &str)) -> Option<Rights> {
    to.local_file(dest).filter(|_| !to.gvfs(dest))?;
    let from = from.local_file(src).filter(|_| !from.gvfs(src))?;
    crate::source::off(move || Rights::of(&from)).await.ok()?
}

/// `copy_until` of a file alone, as the tests ask it: what stops the paste after it is an error.
#[cfg(test)]
pub(super) async fn copy_file(from: &Store, src: &str, to: (&Store, &str, Option<bool>), size: u64, p: &Progress) -> Result<(), Fail> {
    match copy_until(from, src, to, size, &p.cancel, p).await? {
        Went::Last => Err(Fail::Stop(CANCELLED)),
        _ => Ok(()),
    }
}

/// The copy `dest` of `to`, on this computer's disks, gets the modification date of `src` of
/// `from` (`original_date`), as File Explorer and GNOME Files do; set while the copy is still hidden
/// from the listing (`writing_guard`), which so reads its own date. A copy whose date cannot be set
/// stays whole: the log says it. Under gvfs the date is that of the copy; a phone and a server are given
/// it while the file is written (`Store::write_chunks_as`).
async fn keep_date(from: &Store, src: &str, (to, dest): (&Store, &str), p: &Progress) {
    let Some(b) = to.local_file(dest).filter(|_| !to.gvfs(dest)) else { return };
    let Some(t) = original_date(from, src, p).await else { return };
    let set = tokio::task::spawn_blocking(move || crate::source::set_modified(&b, t)).await;
    if let Ok(Err(e)) = set {
        log!("paste: {dest:?} keeps the date of its copy: {e}");
    }
}

/// The modification date of `src` of `from`, for its copy: asked on this computer's disks; of a
/// phone, a server or a folder under gvfs the one read with its size (`Progress::dates`, DATTEL).
pub(super) async fn original_date(from: &Store, src: &str, p: &Progress) -> Option<std::time::SystemTime> {
    let Some(a) = from.local_file(src).filter(|_| !from.gvfs(src)) else { return p.dates.of(src) };
    tokio::task::spawn_blocking(move || a.metadata().and_then(|m| m.modified())).await.ok()?.inspect_err(|e| log!("paste: the date of an original not read: {e}")).ok()
}

/// What a copy of chunks came to, from its reading end and its writing end.
pub(super) fn outcome(read: Result<(), Error>, write: Result<(), Error>, cancel: &AtomicBool) -> Result<(), Fail> {
    match (read, write) {
        (Err(e), _) if cancel.load(Ordering::Relaxed) => Err(Fail::Stop(e)),
        // When the writer stops, the reader sees a closed channel ("error-cancelled"): the
        // writer's error is the real one. Otherwise the reader stopped first, and the writer
        // only says so: the source could not be read.
        (Err(e), _) if e.0 != "error-cancelled" => Err(Fail::Source(e)),
        (_, Err(e)) | (Err(e), Ok(())) => Err(Fail::Stop(e)),
        (Ok(()), Ok(())) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_undo::Did;

    /// A folder of this computer that merges into another, deleted by another program just before the
    /// folder below it is reached: as with one never there, that folder is made and told to Undo,
    /// and its files are new. Taken for a folder that cannot be read, Undo left it there, empty.
    #[test]
    fn a_folder_of_a_merge_gone_meanwhile_is_empty() {
        let dir = std::env::temp_dir().join(format!("eyecansee-merge-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("to")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let (p, rt) = (Progress::default(), tokio::runtime::Runtime::new().unwrap());
        // "album" was there when the paste began.
        let mut there = Present::new("to/", Names::new(["album".to_string()].into(), false));
        let (made, file) = rt.block_on(async {
            let made = make_folder((&op, &op), ("from/album/sub/", "to/album/sub/"), Some((&mut there, true)), &p).await;
            (made, there.has(&op, "to/album/a.jpg").await)
        });
        let made = (made, dir.join("to/album/sub").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(made, (Ok(true), true));
        let did = p.did.lock().unwrap();
        assert!(matches!(&did[..], [Did::Dir { to, .. }] if to == "to/album/sub/"), "Undo is not told of the folder made");
        assert_eq!(file, Some(false));
    }
}
