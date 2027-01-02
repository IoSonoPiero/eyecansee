//! Listings changed in place: an item deleted or renamed, a folder read again in the background,
//! with thumbnails, selection and viewer following their files.

use std::collections::{HashMap, HashSet};

use crate::source::{self, File, Listing};
use crate::App;

/// The files the listings of the folders seen keep at most, those shown apart (about 150 bytes
/// each, some 30 MB): past it the folders nothing shows are let go, and read again when visited
/// (audit 1.14: all were kept until F5).
const KEPT_FILES: usize = 200_000;

pub(crate) fn kept_files() -> usize {
    #[cfg(test)]
    return KEPT_FILES_CAP.with(std::cell::Cell::get);
    #[cfg(not(test))]
    KEPT_FILES
}

#[cfg(test)]
thread_local! {
    /// The files the listings of the folders seen keep at most (`KEPT_FILES`), lower in a test.
    pub(crate) static KEPT_FILES_CAP: std::cell::Cell<usize> = const { std::cell::Cell::new(KEPT_FILES) };
    /// Listings rebuilt without the items deleted or moved away, on this thread (audit 1.8: one
    /// for each file).
    pub(crate) static REBUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Check of 9/12 D9: the items deleted while a reading of their folder was on its way, by folder
/// (`App::deleted_while_read`), until that reading comes.
pub(crate) type ReadBefore = HashMap<String, HashSet<String>>;

impl App {
    /// Check of 9/12 D9: items deleted (`items`, as `remove_items` takes them) while a reading of
    /// their folder was on its way (`on_their_way`, `listing_pending` when the deletion was told):
    /// that reading may be from before it, and put them back in the grid until the next one, on a
    /// share of the network the timed one, seconds later. Kept for it (`without_deleted`); their
    /// folder is read once more after it (`Deleting::relist`), for what else it may lack, such as
    /// a trash the deletion made (servers and phones read again only with F5).
    pub(crate) fn deleted_while_read(&mut self, items: &[(String, bool)], on_their_way: &HashSet<String>) {
        for (path, _) in items {
            let dir = source::listed_in(path);
            if on_their_way.contains(&dir) {
                self.deleting.read_before.entry(dir.clone()).or_default().insert(path.clone());
                self.deleting.relist.insert(dir);
            }
        }
    }

    /// The listing `r` of `dir` that came, without the items deleted while it was on its way
    /// (`deleted_while_read`), forgotten with it whatever it is: a later reading is shown as it
    /// comes (a file made again with the same name).
    pub(crate) fn without_deleted(&mut self, dir: &str, r: Result<Listing, source::Error>) -> Result<Listing, source::Error> {
        let gone = self.deleting.read_before.remove(dir);
        r.map(|l| match gone {
            Some(gone) => without(l, &gone),
            None => l,
        })
    }

    /// Item deleted: out of the listing, as if read again. A deleted folder also takes the
    /// listings under it, and the current folder if it was inside. `to_trash`: moved into the
    /// trash folder next to it, whose button appears if it was not there (phones and servers have
    /// no watcher to tell).
    pub(crate) fn remove_item(&mut self, path: &str, to_trash: bool) {
        self.remove_items(&[(path.to_string(), to_trash)]);
    }

    /// `remove_item` for each of `items` (`(path, to_trash)`), with the listing of each folder
    /// rebuilt once for all its items: it was copied whole and swapped once for each file
    /// deleted or moved away (audit 1.8).
    pub(crate) fn remove_items(&mut self, items: &[(String, bool)]) {
        let mut folders: Vec<(String, Vec<&(String, bool)>)> = Vec::new();
        for item in items {
            let (path, to_trash) = (&item.0, item.1);
            self.marked.remove(path);
            #[cfg(feature = "pdf")]
            self.pdf.forget_place(path);
            let trash = format!("{}{}/", source::parent(path), source::TRASH_DIR);
            let dir = source::listed_in(path);
            self.listings.retain(|k, _| !(path.ends_with('/') && k.starts_with(path.as_str())) && !(to_trash && *k == trash));
            if left_inside(&self.dir, path) {
                self.listings.remove(&dir);
                self.set_dir(dir);
                continue;
            }
            match folders.iter_mut().find(|(d, _)| *d == dir) {
                Some((_, of_dir)) => of_dir.push(item),
                None => folders.push((dir, vec![item])),
            }
        }
        for (dir, of_dir) in folders {
            let Some(Ok(l)) = self.listings.get(&dir) else { continue };
            #[cfg(test)]
            REBUILT.with(|n| n.set(n.get() + 1));
            let gone: HashSet<&str> = of_dir.iter().map(|(p, _)| p.as_str()).collect();
            // In their order, as one at a time: the last moved into a trash names it.
            let trash = of_dir.iter().fold(l.trash.clone(), |t, (path, to_trash)| match to_trash {
                true => Some(format!("{}{}/", source::parent(path), source::TRASH_DIR)),
                false => t.filter(|t| t != path),
            });
            let new = Listing {
                dirs: l.dirs.iter().filter(|d| !gone.contains(d.as_str())).cloned().collect(),
                dir_dates: l.dir_dates.iter().filter(|(d, _)| !gone.contains(d.as_str())).map(|(d, m)| (d.clone(), m.clone())).collect(),
                files: l.files.iter().filter(|f| !gone.contains(f.path.as_str())).cloned().collect(),
                trash,
                leftovers: Vec::new(),
                cut_short: Vec::new(),
                trashed: l.trashed.iter().filter(|f| !gone.contains(f.path.as_str())).cloned().collect(),
                unseen: l.unseen.clone(),
                kinds: Default::default(),
                missing: l.missing,
                above: None,
                made: l.made,
            };
            self.filter_removed(&dir, &gone);
            self.swap_listing(&dir, new);
        }
    }

    /// A listing in place of none or of an error, as it came: the thumbnail queue copies the files
    /// again, it kept those of the listing before the error. An error in place of the open
    /// folder's listing keeps that listing aside (`before_error`): read fine again (a phone
    /// locked, then unlocked), selection, viewer, zoom, turns and images follow their files from
    /// it, as after any other reading (`swap_listing`); they stayed by position, and Delete or
    /// Save acted on the file now there (R12N). With none to follow from, the images kept by
    /// position are dropped with a new generation (audit 28/11, R12).
    pub(crate) fn insert_listing(&mut self, dir: &str, r: Result<Listing, String>) {
        if dir == self.dir
            && let Some(loader) = &self.loader
        {
            loader.forget_thumb_files();
        }
        let open = dir == self.dir;
        if let Ok(new) = r {
            match self.before_error.take_if(|(d, _)| open && d == dir) {
                Some((_, old)) => {
                    self.listings.insert(dir.to_string(), Ok(old));
                    self.swap_listing(dir, new);
                }
                None => self.insert_read(dir, new),
            }
            return;
        }
        if let Some(Ok(old)) = self.listings.insert(dir.to_string(), r)
            && open
        {
            self.before_error = Some((dir.to_string(), old));
        }
    }

    /// `insert_listing` of a listing read fine, with none to follow its files from.
    fn insert_read(&mut self, dir: &str, new: Listing) {
        let before = self.listings.insert(dir.to_string(), Ok(new));
        if dir == self.dir {
            if let Some(Err(_)) = before {
                self.drop_images();
                self.meta = None;
            }
            self.marks_shown();
        }
    }

    /// The images and thumbnails of the open folder, kept by position, dropped with the requests
    /// on their way (a new generation): the positions are of other files now.
    pub(crate) fn drop_images(&mut self) {
        if let Some(loader) = &self.loader {
            self.generation = loader.next_generation();
        }
        self.thumbs.clear();
        self.thumb_state.generated.clear();
        self.thumb_state.thumb_infos.clear();
        self.thumb_state.info_asked.clear();
        self.thumb_state.info_retried.clear();
        self.thumb_state.thumb_queue_key = None;
        self.full.clear();
        self.pending.clear();
    }

    /// Past `KEPT_FILES` files in the listings, the folders nothing shows are let go: all but the
    /// open one, those on the way to it, and those open in the left panel, whose subfolders it
    /// draws. One let go is read again when visited, as a folder not seen before.
    pub(crate) fn let_go_listings(&mut self, ctx: &eframe::egui::Context) {
        let held: usize = self.listings.values().flatten().map(|l| l.files.len()).sum();
        if held <= kept_files() {
            return;
        }
        let open = self.open_in_tree(ctx);
        let (before, here) = (self.listings.len(), &self.dir);
        self.listings.retain(|k, _| here.starts_with(k.as_str()) || open.contains(k));
        log!("listings: {held} files held, {} folders let go", before - self.listings.len());
    }

    /// The folders open in the left panel, whose subfolders it draws.
    fn open_in_tree(&self, ctx: &eframe::egui::Context) -> HashSet<String> {
        let open = |id| eframe::egui::collapsing_header::CollapsingState::load(ctx, id).is_some_and(|s| s.is_open());
        self.tree_rows.iter().filter(|(id, _)| open(*id)).map(|(_, dir)| dir.clone()).collect()
    }

    /// The folders a move changed and could not take away, as they hold something it left (`left`),
    /// from the folder its items were in (`from`) down: those above it did not change. Read again
    /// in place if open in the left panel: with its listing dropped, the tree got shorter and
    /// scrolled to its top (P241 of the 0.80.0). The others are let go, and read when visited. Not
    /// the open folder nor `to`, the destination: `on_pasted` reads those again.
    pub(crate) fn reread_left(&mut self, ctx: &eframe::egui::Context, from: &str, to: &str, left: &[String]) {
        let holds = |k: &str| k.starts_with(from) && left.iter().any(|l| l.starts_with(k));
        let changed: Vec<String> = self.listings.keys().filter(|k| **k != self.dir && *k != to && holds(k)).cloned().collect();
        if changed.is_empty() {
            return;
        }
        let open = self.open_in_tree(ctx);
        for dir in changed {
            if open.contains(&dir) {
                self.relist(dir);
            } else {
                self.listings.remove(&dir);
            }
        }
    }

    /// Item renamed: its folder is read again (its place in the order may change) and the item is
    /// selected under its new name, not what took its old place; if the current folder was inside
    /// a renamed one, it follows the new name.
    pub(crate) fn renamed(&mut self, old: &str, new: &str) {
        self.marked.remove(old);
        self.filter_renamed(old, new);
        self.pixels_renamed(old, new);
        let dir = source::parent(old);
        if dir == self.dir {
            self.select_after = Some(new.to_string());
            self.grid_only = self.select_after.clone();
        }
        // The listing has the new name until it is read again: the viewer on the file renamed (F2)
        // follows it there with its zoom and turns not saved (`swap_listing`), as do the thumbnail
        // and Ctrl+Z. They were dropped, or went to the image that took its place (audit 1.5, #198).
        if let Some(Ok(l)) = self.listings.get_mut(&dir)
            && let Some(f) = l.files.iter_mut().find(|f| f.path == old)
        {
            f.path = new.to_string();
            // Maybe into another kind (a.jpg to a.mp4): counted again.
            l.kinds = Default::default();
            // The thumbnails asked by the new name.
            if let Some(loader) = &self.loader {
                loader.forget_thumb_files();
            }
            self.thumb_state.thumb_queue_key = None;
        }
        self.turn_steps.renamed(old, new);
        if self.turn_of.as_deref() == Some(old) {
            self.turn_of = Some(new.to_string());
        }
        self.frames.renamed(&self.base, old, new);
        // Its own size follows it too: the zoom's percentages count it (D11 of 16/12).
        if let Some(size) = self.own_sizes.remove(old) {
            self.own_sizes.insert(new.to_string(), size);
        }
        // A PDF stays where it was read, not where another one with that name was.
        #[cfg(feature = "pdf")]
        {
            let place = self.pdf.places.remove(old);
            [old, new].iter().for_each(|p| self.pdf.forget_place(p));
            self.pdf.places.extend(place.map(|p| (new.to_string(), p)));
        }
        if old.ends_with('/') {
            self.listings.retain(|k, _| !k.starts_with(old));
            if self.dir.starts_with(old) {
                let current = format!("{new}{}", &self.dir[old.len()..]);
                self.listings.remove(&dir);
                self.set_dir(current);
                return;
            }
        }
        self.relist(dir);
    }

    /// Reads a folder again in the background; the new listing replaces the old one in place.
    pub(crate) fn relist(&mut self, dir: String) {
        let Some(loader) = &self.loader else { return };
        if self.listing_pending.insert(dir.clone()) {
            self.relisting.insert(dir.clone());
            loader.list(dir);
        } else {
            // The one on its way may be from before: a trash emptied while a restore read the
            // folder came back in the grid, empty (seen on USB sticks on Windows).
            self.relist_again.insert(dir);
        }
    }

    /// New listing of a folder already shown (image deleted, folder changed on disk). Thumbnails
    /// and viewer images are kept by position: they follow their file to its new place, so the
    /// next image in the viewer is already there; those of files gone or changed are dropped.
    /// Selection and viewer follow their item; if it is gone, what took its place.
    /// Requests in flight carry the old positions: a new generation drops them and they are asked again.
    pub(crate) fn swap_listing(&mut self, dir: &str, new: Listing) {
        let Some(Ok(old)) = self.listings.insert(dir.to_string(), Ok(new)) else { return };
        if dir != self.dir {
            return;
        }
        let Some(Ok(new)) = self.listings.get(dir) else { return };
        // A folder just made, or the file the editor saved last, is selected instead; the
        // editor's only once it is closed (`select_saved`): until then the viewer stays on the
        // image being edited, and so does the window's title (issue #98). Kept until a listing
        // has it: one read before it was written must not drop it (Save as… from the viewer).
        let select = if self.editor.is_some() { None } else { self.select_after.as_deref() };
        let s_viewing = self.viewing;
        let state = Follow {
            selected: self.selected,
            anchor: self.anchor,
            cursor: self.cursor,
            viewing: self.viewing,
            zoom_of: self.zoom_of,
            generated: std::mem::take(&mut self.thumb_state.generated),
            grid_only: select.is_some() && select == self.grid_only.as_deref(),
        };
        let f = follow(&old, new, state, select);
        fn remap<T>(map: &mut HashMap<usize, T>, moved: &HashMap<usize, usize>) {
            *map = map.drain().filter_map(|(k, v)| Some((*moved.get(&k)?, v))).collect();
        }
        // The file in the viewer changed (written over, or on the disk): its picture, dropped
        // here, stays until read again, not "Loading" in its place (RF).
        let read_again = s_viewing.filter(|v| !f.moved.contains_key(v)).and_then(|v| Some((v, old.files.get(v)?.path.clone()))).filter(|(_, p)| new.files.iter().any(|n| n.path == *p));
        if let Some((v, path)) = read_again {
            self.hold_read_again(v, path);
        }
        remap(&mut self.thumbs, &f.moved);
        remap(&mut self.full, &f.moved);
        if f.made {
            (self.select_after, self.grid_only) = (None, None);
        }
        self.scroll_to_selected |= f.made;
        if f.drop_turn {
            self.turn = Default::default();
        }
        let s = f.state;
        (self.selected, self.anchor, self.cursor, self.viewing, self.zoom_of, self.thumb_state.generated) =
            (s.selected, s.anchor, s.cursor, s.viewing, s.zoom_of, s.generated);
        self.meta = self.meta.take().and_then(|(i, m)| Some((*f.moved.get(&i)?, m)));
        if let Some(loader) = &self.loader {
            self.generation = loader.next_generation();
        }
        // The details on their way are of the generation before, dropped when they come: asked
        // again, or their files stayed with their size only (MIN, 16/12).
        self.thumb_state.info_asked.clear();
        self.thumb_state.thumb_queue_key = None;
        self.pending.clear();
        self.meta_asked = None;
    }

    /// The editor closed: the file it saved last (`select_after`), if already listed, is selected
    /// and shown by an open viewer (issue #98); if not yet, the next listing selects it.
    pub(crate) fn select_saved(&mut self) {
        let Some(Ok(l)) = self.listings.get(&self.dir) else { return };
        let Some(i) = self.select_after.as_deref().and_then(|p| place(l, p)) else { return };
        let grid_only = self.select_after == self.grid_only;
        let file = i.checked_sub(l.dirs.len()).filter(|_| !grid_only);
        (self.select_after, self.grid_only) = (None, None);
        (self.selected, self.cursor, self.scroll_to_selected) = (i, true, true);
        if self.viewing.is_some() && file.is_some() && self.viewing != file {
            self.viewing = file;
            self.turn = Default::default();
        }
    }
}

/// What follows its item by position when a listing takes the place of another (`swap_listing`):
/// grid items (folders, then files) for `selected` and `anchor`, files for the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Follow {
    pub(crate) selected: usize,
    /// Where a Shift range starts (`mark_range`).
    pub(crate) anchor: usize,
    pub(crate) cursor: bool,
    pub(crate) viewing: Option<usize>,
    pub(crate) zoom_of: Option<usize>,
    /// Files whose thumbnail is done.
    pub(crate) generated: HashSet<usize>,
    /// The item to select is the grid's alone (`App::grid_only`): the viewer stays on its file.
    pub(crate) grid_only: bool,
}

