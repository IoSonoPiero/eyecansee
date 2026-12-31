//! The originals destroyed: only in folders of the tests, made here.

use super::*;
use crate::crypt::originals::{self, Left, Promise, Why, destroy, destroy_with, promise, way};
use crate::crypt::verify::Checked;

const OVER: (bool, Promise) = (true, Promise::Gone);

/// `items` encrypted and checked.
fn checked(items: &[PathBuf], wanted: &Path) -> Checked {
    lock(items, wanted).unwrap().checked.unwrap()
}

/// What an open file holds now, its name gone or not.
pub(super) fn held(file: &mut std::fs::File) -> Vec<u8> {
    let mut data = Vec::new();
    file.rewind().unwrap();
    file.read_to_end(&mut data).unwrap();
    data
}

/// Everything goes, folders too, and the encrypted file still opens with all of it.
#[test]
fn a_folder_goes_once_checked() {
    let d = Dir::new("destroy");
    let src = folder(&d);
    let before = tree(&d.at("in"));
    let said = promise(&src);
    let p = Progress::default();
    let done = destroy(checked(std::slice::from_ref(&src), &d.at("Trip.zip.age")), &p);
    assert!(done.left.is_empty(), "{:?}", done.left);
    assert_eq!(done.gone.len(), 4);
    assert!(done.gone.iter().all(|(_, now)| *now == said), "as said beforehand");
    assert_eq!(p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
    assert!(tree(&d.at("in")).is_empty(), "no name of any kind left");
    unlock(&d.at("Trip.zip.age"), &d.at("in")).unwrap();
    assert_eq!(tree(&d.at("in")), before);
}

/// Written over where it is, all of it, before it goes; or only deleted.
#[test]
fn written_over_in_place() {
    let d = Dir::new("over");
    let data = bytes((2 << 20) + 5);
    for over in [true, false] {
        let src = d.put("a.bin", &data);
        let mut open = std::fs::File::open(&src).unwrap();
        let done = destroy_with(checked(std::slice::from_ref(&src), &d.at("a.bin.age")), &Progress::default(), |_| (over, Promise::Gone));
        assert_eq!(done.gone, [(src.clone(), Promise::Gone)]);
        assert!(!src.exists());
        let now = held(&mut open);
        assert_eq!(now.len(), data.len());
        assert_eq!(now == data, !over);
        assert!(!over || !now.windows(64).step_by(4096).zip(data.windows(64).step_by(4096)).any(|(a, b)| a == b), "a part not written over");
    }
}

/// A file changed since the check stays as it is, and so does the folder that holds it.
#[test]
fn what_changed_since_stays() {
    let d = Dir::new("since");
    let src = folder(&d);
    let ok = checked(std::slice::from_ref(&src), &d.at("Trip.zip.age"));
    std::fs::write(src.join("one.jpg"), b"written after").unwrap();
    d.put("in/Trip/nothing here/new", b"new");
    let done = destroy_with(ok, &Progress::default(), |_| OVER);
    assert_eq!(done.gone.len(), 3);
    let mut left = done.left;
    left.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(left, [(src.clone(), Left::NotEmpty), (src.join("nothing here"), Left::NotEmpty), (src.join("one.jpg"), Left::Changed)]);
    assert_eq!(std::fs::read(src.join("one.jpg")).unwrap(), b"written after");
    assert_eq!(std::fs::read(src.join("nothing here/new")).unwrap(), b"new");
}

/// Without the encrypted file, or with another one in its place, nothing goes.
#[test]
fn nothing_goes_without_the_encrypted_file() {
    let d = Dir::new("no-copy");
    for replaced in ["", "by another", "by a copy of itself"] {
        let src = d.put("a", b"the only copy");
        let ok = checked(std::slice::from_ref(&src), &d.at("a.age"));
        let (sealed, copy) = (d.at("a.age"), d.at("copy"));
        std::fs::copy(&sealed, &copy).unwrap();
        std::fs::File::options().write(true).open(&copy).unwrap().set_modified(sealed.metadata().unwrap().modified().unwrap()).unwrap();
        std::fs::remove_file(&sealed).unwrap();
        match replaced {
            "by another" => std::fs::write(&sealed, b"another file").unwrap(),
            // As long, with the same date: not the file that was read again.
            "by a copy of itself" => std::fs::rename(&copy, &sealed).unwrap(),
            _ => {}
        }
        let done = destroy_with(ok, &Progress::default(), |_| OVER);
        assert_eq!((done.gone.len(), done.left), (0, vec![(src.clone(), Left::NoCopy)]), "replaced {replaced}");
        assert_eq!(std::fs::read(&src).unwrap(), b"the only copy");
        let _ = std::fs::remove_file(&sealed);
    }
}

/// Reading again after the audit 0.80.0, R15.1: a program that keeps the folder in step marks the
/// encrypted file, not a byte of it changed: read again whole, it is the same, and the originals go.
/// With another byte, and its size and date as before, nothing goes. Not on FAT, which has no such mark.
#[test]
fn an_encrypted_file_only_marked_is_read_again() {
    for other in [false, true] {
        let d = Dir::new(&format!("marked-{other}"));
        let src = folder(&d);
        let sealed = d.at("Trip.zip.age");
        let ok = checked(std::slice::from_ref(&src), &sealed);
        let (_, before) = list::open(&sealed).unwrap();
        if other {
            let mut data = std::fs::read(&sealed).unwrap();
            *data.last_mut().unwrap() ^= 1;
            std::fs::write(&sealed, data).unwrap();
            std::fs::File::options().write(true).open(&sealed).unwrap().set_modified(before.modified.unwrap()).unwrap();
        }
        // The clock of the disk goes on by steps: until the mark is seen.
        crate::test_wait::Wait::new().until("another mark on the encrypted file", || {
            let may = sealed.metadata().unwrap().permissions();
            let mut only = may.clone();
            only.set_readonly(true);
            std::fs::set_permissions(&sealed, only).unwrap();
            std::fs::set_permissions(&sealed, may).unwrap();
            list::open(&sealed).unwrap().1 != before
        });
        let done = destroy_with(ok, &Progress::default(), |_| OVER);
        if other {
            assert!(done.gone.is_empty() && done.left.iter().filter(|(_, why)| *why == Left::NoCopy).count() == 4, "{done:?}");
        } else {
            assert_eq!((done.gone.len(), done.left), (4, Vec::new()));
        }
    }
}

#[test]
fn cancel_before_a_file_keeps_it() {
    let d = Dir::new("stop");
    let src = folder(&d);
    let before = tree(&d.at("in"));
    let ok = checked(std::slice::from_ref(&src), &d.at("Trip.zip.age"));
    let p = Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    let done = destroy_with(ok, &p, |_| OVER);
    assert!(done.gone.is_empty() && done.left.iter().all(|(_, why)| *why == Left::Stopped));
    assert_eq!(done.left.len(), 9);
    assert_eq!(tree(&d.at("in")), before);
}

/// Links: those of the folder stay, with what they lead to; a file or a folder swapped for a link
/// after the check is not followed either.
#[cfg(unix)]
#[test]
fn a_link_never_costs_what_it_leads_to() {
    use std::os::unix::fs::symlink;
    let d = Dir::new("destroy-links");
    let src = folder(&d);
    let outside = d.put("outside/secret.txt", b"outside");
    d.put("outside/x", b"x");
    symlink(&outside, src.join("link")).unwrap();
    symlink(d.at("outside"), src.join("folder link")).unwrap();
    let ok = checked(std::slice::from_ref(&src), &d.at("Trip.zip.age"));
    // After the check: a file and a folder each become a link.
    std::fs::remove_file(src.join("one.jpg")).unwrap();
    symlink(&outside, src.join("one.jpg")).unwrap();
    std::fs::remove_dir_all(src.join("Città 😀/deep/down")).unwrap();
    symlink(d.at("outside"), src.join("Città 😀/deep/down")).unwrap();
    let done = destroy_with(ok, &Progress::default(), |_| OVER);
    assert_eq!(done.gone.len(), 2);
    let outside = tree(&d.at("outside"));
    assert_eq!(outside.len(), 2);
    assert_eq!((outside["secret.txt"].as_deref(), outside["x"].as_deref()), (Some(&b"outside"[..]), Some(&b"x"[..])));
    for link in ["link", "folder link", "one.jpg", "Città 😀/deep/down"] {
        assert!(src.join(link).symlink_metadata().unwrap().is_symlink(), "{link}");
    }
}

/// A file with another name outside keeps its content there. With both names chosen, both go, and
/// the last one is written over.
#[cfg(unix)]
#[test]
fn a_file_with_two_names() {
    let d = Dir::new("names-two");
    let data = bytes(100_000);
    let (a, away) = (d.put("in/a", &data), d.at("away"));
    std::fs::hard_link(&a, &away).unwrap();
    let done = destroy_with(checked(std::slice::from_ref(&a), &d.at("a.age")), &Progress::default(), |_| OVER);
    assert_eq!(done.gone, [(a.clone(), Promise::Unsure(Why::OtherName))]);
    assert!(!a.exists());
    assert_eq!(std::fs::read(&away).unwrap(), data);

    let b = d.at("in/b");
    std::fs::hard_link(&away, &b).unwrap();
    let mut open = std::fs::File::open(&b).unwrap();
    let done = destroy_with(checked(&[away.clone(), b.clone()], &d.at("two.zip.age")), &Progress::default(), |_| OVER);
    // Written over with the last of its names: nobody can read it under the first either (audit 30/12 X30.5).
    assert_eq!(done.gone, [(away, Promise::Gone), (b.clone(), Promise::Gone)]);
    assert!(done.left.is_empty());
    assert_ne!(held(&mut open), data);

    // Of three names two: the third keeps it.
    let (one, two, third) = (d.put("in/c", &data), d.at("in/d"), d.at("third"));
    std::fs::hard_link(&one, &two).unwrap();
    std::fs::hard_link(&one, &third).unwrap();
    let done = destroy_with(checked(&[one.clone(), two.clone()], &d.at("three.zip.age")), &Progress::default(), |_| OVER);
    assert_eq!(done.gone, [(one, Promise::Unsure(Why::OtherName)), (two, Promise::Unsure(Why::OtherName))]);
    assert_eq!(std::fs::read(&third).unwrap(), data);
}

/// Audit 30/12 X30.3: the encrypted file is there, and the system does not let it be read: said with its
/// words, not as gone or changed; the original stays.
#[cfg(unix)]
#[test]
fn an_encrypted_file_that_cannot_be_opened_is_not_said_gone() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let d = Dir::new("sealed-shut");
    let (src, sealed) = (d.put("in/a", b"made up"), d.at("a.age"));
    let ok = checked(std::slice::from_ref(&src), &sealed);
    std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let done = destroy_with(ok, &Progress::default(), |_| OVER);
    let why = std::io::Error::from_raw_os_error(13);
    assert_eq!((done.gone.len(), done.left), (0, vec![(src.clone(), Left::hidden(&sealed, &why.to_string()))]));
    assert_eq!(std::fs::read(&src).unwrap(), b"made up");
}

