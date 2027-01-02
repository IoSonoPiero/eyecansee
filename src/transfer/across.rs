//! What a move copies between two places of one phone keeps its date (SPOSD, 25/12): a file the phone
//! copies has the time of the copy, and with its original gone the date was lost for ever (Redmi
//! Note 9 Pro, 50 of 50). Below `through_pc::BIG` it goes through the memory of this computer, one at
//! a time, to the other storage about three times slower (50 photos of 4 MB to its SD card: 23 s
//! instead of 7); bigger ones go through a file (`through_pc`), for their bar. Inside one storage,
//! where a folder merges into one there, the phone moves each file without copying it (D380). A copy
//! stays the phone's: its original keeps the date.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::item::{copy_until, original_date, outcome};
use super::left_out::Fail;
use super::through_pc::{BIG, storage};
use super::{Clip, List, Planned, Progress, asked};
use crate::replace::seen::given;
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

/// The photos and the sidecars of an item, which Cancel never parts where they go (UNICO2, 25/12): a
/// photo there, its sidecars go after it before the paste stops.
pub(super) struct Couples {
    /// Of a folder of a phone that merges into one of the same storage: its files are moved there one
    /// by one (`file`), the originals gone as each arrives.
    in_place: bool,
    /// The photos of each sidecar of a folder, by path.
    photos: HashMap<String, Vec<String>>,
    /// The last file that arrived, sidecars apart.
    last: Option<String>,
}

/// How a file of the item goes (`Couples::way`).
#[derive(Clone, Copy)]
pub(super) struct Way {
    /// Moved by the phone, its original gone at once.
    in_place: bool,
    /// Cancel waits for it (`Couples::follows`).
    pub(super) follows: bool,
}

/// How a file got where it goes (`file`).
#[derive(Debug, PartialEq)]
pub(super) enum Went {
    /// Moved by the phone, its original gone.
    Moved,
    Copied,
    /// Copied to a phone, which gets every file whole, with Cancel pressed meanwhile: the paste stops
    /// after it and its sidecars, even with nothing else to copy.
    Last,
}

impl Went {
    /// A file a phone has whole now.
    pub(super) fn to_a_phone(p: &Progress) -> Went {
        if p.cancel.load(Ordering::Relaxed) { Went::Last } else { Went::Copied }
    }
}

impl Couples {
    /// Those of the item of the plan, and its `list` in the order it goes.
    pub(super) fn new(clip: &Clip, to: &Store, (src, dest, exists, _): &Planned, list: List) -> (Self, List) {
        let folder = src.ends_with('/');
        let in_place = folder && clip.cut && same_phone(clip, to) && *exists && storage(src) == storage(dest);
        let (list, photos) = if folder { after_their_photos(list, in_place) } else { (list, HashMap::new()) };
        (Couples { in_place, photos, last: None }, list)
    }

    /// How the file `src` goes, now that those before it went or not; `side`: it is a sidecar of the
    /// photo of the plan. `None`: it stays with its photo.
    pub(super) fn way(&self, src: &str, side: bool, p: &Progress) -> Option<Way> {
        let follows = self.follows(src, side);
        if !self.in_place {
            // One whose photo was refused for its name stays with it, and is named too (NOMDISCO).
            let alone = self.photos.get(src).is_some_and(|photos| {
                let refused = p.refused.lock().unwrap();
                !photos.is_empty() && photos.iter().all(|photo| refused.contains(photo))
            });
            if alone {
                log!("paste: {src:?} stays with its photo");
                p.refused.lock().unwrap().push(src.to_string());
                return None;
            }
            return Some(Way { in_place: false, follows });
        }
        // That of a RAW photo is not of the JPEG beside it, which may stay alone (UNICO3).
        let photos = self.photos.get(src).map_or(&[][..], Vec::as_slice);
        let raw = photos.iter().any(|photo| crate::decode::is_raw(photo));
        let its = |photo: &str| crate::sidecar::belongs(photo, src, None, raw);
        if is_sidecar(src) && photo_stayed(src, its, p) {
            return None;
        }
        // A photo only copied (`file`) is still there until the whole folder is: so is its sidecar.
        let gone = p.in_place.lock().unwrap();
        let in_place = photos.iter().filter(|photo| its(photo)).all(|photo| gone.contains(photo));
        Some(Way { in_place, follows })
    }

    /// Whether Cancel waits for the file `src`: a sidecar whose photo has just arrived, `side` as in
    /// `way` (a photo of the plan not copied takes them with it). Where the originals go at once, also
    /// a photo that shares its sidecar with the one before it.
    pub(super) fn follows(&self, src: &str, side: bool) -> bool {
        let Some(last) = &self.last else { return side };
        let its = |sidecar: &str| self.photos.get(sidecar).is_some_and(|photos| photos.contains(last));
        side || its(src) || self.in_place && crate::sidecar::names(src).iter().any(|sidecar| its(sidecar))
    }

