//! A file replaced in place. In a folder where no file can be made (no permission, as a folder of
//! mode 555) whose file can be written, no hidden file can wait next to it (`local`): the new file
//! waits on this computer instead, in the cache folder (`transfer::Held`). One with more names
//! (hard links) is replaced so everywhere, the new file waiting next to it (`names`).
//!
//! The one there is touched only once the new one is whole: up to 0.79.0 the new bytes went
//! straight into it, and Cancel, an original that could not be read to its end or a full disk left
//! it cut under its name (SOSCHI, Piero, 25/12). The bytes of before wait in the cache folder too,
//! and go back if the new ones are refused; refused too (the disk gone), they are kept on this
//! computer for good, and the error says where (Piero, 25/12).
//!
//! It stays the same file, with its owner, permissions and other names. One that can be written
//! but not read is refused: nothing could give it back. What nothing gives back is a file being
//! written as the program is closed by force, the power goes or its disk is unplugged; with more
//! names the new one is still there, whole (`Store::recover`).

use std::fs::{File, Metadata, OpenOptions};
use std::io::Seek;
use std::path::{Path, PathBuf};

use super::Chunks;
use super::local::{at, fill};
use crate::paste_stop::Cancel;
use crate::source::{self, Error};
use crate::transfer::Held;

/// The hidden file that a replace of `real` needs next to it: an error under its name says, of a
/// full disk, that a second copy needs room there (`fault::recognise`).
fn hidden(real: &Path) -> PathBuf {
    let own = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    real.with_file_name(source::save_names(&own).0)
}

/// The file of `chunks`, of `size` bytes, written into `real` in place. `cancel` is heeded until it
/// is whole on this computer, not while it takes the place of the other, `still` the one it was.
pub(super) fn write(real: &Path, (size, chunks, cancel): (u64, &mut Chunks, &Cancel), still: &dyn Fn() -> Result<(), Error>) -> Result<(), Error> {
    let old = real.metadata().map_err(at(real, "stat"))?.len();
    let hidden = hidden(real);
    let here = at(&hidden, "write");
    let mut new = Held::new(size.saturating_add(old)).map_err(&here)?;
    fill(&mut new.file, &new.path, (chunks, cancel), &here)?;
    still()?;
    over(&new.path, real).map_err(|(e, _)| e)
}

/// The file `new`, whole, written into `real` in place. An error says too whether `real` is as it
/// was: not when the bytes of before were refused as well; then it says where a whole copy of them
/// stays (`Held::keep`).
pub(crate) fn over(new: &Path, real: &Path) -> Result<(), (Error, bool)> {
    let (before, old, mut f) = ready(real).map_err(|e| (e, true))?;
    let placed = put(new, &mut f);
    #[cfg(test)]
    let placed = placed.and_then(|()| tests::refused(real));
    placed.map_err(|e| {
        // The room past its old end first, which the disk may need to take the old bytes again.
        let mut again = || {
            #[cfg(test)]
            tests::unplugged(real)?;
            f.set_len(before.len())?;
            put(&old.path, &mut f)?;
            // A date refused is no file damaged.
            if let Err(e) = before.modified().and_then(|date| f.set_modified(date)) {
                log!("replace {real:?} in place: its date is not back: {e}");
            }
            Ok::<(), std::io::Error>(())
        };
        let back = again();
        log!("replace {real:?} in place: {e}; as it was again: {back:?}");
        if back.is_ok() {
            return (at(real, "write")(e), true);
        }
        let _ = before.modified().and_then(|date| old.file.set_modified(date));
        let own = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let kept = crate::win_root::said(old.keep(&own));
        log!("replace {real:?} in place: what it was is kept as {kept:?}");
        ((crate::fault::REPLACE_LOST, format!("{own}\u{1}{kept}")), false)
    })
}

/// `real` as it is, its bytes held on this computer, and itself open to be written.
fn ready(real: &Path) -> Result<(Metadata, Held, File), Error> {
    let mut from = File::open(real).map_err(at(real, "open"))?;
    let before = from.metadata().map_err(at(real, "stat"))?;
    let hidden = hidden(real);
    let here = at(&hidden, "write");
    let mut old = Held::new(before.len()).map_err(&here)?;
    std::io::copy(&mut from, &mut old.file).map_err(&here)?;
    let f = OpenOptions::new().write(true).open(real).map_err(at(real, "open"))?;
    Ok((before, old, f))
}

/// `over` for a file with more names, its new one whole next to it as `whole`, which goes after;
/// with the bytes of before not back, it takes the name `real`.
pub(super) fn names(whole: &Path, real: &Path) -> Result<(), Error> {
    let r = over(whole, real);
    let done = if matches!(r, Err((_, false))) { source::rename_patient(whole, real) } else { std::fs::remove_file(whole) };
    if let Err(e) = done {
        log!("replace {real:?}: {whole:?} left: {e}");
    }
    r.map_err(|(e, _)| e)
}

