//! NOMDISCO, NOMLUNGO: names that the disk of arrival does not take (`source::refused`). The disks are
//! folders with made-up rules (`refused::pretend`); names and contents are made up too.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::fault::NAME_NOT_HERE;
use crate::file_undo::{Last, Undoing, seal, undo};
use crate::source::refused::pretend;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

fn store(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// "from/" with `files`, each holding its own path, and "stick/", empty, whose disk has this `rule`.
fn folders(what: &str, files: &[&str], rule: fn(&str) -> Option<i32>) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-refused-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("stick")).unwrap();
    // As OpenDAL makes its root.
    let dir = dir.canonicalize().unwrap();
    for f in files {
        let file = dir.join("from").join(f);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, f).unwrap();
    }
    pretend::disk(&dir.join("stick"), rule);
    let op = store(&dir);
    (dir, op)
}

/// The files below `dir`, and its folders with "/" at their end, sorted.
fn below(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(at) = folders.pop() {
        for item in std::fs::read_dir(at).unwrap().flatten() {
            let is_dir = item.path().is_dir();
            found.push(format!("{}{}", item.path().strip_prefix(dir).unwrap().to_str().unwrap(), if is_dir { "/" } else { "" }));
            if is_dir {
                folders.push(item.path());
            }
        }
    }
    found.sort();
    found
}

/// `items` of "from/" pasted into "stick/" as if from another place, so that a move copies.
async fn paste(op: &Store, items: &[&str], cut: bool, p: &Progress) -> Result<(), Error> {
    let clip = Clip { op: op.clone(), base: "made up".into(), paths: items.iter().map(|s| format!("from/{s}")).collect(), cut, text: String::new() };
    let (_, r) = run(&clip, op, "another, made up", "stick/", &HashMap::new(), p).await;
    seal(&clip, op, "another, made up", p).await;
    r
}

fn refused(p: &Progress) -> Vec<String> {
    let mut names: Vec<String> = p.refused.lock().unwrap().iter().map(|n| n.trim_start_matches("from/").to_string()).collect();
    names.sort();
    names
}

/// The paste stopped at the first of them with "Invalid argument (os error 22)", and what came after was
/// not copied. They are left out and named, a folder with all it holds; what is moved and its Undo are
/// of the others alone.
#[test]
fn names_the_disk_refuses_are_left_out_and_the_paste_goes_on() {
    let files = ["a.jpg", "Mare 12:30.jpg", "blank.jpg ", "why?.jpg", "trip/12:30/in.jpg", "trip/bad|.jpg", "trip/in.jpg", "z.jpg"];
    let items = ["a.jpg", "Mare 12:30.jpg", "blank.jpg ", "why?.jpg", "trip/", "z.jpg"];
    let out = ["Mare 12:30.jpg", "blank.jpg ", "trip/12:30/", "trip/bad|.jpg", "why?.jpg"];
    for cut in [false, true] {
        let (dir, op) = folders(&format!("on-{cut}"), &files, pretend::fat);
        let (from, stick, p, rt) = (dir.join("from"), dir.join("stick"), Progress::default(), rt());
        let all = below(&from);
        let r = rt.block_on(paste(&op, &items, cut, &p));
        let (there, left) = (below(&stick), below(&from));
        let told = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), cut, ["stick", "stick"], &r, &p);
        let back = p.undo.get().map(|last| {
            let Last::Local(rec) = last else { panic!("not on this computer") };
            rt.block_on(undo(rec.clone(), None, Arc::new(Undoing::default())))
        });
        let after = (below(&stick), below(&from));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((r, refused(&p)), (Ok(()), out.map(String::from).to_vec()), "cut {cut}");
        assert_eq!(there, ["a.jpg", "trip/", "trip/in.jpg", "z.jpg"], "cut {cut}");
        let told = told.expect("a message").copy.unwrap_or_default();
        assert!(out.iter().all(|n| told.contains(n.trim_end())), "{told}");
        // A folder with something left out stays whole, as with the names a phone refuses.
        let gone = |n: &String| cut && ["a.jpg", "z.jpg"].contains(&n.as_str());
        assert_eq!(left, all.iter().filter(|n| !gone(n)).cloned().collect::<Vec<_>>(), "cut {cut}");
        if cut {
            assert!(back.is_some(), "no undo");
            assert_eq!(after.1, all, "after Undo");
            assert!(!after.0.iter().any(|n| ["a.jpg", "z.jpg"].contains(&n.as_str())), "{:?}", after.0);
        }
    }
}

