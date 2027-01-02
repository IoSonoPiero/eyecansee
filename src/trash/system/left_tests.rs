//! The empty file of a deletion cut short, as the folder is opened (`left`). In a trash of their own, on a
//! folder said to be a FAT disk. Made-up names and contents.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::audit_family_1::{guard, own_folder};
use crate::source::{Deletion, Store, fat_names::steps};

/// "work/" on a disk of `kind`, the trash with it, and its store.
fn disk(kind: &'static str) -> (PathBuf, Store, tokio::runtime::Runtime) {
    let run = guard();
    for d in ["work", "data/Trash/files", "data/Trash/info"] {
        std::fs::create_dir_all(run.join(d)).unwrap();
    }
    crate::crypt::pretend::mount(&run, kind);
    let op = opendal::Operator::new(opendal::services::Fs::default().root(run.join("work").to_str().unwrap())).unwrap();
    (run, Store::Dal(op), tokio::runtime::Runtime::new().unwrap())
}

fn dated(file: &Path, text: &str, date: SystemTime) {
    std::fs::write(file, text).unwrap();
    std::fs::File::options().write(true).open(file).unwrap().set_modified(date).unwrap();
}

/// The date of the photo, on an even second as FAT keeps it.
fn date() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// The names the folder shows, once opened.
fn opened(rt: &tokio::runtime::Runtime, op: &Store) -> Vec<String> {
    rt.block_on(op.list("")).unwrap().files.into_iter().map(|f| f.path).collect()
}

/// A deletion cut short with the empty file still there: it has the date of the photo, and goes as the
/// folder is opened, once the photo is written to the disk; the listing does not show it. One made on
/// purpose under that name stays.
#[test]
fn it_goes_when_the_folder_is_opened() {
    if own_folder("trash::system::left_tests::it_goes_when_the_folder_is_opened") {
        return;
    }
    let (run, op, rt) = disk("vfat");
    let (item, held) = (run.join("work/a photo é.jpg"), run.join("data/Trash/files/a photo é.jpg"));
    steps::watch(&run);
    // A file is exchanged when it cannot be copied.
    steps::never(&run, "copied", libc::ENOSPC);
    dated(&run.join("work/first.jpg"), "made up", date());
    rt.block_on(op.delete("first.jpg", Deletion::SystemTrash)).unwrap();
    let removed = steps::taken(&run).iter().position(|s| s == "removed work/first.jpg").unwrap();
    dated(&item, "made up", date());
    // From the removal of the empty one on, nothing is done any more.
    steps::fail(&run, removed, true);
    rt.block_on(op.delete("a photo é.jpg", Deletion::SystemTrash)).unwrap_err();
    steps::fail(&run, usize::MAX, false);
    let meta = item.metadata().unwrap();
    assert_eq!((meta.len(), meta.modified().unwrap(), std::fs::read(&held).unwrap()), (0, date(), b"made up".to_vec()));
    steps::taken(&run);
    assert_eq!(opened(&rt, &op), Vec::<String>::new());
    let own = "a photo é.jpg";
    assert_eq!(steps::taken(&run), [format!("item data/Trash/files/{own}"), "folder data/Trash/files".into(), format!("removed work/{own}"), "folder work".into()]);
    assert!(item.symlink_metadata().is_err() && std::fs::read(&held).unwrap() == b"made up");
    assert!(run.join("data/Trash/info/a photo é.jpg.trashinfo").exists());
    std::fs::write(&item, "").unwrap();
    assert_eq!(opened(&rt, &op), [own]);
}

