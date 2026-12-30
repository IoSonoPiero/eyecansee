//! In a trash of their own (`own_folder`), on a folder said to be a FAT disk. Made-up names and contents.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::copied_tests::{THERE, copied, trash_made};
use super::linux::Seats;
use crate::audit_family_1::{guard, own_folder};
use crate::source::{Deletion, Store, fat_names::steps};

/// "work/" with `files`, on a disk that is pulled out, and its store.
pub(super) fn work(files: &[&str]) -> (PathBuf, Store) {
    let (run, op) = internal(files);
    crate::stick::pretend::plug(&run);
    (run, op)
}

/// `work` on a disk that is not.
fn internal(files: &[&str]) -> (PathBuf, Store) {
    let run = guard();
    for f in files {
        let f = run.join("work").join(f);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "made up").unwrap();
    }
    let op = opendal::Operator::new(opendal::services::Fs::default().root(run.join("work").to_str().unwrap())).unwrap();
    (run, Store::Dal(op))
}

/// What is written to a FAT disk as the folder `own` of "work/", or a file that is not copied, goes to a trash that
/// is there (after `THERE`, on one that is pulled out): the note and the empty one made for it, the two names exchanged, the item, and only then the empty one, which goes.
/// On one that is pulled out the clusters are taken before the name of the note, and the names of the whole disk are
/// written before the empty one is closed (K30.3).
pub(super) fn sent(own: &str) -> Vec<String> {
    [vec!["folder data/Trash".to_string()], sent_inside(own)[..10].to_vec(), ["disk work", "folder work"].map(String::from).to_vec()].concat()
}

/// The same on an internal disk.
fn sent_inside(own: &str) -> Vec<String> {
    let (held, bin, info) = (format!("data/Trash/files/{own}"), "folder data/Trash/files", "folder data/Trash/info");
    [&format!("item data/Trash/info/{own}.trashinfo"), &format!("item {held}"), bin, info, &format!("swapped {held}"), &format!("item {held}"), bin, &format!("item work/{own}"), "folder work", &format!("removed work/{own}"), "folder work"].map(String::from).to_vec()
}

/// The item is written in the trash before anything is under its old name, a folder and a file, also the one
/// a paste replaces; the folders of a trash just made, before it goes there.
#[test]
fn a_trashed_item_is_written_to_a_fat_disk() {
    if own_folder("trash::system::tests::a_trashed_item_is_written_to_a_fat_disk") {
        return;
    }
    crate::test_skip::as_a_user();
    let (run, op) = work(&["x.jpg", "album/in.jpg", "over.jpg", "full.jpg", "closed.jpg"]);
    crate::crypt::pretend::mount(&run, "vfat");
    steps::watch(&run);
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(op.delete("album/", Deletion::SystemTrash)).unwrap();
    let mut first = sent("album");
    first.splice(5..5, ["folder data/Trash", "folder data"].map(String::from));
    assert_eq!(steps::taken(&run), [trash_made("album"), first].concat());
    assert!(run.join("data/Trash/files/album/in.jpg").exists() && !run.join("work/album").exists());
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), copied("x.jpg"));
    // The file a paste replaces.
    crate::replaced::put_away(&run.join("work/over.jpg"), Deletion::SystemTrash).unwrap();
    assert_eq!(steps::taken(&run), copied("over.jpg"));
    // Over the size, and with no room for a copy: as a folder.
    std::fs::File::create(run.join("work/long.mp4")).unwrap().set_len((256 << 20) + 1).unwrap();
    rt.block_on(op.delete("long.mp4", Deletion::SystemTrash)).unwrap();
    let there = THERE.map(String::from).to_vec();
    assert_eq!(steps::taken(&run), [there.clone(), sent("long.mp4")].concat());
    steps::never(&run, "copied", libc::ENOSPC);
    rt.block_on(op.delete("full.jpg", Deletion::SystemTrash)).unwrap();
    let hidden = "data/Trash/(hidden)";
    let given_up = [format!("made {hidden}"), format!("copied {hidden}"), format!("cleared {hidden}"), "disk data/Trash".into(), "folder data/Trash".into()];
    assert_eq!(steps::taken(&run), [there.clone(), given_up.to_vec(), there, sent("full.jpg")].concat());
    // One that cannot be read goes as it always did.
    std::fs::set_permissions(run.join("work/closed.jpg"), std::fs::Permissions::from_mode(0o000)).unwrap();
    rt.block_on(op.delete("closed.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), ["trashed work/closed.jpg"]);
    assert!(run.join("data/Trash/files/closed.jpg").exists());
}

/// An internal FAT or exFAT disk, which is not pulled out: nothing is copied (D463), and a trash is made as it was.
#[test]
fn on_an_internal_fat_disk_nothing_is_copied() {
    if own_folder("trash::system::tests::on_an_internal_fat_disk_nothing_is_copied") {
        return;
    }
    let (run, op) = internal(&["first.jpg", "x.jpg", "over.jpg", "ex.jpg"]);
    crate::crypt::pretend::mount(&run, "vfat");
    let rt = tokio::runtime::Runtime::new().unwrap();
    steps::watch(&run);
    rt.block_on(op.delete("first.jpg", Deletion::SystemTrash)).unwrap();
    let mut first = sent_inside("first.jpg");
    first.splice(4..4, ["folder data/Trash", "folder data"].map(String::from));
    assert_eq!(steps::taken(&run), first);
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), sent_inside("x.jpg"));
    crate::replaced::put_away(&run.join("work/over.jpg"), Deletion::SystemTrash).unwrap();
    assert_eq!(steps::taken(&run), sent_inside("over.jpg"));
    assert!(!super::by_copy(&run.join("work")));
    steps::no_swap(&run);
    rt.block_on(op.delete("ex.jpg", Deletion::SystemTrash)).unwrap();
    let steps = steps::taken(&run);
    assert!(steps.contains(&"trashed work/ex.jpg".into()) && !steps.iter().any(|s| s.contains("(hidden)")), "{steps:?}");
    crate::stick::pretend::plug(&run);
    assert!(super::by_copy(&run.join("work")));
}

