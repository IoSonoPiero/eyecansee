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

/// What is written to a FAT disk as `own` of "work/" goes to a trash that is there: the note and the empty
/// file made for it, the two names exchanged, the item, and only then the empty one, which goes.
fn sent(own: &str) -> Vec<String> {
    let (held, bin, info) = (format!("data/Trash/files/{own}"), "folder data/Trash/files", "folder data/Trash/info");
    [&format!("item data/Trash/info/{own}.trashinfo"), &format!("item {held}"), bin, info, &format!("swapped {held}"), &format!("item {held}"), bin, &format!("item work/{own}"), "folder work", &format!("removed work/{own}"), "folder work"].map(String::from).to_vec()
}

/// The item is written in the trash before anything is under its old name, also with a folder and the
/// file a paste replaces; the folders of a trash just made, before it goes there.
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
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
    let mut first = sent("x.jpg");
    first.splice(4..4, ["folder data/Trash", "folder data"].map(String::from));
    assert_eq!(steps::taken(&run), first);
    rt.block_on(op.delete("album/", Deletion::SystemTrash)).unwrap();
    assert_eq!(steps::taken(&run), sent("album"));
    assert!(run.join("data/Trash/files/album/in.jpg").exists() && !run.join("work/album").exists());
    // The file a paste replaces.
    crate::replaced::put_away(&run.join("work/over.jpg"), Deletion::SystemTrash).unwrap();
    assert_eq!(steps::taken(&run), sent("over.jpg"));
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
    assert_eq!((std::fs::read(run.join("work/x.jpg")).unwrap(), held(&run)), (b"made up".to_vec(), Default::default()));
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
    let steps = steps::taken(&run);
    assert_eq!(steps[4..], ["swapped data/Trash/files/copied.jpg", "copied data/Trash/files/copied.jpg", "item data/Trash/files/copied.jpg", "folder data/Trash/files", "removed work/copied.jpg", "folder work"]);
    for d in ["files/copied.jpg", "info/copied.jpg.trashinfo"] {
        std::fs::remove_file(run.join("data/Trash").join(d)).unwrap();
    }
    rt.block_on(op.delete("album/", Deletion::SystemTrash)).unwrap();
    let steps = steps::taken(&run);
    assert_eq!(steps[4..], ["swapped data/Trash/files/album", "removed data/Trash/files/album", "trashed work/album", "item data/Trash/files/album", "item data/Trash/info/album.trashinfo", "folder data/Trash/files", "folder data/Trash/info", "folder work"]);
    assert_eq!(held(&run), [["album", "x.jpg"].map(String::from).to_vec(), ["album.trashinfo", "x.jpg.trashinfo"].map(String::from).to_vec()]);
    assert_eq!(std::fs::read(run.join("data/Trash/files/x.jpg")).unwrap(), b"made up");
    assert!(run.join("data/Trash/files/album/in.jpg").exists() && std::fs::read_dir(run.join("work")).unwrap().next().is_none());
}

/// The disk fails at each step in turn, once or from there on, as when it is pulled out: never "deleted",
/// and the item is whole somewhere. Failing once, it is in its place with nothing of ours in the trash,
/// or, when only its old folder was not written, in the trash.
#[test]
fn an_error_at_each_step_loses_nothing() {
    if own_folder("trash::system::tests::an_error_at_each_step_loses_nothing") {
        return;
    }
    let (run, op) = work(&[]);
    crate::crypt::pretend::mount(&run, "vfat");
    steps::watch(&run);
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (path, inside) in [("x.jpg", ""), ("album/", "in.jpg")] {
        let (item, there) = (run.join("work").join(path), run.join("data/Trash/files").join(path));
        for (n, on) in (0..11).flat_map(|n| [(n, false), (n, true)]) {
            let _ = (std::fs::remove_dir_all(run.join("work")), std::fs::remove_dir_all(run.join("data/Trash")));
            work(&[&format!("{path}{inside}")]);
            for d in ["files", "info"] {
                std::fs::create_dir_all(run.join("data/Trash").join(d)).unwrap();
            }
            steps::taken(&run);
            steps::fail(&run, n, on);
            let r = rt.block_on(op.delete(path, Deletion::SystemTrash));
            let (what, held) = (format!("{path} step {n} {on}: {:?}", steps::taken(&run)), held(&run));
            assert!(r.as_ref().is_err_and(|e| crate::fault::os_code(&e.1) == Some(5)), "{what}: {r:?}");
            let whole = |p: &Path| std::fs::read(if inside.is_empty() { p.to_path_buf() } else { p.join(inside) }).is_ok_and(|b| b == b"made up");
            assert!(whole(&item) || whole(&there) && held[1].len() == 1, "{what}: lost");
            if n < 10 && !on {
                assert!(whole(&item) && held == <[Vec<String>; 2]>::default(), "{what}: {held:?}");
            }
            if n < 5 {
                assert!(whole(&item), "{what}: {held:?}");
            }
        }
    }
    // No step after those: the last one is the eleventh.
    let _ = (std::fs::remove_dir_all(run.join("work")), std::fs::remove_dir_all(run.join("data/Trash/files")), std::fs::remove_dir_all(run.join("data/Trash/info")));
    work(&["x.jpg"]);
    for d in ["files", "info"] {
        std::fs::create_dir_all(run.join("data/Trash").join(d)).unwrap();
    }
    steps::fail(&run, 11, false);
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
}

