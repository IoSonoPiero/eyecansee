//! Where the original of a save went (`replace_pdf`), for Undo: it goes by the steps of `swap`,
//! which do not say it, so it is looked for after them as it was before them.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::replaced::{Away, as_kept, now};
use crate::source::{Deletion, Store, TRASH_DIR, off};

/// The original of this computer as it was before it left its place.
pub(super) struct Watch {
    file: PathBuf,
    how: Deletion,
    size: u64,
    modified: Option<SystemTime>,
    from: i64,
    /// What the trash of its folder had before it went (`held`).
    before: HashSet<PathBuf>,
}

impl Watch {
    /// `None` when it does not come back from anywhere: deleted for good, a phone, a server.
    pub(super) async fn new(op: &Store, path: &str, how: Deletion) -> Option<Self> {
        let file = op.local_file(path).filter(|_| how != Deletion::Permanent)?;
        let look = move || {
            let meta = file.symlink_metadata().ok()?;
            Some(Watch { file, how, size: meta.len(), modified: meta.modified().ok(), from: now(), before: HashSet::new() })
        };
        off(look).await.ok()?
    }

    /// With the names now in the trash of its folder, right before it goes.
    pub(super) async fn held(self) -> Option<Self> {
        off(move || Watch { before: self.names(), ..self }).await.ok()
    }

    fn names(&self) -> HashSet<PathBuf> {
        let dir = std::fs::read_dir(self.file.with_file_name(TRASH_DIR));
        dir.into_iter().flatten().flatten().map(|e| e.path()).collect()
    }

    /// Where it is, the original having gone after `held`.
    pub(super) async fn went(self) -> Option<Away> {
        off(move || self.found()).await.ok()?
    }

    fn found(self) -> Option<Away> {
        if self.how == Deletion::SystemTrash {
            return Some(Away::System { place: as_kept(&self.file), size: self.size, from: self.from, to: now() });
        }
        let same = |p: &PathBuf| p.symlink_metadata().is_ok_and(|m| m.len() == self.size && m.modified().ok() == self.modified);
        let held = self.names().into_iter().find(|p| !self.before.contains(p) && same(p))?;
        Some(Away::Folder { place: self.file, held, size: self.size, modified: self.modified })
    }
}
