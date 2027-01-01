//! SPANN: the undo of a move that left some originals in their place (one that could not go, a move
//! cancelled or stopped halfway): what went is back, file by file, and the copies of what stayed go to
//! the trash. Before, a folder moved in part was "not put back" whole. All contents made up.

use super::*;

/// `paths` of "a/" moved to "b/" as from another disk (another `base`: copied, then deleted): its undo.
fn moved(rt: &tokio::runtime::Runtime, dir: &Path, paths: &[&str]) -> Last {
    let op = store(dir);
    let clip = Clip { op: op.clone(), base: "other".into(), paths: paths.iter().map(|s| s.to_string()).collect(), cut: true, text: String::new() };
    let p = Progress { replaced: TO_TRASH, ..Default::default() };
    rt.block_on(async {
        assert_eq!(crate::transfer::run(&clip, &op, "/", "b/", &replace(paths), &p).await.1, Ok(()));
        seal(&clip, &op, "/", &p).await;
    });
    p.undo.get().cloned().unwrap()
}

/// Nothing can be deleted in the folder `dir`, or it can again.
fn shut(dir: &Path, on: bool) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(if on { 0o555 } else { 0o755 })).unwrap();
}

/// A new folder whose original went but for one file: the folders and the files that went are back, and
/// the copy of that one goes to the trash.
#[test]
fn spann_a_folder_moved_in_part_goes_back() {
    crate::test_skip::as_a_user();
    let rt = tokio::runtime::Runtime::new().unwrap();
    for how in [Deletion::TrashFolder, Deletion::Permanent] {
        let dir = folder("part");
        for d in ["deep", "empty", "shut"] {
            std::fs::create_dir_all(dir.join("a/sub").join(d)).unwrap();
        }
        for (path, text) in [("a/sub/deep/z.png", "deep"), ("a/sub/shut/k.jpg", "kept")] {
            std::fs::write(dir.join(path), text).unwrap();
        }
        shut(&dir.join("a/sub/shut"), true);
        let last = moved(&rt, &dir, &["a/sub/"]);
        // The copy of a protected folder is protected too (audit 30/12 E.51).
        ["a/sub/shut", "b/sub/shut"].iter().for_each(|d| shut(&dir.join(d), false));
        assert!(!dir.join("a/sub/y.mp4").exists() && !dir.join("a/sub/deep").exists() && !dir.join("a/sub/empty").exists());
        let report = run_how(&rt, last, how);
        assert_eq!((left_of(&report), report.done, report.trashed), (vec![], 4, 1), "{how:?}");
        assert_eq!(["a/sub/y.mp4", "a/sub/deep/z.png", "a/sub/shut/k.jpg"].map(|f| read(&dir, f)), ["video", "deep", "kept"]);
        assert!(dir.join("a/sub/empty").is_dir());
        if how == Deletion::TrashFolder {
            assert_eq!(read(&dir, &format!("b/sub/{TRASH_DIR}/shut/k.jpg")), "kept", "the copy not in the trash");
        } else {
            assert!(!dir.join("b/sub").exists(), "what the move made is still there");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Files chosen one by one, each over one there: the one whose original stayed (its folder protected once it
/// was copied: before, the move does not start) gives its place back too.
#[test]
fn spann_a_file_that_stayed_gives_its_place_back() {
    crate::test_skip::as_a_user();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = folder("part-files");
    std::fs::create_dir_all(dir.join("a/shut")).unwrap();
    // A name of this test only, for `LATE`.
    for (path, text) in [("a/shut/spann-k.jpg", "kept"), ("b/spann-k.jpg", "old k"), ("b/x.jpg", "old x")] {
        std::fs::write(dir.join(path), text).unwrap();
    }
    let protected = dir.join("a/shut");
    crate::source::arrived::LATE.lock().unwrap().push((Path::new("b/spann-k.jpg").join("arrived"), Box::new(move || shut(&protected, true))));
    let last = moved(&rt, &dir, &["a/shut/spann-k.jpg", "a/x.jpg"]);
    shut(&dir.join("a/shut"), false);
    assert_eq!((read(&dir, "b/spann-k.jpg"), read(&dir, "b/x.jpg")), ("kept".into(), "photo".into()));
    let report = run_how(&rt, last, Deletion::TrashFolder);
    assert_eq!((left_of(&report), report.done, report.trashed), (vec![], 3, 1));
    let back = ["a/shut/spann-k.jpg", "a/x.jpg", "a/x.jpg.xmp", "b/spann-k.jpg", "b/x.jpg"].map(|f| read(&dir, f));
    assert_eq!(back, ["kept", "photo", "sidecar", "old k", "old x"]);
    let _ = std::fs::remove_dir_all(&dir);
}