/// Written again with the same bytes, and its date put back by hand: another file all the same. On Windows
/// on NTFS (audit 30/12 X30b.d7).
#[cfg(any(target_os = "linux", windows))]
#[test]
fn the_same_bytes_and_date_written_again_stay() {
    let d = Dir::new("same");
    let src = d.put("a", b"the same");
    let date = src.metadata().unwrap().modified().unwrap();
    let ok = checked(std::slice::from_ref(&src), &d.at("a.age"));
    // The clock of the disk goes on by steps: past the one the file was made at.
    crate::test_wait::Wait::new().until("a later date on the disk", || d.put("clock", b"made up").metadata().unwrap().modified().unwrap() > date);
    std::fs::write(&src, b"the same").unwrap();
    std::fs::File::options().write(true).open(&src).unwrap().set_modified(date).unwrap();
    let done = destroy_with(ok, &Progress::default(), |_| OVER);
    assert_eq!((done.gone.len(), done.left), (0, vec![(src.clone(), Left::Changed)]));
    assert_eq!(std::fs::read(&src).unwrap(), b"the same");
}

/// The system gives a name by name: a file that took the original's just before stays, with its name,
/// and is not in the encrypted file.
#[test]
fn another_file_under_the_name_is_not_deleted() {
    let d = Dir::new("swapped");
    let src = d.put("in/a", b"the original");
    // As `file` opens it; on Windows that is what deletes it.
    let open = list::open_as(&src, &mut originals::to_destroy(true)).unwrap().0;
    if std::fs::rename(&src, d.at("away")).is_err() {
        return; // Windows does not let a file open so be moved
    }
    std::fs::write(&src, b"never encrypted").unwrap();
    let r = originals::hide(&src, &d.at("in/.0123456789abcdef"), &open);
    assert!(cfg!(windows) || r == Err(Left::Changed), "{r:?}");
    assert_eq!(std::fs::read(&src).unwrap(), b"never encrypted");
    assert_eq!(tree_names(&d.at("in")), ["a"]);
}

