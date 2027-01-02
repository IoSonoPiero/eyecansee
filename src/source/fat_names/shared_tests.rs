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

    /// The same on Windows.
    fn windows(kind: &'static str) -> Self {
        let place = Self::new(kind);
        crate::source::fat_names::AS_WINDOWS.lock().unwrap().push(place.dir.clone());
        place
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

/// DUENOMIREC: Windows does not say whether a hidden file of a FAT or exFAT disk has the bytes of another name,
/// which may have been changed or renamed since: opening the folder deletes none there, and the photo is as it was.
/// On NTFS they go.
#[test]
fn on_windows_opening_the_folder_deletes_none() {
    if own_folder("source::fat_names::shared_tests::on_windows_opening_the_folder_deletes_none") {
        return;
    }
    set(Goes::Into(Deletion::Permanent));
    // Its photo is not there, and its name is cut.
    let cut = crate::trash::hidden(&format!("{}.jpg", "x".repeat(245)), crate::trash::NEW);
    let (new, old) = (".a.jpg.eyecansee-new", ".a.jpg.eyecansee-old");
    for (kind, stays) in [("exfat", true), ("vfat", true), ("ntfs", false)] {
        let p = Place::windows(kind);
        for (hidden, text) in [(new, "half"), (COPY, "half"), (&cut, "half"), (old, "a photo"), (old, "original")] {
            let files = [(hidden, text), ("a.jpg", "a photo")];
            p.put(&files);
            if hidden == old {
                // Of another date than its photo, and of a save that ended.
                std::fs::File::options().write(true).open(p.dir.join(old)).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000)).unwrap();
                p.rt.block_on(crate::save_lock::over(&p.op, "p/a.jpg", &format!("p/{old}"))).unwrap();
            }
            for when in ["opened", "opened again"] {
                let mut all = p.opened();
                // The new file of a change that is said has another hidden name (`a_change_given_up_is_said_once`).
                if stays && hidden == new && all[0].0 != new {
                    assert!(crate::trash::leftover(&all[0].0), "{kind}, {text}, {when}: {all:?}");
                    all[0].0 = new.into();
                }
                assert_eq!(all, owned(if stays { &files } else { &files[1..] }), "{kind}, {hidden}, {text}, {when}");
            }
        }
    }
}

/// DUENOMIREC: on such a disk the new file of a save cut short is not deleted, but the change given up is said as on
/// any other, once, when it is sure: that file has another byte than the photo in the same place, or none at all.
/// With the same bytes as far as both go they may be one file, and the change is there: nothing is said.
#[test]
fn on_windows_a_change_given_up_is_said_once() {
    if own_folder("source::fat_names::shared_tests::on_windows_a_change_given_up_is_said_once") {
        return;
    }
    set(Goes::Into(Deletion::Permanent));
    let new = ".a.jpg.eyecansee-new";
    let long = "x".repeat(3 << 20);
    let late = format!("{}y and more", &long[1..]);
    for kind in ["exfat", "vfat", "ntfs"] {
        let p = Place::windows(kind);
        let said = || p.rt.block_on(p.op.list("p/")).unwrap().cut_short;
        let cases = [("half", "a photo", true), ("", "a photo", true), ("the changed photo", "a photo", true), (&late, &long, true), ("a pho", "a photo", false), ("a photo and more", "a photo", false), ("half", "", false)];
        for (text, photo, sure) in cases {
            // Without these two files on NTFS: there nothing is in doubt.
            let what = format!("{kind}, {} bytes over {}", text.len(), photo.len());
            let sure = sure || kind == "ntfs";
            p.put(&[(new, text), ("a.jpg", photo)]);
            assert_eq!(said(), if sure { vec!["a.jpg"] } else { vec![] }, "{what}");
            assert!(said().is_empty() && said().is_empty(), "{what}, said again");
            let all = p.files();
            assert!(all.contains(&("a.jpg".into(), photo.into())), "{what}: the photo touched");
            let hidden: Vec<_> = all.iter().filter(|(n, _)| n != "a.jpg").map(|(n, t)| (crate::trash::leftover(n), *t == text, n == new)).collect();
            assert_eq!(hidden, if kind == "ntfs" { vec![] } else { vec![(true, true, !sure)] }, "{what}");
        }
        // The save had worked, and its photo was renamed since, another one being a.jpg: not said of that one, and
        // the hidden file, which may have the bytes of b.jpg, is there as it was.
        if kind != "ntfs" {
            let files = [(new, "the saved"), ("a.jpg", "another"), ("b.jpg", "the saved")];
            p.put(&files);
            assert!(said().is_empty(), "{kind}, renamed since");
            assert_eq!(p.files(), owned(&files), "{kind}, renamed since");
        }
        // Written since its new file was: nobody knows by what.
        p.put(&[(new, "half"), ("a.jpg", "a photo")]);
        std::fs::File::options().write(true).open(p.dir.join("a.jpg")).unwrap().set_modified(SystemTime::now()).unwrap();
        assert!(said().is_empty(), "{kind}, written since");
        // Being saved in another window.
        p.put(&[(new, "half"), ("a.jpg", "a photo")]);
        let window = crate::save_lock::take(&p.dir.join("a.jpg")).unwrap();
        assert!(said().is_empty() && p.dir.join(new).exists(), "{kind}, being saved");
        drop(window);
        assert_eq!(said(), ["a.jpg"], "{kind}, no longer being saved");
    }
}