/// `Follow` once `old` is replaced by `new`, and what else changes with it.
#[derive(Debug)]
pub(crate) struct Followed {
    pub(crate) state: Follow,
    /// Files unchanged, old position to new: their images are still good.
    pub(crate) moved: HashMap<usize, usize>,
    /// `select` was found: selected (and shown by the viewer), to scroll to.
    pub(crate) made: bool,
    /// The viewer goes to another file saved: its turns not saved go.
    pub(crate) drop_turn: bool,
}

/// Selection and viewer follow their item from `old` to `new`; if it is gone, what took its place.
/// `select`: an item to select instead (a folder just made, a file saved), if `new` has it.
pub(crate) fn follow(old: &Listing, new: &Listing, s: Follow, select: Option<&str>) -> Followed {
    let (to, moved) = moves(old, new);
    let generated = s.generated.iter().filter_map(|k| moved.get(k).copied()).collect();
    let (ndirs, n) = (new.dirs.len(), new.files.len());
    let file_at = |i: usize| to.get(i).copied().flatten();
    let item_at = |i: usize| match old.dirs.get(i) {
        Some(d) => new.dirs.iter().position(|x| x == d),
        None => file_at(i - old.dirs.len()).map(|j| ndirs + j),
    };
    let followed = item_at(s.selected);
    let made = select.and_then(|p| place(new, p));
    let selected = made.or(followed).unwrap_or(s.selected).min((ndirs + n).saturating_sub(1));
    let cursor = (s.cursor || made.is_some()) && ndirs + n > 0;
    // The viewer goes to that file: what was just saved is what is shown. Not to one pasted or
    // renamed: it stays on its own, with its turns not saved (audit N51.1).
    let copy = made.filter(|_| !s.grid_only).and_then(|m| m.checked_sub(ndirs));
    // A file saved (a copy, or the one shown written again) is shown as it is; the file shown,
    // renamed and otherwise unchanged (same size and date), keeps its turns.
    let unchanged = s.viewing.and_then(|v| moved.get(&v).copied());
    let drop_turn = s.viewing.is_some() && copy.is_some() && copy != unchanged;
    let viewing = s.viewing.filter(|_| n > 0).map(|v| copy.unwrap_or_else(|| file_at(v).unwrap_or(v.min(n - 1))));
    // The viewer's zoom and turns, and the metadata read, follow their file too: with a new
    // file before it the image looked like another one, its turns not saved were dropped
    // and the date taken became the file's.
    let zoom_of = s.zoom_of.and_then(file_at);
    // The anchor of Shift+click too: by position, after a file new before it the range marked
    // from it was shifted by one (audit 1.15).
    let anchor = item_at(s.anchor).unwrap_or(s.anchor).min((ndirs + n).saturating_sub(1));
    let state = Follow { selected, anchor, cursor, viewing, zoom_of, generated, grid_only: false };
    Followed { state, moved, made: made.is_some(), drop_turn }
}

