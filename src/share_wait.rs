//! A folder of a place that is not this computer's disk (a share of the network, a phone, a
//! server) waited for after a move (Up, a subfolder, F5, the tree, a bookmark, back to a folder):
//! the grid turns until its listing comes, as while a place opens (`opening`), never over the
//! listing read before (Piero, 10/12 evening). With no answer within
//! `GIVE_UP`, or an error before it for a folder moved to, EyeCanSee gives up: entered from another
//! place, back there with the place out of reach said in the bar; inside the place, back to the
//! home folder (`App::go_home_lost`). The reading stuck is left to end on its own: its answer,
//! late, goes to its folder's listing, not shown. A folder of this computer is not waited for.

use std::time::{Duration, Instant};

use eframe::egui;

use crate::App;
use crate::source::{self, Listing};

/// How long a share of the network is waited for, a folder's listing after a move or an opening
/// (`opening`), before EyeCanSee gives up (Piero, 9/12: 20 seconds; 10/12, after P93: 10,
/// in the whole program). Also the metadata of a file of a share
/// (`meta_wait`).
pub(crate) const GIVE_UP: Duration = Duration::from_secs(10);

/// The open folder, of a share, waited for (`App::wait_for`).
pub(crate) struct Wait {
    dir: String,
    /// The folder shown before, gone back to on giving up if of another place; `None`: none of
    /// this source (an opening), or the same one (F5).
    from: Option<String>,
    /// A place entered again from another (`share_seen`): the address of the place before, opened
    /// again on giving up.
    place: Option<String>,
    /// F5 on the open folder, shown: the place open, read again (`reread_shown`).
    reread: bool,
    pub(crate) since: Instant,
}

/// A deletion of items of a share of the network under way (`App::wait_for_deletion`): given up
/// with no answer within `GIVE_UP`, from the last one (each item deleted is an answer).
pub(crate) struct DeletionWait {
    /// The folder of the first item on the share, said in the bar.
    folder: String,
    paths: Vec<String>,
    pub(crate) since: Instant,
}

/// The deletions given up, whose answer may still come (`App::came_late`), and what the bar said
/// of them.
#[derive(Default)]
pub(crate) struct Late {
    given: Vec<Given>,
    said: Option<String>,
}

/// A deletion given up (`give_up_deleting`, or its place left): the base of its place and its
/// folder as named then, as another place may be open when the system gives it up (Windows after
/// 56 s, Windows 11 9/12), and its items with no answer yet.
struct Given {
    base: String,
    folder: String,
    paths: Vec<String>,
}

/// What is left of `GIVE_UP` to a wait started `since`, at `now`: zero once over.
pub(crate) fn left(since: Instant, now: Instant) -> Duration {
    GIVE_UP.saturating_sub(now.saturating_duration_since(since))
}

/// Whether `address` of this computer (`opening::away`) is on a share of the network, by the mount
/// table on Linux, on Windows `\\server\share` or a letter found on the network before
/// (`devices::on_network_now`, which never asks the share): its opening is given up after `GIVE_UP`.
pub(crate) fn network_address(address: &str) -> bool {
    #[cfg(test)]
    if crate::watch::AS_NETWORK.get() {
        return true;
    }
    let file = url::Url::parse(address).ok().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok());
    crate::devices::on_network_now(&file.unwrap_or_else(|| address.into()))
}

impl App {
    /// The folder shown, gone back to if the next one is given up (`set_dir`, before it moves).
    /// While a folder is waited for, the one shown before it.
    pub(crate) fn shown_before(&self) -> Option<String> {
        match &self.network_folders.waiting {
            Some(w) => w.from.clone(),
            None => self.listings.contains_key(&self.dir).then(|| self.dir.clone()),
        }
    }

