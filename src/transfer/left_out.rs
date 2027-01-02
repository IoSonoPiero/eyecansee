//! What a paste leaves out and goes on (`not_copied`): a file not read, one whose name a phone or a disk
//! does not take (`name_refused`), a folder with all it holds; and the folders it makes (`make_folder`).

use std::sync::atomic::Ordering;

use super::item::Present;
use super::{Error, Progress, Store, name, name_refused, parent};

/// Whether the item `from`, not made as `dest` for `e`, is left out of the paste, said at the end: a
/// phone or a disk that does not take its name (`name_refused`), or a phone that named no reason (`mtp::UNEXPLAINED`),
/// which goes with the files not copied, each with why.
fn left_to_say((from, dest): (&str, &str), e: &Error, p: &Progress) -> bool {
    let unexplained = e.0 == crate::mtp::UNEXPLAINED;
    if unexplained {
        p.failed.lock().unwrap().push((from.to_string(), (e.0, name(dest).to_string())));
    } else if name_refused(e) {
        p.refused.lock().unwrap().push(from.to_string());
    } else {
        return false;
    }
    log!("paste: {from:?} left out, not made there: {e:?}");
    true
}

/// An item left out of the copy, `file` one the box counts, of `size` bytes with what stays with
/// it: gone by for the box (`Progress::counted`), whose bar did not come to its end (24/12). `was`:
/// the bytes copied before it; those of a file read in part are not counted.
pub(super) fn not_to_come(p: &Progress, file: bool, size: u64, was: u64) {
    p.done.store(was, Ordering::Relaxed);
    p.left_files.fetch_add(usize::from(file), Ordering::Relaxed);
    p.left_bytes.fetch_add(size, Ordering::Relaxed);
}

/// The folder `dest` made for `from`, if it is not there; `false` when the phone does not take its
/// name, or refuses it for no reason it names (`left_to_say`). `merge`: in a merge, the names
/// there, and whether it is below the folder merged: Undo is then told of one that was not there.
/// A new one has the permissions of `from`, of `op`, and until the end of the paste what is needed to write in it
/// (`Progress::folders`); moved to another disk, its date too (`other_disk`).
pub(super) async fn make_folder((op, to): (&Store, &Store), (from, dest): (&str, &str), merge: Option<(&mut Present, bool)>, p: &Progress) -> Result<bool, Error> {
    let mut new = false;
    if let Some((there, below)) = merge {
        new = below && there.has(to, dest).await == Some(false);
        there.made(to, dest).await;
    }
    let like = super::item::rights(op, from, (to, dest)).await.zip(to.local_file(dest));
    let there = |folder: std::path::PathBuf| crate::source::off(move || folder.symlink_metadata().is_ok());
    let like = match like {
        Some((_, folder)) if there(folder.clone()).await? => None,
        like => like,
    };
    let made = crate::stick::undone(to, dest, to.create_dir(dest).await).await;
    if made.is_ok()
        && let Some((like, folder)) = like
    {
        let original = op.local_file(from).filter(|_| p.moved_to.get().is_some());
        let begun = crate::source::off(move || {
            let _ = std::fs::File::open(&folder).map(|new| like.begin(&new));
            let date = original.and_then(|original| super::other_disk::date(&original, &folder));
            (folder, like, date)
        });
        let begun = begun.await?;
        p.folders.lock().unwrap().push(begun);
    }
    if let Err(e) = &made
        && left_to_say((from, dest), e, p)
    {
        return Ok(false);
    }
    if new {
        p.made_dir(from, dest);
    }
    made.map(|()| true)
}

/// Why a file was not copied (`copy_file`).
pub(super) enum Fail {
    /// Its source could not be read: the copy goes on without it (`left_out`).
    Source(Error),
    /// Anything else (the destination, Cancel): the copy stops.
    Stop(Error),
}

/// Whether the file `path` of the source was left out of the copy: not read (`Progress::failed`),
/// the file it would replace kept by a trash that refused it (`Progress::not_replaced`), or its
/// name refused by the phone (`Progress::refused`): a sidecar moved with its photo stays then.
pub(super) fn failed(path: &str, p: &Progress) -> bool {
    p.refused.lock().unwrap().iter().any(|f| f == path) || p.failed.lock().unwrap().iter().any(|(f, _)| f == path) || p.not_replaced.lock().unwrap().iter().any(|(f, _, _)| f == path)
}

