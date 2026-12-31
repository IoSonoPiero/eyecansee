//! What someone does to a file, or to its folder, while a save of it is half way: nothing of
//! theirs is lost, and the original stays where they put it (24/12).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::seen::{Seen, meanwhile};
use super::*;
use crate::source::Deletion;
use crate::tiff_file::mark::sha256;
use crate::transfer::{Choice, Clip, Progress};

/// Not pictures: only their bytes count here. `OTHER` is as long as `BEFORE`.
const BEFORE: &[u8] = b"made up: the photo";
const MADE: &[u8] = b"made up: the photo turned";
const OTHER: &[u8] = b"made up: one other";

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("eyecansee-meanwhile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn disk(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap())
}

/// Every file below `dir`, and which of the three it is; not the notes of the trash.
fn files(dir: &Path) -> Vec<(String, &'static str)> {
    let (mut all, mut dirs) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        for p in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
            if p.is_dir() {
                dirs.push(p);
                continue;
            }
            let name = p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
            let bytes = std::fs::read(&p).unwrap();
            let what = [(BEFORE, "original"), (MADE, "made"), (OTHER, "other")].into_iter().find(|w| w.0 == bytes).map(|w| w.1);
            all.extend(what.map(|w| (name, w)));
        }
    }
    all.sort();
    all
}

/// `album/a.jpg` being saved, `album/b.jpg` beside it, and the empty folder `away`.
fn filled(dir: &Path) {
    for d in ["album", "away", "holiday", source::TRASH_DIR] {
        let _ = std::fs::remove_dir_all(dir.join(d));
    }
    std::fs::create_dir_all(dir.join("album")).unwrap();
    std::fs::create_dir_all(dir.join("away")).unwrap();
    std::fs::write(dir.join("album/a.jpg"), BEFORE).unwrap();
    // Of another moment: two files of the same size and date are not told apart.
    std::fs::write(dir.join("album/b.jpg"), OTHER).unwrap();
    std::fs::File::options().write(true).open(dir.join("album/b.jpg")).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(100)).unwrap();
}

/// Each future apart: together they do not fit in the stack of a test.
async fn done(op: &Store, top: &str, what: &str) {
    let (a, album) = (format!("{top}album/a.jpg"), format!("{top}album/"));
    let cut = |p: String| async move {
        let clip = Clip { op: op.clone(), base: "x".into(), paths: vec![p.clone()], cut: true, text: String::new() };
        crate::transfer::run(&clip, op, "x", &format!("{top}away/"), &HashMap::from([(p, Choice::Replace)]), &Progress::default()).await.1
    };
    let mut c = crate::sidecar_follow::Folders::new();
    use crate::sidecar_follow::{delete, rename};
    match what {
        "delete" => Box::pin(delete(op, &a, Deletion::Permanent, &mut c)).await,
        "trash" => Box::pin(delete(op, &a, Deletion::TrashFolder, &mut c)).await,
        "rename" => Box::pin(rename(op, &a, "c.jpg")).await.map(drop),
        "move" => Box::pin(cut(a)).await,
        "delete album" => Box::pin(delete(op, &album, Deletion::Permanent, &mut c)).await,
        "trash album" => Box::pin(delete(op, &album, Deletion::TrashFolder, &mut c)).await,
        "rename album" => Box::pin(rename(op, &album, "holiday")).await.map(drop),
        "move album" => Box::pin(cut(album)).await,
        "another in its name" => {
            Box::pin(rename(op, &a, "c.jpg")).await.unwrap();
            Box::pin(rename(op, &format!("{top}album/b.jpg"), "a.jpg")).await.map(drop)
        }
        _ => unreachable!(),
    }
    .unwrap_or_else(|e| panic!("{what}: {e:?}"));
}

/// Each thing done, and where the original is then; `None`: deleted for good, as asked.
const DONE: [(&str, Option<&str>); 9] = [
    ("another in its name", Some("album/c.jpg")),
    ("delete", None),
    ("trash", Some(".EyeCanSee-trash/a.jpg")),
    ("rename", Some("album/c.jpg")),
    ("move", Some("away/a.jpg")),
    ("delete album", None),
    ("trash album", Some("/a.jpg")),
    ("rename album", Some("holiday/a.jpg")),
    ("move album", Some("away/album/a.jpg")),
];

