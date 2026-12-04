//! The loader's work on trash folders: putting items back, listing a trash, dropping one left
//! empty.

use std::sync::mpsc::Sender;

use super::{Loader, Msg, at};
use crate::source::{self, Store};

impl Loader {
    /// `last`: no other item of a Restore all comes after it (`App::next_restore`).
    pub fn restore(&self, path: String, conflict: source::Conflict, last: bool) {
        let (op, base, tx, ctx) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            restore_item(&op, &base, path, conflict, last, &tx).await;
            ctx.request_repaint();
        });
    }

    pub fn trash_items(&self, trash: String) {
        let (op, base, tx, ctx) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let m = match op.children(&trash).await {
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
async fn restore_item(op: &Store, base: &str, path: String, conflict: source::Conflict, last: bool, tx: &Sender<Msg>) {
    let r = crate::sidecar_follow::restore(op, &path, conflict).await;
    let ok = r.is_ok();
    let trash = source::trash_of(&path);
    let _ = tx.send(at(base, Msg::Restored(path, r)));
    if ok && last {
        drop_empty_trash(op, base, trash, tx).await;
    }
}

/// A trash folder left empty goes, so its strip does not say there is something to restore.
/// A trash folder left with nothing in it (Android's trashed files of its folder count) goes.
pub(super) async fn drop_empty_trash(op: &Store, base: &str, trash: String, tx: &Sender<Msg>) {
    if op.names(&trash).await.is_ok_and(|n| n.is_empty()) && android_trashed_files(op, &trash).await.is_empty() {
        let how = source::Deletion::Permanent;
        let r = op.delete(&trash, how).await;
        let _ = tx.send(at(base, Msg::Deleted(trash, how, r)));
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

    /// Audit 2.25: Restore all asked after every item whether the trash was left empty, a
    /// listing of the trash each time; after the last item is enough. What stays for each item:
    /// the trash read for the photo's sidecars and the folder it goes back to read for its name.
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
        let mut reads = Vec::new();
        for (i, n) in names.iter().enumerate() {
            FOLDERS_READ.with(|c| c.set(0));
            LISTINGS.with(|c| c.set(0));
            rt.block_on(restore_item(&op, "test://", format!("p/{TRASH_DIR}/{n}"), Conflict::Ask, i == names.len() - 1, &tx));
            reads.push(FOLDERS_READ.with(|c| c.get()) + LISTINGS.with(|c| c.get()));
        }
        assert!(names.iter().all(|n| dir.join("p").join(n).exists()) && !trash.exists(), "all back, the trash gone");
        // Folders read for each item: the trash (sidecars), the folder it goes back to; after the
        // last, the trash again, its folder (Android's trashed files) and that folder's trash.
        assert_eq!(reads, [2, 2, 5]);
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
        rt.block_on(async {
            loop {
                match rx.try_recv() {
                    Ok(Msg::At(_, m)) if matches!(*m, Msg::Restored(..) | Msg::Deleted(..)) => return *m,
                    Ok(_) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => tokio::task::yield_now().await,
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
        let (rt, loader, rx, dir) = restore_loader("all");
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
        let counts: Vec<usize> = reads.iter().map(|r| r.1).collect();
        let names: Vec<&str> = reads.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(names, ["a0.jpg", "a1.jpg", "a2.jpg", "a3.jpg", "a4.jpg", "m.jpg", "r.CR2", ".trashed-1700000000-x.jpg"]);
        // For each item the trash (sidecars) and its folder (name); the name taken read both again
        // and the trash for Keep both; after the last the trash read, its folder (Android's trashed
        // files) and that folder's trash.
        assert_eq!(counts, [2, 2, 2, 2, 2, 5, 2, 4], "folders read for each item");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 28/11, R8: what Restore all keeps in memory does not replace a file that arrived
    /// meanwhile in the folder (asked, as before), nor look for a sidecar deleted meanwhile from
    /// the trash.
    #[test]
    fn audit_r8_restore_all_sees_what_changed_meanwhile() {
        use crate::source::{Conflict, Deletion};
        let (rt, loader, rx, dir) = restore_loader("meanwhile");
        let (p, trash) = (dir.join("p"), dir.join("p").join(TRASH_DIR));
        for n in ["a.jpg", "b.jpg", "r.CR2", "r.CR2.xmp", "z.jpg"] {
            std::fs::write(trash.join(n), n).unwrap();
        }
        let t = format!("p/{TRASH_DIR}/");
        loader.restore(format!("{t}a.jpg"), Conflict::Ask, false);
        assert!(matches!(next_end(&rt, &rx), Msg::Restored(_, Ok(_))));
        std::fs::write(p.join("b.jpg"), b"arrived").unwrap();
        loader.restore(format!("{t}b.jpg"), Conflict::Ask, false);
        assert!(matches!(next_end(&rt, &rx), Msg::Restored(_, Err(("error-exists", _)))), "asked, not replaced");
        assert_eq!(std::fs::read(p.join("b.jpg")).unwrap(), b"arrived");
        loader.restore(format!("{t}z.jpg"), Conflict::Ask, false);
        assert!(matches!(next_end(&rt, &rx), Msg::Restored(_, Ok(_))));
        loader.delete(vec![format!("{t}r.CR2.xmp")], Deletion::Permanent);
        assert!(matches!(next_end(&rt, &rx), Msg::Deleted(_, _, Ok(()))));
        loader.restore(format!("{t}r.CR2"), Conflict::Ask, false);
        assert!(matches!(next_end(&rt, &rx), Msg::Restored(_, Ok(_))), "the sidecar deleted meanwhile is not looked for");
        assert!(p.join("r.CR2").exists() && !p.join("r.CR2.xmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
