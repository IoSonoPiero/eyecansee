//! The originals of a move between devices, deleted once copied (#194): only what was copied, the
//! folders from the bottom, each with its files, and only if nothing else is left in it. Before,
//! a folder was deleted whole at the end, and a photo taken in it while it moved went with it.
//! What stays is named in `Progress::left`, for the message at the end of the copy.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use super::{Clip, List, Planned, Progress, last_look, vanished};
use crate::source::{Deletion, Error, NOT_FOUND, SILENT, Store, given_back, name, parent};

/// Before a move writes over an item there or into a folder there (`super::checked`, before
/// anything is renamed, deleted or made: MNT, #424), for each such item of `plan`: whether it
/// would write into itself, reached in another way (#195). An item copied (`copied`: what of it is
/// copied, by source): where the real places can be compared, by them (`within`); between two
/// sources, and on an FTP server (`places_unknown`), also as `not_the_same` tells. A file a rename
/// moves (not in `copied`): on FTP as `not_the_same` tells, once per folder of origin (whether its
/// folder is reached through a link does not change from one file to the next); elsewhere a
/// rename onto itself is right, and one that fails (another disk) is checked after it
/// (`super::lists_after`). Not an item that stays anyway, with something below it left out for
/// its name.
pub(super) async fn not_onto_itself(clip: &Clip, (to, to_base, same): (&Store, &str, bool), plan: &[Planned], copied: &HashMap<String, List>, p: &Progress) -> Result<(), Error> {
    if !clip.cut {
        return Ok(());
    }
    let mut told = HashSet::new();
    for item in plan.iter().filter(|c| c.2 && !c.0.is_empty() && !super::left_below(&c.0, p)) {
        let Some(list) = copied.get(&item.0) else {
            let dir = parent(&item.0);
            if places_unknown(to) && !told.contains(&dir) {
                // Gone since the copy, it cannot be put aside: nor is it renamed (`vanished`).
                if vanished::went(&clip.op, &item.0, &clip.op.names(&dir).await.unwrap_or_default()).await {
                    continue;
                }
                told.insert(dir);
                not_the_same(&clip.op, &item.0, to, &item.1).await?;
            }
            continue;
        };
        if !same || places_unknown(to) {
            not_the_same(&clip.op, &item.0, to, &item.1).await?;
        }
        within(clip, (to, to_base), &item.0, list).await?;
    }
    Ok(())
}

/// Whether the real place of an item of `to` cannot be asked while the server may hold links: FTP
/// (audit F.1 of 27/11). An item there with the name of one moved may be that one itself, reached
/// through a link to it or to its folder: then `not_the_same` tells. Not this computer nor SFTP,
/// which tell the real places (`within`), nor a phone, which has no links.
pub(super) fn places_unknown(to: &Store) -> bool {
    matches!(to, Store::Ftp(_))
}

/// Whether a place the move of `src` writes into (`list`: its destination and what goes below
/// it) is `src` itself, or lies inside it, through a link (audit F.1 of 27/11): a folder merged into
/// a link that leads to it, or into a real folder holding such a link, a file replacing a link to
/// itself on another disk (the rename fails, so it is copied). Each file was written over itself
/// through the link, then deleted as the original. By the real places where they can be compared
/// (`dest_place`); below the item, files only on this computer, where it costs no request (not
/// under gvfs, where each look is slow): on a server a folder each.
pub(super) async fn within(clip: &Clip, (to, to_base): (&Store, &str), src: &str, list: &[(String, String, u64)]) -> Result<(), Error> {
    if let (Store::Ftp(_), Store::Ftp(server)) = (&clip.op, to)
        && clip.base == to_base
    {
        return within_ftp(clip, (to, server), src, list).await;
    }
    let mut top = None;
    for (i, (from, dest, _)) in list.iter().enumerate() {
        let cheap = to.local_file(dest).is_some() && !to.gvfs(dest);
        if !(i == 0 || from.ends_with('/') || cheap) {
            continue;
        }
        let Some(there) = super::dest_place(clip, to, to_base, dest).await else { continue };
        if top.is_none() {
            top = Some(super::real_place(&clip.op, src).await);
        }
        if top.as_ref().and_then(Option::as_ref).is_some_and(|t| there.starts_with(t)) {
            log!("move: {src:?} would write into itself through {dest:?} ({there:?})");
            return Err(("error-move-same-item", name(src).to_string()));
        }
    }
    Ok(())
}

/// `within` on one FTP server, which tells no real place (FCU, 19/12): by the `unique` of MLST, a
/// folder the move writes into that is a folder of `src`, reached through a link (`f1-to/album/2024`
/// a link to the `2024` moved: each file was written over itself, then deleted as the original).
/// Folders only, one request each; where the server gives no `unique` (no MLST, as vsftpd), by the
/// links it lists (`links_into`).
async fn within_ftp(clip: &Clip, (to, server): (&Store, &crate::ftp::Server), src: &str, list: &[(String, String, u64)]) -> Result<(), Error> {
    let folders = || list.iter().filter(|(from, _, _)| from.ends_with('/'));
    let mut own = HashSet::new();
    for (from, _, _) in folders() {
        match server.unique(from).await {
            Some(u) => own.insert(u),
            None => return links_into(clip, (to, server), src, list).await,
        };
    }
    for (_, dest, _) in folders() {
        if server.unique(dest).await.is_some_and(|u| own.contains(&u)) {
            log!("move: {src:?} would write into itself through {dest:?} (the same unique)");
            return Err(("error-move-same-item", name(src).to_string()));
        }
    }
    Ok(())
}

/// `within_ftp` where the server gives no `unique`: in each folder the move writes into that is
/// there already, the links to folders it lists (one listing each), where the move writes through
/// one, told by putting `src` aside (`not_the_same`): a link that leads into it cannot be entered
/// meanwhile. The folder of arrival itself was told already (`not_onto_itself`).
async fn links_into(clip: &Clip, (to, server): (&Store, &crate::ftp::Server), src: &str, list: &[(String, String, u64)]) -> Result<(), Error> {
    let dests: HashSet<&str> = list.iter().filter(|(from, _, _)| from.ends_with('/')).map(|(_, dest, _)| dest.as_str()).collect();
    for dest in list.iter().filter(|(from, _, _)| from.ends_with('/')).map(|(_, dest, _)| dest) {
        let links = match server.folder_links(dest).await {
            Ok(links) => links,
            Err((NOT_FOUND, _)) => continue,
            Err(e) => return Err(e),
        };
        for link in links.iter().filter(|l| dests.contains(l.as_str())) {
            log!("move: {src:?} writes through the link {link:?}: told by putting it aside");
            not_the_same(&clip.op, src, to, link).await?;
        }
    }
    Ok(())
}