/// `what` done to `a.jpg` as a save of it goes on, `early` (before its new version is written) or
/// after: refused, the original where it was put, the other file as it was, nothing half done.
async fn half_way(op: &Store, top: &str, dir: &Path, (what, original): (&str, Option<&str>), early: bool, how: Deletion) {
    let path = format!("{top}album/a.jpg");
    let seen = Seen::of(op, &path).await.with(sha256(BEFORE));
    // A task of its own: under the save it would need nearly the whole stack of a test.
    let aside = || {
        let (op, top, what) = (op.clone(), top.to_string(), what.to_string());
        async move { tokio::spawn(async move { done(&op, &top, &what).await }).await.unwrap() }
    };
    let write = |new: String| async move {
        if early {
            aside().await;
        }
        let r = op.write_chunks(&new, MADE.len() as u64, whole(MADE)).await;
        if !early {
            aside().await;
        }
        r
    };
    let r = Box::pin(swap(op, &path, write, None, how, false, Some((&seen, Some(MADE.into()))))).await;
    let (all, case) = (files(dir), format!("{top}{what}, early {early}, {how:?}: {r:?}"));
    let of = |kind| all.iter().filter(move |f| f.1 == kind).map(|f| f.0.as_str()).collect::<Vec<_>>();
    match original {
        Some(end) => assert!(matches!(of("original")[..], [one] if one.ends_with(end)), "{case}, the original: {all:?}"),
        None => assert!(of("original").is_empty(), "{case}, back: {all:?}"),
    }
    let e = r.expect_err(&case);
    if what == "another in its name" {
        assert_eq!(e, ("save-changed-meanwhile", "a.jpg".to_string()), "{case}");
        assert_eq!(of("other"), ["album/a.jpg"], "{case}: {all:?}");
    }
    // In a folder that has gone the hidden new version may stay: the window lets no folder go
    // while a file in it is saved (`save_dialogs::under_way`).
    let hidden = |f: &str| f.ends_with(".a.jpg.eyecansee-new");
    assert!(of("made").into_iter().all(|f| what.ends_with("album") && hidden(f)), "{case}: {all:?}");
}

