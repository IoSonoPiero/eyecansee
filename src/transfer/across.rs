//! What a move copies between two places of one phone keeps its date (SPOSD, 25/12): a file the phone
//! copies has the time of the copy, and with its original gone the date was lost for ever (Redmi
//! Note 9 Pro, 50 of 50). Below `through_pc::BIG` it goes through the memory of this computer, one at
//! a time, to the other storage about three times slower (50 photos of 4 MB to its SD card: 23 s
//! instead of 7); bigger ones go through a file (`through_pc`), for their bar. Inside one storage,
//! where a folder merges into one there, the phone moves each file without copying it (D380). A copy
//! stays the phone's: its original keeps the date.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::item::{copy_file, original_date, outcome};
use super::left_out::Fail;
use super::through_pc::{BIG, storage};
use super::{Clip, List, Planned, Progress};
use crate::replaced::Renamed;
use crate::source::arrived::NOT_WHOLE;
use crate::source::{Deletion, Store, name, parent};

/// Whether the file `src` of a phone, moved to `dest` of the same phone, would lose its date there:
/// another storage, and a date the phone gave (`Progress::dates`). Without one there is nothing to
/// keep, and the phone moves it.
pub(super) fn loses_its_date(src: &str, dest: &str, p: &Progress) -> bool {
    storage(src) != storage(dest) && p.dates.of(src).is_some()
}

fn same_phone(clip: &Clip, to: &Store) -> bool {
    matches!((&clip.op, to), (Store::Mtp(a), Store::Mtp(b)) if std::sync::Arc::ptr_eq(a, b))
}

/// The photos and the sidecars of an item moved inside one phone, which Cancel never parts: a photo
/// gone, its sidecars go after it before the paste stops.
pub(super) struct Couples {
    /// A move inside one phone.
    inside: bool,
    /// Of a folder that merges into one of the same storage: its files are moved there one by one
    /// (`file`), the originals gone as each arrives.
    in_place: bool,
    /// The photos of each sidecar of a folder, merged or not, to the same storage or the other.
    photos: HashMap<String, Vec<String>>,
}

/// How a file of the item goes (`Couples::way`).
#[derive(Clone, Copy)]
pub(super) struct Way {
    /// Moved by the phone, its original gone at once.
    in_place: bool,
    /// A sidecar whose photo went, or was copied, before it: Cancel waits for it.
    pub(super) follows: bool,
}

impl Couples {
    /// Those of the item of the plan, and its `list` in the order it goes.
    pub(super) fn new(clip: &Clip, to: &Store, (src, dest, exists, _): &Planned, list: List) -> (Self, List) {
        let inside = clip.cut && same_phone(clip, to);
        let in_place = inside && *exists && src.ends_with('/') && storage(src) == storage(dest);
        let (list, photos) = if inside && src.ends_with('/') { after_their_photos(list) } else { (list, HashMap::new()) };
        (Couples { inside, in_place, photos }, list)
    }

    /// How the file `src` goes, now that those before it went or not; `side`: it is a sidecar of the
    /// photo of the plan. `None`: it stays with its photo.
    pub(super) fn way(&self, src: &str, side: bool, p: &Progress) -> Option<Way> {
        if !self.in_place {
            // UNICOP: in a folder, once all its photos are copied.
            let copied = |photos: &Vec<String>| photos.iter().all(|photo| p.last.size(photo).is_some());
            return Some(Way { in_place: false, follows: side && self.inside || self.photos.get(src).is_some_and(copied) });
        }
        if is_sidecar(src) && photo_stayed(src, p) {
            return None;
        }
        // A photo only copied (`file`) is still there until the whole folder is: so is its sidecar.
        let photos = self.photos.get(src);
        let gone = p.in_place.lock().unwrap();
        let in_place = photos.is_none_or(|photos| photos.iter().all(|photo| gone.contains(photo)));
        Some(Way { in_place, follows: in_place && photos.is_some() })
    }
}

fn is_sidecar(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".xmp")
}

/// `list` with each sidecar right after its photo, the last one of two that share it (TD13), and the
/// photos of each. One of no photo stays where it is.
fn after_their_photos(list: List) -> (List, HashMap<String, Vec<String>>) {
    let sides: HashSet<&str> = list.iter().map(|(src, _, _)| src.as_str()).filter(|src| is_sidecar(src)).collect();
    let mut photos: HashMap<String, Vec<String>> = HashMap::new();
    for (photo, _, _) in &list {
        for side in crate::sidecar::names(photo).into_iter().filter(|n| sides.contains(n.as_str())) {
            photos.entry(side).or_default().push(photo.clone());
        }
    }
    let (follow, others): (List, List) = list.into_iter().partition(|(src, _, _)| photos.contains_key(src));
    let mut after: HashMap<String, List> = HashMap::new();
    for side in follow {
        let last = photos[&side.0].last().cloned().unwrap_or_default();
        after.entry(last).or_default().push(side);
    }
    let mut ordered = List::new();
    for file in others {
        let its = after.remove(&file.0);
        ordered.push(file);
        ordered.extend(its.into_iter().flatten());
    }
    (ordered, photos)
}

