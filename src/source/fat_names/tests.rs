//! What each command writes to a FAT disk, in order (D460). The disk is a folder the test calls so
//! (`crypt::pretend`), so the size it would keep is not seen here: `live` does, on an image.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::{create_dirs, steps};
use crate::replaced::Replaced;
use crate::source::{Conflict, Deletion, Error, Store, TRASH_DIR};
use crate::transfer::{Choice, Clip, Progress, run};

struct Stick {
    dir: PathBuf,
    op: Store,
    rt: tokio::runtime::Runtime,
}

/// "pc/", and "stick/", a FAT disk that is pulled out, with photos made up.
fn stick(what: &str) -> Stick {
    let s = on(what, "vfat");
    crate::stick::pretend::plug(&s.dir.join("stick"));
    s
}

/// The same, "stick/" being an internal disk of `kind`.
fn on(what: &str, kind: &'static str) -> Stick {
    let dir = std::env::temp_dir().join(format!("eyecansee-fat-names-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["pc", "stick/a/sub", "stick/b"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let dir = dir.canonicalize().unwrap();
    for f in ["pc/new.jpg", "stick/a/x.jpg", "stick/a/sub/y.jpg", "stick/b/there.jpg"] {
        std::fs::write(dir.join(f), f).unwrap();
    }
    crate::crypt::pretend::mount(&dir.join("stick"), kind);
    steps::watch(&dir);
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    Stick { dir, op, rt: tokio::runtime::Runtime::new().unwrap() }
}

impl Stick {
    /// `path` pasted into `to`; `same`: on the same disk, so that a move is a rename.
    fn paste(&self, path: &str, to: &str, cut: bool, same: bool) -> (Vec<String>, Result<(), Error>, Progress) {
        let clip = Clip { op: self.op.clone(), base: "made up".into(), paths: vec![path.into()], cut, text: String::new() };
        let choices = HashMap::from([(path.to_string(), Choice::Replace)]);
        let p = Progress { replaced: Replaced::Into(Deletion::TrashFolder), ..Default::default() };
        let (gone, r) = self.rt.block_on(run(&clip, &self.op, if same { "made up" } else { "another, made up" }, to, &choices, &p));
        (gone, r, p)
    }

    fn steps(&self) -> Vec<String> {
        steps::taken(&self.dir)
    }

    fn holds(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(path)).ok()
    }
}

impl Drop for Stick {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The writer of an empty file has made nothing by the time it closes it: there is no size to give it, and that is no error.
#[test]
fn an_empty_file_is_not_there_before_it_is_closed() {
    let s = stick("empty-file");
    s.rt.block_on(super::table_before_close(s.dir.join("stick/b/none.jpg"), 0)).unwrap();
    assert_eq!((s.steps(), s.holds("stick/b/none.jpg")), (vec!["folder stick/b".to_string()], None));
}

/// A copy and a move from another disk: the clusters of the new file (`table_first`), the file, then its folder, then only for
/// the move the original goes.
#[test]
fn a_paste_writes_the_file_after_its_name() {
    let s = stick("paste");
    let new = ["folder stick/b", "renamed stick/b/new.jpg", "item stick/b/new.jpg", "folder stick/b"];
    s.paste("pc/new.jpg", "stick/b/", false, false).1.unwrap();
    assert_eq!(s.steps(), new, "copy");
    std::fs::remove_file(s.dir.join("stick/b/new.jpg")).unwrap();
    assert_eq!(s.paste("pc/new.jpg", "stick/b/", true, false).0, ["pc/new.jpg"]);
    assert_eq!(s.steps(), [&new[..], &["deleted pc/new.jpg"]].concat(), "cut");
}

/// Over a file there, which goes to the trash folder: written there before the new one takes its name.
#[test]
fn a_paste_over_a_file_writes_both() {
    let s = stick("over");
    std::fs::rename(s.dir.join("pc/new.jpg"), s.dir.join("pc/there.jpg")).unwrap();
    s.paste("pc/there.jpg", "stick/b/", true, false).1.unwrap();
    let steps = s.steps();
    let held = format!("item stick/b/{TRASH_DIR}/");
    let at = |what: &str| steps.iter().position(|s| s.starts_with(what)).unwrap_or_else(|| panic!("no {what:?} in {steps:?}"));
    assert!(at(&held) < at("renamed stick/b/there.jpg") && at("renamed stick/b/there.jpg") < at("item stick/b/there.jpg"), "{steps:?}");
    assert_eq!(steps.last().unwrap(), "deleted pc/there.jpg", "{steps:?}");
}

/// A move on the same disk, a file and a folder whole: the item, the folder it is in now, the one it left.
#[test]
fn a_move_on_the_disk_writes_the_item_and_both_folders() {
    let s = stick("move");
    for (path, to) in [("stick/a/x.jpg", "stick/b/x.jpg"), ("stick/a/sub/", "stick/b/sub")] {
        assert_eq!(s.paste(path, "stick/b/", true, true).0, [path]);
        let want = [format!("renamed {to}"), format!("item {to}"), "folder stick/b".into(), "folder stick/a".into()];
        // The end of the paste may write the folder of arrival once more.
        assert_eq!(s.steps()[..4], want, "{path}");
    }
}

/// Rename (that of a group is the same), also of a folder; into the trash folder and back.
#[test]
fn rename_delete_and_restore_write_the_item() {
    let s = stick("rename");
    s.rt.block_on(s.op.rename("stick/a/x.jpg", "z.jpg")).unwrap();
    assert_eq!(s.steps(), ["renamed stick/a/z.jpg", "item stick/a/z.jpg", "folder stick/a"]);
    s.rt.block_on(s.op.rename("stick/a/sub/", "other")).unwrap();
    assert_eq!(s.steps(), ["renamed stick/a/other", "item stick/a/other", "folder stick/a"]);
    s.rt.block_on(s.op.delete("stick/a/z.jpg", Deletion::TrashFolder)).unwrap();
    let held = format!("stick/a/{TRASH_DIR}");
    let steps = s.steps();
    // Before them, the name of the trash folder itself, just made.
    assert_eq!(steps[..4], ["disk stick/a".to_string(), "folder stick/a".into(), format!("table {held}"), "folder stick/a".into()], "{steps:?}");
    assert!(steps.ends_with(&[format!("item {held}/z.jpg"), format!("folder {held}"), "folder stick/a".into()]), "{steps:?}");
    s.rt.block_on(s.op.restore(&format!("{held}/z.jpg"), Conflict::Ask)).unwrap();
    assert_eq!(s.steps()[..4], ["renamed stick/a/z.jpg".to_string(), "item stick/a/z.jpg".into(), "folder stick/a".into(), format!("folder {held}")]);
}

/// What another program writes to the stick right after a rename takes the old name off the disk before the new one is whole
/// there (SPOFAT): by then the item is open already, and nothing but its writing is left to do. A move, a rename, an
/// undo, of a file and of a folder.
#[test]
fn an_item_is_open_before_it_is_renamed() {
    let s = stick("ready");
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    for name in ["stick/b/x.jpg", "stick/b/z.jpg", "stick/a/x.jpg", "stick/b/sub"] {
        let (path, saw) = (s.dir.join(name), seen.clone());
        let open = move || std::fs::read_dir("/proc/self/fd").unwrap().flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|at| at == path));
        steps::then(&s.dir.join(name), "renamed", move || saw.lock().unwrap().push((name, open())));
    }
    s.paste("stick/a/x.jpg", "stick/b/", true, true).1.unwrap();
    s.rt.block_on(s.op.rename("stick/b/x.jpg", "z.jpg")).unwrap();
    assert!(crate::file_undo::back_with(&s.dir.join("stick/a/x.jpg"), &s.dir.join("stick/b/z.jpg"), &Arc::default(), crate::source::rename_free).is_ok());
    s.paste("stick/a/sub/", "stick/b/", true, true).1.unwrap();
    assert_eq!(*seen.lock().unwrap(), ["stick/b/x.jpg", "stick/b/z.jpg", "stick/a/x.jpg", "stick/b/sub"].map(|name| (name, true)));
}

