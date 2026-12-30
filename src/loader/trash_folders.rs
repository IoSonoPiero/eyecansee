//! The loader's work on trash folders: putting items back, listing a trash, dropping one left
//! empty.

use std::sync::mpsc::Sender;

use super::{Loader, Msg, at};
use crate::sidecar_follow::Folders;
use crate::source::{self, Store};

/// The folders the items of a Restore all read, kept for the next item (`sidecar_follow::restore`,
/// audit 28/11, R8). Held through each item and each deletion: a deletion meanwhile (the trash
/// emptied, a sidecar deleted from it) empties it. Dropped after the last item and after any
/// error, a taken name asked included (its window may stay open long, and Cancel ends the run).
pub type Run = std::sync::Arc<tokio::sync::Mutex<Folders>>;

impl Loader {
    /// `last`: no other item of a Restore all comes after it (`App::next_restore`).
    pub fn restore(&self, path: String, conflict: source::Conflict, last: bool) {
        let (op, base, tx, ctx, run) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone(), self.restoring.clone());
        self.rt.spawn(async move {
            restore_item(&op, &base, path, conflict, last, &tx, &run).await;
            ctx.request_repaint();
        });
    }

    pub fn trash_items(&self, trash: String) {
        let (op, base, tx, ctx) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let m = match crate::stick::undone(&op, &trash, op.children(&trash).await).await {
                Ok(paths) => Msg::TrashItems(paths),
                Err(e) => Msg::Restored(trash, Err(e)),
            };
            let _ = tx.send(at(&base, m));
            ctx.request_repaint();
        });
    }
}

/// An item of the trash put back (`Loader::restore`); after the `last` one a trash left empty
/// goes. Asked after each, it was one more listing of the trash for each (audit 2.25).
async fn restore_item(op: &Store, base: &str, path: String, conflict: source::Conflict, last: bool, tx: &Sender<Msg>, run: &Run) {
    let mut folders = run.lock().await;
    let r = crate::sidecar_follow::restore(op, &path, conflict, &mut folders).await;
    let ok = r.is_ok();
    if !ok || last {
        folders.clear();
    }
    drop(folders);
    let r = crate::stick::undone(op, &path, r).await;
    let trash = source::trash_of(&path);
    let _ = tx.send(at(base, Msg::Restored(path, r)));
    if ok && last {
        drop_empty_trash(op, base, trash, tx).await;
    }
}

/// A trash folder left empty goes, so its strip does not say there is something to restore.
/// A trash folder left with nothing in it (Android's trashed files of its folder count) goes.
/// Only if still empty when it goes (`remove_empty_dir`), never deleted whole: the listing of its
/// folder takes seconds on a phone, and a file put in the trash meanwhile went with it (audit
/// 6/12, F.2). One it cannot remove stays, without a word: one that arrived, a link leading
/// nowhere (not listed by `names`), any other refusal.
async fn drop_empty_trash(op: &Store, base: &str, trash: String, tx: &Sender<Msg>) {
    if op.names(&trash).await.is_ok_and(|n| n.is_empty()) && android_trashed_files(op, &trash).await.is_empty() {
        #[cfg(test)]
        source::removing();
        match op.remove_empty_dir(&trash).await {
            Ok(()) => {
                let _ = tx.send(at(base, Msg::Deleted(trash, source::Deletion::Permanent, Ok(()))));
            }
            // Not asked for by the user: kept, said only in the log.
            Err(e) => log!("trash {trash:?} kept: {e:?}"),
        }
    }
}

/// The trash the items deleted last were in (`Loader::delete`), if any, goes if they left it
/// empty. Read now on the disk, never from what the deletion read before: something put in the
/// trash meanwhile (Save puts the original there) would go for good with it.
pub(super) async fn drop_left_trash(op: &Store, base: &str, left: &mut Option<String>, tx: &Sender<Msg>) {
    if let Some(trash) = left.take() {
        drop_empty_trash(op, base, trash, tx).await;
    }
}

/// Whether the trash folder exists, and Android's trashed files of its folder.
pub(super) async fn trash_contents(op: &Store, trash: &str) -> (bool, Vec<String>) {
    (op.is_dir(trash).await, android_trashed_files(op, trash).await)
}

