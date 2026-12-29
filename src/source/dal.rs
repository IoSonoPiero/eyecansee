//! The one door from a path of `Store::Dal` to `opendal`, which takes the blanks off both ends of
//! every path it is given (`normalize_path`: a space, a tab, the space that does not break, the
//! Japanese one…): `foto.jpg ` was read, written and deleted as `foto.jpg`, another file, and at
//! the top of a place the folder ` album` as `album` (review of 23/12: files lost). A path it would
//! change is an error here (`exact`), before anything is touched. The methods of `Operator` that
//! take a path are called only in this file: clippy refuses them elsewhere (`clippy.toml`), the
//! tests apart, which put their files with them.
#![allow(clippy::disallowed_methods)]

use opendal::Operator;

use super::{BAD_NAME, Error, NOT_FOUND, Store, dal_error, local_path, name};

/// Whether `opendal` takes `path` as it is; else `BAD_NAME`, with the name it would change: the
/// first of the path (a blank in front) or the last (one at the end). A blank at the end of a
/// folder's name is before its "/", and one in front of a name below the top after one: both stay.
fn exact(path: &str) -> Result<(), Error> {
    if path.trim() == path {
        return Ok(());
    }
    let changed = if path.starts_with(char::is_whitespace) { path.split('/').next().unwrap_or(path) } else { name(path) };
    Err((BAD_NAME, changed.to_string()))
}

impl Store {
    /// Whether this place reads and writes `path` under its own name (`exact`): asked before a copy
    /// takes it, or a new file its name. Phones and servers, not reached through `opendal`, do.
    pub(crate) fn exact(&self, path: &str) -> Result<(), Error> {
        if matches!(self, Store::Dal(_)) { exact(path) } else { Ok(()) }
    }
}

pub(super) async fn reader(op: &Operator, path: &str) -> Result<opendal::Reader, Error> {
    exact(path)?;
    op.reader(path).await.map_err(dal_error)
}

pub(super) async fn writer(op: &Operator, path: &str) -> Result<opendal::Writer, Error> {
    exact(path)?;
    op.writer(path).await.map_err(dal_error)
}

pub(super) async fn size(op: &Operator, path: &str) -> Result<u64, Error> {
    exact(path)?;
    op.stat(path).await.map(|m| m.content_length()).map_err(dal_error)
}

pub(super) async fn size_and_date(op: &Operator, path: &str) -> Result<(u64, String), Error> {
    exact(path)?;
    let m = op.stat(path).await.map_err(dal_error)?;
    Ok((m.content_length(), m.last_modified().map(|t| t.to_string()).unwrap_or_default()))
}

/// Whether what is at `path` is a folder; an error when nothing is. Only looked at, a path `opendal`
/// would change is asked of the disk itself: "not there" would call its name free.
pub(crate) async fn is_folder(op: &Operator, path: &str) -> Result<bool, Error> {
    if exact(path).is_ok() {
        return op.stat(path).await.map(|m| m.is_dir()).map_err(dal_error);
    }
    let full = local_path(op, path);
    let found = tokio::task::spawn_blocking(move || std::fs::metadata(full)).await.map_err(|e| ("error-detail", e.to_string()))?;
    found.map(|m| m.is_dir()).map_err(|e| (if e.kind() == std::io::ErrorKind::NotFound { NOT_FOUND } else { "error-detail" }, e.to_string()))
}

pub(super) async fn create_dir(op: &Operator, dir: &str) -> Result<(), Error> {
    exact(dir)?;
    if op.info().scheme() == "fs" && !super::fs_gvfs(op, dir) {
        let full = local_path(op, dir);
        let made = tokio::task::spawn_blocking(move || super::fat_names::stick_dirs(&full)).await.map_err(|e| ("error-detail", e.to_string()))?;
        // One that fails is asked for again below, which says why as on any other disk.
        match made {
            Some(Ok(())) => return Ok(()),
            Some(Err(e)) => log!("new folder {dir:?} on a stick: {e}"),
            None => {}
        }
    }
    op.create_dir(dir).await.map_err(dal_error)
}

pub(super) async fn rename(op: &Operator, from: &str, to: &str) -> Result<(), Error> {
    exact(from)?;
    exact(to)?;
    op.rename(from, to).await.map(drop).map_err(dal_error)
}

