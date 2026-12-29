//! A folder of a share of the network entered again by its address (Piero, 9/12 evening): one
//! seen before in this run is entered at once, whichever way (the address bar, a bookmark, a row
//! of the Network block, a drive letter, File > Open location), as after a move (`share_wait`):
//! the grid turns until the new listing comes, never over the one read before (Piero, 10/12
//! evening: «né l'elenco di prima»), and after `GIVE_UP` EyeCanSee gives up, back to the place it
//! came from. Opening the
//! address looks at the share (`source::open` makes it canonical), which waits when the share does
//! not answer (Windows 11, 9/12: `Y:\` entered again turned 20 s, then was given up): the place is
//! taken from what was remembered instead, by the text of the address only. A folder of this
//! computer opens as before.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;

use crate::App;
use crate::source::{Listing, Source, Store};

/// What is remembered of the folders of a share of the network seen in this run.
#[derive(Default)]
pub(crate) struct Seen {
    /// The addresses of a share opened (`key`): their place's base and folder.
    asked: HashMap<String, (String, String)>,
    /// The places of a share by base: their store, to open them again without the share.
    stores: HashMap<String, Store>,
    /// The listings of the folders of a share, by base and folder, kept while another place is
    /// open (`App::keep_seen`).
    listings: HashMap<(String, String), Listing>,
    /// A bookmark opened whose share has not answered yet whether its folder is there.
    check: Option<Check>,
}

/// An address as remembered: a `file://` one as its path, `\` as `/`, without the last `/`; on
/// Windows (`windows`) in small letters, as Windows reads it (`network::share_key`: `y:\film` is
/// `Y:\Film\`), on Linux as it is (capitals count).
pub(crate) fn key(address: &str, windows: bool) -> String {
    let a = address.trim();
    let path = url::Url::parse(a).ok().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok());
    let a = path.map_or_else(|| a.to_string(), |p| p.to_string_lossy().into_owned());
    let a = a.replace('\\', "/").trim_end_matches('/').to_string();
    if windows { a.to_lowercase() } else { a }
}

/// The folder of the place `base` that `address` names by its text, as the listings know it
/// ("Film/" for `Y:\Film` on `Y:\`, "" for its root); `None` outside it.
pub(crate) fn dir_in(base: &str, address: &str, windows: bool) -> Option<String> {
    let address = key(address, windows);
    let rest = address.strip_prefix(&key(base, windows))?;
    if !rest.is_empty() && !rest.starts_with('/') {
        return None;
    }
    let rest = rest.trim_start_matches('/');
    Some(if rest.is_empty() { String::new() } else { format!("{rest}/") })
}

/// Of the folders `dirs` with a listing, the one `dir` names (`dir_in`), with its own capitals;
/// on Windows (`windows`) whatever capitals `dir` has.
pub(crate) fn pick_dir<'a>(mut dirs: impl Iterator<Item = &'a str>, dir: &str, windows: bool) -> Option<String> {
    dirs.find(|d| if windows { d.to_lowercase() == dir.to_lowercase() } else { *d == dir }).map(String::from)
}

/// Whether the folder `path` is found gone, the one above it found there: its share answered
/// that it is not there. An error (a share that does not answer) is not.
fn gone(path: &Path) -> bool {
    path.try_exists().is_ok_and(|there| !there) && path.parent().is_some_and(|p| p.try_exists().is_ok_and(|there| there))
}

/// A bookmark of a folder of a share seen before, opened while its share did not answer within
/// `FIRST_WAIT` whether the folder is there (`App::bookmark_gone`).
pub(crate) struct Check {
    answer: Receiver<bool>,
    mark: crate::bookmarks::Bookmark,
    /// The folder entered, of the place `base`.
    base: String,
    dir: String,
    /// The place it was entered from, gone back to if the answer is that the folder is gone.
    place: Option<String>,
    /// The share out of reach said of the folder, taken back if the answer is that it is gone.
    unreached: String,
}

