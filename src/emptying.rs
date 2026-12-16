//! A trash being emptied with the window on it (#437): what is confirmed deleted leaves the grid,
//! nothing else does. Stopped by an error, or its phone unplugged, the bar says so and the files
//! that were not deleted are in the trash, in front of the user (Piero, 12/12).

use crate::App;
use crate::source::{self, Listing};

/// Part of `messages::Deleting`.
#[derive(Default)]
pub(crate) struct Emptying {
    /// The trash being emptied (`App::start_delete_each`).
    pub(crate) trash: Option<String>,
    /// One whose emptying stopped, until it is read again, and what the bar said of it.
    stopped: Option<(String, String)>,
}

impl Emptying {
    /// The deletion of `items` starts.
    pub(crate) fn of(items: &[(String, source::Deletion)]) -> Self {
        Emptying { trash: items.iter().map(|(p, _)| p).find(|p| source::is_trash(p)).cloned(), stopped: None }
    }
}

impl App {
    /// The trash's own folder is deleted (`Msg::Emptied`): its files leave the grid, those of
    /// Android stay until each one is told. Nothing is read: a phone on Windows may stop answering.
    pub(crate) fn on_trash_emptied(&mut self, trash: &str) {
        self.deletion_answered();
        // In a folder inside it: left as it is, as leaving it would read the trash now.
        if self.dir != trash && self.dir.starts_with(trash) {
            return;
        }
        let Some(Ok(l)) = self.listings.get(trash) else { return };
        let own = l.files.iter().map(|f| &f.path).filter(|p| source::android_trashed(source::name(p)).is_none());
        let gone: Vec<(String, bool)> = own.chain(&l.dirs).map(|p| (p.clone(), false)).collect();
        self.remove_items(&gone);
    }

    /// Whether the open folder is the trash being emptied, or in it: no thumbnail is asked for
    /// there, those queued dropped. A file deleted before its thumbnail's turn made a phone list its
    /// folders between the deletions (`Phone::read_with`).
    pub(crate) fn no_thumbs_emptying(&mut self) -> bool {
        let d = &self.deleting;
        let here = d.left > 0 && d.emptying.trash.as_ref().is_some_and(|t| self.dir.starts_with(t.as_str()));
        // The queue made again once it is over; a new generation has an empty one already.
        if here
            && self.thumb_state.thumb_queue_key.take().is_some()
            && let (Some(loader), Some(Ok(l))) = (&self.loader, self.listings.get(&self.dir))
        {
            loader.set_thumb_queue(self.generation, Vec::new(), || l.files.clone());
        }
        here
    }

    /// An error stopped the emptying of `trash`: with the window on it, it is read again in place
    /// of its folder, to show what is left.
    pub(crate) fn read_trash_left(&mut self, trash: &str) {
        if !self.dir.starts_with(trash) {
            return;
        }
        self.deleting.relist.remove(&source::parent(trash));
        if self.dir == trash { self.relist(trash.to_string()) } else { self.set_dir(trash.to_string()) }
    }

    /// The bar says that the emptying of `trash` stopped, and why.
    pub(crate) fn say_emptying_stopped(&mut self, trash: String, why: &str) {
        let said = format!("{}\n{why}", self.i18n.t("trash-emptying-stopped"));
        self.error = Some(said.clone());
        self.deleting.emptying.stopped = Some((trash, said));
    }

    /// The listing `r` of a trash whose emptying stopped came; `true`: dropped. Not read (the phone
    /// does not answer), the grid stays: it has what was not confirmed deleted. With nothing left
    /// in it, back to its folder.
    pub(crate) fn stopped_trash_listed(&mut self, dir: &str, r: &Result<Listing, source::Error>) -> bool {
        if !matches!(&self.deleting.emptying.stopped, Some((trash, _)) if trash == dir) {
            return false;
        }
        let missing = match r {
            Ok(l) if l.files.is_empty() && l.dirs.is_empty() && l.unseen.is_empty() => l.missing,
            Err((source::NOT_FOUND, _)) => false,
            Ok(_) => {
                self.deleting.emptying.stopped = None;
                return false;
            }
            Err(e) => {
                log!("trash {dir:?} not read after its emptying stopped ({e:?}): the grid stays");
                return matches!(self.listings.get(dir), Some(Ok(_)));
            }
        };
        // Missing, its disk may be unplugged: what was said stays.
        if !missing && let Some((_, said)) = self.deleting.emptying.stopped.take() {
            self.error.take_if(|e| *e == said);
        }
        if self.dir == dir {
            self.listings.remove(dir);
            self.set_dir(source::parent(dir));
        }
        true
    }

    /// What the bar adds when the place is left for the home folder (`go_home_lost`) while a trash
    /// was being emptied there, or its emptying had stopped and it was not read again. Not for a
    /// share of the network: the deletion goes on there (`share_wait`).
    pub(crate) fn emptying_left(&self) -> Option<String> {
        let (d, e) = (&self.deleting, &self.deleting.emptying);
        let left = d.wait.is_none() && (d.left > 0 && e.trash.is_some() || e.stopped.is_some());
        left.then(|| self.i18n.t("trash-emptying-stopped"))
    }
}
