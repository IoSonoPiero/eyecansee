//! When an item of `delete_items` is told as deleted (D458). On a disk that is pulled out the system says so before the
//! disk has it: with the stick out a moment later the photo was still there, and EyeCanSee had said it was deleted.
//! There the items wait here, and are told together once their disk is written. If it cannot be, none of them is told:
//! the deletion ends with the first of them as the one that failed.

use std::collections::HashMap;
use std::sync::mpsc::Sender;

use super::{Msg, at};
use crate::source::fat_names::{Left, going};
use crate::source::{self, Deletion, Error, Store};
use crate::thumbcache;

/// The most items that wait: each time writes the whole disk.
// ponytail: up to these many are said not deleted when the disk goes, though some may be; written more often if it matters
const MOST: usize = 64;

/// Whether the item `path` is a file, not a folder.
pub(super) fn file(path: &str) -> bool {
    !path.ends_with('/')
}

pub(super) struct Told<'a> {
    op: &'a Store,
    base: &'a str,
    tx: &'a Sender<Msg>,
    /// Whether the deletion is of more than one item: how many were not deleted is said too.
    many: bool,
    waiting: Vec<(String, Deletion)>,
    /// The folders looked at, each with its hold on the disk if its items wait.
    folders: HashMap<(String, bool), Option<Left>>,
}

impl<'a> Told<'a> {
    pub(super) fn new(op: &'a Store, base: &'a str, tx: &'a Sender<Msg>, many: bool) -> Self {
        Self { op, base, tx, many, waiting: Vec::new(), folders: HashMap::new() }
    }

    /// Whether `path`, about to be deleted as `how` says, is to wait. Asked before: the hold on its disk is taken here.
    pub(super) async fn waits(&mut self, path: &str, how: Deletion) -> bool {
        let (dir, for_good) = (source::parent(path), how == Deletion::Permanent);
        let Some(file) = self.op.local_file(&dir) else { return false };
        let key = (dir, for_good);
        if !self.folders.contains_key(&key) {
            let left = tokio::task::spawn_blocking(move || Left::of(&file, for_good)).await.unwrap_or_default();
            self.folders.insert(key.clone(), left);
        }
        self.folders[&key].is_some()
    }

    /// `path`, deleted, waits; `true`: with so many others that they are to be told (`now`).
    pub(super) fn later(&mut self, path: String, how: Deletion) -> bool {
        self.waiting.push((path, how));
        self.waiting.len() >= MOST
    }

    /// All deleted so far is so on its disks.
    pub(super) async fn on_disk(&mut self) -> Result<(), Error> {
        let mut left: Vec<Left> = self.folders.extract_if(|_, left| left.is_some()).filter_map(|(_, left)| left).collect();
        let going = going();
        let written = tokio::task::spawn_blocking(move || left.drain(..).try_for_each(|l| l.off()).and_then(|()| going.flush()));
        written.await.unwrap_or_else(|e| Err(std::io::Error::other(e))).map_err(|e| ("error-detail", e.to_string()))
    }

    /// Those that wait are told. `false`: their disk may not have it, and the first of them is told as the one that failed;
    /// `rest`: of each item after them, whether it is a `file`.
    pub(super) async fn now(&mut self, rest: impl Iterator<Item = bool>) -> bool {
        if self.waiting.is_empty() {
            return true;
        }
        let r = self.on_disk().await;
        let waited = std::mem::take(&mut self.waiting);
        if r.is_ok() {
            for (path, how) in waited {
                self.tell(path, how, Ok(()), std::iter::empty());
            }
            return true;
        }
        let (path, how) = waited[0].clone();
        log!("delete: {} items deleted, but maybe not on their disk: {r:?}", waited.len());
        let r = crate::stick::undone(self.op, &path, r).await;
        self.tell(path, how, r, waited[1..].iter().map(|(p, _)| file(p)).chain(rest));
        false
    }

