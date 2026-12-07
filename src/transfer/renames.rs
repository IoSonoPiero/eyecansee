//! The items a move on one device makes as renames (`renames`, `renamed_on_device`), out of
//! `paste`: what a rename cannot move is copied and deleted after it.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Instant;

use super::{Clip, Planned, Progress, keep_thumbnail, originals, through_pc};
use crate::replaced::Renamed;
use crate::source::{Deletion, Error, Store, name, parent};
use crate::thumbcache;

/// The items of a paste on the same device that a move makes as renames (`renamed_on_device`),
/// counted in the window as files and bytes (their sizes asked only on a phone, where between its
/// storages each one is done by the phone and can take minutes, `mtp::across`); the folder they go
/// to is read again after each, so what arrived shows (Piero, 25/11: it showed only at the end).
/// What is left to copy.
pub(super) async fn renames(clip: &Clip, (to, to_dir, same): (&Store, &str, bool), plan: Vec<Planned>, p: &Progress, gone: &mut Vec<String>) -> Result<Vec<Planned>, Error> {
    let mut copies = Vec::new();
    let mut told = HashSet::new();
    let renamed = |e: &Planned| clip.cut && same && !(e.2 && e.1.ends_with('/'));
    let phone = matches!(to, Store::Mtp(_));
    // All the sizes first, so the total is right from the start (it grew file by file). A big
    // file to the phone's other storage is copied through this computer and then deleted
    // (`through_pc`), decided here: a rename refused later would come after the item it replaces
    // was deleted.
    let mut sizes = Vec::new();
    for e in &plan {
        let size = if phone && renamed(e) && !e.0.is_empty() && !e.0.ends_with('/') { clip.op.size(&e.0).await.unwrap_or(0) } else { 0 };
        sizes.push((renamed(e) && !(phone && through_pc::by_computer(size, &e.0, &e.1, None))).then_some(size));
    }
    if sizes.iter().any(Option::is_some) {
        p.files_total.store(sizes.iter().flatten().count(), Ordering::Relaxed);
        p.total.store(sizes.iter().flatten().sum(), Ordering::Relaxed);
        let _ = p.started.set(Instant::now());
    }
    for ((src, dest, exists, sides), size) in plan.into_iter().zip(sizes) {
        if let Some(size) = size {
            // Cancel stops before the next one (audit T.1 of 27/11: between the storages of a phone
            // each file takes the phone a while, and all of them went); those moved stay moved.
            if p.cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            *p.current.lock().unwrap() = name(&src).to_string();
            let made = (!src.is_empty()).then(|| dest.clone());
            let folder = src.ends_with('/');
            match renamed_on_device(clip, (to, to_dir, &mut told), (src, dest, exists, sides), (gone, p)).await? {
                Some(entry) => {
                    p.total.fetch_sub(size, Ordering::Relaxed);
                    p.files_total.fetch_sub(1, Ordering::Relaxed);
                    copies.push(entry);
                }
                None => {
                    p.made.lock().unwrap().extend(made);
                    p.files.fetch_add(1, Ordering::Relaxed);
                    p.folders_moved.fetch_add(usize::from(folder), Ordering::Relaxed);
                    p.done.fetch_add(size, Ordering::Relaxed);
                    p.touched.lock().unwrap().push(to_dir.to_string());
                }
            }
            continue;
        }
        copies.push((src, dest, exists, sides));
    }
    Ok(copies)
}

/// A move on the same device, as a rename, the photo's sidecars after it (`paste`). What a rename
/// cannot move is returned to be copied and deleted: the photo with its sidecars, or the sidecars
/// alone once the photo moved. `told`: the folders of the files already told apart from `to_dir`
/// (`originals::not_the_same`), once per folder: whether `to_dir` is the folder of a file reached
/// through a link does not change from one file to the next.
pub(super) async fn renamed_on_device(clip: &Clip, (to, to_dir, told): (&Store, &str, &mut HashSet<String>), (src, dest, mut exists, sides): Planned, (gone, p): (&mut Vec<String>, &Progress)) -> Result<Option<Planned>, Error> {
    // Phones, servers and gvfs rename only onto a free name: what is there goes first.
    let overwrites = |d: &str| to.local_file(d).is_none() || to.gvfs(d);
    // On this computer a rename replaces a file: one not seen as there, as one with other capitals
    // where they do not count, is never renamed over (#204).
    let unseen = |d: &str, there: bool| !there && to.local_file(d).is_some_and(|f| f.symlink_metadata().is_ok());
    if unseen(&dest, exists) || sides.iter().any(|(_, d, there)| unseen(d, *there)) {
        return Err(("error-exists", name(&dest).to_string()));
    }
    if exists && overwrites(&dest) {
        // On FTP the item there may be the original itself, through a link (audit F.1 of 27/11).
        if originals::places_unknown(to) && told.insert(parent(&src)) {
            originals::not_the_same(&clip.op, &src, to, &dest).await?;
        }
        to.delete(&dest, Deletion::Permanent).await?;
        exists = false;
    }
    let thumb = (!src.ends_with('/')).then(|| thumbcache::stored(&clip.base, &src)).flatten();
    match crate::replaced::renamed(&clip.op, &src, (to, to_dir, &dest), exists, p).await? {
        Renamed::Moved => {}
        Renamed::Copy => return Ok(Some((src, dest, exists, sides))),
        // Left where it is, with its sidecars, and said at the end: nothing to copy.
        Renamed::Kept => return Ok(Some((String::new(), String::new(), false, Vec::new()))),
    }
    keep_thumbnail(thumb, &dest, None);
    gone.push(src.clone());
    p.arrived(&src, &dest);
    let mut left = Vec::new();
    for (s, d, mut there) in sides {
        if there && overwrites(&d) {
            to.delete(&d, Deletion::Permanent).await?;
            there = false;
        }
        match crate::replaced::renamed(&clip.op, &s, (to, to_dir, &d), there, p).await? {
            Renamed::Moved => p.arrived(&s, &d),
            Renamed::Copy => left.push((s, d, there)),
            Renamed::Kept => {}
        }
    }
    // The photo moved already: its sidecars are copied alone, as files of no photo, after it.
    Ok((!left.is_empty()).then(|| (String::new(), String::new(), false, left)))
}
