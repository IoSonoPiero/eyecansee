//! Restore from a trash folder with Replace (D320): the files in the way are not deleted before the
//! items back from the trash have their names. Each steps aside under its hidden name
//! (`source::aside_name`), as a file a paste replaces, and is deleted only once all of them have
//! arrived; at any failure everything is as it was, the file there under its name and the items in
//! the trash. Up to 0.79.0 they were deleted first, and lost when the item did not come. Closed
//! halfway, the next listing of the folder gives them their names back (`Store::recover`).
//!
//! A file aside whose restore failed never stays hidden: with its name taken by an item that could
//! not go back to the trash either, it is shown under a free one, "a (2).jpg", as Keep both names
//! it (`show`). What cannot be done now, the server gone, is done at the next listing of its folder
//! by this process (`LEFT`, `settle`).

use std::sync::Mutex;

use crate::replace::aside;
use crate::source::{Deletion, Error, Store, aside_name, is_taken, name, parent};

/// Something in the way of a restore, by its path, not ending in "/".
#[derive(Clone, Debug)]
struct Item {
    there: String,
    /// Stepped aside: `old` is there.
    aside: bool,
}

impl Item {
    /// Its hidden path while it is aside.
    fn old(&self) -> String {
        aside_name(&self.there)
    }
}

/// What is still to be done with items left aside in the folder `dir` of `place`.
struct Left {
    place: String,
    dir: String,
    items: Vec<Item>,
    todo: Todo,
}

#[derive(Clone, Copy, Debug)]
enum Todo {
    /// The restore failed: to be seen again (`show`).
    Show,
    /// The restore is done: to be deleted.
    Delete,
}

static LEFT: Mutex<Vec<Left>> = Mutex::new(Vec::new());

/// The items `moves` of a trash (path there, name to take in `dest`), a file alone or a photo with
/// its sidecars, put back into the folder `dest` in place of the items `in_way` there (paths, not
/// ending in "/", the photo's first). Where each went.
pub(crate) async fn put(op: &Store, dest: &str, in_way: Vec<String>, moves: &[(&str, String)]) -> Result<Vec<String>, Error> {
    // A folder does not step aside: asked to go first, as before, it is refused unless empty. On a
    // phone its path without the "/" is not found, and asking would list the folder once more.
    if !matches!(op, Store::Mtp(_)) {
        for there in &in_way {
            if op.is_dir(&format!("{there}/")).await {
                op.delete(there, Deletion::Permanent).await?;
            }
        }
    }
    // `Store::recover`, at a listing of the folder meanwhile, would give them their names back.
    let _saving = crate::save_lock::saving(op, in_way.clone());
    let mut items: Vec<Item> = in_way.into_iter().map(|there| Item { there, aside: false }).collect();
    let mut done = Vec::new();
    match exchange(op, dest, &mut items, moves, &mut done).await {
        Ok(()) => {
            items.retain(|i| i.aside);
            finish(op, dest, items, Todo::Delete).await;
            Ok(done)
        }
        Err(e) => {
            back_to_trash(op, moves, &done).await;
            finish(op, dest, items, Todo::Show).await;
            Err(e)
        }
    }
}

/// `items` aside; then `moves` in their places, into `done`.
async fn exchange(op: &Store, dest: &str, items: &mut [Item], moves: &[(&str, String)], done: &mut Vec<String>) -> Result<(), Error> {
    for item in items.iter_mut() {
        // False: gone since the folder was read.
        item.aside = aside(op, &item.there, &item.old()).await?;
    }
    for (path, new) in moves {
        #[cfg(test)]
        tests::before_a_move(done.len());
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

/// `todo` for the items aside in `dir`, as far as it can be done now; the rest is left for `settle`.
/// Whether anything was done.
async fn finish(op: &Store, dir: &str, items: Vec<Item>, todo: Todo) -> bool {
    let (mut left, all) = (Vec::new(), items.len());
    match todo {
        Todo::Show => {
            if let Err(e) = show(op, dir, &items).await {
                log!("restore: {items:?} still aside: {e:?}");
                left = items;
            }
        }
        Todo::Delete => {
            for item in items {
                if let Err(e) = op.delete(&item.old(), Deletion::Permanent).await {
                    log!("restore: the file replaced kept as {:?}: {e:?}", item.old());
                    left.push(item);
                }
            }
        }
    }
    let done = left.len() < all;
    if !left.is_empty() {
        // Asked for by name too, where the listings leave the hidden names out (`unlisted_aside`).
        left.iter().for_each(|i| op.left_aside(&i.old()));
        LEFT.lock().unwrap().push(Left { place: place(op, dir), dir: dir.to_string(), items: left, todo });
    }
    done
}

/// What was left aside in the folder `dir` (`LEFT`), at its listing: whether anything changed.
pub(crate) async fn settle(op: &Store, dir: &str) -> bool {
    let here = place(op, dir);
    let todo: Vec<Left> = LEFT.lock().unwrap().extract_if(.., |l| l.dir == dir && l.place == here).collect();
    let mut changed = false;
    for l in todo {
        changed |= finish(op, dir, l.items, l.todo).await;
    }
    changed
}

/// The items aside in `dir` under names that show: their own when all of them are free, otherwise
/// free ones, a photo and its sidecars together ("a (2).CR2" with "a (2).CR2.xmp"). Never over
/// another item (`Store::rename`).
async fn show(op: &Store, dir: &str, items: &[Item]) -> Result<(), Error> {
    let names = op.names(dir).await?;
    let mut waiting = Vec::new();
    for item in items {
        // Asked itself where the listing leaves it out (#459); one whose step aside answered an
        // error may be there too.
        if names.contains(name(&item.old())) || op.unlisted(&item.old()).await {
            waiting.push(item);
        }
    }
    let Some((first, others)) = waiting.split_first() else { return Ok(()) };
    let own = name(&first.there);
    let others: Vec<String> = others.iter().map(|i| name(&i.there).to_string()).collect();
    let chosen = crate::sidecar::free_pair(|n| is_taken(&names, n), own, &others);
    let mut all = Ok(());
    for (item, new) in waiting.iter().zip(std::iter::once(chosen.clone()).chain(others.iter().map(|o| crate::sidecar::renamed(own, o, &chosen)))) {
        let r = op.rename(&item.old(), &new).await;
        log!("restore: {:?} back as {new:?}: {r:?}", item.there);
        all = all.and(r.map(drop));
    }
    all
}

/// Where `dir` is, for `LEFT`: a server by its address and a phone by its serial, not by their
/// connection, which may be another one at the next listing.
fn place(op: &Store, dir: &str) -> String {
    match op {
        Store::Dal(_) => op.local_file(dir).map(|f| f.display().to_string()).unwrap_or_default(),
        Store::Mtp(phone) => format!("phone {}", phone.serial()),
        Store::Sftp(server) => server.place(),
        Store::Ftp(server) => server.place(),
    }
}

#[cfg(test)]
mod tests;
