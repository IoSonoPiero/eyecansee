//! What a paste leaves out because a phone does not take its name (`name_refused`), a file or a
//! folder with all it holds, and the folders it makes (`make_folder`).

use std::sync::atomic::Ordering;

use super::{Error, Present, Progress, Store, name_refused};

/// The item `from` left out of the paste, `e` a refusal of its name (`name_refused`): said at the end.
pub(super) fn name_left_out(from: &str, e: &Error, p: &Progress) {
    log!("paste: {from:?} left out, the phone does not take its name: {e:?}");
    p.refused.lock().unwrap().push(from.to_string());
}

/// An item left out of the copy, `file` one the box counts, of `size` bytes with what stays with
/// it: gone by for the box (`Progress::counted`), whose bar did not come to its end (24/12). `was`:
/// the bytes copied before it; those of a file read in part are not counted.
pub(super) fn not_to_come(p: &Progress, file: bool, size: u64, was: u64) {
    p.done.store(was, Ordering::Relaxed);
    p.left_files.fetch_add(usize::from(file), Ordering::Relaxed);
    p.left_bytes.fetch_add(size, Ordering::Relaxed);
}

/// The folder `dest` made for `from`, if it is not there; `false` when the phone does not take its
/// name, or refuses it for no reason it names (`name_left_out`). `merge`: in a merge, the names
/// there, and whether it is below the folder merged: Undo is then told of one that was not there.
pub(super) async fn make_folder(to: &Store, (from, dest): (&str, &str), merge: Option<(&mut Present, bool)>, p: &Progress) -> Result<bool, Error> {
    let mut new = false;
    if let Some((there, below)) = merge {
        new = below && there.has(to, dest).await == Some(false);
        there.made(to, dest).await;
    }
    let made = to.create_dir(dest).await;
    if let Err(e) = &made
        && (name_refused(e) || matches!(to, Store::Mtp(phone) if phone.refuses_folder(dest, e).await?))
    {
        name_left_out(from, e, p);
        return Ok(false);
    }
    if new {
        p.made_dir(from, dest);
    }
    made.map(|()| true)
}
