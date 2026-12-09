//! A folder of a share of the network waited for after a move (Up, a subfolder, F5, the tree, a
//! bookmark, back to a folder): the grid turns until its listing comes, as while a place opens
//! (`opening`), not the folder before nor an old listing of this one (P89 of 9/12: 45 s of the
//! old grid under the new address, nothing said). A folder of this computer is not waited for.

use crate::App;

/// The open folder, of a share, waited for (`App::wait_for`).
pub(crate) struct Wait {
    dir: String,
}

impl App {
    /// The folder shown, before `set_dir` moves: none while a folder is waited for.
    pub(crate) fn shown_before(&self) -> Option<String> {
        match &self.network_folders.waiting {
            Some(_) => None,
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
        self.network_folders.waiting = wait.then(|| Wait { dir: dir.clone() });
    }

    /// Whether the open folder is waited for: the grid turns (`grid_counts`).
    pub(crate) fn waiting(&self) -> bool {
        self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == self.dir)
    }

    /// A listing of `dir` came: an answer, no longer waited for; what it shows goes as before
    /// (`network_listed`).
    pub(crate) fn listing_came(&mut self, dir: &str) {
        if self.network_folders.waiting.as_ref().is_some_and(|w| w.dir == dir) {
            self.network_folders.waiting = None;
        }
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
    /// under its address, for 45 s, nothing said. The grid turns while its listing is on its way,
    /// the window free, and shows it once it comes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_move_on_a_share_turns_the_grid_until_its_listing() {
        if own_folder("share_wait::tests::a_move_on_a_share_turns_the_grid_until_its_listing") {
            return;
        }
        let (mut h, top) = in_sub("nas-turns", true);
        let held = hold(&mut h);
        h.app.go_up();
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.dir, top, "not moved up");
        assert!(!drawn(&h, "a.png") && !drawn(&h, "b.png"), "a grid drawn, not the grid turning");
        release(&mut h, held);
        h.until(|a| !a.waiting() && a.listing_pending.is_empty(), "the listing come");
        h.frame(Vec::new());
        assert!(drawn(&h, "a.png") && h.app.error.is_none(), "the folder not shown once listed");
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