/// The stick pulled out before the item is written: said of the disk (D458), never "deleted".
#[test]
fn an_item_not_written_is_not_said_deleted() {
    if own_folder("trash::system::tests::an_item_not_written_is_not_said_deleted") {
        return;
    }
    let (run, op) = work(&["x.jpg"]);
    crate::crypt::pretend::mount(&run, "vfat");
    steps::refuse(&run);
    let sys = crate::stick::pretend::on_disk(&run.join("work"), |_| {});
    crate::stick::pretend::gone_from(&sys);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r = rt.block_on(op.delete("x.jpg", Deletion::SystemTrash));
    assert!(r.as_ref().is_err_and(|e| crate::fault::os_code(&e.1) == Some(5)), "{r:?}");
    assert_eq!(rt.block_on(crate::stick::undone(&op, "x.jpg", r)), Err(("error-detail", crate::stick::GONE.to_string())));
    assert_eq!((std::fs::read(run.join("work/x.jpg")).unwrap(), held(&run)), (b"made up".to_vec(), Default::default()));
}

/// The stick pulled out as a save sends the original to the trash: said of the disk, never in the words of the library
/// (Kubuntu, 28/12/2026: "Error during a `trash` operation"). The original stays, and nothing hidden.
#[test]
fn a_save_says_that_the_stick_went() {
    if own_folder("trash::system::tests::a_save_says_that_the_stick_went") {
        return;
    }
    let (run, op) = work(&["x.jpg"]);
    crate::crypt::pretend::mount(&run, "vfat");
    for d in ["files", "info"] {
        std::fs::create_dir_all(run.join("data/Trash").join(d)).unwrap();
    }
    steps::never(&run.join("data/Trash"), "item", libc::EIO);
    crate::stick::pretend::gone_from(&crate::stick::pretend::on_disk(&run.join("work"), |_| {}));
    let rt = tokio::runtime::Runtime::new().unwrap();
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        let went = i18n.t_args("fault-unplugged", &[("known", "no"), ("name", "")]);
        let e = rt.block_on(crate::replace::replace(&op, "x.jpg", b"new".to_vec(), Deletion::SystemTrash)).unwrap_err();
        assert_eq!(i18n.save_failed(&e), i18n.t_args("save-failed", &[("detail", &went)]), "{e:?}");
        // The editor's Overwrite.
        let e = rt.block_on(crate::replace::replace_keeping(&op, "x.jpg", b"new".to_vec(), Deletion::SystemTrash)).unwrap_err();
        assert_eq!(e, ("error-trash-failed", crate::stick::GONE.to_string()));
        assert!(!i18n.save_failed(&e).contains("FileSystem"), "{}", i18n.save_failed(&e));
    }
    let left: Vec<_> = std::fs::read_dir(run.join("work")).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!((left, std::fs::read(run.join("work/x.jpg")).unwrap(), held(&run)), (vec!["x.jpg".into()], b"made up".to_vec(), Default::default()));
}

