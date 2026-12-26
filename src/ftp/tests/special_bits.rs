//! FTPBIT (26/12): the items with a special bit (setuid, setgid, sticky), whose `UNIX.mode` has
//! five digits in the MLSD of ProFTPD, were left out of the listings: a move left them behind and
//! a deletion stopped halfway, the folder not empty. Server: `fake.rs`, `/pf/bits/`
//! (`fake/proftpd.rs`).

use super::super::Server;
use super::fake;
use crate::source::Store;

/// What `/pf/bits/` holds: real folder and name, folders last.
const HELD: [(&str, &str); 6] = [("pf/bits", "a.jpg"), ("pf/bits", "uid.jpg"), ("pf/bits/gid", "in.jpg"), ("pf/bits/sticky", "in.jpg"), ("pf/bits", "gid"), ("pf/bits", "sticky")];

/// Cut and Paste of the folder to this computer: all of it arrives, and goes from the server.
#[test]
fn ftpbit_a_move_takes_the_items_with_special_bits() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-ftpbit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    let clip = Clip { op: Store::Ftp(Server::shared(target)), base: "ftp://test-ftpbit/".into(), paths: vec!["pf/bits/".into()], cut: true, text: String::new() };
    let p = Progress::default();
    let (gone, r) = tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p));
    let arrived = ["a.jpg", "uid.jpg", "gid/in.jpg", "sticky/in.jpg"].map(|f| std::fs::read(dir.join("bits").join(f)).is_ok_and(|b| b == b"not a jpeg"));
    let _ = std::fs::remove_dir_all(&dir);
    let went = HELD.map(|(dir, name)| seen.deleted(dir, name));
    println!("{r:?}, gone {gone:?}; arrived {arrived:?}; went {went:?}; left {:?}", p.left.lock().unwrap());
    assert!(arrived.iter().zip(went).all(|(arrived, went)| *arrived || !went), "a file lost");
    assert_eq!((r, gone), (Ok(()), vec!["pf/bits/".to_string()]));
    assert_eq!((arrived, went), ([true; 4], [true; 6]));
    assert!(p.left.lock().unwrap().is_empty() && seen.deleted("pf", "bits"));
}

/// Delete for good of the folder: all of it goes.
#[test]
fn ftpbit_a_deletion_takes_the_items_with_special_bits() {
    let (target, seen) = fake::start();
    let r = tokio::runtime::Runtime::new().unwrap().block_on(Server::shared(target).delete("pf/bits/"));
    let went = HELD.map(|(dir, name)| seen.deleted(dir, name));
    println!("{r:?}; went {went:?}");
    assert_eq!((r, went), (Ok(()), [true; 6]));
    assert!(seen.deleted("pf", "bits"));
}
