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

/// A copy and a move from another disk: the new file, then its folder, then only for the move the
/// original goes.
#[test]
fn a_paste_writes_the_file_after_its_name() {
    let s = stick("paste");
    let new = ["renamed stick/b/new.jpg", "item stick/b/new.jpg", "folder stick/b"];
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
    assert_eq!(steps[0], "folder stick/a", "{steps:?}");
    assert!(steps.ends_with(&[format!("item {held}/z.jpg"), format!("folder {held}"), "folder stick/a".into()]), "{steps:?}");
    s.rt.block_on(s.op.restore(&format!("{held}/z.jpg"), Conflict::Ask)).unwrap();
    assert_eq!(s.steps()[..4], ["renamed stick/a/z.jpg".to_string(), "item stick/a/z.jpg".into(), "folder stick/a".into(), format!("folder {held}")]);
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
    let new = |name: &str| [format!("renamed stick/a/{name}"), format!("item stick/a/{name}"), "folder stick/a".into()];
    s.rt.block_on(crate::replace::write_new(&s.op, "stick/a/as.jpg", b"new".to_vec())).unwrap();
    assert_eq!(s.steps(), new("as.jpg"));
    s.rt.block_on(crate::replace::write_beside(&s.op, "stick/a/small.jpg", b"new".to_vec())).unwrap();
    assert_eq!(s.steps(), new("small.jpg"));
    s.rt.block_on(async {
        let hidden = crate::replace::hold(&s.op, "stick/a/v.mp4").await.unwrap().unwrap();
        std::fs::write(s.dir.join(&hidden), "converted, made up").unwrap();
        crate::replace::give(&s.op, "stick/a/v.mp4", &hidden).await.unwrap();
    });
    assert_eq!(s.steps(), new("v.mp4"));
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
    assert_eq!(steps[..2], ["renamed stick/b/sub", "item stick/b/sub"]);
    assert_eq!(steps[2..6], ["folder stick/b/sub", "folder stick/b/sub/in", "folder stick/b", "going pc/sub"], "{steps:?}");
    assert_eq!((s.holds("stick/b/sub/in/y.jpg").as_deref(), to.exists()), (Some("moved, made up"), false));
}

/// Encryption: the encrypted file is written under its name before the original is touched.
#[test]
fn an_encrypted_file_is_written_before_the_original_goes() {
    let s = stick("crypt");
    let photo = s.dir.join("stick/a/x.jpg");
    let password = "made up for this test".to_string().into();
    let p = crate::crypt::Progress::default();
    let done = crate::crypt::encrypt(std::slice::from_ref(&photo), &s.dir.join("stick/a/x.jpg.age"), &password, true, &p).unwrap();
    assert_eq!(s.steps()[..3], ["renamed stick/a/x.jpg.age", "item stick/a/x.jpg.age", "folder stick/a"]);
    let did = crate::crypt::destroy(done.checked.unwrap(), &p);
    assert_eq!((did.gone.len(), did.left.len(), photo.exists()), (1, 0, false));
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

/// Save over a file, which goes for good: the clusters of the new one are taken on the disk before its hidden
/// name has them (`table_first`), and it has its own name there before the old one goes.
/// On a disk that does not exchange names, one rename as before.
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
    assert_eq!(s.steps(), ["folder stick/a", "new stick/a/(hidden)", "swapped stick/a/x.jpg", "renamed stick/a/x.jpg", "item stick/a/x.jpg", "folder stick/a"]);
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