/// A file the system does not let write, or delete, stays whole, with its name, and is told.
#[cfg(unix)]
#[test]
fn a_refused_file_stays() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let d = Dir::new("refused");
    let src = d.put("in/a", b"read only");
    let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(&src, 0o400);
    let refused = |name: &str, over| {
        let done = destroy_with(checked(std::slice::from_ref(&src), &d.at(name)), &Progress::default(), |_| (over, Promise::Gone));
        assert!(matches!(&done.left[..], [(path, Left::Refused(_))] if *path == src), "{name}: {done:?}");
        assert_eq!(std::fs::read(&src).unwrap(), b"read only", "{name}");
        assert_eq!(tree_names(&d.at("in")), ["a"]);
    };
    refused("file.age", true);
    // The folder keeps it: asked before it is written over.
    mode(&src, 0o600);
    mode(&d.at("in"), 0o500);
    refused("only deleted.age", false);
    refused("written over.age", true);
    mode(&d.at("in"), 0o700);
}

/// Written over, and then not deleted nor given its own name back: what is there is ruined, not told
/// as left as it was, and where it is now is said.
#[cfg(unix)]
#[test]
fn a_ruined_file_is_told() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let d = Dir::new("ruined");
    // Two pieces of `write_over`: held between them.
    let data = bytes(2 << 20);
    let src = d.put("in/a", &data);
    let ok = checked(std::slice::from_ref(&src), &d.at("a.age"));
    let (p, dir) = (Progress::default(), d.at("in"));
    let mode = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    let (reached, go) = p.part_way(Phase::Destroying);
    let mode = &mode;
    let done = std::thread::scope(|s| {
        s.spawn(move || {
            reached.recv_timeout(crate::test_wait::limit(60)).expect("a part written over");
            mode(0o500);
            drop(go);
        });
        destroy_with(ok, &p, |_| OVER)
    });
    mode(0o700);
    let there = tree_names(&dir);
    assert!(matches!(&there[..], [name] if originals::is_hidden(name)), "{there:?}, {done:?}");
    let hidden = dir.join(&there[0]);
    assert!(matches!(&done.left[..], [(path, Left::Ruined(why))] if *path == src && why.starts_with(hidden.to_str().unwrap())), "{done:?}");
    assert!(std::fs::read(&hidden).unwrap() != data);
}

