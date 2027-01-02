//! A Restore with Replace on a FAT disk pulled out within a rename, where the file put aside may be the same
//! bytes as another name (`fat_names::shared`): deleted, the other would be lost. The state is made by hand, two
//! files of the same size and date; the folder is said to be a FAT disk (`crypt::pretend`). Made-up contents.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::*;
use crate::audit_family_1::{guard, own_folder};
use crate::sidecar_follow::{Folders, restore};
use crate::source::{Conflict, TRASH_DIR};

struct Place {
    root: PathBuf,
    op: Store,
    rt: tokio::runtime::Runtime,
}

impl Place {
    /// A disk of `kind`, as Linux sees it or as Windows does.
    fn new(kind: &'static str, windows: bool) -> Self {
        let root = guard().join(format!("{kind}-{windows}"));
        std::fs::create_dir_all(root.join("p")).unwrap();
        crate::crypt::pretend::mount(&root, kind);
        if windows {
            crate::source::fat_names::AS_WINDOWS.lock().unwrap().push(root.clone());
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.to_str().unwrap())).unwrap());
        Self { root, op, rt: tokio::runtime::Runtime::new().unwrap() }
    }

    /// Only `files` in the folder, each with its content, all of one date.
    fn put(&self, files: &[(&str, &str)]) {
        let _ = std::fs::remove_dir_all(self.root.join("p"));
        for (name, text) in files {
            let file = self.root.join("p").join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(date).unwrap();
        }
    }

    /// The files of the folder, hidden ones too: "name = content".
    fn files(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.root.join("p")).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file());
        let mut all: Vec<_> = all.map(|f| format!("{} = {}", f.file_name().unwrap().to_str().unwrap(), std::fs::read_to_string(&f).unwrap())).collect();
        all.sort();
        all
    }
}

/// RIPSTACCO: the file put aside has the size and date of the one that came back (a deletion cut short left it in
/// the trash and in its place), or of a file a save left hidden: it is seen next to the restored one, never
/// deleted. Another file, or on another disk, is deleted as always.
#[test]
fn a_second_name_of_the_same_bytes_is_not_deleted() {
    if own_folder("restore_over::fat_tests::a_second_name_of_the_same_bytes_is_not_deleted") {
        return;
    }
    let trashed = format!("{TRASH_DIR}/a.jpg");
    let hidden = ".a.jpg.eyecansee-new";
    for (kind, windows, fat) in [("vfat", false, true), ("exfat", false, true), ("exfat", true, true), ("ext4", false, false), ("ntfs", true, false)] {
        let p = Place::new(kind, windows);
        let restored = |files: &[(&str, &str)]| {
            p.put(files);
            let to = p.rt.block_on(restore(&p.op, &format!("p/{trashed}"), Conflict::Replace, &mut Folders::new())).unwrap();
            assert_eq!(to, "p/a.jpg");
            p.files()
        };
        let what = format!("{kind}, as Windows {windows}");
        let twice = restored(&[("a.jpg", "a photo"), (&trashed, "a photo")]);
        assert_eq!(twice, if fat { vec!["a (2).jpg = a photo", "a.jpg = a photo"] } else { vec!["a.jpg = a photo"] }, "{what}, in the trash too");
        let left = restored(&[("a.jpg", "a photo"), (hidden, "a photo"), (&trashed, "from the trash")]);
        let seen = [".a.jpg.eyecansee-new = a photo", "a (2).jpg = a photo", "a.jpg = from the trash"];
        assert_eq!(left, seen.into_iter().filter(|f| fat || !f.starts_with("a (2)")).collect::<Vec<_>>(), "{what}, hidden too");
        assert_eq!(restored(&[("a.jpg", "another"), (&trashed, "from the trash")]), ["a.jpg = from the trash"], "{what}, another file");
    }
}

/// RIPSTACCO: a file aside that could not be deleted (the stick pulled out) is not deleted when the folder is opened
/// again either: what came back may not be on the disk. It has its name back, or one next to it. On
/// another disk it goes then, as always.
#[test]
fn one_not_deleted_at_once_is_seen_again() {
    if own_folder("restore_over::fat_tests::one_not_deleted_at_once_is_seen_again") {
        return;
    }
    for (kind, windows, fat) in [("vfat", false, true), ("exfat", true, true), ("ext4", false, false), ("ntfs", true, false)] {
        let p = Place::new(kind, windows);
        let opened = |files: &[(&str, &str)]| {
            p.put(files);
            let item = Item { there: "p/a.jpg".into(), kind: Kind::File, aside: true, stays: false };
            LEFT.lock().unwrap().push(Left { place: place(&p.op, "p/"), dir: "p/".into(), items: vec![item], todo: Todo::Delete(Vec::new()) });
            p.rt.block_on(p.op.list("p/")).unwrap();
            assert!(!still_left(&p.op, "p/", "p/a.jpg"), "{kind}: left again");
            p.files()
        };
        let old = aside_name("a.jpg");
        let lost = opened(&[(&old, "original"), ("b.jpg", "another")]);
        assert_eq!(lost, if fat { vec!["a.jpg = original", "b.jpg = another"] } else { vec!["b.jpg = another"] }, "{kind}, {windows}: the restored one is not there");
        let there = opened(&[(&old, "original"), ("a.jpg", "restored")]);
        assert_eq!(there, if fat { vec!["a (2).jpg = original", "a.jpg = restored"] } else { vec!["a.jpg = restored"] }, "{kind}, {windows}: the restored one is there");
    }
}
