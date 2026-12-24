//! "Try again" and the editor's second save only go over the file they were made from.

use super::*;
use crate::tiff_file::mark::sha256;

/// The name of the file taken by another one: the save is refused, its version kept on the
/// computer with a note that says so, and "Try again" is refused too, nothing deleted, until the
/// file has its name back.
#[test]
fn try_again_over_another_file() {
    let dir = std::env::temp_dir().join(format!("eyecansee-kept-seen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (p, root) = (dir.join("p"), dir.join("edits"));
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("a.jpg"), b"old").unwrap();
    let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    for send in [Send::Replace, Send::Keeping, Send::Again] {
        let seen = rt.block_on(Seen::of(&store, "p/a.jpg")).with(sha256(b"old"));
        std::fs::rename(p.join("a.jpg"), p.join("c.jpg")).unwrap();
        std::fs::write(p.join("a.jpg"), b"another").unwrap();
        let there = || (std::fs::read(p.join("a.jpg")).unwrap(), std::fs::read(p.join("c.jpg")).unwrap(), std::fs::read_dir(&p).unwrap().count());
        let as_left = (b"another".to_vec(), b"old".to_vec(), 2);
        let first = rt.block_on(send_in(Some(root.clone()), &store, "sftp://x.invalid/", "p/a.jpg", b"new".to_vec(), source::Deletion::Permanent, send, Some(&seen)));
        let Err((e, Some(k))) = first else { panic!("{send:?}: not kept") };
        assert_eq!((e.0, there()), ("save-changed-meanwhile", as_left.clone()), "{send:?}");
        assert_eq!(note::Note::read(k.file.parent().unwrap()).unwrap().original, note::Original::Changed);
        let again = |k: &Kept| rt.block_on(again(&store, k, std::fs::read(&k.file).unwrap()));
        assert_eq!((again(&k).unwrap_err().0.0, there()), ("save-changed-meanwhile", as_left), "{send:?}, tried again");
        std::fs::rename(p.join("c.jpg"), p.join("a.jpg")).unwrap();
        again(&k).unwrap_or_else(|e| panic!("{send:?}: {:?}", e.0));
        assert_eq!(std::fs::read(p.join("a.jpg")).unwrap(), b"new");
        std::fs::write(p.join("a.jpg"), b"old").unwrap();
        forget_in(&root, &k.file);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
