//! The items a move on one device makes as renames (`renames`, `renamed_on_device`), out of
//! `paste`: what a rename cannot move is copied and deleted after it.

use std::sync::atomic::Ordering;
use std::time::Instant;

use super::{Clip, Planned, Progress, across, asked, keep_thumbnail, last_look, through_pc};
use crate::replaced::Renamed;
use crate::source::{Deletion, Error, Store, aside_name, given_back, name};
use crate::thumbcache;

/// Whether a move makes the item `e` of the plan as a rename (`renames`): on the same device,
/// unless a folder has to merge into an existing one.
pub(super) fn renamed(clip: &Clip, same: bool, e: &Planned) -> bool {
    clip.cut && same && !(e.2 && e.1.ends_with('/'))
}

/// The items of a paste on the same device that a move makes as renames (`renamed_on_device`),
/// counted in the window as files and bytes (their sizes asked only on a phone, whose files change
/// storage through this computer, `across`, or by the phone itself, `mtp::across`); the folder they go
/// to is read again after each, so what arrived shows (Piero, 25/11: it showed only at the end).
/// What is left to copy. Every check that can stop the move was made before (`super::checked`).
pub(super) async fn renames(clip: &Clip, (to, to_dir, same): (&Store, &str, bool), plan: Vec<Planned>, p: &Progress, gone: &mut Vec<String>) -> Result<Vec<Planned>, Error> {
    let mut copies = Vec::new();
    let renamed = |e: &Planned| renamed(clip, same, e);
    let phone = matches!(to, Store::Mtp(_));
    // All the sizes first, so the total is right from the start (it grew file by file). A file to
    // the phone's other storage is copied through this computer and then deleted (`across`, a big
    // one `through_pc`), decided here, before anything is renamed or put aside.
    let mut sizes = Vec::new();
    for e in &plan {
        let size = if phone && renamed(e) && !e.0.is_empty() && !e.0.ends_with('/') { last_look::size(clip, &e.0, to, p).await.unwrap_or(0) } else { 0 };
        let copied = phone && (through_pc::by_computer(size, &e.0, &e.1, None) || across::loses_its_date(&e.0, &e.1, p));
        sizes.push((renamed(e) && !copied).then_some(size));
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
            let (item, folder) = (src.clone(), src.ends_with('/'));
            let r = renamed_on_device(clip, (to, to_dir), (src, dest, exists, sides), (gone, p)).await;
            if let Ok(Some(entry)) = r {
                p.total.fetch_sub(size, Ordering::Relaxed);
                p.files_total.fetch_sub(1, Ordering::Relaxed);
                copies.push(entry);
                continue;
            }
            // Stopped between a photo and its sidecar (the cable, P267): the photo moved, and counts.
            if r.is_ok() || gone.last() == Some(&item) {
                p.made.lock().unwrap().extend(made);
                p.files.fetch_add(1, Ordering::Relaxed);
                p.folders_moved.fetch_add(usize::from(folder), Ordering::Relaxed);
                p.done.fetch_add(size, Ordering::Relaxed);
                p.touched.lock().unwrap().push(to_dir.to_string());
            }
            r?;
            continue;
        }
        copies.push((src, dest, exists, sides));
    }
    Ok(copies)
}

/// A move on the same device, as a rename, the photo's sidecars after it (`paste`). What a rename
/// cannot move is returned to be copied and deleted: the photo with its sidecars, or the sidecars
/// alone once the photo moved. On FTP the item there was told apart from the original before
/// (`originals::not_onto_itself`).
pub(super) async fn renamed_on_device(clip: &Clip, (to, to_dir): (&Store, &str), (src, dest, exists, sides): Planned, (gone, p): (&mut Vec<String>, &Progress)) -> Result<Option<Planned>, Error> {
    // On this computer a rename replaces a file: one not seen as there, as one with other capitals
    // where they do not count, is never renamed over (#204). Not one the disk refuses the name of, and
    // takes for another item: the copy says so.
    let refused = |d: &str, f: &std::path::Path| !to.gvfs(d) && crate::source::refused::refuses(f);
    let unseen = |d: &str, there: bool| !there && to.local_file(d).is_some_and(|f| f.symlink_metadata().is_ok() && !refused(d, &f));
    if unseen(&dest, exists) || sides.iter().any(|(_, d, there)| unseen(d, *there)) {
        return Err(("error-exists", name(&dest).to_string()));
    }
    let thumb = (!src.ends_with('/')).then(|| thumbcache::stored(&clip.base, &src)).flatten();
    #[cfg(test)]
    asked::turn(&dest);
    let (renamed, exists) = renamed_or_kept(clip, &src, (to, to_dir, &dest), exists, p).await?;
    match renamed {
        Renamed::Moved => {}
        Renamed::Copy => return Ok(Some((src, dest, exists, sides))),
        // Left where it is, with its sidecars, and said at the end: nothing to copy.
        Renamed::Kept => return Ok(Some((String::new(), String::new(), false, Vec::new()))),
    }
    keep_thumbnail(thumb, &dest, None);
    gone.push(src.clone());
    p.arrived(&src, &dest);
    let mut left = Vec::new();
    for (s, d, there) in sides {
        let (renamed, there) = renamed_or_kept(clip, &s, (to, to_dir, &d), there, p).await?;
        match renamed {
            Renamed::Moved => p.arrived(&s, &d),
            Renamed::Copy => left.push((s, d, there)),
            Renamed::Kept => {}
        }
    }
    // The photo moved already: its sidecars are copied alone, as files of no photo, after it.
    Ok((!left.is_empty()).then(|| (String::new(), String::new(), false, left)))
}

