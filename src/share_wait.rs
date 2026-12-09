//! A folder of a share of the network waited for after a move (Up, a subfolder, F5, the tree, a
//! bookmark, back to a folder): the grid turns until its listing comes, as while a place opens
//! (`opening`), not the folder before (P89 of 9/12: 45 s of the old grid under the new address,
//! nothing said); one seen before shows its old listing for `SHOW_AFTER` first. With no answer within `GIVE_UP` EyeCanSee gives
//! up: the share out of reach said in the bar, and back to the folder it came from, as an opening
//! that fails. The reading stuck is left to end on its own: its answer, late, goes to its folder's
//! listing, not shown. A folder of this computer is not waited for.

use std::time::{Duration, Instant};

use eframe::egui;

use crate::App;
use crate::source::{self, Listing};

/// How long a share of the network is waited for, a folder's listing after a move or an opening
/// (`opening`), before EyeCanSee gives up (Piero, 9/12: «20 secondi, non 10»).
pub(crate) const GIVE_UP: Duration = Duration::from_secs(20);

/// How long a folder of a share seen before shows its listing before, while read again after a
/// move, before the grid turns over it (Piero, 9/12): the old list at once, the circle only if
/// the new one has not come after a second. One never seen turns at once.
pub(crate) const SHOW_AFTER: Duration = Duration::from_secs(1);

