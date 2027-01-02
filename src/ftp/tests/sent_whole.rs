//! Audit 30/12 T30b.1 and T30c.3: a file sent is whole once the server has all its bytes, not once it says
//! "226": before a move deletes the original. Against the server of `fake.rs`, made-up contents.

use std::collections::HashMap;

use super::fake;
use crate::source::{Store, arrived::NOT_WHOLE};
use crate::transfer::{Clip, Progress, run};

const PHOTO: &[u8] = b"a photo, made up";

/// Whether the original is there, how the paste ended, the files it says not copied, and what the server has
/// under that name.
type End = (bool, Result<(), &'static str>, Vec<(String, &'static str)>, Option<Vec<u8>>);

/// The photo `name` of this computer pasted into `dir` of the server.
fn pasted(name: &str, dir: &str, cut: bool) -> End {
    // `dir` in the name too: two tests send the same photo at the same time, each from a folder of its own.
    let here = std::env::temp_dir().join(format!("eyecansee-sent-{name}-{}-{cut}-{}", dir.trim_end_matches('/'), std::process::id()));
    let _ = std::fs::remove_dir_all(&here);
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(here.join(name), PHOTO).unwrap();
    let from = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(here.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    let to = Store::Ftp(crate::ftp::Server::shared(target));
    let clip = Clip { op: from, base: "test-sent-a://".into(), paths: vec![name.into()], cut, text: String::new() };
    let p = Progress::default();
    let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, &to, "test-sent-b://", dir, &HashMap::new(), &p));
    let stays = here.join(name).exists();
    let _ = std::fs::remove_dir_all(&here);
    let failed = p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect();
    let there = seen.stored.lock().unwrap().get(&format!("/{dir}{name}")).cloned();
    (stays, r.map_err(|e| e.0), failed, there)
}

/// Half of it kept by the server, which says "226" all the same: said not copied, the half deleted, and the
/// original of a move stays.
#[test]
fn a_file_cut_by_the_server_is_not_copied() {
    for cut in [true, false] {
        assert_eq!(pasted("cut-up.jpg", "loop/", cut), (true, Ok(()), vec![("cut-up.jpg".to_string(), NOT_WHOLE)], None), "move {cut}");
    }
}

/// RILDUB R08.3: a file saved, or written over another, goes under a hidden name first: cut by the server, it is
/// said with its own name.
#[test]
fn a_save_cut_by_the_server_says_the_name_of_the_file() {
    let (target, _seen) = fake::start();
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(crate::ftp::Server::shared(target)));
    let said = |id| Err((id, "cut-up.jpg".to_string()));
    assert_eq!(rt.block_on(crate::replace::replace(&op, "loop/cut-up.jpg", PHOTO.to_vec(), crate::source::Deletion::TrashFolder)), said("error-save-not-whole"), "Save");
    assert_eq!(rt.block_on(crate::replace::write_file(&op, "loop/cut-up.jpg", PHOTO.len() as u64, crate::replace::whole(PHOTO), Some(true))), said(NOT_WHOLE), "written over");
}

/// A file that arrives whole goes with no word, and so to a server without SIZE, which cannot be asked.
#[test]
fn a_file_whole_goes_as_before() {
    for dir in ["loop/", "nosize/"] {
        assert_eq!(pasted("a-new.jpg", dir, true), (false, Ok(()), vec![], Some(PHOTO.to_vec())), "{dir}");
    }
    // What such a server cut is not known.
    assert_eq!(pasted("cut-up.jpg", "nosize/", false).2, vec![]);
}

/// A server that says "226" and leaves its side of the data connection open: the file is there, and that is
/// no error, as a server that does not answer would be.
#[test]
fn a_data_connection_left_open_is_no_error() {
    assert_eq!(pasted("open-up.jpg", "loop/", true), (false, Ok(()), vec![], Some(PHOTO.to_vec())));
}
