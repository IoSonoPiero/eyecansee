use super::*;
use crate::frames::pages::tests::{spoil, tiff_pages};

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// A folder of this test on this computer, its store and `scan.tif` in it with `bytes`.
fn disk(name: &str, bytes: &[u8]) -> (std::path::PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-pages-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("p")).unwrap();
    std::fs::write(dir.join("p/scan.tif"), bytes).unwrap();
    let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, store)
}

/// The grey of each page of the TIFF `bytes`.
fn greys(bytes: Vec<u8>) -> Vec<u8> {
    match Pages::new("made-up/", "scan.tif", bytes.clone()) {
        Ok(p) => (0..p.len()).map(|n| p.decode(n, false).unwrap().pixels()[0].r()).collect(),
        Err(one) => vec![crate::decode::decode(&one, "scan.tif").unwrap().pixels()[0].r()],
    }
}

/// Five made-up pages, their greys 10, 50, 90, 130, 170.
fn scan() -> Vec<u8> {
    tiff_pages(&[(40, 30, 10), (40, 30, 50), (40, 30, 90), (40, 30, 130), (40, 30, 170)])
}

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("p")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn pages_said_as_a_person_does() {
    assert_eq!(ranges(&[1, 2, 3]), "2-4");
    assert_eq!(ranges(&[0, 2, 3, 6]), "1, 3-4, 7");
    assert_eq!(ranges(&[4]), "5");
    assert_eq!(ranges(&[]), "");
}

#[test]
fn the_name_of_the_new_file() {
    let said = |n: usize, list: Option<&str>| list.map_or(format!("{n} pages"), |l| format!("pages {l}"));
    assert_eq!(new_name("scan.tif", &[1, 2, 3], &TIFF, said), "scan (pages 2-4).tif");
    assert_eq!(new_name("Scan.v2.TIFF", &[0], &TIFF, said), "Scan.v2 (pages 1).TIFF");
    // A TIFF under another name is a TIFF in its own.
    assert_eq!(new_name("scan.jpg", &[0], &TIFF, said), "scan (pages 1).tif");
    assert_eq!(new_name("scan", &[0], &TIFF, said), "scan (pages 1).tif");
    assert_eq!(new_name(".tif", &[0], &TIFF, said), ".tif (pages 1).tif");
    // Of another format: its own extensions.
    assert_eq!(new_name("Papers.PDF", &[1, 2, 3], &["pdf"], said), "Papers (pages 2-4).PDF");
    assert_eq!(new_name("papers", &[0], &["pdf"], said), "papers (pages 1).pdf");
    // Too many to list, and a name as long as a file system takes: cut between two letters.
    let odd: Vec<usize> = (0..60).step_by(2).collect();
    assert_eq!(new_name("scan.tif", &odd, &TIFF, said), "scan (30 pages).tif");
    let long = new_name(&format!("{}.tif", "è".repeat(125)), &odd, &TIFF, said);
    assert!(long.len() <= NAME_BYTES && long.ends_with("è (30 pages).tif"), "{} {long}", long.len());
}

#[test]
fn pages_chosen_one_at_a_time_and_up_to_one() {
    let mut c = Choice::new(10, Some(2));
    assert_eq!(c.pages(true), [2]);
    c.click(5, true);
    assert_eq!(c.pages(true), [2, 3, 4, 5]);
    c.click(4, false);
    c.click(3, true);
    assert_eq!((c.pages(true), c.pages(false).len()), (vec![2, 5], 8));
    c.all(true);
    assert_eq!(c.pages(true).len(), 10);
    c.all(false);
    c.click(1, true);
    assert_eq!(c.pages(true), [1]);
    // A page the file has not any more.
    assert!(Choice::new(3, Some(7)).pages(true).is_empty());
}

#[test]
fn why_the_entries_are_off() {
    let off = |op, pages, no_overwrite| off_id(op, true, true, pages, false, no_overwrite);
    for op in [Op::Extract, Op::Remove] {
        assert_eq!(off_id(op, false, false, None, false, None), Some("pages-off-choose"));
        assert_eq!(off_id(op, true, false, None, false, None), Some("pages-off-kind"));
        assert_eq!((off(op, Some(1), None), off(op, Some(2), None), off(op, None, None)), (Some(ONE_PAGE), None, None));
        assert_eq!(off_id(op, true, true, Some(3), true, None), Some("off-trash-change"));
        assert_eq!(off(op, Some(3), Some("save-temp-copy")), Some("pages-off-temp"));
    }
    // Where nothing is written over, the pages wanted go into a new file.
    for id in ["save-gvfs", "save-no-rename"] {
        assert_eq!((off(Op::Remove, Some(3), Some(id)), off(Op::Extract, Some(3), Some(id))), (Some("pages-off-here"), None));
    }
}

