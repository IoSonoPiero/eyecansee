//! The undo of a folder a move copied to a new place, when its originals went only in part (SPANN): one
//! held open by another program, a Cancel while they went. Put back whole, its place was taken by what had
//! stayed there, and nothing went back. What went whole goes back whole, and so goes to the trash the copy
//! of what stayed whole; the rest file by file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Entry, Stamp};
use crate::source::parent;

/// What a move knows of its originals: the files it copied, and the files and folders it then deleted.
#[derive(Clone, Default)]
pub struct Originals {
    pub copied: HashSet<String>,
    pub gone: HashSet<String>,
}

impl Originals {
    /// Whether the file `from` was copied and its original left where it is. Only as the move knows it,
    /// never told by looking at the disk: a file there may be another one, and the copy the only whole one.
    pub(super) fn stayed(&self, from: &str) -> bool {
        self.copied.contains(from) && !self.gone.contains(from)
    }
}

/// The files and the folders of `e`, a folder copied whole whose original stayed whole, when that is there but no
/// longer as it was: each file told by its own original, looked at again at its turn, so that the copy of
/// one gone since goes back to its place. `None`: another item, or the copy itself is changed.
pub(super) fn split(e: &Entry) -> Option<(Vec<Entry>, Vec<Entry>)> {
    let (copy, original) = (e.stamp.as_ref()?, e.original.as_ref()?);
    if e.replaced.is_some() || !e.from.symlink_metadata().is_ok_and(|m| m.is_dir()) || !e.to_path.ends_with('/') || !super::unchanged(e) {
        return None;
    }
    let one = |mark: &Option<(u64, Option<std::time::SystemTime>)>| mark.is_some().then(|| Stamp(vec![(PathBuf::new(), *mark)]));
    let parts = copy.0.iter().map(|(rel, mark)| {
        let below: String = rel.components().map(|c| format!("{}/", c.as_os_str().to_string_lossy())).collect();
        let below = if mark.is_some() { below.trim_end_matches('/') } else { &below };
        let at = |top: &Path| if below.is_empty() { top.to_path_buf() } else { top.join(rel) };
        let path = |top: &str| format!("{top}{below}");
        Entry { from: at(&e.from), to: at(&e.to), to_path: path(&e.to_path), from_path: path(&e.from_path), stamp: one(mark), replaced: None, original: original.mark(rel).and_then(one) }
    });
    Some(parts.partition(|e| e.stamp.is_some()))
}

/// The entries of the new folder `folder` (its two places), copied with its `parts`: itself, then what it
/// holds, each folder before what is in it. `entry` makes one: of the two places, whether whole, and whether
/// its original stayed; a folder whose copy is not all in its original (`Entry::original` unset) is looked
/// at below.
pub(super) fn entries(folder: (&str, &str), parts: &[(&str, &str)], originals: &Originals, mut entry: impl FnMut((&str, &str), bool, bool) -> Option<Entry>) -> Option<Vec<Entry>> {
    // Moved by a rename, or only copied.
    if parts.is_empty() {
        return Some(vec![entry(folder, true, false)?]);
    }
    // The folders something went from.
    let mut touched = HashSet::new();
    for (from, _) in parts.iter().filter(|(from, _)| originals.gone.contains(*from)) {
        let mut dir = parent(from);
        while dir.starts_with(folder.0) && touched.insert(dir.clone()) {
            dir = parent(&dir);
        }
    }
    let (mut out, mut whole) = (Vec::new(), HashSet::new());
    for &(from, to) in parts {
        let dir = from.ends_with('/');
        if whole.contains(&parent(from)) {
            if dir {
                whole.insert(from.to_string());
            }
            continue;
        }
        if !dir {
            out.push(entry((from, to), true, originals.stayed(from))?);
            continue;
        }
        let gone = originals.gone.contains(from);
        if gone || !touched.contains(from) {
            let one = entry((from, to), true, !gone)?;
            if gone || one.original.is_some() {
                whole.insert(from.to_string());
                out.push(one);
                continue;
            }
        }
        out.push(entry((from, to), false, false)?);
    }
    Some(out)
}