/// On such a disk of Windows an original put aside has its name back as always, its new file there or not; with
/// the name taken it is seen next to the photo, or goes to the trash folder: a rename deletes nothing.
#[test]
fn on_windows_an_original_has_its_name_back() {
    if own_folder("source::fat_names::shared_tests::on_windows_an_original_has_its_name_back") {
        return;
    }
    set(Goes::Into(Deletion::TrashFolder));
    let p = Place::windows("exfat");
    for end in ["old", "aside", "moving"] {
        let hidden = format!(".a.jpg.eyecansee-{end}");
        p.put(&[(&hidden, "original")]);
        assert_eq!(p.opened(), owned(&[("a.jpg", "original")]), "{end}");
        p.put(&[(&hidden, "original"), (".a.jpg.eyecansee-new", "half")]);
        assert!(p.opened().contains(&("a.jpg".into(), "original".into())), "{end}, its new file there: {:?}", p.files());
        p.put(&[(&hidden, "original"), ("a.jpg", "the saved")]);
        let all = p.opened();
        assert!(!all.iter().any(|(n, _)| *n == hidden) && all.contains(&("a.jpg".into(), "the saved".into())), "{end}, its name taken: {all:?}");
        let trash = p.dir.join(crate::source::TRASH_DIR);
        assert!(all.iter().any(|(_, t)| t == "original") != trash.exists(), "{end}, in one place: {all:?}");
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
    let other = Place::new("ext4");
    let save =|p: &Place, over: bool| match over {
        true => p.rt.block_on(crate::replace::write_file(&p.op, "p/a.jpg", 9, crate::replace::whole(b"the saved".to_vec()), Some(true))).unwrap(),
        false => p.rt.block_on(crate::replace::replace(&p.op, "p/a.jpg", b"the saved".to_vec(), Deletion::Permanent)).unwrap(),
    };
    let twins = [(".a.jpg.eyecansee-new", "a photo"), ("a.jpg", "a photo")];
    for (fat, over) in [Place::new("vfat"), Place::windows("exfat")].iter().flat_map(|p| [(p, true), (p, false)]) {
        fat.put(&twins);
        save(fat, over);
        for when in ["saved", "opened again"] {
            let all = if when == "saved" { fat.files() } else { fat.opened() };
            assert_eq!(all.iter().filter(|(_, t)| t == "a photo").count(), 2, "{over}, {when}: {all:?}");
            assert!(all.len() == 3 && all.contains(&("a.jpg".into(), "the saved".into())) && all.contains(&(twins[0].0.into(), "a photo".into())), "{over}, {when}: {all:?}");
        }
        for (p, files) in [(&other, twins), (fat, [(twins[0].0, "half"), twins[1]])] {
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
    for fat in [Place::new("vfat"), Place::windows("exfat")] {
        fat.put(&[(".a.jpg.eyecansee-old", "a photo"), ("a.jpg", "a photo")]);
        fat.rt.block_on(crate::replace::replace(&fat.op, "p/a.jpg", b"the saved".to_vec(), Deletion::Permanent)).unwrap();
        for when in ["saved", "opened again"] {
            let all = if when == "saved" { fat.files() } else { fat.opened() };
            assert!(all.len() == 3 && all.contains(&("a.jpg".into(), "the saved".into())), "{when}: {all:?}");
            assert_eq!(all.iter().filter(|(n, t)| t == "a photo" && n.starts_with(".a.jpg.eyecansee-")).count(), 2, "{when}: {all:?}");
            assert!(!fat.dir.join(crate::source::TRASH_DIR).exists() && !guard().join("data/Trash/files").exists(), "{when}: in a trash");
        }
    }
}
