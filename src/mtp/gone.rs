//! The files EyeCanSee has just deleted on a phone: for some minutes nothing is asked to the phone
//! about them. On Windows a call about an object no longer on the phone may stay without an answer
//! for 5-6 minutes, every other call behind it (WPD, issue #36, mtp-rs #52: `size` of a file
//! deleted, 345 s). Only the calls that need not be made: the driver may still stop at the next
//! call it gets, whatever that is.
//!
//! Two things are remembered. The objects deleted (`dead`): a call waiting for the phone behind the
//! deletion still has the object of before, and is given up when its turn comes. The files that
//! went (`files`), into the trash too: not known any more, each request for one listed its folder.
//! A file back under the same name counts at once: seen by a listing or written here it is in
//! `Phone::handles`, which is looked at first; moved back it is taken off (`back`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mtp_rs::mtp::{ObjectHandle, Storage};

use super::{Phone, cache, error};
use crate::source::Error;

/// How long nothing is asked: longer than the longest stall seen (377 s).
const QUIET: Duration = Duration::from_secs(600);

#[derive(Default)]
pub(super) struct Gone(Mutex<Marks>);

#[derive(Default)]
struct Marks {
    dead: HashMap<ObjectHandle, Instant>,
    files: HashMap<String, Instant>,
}

fn recent(at: &Instant) -> bool {
    at.elapsed() < QUIET
}

impl Phone {
    /// Deletes the object `h`, at `path`. Remembered before the phone's turn is let go: a call
    /// waiting behind it comes next.
    pub(super) async fn delete_object(&self, storage: &Storage, path: &str, h: ObjectHandle) -> Result<(), Error> {
        self.own.mark(h);
        let call = async { storage.delete(h).await.inspect(|()| self.went(path, Some(h))) };
        self.queued("delete", path, call).await.map_err(error)
    }

    /// `path` (a folder with what is below it) is no longer there: deleted, the object `dead`, or moved.
    pub(super) fn went(&self, path: &str, dead: Option<ObjectHandle>) {
        let known = cache::forget(&mut self.handles.lock().unwrap(), path);
        let (now, mut gone) = (Instant::now(), self.gone.0.lock().unwrap());
        gone.dead.retain(|_, at| recent(at));
        gone.files.retain(|_, at| recent(at));
        if let Some(h) = dead {
            gone.dead.extend(known.iter().map(|(_, h)| *h).chain([h]).map(|h| (h, now)));
        }
        gone.files.extend(known.into_iter().filter(|(p, _)| !p.ends_with('/')).map(|(p, _)| (p, now)));
    }

    /// An item is about to be named `path` (no final "/"): it may be asked for, with what is below it.
    pub(super) fn back(&self, path: &str) {
        self.gone.0.lock().unwrap().files.retain(|p, _| !p.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')));
    }

    /// Nothing known of the phone's objects any more (it renumbered them): all is listed again.
    pub(super) fn forget_all(&self) {
        self.handles.lock().unwrap().clear();
        self.complete.lock().unwrap().clear();
        self.gone.0.lock().unwrap().files.clear();
    }

    /// Whether the file `path` went a short while ago, by EyeCanSee, and none is known there since.
    pub(crate) fn just_gone(&self, path: &str) -> bool {
        !self.handles.lock().unwrap().contains_key(path) && self.gone.0.lock().unwrap().files.get(path).is_some_and(recent)
    }

    /// Whether `h`, taken for `path` before the phone's turn came, was deleted meanwhile. Not if
    /// `path` has it now: a camera may give a new file the number of an old one.
    pub(super) fn dead(&self, path: &str, h: ObjectHandle) -> bool {
        self.handles.lock().unwrap().get(path) != Some(&h) && self.gone.0.lock().unwrap().dead.get(&h).is_some_and(recent)
    }

    /// `queued` for a call about the object `h`, at `path`: not made if `h` was deleted while it
    /// waited, with the error the phone would give.
    pub(super) async fn queued_on<T>(&self, what: &str, path: &str, h: ObjectHandle, call: impl Future<Output = Result<T, mtp_rs::Error>>) -> Result<T, mtp_rs::Error> {
        let call = async { if self.dead(path, h) { Err(self.not_asked(what, path)) } else { call.await } };
        self.queued(what, path, call).await
    }

    pub(super) fn not_asked(&self, what: &str, path: &str) -> mtp_rs::Error {
        log!("phone {}: {what} {path} not asked: deleted meanwhile", self.serial);
        #[cfg(test)]
        tests::NOT_ASKED.with(|n| n.borrow_mut().push(what.to_string()));
        mtp_rs::Error::StaleHandle
    }
}

#[cfg(test)]
mod tests {
    use crate::mtp::{Phone, busy, cache};
    use crate::source::{Conflict, Deletion, NOT_FOUND, Store, TRASH_DIR, take_gone};