/// A file with holes is written elsewhere, and writing it over would fill them: only deleted.
#[cfg(unix)]
#[test]
fn holes_are_not_filled() {
    let d = Dir::new("holes");
    let src = d.put("a", b"");
    std::fs::File::options().write(true).open(&src).unwrap().set_len(1 << 20).unwrap();
    let mut open = std::fs::File::open(&src).unwrap();
    let done = destroy_with(checked(std::slice::from_ref(&src), &d.at("a.age")), &Progress::default(), |_| OVER);
    assert_eq!(done.gone, [(src.clone(), Promise::Unsure(Why::Elsewhere))]);
    assert!(!src.exists() && held(&mut open).iter().all(|b| *b == 0));
}

/// What helps on each disk, as decided for #19 (S4 and S13).
#[test]
fn written_over_only_where_it_helps() {
    for kind in ["ntfs", "ntfs3", "ext4", "vfat", "fat32", "exfat"] {
        assert_eq!((way(Some(kind), true), way(Some(kind), false)), ((true, Promise::Gone), (true, Promise::Flash)), "{kind}");
    }
    for kind in ["btrfs", "zfs"] {
        assert_eq!(way(Some(kind), true), (false, Promise::Unsure(Why::Snapshots)), "{kind}");
    }
    for kind in [Some("xfs"), Some("fuseblk"), Some("tmpfs"), None] {
        assert_eq!(way(kind, true), (true, Promise::Unsure(Why::UnknownDisk)), "{kind:?}");
    }
}