/// What a listing read fine does to the one kept for its folder.
#[derive(Debug, PartialEq)]
pub(crate) enum Arrival {
    /// The first one: it goes in as it is.
    Insert,
    /// It takes the place of the one kept, the files followed by their path (`swap_listing`):
    /// whenever there is one. It depended on the mark of a reading again, gone when two readings
    /// followed each other, and F5 in the viewer had none (audit 1.3).
    Swap,
    /// The same as the one kept, with nothing to select in it: nothing changes, neither the
    /// selection nor the thumbnails on their way (a folder read again going back into it, audit 1.7).
    Keep,
}

/// `Arrival` of `new`, `kept` being what its folder has. `select`: an item to select once a
/// listing has it (`swap_listing`).
pub(crate) fn arrival(kept: Option<&Result<Listing, String>>, new: &Listing, select: Option<&str>) -> Arrival {
    match kept {
        Some(Ok(old)) if same(old, new) && select.and_then(|p| place(new, p)).is_none() => Arrival::Keep,
        Some(Ok(_)) => Arrival::Swap,
        _ => Arrival::Insert,
    }
}

/// The same listing, item by item.
fn same(a: &Listing, b: &Listing) -> bool {
    let files = |x: &[File], y: &[File]| x.len() == y.len() && x.iter().zip(y).all(|(f, g)| f.path == g.path && f.size == g.size && f.modified == g.modified);
    a.made == b.made && a.dirs == b.dirs && a.dir_dates == b.dir_dates && files(&a.files, &b.files) && a.trash == b.trash && files(&a.leftovers, &b.leftovers) && files(&a.trashed, &b.trashed) && a.unseen == b.unseen
}

/// Where the files of `old` are in `new` (positions among the images): every file still there,
/// by its path, and those unchanged too (same size and date), whose images are still good.
fn moves(old: &Listing, new: &Listing) -> (Vec<Option<usize>>, HashMap<usize, usize>) {
    let at: HashMap<&str, usize> = new.files.iter().enumerate().map(|(i, f)| (f.path.as_str(), i)).collect();
    let to: Vec<Option<usize>> = old.files.iter().map(|f| at.get(f.path.as_str()).copied()).collect();
    let moved = (old.files.iter().zip(&to).enumerate())
        .filter_map(|(i, (f, j))| j.filter(|&j| new.files[j].size == f.size && new.files[j].modified == f.modified).map(|j| (i, j)))
        .collect();
    (to, moved)
}

/// `l` without the items `gone` (`App::without_deleted`): folders, files and Android's trashed files.
fn without(mut l: Listing, gone: &HashSet<String>) -> Listing {
    l.dirs.retain(|d| !gone.contains(d));
    l.dir_dates.retain(|d, _| !gone.contains(d));
    l.files.retain(|f| !gone.contains(&f.path));
    l.trashed.retain(|f| !gone.contains(&f.path));
    l
}

/// Whether the folder open `dir` goes with the item `path` removed (it was inside it).
/// A file whose name starts the folder's (`a/IMG_1.jpg`, `a/IMG_1.jpg.bak/`) is not it: the grid
/// went up to the folder above (audit 1.15).
fn left_inside(dir: &str, path: &str) -> bool {
    path.ends_with('/') && dir.starts_with(path)
}