    const DIR: &str = "Internal storage/DCIM/";

    thread_local! {
        /// The calls given up on this thread (`Phone::not_asked`).
        pub(super) static NOT_ASKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// `check` with a virtual phone holding `files` in `DCIM/`, the folder listed as the grid does,
    /// and the folder of this computer it is made of.
    fn with_phone<T>(what: &str, files: &[(&str, Vec<u8>)], check: impl AsyncFnOnce(&Store, &Phone, &std::path::Path) -> T) -> T {
        let _one = busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (name, data) in files {
            let file = root.join("DCIM").join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, data).unwrap();
        }
        let (device, op) = crate::mtp::tests::virtual_phone(&root, what);
        let Store::Mtp(phone) = &op else { unreachable!() };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let found = rt.block_on(async {
            op.list(DIR).await.unwrap();
            cache::READ.take();
            check(&op, phone, &root.join("DCIM")).await
        });
        drop((op, rt));
        mtp_rs::virtual_device::unregister_virtual_device(device);
        std::fs::remove_dir_all(&root).unwrap();
        found
    }

    fn made_up(name: &str) -> (&str, Vec<u8>) {
        (name, format!("{name}, made up for the tests").into_bytes())
    }

    /// TD49: a thumbnail queued behind the deletion of its file asked the phone for an object no
    /// longer there, which on Windows (WPD) may answer nothing for 5-6 minutes, then listed the
    /// folder. And whoever asked for the file later listed the folder too. Now nothing is asked,
    /// and the window is not told of a file removed on the phone: it was removed here.
    #[test]
    fn td49_nothing_is_asked_about_a_file_just_deleted() {
        // The files found gone are one list for all the tests: taken one test at a time, and names
        // no other test reads, which would put theirs in it meanwhile.
        let _taking = crate::source::GONE_TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (deleted_name, trashed_name) = ("td49-deleted.jpg", "td49-trashed.jpg");
        with_phone("td49-a", &[made_up(deleted_name), made_up("b.jpg"), made_up(trashed_name)], async |op, phone, _| {
            let a = format!("{DIR}{deleted_name}");
            let turn = phone.turn.lock().await;
            // In the order they wait for the phone: the deletion, then the read.
            let (deleted, read, ()) = tokio::join!(op.delete(&a, Deletion::Permanent), op.read(&a), async { drop(turn) });
            assert_eq!(deleted, Ok(()));
            assert_eq!(read.unwrap_err().0, NOT_FOUND);
            assert_eq!(cache::READ.take(), [""; 0], "the read behind the deletion listed the folder");
            assert_eq!(op.read(&a).await.unwrap_err().0, NOT_FOUND);
            assert_eq!(op.size(&a).await.unwrap_err().0, NOT_FOUND);
            assert_eq!(phone.thumbnail(&a).await.unwrap_err().0, NOT_FOUND);
            assert_eq!(cache::READ.take(), [""; 0], "a later read listed the folder");
            // Into the phone's trash folder: the same.
            let c = format!("{DIR}{trashed_name}");
            op.delete(&c, Deletion::TrashFolder).await.unwrap();
            cache::READ.take();
            assert_eq!(op.read(&c).await.unwrap_err().0, NOT_FOUND);
            assert_eq!(cache::READ.take(), [""; 0], "a read of a file in the trash listed the folder");
            assert!(!take_gone().iter().any(|p| *p == a || *p == c), "told as removed on the phone");
            assert_eq!(op.read(&format!("{DIR}b.jpg")).await.unwrap(), made_up("b.jpg").1, "the file next to them");
        });
    }