/// Before the original `src` of a move is copied over `dest` of another source, replacing it or
/// merging into it (`paste`, before anything is written): whether the two are one and the same,
/// reached in two ways where the real places cannot be compared (the same server through SFTP and
/// FTP, a NAS through gvfs and SFTP; #195). The original steps aside under a hidden name for a
/// moment: if `dest` goes with it, they are one, the original gets its name back and the move
/// stops, saying so; copied over itself, it would have been written over and then deleted as the
/// original. A source that cannot rename stops too: it cannot be told. A folder `dest` still
/// listed but no longer to be entered while the original is aside, and again once it is back, is
/// a link to it (audit F.1 of 27/11): a link stays listed when what it leads to is gone.
/// Meanwhile the original put aside is held as one being saved (`save_lock::saving`): a listing of its folder
/// (the grid reads it again) would give it its name back halfway (`Store::recover`, which puts
/// back one left by a move stopped there, audit F.7 of 27/11), and it would be told as not the same.
pub(super) async fn not_the_same(from: &Store, src: &str, to: &Store, dest: &str) -> Result<(), Error> {
    let _held = crate::save_lock::saving(from, vec![src.trim_end_matches('/').to_string()]);
    aside_and_back(from, src, to, dest).await
}

/// `not_the_same`, the original held. Each rename checked on the names of its folder (`renamed`):
/// one made whose answer was lost goes on; an original that may be left under its hidden name is
/// remembered, for the next listing of its folder to give its name back (`Store::left_aside`).
/// One whose name is too long for its hidden name whole is not put aside: the move stops.
async fn aside_and_back(from: &Store, src: &str, to: &Store, dest: &str) -> Result<(), Error> {
    let own = name(src);
    if !crate::trash::moving_name_whole(own) {
        log!("move: {src:?} not put aside to tell it from {dest:?}: its name too long for a hidden name whole");
        return Err(("error-move-not-told", own.to_string()));
    }
    let hidden = crate::trash::moving_name(src);
    let aside = match renamed(from, src, name(&hidden)).await {
        Ok(aside) => aside,
        Err(not) => {
            log!("move: {src:?} not put aside to tell it from {dest:?}: {:?}", not.error);
            if !not.read {
                // A folder's path ends in "/": the listing that looks for it asks it as a folder.
                from.left_aside(&format!("{hidden}{}", if src.ends_with('/') { "/" } else { "" }));
            }
            return Err(not_told(own, not));
        }
    };
    let still = to.names(&parent(dest)).await.map(|n| n.contains(name(dest)));
    let shut = matches!(still, Ok(true)) && dest.ends_with('/') && !to.is_dir(dest).await;
    let back = given_back(renamed(from, &aside, own)).await;
    log!("move: {src:?} aside, {dest:?} still there: {still:?}, not to be entered: {shut}; back: {:?}", back.as_ref().map_err(|n| &n.error));
    if let Err(not) = back {
        from.left_aside(&aside);
        return Err(not.error);
    }
    match still {
        Ok(true) if shut && to.is_dir(dest).await => Err(("error-move-same-item", own.to_string())),
        Ok(true) => Ok(()),
        Ok(false) => Err(("error-move-same-item", own.to_string())),
        Err(e) => Err(e),
    }
}

/// A rename that answered an error and was not made, as far as the names of its folder tell
/// (`renamed`).
struct NotRenamed {
    error: Error,
    /// Whether the folder could be read: if not, where the item is cannot be told.
    read: bool,
}

/// `path` renamed `new_name` in its folder (`Store::rename`): the new path. An error is checked on
/// the names of the folder, read anew: a server or a phone that renamed and lost its answer (a
/// connection closed before it; on a server tried again on a new connection, which then found
/// nothing to rename) said an error for a rename made. The new name there and the old one gone:
/// made. Both names missing, the new path is asked itself (`Store::there`): a server may leave
/// the hidden names out of its listings (vsftpd, D14 of 16/12), and the original stayed hidden
/// there while the move said it had stayed where it was.
async fn renamed(from: &Store, path: &str, new_name: &str) -> Result<String, NotRenamed> {
    let error = match from.rename(path, new_name).await {
        Ok(to) => return Ok(to),
        Err(e) => e,
    };
    let dir = parent(path);
    let to = format!("{dir}{new_name}{}", if path.ends_with('/') { "/" } else { "" });
    match from.names(&dir).await {
        Ok(names) if names.contains(new_name) && !names.contains(name(path)) => {
            log!("move: {path:?} renamed {new_name:?}, its answer lost: {error:?}");
            Ok(to)
        }
        // "Already exists" is said before any rename: the item there is another one (#459).
        Ok(names) if error.0 != "error-exists" && !names.contains(new_name) && !names.contains(name(path)) && from.there(&to).await => {
            log!("move: {path:?} renamed {new_name:?}, its answer lost and the new name not listed: {error:?}");
            Ok(to)
        }
        Ok(_) => Err(NotRenamed { error, read: true }),
        Err(e) => {
            log!("move: {path:?} not renamed {new_name:?} ({error:?}), and its folder not read: {e:?}");
            Err(NotRenamed { error, read: false })
        }
    }
}

/// What a move says when its original `own` could not be put aside to tell it from the item there
/// (`aside_and_back`): it stops before anything is copied, and the original stayed where it was.
/// Where its folder could not be read (the connection gone), where it is cannot be told: the
/// error of the connection (Piero, 7/12).
fn not_told(own: &str, not: NotRenamed) -> Error {
    if !not.read {
        return not.error;
    }
    ("error-move-not-told", own.to_string())
}

/// Deletes the original `src` of an item moved between devices. `copied`: what of it was copied
/// (a folder: itself, then the folders and files found below it, as listed before the copy).
/// Whether `src` itself went. For a folder the copy box says how many files went (`Removing`), and
/// Cancel stops between two of them: what has not gone stays. The files that stay, one that could
/// not go (`remove_file`) or those not reached when it stops, are in `Progress::kept`.
pub(super) async fn delete(from: &Store, src: &str, copied: &[String], p: &Progress) -> Result<bool, Error> {
    if !src.ends_with('/') {
        let r = remove_file(from, src, p).await;
        if !matches!(r, Ok(true)) {
            p.kept.fetch_add(1, Ordering::Relaxed);
        }
        return r;
    }
    let before = p.kept.load(Ordering::Relaxed);
    p.removed.store(0, Ordering::Relaxed);
    let r = delete_folder(from, src, copied, p).await;
    if r.is_err() {
        let files = copied.iter().filter(|f| !f.ends_with('/')).count();
        p.kept.store(before + files.saturating_sub(p.removed.load(Ordering::Relaxed)), Ordering::Relaxed);
    }
    r
}

