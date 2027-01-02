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
//!
//! Under gvfs an answer may be old: for seconds after a rename gvfs-mtp still says that the old name
//! is there, and a rename onto that name can delete the file that left it (#45). There nothing takes
//! the place of a file aside before its name is seen free, and the file aside is deleted only once
//! the item is seen in its place and no longer in the trash; until then it is kept, and looked at
//! again at the next listing.
//!
//! On a FAT disk pulled out within a rename two names may have the same bytes (`fat_names::shared`): a
//! file aside that may be the one that came back, or another left hidden, is shown under a free name, not
//! deleted; so is one that could not be deleted at once, as what came back may not be on the disk.

use std::collections::HashSet;
use std::sync::Mutex;

use crate::replace::aside;
use crate::source::{Deletion, Error, Store, aside_name, fat_names, name, off, parent};

/// Something in the way of a restore, by its path, not ending in "/".
#[derive(Clone, Debug)]
struct Item {
    there: String,
    kind: Kind,
    /// Stepped aside: `old` is there.
    aside: bool,
    /// A sidecar of the photo replaced that nothing takes the place of: it gets its name back.
    stays: bool,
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
        Ok(Item { there, kind, aside: false, stays: false })
    }

    /// Its hidden path while it is aside.
    fn old(&self) -> String {
        aside_name(&self.there)
    }

    /// The path to ask for it with while it is aside, a folder's and a link's ending in "/".
    fn asked(&self) -> String {
        format!("{}{}", self.old(), if self.kind == Kind::File { "" } else { "/" })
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

#[derive(Clone, Debug)]
enum Todo {
    /// The restore failed: to be seen again (`show`).
    Show,
    /// The restore is done: to be deleted, under gvfs only once these are seen to be moved.
    Delete(Vec<Sent>),
}

/// An item moved out of the trash under gvfs.
#[derive(Clone, Debug)]
struct Sent {
    from: String,
    to: String,
    size: Option<u64>,
}

static LEFT: Mutex<Vec<Left>> = Mutex::new(Vec::new());

/// How many times gvfs is asked, and how long between, before its answer is taken for old: 15 s.
const LOOKS: usize = 60;
const PAUSE: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 0 } else { 250 });

/// The items `moves` of a trash (path there, name to take in `dest`), a file alone or a photo with
/// its sidecars, put back into the folder `dest` in place of the items `in_way` there (paths, not
/// ending in "/", the photo's first), `names` those of `dest`. Where each went. The other sidecars
/// of the photo replaced are aside too meanwhile, not to stay beside the new one if the program is
/// closed halfway (`aside_back::Sides`).
pub(crate) async fn put(op: &Store, dest: &str, in_way: Vec<String>, moves: &[(&str, String)], names: &HashSet<String>) -> Result<Vec<String>, Error> {
    // Another restore's, still aside there: a file aside is never deleted for another (`aside`).
    settle(op, dest).await;
    if let Some(there) = in_way.iter().find(|t| still_left(op, dest, t)) {
        return Err(("error-exists", name(there).to_string()));
    }
    let mut stay = match in_way.first() {
        Some(photo) => crate::aside_back::sides_of(op, photo, names).await,
        None => Vec::new(),
    };
    stay.retain(|s| !in_way.contains(s) && !still_left(op, dest, s));
    // `Store::recover`, at a listing of the folder meanwhile, would give them their names back.
    let _saving = crate::save_lock::saving(op, [in_way.as_slice(), &stay].concat());
    let mut items = Vec::new();
    for there in in_way {
        items.push(Item::new(op, there).await?);
    }
    if items.first().is_some_and(|i| i.kind == Kind::File) {
        items.extend(stay.into_iter().map(|there| Item { there, kind: Kind::File, aside: false, stays: true }));
    }
    let mut sizes = Vec::new();
    for (path, _) in moves.iter().filter(|_| op.gvfs(dest)) {
        sizes.push(look(op, path).await.flatten());
    }
    let mut done = Vec::new();
    match exchange(op, dest, &mut items, moves, &mut done).await {
        Ok(()) => {
            #[cfg(test)]
            crate::aside_back::tests::in_place();
            items.retain(|i| i.aside);
            let sent: Vec<Sent> = moves.iter().zip(&done).zip(sizes).map(|(((from, _), to), size)| Sent { from: from.to_string(), to: to.clone(), size }).collect();
            for _ in 0..LOOKS {
                if moved(op, &sent).await {
                    break;
                }
                tokio::time::sleep(PAUSE).await;
            }
            let todo = if same_bytes(op, &items, &done).await { Todo::Show } else { Todo::Delete(sent) };
            finish(op, dest, items, todo).await;
            Ok(done)
        }
        Err(e) => {
            back_to_trash(op, moves, &done).await;
            crate::source::given_back(finish(op, dest, items, Todo::Show)).await;
            Err(e)
        }
    }
}

