//! The files of a deletion that go to the trash of a FAT or exFAT stick many at a time (`trash::system::delete_together`,
//! D467), before `delete_items` comes to each and tells it as any other. On other disks, of other items and of one
//! file alone nothing is done here.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;

use super::trash_folders::Run;
use crate::sidecar_follow::{Folders, may_have};
use crate::source::{self, Deletion, Error, Store};
use crate::trash::system;

/// The most files sent together, and the most bytes in them all: Cancel waits for the end of them, and each is open
/// three times.
const FILES: usize = 32;
const BYTES: u64 = 64 << 20;

/// How many of the first files go together, by their sizes; `None`: one that is not a file.
fn first(sizes: impl Iterator<Item = Option<u64>>) -> usize {
    let mut all = 0u64;
    let fits = |size: &Option<u64>| {
        all = all.saturating_add(size.unwrap_or(u64::MAX));
        all <= BYTES
    };
    sizes.take(FILES).take_while(fits).count()
}

#[derive(Default)]
pub(super) struct Sent {
    /// How many of the next items have been looked at already.
    seen: usize,
    results: HashMap<String, Result<(), Error>>,
}

impl Sent {
    /// The result of `path`, sent with others. `None`: it is to be deleted by itself.
    pub(super) fn take(&mut self, path: &str) -> Option<Result<(), Error>> {
        self.results.remove(path)
    }

    /// Before each of `items`, the ones left: the first of them sent to the trash together, if they can be. Those
    /// that are there are put first, then those to be deleted by themselves, and last the errors: the first error
    /// told ends the deletion. `folders` and `run` as in `delete_items`.
    pub(super) async fn next(&mut self, op: &Store, items: &mut VecDeque<(String, Deletion)>, folders: &mut Folders, run: &Run) {
        if self.seen > 0 {
            self.seen -= 1;
            return;
        }
        let Some((path, how)) = items.front() else { return };
        let dir = source::parent(path);
        // Asked once for all the items of the folder that come one after the other.
        let near = items.iter().take_while(|(p, h)| h == how && source::parent(p) == dir).count();
        let alone = near < 2 || *how != Deletion::SystemTrash || system::stop().load(Ordering::Relaxed);
        if alone || !op.local_file(&dir).is_some_and(|d| system::by_group(&d)) {
            self.seen = near.saturating_sub(1);
            return;
        }
        let mut files = Vec::new();
        for (path, _) in items.iter().take(near.min(FILES)) {
            // A photo with its sidecar goes by itself, the sidecar after it.
            let Some(file) = op.local_file(path) else { break };
            if may_have(op, path, folders).await {
                break;
            }
            files.push(file);
        }
        let mut restoring = run.lock().await;
        let sent = tokio::task::spawn_blocking(move || {
            let size = |f: &std::path::PathBuf| f.symlink_metadata().ok().filter(|m| m.is_file()).map(|m| m.len());
            files.truncate(first(files.iter().map(size)));
            if files.len() < 2 { Vec::new() } else { system::delete_together(&files) }
        });
        // One that ends badly says nothing of its files: each is looked at again by itself.
        let sent = sent.await.unwrap_or_default();
        restoring.clear();
        drop(restoring);
        self.told(items, sent, folders);
    }

