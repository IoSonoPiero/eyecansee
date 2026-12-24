//! How long a folder of a phone stays "read whole" (`Phone::complete`), so that a paste checks there
//! whether a name is still free without listing the folder for every file (#90). The memory holds
//! only while the phone tells what changes on it (`events.rs`): after a silence of its events
//! (`Quiet`) a folder is read again (#422). And a folder read whole stays so only for a short
//! while, events or not: a change made on the phone while a file is written to it may tell
//! nothing (Redmi Note 9 Pro, 7/12; 212C).

use std::time::{Duration, Instant};

use mtp_rs::mtp::{ObjectHandle, ObjectInfo, Storage};

use super::{Phone, cache};

/// How long at least a folder read whole stays so.
const UNTOLD_WHOLE: Duration = Duration::from_secs(10);

/// Whether a folder read whole `age` ago by a listing that took `took` still counts as read whole: for 10 s, and for at least ten times its listing, so that
/// reading it again takes at most a tenth of a paste.
fn still_whole(age: Duration, took: Duration) -> bool {
    age < UNTOLD_WHOLE.max(took.saturating_mul(10))
}

impl Phone {
    /// The objects of the folder `dir` (`handle`, in `storage`), remembered (`cache::listed`) before
    /// the phone's turn is let go, as a deletion is (`delete_object`). Remembered only when the
    /// answer was looked at, it came after what this app had changed on the phone since: a file
    /// renamed was back under its old name too, and the next write that found that name taken
    /// deleted the file (a save, its hidden new file of before: the image just saved).
    pub(super) async fn children(&self, dir: &str, storage: &Storage, handle: Option<ObjectHandle>) -> Result<Vec<ObjectInfo>, mtp_rs::Error> {
        let mut objects = storage.list_objects(handle).await?;
        self.without_not_made(dir, storage, &mut objects).await;
        let found = objects.iter().map(|o| (cache::child(dir, &o.filename, o.is_folder()), o.handle)).collect();
        cache::listed(&mut self.handles.lock().unwrap(), dir, found);
        Ok(objects)
    }

    /// `dir` read whole now, by a listing that took `took`.
    pub(super) fn read_whole(&self, dir: &str, took: Duration) {
        self.read_at.lock().unwrap().insert(dir.to_string(), (Instant::now(), took));
        self.complete.lock().unwrap().insert(dir.to_string());
    }