impl App {
    /// The place of `address` (`open_now_or_later`) when it is a folder of a share of the network
    /// whose listing is remembered: from what is remembered, without asking the share.
    pub(crate) fn seen_place(&self, address: &str) -> Option<Source> {
        let address = address.trim();
        if !crate::opening::away(address) || !crate::share_wait::network_address(address) {
            return None;
        }
        let seen = &self.network_folders.seen;
        let windows = cfg!(windows);
        let asked = seen.asked.get(&key(address, windows)).cloned().filter(|(b, d)| self.listing_seen(b, d));
        let current = Some(self.base.as_str()).filter(|b| !b.is_empty());
        let by_text = || {
            let bases = seen.stores.keys().map(String::as_str).chain(current);
            let found = bases.filter_map(|b| Some((b.to_string(), pick_dir(self.dirs_seen(b), &dir_in(b, address, windows)?, windows)?)));
            found.max_by_key(|(b, _)| b.len())
        };
        let (base, dir) = asked.or_else(by_text)?;
        let op = match base == self.base {
            true => self.loader.as_ref()?.store(),
            false => seen.stores.get(&base)?.clone(),
        };
        Some(Source { op, base, dir, start: None, home: false })
    }

    /// The folders of `base` with a listing to show: kept, or of the place open.
    fn dirs_seen<'a>(&'a self, base: &'a str) -> impl Iterator<Item = &'a str> {
        let kept = self.network_folders.seen.listings.keys().filter(move |(b, _)| b == base).map(|(_, d)| d.as_str());
        let open = self.listings.iter().filter(move |(_, l)| base == self.base && l.is_ok()).map(|(d, _)| d.as_str());
        kept.chain(open)
    }

    /// Whether the folder `dir` of `base` has a listing to show: kept, or of the place open.
    fn listing_seen(&self, base: &str, dir: &str) -> bool {
        let kept = self.network_folders.seen.listings.contains_key(&(base.to_string(), dir.to_string()));
        kept || (base == self.base && matches!(self.listings.get(dir), Some(Ok(_))))
    }

    /// `opened`: a folder of a share opened by `address` (not a file in it), remembered with its
    /// place's store.
    pub(crate) fn remember_seen(&mut self, address: &str, s: &Source) {
        if s.start.is_some() || s.base.contains("://") || !crate::share_wait::network_address(address.trim()) {
            return;
        }
        let seen = &mut self.network_folders.seen;
        seen.asked.insert(key(address, cfg!(windows)), (s.base.clone(), s.dir.clone()));
        seen.stores.insert(s.base.clone(), s.op.clone());
    }

    /// What is remembered of the place `base` forgotten: its drive leads to another share now
    /// (`drive_moved`), whose folders are other ones.
    pub(crate) fn forget_seen(&mut self, base: &str) {
        let seen = &mut self.network_folders.seen;
        seen.asked.retain(|_, (b, _)| b != base);
        seen.stores.remove(base);
        seen.listings.retain(|(b, _), _| b != base);
    }

    /// `opened`, before the place open is left: the listings of its folders on a share kept, with
    /// its store, as many files at most as `let_go_listings` keeps (those of the places left
    /// before go first). The others are let go.
    pub(crate) fn keep_seen(&mut self) {
        let listings = std::mem::take(&mut self.listings);
        let Some(loader) = &self.loader else { return };
        let kept: Vec<_> = listings.into_iter().filter_map(|(d, l)| Some((d, l.ok()?))).filter(|(d, _)| self.on_network_share(d)).collect();
        if kept.is_empty() {
            return;
        }
        let (base, seen) = (self.base.clone(), &mut self.network_folders.seen);
        seen.stores.insert(base.clone(), loader.store());
        seen.listings.extend(kept.into_iter().map(|(d, l)| ((base.clone(), d), l)));
        let held: usize = seen.listings.values().map(|l| l.files.len()).sum();
        if held > crate::listing::kept_files() {
            seen.listings.retain(|(b, _), _| *b == base);
        }
    }

    /// Opens again `s`, the remembered place of `address` (`seen_place`): its listing before shown,
    /// read again, waited for as after a move (`share_wait`); given up, back to the place before.
    pub(crate) fn reenter(&mut self, ctx: &egui::Context, address: &str, back: bool, s: Source) {
        log!("opening {:?}: seen before, its listing shown while read again", address.trim());
        let to = format!("{}{}", s.base, s.dir);
        let before = Some(format!("{}{}", self.base, self.dir)).filter(|b| !self.base.is_empty() && *b != to);
        self.opened(ctx, address, back, Ok(s));
        self.wait_entered_again(before);
    }