/// Save, the original to the trash folder or for good: the new file is written under the photo's name
/// before the original goes. And a new file: Save as…, a photo converted or resized, a video converted.
#[test]
fn a_save_writes_the_new_file_before_the_original_goes() {
    let s = stick("save");
    for how in [Deletion::TrashFolder, Deletion::Permanent] {
        s.rt.block_on(crate::replace::replace(&s.op, "stick/a/x.jpg", b"saved".to_vec(), how)).unwrap();
        let steps = s.steps();
        let new = steps.iter().position(|s| s == "item stick/a/x.jpg").unwrap_or_else(|| panic!("{how:?}: {steps:?}"));
        assert_eq!((steps[new - 1].as_str(), steps[new + 1].as_str()), ("renamed stick/a/x.jpg", "folder stick/a"), "{how:?}: {steps:?}");
        let gone = if how == Deletion::Permanent { "deleted ".to_string() } else { format!("item stick/a/{TRASH_DIR}/") };
        assert!(steps.iter().position(|s| s.starts_with(&gone)).is_some_and(|at| at > new), "{how:?}: {steps:?}");
    }
    // The clusters of what we write first (`table_first`); FFmpeg writes its file itself.
    let given = |name: &str| [format!("renamed stick/a/{name}"), format!("item stick/a/{name}"), "folder stick/a".into()];
    let new = |name: &str| [&["folder stick/a".to_string()][..], &given(name)].concat();
    s.rt.block_on(crate::replace::write_new(&s.op, "stick/a/as.jpg", b"new".to_vec())).unwrap();
    assert_eq!(s.steps(), new("as.jpg"));
    s.rt.block_on(crate::replace::write_beside(&s.op, "stick/a/small.jpg", b"new".to_vec())).unwrap();
    assert_eq!(s.steps(), new("small.jpg"));
    s.rt.block_on(async {
        let hidden = crate::replace::hold(&s.op, "stick/a/v.mp4").await.unwrap().unwrap();
        std::fs::write(s.dir.join(&hidden), "converted, made up").unwrap();
        crate::replace::give(&s.op, "stick/a/v.mp4", &hidden).await.unwrap();
    });
    assert_eq!(s.steps(), given("v.mp4"));
}

