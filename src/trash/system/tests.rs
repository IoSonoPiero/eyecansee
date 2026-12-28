//! In a trash of their own (`own_folder`), on a folder said to be a FAT disk. Made-up names and contents.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::linux::Seats;
use crate::audit_family_1::{guard, own_folder};
use crate::source::{Deletion, Store, fat_names::steps};

/// "work/" with `files`, and its store.
fn work(files: &[&str]) -> (PathBuf, Store) {
    let run = guard();
    for f in files {
        let f = run.join("work").join(f);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "made up").unwrap();
    }
    let op = opendal::Operator::new(opendal::services::Fs::default().root(run.join("work").to_str().unwrap())).unwrap();
    (run, Store::Dal(op))
}

/// The item, its note, their folders, those of a trash just made, and then the folder it left.
#[test]
fn a_trashed_item_is_written_to_a_fat_disk() {
    if own_folder("trash::system::tests::a_trashed_item_is_written_to_a_fat_disk") {
        return;
    }
    crate::test_skip::as_a_user();
    let (run, op) = work(&["x.jpg", "album/in.jpg", "over.jpg", "closed.jpg"]);
    crate::crypt::pretend::mount(&run, "vfat");
    steps::watch(&run);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let there = |own: &str| [format!("trashed work/{own}"), format!("item data/Trash/files/{own}"), format!("item data/Trash/info/{own}.trashinfo"), "folder data/Trash/files".into(), "folder data/Trash/info".into()].to_vec();
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), [there("x.jpg"), ["folder data/Trash", "folder data", "folder work"].map(String::from).to_vec()].concat());
    rt.block_on(op.delete("album/", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), [there("album"), vec!["folder work".into()]].concat());
    // The file a paste replaces.
    crate::replaced::put_away(&run.join("work/over.jpg"), Deletion::SystemTrash).unwrap();
    assert_eq!(steps::taken(&run), [there("over.jpg"), vec!["folder work".into()]].concat());
    // One that cannot be read goes as it always did.
    std::fs::set_permissions(run.join("work/closed.jpg"), std::fs::Permissions::from_mode(0o000)).unwrap();
    rt.block_on(op.delete("closed.jpg", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), ["trashed work/closed.jpg"]);
    assert!(run.join("data/Trash/files/closed.jpg").exists());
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
fn held(run: &Path) -> [Vec<String>; 2] {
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
    let (run, op) = work(&["d/x.jpg", "x.jpg"]);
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
