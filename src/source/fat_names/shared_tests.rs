//! A hidden file that may be a second name of the bytes of a photo, on a FAT disk pulled out within a
//! rename (`shared`): never deleted nor written over. The state is made by hand, two files of the same
//! size and date; the folder is said to be a FAT disk (`crypt::pretend`). Made-up contents.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::audit_family_1::{guard, own_folder};
use crate::save_left::{Goes, set};
use crate::source::{Deletion, Store};

struct Place {
    dir: PathBuf,
    op: Store,
    rt: tokio::runtime::Runtime,
}

/// The second name of `copy_name`.
const COPY: &str = ".a.jpg.eyecansee-copy-0a1b2c3d";

impl Place {
    fn new(kind: &'static str) -> Self {
        let root = guard().join(kind);
        std::fs::create_dir_all(root.join("p")).unwrap();
        crate::crypt::pretend::mount(&root, kind);
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.to_str().unwrap())).unwrap());
        Self { dir: root.join("p"), op, rt: tokio::runtime::Runtime::new().unwrap() }
    }

    /// Each file with its content, all of one date.
    fn put(&self, files: &[(&str, &str)]) {
        let _ = std::fs::remove_dir_all(&self.dir);
        std::fs::create_dir_all(&self.dir).unwrap();
        for (name, text) in files {
            std::fs::write(self.dir.join(name), text).unwrap();
            let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
            std::fs::File::options().write(true).open(self.dir.join(name)).unwrap().set_modified(date).unwrap();
        }
    }

    /// The folder opened; what is in it after.
    fn opened(&self) -> Vec<(String, String)> {
        self.rt.block_on(self.op.list("p/")).unwrap();
        self.files()
    }

    fn files(&self) -> Vec<(String, String)> {
        let mut all: Vec<_> = std::fs::read_dir(&self.dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()).map(|f| (f.file_name().unwrap().to_str().unwrap().to_string(), std::fs::read_to_string(f).unwrap())).collect();
        all.sort();
        all
    }
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect()
}

/// Opening the folder: such a file stays hidden, whichever of the three names it has. One of another size,
/// or on another disk, goes as always.
#[test]
fn it_stays_when_the_folder_is_opened() {
    if own_folder("source::fat_names::shared_tests::it_stays_when_the_folder_is_opened") {
        return;
    }
    set(Goes::Into(Deletion::Permanent));
    let (fat, other) = (Place::new("vfat"), Place::new("ext4"));
    for hidden in [".a.jpg.eyecansee-new", ".a.jpg.eyecansee-old", COPY] {
        // The originals that go for good are those of a save that ended.
        let over = |p: &Place| if hidden.ends_with("-old") { _ = p.rt.block_on(crate::save_lock::over(&p.op, "p/a.jpg", &format!("p/{hidden}"))).unwrap() };
        let twins = [(hidden, "a photo"), ("a.jpg", "a photo")];
        fat.put(&twins);
        over(&fat);
        assert_eq!(fat.opened(), owned(&twins), "{hidden}");
        other.put(&twins);
        over(&other);
        assert_eq!(other.opened(), owned(&twins[1..]), "{hidden}, another disk");
        fat.put(&[(hidden, "half"), twins[1]]);
        over(&fat);
        assert_eq!(fat.opened(), owned(&twins[1..]), "{hidden}, another size");
    }
}

/// The next save of the photo, over it and with its original deleted for good: the hidden file is as it was
/// and the photo is the new one, whole. The original, which may be the same bytes, stays hidden too, also
/// when the folder is opened again.
#[test]
fn the_next_save_leaves_it() {
    if own_folder("source::fat_names::shared_tests::the_next_save_leaves_it") {
        return;
    }
    set(Goes::Into(Deletion::Permanent));
    let (fat, other) = (Place::new("vfat"), Place::new("ext4"));
    let save = |p: &Place, over: bool| match over {
        true => p.rt.block_on(crate::replace::write_file(&p.op, "p/a.jpg", 9, crate::replace::whole(b"the saved".to_vec()), Some(true))).unwrap(),
        false => p.rt.block_on(crate::replace::replace(&p.op, "p/a.jpg", b"the saved".to_vec(), Deletion::Permanent)).unwrap(),
    };
    let twins = [(".a.jpg.eyecansee-new", "a photo"), ("a.jpg", "a photo")];
    for over in [true, false] {
        fat.put(&twins);
        save(&fat, over);
        for when in ["saved", "opened again"] {
            let all = if when == "saved" { fat.files() } else { fat.opened() };
            assert_eq!(all.iter().filter(|(_, t)| t == "a photo").count(), 2, "{over}, {when}: {all:?}");
            assert!(all.len() == 3 && all.contains(&("a.jpg".into(), "the saved".into())) && all.contains(&(twins[0].0.into(), "a photo".into())), "{over}, {when}: {all:?}");
        }
        for (p, files) in [(&other, twins), (&fat, [(twins[0].0, "half"), twins[1]])] {
            p.put(&files);
            save(p, over);
            assert_eq!(p.opened(), owned(&[("a.jpg", "the saved")]), "{over}, as always");
        }
    }
}

/// The same for the original of a save cut short (K30b.3): with originals deleted for good the next save sent it to a trash,
/// and it freed the bytes of the photo. It gets another hidden name, and the save goes on.
#[test]
fn the_next_save_leaves_the_original_of_one_cut_short() {
    if own_folder("source::fat_names::shared_tests::the_next_save_leaves_the_original_of_one_cut_short") {
        return;
    }
    set(Goes::Into(Deletion::Permanent));
    let fat = Place::new("vfat");
    fat.put(&[(".a.jpg.eyecansee-old", "a photo"), ("a.jpg", "a photo")]);
    fat.rt.block_on(crate::replace::replace(&fat.op, "p/a.jpg", b"the saved".to_vec(), Deletion::Permanent)).unwrap();
    for when in ["saved", "opened again"] {
        let all = if when == "saved" { fat.files() } else { fat.opened() };
        assert!(all.len() == 3 && all.contains(&("a.jpg".into(), "the saved".into())), "{when}: {all:?}");
        assert_eq!(all.iter().filter(|(n, t)| t == "a photo" && n.starts_with(".a.jpg.eyecansee-")).count(), 2, "{when}: {all:?}");
        assert!(!fat.dir.join(crate::source::TRASH_DIR).exists() && !guard().join("data/Trash/files").exists(), "{when}: in a trash");
    }
}