/// The error `e` of the item `src`, that could not be read, when it is of that item alone. An error when
/// what it is read from is gone: then the copy stops with `e`, as waiting for every file left would take
/// long and copy nothing. A phone says so with the error itself (`mtp::stops`), as its folder is
/// answered from memory (P267: the copy went on, each file left tried and listed); a disk unplugged
/// too, whose folder may still answer for a moment (`stick::stops`); a server and a disk when the
/// folder of the file cannot be reached either.
pub(super) async fn reached(from: &Store, src: &str, e: Error) -> Result<Error, Error> {
    if let Some(gone) = crate::mtp::stops(&[from], &e).await {
        log!("paste: {src:?} not read ({e:?}), the phone does not answer: stopping");
        return Err(gone);
    }
    let there = match crate::stick::stops(&[(from, src)], &e, None) {
        Some(gone) => Err(gone),
        None => from.check_dir(&parent(src)).await,
    };
    if let Err(gone) = there {
        log!("paste: {src:?} not read ({e:?}), and its folder cannot be reached ({gone:?}): stopping");
        return Err(e);
    }
    Ok(e)
}

/// The file `src` that could not be read, `e`: left out, and the copy goes on, unless what it is read
/// from is gone (`reached`).
async fn left_out(from: &Store, src: &str, e: Error, p: &Progress) -> Result<(), Error> {
    let e = reached(from, src, e).await?;
    log!("paste: {src:?} left out, not read: {e:?}");
    p.failed.lock().unwrap().push((src.to_string(), e));
    Ok(())
}

/// The file `from`, not copied to `dest` for `fail`: left out, said at the end, and the copy goes
/// on; an error when it stops there.
pub(super) async fn not_copied(op: &Store, from: &str, (to, dest): (&Store, &str), fail: Fail, p: &Progress) -> Result<(), Error> {
    match fail {
        // The trash refused the file it would replace (#377), or that one changed meanwhile (INCSOS).
        Fail::Stop(e) if [crate::fault::REPLACED_TRASH, crate::replace::seen::CHANGED].contains(&e.0) => p.not_replaced.lock().unwrap().push((from.to_string(), dest.to_string(), e)),
        Fail::Stop(e) if left_to_say((from, dest), &e, p) => {}
        // Told before a byte (`fat::fits`): the other files are copied; alone, the copy stops, as when
        // the disk refused it.
        Fail::Stop(e) if e.0 == crate::fault::TOO_LARGE_HERE && p.files_total.load(Ordering::Relaxed) > 1 => p.failed.lock().unwrap().push((from.to_string(), e)),
        // Not all there once written.
        Fail::Stop(e) if e.0 == crate::source::arrived::NOT_WHOLE => super::not_whole::left_out(from, (to, dest), e, p).await?,
        Fail::Stop(e) => return Err(e),
        Fail::Source(e) => left_out(op, from, e, p).await?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D459: a folder that a paste makes on a stick pulled out: the paste stops there, as before, said of
    /// the disk, with the name of the item when it is alone; with the disk there, as it came.
    #[test]
    fn a_folder_not_made_on_a_stick_pulled_out_says_the_disk() {
        for pulled in [true, false] {
            let dir = std::env::temp_dir().join(format!("eyecansee-paste-folder-{pulled}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("stick")).unwrap();
            let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
            if pulled {
                crate::stick::pretend::pull(&op.local_file("stick").unwrap());
            } else {
                std::fs::remove_dir(dir.join("stick")).unwrap();
                std::fs::write(dir.join("stick"), "").unwrap();
            }
            let p = Progress::default();
            let made = tokio::runtime::Runtime::new().unwrap().block_on(make_folder((&op, &op), ("a/album/", "stick/album/"), None, &p));
            std::fs::remove_dir_all(&dir).unwrap();
            let e = made.unwrap_err();
            assert_eq!(e == ("error-detail", crate::stick::GONE.to_string()), pulled, "{e:?}");
            assert!(p.failed.lock().unwrap().is_empty() && p.refused.lock().unwrap().is_empty());
            for (lang, all, alone) in [("en", "The disk was disconnected.", "album: the disk was disconnected"), ("it", "Il disco è stato scollegato.", "album: il disco è stato scollegato")] {
                let said = [None, Some("album")].map(|name| crate::stick::stops(&[], &e, name).map(|(id, detail)| crate::i18n::I18n::new(lang).error(id, &detail)));
                assert_eq!(said, if pulled { [Some(all.to_string()), Some(alone.to_string())] } else { [None, None] }, "{lang}");
            }
        }
    }
}
