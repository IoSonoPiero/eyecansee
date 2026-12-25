//! The hidden folder of a copy inside one phone folder (`COPY_DIR`, `Phone::copy_aside`): the copy
//! is made there and moved in with its new name. A copy broken off before the move (the cable
//! unplugged while the phone copied, P7 of 26/11/2026: the phone finished the 6 GB copy by itself)
//! left the whole file there, hidden, until the next copy into that folder. Now the next listing of
//! the folder deletes it, unless a copy of this process is using it: a phone talks to one program
//! at a time, so no other one can.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use mtp_rs::mtp::ObjectHandle;

use super::{Phone, COPY_DIR};
use crate::source::{self, Error};

/// The folders (`"<storage>/<folder>/"`) whose `COPY_DIR` a copy of this process is using.
static IN_USE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// `dir`'s hidden folder in use while it lives.
pub(super) struct InUse(String);

impl InUse {
    pub(super) fn start(dir: &str) -> Self {
        IN_USE.lock().unwrap().get_or_insert_with(HashSet::new).insert(dir.to_string());
        InUse(dir.to_string())
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        if let Some(set) = IN_USE.lock().unwrap().as_mut() {
            set.remove(&self.0);
        }
    }
}

impl Phone {
    /// `copy_inside` to a name the caller saw free: an item that has it by now stays, "already
    /// exists" (`still_free`), and so does one come while the phone copies (`not_come`). Looked at
    /// once: a second look, that of `copy_inside`, took a file come in between for the one to
    /// replace (TELCOP).
    pub async fn copy_inside_new(&self, path: &str, dest: &str, cancel: &AtomicBool) -> Result<(), Error> {
        self.still_free(dest).await?;
        // In the tests: what happens meanwhile (a file that takes the name).
        #[cfg(test)]
        super::part::answered(dest).await;
        super::left::taken(&self.serial, dest);
        self.copy_free(path, dest, cancel).await
    }

    /// Nothing has come at `dest` while the phone copied, before the copy takes that name. By the
    /// exact name: the copy itself may be there already, under its original's.
    pub(super) async fn not_come(&self, dest: &str) -> Result<(), Error> {
        #[cfg(test)]
        super::part::answered(dest).await;
        match self.taken(dest).await? {
            true => Err(("error-exists", source::name(dest).to_string())),
            false => Ok(()),
        }
    }

    /// Whether a copy of `path` into `dir` goes through the hidden folder (`copy_aside`): into
    /// its own folder (Android does not copy a file there), or onto a name of `dir` that differs
    /// only by case. A folder read whole answers from what the phone remembers, as `taken`
    /// does: it was listed once for each file (audit 2.26).
    pub(super) async fn clash(&self, path: &str, dir: &str) -> Result<bool, Error> {
        if dir == source::parent(path) {
            return Ok(true);
        }
        if !self.whole(dir) {
            self.names(dir).await?;
        }
        Ok(super::cache::same_name(&self.handles.lock().unwrap(), dir, source::name(path)))
    }

    /// The copy `h` moved from the hidden folder into `dir` as `dest`. A folder read whole before
    /// the move (`whole`) stays so, with the copy in it under the handle the move keeps (as
    /// `rename` keeps it): the next file of a paste into its own folder read the folder again
    /// (R10: 20 files, 41 listings). Not read whole: read at its next use, as before.
    pub(super) fn moved_in(&self, whole: bool, dir: &str, dest: &str, h: ObjectHandle) {
        if whole {
            self.handles.lock().unwrap().insert(dest.to_string(), h);
            self.complete.lock().unwrap().insert(dir.to_string());
        }
    }
}

