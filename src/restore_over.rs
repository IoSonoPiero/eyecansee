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
//!
//! An empty folder in the way and a link to a folder step aside too, the link itself, never what it
//! leads to; a folder with something in it is not replaced.

use std::sync::Mutex;

use crate::replace::aside;
use crate::source::{Deletion, Error, Store, aside_name, is_taken, name, parent};

/// Something in the way of a restore, by its path, not ending in "/".
#[derive(Clone, Debug)]
struct Item {
    there: String,
    kind: Kind,
    /// Stepped aside: `old` is there.
    aside: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    File,
    /// An empty one.
    Folder,
    /// To a folder.
    Link,
}

impl Item {
    /// What is at `there`; an error for a folder that is not empty, which is not replaced. On a phone
    /// a folder's path without the "/" is not found (`aside`), and asking would list its folder once
    /// more.
    async fn new(op: &Store, there: String) -> Result<Item, Error> {
        let folder = format!("{there}/");
        let kind = if matches!(op, Store::Mtp(_)) || !op.is_dir(&folder).await {
            Kind::File
        } else if is_link(op, &folder).await? {
            Kind::Link
        } else if op.names(&folder).await?.is_empty() {
            Kind::Folder
        } else {
            return Err(("error-detail", std::io::Error::from(std::io::ErrorKind::DirectoryNotEmpty).to_string()));
        };
        Ok(Item { there, kind, aside: false })
    }

    /// Its hidden path while it is aside.
    fn old(&self) -> String {
        aside_name(&self.there)
    }

    /// Deleted, once aside.
    async fn delete(&self, op: &Store) -> Result<(), Error> {
        let old = self.old();
        match self.kind {
            Kind::Folder => op.remove_empty_dir(&format!("{old}/")).await,
            // Not on FTP: there the path without the "/" is that of the link, refused for a folder.
            Kind::Link if !matches!(op, Store::Ftp(_)) => op.remove_link(&old).await,
            _ => op.delete(&old, Deletion::Permanent).await,
        }
    }
}

/// Whether the folder `path` (ending in "/") is a link to one. On FTP as its listing tells: a server
/// that shows links as folders does not, and such a link is taken for the folder it leads to.
async fn is_link(op: &Store, path: &str) -> Result<bool, Error> {
    match op {
        Store::Sftp(server) => server.is_link(path).await,
        Store::Ftp(server) => Ok(server.folder_links(&parent(path)).await?.iter().any(|l| l == path)),
        _ => Ok(op.local_file(path.trim_end_matches('/')).is_some_and(|f| f.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()))),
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
    // `Store::recover`, at a listing of the folder meanwhile, would give them their names back.
    let _saving = crate::save_lock::saving(op, in_way.clone());
    let mut items = Vec::new();
    for there in in_way {
        items.push(Item::new(op, there).await?);
    }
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
                let Err(e) = item.delete(op).await else { continue };
                log!("restore: {:?}, replaced, still there as {:?}: {e:?}", item.there, item.old());
                // A folder where something came meanwhile is not deleted: it is shown.
                if item.kind != Kind::Folder || show(op, dir, std::slice::from_ref(&item)).await.is_err() {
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