/// S5: said of all the items, the least that can be said of one, not of the first alone; of a folder
/// by the disk it is on. /proc is of no disk known.
#[cfg(target_os = "linux")]
#[test]
fn promised_for_all_the_items() {
    use crate::crypt::originals::{least, promise_of};
    let d = Dir::new("promises");
    assert_eq!(promise_of(&[d.put("a", b"a")]), promise(&d.0));
    let unknown = Promise::Unsure(Why::UnknownDisk);
    assert_eq!((promise_of(&["/proc".into()]), promise_of(&["/proc/version".into()])), (unknown, unknown));
    for all in [[Promise::Gone, Promise::Flash, unknown], [unknown, Promise::Flash, Promise::Gone]] {
        assert_eq!(least(all.into_iter()), unknown);
    }
    assert_eq!(least([Promise::Flash, Promise::Gone].into_iter()), Promise::Flash);
}

/// What was done on this thread to the originals in `dir`, in order, since the last time (`part::step`).
pub(super) fn steps(dir: &Path) -> Vec<&'static str> {
    let all = part::STEPS.take();
    all.into_iter().filter(|(what, path)| *what != "folder on the disk" || path == dir).map(|(what, _)| what).collect()
}

/// The hidden name is on the disk before a byte is written over, in the job and at the next start: a
/// power cut then never gives a ruined file its own name back. Where nothing is written over, nobody
/// waits for that.
#[test]
fn the_name_is_on_the_disk_before_it_is_written_over() {
    const EACH: [&str; 3] = ["named", "folder on the disk", "written over"];
    let d = Dir::new("order");
    disk::pretend::mount(&d.0, "ext4");
    let dir = d.at("in");
    let two = |name: &str| checked(&[d.put("in/a", b"made up a"), d.put("in/b", b"made up b")], &d.at(name));
    let ok = two("over.zip.age");
    steps(&dir);
    assert!(destroy_with(ok, &Progress::default(), |_| OVER).left.is_empty());
    // The last one: those deleted, before the note goes.
    assert_eq!(steps(&dir), [&EACH[..], &EACH, &EACH[1..2]].concat());
    let ok = two("only deleted.zip.age");
    steps(&dir);
    assert!(destroy_with(ok, &Progress::default(), |_| (false, Promise::Gone)).left.is_empty());
    assert_eq!(steps(&dir), ["named", "named", "folder on the disk"]);
    // Cut short as it had its name: whether that is on the disk is not known at the next start.
    let (hidden, note) = super::unfinished::cut(&d, &[d.put("in/a", b"made up a")], "cut.age", true);
    steps(&dir);
    crate::crypt::unfinished::finish(&note, &mut Vec::new());
    assert!(!hidden.exists() && !note.exists());
    assert_eq!(steps(&dir)[..2], EACH[1..]);
}

/// A folder that fails as its names are written: the original stays whole, with its own name, and is
/// told. One that cannot be asked, as those of some disks: written over all the same.
#[test]
fn a_folder_that_fails_costs_the_original_nothing() {
    let d = Dir::new("order-fails");
    let src = d.put("in/a", b"made up");
    let ok = checked(std::slice::from_ref(&src), &d.at("fails.age"));
    part::FAILS.set(Some(d.at("in")));
    let done = destroy_with(ok, &Progress::default(), |_| OVER);
    part::FAILS.set(None);
    assert!(done.gone.is_empty() && matches!(&done.left[..], [(path, Left::Refused(_))] if *path == src), "{done:?}");
    assert!(std::fs::read(&src).unwrap() == b"made up" && tree_names(&d.at("in")) == ["a"]);
    let ok = checked(std::slice::from_ref(&src), &d.at("cannot.age"));
    steps(&d.at("in"));
    part::NOT_SURE.set(true);
    let done = destroy_with(ok, &Progress::default(), |_| OVER);
    part::NOT_SURE.set(false);
    assert!(done.left.is_empty() && !src.exists() && steps(&d.at("in")).contains(&"written over"), "{done:?}");
}