#[test]
fn on_a_disk() {
    let dir = folder("disk");
    let (op, rt) = (disk(&dir), rt());
    for done in DONE {
        for early in [true, false] {
            for how in [Deletion::Permanent, Deletion::TrashFolder] {
                filled(&dir);
                rt.block_on(Box::pin(half_way(&op, "", &dir, done, early, how)));
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn on_a_phone() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = folder("phone");
    for (n, done) in DONE.into_iter().enumerate() {
        for early in [true, false] {
            let root = dir.join(format!("{n}-{early}"));
            filled(&root);
            let serial = format!("eyecansee-test-meanwhile-{}-{n}-{early}", std::process::id());
            let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
            let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() });
            let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
            let rt = rt();
            // Asked of the file alone, its folder not read (`Store::stamp`).
            rt.block_on(op.list("Internal storage/album/")).unwrap();
            crate::mtp::READ.take();
            let stamp = rt.block_on(op.stamp("Internal storage/album/a.jpg")).unwrap();
            assert_eq!((stamp.size, stamp.modified.is_empty(), crate::mtp::READ.take().len()), (Some(BEFORE.len() as u64), false, 0));
            rt.block_on(Box::pin(half_way(&op, "Internal storage/", &root, done, early, Deletion::Permanent)));
            drop((op, rt));
            unregister_virtual_device(device.location_id);
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file written again in its place: with other content, as long as it was, the save is refused;
/// only touched, or found with what is being saved (an earlier try whose answer was lost), it goes
/// on. A video, of which no bytes are known, is refused as soon as its date is another; where the
/// place gives no date its size tells.
#[test]
fn the_file_written_again() {
    let dir = folder("again");
    let (op, rt) = (disk(&dir), rt());
    let file = dir.join("a.jpg");
    let later = || std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(100)).unwrap();
    let save = |now: &[u8], with_sha: bool, dated: bool| {
        std::fs::write(&file, BEFORE).unwrap();
        let mut seen = rt.block_on(Seen::of(&op, "a.jpg"));
        seen.sha = with_sha.then(|| sha256(BEFORE));
        if !dated {
            seen.stamp.as_mut().unwrap().modified.clear();
        }
        std::fs::write(&file, now).unwrap();
        later();
        let write = |new: String| async { let new = new; op.write_chunks(&new, MADE.len() as u64, whole(MADE)).await };
        let r = rt.block_on(swap(&op, "a.jpg", write, None, Deletion::Permanent, false, Some((&seen, with_sha.then(|| MADE.into())))));
        assert_eq!(std::fs::read(&file).unwrap(), if r.is_ok() { MADE } else { now });
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "something left: {r:?}");
        r.map(drop).map_err(|e| e.0)
    };
    let refused = Err("save-changed-meanwhile");
    for dated in [true, false] {
        assert_eq!(save(OTHER, true, dated), refused);
        assert_eq!(save(BEFORE, true, dated), Ok(()), "only touched");
        assert_eq!(save(MADE, true, dated), Ok(()), "saved already");
    }
    assert_eq!(save(BEFORE, false, true), refused);
    assert_eq!(save(BEFORE, false, false), Ok(()));
    assert_eq!(save(MADE, false, false), refused);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The saves of the window, each on a file whose name another one takes as its new version is
/// written: a turn from the grid, one from the viewer, a video turned, pages removed from a TIFF.
#[test]
fn each_way_to_save() {
    use crate::loader::{Loader, Msg};
    use crate::transform::{Op, Turn};
    let dir = folder("ways");
    let (op, rt) = (disk(&dir), tokio::runtime::Runtime::new().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    let loader = Loader::new(rt.handle().clone(), op.clone(), "/".into(), tx, eframe::egui::Context::default());
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(3, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (png, video, tiff) = (png.into_inner(), crate::mp4::tests::video(160, 90), crate::tiff_file::tests::document(true));
    let turn = Turn::default().then(Op::Cw);
    let next = || rx.recv_timeout(crate::test_wait::limit(60)).unwrap();
    let ended = || match next() {
        Msg::Replaced(.., r) => r,
        _ => panic!("another message"),
    };
    type Way<'a> = &'a dyn Fn(String) -> Result<(), source::Error>;
    let ways: [(&str, &[u8], Way); 4] = [
        ("meanwhile-grid.png", &png, &|p| {
            loader.replace(vec![p], turn, Deletion::Permanent);
            ended()
        }),
        ("meanwhile-viewer.png", &png, &|p| {
            loader.prepare(p.clone(), turn, 0, None, false);
            let Msg::Prepared(.., Ok(made)) = next() else { panic!("not prepared") };
            loader.write_prepared(p, turn, made, Deletion::Permanent);
            ended()
        }),
        ("meanwhile-video.mp4", &video, &|p| {
            loader.replace(vec![p], turn, Deletion::Permanent);
            ended()
        }),
        ("meanwhile-pages.tif", &tiff, &|p| {
            let file = rt.block_on(crate::pages_jobs::read(&op, "/", &p))?;
            rt.block_on(crate::pages_jobs::remove(&op, "/", &p, file, vec![0, 1], Deletion::Permanent)).map_err(|e| e.0)
        }),
    ];
    for (name, bytes, save) in ways {
        let file = dir.join(name);
        std::fs::write(&file, bytes).unwrap();
        save(name.to_string()).unwrap_or_else(|e| panic!("{name}, nobody touching it: {e:?}"));
        assert_ne!(std::fs::read(&file).unwrap(), bytes, "{name}: not saved");
        std::fs::write(&file, bytes).unwrap();
        let moved = dir.join("moved");
        let (from, to) = (file.clone(), moved.clone());
        meanwhile::once(name, move || {
            std::fs::rename(&from, to).unwrap();
            std::fs::write(from, OTHER).unwrap();
        });
        let id = if name.ends_with(".tif") { "save-file-changed" } else { "save-changed-meanwhile" };
        assert_eq!(save(name.to_string()), Err((id, name.to_string())), "{name}");
        assert_eq!((std::fs::read(&file).unwrap(), std::fs::read(&moved).unwrap()), (OTHER.to_vec(), bytes.to_vec()), "{name}: a file lost");
        std::fs::remove_file(moved).unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "{name}: something left");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two windows (each a process of its own) save the same file at the same moment: both would write
/// the same hidden file, so the second is refused, said as a save still in progress, and the first
/// goes on as if alone. Once that ends, the file is saved again as ever.
#[test]
fn one_save_of_a_file_at_a_time() {
    let dir = folder("two-saves");
    let name = "two-saves.jpg";
    std::fs::write(dir.join(name), BEFORE).unwrap();
    let (op, other) = (disk(&dir), disk(&dir));
    let save = |op: Store, data: &'static [u8]| rt().block_on(async { Box::pin(replace_seen(&op, name, data.to_vec(), Deletion::TrashFolder, false, None)).await });
    let (tx, second) = std::sync::mpsc::channel();
    // A thread of its own, as the other window: the first save is half way here.
    meanwhile::once(name, move || tx.send(std::thread::spawn(move || save(other, OTHER)).join().unwrap()).unwrap());
    let first = save(op.clone(), MADE);
    let second = second.try_recv().expect("the second save tried");
    assert_eq!((&first, &second), (&Ok(()), &Err(("edit-overwrite-busy", format!("{name}\u{1}")))), "{:?}", files(&dir));
    assert_eq!(files(&dir), [(format!("{}/{name}", source::TRASH_DIR), "original"), (name.to_string(), "made")]);
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        let busy = i18n.t_plain("edit-overwrite-busy", &[("name", name)]);
        assert_eq!(i18n.save_failed(second.as_ref().unwrap_err()), i18n.t_args("save-failed", &[("detail", &busy)]), "{lang}");
    }
    assert_eq!(save(op, OTHER), Ok(()), "once the first is over");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Three files pasted by another window, each over one of the same name, while the second is being
/// saved: the paste stops there and says why, and nothing is lost (D584). The save ends with its
/// bytes, the file pasted before is whole, the files replaced are in the trash, the originals of the
/// paste are all where they were but, in a move, the one that arrived; no hidden file is left. A copy,
/// a move of the same place (renamed) and one from another (copied, its original deleted after).
#[test]
fn a_paste_of_many_stops_at_the_file_being_saved() {
    const NAMES: [&str; 3] = ["many-1.jpg", "many-2.jpg", "many-3.jpg"];
    const PASTED: [&[u8]; 3] = [b"made up: pasted one", b"made up: pasted two", b"made up: pasted three"];
    const THERE: [&[u8]; 3] = [b"made up: there one", b"made up: there two", b"made up: there three"];
    for (cut, to_base) in [(false, "x"), (true, "x"), (true, "y")] {
        let case = format!("cut {cut}, into {to_base}");
        let dir = folder("many");
        for (sub, bytes) in [("from", PASTED), ("album", THERE)] {
            std::fs::create_dir(dir.join(sub)).unwrap();
            NAMES.iter().zip(bytes).for_each(|(n, b)| std::fs::write(dir.join(sub).join(n), b).unwrap());
        }
        let (op, other, saved) = (disk(&dir), disk(&dir), format!("album/{}", NAMES[1]));
        let paste = move || {
            let clip = Clip { op: other.clone(), base: "x".into(), paths: NAMES.map(|n| format!("from/{n}")).to_vec(), cut, text: String::new() };
            let choices = clip.paths.iter().map(|p| (p.clone(), Choice::Replace)).collect();
            let p = Progress { replaced: crate::replaced::Replaced::Into(Deletion::TrashFolder), ..Default::default() };
            let (gone, r) = rt().block_on(Box::pin(crate::transfer::run(&clip, &other, to_base, "album/", &choices, &p)));
            (gone, r, p)
        };
        let (tx, pasted) = std::sync::mpsc::channel();
        meanwhile::once(&saved, move || _ = tx.send(std::thread::spawn(paste).join().unwrap()));
        let save = rt().block_on(async {
            let seen = Seen::of(&op, &saved).await.with(sha256(THERE[1]));
            Box::pin(replace_seen(&op, &saved, MADE.to_vec(), Deletion::TrashFolder, false, Some(&seen))).await
        });
        let (gone, r, p) = pasted.try_recv().expect("the paste tried");
        // Every file below the folder, but the notes of the trash.
        let known = PASTED.iter().chain(&THERE).chain([&MADE]);
        let (mut all, mut dirs) = (Vec::new(), vec![dir.clone()]);
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
                if f.is_dir() {
                    dirs.push(f);
                    continue;
                }
                let (at, bytes) = (f.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&f).unwrap());
                let trashed = at.contains(source::TRASH_DIR);
                if !trashed || known.clone().any(|k| **k == bytes) {
                    all.push((if trashed { "trash".to_string() } else { at }, String::from_utf8(bytes).unwrap()));
                }
            }
        }
        all.sort();
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
        let mut due = vec![("trash".to_string(), text(THERE[0])), ("trash".to_string(), text(THERE[1]))];
        due.extend(NAMES.iter().zip([PASTED[0], MADE, THERE[2]]).map(|(n, b)| (format!("album/{n}"), text(b))));
        due.extend(NAMES.iter().zip(PASTED).skip(usize::from(cut)).map(|(n, b)| (format!("from/{n}"), text(b))));
        due.sort();
        assert_eq!((&save, &r), (&Ok(()), &Err(("edit-overwrite-busy", format!("{}\u{1}", NAMES[1])))), "{case}: {all:?}");
        assert_eq!(all, due, "{case}");
        assert_eq!(gone, if cut { vec![format!("from/{}", NAMES[0])] } else { Vec::new() }, "{case}");
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let told = crate::transfer_end::quiet_copy(&i18n, cut, ["album"; 2], &r, &p);
            assert_eq!(told.title, i18n.t(if cut { "transfer-move-stopped" } else { "transfer-copy-stopped" }), "{case}");
            assert!(told.copy.contains(&i18n.t_plain("edit-overwrite-busy", &[("name", NAMES[1])])), "{case}: {}", told.copy);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// As above, the second window in a folder that is a link to that of the first: the same file by another
/// path (audit 30/12 E.39).
#[cfg(unix)]
#[test]
fn one_save_at_a_time_through_a_linked_folder() {
    let dir = folder("two-ways");
    std::fs::create_dir(dir.join("real")).unwrap();
    std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
    std::fs::write(dir.join("real/two-ways.jpg"), BEFORE).unwrap();
    let (op, other) = (disk(&dir), disk(&dir));
    let save = |op: Store, path: &str, data: &'static [u8]| rt().block_on(async { Box::pin(replace_seen(&op, path, data.to_vec(), Deletion::Permanent, false, None)).await });
    let (tx, second) = std::sync::mpsc::channel();
    meanwhile::once("real/two-ways.jpg", move || tx.send(std::thread::spawn(move || save(other, "link/two-ways.jpg", OTHER)).join().unwrap()).unwrap());
    let first = save(op, "real/two-ways.jpg", MADE);
    let second = second.try_recv().expect("the second save tried");
    assert_eq!((&first, &second), (&Ok(()), &Err(("edit-overwrite-busy", "two-ways.jpg\u{1}".to_string()))), "{:?}", files(&dir));
    assert_eq!(std::fs::read(dir.join("real/two-ways.jpg")).unwrap(), MADE);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// As above, with a Paste that replaces the file in place of the second save: it wrote the same hidden
/// file, and the save then gave the photo's name to the bytes of the Paste and said it was done (audit
/// 30/12 E.29). Also through a link to the photo, which is replaced under the photo's own name.
#[test]
fn no_paste_over_a_file_being_saved() {
    let dir = folder("paste-in-save");
    let name = "paste-in-save.jpg";
    let op = disk(&dir);
    #[cfg(unix)]
    std::os::unix::fs::symlink(name, dir.join("link.jpg")).unwrap();
    for over in [name].into_iter().chain(cfg!(unix).then_some("link.jpg")) {
        std::fs::write(dir.join(name), BEFORE).unwrap();
        let paste = move |op: Store| rt().block_on(async { Box::pin(write_replacing(&op, over, OTHER.len() as u64, whole(OTHER), Some(true), None, None)).await.map(drop) });
        let (tx, pasted) = std::sync::mpsc::channel();
        let other = disk(&dir);
        meanwhile::once(name, move || tx.send(std::thread::spawn(move || paste(other)).join().unwrap()).unwrap());
        let saved = rt().block_on(async { Box::pin(replace_seen(&op, name, MADE.to_vec(), Deletion::Permanent, false, None)).await });
        let pasted = pasted.try_recv().expect("the Paste tried");
        let real = std::fs::read(dir.join(name)).unwrap();
        assert_eq!((&saved, &pasted, real == MADE), (&Ok(()), &Err(("edit-overwrite-busy", format!("{name}\u{1}"))), true), "over {over}: {:?}", files(&dir));
        assert_eq!(paste(op.clone()), Ok(()), "over {over}, once the save is over");
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), OTHER, "over {over}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
