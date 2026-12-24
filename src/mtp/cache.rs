//! What a phone remembers of its folders: path → handle (`Phone::handles`, folders end in "/")
//! and the folders whose every child is there (`Phone::complete`). Plain functions over the map
//! and the set, without the phone, so that they can be tested.

use std::collections::{HashMap, HashSet};

use mtp_rs::mtp::ObjectHandle;

use crate::source;

pub(super) type Handles = HashMap<String, ObjectHandle>;

#[cfg(test)]
thread_local! {
    /// Folders of a phone listed whole (`Phone::kinds`) on this thread.
    pub(super) static LISTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Folders of a phone asked for their objects on this thread, in order (`read`).
    pub(crate) static READ: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The error of every deletion on a phone of this thread, in place of asking it (as a phone
    /// that answers nothing, without its 30 s), and the paths it was asked to delete.
    pub(crate) static REFUSED: std::cell::RefCell<Option<(&'static str, Vec<String>)>> = const { std::cell::RefCell::new(None) };
}

/// The error of `REFUSED`, if set, for the deletion of `path`.
#[cfg(test)]
pub(super) fn delete_refused(path: &str) -> Result<(), source::Error> {
    REFUSED.with(|r| match &mut *r.borrow_mut() {
        Some((id, asked)) => {
            asked.push(path.to_string());
            Err((*id, "made up".to_string()))
        }
        None => Ok(()),
    })
}

/// `dir` about to be asked for its objects (`Phone::kinds`, `list`, `walk`): kept in `READ` by the
/// tests, which count the folders a copy reads; nothing outside them.
pub(super) fn read(_dir: &str) {
    #[cfg(test)]
    READ.with(|r| r.borrow_mut().push(_dir.to_string()));
}

/// The path of `name` in `dir`.
pub(super) fn child(dir: &str, name: &str, folder: bool) -> String {
    format!("{dir}{name}{}", if folder { "/" } else { "" })
}

/// Is there an item in `dir` named `name`, capitals and small letters alike?
pub(super) fn same_name(handles: &Handles, dir: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    handles.keys().any(|p| p.starts_with(dir) && source::parent(p) == dir && source::name(p).to_lowercase() == name)
}

/// `path` deleted, moved or renamed: forgotten, a folder with the paths below it. A file only
/// by its exact path: "a.jpg.xmp" starts with "a.jpg" and is still there (audit 2.12). What was forgotten.
pub(super) fn forget(handles: &mut Handles, path: &str) -> Vec<(String, ObjectHandle)> {
    handles.extract_if(|p, _| if path.ends_with('/') { p.starts_with(path) } else { p == path }).collect()
}

/// `path` deleted, moved or renamed: a folder and the folders below it are no longer read whole.
/// One may come back under that name (renamed back, restored from the trash) with its files,
/// which `forget` took away (MC). A file changes nothing here.
pub(super) fn unread(complete: &mut HashSet<String>, path: &str) {
    if path.ends_with('/') {
        complete.retain(|d| !d.starts_with(path));
    }
}

/// The children of `dir` remembered before they are read again whole (`Phone::names`).
pub(super) fn forget_children(handles: &mut Handles, dir: &str) {
    handles.retain(|p, _| !(p.starts_with(dir) && source::parent(p) == dir));
}

/// The children of `dir` a listing found (`Phone::list`): they take the place of those
/// remembered, which may be gone meanwhile.
pub(super) fn listed(handles: &mut Handles, dir: &str, entries: Vec<(String, ObjectHandle)>) {
    forget_children(handles, dir);
    handles.extend(entries);
}

/// An object someone else added on the phone: its folder may have a new name. The event has
/// only the handle, which no listing has seen yet, so no folder stays read whole; the next
/// `Phone::taken` lists its folder once.
pub(super) fn added(complete: &mut HashSet<String>) {
    complete.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder read whole: its files, a sidecar next to one, a subfolder with a file in it.
    fn camera() -> Handles {
        ["S/DCIM/", "S/DCIM/a.jpg", "S/DCIM/a.jpg.xmp", "S/DCIM/b.jpg", "S/DCIM/old/", "S/DCIM/old/c.jpg"]
            .iter()
            .enumerate()
            .map(|(i, p)| (p.to_string(), ObjectHandle(i as u64 + 1)))
            .collect()
    }

    fn paths(handles: &Handles) -> Vec<&str> {
        let mut p: Vec<&str> = handles.keys().map(String::as_str).collect();
        p.sort();
        p
    }

    /// Audit 2.12: deleting, moving or renaming "a.jpg" forgot "a.jpg.xmp" too, which is still
    /// on the phone; its folder stayed read whole, so the name was then taken for free.
    #[test]
    fn a_file_forgets_only_itself() {
        let mut handles = camera();
        forget(&mut handles, "S/DCIM/a.jpg");
        assert_eq!(paths(&handles), ["S/DCIM/", "S/DCIM/a.jpg.xmp", "S/DCIM/b.jpg", "S/DCIM/old/", "S/DCIM/old/c.jpg"]);
    }

    #[test]
    fn a_folder_forgets_what_is_below_it() {
        let mut handles = camera();
        forget(&mut handles, "S/DCIM/old/");
        assert_eq!(paths(&handles), ["S/DCIM/", "S/DCIM/a.jpg", "S/DCIM/a.jpg.xmp", "S/DCIM/b.jpg"]);
    }

    /// Audit 2.12: a listing added the children it found and kept the ones gone meanwhile (deleted
    /// on the phone, say): the name stayed taken in a folder read whole.
    #[test]
    fn a_listing_replaces_the_children_of_its_folder() {
        let mut handles = camera();
        let found = vec![("S/DCIM/a.jpg".to_string(), ObjectHandle(2)), ("S/DCIM/d.jpg".to_string(), ObjectHandle(9)), ("S/DCIM/old/".to_string(), ObjectHandle(5))];
        listed(&mut handles, "S/DCIM/", found);
        // What is below a subfolder is not a child of the folder listed: it stays.
        assert_eq!(paths(&handles), ["S/DCIM/", "S/DCIM/a.jpg", "S/DCIM/d.jpg", "S/DCIM/old/", "S/DCIM/old/c.jpg"]);
        assert_eq!(handles["S/DCIM/d.jpg"], ObjectHandle(9));
    }

    /// Audit 2.12: a photo taken on the phone left its folder read whole, so its name was taken
    /// for free by a copy. The event does not say the folder: none stays read whole.
    #[test]
    fn an_added_object_leaves_no_folder_read_whole() {
        let mut complete = HashSet::from(["S/DCIM/".to_string(), "S/Pictures/".to_string()]);
        added(&mut complete);
        assert!(complete.is_empty());
    }

    /// Audit 2.31: a name taken in a folder is one of its own items, a file or a folder, whatever
    /// the capitals; not a name further down, nor one that only begins the same.
    #[test]
    fn a_name_taken_only_by_an_item_of_the_folder() {
        let handles = camera();
        for taken in ["a.jpg", "A.JPG", "a.jpg.XMP", "old", "OLD"] {
            assert!(same_name(&handles, "S/DCIM/", taken), "{taken} is in the folder");
        }
        for free in ["a", "c.jpg", "DCIM", "old.jpg"] {
            assert!(!same_name(&handles, "S/DCIM/", free), "{free} is not in the folder");
        }
        assert!(same_name(&handles, "S/", "dcim") && !same_name(&handles, "S/", "a.jpg"));
    }

    /// MC: a folder gone is no longer read whole, nor the folders below it; a folder whose name
    /// only starts the same stays, and a file changes nothing.
    #[test]
    fn a_folder_gone_is_no_longer_read_whole() {
        let read = || HashSet::from(["S/A/", "S/A/sub/", "S/AB/", "S/"].map(String::from));
        let mut complete = read();
        unread(&mut complete, "S/A/");
        let mut left: Vec<_> = complete.iter().map(String::as_str).collect();
        left.sort();
        assert_eq!(left, ["S/", "S/AB/"]);
        let mut complete = read();
        unread(&mut complete, "S/A");
        assert_eq!(complete, read(), "a file named like the folder");
    }

    /// MC (audit 17/11, 2.31): a folder read whole that went away (renamed, moved, deleted) stayed
    /// read whole under its old name, with nothing in it. A folder back under that name (renamed
    /// back, restored from the trash, another one renamed to it) then had none of its files:
    /// `taken` said "not there" without reading it, a file of the same name could be made again
    /// next to it. On mtp-rs's virtual phone, made of folders of this computer.
    #[test]
    fn mc_a_folder_back_under_its_old_name_is_read_again() {
        let _one = crate::mtp::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        use super::super::Phone;
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let root = std::env::temp_dir().join(format!("eyecansee-mc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (file, text) in [("X/A/x.jpg", "x"), ("X/A/sub/y.jpg", "y"), ("X/C/z.jpg", "z")] {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), text).unwrap();
        }
        std::fs::create_dir_all(root.join("X/T")).unwrap();
        let serial = format!("eyecansee-test-mc-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let phone = Phone::new(&serial);
        let (x, a) = ("Internal storage/X/", "Internal storage/X/A/");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let found = rt.block_on(async {
            let there = || async { (phone.exists(&format!("{a}x.jpg")).await, phone.exists(&format!("{a}sub/y.jpg")).await) };
            // Both folders read whole: their files are there.
            let first = there().await;
            phone.rename(a, "B").await.unwrap();
            phone.rename(&format!("{x}B/"), "A").await.unwrap();
            let renamed = there().await;
            phone.move_into(a, &format!("{x}T/"), "A").await.unwrap();
            phone.move_into(&format!("{x}T/A/"), x, "A").await.unwrap();
            let moved = there().await;
            phone.delete(a).await.unwrap();
            phone.rename(&format!("{x}C/"), "A").await.unwrap();
            let other = phone.exists(&format!("{a}z.jpg")).await;
            (first, renamed, moved, other)
        });
        drop(phone);
        drop(rt);
        unregister_virtual_device(device.location_id);
        let on_disk = (root.join("X/A/z.jpg").is_file(), root.join("X/A/x.jpg").exists());
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(on_disk, (true, false), "the folder C now named A, the first A deleted");
        assert_eq!(found, ((true, true), (true, true), (true, true), true), "(first read, renamed back, moved back, another one renamed to it)");
    }
}