/// On an NTFS disk of Linux "Mare 12:30" beside an item "Mare 12" is said to be there already, and is not
/// (measured, 2/1/2027): a name refused too, of a file and of a folder.
#[test]
fn a_name_said_to_be_there_that_is_not_is_refused() {
    let (dir, op) = folders("there", &["Mare 12:30.jpg", "trip 1:2/in.jpg", "z.jpg"], |n| n.contains(':').then_some(libc::EEXIST));
    let p = Progress::default();
    let r = rt().block_on(paste(&op, &["Mare 12:30.jpg", "trip 1:2/", "z.jpg"], false, &p));
    let there = below(&dir.join("stick"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((r, refused(&p), there), (Ok(()), ["Mare 12:30.jpg", "trip 1:2/"].map(String::from).to_vec(), vec!["z.jpg".to_string()]));
}

/// A name that Windows does not take, of an item that is there, is no name refused: nothing is made, and
/// what is there stays.
#[test]
fn a_name_that_is_there_is_not_refused() {
    use crate::source::refused::refuses;
    let (dir, _) = folders("is-there", &["Mare 12:30.jpg", "trip./in.jpg", "a.jpg"], |_| None);
    let from = dir.join("from");
    let all = below(&from);
    let seen = ["Mare 12:30.jpg", "trip./", "a.jpg", "why?.jpg"].map(|n| refuses(&from.join(n)));
    let after = below(&from);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((seen, after), ([false; 4], all));
}

/// The same error for another reason, with any name: the paste stops and says it, as before; no name is
/// blamed.
#[test]
fn the_same_error_for_another_reason_stops_the_paste() {
    let (dir, op) = folders("other", &["a.jpg", "trip/in.jpg"], |_| Some(libc::EINVAL));
    let rt = rt();
    let seen = ["a.jpg", "trip/"].map(|item| {
        let p = Progress::default();
        let r = rt.block_on(paste(&op, &[item], false, &p));
        (r.map_err(|e| (e.0, e.1.contains("(os error 22)"))), refused(&p))
    });
    let there = below(&dir.join("stick"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(seen, [(Err(("error-detail", true)), Vec::new()), (Err(("error-detail", true)), Vec::new())]);
    assert!(there.is_empty(), "{there:?}");
}

/// The names over 240 letters, the hidden ones apart, as FAT refuses those over 255, which this
/// computer's disk could not hold in the tests.
fn short(name: &str) -> Option<i32> {
    if !name.starts_with('.') && name.len() > 240 { Some(libc::ENAMETOOLONG) } else { pretend::fat(name) }
}

/// A photo of a folder whose name is refused, too long by a letter, keeps its sidecar, whose own name is
/// not: both stay, and both are named. Chosen alone it does too.
#[test]
fn a_sidecar_stays_with_the_photo_the_disk_refuses() {
    let (photo, side) = (format!("trip/{}.jpeg", "x".repeat(236)), format!("trip/{}.xmp", "x".repeat(236)));
    let (photo, side) = (photo.as_str(), side.as_str());
    for cut in [false, true] {
        let (dir, op) = folders(&format!("side-{cut}"), &[photo, side, "trip/in.jpg", "trip/in.jpg.xmp"], short);
        let (p, one) = (Progress::default(), Progress::default());
        let rt = rt();
        let r = rt.block_on(paste(&op, &["trip/"], cut, &p));
        let there = below(&dir.join("stick"));
        let alone = rt.block_on(paste(&op, &[photo], cut, &one));
        let left = [photo, side].map(|f| dir.join("from").join(f).exists());
        let none = !dir.join("stick").join(crate::source::name(side)).exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((r, refused(&p)), (Ok(()), vec![photo.to_string(), side.to_string()]), "cut {cut}");
        assert_eq!(there, ["trip/", "trip/in.jpg", "trip/in.jpg.xmp"], "cut {cut}");
        assert_eq!((alone, refused(&one), left, none), (Ok(()), vec![photo.to_string()], [true; 2], true), "cut {cut}");
    }
}

/// A name longer than the disk takes, or with a blank at its end, which the hidden name does not have:
/// refused before a byte of the file is asked for, and nothing is left. Save as, Convert and FFmpeg's
/// files too.
#[test]
fn a_name_the_hidden_one_does_not_tell_is_refused_before_a_byte() {
    let (dir, op) = folders("early", &["a.jpg"], short);
    let long = format!("{}.jpg", "x".repeat(240));
    let seen = rt().block_on(async {
        let mut seen = Vec::new();
        for name in [long.as_str(), "blank.jpg "] {
            let path = format!("stick/{name}");
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            let write = crate::replace::write_replacing(&op, &path, 8, rx, Some(false), None, None);
            let written = tokio::time::timeout(crate::test_wait::limit(60), write).await.map_err(|_| "the whole file waited for");
            drop(tx);
            seen.push(written.map(|r| r.map(drop)));
            seen.push(Ok(crate::replace::write_new(&op, &path, b"made up".to_vec()).await));
            let held = match crate::replace::hold(&op, &path).await {
                Ok(None) => crate::replace::take_name(&op, &path).await,
                r => r.map(drop),
            };
            seen.push(Ok(held));
        }
        seen
    });
    let there = below(&dir.join("stick"));
    let _ = std::fs::remove_dir_all(&dir);
    let said = |n: &str| Ok(Err((NAME_NOT_HERE, n.to_string())));
    let (long, blank) = (said(&long), said("blank.jpg "));
    assert_eq!(seen, [long.clone(), long.clone(), long, blank.clone(), blank.clone(), blank]);
    assert!(there.is_empty(), "{there:?}");
}

/// New folder and Rename say that the name is not accepted, and Rename leaves the item as it was.
#[test]
fn new_folder_and_rename_say_that_the_name_is_refused() {
    let (dir, op) = folders("typed", &["a.jpg"], pretend::fat);
    std::fs::write(dir.join("stick/a.jpg"), b"made up").unwrap();
    let (made, named) = rt().block_on(async { (op.create_dir("stick/12:30/").await, op.rename("stick/a.jpg", "12:30.jpg").await) });
    let there = below(&dir.join("stick"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((made, named), (Err((NAME_NOT_HERE, "12:30".to_string())), Err((NAME_NOT_HERE, "12:30.jpg".to_string()))));
    assert_eq!(there, ["a.jpg"]);
}

/// On an NTFS disk of Linux a rename to "c:d.jpg" says it is done and makes "c", over a file "c" there: that file
/// was lost, and the photo under its own sidecar (measured, 2/1/2027). It is refused before, and nothing changes.
#[test]
fn a_rename_that_would_go_to_another_name_is_refused_before() {
    let (dir, op) = folders("ntfs", &[], |_| None);
    let stick = dir.join("stick");
    pretend::ntfs(&stick);
    let files = ["c", "z.jpg", "z.xmp"];
    files.iter().for_each(|f| std::fs::write(stick.join(f), f).unwrap());
    let rt = rt();
    let with_sidecar = rt.block_on(crate::sidecar_follow::rename(&op, "stick/z.jpg", "c:d.jpg"));
    let alone = rt.block_on(op.rename("stick/c", "e:f"));
    let after: Vec<_> = below(&stick).into_iter().map(|f| (std::fs::read_to_string(stick.join(&f)).unwrap(), f)).collect();
    let good = rt.block_on(op.rename("stick/c", "e"));
    let _ = std::fs::remove_dir_all(&dir);
    let said = |n: &str| Err((NAME_NOT_HERE, n.to_string()));
    assert_eq!((with_sidecar, alone), (said("c:d.jpg"), said("e:f")));
    assert_eq!(after, files.map(|f| (f.to_string(), f.to_string())));
    assert!(good.is_ok(), "{good:?}");
}

/// By hand, on real disks: each name pasted with another file, as a file and as a folder, and written
/// where this computer cannot hold it. What the disk answers is in the table printed.
#[ignore = "needs folders of FAT32, exFAT and NTFS disks: EYECANSEE_NAMES_DIRS=<folder>:<folder>"]
#[test]
fn names_refused_by_real_disks_live() {
    let dirs = crate::test_skip::needed("EYECANSEE_NAMES_DIRS");
    let local = std::env::temp_dir().join(format!("eyecansee-names-live-{}", std::process::id()));
    let rt = rt();
    let mut wrong = Vec::new();
    for disk in std::env::split_paths(&dirs) {
        let kind = crate::crypt::file_system(&disk).unwrap_or_default();
        for name in ["a:b.jpg", "a?b.jpg", "a*b.jpg", "a\"b.jpg", "a<b.jpg", "a|b.jpg", "a\\b.jpg", "a\tb.jpg", "end.jpg ", "end.jpg.", " front.jpg", "NUL.jpg", "Città è.jpg"] {
            for item in [name.to_string(), format!("{name}/")] {
                for cut in [false, true] {
                    let (from, to) = (local.join("from"), disk.join("to"));
                    std::fs::create_dir_all(&from).unwrap();
                    std::fs::create_dir_all(&to).unwrap();
                    let file = if item.ends_with('/') { from.join(name).join("in.jpg") } else { from.join(name) };
                    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                    std::fs::write(&file, b"made up").unwrap();
                    std::fs::write(from.join("z.jpg"), b"made up").unwrap();
                    let p = Progress::default();
                    // One place, as the program has them: a move tries a rename first.
                    let (op, at) = (store(Path::new("/")), |dir: &Path| format!("{}/", dir.to_str().unwrap().trim_start_matches('/')));
                    let paths = [item.as_str(), "z.jpg"].map(|n| format!("{}{n}", at(&from))).to_vec();
                    let clip = Clip { op: op.clone(), base: "/".into(), paths, cut, text: String::new() };
                    let (_, r) = rt.block_on(run(&clip, &op, "/", &at(&to), &HashMap::new(), &p));
                    let out: Vec<String> = refused(&p).iter().map(|n| n.trim_start_matches(&at(&from)).to_string()).collect();
                    let (there, kept) = (below(&to), file.exists());
                    println!("{kind} | {item:?} | cut {cut} | {r:?} | there {there:?} | left out {out:?} | original there {kept}");
                    let arrived = there.len() == if item.ends_with('/') { 3 } else { 2 };
                    let whole = r.is_ok() && there.contains(&"z.jpg".to_string()) && arrived == out.is_empty() && kept == (!cut || !arrived) && (arrived || (there.len() == 1 && out == [item.clone()]));
                    if !whole {
                        wrong.push(format!("{kind} {item:?} cut {cut}"));
                    }
                    let _ = (std::fs::remove_dir_all(&local), std::fs::remove_dir_all(&to));
                }
            }
        }
        std::fs::create_dir_all(disk.join("to")).unwrap();
        let op = store(&disk.join("to"));
        // "a:b.jpg" beside a file "a", and "D:x" beside a folder "D", which NTFS says are there; twice, as
        // the disk answers the second time otherwise. Then New folder and Rename.
        for f in ["D/in.jpg", "D:x/other.jpg", "a", "a:b.jpg", "z.jpg"] {
            let file = local.join("from").join(f);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, f).unwrap();
        }
        for items in [vec!["D/", "D:x/", "a", "a:b.jpg", "z.jpg"], vec!["D:x/", "a:b.jpg"]] {
            let p = Progress::default();
            let clip = Clip { op: store(&local.join("from")), base: "made up".into(), paths: items.iter().map(|s| s.to_string()).collect(), cut: false, text: String::new() };
            let (_, r) = rt.block_on(run(&clip, &op, "another, made up", "", &HashMap::new(), &p));
            let there = below(&disk.join("to"));
            println!("{kind} | {items:?} | {r:?} | there {there:?} | left out {:?}", refused(&p));
            if (r, refused(&p)) != (Ok(()), ["D:x/", "a:b.jpg"].map(String::from).to_vec()) || there != ["D/", "D/in.jpg", "a", "z.jpg"] {
                wrong.push(format!("{kind} beside {}", items.len()));
            }
        }
        typed_live(&rt, &op, &disk, &kind, &mut wrong);
        let _ = (std::fs::remove_dir_all(&local), std::fs::remove_dir_all(disk.join("to")));
        std::fs::create_dir_all(disk.join("to")).unwrap();
        long_live(&rt, &op, &disk, &kind, &mut wrong);
        let _ = std::fs::remove_dir_all(disk.join("to"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// New folder and Rename, with a sidecar too, in "to/" as `names_refused_by_real_disks_live` leaves it.
fn typed_live(rt: &tokio::runtime::Runtime, op: &Store, disk: &Path, kind: &str, wrong: &mut Vec<String>) {
    std::fs::write(disk.join("to/z.xmp"), "z.xmp").unwrap();
    let typed = rt.block_on(async {
        let renamed = |to: &'static str| async move { crate::sidecar_follow::rename(op, "z.jpg", to).await.map(drop) };
        [op.create_dir("c:d/").await, op.create_dir("D:x/").await, renamed("c:d.jpg").await, renamed("a:b.jpg").await]
    });
    let there = below(&disk.join("to"));
    println!("{kind} | New folder \"c:d\", \"D:x\", Rename \"c:d.jpg\", \"a:b.jpg\": {typed:?} | there {there:?}");
    if typed != ["c:d", "D:x", "c:d.jpg", "a:b.jpg"].map(|n| Err((NAME_NOT_HERE, n.to_string()))) || there != ["D/", "D/in.jpg", "a", "z.jpg", "z.xmp"] {
        wrong.push(format!("{kind} typed"));
    }
}

/// Names as long as a disk takes and one letter longer, written in "to/", empty.
fn long_live(rt: &tokio::runtime::Runtime, op: &Store, disk: &Path, kind: &str, wrong: &mut Vec<String>) {
    for (what, name) in [("255 x", "x".repeat(251)), ("256 x", "x".repeat(252)), ("255 è", "è".repeat(251)), ("256 è", "è".repeat(252))] {
        let name = format!("{name}.jpg");
        let (given, r) = rt.block_on(async {
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            let give = async {
                let mut given = 0;
                while given < 16 && tx.send(Ok(vec![7; 1 << 20].into())).await.is_ok() {
                    given += 1;
                }
                drop(tx);
                given
            };
            tokio::join!(give, crate::replace::write_replacing(op, &name, 16 << 20, rx, Some(false), None, None))
        });
        let there = below(&disk.join("to"));
        println!("{kind} | {what} | {given} MB of 16 read | {:?} | there {}", r.as_ref().map(drop).map_err(|e| e.0), there.len());
        let good = match &r {
            Ok(_) => there == [name.clone()],
            Err((id, _)) => *id == NAME_NOT_HERE && there.is_empty() && given < 8,
        };
        if !good {
            wrong.push(format!("{kind} {what}"));
        }
        let _ = std::fs::remove_file(disk.join("to").join(&name));
    }
}