/// `renamed_over`; over a file changed since the answer (INCSOS) `src` stays where it is, said at the end.
async fn renamed_or_kept(clip: &Clip, src: &str, at: (&Store, &str, &str), there: bool, p: &Progress) -> Result<(Renamed, bool), Error> {
    match renamed_over(clip, src, at, there, p).await {
        Err(e) if e.0 == crate::replace::seen::CHANGED => {
            p.not_replaced.lock().unwrap().push((src.to_string(), at.2.to_string(), e));
            Ok((Renamed::Kept, true))
        }
        r => r,
    }
}

/// `src` renamed `dest` (`replaced::renamed`); `there`: an item is at `dest`. Phones, servers and
/// gvfs rename only onto a free name: there the item steps aside under its hidden name
/// (`source::aside_name`) and is deleted only once `src` has its name; a rename that fails gives
/// it its name back (TFD, Piero, 16/12: it was deleted first, and lost when the rename failed).
/// With whether an item is at `dest` now, for the copy of what the rename did not move. An item that
/// would go for good stays when it changed since the answer: an error (`replace::seen::CHANGED`).
pub(super) async fn renamed_over(clip: &Clip, src: &str, (to, to_dir, dest): (&Store, &str, &str), there: bool, p: &Progress) -> Result<(Renamed, bool), Error> {
    // Not over a file being saved, in any window: as a copy over it (`replace::write_here`, audit 30/12 E.29).
    let _alone = if there { crate::save_lock::alone(to, dest)? } else { None };
    if there && p.replaced.how(to, dest).is_none() {
        asked::of(dest, p).still(dest, to.stamp(dest)).await?;
    }
    let renamed = if !there || (to.local_file(dest).is_some() && !to.gvfs(dest)) {
        (crate::replaced::renamed(&clip.op, src, (to, to_dir, dest), there, p).await?, there)
    } else {
        // `Store::recover`, at a listing of the folder meanwhile, would give the item aside its name back.
        let _saving = crate::save_lock::saving(to, vec![dest.to_string()]);
        renamed_aside(clip, src, (to, to_dir, dest), p).await?
    };
    if renamed.0 == Renamed::Moved {
        asked::replaced(dest, p);
    }
    Ok(renamed)
}

/// `renamed_over` with the item at `dest` put aside first.
async fn renamed_aside(clip: &Clip, src: &str, (to, to_dir, dest): (&Store, &str, &str), p: &Progress) -> Result<(Renamed, bool), Error> {
    let old = aside_name(dest);
    let mut sides = crate::aside_back::Sides::of(to, dest).await;
    match crate::replace::aside(to, dest, &old).await {
        Ok(true) => {}
        // Gone since it was seen: the name is free.
        Ok(false) => return Ok((crate::replaced::renamed(&clip.op, src, (to, to_dir, dest), false, p).await?, false)),
        // It stays as it is, and `src` is copied over it as over any file there
        // (`replace::write_replacing`).
        Err(e) => {
            if let Some(gone) = crate::mtp::stops(&[to], &e).await {
                return Err(gone);
            }
            log!("move {src:?}: {dest:?} not put aside ({e:?}), copied over it");
            return Ok((Renamed::Copy, true));
        }
    }
    sides.aside(to).await;
    let r = crate::replaced::renamed(&clip.op, src, (to, to_dir, dest), false, p).await;
    if matches!(r, Ok(Renamed::Moved)) {
        #[cfg(test)]
        crate::aside_back::tests::in_place();
        if let Err(e) = to.delete(&old, Deletion::Permanent).await {
            log!("move {src:?}: the file replaced kept as {old:?}: {e:?}");
            sides.back_or_with(to, &old).await;
        } else {
            sides.back(to).await;
        }
        return Ok((Renamed::Moved, false));
    }
    // Not moved: back under its name, never over an item (`Store::rename`). If that fails it stays
    // aside, and gets its name back at the next listing of its folder (`Store::recover`).
    if let Err(e) = given_back(to.rename(&old, name(dest))).await {
        log!("move {src:?}: {dest:?} left as {old:?}, its name not given back: {e:?}");
        to.left_aside(&old);
        sides.back_or_with(to, &old).await;
        return Err(e);
    }
    sides.back(to).await;
    r.map(|r| (r, true))
}