    /// The file `src` is where it goes.
    pub(super) fn arrived(&mut self, src: &str) {
        if !self.photos.is_empty() && !is_sidecar(src) {
            self.last = Some(src.to_string());
        }
    }
}

fn is_sidecar(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".xmp")
}

/// `list` with each sidecar right after its photo, and the photos of each: of two that share it (TD13)
/// after the first, for Cancel to wait for no other photo, and that of a RAW photo after it, not after
/// the JPEG beside (`sidecar::belongs`; what is written inside is not read); `together`, after both,
/// one next to the other: the original of a sidecar moved goes at once, and one photo may stay. The
/// rest is where it was, a sidecar of no photo too.
fn after_their_photos(list: List, together: bool) -> (List, HashMap<String, Vec<String>>) {
    let sides: HashMap<&str, usize> = list.iter().enumerate().filter(|(_, (src, _, _))| is_sidecar(src)).map(|(i, (src, _, _))| (src.as_str(), i)).collect();
    if sides.is_empty() {
        return (list, HashMap::new());
    }
    // By place in the list: the sidecars of each file, and the photos of each sidecar.
    let its: Vec<Vec<usize>> = list.iter().map(|(src, _, _)| crate::sidecar::names(src).iter().filter_map(|n| sides.get(n.as_str()).copied()).collect()).collect();
    let mut photos: HashMap<usize, Vec<usize>> = HashMap::new();
    for (photo, its) in its.iter().enumerate() {
        its.iter().for_each(|side| photos.entry(*side).or_default().push(photo));
    }
    if !together {
        for (side, photos) in &mut photos {
            let raw = photos.iter().any(|photo| crate::decode::is_raw(&list[*photo].0));
            photos.retain(|photo| crate::sidecar::belongs(&list[*photo].0, &list[*side].0, None, raw));
        }
    }
    let (mut order, mut taken) = (Vec::with_capacity(list.len()), vec![false; list.len()]);
    let mut take = |i: usize| {
        #[cfg(test)]
        tests::LOOKS.with(|n| n.set(n.get() + 1));
        !std::mem::replace(&mut taken[i], true)
    };
    for first in (0..list.len()).filter(|i| !photos.contains_key(i)) {
        if !take(first) {
            continue;
        }
        let (mut group, mut after, mut at) = (vec![first], Vec::new(), 0);
        while let Some(&photo) = group.get(at) {
            at += 1;
            for &side in &its[photo] {
                if !photos[&side].contains(&photo) || !take(side) {
                    continue;
                }
                after.push(side);
                if together {
                    group.extend(photos[&side].iter().filter(|other| take(**other)));
                }
            }
        }
        order.extend(group.into_iter().chain(after));
    }
    let path = |i: &usize| list[*i].0.clone();
    let photos = photos.iter().map(|(side, photos)| (path(side), photos.iter().map(path).collect())).collect();
    let mut list: Vec<_> = list.into_iter().map(Some).collect();
    (order.into_iter().filter_map(|i| list[i].take()).collect(), photos)
}

/// Whether a photo of the sidecar `src`, `of` those that may share its name, was left out of the move: the sidecar stays
/// with it, told for the same reason; one of a photo not replaced (INCSOS) is not told, as in `copy_item`.
fn photo_stayed(src: &str, of: impl Fn(&str) -> bool, p: &Progress) -> bool {
    let its = |photo: &str| parent(photo) == parent(src) && crate::sidecar::names(photo).iter().any(|n| n == src) && of(photo);
    let why = p.failed.lock().unwrap().iter().find(|(photo, _)| its(photo)).map(|(_, e)| e.clone());
    if let Some(e) = why {
        p.failed.lock().unwrap().push((src.to_string(), e));
    } else if p.refused.lock().unwrap().iter().any(|photo| its(photo)) {
        p.refused.lock().unwrap().push(src.to_string());
    } else if !p.not_replaced.lock().unwrap().iter().any(|(photo, _, _)| its(photo)) {
        return false;
    }
    log!("move: {src:?} stays with its photo");
    true
}

