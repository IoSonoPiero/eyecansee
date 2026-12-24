//! A name a hidden item has already (#459), on a server whose listings leave out the names that
//! begin with a dot (vsftpd as installed, `force_dot_files` off). The app took such a name for
//! free, and RNTO replaced the file there without a word: by a rename, a restore from the trash, a
//! cut pasted within the server, a save over a file whose earlier original was left aside. The
//! server is asked for the name itself now. Server: `fake.rs`, the files made up; the same on a real
//! vsftpd: `hidden_live.rs`.

use super::names_told::{VSFTPD, server};
use super::{fake, names_on};
use crate::source::{Conflict, Deletion, Store};
use crate::transfer::{Clip, Progress};

fn start() -> (tokio::runtime::Runtime, Store, std::sync::Arc<fake::Seen>) {
    let (s, seen) = server(VSFTPD);
    (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s), seen)
}

/// Rename of a file: "already exists", the hidden file and the file renamed as they were.
#[test]
fn a_file_renamed_to_a_hidden_name() {
    let (rt, op, seen) = start();
    let r = rt.block_on(crate::sidecar_follow::rename(&op, "hname/x.jpg", ".x.jpg"));
    assert!(!seen.deleted("hname", ".x.jpg"), "the hidden file replaced: {r:?}");
    assert_eq!(r, Err(("error-exists", "hname/.x.jpg".to_string())));
    assert_eq!(names_on(&seen, "hname"), [".x.jpg", "x.jpg"]);
}

/// Rename of a folder to the name of a hidden folder: the server refuses it by itself, and the app
/// said "not found"; "already exists" now.
#[test]
fn a_folder_renamed_to_a_hidden_name() {
    let (rt, op, seen) = start();
    let r = rt.block_on(crate::sidecar_follow::rename(&op, "hname-dir/d/", ".album"));
    assert_eq!(r, Err(("error-exists", "hname-dir/.album/".to_string())));
    assert_eq!(names_on(&seen, "hname-dir"), [".album", "d"]);
}

/// Restore from the trash: the app asks. Keep both goes on to a name that is free of hidden files
/// too; Replace replaces the hidden file, as asked.
#[test]
fn restored_to_a_hidden_name() {
    let trashed = "hname-bin/.EyeCanSee-trash/.x.jpg";
    let (rt, op, seen) = start();
    let restore = |op: &Store, conflict| rt.block_on(crate::sidecar_follow::restore(op, trashed, conflict, &mut Default::default()));
    let r = restore(&op, Conflict::Ask);
    assert!(!seen.deleted("hname-bin", ".x.jpg"), "the hidden file replaced: {r:?}");
    assert_eq!(r, Err(("error-exists", ".x.jpg".to_string())));
    assert_eq!(restore(&op, Conflict::KeepBoth), Ok("hname-bin/.x (3).jpg".to_string()));
    assert!(!seen.deleted("hname-bin", ".x.jpg") && !seen.deleted("hname-bin", ".x (2).jpg"), "a hidden file replaced");
    let (_, op, seen) = start();
    assert_eq!(restore(&op, Conflict::Replace), Ok("hname-bin/.x.jpg".to_string()));
    assert!(seen.deleted("hname-bin", ".x.jpg") && !seen.deleted("hname-bin/.EyeCanSee-trash", ".x.jpg"));
}

/// Cut and Paste within the server: nothing is asked (no listing shows the name), then the paste
/// stops with "already exists", as one from this computer; both files stay.
#[test]
fn a_cut_pasted_on_a_hidden_name() {
    let (rt, op, seen) = start();
    let base = "ftp://test-hidden-names/";
    let clip = Clip { op: op.clone(), base: base.into(), paths: vec!["hname-from/.x.jpg".into()], cut: true, text: String::new() };
    let (gone, r) = rt.block_on(crate::transfer::run(&clip, &op, base, "hname/", &Default::default(), &Progress::default()));
    assert!(!seen.deleted("hname", ".x.jpg"), "the hidden file replaced: {r:?}");
    assert_eq!((r, gone), (Err(("error-exists", ".x.jpg".to_string())), Vec::new()));
    assert_eq!(names_on(&seen, "hname-from"), [".x.jpg"], "the original gone");
}

/// Save over a file whose earlier original a save cut short left aside, under the hidden name each
/// save of that file uses: that original goes to the folder's trash, as where listings show it,
/// and the save goes on.
#[test]
fn a_save_where_an_earlier_original_was_left_aside() {
    let (rt, op, seen) = start();
    let r = rt.block_on(crate::replace::replace(&op, "hname-save/a.jpg", b"saved".to_vec(), Deletion::TrashFolder));
    assert!(!seen.deleted("hname-save", ".a.jpg.eyecansee-old"), "the earlier original replaced: {r:?}");
    assert_eq!(r, Ok(()));
    let read = |n: &str| rt.block_on(op.read(&format!("hname-save/{n}"))).unwrap();
    assert_eq!(read("a.jpg"), b"saved");
    assert_eq!(read(".EyeCanSee-trash/a.jpg"), fake::ELSE, "the earlier original");
    assert_eq!(read(".EyeCanSee-trash/a (2).jpg"), b"not a jpeg", "the original");
}

/// A paste with Replace where an earlier paste, cut short, left the file it replaced aside: that
/// one is deleted, as where listings show it, and nothing stays aside.
#[test]
fn aside_where_an_earlier_one_was_left() {
    let (rt, op, seen) = start();
    let r = rt.block_on(crate::replace::aside(&op, "hname-save/a.jpg", "hname-save/.a.jpg.eyecansee-old"));
    assert_eq!(r, Ok(true));
    assert!(seen.deleted("hname-save", ".a.jpg.eyecansee-old") && !seen.deleted("hname-save", "a.jpg"));
}