/// The hidden folder of `dir` to delete: there among `names` (the folder's items) and no copy of
/// this process using it.
pub(super) fn left_behind<'a>(dir: &str, mut names: impl Iterator<Item = &'a str>) -> Option<String> {
    let in_use = IN_USE.lock().unwrap().as_ref().is_some_and(|s| s.contains(dir));
    (!in_use && names.any(|n| n == COPY_DIR)).then(|| format!("{dir}{COPY_DIR}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hidden folder left by a copy broken off goes at the next listing; one a copy is using
    /// stays; a folder without one has nothing to delete.
    #[test]
    fn hidden_copy_folder_left_behind() {
        let dir = "Internal storage/Aside test/";
        let names = || [".EyeCanSee-copy", "a.jpg"].into_iter();
        assert_eq!(left_behind(dir, names()).as_deref(), Some("Internal storage/Aside test/.EyeCanSee-copy/"));
        {
            let _copying = InUse::start(dir);
            assert_eq!(left_behind(dir, names()), None, "a copy is using it");
        }
        assert!(left_behind(dir, names()).is_some(), "the copy ended");
        assert_eq!(left_behind(dir, ["a.jpg"].into_iter()), None);
    }

    /// Audit 2.26: a copy into another folder of the phone listed that folder whole for every
    /// file, to find a name that differs only by case, though `taken` had just read it whole
    /// (500 photos into a folder of 5,000 files: 500 listings of 5,000 objects). A folder read
    /// whole answers from what the phone remembers: no listing, no phone (none here).
    #[test]
    fn audit_2_26_case_clash_from_a_folder_read_whole() {
        use mtp_rs::mtp::ObjectHandle;
        let phone = Phone::new("eyecansee-test-no-phone");
        let known = ["S/DCIM/a.jpg", "S/DCIM/b.jpg", "S/Pictures/", "S/Pictures/B.JPG", "S/Pictures/old/"];
        phone.handles.lock().unwrap().extend(known.iter().enumerate().map(|(i, p)| (p.to_string(), ObjectHandle(i as u64 + 1))));
        phone.read_whole("S/Pictures/", std::time::Duration::ZERO);
        super::super::cache::LISTED.with(|n| n.set(0));
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let clash = |path: &str, dir: &str| rt.block_on(phone.clash(path, dir));
        let found = [clash("S/DCIM/a.jpg", "S/Pictures/"), clash("S/DCIM/b.jpg", "S/Pictures/"), clash("S/DCIM/a.jpg", "S/DCIM/")];
        assert_eq!(found, [Ok(false), Ok(true), Ok(true)], "free; B.JPG there; its own folder");
        assert_eq!(super::super::cache::LISTED.with(|n| n.get()), 0, "folders listed");
    }

    /// R10 (after audit 2.26): a paste of 20 files into their own folder of a phone, each kept
    /// beside its original as "name (2)". The folder was read again for every file after the
    /// first (the copy moved in from the hidden folder left it unread), 41 listings on a real
    /// phone (29/11/2026). Here on mtp-rs's virtual phone, made of folders of this computer: the
    /// folders the paste reads, then what it made.
    #[test]
    fn r10_paste_into_its_own_folder_reads_it_once() {
        let _one = crate::mtp::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use crate::transfer::{Clip, Progress, conflicts, run};
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-r10-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Pictures")).unwrap();
        for i in 0..20 {
            std::fs::write(root.join(format!("Pictures/p{i:02}.jpg")), format!("photo {i}")).unwrap();
        }
        let serial = format!("eyecansee-test-r10-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let to = source::Store::Mtp(std::sync::Arc::new(Phone::new(&serial)));
        let (base, dir) = (format!("mtp://{serial}/"), "Internal storage/Pictures/");
        let paths = (0..20).map(|i| format!("{dir}p{i:02}.jpg")).collect();
        let clip = Clip { op: to.clone(), base: base.clone(), paths, cut: false, text: String::new() };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let r = rt.block_on(async {
            // As the app: the names asked first (`conflicts`), then the paste.
            assert_eq!(conflicts(&clip, &to, &base, dir).await, Ok(Vec::new()), "into its own folder nothing is asked");
            super::super::cache::READ.with(|r| r.borrow_mut().clear());
            run(&clip, &to, &base, dir, &std::collections::HashMap::new(), &Progress::default()).await.1
        });
        drop((clip, to));
        drop(rt);
        unregister_virtual_device(device.location_id);
        let read = super::super::cache::READ.with(|r| r.take());
        let count = |d: &str| read.iter().filter(|r| r.as_str() == d).count();
        let hidden = format!("{dir}{COPY_DIR}/");
        let files: Vec<_> = (0..20).map(|i| (std::fs::read_to_string(root.join(format!("Pictures/p{i:02}.jpg"))).ok(), std::fs::read_to_string(root.join(format!("Pictures/p{i:02} (2).jpg"))).ok())).collect();
        let left = std::fs::read_dir(root.join("Pictures")).unwrap().count();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(r, Ok(()));
        for (i, (original, copy)) in files.iter().enumerate() {
            let photo = Some(format!("photo {i}"));
            assert_eq!((original, copy), (&photo, &photo), "p{i:02}.jpg and its copy");
        }
        assert_eq!(left, 40, "the originals and their copies, no hidden folder left");
        // The folder twice before the first file, for its names (`Names::read`) and as the folder
        // of the photos, for their sidecars (`transfer::sidecars`); the hidden folder once for each
        // file: the copy must be there under its handle (Android's bug, `copy_aside`), and it holds
        // that file alone.
        assert_eq!((count(dir), count(&hidden), read.len()), (2, 20, 22), "folders read: {read:?}");
    }
}