/// A disk that does not exchange names (exFAT): a file is copied, and goes once the copy is on the disk; a
/// folder is renamed to the name made free, nothing over it, and then written as any rename.
#[test]
fn a_disk_that_does_not_exchange_names() {
    if own_folder("trash::system::tests::a_disk_that_does_not_exchange_names") {
        return;
    }
    let (run, op) = work(&["x.jpg", "album/in.jpg"]);
    crate::crypt::pretend::mount(&run, "exfat");
    steps::no_swap(&run);
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    std::fs::write(run.join("work/copied.jpg"), "made up").unwrap();
    steps::watch(&run);
    rt.block_on(op.delete("copied.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), copied("copied.jpg"));
    for d in ["files/copied.jpg", "info/copied.jpg.trashinfo"] {
        std::fs::remove_file(run.join("data/Trash").join(d)).unwrap();
    }
    rt.block_on(op.delete("album/", Deletion::SystemTrash)).unwrap();
    let steps = steps::taken(&run);
    assert_eq!(steps[7..], ["swapped data/Trash/files/album", "removed data/Trash/files/album", "trashed work/album", "item data/Trash/files/album", "item data/Trash/info/album.trashinfo", "folder data/Trash/files", "folder data/Trash/info", "folder work"]);
    assert_eq!(held(&run), [["album", "x.jpg"].map(String::from).to_vec(), ["album.trashinfo", "x.jpg.trashinfo"].map(String::from).to_vec()]);
    assert_eq!(std::fs::read(run.join("data/Trash/files/x.jpg")).unwrap(), b"made up");
    assert!(run.join("data/Trash/files/album/in.jpg").exists() && std::fs::read_dir(run.join("work")).unwrap().next().is_none());
}

/// What the `trash` crate makes and what we make, by a copy, an exchange and a rename, of the same items one after
/// the other: the same names, permissions, dates and notes, and the date in the note in the same form.
/// Names twice, not UTF-8, with signs, a link.
#[test]
fn the_same_trash_as_the_crate() {
    use std::os::unix::ffi::OsStringExt;
    if own_folder("trash::system::tests::the_same_trash_as_the_crate") {
        return;
    }
    let (run, _) = work(&[]);
    crate::crypt::pretend::mount(&run, "vfat");
    let names: Vec<std::ffi::OsString> = vec!["x.jpg".into(), "100% ~a_b-c (1)+é#?&=.jpg".into(), std::ffi::OsString::from_vec(b"made\xffup.jpg".to_vec()), "album".into(), "link.jpg".into()];
    let made = |how: &dyn Fn(&Path)| {
        for own in names.iter().chain(&names).chain(&names) {
            let item = run.join("work/a b").join(own);
            std::fs::create_dir_all(item.parent().unwrap()).unwrap();
            match own.to_str() {
                Some("album") => std::fs::create_dir(&item).unwrap(),
                Some("link.jpg") => std::os::unix::fs::symlink("nowhere", &item).unwrap(),
                _ => {
                    std::fs::write(&item, "made up").unwrap();
                    let file = std::fs::File::options().write(true).open(&item).unwrap();
                    file.set_permissions(std::fs::Permissions::from_mode(0o440)).unwrap();
                    file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)).unwrap();
                }
            }
            how(&item);
            assert!(item.symlink_metadata().is_err(), "{own:?}");
        }
        let trash = run.join("data/Trash");
        let mut all = Vec::new();
        for d in ["files", "info"] {
            all.push((PathBuf::from(d), trash.join(d).metadata().unwrap().permissions().mode(), String::new()));
            for f in std::fs::read_dir(trash.join(d)).unwrap().map(|f| f.unwrap()) {
                let text = if d == "info" { std::fs::read_to_string(f.path()).unwrap() } else { String::new() };
                // The digits of the date alone.
                let (path, date) = text.split_once("DeletionDate=").unwrap_or_default();
                let date: String = date.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
                let meta = f.metadata().unwrap();
                let dated = if d == "files" && meta.is_file() { format!("{:?}", meta.modified().unwrap()) } else { String::new() };
                all.push((f.path().strip_prefix(&trash).unwrap().to_path_buf(), meta.permissions().mode(), format!("{path}{date}{dated}")));
            }
        }
        all.sort();
        // Not those of the other disks there.
        let listed: Vec<_> = ::trash::os_limited::list().unwrap().into_iter().filter(|i| Path::new(&i.id).starts_with(&trash)).collect();
        let near = jiff::Timestamp::now().as_second();
        assert!(listed.iter().all(|i| (near - 600..=near + 1).contains(&i.time_deleted)), "{listed:?}");
        let mut from: Vec<_> = listed.iter().map(|i| i.original_path()).collect();
        from.sort();
        std::fs::remove_dir_all(&trash).unwrap();
        (all, from)
    };
    let theirs = made(&|item| ::trash::delete(item).unwrap());
    let ours = made(&|item| super::delete(item).unwrap());
    assert_eq!(ours, theirs, "copied");
    steps::never(&run, "copied", libc::ENOSPC);
    let ours = made(&|item| super::delete(item).unwrap());
    assert_eq!((theirs.0.len(), theirs.1.len()), (2 + 2 * 3 * names.len(), 3 * names.len()));
    assert_eq!(ours, theirs, "exchanged");
    steps::no_swap(&run);
    let ours = made(&|item| super::delete(item).unwrap());
    assert_eq!(ours, theirs, "renamed");
}