/// It goes only when all is so: the date to 2 seconds, a file with something in it in the trash, of that
/// date, with the note of that very place. A photo with two names, or an empty one in the trash (what a
/// check of the disk makes of the second name), is not touched. Nor is anything on another disk.
#[test]
fn in_any_doubt_it_stays() {
    if own_folder("trash::system::left_tests::in_any_doubt_it_stays") {
        return;
    }
    let (run, op, rt) = disk("vfat");
    let (item, files, info) = (run.join("work/x.jpg"), run.join("data/Trash/files"), run.join("data/Trash/info"));
    let note = |place: &Path| format!("[Trash Info]\nPath={}\nDeletionDate=2023-11-15T00:00:00\n", place.display());
    let secs = Duration::from_secs;
    // What; the file in the folder and its date; the name in the trash, what is in it, its date and place.
    let cases = [
        ("ours", "", date(), "x.jpg", "made up", date(), "work/x.jpg", true),
        ("the second of that name", "", date(), "x.jpg.2", "made up", date(), "work/x.jpg", true),
        ("a date kept to 2 seconds", "", date(), "x.jpg", "made up", date() + Duration::from_millis(1990), "work/x.jpg", true),
        ("made later", "", date() + secs(2), "x.jpg", "made up", date(), "work/x.jpg", false),
        ("made now", "", SystemTime::now(), "x.jpg", "made up", date(), "work/x.jpg", false),
        ("another photo in the trash", "", date(), "x.jpg", "made up", date() - secs(2), "work/x.jpg", false),
        ("of another folder", "", date(), "x.jpg", "made up", date(), "other/x.jpg", false),
        ("another name", "", date(), "xx.jpg", "made up", date(), "work/x.jpg", false),
        ("both empty", "", date(), "x.jpg", "", date(), "work/x.jpg", false),
        ("two names", "made up", date(), "x.jpg", "made up", date(), "work/x.jpg", false),
        ("no note", "", date(), "x.jpg", "made up", date(), "", false),
    ];
    // Its note is dated too, `after` the dates of both: a computer that stops for a while changes nothing.
    let put = |(_, here, when, own, there, then, place, _): (&str, &str, SystemTime, &str, &str, SystemTime, &str, bool), after: Duration| {
        for f in [&files, &info].into_iter().flat_map(|d| std::fs::read_dir(d).unwrap()) {
            std::fs::remove_file(f.unwrap().path()).unwrap();
        }
        dated(&item, here, when);
        dated(&files.join(own), there, then);
        if !place.is_empty() {
            dated(&info.join(format!("{own}.trashinfo")), &note(&run.join(place)), when.max(then) + after);
        }
    };
    for case in cases {
        put(case, secs(2));
        let shown = opened(&rt, &op);
        assert_eq!((shown.is_empty(), item.exists()), (case.7, !case.7), "{}", case.0);
        assert_eq!(std::fs::read_to_string(files.join(case.3)).unwrap(), case.4, "{}", case.0);
    }
    // Sent to the trash as soon as it was made: an empty one made then has the same date.
    let now = SystemTime::now();
    put(("made and gone at once", "", now, "x.jpg", "made up", now, "work/x.jpg", false), Duration::ZERO);
    assert_eq!(opened(&rt, &op), ["x.jpg"]);
    // S30b.3: a note longer than any that a deletion writes is not read, nor one that is a link, or a pipe, waited on.
    let (paper, place) = (info.join("x.jpg.trashinfo"), run.join("work/x.jpg"));
    put(cases[0], secs(2));
    dated(&paper, &format!("{}{}", note(&place), "made up\n".repeat(9000)), date() + secs(2));
    assert_eq!(opened(&rt, &op), ["x.jpg"], "a long note");
    put(cases[0], secs(2));
    std::fs::rename(&paper, run.join("note")).unwrap();
    std::os::unix::fs::symlink(run.join("note"), &paper).unwrap();
    assert_eq!(opened(&rt, &op), ["x.jpg"], "a note that is a link");
    // A folder in the trash, and a link in the folder.
    put(cases[0], secs(2));
    std::fs::remove_file(files.join("x.jpg")).unwrap();
    std::fs::create_dir(files.join("x.jpg")).unwrap();
    assert_eq!(opened(&rt, &op), ["x.jpg"]);
    std::fs::remove_dir(files.join("x.jpg")).unwrap();
    put(cases[0], secs(2));
    std::fs::rename(&item, run.join("work/empty")).unwrap();
    std::os::unix::fs::symlink("empty", &item).unwrap();
    opened(&rt, &op);
    assert!(item.symlink_metadata().is_ok() && run.join("work/empty").exists());
}

/// FATVUOTO: a save or a paste over `name` closed by force while the one there goes to the trash: the new file, whole,
/// waits next to the empty one, and takes the name. Also of a photo just made, and of a file the folder does not show (a
/// sidecar). Not a new file written after that deletion, which may be half of one; and an empty file that is
/// of the user, with nothing of that place in the trash, stays.
#[test]
fn the_whole_new_file_takes_the_name() {
    if own_folder("trash::system::left_tests::the_whole_new_file_takes_the_name") {
        return;
    }
    let (run, op, rt) = disk("vfat");
    let secs = Duration::from_secs;
    let ahead = SystemTime::now() + secs(24 * 3600);
    // What; the name; whether the trash has it; the dates of its note and of the new file; what has the name once opened.
    let cases = [
        ("taken long before", "a.jpg", true, date() + secs(60), date() + secs(50), "new"),
        ("just made", "b.jpg", true, date(), date(), "new"),
        ("a sidecar", "c.jpg.xmp", true, date() + secs(60), date() + secs(50), "new"),
        ("a sidecar just made", "d.jpg.xmp", true, date(), date(), "new"),
        ("a new file written later", "f.jpg", true, date() + secs(60), date() + secs(90), ""),
        ("written later, by a clock that was ahead", "e.jpg", true, date() + secs(60), ahead, ""),
        ("of the user", "g.jpg", false, date() + secs(60), date() + secs(50), ""),
    ];
    for (what, own, trashed, sent, written, then) in cases {
        let (item, held) = (run.join("work").join(own), run.join("data/Trash/files").join(own));
        dated(&item, "", date());
        if trashed {
            dated(&held, "made up", date());
            let note = format!("[Trash Info]\nPath={}\nDeletionDate=2023-11-15T00:00:00\n", item.display());
            dated(&run.join(format!("data/Trash/info/{own}.trashinfo")), &note, sent);
        }
        dated(&run.join(format!("work/.{own}.eyecansee-new")), "new", written);
        opened(&rt, &op);
        assert_eq!(std::fs::read_to_string(&item).unwrap(), then, "{what}");
        assert!(!trashed || std::fs::read(&held).unwrap() == b"made up", "{what}");
        assert!(!run.join(format!("work/.{own}.eyecansee-new")).exists(), "{what}: left hidden");
    }
}