/// Deletes the original file `path` of a move, copied whole: whether it went. One that cannot go
/// (open in another program, its folder protected) stays, and the move goes on (D246: the first
/// one stopped it, and the files after it stayed too), unless the source answers nothing any more
/// (`source_gone`) or its folder cannot be reached either (as `super::left_out`). Not found: gone meanwhile, nothing to keep; but
/// an FTP server may answer so for a file it does not let go (vsftpd), which is still there then.
/// On this computer one no longer of the size copied, or of the date it had before (audit 30/12 F30b.1),
/// stays too: another program wrote in it since, and the copy does not have that (SPG, 24/12); on a server
/// or a phone, `last_look`.
async fn remove_file(from: &Store, path: &str, p: &Progress) -> Result<bool, Error> {
    // OpenDAL says "deleted" of a file of this computer that is not there: so it would of every one
    // on a disk taken out, still there with it (D16D). Its folder tells the two apart; the delete is
    // asked all the same, for a link that leads nowhere.
    if from.local_file(path).is_some() {
        match from.size_now(path).await {
            Err((NOT_FOUND, _)) => {
                if let Err(gone) = from.check_dir(&parent(path)).await {
                    log!("move: {path:?} not there, nor its folder ({gone:?}): stopping");
                    return Err(gone);
                }
            }
            Ok(now) => {
                if let Some(why) = last_look::written_since(from, path, now, p).await {
                    log!("move: {path:?} copied, but it stays: {why}, {now} bytes now, {:?} copied", p.last.size(path));
                    // A sidecar whose photo has just gone: named, or nobody would know it is there alone (R06.1).
                    if is_xmp(path) {
                        last_look::found_changed(path, why, p);
                    }
                    return Ok(false);
                }
            }
            Err(_) => {}
        }
    }
    let gone = match from.local_file(path) {
        Some(_) => from.delete(path, Deletion::Permanent).await.map(|()| true),
        None => last_look::delete(from, path, p).await,
    };
    let e = match gone {
        Ok(went) => {
            if went {
                p.last.gone(path);
            }
            return Ok(went);
        }
        Err(e) if e.0 == "error-cancelled" => return Err(e),
        Err((NOT_FOUND, _)) if !from.there(path).await => {
            p.last.gone(path);
            return Ok(true);
        }
        Err(e) => e,
    };
    if source_gone(&e) {
        log!("move: {path:?} not removed ({e:?}), the source gone or silent: stopping");
        return Err(e);
    }
    if let Err(gone) = from.check_dir(&parent(path)).await {
        log!("move: {path:?} not removed ({e:?}), and its folder cannot be reached ({gone:?}): stopping");
        return Err(e);
    }
    log!("move: {path:?} copied, but it stays: {e:?}");
    // Its name given to a link too (`ftp::Server::delete`, LISTLN): the end of the move says so.
    if crate::ftp::stopped::ours(&e) {
        let _ = p.kept_why.set(e);
    }
    Ok(false)
}

fn is_xmp(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".xmp")
}

/// Whether `e` says the source is gone or answers nothing: nothing more is asked of it, each call
/// would wait again (a phone, 30 s). Told by the error, not by `check_dir`: a phone's answers from
/// what is remembered of it (`mtp::Phone::check_dir`), as if it were still there.
pub(super) fn source_gone(e: &Error) -> bool {
    crate::mtp::unanswering(e) || e.0 == SILENT || crate::place_watch::NO_PHONE.contains(&e.0) || crate::place_watch::out_of_reach(e)
}

/// The sidecars a move copied with their photos, each to go after its photo, and only if that went:
/// a photo that stays keeps its own. One shared by two photos (TD13) waits for both.
pub(super) struct Sides<'a> {
    of: &'a HashMap<String, Vec<String>>,
    /// The photos still there, by sidecar.
    photos: HashMap<&'a str, usize>,
    copied: Vec<&'a str>,
    /// Those written in since they were copied (`written_again`).
    again: HashSet<&'a str>,
}

impl<'a> Sides<'a> {
    /// `of`: the sidecars by photo (`super::sidecars`); `copies`: the items copied.
    pub(super) fn new(of: &'a HashMap<String, Vec<String>>, copies: &[Planned]) -> Self {
        let mut photos = HashMap::new();
        for side in copies.iter().filter_map(|c| of.get(&c.0)).flatten() {
            *photos.entry(side.as_str()).or_insert(0) += 1;
        }
        Sides { of, photos, copied: Vec::new(), again: HashSet::new() }
    }

    /// Whether a sidecar of the photo `src`, about to go, was written in since it was copied
    /// (`last_look::sidecar_stays`): the photo stays with it. Counted as in `photo_went`.
    pub(super) async fn written_again(&mut self, from: &Store, src: &str, p: &Progress) -> Result<bool, Error> {
        let mut stays = false;
        for side in self.of.get(src).into_iter().flatten().map(String::as_str) {
            if !self.again.contains(side) {
                if !self.copied.contains(&side) || !last_look::sidecar_stays(from, side, p).await? {
                    continue;
                }
                self.again.insert(side);
                for n in [&p.files, &p.files_total, &p.kept] {
                    n.fetch_add(1, Ordering::Relaxed);
                }
            }
            stays = true;
        }
        Ok(stays)
    }

    /// Whether the sidecar `side` is of one photo only.
    pub(super) fn only(&self, side: &str) -> bool {
        self.of.values().filter(|of| of.iter().any(|s| s == side)).count() == 1
    }

    /// The sidecar `side` was copied whole.
    pub(super) fn copied(&mut self, side: &'a str) {
        self.copied.push(side);
    }