/// The open folder, of a share, waited for (`App::wait_for`).
pub(crate) struct Wait {
    dir: String,
    /// The folder shown before, gone back to on giving up; `None`: none of this place (an
    /// opening), or the same one (F5).
    from: Option<String>,
    /// F5: the listing before it, shown again on giving up.
    kept: Option<Listing>,
    /// A place entered again from another (`share_seen`): the address of the place before, opened
    /// again on giving up.
    place: Option<String>,
    pub(crate) since: Instant,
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
        self.network_folders.waiting = wait.then(|| Wait { dir: dir.clone(), from: before.filter(|b| b != dir), kept: None, place: None, since: Instant::now() });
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
        self.network_folders.waiting = Some(Wait { dir: self.dir.clone(), from: None, kept: None, place: Some(place), since });
    }

    /// F5 (`refresh`): the listing before it, shown again if the folder is given up.
    pub(crate) fn keep_while_waiting(&mut self, listing: Listing) {
        if let Some(w) = &mut self.network_folders.waiting {
            w.kept = Some(listing);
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

    /// Whether the open folder is waited for with the grid turning (`grid_counts`): at once with
    /// no listing to show, after `SHOW_AFTER` over the one read before. Until then that one is
    /// shown, its keys working.
    pub(crate) fn waiting(&self) -> bool {
        let old = self.listings.contains_key(&self.dir);
        self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == self.dir && (!old || w.since.elapsed() >= SHOW_AFTER))
    }

    /// A listing of `dir` came: an answer, no longer waited for; what it shows goes as before
    /// (`network_listed`).
    pub(crate) fn listing_came(&mut self, dir: &str) {
        if self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == dir) {
            self.network_folders.waiting = None;
        }
    }

    /// Every frame: the folder waited for `GIVE_UP` is given up (`give_up`); a frame is asked for
    /// then, and at `SHOW_AFTER`, when the grid starts turning, also with the window left alone.
    pub(crate) fn give_up_waiting(&mut self, ctx: &egui::Context) {
        let Some(w) = &self.network_folders.waiting else { return };
        let (left, turn) = (left(w.since, Instant::now()), SHOW_AFTER.saturating_sub(w.since.elapsed()));
        if !left.is_zero() {
            return ctx.request_repaint_after(if turn.is_zero() { left } else { turn });
        }
        if let Some(w) = self.network_folders.waiting.take() {
            self.give_up(ctx, w);
        }
    }

    /// The share did not answer: said in the bar, with the folder's address, and back to the
    /// folder shown before (not waited for again), or for F5 its listing before; a place entered
    /// again, back to the place before, opened as any address (not from what is remembered, which
    /// would come back here). With none, the folder says it in place of its listing, until its
    /// answer comes.
    fn give_up(&mut self, ctx: &egui::Context, w: Wait) {
        let said = self.i18n.error(source::NETWORK_UNREACHED, &self.display(&w.dir));
        log!("network folder {:?}: no answer in {GIVE_UP:?}, given up", w.dir);
        // Its answer, late, is as any other reading's: one that does not reach the share keeps
        // what is shown again (`network_listed`), not only F5's.
        self.network_folders.loud.remove(&w.dir);
        if let Some(place) = w.place {
            self.open_fresh(ctx, &place, false);
            self.error = Some(said);
            return;
        }
        match (w.from.filter(|f| self.listings.contains_key(f)), w.kept) {
            (Some(from), _) => {
                self.set_dir(from);
                self.network_folders.waiting = None;
            }
            (None, Some(kept)) => self.insert_listing(&w.dir, Ok(kept)),
            (None, None) if !self.listings.contains_key(&w.dir) => return self.insert_listing(&w.dir, Err(said)),
            (None, None) => {}
        }
        self.error = Some(said);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// A folder `name` (a.png) of a NAS, its subfolder `sub` (b.png) open and listed; the folder's
    /// address. With `network` off, both of this computer.
    fn in_sub(name: &str, network: bool) -> (Harness, String) {
        crate::watch::AS_NETWORK.set(network);
        let top = folder(name, &["a.png"]);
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

    /// Whether `name` was drawn in the last frame (a cell of the grid).
    fn drawn(h: &Harness, name: &str) -> bool {
        h.painted.iter().any(|(t, _)| t.contains(name))
    }

    /// P89 (9/12): Up from a folder of a NAS out of reach showed the old grid of the folder above
    /// under its address, for 45 s, nothing said. Piero, 9/12: the old grid at once, its keys
    /// working; if the new listing has not come after `SHOW_AFTER`, the grid turns, the window
    /// free, and shows it once it comes.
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
        assert!(drawn(&h, "a.png") && h.app.target().is_some_and(|t| t.ends_with("sub/")), "the old grid not shown at once, with its keys");
        h.app.network_folders.waiting.as_mut().expect("not waited for").since -= super::SHOW_AFTER;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(!drawn(&h, "a.png") && !drawn(&h, "b.png"), "a grid drawn after a second, not the grid turning");
        release(&mut h, held);
        h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the listing come");
        h.frame(Vec::new());
        assert!(drawn(&h, "a.png") && h.app.error.is_none(), "the folder not shown once listed");
    }

    /// NET20 (Piero, 9/12: «20 secondi, non 10»): with no answer within `GIVE_UP`, the share out of
    /// reach is said, with the folder's address, and the folder before is back; the answer that
    /// comes late does not take the user there.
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
        h.app.network_folders.waiting.as_mut().expect("not waited for").since -= super::GIVE_UP / 2;
        h.frame(Vec::new());
        assert_eq!((h.app.dir.clone(), h.app.error.is_none()), (top.clone(), true), "given up before its time");
        h.app.network_folders.waiting.as_mut().expect("not waited for").since -= super::GIVE_UP / 2;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&top));
        assert_eq!((h.app.dir.clone(), h.app.error.clone()), (sub.clone(), Some(said.clone())), "not given up");
        assert!(drawn(&h, "b.png") && !h.app.waiting(), "the folder before not shown again");
        release(&mut h, held);
        h.until(|a| a.listing_pending.is_empty(), "the late answers come");
        h.frame(Vec::new());
        assert_eq!((h.app.dir.clone(), h.app.error.clone()), (sub, Some(said)), "the late answer took the user away");
    }

    /// NET20 with F5: the folder read again turns; given up, its listing before is back, with the
    /// share out of reach said, and stays when the late answer does not reach the share.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn f5_on_a_share_with_no_answer_is_given_up() {
        if own_folder("share_wait::tests::f5_on_a_share_with_no_answer_is_given_up") {
            return;
        }
        let (mut h, _top) = in_sub("nas-f5", true);
        let sub = h.app.dir.clone();
        // The share out of reach: its answer, late, does not reach it.
        let path = std::path::PathBuf::from(format!("/{}", sub.trim_end_matches('/')));
        let away = path.with_extension("away");
        std::fs::rename(&path, &away).unwrap();
        let held = hold(&mut h);
        h.app.refresh();
        h.frame(Vec::new());
        assert!(!drawn(&h, "b.png"), "a grid drawn, not the grid turning");
        h.app.network_folders.waiting.as_mut().expect("not waited for").since -= super::GIVE_UP;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&sub));
        assert_eq!((h.app.dir.clone(), h.app.error.clone()), (sub, Some(said)), "not given up");
        assert!(drawn(&h, "b.png"), "the listing before F5 not back");
        release(&mut h, held);
        h.until(|a| a.listing_pending.is_empty(), "the late answer come");
        h.frame(Vec::new());
        std::fs::rename(&away, &path).unwrap();
        assert!(drawn(&h, "b.png"), "the late answer that did not reach the share emptied the grid");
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
        h.app.network_folders.waiting.as_mut().expect("not waited for").since -= super::SHOW_AFTER;
        h.app.focus = crate::Focus::Grid;
        h.frame(Vec::new());
        assert!(h.app.cursor && h.app.target().is_none(), "the folder come up from, selected and not seen, still chosen");
        let counted = h.app.i18n.t_args("status-folders", &[("n", "1")]);
        assert!(!drawn(&h, &counted), "the status bar counts the items not shown");
        for key in [eframe::egui::Key::Delete, eframe::egui::Key::F2, eframe::egui::Key::Enter] {
            h.key(key);
            h.frame(Vec::new());
            assert!(h.app.delete_confirm.is_none() && h.app.rename.is_none() && h.app.dir == top, "{key:?} acted on an item not shown");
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
}