/// Undo of a move from another disk: the folder is copied back to the stick, and all of it is written
/// before what was moved goes.
#[test]
fn an_undo_writes_the_copy_back_before_the_item_goes() {
    let s = stick("undo");
    std::fs::create_dir_all(s.dir.join("pc/sub/in")).unwrap();
    std::fs::write(s.dir.join("pc/sub/in/y.jpg"), "moved, made up").unwrap();
    let (from, to) = (s.dir.join("stick/b/sub"), s.dir.join("pc/sub"));
    let other = |_: &Path, _: &Path| Err(std::io::ErrorKind::CrossesDevices.into());
    let there = s.dir.clone();
    crate::file_undo::BACK.lock().unwrap().push((to.clone(), Box::new(move || steps::note("going", &there.join("pc/sub")).unwrap())));
    crate::file_undo::back_with(&from, &to, &Arc::default(), other).unwrap();
    let steps = s.steps();
    let at = steps.iter().position(|s| s == "renamed stick/b/sub").unwrap();
    // Each new folder whole before its name, and the clusters of the photo before it.
    let (first, steps) = steps.split_at(at);
    assert_eq!((first[0].as_str(), first[1].as_str()), ("table stick/b/(hidden)", "folder stick/b"));
    assert_eq!(first.iter().filter(|s| s.starts_with("table ")).count(), 2, "{first:?}");
    assert_eq!(steps[..2], ["renamed stick/b/sub", "item stick/b/sub"]);
    assert_eq!(steps[2..6], ["folder stick/b/sub", "folder stick/b/sub/in", "folder stick/b", "going pc/sub"], "{steps:?}");
    assert_eq!((s.holds("stick/b/sub/in/y.jpg").as_deref(), to.exists()), (Some("moved, made up"), false));
}

/// Audit 30/12 F30.2: on a disk that is no FAT too, the folder where the item is back is written before the
/// item goes from the other disk; refused, the item stays there whole.
#[test]
fn an_undo_writes_the_folder_on_any_disk() {
    let s = on("undo-any", "ext4");
    let other = |_: &Path, _: &Path| Err(std::io::ErrorKind::CrossesDevices.into());
    let (from, to) = (s.dir.join("stick/b/y.jpg"), s.dir.join("pc/new.jpg"));
    let there = to.clone();
    crate::file_undo::BACK.lock().unwrap().push((to.clone(), Box::new(move || steps::note("going", &there).unwrap())));
    crate::file_undo::back_with(&from, &to, &Arc::default(), other).unwrap();
    assert_eq!(s.steps(), ["folder stick/b", "going pc/new.jpg"]);
    assert_eq!((s.holds("stick/b/y.jpg").as_deref(), to.exists()), (Some("pc/new.jpg"), false));
    steps::never(&s.dir.join("stick/a"), "folder", libc::EIO);
    let (from, to) = (s.dir.join("stick/a/again.jpg"), from);
    let r = crate::file_undo::back_with(&from, &to, &Arc::default(), other);
    assert!(matches!(r, Err(Some(crate::file_undo::Why::Failed(_)))), "{r:?}");
    assert_eq!(s.holds("stick/b/y.jpg").as_deref(), Some("pc/new.jpg"), "gone, its folder not written");
}

/// Encryption: the encrypted file is written under its name before the original is touched.
#[test]
fn an_encrypted_file_is_written_before_the_original_goes() {
    let s = stick("crypt");
    let photo = s.dir.join("stick/a/x.jpg");
    let password = "made up for this test".to_string().into();
    let p = crate::crypt::Progress::default();
    let done = crate::crypt::encrypt(std::slice::from_ref(&photo), &s.dir.join("stick/a/x.jpg.age"), &password, true, &p).unwrap();
    assert_eq!(s.steps()[..4], ["folder stick/a", "renamed stick/a/x.jpg.age", "item stick/a/x.jpg.age", "folder stick/a"]);
    let did = crate::crypt::destroy(done.checked.unwrap(), &p);
    assert_eq!((did.gone.len(), did.left.len(), photo.exists()), (1, 0, false));
    assert_eq!(s.steps().iter().filter(|s| *s == "disk stick/a").count(), 1, "the original not held until its name is off the disk");
}

/// A folder encrypted, its originals destroyed: the disk is written once for all the files, and once for the folders.
#[test]
fn the_originals_of_a_folder_encrypted_go_together() {
    let s = stick("crypt-folder");
    let password = "made up for this test".to_string().into();
    let p = crate::crypt::Progress::default();
    let done = crate::crypt::encrypt(&[s.dir.join("stick/a")], &s.dir.join("stick/a.zip.age"), &password, true, &p).unwrap();
    s.steps();
    let did = crate::crypt::destroy(done.checked.unwrap(), &p);
    assert_eq!((did.gone.len(), did.left.len(), s.dir.join("stick/a").exists()), (2, 0, false));
    let steps = s.steps();
    assert_eq!(steps.iter().filter(|s| s.starts_with("disk ")).count(), 2, "{steps:?}");
    // The hidden name of each, in the file and in the folder, is on the disk before it is written over, and
    // each of the two is written there once (audit 30/12 N05.1).
    let names: Vec<&str> = steps.iter().take_while(|s| !s.starts_with("disk ")).map(|s| s.split(' ').next().unwrap()).filter(|s| ["renamed", "item", "folder"].contains(s)).collect();
    assert_eq!(names, ["renamed", "item", "folder"].repeat(2), "{steps:?}");
}