/// GARAVUOTO: the empty file is taken away by another hand in the moment a save, a paste or a deletion removes it: gone
/// is gone, and each goes on.
#[test]
fn an_empty_file_gone_meanwhile_stops_nothing() {
    if own_folder("trash::system::left_tests::an_empty_file_gone_meanwhile_stops_nothing") {
        return;
    }
    let (run, op, rt) = disk("vfat");
    // A file is exchanged when it cannot be copied.
    steps::never(&run, "copied", libc::ENOSPC);
    let mut wrong = Vec::new();
    for (own, then) in [("save.jpg", Some("new")), ("paste.jpg", Some("new")), ("deletion.jpg", None)] {
        let item = run.join("work").join(own);
        dated(&item, "made up", date());
        let there = item.clone();
        steps::then(&item, "removed", move || std::fs::remove_file(&there).unwrap());
        let done = rt.block_on(async {
            match own {
                "save.jpg" => crate::replace::replace(&op, own, b"new".to_vec(), Deletion::SystemTrash).await.map(drop),
                "paste.jpg" => crate::replace::write_replacing(&op, own, 3, crate::replace::whole(b"new".to_vec()), Some(true), Some(Deletion::SystemTrash), None).await.map(drop),
                _ => op.delete(own, Deletion::SystemTrash).await,
            }
        });
        let now = std::fs::read_to_string(&item).ok();
        if done != Ok(()) || now.as_deref() != then {
            wrong.push(format!("{own}: {done:?}, there {now:?}"));
        }
        assert_eq!(std::fs::read(run.join("data/Trash/files").join(own)).unwrap(), b"made up", "{own}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// GARAVUOTO: another reading of the folder found the empty file, and takes it away only once the paste has given the
/// name to the new one: that one stays.
#[test]
fn a_reading_of_the_folder_never_takes_the_new_file() {
    if own_folder("trash::system::left_tests::a_reading_of_the_folder_never_takes_the_new_file") {
        return;
    }
    use std::sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}, mpsc::channel};
    const LONG: Duration = Duration::from_secs(60);
    let (run, op, rt) = disk("vfat");
    steps::never(&run, "copied", libc::ENOSPC);
    let item = run.join("work/x.jpg");
    dated(&item, "made up", date());
    let (reading, here) = channel();
    let (pasted, over) = channel();
    let (here, over, reader) = (Mutex::new(here), Mutex::new(over), Arc::new(Mutex::new(None)));
    let (there, thread, turn) = (item.clone(), reader.clone(), AtomicUsize::new(0));
    steps::then(&item, "removed", move || match turn.fetch_add(1, Ordering::SeqCst) {
        // The paste: the folder is read now, up to where it removes the empty one, or to its end.
        0 => {
            let (there, reading) = (there.clone(), reading.clone());
            *thread.lock().unwrap() = Some(std::thread::spawn(move || {
                super::left::clear(&[there]);
                let _ = reading.send(());
            }));
            here.lock().unwrap().recv_timeout(LONG).expect("the folder is still being read");
        }
        // The reading: the paste ends first.
        1 => {
            reading.send(()).unwrap();
            over.lock().unwrap().recv_timeout(LONG).expect("the paste does not end");
        }
        _ => {}
    });
    let done = rt.block_on(crate::replace::write_replacing(&op, "x.jpg", 3, crate::replace::whole(b"new".to_vec()), Some(true), Some(Deletion::SystemTrash), None));
    let _ = pasted.send(());
    reader.lock().unwrap().take().expect("the folder was not read").join().unwrap();
    assert!(done.is_ok(), "{:?}", done.err());
    assert_eq!(std::fs::read_to_string(&item).ok().as_deref(), Some("new"));
}

/// On a disk that is not FAT nothing goes, and nothing is written.
#[test]
fn on_another_disk_nothing_goes() {
    if own_folder("trash::system::left_tests::on_another_disk_nothing_goes") {
        return;
    }
    let (run, op, rt) = disk("ext4");
    dated(&run.join("work/x.jpg"), "", date());
    dated(&run.join("data/Trash/files/x.jpg"), "made up", date());
    std::fs::write(run.join("data/Trash/info/x.jpg.trashinfo"), format!("[Trash Info]\nPath={}\nDeletionDate=2023-11-15T00:00:00\n", run.join("work/x.jpg").display())).unwrap();
    steps::watch(&run);
    assert_eq!((opened(&rt, &op), steps::taken(&run)), (vec!["x.jpg".to_string()], Vec::new()));
}