    /// A file back under the name of one just deleted is there at once: written by EyeCanSee,
    /// taken out of the trash (Undo), or made on the phone and seen by F5; also a folder.
    #[test]
    fn td49_a_file_back_under_its_name_is_there_at_once() {
        with_phone("td49-b", &[made_up("a.jpg"), made_up("b.jpg"), made_up("c.jpg"), made_up("sub/d.jpg")], async |op, phone, disk| {
            let [a, b, c] = ["a.jpg", "b.jpg", "c.jpg"].map(|n| format!("{DIR}{n}"));
            op.delete(&a, Deletion::Permanent).await.unwrap();
            let data = futures_util::stream::iter([Ok(bytes::Bytes::from_static(b"written again"))]);
            phone.upload(&a, 13, None, data).await.unwrap();
            assert_eq!(op.read(&a).await.unwrap(), b"written again");

            op.delete(&b, Deletion::TrashFolder).await.unwrap();
            assert_eq!(op.read(&b).await.unwrap_err().0, NOT_FOUND);
            op.restore(&format!("{DIR}{TRASH_DIR}/b.jpg"), Conflict::KeepBoth).await.unwrap();
            assert_eq!(op.read(&b).await.unwrap(), made_up("b.jpg").1, "back from the trash");

            op.delete(&c, Deletion::Permanent).await.unwrap();
            std::fs::write(disk.join("c.jpg"), "made on the phone").unwrap();
            assert!(op.list(DIR).await.unwrap().files.iter().any(|f| f.path == c), "F5");
            assert_eq!(op.read(&c).await.unwrap(), b"made on the phone");

            let (sub, d) = (format!("{DIR}sub/"), format!("{DIR}sub/d.jpg"));
            op.list(&sub).await.unwrap();
            op.delete(&sub, Deletion::Permanent).await.unwrap();
            assert_eq!(op.read(&d).await.unwrap_err().0, NOT_FOUND, "gone with its folder");
            std::fs::create_dir(disk.join("sub")).unwrap();
            std::fs::write(disk.join("sub/d.jpg"), "made on the phone").unwrap();
            assert_eq!(op.list(&sub).await.unwrap().files.len(), 1, "F5 in the folder made again");
            assert_eq!(op.read(&d).await.unwrap(), b"made on the phone");
        });
    }

    /// A size asked behind the deletion, the folder of the grid read behind its own, and a copy in
    /// windows halfway: each is given up when its turn comes. Past `QUIET` the phone is asked again.
    #[test]
    fn td49_calls_waiting_behind_a_deletion_are_given_up() {
        with_phone("td49-c", &[made_up("a.jpg"), ("big.mp4", vec![7; 20 << 20]), made_up("sub/d.jpg")], async |op, phone, _| {
            let [a, big, sub] = ["a.jpg", "big.mp4", "sub/"].map(|n| format!("{DIR}{n}"));
            NOT_ASKED.take();
            let turn = phone.turn.lock().await;
            let (_, size, _, listed, ()) = tokio::join!(op.delete(&a, Deletion::Permanent), op.size(&a), op.delete(&sub, Deletion::Permanent), op.list(&sub), async { drop(turn) });
            assert!(size.is_err() && listed.is_err());
            assert_eq!(NOT_ASKED.take(), ["size", "list"]);

            let mut copy = phone.download(&big).await.unwrap();
            // The first window of mtp-rs, 8 MB.
            let mut got = 0;
            while got < 8 << 20 {
                got += phone.next_chunk(&mut copy).await.unwrap().unwrap().len();
            }
            assert!(got < 20 << 20, "the copy is halfway: {got}");
            op.delete(&big, Deletion::Permanent).await.unwrap();
            assert!(phone.next_chunk(&mut copy).await.unwrap().is_err());
            assert_eq!(NOT_ASKED.take(), ["next_chunk"]);
            drop(copy);

            assert!(phone.just_gone(&a));
            // `None` on Windows started less than that ago.
            if let Some(before) = std::time::Instant::now().checked_sub(super::QUIET) {
                phone.gone.0.lock().unwrap().files.insert(a.clone(), before);
                cache::READ.take();
                assert_eq!(op.read(&a).await.unwrap_err().0, NOT_FOUND);
                assert_eq!(cache::READ.take(), [DIR], "minutes later the phone is asked again");
            }
        });
    }
}