/// Audit 30/12 K30b.4: a folder decrypted: each new folder whole before its name, the clusters of each file before
/// that of the file, then all the folders again, and only then the name the user sees. The disk failing at any
/// step before that: an error, nothing under that name nor hidden, the encrypted file as it was.
#[test]
fn an_archive_decrypted_is_on_the_disk_before_its_name() {
    let s = stick("unpack");
    std::fs::create_dir_all(s.dir.join("pc/Trip/in")).unwrap();
    for f in ["pc/Trip/c.jpg", "pc/Trip/in/d.jpg"] {
        std::fs::write(s.dir.join(f), f).unwrap();
    }
    let password = "made up for this test".to_string().into();
    let p = crate::crypt::Progress::default();
    let sealed = s.dir.join("stick/a/Trip.zip.age");
    crate::crypt::encrypt(&[s.dir.join("pc/Trip")], &sealed, &password, true, &p).unwrap();
    let before = std::fs::read(&sealed).unwrap();
    let open = || crate::crypt::decrypt(&sealed, &s.dir.join("stick/b"), &password, &p);
    s.steps();
    assert_eq!(open().unwrap().path, s.dir.join("stick/b/Trip"));
    let steps = s.steps();
    let named = steps.iter().position(|s| s == "renamed stick/b/Trip").unwrap_or_else(|| panic!("{steps:?}"));
    // Those in the hidden folder, by the end of their paths.
    let hidden: Vec<&str> = steps[..named].iter().filter_map(|s| Some((s.split_once(' ')?.0, s.split_once(".eyecansee-")?.1.split_once('/').map_or("", |(_, rest)| rest)))).map(|(what, at)| match (what, at) {
        ("table", "") => "table",
        ("table", "Trip") => "table Trip",
        ("table", "Trip/in") => "table in",
        ("folder", "") => "folder",
        ("folder", "Trip") => "folder Trip",
        ("folder", "Trip/in") => "folder in",
        _ => "other",
    }).collect();
    let at = |what: &str| hidden.iter().position(|s| *s == what).unwrap_or_else(|| panic!("no {what:?}: {steps:?}"));
    // Which folder it is in is only known by its end here: "(hidden)" for the first.
    assert!(steps[0] == "table stick/b/(hidden)" && steps[1] == "folder stick/b", "{steps:?}");
    assert!(at("table Trip") < at("table in"), "{steps:?}");
    // Once for the clusters of the file in it, once at the end.
    let in_it = |what: &str| hidden.iter().filter(|s| **s == what).count();
    assert!(in_it("folder in") >= 2 && in_it("folder Trip") >= 3, "{steps:?}");
    assert_eq!((s.holds("stick/b/Trip/c.jpg").as_deref(), s.holds("stick/b/Trip/in/d.jpg").as_deref()), (Some("pc/Trip/c.jpg"), Some("pc/Trip/in/d.jpg")));
    std::fs::remove_dir_all(s.dir.join("stick/b/Trip")).unwrap();
    for (n, step) in steps[..named].iter().enumerate() {
        steps::fail(&s.dir.join("stick/b"), n, false);
        let r = open();
        steps::fail(&s.dir.join("stick/b"), usize::MAX, false);
        let names: Vec<_> = std::fs::read_dir(s.dir.join("stick/b")).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert!(r.is_err() && names == ["there.jpg"], "step {n}, {step}: {r:?}, {names:?}");
        assert!(std::fs::read(&sealed).unwrap() == before);
    }
}

/// The disk refuses to write the file once it has its name: never "done", and the original stays.
#[test]
fn a_file_not_written_is_an_error_and_the_original_stays() {
    let s = stick("refused");
    steps::refuse(&s.dir.join("stick"));
    let (gone, r, p) = s.paste("pc/new.jpg", "stick/b/", true, false);
    assert!(r.as_ref().is_err_and(|e| e.1.contains("os error 5")) && gone.is_empty(), "{r:?} {gone:?}");
    assert_eq!((s.holds("pc/new.jpg").as_deref(), p.files.load(Ordering::Relaxed)), (Some("pc/new.jpg"), 0));
    // On the same disk it has moved already: an error all the same, and nothing is copied after it.
    let (gone, r, _) = s.paste("stick/a/x.jpg", "stick/b/", true, true);
    assert!(r.as_ref().is_err_and(|e| e.1.contains("os error 5")) && gone.is_empty(), "{r:?} {gone:?}");
    assert_eq!(s.holds("stick/b/x.jpg").as_deref(), Some("stick/a/x.jpg"));
    // Encryption: the original is not destroyed, and has its own name.
    let photo = s.dir.join("stick/b/there.jpg");
    let password = "made up for this test".to_string().into();
    let p = crate::crypt::Progress::default();
    assert!(crate::crypt::encrypt(std::slice::from_ref(&photo), &s.dir.join("stick/b/there.jpg.age"), &password, true, &p).is_err());
    let sealed = crate::crypt::encrypt(std::slice::from_ref(&photo), &s.dir.join("pc/there.jpg.age"), &password, true, &p).unwrap();
    let did = crate::crypt::destroy(sealed.checked.unwrap(), &p);
    assert_eq!((did.gone.len(), did.left.len()), (0, 1));
    assert_eq!(s.holds("stick/b/there.jpg").as_deref(), Some("stick/b/there.jpg"));
}

/// A name of which only the capitals change goes through a hidden one: refused there, the item has its
/// own back.
#[test]
fn a_rename_through_a_hidden_name_gives_it_back() {
    let s = stick("step");
    let (from, to) = (s.dir.join("stick/a/x.jpg"), s.dir.join("stick/a/X.jpg"));
    steps::refuse(&s.dir.join("stick/a"));
    assert!(super::super::local::rename_by_step(&from, &to, true).is_err());
    let names: Vec<_> = std::fs::read_dir(s.dir.join("stick/a")).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert!(names.len() == 2 && from.exists(), "{names:?}");
}