async fn android_trashed_files(op: &Store, trash: &str) -> Vec<String> {
    op.list(&source::parent(trash)).await.map(|l| l.trashed.into_iter().map(|f| f.path).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::source::TRASH_DIR;

    /// Emptying and dropping a trash with Android's trashed files in the folder: the folder may not
    /// exist, and it stays while such files are there.
    #[test]
    fn android_trash_folder() {
        let dir = std::env::temp_dir().join(format!("eyecansee-android-trash-{}", std::process::id()));
        let p = dir.join("p");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(".trashed-1-a.jpg"), b"x").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let trash = format!("p/{TRASH_DIR}/");
        assert_eq!(rt.block_on(trash_contents(&op, &trash)), (false, vec!["p/.trashed-1-a.jpg".to_string()]));
        std::fs::create_dir_all(p.join(TRASH_DIR)).unwrap();
        assert!(rt.block_on(trash_contents(&op, &trash)).0);
        let (tx, rx) = std::sync::mpsc::channel();
        rt.block_on(drop_empty_trash(&op, "test://", trash.clone(), &tx));
        assert!(p.join(TRASH_DIR).is_dir() && rx.try_recv().is_err(), "kept while Android's file is there");
        std::fs::remove_file(p.join(".trashed-1-a.jpg")).unwrap();
        rt.block_on(drop_empty_trash(&op, "test://", trash.clone(), &tx));
        let deleted = match rx.try_recv() {
            Ok(Msg::At(_, m)) => *m,
            m => panic!("not a message of its source: {}", m.is_ok()),
        };
        assert!(!p.join(TRASH_DIR).exists() && matches!(deleted, Msg::Deleted(t, _, Ok(())) if t == trash));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 6/12, F.2: a trash found empty was then deleted whole, after a listing of its folder
    /// that on a phone takes seconds: a file put in it meanwhile (another deletion, the original
    /// of a Save) went for good with it. Now the trash goes only if it is still empty, and stays
    /// without a word if not.
    #[test]
    fn f2_a_file_that_arrives_in_an_emptied_trash_stays() {
        let dir = std::env::temp_dir().join(format!("eyecansee-f2-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join("p").join(TRASH_DIR);
        std::fs::create_dir_all(&trash).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let arrived = trash.join("b.jpg");
        let put = arrived.clone();
        source::REMOVING.with(|h| *h.borrow_mut() = Some(Box::new(move || std::fs::write(put, b"deleted meanwhile").unwrap())));
        rt.block_on(drop_empty_trash(&op, "test://", format!("p/{TRASH_DIR}/"), &tx));
        assert_eq!(std::fs::read(&arrived).ok().as_deref(), Some(&b"deleted meanwhile"[..]), "the file put in the trash stays");
        assert!(rx.try_recv().is_err(), "nothing said: the trash simply stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// F.2: a trash holding only a link that leads nowhere looks empty (`names` leaves it out)
    /// but cannot be removed without deleting it: it stays, and nothing is said to the user.
    #[cfg(unix)]
    #[test]
    fn f2_a_trash_that_cannot_go_stays_without_a_word() {
        let dir = std::env::temp_dir().join(format!("eyecansee-f2-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join("p").join(TRASH_DIR);
        std::fs::create_dir_all(&trash).unwrap();
        std::os::unix::fs::symlink(dir.join("nowhere"), trash.join("link")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        rt.block_on(drop_empty_trash(&op, "test://", format!("p/{TRASH_DIR}/"), &tx));
        let (kept, said) = (trash.join("link").symlink_metadata().is_ok(), rx.try_recv().is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(kept && !said, "the link kept ({kept}), nothing said ({said})");
    }

    /// Audit 2.25: Restore all asked after every item whether the trash was left empty, a
    /// listing of the trash each time; after the last item is enough. The trash read for the
    /// photos' sidecars and the folder they go back to are read once (R8).
    #[test]
    fn audit_2_25_restore_all_checks_the_trash_once() {
        use crate::source::{Conflict, FOLDERS_READ, LISTINGS};
        let dir = std::env::temp_dir().join(format!("eyecansee-2-25-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join("p").join(TRASH_DIR);
        std::fs::create_dir_all(&trash).unwrap();
        let names = ["a.jpg", "b.jpg", "c.jpg"];
        for n in names {
            std::fs::write(trash.join(n), b"x").unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let (mut reads, run) = (Vec::new(), Run::default());
        for (i, n) in names.iter().enumerate() {
            FOLDERS_READ.with(|c| c.set(0));
            LISTINGS.with(|c| c.set(0));
            rt.block_on(restore_item(&op, "test://", format!("p/{TRASH_DIR}/{n}"), Conflict::Ask, i == names.len() - 1, &tx, &run));
            reads.push(FOLDERS_READ.with(|c| c.get()) + LISTINGS.with(|c| c.get()));
        }
        assert!(names.iter().all(|n| dir.join("p").join(n).exists()) && !trash.exists(), "all back, the trash gone");
        // Folders read for each item: the trash (sidecars) and the folder it goes back to for the
        // first (audit 28/11, R8); after the last, the trash again, its folder (Android's trashed
        // files) and that folder's trash.
        assert_eq!(reads, [2, 0, 3]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A loader on a folder `p/` of this run with its trash, on a runtime of this thread: the
    /// folders it reads are counted here (`FOLDERS_READ`, `LISTINGS`).
    fn restore_loader(tag: &str) -> (tokio::runtime::Runtime, Loader, std::sync::mpsc::Receiver<Msg>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("eyecansee-r8-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("p").join(TRASH_DIR)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), op, "test://".into(), tx, egui::Context::default());
        (rt, loader, rx, dir)
    }

    /// What the loader sends next, `Restored` or `Deleted`, running its work on this thread.
    fn next_end(rt: &tokio::runtime::Runtime, rx: &std::sync::mpsc::Receiver<Msg>) -> Msg {
        let wait = crate::test_wait::Wait::new();
        rt.block_on(async {
            loop {
                wait.check(|| "an item restored or deleted".into());
                match rx.try_recv() {
                    Ok(Msg::At(_, m)) if matches!(*m, Msg::Restored(..) | Msg::Deleted(..)) => return *m,
                    Ok(_) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => tokio::time::sleep(std::time::Duration::from_millis(1)).await,
                    Err(e) => panic!("{e}"),
                }
            }
        })
    }

    /// Restore all as the app does it (`App::next_restore`, `on_restored`): one item at a time,
    /// a taken name asked and then kept both. The folders read for each item.
    fn restore_all(rt: &tokio::runtime::Runtime, loader: &Loader, rx: &std::sync::mpsc::Receiver<Msg>, trash: &str) -> Vec<(String, usize)> {
        use crate::source::{Conflict, FOLDERS_READ, LISTINGS};
        let items = crate::sidecar_follow::without_sidecars(rt.block_on(loader.op.children(trash)).unwrap());
        let mut reads = Vec::new();
        for (i, path) in items.iter().enumerate() {
            let last = i == items.len() - 1;
            FOLDERS_READ.with(|c| c.set(0));
            LISTINGS.with(|c| c.set(0));
            loader.restore(path.clone(), Conflict::Ask, last);
            let mut end = next_end(rt, rx);
            if matches!(&end, Msg::Restored(_, Err(("error-exists", _)))) {
                loader.restore(path.clone(), Conflict::KeepBoth, last);
                end = next_end(rt, rx);
            }
            assert!(matches!(&end, Msg::Restored(p, Ok(_)) if p == path), "{path}: {}", matches!(end, Msg::Restored(..)));
            if last {
                assert!(matches!(next_end(rt, rx), Msg::Deleted(t, _, Ok(())) if t == trash), "the trash left empty goes");
            }
            reads.push((crate::source::name(path).to_string(), FOLDERS_READ.with(|c| c.get()) + LISTINGS.with(|c| c.get())));
        }
        reads
    }

    /// Audit 28/11, R8: Restore all read two folders whole for each item, the trash (for a
    /// photo's sidecars) and the folder it goes back to (for its name): 600 listings for 300
    /// photos on a phone. The result stays the same: every name, the sidecar with its RAW photo,
    /// a taken name kept both, Android's trashed file by its own name.
    #[test]
    fn audit_r8_restore_all_reads_each_folder_once() {
        let mut counts = Vec::new();
        for phone in [false, true] {
            crate::sidecar_follow::AS_ON_A_PHONE.with(|p| p.set(phone));
            let (rt, loader, rx, dir) = restore_loader(if phone { "all-phone" } else { "all" });
            let (p, trash) = (dir.join("p"), dir.join("p").join(TRASH_DIR));
            let photos = ["a0.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "m.jpg", "r.CR2", "r.CR2.xmp"];
            for n in photos {
                std::fs::write(trash.join(n), n).unwrap();
            }
            std::fs::write(p.join("m.jpg"), b"there").unwrap();
            std::fs::write(p.join(".trashed-1700000000-x.jpg"), b"x").unwrap();
            let reads = restore_all(&rt, &loader, &rx, &format!("p/{TRASH_DIR}/"));
            let mut back: Vec<String> = std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            back.sort();
            assert_eq!(back, ["a0.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "m (2).jpg", "m.jpg", "r.CR2", "r.CR2.xmp", "x.jpg"]);
            assert_eq!(std::fs::read(p.join("m.jpg")).unwrap(), b"there");
            assert_eq!(std::fs::read(p.join("m (2).jpg")).unwrap(), b"m.jpg");
            assert_eq!(std::fs::read(p.join("r.CR2.xmp")).unwrap(), b"r.CR2.xmp");
            let names: Vec<&str> = reads.iter().map(|r| r.0.as_str()).collect();
            assert_eq!(names, ["a0.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "m.jpg", "r.CR2", ".trashed-1700000000-x.jpg"]);
            counts.push(reads.iter().map(|r| r.1).collect::<Vec<usize>>());
            std::fs::remove_dir_all(&dir).unwrap();
        }
        crate::sidecar_follow::AS_ON_A_PHONE.with(|p| p.set(false));
        // Folders read for each item. Before: the trash (sidecars) and its folder (name) for each,
        // [2, 2, 2, 2, 2, 5, 2, 4] here and on a phone. Now the trash once, and its folder once
        // where a name can be asked without a listing; on a phone its folder for each item. The
        // taken name: its folder, then after the question the trash, its folder and the trash
        // again for Keep both. Android's trashed file: its folder; then the trash, its folder
        // (Android's trashed files) and that folder's trash, after the last.
        assert_eq!(counts, [[2, 0, 0, 0, 0, 4, 0, 4], [2, 1, 1, 1, 1, 4, 1, 4]], "folders read for each item, here and as on a phone");
    }

    /// Audit 28/11, R8: what Restore all keeps in memory does not replace a file that arrived
    /// meanwhile in the folder (asked, as before), nor look for a sidecar deleted meanwhile from
    /// the trash.
    #[test]
    fn audit_r8_restore_all_sees_what_changed_meanwhile() {
        use crate::source::{Conflict, Deletion};
        let (rt, loader, rx, dir) = restore_loader("meanwhile");
        let (p, trash) = (dir.join("p"), dir.join("p").join(TRASH_DIR));
        for n in ["a.jpg", "b.jpg", "c.jpg", "r.CR2", "r.CR2.xmp", "x.jpg", "y.jpg"] {
            std::fs::write(trash.join(n), n).unwrap();
        }
        let t = format!("p/{TRASH_DIR}/");
        let restore = |n: &str| {
            loader.restore(format!("{t}{n}"), Conflict::Ask, false);
            match next_end(&rt, &rx) {
                Msg::Restored(_, r) => r.map_err(|e| e.0),
                _ => panic!("not restored: {n}"),
            }
        };
        // Each time an item restored first: the next one has what it read.
        assert!(restore("a.jpg").is_ok());
        std::fs::write(p.join("b.jpg"), b"arrived").unwrap();
        assert_eq!(restore("b.jpg"), Err("error-exists"), "a file arrived meanwhile: asked, not replaced");
        assert_eq!(std::fs::read(p.join("b.jpg")).unwrap(), b"arrived");
        assert!(restore("x.jpg").is_ok());
        std::fs::create_dir(p.join("c.jpg")).unwrap();
        assert_eq!(restore("c.jpg"), Err("error-exists"), "a folder of that name arrived meanwhile");
        assert!(restore("y.jpg").is_ok());
        loader.delete(vec![format!("{t}r.CR2.xmp")], Deletion::Permanent);
        assert!(matches!(next_end(&rt, &rx), Msg::Deleted(_, _, Ok(()))));
        assert!(restore("r.CR2").is_ok(), "the sidecar deleted meanwhile is not looked for");
        assert!(p.join("r.CR2").exists() && !p.join("r.CR2.xmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A small JPEG photo, `n` its width: each name its own content.
    fn jpeg(n: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8 + n, 8, image::Rgb([40, 120, 200])).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        out.into_inner()
    }

    /// Restore all on a real source (audit 28/11, R8, tried live), as the app does it and as
    /// `audit_r8_restore_all_reads_each_folder_once` here: in a new folder
    /// `EyeCanSee-restore-test-<seconds>/` of `top`, deleted at the end even when the test fails.
    /// Photos, a RAW photo with its sidecar and a photo whose name is taken meanwhile, put in
    /// EyeCanSee's trash of the folder (`sidecar_follow::delete`); on a phone (`android`) also
    /// two files of Android's trash, one of a taken name. Prints the folders read for each item.
    fn restore_all_live(what: &str, open: impl FnOnce(&tokio::runtime::Runtime) -> (Store, String, String), android: bool) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (op, top, base) = open(&rt);
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let own = format!("EyeCanSee-restore-test-{secs}");
        let dir = format!("{top}{own}/");
        println!("{what}: {base}{dir}");
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = Loader::new(rt.handle().clone(), op.clone(), base, tx, egui::Context::default());
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| restore_all_in(what, &rt, &loader, &rx, &dir, android)));
        let cleaned = rt.block_on(op.delete(&dir, source::Deletion::Permanent));
        let left = rt.block_on(op.names(&top)).map(|n| n.contains(&own));
        println!("{what}: test folder deleted: {:?}, still in {top:?}: {left:?}", cleaned.is_ok());
        if let Err(p) = outcome {
            std::panic::resume_unwind(p);
        }
        cleaned.unwrap();
        assert_eq!(left, Ok(false), "the test folder is gone");
    }

    /// The steps of `restore_all_live` in `dir`.
    fn restore_all_in(what: &str, rt: &tokio::runtime::Runtime, loader: &Loader, rx: &std::sync::mpsc::Receiver<Msg>, dir: &str, android: bool) {
        use crate::replace::write_whole;
        let op = &loader.op;
        let at = |n: &str| format!("{dir}{n}");
        let trash = at(&format!("{TRASH_DIR}/"));
        let photos = ["a0.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "m.jpg"];
        let mut put: Vec<(String, Vec<u8>)> = photos.iter().zip(0..).map(|(n, i)| (n.to_string(), jpeg(i))).collect();
        put.push(("r.CR2".into(), b"raw".to_vec()));
        put.push(("r.CR2.xmp".into(), b"sidecar".to_vec()));
        let android_files = [(".trashed-1700000000-m.jpg", jpeg(10)), (".trashed-1700000000-x.jpg", jpeg(11))];
        rt.block_on(async {
            op.create_dir(dir).await?;
            for (n, data) in &put {
                write_whole(op, &at(n), data.clone()).await?;
            }
            let mut folders = crate::sidecar_follow::Folders::new();
            for n in photos.iter().chain(&["r.CR2"]) {
                crate::sidecar_follow::delete(op, &at(n), source::Deletion::TrashFolder, &mut folders).await?;
            }
            write_whole(op, &at("m.jpg"), jpeg(20)).await?;
            for (n, data) in android_files.iter().filter(|_| android) {
                write_whole(op, &at(n), data.clone()).await?;
            }
            Ok::<_, source::Error>(())
        })
        .unwrap();
        let sorted = |d: &str| {
            let mut v: Vec<String> = rt.block_on(op.names(d)).unwrap().into_iter().collect();
            v.sort();
            v
        };
        assert_eq!(sorted(&trash), ["a0.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "m.jpg", "r.CR2", "r.CR2.xmp"], "in the trash, the sidecar with its RAW photo");
        let reads = restore_all(rt, loader, rx, &trash);
        println!("{what}: folders read for each item {reads:?}, {} in all", reads.iter().map(|r| r.1).sum::<usize>());
        // Every name back, the taken one kept both; nothing replaced; the trash gone.
        let mut want: Vec<(&str, Vec<u8>)> = photos[..5].iter().zip(0..).map(|(n, i)| (*n, jpeg(i))).collect();
        want.extend([("m.jpg", jpeg(20)), ("m (2).jpg", jpeg(5)), ("r.CR2", b"raw".to_vec()), ("r.CR2.xmp", b"sidecar".to_vec())]);
        if android {
            want.extend([("m (3).jpg", jpeg(10)), ("x.jpg", jpeg(11))]);
        }
        want.sort_by(|a, b| a.0.cmp(b.0));
        assert_eq!(sorted(dir), want.iter().map(|w| w.0).collect::<Vec<_>>(), "the folder after Restore all");
        for (n, data) in &want {
            assert!(rt.block_on(op.read(&at(n))).unwrap() == *data, "{n}: not its own content");
        }
    }

    /// `restore_all_live` on a real SFTP server: `EYECANSEE_SFTP=sftp://user:password@host:port/`
    /// (only a server for tests), `cargo test restore_all_sftp_live -- --ignored --nocapture --exact`.
    #[test]
    #[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
    fn restore_all_sftp_live() {
        restore_all_live("sftp", |rt| rt.block_on(crate::kept::tests::server("EYECANSEE_SFTP")), false);
    }

    /// The same on a real FTP server, `EYECANSEE_FTP=ftp://user:password@host/`.
    #[test]
    #[ignore = "needs a real FTP server: EYECANSEE_FTP"]
    fn restore_all_ftp_live() {
        restore_all_live("ftp", |rt| rt.block_on(crate::kept::tests::server("EYECANSEE_FTP")), false);
    }

    /// The same on a phone (`EYECANSEE_MTP=<serial>`, EyeCanSee closed), in its first storage,
    /// with Android's trashed files too.
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn restore_all_mtp_live() {
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let open = |rt: &tokio::runtime::Runtime| {
            let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
            let first = rt.block_on(op.list("")).unwrap().dirs[0].clone();
            (op, first, format!("mtp://{serial}/"))
        };
        restore_all_live("mtp", open, true);
    }

    /// Audit 28/11, R8 (RM): on Windows, on FAT and exFAT and on phones "A.JPG" and "a.jpg" are one
    /// file, and Restore took "a.jpg" for a free name next to "A.JPG", where the move replaces it.
    /// A name with other capitals is taken on any disk: asked, then kept both. The first item (its
    /// folder read), a later one (the names kept from the items before, R8), a RAW photo with its
    /// sidecar, Android's trashed file, a file inside a folder merged. Never two names differing
    /// only by capitals in one folder here: the tests run on Windows too.
    #[test]
    fn audit_rm_a_name_with_other_capitals_is_taken() {
        use crate::source::Conflict;
        let (rt, loader, rx, dir) = restore_loader("capitals");
        let (p, trash) = (dir.join("p"), dir.join("p").join(TRASH_DIR));
        for n in ["a.jpg", "b.jpg", "c.jpg", "r.CR2", "r.CR2.xmp"] {
            std::fs::write(trash.join(n), n).unwrap();
        }
        std::fs::create_dir_all(trash.join("f")).unwrap();
        std::fs::write(trash.join("f").join("e.jpg"), b"e.jpg").unwrap();
        for n in ["A.JPG", "C.JPG", "R.CR2", "D.JPG"] {
            std::fs::write(p.join(n), b"there").unwrap();
        }
        std::fs::create_dir_all(p.join("f")).unwrap();
        std::fs::write(p.join("f").join("E.JPG"), b"there").unwrap();
        std::fs::write(p.join(".trashed-1700000000-d.jpg"), b"d.jpg").unwrap();
        let t = format!("p/{TRASH_DIR}/");
        let restore = |path: String, conflict| {
            loader.restore(path.clone(), conflict, false);
            match next_end(&rt, &rx) {
                Msg::Restored(_, r) => r.map_err(|e| e.0),
                _ => panic!("not restored: {path}"),
            }
        };
        assert_eq!(restore(format!("{t}a.jpg"), Conflict::Ask), Err("error-exists"), "the first item");
        assert!(restore(format!("{t}b.jpg"), Conflict::Ask).is_ok());
        assert_eq!(restore(format!("{t}c.jpg"), Conflict::Ask), Err("error-exists"), "an item after another");
        assert_eq!(restore(format!("{t}r.CR2"), Conflict::Ask), Err("error-exists"), "a RAW photo with its sidecar");
        let android = "p/.trashed-1700000000-d.jpg".to_string();
        assert_eq!(restore(android.clone(), Conflict::Ask), Err("error-exists"), "Android's trashed file");
        for path in [format!("{t}a.jpg"), format!("{t}c.jpg"), format!("{t}r.CR2"), android] {
            assert!(restore(path.clone(), Conflict::KeepBoth).is_ok(), "{path}");
        }
        assert_eq!(restore(format!("{t}f/"), Conflict::Merge), Ok("p/f/".to_string()));
        let files = |d: &std::path::Path| {
            let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n != TRASH_DIR).collect();
            v.sort();
            v
        };
        let kept = ["A.JPG", "C.JPG", "D.JPG", "R.CR2", "a (2).jpg", "b.jpg", "c (2).jpg", "d (2).jpg", "f", "r (2).CR2", "r (2).CR2.xmp"];
        assert_eq!(files(&p), kept, "kept both, nothing replaced");
        assert_eq!(files(&p.join("f")), ["E.JPG", "e (2).jpg"], "merged, nothing replaced");
        for f in ["A.JPG", "C.JPG", "D.JPG", "R.CR2", "f/E.JPG"] {
            assert_eq!(std::fs::read(p.join(f)).unwrap(), b"there", "{f}");
        }
        assert_eq!(std::fs::read(p.join("r (2).CR2.xmp")).unwrap(), b"r.CR2.xmp");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder `p/` of this run with its trash holding `in_trash`, on this computer.
    fn trash_with(tag: &str, in_trash: &[&str]) -> (Store, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("eyecansee-r9-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trash = dir.join("p").join(TRASH_DIR);
        std::fs::create_dir_all(&trash).unwrap();
        for n in in_trash {
            std::fs::write(trash.join(n), n).unwrap();
        }
        (Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap()), dir)
    }

    /// `Loader::delete` of `paths` for good, run on this thread: the folders it read
    /// (`FOLDERS_READ`, `LISTINGS`) and the deletions it told, each with whether it worked.
    fn delete_counted(op: &Store, paths: &[String]) -> (usize, Vec<(String, bool)>) {
        use crate::source::{Deletion, FOLDERS_READ, LISTINGS};
        let (tx, rx) = std::sync::mpsc::channel();
        FOLDERS_READ.with(|c| c.set(0));
        LISTINGS.with(|c| c.set(0));
        let (ctx, run) = (egui::Context::default(), Run::default());
        let work = super::super::delete::delete_items(op, "test://", paths.iter().map(|p| (p.clone(), Deletion::Permanent)).collect(), &tx, &ctx, &run);
        tokio::runtime::Runtime::new().unwrap().block_on(work);
        let reads = FOLDERS_READ.with(|c| c.get()) + LISTINGS.with(|c| c.get());
        (reads, rx.try_iter().map(told).collect())
    }

    /// A deletion the loader told: its path and whether it worked; "N more" for Android's
    /// trashed files of an emptied trash counted (AE).
    fn told(m: Msg) -> (String, bool) {
        match m {
            Msg::At(_, m) => match *m {
                Msg::Deleted(p, _, r) => (p, r.is_ok()),
                Msg::Deleting(n) => (format!("{n} more"), true),
                Msg::Emptied(t) => (format!("{t} emptied"), true),
                _ => panic!("not a deletion"),
            },
            _ => panic!("not a message of its source"),
        }
    }

    /// Audit 28/11, R9: deleting items of a trash asked after each one whether the trash was
    /// left empty, a listing of the trash each time (on a phone a round trip each). The result
    /// stays the same: every item gone, a RAW photo's sidecar with it, the trash gone after the
    /// last item.
    #[test]
    fn audit_r9_delete_from_a_trash_checks_it_once() {
        let mut counts = Vec::new();
        for n in [3, 6] {
            let mut names: Vec<String> = (0..n - 1).map(|i| format!("a{i}.jpg")).collect();
            names.push("r.CR2".into());
            let mut in_trash: Vec<&str> = names.iter().map(String::as_str).collect();
            in_trash.push("r.CR2.xmp");
            let (op, dir) = trash_with(&format!("all-{n}"), &in_trash);
            let t = format!("p/{TRASH_DIR}/");
            let paths: Vec<String> = names.iter().map(|n| format!("{t}{n}")).collect();
            let (reads, said) = delete_counted(&op, &paths);
            let mut expected: Vec<(String, bool)> = paths.iter().map(|p| (p.clone(), true)).collect();
            expected.push((t.clone(), true));
            assert_eq!(said, expected, "each item, then the trash left empty");
            assert!(!dir.join("p").join(TRASH_DIR).exists() && dir.join("p").is_dir());
            counts.push(reads);
            std::fs::remove_dir_all(&dir).unwrap();
        }
        // Folders read: the trash for the photos' sidecars, then the trash once after the last
        // item, its folder (Android's trashed files) and that folder's trash. Before, the trash
        // after each item: 6 for 3 items, 9 for 6.
        assert_eq!(counts, [4, 4], "folders read for 3 and 6 items");
    }

    /// Audit 28/11, R9: a trash with something left in it stays, whatever is left: an item not
    /// deleted, Android's trashed file of its folder. It goes with the last of them.
    #[test]
    fn audit_r9_delete_leaves_a_trash_with_something_in_it() {
        let (op, dir) = trash_with("left", &["a.jpg", "b.jpg", "c.jpg"]);
        let (p, t) = (dir.join("p"), format!("p/{TRASH_DIR}/"));
        let (_, said) = delete_counted(&op, &[format!("{t}a.jpg"), format!("{t}b.jpg")]);
        assert_eq!(said, [(format!("{t}a.jpg"), true), (format!("{t}b.jpg"), true)]);
        assert!(p.join(TRASH_DIR).join("c.jpg").exists(), "the trash with c.jpg stays");
        let android = "p/.trashed-1700000000-x.jpg".to_string();
        std::fs::write(p.join(".trashed-1700000000-x.jpg"), b"x").unwrap();
        let (_, said) = delete_counted(&op, &[format!("{t}c.jpg")]);
        assert_eq!(said, [(format!("{t}c.jpg"), true)]);
        assert!(p.join(TRASH_DIR).is_dir(), "kept while Android's trashed file is there");
        let (_, said) = delete_counted(&op, std::slice::from_ref(&android));
        assert_eq!(said, [(android, true), (t, true)], "the last one: the trash goes");
        assert!(!p.join(TRASH_DIR).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 28/11, R9, and #437: emptying a trash with Android's trashed files of its folder. The
    /// trash is told last, once, also when its folder is not there at all: told first, the window
    /// left it and read the folder between the deletions.
    #[test]
    fn audit_r9_emptying_a_trash_with_android_files() {
        for own in [true, false] {
            let (op, dir) = trash_with(&format!("empty-{own}"), &["a.jpg"]);
            let (p, t) = (dir.join("p"), format!("p/{TRASH_DIR}/"));
            if !own {
                std::fs::remove_dir_all(p.join(TRASH_DIR)).unwrap();
            }
            for n in [".trashed-1700000000-x.jpg", ".trashed-1700000000-y.jpg"] {
                std::fs::write(p.join(n), b"x").unwrap();
            }
            let (_, mut said) = delete_counted(&op, std::slice::from_ref(&t));
            let x = |n: &str| (format!("p/.trashed-1700000000-{n}.jpg"), true);
            // Android's files in the order the folder lists them, which the disk chooses. Counted
            // first (AE): the app reads their folder once, when all are told.
            if own {
                assert_eq!(said.remove(1), (format!("{t} emptied"), true), "its own folder first");
            }
            let end = said.len() - 1;
            said[end - 2..end].sort();
            assert_eq!(said, [("2 more".to_string(), true), x("x"), x("y"), (t, true)], "its own folder there: {own}");
            assert_eq!(std::fs::read_dir(&p).unwrap().count(), 0, "all gone");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// A deletion that waits for `run` before each item (fairly, in the order asked), `held` now:
    /// let go for one item at a time until `there`, then held again.
    fn step_until(run: &Run, mut held: tokio::sync::OwnedMutexGuard<Folders>, there: impl Fn() -> bool) -> tokio::sync::OwnedMutexGuard<Folders> {
        use futures_util::FutureExt;
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let wait = crate::test_wait::Wait::new();
        while !there() {
            wait.check(|| "the deletion at that point".into());
            // In the queue before the deletion can ask for its next item.
            let mut next = Box::pin(run.clone().lock_owned());
            assert!((&mut next).now_or_never().is_none());
            drop(held);
            held = rt.block_on(next);
        }
        held
    }

    /// #437: the folders read while a trash is emptied are read before the first deletion: the names
    /// for the sidecars of Android's files were read after the trash's own folder was deleted.
    #[test]
    fn emptying_a_trash_reads_nothing_between_the_deletions() {
        use crate::source::{Deletion, FOLDERS_READ, LISTINGS};
        use futures_util::FutureExt;
        let (op, dir) = trash_with("between", &["a.jpg"]);
        let (p, t) = (dir.join("p"), format!("p/{TRASH_DIR}/"));
        for n in [".trashed-1700000000-x.jpg", ".trashed-1700000000-y.jpg"] {
            std::fs::write(p.join(n), b"x").unwrap();
        }
        // On this thread, where the folders read are counted: the deletion goes on only in `block_on`.
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (tx, run) = (std::sync::mpsc::channel().0, Run::default());
        let mut held = rt.block_on(run.clone().lock_owned());
        let work = rt.spawn({
            let run = run.clone();
            async move { super::super::delete::delete_items(&op, "test://", vec![(t, Deletion::Permanent)], &tx, &egui::Context::default(), &run).await }
        });
        let wait = crate::test_wait::Wait::new();
        while p.join(TRASH_DIR).exists() {
            wait.check(|| "the trash's own folder deleted".into());
            // In the queue before the deletion is let go: after it, the deletion could go on alone.
            let mut next = Box::pin(run.clone().lock_owned());
            assert!((&mut next).now_or_never().is_none());
            drop(held);
            held = rt.block_on(async {
                tokio::task::yield_now().await;
                next.await
            });
        }
        assert_eq!(android_left(&p).len(), 2, "its own folder first");
        let reads = || FOLDERS_READ.with(|c| c.get()) + LISTINGS.with(|c| c.get());
        let before = reads();
        assert!(before > 0, "the folders read not counted");
        drop(held);
        rt.block_on(work).unwrap();
        assert!(android_left(&p).is_empty());
        assert_eq!(reads(), before, "folders read between the deletions");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Android's trashed files of the folder `dir`, still there.
    fn android_left(dir: &std::path::Path) -> Vec<String> {
        let names = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
        names.filter(|n| n.starts_with(".trashed-")).collect()
    }

    /// The window on the trash of a folder `name` (a.png), with `own` in its own folder (none: no
    /// such folder) and `n` of Android's trashed files, its thumbnails done; the folder on the disk
    /// and its path in the window. Without the watcher: only what the deletion reads is seen.
    fn window_in_trash(name: &str, own: &[&str], n: usize) -> (Harness, std::path::PathBuf, String) {
        let android: Vec<String> = (0..n).map(|i| format!(".trashed-1999999999-e{i}.jpg")).collect();
        let dir = folder(name, &[&["a.png"], &android.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat());
        if !own.is_empty() {
            folder(&format!("{name}/{TRASH_DIR}"), own);
        }
        let mut h = Harness::new(&dir);
        let here = h.app.dir.clone();
        h.app.set_dir(format!("{here}{TRASH_DIR}/"));
        let all = own.len() + n;
        h.until(|a| a.files().len() == all && a.listing_pending.is_empty() && a.thumbs.len() == all, "the trash listed, with its thumbnails");
        (h.app.watcher, h.app.changed_at) = (None, None);
        (h, dir, here)
    }

    /// The trash open in `h` emptied, as Empty the trash confirmed: what the loader tells comes to
    /// the window when `pump` gives it.
    struct Emptying {
        real: std::sync::mpsc::Receiver<Msg>,
        tx: Sender<Msg>,
        /// The folders whose listing came, in order.
        listed: Vec<String>,
        /// Given to the window in place of the listings that come.
        refused: Option<source::Error>,
    }

    impl Emptying {
        fn start(h: &mut Harness) -> Self {
            let (tx, rx) = std::sync::mpsc::channel();
            let real = std::mem::replace(&mut h.app.rx, rx);
            let trash = h.app.dir.clone();
            assert!(source::is_trash(&trash));
            h.app.start_delete(vec![trash], source::Deletion::Permanent);
            Emptying { real, tx, listed: Vec::new(), refused: None }
        }

        /// The next message of the loader, the watcher's left out.
        fn next(&mut self, wait: u64) -> Option<Msg> {
            loop {
                match self.real.recv_timeout(std::time::Duration::from_millis(wait)).ok()? {
                    Msg::Changed => {}
                    m => return Some(m),
                }
            }
        }

        /// What the loader tells until the deletion is over: `n` items done, or an error.
        fn told(&mut self, n: usize) -> Vec<Msg> {
            let (mut all, mut done) = (Vec::new(), 0);
            while done < n {
                let m = self.next(60_000).expect("the deletion never ended");
                let deleted = matches!(&m, Msg::At(_, m) if matches!(**m, Msg::Deleted(..)));
                let failed = matches!(&m, Msg::At(_, m) if matches!(**m, Msg::Deleted(_, _, Err(_))));
                done += usize::from(deleted);
                all.push(m);
                if failed {
                    break;
                }
            }
            all
        }

        /// `msgs` to the window, one for each frame or (`together`) all in one, with `seen` after
        /// each frame (the messages still to come); then what comes after them, until nothing does.
        fn pump(&mut self, h: &mut Harness, msgs: Vec<Msg>, together: bool, mut seen: impl FnMut(&Harness, usize)) {
            let n = msgs.len();
            for (i, m) in msgs.into_iter().enumerate() {
                self.give(m);
                if !together || i + 1 == n {
                    h.frame(Vec::new());
                    seen(h, n - 1 - i);
                }
            }
            self.rest(h);
            assert!(h.app.listing_pending.is_empty(), "a listing still on its way: {:?}", h.app.listing_pending);
        }

        /// What comes after, until nothing does: the listings asked, and the thumbnails.
        fn rest(&mut self, h: &mut Harness) {
            let (wait, mut quiet) = (crate::test_wait::Wait::new(), 0);
            // Some frames more: what a message asked for is asked by the frame after it.
            while quiet < 5 && !wait.over() {
                let done = h.app.listing_pending.is_empty() && h.app.loader.as_ref().is_some_and(|l| l.queue.lock().unwrap().at_rest());
                match self.next(20) {
                    Some(m) => {
                        self.give(m);
                        quiet = 0;
                    }
                    None => quiet = if done { quiet + 1 } else { 0 },
                }
                h.frame(Vec::new());
            }
        }

        fn give(&mut self, mut m: Msg) {
            if let Msg::Listed(_, dir, r) = &mut m {
                self.listed.push(dir.clone());
                if let Some(e) = &self.refused {
                    *r = Err(e.clone());
                }
            }
            self.tx.send(m).unwrap();
        }
    }

    /// The trash the listing of the open folder has (its strip), if any.
    fn strip(h: &Harness) -> Option<String> {
        h.app.listings.get(&h.app.dir).and_then(|l| l.as_ref().ok()).expect("the folder listed").trash.clone()
    }

    /// #437 (a phone on Windows, stuck for 306 s): the trash open in the window, with only Android's
    /// trashed files, emptied. The window left it at the first message and read the folder twice,
    /// the second time between the deletions. Now one reading, after the last one, whether the
    /// messages come one for each frame or all in one (a disk, a USB stick).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_trash_open_reads_its_folder_once_at_the_end() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_reads_its_folder_once_at_the_end") {
            return;
        }
        for together in [false, true] {
            let (mut h, dir, here) = window_in_trash(&format!("trash-open-{together}"), &[], 3);
            let trash = h.app.dir.clone();
            let mut e = Emptying::start(&mut h);
            let msgs = e.told(4);
            assert!(android_left(&dir).is_empty());
            let mut early = Vec::new();
            e.pump(&mut h, msgs, together, |h, left| {
                if left > 0 && (h.app.dir != trash || !h.app.listing_pending.is_empty()) {
                    early.push(left);
                }
            });
            assert!(early.is_empty(), "left or read with {early:?} messages still to come");
            assert_eq!(e.listed, std::slice::from_ref(&here), "listings, all in one frame: {together}");
            assert_eq!((h.app.dir.clone(), h.app.files().len(), strip(&h), h.app.deleting.left), (here, 1, None, 0));
        }
    }

    /// #437: a reading of the folder on its way from before the trash was emptied would show it
    /// again (seen on USB sticks): the folder is still read once more after it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_trash_open_with_a_reading_on_its_way_reads_again() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_with_a_reading_on_its_way_reads_again") {
            return;
        }
        for together in [false, true] {
            let (mut h, _, here) = window_in_trash(&format!("trash-open-late-{together}"), &[], 2);
            let mut e = Emptying::start(&mut h);
            h.app.relist(here.clone());
            let mut msgs = e.told(3);
            // It comes after the deletions, wherever the loader put it.
            let late = match msgs.iter().position(|m| matches!(m, Msg::Listed(..))) {
                Some(i) => msgs.remove(i),
                None => e.next(60_000).expect("the folder read"),
            };
            msgs.push(late);
            e.pump(&mut h, msgs, together, |_, _| ());
            assert_eq!(e.listed, [here.clone(), here.clone()], "listings, all in one frame: {together}");
            assert_eq!((h.app.dir.clone(), strip(&h)), (here, None));
        }
    }

    /// #437, with the trash's own folder there too: it is deleted first, so that a file that comes
    /// into the trash meanwhile stays, and told last. Its files leave the grid at once, without a
    /// reading: those of Android go one by one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_trash_open_deletes_its_own_folder_first() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_deletes_its_own_folder_first") {
            return;
        }
        let (mut h, dir, here) = window_in_trash("trash-open-own", &["o0.png", "o1.png"], 2);
        let (trash, own) = (h.app.dir.clone(), dir.join(TRASH_DIR));
        let run = h.app.loader.as_ref().unwrap().restoring.clone();
        let held = run.clone().blocking_lock_owned();
        let mut e = Emptying::start(&mut h);
        let held = step_until(&run, held, || !own.exists() || android_left(&dir).len() < 2);
        assert_eq!((own.exists(), android_left(&dir).len()), (false, 2), "its own folder deleted first");
        folder(&format!("trash-open-own/{TRASH_DIR}"), &["new.png"]);
        drop(held);
        let msgs = e.told(3);
        let mut early = Vec::new();
        let mut ghosts = Vec::new();
        e.pump(&mut h, msgs, false, |h, left| {
            // After the count of Android's files and the folder emptied.
            if left > 0 && left < 3 && h.app.files().iter().any(|f| f.path.ends_with(".png")) {
                ghosts.push(left);
            }
            if left > 0 && (h.app.dir != trash || !h.app.listing_pending.is_empty()) {
                early.push(left);
            }
        });
        assert!(early.is_empty(), "left or read with {early:?} messages still to come");
        assert!(ghosts.is_empty(), "files gone still in the grid with {ghosts:?} messages still to come");
        assert!(own.join("new.png").exists() && android_left(&dir).is_empty(), "the file come meanwhile stays");
        assert_eq!(e.listed, std::slice::from_ref(&here), "listings");
        assert_eq!((h.app.dir.clone(), strip(&h), h.app.deleting.left), (here, Some(trash), 0));
        assert!(h.app.notice.is_none() && h.app.error.is_none());
    }

    /// The deletion in `h` goes on, every file of the folder `dir` refused from now on (`as_a_user`),
    /// until its error: what the loader told.
    #[cfg(unix)]
    fn refused(e: &mut Emptying, dir: &std::path::Path, held: tokio::sync::OwnedMutexGuard<Folders>) -> Vec<Msg> {
        /// The folder writable again, also if the deletion never ends: the test's own could not be removed.
        struct Back<'a>(&'a std::path::Path);
        impl Drop for Back<'_> {
            fn drop(&mut self) {
                let _ = mode(self.0, 0o755);
            }
        }
        fn mode(dir: &std::path::Path, m: u32) -> std::io::Result<()> {
            std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(m))
        }
        mode(dir, 0o555).unwrap();
        let _back = Back(dir);
        drop(held);
        e.told(usize::MAX)
    }

    /// The names the grid shows (folders with their "/"), sorted.
    #[cfg(unix)]
    fn shown(h: &Harness) -> Vec<String> {
        let l = h.app.listings.get(&h.app.dir).and_then(|l| l.as_ref().ok()).expect("the folder listed");
        let mut names: Vec<String> = l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).map(|p| source::name(p).to_string()).collect();
        names.sort();
        names
    }

    /// The bar drawn says the emptying stopped and, on the line under it, why.
    #[cfg(unix)]
    fn bar_says_stopped(h: &mut Harness) {
        h.keep_painted = true;
        h.frame(Vec::new());
        let said = h.app.error.clone().expect("nothing said");
        let (first, why) = said.split_once('\n').expect("only one line said");
        assert_eq!(first, h.app.i18n.t("trash-emptying-stopped"));
        // The bar breaks a long line: its start.
        for line in [first, why] {
            let start: String = line.chars().take(40).collect();
            assert!(h.painted.iter().any(|(t, _)| t.contains(&start)), "{start:?} not in the bar");
        }
        assert_eq!(h.app.deleting.left, 0);
    }

    /// #437 (Piero, 12/12: nothing must look deleted if it is not): an error after the first of
    /// Android's files. The window stays in the trash, read once, with the files not deleted, also
    /// when the trash's own folder is gone already; the bar says so.
    #[cfg(unix)]
    #[test]
    fn emptying_the_trash_open_stopped_by_an_error() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_stopped_by_an_error") {
            return;
        }
        crate::test_skip::as_a_user();
        for own in [&[][..], &["o0.png"][..]] {
            for together in [false, true] {
                let (mut h, dir, _) = window_in_trash(&format!("trash-open-error-{}-{together}", own.len()), own, 3);
                let trash = h.app.dir.clone();
                let run = h.app.loader.as_ref().unwrap().restoring.clone();
                let held = run.clone().blocking_lock_owned();
                let mut e = Emptying::start(&mut h);
                let held = step_until(&run, held, || android_left(&dir).len() < 3);
                let msgs = refused(&mut e, &dir, held);
                let mut left = android_left(&dir);
                left.sort();
                assert_eq!(left.len(), 2, "stopped after the first");
                e.pump(&mut h, msgs, together, |_, _| ());
                let case = format!("own files {}, all in one frame: {together}", own.len());
                assert_eq!(e.listed, std::slice::from_ref(&trash), "listings, {case}");
                assert_eq!((h.app.dir.clone(), shown(&h)), (trash, left), "{case}");
                bar_says_stopped(&mut h);
            }
        }
    }

    /// #437: the trash's own folder not deleted, one of its files gone and the others not: the grid
    /// shows what is left of it, read again, and Android's files, not touched; the bar says so.
    #[cfg(unix)]
    #[test]
    fn emptying_the_trash_open_with_its_own_folder_half_deleted() {
        use std::os::unix::fs::PermissionsExt;
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_with_its_own_folder_half_deleted") {
            return;
        }
        crate::test_skip::as_a_user();
        let (mut h, dir, _) = window_in_trash("trash-half", &["o0.png", "o1.png"], 2);
        let (trash, own) = (h.app.dir.clone(), dir.join(TRASH_DIR));
        // A folder in it that refuses its file: the deletion stops there.
        let locked = folder(&format!("trash-half/{TRASH_DIR}/locked"), &["x.png"]);
        let mode = |m| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        let mut e = Emptying::start(&mut h);
        let msgs = e.told(3);
        mode(0o755);
        // Whatever the disk deleted first: one gone, one still there.
        let _ = std::fs::remove_file(own.join("o0.png"));
        folder(&format!("trash-half/{TRASH_DIR}"), &["o1.png"]);
        let mut early = Vec::new();
        e.pump(&mut h, msgs, false, |h, left| {
            if left > 0 && h.app.files().len() != 4 {
                early.push(left);
            }
        });
        assert!(early.is_empty(), "files out of the grid before the folder was deleted");
        assert_eq!(e.listed, std::slice::from_ref(&trash), "listings");
        let left: Vec<String> = [".trashed-1999999999-e0.jpg", ".trashed-1999999999-e1.jpg", "locked", "o1.png"].map(String::from).to_vec();
        assert_eq!((h.app.dir.clone(), shown(&h)), (trash, left));
        bar_says_stopped(&mut h);
    }

    /// #437: the phone stops answering while Android's files are deleted, then says an error, and
    /// does not answer the reading of the trash either. Nothing leaves the grid meanwhile, the
    /// stall is said as at any other time, and the files not confirmed deleted stay in the grid,
    /// with the bar that says so.
    #[cfg(unix)]
    #[test]
    fn emptying_the_trash_open_of_a_phone_that_stops_answering() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_of_a_phone_that_stops_answering") {
            return;
        }
        crate::test_skip::as_a_user();
        let (mut h, dir, _) = window_in_trash("trash-stalled", &["o0.png"], 3);
        let (trash, all) = (h.app.dir.clone(), shown(&h));
        let run = h.app.loader.as_ref().unwrap().restoring.clone();
        let held = run.clone().blocking_lock_owned();
        let mut e = Emptying::start(&mut h);
        // No answer yet, for nothing: everything in the grid, and the message of the stall.
        e.pump(&mut h, Vec::new(), false, |_, _| ());
        h.app.phone_stall_on(Some(("e0.jpg".into(), crate::mtp::STALL_SECS, "delete".into())));
        h.frame(Vec::new());
        assert_eq!((h.app.deleting.left, shown(&h)), (4, all), "the grid while the phone does not answer");
        assert!(h.app.stall_notice.is_some() && h.app.notice.is_some(), "the stall not said during a deletion");
        h.app.phone_stall_on(None);
        // Its own folder and one of Android's files go, then the error.
        let held = step_until(&run, held, || android_left(&dir).len() < 3);
        let msgs = refused(&mut e, &dir, held);
        let mut left = android_left(&dir);
        left.sort();
        e.refused = Some(("error-phone-timeout", "made up for the tests".into()));
        e.pump(&mut h, msgs, false, |_, _| ());
        assert_eq!(e.listed, std::slice::from_ref(&trash), "listings");
        assert_eq!((h.app.dir.clone(), shown(&h)), (trash.clone(), left), "what was not confirmed deleted stays");
        bar_says_stopped(&mut h);
        // The phone answers at last, with nothing left there: back to the folder.
        e.refused = Some((source::NOT_FOUND, "made up for the tests".into()));
        h.app.relist(trash.clone());
        let m = e.next(60_000).expect("the trash read again");
        e.give(m);
        e.refused = None;
        h.frame(Vec::new());
        e.rest(&mut h);
        assert_eq!((h.app.dir.clone(), h.app.error.clone()), (source::parent(&trash), None));
    }

    /// #437: while the trash open is emptied no thumbnail is asked for: one whose file went
    /// meanwhile made a phone list its folders between the deletions. Stopped, those of the files
    /// left come.
    #[cfg(unix)]
    #[test]
    fn emptying_the_trash_open_asks_no_thumbnails() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_asks_no_thumbnails") {
            return;
        }
        crate::test_skip::as_a_user();
        let (mut h, dir, _) = window_in_trash("trash-thumbs", &[], 3);
        let run = h.app.loader.as_ref().unwrap().restoring.clone();
        let held = run.clone().blocking_lock_owned();
        let mut e = Emptying::start(&mut h);
        // As if they had not come yet.
        h.app.drop_images();
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        // Asked, they would be made and come here before the workers are at rest.
        e.pump(&mut h, Vec::new(), false, |_, _| ());
        assert!(h.app.deleting.left > 0 && h.app.thumbs.is_empty(), "{} thumbnails made during the deletion", h.app.thumbs.len());
        let held = step_until(&run, held, || android_left(&dir).len() < 3);
        let msgs = refused(&mut e, &dir, held);
        e.pump(&mut h, msgs, false, |_, _| ());
        assert_eq!((h.app.files().len(), h.app.thumbs.len()), (2, 2), "the thumbnails of the files left");
    }

    /// #437: the phone unplugged while its trash is emptied, or after an error with the trash not
    /// read again: the home folder opens, and the bar says both. After a trash read again, or with
    /// nothing emptied, only the place out of reach, as always.
    #[cfg(unix)]
    #[test]
    fn emptying_the_trash_open_of_a_phone_unplugged() {
        if own_folder("loader::trash_folders::tests::emptying_the_trash_open_of_a_phone_unplugged") {
            return;
        }
        crate::test_skip::as_a_user();
        for (case, says) in [("during", true), ("not-read", true), ("read", false), ("emptied", false)] {
            let (mut h, dir, _) = window_in_trash(&format!("trash-unplugged-{case}"), &[], 2);
            let run = h.app.loader.as_ref().unwrap().restoring.clone();
            let held = run.clone().blocking_lock_owned();
            let mut e = Emptying::start(&mut h);
            match case {
                "during" => drop(held),
                "emptied" => {
                    drop(held);
                    let msgs = e.told(3);
                    e.pump(&mut h, msgs, false, |_, _| ());
                }
                _ => {
                    let msgs = refused(&mut e, &dir, held);
                    e.refused = (case == "not-read").then(|| ("error-phone-timeout", "made up for the tests".into()));
                    e.pump(&mut h, msgs, false, |_, _| ());
                }
            }
            let ctx = h.ctx.clone();
            h.app.go_home_lost(&ctx, "Made-up phone");
            let mut said = h.app.i18n.t_plain("place-unreached-home", &[("place", "Made-up phone")]);
            if says {
                said = format!("{said}\n{}", h.app.i18n.t("trash-emptying-stopped"));
            }
            assert_eq!(h.app.error, Some(said), "{case}");
        }
    }

    /// Audit 28/11, R9: a file that comes into the trash while its items are deleted keeps the
    /// trash: what the deletion read before is not taken for the trash of now.
    #[test]
    fn audit_r9_delete_sees_a_file_come_into_the_trash() {
        use crate::source::Deletion;
        let (op, dir) = trash_with("meanwhile", &["a.jpg", "b.jpg"]);
        let (trash, t) = (dir.join("p").join(TRASH_DIR), format!("p/{TRASH_DIR}/"));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let run = Run::default();
        // The deletion waits for `run` before each item (fairly, in the order asked): held here
        // first, then again between the two items.
        let held = rt.block_on(run.clone().lock_owned());
        let work = rt.spawn({
            let (op, run, paths) = (op.clone(), run.clone(), vec![format!("{t}a.jpg"), format!("{t}b.jpg")]);
            async move { super::super::delete::delete_items(&op, "test://", paths.into_iter().map(|p| (p, Deletion::Permanent)).collect(), &tx, &egui::Context::default(), &run).await }
        });
        rt.block_on(async {
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
        });
        drop(held);
        let held = rt.block_on(run.clone().lock_owned());
        assert!(!trash.join("a.jpg").exists() && trash.join("b.jpg").exists(), "between the two items");
        std::fs::write(trash.join("new.jpg"), b"new").unwrap();
        drop(held);
        rt.block_on(work).unwrap();
        let said: Vec<(String, bool)> = rx.try_iter().map(told).collect();
        assert_eq!(said, [(format!("{t}a.jpg"), true), (format!("{t}b.jpg"), true)], "the trash not deleted");
        assert_eq!(std::fs::read(trash.join("new.jpg")).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 28/11, R9: a later item already gone (deleted by another program) after the trash was
    /// left empty: the trash goes once, after the items.
    #[test]
    fn audit_r9_delete_with_an_item_already_gone() {
        let (op, dir) = trash_with("gone", &["a.jpg"]);
        let t = format!("p/{TRASH_DIR}/");
        let (_, said) = delete_counted(&op, &[format!("{t}a.jpg"), format!("{t}gone.jpg")]);
        assert_eq!(said, [(format!("{t}a.jpg"), true), (format!("{t}gone.jpg"), true), (t, true)]);
        assert!(!dir.join("p").join(TRASH_DIR).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 28/11, R9: items of two trashes: each trash asked when its items end.
    #[test]
    fn audit_r9_delete_from_two_trashes() {
        let (op, dir) = trash_with("two", &["a.jpg"]);
        std::fs::create_dir_all(dir.join("q").join(TRASH_DIR)).unwrap();
        std::fs::write(dir.join("q").join(TRASH_DIR).join("b.jpg"), b"b").unwrap();
        let (p, q) = (format!("p/{TRASH_DIR}/"), format!("q/{TRASH_DIR}/"));
        let (reads, said) = delete_counted(&op, &[format!("{p}a.jpg"), format!("{q}b.jpg")]);
        assert_eq!(said, [(format!("{p}a.jpg"), true), (p, true), (format!("{q}b.jpg"), true), (q, true)]);
        // For each trash: read for the sidecars, then asked once (the trash, its folder and that
        // folder's trash).
        assert_eq!(reads, 8);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 28/11, R9: an item that cannot be deleted stops the run; the trash, not empty,
    /// stays.
    #[cfg(unix)]
    #[test]
    fn audit_r9_delete_stopped_by_an_error() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let (op, dir) = trash_with("error", &["a.jpg"]);
        let (trash, t) = (dir.join("p").join(TRASH_DIR), format!("p/{TRASH_DIR}/"));
        let locked = trash.join("d").join("ro");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("x.jpg"), b"x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (_, said) = delete_counted(&op, &[format!("{t}a.jpg"), format!("{t}d/"), format!("{t}b.jpg")]);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(said, [(format!("{t}a.jpg"), true), (format!("{t}d/"), false)], "stopped at the error");
        assert!(trash.join("d").is_dir(), "the trash stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
