//! The size and the date of a file asked of the server for a save (`Store::stamp`), and a save by
//! them: the folder is not listed for it.

use super::names_told::{VSFTPD, server};
use crate::replace::seen::Seen;
use crate::source::{Deletion, Store};

#[test]
fn a_file_asked_without_its_folder() {
    let (s, seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    let size = |path: &str| rt.block_on(op.stamp(path)).map(|s| s.size);
    assert_eq!(size("hname-save/a.jpg"), Ok(Some(b"not a jpeg".len() as u64)));
    assert_eq!(size("nosize/b.jpg"), Ok(None), "a server without SIZE");
    assert!(size("hname-save/none.jpg").is_err());
    assert!(seen.listed.lock().unwrap().is_empty(), "a folder listed: {:?}", seen.listed.lock().unwrap());
    // It gives no date: its bytes tell.
    let save = |sha| {
        let seen = Seen { sha: Some(sha), ..rt.block_on(Seen::of(&op, "hname-from/.x.jpg")) };
        rt.block_on(crate::replace::replace_seen(&op, "hname-from/.x.jpg", b"saved".to_vec(), Deletion::Permanent, false, Some(&seen))).map_err(|e| e.0)
    };
    assert_eq!(save([0; 32]), Err("save-changed-meanwhile"));
    let before = rt.block_on(op.read("hname-from/.x.jpg")).unwrap();
    assert_ne!(before, b"saved");
    assert_eq!(save(crate::tiff_file::mark::sha256(&before)), Ok(()));
    assert_eq!(rt.block_on(op.read("hname-from/.x.jpg")).unwrap(), b"saved");
}
