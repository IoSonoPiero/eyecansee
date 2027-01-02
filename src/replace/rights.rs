//! What a new file or folder takes from the one it is a copy of, on Linux (audit 30/12 E.51, D585): who may read, write
//! and run it, and its extended attributes, as `cp` gives them. It has them from before the first byte: a private file
//! copied, moved to another disk, encrypted or decrypted was open to others. Only the nine bits, never setuid, setgid or
//! sticky; the owner is who makes the copy, and the label of SELinux is the one of the new place.
//!
//! A disk without permissions (FAT, NTFS, most shares) shows one for all, often 755: it says nothing of the file, whose
//! copy is made as any new one. Only that it is closed to others is believed (`Rights::of`). What the disk of the copy
//! refuses is skipped. On Windows a new file has the permissions of its folder, as with File Explorer.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

#[cfg(target_os = "linux")]
use std::os::unix::fs::PermissionsExt;

/// Those of a file or a folder, for the copy of it.
#[cfg(target_os = "linux")]
pub(crate) struct Rights {
    from: std::path::PathBuf,
    mode: u32,
    /// The disk keeps them for each file (`crypt::own_rights`).
    sure: bool,
    /// What the owner needs until the copy is whole: a read-only one takes nothing.
    lent: u32,
}

/// Elsewhere none is ever made.
#[cfg(not(target_os = "linux"))]
pub(crate) enum Rights {}

#[cfg(target_os = "linux")]
impl Rights {
    /// Those of `from`, a link followed; `None`: the copy is made as any new file.
    pub(crate) fn of(from: &Path) -> Option<Self> {
        let meta = from.metadata().ok()?;
        let (sure, lent) = (crate::crypt::own_rights(from), if meta.is_dir() { 0o700 } else { 0o600 });
        let mode = match meta.permissions().mode() & 0o777 {
            mode if sure => mode,
            mode if mode & 0o077 == 0 => lent,
            _ => return None,
        };
        Some(Rights { from: from.to_path_buf(), mode, sure, lent })
    }

    /// Given to `new`, just made and empty, with what is lent.
    pub(crate) fn begin(&self, new: &File) {
        let mut mode = self.mode;
        if self.sure {
            super::local::copy_xattrs(&self.from, new, |name| name.starts_with(b"user."));
            // With an ACL the bits of the group are the most anyone in it may have: without it, the group would have them.
            if !super::local::copy_xattrs(&self.from, new, |name| name == b"system.posix_acl_access") {
                mode &= !0o070;
            }
        }
        // What the new item has from its own folder stays (setgid).
        let own = new.metadata().map_or(0, |m| m.permissions().mode() & 0o7000);
        let _ = new.set_permissions(PermissionsExt::from_mode(own | mode | self.lent));
    }

    /// `new` is whole: what was lent goes. Not on a disk without permissions, which would make it read-only.
    pub(crate) fn end(&self, new: &Path) {
        if self.mode & self.lent == self.lent || !crate::crypt::own_rights(new) {
            return;
        }
        if let Ok(meta) = new.metadata() {
            let _ = std::fs::set_permissions(new, PermissionsExt::from_mode(meta.permissions().mode() & (self.mode | 0o7077)));
        }
    }
}

#[cfg(not(target_os = "linux"))]
impl Rights {
    pub(crate) fn of(_: &Path) -> Option<Self> {
        None
    }

    pub(crate) fn begin(&self, _: &File) {
        match *self {}
    }

    pub(crate) fn end(&self, _: &Path) {
        match *self {}
    }
}

/// The new empty file `to`, never over an item there: with the rights `like`, or as any other.
pub(crate) fn file(to: &Path, like: Option<&Rights>) -> std::io::Result<File> {
    #[cfg(all(test, target_os = "linux"))]
    crate::source::refused::pretend::ask(to)?;
    let Some(like) = like else { return File::create_new(to) };
    let mut open = File::options();
    open.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let new = open.open(to)?;
    like.begin(&new);
    Ok(new)
}

tokio::task_local! {
    /// Those of the file being pasted in this task, for the new one.
    static LIKE: Option<Arc<Rights>>;
}

/// `write`, the new file it makes a copy of a file with these rights (`write_replacing`).
pub(crate) fn given<F: Future>(rights: Option<Rights>, write: F) -> impl Future<Output = F::Output> {
    LIKE.scope(rights.map(Arc::new), write)
}

/// The rights of the new file written here; none outside `given`: a save, a conversion.
pub(crate) fn here() -> Option<Arc<Rights>> {
    LIKE.try_with(Clone::clone).ok().flatten()
}
