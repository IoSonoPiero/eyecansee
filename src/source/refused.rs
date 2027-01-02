//! Names that a disk of this computer does not take (NOMDISCO, NOMLUNGO, 2/1/2027). Measured on Linux:
//! FAT32 and exFAT refuse `\ : * ? " < > |` and the control characters, FAT32 a blank at the end too, and
//! what its mount cannot write; NTFS refuses `:`; each of them a name over 255 letters. It changes with the
//! disk and with how it is mounted, so the disk is asked, and no list is kept here.

use std::io::ErrorKind;
use std::path::Path;

use super::{Error, name};

/// The error of an item not made as `path`, a name its disk refuses (`refuses`).
pub(crate) fn error(path: &str) -> Error {
    log!("{path:?}: a name its disk does not take");
    (crate::fault::NAME_NOT_HERE, name(path).to_string())
}

/// Whether the disk of `path`, where nothing is, refuses its name and not the item: an empty file cannot
/// be made under it, while one with a plain name can, in the same folder. Both go at once. The system
/// gives the same error for other reasons (EINVAL), and those are never said of the name.
/// Nothing is tried on Windows with a name it writes as another file (`windows_name`).
pub(crate) fn refuses(path: &Path) -> bool {
    let Some(own) = path.file_name() else { return false };
    if cfg!(windows) && !super::windows_name(&own.to_string_lossy()) {
        return false;
    }
    // Without the "/" a folder has at its end.
    let path = path.with_file_name(own);
    let refused = made(&path).is_err_and(|e| match e.kind() {
        ErrorKind::InvalidInput | ErrorKind::InvalidFilename => true,
        ErrorKind::AlreadyExists => another(&path),
        _ => false,
    });
    refused && made(&path.with_file_name(crate::trash::paste_name("name"))).is_ok()
}

/// Whether what is at `path` is an item with another name, as the names of its folder tell: on NTFS of Linux
/// "trip 12:30" is the folder "trip 12" itself when there is one, and what was pasted into the first went
/// into the second. Asked only of a name that Windows does not take. Not one that lost its final dot, as
/// FAT writes it.
fn another(path: &Path) -> bool {
    let plain = |name: &std::ffi::OsStr| name.to_string_lossy().trim_end_matches('.').to_lowercase();
    let (Some(own), Some(dir)) = (path.file_name(), path.parent()) else { return false };
    let there = |names: std::fs::ReadDir| names.flatten().any(|item| plain(&item.file_name()) == plain(own));
    !super::windows_name(&own.to_string_lossy()) && std::fs::read_dir(dir).is_ok_and(|names| !there(names))
}

/// An empty file made as `path`, never over an item there, and deleted.
fn made(path: &Path) -> std::io::Result<()> {
    crate::replace::rights::file(path, None)?;
    if let Err(e) = std::fs::remove_file(path) {
        log!("{path:?}, made to ask its disk for the name, left: {e}");
    }
    Ok(())
}

/// A disk that refuses names, played by the tests.
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod pretend {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// The error of the system for a name, if it is refused.
    type Rule = fn(&str) -> Option<i32>;

    static DISKS: Mutex<Vec<(PathBuf, Rule)>> = Mutex::new(Vec::new());

    /// The items below `dir`, a real path, are on a disk with this `rule`.
    pub(crate) fn disk(dir: &Path, rule: Rule) {
        DISKS.lock().unwrap().push((dir.to_path_buf(), rule));
    }

    /// As the FAT of Linux answers (measured on a FAT32 image, 2/1/2027).
    pub(crate) fn fat(name: &str) -> Option<i32> {
        match name.encode_utf16().count() > 255 {
            true => Some(libc::ENAMETOOLONG),
            false => (name.ends_with(' ') || name.chars().any(|c| c < ' ' || r#":?*"<>|\"#.contains(c))).then_some(libc::EINVAL),
        }
    }

    /// An item is about to be made as `path`.
    pub(crate) fn ask(path: &Path) -> std::io::Result<()> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let disks = DISKS.lock().unwrap();
        match disks.iter().find(|(dir, _)| path != dir && path.starts_with(dir)).and_then(|(_, rule)| rule(&name)) {
            Some(code) => Err(std::io::Error::from_raw_os_error(code)),
            None => Ok(()),
        }
    }
}