/// The same where a file is copied: the copy refused (4), it goes by a rename; its error, or that of the
/// original that does not go (5, 6, 7), leaves the original alone; its old folder not written (8), it is
/// in the trash. With all the steps after it refused too, what was given up may stay, a copy with its note.
#[test]
fn an_error_at_each_step_of_a_copy_loses_nothing() {
    if own_folder("trash::system::tests::an_error_at_each_step_of_a_copy_loses_nothing") {
        return;
    }
    let (run, op) = work(&[]);
    crate::crypt::pretend::mount(&run, "exfat");
    steps::no_swap(&run);
    steps::watch(&run);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (item, there) = (run.join("work/x.jpg"), run.join("data/Trash/files/x.jpg"));
    for (n, on) in (0..9).flat_map(|n| [(n, false), (n, true)]) {
        let _ = (std::fs::remove_dir_all(run.join("work")), std::fs::remove_dir_all(run.join("data/Trash")));
        work(&["x.jpg"]);
        for d in ["files", "info"] {
            std::fs::create_dir_all(run.join("data/Trash").join(d)).unwrap();
        }
        steps::taken(&run);
        steps::fail(&run, n, on);
        let r = rt.block_on(op.delete("x.jpg", Deletion::SystemTrash));
        let (what, held) = (format!("step {n} {on}: {:?}", steps::taken(&run)), held(&run));
        assert_eq!(r.is_ok(), n == 4 && !on, "{what}: {r:?}");
        let whole = |p: &Path| std::fs::read(p).is_ok_and(|b| b == b"made up");
        assert!(whole(&item) || whole(&there) && held[1].len() == 1, "{what}: lost");
        assert_eq!(whole(&item), n < 8 && (n != 4 || on), "{what}: {held:?}");
        if whole(&item) && !on {
            assert_eq!(held, <[Vec<String>; 2]>::default(), "{what}");
        }
        noted(&run, &what);
        assert!(!(5..8).contains(&n) || !on || whole(&there), "{what}: the copy that could not go is not there");
    }
    // No step after those: the last one is the ninth.
    let _ = (std::fs::remove_dir_all(run.join("work")), std::fs::remove_dir_all(run.join("data/Trash/files")), std::fs::remove_dir_all(run.join("data/Trash/info")));
    work(&["x.jpg"]);
    for d in ["files", "info"] {
        std::fs::create_dir_all(run.join("data/Trash").join(d)).unwrap();
    }
    steps::fail(&run, 9, false);
    rt.block_on(op.delete("x.jpg", Deletion::SystemTrash)).unwrap();
}

/// What has something in it in the trash has a note: without one nothing shows it, nor empties it.
fn noted(run: &Path, what: &str) {
    for file in std::fs::read_dir(run.join("data/Trash/files")).unwrap().map(|f| f.unwrap()) {
        let mut note = file.file_name();
        note.push(".trashinfo");
        assert!(file.metadata().unwrap().len() == 0 || run.join("data/Trash/info").join(&note).exists(), "{what}: {note:?} not there");
    }
}

