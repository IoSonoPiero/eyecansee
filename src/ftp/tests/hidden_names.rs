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
    let r = rt.block_on(crate::replace::aside(&op, "hname-again/a.jpg", "hname-again/.a.jpg.eyecansee-aside"));
    assert_eq!(r, Ok(true));
    assert_eq!(names_on(&seen, "hname-again"), [".a.jpg.eyecansee-aside", "a (2).jpg"], "nothing deleted (D328)");
    assert_eq!(rt.block_on(op.read("hname-again/a (2).jpg")).unwrap(), fake::ELSE);
}

/// The files a listing of `dir` shows, as the grid reads it: `Store::recover` runs before.
fn shown(rt: &tokio::runtime::Runtime, op: &Store, dir: &str) -> Vec<String> {
    rt.block_on(op.list(dir)).unwrap().files.iter().map(|f| crate::source::name(&f.path).to_string()).collect()
}

/// The answer of the server lost as a save puts the original aside: the rename was made, and is
/// known to be (24/12, `ftp/lost.rs`), so the save goes on: the new file under the image's name,
/// nothing left hidden. (Before, the save failed there and the original got its name back.) The
/// original deleted for good: this server makes no folder, a trash neither.
#[test]
fn a_save_whose_answer_was_lost_goes_on() {
    let (rt, op, seen) = start();
    let r = rt.block_on(crate::replace::replace(&op, "hname-lost/a.jpg", b"saved".to_vec(), Deletion::Permanent));
    assert_eq!(r, Ok(()));
    assert_eq!(rt.block_on(op.read("hname-lost/a.jpg")).unwrap(), b"saved");
    let hidden: Vec<String> = names_on(&seen, "hname-lost").into_iter().filter(|n| n.contains(".eyecansee-")).collect();
    assert!(hidden.is_empty(), "left hidden: {hidden:?}");
}

/// A save that fails once the original is aside: the original, looked for among the names of the
/// folder (`replace::undo`), was taken for never put aside where the listing leaves hidden names
/// out, and stayed hidden: no file under the image's name. It gets its name back.
#[test]
fn a_save_undone_gives_the_name_back() {
    let (rt, op, seen) = start();
    let (path, old) = ("hname-undo/a.jpg", "hname-undo/.a.jpg.eyecansee-old");
    assert_eq!(rt.block_on(crate::replace::aside(&op, path, old)), Ok(true));
    assert_eq!(names_on(&seen, "hname-undo"), [".a.jpg.eyecansee-old"]);
    rt.block_on(crate::replace::undo(&op, path, "hname-undo/.a.jpg.eyecansee-new", old));
    assert_eq!(names_on(&seen, "hname-undo"), ["a.jpg"], "the original left hidden");
    assert_eq!(rt.block_on(op.read(path)).unwrap(), b"not a jpeg");
}

/// The server gone halfway through a save, the original aside: nothing can be put back then. Once
/// the server is back, the next listing of the folder by this process, which does not show the
/// original, asks for it and gives it its name back; it stayed hidden for good.
#[test]
fn a_save_cut_short_gives_the_name_back_at_the_next_listing() {
    let (rt, op, seen) = start();
    let r = rt.block_on(crate::replace::replace(&op, "hname-gone/a.jpg", b"saved".to_vec(), Deletion::TrashFolder));
    assert!(r.is_err(), "{r:?}");
    assert_eq!(names_on(&seen, "hname-gone"), [".a.jpg.eyecansee-old"]);
    seen.gone.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(shown(&rt, &op, "hname-gone/"), ["a.jpg"], "still hidden");
    assert_eq!(names_on(&seen, "hname-gone"), ["a.jpg"]);
}

/// The same for the file a cut pasted with Replace puts aside, the server gone before the other
/// file takes its name.
#[test]
fn a_replace_cut_short_gives_the_name_back_at_the_next_listing() {
    let (rt, op, seen) = start();
    let base = "ftp://test-hidden-names/";
    let clip = Clip { op: op.clone(), base: base.into(), paths: vec!["hname/x.jpg".into()], cut: true, text: String::new() };
    let replace = [("hname/x.jpg".to_string(), crate::transfer::Choice::Replace)].into();
    let (gone, r) = rt.block_on(crate::transfer::run(&clip, &op, base, "hname-aside/", &replace, &Progress::default()));
    assert!(r.is_err() && gone.is_empty(), "{r:?}, {gone:?}");
    assert_eq!(names_on(&seen, "hname-aside"), [".x.jpg.eyecansee-aside"]);
    seen.gone.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(shown(&rt, &op, "hname-aside/"), ["x.jpg"], "still hidden");
    assert!(!seen.deleted("hname-aside", "x.jpg"));
}

/// FTPDUEVOLTE: a folder a window that is no more left aside, asked for by name on a server that does not
/// refuse the size of a folder (here it knows no SIZE): told once, as a folder, and not as a file too.
#[test]
fn a_hidden_folder_asked_by_name_is_told_once() {
    let (rt, op, _seen) = start();
    let Store::Ftp(server) = &op else { unreachable!() };
    assert_eq!(rt.block_on(op.rename("nosize/two/", ".two.eyecansee-moving")), Ok("nosize/.two.eyecansee-moving/".to_string()));
    crate::trash::ask_by_name(&server.place(), "nosize/.two.eyecansee-moving");
    let there = rt.block_on(op.unlisted_aside("nosize/", &[]));
    assert_eq!(there.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["nosize/.two.eyecansee-moving/"]);
}
