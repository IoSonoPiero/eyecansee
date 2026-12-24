//! What a paste leaves out because a phone does not take its name (`name_refused`), a file or a
//! folder with all it holds, and the folders it makes (`make_folder`).

use super::{Error, Present, Progress, Store, name_refused};

/// The item `from` left out of the paste, `e` a refusal of its name (`name_refused`): said at the end.
pub(super) fn name_left_out(from: &str, e: &Error, p: &Progress) {
    log!("paste: {from:?} left out, the phone does not take its name: {e:?}");
    p.refused.lock().unwrap().push(from.to_string());
}

/// The folder `dest` made for `from`, if it is not there; `false` when the phone does not take its
/// name (`name_left_out`). `merge`: in a merge, the names there, and whether it is below the
/// folder merged: Undo is then told of one that was not there.
pub(super) async fn make_folder(to: &Store, (from, dest): (&str, &str), merge: Option<(&mut Present, bool)>, p: &Progress) -> Result<bool, Error> {
    let mut new = false;
    if let Some((there, below)) = merge {
        new = below && there.has(to, dest).await == Some(false);
        there.made(to, dest).await;
    }
    let made = to.create_dir(dest).await;
    if let Some(e) = made.as_ref().err().filter(|e| name_refused(e)) {
        name_left_out(from, e, p);
        return Ok(false);
    }
    if new {
        p.made_dir(from, dest);
    }
    made.map(|()| true)
}