/// The capitals alone: the name hidden for a moment is never the one written to the disk (K30.1), and an error gives the
/// item its own back, by way of the hidden one: asked directly, a FAT disk does nothing.
#[test]
fn a_rename_of_the_capitals_is_written_under_the_new_name_alone() {
    let s = stick("capitals");
    let (from, to) = (s.dir.join("stick/a/x.jpg"), s.dir.join("stick/a/X.jpg"));
    let rename = || super::super::local::rename_by_step(&from, &to, true);
    rename().unwrap();
    let all = ["renamed stick/a/X.jpg", "item stick/a/X.jpg", "folder stick/a"];
    assert_eq!(s.steps(), all);
    for (n, on) in [(1, false), (1, true), (2, false), (2, true)] {
        std::fs::rename(&to, &from).unwrap();
        steps::fail(&s.dir, n, on);
        rename().unwrap_err();
        steps::fail(&s.dir, usize::MAX, false);
        let did = s.steps();
        assert_eq!((s.holds("stick/a/x.jpg").as_deref(), std::fs::read_dir(s.dir.join("stick/a")).unwrap().count()), (Some("stick/a/x.jpg"), 2), "{did:?}");
        assert_eq!(did[..n + 2], [&all[..=n], &["renamed stick/a/(hidden)"]].concat(), "{did:?}");
        std::fs::rename(&from, &to).unwrap();
    }
}

/// Save over a file, which goes for good: the clusters of the new one are taken on the disk before its hidden
/// name has them (`table_first`), and it has its own name there before the old one goes.
/// On a disk that does not exchange names, one rename, the old one held until its name is off the disk.
#[test]
fn a_save_over_a_file_exchanges_the_names() {
    let s = stick("exchange");
    let save = |text: &str| s.rt.block_on(crate::replace::write_file(&s.op, "stick/a/x.jpg", text.len() as u64, crate::replace::whole(text.as_bytes().to_vec()), Some(true)));
    save("saved, made up").unwrap();
    assert_eq!(s.steps(), ["folder stick/a", "new stick/a/(hidden)", "swapped stick/a/x.jpg", "item stick/a/x.jpg", "folder stick/a", "item stick/a/(hidden)", "folder stick/a", "removed stick/a/(hidden)", "disk stick/a", "folder stick/a"]);
    let names = || std::fs::read_dir(s.dir.join("stick/a")).unwrap().count();
    assert_eq!((s.holds("stick/a/x.jpg").as_deref(), names()), (Some("saved, made up"), 2));
    // The disk fails at each step, once or from there on: a whole file has the name, the old one while
    // the new one is not surely written, and nothing hidden is left if the disk goes on.
    for (n, on) in (0..10).flat_map(|n| [(n, false), (n, true)]) {
        std::fs::write(s.dir.join("stick/a/x.jpg"), "before").unwrap();
        steps::fail(&s.dir, n, on);
        let r = save("after, made up");
        let (what, now) = (format!("step {n} {on}: {:?}", s.steps()), s.holds("stick/a/x.jpg").unwrap());
        // Not removed (7), and the disk going on: saved all the same.
        assert_eq!(r.is_err(), n != 7 || on, "{what}: {r:?}");
        let mut all: Vec<_> = std::fs::read_dir(s.dir.join("stick/a")).unwrap().map(|f| f.unwrap().path()).filter(|p| p.is_file()).collect();
        all.retain(|p| *p != s.dir.join("stick/a/x.jpg"));
        match (n, on) {
            (0..=2, _) | (3..=6, false) => assert_eq!((now.as_str(), all.len()), ("before", 0), "{what}"),
            // Both are there, whole.
            (3..=6, true) => {
                let mut both = vec![now, std::fs::read_to_string(&all[0]).unwrap()];
                both.sort();
                assert_eq!((both, all.len()), (vec!["after, made up".to_string(), "before".into()], 1), "{what}");
            }
            _ => assert_eq!(now, "after, made up", "{what}"),
        }
        all.iter().for_each(|p| std::fs::remove_file(p).unwrap());
    }
    steps::fail(&s.dir, usize::MAX, false);
    steps::no_swap(&s.dir);
    save("again, made up").unwrap();
    assert_eq!(s.steps(), ["folder stick/a", "new stick/a/(hidden)", "swapped stick/a/x.jpg", "renamed stick/a/x.jpg", "item stick/a/x.jpg", "folder stick/a", "disk stick/a", "folder stick/a"]);
    assert_eq!((s.holds("stick/a/x.jpg").as_deref(), names()), (Some("again, made up"), 2));
}

/// exFAT too, and a disk whose kind is not known; on any other nothing more is written than before, and of a
/// Save over a file the new file alone. The table before the name and the names of the whole disk (D466) only on a
/// disk that is pulled out: on an internal FAT32 or exFAT the names are written, and nothing more.
#[test]
fn only_on_the_disks_that_need_it() {
    let kinds = [("vfat", true), ("exfat", true), ("fuseblk", true), ("ext4", false), ("btrfs", false), ("xfs", false), ("ntfs3", false)];
    for ((kind, writes), out) in kinds.into_iter().flat_map(|k| [(k, false), (k, true)]) {
        let s = on(&format!("{kind}-{out}"), kind);
        if out {
            crate::stick::pretend::plug(&s.dir.join("stick"));
        }
        s.rt.block_on(s.op.rename("stick/a/x.jpg", "z.jpg")).unwrap();
        create_dirs(&s.dir.join("stick/c/d")).unwrap();
        assert_eq!(!s.steps().is_empty(), writes, "{kind}");
        s.rt.block_on(crate::replace::write_file(&s.op, "stick/b/there.jpg", 5, crate::replace::whole(b"saved".to_vec()), Some(true))).unwrap();
        let steps = s.steps();
        let names = ["swapped stick/b/there.jpg", "item stick/b/there.jpg", "folder stick/b", "item stick/b/(hidden)", "folder stick/b", "removed stick/b/(hidden)"];
        let want = match (writes, out) {
            (true, true) => [&["folder stick/b", "new stick/b/(hidden)"][..], &names, &["disk stick/b", "folder stick/b"]].concat(),
            (true, false) => [&["new stick/b/(hidden)"][..], &names, &["folder stick/b"]].concat(),
            (false, _) => vec!["new stick/b/(hidden)"],
        };
        assert_eq!(steps, want, "{kind}, pulled out: {out}");
    }
}