/// Undo of a paste, and Restore, find what we sent there; the item is back whole, its note gone.
#[test]
fn what_we_send_is_found_again() {
    if own_folder("trash::system::tests::what_we_send_is_found_again") {
        return;
    }
    let (run, _) = work(&["x.jpg"]);
    crate::crypt::pretend::mount(&run, "vfat");
    let item = run.join("work/x.jpg");
    let away = crate::replaced::put_away(&item, Deletion::SystemTrash).unwrap();
    assert!(!item.exists() && crate::replaced::trashed_from(&item) == [run.join("data/Trash/files/x.jpg")]);
    steps::watch(&run);
    crate::replaced::back_now(&away).unwrap();
    assert_eq!((std::fs::read(&item).unwrap(), held(&run)), (b"made up".to_vec(), Default::default()));
    // The item on the disk under its name first, as before; then the note, off the disk before "done" (K30.2, D505).
    let steps = steps::taken(&run);
    let written = steps.iter().position(|s| s == "item work/x.jpg").unwrap();
    let gone = steps.iter().position(|s| s == "disk data/Trash/info").unwrap_or_else(|| panic!("{steps:?}"));
    assert!(written < gone, "{steps:?}");
    assert_eq!(steps[gone..], ["disk data/Trash/info", "folder data/Trash/info"], "{steps:?}");
}

