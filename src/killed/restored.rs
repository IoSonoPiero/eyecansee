//! What Undo brings back from the trash of the system killed halfway. Not on Windows nor macOS, where it
//! would be the trash of the user.

use std::path::Path;
use std::sync::Arc;

use super::{BIG, Op, put, store};
use crate::file_undo::{Entry, Record, Undoing, stamp, undo};
use crate::replaced::{Away, OTHER_DISK, Trash, as_kept, bring_back, now, put_away};
use crate::source::Deletion;

/// A photo moved over another one, which went to the trash with a folder.
fn replaced(dir: &Path) {
    put(dir, &[("b/x.jpg", 11, BIG), ("b/f/y.jpg", 12, BIG), ("b/f/g/w.jpg", 13, 90_000)]);
    for item in ["b/x.jpg", "b/f"] {
        put_away(&dir.join(item), Deletion::SystemTrash).unwrap();
    }
    put(dir, &[("b/x.jpg", 1, 900_000)]);
    std::fs::create_dir_all(dir.join("a")).unwrap();
}

/// The move undone, the photo it replaced back; then the folder.
fn undone(dir: &Path) {
    let away = |item: &str, size: usize| Away::System { place: as_kept(&dir.join(item)), size: size as u64, from: 0, to: now() };
    let (from, to) = ("a/x.jpg".to_string(), "b/x.jpg".to_string());
    let entry = Entry { from: dir.join(&from), to: dir.join(&to), stamp: stamp(&dir.join(&to)), to_path: to, from_path: from, replaced: Some(away("b/x.jpg", BIG)), original: None };
    let rec = Record { cut: true, saved: false, to: store(dir), to_base: "/".into(), from_base: "/".into(), entries: vec![entry] };
    let report = tokio::runtime::Runtime::new().unwrap().block_on(undo(rec, None, Arc::new(Undoing::default())));
    assert_eq!((report.done, report.left), (1, Vec::new()));
    let folder = away("b/f", 0);
    assert_eq!(bring_back(&folder, &Trash::read(std::iter::once(&folder))), Ok(()));
}

#[test]
fn undo_with_a_file_replaced() {
    Op::new("killed::restored::undo_with_a_file_replaced", replaced, undone).killed_at_each_moment();
}

/// The trash on another disk: copied from there.
#[test]
fn undo_with_a_file_replaced_from_another_disk() {
    let work = |dir: &Path| {
        OTHER_DISK.store(true, std::sync::atomic::Ordering::Relaxed);
        undone(dir);
    };
    Op::new("killed::restored::undo_with_a_file_replaced_from_another_disk", replaced, work).killed_at_each_moment();
}