/// The pages chosen as they are in a new file, the file of before untouched; the same name taken,
/// the next one: never over another file.
#[test]
fn extracted_beside_never_over_a_file() {
    let scan = scan();
    let (dir, store) = disk("extract", &scan);
    std::fs::write(dir.join("p/scan (pages 2-3).tif"), b"someone else's").unwrap();
    let rt = rt();
    let file = rt.block_on(read(&store, "made-up/", "p/scan.tif")).unwrap();
    let path = rt.block_on(extract(&store, "p/scan (pages 2-3).tif", file.clone(), vec![1, 2], &Stop::default()));
    // A page decoded meanwhile leaves the file as it was for the next.
    let Sequence::Pages(p) = &*file else { panic!("not pages") };
    p.decode(4, false).unwrap();
    let one = rt.block_on(extract(&store, "p/one.tif", file, vec![0], &Stop::default()));
    let path = path.unwrap();
    let made = std::fs::read(dir.join(&path)).unwrap();
    let (one, original) = (one.map(|p| std::fs::read(dir.join(p)).unwrap()), std::fs::read(dir.join("p/scan.tif")).unwrap());
    let other = std::fs::read(dir.join("p/scan (pages 2-3).tif")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_ne!(path, "p/scan (pages 2-3).tif");
    assert_eq!((greys(made), greys(one.unwrap())), (vec![50, 90], vec![10]));
    assert_eq!((original, other), (scan, b"someone else's".to_vec()));
}

/// Of a file cut short the pages that are there are saved from it; none is taken out of it.
#[test]
fn a_file_cut_short_gives_its_pages_only() {
    let mut cut = scan();
    let at = crate::tiff_file::pages(&mut std::io::Cursor::new(&cut)).unwrap().list[3].at as usize;
    let entries = u16::from_le_bytes([cut[at], cut[at + 1]]) as usize;
    // The way to the last page leads out of the file.
    cut[at + 2 + 12 * entries..][..4].copy_from_slice(&0x7fff_fff0u32.to_le_bytes());
    let (dir, store) = disk("cut", &cut);
    let rt = rt();
    let file = rt.block_on(read(&store, "made-up/", "p/scan.tif")).unwrap();
    let made = rt.block_on(extract(&store, "p/new.tif", file.clone(), vec![0, 3], &Stop::default())).map(|p| std::fs::read(dir.join(p)).unwrap());
    let removed = rt.block_on(remove(&store, "made-up/", "p/scan.tif", file, vec![0, 3], Deletion::Permanent));
    let left = std::fs::read(dir.join("p/scan.tif")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(greys(made.unwrap()), [10, 130]);
    assert_eq!(removed.map_err(|e| e.0.0), Err("tiff-error-cut"));
    assert_eq!(left, cut);
}

/// Out of the file the pages chosen, the others as they were; the original in the folder's Trash.
/// A file changed by another program since the window opened is left as it is.
#[test]
fn removed_only_from_the_file_shown() {
    let scan = scan();
    let (dir, store) = disk("remove", &scan);
    let rt = rt();
    let file = rt.block_on(read(&store, "made-up/", "p/scan.tif")).unwrap();
    let other = tiff_pages(&[(40, 30, 1), (40, 30, 2), (40, 30, 3), (40, 30, 4), (40, 30, 5)]);
    std::fs::write(dir.join("p/scan.tif"), &other).unwrap();
    let changed = rt.block_on(remove(&store, "made-up/", "p/scan.tif", file.clone(), vec![0, 4], Deletion::TrashFolder));
    let kept = std::fs::read(dir.join("p/scan.tif")).unwrap();
    let alone = names(&dir);
    std::fs::write(dir.join("p/scan.tif"), &scan).unwrap();
    let none = rt.block_on(remove(&store, "made-up/", "p/scan.tif", file.clone(), Vec::new(), Deletion::TrashFolder));
    let done = rt.block_on(remove(&store, "made-up/", "p/scan.tif", file, vec![0, 4], Deletion::TrashFolder));
    let left = std::fs::read(dir.join("p/scan.tif")).unwrap();
    let trashed = std::fs::read(dir.join("p").join(crate::trash::TRASH_DIR).join("scan.tif"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(changed.map_err(|e| e.0.0), Err(CHANGED));
    assert_eq!((kept, alone), (other, vec!["scan.tif".to_string()]));
    assert_eq!(none.map_err(|e| e.0.0), Err("tiff-error-no-pages"));
    assert!(done.is_ok(), "{:?}", done.map_err(|e| e.0));
    assert_eq!((greys(left), trashed.unwrap()), (vec![10, 170], scan));
}

/// A page that cannot be read is copied as it is with the others: nothing decodes them.
#[test]
fn a_page_broken_is_copied_too() {
    let mut scan = scan();
    spoil(&mut scan, 1);
    let (dir, store) = disk("broken", &scan);
    let rt = rt();
    let file = rt.block_on(read(&store, "made-up/", "p/scan.tif")).unwrap();
    let done = rt.block_on(remove(&store, "made-up/", "p/scan.tif", file, vec![1, 2], Deletion::Permanent));
    let left = std::fs::read(dir.join("p/scan.tif")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(done.is_ok(), "{:?}", done.map_err(|e| e.0));
    let p = Pages::new("made-up/", "scan.tif", left).unwrap_or_else(|_| panic!("not pages"));
    assert_eq!((p.len(), p.decode(0, false).is_err()), (2, true));
    assert_eq!(p.decode(1, false).unwrap().pixels()[0].r(), 90);
}

/// One page, and another kind of file, are said as such.
#[test]
fn a_file_without_pages_is_said() {
    let (dir, store) = disk("one", &tiff_pages(&[(4, 3, 10)]));
    std::fs::write(dir.join("p/text.tif"), b"not a picture").unwrap();
    let r = ["p/scan.tif", "p/text.tif"].map(|p| rt().block_on(read(&store, "made-up/", p)).err().map(|e| e.0));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(r, [Some(ONE_PAGE); 2]);
}

/// On a server too: the new file written there; stopped before it begins, or with a part of it there, nothing
/// is left of it.
#[test]
fn extracted_on_a_server() {
    rt().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let store = Store::Sftp(server);
        let file = Pages::new("made-up/", "scan.tif", scan()).map(|p| Arc::new(Sequence::Pages(Box::new(p)))).unwrap_or_else(|_| panic!("not pages"));
        let path = extract(&store, "up/new.tif", file.clone(), vec![3, 4], &Stop::default()).await.unwrap();
        assert_eq!((path.as_str(), greys(world.written.lock().unwrap()["/up/new.tif"].clone())), ("up/new.tif", vec![130, 170]));
        let stop = Stop::default();
        stop.raise();
        let stopped = extract(&store, "up/other.tif", file, vec![3, 4], &stop).await;
        assert_eq!(stopped.map_err(|e| e.0), Err(crate::save_stop::STOPPED));
        assert!(!world.up().iter().any(|n| n.contains("other.tif")), "{:?}", world.up());
        // Two pages of 2 MB: held at `save_stop::tests::HELD_AT` until it is stopped.
        let large = Pages::new("made-up/", "scan.tif", tiff_pages(&[(1000, 700, 10), (1000, 700, 50), (1000, 700, 90)])).unwrap_or_else(|_| panic!("not pages"));
        let (stop, go) = (Stop::default(), Arc::new(tokio::sync::Semaphore::new(0)));
        let (writing, stopping) = (store.clone(), stop.clone());
        let write = tokio::spawn(crate::source::HALF_WAY.scope(go.clone(), async move { extract(&writing, "up/large.tif", Arc::new(Sequence::Pages(Box::new(large))), vec![0, 1], &stopping).await }));
        let wait = crate::test_wait::Wait::new();
        let hidden = || world.up().into_iter().find(|n| crate::trash::is_paste(n));
        while hidden().and_then(|n| world.wrote(&n)).is_none_or(|w| w.is_empty()) {
            wait.check(|| "some of the new file on the server".into());
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        stop.raise();
        go.close();
        assert_eq!(write.await.unwrap().map_err(|e| e.0), Err(crate::save_stop::STOPPED));
        assert!(!world.up().iter().any(|n| n.contains("large.tif")), "the file cut short left: {:?}", world.up());
    });
}

/// Remove and Extract on a real server, in a folder of their own there, deleted at the end:
/// EYECANSEE_SFTP or EYECANSEE_FTP, the address with its password.
#[test]
#[ignore = "needs a server: EYECANSEE_SFTP or EYECANSEE_FTP"]
fn pages_on_a_server_live() {
    rt().block_on(async {
        let set: Vec<_> = ["EYECANSEE_SFTP", "EYECANSEE_FTP"].into_iter().filter(|v| std::env::var_os(v).is_some()).collect();
        assert!(!set.is_empty(), "neither EYECANSEE_SFTP nor EYECANSEE_FTP set");
        for var in set {
            let (store, top, base) = crate::kept::tests::server(var).await;
            let dir = format!("{top}eyecansee-pages-{}/", std::process::id());
            crate::test_live::in_a_folder(&store, &dir, async {
                let path = format!("{dir}scan.tif");
                crate::replace::write_whole(&store, &path, scan()).await.unwrap();
                let file = read(&store, &base, &path).await.unwrap();
                let new = extract(&store, &format!("{dir}new.tif"), file.clone(), vec![1, 2], &Stop::default()).await;
                let removed = remove(&store, &base, &path, file, vec![0, 4], Deletion::TrashFolder).await;
                let made = match &new {
                    Ok(p) => store.read(p).await,
                    Err(e) => Err(e.clone()),
                };
                let (left, trashed) = (store.read(&path).await, store.read(&format!("{dir}{}/scan.tif", crate::trash::TRASH_DIR)).await);
                assert_eq!(greys(made.unwrap()), [50, 90], "{var}");
                assert!(removed.is_ok(), "{var}: {:?}", removed.map_err(|e| e.0));
                assert_eq!((greys(left.unwrap()), trashed.unwrap()), (vec![10, 170], scan()), "{var}");
                println!("{var}: done");
            })
            .await;
        }
    });
}