/// Whether the item that had the name `own` is held open by this process, deleted.
fn held_open(own: &str) -> bool {
    let gone = format!("/{own} (deleted)");
    std::fs::read_dir("/proc/self/fd").unwrap().flatten().filter_map(|fd| std::fs::read_link(fd.path()).ok()).any(|at| at.to_string_lossy().ends_with(&gone))
}

/// `names`, each to be held open, deleted, at the first writing of the whole of "stick/" from now on (NOMROT): whether they
/// were, and are let go now.
fn all_held(s: &Stick, names: &'static [&'static str]) -> impl Fn() -> bool {
    let seen = Arc::new(std::sync::Mutex::new(None));
    let saw = seen.clone();
    steps::then(&s.dir.join("stick"), "disk", move || _ = saw.lock().unwrap().get_or_insert_with(|| names.iter().all(|n| held_open(n))));
    move || *seen.lock().unwrap() == Some(true) && !names.iter().any(|n| held_open(n))
}

/// A file and a folder deleted for good from a stick: held open until their names are off the disk, then let go. One that
/// is not there is no error, as before.
#[test]
fn what_is_deleted_for_good_is_held_until_its_name_is_off_the_disk() {
    let s = stick("for-good");
    let held = all_held(&s, &["held-one.jpg"]);
    std::fs::rename(s.dir.join("stick/a/x.jpg"), s.dir.join("stick/a/held-one.jpg")).unwrap();
    let gone = |path: &str| s.rt.block_on(s.op.delete(path, Deletion::Permanent));
    gone("stick/a/held-one.jpg").unwrap();
    assert_eq!(s.steps(), ["deleted stick/a/held-one.jpg", "disk stick/a", "folder stick/a"]);
    assert!(held(), "not held, or not let go");
    gone("stick/a/held-one.jpg").unwrap();
    assert_eq!(s.steps(), ["deleted stick/a/held-one.jpg"]);
    let s = stick("for-good-folder");
    std::fs::rename(s.dir.join("stick/a/sub"), s.dir.join("stick/a/held-sub")).unwrap();
    std::fs::rename(s.dir.join("stick/a/held-sub/y.jpg"), s.dir.join("stick/a/held-sub/held-in.jpg")).unwrap();
    let held = all_held(&s, &["held-sub", "held-in.jpg"]);
    s.rt.block_on(s.op.delete("stick/a/held-sub/", Deletion::Permanent)).unwrap();
    assert_eq!(s.steps(), ["deleted stick/a/held-sub", "disk stick/a", "folder stick/a"]);
    assert!(held() && !s.dir.join("stick/a/held-sub").exists() && s.dir.join("stick/a/x.jpg").exists());
    // Without the "/" at its end only an empty one goes.
    assert!(s.rt.block_on(s.op.delete("stick/a", Deletion::Permanent)).is_err());
    assert!(s.dir.join("stick/a/x.jpg").exists());
}

/// An empty folder removed by itself, as a move does with those it leaves; one with something in it stays.
#[test]
fn an_empty_folder_removed_is_held_too() {
    let s = stick("empty");
    std::fs::create_dir(s.dir.join("stick/a/held-empty")).unwrap();
    let held = all_held(&s, &["held-empty"]);
    s.rt.block_on(s.op.remove_empty_dir("stick/a/held-empty/")).unwrap();
    assert_eq!(s.steps(), ["disk stick/a", "folder stick/a"]);
    assert!(held() && !s.dir.join("stick/a/held-empty").exists());
    assert!(s.rt.block_on(s.op.remove_empty_dir("stick/b/")).is_err());
    assert!(s.steps().is_empty() && s.dir.join("stick/b/there.jpg").exists());
}

/// An error on an item says it, those before it deleted and written off; and a job given up halfway writes off too.
#[test]
fn a_deletion_for_good_stopped_halfway_is_written_off() {
    crate::test_skip::as_a_user();
    use std::os::unix::fs::PermissionsExt;
    let s = stick("for-good-stopped");
    let mode = |m| std::fs::set_permissions(s.dir.join("stick/a"), std::fs::Permissions::from_mode(m)).unwrap();
    std::fs::rename(s.dir.join("stick/a/x.jpg"), s.dir.join("stick/a/held-half.jpg")).unwrap();
    mode(0o500);
    let r = s.rt.block_on(super::together(async {
        s.op.delete("stick/b/there.jpg", Deletion::Permanent).await.unwrap();
        s.op.delete("stick/a/held-half.jpg", Deletion::Permanent).await
    }));
    mode(0o700);
    assert!(r.as_ref().is_err_and(|e| crate::fault::os_code(&e.1) == Some(13)), "{r:?}");
    assert_eq!(s.steps(), ["deleted stick/b/there.jpg", "deleted stick/a/held-half.jpg", "disk stick/b", "folder stick/b"]);
    let held = all_held(&s, &["held-half.jpg"]);
    s.rt.block_on(async {
        let (went, mut gone) = tokio::sync::oneshot::channel();
        let mut job = std::pin::pin!(super::together(async {
            s.op.delete("stick/a/held-half.jpg", Deletion::Permanent).await.unwrap();
            went.send(()).unwrap();
            std::future::pending::<()>().await
        }));
        tokio::select! {
            () = &mut job => unreachable!(),
            r = &mut gone => r.unwrap(),
        }
        assert!(held_open("held-half.jpg") && s.steps() == ["deleted stick/a/held-half.jpg"]);
    });
    assert!(held(), "given up, its name not written off before it is let go");
}