    /// After `set_dir` (`network`: the open folder on a share), from the folder shown `before`:
    /// waited for while its listing is on its way, when it was moved to or has none yet. The same
    /// folder sorted again is not; one already waited for keeps its wait.
    pub(crate) fn wait_for(&mut self, before: Option<String>, network: bool) {
        let dir = &self.dir;
        if network && self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == *dir) {
            return;
        }
        let wait = network && self.listing_pending.contains(dir) && (!self.listings.contains_key(dir) || before.as_deref() != Some(dir));
        self.network_folders.waiting = wait.then(|| Wait { dir: dir.clone(), from: before.filter(|b| b != dir), place: None, reread: false, since: Instant::now() });
    }

    /// A place entered again from another (`share_seen`), its listing on its way: waited for, also
    /// when the folder left had the same name (`C:\` for `Y:\`, which `wait_for` took for the
    /// same folder); given up, back to that place, `place`, not to a folder of this one.
    pub(crate) fn wait_entered_again(&mut self, place: Option<String>) {
        let Some(place) = place else { return };
        if !self.listing_pending.contains(&self.dir) {
            return;
        }
        let since = self.network_folders.waiting.as_ref().filter(|w| w.dir == self.dir).map_or_else(Instant::now, |w| w.since);
        self.network_folders.waiting = Some(Wait { dir: self.dir.clone(), from: None, place: Some(place), reread: false, since });
    }

    /// F5 on the open folder, whose listing was shown (`refresh`): its wait is of the place open,
    /// as after a move inside it, for a server's key or certificate changed (`moved_to_failed`;
    /// Piero, 15/12 evening: as when a folder is entered).
    pub(crate) fn reread_shown(&mut self) {
        if let Some(w) = self.network_folders.waiting.as_mut().filter(|w| w.dir == self.dir) {
            w.reread = true;
        }
    }

    /// A deletion of `paths` started (`start_delete`): waited for if one of them is on a share
    /// of the network.
    /// Any of them given up before is not any more: its answer is this one's.
    pub(crate) fn wait_for_deletion(&mut self, paths: Vec<String>) {
        for g in self.deleting.late.given.iter_mut().filter(|g| g.base == self.base) {
            g.paths.retain(|p| !paths.contains(p));
        }
        self.deleting.late.given.retain(|g| !g.paths.is_empty());
        let folder = paths.iter().map(|p| source::parent(p)).find(|d| self.on_network_share(d));
        self.deleting.wait = folder.map(|folder| DeletionWait { folder, paths, since: Instant::now() });
    }

    /// An answer of the deletion under way (`on_deleted`): its wait starts again; over once
    /// nothing is left under way.
    pub(crate) fn deletion_answered(&mut self) {
        match &mut self.deleting.wait {
            Some(_) if self.deleting.left == 0 => self.deleting.wait = None,
            Some(w) => w.since = Instant::now(),
            None => {}
        }
    }

    /// Whether the end of the deletion of `path` (`ok`: done) is the late answer of one given up
    /// (`give_up_deleting`): not counted as under way. Done, it is the deletion's outcome as
    /// always (the file out of the grid), and the share out of reach is not said any more; an
    /// error, its files not deleted are said (`not_deleted_here`).
    pub(crate) fn came_late(&mut self, path: &str, ok: bool) -> bool {
        // Done in time: not one of the files not deleted if the deletion is given up after it.
        if let Some(w) = self.deleting.wait.as_mut().filter(|_| ok) {
            w.paths.retain(|p| p != path);
        }
        let base = self.base.clone();
        let Some(g) = self.deleting.late.given.iter_mut().find(|g| g.base == base && g.paths.iter().any(|p| p == path)) else { return false };
        if ok {
            g.paths.retain(|p| p != path);
            self.deleting.late.given.retain(|g| !g.paths.is_empty());
        }
        log!("delete {path:?}: answered after it was given up");
        if ok && self.error.is_some() && self.error == self.deleting.late.said {
            self.error = None;
        }
        true
    }

    /// Every frame: a deletion on a share of the network with no answer for `GIVE_UP` (NET20,
    /// defect 4 seen on Windows 11, 9/12: nothing ever said) is given up: the share out of reach said with
    /// its place's name (`place_name_of`: the share's name of the Network block, not the raw gvfs
    /// path), its files not deleted later with the same name, the grid as it was, Delete free
    /// again. It is not stopped (Piero, 9/12): it goes on in its thread, and its answer, late, is
    /// taken as always (`came_late`).
    pub(crate) fn give_up_deleting(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.deleting.wait else { return };
        if self.deleting.left == 0 {
            self.deleting.wait = None;
            return;
        }
        let left = left(w.since, Instant::now());
        if !left.is_zero() {
            return ctx.request_repaint_after(left);
        }
        let Some(w) = self.deleting.wait.take() else { return };
        let name = self.place_name_of(&w.folder);
        let said = self.i18n.error(source::NETWORK_UNREACHED, &name);
        log!("delete in {:?}: no answer in {GIVE_UP:?}, given up waiting", w.folder);
        self.keep_given(w, name);
        self.deleting.late.said = Some(said.clone());
        self.error = Some(said);
    }

    /// The deletion waited for given up (`give_up_deleting`, `drop_deletion_wait`): nothing under
    /// way, its items kept with its place and `folder`, its folder as the bar just named it out
    /// of reach, so that its files not deleted are said with the same name (`not_deleted`; Piero,
    /// 17/12: the second message has the same readable name as the first).
    fn keep_given(&mut self, w: DeletionWait, folder: String) {
        self.deleting.left = 0;
        self.deleting.late.given.push(Given { base: self.base.clone(), folder, paths: w.paths });
    }

    /// The answer `m`, late, of the source `base`, another than the one open (`Msg::At`): of a
    /// deletion given up there, a file done is no longer counted, an error says its files not
    /// deleted (`not_deleted`). Nothing else: its paths are other items here (audit 27/11 F.9).
    pub(crate) fn answer_of_place_left(&mut self, base: &str, m: &crate::loader::Msg) {
        match m {
            crate::loader::Msg::Deleted(path, _, Ok(())) => {
                for g in self.deleting.late.given.iter_mut().filter(|g| g.base == base) {
                    g.paths.retain(|p| p != path);
                }
                self.deleting.late.given.retain(|g| !g.paths.is_empty());
            }
            crate::loader::Msg::Deleted(path, _, Err((_, detail))) => {
                self.not_deleted(base, path, detail);
            }
            _ => {}
        }
    }

    /// `not_deleted` of the source open.
    pub(crate) fn not_deleted_here(&mut self, path: &str, detail: &str) -> bool {
        let base = self.base.clone();
        self.not_deleted(&base, path, detail)
    }

    /// The error `detail`, late, of the deletion of `path` given up on the source `base`: the
    /// loader stops at its first error, so none of its items left was deleted. The system gave
    /// it up, the share out of reach (Windows "not found" after 56 s, gvfs EIO after 40 s): said
    /// once for all of them, with how many, until something else is done; none is deleted again
    /// (WIN2A, Piero 16/12: no deletion starts again by itself). `false`: not one given up,
    /// or another error, said as always.
    fn not_deleted(&mut self, base: &str, path: &str, detail: &str) -> bool {
        let late = &mut self.deleting.late.given;
        let Some(g) = late.iter().position(|g| g.base == base && g.paths.iter().any(|p| p == path)).map(|i| late.remove(i)) else { return false };
        if !crate::fault::unreached(cfg!(windows), detail) {
            return false;
        }
        let n = g.paths.len().to_string();
        log!("delete {path:?}: given up by the system, {n} not deleted in {:?}", g.folder);
        self.error = Some(self.i18n.t_plain("delete-not-done-unreached", &[("n", &n), ("name", source::name(path)), ("folder", &g.folder)]));
        true
    }

    /// The open folder of a share read again, the share reached (`network_listed`): the deletion
    /// given up there is no longer said out of reach (WIN2A, Windows 11 9/12: said on, the NAS back).
    pub(crate) fn share_answered(&mut self) {
        if let Some(said) = self.deleting.late.said.take()
            && self.error.as_ref() == Some(&said)
        {
            log!("the share answered: the deletion given up no longer said out of reach");
            self.error = None;
        }
    }

    /// The place left (`go_home_lost`, `leave_source`): a deletion there no longer waited for,
    /// nothing more said of it now; its answer, late, taken as always (`came_late`), its files not
    /// deleted said (`not_deleted`) with the place's name, as the bar said it out of reach
    /// (`place_name_of`).
    pub(crate) fn drop_deletion_wait(&mut self) {
        if let Some(w) = self.deleting.wait.take() {
            let folder = self.place_name_of(&w.folder);
            self.keep_given(w, folder);
            self.deleting.late.said = None;
        }
    }

    /// Whether the grid turns over a listing it does not show: a place opening (`opening`), or the
    /// open folder waited for. The keys and commands on its items do nothing meanwhile, and the
    /// status bar does not count them (Piero, 9/12): Delete, F2 or Enter acted on items not seen.
    pub(crate) fn list_hidden(&self) -> bool {
        self.viewing.is_none() && (self.opening() || self.waiting())
    }

    /// The open folder's listing as the grid shows it: none while it turns (`list_hidden`).
    pub(crate) fn shown_listing(&self) -> Option<&Listing> {
        self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).filter(|_| !self.list_hidden())
    }

    /// A command of a menu, the toolbar or a key on the items of the open folder, or into it, while
    /// the grid turns over it (`list_hidden`): not run (`App::run`). Those on the chosen items find
    /// none (`shown_listing`); these read the folder's listing, or put something into it.
    pub(crate) fn refused_hidden(&self, act: &crate::actions::Act) -> bool {
        use crate::actions::Act;
        let on_folder = matches!(act, Act::Paste(None) | Act::PasteNow(None) | Act::NewFolder(None) | Act::Open | Act::Go(_) | Act::Slideshow(None) | Act::Duplicates(None) | Act::RedoAllThumbs);
        #[cfg(feature = "print")]
        let on_folder = on_folder || matches!(act, Act::Print);
        let refused = self.list_hidden() && on_folder;
        if refused {
            log!("{act:?}: the folder not shown yet, nothing done");
        }
        refused
    }

    /// Whether the open folder is waited for with the grid turning (`grid_counts`), at once, also
    /// over a listing read before (Piero, 10/12 evening).
    pub(crate) fn waiting(&self) -> bool {
        self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == self.dir)
    }

    /// A listing of `dir` came: an answer, no longer waited for; what it shows goes as before
    /// (`network_listed`).
    pub(crate) fn listing_came(&mut self, dir: &str) {
        if self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == dir) {
            self.network_folders.waiting = None;
        }
        #[cfg(feature = "pdf")]
        if dir == self.dir {
            self.ocr_new_listed();
        }
    }

    /// A listing `r` of `dir` came, an error, for the folder moved to waited for (P89 step 4,
    /// 10/12: gvfs answered EIO within 10 s, and the old grid stayed as if reached): given up as
    /// with no answer within `GIVE_UP`; `true`, the listing dropped. Access denied is said as the
    /// reading says it, not as the share out of reach (Piero, 10/12); a server's or a phone's
    /// (`refused`) with the folder's name (Piero, 15/12, audit T.2), and a server's folder not
    /// found as such: back to the folder before, read again (`set_dir`), so that a folder gone
    /// leaves its grid. F5 and an opening show it as it came.
    pub(crate) fn moved_to_failed(&mut self, ctx: &egui::Context, dir: &str, r: &Result<Listing, source::Error>) -> bool {
        let Err((id, detail)) = r else { return false };
        // A login refused, by a server whose password changed while open: asked for again, as in
        // 0.78.0 (`listing_error`; Piero, 15/12, audit T.2 point 4).
        if matches!(*id, "error-login" | "error-login-ssh") {
            return false;
        }
        // An SSH key or an FTPS certificate not trusted, of a server open (its certificate changed,
        // or the key's line gone from known_hosts): asked about (`listing_error`), never trusted
        // without the question; no, back to the home folder (`trust_refused`; Piero, 15/12, audit
        // T.2 point 5).
        if matches!(*id, "error-host-unknown" | "error-cert-unknown") {
            self.network_folders.trust_home = self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == dir && (w.from.is_some() || w.reread));
            return false;
        }
        // An SSH key changed, after a move or F5 inside the server open: refused as at the
        // opening, never asked about, back to the home folder with its sentence (Piero, 15/12,
        // audit T.2 point 5).
        if *id == "error-host-changed" && self.network_folders.waiting.take_if(|w| w.dir == dir && (w.from.is_some() || w.reread)).is_some() {
            log!("network folder {dir:?}: {id} {detail:?}, back to the home folder");
            let said = self.i18n.error(id, detail);
            self.go_home_saying(ctx, said);
            return true;
        }
        let Some(w) = self.network_folders.waiting.take_if(|w| w.dir == dir && (w.from.is_some() || w.place.is_some())) else { return false };
        log!("network folder {dir:?}: {id} {detail:?} while waited for, given up");
        let refused = refused(id, detail);
        // A server's folder gone meanwhile: the server answered (Piero, 15/12, audit T.2 point 3).
        let gone = *id == source::NOT_FOUND && crate::vault_page::remote(&self.base);
        let denied = refused || gone || matches!(crate::fault::recognise(detail), Some((crate::fault::Kind::Denied, _)));
        let said = match (refused, denied) {
            (true, _) => self.i18n.fault(crate::fault::Kind::Denied, shown_name(dir)),
            (false, true) => self.i18n.error(id, detail),
            (false, false) => self.unreached(),
        };
        self.give_up(ctx, w, said, denied);
        true
    }

    /// What the grid says of a listing of `dir` that failed (`id`, `detail`): a folder a server or
    /// a phone refuses (`refused`) with the sentence of the double click (`moved_to_failed`), also
    /// after F5, where it said the server's own words with the path under them (Piero, 15/12,
    /// audit T.2 point 6).
    pub(crate) fn listing_said(&self, dir: &str, id: &str, detail: &str) -> String {
        match refused(id, detail) {
            true => self.i18n.fault(crate::fault::Kind::Denied, shown_name(dir)),
            false => self.i18n.error(id, detail),
        }
    }

    /// The question about a server's SSH key or FTPS certificate answered no (`host_window`, with
    /// the question asked, `q`): asked as the user moved inside the server open, or after F5 there
    /// (`moved_to_failed`), back to the home folder, said as a key or a certificate not confirmed
    /// (Piero, 15/12, audit T.2 point 5). Asked at its opening: on the server, as before (F5 asks
    /// again).
    pub(crate) fn trust_refused(&mut self, ctx: &egui::Context, q: Option<crate::host_question::Question>) {
        let Some(q) = q.filter(|_| std::mem::take(&mut self.network_folders.trust_home)) else { return };
        let id = if q.cert() { "error-cert-unknown" } else { "error-host-unknown" };
        let said = self.i18n.error(id, &q.shown().0);
        log!("{id} {:?}: not trusted, back to the home folder", q.shown().0);
        self.go_home_saying(ctx, said);
    }

    /// Every frame: the folder waited for `GIVE_UP` is given up (`give_up`); a frame is asked for
    /// then, also with the window left alone.
    pub(crate) fn give_up_waiting(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.network_folders.waiting else { return };
        let place = self.place_of(&w.dir);
        // A phone is not given up by time (Piero, 10/12 evening, `place_watch::phone`).
        if place.as_deref().is_some_and(crate::place_watch::phone) {
            return;
        }
        // The silence counts from the last answer: a listing that goes on arriving answers (audit 15/12 T.1).
        let since = place.as_deref().and_then(crate::place_watch::last_answer).map_or(w.since, |a| a.max(w.since));
        let left = left(since, Instant::now());
        if !left.is_zero() {
            return ctx.request_repaint_after(left);
        }
        if let Some(w) = self.network_folders.waiting.take() {
            log!("folder {:?}: no answer in {GIVE_UP:?}, given up", w.dir);
            let said = self.unreached();
            self.give_up(ctx, w, said, false);
        }
    }

    /// The place lost (`place_watch`) is the open folder waited for: given up now, as at
    /// `GIVE_UP` (`give_up`). `false`: it is not waited for.
    pub(crate) fn give_up_now(&mut self, ctx: &egui::Context) -> bool {
        let Some(w) = self.network_folders.waiting.take_if(|w| w.dir == self.dir) else { return false };
        let said = self.unreached();
        self.give_up(ctx, w, said, false);
        true
    }

    /// The place of the open folder out of reach, named as the left panel names it.
    fn unreached(&self) -> String {
        self.i18n.error(source::NETWORK_UNREACHED, &self.place_name())
    }

    /// The place did not answer (`reached` false), or answered with an error (`said`, access
    /// denied). Entered from another place: said in the bar, and back to the folder shown before
    /// (not waited for again), or to the place before, opened as any address. Inside the place,
    /// out of reach: back to the home folder (`go_home_lost`, Piero, 10/12 evening). Inside it, an
    /// error: back to the folder before, or the folder says it in place of its listing.
    fn give_up(&mut self, ctx: &egui::Context, w: Wait, said: String, reached: bool) {
        self.network_folders.loud.remove(&w.dir);
        if let Some(place) = w.place {
            self.open_fresh(ctx, &place, false);
            self.error = Some(said);
            return;
        }
        let elsewhere = |f: &String| self.place_of(f) != self.place_of(&w.dir);
        match w.from.filter(|f| self.listings.contains_key(f) && (reached || elsewhere(f))) {
            Some(from) => {
                self.set_dir(from);
                self.network_folders.waiting = None;
                self.error = Some(said);
            }
            None if reached => {
                if !self.listings.contains_key(&w.dir) {
                    self.insert_listing(&w.dir, Err(said.clone()));
                }
                self.error = Some(said);
            }
            None => {
                let name = self.place_name();
                self.go_home_lost(ctx, &name);
            }
        }
    }
}