    /// The result `r` of `path`. With the disk pulled out how many files were not deleted goes with it, `path` and the
    /// `rest` after it: not when one of them is a folder, which holds nobody knows how many.
    pub(super) fn tell(&self, path: String, how: Deletion, r: Result<(), Error>, rest: impl Iterator<Item = bool>) {
        if r.is_ok() {
            thumbcache::delete(self.base, &path);
        }
        let r = r.map_err(|(id, e)| {
            let gone = self.many && e == crate::stick::GONE && file(&path);
            let counted = if gone { rest.map(|file| file.then_some(1)).sum::<Option<usize>>() } else { None };
            (id, counted.map_or(e, |after| crate::stick::not_deleted(after + 1)))
        });
        let _ = self.tx.send(at(self.base, Msg::Deleted(path, how, r)));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::audit_family_1::{own_folder, own_folder_phases, phase};
    use crate::loader::delete_together::tests::Disk;
    use crate::source::fat_names::steps;
    use crate::stick::{GONE, not_deleted};

    /// The stick `disk` is pulled out as its step `what` comes for the `n`th time, which fails as on a real one.
    fn pulled_at(disk: &Disk, what: &'static str, n: usize) {
        let (work, seen) = (disk.run.join("work"), AtomicUsize::new(0));
        steps::then(&work.clone(), what, move || {
            if seen.fetch_add(1, Ordering::Relaxed) + 1 == n {
                steps::never(&work, what, libc::EIO);
                crate::stick::pretend::pull(&work);
            }
        });
    }

    /// D458: a stick pulled out just after the system said "deleted" of five made-up files, and before the disk has it: none
    /// is told as deleted, and the first of them fails with how many there are. Of one file alone, or with a folder
    /// among them, the disk alone is said.
    #[test]
    fn none_is_told_deleted_with_the_disk_out() {
        const DISKS: [(&str, Deletion, &str); 6] = [
            ("vfat", Deletion::Permanent, "left"),
            ("vfat", Deletion::Permanent, "disk"),
            ("exfat", Deletion::Permanent, "left"),
            ("ext4", Deletion::SystemTrash, "left"),
            ("ext4", Deletion::Permanent, "left"),
            ("fuseblk", Deletion::Permanent, "left"),
        ];
        if own_folder_phases("loader::delete_told::tests::none_is_told_deleted_with_the_disk_out", &[], &["0", "1", "2", "3", "4", "5", "one", "folder"]) {
            return;
        }
        let (at, names, said): (usize, &[&str], _) = match phase().as_str() {
            "one" => (4, &["a.jpg"], GONE.to_string()),
            "folder" => (4, &["a.jpg", "b.jpg", "made up/"], GONE.to_string()),
            n => (n.parse().unwrap(), &["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"], not_deleted(5)),
        };
        let (kind, how, step) = DISKS[at];
        let disk = Disk::of(kind, true);
        disk.with(&names.iter().copied().filter(|n| !n.ends_with('/')).collect::<Vec<_>>());
        pulled_at(&disk, step, 1);
        let told = disk.deleted_as(names, how, &Default::default());
        assert_eq!(told, [("a.jpg".to_string(), said)], "{kind}, {how:?}, {step}");
    }

    /// 70 files: those of the first write are deleted for sure and told, the stick out at the second.
    #[test]
    fn those_written_are_told() {
        if own_folder("loader::delete_told::tests::those_written_are_told") {
            return;
        }
        let disk = Disk::of("ext4", true);
        let names: Vec<String> = (0..MOST + 6).map(|n| format!("{n:02}.jpg")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        disk.with(&names);
        pulled_at(&disk, "left", 2);
        let told = disk.deleted_as(&names, Deletion::Permanent, &Default::default());
        let expected: Vec<(String, String)> = names[..=MOST].iter().enumerate().map(|(i, n)| (n.to_string(), if i < MOST { String::new() } else { not_deleted(6) })).collect();
        assert_eq!(told, expected);
    }

    #[test]
    fn how_many_read_back() {
        assert_eq!([not_deleted(6).as_str(), GONE, "made up (os error 5)"].map(crate::stick::how_many), [Some(6), None, None]);
    }
}