/// All of the file `from` in `to`, up to the disk. Not emptied first: the room its bytes have stays
/// its own.
fn put(from: &Path, to: &mut File) -> std::io::Result<()> {
    to.rewind()?;
    let size = std::io::copy(&mut File::open(from)?, to)?;
    to.set_len(size)?;
    to.sync_all()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use crate::audit_family_1::own_folder;
    use crate::fault::{Kind, recognise};

    /// The files whose disk is full once all the new bytes are written: as `sync_all` says it. Each as
    /// the store writes its path (`Store::local_file`: on Windows with "\\?\" before it).
    static FULL: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    /// The error of a full disk, as the system gives it.
    fn full() -> std::io::Error {
        std::io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 })
    }

    pub(super) fn refused(real: &Path) -> std::io::Result<()> {
        if FULL.lock().unwrap().iter().any(|f| f == real) { Err(full()) } else { unplugged(real) }
    }

    /// The files whose disk goes away once the new bytes are written: it takes nothing more.
    static GONE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub(crate) fn unplug(real: &Path) {
        GONE.lock().unwrap().push(real.to_path_buf());
    }

    pub(super) fn unplugged(real: &Path) -> std::io::Result<()> {
        if GONE.lock().unwrap().iter().any(|f| f == real) { Err(std::io::Error::other("the disk is gone, made up")) } else { Ok(()) }
    }

    /// `data` written in place into `real`, said to be of `size` bytes.
    fn written(real: &Path, size: u64, data: &[u8]) -> Result<(), crate::source::Error> {
        super::write(real, (size, &mut super::super::whole(data.to_vec()), &crate::paste_stop::here()), &|| Ok(()))
    }

    /// SOSCHI (Piero, 25/12): the disk refuses the new bytes once they are written, more or fewer
    /// than those of before: these are back, with their date, and the error says why.
    #[test]
    fn soschi_refused_while_written_the_file_is_back() {
        if own_folder("replace::in_place::tests::soschi_refused_while_written_the_file_is_back") {
            return;
        }
        let real = crate::audit_family_1::folder("in-place", &[]).join("a.jpg");
        std::fs::write(&real, b"theirs, made up").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        crate::source::set_modified(&real, old).unwrap();
        FULL.lock().unwrap().push(real.clone());
        for data in [&b"ours"[..], b"ours, made up, longer than theirs"] {
            let e = written(&real, data.len() as u64, data).unwrap_err();
            assert_eq!(recognise(&e.1), Some((Kind::NoSpace, Some("a.jpg".into()))), "{e:?}");
            assert_eq!(String::from_utf8_lossy(&std::fs::read(&real).unwrap()), "theirs, made up");
            assert_eq!(std::fs::metadata(&real).unwrap().modified().unwrap(), old);
            assert_eq!(crate::transfer::staged_here(), 0);
        }
        FULL.lock().unwrap().clear();
        for data in [&b"ours"[..], b"ours, made up, longer than theirs", b"x", b""] {
            written(&real, data.len() as u64, data).unwrap();
            assert_eq!(std::fs::read(&real).unwrap(), data);
            assert_eq!(crate::transfer::staged_here(), 0);
        }
    }

    /// A file with two names (hard links), in a folder where files can be made: refused, both have
    /// what they had, and nothing hidden is left.
    #[test]
    fn soschi_a_file_with_two_names_is_back() {
        if own_folder("replace::in_place::tests::soschi_a_file_with_two_names_is_back") {
            return;
        }
        let dir = crate::audit_family_1::folder("in-place-names", &[]);
        let names = [dir.join("a.jpg"), dir.join("b.jpg")];
        std::fs::write(&names[0], b"theirs, made up").unwrap();
        std::fs::hard_link(&names[0], &names[1]).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let both = || names.each_ref().map(|n| String::from_utf8(std::fs::read(n).unwrap()).unwrap());
        let write = |data: &[u8]| rt.block_on(super::super::write_whole(&op, "a.jpg", data.to_vec()));
        FULL.lock().unwrap().push(op.local_file("a.jpg").unwrap());
        let e = write(b"ours").unwrap_err();
        assert_eq!(both(), ["theirs, made up"; 2]);
        assert_eq!(recognise(&e.1), Some((Kind::NoSpace, Some("a.jpg".into()))), "{e:?}");
        assert_eq!((std::fs::read_dir(&dir).unwrap().count(), crate::transfer::staged_here()), (2, 0));
        FULL.lock().unwrap().clear();
        write(b"ours").unwrap();
        assert_eq!(both(), ["ours"; 2]);
    }

    /// No room on this computer for the new file and the one there: refused before anything is
    /// read, as a replace the disk has no room for.
    #[test]
    fn soschi_no_room_on_this_computer() {
        if own_folder("replace::in_place::tests::soschi_no_room_on_this_computer") {
            return;
        }
        let real = crate::audit_family_1::folder("in-place-room", &[]).join("a.jpg");
        std::fs::write(&real, b"theirs, made up").unwrap();
        let e = written(&real, u64::MAX / 2, b"ours").map(|()| std::fs::read(&real).unwrap()).unwrap_err();
        assert_eq!(recognise(&e.1), Some((Kind::NoSpaceToReplace, Some("a.jpg".into()))), "{e:?}");
        assert_eq!(std::fs::read(&real).unwrap(), b"theirs, made up");
        assert_eq!(crate::transfer::staged_here(), 0);
    }

    /// The place the error `e` of `real` tells of, its bytes and its date there; the error says it, with
    /// the name, in every language.
    fn told(e: &crate::source::Error, real: &Path) -> (PathBuf, String, std::time::SystemTime) {
        assert_eq!(e.0, "error-replace-lost", "{e:?}");
        let (name, place) = e.1.split_once('\u{1}').unwrap();
        assert_eq!(name, real.file_name().unwrap());
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for text in [i18n.error(e.0, &e.1), crate::save_dialogs::plain(&i18n.error_md(e.0, &e.1))] {
                assert!(text.contains(name) && text.contains(place), "{text}");
            }
        }
        let there = std::fs::read(place).map(|b| String::from_utf8(b).unwrap());
        (place.into(), there.unwrap_or_else(|e| format!("{e}")), std::fs::metadata(place).unwrap().modified().unwrap())
    }

    /// SOSCHI (25/12): the disk goes away while the new bytes are written, and takes those of before no
    /// more either. The whole copy of them was deleted, and nothing said so: it stays, with its name
    /// and date, in the data folder, where nothing of a start or an exit removes it, and the
    /// error says where. A second one goes beside it. Where that folder cannot be made, it stays in
    /// the cache folder, and is not tidied away there either.
    #[test]
    fn soschi_neither_replaced_nor_back_the_copy_stays() {
        if own_folder("replace::in_place::tests::soschi_neither_replaced_nor_back_the_copy_stays") {
            return;
        }
        let real = crate::audit_family_1::folder("in-place-gone", &[]).join("a.jpg");
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        let lost = |theirs: &str| {
            std::fs::write(&real, theirs).unwrap();
            crate::source::set_modified(&real, old).unwrap();
            let e = written(&real, 4, b"ours").unwrap_err();
            crate::transfer::remove_left(true);
            crate::transfer::remove_left(false);
            told(&e, &real)
        };
        unplug(&real);
        let kept = crate::kept::dir().unwrap().with_file_name("recovered");
        assert_eq!(lost("theirs, made up"), (kept.join("a.jpg"), "theirs, made up".into(), old));
        assert_eq!(lost("theirs, another"), (kept.join("a (2).jpg"), "theirs, another".into(), old));
        assert_eq!(std::fs::read(kept.join("a.jpg")).unwrap(), b"theirs, made up");
        assert_eq!(crate::transfer::staged_here(), 0);
        // No folder there: a file has its name.
        std::fs::remove_dir_all(&kept).unwrap();
        std::fs::write(&kept, b"").unwrap();
        for theirs in ["theirs, a third", "theirs, a fourth"] {
            let (place, there, date) = lost(theirs);
            assert!(place.starts_with(crate::thumbcache::cache_dir().unwrap()), "{place:?}");
            assert_eq!((there.as_str(), date), (theirs, old));
        }
        assert_eq!(crate::transfer::staged_here(), 2);
    }

    /// The same for a file with two names: the bytes both had stay, though one takes the new file.
    #[test]
    fn soschi_two_names_not_back_the_copy_stays() {
        if own_folder("replace::in_place::tests::soschi_two_names_not_back_the_copy_stays") {
            return;
        }
        let dir = crate::audit_family_1::folder("in-place-names-gone", &[]);
        let real = dir.join("a.jpg");
        std::fs::write(&real, b"theirs, made up").unwrap();
        std::fs::hard_link(&real, dir.join("b.jpg")).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        unplug(&op.local_file("a.jpg").unwrap());
        let e = tokio::runtime::Runtime::new().unwrap().block_on(super::super::write_whole(&op, "a.jpg", b"ours".to_vec())).unwrap_err();
        assert_eq!(told(&e, &real).1, "theirs, made up");
        assert_eq!(std::fs::read(&real).unwrap(), b"ours");
    }
}