/// Audit 30/12 X30.1 (D500): the note with the hidden name is on the disk, its folder too, before a file has
/// that name, and only then it is written over. A note that cannot be written (a full disk): no original
/// is touched, each has its own name, and is told.
#[test]
fn nothing_is_touched_that_is_not_written_down() {
    let d = Dir::new("written-down");
    let notes = crate::crypt::unfinished::folder().unwrap();
    for (over, fails) in [(true, false), (true, true), (false, true)] {
        let src = d.put("in/a", b"made up");
        let ok = checked(std::slice::from_ref(&src), &d.at(&format!("{over} {fails}.age")));
        part::STEPS.take();
        part::FAILS.set(fails.then(|| notes.clone()));
        let done = destroy_with(ok, &Progress::default(), |_| (over, Promise::Gone));
        part::FAILS.set(None);
        let all = part::STEPS.take();
        let at = |what: &str, path: Option<&Path>| all.iter().position(|(w, p)| *w == what && path.is_none_or(|path| p == path));
        let (noted, named, ruined) = (at("folder on the disk", Some(&notes)), at("named", None), at("written over", None));
        if fails {
            assert!(done.gone.is_empty() && matches!(&done.left[..], [(path, Left::Refused(why))] if *path == src && !why.is_empty()), "over {over}: {done:?}");
            assert_eq!((named, ruined), (None, None), "over {over}: {all:?}");
            assert!(std::fs::read(&src).unwrap() == b"made up" && tree_names(&d.at("in")) == ["a"], "over {over}");
        } else {
            assert!(done.left.is_empty() && !src.exists(), "{done:?}");
            assert!(noted.is_some() && noted < named && named < ruined, "{all:?}");
        }
    }
}

/// An original whose path is not text has no place in the note: it stays, and is told, the others go.
/// The encrypted file in such a folder: all of them stay.
#[cfg(target_os = "linux")]
#[test]
fn a_path_that_cannot_be_written_down_keeps_its_original() {
    use std::os::unix::ffi::OsStrExt;
    let d = Dir::new("not-text");
    let odd = d.at("in").join(std::ffi::OsStr::from_bytes(b"made up \xff"));
    std::fs::create_dir_all(&odd).unwrap();
    let stays = odd.join("a");
    std::fs::write(&stays, b"made up a").unwrap();
    let goes = d.put("in/b", b"made up b");
    let done = destroy_with(checked(&[stays.clone(), goes.clone()], &d.at("two.zip.age")), &Progress::default(), |_| OVER);
    assert_eq!(done.gone, [(goes, Promise::Gone)]);
    assert!(matches!(&done.left[..], [(path, Left::Refused(why))] if *path == stays && !why.is_empty()), "{done:?}");
    assert!(std::fs::read(&stays).unwrap() == b"made up a" && tree_names(&odd) == ["a"]);
    let src = d.put("in/c", b"made up c");
    let done = destroy_with(checked(std::slice::from_ref(&src), &odd.join("c.age")), &Progress::default(), |_| OVER);
    assert!(done.gone.is_empty() && matches!(&done.left[..], [(path, Left::Refused(_))] if *path == src), "{done:?}");
    assert_eq!(std::fs::read(&src).unwrap(), b"made up c");
}

/// A disk, or a folder, that refuses the hidden name (Windows: `crypt_name_refused_live`): the original
/// is not touched, and is told.
#[test]
fn without_a_hidden_name_the_original_stays() {
    let d = Dir::new("no-name");
    let src = d.put("in/a", b"made up");
    for over in [true, false] {
        let ok = checked(std::slice::from_ref(&src), &d.at(&format!("{over}.age")));
        steps(&d.at("in"));
        originals::NO_NAME.set(true);
        let done = destroy_with(ok, &Progress::default(), |_| (over, Promise::Gone));
        originals::NO_NAME.set(false);
        assert!(done.gone.is_empty() && matches!(&done.left[..], [(path, Left::Refused(_))] if *path == src), "over {over}: {done:?}");
        assert!(!steps(&d.at("in")).contains(&"written over") && tree_names(&d.at("in")) == ["a"]);
        assert_eq!(std::fs::read(&src).unwrap(), b"made up");
    }
}
