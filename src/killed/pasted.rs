//! Copy, Move and Restore killed halfway: `transfer::run`, as a paste or a drop does it.

use std::path::Path;

use super::{BIG, Op, put, store};
use crate::replaced::Replaced;
use crate::source::Deletion;
use crate::transfer::{Choice, Clip, Progress, run};

/// A photo with its sidecar, a folder with a photo, a small file and a folder below.
const FROM: &[(&str, u8, usize)] = &[("a/x.jpg", 1, BIG), ("a/x.jpg.xmp", 2, 700), ("a/f/y.jpg", 3, BIG), ("a/f/z.txt", 4, 50), ("a/f/g/w.jpg", 5, 90_000)];
/// What is there already with the same names.
const THERE: &[(&str, u8, usize)] = &[("b/x.jpg", 11, 1_200_000), ("b/x.jpg.xmp", 12, 600), ("b/f/y.jpg", 13, 80_000), ("b/f/mine.jpg", 14, 40_000)];

fn free(dir: &Path) {
    put(dir, FROM);
    std::fs::create_dir_all(dir.join("b")).unwrap();
}

fn taken(dir: &Path) {
    put(dir, FROM);
    put(dir, THERE);
}

/// `a/x.jpg` with its sidecar and `a/f/` pasted into `b/`, over what is there, which goes as
/// `replaced` says. `far`: as from another device, never renamed.
fn paste(dir: &Path, cut: bool, far: bool, replaced: Replaced) {
    let to = store(dir);
    let paths = ["a/x.jpg", "a/f/"].map(str::to_string).to_vec();
    let choices = paths.iter().map(|p| (p.clone(), Choice::Replace)).collect();
    let clip = Clip { op: store(dir), base: if far { "far:" } else { "/" }.into(), paths, cut, text: String::new() };
    let p = Progress { replaced, ..Default::default() };
    let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(Box::pin(run(&clip, &to, "/", "b/", &choices, &p)));
    r.unwrap();
}

#[test]
fn copy() {
    Op::new("killed::pasted::copy", free, |dir| paste(dir, false, false, Replaced::Deleted)).killed_at_each_moment();
}

#[test]
fn copy_over_files_that_go_to_the_trash_folder() {
    Op::new("killed::pasted::copy_over_files_that_go_to_the_trash_folder", taken, |dir| paste(dir, false, false, Replaced::Into(Deletion::TrashFolder))).killed_at_each_moment();
}

/// Not on Windows nor macOS, where it would be the trash of the user.
#[cfg(target_os = "linux")]
#[test]
fn copy_over_files_that_go_to_the_system_trash() {
    Op::new("killed::pasted::copy_over_files_that_go_to_the_system_trash", taken, |dir| paste(dir, false, false, Replaced::Into(Deletion::SystemTrash))).killed_at_each_moment();
}

#[test]
fn copy_over_files_deleted_for_good() {
    Op::new("killed::pasted::copy_over_files_deleted_for_good", taken, |dir| paste(dir, false, false, Replaced::Deleted)).killed_at_each_moment();
}

#[test]
fn move_on_the_same_disk() {
    Op::new("killed::pasted::move_on_the_same_disk", free, |dir| paste(dir, true, false, Replaced::Deleted)).killed_at_each_moment();
}

#[test]
fn move_on_the_same_disk_over_files() {
    Op::new("killed::pasted::move_on_the_same_disk_over_files", taken, |dir| paste(dir, true, false, Replaced::Into(Deletion::TrashFolder))).killed_at_each_moment();
}

/// The originals are deleted only once their copies are whole and on the disk.
#[test]
fn move_from_another_device() {
    Op::new("killed::pasted::move_from_another_device", free, |dir| paste(dir, true, true, Replaced::Deleted)).killed_at_each_moment();
}

#[test]
fn move_from_another_device_over_files() {
    Op::new("killed::pasted::move_from_another_device_over_files", taken, |dir| paste(dir, true, true, Replaced::Into(Deletion::TrashFolder))).killed_at_each_moment();
}

/// WINRIN: a file of the folder moved is open elsewhere as the folder, named `at`, is renamed:
/// Windows refuses. Closed at the first refusal, the move is done and leaves nothing hidden.
#[cfg(windows)]
fn moved_with_a_file_open(test: &str, at: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    if crate::audit_family_1::own_folder(test) {
        return;
    }
    let dir = crate::audit_family_1::guard().join("work");
    taken(&dir);
    let folder = store(&dir).local_file(at).unwrap();
    let (open, refused) = (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
    let (held, was) = (open.clone(), refused.clone());
    crate::source::arrived::LATE.lock().unwrap().push((folder.join("refused"), Box::new(move || {
        held.lock().unwrap().take();
        was.store(true, Ordering::Relaxed);
    })));
    // Opened once, as soon as the folder has that name.
    let (file, mut done) = (folder.join("y.jpg"), false);
    crate::aside_back::tests::at_each_step(Some(Box::new(move || {
        if !done && let Ok(f) = std::fs::File::open(&file) {
            *open.lock().unwrap() = Some(f);
            done = true;
        }
    })));
    paste(&dir, true, true, Replaced::Into(Deletion::TrashFolder));
    crate::aside_back::tests::at_each_step(None);
    assert!(refused.load(Ordering::Relaxed), "Windows let a folder with a file open be renamed: nothing was tried here");
    let now = super::tree(&dir);
    assert!(!now.keys().any(|p| super::hidden(p)), "left hidden: {:?}", now.keys());
    assert!(!now.keys().any(|p| p.starts_with("a/") && p != "a/"), "not moved: {:?}", now.keys());
    for (path, seed, len) in FROM {
        assert!(now.get(&path.replacen('a', "b", 1)) == Some(&super::made_up(*seed, *len)), "{path} did not arrive whole: {:?}", now.keys());
    }
}

#[cfg(windows)]
#[test]
fn winrin_a_folder_refused_as_it_steps_aside() {
    moved_with_a_file_open("killed::pasted::winrin_a_folder_refused_as_it_steps_aside", "a/f/");
}

#[cfg(windows)]
#[test]
fn winrin_a_folder_refused_as_it_gets_its_name_back() {
    moved_with_a_file_open("killed::pasted::winrin_a_folder_refused_as_it_gets_its_name_back", "a/.f.eyecansee-moving/");
}
