//! ALTFIL, 25/12: an upload the server refuses deletes nothing by name. A file of someone else that
//! took the name after it was seen free, or that a server without SIZE never told of, went with a
//! DELE. What an upload did begin still goes. Against the server of `fake.rs`.

use bytes::Bytes;

use super::fake;
use crate::source::Store;

const THEIRS: &[u8] = b"someone else's, made up";

/// The upload of `path` as a new file (`new`: under a name seen free), cut short by its source with
/// `cut`: whether it failed, the DELE sent, and what the server has under that name after.
fn upload(path: &str, theirs: bool, new: bool, cut: bool) -> (bool, Vec<String>, Option<Vec<u8>>) {
    let (target, seen) = fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let full = format!("/{path}");
    if theirs {
        seen.stored.lock().unwrap().insert(full.clone(), THEIRS.to_vec());
    }
    let (tx, rx) = tokio::sync::mpsc::channel(2);
    tx.try_send(Ok(Bytes::from_static(b"pasted"))).unwrap();
    if cut {
        tx.try_send(Err(std::io::Error::other("the phone was unplugged"))).unwrap();
    }
    drop(tx);
    let r = tokio::runtime::Runtime::new().unwrap().block_on(op.write_chunks_as(path, 6, rx, new, None));
    let left = seen.stored.lock().unwrap().get(&full).cloned();
    (r.is_err(), seen.deles.lock().unwrap().clone(), left)
}

/// Refused at once, refused once the bytes are taken, and never answered: the file that was there,
/// which SIZE did not tell of (`nosize/`), stays, and no DELE is sent.
#[test]
fn a_file_of_someone_else_stays() {
    for name in ["refused-553.jpg", "refused-550.jpg", "refused-425.jpg", "late-553.jpg", "late-550.jpg", "unanswered.jpg"] {
        assert_eq!(upload(&format!("nosize/{name}"), true, true, false), (true, vec![], Some(THEIRS.to_vec())), "{name}");
    }
    // Refused at once, whatever was known of the name.
    for new in [false, true] {
        assert_eq!(upload("loop/refused-553.jpg", false, new, false), (true, vec![], None), "new {new}");
    }
}

/// An upload the server took is deleted when it fails: cut short by its source, with SIZE and
/// without, or refused at the end under a name seen free.
#[test]
fn what_an_upload_began_goes() {
    for path in ["loop/new.jpg", "nosize/new.jpg"] {
        assert_eq!(upload(path, false, true, true), (true, vec![format!("/{path}")], None), "{path}");
    }
    for path in ["loop/late-553.jpg", "loop/late-552.jpg", "nosize/late-552.jpg"] {
        assert_eq!(upload(path, false, true, false), (true, vec![format!("/{path}")], None), "{path}");
    }
}