/// Whether a photo of the sidecar `src` was left out of the move: the sidecar stays with it, told
/// for the same reason.
fn photo_stayed(src: &str, p: &Progress) -> bool {
    let its = |photo: &str| parent(photo) == parent(src) && crate::sidecar::names(photo).iter().any(|n| n == src);
    let why = p.failed.lock().unwrap().iter().find(|(photo, _)| its(photo)).map(|(_, e)| e.clone());
    if let Some(e) = why {
        p.failed.lock().unwrap().push((src.to_string(), e));
    } else if p.refused.lock().unwrap().iter().any(|photo| its(photo)) {
        p.refused.lock().unwrap().push(src.to_string());
    } else {
        return false;
    }
    log!("move: {src:?} stays with its photo");
    true
}

/// The file `src` of a paste to `dest` (`existed`: whether something is there), the way that keeps
/// its date in a move inside one phone, as any other otherwise (`copy_file`). Whether it was moved,
/// its original gone: only `Way::in_place`, where the file it replaces goes once it has its name
/// (`renames::renamed_over`); one the phone does not move is copied.
pub(super) async fn file(clip: &Clip, src: &str, (to, dest, mut existed): (&Store, &str, Option<bool>), size: u64, way: Way, p: &Progress) -> Result<bool, Fail> {
    if way.in_place {
        let there = match existed {
            Some(there) => there,
            None => to.exists(dest).await,
        };
        let (moved, there) = super::renames::renamed_over(clip, src, (to, &parent(dest), dest), there, p).await.map_err(Fail::Stop)?;
        if moved == Renamed::Moved {
            p.done.fetch_add(size, Ordering::Relaxed);
            return Ok(true);
        }
        log!("move: {src:?} not moved by the phone, copied");
        existed = Some(there);
    }
    let dated = clip.cut && same_phone(clip, to) && p.dates.of(src).is_some();
    let never = AtomicBool::new(false);
    let cancel = if way.follows { &never } else { &p.cancel };
    let copied = match dated {
        true if size < BIG => copy(to, src, (dest, existed), size, cancel, p).await,
        true => super::through_pc::copy(&clip.op, src, (to, dest, existed), size, p).await,
        false => copy_file(&clip.op, src, (to, dest, existed), size, p).await,
    };
    copied.map(|()| false)
}

/// `src` of a phone to `dest` of the same phone (`existed`: whether something is there), its `size`
/// bytes read whole before any is written: the phone does one thing at a time. The bytes count once
/// all are there, as when the phone moves a file. `cancel` stops the reading; a file being written is
/// finished and moved, as by the phone, and the paste stops before the next one.
async fn copy(phone: &Store, src: &str, (dest, existed): (&str, Option<bool>), size: u64, cancel: &AtomicBool, p: &Progress) -> Result<(), Fail> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(4);
    let unused = AtomicU64::new(0);
    let mut data = Vec::with_capacity(size as usize);
    let all = async {
        while let Some(chunk) = rx.recv().await {
            data.extend_from_slice(&chunk.map_err(|e| ("error-detail", e.to_string()))?);
        }
        Ok(())
    };
    let (read, all) = tokio::join!(phone.send_whole(src, size, tx, &unused, cancel), all);
    outcome(read, all, cancel)?;
    let dated = original_date(phone, src, p).await;
    crate::replace::write_dated(phone, dest, size, crate::replace::whole(data), existed, dated).await.map_err(Fail::Stop)?;
    #[cfg(test)]
    crate::source::arrived::late(std::path::Path::new(dest));
    let there = phone.size(dest).await.map_err(Fail::Stop)?;
    if there != size {
        log!("paste: {src:?} not written whole: {there} bytes there of {size}");
        // As in `through_pc`: a new file cut there never stays under its name.
        if existed == Some(false) {
            let gone = phone.delete(dest, Deletion::Permanent).await;
            log!("paste: {dest:?} deleted: {gone:?}");
        }
        return Err(Fail::Stop((NOT_WHOLE, name(src).to_string())));
    }
    p.done.fetch_add(size, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each `.xmp` goes right after its photo, whatever the order the phone lists them in; one shared
    /// by two photos after both, one of no photo where it is.
    #[test]
    fn sposd_each_xmp_right_after_its_photo() {
        let ordered = |names: &[&str]| {
            let (list, photos) = after_their_photos(names.iter().map(|n| (n.to_string(), format!("to/{n}"), 1)).collect());
            assert!(list.iter().all(|(src, dest, _)| *dest == format!("to/{src}")));
            (list.into_iter().map(|(src, _, _)| src).collect::<Vec<_>>(), photos)
        };
        let (list, photos) = ordered(&["a/", "a/b.xmp", "a/alone.xmp", "a/a.jpg.xmp", "a/a.jpg", "a/b.CR2", "a/v.mp4", "a/a.XMP", "a/b.jpg", "a/in/", "a/in/a.jpg"]);
        assert_eq!(list, ["a/", "a/alone.xmp", "a/a.jpg", "a/a.jpg.xmp", "a/a.XMP", "a/b.CR2", "a/v.mp4", "a/b.jpg", "a/b.xmp", "a/in/", "a/in/a.jpg"]);
        assert_eq!((photos.len(), &photos["a/b.xmp"][..]), (3, &["a/b.CR2".to_string(), "a/b.jpg".to_string()][..]));
    }
}