/// The file `src` of a paste to `dest` (`existed`: whether something is there), the way that keeps
/// its date in a move inside one phone, as any other otherwise (`copy_until`). Moved, its original
/// gone, only `Way::in_place`, where the file it replaces goes once it has its name
/// (`renames::renamed_over`); one the phone does not move is copied.
pub(super) async fn file(clip: &Clip, src: &str, (to, dest, mut existed): (&Store, &str, Option<bool>), size: u64, way: Way, p: &Progress) -> Result<Went, Fail> {
    #[cfg(test)]
    asked::turn(dest);
    if way.in_place {
        let there = match existed {
            Some(there) => there,
            None => to.exists(dest).await,
        };
        let (moved, there) = super::renames::renamed_over(clip, src, (to, &parent(dest), dest), there, p).await.map_err(Fail::Stop)?;
        if moved == Renamed::Moved {
            p.done.fetch_add(size, Ordering::Relaxed);
            return Ok(Went::Moved);
        }
        log!("move: {src:?} not moved by the phone, copied");
        existed = Some(there);
    }
    let asked = asked::of(dest, p);
    // Known already to be another file than the one asked about: not sent whole to a phone or a server to be thrown away.
    if asked.changed() && to.local_file(dest).is_none() {
        asked.still(dest, to.stamp(dest)).await.map_err(Fail::Stop)?;
    }
    let dated = clip.cut && same_phone(clip, to) && p.dates.of(src).is_some();
    let never = Arc::new(AtomicBool::new(false));
    let cancel = if way.follows { &never } else { &p.cancel };
    let went = async {
        match dated {
            true if size < BIG => copy(to, src, (dest, existed), size, cancel, p).await.map(|()| Went::Copied),
            true => super::through_pc::copy(&clip.op, src, (to, dest, existed), size, cancel, p).await,
            false => copy_until(&clip.op, src, (to, dest, existed), size, cancel, p).await,
        }
    };
    let went = Box::pin(given(asked.0, went)).await;
    if went.is_ok() {
        asked::replaced(dest, p);
    }
    went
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

    fn listed(names: &[&str]) -> List {
        names.iter().map(|n| (n.to_string(), format!("to/{n}"), 1)).collect()
    }

    thread_local! {
        /// The looks at a file while a list is put in order.
        pub(super) static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The order of a long list costs the same for each file: two looks at the most, whether or not two
    /// photos share an `.xmp`; without an `.xmp`, none, and the list is as it was.
    #[test]
    fn unico2_a_long_folder_is_put_in_order_in_one_pass() {
        let long = |xmp: bool| {
            let mut names: Vec<String> = (0..10_000).flat_map(|i| [format!("a/{i}.CR2"), format!("a/{i}.jpg")]).collect();
            // All after the photos, the farthest they can be.
            names.extend((0..10_000).filter(|_| xmp).map(|i| format!("a/{i}.xmp")));
            listed(&names.iter().map(String::as_str).collect::<Vec<_>>())
        };
        for together in [false, true] {
            LOOKS.set(0);
            let (list, photos) = after_their_photos(long(true), together);
            assert_eq!((list.len(), photos.len()), (30_000, 10_000));
            assert!(LOOKS.get() <= 2 * list.len(), "{} looks", LOOKS.get());
            assert_eq!(list[if together { 2 } else { 1 }].0, "a/0.xmp");
            LOOKS.set(0);
            let (list, photos) = after_their_photos(long(false), together);
            assert_eq!((list, photos.len(), LOOKS.get()), (long(false), 0, 0));
        }
    }

    /// Each `.xmp` goes right after its photo, whatever the order the phone lists them in, one of no
    /// photo where it is; one shared by two photos after the first, that of a RAW photo after it and not
    /// after the JPEG beside, whose own is `c.JPG.xmp`; `together`, after both.
    #[test]
    fn sposd_each_xmp_right_after_its_photo() {
        let ordered = |together| {
            let names = ["a/", "a/b.xmp", "a/alone.xmp", "a/a.jpg.xmp", "a/a.jpg", "a/b.jpg", "a/c.JPG", "a/c.JPG.xmp", "a/c.xmp", "a/v.mp4", "a/a.XMP", "a/c.NEF", "a/b.png", "a/in/", "a/in/a.jpg"];
            let (list, photos) = after_their_photos(listed(&names), together);
            assert!(list.iter().all(|(src, dest, _)| *dest == format!("to/{src}")));
            assert_eq!((photos.len(), &photos["a/b.xmp"][..]), (5, &["a/b.jpg".to_string(), "a/b.png".to_string()][..]));
            assert_eq!(photos["a/c.JPG.xmp"], ["a/c.JPG"]);
            list.into_iter().map(|(src, _, _)| src).collect::<Vec<_>>().join(" ").replace("a/", "")
        };
        assert_eq!(ordered(false), " alone.xmp a.jpg a.jpg.xmp a.XMP b.jpg b.xmp c.JPG c.JPG.xmp v.mp4 c.NEF c.xmp b.png in/ in/a.jpg");
        assert_eq!(ordered(true), " alone.xmp a.jpg a.jpg.xmp a.XMP b.jpg b.png b.xmp c.JPG c.NEF c.JPG.xmp c.xmp v.mp4 in/ in/a.jpg");
    }
}
