//! MNT (#424): a move with Replace checks every item it would write over or merge into before
//! anything moves, is deleted or is made. A check that stops the move left behind what had moved
//! before it, and the folders made for the items still to copy.

use super::*;

/// (b) on this computer: a file with its name free and a folder merged into a link of the same
/// name that leads to it (`Desk/album` → `Photos/album`). The merge is no rename, so it was
/// checked after every rename: the file had gone to `Desk` already when the move stopped.
#[cfg(unix)]
#[test]
fn mnt_b_computer_a_file_moved_before_a_merge_stopped() {
    let dir = std::env::temp_dir().join(format!("eyecansee-mnt-b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Photos/album")).unwrap();
    std::fs::create_dir_all(dir.join("Desk")).unwrap();
    std::fs::write(dir.join("Photos/album/x.jpg"), b"the only copy").unwrap();
    std::fs::write(dir.join("Photos/free.jpg"), b"free").unwrap();
    std::os::unix::fs::symlink("../Photos/album", dir.join("Desk/album")).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let clip = Clip { op: op.clone(), base: "test-mnt://".into(), paths: vec!["Photos/album/".into(), "Photos/free.jpg".into()], cut: true, text: String::new() };
    let replace = HashMap::from([("Photos/album/".to_string(), Choice::Replace)]);
    let (gone, r) = rt.block_on(run(&clip, &op, "test-mnt://", "Desk/", &replace, &Progress::default()));
    let free = std::fs::read(dir.join("Photos/free.jpg")).ok();
    let mut desk: Vec<String> = std::fs::read_dir(dir.join("Desk")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    desk.sort();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
    assert!(gone.is_empty(), "moved before the check: {gone:?}");
    assert_eq!(free.as_deref(), Some(&b"free"[..]), "free.jpg moved before the check");
    assert_eq!(desk, ["album"]);
}

/// (c) A move between two sources of two folders, one new at the destination and one merged
/// into a folder there whose original cannot be put aside (OpenDAL's memory renames no folders,
/// as a server that refuses the rename): the move stops with `error-move-not-told`. The new
/// folder was made before the check, and stayed there empty.
#[test]
fn mnt_c_no_folder_made_before_a_move_not_told() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = std::env::temp_dir().join(format!("eyecansee-mnt-c-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Dest/sub")).unwrap();
    std::fs::write(dir.join("Dest/sub/there.jpg"), b"already there").unwrap();
    let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let op = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
    let r = rt.block_on(async {
        op.write("Photos/new/n.jpg", b"the only n".to_vec()).await.unwrap();
        op.write("Photos/sub/b.jpg", b"the only b".to_vec()).await.unwrap();
        let clip = Clip { op: Store::Dal(op.clone()), base: "test-memory://".into(), paths: vec!["Photos/new/".into(), "Photos/sub/".into()], cut: true, text: String::new() };
        let replace = HashMap::from([("Photos/sub/".to_string(), Choice::Replace)]);
        let (gone, r) = run(&clip, &to, "test-fs://", "Dest/", &replace, &Progress::default()).await;
        assert!(gone.is_empty(), "{gone:?}");
        let mut left: Vec<String> = op.list_with("Photos/").recursive(true).await.unwrap().into_iter().map(|e| e.path().to_string()).filter(|p| !p.ends_with('/')).collect();
        left.sort();
        assert_eq!(left, ["Photos/new/n.jpg", "Photos/sub/b.jpg"]);
        r
    });
    let mut there: Vec<String> = std::fs::read_dir(dir.join("Dest")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    there.sort();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(r, Err(("error-move-not-told", "sub".to_string())));
    assert_eq!(there, ["sub"], "a folder made before the check");
}
