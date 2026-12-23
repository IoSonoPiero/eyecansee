//! The originals of a move between devices, deleted once copied (#194): only what was copied, the
//! folders from the bottom, each with its files, and only if nothing else is left in it. Before,
//! a folder was deleted whole at the end, and a photo taken in it while it moved went with it.
//! What stays is named in `Progress::left`, for the message at the end of the copy.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use super::{Clip, List, Planned, Progress};
use crate::source::{Deletion, Error, NOT_FOUND, Store, name, parent};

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
            if places_unknown(to) && told.insert(parent(&item.0)) {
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
/// Meanwhile the original put aside is held as one being saved (`SAVING`): a listing of its folder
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
    let back = renamed(from, &aside, own).await;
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
        Ok(names) if !names.contains(new_name) && !names.contains(name(path)) && from.there(&to).await => {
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
/// Cancel stops between two of them: what has not gone stays.
pub(super) async fn delete(from: &Store, src: &str, copied: &[String], p: &Progress) -> Result<bool, Error> {
    if !src.ends_with('/') {
        from.delete(src, Deletion::Permanent).await?;
        return Ok(true);
    }
    let links = Links::find(from, src, copied, p).await?;
    let files: Vec<&String> = copied.iter().filter(|f| !f.ends_with('/') && !links.through(&parent(f))).collect();
    let _removing = Removing::start(p, files.len());
    let mut folders: Vec<&String> = copied.iter().filter(|f| f.ends_with('/')).collect();
    // From the bottom: a folder after everything below it. Every file copied is in a folder of the
    // list (the walk gives a folder before what it holds).
    folders.sort_by_key(|f| std::cmp::Reverse(f.matches('/').count()));
    let walked: HashSet<&str> = folders.iter().map(|f| f.as_str()).collect();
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
async fn remove_folder(from: &Store, dir: &str, here: &[&str], walked: &HashSet<&str>, p: &Progress) -> Result<bool, Error> {
    for file in here {
        if p.cancel.load(Ordering::Relaxed) {
            return Err(("error-cancelled", String::new()));
        }
        match from.delete(file, Deletion::Permanent).await {
            // Gone meanwhile: nothing to keep.
            Ok(()) | Err((NOT_FOUND, _)) => {}
            Err(e) => return Err(e),
        }
        p.removed.fetch_add(1, Ordering::Relaxed);
    }
    remove_if_empty(from, dir, walked, p).await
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
/// (each says its own), nor the items a message says already (names left out, links skipped,
/// files not read). A
/// folder that looks empty and still cannot go (it holds what the listing does not show, as a
/// link that leads nowhere) is named itself.
async fn remove_if_empty(from: &Store, dir: &str, walked: &HashSet<&str>, p: &Progress) -> Result<bool, Error> {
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
        walked.contains(folder.as_str()) || named(&p.refused.lock().unwrap()) || named(&p.links_skipped.lock().unwrap()) || super::failed(path, p)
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
}