/// Many files deleted for good, and the originals of a move to another disk: the whole disk is written once for many of
/// them, at most `MOST`.
#[test]
fn many_deleted_for_good_are_written_off_together() {
    let s = stick("for-good-many");
    let names: Vec<String> = (0..super::going::MOST + 5).map(|n| format!("stick/b/{n:03}.jpg")).collect();
    let made = || names.iter().for_each(|n| std::fs::write(s.dir.join(n), "made up").unwrap());
    let written = || s.steps().iter().filter(|s| s.starts_with("disk ")).count();
    made();
    let gone = s.rt.block_on(super::together(async {
        for n in &names {
            s.op.delete(n, Deletion::Permanent).await?;
        }
        Ok::<_, Error>(())
    }));
    assert_eq!((gone, written()), (Ok(()), 2));
    assert!(names.iter().all(|n| !s.dir.join(n).exists()));
    made();
    let clip = Clip { op: s.op.clone(), base: "made up".into(), paths: names.clone(), cut: true, text: String::new() };
    let (gone, r) = s.rt.block_on(run(&clip, &s.op, "another, made up", "pc/", &HashMap::new(), &Progress::default()));
    assert_eq!((gone.len(), r), (names.len(), Ok(())));
    // Groups of 50 at most, more of them if the copies take long.
    let written = written();
    assert!((2..names.len()).contains(&written), "written {written} times");
}

/// D458: names that could not be written off the disk are said to who asks, also of the items let go before, and once.
#[test]
fn names_not_written_off_are_said() {
    let s = stick("for-good-refused");
    for n in 0..super::going::MOST {
        std::fs::write(s.dir.join(format!("stick/b/{n:03}.jpg")), "made up").unwrap();
    }
    steps::never(&s.dir, "disk", libc::EIO);
    let asked = s.rt.block_on(super::together(async {
        for n in 0..super::going::MOST {
            s.op.delete(&format!("stick/b/{n:03}.jpg"), Deletion::Permanent).await.unwrap();
        }
        [(); 2].map(|()| super::going().flush().map_err(|e| e.raw_os_error()))
    }));
    assert_eq!(asked, [Err(Some(libc::EIO)), Ok(())]);
}

/// The clusters of a new file are all taken before its name has them: when the table is written the file has its whole
/// size, also in one piece, which its writer keeps until the end. Its bytes are the ones given.
#[test]
fn a_new_file_has_all_its_clusters_before_its_name() {
    let s = stick("clusters");
    let (dir, sizes) = (s.dir.join("stick/b"), Arc::new(std::sync::Mutex::new(Vec::new())));
    let (at, seen) = (dir.clone(), sizes.clone());
    steps::then(&dir, "folder", move || {
        let hidden = std::fs::read_dir(&at).unwrap().flatten().filter(|i| i.file_name().to_string_lossy().contains(".eyecansee-"));
        seen.lock().unwrap().extend(hidden.map(|i| i.metadata().unwrap().len()));
    });
    let photo: Vec<u8> = (0..300_001).map(|n: u32| (n % 251) as u8).collect();
    std::fs::write(s.dir.join("pc/new.jpg"), &photo).unwrap();
    s.paste("pc/new.jpg", "stick/b/", false, false).1.unwrap();
    assert_eq!(sizes.lock().unwrap().first(), Some(&300_001));
    assert!(std::fs::read(dir.join("new.jpg")).unwrap() == photo);
}

/// Audit 30/12 N04.1 and K30b.5: the undo of a move of many files to a stick writes the whole disk once for many of them, not
/// once for each, and all of it before it is said ended; the folders of a merge go and come back as any other of a stick.
#[test]
fn the_undo_of_many_is_written_off_together() {
    use crate::file_undo::{Entry, Record, Undoing, back_with, undo};
    let s = stick("undo-many");
    let other = |_: &Path, _: &Path| Err(std::io::ErrorKind::CrossesDevices.into());
    let written = || s.steps().iter().filter(|s| s.starts_with("disk ")).count();
    let u = Arc::new(Undoing::default());
    let names: Vec<String> = (0..super::going::MOST + 5).map(|n| format!("{n:03}.jpg")).collect();
    for n in &names {
        std::fs::write(s.dir.join("stick/b").join(n), "made up").unwrap();
        back_with(&s.dir.join("pc/back").join(n), &s.dir.join("stick/b").join(n), &u, other).unwrap();
    }
    assert!(names.iter().all(|n| s.dir.join("pc/back").join(n).exists() && !s.dir.join("stick/b").join(n).exists()));
    assert_eq!(written(), 1, "one for each");
    let entry = |from: &str, to: &str| {
        let (from_abs, to_abs) = (s.dir.join(from), s.dir.join(to));
        Entry { from: from_abs, to: to_abs, to_path: to.into(), from_path: from.into(), stamp: None, replaced: None, original: None }
    };
    std::fs::create_dir(s.dir.join("stick/b/merged")).unwrap();
    let entries = vec![entry("stick/a/merged", "stick/b/merged")];
    let rec = Record { cut: true, saved: false, to: s.op.clone(), to_base: "made up".into(), from_base: "made up".into(), entries };
    let report = s.rt.block_on(undo(rec, None, u));
    assert!(report.left.is_empty() && report.rest.is_empty(), "{report:?}");
    assert!(s.dir.join("stick/a/merged").is_dir() && !s.dir.join("stick/b/merged").exists());
    let steps = s.steps();
    assert!(steps.iter().any(|s| s.starts_with("disk stick/b")), "the folder removed, and the files before, not written off: {steps:?}");
    assert!(steps.iter().any(|s| s == "folder stick/a"), "the folder made not written: {steps:?}");
}