    /// The photo `src` went ("": moved before, by a rename): the sidecars copied that no photo
    /// still there has go. One that cannot go is counted as a file of its own, moved with its photo
    /// in the count of the files: copied, not moved.
    pub(super) async fn photo_went(&mut self, from: &Store, src: &str, p: &Progress) -> Result<(), Error> {
        for side in self.of.get(src).into_iter().flatten() {
            if let Some(n) = self.photos.get_mut(side.as_str()) {
                *n -= 1;
            }
        }
        let (stay, go): (Vec<_>, Vec<_>) = self.copied.drain(..).partition(|s| self.photos.get(s).is_some_and(|n| *n > 0));
        self.copied = stay;
        for side in go {
            if !remove_file(from, side, p).await? {
                for n in [&p.files, &p.files_total, &p.kept] {
                    n.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        Ok(())
    }
}

/// `delete` of a folder.
async fn delete_folder(from: &Store, src: &str, copied: &[String], p: &Progress) -> Result<bool, Error> {
    let links = Links::find(from, src, copied, p).await?;
    let files: Vec<&String> = copied.iter().filter(|f| !f.ends_with('/') && !links.through(&parent(f))).collect();
    let _removing = Removing::start(p, files.len());
    let mut folders: Vec<&String> = copied.iter().filter(|f| f.ends_with('/')).collect();
    // From the bottom: a folder after everything below it. Every file copied is in a folder of the
    // list (the walk gives a folder before what it holds).
    folders.sort_by_key(|f| std::cmp::Reverse(f.matches('/').count()));
    let walked: HashSet<&str> = folders.iter().map(|f| f.as_str()).collect();
    // Never one reached through a link: it stays.
    let own = folders.iter().filter(|f| !links.through(f)).filter_map(|f| from.local_file(f).filter(|_| !from.gvfs(f)));
    let _opened = match (from.local_file(src).filter(|_| !from.gvfs(src)), p.moved_to.get().cloned()) {
        (Some(top), Some(to)) => {
            let own: Vec<_> = own.collect();
            Some(crate::source::off(move || super::other_disk::two(&top, &to).then(|| super::other_disk::Opened::new(own))).await?)
        }
        _ => None,
    };
    let mut went = false;
    for dir in folders {
        let gone = if links.gone.contains(dir) {
            true
        } else if links.top(dir) {
            remove_link(from, dir, copied, p).await
        } else if links.through(dir) {
            false
        } else {
            let here: Vec<&str> = files.iter().filter(|f| parent(f) == *dir).map(|f| f.as_str()).collect();
            remove_folder(from, dir, &here, &walked, p).await?
        };
        if gone {
            p.last.gone(dir);
        }
        went |= gone && dir == src;
    }
    Ok(went)
}

/// The phase of removing the originals of a folder, for the copy box: on while it lives.
struct Removing<'a>(&'a Progress);

impl<'a> Removing<'a> {
    fn start(p: &'a Progress, files: usize) -> Self {
        p.removed.store(0, Ordering::Relaxed);
        p.removing.store(files, Ordering::Relaxed);
        Removing(p)
    }
}

impl Drop for Removing<'_> {
    fn drop(&mut self) {
        self.0.removing.store(0, Ordering::Relaxed);
    }
}

/// The folder `dir` of a move and the files copied in it, `here` (its folders below went first),
/// one by one, then the folder if nothing else is in it: whether it went. Cancel stops between two
/// files. Never the folder whole with its files: on a phone that took the files written into it
/// shortly before the request too (POCO X6 Pro, 2026-11-21: 300 files went in 1.9 s instead of
/// 5.4 s, but files written in the 0.4 s before went with them). MTP does one request at a time.
/// A file that cannot go stays (`remove_file`), and a photo keeps its sidecars, which go last; one written in
/// since it was copied keeps its photos there (R06.1).
async fn remove_folder(from: &Store, dir: &str, here: &[&str], walked: &HashSet<&str>, p: &Progress) -> Result<bool, Error> {
    let (sides, others): (Vec<&str>, Vec<&str>) = here.iter().partition(|f| is_xmp(f));
    let copied: HashSet<&str> = sides.iter().copied().collect();
    let (mut stay, mut again) = (HashSet::new(), HashSet::new());
    // A photo left out of the copy stays: its sidecars with it (SPX, 24/12).
    let mut held: HashSet<String> = left_out(dir, p).iter().flat_map(|photo| crate::sidecar::names(photo)).collect();
    p.last.going(others.iter().chain(&sides).copied());
    for file in others.into_iter().chain(sides) {
        if p.cancel.load(Ordering::Relaxed) {
            return Err(("error-cancelled", String::new()));
        }
        for side in crate::sidecar::names(file).into_iter().filter(|s| copied.contains(s.as_str())) {
            if again.contains(&side) || !held.contains(&side) && last_look::sidecar_stays(from, &side, p).await? {
                held.insert(file.to_string());
                again.insert(side);
            }
        }
        if held.contains(file) {
            log!("move: {file:?} stays with its photo");
        } else if remove_file(from, file, p).await? {
            p.removed.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        p.kept.fetch_add(1, Ordering::Relaxed);
        held.extend(crate::sidecar::names(file));
        stay.insert(file);
    }
    remove_if_empty(from, dir, (walked, &stay), p).await
}

/// The files of the folder `dir` left out of the copy, as `super::failed` tells them, those whose name the
/// phone refused, and the links not followed.
fn left_out(dir: &str, p: &Progress) -> Vec<String> {
    let mut out: Vec<String> = p.failed.lock().unwrap().iter().map(|(path, _)| path.clone()).collect();
    out.extend(p.not_replaced.lock().unwrap().iter().map(|(path, _, _)| path.clone()));
    out.extend(p.refused.lock().unwrap().iter().cloned());
    out.extend(p.links_skipped.lock().unwrap().iter().cloned());
    out.retain(|path| parent(path) == dir);
    out
}

/// A link to a folder copied through: the link goes, what it leads to stays. If it cannot go (on
/// FTP also a folder not told from a link, B2C of 19/12), it stays with what it holds: the files
/// copied from it are counted as copied but not moved (`Progress::kept`), which the end of the
/// move says; with no file in it, it is named itself (`Progress::kept_empty`, FTPVUO). Not among
/// the items that arrived during the move (`Progress::left`): that was not true (review of 19/12).
async fn remove_link(from: &Store, dir: &str, copied: &[String], p: &Progress) -> bool {
    let r = from.remove_link(dir).await;
    log!("move: link {dir:?} removed: {r:?}");
    if r.is_err() {
        let files = copied.iter().filter(|f| !f.ends_with('/') && f.starts_with(dir)).count();
        p.kept.fetch_add(files, Ordering::Relaxed);
        if files == 0 && !said_below(dir, p) {
            p.kept_empty.lock().unwrap().push(dir.trim_end_matches('/').to_string());
        }
    }
    r.is_ok()
}

/// Whether the end of the move names something of the folder `dir` that was not copied: then the
/// folder is not empty, and that message says where it stayed.
fn said_below(dir: &str, p: &Progress) -> bool {
    let below = |list: &[String]| list.iter().any(|path| path.starts_with(dir));
    below(&p.links_skipped.lock().unwrap()) || below(&p.refused.lock().unwrap()) || p.failed.lock().unwrap().iter().any(|(path, _)| path.starts_with(dir)) || p.not_replaced.lock().unwrap().iter().any(|(path, _, _)| path.starts_with(dir))
}

/// Removes the folder `dir` of a move if nothing is left in it; whether it went. What is left in it
/// and was not copied (it arrived meanwhile) goes into `Progress::left`; not the folders listed
/// (each says its own), nor the files copied that could not go (`stay`, in `Progress::kept`), nor
/// the items a message says already (names left out, links skipped, files not read). A
/// folder that looks empty and still cannot go (it holds what the listing does not show, as a
/// link that leads nowhere) is named itself.
async fn remove_if_empty(from: &Store, dir: &str, (walked, stay): (&HashSet<&str>, &HashSet<&str>), p: &Progress) -> Result<bool, Error> {
    let names = match from.names(dir).await {
        Ok(names) => names,
        Err((NOT_FOUND, _)) => return Ok(true),
        Err(e) => return Err(e),
    };
    if names.is_empty() {
        let r = from.remove_empty_dir(dir).await;
        if let Err(e) = &r {
            log!("move: {dir:?} looks empty but stays: {e:?}");
            p.left.lock().unwrap().push(dir.to_string());
        }
        return Ok(r.is_ok());
    }
    let said = |path: &str| {
        let folder = format!("{path}/");
        let named = |list: &[String]| list.iter().any(|l| *l == path || *l == folder);
        walked.contains(folder.as_str()) || stay.contains(path) || named(&p.refused.lock().unwrap()) || named(&p.links_skipped.lock().unwrap()) || super::failed(path, p) || super::failed(&folder, p)
    };
    let mut left: Vec<String> = names.iter().map(|n| format!("{dir}{n}")).filter(|path| !said(path)).collect();
    left.sort();
    log!("move: {dir:?} stays, {} items in it not copied", left.len());
    p.left.lock().unwrap().extend(left);
    Ok(false)
}

/// The folders of a moved folder reached through a link to a folder, which `walk` follows on this
/// computer and on SFTP: what is in them is not the moved folder's, it is never deleted. Told by
/// the real paths (`Store::real_path`): a folder whose real path is not the one its path gives;
/// the folder moved itself a link (16/12, FTL: its files, those of the folder it leads to, went).
/// On FTP, which can show a link as a folder, by the listings (`ftp::Teller`, `on_ftp`). Nothing
/// on a phone: no links.
#[derive(Default)]
struct Links {
    through: HashSet<String>,
    /// The links that went already (FTP, `on_ftp`).
    gone: HashSet<String>,
}

impl Links {
    /// Not when `src` cannot be told a link or not on SFTP (B1 of 18/12: its `lstat` not answered,
    /// it was taken for a folder, and what it leads to went), nor when its real path is not
    /// answered there (B1C, 19/12): then nothing goes. On this computer as before (Piero, 19/12):
    /// a real path not answered tells no link.
    async fn find(from: &Store, src: &str, copied: &[String], p: &Progress) -> Result<Links, Error> {
        if let Store::Ftp(server) = from {
            return Ok(Links::on_ftp(server, src, copied, p).await);
        }
        let mut links = Links::default();
        if from.is_link(src).await? {
            links.mark(src, copied);
            return Ok(links);
        }
        let top = match from {
            // Not answered on SFTP (B1C, 19/12): the folders reached through a link cannot be
            // told, nothing goes.
            Store::Sftp(_) => from.real_path_asked(src).await?,
            _ => from.real_path(src).await,
        };
        let Some(top) = top else { return Ok(links) };
        for dir in copied.iter().filter(|f| f.ends_with('/') && f.len() > src.len() && f.starts_with(src)) {
            let wanted = format!("{top}/{}", dir[src.len()..].trim_end_matches('/'));
            if from.real_path(dir).await.as_deref() != Some(wanted.as_str()) {
                links.through.insert(dir.clone());
            }
        }
        Ok(links)
    }

    /// On FTP each folder copied, from the top, told from a link before any file goes
    /// (`ftp::Teller`): a link goes, and nothing below it (16/12, FTL: ProFTPD with `ShowSymlinks
    /// off` lists a link to a folder as the folder, and the move deleted the files of the folder it
    /// leads to; first fault of the review of 19/12, the link chosen itself, to a folder beside
    /// it). A folder not told (a server whose listings do not say, B2C of 19/12; the connection
    /// lost) is not gone down either: it stays, its files counted as copied but not moved
    /// (`remove_link` fails), and why in `Progress::kept_why`.
    async fn on_ftp(server: &crate::ftp::Server, src: &str, copied: &[String], p: &Progress) -> Links {
        let mut links = Links::default();
        let mut dirs: Vec<&String> = copied.iter().filter(|f| f.ends_with('/') && f.starts_with(src)).collect();
        dirs.sort_by_key(|d| d.matches('/').count());
        let mut teller = server.teller();
        for dir in dirs {
            if links.through(dir) {
                continue;
            }
            match teller.link_gone(dir).await {
                Ok(false) => {}
                Ok(true) => {
                    links.mark(dir, copied);
                    links.gone.insert(dir.clone());
                }
                Err(e) => {
                    log!("move: {dir:?} not told from a link: {e:?}; nothing below it goes");
                    if crate::ftp::stopped::ours(&e) {
                        let _ = p.kept_why.set(e);
                    }
                    links.mark(dir, copied);
                }
            }
        }
        links
    }

    /// The link `link` and the folders copied below it.
    fn mark(&mut self, link: &str, copied: &[String]) {
        self.through.extend(copied.iter().filter(|f| f.ends_with('/') && f.starts_with(link)).cloned());
        self.through.insert(link.to_string());
    }

    fn through(&self, dir: &str) -> bool {
        self.through.contains(dir)
    }

    /// The link itself: reached through a link, its folder is not.
    fn top(&self, dir: &str) -> bool {
        self.through(dir) && !self.through(&parent(dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> (std::path::PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("eyecansee-originals-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("m/sub")).unwrap();
        for f in ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        (dir, op)
    }

    fn copied() -> Vec<String> {
        ["m/", "m/a.jpg", "m/b.jpg", "m/sub/", "m/sub/c.jpg"].map(String::from).to_vec()
    }

    /// The originals of a folder go, counted for the copy box while they go; the phase ends with them.
    #[test]
    fn removal_counted() {
        let (dir, op) = folder("counted");
        let p = Progress::default();
        let went = tokio::runtime::Runtime::new().unwrap().block_on(delete(&op, "m/", &copied(), &p)).unwrap();
        assert!(went);
        assert!(!dir.join("m").exists());
        assert_eq!(p.removed.load(Ordering::Relaxed), 3);
        assert_eq!(p.removing.load(Ordering::Relaxed), 0, "no longer removing");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Cancel while the originals go: what has not gone stays, folders and files.
    #[test]
    fn removal_cancelled() {
        let (dir, op) = folder("cancelled");
        let p = Progress::default();
        p.cancel.store(true, Ordering::Relaxed);
        let r = tokio::runtime::Runtime::new().unwrap().block_on(delete(&op, "m/", &copied(), &p));
        assert_eq!(r.unwrap_err().0, "error-cancelled");
        for f in ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"] {
            assert!(dir.join(f).exists(), "{f} stays");
        }
        assert_eq!(p.removing.load(Ordering::Relaxed), 0, "no longer removing");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 8/12 R2.3: the original of a move put aside for a moment, to tell it from the item it
    /// would replace (`not_the_same`), takes the lock of a save, so a listing in another window
    /// does not give it its name back halfway (`save_lock`, F8.1).
    #[test]
    fn audit_8_12_r2_3_put_aside_takes_the_lock() {
        let (dir, op) = folder("r2-3-aside");
        let (other, to) = folder("r2-3-aside-to");
        let a = op.local_file("m/a.jpg").unwrap();
        let before = crate::save_lock::taken_once(&a);
        let r = tokio::runtime::Runtime::new().unwrap().block_on(not_the_same(&op, "m/a.jpg", &to, "m/a.jpg"));
        let after = crate::save_lock::taken_once(&a);
        let back = dir.join("m/a.jpg").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&other).unwrap();
        assert!(r.is_ok(), "{r:?}");
        assert!(back, "the original back under its name");
        assert_eq!((before, after), (false, true), "lock taken");
    }

    /// 16/12, FTL (seen on FTP): a link to a folder chosen itself and moved to another device (Cut,
    /// Paste): what it leads to is copied, then only the link goes, never the files of the folder
    /// it leads to, as for a link inside a folder moved (`Links`).
    #[cfg(unix)]
    #[test]
    fn ftl_move_of_a_link_to_a_folder_itself() {
        let (dir, op) = folder("ftl-link");
        let (other, to) = folder("ftl-link-to");
        std::os::unix::fs::symlink("m", dir.join("link")).unwrap();
        let clip = Clip { op, base: "test-from://".into(), paths: vec!["link/".into()], cut: true, text: String::new() };
        let p = Progress::default();
        let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(super::super::run(&clip, &to, "test-to://", "", &HashMap::new(), &p));
        let kept: Vec<bool> = ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"].iter().map(|f| dir.join(f).exists()).collect();
        let link = dir.join("link").symlink_metadata().is_ok();
        let copied = other.join("link/a.jpg").exists();
        let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&other));
        println!("move of link/: {r:?}; files of m/ kept {kept:?}; link still there {link}; copied {copied}");
        assert_eq!(kept, [true, true, true], "the files where the link leads were deleted");
        assert_eq!(r, Ok(()));
        assert!(copied && !link, "copied {copied}, the link still there {link}");
    }

    /// Moves `paths` from `from` to an empty folder here: what `run` gives, what arrived (paths
    /// below the folder, in order), what it told.
    fn moved(name: &str, from: &Store, paths: &[&str]) -> (Vec<String>, Result<(), Error>, Vec<String>, Progress) {
        let to_dir = std::env::temp_dir().join(format!("eyecansee-originals-{name}-to-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to_dir);
        std::fs::create_dir_all(&to_dir).unwrap();
        let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(to_dir.to_str().unwrap())).unwrap());
        let clip = Clip { op: from.clone(), base: "test-from://".into(), paths: paths.iter().map(|s| s.to_string()).collect(), cut: true, text: String::new() };
        let p = Progress::default();
        let (gone, r) = tokio::runtime::Runtime::new().unwrap().block_on(super::super::run(&clip, &to, "test-to://", "", &HashMap::new(), &p));
        let mut there = Vec::new();
        let mut dirs = vec![to_dir.clone()];
        while let Some(dir) = dirs.pop() {
            // The copy of a protected folder is protected too (audit 30/12 E.51).
            #[cfg(unix)]
            protected(&dir, false);
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() { dirs.push(e.path()) } else { there.push(e.path().strip_prefix(&to_dir).unwrap().to_string_lossy().replace('\\', "/")) }
            }
        }
        there.sort();
        std::fs::remove_dir_all(&to_dir).unwrap();
        (gone, r, there, p)
    }

    /// The title and the first line of the end of a move with no list to give, in English.
    fn told(r: &Result<(), Error>, p: &Progress) -> (String, String) {
        assert!(crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), true, ["/to/"; 2], r, p).is_none(), "a list: {:?}", p.left.lock().unwrap());
        let part = crate::transfer_end::quiet_copy(&crate::i18n::I18n::new("en"), true, ["/to/"; 2], r, p);
        (part.title, part.copy.lines().next().unwrap().to_string())
    }

    fn kept(p: &Progress) -> usize {
        p.kept.load(Ordering::Relaxed)
    }

    /// The folder `dir` with no permission to delete in it.
    #[cfg(unix)]
    fn protected(dir: &std::path::Path, on: bool) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(if on { 0o555 } else { 0o755 })).unwrap();
    }

    /// D246: an original that cannot go (here its folder is protected) stays, and the others go:
    /// the first one stopped the move, which said "2 of 2 files moved" with both still there.
    #[cfg(unix)]
    #[test]
    fn d246_an_original_that_stays_does_not_stop_the_move() {
        crate::test_skip::as_a_user();
        let (dir, op) = folder("d246");
        protected(&dir.join("m/sub"), true);
        let (gone, r, there, p) = moved("d246", &op, &["m/"]);
        let left = ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"].map(|f| dir.join(f).exists());
        protected(&dir.join("m/sub"), false);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r, Ok(()));
        assert_eq!(left, [false, false, true]);
        assert_eq!(there, ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"]);
        assert!(gone.is_empty(), "{gone:?}");
        assert_eq!((kept(&p), p.left.lock().unwrap().clone()), (1, Vec::<String>::new()));
        assert_eq!(told(&r, &p), ("Partly moved".into(), "2 files moved to /to/.".into()));
    }

    /// D246 with files chosen one by one: the first cannot go, those after it move all the same
    /// (they were not even copied).
    #[cfg(unix)]
    #[test]
    fn d246_the_files_after_one_that_stays_move() {
        crate::test_skip::as_a_user();
        let (dir, op) = folder("d246-files");
        protected(&dir.join("m/sub"), true);
        let (gone, r, there, p) = moved("d246-files", &op, &["m/sub/c.jpg", "m/a.jpg", "m/b.jpg"]);
        let left = ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"].map(|f| dir.join(f).exists());
        protected(&dir.join("m/sub"), false);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((r.clone(), left, kept(&p)), (Ok(()), [false, false, true], 1));
        assert_eq!(gone, ["m/a.jpg", "m/b.jpg"]);
        assert_eq!(there, ["a.jpg", "b.jpg", "c.jpg"]);
        assert_eq!(told(&r, &p), ("Partly moved".into(), "2 files moved to /to/.".into()));
    }

    /// D246 as seen on Windows: another program holds a file of the folder open, to be read but not
    /// deleted.
    #[cfg(windows)]
    #[test]
    fn d246_a_file_open_in_another_program_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let (dir, op) = folder("d246-open");
        let held = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(dir.join("m/a.jpg")).unwrap();
        let (gone, r, there, p) = moved("d246-open", &op, &["m/"]);
        let left = ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"].map(|f| dir.join(f).exists());
        drop(held);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((r.clone(), left, kept(&p)), (Ok(()), [true, false, false], 1));
        assert_eq!(there, ["m/a.jpg", "m/b.jpg", "m/sub/c.jpg"]);
        assert!(gone.is_empty() && p.left.lock().unwrap().is_empty(), "{gone:?}");
        assert_eq!(told(&r, &p), ("Partly moved".into(), "2 files moved to /to/.".into()));
    }

    /// A server with the folder `/album` holding `files` (made-up content), and those DELE does not
    /// take away, with its answer (`fake_ftp::Tree::stuck`).
    fn server(files: &[&str], stuck: &[(&str, &'static str, bool)]) -> (Store, std::sync::Arc<std::sync::Mutex<crate::audit_family_1::fake_ftp::Tree>>) {
        use crate::audit_family_1::fake_ftp;
        let mut tree = fake_ftp::Tree::default();
        tree.folder("/album", &files.iter().map(|f| (*f, &b"made up"[..])).collect::<Vec<_>>());
        tree.stuck = stuck.iter().map(|(f, answer, shut)| (format!("/album/{f}"), (*answer, *shut))).collect();
        let (target, tree) = fake_ftp::start(tree);
        (Store::Ftp(crate::ftp::Server::shared(target)), tree)
    }

    fn still(tree: &std::sync::Mutex<crate::audit_family_1::fake_ftp::Tree>) -> Vec<String> {
        let mut files: Vec<String> = tree.lock().unwrap().files.keys().map(|f| f.trim_start_matches("/album/").to_string()).collect();
        files.sort();
        files
    }

    const DENIED: &str = "550 Permission denied";
    /// As vsftpd: read as "not found", but the file is there.
    const FAILED: &str = "550 Delete operation failed.";

    /// A photo whose original stays keeps its sidecar, also one it shares with a photo that goes
    /// (TD13); a sidecar that cannot go is a file not moved, its photo moved. Files chosen one by one.
    #[test]
    fn d246_a_photo_that_stays_keeps_its_sidecar() {
        for answer in [DENIED, FAILED] {
            let (from, tree) = server(&["p.CR2", "p.CR2.xmp", "q.CR2", "q.CR2.xmp"], &[("p.CR2", answer, false)]);
            let (gone, r, there, p) = moved("d246-pair", &from, &["album/p.CR2", "album/q.CR2"]);
            assert_eq!((r.clone(), still(&tree), kept(&p)), (Ok(()), vec!["p.CR2".to_string(), "p.CR2.xmp".into()], 1), "{answer}");
            assert_eq!(gone, ["album/q.CR2"]);
            assert_eq!(there, ["p.CR2", "p.CR2.xmp", "q.CR2", "q.CR2.xmp"]);
            assert_eq!(told(&r, &p).1, "1 file moved to /to/.");
        }
        for stays in ["p.CR2", "p.NEF"] {
            let (from, tree) = server(&["p.CR2", "p.NEF", "p.xmp"], &[(stays, DENIED, false)]);
            let (_, r, there, p) = moved("d246-shared", &from, &["album/p.CR2", "album/p.NEF"]);
            assert_eq!((r, still(&tree), kept(&p)), (Ok(()), vec![stays.to_string(), "p.xmp".into()], 1));
            assert_eq!(there, ["p.CR2", "p.NEF", "p.xmp"]);
        }
        let (from, tree) = server(&["p.CR2", "p.NEF", "p.xmp"], &[]);
        let (_, r, there, p) = moved("d246-shared-all", &from, &["album/p.CR2", "album/p.NEF"]);
        assert_eq!((r, still(&tree), there.len(), kept(&p)), (Ok(()), vec![], 3, 0));
        let (from, tree) = server(&["p.CR2", "p.CR2.xmp"], &[("p.CR2.xmp", DENIED, false)]);
        let (gone, r, _, p) = moved("d246-side", &from, &["album/p.CR2"]);
        assert_eq!((r.clone(), still(&tree), kept(&p)), (Ok(()), vec!["p.CR2.xmp".to_string()], 1));
        assert_eq!(gone, ["album/p.CR2"]);
        assert_eq!(told(&r, &p), ("Partly moved".into(), "1 file moved to /to/.".into()));
    }

    /// The same inside a folder moved.
    #[test]
    fn d246_in_a_folder_a_photo_that_stays_keeps_its_sidecar() {
        let (from, tree) = server(&["p.CR2.xmp", "p.CR2", "q.CR2.xmp", "q.CR2"], &[("p.CR2", FAILED, false)]);
        let here = ["album/p.CR2.xmp", "album/p.CR2", "album/q.CR2.xmp", "album/q.CR2"];
        let p = Progress::default();
        let went = tokio::runtime::Runtime::new().unwrap().block_on(remove_folder(&from, "album/", &here, &HashSet::from(["album/"]), &p));
        assert_eq!((went, still(&tree), kept(&p)), (Ok(false), vec!["p.CR2".to_string(), "p.CR2.xmp".into()], 2));
        assert!(p.left.lock().unwrap().is_empty(), "{:?}", p.left.lock().unwrap());
    }

    /// A place that goes away while the originals are removed stops the move at once, as before: the
    /// files after it are not tried one by one. The count says none moved.
    #[test]
    fn d246_a_folder_gone_stops_the_move() {
        let (from, tree) = server(&["a.jpg", "b.jpg", "c.jpg"], &[("a.jpg", DENIED, true)]);
        let (gone, r, there, p) = moved("d246-gone", &from, &["album/a.jpg", "album/b.jpg", "album/c.jpg"]);
        assert_eq!(r.clone().map_err(|e| e.0), Err("error-permission"));
        // How many were copied first depends on the time: the originals go in groups (`synced`).
        assert_eq!((still(&tree).len(), gone.len(), kept(&p)), (3, 0, there.len()), "{there:?}");
        assert_eq!((there.first().map(String::as_str), tree.lock().unwrap().log.iter().filter(|l| l.starts_with("DELE")).count()), (Some("a.jpg"), 1));
        assert_eq!(told(&r, &p), ("Move stopped".into(), "0 of 3 files moved to /to/ before it stopped.".into()));
        // In a folder: one DELE, no more.
        let (from, tree) = server(&["a.jpg", "b.jpg", "c.jpg"], &[("a.jpg", DENIED, true)]);
        let here = ["album/a.jpg", "album/b.jpg", "album/c.jpg"];
        let r = tokio::runtime::Runtime::new().unwrap().block_on(remove_folder(&from, "album/", &here, &HashSet::from(["album/"]), &Progress::default()));
        assert_eq!(r.map_err(|e| e.0), Err("error-permission"));
        assert_eq!(tree.lock().unwrap().log.iter().filter(|l| l.starts_with("DELE")).count(), 1);
    }

    /// D16D: the place gone once a first group of originals went, wherever the groups end: those are
    /// told moved, the others stay and nothing more is asked. Made-up names.
    #[test]
    fn d16d_a_folder_gone_after_a_group_stops_the_move() {
        let names: Vec<String> = (0..60).map(|i| format!("f{i:02}.jpg")).collect();
        let paths: Vec<String> = names.iter().map(|f| format!("album/{f}")).collect();
        let (from, tree) = server(&names.iter().map(String::as_str).collect::<Vec<_>>(), &[("f50.jpg", DENIED, true)]);
        let (gone, r, there, p) = moved("d16d-gone-group", &from, &paths.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((r.clone().map_err(|e| e.0), gone, still(&tree)), (Err("error-permission"), paths[..50].to_vec(), names[50..].to_vec()));
        assert!(there.len() > 50 && there[..] == names[..there.len()] && kept(&p) == there.len() - 50, "{there:?}, kept {}", kept(&p));
        assert_eq!(tree.lock().unwrap().log.iter().filter(|l| l.starts_with("DELE")).count(), 51);
        // The copies go on meanwhile: those it had not come to yet are listed under their count.
        if there.len() == names.len() {
            assert_eq!(told(&r, &p), ("Move stopped".into(), "50 of 60 files moved to /to/ before it stopped.".into()));
        } else {
            let notice = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), true, ["/to/"; 2], &r, &p).expect("the files not copied yet are not listed");
            let listed = notice.copy.unwrap_or(notice.text);
            assert!(listed.contains("f59.jpg"), "{listed}");
        }
    }

    /// Cancelled while the originals go: those still there are not said moved ("3 of 3 files moved").
    #[test]
    fn d246_cancelled_counts_what_went() {
        let (dir, op) = folder("d246-cancel");
        let p = Progress::default();
        p.files.store(3, Ordering::Relaxed);
        p.files_total.store(3, Ordering::Relaxed);
        p.cancel.store(true, Ordering::Relaxed);
        let r = tokio::runtime::Runtime::new().unwrap().block_on(delete(&op, "m/", &copied(), &p)).map(|_| ());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(kept(&p), 3);
        assert_eq!(told(&r, &p), ("Move cancelled".into(), "0 of 3 files moved to /to/ before you cancelled.".into()));
    }

    /// A phone (mtp-rs's virtual one) that answers nothing any more, or is gone, when the originals
    /// go: the move stops at the first one, asked once (each would wait 30 s), as before D246. Its
    /// `check_dir` answers from memory and does not tell. One that refuses to delete is asked for all.
    /// Files chosen one by one, a folder, a photo with its sidecar. Made-up files.
    #[test]
    fn d246_a_silent_phone_is_asked_once() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-originals-phone-{}", std::process::id()));
        let cases: [(&[&str], usize); 3] = [(&["DCIM/a.jpg", "DCIM/b.jpg"], 2), (&["DCIM/"], 4), (&["DCIM/p.CR2"], 1)];
        for (id, stops) in [("error-phone-timeout", true), (crate::mtp::DISCONNECTED, true), ("error-detail", false)] {
            for (i, (paths, all)) in cases.into_iter().enumerate() {
                let _ = std::fs::remove_dir_all(&root);
                std::fs::create_dir_all(root.join("phone/DCIM")).unwrap();
                std::fs::create_dir_all(root.join("pc")).unwrap();
                for f in ["a.jpg", "b.jpg", "p.CR2", "p.CR2.xmp"] {
                    std::fs::write(root.join("phone/DCIM").join(f), b"made up").unwrap();
                }
                // A made-up serial, for the tests.
                let serial = format!("eyecansee-test-d246-{}-{id}-{i}", std::process::id());
                let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
                let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
                let device = register_virtual_device(&config);
                let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
                let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.join("pc").to_str().unwrap())).unwrap());
                let clip = Clip { op: phone, base: format!("mtp://{serial}/"), paths: paths.iter().map(|p| format!("Internal storage/{p}")).collect(), cut: true, text: String::new() };
                let p = Progress::default();
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                crate::mtp::REFUSED.with(|r| *r.borrow_mut() = Some((id, Vec::new())));
                let (gone, r) = rt.block_on(super::super::run(&clip, &to, "test-to://", "", &HashMap::new(), &p));
                let asked = crate::mtp::REFUSED.with(|r| r.borrow_mut().take()).unwrap().1;
                drop((clip, rt));
                unregister_virtual_device(device.location_id);
                assert!(gone.is_empty(), "{gone:?}");
                let copied = p.files.load(Ordering::Relaxed);
                assert_eq!(kept(&p), copied, "{id} {paths:?}: none said moved");
                if stops {
                    assert_eq!((r.map_err(|e| e.0), asked.len()), (Err(id), 1), "{paths:?}: {asked:?}");
                } else {
                    // The sidecar of a photo that stays is not asked for.
                    assert_eq!((r, asked.len(), copied), (Ok(()), if all == 4 { 3 } else { all }, all), "{paths:?}: {asked:?}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Which errors say the source is gone or silent; and a sidecar that a phone not there does not
    /// take away stops the move, as a photo.
    #[test]
    fn d246_errors_of_a_source_gone() {
        let e = |id: &'static str, detail: &str| (id, detail.to_string());
        for id in ["error-phone-timeout", crate::mtp::DISCONNECTED, "error-no-device", SILENT, crate::source::NETWORK_UNREACHED] {
            assert!(source_gone(&e(id, "made up")), "{id}");
        }
        assert!(source_gone(&e("error-detail", if cfg!(windows) { "made up (os error 64)" } else { "made up (os error 113)" })));
        // A file open elsewhere (32) or protected (5 on Windows, 13), a phone busy or refusing.
        for (id, detail) in [("error-permission", "made up"), ("error-phone-busy", "made up"), ("error-detail", "made up (os error 32)"), ("error-detail", "made up (os error 13)"), (NOT_FOUND, "made up")] {
            assert!(!source_gone(&e(id, detail)), "{id} {detail}");
        }
        let photo = "a/p.CR2".to_string();
        let of = HashMap::from([(photo.clone(), vec!["a/p.CR2.xmp".to_string()])]);
        let mut sides = Sides::new(&of, &[(photo.clone(), "p.CR2".into(), false, Vec::new())]);
        sides.copied("a/p.CR2.xmp");
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("eyecansee-test-d246-none")));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(sides.photo_went(&phone, &photo, &Progress::default()));
        assert!(r.is_err(), "a phone not there: {r:?}");
    }
}