/// Only our own empty one is removed: not what another program wrote in it, nor another empty file of that
/// name, nor a folder with something in it.
#[test]
fn only_our_own_empty_file_goes() {
    let dir = std::env::temp_dir().join(format!("eyecansee-fat-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("x.jpg");
    let ours = super::fat::empty(&path, false).unwrap();
    assert!(super::fat::empty(&path, false).is_err_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists));
    std::fs::write(&path, "theirs").unwrap();
    super::fat::remove_empty(&ours, &path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, "").unwrap();
    super::fat::remove_empty(&ours, &path).unwrap();
    assert!(path.exists(), "another empty file");
    let ours = super::fat::empty(&dir.join("album"), true).unwrap();
    std::fs::write(dir.join("album/in.jpg"), "theirs").unwrap();
    super::fat::remove_empty(&ours, &dir.join("album")).unwrap();
    assert!(dir.join("album/in.jpg").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The trash of a disk: the administrator's only if sticky, no link, and with a folder of the user.
#[test]
fn the_trash_of_a_disk_is_the_one_of_the_crate() {
    let top = std::env::temp_dir().join(format!("eyecansee-fat-bin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    std::fs::create_dir_all(top.join("shared/7")).unwrap();
    let bin = || super::fat::disk_bin(&top, 7).unwrap().strip_prefix(&top).unwrap().to_path_buf();
    let mode = |dir: &str, mode| std::fs::set_permissions(top.join(dir), std::fs::Permissions::from_mode(mode)).unwrap();
    assert_eq!(bin(), Path::new(".Trash-7"));
    assert!(!top.join(".Trash-7").exists(), "made before it is needed");
    mode("shared", 0o1777);
    std::os::unix::fs::symlink("shared", top.join(".Trash")).unwrap();
    assert_eq!(bin(), Path::new(".Trash-7"), "a link");
    std::fs::remove_file(top.join(".Trash")).unwrap();
    std::fs::rename(top.join("shared"), top.join(".Trash")).unwrap();
    assert_eq!(bin(), Path::new(".Trash/7"));
    mode(".Trash", 0o777);
    assert_eq!(bin(), Path::new(".Trash-7"), "not sticky");
    mode(".Trash", 0o1777);
    std::fs::remove_dir(top.join(".Trash/7")).unwrap();
    assert_eq!(bin(), Path::new(".Trash-7"), "none of the user");
    std::fs::remove_dir_all(&top).unwrap();
}

/// On another disk nothing more is written than before.
#[test]
fn only_a_fat_disk_is_written() {
    if own_folder("trash::system::tests::only_a_fat_disk_is_written") {
        return;
    }
    let (run, op) = work(&["x.jpg"]);
    crate::crypt::pretend::mount(&run, "ext4");
    steps::watch(&run);
    tokio::runtime::Runtime::new().unwrap().block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), ["trashed work/x.jpg"]);
}

/// The names in "files" and "info" of the trash of `run`, sorted.
pub(super) fn held(run: &Path) -> [Vec<String>; 2] {
    ["files", "info"].map(|d| {
        let mut names: Vec<_> = std::fs::read_dir(run.join("data/Trash").join(d)).into_iter().flatten().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    })
}

/// A file in a folder that cannot be written (CESVUO): refused, whole in its place, and nothing left of it
/// in the trash, from Delete and from a paste over it. What was there with its name stays: a file
/// with its note, and an empty one without.
#[test]
fn a_refused_deletion_leaves_nothing_in_the_trash() {
    if own_folder("trash::system::tests::a_refused_deletion_leaves_nothing_in_the_trash") {
        return;
    }
    crate::test_skip::as_a_user();
    refused_leaves_nothing("ext4");
    let _ = (std::fs::remove_dir_all(guard().join("data/Trash")), std::fs::remove_dir_all(guard().join("work")));
    refused_leaves_nothing("vfat");
}

/// With "work/" and the trash on a disk of `kind`.
fn refused_leaves_nothing(kind: &'static str) {
    let (run, op) = work(&["d/x.jpg", "x.jpg"]);
    crate::crypt::pretend::mount(&run, kind);
    let closed = |mode| std::fs::set_permissions(run.join("work/d"), std::fs::Permissions::from_mode(mode)).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let refused = || {
        closed(0o555);
        let r = rt.block_on(op.delete("d/x.jpg", Deletion::SystemTrash));
        let pasted = crate::replaced::put_away(&run.join("work/d/x.jpg"), Deletion::SystemTrash);
        closed(0o755);
        assert!(r.is_err() && pasted.is_err(), "{r:?}");
        assert_eq!(std::fs::read(run.join("work/d/x.jpg")).unwrap(), b"made up");
    };
    refused();
    assert_eq!(held(&run), [Vec::<String>::new(), Vec::new()]);
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    std::fs::write(run.join("data/Trash/files/x.jpg.2"), "").unwrap();
    refused();
    assert_eq!(held(&run), [vec!["x.jpg".to_string(), "x.jpg.2".into()], vec!["x.jpg.trashinfo".into()]]);
    assert_eq!(std::fs::read(run.join("data/Trash/files/x.jpg")).unwrap(), b"made up");
}

/// Nothing is touched when one of the three is not so: the file there is not empty, the item is not in its
/// place, or as it was; nor when another program has a note of that name.
#[test]
fn a_file_of_the_trash_that_may_be_of_others_stays() {
    if own_folder("trash::system::tests::a_file_of_the_trash_that_may_be_of_others_stays") {
        return;
    }
    let (run, _) = work(&["x.jpg"]);
    for d in ["files", "info"] {
        std::fs::create_dir_all(run.join("data/Trash").join(d)).unwrap();
    }
    let (item, there, note) = (run.join("work/x.jpg"), run.join("data/Trash/files/x.jpg"), run.join("data/Trash/info/x.jpg.trashinfo"));
    for what in ["not empty", "gone", "changed", "noted", "ours"] {
        std::fs::write(&item, "made up").unwrap();
        let seats = Seats::before(&item).unwrap();
        std::fs::write(&there, if what == "not empty" { "theirs" } else { "" }).unwrap();
        match what {
            "gone" => std::fs::remove_file(&item).unwrap(),
            "changed" => std::fs::write(&item, "made up, longer").unwrap(),
            "noted" => std::fs::write(&note, "theirs").unwrap(),
            _ => {}
        }
        seats.clear();
        assert_eq!((there.exists(), note.exists()), (what != "ours", what == "noted"), "{what}");
        let _ = (std::fs::remove_file(&there), std::fs::remove_file(&note));
    }
}

/// The trash on another disk (K30.5): the crate copies there, and at an error takes back the note alone. What it copied goes
/// if all of it is in its place still; if not it is seen in the trash, with its note, and nothing of it is deleted.
#[test]
fn half_a_copy_to_the_trash_of_another_disk_is_not_left_unseen() {
    if own_folder("trash::system::tests::half_a_copy_to_the_trash_of_another_disk_is_not_left_unseen") {
        return;
    }
    let (run, _) = work(&["x.jpg", "album/a.jpg", "album/in/b.jpg"]);
    let bin = run.join("data/Trash");
    for d in ["files", "info"] {
        std::fs::create_dir_all(bin.join(d)).unwrap();
    }
    crate::replaced::OTHER_DISK.store(true, std::sync::atomic::Ordering::Relaxed);
    let (photo, album) = (run.join("work/x.jpg"), run.join("work/album"));
    let left = |item: &Path, make: &dyn Fn(&Path)| {
        let seats = Seats::before(item).unwrap();
        make(&bin.join("files").join(item.file_name().unwrap()));
        seats.clear();
        let there = held(&run);
        let note = std::fs::read_to_string(bin.join(format!("info/{}.trashinfo", item.file_name().unwrap().to_str().unwrap())));
        ["files", "info"].iter().for_each(|d| {
            std::fs::remove_dir_all(bin.join(d)).unwrap();
            std::fs::create_dir(bin.join(d)).unwrap();
        });
        (there.map(|n| n.len()), note.unwrap_or_default())
    };
    let none = ([0, 0], String::new());
    assert_eq!(left(&photo, &|to| std::fs::write(to, "made").unwrap()), none, "half a file");
    assert_eq!(left(&photo, &|to| std::fs::write(to, "made up").unwrap()), none, "a whole one, the file not deleted");
    assert_eq!(left(&album, &|to| {
        std::fs::create_dir(to).unwrap();
        std::fs::write(to.join("a.jpg"), "made").unwrap();
    }), none, "half a folder");
    let kept = |(there, note): ([usize; 2], String), item: &Path| assert!(there == [1, 1] && note.contains(&format!("\nPath={}\n", item.display())), "{item:?}: {there:?} {note:?}");
    kept(left(&photo, &|to| std::fs::write(to, "other").unwrap()), &photo);
    // The folder copied whole, and part of it deleted from its place.
    kept(left(&album, &|to| {
        std::fs::create_dir_all(to.join("in")).unwrap();
        ["a.jpg", "in/b.jpg"].iter().for_each(|f| _ = std::fs::copy(album.join(f), to.join(f)).unwrap());
        std::fs::remove_file(album.join("a.jpg")).unwrap();
    }), &album);
}