/// The rename after a copy refused half way (a limit of the process), an error at each of its steps: the
/// half that does not go (5) keeps its name and its note, and the item goes under the next one; the name
/// not made free (6, or 5 with all after it), the item is in its place; once renamed (7 on), it is in the
/// trash whatever fails.
#[test]
fn an_error_at_each_step_after_a_copy_refused_loses_nothing() {
    if own_folder("trash::system::tests::an_error_at_each_step_after_a_copy_refused_loses_nothing") {
        return;
    }
    let (run, op) = work(&[]);
    crate::crypt::pretend::mount(&run, "exfat");
    steps::no_swap(&run);
    steps::watch(&run);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let photo: Vec<u8> = (0..300_000).map(|i| (i % 251) as u8).collect();
    let (item, trash) = (run.join("work/x.jpg"), run.join("data/Trash"));
    for (n, on) in (5..14).flat_map(|n| [(n, false), (n, true)]) {
        let _ = (std::fs::remove_dir_all(run.join("work")), std::fs::remove_dir_all(&trash));
        for d in ["work", "data/Trash/files", "data/Trash/info"] {
            std::fs::create_dir_all(run.join(d)).unwrap();
        }
        std::fs::write(&item, &photo).unwrap();
        steps::taken(&run);
        steps::fail(&run, n, on);
        crate::test_skip::limit(100_000);
        let r = rt.block_on(op.delete("x.jpg", Deletion::SystemTrash));
        crate::test_skip::limit(u64::MAX);
        let (what, held) = (format!("step {n} {on}: {:?}", steps::taken(&run)), held(&run));
        assert_eq!(r.is_ok(), n == 13 || !on && (n == 5 || n == 7), "{what}: {r:?}");
        let stays = n == 6 || n == 5 && on;
        let there = trash.join("files").join(if n == 5 { "x.jpg.2" } else { "x.jpg" });
        let whole = |p: &Path| std::fs::read(p).is_ok_and(|b| b == photo);
        assert_eq!((whole(&item), whole(&there)), (stays, !stays), "{what}: {held:?}");
        noted(&run, &what);
        if !on && n != 5 {
            let one = |own: &str| if n == 6 { Vec::new() } else { vec![own.to_string()] };
            assert_eq!(held, [one("x.jpg"), one("x.jpg.trashinfo")], "{what}");
        }
    }
}

/// A copy the disk has no room for, written by half (a limit of the process): gone, and the item is in the
/// trash whole by a rename. Up to 256 MB a file is copied, a larger one and a folder never.
#[test]
fn a_copy_without_room_is_a_rename() {
    if own_folder("trash::system::tests::a_copy_without_room_is_a_rename") {
        return;
    }
    let (run, op) = work(&["large.jpg"]);
    crate::crypt::pretend::mount(&run, "exfat");
    steps::no_swap(&run);
    let size = |len| {
        let file = std::fs::File::create(run.join("work/size")).unwrap();
        file.set_len(len).unwrap();
        super::fat::copies(&file.metadata().unwrap())
    };
    assert_eq!([size(0), size(256 << 20), size((256 << 20) + 1)], [true, true, false]);
    assert!(!super::fat::copies(&run.join("work").metadata().unwrap()));
    let photo: Vec<u8> = (0..300_000).map(|i| (i % 251) as u8).collect();
    std::fs::write(run.join("work/large.jpg"), &photo).unwrap();
    crate::test_skip::limit(100_000);
    steps::watch(&run);
    tokio::runtime::Runtime::new().unwrap().block_on(op.delete("large.jpg", Deletion::SystemTrash)).unwrap();
    let steps = steps::taken(&run);
    assert!(steps.contains(&"copied data/Trash/files/large.jpg".into()) && steps.contains(&"trashed work/large.jpg".into()), "{steps:?}");
    assert_eq!((std::fs::read(run.join("data/Trash/files/large.jpg")).unwrap(), held(&run)), (photo, [vec!["large.jpg".to_string()], vec!["large.jpg.trashinfo".into()]]));
    assert!(!run.join("work/large.jpg").exists());
}

/// What the `trash` crate makes and what we make, by an exchange and by a copy, of the same items one after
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
    assert_eq!((theirs.0.len(), theirs.1.len()), (2 + 2 * 3 * names.len(), 3 * names.len()));
    assert_eq!(ours, theirs, "exchanged");
    steps::no_swap(&run);
    let ours = made(&|item| super::delete(item).unwrap());
    assert_eq!(ours, theirs, "copied");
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
    crate::replaced::back_now(&away).unwrap();
    assert_eq!((std::fs::read(&item).unwrap(), held(&run)), (b"made up".to_vec(), Default::default()));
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
    assert!(top.join(".Trash-7").is_dir());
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