/// Whether one of `items`, aside, may be a second name of the bytes of one that came back (`done`) or of a
/// file hidden next to it (`fat_names::shared`).
async fn same_bytes(op: &Store, items: &[Item], done: &[String]) -> bool {
    let old: Vec<_> = items.iter().filter_map(|i| op.local_file(&i.old())).collect();
    let new: Vec<_> = done.iter().filter_map(|to| op.local_file(to)).collect();
    !old.is_empty() && off(move || old.iter().any(|o| new.iter().any(|n| fat_names::shared(o, Some(n))))).await.unwrap_or(true)
}

/// `items` aside; then `moves` in their places, into `done`.
async fn exchange(op: &Store, dest: &str, items: &mut [Item], moves: &[(&str, String)], done: &mut Vec<String>) -> Result<(), Error> {
    for item in items.iter_mut() {
        let r = if op.gvfs(dest) {
            aside_in_gvfs(op, dest, item).await
        } else {
            // False: gone since the folder was read.
            aside(op, &item.there, &item.old()).await.map(|there| item.aside = there)
        };
        match r {
            // Nothing takes its place: it can be left where it is.
            Err(e) if item.stays => {
                log!("restore: {:?} not aside with its photo: {e:?}", item.there);
                op.left_aside(&item.old());
            }
            r => r?,
        }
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

/// `item` aside under gvfs, its name seen free after. `replace::aside`, which takes a file already
/// under the hidden name for one a paste left and deletes it, could delete this very one, its old
/// name still said to be there: here such a file is shown (`show`).
async fn aside_in_gvfs(op: &Store, dest: &str, item: &mut Item) -> Result<(), Error> {
    let old = item.old();
    if !matches!(look(op, &old).await, Some(None)) {
        show(op, dest, std::slice::from_ref(item)).await?;
    }
    op.rename(&item.there, name(&old)).await?;
    item.aside = true;
    for _ in 0..LOOKS {
        if look(op, &item.there).await == Some(None) && matches!(look(op, &old).await, Some(Some(_))) {
            return Ok(());
        }
        tokio::time::sleep(PAUSE).await;
    }
    log!("restore: {:?} aside, its name still said to be taken: nothing put there", item.there);
    Err(("error-exists", name(&item.there).to_string()))
}

/// Whether all of `sent` are seen where they went, with their size, and no longer in the trash.
async fn moved(op: &Store, sent: &[Sent]) -> bool {
    for s in sent {
        if s.size.is_none() || look(op, &s.from).await != Some(None) || look(op, &s.to).await != Some(s.size) {
            return false;
        }
    }
    true
}

/// The size of what is at `path` of this computer, a link not followed, asked now: `Some(None)` when
/// nothing is, `None` when that cannot be told.
async fn look(op: &Store, path: &str) -> Option<Option<u64>> {
    let file = op.local_file(path)?;
    match tokio::task::spawn_blocking(move || file.symlink_metadata()).await.ok()? {
        Ok(m) => Some(Some(m.len())),
        #[cfg(test)]
        Err(_) if tests::said_there(path) => Some(Some(0)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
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
    match &todo {
        Todo::Delete(sent) if !moved(op, sent).await => {
            log!("restore: {items:?} kept aside, not sure that {sent:?} are in their places");
            left = items;
        }
        Todo::Show => {
            if let Err(e) = show(op, dir, &items).await {
                log!("restore: {items:?} still aside: {e:?}");
                left = items;
            }
        }
        Todo::Delete(_) => {
            for item in items {
                // With the photo, while that is still there.
                if item.stays {
                    if !left.is_empty() || show(op, dir, std::slice::from_ref(&item)).await.is_err() {
                        left.push(item);
                    }
                    continue;
                }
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
        left.iter().for_each(|i| op.left_aside(&i.asked()));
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
        // A stick pulled out may have neither what came back nor another name of these bytes.
        let fat = l.items.iter().any(|i| op.local_file(&i.old()).is_some_and(|f| fat_names::on_fat(&f)));
        changed |= finish(op, dir, l.items, if fat { Todo::Show } else { l.todo }).await;
    }
    changed
}

/// Whether `there` of `dir` is still to be settled (`LEFT`).
pub(crate) fn still_left(op: &Store, dir: &str, there: &str) -> bool {
    let here = place(op, dir);
    LEFT.lock().unwrap().iter().any(|l| l.place == here && l.items.iter().any(|i| i.there == there))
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
        if names.contains(name(&item.old())) || op.unlisted(&item.asked()).await {
            waiting.push(item);
        } else if item.aside && op.gvfs(dir) {
            return Err((crate::source::NOT_FOUND, item.old()));
        }
    }
    let own: Vec<String> = waiting.iter().map(|i| name(&i.there).to_string()).collect();
    let mut all = Ok(());
    for (item, new) in waiting.iter().zip(crate::aside_back::shown_as(op.count(), &names, &own)) {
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

#[cfg(all(test, target_os = "linux"))]
mod fat_tests;
#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;
