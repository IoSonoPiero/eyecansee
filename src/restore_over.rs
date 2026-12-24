//! Restore from a trash folder with Replace (D320): the files in the way are not deleted before the
//! items back from the trash have their names. Each steps aside under its hidden name
//! (`source::aside_name`), as a file a paste replaces, and is deleted only once all of them have
//! arrived; at any failure everything is as it was, the file there under its name and the items in
//! the trash. Up to 0.79.0 they were deleted first, and lost when the item did not come. Closed
//! halfway, the next listing of the folder gives them their names back (`Store::recover`).

use std::collections::BTreeSet;

use crate::replace::{aside, name_back};
use crate::source::{Deletion, Error, Store, aside_name, name, parent};

/// The items `moves` of a trash (path there, name to take in `dest`), a file alone or a photo with
/// its sidecars, put back into the folder `dest` in place of the items `in_way` there (paths, not
/// ending in "/"). Where each went.
pub(crate) async fn put(op: &Store, dest: &str, in_way: &BTreeSet<String>, moves: &[(&str, String)]) -> Result<Vec<String>, Error> {
    // A folder does not step aside: asked to go first, as before, it is refused unless empty. On a
    // phone its path without the "/" is not found, and asking would list the folder once more.
    if !matches!(op, Store::Mtp(_)) {
        for there in in_way {
            if op.is_dir(&format!("{there}/")).await {
                op.delete(there, Deletion::Permanent).await?;
            }
        }
    }
    // `Store::recover`, at a listing of the folder meanwhile, would give them their names back.
    let _saving = crate::save_lock::saving(op, in_way.iter().cloned().collect());
    let mut waiting = Vec::new();
    let mut done = Vec::new();
    match exchange(op, dest, in_way, moves, (&mut waiting, &mut done)).await {
        Ok(()) => {
            for old in waiting {
                if let Err(e) = op.delete(&old, Deletion::Permanent).await {
                    log!("restore: the file replaced kept as {old:?}: {e:?}");
                }
            }
            Ok(done)
        }
        Err(e) => {
            back_to_trash(op, moves, &done).await;
            for there in in_way {
                let _ = name_back(op, there, &aside_name(there)).await;
            }
            Err(e)
        }
    }
}

/// `in_way` aside, their hidden paths into `waiting`; then `moves` in their places, into `done`.
async fn exchange(op: &Store, dest: &str, in_way: &BTreeSet<String>, moves: &[(&str, String)], (waiting, done): (&mut Vec<String>, &mut Vec<String>)) -> Result<(), Error> {
    for there in in_way {
        let old = aside_name(there);
        // False: gone since the folder was read.
        if aside(op, there, &old).await? {
            waiting.push(old);
        }
    }
    #[cfg(test)]
    if let Some(look) = tests::HALFWAY.take() {
        look();
    }
    for (path, new) in moves {
        let to = format!("{dest}{new}");
        if let Err(e) = op.put_back(path, dest, new).await {
            if !arrived(op, path, &to).await {
                return Err(e);
            }
            log!("restore {path:?}: {e:?}, but it is at {to:?}");
        }
        done.push(to);
    }
    Ok(())
}

/// Whether a move from `path` to `to` that answered an error was made all the same: on a phone or
/// a server the answer may be lost with the connection.
async fn arrived(op: &Store, path: &str, to: &str) -> bool {
    !matches!(op, Store::Dal(_)) && op.exists(to).await && op.names(&parent(path)).await.is_ok_and(|n| !n.contains(name(path)))
}

/// The first of `moves`, at `done` already when the next one failed, back into the trash, never over
/// an item that took its name there meanwhile. One that cannot go stays where it is.
async fn back_to_trash(op: &Store, moves: &[(&str, String)], done: &[String]) {
    for ((path, _), to) in moves.iter().zip(done).rev() {
        let trash = parent(path);
        let r = match op.names(&trash).await {
            Ok(names) if !names.contains(name(path)) => op.move_into(to, &trash, name(path)).await,
            Ok(_) => Err(("error-exists", name(path).to_string())),
            Err(e) => Err(e),
        };
        log!("restore: {to:?} back to the trash, what goes with it not restored: {r:?}");
    }
}

#[cfg(test)]
mod tests;
