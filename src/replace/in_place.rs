//! A file replaced in place: in a folder where no file can be made (no permission, as a folder of
//! mode 555) whose file can be written, no hidden file can wait next to it (`local`). The new file
//! waits on this computer instead, in the cache folder (`transfer::Held`), and the one there is
//! touched only once it is whole: up to 0.79.0 the new bytes went straight into it, and Cancel, an
//! original that could not be read to its end or a full disk left it cut under its name (SOSCHI,
//! Piero, 25/12). The bytes of before wait there too, and go back if the new ones are refused.
//!
//! It stays the same file, with its owner, permissions and other names (hard links). One that can
//! be written but not read is refused: nothing could give it back. What nothing gives back is a
//! file being written as the program is closed by force, the power goes or its disk is unplugged.

use std::fs::{File, OpenOptions};
use std::io::Seek;
use std::path::Path;

use super::Chunks;
use super::local::{at, fill};
use crate::paste_stop::Cancel;
use crate::source::{self, Error};
use crate::transfer::Held;

/// The file of `chunks`, of `size` bytes, written into `real` in place. `cancel` is heeded until it
/// is whole on this computer, not while it takes the place of the other.
pub(super) fn write(real: &Path, (size, chunks, cancel): (u64, &mut Chunks, &Cancel)) -> Result<(), Error> {
    let before = real.metadata().map_err(at(real, "stat"))?;
    // Under the name of the hidden file it stands for: with no room, the error says that a replace
    // needs it for a second copy (`fault::recognise`).
    let own = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let hidden = real.with_file_name(source::save_names(&own).0);
    let here = at(&hidden, "write");
    let mut new = Held::new(size.saturating_add(before.len())).map_err(&here)?;
    fill(&mut new.file, &new.path, (chunks, cancel), &here)?;
    let mut old = Held::new(before.len()).map_err(&here)?;
    std::io::copy(&mut File::open(real).map_err(at(real, "open"))?, &mut old.file).map_err(&here)?;
    let mut f = OpenOptions::new().write(true).open(real).map_err(at(real, "open"))?;
    let placed = put(&new, &mut f);
    #[cfg(test)]
    let placed = placed.and_then(|()| tests::refused(real));
    placed.map_err(|e| {
        // The room past its old end first, which the disk may need to take the old bytes again.
        let back = f.set_len(before.len()).and_then(|()| put(&old, &mut f)).and_then(|()| f.set_modified(before.modified()?));
        log!("replace {real:?} in place: {e}; as it was again: {back:?}");
        at(real, "write")(e)
    })
}

/// All of `from` in `to`, up to the disk. Not emptied first: the room its bytes have stays its own.
fn put(from: &Held, to: &mut File) -> std::io::Result<()> {
    to.rewind()?;
    let size = std::io::copy(&mut File::open(&from.path)?, to)?;
    to.set_len(size)?;
    to.sync_all()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use crate::audit_family_1::own_folder;
    use crate::fault::{Kind, recognise};

    /// The files whose disk is full once all the new bytes are written: as `sync_all` says it.
    static FULL: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    /// The error of a full disk, as the system gives it.
    fn full() -> std::io::Error {
        std::io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 })
    }

    pub(super) fn refused(real: &Path) -> std::io::Result<()> {
        if FULL.lock().unwrap().iter().any(|f| f == real) { Err(full()) } else { Ok(()) }
    }

    /// `data` written in place into `real`, said to be of `size` bytes.
    fn written(real: &Path, size: u64, data: &[u8]) -> Result<(), crate::source::Error> {
        super::write(real, (size, &mut super::super::whole(data.to_vec()), &crate::paste_stop::here()))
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
}