/// The other removals of ours on a stick are held too: the undo of a move, all together, a file given up, and the
/// file a kept version takes the name of.
#[test]
fn what_we_take_away_is_held_too() {
    let s = stick("take-away");
    std::fs::rename(s.dir.join("stick/a/x.jpg"), s.dir.join("stick/a/sub/held-x.jpg")).unwrap();
    std::fs::rename(s.dir.join("stick/a/sub"), s.dir.join("stick/b/held-moved")).unwrap();
    let held = all_held(&s, &["held-moved", "held-x.jpg"]);
    let other = |_: &Path, _: &Path| Err(std::io::ErrorKind::CrossesDevices.into());
    crate::file_undo::back_with(&s.dir.join("pc/back"), &s.dir.join("stick/b/held-moved"), &Arc::default(), other).unwrap();
    assert!(held() && s.dir.join("pc/back/held-x.jpg").exists() && !s.dir.join("stick/b/held-moved").exists());
    assert_eq!(s.steps().iter().filter(|s| s.starts_with("disk stick")).count(), 1);
    let s = stick("take-away-one");
    std::fs::write(s.dir.join("stick/a/held-given-up"), "made up").unwrap();
    let held = all_held(&s, &["held-given-up"]);
    super::remove(&s.dir.join("stick/a/held-given-up")).unwrap();
    assert!(held());
    assert_eq!(s.steps(), ["disk stick/a", "folder stick/a"]);
    crate::kept::copy_whole(&s.dir.join("pc/new.jpg"), &s.dir.join("stick/b/there.jpg")).unwrap();
    let steps = s.steps();
    assert_eq!(s.holds("stick/b/there.jpg").as_deref(), Some("pc/new.jpg"));
    assert!(steps[0] == "folder stick/b" && steps[1] == "swapped stick/b/there.jpg" && steps.contains(&"disk stick/b".to_string()), "{steps:?}");
}

/// Nothing changes elsewhere: internal disks, those that are not FAT, and those behind FUSE.
#[test]
fn a_deletion_for_good_elsewhere_is_as_before() {
    for (kind, out) in [("vfat", false), ("exfat", false), ("ext4", false), ("btrfs", true), ("fuseblk", true)] {
        let s = on(&format!("for-good-{kind}-{out}"), kind);
        if out {
            crate::stick::pretend::plug(&s.dir.join("stick"));
        }
        s.rt.block_on(s.op.delete("stick/a/x.jpg", Deletion::Permanent)).unwrap();
        s.rt.block_on(s.op.delete("stick/a/sub/", Deletion::Permanent)).unwrap();
        assert_eq!(s.steps(), ["deleted stick/a/x.jpg", "deleted stick/a/sub"], "{kind}, pulled out: {out}");
        assert_eq!(std::fs::read_dir(s.dir.join("stick/a")).unwrap().count(), 0);
    }
}

/// New folders on a stick, one in the other: each has its cluster taken on the disk before its name, and its name before
/// the next is made in it. On an internal disk the names alone, as before.
#[test]
fn new_folders_are_whole_before_their_names() {
    let s = stick("dirs");
    create_dirs(&s.dir.join("stick/b/one/two")).unwrap();
    assert_eq!(s.steps(), ["disk stick/b", "folder stick/b", "table stick/b/one", "folder stick/b", "table stick/b/one/two", "folder stick/b/one"]);
    create_dirs(&s.dir.join("stick/b/one/two")).unwrap();
    assert!(s.steps().is_empty(), "nothing new, and something written");
    // New folder and those of a paste, with the answers they always had: one there already, a file in its place.
    let new = |path: &str| s.rt.block_on(s.op.create_dir(path));
    new("stick/b/new/").unwrap();
    assert_eq!(s.steps(), ["disk stick/b", "folder stick/b", "table stick/b/new", "folder stick/b"]);
    new("stick/b/new/").unwrap();
    assert!(new("stick/b/there.jpg/").is_err() && s.steps().is_empty());
    std::fs::create_dir(s.dir.join("pc/empty")).unwrap();
    s.paste("pc/empty/", "stick/b/", false, false).1.unwrap();
    assert!(s.steps().contains(&"table stick/b/empty".to_string()));
    crate::replaced::put_away(&s.dir.join("stick/a/x.jpg"), Deletion::TrashFolder).unwrap();
    assert_eq!(s.steps()[..4], ["disk stick/a".to_string(), "folder stick/a".into(), format!("table stick/a/{TRASH_DIR}"), "folder stick/a".into()]);
    let s = on("dirs-inside", "vfat");
    create_dirs(&s.dir.join("stick/b/one/two")).unwrap();
    assert_eq!(s.steps(), ["folder stick/b", "folder stick/b/one"]);
}

/// Room made for a name leaves none, and one that is there stays as it is (CESTCRE). That the folder is written as it grows
/// is seen on a real disk alone (`live_ways`).
#[test]
fn room_for_a_name_leaves_nothing() {
    let s = stick("room");
    let (dir, new, there) = (s.dir.join("stick/a"), s.dir.join("stick/a/new.jpg"), s.dir.join("stick/a/x.jpg"));
    super::room(&dir, [new.as_path(), &there]).unwrap();
    assert_eq!(steps::taken(&s.dir), ["folder stick/a"]);
    assert!(new.symlink_metadata().is_err());
    assert_eq!(s.holds("stick/a/x.jpg").as_deref(), Some("stick/a/x.jpg"));
}