    /// Whether `dir` is read whole, once the objects added meanwhile are told from ours (`settle`):
    /// until a change told says otherwise, and only shortly after its listing (`still_whole`), also
    /// while the phone tells its changes (212C).
    pub(super) fn whole(&self, dir: &str) -> bool {
        self.settle();
        let mut complete = self.complete.lock().unwrap();
        if !complete.contains(dir) {
            return false;
        }
        let fresh = self.read_at.lock().unwrap().get(dir).is_some_and(|(at, took)| still_whole(at.elapsed(), *took));
        if !fresh {
            complete.remove(dir);
        }
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::super::{TESTS, cache};
    use super::*;
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

    /// mtp-rs's virtual phone, made of folders of this computer: `files` in it, the name of the
    /// test in its folder and serial.
    struct Virtual {
        root: std::path::PathBuf,
        serial: String,
        location: u64,
    }

    impl Virtual {
        fn new(test: &str, files: &[(&str, &str)]) -> Self {
            let root = std::env::temp_dir().join(format!("eyecansee-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for (file, text) in files {
                std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
                std::fs::write(root.join(file), text).unwrap();
            }
            let serial = format!("eyecansee-test-{test}-{}", std::process::id());
            let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
            let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
            let location = register_virtual_device(&config).location_id;
            Virtual { root, serial, location }
        }
    }

    impl Drop for Virtual {
        fn drop(&mut self) {
            unregister_virtual_device(self.location);
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// #422: on a phone that tells no changes (no events, or their task ended), and since 212C on
    /// one that tells them too, a folder read whole stays so for 10 s, or ten times its listing if
    /// that is longer; then it is read again.
    #[test]
    fn i422_without_events_a_folder_holds_for_a_short_while() {
        let s = Duration::from_secs;
        assert!(still_whole(s(9), Duration::from_millis(70)));
        assert!(!still_whole(s(10), Duration::from_millis(70)));
        assert!(still_whole(s(60), s(8)), "a folder of 8 s holds 80 s");
        assert!(!still_whole(s(80), s(8)));
        let phone = Phone::new("eyecansee-test-no-phone");
        let ago = |secs| (Instant::now().checked_sub(s(secs)).expect("a clock that old"), Duration::from_millis(70));
        phone.complete.lock().unwrap().extend(["S/old/", "S/new/"].map(String::from));
        phone.read_at.lock().unwrap().extend([("S/old/".to_string(), ago(11)), ("S/new/".to_string(), (Instant::now(), s(60)))]);
        assert_eq!((phone.whole("S/old/"), phone.whole("S/new/")), (false, true), "(old, new)");
        assert!(!phone.complete.lock().unwrap().contains("S/old/"), "the old one is read again at its next use");
    }

    const DIR: &str = "Internal storage/Pictures/";

    /// How many times `dir` was asked for its objects since the last call.
    fn reads_of(dir: &str) -> usize {
        cache::READ.with(|r| r.take()).iter().filter(|d| d.as_str() == dir).count()
    }

    /// #422 (audit 6/12, 2.12): while the phone's events were off (`Quiet`: a big copy inside the
    /// phone, a move between its storages, a read left halfway), a file born on the phone was not
    /// told, and the folder stayed read whole: a paste took its name for free and wrote over it.
    /// After the silence the folder is read once more, not once a file.
    #[test]
    fn i422_a_name_taken_while_the_events_were_off_is_seen() {
        let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let phone_dir = Virtual::new("i422q", &[("phone/Pictures/a.jpg", "a")]);
        let phone = Phone::new(&phone_dir.serial);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let found = rt.block_on(async {
            assert!(!phone.names(DIR).await.unwrap().contains("x.jpg"));
            reads_of(DIR);
            {
                let _quiet = phone.quiet();
                std::fs::write(phone_dir.root.join("phone/Pictures/x.jpg"), "theirs").unwrap();
            }
            (phone.still_free(&format!("{DIR}x.jpg")).await, phone.still_free(&format!("{DIR}y.jpg")).await)
        });
        let reads = reads_of(DIR);
        drop((phone, rt));
        assert_eq!(found, (Err(("error-exists", "x.jpg".to_string())), Ok(())), "(born in the silence, free)");
        assert_eq!(reads, 1, "folder read again once, not once a file");
    }

    /// #422: the events left off for good (`Quiet::stay`, the phone left at work): the folder is
    /// read again at the next check, then answers from memory for a short while (`still_whole`),
    /// and once that is over it is read again.
    #[test]
    fn i422_events_left_off_read_the_folder_again_once() {
        let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let phone_dir = Virtual::new("i422s", &[("phone/Pictures/a.jpg", "a")]);
        let phone = Phone::new(&phone_dir.serial);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let found = rt.block_on(async {
            assert!(!phone.names(DIR).await.unwrap().contains("x.jpg"));
            reads_of(DIR);
            let quiet = phone.quiet();
            std::fs::write(phone_dir.root.join("phone/Pictures/x.jpg"), "theirs").unwrap();
            quiet.stay();
            let found = (phone.still_free(&format!("{DIR}x.jpg")).await, phone.still_free(&format!("{DIR}y.jpg")).await);
            let reads = reads_of(DIR);
            // Its listing 11 s ago: the phone tells no changes now, the folder is read again.
            phone.read_at.lock().unwrap().get_mut(DIR).unwrap().0 = Instant::now().checked_sub(Duration::from_secs(11)).expect("a clock that old");
            let later = phone.still_free(&format!("{DIR}z.jpg")).await;
            (found, reads, later, reads_of(DIR))
        });
        drop((phone, rt));
        assert_eq!(found.0, (Err(("error-exists", "x.jpg".to_string())), Ok(())), "(born in the silence, free)");
        assert_eq!((found.1, found.2, found.3), (1, Ok(()), 1), "(read again once, then from memory; 11 s later, read again)");
    }

    /// 212C (P2 of 7/12, Redmi Note 9 Pro, then measured on it the same day): a file made on the
    /// phone while a file is being written to it sends no event that comes (4 uploads of 21 MB,
    /// `VIDEO-39.WEBM` made by adb during the second: no event, then or 3 s later; one made after
    /// them: told at once), though a listing shows it. A folder the paste made stayed read whole
    /// for the whole paste, and `video-39.webm` was written over that file (Android takes them for
    /// one). With the events on too, a folder read whole holds for a short while only
    /// (`still_whole`), then it is read again: once, not once a file.
    #[test]
    fn i212c_with_events_on_a_folder_holds_for_a_short_while() {
        let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let phone_dir = Virtual::new("i212c", &[("phone/Download/a.txt", "a")]);
        let phone = Phone::new(&phone_dir.serial);
        let made = "Internal storage/Download/prova-212/";
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (soon, later, reads) = rt.block_on(async {
            // As the paste: the folder made, read whole and empty; the events are on.
            phone.create_dir(made).await.unwrap();
            reads_of(made);
            std::fs::write(phone_dir.root.join("phone/Download/prova-212/VIDEO-39.WEBM"), "x").unwrap();
            let soon = (phone.still_free(&format!("{made}video-38.webm")).await, reads_of(made));
            phone.read_at.lock().unwrap().get_mut(made).unwrap().0 = Instant::now().checked_sub(Duration::from_secs(11)).expect("a clock that old");
            let later = phone.still_free(&format!("{made}video-39.webm")).await;
            (soon, later, (reads_of(made), phone.still_free(&format!("{made}video-40.webm")).await, reads_of(made)))
        });
        drop((phone, rt));
        assert_eq!(soon, (Ok(()), 0), "just made: from memory");
        assert_eq!(later, Err(("error-exists", "video-39.webm".to_string())), "11 s later: read again");
        assert_eq!(reads, (1, Ok(()), 0), "(read once, then from memory again)");
    }

    /// #422, the cost: a paste of 20 files from this computer into a phone folder that tells its
    /// changes (every Android phone) reads that folder as many times as before the fix.
    #[test]
    fn i422_paste_from_the_computer_reads_no_more() {
        let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        let mut files: Vec<(String, String)> = (0..20).map(|i| (format!("pc/p{i:02}.jpg"), format!("photo {i}"))).collect();
        files.push(("phone/Pictures/old.jpg".into(), "old".into()));
        let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (f.as_str(), t.as_str())).collect();
        let phone_dir = Virtual::new("i422c", &files);
        let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(phone_dir.root.join("pc").to_str().unwrap())).unwrap());
        let to = Store::Mtp(std::sync::Arc::new(Phone::new(&phone_dir.serial)));
        let paths = (0..20).map(|i| format!("p{i:02}.jpg")).collect();
        let clip = Clip { op: pc, base: "/".into(), paths, cut: false, text: String::new() };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        reads_of(DIR);
        let r = rt.block_on(run(&clip, &to, &format!("mtp://{}/", phone_dir.serial), DIR, &std::collections::HashMap::new(), &Progress::default())).1;
        let reads = reads_of(DIR);
        drop((clip, to, rt));
        let copied = (0..20).filter(|i| std::fs::read_to_string(phone_dir.root.join(format!("phone/Pictures/p{i:02}.jpg"))).ok() == Some(format!("photo {i}"))).count();
        assert_eq!((r, copied), (Ok(()), 20));
        // As before the fix (6/12/2026): once, for its names (`Names::read`), then from memory.
        assert_eq!(reads, 1, "folder reads during the paste");
    }
}