/// The item of `path` in a listing: folders first, then files.
pub(crate) fn place(l: &Listing, path: &str) -> Option<usize> {
    l.dirs.iter().position(|d| d == path).or_else(|| l.files.iter().position(|f| f.path == path).map(|j| l.dirs.len() + j))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Folders come before files: a file's item counts the folders first.
    #[test]
    fn place_of_folders_and_files() {
        let file = |p: &str| File { path: p.into(), size: 1, modified: String::new() };
        let l = Listing { dirs: vec!["p/sub/".into()], files: vec![file("p/a.jpg"), file("p/a (edited).jpg")], ..Default::default() };
        assert_eq!(place(&l, "p/sub/"), Some(0));
        assert_eq!(place(&l, "p/a (edited).jpg"), Some(2));
        assert_eq!(place(&l, "p/gone.jpg"), None);
    }

    /// A file new before the one viewed moves it one place on, a file gone one place back: it
    /// is followed by its path (zoom, turns not saved, metadata), its images only if unchanged.
    #[test]
    fn files_followed_to_their_new_place() {
        let file = |p: &str, size| File { path: p.into(), size, modified: "2026-11-14".into() };
        let listing = |files: Vec<File>| Listing { files, ..Default::default() };
        let old = listing(vec![file("p/b.jpg", 1), file("p/q.jpg", 2), file("p/z.jpg", 3)]);
        let added = listing(vec![file("p/a.jpg", 9), file("p/b.jpg", 1), file("p/q.jpg", 2), file("p/z.jpg", 4)]);
        let (to, moved) = moves(&old, &added);
        assert_eq!(to, [Some(1), Some(2), Some(3)]);
        assert_eq!(moved, HashMap::from([(0, 1), (1, 2)]), "z.jpg changed: its images are dropped");
        let removed = listing(vec![file("p/q.jpg", 2), file("p/z.jpg", 3)]);
        let (to, moved) = moves(&old, &removed);
        assert_eq!(to, [None, Some(0), Some(1)]);
        assert_eq!(moved, HashMap::from([(1, 0), (2, 1)]));
        let after = listing(vec![file("p/b.jpg", 1), file("p/q.jpg", 2), file("p/z.jpg", 3), file("p/zeta.jpg", 5)]);
        assert_eq!(moves(&old, &after).0, [Some(0), Some(1), Some(2)]);
    }

    /// Audit 1.15 (a): a file removed whose name starts the open folder's (`a/IMG_1.jpg` and
    /// `a/IMG_1.jpg.bak/`) is not a folder the open one was inside: the grid stays where it is.
    #[test]
    fn file_removed_is_not_the_folder_open() {
        assert!(!left_inside("a/IMG_1.jpg.bak/", "a/IMG_1.jpg"), "a file is not a folder");
        assert!(left_inside("a/IMG_1.jpg.bak/", "a/IMG_1.jpg.bak/"));
        assert!(left_inside("a/b/c/", "a/b/"));
        assert!(!left_inside("a/bc/", "a/b/"));
    }

    /// Audit 1.15 (b): the anchor of Shift+click follows its item, as the selection: with a file
    /// new before it, or one gone, the range marked from it is not shifted by one.
    #[test]
    fn anchor_follows_its_item() {
        let file = |p: &str| File { path: p.into(), size: 1, modified: "2026-11-22".into() };
        let listing = |files: Vec<File>| Listing { dirs: vec!["p/sub/".into()], files, ..Default::default() };
        let old = listing(vec![file("p/b.jpg"), file("p/c.jpg"), file("p/d.jpg")]);
        let added = listing(vec![file("p/a.jpg"), file("p/b.jpg"), file("p/c.jpg"), file("p/d.jpg")]);
        let state = Follow { selected: 3, anchor: 2, cursor: true, ..Default::default() };
        let f = follow(&old, &added, state.clone(), None);
        assert_eq!((f.state.selected, f.state.anchor), (4, 3), "d.jpg selected and the anchor on c.jpg, one on");
        let removed = listing(vec![file("p/c.jpg"), file("p/d.jpg")]);
        let f = follow(&old, &removed, state.clone(), None);
        assert_eq!((f.state.selected, f.state.anchor), (2, 1), "b.jpg gone: both one back");
        let f = follow(&old, &removed, Follow { anchor: 1, ..state.clone() }, None);
        assert_eq!(f.state.anchor, 1, "the anchor's b.jpg gone: what took its place");
        let f = follow(&old, &listing(vec![file("p/b.jpg")]), Follow { anchor: 3, ..state.clone() }, None);
        assert_eq!(f.state.anchor, 1, "past the end: the last item");
        let f = follow(&old, &listing(vec![]), Follow { anchor: 0, ..state }, None);
        assert_eq!(f.state.anchor, 0, "on the folder, still there");
    }

    /// Audit 1.16: the viewer, its zoom and the thumbnails done follow their file when a listing
    /// takes the place of another (a file new, deleted or renamed). With its file gone the viewer
    /// shows what took its place, the last file past the end, nothing in a folder left without
    /// files; the zoom of a file gone goes with it.
    #[test]
    fn viewer_follows_its_file() {
        let file = |p: &str| File { path: p.into(), size: 1, modified: "2026-12-04".into() };
        let listing = |files: Vec<File>| Listing { dirs: vec!["p/sub/".into()], files, ..Default::default() };
        let old = listing(vec![file("p/b.jpg"), file("p/c.jpg"), file("p/d.jpg")]);
        // The viewer on c.jpg (file 1, item 2), its zoom too, the three thumbnails done.
        let on_c = Follow { selected: 2, anchor: 2, cursor: true, viewing: Some(1), zoom_of: Some(1), generated: HashSet::from([0, 1, 2]), grid_only: false };
        let added = listing(vec![file("p/a.jpg"), file("p/b.jpg"), file("p/c.jpg"), file("p/d.jpg")]);
        let f = follow(&old, &added, on_c.clone(), None);
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of), (3, Some(2), Some(2)), "a.jpg new before c.jpg: all one on");
        assert_eq!(f.state.generated, HashSet::from([1, 2, 3]));
        assert!(f.state.cursor && !f.made && !f.drop_turn);
        // c.jpg deleted: d.jpg took its place; the zoom was of c.jpg.
        let deleted = listing(vec![file("p/b.jpg"), file("p/d.jpg")]);
        let f = follow(&old, &deleted, on_c.clone(), None);
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of), (2, Some(1), None), "d.jpg in the place of c.jpg");
        assert_eq!(f.state.generated, HashSet::from([0, 1]), "the thumbnails of b.jpg and d.jpg, at their new places");
        // The last file deleted: the one before it, now the last.
        let on_d = Follow { selected: 3, anchor: 3, viewing: Some(2), zoom_of: Some(2), ..on_c.clone() };
        let f = follow(&old, &listing(vec![file("p/b.jpg"), file("p/c.jpg")]), on_d, None);
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of), (2, Some(1), None), "c.jpg, the last now");
        // No file left: no viewer; the selection on the folder, still there.
        let f = follow(&old, &listing(vec![]), on_c.clone(), None);
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of, f.state.cursor), (0, None, None, true));
        assert!(f.state.generated.is_empty());
        // Nothing left at all: no selection shown.
        let f = follow(&old, &Listing::default(), on_c.clone(), None);
        assert_eq!((f.state.selected, f.state.anchor, f.state.viewing, f.state.cursor), (0, 0, None, false));
        // c.jpg renamed z.jpg (`App::renamed` changes the listing kept in place), sorted last: the
        // viewer and its zoom follow it, with its turns not saved (same size and date).
        let renamed_in_place = listing(vec![file("p/b.jpg"), file("p/z.jpg"), file("p/d.jpg")]);
        let sorted = listing(vec![file("p/b.jpg"), file("p/d.jpg"), file("p/z.jpg")]);
        let f = follow(&renamed_in_place, &sorted, on_c, Some("p/z.jpg"));
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of), (3, Some(2), Some(2)), "on z.jpg");
        assert!(f.made && !f.drop_turn, "the file shown, renamed, keeps its turns");
    }

    /// Audit 1.16: an item to select once a listing has it (`select_after`: a folder just made, a
    /// file saved). A file is shown by the viewer too, and the turns not saved of the file shown
    /// before go, unless it is the same file unchanged; a folder moves only the selection.
    #[test]
    fn what_was_saved_is_selected_and_shown() {
        let file = |p: &str, size| File { path: p.into(), size, modified: "2026-12-04".into() };
        let listing = |dirs: &[&str], files: Vec<File>| Listing { dirs: dirs.iter().map(|d| d.to_string()).collect(), files, ..Default::default() };
        let old = listing(&["p/sub/"], vec![file("p/b.jpg", 1), file("p/c.jpg", 1)]);
        let on_c = Follow { selected: 2, anchor: 2, cursor: true, viewing: Some(1), zoom_of: Some(1), generated: HashSet::new(), grid_only: false };
        // A copy saved next to it: selected and shown, the turns of c.jpg go.
        let copy = listing(&["p/sub/"], vec![file("p/b.jpg", 1), file("p/b (edited).jpg", 2), file("p/c.jpg", 1)]);
        let f = follow(&old, &copy, on_c.clone(), Some("p/b (edited).jpg"));
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of), (2, Some(1), Some(2)), "the copy shown, the zoom still of c.jpg");
        assert!(f.made && f.drop_turn);
        // c.jpg itself written again (a new size): shown as it is now.
        let again = listing(&["p/sub/"], vec![file("p/b.jpg", 1), file("p/c.jpg", 5)]);
        let f = follow(&old, &again, on_c.clone(), Some("p/c.jpg"));
        assert_eq!((f.state.selected, f.state.viewing), (2, Some(1)));
        assert!(f.made && f.drop_turn, "the turns were over what c.jpg was");
        // A folder made: selected; the viewer stays on c.jpg, with its turns.
        let made = listing(&["p/new/", "p/sub/"], vec![file("p/b.jpg", 1), file("p/c.jpg", 1)]);
        let f = follow(&old, &made, Follow { cursor: false, ..on_c.clone() }, Some("p/new/"));
        assert_eq!((f.state.selected, f.state.viewing, f.state.cursor), (0, Some(1), true), "the new folder, the viewer on c.jpg");
        assert!(f.made && !f.drop_turn);
        // Not listed yet (read before it was written): nothing made, the selection follows its file.
        let f = follow(&old, &made, on_c.clone(), Some("p/later.jpg"));
        assert_eq!((f.state.selected, f.state.viewing), (3, Some(1)));
        assert!(!f.made && !f.drop_turn);
        // Audit N51.1: a file pasted, or another one renamed, is selected in the grid; the viewer stays
        // on c.jpg, with its turns.
        let f = follow(&old, &copy, Follow { grid_only: true, ..on_c.clone() }, Some("p/b (edited).jpg"));
        assert_eq!((f.state.selected, f.state.viewing, f.state.zoom_of), (2, Some(2), Some(2)), "the viewer left c.jpg");
        assert!(f.made && !f.drop_turn);
        // With no viewer, nothing to drop.
        let f = follow(&old, &copy, Follow { viewing: None, ..on_c }, Some("p/b (edited).jpg"));
        assert_eq!(f.state.viewing, None);
        assert!(f.made && !f.drop_turn);
    }

    /// A folder of this run with PNG images of the sizes given, as `name.png`.
    fn sized(folder: &str, images: &[(&str, u32, u32)]) -> std::path::PathBuf {
        let dir = crate::audit_family_1::folder(folder, &[]);
        for (name, w, h) in images {
            image::DynamicImage::new_rgb8(*w, *h).save(dir.join(name)).unwrap();
        }
        dir
    }

    /// The listing of the app's open folder with `names` in it, in this order, as the loader
    /// sends it.
    fn listed(h: &crate::audit_family_1::Harness, names: &[&str]) -> crate::loader::Msg {
        let files = names.iter().map(|n| File { path: format!("{}{n}", h.app.dir), size: 1, modified: String::new() }).collect();
        crate::loader::Msg::Listed(h.app.base.clone(), h.app.dir.clone(), Ok(Listing { files, ..Default::default() }))
    }

    /// Audit 1.3: a folder read again while a reading of it is on its way (`relist_again`): the
    /// second listing came in as it was, without the selection following its file, and with
    /// the mark of the reading already gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn second_listing_followed() {
        if crate::audit_family_1::own_folder("listing::tests::second_listing_followed") {
            return;
        }
        let dir = sized("second-listing", &[("b.png", 8, 6), ("c.png", 8, 6)]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        (h.app.selected, h.app.anchor, h.app.cursor) = (1, 1, true);
        // The first listing is in (its mark gone), the second on its way.
        let here = h.app.dir.clone();
        h.app.relisting.remove(&here);
        h.app.listing_pending.insert(here.clone());
        h.app.tx.send(listed(&h, &["a.png", "b.png", "c.png"])).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.files().len(), 3);
        assert_eq!((h.app.selected, h.app.anchor), (2, 2), "the selection stayed on b.png, not on c.png");
    }

    /// Audit 1.16: a folder asked again while a reading of it is on its way (`relist_again`) is
    /// read once more when that one comes in, which may be from before the change. Here the
    /// reading on its way lacks b.png: alone it stays in the grid, asked again it does not.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn asked_again_while_on_its_way_read_once_more() {
        if crate::audit_family_1::own_folder("listing::tests::asked_again_while_on_its_way_read_once_more") {
            return;
        }
        let dir = sized("asked-again", &[("a.png", 8, 6), ("b.png", 8, 6)]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        h.app.listing_pending.insert(here.clone());
        h.app.tx.send(listed(&h, &["a.png"])).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.files().len(), 1, "nothing asked the folder again: the reading as it came");
        assert!(h.app.listing_pending.is_empty() && !h.app.relist_again.contains(&here), "no reading more on its way");
        h.app.listing_pending.insert(here.clone());
        h.app.relist(here.clone());
        assert!(h.app.relist_again.contains(&here), "asked again while one is on its way");
        h.app.tx.send(listed(&h, &["a.png"])).unwrap();
        h.frame(Vec::new());
        assert!(!h.app.relist_again.contains(&here), "the reading once more started");
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "b.png back, read once more");
        assert!(!h.app.relisting.contains(&here), "the mark of the reading gone with it");
    }

    /// SALVGR: the folder read again just while a Save has put the original away and its new file is
    /// not yet in its place: the viewer stays open on its file, the only one of the folder or not,
    /// and the selection of the grid too. The save failed and the file really gone: the viewer goes
    /// as at any reading without it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_reading_in_the_middle_of_a_save_keeps_viewer_and_selection() {
        if crate::audit_family_1::own_folder("listing::tests::a_reading_in_the_middle_of_a_save_keeps_viewer_and_selection") {
            return;
        }
        let (alone, three) = ([("b.png", 8, 6)], [("a.png", 8, 6), ("b.png", 8, 6), ("c.png", 8, 6)]);
        for (name, files, viewer, back) in [("mid-save-alone", &alone[..], true, true), ("mid-save-three", &three[..], true, true), ("mid-save-grid", &three[..], false, true), ("mid-save-gone", &alone[..], true, false)] {
            let dir = sized(name, files);
            let mut h = crate::audit_family_1::Harness::new(&dir);
            h.until(|a| a.files().len() == files.len() && a.listing_pending.is_empty(), "listed");
            // Its events would read the folder at any moment: here it is read when asked.
            h.app.watcher = None;
            let at = h.app.files().iter().position(|f| f.path.ends_with("b.png")).unwrap();
            let path = h.app.files()[at].path.clone();
            (h.app.selected, h.app.cursor) = (at, true);
            if viewer {
                h.app.activate(at);
                h.until(|a| a.zoom_of == Some(at), "b.png shown");
            }
            let save = crate::save_lock::saving(&h.app.loader.as_ref().unwrap().store(), vec![path.clone()]);
            let (file, new) = (dir.join("b.png"), dir.join(".b.png.eyecansee-new"));
            std::fs::rename(&file, &new).unwrap();
            let here = h.app.dir.clone();
            h.app.relist(here.clone());
            h.until(|a| a.listing_pending.is_empty() || crate::save_lock::waited_for(&here), "the folder read");
            if back {
                std::fs::rename(&new, &file).unwrap();
            } else {
                std::fs::remove_file(&new).unwrap();
            }
            drop(save);
            h.until(|a| a.listing_pending.is_empty(), "the listing come");
            h.frame(Vec::new());
            let on = |i: Option<usize>| i.and_then(|i| h.app.files().get(i)).map(|f| f.path.clone());
            if back {
                assert_eq!(on(Some(h.app.selected)), Some(path.clone()), "{name}: the selection");
                assert_eq!(on(h.app.viewing), viewer.then_some(path), "{name}: the viewer");
                assert_eq!(h.app.files().len(), files.len(), "{name}");
            } else {
                assert_eq!((h.app.viewing, h.app.files().len()), (None, 0), "{name}: still there");
            }
            assert!(h.app.notice.is_none(), "{name}: {:?}", h.app.notice.as_ref().map(|n| &n.text));
        }
    }

    /// Check of 9/12 D9: a file deleted while a reading of its folder was on its way (on a share
    /// of the network the timed one) came back in the grid with that reading, read before the
    /// deletion, until the next one, seconds later. It stays out, and the folder is read once more
    /// after it. A deletion with no reading on its way keeps nothing, nor does a reading that
    /// fails. b.png stays on the disk: the reading once more shows it, as any later one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_file_deleted_while_its_folder_is_read_stays_out() {
        if crate::audit_family_1::own_folder("listing::tests::a_file_deleted_while_its_folder_is_read_stays_out") {
            return;
        }
        let dir = sized("deleted-while-read", &[("a.png", 8, 6), ("b.png", 8, 6), ("c.png", 8, 6)]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 3 && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        let names = |h: &crate::audit_family_1::Harness| h.app.files().iter().map(|f| source::name(&f.path).to_string()).collect::<Vec<_>>();
        let deleted = |name: &str| crate::loader::Msg::Deleted(format!("{here}{name}"), source::Deletion::Permanent, Ok(()));
        // A reading on its way, read before the deletion of b.png was told.
        h.app.listing_pending.insert(here.clone());
        h.app.tx.send(deleted("b.png")).unwrap();
        h.frame(Vec::new());
        assert_eq!(names(&h), ["a.png", "c.png"], "b.png out of the grid at once");
        // The reading once more, started by this listing while `receive` still takes the
        // messages, waits behind it for the next frame: on a busy computer it came in the same
        // frame, with b.png, still on the disk (CI red on 17/12; 14 runs in 40 on one core).
        let (relay, rx) = std::sync::mpsc::channel();
        let from_loader = std::mem::replace(&mut h.app.rx, rx);
        relay.send(listed(&h, &["a.png", "b.png", "c.png"])).unwrap();
        h.frame(Vec::new());
        h.app.rx = from_loader;
        assert_eq!(names(&h), ["a.png", "c.png"], "b.png back with the reading from before the deletion");
        assert!(h.app.deleting.read_before.is_empty(), "forgotten with its reading");
        assert!(h.app.listing_pending.contains(&here), "the folder read once more after it");
        h.until(|app| app.files().len() == 3 && app.listing_pending.is_empty() && app.relist_again.is_empty(), "read once more, b.png still on the disk");
        // No reading on its way: nothing kept, the next listing as it comes.
        h.app.tx.send(deleted("c.png")).unwrap();
        h.frame(Vec::new());
        assert!(h.app.deleting.read_before.is_empty(), "no reading on its way, nothing kept");
        h.app.listing_pending.insert(here.clone());
        h.app.tx.send(listed(&h, &["a.png", "b.png", "c.png"])).unwrap();
        h.frame(Vec::new());
        assert_eq!(names(&h), ["a.png", "b.png", "c.png"], "a reading asked after the deletion, shown as it came");
        // The reading on its way fails: what was kept goes with it.
        h.app.listing_pending.insert(here.clone());
        h.app.tx.send(deleted("a.png")).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.deleting.read_before.len(), 1);
        let failed = crate::loader::Msg::Listed(h.app.base.clone(), here.clone(), Err(("error-detail", "made-up error for the test".into())));
        h.app.tx.send(failed).unwrap();
        h.frame(Vec::new());
        assert!(h.app.deleting.read_before.is_empty(), "forgotten with the reading that failed");
    }

    /// Check of 9/12 D9: a listing without the items deleted while it was on its way (folders,
    /// files, Android's trashed files), the others as they were.
    #[test]
    fn a_listing_without_what_was_deleted() {
        let file = |p: &str| File { path: p.into(), size: 1, modified: "2026-12-16".into() };
        let l = Listing {
            dirs: vec!["p/old/".into(), "p/sub/".into()],
            dir_dates: HashMap::from([("p/old/".into(), "2026-12-01".into()), ("p/sub/".into(), "2026-12-02".into())]),
            files: vec![file("p/a.jpg"), file("p/b.jpg")],
            trashed: vec![file("p/.trashed-1-x.jpg"), file("p/.trashed-1-y.jpg")],
            ..Default::default()
        };
        let gone = HashSet::from(["p/old/".to_string(), "p/b.jpg".into(), "p/.trashed-1-x.jpg".into(), "p/never.jpg".into()]);
        let l = without(l, &gone);
        assert_eq!(l.dirs, ["p/sub/"]);
        assert_eq!(l.dir_dates.keys().collect::<Vec<_>>(), ["p/sub/"]);
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["p/a.jpg"]);
        assert_eq!(l.trashed.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["p/.trashed-1-y.jpg"]);
    }

    /// Audit 1.3, F5 in the viewer (`refresh`): the image open keeps its place, a file new comes
    /// after it. The images of its neighbours, asked with the listing before, stayed under
    /// their old places, now of other files: the image of b.png under a2.png.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn images_of_the_viewer_follow_at_f5() {
        if crate::audit_family_1::own_folder("listing::tests::images_of_the_viewer_follow_at_f5") {
            return;
        }
        let sizes = [("a.png", 8, 6), ("b.png", 20, 10)];
        let dir = sized("viewer-f5", &sizes);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        (h.app.selected, h.app.cursor) = (0, true);
        h.app.viewing = Some(0);
        h.until(|app| [0, 1].iter().all(|i| app.full.get(i).is_some_and(|r| r.is_ok())), "a.png and b.png in the viewer");
        // As F5 leaves it: the listing before kept, the image open to find again.
        let here = h.app.dir.clone();
        h.app.start = Some(format!("{here}a.png"));
        h.app.listing_pending.insert(here.clone());
        h.app.tx.send(listed(&h, &["a.png", "a2.png", "b.png"])).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.viewing, Some(0), "still on a.png");
        let size = |name: &str| sizes.iter().find(|(n, ..)| *n == name).map(|&(_, w, h)| [w as usize, h as usize]);
        for (k, r) in &h.app.full {
            let Ok(p) = r else { continue };
            let name = crate::source::name(&h.app.files()[*k].path).to_string();
            assert_eq!(Some(p.texture_at(1.0).resolution()), size(&name), "the image at {k} is not the one of {name}");
        }
    }

    /// Audit 1.7: going back into a folder of this computer already read, the files another
    /// program put in it meanwhile are shown: it showed the listing of the first time until F5.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn folder_seen_before_read_again() {
        if crate::audit_family_1::own_folder("listing::tests::folder_seen_before_read_again") {
            return;
        }
        let dir = sized("seen-before", &[("a.png", 8, 6)]);
        image::DynamicImage::new_rgb8(8, 6).save(sized("seen-before/sub", &[]).join("s.png")).unwrap();
        let mut h = crate::audit_family_1::Harness::new(&dir);
        let sub = format!("{}sub/", h.app.dir);
        h.app.set_dir(sub.clone());
        h.until(|app| app.files().len() == 1 && app.listing_pending.is_empty(), "sub listed");
        h.app.go_up();
        h.until(|app| app.listing_pending.is_empty(), "back up");
        // Another program copies a photo into it.
        image::DynamicImage::new_rgb8(8, 6).save(dir.join("sub").join("t.png")).unwrap();
        h.app.set_dir(sub);
        h.until(|app| app.files().len() == 2, "the new photo in the folder seen before");
    }

    /// Audit 1.7 (choice D4): going back into a folder that has not changed, its listing read
    /// again changes nothing: the selection stays, and so do the thumbnails on their way (the
    /// generation is the same).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn folder_unchanged_read_again_changes_nothing() {
        if crate::audit_family_1::own_folder("listing::tests::folder_unchanged_read_again_changes_nothing") {
            return;
        }
        let dir = sized("unchanged", &[("a.png", 8, 6)]);
        let sub_dir = sized("unchanged/sub", &[("s.png", 8, 6), ("t.png", 8, 6)]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        let sub = format!("{}sub/", h.app.dir);
        h.app.set_dir(sub.clone());
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "sub listed");
        h.app.go_up();
        h.until(|app| app.listing_pending.is_empty(), "back up");
        h.app.set_dir(sub.clone());
        assert!(h.app.listing_pending.contains(&sub), "read again");
        (h.app.selected, h.app.anchor, h.app.cursor) = (1, 1, true);
        let generation = h.app.generation;
        h.until(|app| app.listing_pending.is_empty(), "read again");
        assert_eq!((h.app.selected, h.app.anchor, h.app.generation), (1, 1, generation), "something changed");
        assert!(sub_dir.join("t.png").exists());
    }

    /// Audit 1.8: many files deleted, or moved away by a paste, come out of the listing of their
    /// folder in one go: it was copied whole (and swapped, with the thumbnails asked again) once
    /// for each file.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn many_removed_in_one_go() {
        use crate::loader::Msg;
        if crate::audit_family_1::own_folder("listing::tests::many_removed_in_one_go") {
            return;
        }
        const N: usize = 200;
        let names: Vec<String> = (0..N).map(|i| format!("p{i:03}.png")).collect();
        let dir = crate::audit_family_1::folder("removed-in-one-go", &names.iter().map(String::as_str).collect::<Vec<_>>());
        std::fs::create_dir_all(dir.join("dest")).unwrap();
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == N && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        let path = |i: usize| format!("{here}{}", names[i]);
        // 40 files sent to the trash, their answers come in the same frame. Between them, as the
        // loader, the watcher and the devices' thread send them meanwhile: a picture of this
        // generation (p050's, in the viewer's place), the watcher's event of a file gone, a stick
        // plugged in, a thumbnail of an older generation. Each one rebuilt the listing for the
        // deletions before it: 1 to 6 more times by chance with the thumbnails of the folder just
        // listed (LR, 6/12), 35 of 40 local files deleted with the watcher on.
        let tiny = || eframe::egui::ColorImage::filled([2, 2], eframe::egui::Color32::WHITE);
        let generation = h.app.generation;
        let stick = crate::devices::Device { name: "STICK".into(), path: "/media/test-stick/".into(), phone: false, serial: None, block: None, internal: false };
        let devices = [h.app.devices.clone(), vec![stick]].concat();
        let between = [
            Msg::Loaded { generation, index: 50, thumb: false, image: Ok(tiny()), halves: Vec::new() },
            Msg::Changed,
            Msg::Devices(devices),
            Msg::Loaded { generation: generation.wrapping_sub(1), index: 60, thumb: true, image: Ok(tiny()), halves: Vec::new() },
        ];
        REBUILT.with(|n| n.set(0));
        h.app.deleting.left = 40;
        // A picture for the viewer is kept only while it is open (`on_loaded`).
        h.app.viewing = Some(50);
        let mut between = between.into_iter();
        for i in 0..40 {
            h.app.tx.send(Msg::Deleted(path(i), crate::source::Deletion::SystemTrash, Ok(()))).unwrap();
            if i % 8 == 7
                && let Some(msg) = between.next()
            {
                h.app.tx.send(msg).unwrap();
            }
        }
        h.frame(Vec::new());
        let rebuilt = REBUILT.with(|n| n.get());
        assert_eq!(h.app.files().len(), N - 40);
        assert_eq!(h.app.deleting.left, 0);
        assert_eq!(rebuilt, 1, "the listing rebuilt {rebuilt} times for 40 files deleted");
        assert_eq!(h.app.files()[10].path, path(50));
        assert!(h.app.full.contains_key(&10), "p050's picture, read before the deletions were taken out, not kept at its new place");
        assert!(h.app.changed_at.is_some(), "the watcher's event not told");
        // 40 more moved into the subfolder.
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p, true, h.app.base.clone(), format!("{here}dest/")));
        REBUILT.with(|n| n.set(0));
        h.app.tx.send(Msg::Pasted((40..80).map(path).collect(), Ok(()))).unwrap();
        h.frame(Vec::new());
        let rebuilt = REBUILT.with(|n| n.get());
        assert_eq!(h.app.files().len(), N - 80);
        assert_eq!(h.app.files()[0].path, path(80));
        assert_eq!(rebuilt, 1, "the listing rebuilt {rebuilt} times for 40 files moved away");
    }

    /// Audit 1.14: past the files the listings may keep, the folders seen and left are let go
    /// (they are read again when visited); the open one and those on the way to it stay. They
    /// were all kept, with their files, until F5.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn folders_left_let_go_past_the_cap() {
        if crate::audit_family_1::own_folder("listing::tests::folders_left_let_go_past_the_cap") {
            return;
        }
        let names: Vec<String> = (0..30).map(|i| format!("p{i:02}.png")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let root = crate::audit_family_1::folder("let-go", &["a.png"]);
        for k in 0..5 {
            crate::audit_family_1::folder(&format!("let-go/sub{k}"), &names);
        }
        // Less than one subfolder: the one left goes as soon as its parent comes back.
        KEPT_FILES_CAP.with(|c| c.set(20));
        let mut h = crate::audit_family_1::Harness::new(&root);
        let here = h.app.dir.clone();
        for k in 0..5 {
            h.app.set_dir(format!("{here}sub{k}/"));
            h.until(|app| app.files().len() == 30 && app.listing_pending.is_empty(), "the subfolder listed");
            h.frame(Vec::new());
        }
        // The folders open in the left panel stay (it draws their subfolders). A node drawn for the
        // first time while it is the open folder opens by itself, as with the test folder on a disk
        // of its own (`/tmp` in the CI): the subfolders' nodes are closed here, all but sub3's.
        // Whether the tree draws them at all depends on where the test folder is.
        let ctx = h.ctx.clone();
        let mut open = Vec::new();
        for (id, dir) in h.app.tree_rows.clone() {
            if dir.starts_with(&here) && dir != here {
                let mut state = eframe::egui::collapsing_header::CollapsingState::load_with_default_open(&ctx, id, false);
                state.set_open(dir.ends_with("sub3/"));
                state.store(&ctx);
                if dir.ends_with("sub3/") && !open.contains(&3) {
                    open.push(3);
                }
            }
        }
        h.app.go_up();
        h.until(|app| app.files().len() == 1 && app.listing_pending.is_empty(), "back up");
        h.frame(Vec::new());
        let kept: Vec<usize> = (0..5).filter(|k| h.app.listings.contains_key(&format!("{here}sub{k}/"))).collect();
        assert_eq!(kept, open, "the subfolders left kept, not only those open in the left panel");
        assert!(h.app.listings.contains_key(&here) && h.app.listings.contains_key(""), "the open folder and the way to it");
        // A folder let go is read again when visited.
        h.app.set_dir(format!("{here}sub0/"));
        h.until(|app| app.files().len() == 30, "the folder let go read again");
    }

    /// Audit 1.9: the open folder that could not be read, then read again with other files (a
    /// phone locked, then unlocked): the thumbnail queue takes the new files, not those it kept for
    /// the first listing. It was in the same generation; since R12 the listing after the error
    /// starts a new one, as the images kept by position go.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn thumbnail_queue_takes_the_files_after_an_error() {
        use crate::loader::Msg;
        if crate::audit_family_1::own_folder("listing::tests::thumbnail_queue_takes_the_files_after_an_error") {
            return;
        }
        let dir = sized("queue-after-error", &[("a.png", 8, 6), ("b.png", 8, 6)]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        h.frame(Vec::new());
        let thumb_files = |h: &crate::audit_family_1::Harness| h.app.loader.as_ref().unwrap().thumb_files().iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        assert_eq!(thumb_files(&h).len(), 2, "the queue has the files");
        let (base, here) = (h.app.base.clone(), h.app.dir.clone());
        h.app.tx.send(Msg::Listed(base, here.clone(), Err(("error-device-busy", String::new())))).unwrap();
        h.frame(Vec::new());
        h.app.tx.send(listed(&h, &["c.png", "d.png", "e.png"])).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.files().len(), 3);
        h.app.prefetch_thumbs(0..1, 8, 1, 0, 3);
        assert_eq!(thumb_files(&h), ["c.png", "d.png", "e.png"].map(|n| format!("{here}{n}")), "the files of the listing before");
    }

    /// The open folder that could not be read, then read again with other files (a phone locked,
    /// then unlocked): the thumbnails of the listing before the error stayed under their
    /// positions, now of other files, until the view changed.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn thumbnails_follow_the_files_after_an_error() {
        use crate::loader::Msg;
        if crate::audit_family_1::own_folder("listing::tests::thumbnails_follow_the_files_after_an_error") {
            return;
        }
        let sizes = [("a.png", 6, 8), ("b.png", 8, 6), ("c.png", 20, 10)];
        let dir = sized("thumbs-after-error", &sizes);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 3 && (0..3).all(|i| matches!(app.thumbs.get(&i), Some(Ok(_)))), "the three thumbnails");
        let (base, here) = (h.app.base.clone(), h.app.dir.clone());
        h.app.tx.send(Msg::Listed(base, here, Err(("error-device-busy", String::new())))).unwrap();
        h.frame(Vec::new());
        // a.png gone meanwhile: b.png and c.png each one place back.
        h.app.tx.send(listed(&h, &["b.png", "c.png"])).unwrap();
        h.frame(Vec::new());
        let size = |name: &str| sizes.iter().find(|(n, ..)| *n == name).map(|&(_, w, h)| [w as usize, h as usize]);
        let wrong = |app: &App| {
            let mut wrong: Vec<String> = Vec::new();
            for (k, r) in &app.thumbs {
                let (Ok(p), Some(f)) = (r, app.files().get(*k)) else { continue };
                let name = crate::source::name(&f.path);
                if Some(p.texture_at(1.0).resolution()) != size(name) {
                    wrong.push(format!("{k} ({name})"));
                }
            }
            wrong
        };
        assert_eq!(wrong(&h.app), Vec::<String>::new(), "thumbnails of other files under these positions");
        h.until(|app| (0..2).all(|i| matches!(app.thumbs.get(&i), Some(Ok(_)))), "the two thumbnails of the new listing");
        assert_eq!(wrong(&h.app), Vec::<String>::new(), "thumbnails of other files under these positions");
    }

    /// R12N: the viewer on b.png of a folder of `names`, turned and not saved; then the folder
    /// cannot be read `errors` times (a phone locked, a server not answering), and `meanwhile`
    /// changes it on the disk before it is read fine again.
    fn turned_then_unreadable(folder: &str, names: &[&str], errors: usize, meanwhile: impl FnOnce(&std::path::Path)) -> crate::audit_family_1::Harness {
        use crate::loader::Msg;
        let images: Vec<(&str, u32, u32)> = names.iter().map(|n| (*n, 8, 6)).collect();
        let dir = sized(folder, &images);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == names.len() && app.listing_pending.is_empty(), "the folder listed");
        let b = names.iter().position(|n| *n == "b.png").unwrap();
        // Selected, then opened: as a double click does.
        (h.app.selected, h.app.cursor) = (b, true);
        h.app.activate(b);
        h.until(|app| app.zoom_of == Some(b) && app.full.contains_key(&b), "b.png shown");
        h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
        h.frame(Vec::new());
        assert!(h.app.turn_unsaved(), "b.png turned, not saved");
        for _ in 0..errors {
            let (base, here) = (h.app.base.clone(), h.app.dir.clone());
            h.app.tx.send(Msg::Listed(base, here, Err(("error-device-busy", String::new())))).unwrap();
            h.frame(Vec::new());
            assert!(h.app.files().is_empty(), "the error in place of the files");
        }
        meanwhile(&dir);
        h.app.relist(h.app.dir.clone());
        h
    }

    /// The paths the viewer, the selection, the zoom, Delete and Save are on, by name.
    fn on(h: &crate::audit_family_1::Harness) -> [Option<String>; 4] {
        let app = &h.app;
        let name = |i: Option<usize>| i.and_then(|i| app.files().get(i)).map(|f| crate::source::name(&f.path).to_string());
        let delete = app.chosen(None);
        [name(app.viewing), name(Some(app.selected)), name(app.zoom_of), delete.first().map(|p| crate::source::name(p).to_string())]
    }

    /// R12N: a file new before the one in the viewer while the folder could not be read. Back,
    /// the viewer, the selection and the zoom stayed by position, on a.png: Delete asked about
    /// it, Save wrote the turns of b.png over it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn viewer_and_selection_follow_their_file_after_an_error() {
        if crate::audit_family_1::own_folder("listing::tests::viewer_and_selection_follow_their_file_after_an_error") {
            return;
        }
        for errors in [1, 2] {
            let mut h = turned_then_unreadable(&format!("follow-after-error-{errors}"), &["b.png", "c.png"], errors, |dir| {
                image::DynamicImage::new_rgb8(6, 8).save(dir.join("a.png")).unwrap();
            });
            h.until(|app| app.files().len() == 3 && app.listing_pending.is_empty(), "the folder read again");
            let b = Some("b.png".to_string());
            assert_eq!(on(&h), [b.clone(), b.clone(), b.clone(), b.clone()], "{errors} errors: viewer, selection, zoom and Delete");
            assert!(h.app.turn_unsaved(), "{errors} errors: the turns of b.png went");
            h.app.act = Some(crate::actions::Act::Save);
            h.until(|app| app.save_ready.is_some(), "the confirmation of Save");
            let saved = h.app.save_ready.as_ref().map(|s| crate::source::name(&s.0).to_string());
            assert_eq!(saved, b, "{errors} errors: Save on another file");
        }
    }

    /// R12N: the file in the viewer gone while the folder could not be read. Back, the viewer
    /// shows what took its place, as after any other reading; the turns not saved were of the
    /// file gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn turns_of_a_file_gone_during_an_error() {
        if crate::audit_family_1::own_folder("listing::tests::turns_of_a_file_gone_during_an_error") {
            return;
        }
        let mut h = turned_then_unreadable("gone-during-error", &["a.png", "b.png", "c.png"], 1, |dir| {
            std::fs::remove_file(dir.join("b.png")).unwrap();
        });
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder read again");
        // The zoom of b.png goes with it; the viewer gives c.png its own once shown.
        let [viewer, selected, _, delete] = on(&h);
        let c = Some("c.png".to_string());
        assert_eq!([viewer, selected, delete], [c.clone(), c.clone(), c], "viewer, selection and Delete");
        assert!(!h.app.turn_unsaved(), "the turns of b.png shown over c.png");
    }

    /// Which listings take the place of the one kept, which go in as they are, which change nothing.
    #[test]
    fn arrivals() {
        let file = |p: &str, size| File { path: p.into(), size, modified: "2026-11-22".into() };
        let l = Listing { files: vec![file("p/a.jpg", 1), file("p/b.jpg", 2)], ..Default::default() };
        let kept: Result<Listing, String> = Ok(l.clone());
        assert_eq!(arrival(None, &l, None), Arrival::Insert);
        assert_eq!(arrival(Some(&Err("gone".into())), &l, None), Arrival::Insert);
        assert_eq!(arrival(Some(&kept), &l, None), Arrival::Keep);
        // A file saved over b.jpg: a new size.
        let saved = Listing { files: vec![file("p/a.jpg", 1), file("p/b.jpg", 3)], ..Default::default() };
        assert_eq!(arrival(Some(&kept), &saved, None), Arrival::Swap);
        let fewer = Listing { files: vec![file("p/b.jpg", 2)], ..Default::default() };
        assert_eq!(arrival(Some(&kept), &fewer, None), Arrival::Swap);
        // The same, but with something to select or show in it.
        assert_eq!(arrival(Some(&kept), &l, Some("p/b.jpg")), Arrival::Swap);
        assert_eq!(arrival(Some(&kept), &l, Some("p/new/")), Arrival::Keep);
    }

    /// RF: the photo in the viewer changed on the disk (written over by another program, or by a
    /// Save whose file was read before the folder) and its folder read again: the picture shown
    /// stays until the new one is read, never "Loading" in its place.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_photo_read_again_is_never_loading() {
        use crate::audit_family_1::{own_folder, turned_photo};
        if own_folder("listing::tests::a_photo_read_again_is_never_loading") {
            return;
        }
        let (mut h, before, _) = turned_photo("read-again", "a.png", crate::transform::Op::Cw);
        // Back as it is on disk, then the file changes: taller, another size on disk.
        h.app.turn = Default::default();
        h.frame(Vec::new());
        assert_eq!(h.large_pictures(), [before]);
        let file = format!("{}{}", h.app.base, h.app.files()[0].path);
        image::DynamicImage::new_rgb8(300, 400).save_with_format(&file, image::ImageFormat::Png).unwrap();
        h.app.relist(h.app.dir.clone());
        let wait = crate::test_wait::Wait::new();
        let mut frames = 0;
        loop {
            h.frame(Vec::new());
            let drawn = h.large_pictures();
            assert_eq!(drawn.len(), 1, "frame {frames}: \"Loading\" in place of the photo");
            if drawn[0].0 != before.0 {
                assert!(!drawn[0].1, "the new picture not tall: {drawn:?}");
                break;
            }
            frames += 1;
            wait.check(|| "the new picture drawn".into());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        println!("{frames} frames with the picture before");
    }

    /// RF: the photo held while read again cannot be read any more: its error is shown, not the
    /// picture held.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_photo_held_that_cannot_be_read_says_why() {
        use crate::audit_family_1::{own_folder, turned_photo};
        if own_folder("listing::tests::a_photo_held_that_cannot_be_read_says_why") {
            return;
        }
        let (mut h, ..) = turned_photo("read-again-broken", "a.png", crate::transform::Op::Cw);
        h.app.turn = Default::default();
        h.frame(Vec::new());
        let file = format!("{}{}", h.app.base, h.app.files()[0].path);
        std::fs::write(&file, b"not a picture at all, and longer than the one before it? no").unwrap();
        h.app.relist(h.app.dir.clone());
        h.until(|app| app.viewing.is_some_and(|i| matches!(app.full.get(&i), Some(Err(_)))), "the error read");
        h.frame(Vec::new());
        assert!(h.large_pictures().is_empty() && h.app.held.is_none(), "the picture held still drawn over the error");
        assert!(h.app.viewer_error().is_some(), "the error not said");
    }
}