    /// A bookmark of a folder of a share seen before, `s` its place (`open_bookmark`): whether the
    /// share answers within `FIRST_WAIT` that the folder is gone (`bm-missing-place`, as for any
    /// bookmark). Not looked at on the window's thread, where a share that does not answer stood
    /// it still, then had the bookmark said missing (Piero, 9/12). A later answer that it is gone
    /// is said as well (`poll_bookmark_check`); none, the folder before shows, given up after
    /// `GIVE_UP`, the bookmark as it is.
    pub(crate) fn bookmark_gone(&mut self, ctx: &egui::Context, mark: &crate::bookmarks::Bookmark, s: &Source) -> Option<&'static str> {
        let path = url::Url::parse(&mark.address).ok().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok());
        let path = path.unwrap_or_else(|| PathBuf::from(&mark.address));
        let (tx, answer) = std::sync::mpsc::channel();
        #[cfg(test)]
        let door = crate::opening::door();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            #[cfg(test)]
            if let Some(door) = &door {
                crate::opening::wait_at(door);
            }
            let _ = tx.send(gone(&path));
            repaint.request_repaint();
        });
        match answer.recv_timeout(crate::opening::window_wait(crate::opening::FIRST_WAIT)) {
            Ok(gone) => return gone.then_some("bm-missing-place"),
            Err(_) => log!(told: "bookmark {}: no answer yet whether it is there", crate::address_log::for_log(&mark.address)),
        }
        let place = Some(format!("{}{}", self.base, self.dir)).filter(|b| !self.base.is_empty() && *b != format!("{}{}", s.base, s.dir));
        let unreached = self.i18n.error(crate::source::NETWORK_UNREACHED, &crate::navigation::shown(&s.base, &s.dir));
        self.network_folders.seen.check = Some(Check { answer, mark: mark.clone(), base: s.base.clone(), dir: s.dir.clone(), place, unreached });
        None
    }

    /// Every frame: the answer, late, of a bookmark's share (`bookmark_gone`). That the folder is
    /// gone is said as at once (Piero, 9/12): the bookmark said missing, not the share out of
    /// reach, and back to the place it was opened from, if still on the folder; anything else
    /// leaves things as they are. Dropped when another address opens.
    pub(crate) fn poll_bookmark_check(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.network_folders.seen.check else { return };
        let gone = match c.answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            answer => answer.unwrap_or(false),
        };
        let Some(c) = self.network_folders.seen.check.take() else { return };
        if !gone {
            return;
        }
        log!(told: "bookmark {}: its share answered it is gone", crate::address_log::for_log(&c.mark.address));
        // Answered: no longer waited for, nor given up.
        self.listing_came(&c.dir);
        let on_it = self.base == c.base && c.dir.starts_with(self.dir.as_str());
        if let (true, Some(place)) = (on_it, &c.place) {
            self.open_fresh(ctx, place, false);
        }
        if self.error.as_ref() == Some(&c.unreached) {
            self.error = None;
        }
        self.tell_missing_bookmark(&c.mark, "bm-missing-place");
    }

    /// `open_now_or_later`: a bookmark's answer still awaited is dropped when another address opens.
    pub(crate) fn drop_bookmark_check(&mut self, address: &str) {
        if self.network_folders.seen.check.as_ref().is_some_and(|c| c.mark.address != address) {
            self.network_folders.seen.check = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, channel};

    use eframe::egui::{self, Key};

    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::share_wait::GIVE_UP;

    #[test]
    fn addresses_by_their_text() {
        assert_eq!(super::key(r" Y:\Film\ ", false), "Y:/Film");
        // A file:// address of a Linux path is a path only where the paths are Linux ones.
        #[cfg(unix)]
        assert_eq!(super::key("file:///mnt/nas-prova/foto/", false), "/mnt/nas-prova/foto");
        assert_eq!(super::dir_in(r"Y:\", r"Y:\", false), Some(String::new()));
        assert_eq!(super::dir_in(r"Y:\", "Y:", false), Some(String::new()));
        assert_eq!(super::dir_in(r"Y:\", r"Y:\Film", false), Some("Film/".into()));
        assert_eq!(super::dir_in(r"\\nas-prova\foto\", r"\\nas-prova\foto\Film\2024\", false), Some("Film/2024/".into()));
        assert_eq!(super::dir_in("/", "/mnt/nas-prova/foto/", false), Some("mnt/nas-prova/foto/".into()));
        // A file:// address of a Linux path is a path only where the paths are Linux ones.
        #[cfg(unix)]
        assert_eq!(super::dir_in("/", "file:///mnt/nas-prova/", false), Some("mnt/nas-prova/".into()));
        assert_eq!(super::dir_in(r"Y:\", r"Z:\Film", false), None);
        assert_eq!(super::dir_in(r"\\nas-prova\foto\", r"\\nas-prova\fotografie", false), None);
        assert_eq!(super::dir_in("/", "mnt/relative", false), None);
    }

    /// Point 5 of 9/12: on Windows a place is the same with other capitals or other separators, as
    /// Windows reads it (`network::share_key`); on Linux capitals count.
    #[test]
    fn addresses_as_windows_reads_them() {
        let same = |a: &str, b: &str, windows| super::key(a, windows) == super::key(b, windows);
        assert!(same(r"y:\film", r"Y:\Film\", true));
        assert!(same("//nas-prova/foto/Film", r"\\nas-prova\foto\Film\", true));
        assert!(same(r"\\NAS-PROVA\Foto\film", r"\\nas-prova\foto\Film", true));
        assert!(!same("/mnt/NAS-prova/foto", "/mnt/nas-prova/foto", false));
        let dir = super::dir_in(r"Y:\", r"y:\FILM\2024", true).expect("not on Y:");
        let dirs = ["Film/", "Film/2024/", ""];
        assert_eq!(super::pick_dir(dirs.into_iter(), &dir, true), Some("Film/2024/".into()));
        let dir = super::dir_in(r"\\nas-prova\foto\", "//NAS-prova/FOTO/film", true).expect("not on the share");
        assert_eq!(super::pick_dir(dirs.into_iter(), &dir, true), Some("Film/".into()));
        let dir = super::dir_in("/", "/mnt/nas-prova/FILM", false).expect("not on /");
        assert_eq!(super::pick_dir(["mnt/nas-prova/Film/"].into_iter(), &dir, false), None);
    }

    /// A share entered again: the app, the share's folder (as the app names it), its address, the
    /// folder it was left for (`here`), the NAS on the disk and its readings held.
    struct Again {
        h: Harness,
        share: String,
        address: String,
        here: String,
        nas: PathBuf,
        held: Option<Receiver<crate::loader::Msg>>,
        /// While it is kept, what is asked of the share waits (`place_watch::hold`).
        silent: Option<Box<dyn std::any::Any>>,
    }

    /// The folder `foto` (a.png) of a NAS `name`, opened on the network (`AS_NETWORK`) by its
    /// address (with `drive`, by a link to it, as `Y:\` on Windows), then the folder `name-here`
    /// (b.png) opened from the address bar; then the NAS switched off: moved away, its readings
    /// held, its openings waiting (`hold_openings`, given back with `openings`), and what is asked of it silent: the
    /// folder moved away would say that it is not there, an answer that can come at any moment.
    fn switched_off(name: &str, drive: bool) -> (Again, crate::opening::HeldOpenings) {
        crate::watch::AS_NETWORK.set(true);
        let share = folder(&format!("{name}/foto"), &["a.png"]);
        let here = folder(&format!("{name}-here"), &["b.png"]);
        let mut address = format!("{}/", share.display());
        if drive {
            let link = share.with_file_name("drive");
            #[cfg(unix)]
            std::os::unix::fs::symlink(&share, &link).unwrap();
            #[cfg(windows)]
            std::os::windows::fs::symlink_dir(&share, &link).unwrap();
            address = format!("{}/", link.display());
        }
        let mut h = Harness::start(&address);
        h.until(|a| a.listing_pending.is_empty() && a.files().first().is_some_and(|f| f.path.ends_with("a.png")), "the share listed");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        let share = h.app.dir.clone();
        let place = h.app.place_of(&share).expect("not on the network");
        h.app.open_source(&h.ctx.clone(), &format!("{}/", here.display()));
        h.until(|a| a.listing_pending.is_empty() && a.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the folder here listed");
        let here = h.app.dir.clone();
        let nas = share_root(&share);
        std::fs::rename(&nas, nas.with_extension("off")).unwrap();
        let held = Some(std::mem::replace(&mut h.app.rx, channel().1));
        let openings = crate::opening::hold_openings();
        let silent: Option<Box<dyn std::any::Any>> = Some(Box::new(crate::place_watch::hold(Path::new(&place), crate::place_watch::Held::Silent)));
        // What was asked of it before, as the thumbnail of a.png, ends as no answer.
        crate::place_watch::forget(&place);
        h.keep_painted = true;
        h.app.focus = crate::Focus::Grid;
        (Again { h, share, address, here, nas, held, silent }, openings)
    }

    /// The NAS of the folder `share` (of the app's root): the folder above it.
    fn share_root(share: &str) -> PathBuf {
        Path::new(&format!("/{share}")).parent().unwrap().to_path_buf()
    }

    fn drawn(h: &Harness, name: &str) -> bool {
        h.painted.iter().any(|(t, _)| t.contains(name))
    }

    /// The share entered again is entered at once, the grid turning, its listing before not shown
    /// (Piero, 10/12 evening: «né l'elenco di prima»); after `GIVE_UP`, back to the folder it came
    /// from with the share out of reach said, nothing else.
    fn shown_at_once_then_given_up(mut a: Again, openings: crate::opening::HeldOpenings) -> Harness {
        let h = &mut a.h;
        h.frame(Vec::new());
        assert!(!h.app.opening() && h.app.dir == a.share, "the share not entered at once: {:?}", h.app.dir);
        h.frame(Vec::new());
        assert!(!drawn(h, "a.png") && h.app.list_hidden() && h.app.error.is_none(), "its listing before shown, not the grid turning");
        (h.app.cursor, h.app.selected) = (true, 0);
        assert!(h.app.target().is_none(), "the keys act on a listing not shown");
        h.app.cursor = false;
        drop(openings);
        silent_for_long(h, &a.share);
        h.frame(Vec::new());
        h.frame(Vec::new());
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&a.share));
        assert_eq!((h.app.dir.clone(), h.app.error.clone()), (a.here.clone(), Some(said)), "not given up, back to the folder before");
        assert!(h.app.notice.is_none(), "something else said: {:?}", h.app.notice.as_ref().map(|n| &n.text));
        if let Some(held) = a.held.take() {
            h.app.rx = held;
        }
        let _ = std::fs::rename(a.nas.with_extension("off"), &a.nas);
        a.silent = None;
        a.h
    }

    /// The share `share`, entered, silent for `GIVE_UP`. Asked for its folder first: a request that starts later would be
    /// the first of the place, and its silence would count from there.
    fn silent_for_long(h: &mut Harness, share: &str) {
        let place = h.app.place_of(share).expect("not on the network");
        h.until(|_| crate::place_watch::asked(&place), "its folder asked for");
        crate::share_wait::waited_silent_for(&mut h.app, GIVE_UP);
    }

    /// The address bar: the share's address typed, Enter.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_entered_again_from_the_address_bar() {
        if own_folder("share_seen::tests::a_share_entered_again_from_the_address_bar") {
            return;
        }
        let (mut a, openings) = switched_off("again-bar", false);
        typed(&mut a.h, &a.address);
        let _ = shown_at_once_then_given_up(a, openings);
    }

    fn typed(h: &mut Harness, address: &str) {
        h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
        h.app.address.clear();
        h.frame(Vec::new());
        h.frame(vec![egui::Event::Text(address.to_string())]);
        h.key(Key::Enter);
    }

    /// A bookmark of the share: not said missing while the share does not answer, nor after
    /// giving up; the bookmark stays.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_entered_again_from_a_bookmark() {
        if own_folder("share_seen::tests::a_share_entered_again_from_a_bookmark") {
            return;
        }
        let (mut a, openings) = switched_off("again-bookmark", false);
        let mark = crate::bookmarks::Bookmark { name: String::new(), address: a.address.clone() };
        a.h.app.settings.bookmarks = vec![mark];
        let ctx = a.h.ctx.clone();
        a.h.app.open_bookmark(&ctx, 0);
        let marks = a.h.app.settings.bookmarks.clone();
        let h = shown_at_once_then_given_up(a, openings);
        assert_eq!(h.app.settings.bookmarks, marks, "the bookmark changed after giving up");
    }

    /// Piero, 9/12: a bookmark of a folder seen before on a share that answers, the folder gone:
    /// said missing as for any bookmark, the folder open staying.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_bookmark_of_a_folder_gone_from_a_share_that_answers() {
        if own_folder("share_seen::tests::a_bookmark_of_a_folder_gone_from_a_share_that_answers") {
            return;
        }
        let (mut a, openings) = switched_off("again-gone", false);
        drop(openings);
        a.silent = None;
        std::fs::rename(a.nas.with_extension("off"), &a.nas).unwrap();
        let foto = format!("/{}", a.share.trim_end_matches('/'));
        std::fs::rename(&foto, format!("{foto}-gone")).unwrap();
        let mark = crate::bookmarks::Bookmark { name: String::new(), address: a.address.clone() };
        a.h.app.settings.bookmarks = vec![mark.clone()];
        let ctx = a.h.ctx.clone();
        a.h.app.open_bookmark(&ctx, 0);
        let md = crate::save_dialogs::md;
        let text = a.h.app.i18n.t_args("bm-missing-place", &[("name", &md(mark.label())), ("address", &md(&mark.address))]);
        assert_eq!(a.h.app.notice.as_ref().map(|n| n.text.clone()), Some(text), "not said missing");
        assert_eq!((a.h.app.dir.clone(), a.h.app.settings.bookmarks.len()), (a.here.clone(), 1), "the folder open left, or the bookmark taken away");
    }

    /// A bookmark of the folder `foto` seen before, opened with its NAS answering only later, and
    /// then that the folder is gone (moved away, the NAS there): the folder before shown meanwhile.
    fn bookmark_answered_late(name: &str) -> (Again, crate::opening::HeldOpenings, crate::bookmarks::Bookmark) {
        let (mut a, openings) = switched_off(name, false);
        std::fs::rename(a.nas.with_extension("off"), &a.nas).unwrap();
        let foto = format!("/{}", a.share.trim_end_matches('/'));
        std::fs::rename(&foto, format!("{foto}-gone")).unwrap();
        let mark = crate::bookmarks::Bookmark { name: String::new(), address: a.address.clone() };
        a.h.app.settings.bookmarks = vec![mark.clone()];
        let ctx = a.h.ctx.clone();
        a.h.app.open_bookmark(&ctx, 0);
        a.h.frame(Vec::new());
        assert!(a.h.app.dir == a.share && a.h.app.notice.is_none(), "not entered at once while its share had not answered");
        (a, openings, mark)
    }

    /// After the late answer that the folder is gone: said missing as when it answers at once,
    /// back to the folder before, the share not said out of reach, the bookmark as it is.
    fn said_gone_as_today(mut a: Again, mark: crate::bookmarks::Bookmark) {
        a.h.until(|app| app.notice.is_some() && !app.opening(), "the late answer said");
        let md = crate::save_dialogs::md;
        let text = a.h.app.i18n.t_args("bm-missing-place", &[("name", &md(mark.label())), ("address", &md(&mark.address))]);
        assert_eq!(a.h.app.notice.as_ref().map(|n| n.text.clone()), Some(text), "not said missing");
        assert_eq!((a.h.app.dir.clone(), a.h.app.error.clone()), (a.here.clone(), None), "not back to the folder before, or something else said");
        // The folder before, of the network here too, read again: nothing waited for after it.
        a.h.app.rx = a.held.take().expect("the readings held");
        a.h.until(|app| app.listing_pending.is_empty(), "the folder before read again");
        a.h.frame(Vec::new());
        assert!(a.h.app.network_folders.waiting.is_none() && a.h.app.error.is_none(), "the folder gone still waited for");
        assert_eq!(a.h.app.settings.bookmarks, [mark], "the bookmark changed");
    }

    /// Piero, 9/12: the share answers after `FIRST_WAIT`, before `GIVE_UP`, that the bookmarked
    /// folder is gone: as when it answers at once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_late_answer_that_a_bookmarked_folder_is_gone() {
        if own_folder("share_seen::tests::a_late_answer_that_a_bookmarked_folder_is_gone") {
            return;
        }
        let (mut a, openings, mark) = bookmark_answered_late("again-late");
        drop(openings);
        a.silent = None;
        said_gone_as_today(a, mark);
    }

    /// Piero, 9/12: the share answers after `GIVE_UP` that the bookmarked folder is gone: the share
    /// out of reach, said meanwhile, gives way to the bookmark said missing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_answer_after_giving_up_that_a_bookmarked_folder_is_gone() {
        if own_folder("share_seen::tests::an_answer_after_giving_up_that_a_bookmarked_folder_is_gone") {
            return;
        }
        let (mut a, openings, mark) = bookmark_answered_late("again-later");
        silent_for_long(&mut a.h, &a.share);
        a.h.frame(Vec::new());
        assert!(a.h.app.error.is_some() && a.h.app.notice.is_none(), "not given up");
        drop(openings);
        a.silent = None;
        said_gone_as_today(a, mark);
    }

    /// A row of the Network block that opens as the address bar does (on Windows every share; here
    /// by its `file://` address).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_entered_again_from_its_row() {
        if own_folder("share_seen::tests::a_share_entered_again_from_its_row") {
            return;
        }
        let (mut a, openings) = switched_off("again-row", false);
        let path = url::Url::from_directory_path(format!("/{}", a.share)).unwrap().to_string();
        a.h.app.shares.network = vec![crate::network::Share { name: "foto (nas-prova)".into(), path, unc: None }];
        a.h.app.focus = crate::Focus::Network(0);
        a.h.key(Key::Enter);
        a.h.app.focus = crate::Focus::Grid;
        let _ = shown_at_once_then_given_up(a, openings);
    }

    /// A drive letter (`Y:\`, a share of the network under another name): here a link to it,
    /// opened by its own address, then typed again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_entered_again_from_its_drive_letter() {
        if own_folder("share_seen::tests::a_share_entered_again_from_its_drive_letter") {
            return;
        }
        let (mut a, openings) = switched_off("again-drive", true);
        assert!(!a.address.contains(&a.share), "the drive not another name of the share");
        typed(&mut a.h, &a.address);
        let _ = shown_at_once_then_given_up(a, openings);
    }

    /// File > Open location.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_entered_again_from_open_location() {
        if own_folder("share_seen::tests::a_share_entered_again_from_open_location") {
            return;
        }
        let (mut a, openings) = switched_off("again-location", false);
        let ctx = a.h.ctx.clone();
        let address = a.address.clone();
        a.h.app.address_answered(&ctx, Default::default(), None, address);
        let _ = shown_at_once_then_given_up(a, openings);
    }

    /// A folder of this computer entered again opens as before: by its address, waited for.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_of_this_computer_entered_again_opens_as_before() {
        if own_folder("share_seen::tests::a_folder_of_this_computer_entered_again_opens_as_before") {
            return;
        }
        let (mut a, openings) = switched_off("again-local", false);
        a.silent = None;
        crate::watch::AS_NETWORK.set(false);
        std::fs::rename(a.nas.with_extension("off"), &a.nas).unwrap();
        typed(&mut a.h, &a.address);
        assert!(a.h.app.opening() && a.h.app.dir == a.here, "a folder of this computer not opened by its address");
        drop(openings);
        a.h.app.rx = a.held.take().unwrap();
        a.h.until(|app| !app.opening() && app.files().first().is_some_and(|f| f.path.ends_with("a.png")), "opened");
    }
}