    /// What became of the first of `items`, `sent` together.
    fn told(&mut self, items: &mut VecDeque<(String, Deletion)>, sent: Vec<Option<Result<(), trash::Error>>>, folders: &mut Folders) {
        self.seen = sent.len().saturating_sub(1);
        let mut group: Vec<_> = items.drain(..sent.len()).zip(sent).collect();
        group.sort_by_key(|(_, r)| match r {
            Some(Ok(())) => 0,
            None => 1,
            Some(Err(_)) => 2,
        });
        for ((path, how), r) in group.into_iter().rev() {
            if let Some(r) = r {
                if r.is_ok() && let Some(names) = folders.get_mut(&source::parent(&path)) {
                    names.remove(source::name(&path));
                }
                self.results.insert(path.clone(), r.map_err(|e| ("error-detail", e.to_string())));
            }
            items.push_front((path, how));
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(super) mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::channel;

    use super::*;
    use crate::audit_family_1::{guard, own_folder};
    use crate::loader::Msg;
    use crate::source::fat_names::steps;

    /// 32 files or 64 MB, what comes first; one larger, or a folder, is not among them.
    #[test]
    fn how_many_go_together() {
        let of = |sizes: &[Option<u64>]| first(sizes.iter().copied());
        assert_eq!(of(&[Some(200_000); 40]), 32);
        assert_eq!(of(&[Some(16 << 20); 5]), 4);
        assert_eq!(of(&[Some(16 << 20), Some(48 << 20), Some(1)]), 2);
        assert_eq!(of(&[Some((64 << 20) + 1), Some(1)]), 0);
        assert_eq!(of(&[Some(1), Some(0), None, Some(1)]), 2);
        assert_eq!(of(&[Some(1), Some(u64::MAX), Some(1)]), 1);
        assert_eq!(of(&[]), 0);
    }

    /// "work/", its trash next to it, on a disk of `kind`.
    pub(in crate::loader) struct Disk {
        pub(in crate::loader) run: PathBuf,
        op: Store,
        rt: tokio::runtime::Runtime,
    }

    impl Disk {
        pub(in crate::loader) fn of(kind: &'static str, stick: bool) -> Self {
            let run = guard();
            // What a stick pulled out in the phase before left (`stick::pretend::pull`).
            let _ = (std::fs::remove_file(run.join("work")), std::fs::remove_dir_all(run.join("work.away")));
            crate::crypt::pretend::mount(&run, kind);
            if stick {
                crate::stick::pretend::plug(&run);
            }
            steps::watch(&run);
            for d in ["work", "data/Trash/files", "data/Trash/info"] {
                std::fs::create_dir_all(run.join(d)).unwrap();
            }
            let op = opendal::Operator::new(opendal::services::Fs::default().root(run.join("work").to_str().unwrap())).unwrap();
            Self { run, op: Store::Dal(op), rt: tokio::runtime::Runtime::new().unwrap() }
        }

        /// `names` made anew, and an empty trash.
        pub(in crate::loader) fn with(&self, names: &[&str]) {
            for d in ["files", "info"] {
                std::fs::remove_dir_all(self.run.join("data/Trash").join(d)).unwrap();
                std::fs::create_dir(self.run.join("data/Trash").join(d)).unwrap();
            }
            names.iter().for_each(|n| std::fs::write(self.run.join("work").join(n), "made up").unwrap());
            steps::taken(&self.run);
        }

        /// `names` deleted by the loader: what is told of each, in order, "" for one deleted.
        fn deleted(&self, names: &[&str], stop: &Arc<AtomicBool>) -> Vec<(String, String)> {
            self.deleted_as(names, Deletion::SystemTrash, stop)
        }

        /// `deleted`, as `how` says.
        pub(in crate::loader) fn deleted_as(&self, names: &[&str], how: Deletion, stop: &Arc<AtomicBool>) -> Vec<(String, String)> {
            let (tx, rx) = channel();
            let items = names.iter().map(|n| (n.to_string(), how)).collect();
            let (ctx, run) = (eframe::egui::Context::default(), Run::default());
            let work = super::super::delete::delete_items(&self.op, "test://", items, &tx, &ctx, &run);
            self.rt.block_on(system::stopped_by(stop.clone(), crate::source::fat_names::together(work)));
            drop(tx);
            let told = |m| match m {
                Msg::At(_, m) => match *m {
                    Msg::Deleted(path, _, r) => Some((path, r.err().map(|e| e.1).unwrap_or_default())),
                    _ => None,
                },
                _ => None,
            };
            rx.iter().filter_map(told).collect()
        }

        /// The names in the trash.
        fn held(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(self.run.join("data/Trash/files")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }

        /// The steps of `names` deleted by the loader, and those of the same files each by itself.
        fn both(&self, names: &[&str]) -> (Vec<String>, Vec<String>) {
            self.with(names);
            assert!(self.deleted(names, &Default::default()).iter().map(|(n, e)| (n.as_str(), e.as_str())).eq(names.iter().map(|n| (*n, ""))));
            let ours = steps::taken(&self.run);
            self.with(names);
            names.iter().for_each(|n| self.rt.block_on(self.op.delete(n, Deletion::SystemTrash)).unwrap());
            (ours, steps::taken(&self.run))
        }
    }

    /// On a stick many files go together; one alone goes as it did, step by step.
    #[test]
    fn many_files_of_a_stick_go_together() {
        if own_folder("loader::delete_together::tests::many_files_of_a_stick_go_together") {
            return;
        }
        for kind in ["vfat", "exfat"] {
            let disk = Disk::of(kind, true);
            let (ours, each) = disk.both(&["a.jpg", "b.jpg"]);
            let whole = |steps: &[String]| steps.iter().filter(|s| *s == "disk work").count();
            assert_eq!((whole(&ours), whole(&each)), (1, 2), "{kind}: {ours:?}");
            let (ours, each) = disk.both(&["a.jpg"]);
            assert_eq!(ours, each, "{kind}");
        }
    }

    /// The same steps as one after the other on an internal FAT32 or exFAT, on any other internal disk, and on a stick
    /// that is neither, or is reached through FUSE; on a stick that is neither the disk is written once after them (D458).
    #[test]
    fn on_other_disks_nothing_changes() {
        const DISKS: [(&str, bool); 6] = [("vfat", false), ("exfat", false), ("ext4", false), ("btrfs", false), ("ext4", true), ("fuseblk", true)];
        if crate::audit_family_1::own_folder_phases("loader::delete_together::tests::on_other_disks_nothing_changes", &[], &["0", "1", "2", "3", "4", "5"]) {
            return;
        }
        let (kind, stick) = DISKS[crate::audit_family_1::phase().parse::<usize>().unwrap()];
        let (mut ours, each) = Disk::of(kind, stick).both(&["a.jpg", "b.jpg", "c.jpg"]);
        if (kind, stick) == ("ext4", true) {
            assert_eq!(ours.pop().as_deref(), Some("left work"), "{ours:?}");
        }
        assert_eq!(ours, each, "{kind}, a stick: {stick}");
        assert!(ours.iter().any(|s| s.contains("c.jpg")), "{kind}, a stick: {stick}: {ours:?}");
    }

    /// Cancel while the first files go: they all do, as those that are in the trash stay there, and the others stay.
    #[test]
    fn cancel_ends_with_the_files_on_their_way() {
        if own_folder("loader::delete_together::tests::cancel_ends_with_the_files_on_their_way") {
            return;
        }
        let disk = Disk::of("vfat", true);
        let names: Vec<String> = (0..40).map(|n| format!("{n:02}.jpg")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        disk.with(&names);
        let stop = Arc::new(AtomicBool::new(false));
        let pressed = stop.clone();
        steps::then(&disk.run.join("data/Trash"), "copied", move || pressed.store(true, Ordering::Relaxed));
        let told = disk.deleted(&names, &stop);
        assert!(told.iter().map(|(n, _)| n.as_str()).eq(names.iter().copied()), "{told:?}");
        for (n, (own, e)) in told.iter().enumerate() {
            assert_eq!((e.is_empty(), crate::fault::cancelled(e), disk.run.join("work").join(own).exists()), (n < 32, n >= 32, n >= 32), "{own}: {e}");
        }
        assert_eq!(disk.held(), names[..32]);
    }

    /// A file among the others that cannot go by the copy goes by itself, after them; one that the disk refuses is told
    /// last, on its name, the others deleted, and nothing after it is touched, as after any error.
    #[test]
    fn a_file_that_fails_is_told_on_its_name() {
        if own_folder("loader::delete_together::tests::a_file_that_fails_is_told_on_its_name") {
            return;
        }
        let disk = Disk::of("vfat", true);
        let names: Vec<String> = (0..40).map(|n| format!("{n:02}.jpg")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        disk.with(&names[..3]);
        // Its name taken once, as the copy takes it.
        let (taken, once) = (disk.run.join("data/Trash/files/01.jpg"), AtomicBool::new(false));
        steps::then(&taken.clone(), "named", move || {
            if !once.swap(true, Ordering::Relaxed) {
                std::fs::write(&taken, "of another program").unwrap();
            }
        });
        let told = disk.deleted(&names[..3], &Default::default());
        assert_eq!(told, [("00.jpg", ""), ("02.jpg", ""), ("01.jpg", "")].map(|(n, e)| (n.to_string(), e.to_string())));
        assert_eq!(disk.held(), ["00.jpg", "01.jpg", "01.jpg.2", "02.jpg"]);
        assert_eq!(std::fs::read_to_string(disk.run.join("data/Trash/files/01.jpg")).unwrap(), "of another program");
        // EIO as it goes.
        disk.with(&names);
        steps::never(&disk.run.join("work/05.jpg"), "removed", libc::EIO);
        let told = disk.deleted(&names, &Default::default());
        assert_eq!(told.len(), 32);
        assert!(told[..31].iter().all(|(n, e)| e.is_empty() && n != "05.jpg"), "{told:?}");
        assert!(told[31].0 == "05.jpg" && crate::fault::os_code(&told[31].1) == Some(5), "{told:?}");
        let here = |n: &&&str| disk.run.join("work").join(n).exists();
        assert!(names.iter().filter(here).eq(names[5..6].iter().chain(&names[32..])));
        assert_eq!(disk.held().len(), 31);
    }

    /// A photo with a sidecar goes by itself with it, also the last of two that share one; the files before and
    /// after it together.
    #[test]
    fn a_photo_with_its_sidecar_goes_by_itself() {
        if own_folder("loader::delete_together::tests::a_photo_with_its_sidecar_goes_by_itself") {
            return;
        }
        let disk = Disk::of("vfat", true);
        let names = ["a.jpg", "b.jpg", "c.CR2", "c.NEF", "d.jpg", "e.jpg"];
        disk.with(&names);
        std::fs::write(disk.run.join("work/c.xmp"), "made up").unwrap();
        std::fs::write(disk.run.join("work/c.CR2.xmp"), "made up").unwrap();
        let told = disk.deleted(&names, &Default::default());
        assert!(told.iter().map(|(n, e)| (n.as_str(), e.as_str())).eq(names.map(|n| (n, ""))), "{told:?}");
        assert_eq!(disk.held(), ["a.jpg", "b.jpg", "c.CR2", "c.CR2.xmp", "c.NEF", "c.xmp", "d.jpg", "e.jpg"]);
        assert_eq!(std::fs::read_dir(disk.run.join("work")).unwrap().count(), 0);
    }
}