/// Deletes a file, or a folder (path ending in "/") with everything inside it. Recursive only for
/// folders: it works by prefix, "a.jpg" would also take "a.jpg.bak".
pub(crate) async fn delete(op: &Operator, path: &str) -> Result<(), Error> {
    exact(path)?;
    if op.info().scheme() == "fs" && !super::fs_gvfs(op, path) {
        let (full, whole, going) = (local_path(op, path), path.ends_with('/'), super::fat_names::going());
        let gone = tokio::task::spawn_blocking(move || going.delete(&full, whole)).await.map_err(|e| ("error-detail", e.to_string()))?;
        if let Some(r) = gone {
            return r.map_err(|e| dal_error(opendal::raw::new_std_io_error(e).with_operation("delete").with_context("path", path)));
        }
    }
    match path.ends_with('/') {
        true => op.delete_with(path).recursive(true).await.map_err(dal_error),
        false => op.delete(path).await.map_err(dal_error),
    }
}

/// Deletes the folder `dir` of a place that is not a disk (the tests' memory), if empty.
pub(super) async fn remove_dir(op: &Operator, dir: &str) -> Result<(), Error> {
    exact(dir)?;
    op.delete(dir).await.map_err(dal_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Deletion;

    /// `exact` tells the paths this version of `opendal` changes, all of them and no other: each
    /// written in its memory, the name it is listed under. Made-up names.
    #[test]
    fn the_paths_opendal_changes_are_told() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for path in [
            "foto.jpg", "foto.jpg ", " foto.jpg", "foto.jpg\t", "foto.jpg\u{a0}", "foto.jpg\u{3000}", "\u{3000}foto.jpg", "foto.jpg\u{2003}", "foto.jpg\u{85}", "foto.jpg\n",
            "foto.jpg\u{200b}", "foto.jpg\u{feff}", "foto.jpg.", "fo to.jpg", "album/foto.jpg ", "album/ foto.jpg", "album /foto.jpg", " album/foto.jpg", "album\u{3000}/\u{a0}foto.jpg",
        ] {
            let op = Operator::new(opendal::services::Memory::default()).unwrap();
            let kept = rt.block_on(async {
                op.write(path, "x").await.unwrap();
                op.list_with("").recursive(true).await.unwrap().iter().any(|e| e.path() == path)
            });
            assert_eq!(exact(path).is_ok(), kept, "{path:?}");
        }
        let told = |path: &str| exact(path).unwrap_err();
        assert_eq!(told("album/foto.jpg "), (BAD_NAME, "foto.jpg ".to_string()));
        assert_eq!(told(" album/foto.jpg"), (BAD_NAME, " album".to_string()));
        assert!(exact("").is_ok() && exact("album /").is_ok());
    }

    /// At the top of a place (a disk of Windows, a share), the folder ` album` beside `album`:
    /// looked for, it is itself; deleted for good or made, an error, and `album` stays whole.
    /// A space in front, which Windows writes too.
    #[test]
    fn a_folder_with_a_space_in_front_is_never_the_other() {
        let dir = std::env::temp_dir().join(format!("eyecansee-dal-top-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("album")).unwrap();
        std::fs::write(dir.join("album/a.jpg"), b"made up").unwrap();
        let op = Store::Dal(Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let bad = Err((BAD_NAME, " album".to_string()));
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            assert!(!op.exists(" album").await && !op.is_dir(" album/").await);
            assert_eq!(op.check_dir(" album/").await.unwrap_err().0, NOT_FOUND);
            assert_eq!(op.create_dir(" album/").await, bad);
            std::fs::create_dir(dir.join(" album")).unwrap();
            std::fs::write(dir.join(" album/b.jpg"), b"made up too").unwrap();
            assert!(op.exists(" album").await && op.is_dir(" album/").await && op.exists(" album/b.jpg").await);
            assert_eq!(op.check_dir(" album/").await, Ok(()));
            assert!(!op.exists(" album/a.jpg").await && !op.is_dir(" album/b.jpg").await);
            assert_eq!(op.delete(" album/", Deletion::Permanent).await, bad);
        });
        assert!(dir.join("album/a.jpg").exists() && dir.join(" album/b.jpg").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