/// Tests: the folder waited for as if entered `by` earlier, its place silent since then: the wait
/// counts its silence from the place's last answer too (audit 15/12 T.1), and the share of the
/// tests, a folder of this computer, answers the checks of `place_watch` meanwhile.
#[cfg(test)]
pub(crate) fn waited_silent_for(app: &mut App, by: Duration) {
    let w = app.network_folders.waiting.as_mut().expect("not waited for");
    w.since -= by;
    let (dir, since) = (w.dir.clone(), w.since);
    if let Some(place) = app.place_of(&dir) {
        crate::place_watch::tests::silent_since(&place, since);
    }
}

/// Whether a server or a phone answered that the folder may not be read: a server's own id
/// (`sftp::error`, `ftp::error`), or mtp-rs's `AccessDenied` (`mtp::error`). Neither carries the
/// system's code `fault::recognise` reads, and both were taken for the place out of reach (audit
/// 15/12 T.2). A phone that does not answer is not this: the home folder, as before.
fn refused(id: &str, detail: &str) -> bool {
    id == "error-permission" || (id == "error-detail" && detail == mtp_rs::Error::AccessDenied.to_string())
}

/// The name a folder refused is said with: none for the top of the place (a server's starting
/// folder, `""`), which has no name of its own; the sentence then names nothing.
fn shown_name(dir: &str) -> Option<&str> {
    Some(source::name(dir)).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// A folder `name` (a.png) of a NAS, its subfolder `sub` (b.png) open and listed; the folder's
    /// address. The NAS's top is `name` (`place_watch::TEST_TOP`). With `network` off, both of
    /// this computer.
    fn in_sub(name: &str, network: bool) -> (Harness, String) {
        crate::watch::AS_NETWORK.set(network);
        let top = folder(name, &["a.png"]);
        crate::place_watch::TEST_TOP.set(network.then(|| top.clone()));
        folder(&format!("{name}/sub"), &["b.png"]);
        let mut h = Harness::start(&format!("{}/", top.display()));
        h.until(|a| a.listing_pending.is_empty() && a.files().len() == 1, "listed");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        let top = h.app.dir.clone();
        h.app.set_dir(format!("{top}sub/"));
        h.until(|a| a.listing_pending.is_empty() && a.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the subfolder listed");
        h.keep_painted = true;
        (h, top)
    }

    /// The listings held back, as from a share that does not answer: the loader's messages wait,
    /// until given back (`release`).
    fn hold(h: &mut Harness) -> Receiver<crate::loader::Msg> {
        std::mem::replace(&mut h.app.rx, channel().1)
    }

    fn release(h: &mut Harness, held: Receiver<crate::loader::Msg>) {
        h.app.rx = held;
    }

    /// A folder `name` (a.png, b.png) of a NAS open and listed, without its watcher; with
    /// `network` off, of this computer.
    fn on_share(name: &str, network: bool) -> Harness {
        crate::watch::AS_NETWORK.set(network);
        let top = folder(name, &["a.png", "b.png"]);
        let mut h = Harness::start(&format!("{}/", top.display()));
        h.until(|a| a.listing_pending.is_empty() && a.files().len() == 2, "listed");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        h
    }

    /// The loader's messages held back, as from a share that does not answer; the sender to give
    /// some of its answers by hand.
    fn answers_by_hand(h: &mut Harness) -> (Receiver<crate::loader::Msg>, std::sync::mpsc::Sender<crate::loader::Msg>) {
        let (tx, rx) = channel();
        (std::mem::replace(&mut h.app.rx, rx), tx)
    }

    /// The deletion waited for, `by` older.
    fn age_deletion(h: &mut Harness, by: std::time::Duration) {
        h.app.deleting.wait.as_mut().expect("the deletion not waited for").since -= by;
    }

    /// Whether `name` was drawn in the last frame (a cell of the grid).
    fn drawn(h: &Harness, name: &str) -> bool {
        h.painted.iter().any(|(t, _)| t.contains(name))
    }

    /// P89 (9/12): Up from a folder of a NAS out of reach showed the old grid of the folder above
    /// under its address, for 45 s, nothing said. Piero, 10/12 evening (not the listing before
    /// either): the grid turns at once, the window free, and shows the folder once its listing comes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_move_on_a_share_turns_the_grid_until_its_listing() {
        if own_folder("share_wait::tests::a_move_on_a_share_turns_the_grid_until_its_listing") {
            return;
        }
        let (mut h, top) = in_sub("nas-turns", true);
        let held = hold(&mut h);
        h.app.go_up();
        h.app.focus = crate::Focus::Grid;
        h.frame(Vec::new());
        assert_eq!(h.app.dir, top, "not moved up");
        h.frame(Vec::new());
        assert!(!drawn(&h, "a.png") && !drawn(&h, "b.png") && h.app.target().is_none(), "the old grid drawn, not the grid turning");
        // Ctrl+Z does nothing meanwhile (CZPAN); then it answers, here that there is nothing to undo.
        let nothing = Some(h.app.i18n.t("edit-off-undo"));
        for focus in [crate::Focus::Grid, crate::Focus::Tree] {
            h.app.focus = focus;
            h.key_with(egui::Key::Z, egui::Modifiers::COMMAND);
            assert_ne!(h.app.status.status_note, nothing, "Ctrl+Z over a folder on its way, {focus:?}");
        }
        release(&mut h, held);
        h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the listing come");
        h.frame(Vec::new());
        assert!(drawn(&h, "a.png") && h.app.error.is_none(), "the folder not shown once listed");
        h.key_with(egui::Key::Z, egui::Modifiers::COMMAND);
        assert_eq!(h.app.status.status_note, nothing);
    }

    /// NET20, as Piero changed it on 10/12 evening: Up inside a NAS with no answer within
    /// `GIVE_UP` is given up for the home folder (the folder before is of the same NAS, not
    /// answering), said in the bar; the answer that comes late does not take the user there.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_move_on_a_share_with_no_answer_is_given_up() {
        if own_folder("share_wait::tests::a_move_on_a_share_with_no_answer_is_given_up") {
            return;
        }
        let (mut h, top) = in_sub("nas-gives-up", true);
        let sub = h.app.dir.clone();
        let held = hold(&mut h);
        h.app.go_up();
        h.frame(Vec::new());
        super::waited_silent_for(&mut h.app, super::GIVE_UP / 2);
        h.frame(Vec::new());
        assert_eq!((h.app.dir.clone(), h.app.error.is_none()), (top.clone(), true), "given up before its time");
        super::waited_silent_for(&mut h.app, super::GIVE_UP / 2);
        h.frame(Vec::new());
        h.frame(Vec::new());
        let home = |h: &Harness| format!("{}{}", h.app.base, h.app.dir).trim_end_matches('/') == crate::navigation::home_or("/").trim_end_matches('/');
        let said = h.app.error.clone();
        assert!(home(&h) && said.is_some(), "not given up for the home folder: {:?} {said:?}", h.app.dir);
        assert!(!drawn(&h, "b.png"), "the folder before of the NAS shown again");
        let _ = sub;
        release(&mut h, held);
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(home(&h) && h.app.error == said, "the late answer took the user away");
    }

    /// P89 step 4 (10/12): the second Backspace from a folder of a NAS switched off, gvfs answered
    /// within 10 s with an error (EIO) instead of hanging: the old grid of the folder above stayed
    /// under its address, as if reached, nothing said. An error before `GIVE_UP` for a folder
    /// moved to inside the NAS is given up at once for the home folder (Piero, 10/12 evening);
    /// access denied, the NAS answering, is said as such, back to the folder before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_move_on_a_share_answered_with_an_error_is_given_up() {
        if own_folder("share_wait::tests::a_move_on_a_share_answered_with_an_error_is_given_up") {
            return;
        }
        // Access denied (Piero, 10/12): said as the reading says it, not as the share out of reach.
        for (name, detail) in [("nas-error", "Input/output error (os error 5)"), ("nas-denied", "Permission denied (os error 13)")] {
            let (mut h, top) = in_sub(name, true);
            let sub = h.app.dir.clone();
            let (_held, tx) = answers_by_hand(&mut h);
            h.app.go_up();
            h.frame(Vec::new());
            assert_eq!(h.app.dir, top, "not moved up");
            tx.send(crate::loader::Msg::Listed(h.app.base.clone(), top.clone(), Err(("error-detail", detail.to_string())))).unwrap();
            h.frame(Vec::new());
            h.frame(Vec::new());
            if name == "nas-error" {
                let home = format!("{}{}", h.app.base, h.app.dir).trim_end_matches('/') == crate::navigation::home_or("/").trim_end_matches('/');
                assert!(home && h.app.error.is_some(), "{detail}: not given up for the home folder: {:?} {:?}", h.app.dir, h.app.error);
                continue;
            }
            let said = h.app.i18n.fault(crate::fault::Kind::Denied, None);
            assert_eq!((h.app.dir.clone(), h.app.error.clone()), (sub, Some(said)), "{detail}: not given up as said");
            assert!(drawn(&h, "b.png") && !h.app.waiting(), "{detail}: the folder before not shown again");
        }
    }

    /// Audit 15/12 T.2: what a server (SFTP, FTP, FTPS) or a phone says of a folder the user may
    /// not read is told from the other errors: a folder gone, an error of the network, a phone
    /// that does not answer stay as before.
    #[test]
    fn a_folder_refused_told_from_other_errors() {
        assert!(super::refused("error-permission", "album/locked/"));
        assert!(super::refused("error-detail", &mtp_rs::Error::AccessDenied.to_string()));
        for (id, detail) in [
            (crate::source::NOT_FOUND, "album/gone/"),
            ("error-detail", "album/: Connection reset by peer (os error 104)"),
            ("error-phone-timeout", "access denied"),
            ("error-detail", &mtp_rs::Error::Timeout.to_string()),
            ("error-login", "album/"),
        ] {
            assert!(!super::refused(id, detail), "{id} {detail:?} taken for access denied");
        }
        // Said with the folder's name; the top of a server, without a name, with none.
        assert_eq!((super::shown_name("album/locked/"), super::shown_name("")), (Some("locked"), None));
    }

    /// Audit 15/12 T.2: a folder a phone refuses (mtp-rs's `AccessDenied`, as `mtp::error` gives
    /// it), entered from another of its folders, went back to the home folder saying the phone
    /// out of reach. Piero, 15/12: a folder refused is treated as on the servers: access denied
    /// said with the folder's name, back to the folder entered from. A share stands in for the
    /// phone: the same wait, the phone's answer given by hand.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_a_phone_refuses_is_said_where_it_was() {
        if own_folder("share_wait::tests::a_folder_a_phone_refuses_is_said_where_it_was") {
            return;
        }
        let (mut h, top) = in_sub("phone-denied", true);
        let sub = h.app.dir.clone();
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.go_up();
        h.frame(Vec::new());
        tx.send(crate::loader::Msg::Listed(h.app.base.clone(), top.clone(), Err(("error-detail", mtp_rs::Error::AccessDenied.to_string())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        let said = h.app.i18n.fault(crate::fault::Kind::Denied, Some(crate::source::name(&top)));
        assert_eq!((h.app.dir.clone(), h.app.error.clone()), (sub, Some(said)), "not left on the folder entered from with access denied said");
        assert!(drawn(&h, "b.png") && !h.app.waiting(), "the folder entered from not shown again");
    }

    /// Audit 15/12 T.2, point 5: the key of an SFTP server changed while it is open (seen at a new
    /// connection, as the user goes up one of its folders), refused as at its opening, went back
    /// to the home folder saying the server could not be reached. Piero, 15/12: refused with the
    /// sentence of a changed key, never asked about, back to the home folder. A share stands in
    /// for the server: the same wait, the server's answer given by hand (a made-up host).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_sftp_key_changed_while_open_goes_home_saying_so() {
        if own_folder("share_wait::tests::an_sftp_key_changed_while_open_goes_home_saying_so") {
            return;
        }
        let (mut h, top) = in_sub("sftp-key-changed", true);
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.go_up();
        h.frame(Vec::new());
        let detail = "nas.example (known_hosts, line 3)";
        tx.send(crate::loader::Msg::Listed(h.app.base.clone(), top.clone(), Err(("error-host-changed", detail.into())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        let home = format!("{}{}", h.app.base, h.app.dir).trim_end_matches('/') == crate::navigation::home_or("/").trim_end_matches('/');
        assert!(home, "not the home folder: {:?}", h.app.dir);
        assert_eq!(h.app.error, Some(h.app.i18n.error("error-host-changed", detail)), "not said as a changed key");
        assert!(!h.app.host_ask && h.app.host_question.is_none(), "a changed key asked about");
    }

    /// Audit 15/12 T.2, point 5, with F5 on the folder open (Piero, 15/12 evening: as when a
    /// folder is entered): the key of the SFTP server changed, the sentence of a changed key
    /// in place of the grid; back to the home folder with it, never asked about. Its answer given
    /// by hand, as above.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_sftp_key_changed_seen_with_f5_goes_home_saying_so() {
        if own_folder("share_wait::tests::an_sftp_key_changed_seen_with_f5_goes_home_saying_so") {
            return;
        }
        let (mut h, _top) = in_sub("sftp-key-changed-f5", true);
        let sub = h.app.dir.clone();
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.refresh();
        h.frame(Vec::new());
        let detail = "nas.example (known_hosts, line 3)";
        tx.send(crate::loader::Msg::Listed(h.app.base.clone(), sub, Err(("error-host-changed", detail.into())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        let home = format!("{}{}", h.app.base, h.app.dir).trim_end_matches('/') == crate::navigation::home_or("/").trim_end_matches('/');
        assert!(home, "not the home folder: {:?} {:?}", h.app.dir, h.app.error);
        assert_eq!(h.app.error, Some(h.app.i18n.error("error-host-changed", detail)), "not said as a changed key");
        assert!(!h.app.host_ask && h.app.host_question.is_none(), "a changed key asked about");
    }

    /// F5 on a folder of a share that does not answer: the grid turns, never over the listing
    /// before; given up, the place is left for the home folder, said in the bar (Piero, 10/12
    /// evening: the files of that place do not stay on screen).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn f5_on_a_share_with_no_answer_goes_home() {
        if own_folder("share_wait::tests::f5_on_a_share_with_no_answer_goes_home") {
            return;
        }
        let (mut h, _top) = in_sub("nas-f5", true);
        let held = hold(&mut h);
        h.app.refresh();
        h.frame(Vec::new());
        assert!(!drawn(&h, "b.png"), "a grid drawn, not the grid turning");
        super::waited_silent_for(&mut h.app, super::GIVE_UP);
        h.frame(Vec::new());
        h.frame(Vec::new());
        let home = crate::navigation::home_or("/");
        assert_eq!(format!("{}{}", h.app.base, h.app.dir).trim_end_matches('/'), home.trim_end_matches('/'), "not back home");
        let tail = h.app.i18n.t_plain("place-unreached-home", &[("place", "\u{1}")]);
        let tail = tail.rsplit('\u{1}').next().unwrap_or_default();
        assert!(h.app.error.as_deref().is_some_and(|e| e.ends_with(tail) && !e.contains("**")), "not said: {:?}", h.app.error);
        h.app.rx = held;
    }

    /// Piero, 9/12: while the grid turns, the keys on its items do nothing (Delete, F2 and Enter
    /// acted on items not seen), nor paste into it, nor does the status bar count them; Esc, F5 and
    /// Backspace work.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn while_the_grid_turns_the_keys_on_its_items_do_nothing() {
        if own_folder("share_wait::tests::while_the_grid_turns_the_keys_on_its_items_do_nothing") {
            return;
        }
        let (mut h, top) = in_sub("nas-keys", true);
        let ctx = h.ctx.clone();
        let b = h.app.files()[0].path.clone();
        h.app.clip(&ctx, Some(b), false);
        let held = hold(&mut h);
        h.app.go_up();
        h.app.focus = crate::Focus::Grid;
        h.frame(Vec::new());
        assert!(h.app.cursor && h.app.target().is_none(), "the folder come up from, selected and not seen, still chosen");
        let counted = h.app.i18n.t_args("status-folders", &[("n", "1")]);
        assert!(!drawn(&h, &counted), "the status bar counts the items not shown");
        for key in [eframe::egui::Key::Delete, eframe::egui::Key::F2, eframe::egui::Key::Enter] {
            h.key(key);
            h.frame(Vec::new());
            assert!(h.app.delete_restore.delete_confirm.is_none() && h.app.rename.is_none() && h.app.dir == top, "{key:?} acted on an item not shown");
        }
        let copied = h.app.clip.as_ref().map(|c| c.text.clone()).expect("b.png copied");
        h.frame(vec![eframe::egui::Event::Paste(copied)]);
        h.frame(Vec::new());
        assert!(h.app.transfer.is_none() && h.app.paste_ask.is_none(), "pasted into the folder not shown");
        // The same from the menus: open the item selected, move the selection, a new folder.
        let selected = h.app.selected;
        for act in [crate::actions::Act::Open, crate::actions::Act::Go(crate::navigation::Go::Next), crate::actions::Act::NewFolder(None)] {
            h.app.act = Some(act.clone());
            h.frame(Vec::new());
            assert!(h.app.dir == top && h.app.selected == selected && h.app.new_folder.is_none(), "{act:?} acted on the folder not shown");
        }
        h.key_with(eframe::egui::Key::N, eframe::egui::Modifiers::COMMAND | eframe::egui::Modifiers::SHIFT);
        assert!(h.app.new_folder.is_none(), "Ctrl + Shift + N made a folder in the folder not shown");
        h.key(eframe::egui::Key::Escape);
        assert!(h.app.clip.is_none(), "Esc did not take the copy out");
        h.key(eframe::egui::Key::F5);
        assert!(h.app.network_folders.loud.contains(&top), "F5 did not read the folder again");
        h.key(eframe::egui::Key::Backspace);
        h.frame(Vec::new());
        let up = crate::source::parent(&top);
        assert_eq!(h.app.dir, up, "Backspace did not go up");
        // With the tree in front, its own Backspace goes up, once.
        h.app.focus = crate::Focus::Tree;
        h.key(eframe::egui::Key::Backspace);
        h.frame(Vec::new());
        assert_eq!(h.app.dir, crate::source::parent(&up), "Backspace in the tree did not go up once");
        release(&mut h, held);
    }

    /// Piero, 9/12: while the grid turns over a listing not shown, nothing of it is shown: the
    /// metadata panel under the grid does not name the file chosen in it (it did, with its
    /// metadata); once the listing is back, it names it again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn while_the_grid_turns_the_file_chosen_is_not_named() {
        if own_folder("share_wait::tests::while_the_grid_turns_the_file_chosen_is_not_named") {
            return;
        }
        let (mut h, _top) = in_sub("nas-meta", true);
        let held = hold(&mut h);
        h.app.go_up();
        let named = |h: &mut Harness| {
            h.frame(Vec::new());
            h.frame(Vec::new());
            h.painted.iter().filter(|(t, _)| t.contains("a.png")).count()
        };
        // a.png chosen, after the folder sub, in the listing not shown.
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 1, crate::Focus::Grid);
        assert_eq!(named(&mut h), 0, "the file chosen named while the grid turns");
        release(&mut h, held);
        h.until(|a| !a.list_hidden() && a.listing_pending.is_empty(), "the listing come");
        assert!(named(&mut h) >= 2, "the file chosen not named once listed");
    }

    /// A folder of this computer is not waited for: its grid read before shows at once, as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_move_on_this_computer_is_not_waited_for() {
        if own_folder("share_wait::tests::a_move_on_this_computer_is_not_waited_for") {
            return;
        }
        let (mut h, top) = in_sub("here-moves", false);
        let held = hold(&mut h);
        h.app.go_up();
        h.frame(Vec::new());
        assert!(h.app.dir == top && !h.app.waiting() && drawn(&h, "a.png"), "the grid read before not shown");
        release(&mut h, held);
    }

    /// Defect 4 seen on Windows 11 (9/12): Delete on a photo of a NAS switched off, confirmed, and nothing
    /// ever came, nothing said. As NET20: with no answer within `GIVE_UP` the share out of reach
    /// is said with its folder, the grid as it was, Delete free again; the answer that comes late
    /// is the deletion's outcome as always: the file out of the grid, and the message gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_on_a_share_with_no_answer_is_given_up() {
        if own_folder("share_wait::tests::a_deletion_on_a_share_with_no_answer_is_given_up") {
            return;
        }
        let mut h = on_share("nas-delete", true);
        let a = h.app.files()[0].path.clone();
        let held = hold(&mut h);
        h.app.start_delete(vec![a.clone()], crate::source::Deletion::Permanent);
        h.frame(Vec::new());
        age_deletion(&mut h, super::GIVE_UP / 2);
        h.frame(Vec::new());
        assert_eq!((h.app.error.is_none(), h.app.deleting.left), (true, 1), "given up before its time");
        age_deletion(&mut h, super::GIVE_UP / 2);
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&h.app.dir));
        assert_eq!(h.app.error, Some(said), "not given up");
        assert_eq!(h.app.deleting.left, 0, "Delete still waits for the deletion given up");
        assert!(h.app.files().iter().any(|f| f.path == a), "the file out of the grid with no answer");
        release(&mut h, held);
        h.until(|app| !app.files().iter().any(|f| f.path == a), "the late answer come");
        assert!(!std::path::Path::new(&format!("/{a}")).exists(), "the deletion given up was stopped: the file is still there");
        assert_eq!((h.app.error.clone(), h.app.deleting.left), (None, 0), "the late deletion still said not done");
    }

    /// The answer that comes late, after the giving up, is an error of the share out of reach
    /// (on Windows when the NAS stays off: "not found" after 56 s, Windows 11 9/12): the file said not
    /// deleted (WIN2A, Piero 16/12), in the grid, Delete free, nothing deleted again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_given_up_whose_late_answer_is_an_error() {
        if own_folder("share_wait::tests::a_deletion_given_up_whose_late_answer_is_an_error") {
            return;
        }
        let mut h = on_share("nas-delete-late-error", true);
        let a = h.app.files()[0].path.clone();
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a.clone()], crate::source::Deletion::Permanent);
        age_deletion(&mut h, super::GIVE_UP);
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&h.app.dir));
        assert_eq!(h.app.error, Some(said), "not given up");
        tx.send(late(&h, &a)).unwrap();
        h.frame(Vec::new());
        assert_eq!((h.app.error.clone(), h.app.deleting.left), (Some(not_done(&h, 1, &a)), 0), "the file not said not deleted");
        assert!(h.app.files().iter().any(|f| f.path == a), "the file out of the grid");
    }

    /// WIN2A (NAS of the tests, 17/12): a deletion on a network folder GNOME opens given up, the
    /// place still shown: both sentences said the raw gvfs path (`/run/user/…/gvfs/smb-share:…`).
    /// They name the place as the Network block does, as when the place is left (Piero, 17/12:
    /// the second message has the same readable name as the first).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_given_up_on_a_share_of_the_network_block_says_its_name() {
        if own_folder("share_wait::tests::a_deletion_given_up_on_a_share_of_the_network_block_says_its_name") {
            return;
        }
        let mut h = on_share("nas-delete-named", true);
        // A made-up name of the share in the Network block, clearly not a real one, so that the
        // place's name is not its path.
        let at = h.app.display(&h.app.dir);
        let share = crate::network::Share { name: "fake-share (fake-nas)".into(), path: format!("{}/", at.trim_end_matches(['/', '\\'])), unc: None };
        h.app.shares.network = vec![share];
        let a = h.app.files()[0].path.clone();
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a.clone()], crate::source::Deletion::Permanent);
        age_deletion(&mut h, super::GIVE_UP);
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, "fake-share (fake-nas)");
        assert_eq!(h.app.error, Some(said), "the share out of reach not said by its name");
        tx.send(late(&h, &a)).unwrap();
        h.frame(Vec::new());
        let second = h.app.i18n.t_plain("delete-not-done-unreached", &[("n", "1"), ("name", crate::source::name(&a)), ("folder", "fake-share (fake-nas)")]);
        assert_eq!((h.app.error.clone(), h.app.deleting.left), (Some(second), 0), "the file not deleted not said with the share's name");
    }

    /// What a share out of reach answers a deletion: on Windows "not found" (os error 53), as a
    /// NAS switched off answered after 56 s (Windows 11, 9/12); on Linux no route to the computer.
    const UNREACHED: &str = if cfg!(windows) { "NotFound (permanent) at delete => The network path was not found. (os error 53)" } else { "Unexpected (permanent) at delete => No route to host (os error 113)" };

    /// The answer of the deletion of `path`, of the place open, an error of the share out of reach.
    fn late(h: &Harness, path: &str) -> crate::loader::Msg {
        let deleted = crate::loader::Msg::Deleted(path.into(), crate::source::Deletion::Permanent, Err(("error-detail", UNREACHED.into())));
        crate::loader::Msg::At(h.app.base.clone(), Box::new(deleted))
    }

    /// The bar's sentence of `n` files of the open folder not deleted, the first `path`.
    fn not_done(h: &Harness, n: usize, path: &str) -> String {
        let (n, folder) = (n.to_string(), h.app.display(&h.app.dir));
        h.app.i18n.t_plain("delete-not-done-unreached", &[("n", &n), ("name", crate::source::name(path)), ("folder", &folder)])
    }

    /// WIN2A (Windows 11, 9/12): Delete on a photo of a NAS switched off, given up; the NAS on again,
    /// the folder read again in its time reached it, and the bar still said it out of reach; then
    /// Windows' own answer to the deletion, 56 s after it ("not found", os error 53), said it out
    /// of reach again, over the NAS back, the file not deleted. Once the share answers, the giving
    /// up is not said any more; Windows giving up says the file not deleted, until something else
    /// is done (Piero, 16/12: one may not be looking at the screen), and nothing is deleted again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_given_up_is_said_not_done_once_the_system_gives_up() {
        if own_folder("share_wait::tests::a_deletion_given_up_is_said_not_done_once_the_system_gives_up") {
            return;
        }
        let mut h = on_share("nas-delete-back", true);
        let a = h.app.files()[0].path.clone();
        let listing = h.app.listings.get(&h.app.dir).and_then(|l| l.as_ref().ok()).cloned().expect("not listed");
        let (base, dir) = (h.app.base.clone(), h.app.dir.clone());
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a.clone()], crate::source::Deletion::Permanent);
        age_deletion(&mut h, super::GIVE_UP);
        h.frame(Vec::new());
        assert!(h.app.error.is_some(), "not given up");
        // The NAS on again: the folder read again in its time reaches it, the file still there.
        tx.send(crate::loader::Msg::Listed(base.clone(), dir.clone(), Ok(listing.clone()))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.error, None, "the share out of reach still said, its folder read again");
        tx.send(late(&h, &a)).unwrap();
        h.frame(Vec::new());
        let said = Some(not_done(&h, 1, &a));
        assert_eq!(h.app.error, said, "the file not said not deleted");
        tx.send(crate::loader::Msg::Listed(base, dir, Ok(listing))).unwrap();
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.error, said, "the file not deleted no longer said, nothing else done");
        assert_eq!((h.app.deleting.left, h.app.deleting.wait.is_none()), (0, true), "a deletion under way again");
        assert!(h.app.files().iter().any(|f| f.path == a), "the file out of the grid");
    }

    /// Three files chosen, one done, the next left with no answer: given up, the system gives up
    /// that one and the loader does not try the last. One sentence, with how many (Piero, 16/12:
    /// a single message, with the number of the files not deleted); the one done not counted.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn files_given_up_are_said_not_deleted_together() {
        if own_folder("share_wait::tests::files_given_up_are_said_not_deleted_together") {
            return;
        }
        let mut h = on_share("nas-delete-three", true);
        let (a, b) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
        let c = format!("{}c.png", h.app.dir);
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![c.clone(), a.clone(), b], crate::source::Deletion::Permanent);
        tx.send(crate::loader::Msg::At(h.app.base.clone(), Box::new(crate::loader::Msg::Deleted(c, crate::source::Deletion::Permanent, Ok(()))))).unwrap();
        h.frame(Vec::new());
        age_deletion(&mut h, super::GIVE_UP);
        h.frame(Vec::new());
        assert!(h.app.error.is_some(), "not given up");
        tx.send(late(&h, &a)).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.error, Some(not_done(&h, 2, &a)), "not one sentence with the files not deleted");
    }

    /// WIN2A on Windows: given up, the place is left for the home folder within 10 s (another
    /// source, `C:\`, `place_watch`), and Windows' answer, 56 s after Delete, was dropped as of a
    /// place left (`Msg::At`): nothing said. The sentence of the files not deleted, with the
    /// folder as it was named, also from another place.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn files_given_up_are_said_not_deleted_from_another_place() {
        if own_folder("share_wait::tests::files_given_up_are_said_not_deleted_from_another_place") {
            return;
        }
        let mut h = on_share("nas-delete-elsewhere", true);
        let a = h.app.files()[0].path.clone();
        let said = not_done(&h, 1, &a);
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a.clone()], crate::source::Deletion::Permanent);
        age_deletion(&mut h, super::GIVE_UP);
        h.frame(Vec::new());
        assert!(h.app.error.is_some(), "not given up");
        // The place left, its base (`\\nas\photos\` on Windows) other than the one open.
        let left = h.app.base.clone();
        h.app.base = format!("{left}elsewhere/");
        let deleted = crate::loader::Msg::Deleted(a, crate::source::Deletion::Permanent, Err(("error-detail", UNREACHED.into())));
        tx.send(crate::loader::Msg::At(left.clone(), Box::new(deleted))).unwrap();
        h.frame(Vec::new());
        h.app.base = left;
        assert_eq!(h.app.error, Some(said), "the files not deleted not said from another place");
    }

    /// The 20 s run from the last answer: a slow deletion of several items, each answering within
    /// them, is not given up; once they stop answering, it is. A local deletion is not waited for.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_on_a_share_waits_from_its_last_answer() {
        if own_folder("share_wait::tests::a_deletion_on_a_share_waits_from_its_last_answer") {
            return;
        }
        let mut h = on_share("nas-delete-slow", true);
        let (a, b) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a.clone(), b.clone()], crate::source::Deletion::Permanent);
        age_deletion(&mut h, super::GIVE_UP * 3 / 4);
        tx.send(crate::loader::Msg::Deleted(a, crate::source::Deletion::Permanent, Ok(()))).unwrap();
        h.frame(Vec::new());
        age_deletion(&mut h, super::GIVE_UP / 2);
        h.frame(Vec::new());
        assert_eq!((h.app.error.is_none(), h.app.deleting.left), (true, 1), "given up within 20 s of its last answer");
        age_deletion(&mut h, super::GIVE_UP / 2);
        h.frame(Vec::new());
        assert_eq!((h.app.error.is_some(), h.app.deleting.left), (true, 0), "not given up 20 s after its last answer");
        let mut h = on_share("here-delete", false);
        let a = h.app.files()[0].path.clone();
        let (_held, _tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a], crate::source::Deletion::Permanent);
        assert!(h.app.deleting.wait.is_none(), "a deletion on this computer waited for");
    }

    /// The answer of a share out of reach, in time or late: on Windows "not found" (os error 53),
    /// which said the file was not there and read the folder again; it is the share out of reach.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_refused_by_a_share_out_of_reach_says_so() {
        if own_folder("share_wait::tests::a_deletion_refused_by_a_share_out_of_reach_says_so") {
            return;
        }
        let mut h = on_share("nas-delete-refused", true);
        let a = h.app.files()[0].path.clone();
        let (_held, tx) = answers_by_hand(&mut h);
        h.app.start_delete(vec![a.clone()], crate::source::Deletion::Permanent);
        let raw = if cfg!(windows) { "NotFound (permanent) at delete => The network path was not found. (os error 53)" } else { "Unexpected (permanent) at delete => No route to host (os error 113)" };
        tx.send(crate::loader::Msg::Deleted(a.clone(), crate::source::Deletion::Permanent, Err(("error-detail", raw.into())))).unwrap();
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&h.app.dir));
        assert_eq!(h.app.error, Some(said), "the share out of reach not said");
        assert!(h.app.files().iter().any(|f| f.path == a), "the file out of the grid");
    }
}
