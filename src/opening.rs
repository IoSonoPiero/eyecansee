//! Addresses of this computer opened away from the window. `source::open` makes a path canonical,
//! and on a share of the network that does not answer that waits: on Windows until it gives up,
//! on Linux for ever on a hard mount. Run on the window's thread, it stood still meanwhile, from a
//! click on a row of the Network block, a file dragged over it, an address typed (audit of 9/12,
//! item 1). Now a thread opens it: what answers at once goes on as before; what does not, comes
//! later (`App::poll_opening`), the grid turning meanwhile as while a folder is read.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::App;
use crate::address_log::for_log;
use crate::source::{self, Source};

/// What `source::open` gave.
pub(crate) type Opened = Result<Source, source::Error>;

/// How long the window waits for an address of this computer to open before it goes on: a folder
/// of this computer opens in well under a millisecond, and goes on as before.
pub(crate) const FIRST_WAIT: Duration = Duration::from_millis(200);

/// How long the window waits for the folder a dragged file is over (`App::dest`).
pub(crate) const HOVER_WAIT: Duration = Duration::from_millis(50);

/// One opening on its way, shared by all who asked for the same address meanwhile.
#[derive(Default)]
struct Slot {
    result: Mutex<Option<Opened>>,
    done: Condvar,
}

/// The openings on their way, by address: an address asked again while its opening still waits
/// on the share (a second click, the pointer back over the row) waits for that one, with no second
/// thread stuck on it.
static FLIGHT: Mutex<BTreeMap<String, Arc<Slot>>> = Mutex::new(BTreeMap::new());

/// An opening asked (`start`).
#[derive(Clone)]
pub(crate) struct Job(Arc<Slot>);

/// Whether `address` is opened away from the window: one of this computer (a path, `file://`),
/// whose opening looks at the disk. A phone or a server opens nothing yet (it connects at the
/// first listing).
pub(crate) fn away(address: &str) -> bool {
    url::Url::parse(address).ok().filter(|u| u.scheme().len() > 1).is_none_or(|u| u.scheme() == "file")
}

/// Opens `address` on a thread of its own (or joins the one on its way); `ctx` gets a frame when
/// it is done.
pub(crate) fn start(address: &str, handle: &tokio::runtime::Handle, ctx: &egui::Context) -> Job {
    let mut flight = FLIGHT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(slot) = flight.get(address) {
        return Job(slot.clone());
    }
    let slot = Arc::new(Slot::default());
    flight.insert(address.to_string(), slot.clone());
    drop(flight);
    let (job, address, handle, ctx) = (slot.clone(), address.to_string(), handle.clone(), ctx.clone());
    #[cfg(test)]
    let gate = GATE.with(|g| g.borrow().clone());
    std::thread::spawn(move || {
        #[cfg(test)]
        if let Some(door) = &gate {
            wait_at(door);
        }
        let opened = open_here(&address, &handle);
        FLIGHT.lock().unwrap_or_else(PoisonError::into_inner).remove(&address);
        *slot.result.lock().unwrap_or_else(PoisonError::into_inner) = Some(opened);
        slot.done.notify_all();
        ctx.request_repaint();
    });
    Job(job)
}

/// Opens `address` of this computer. On Windows, whether its drive is of the network is asked here
/// too (`GetDriveTypeW` opens its root, which waits as the opening does), then known to
/// `devices::on_network_now`, with the links on its disk (`win_root::network_here_now`).
/// The blanks around it go, unless something is there under that very name (SPZLOC: `foto.jpg ` from
/// another program opened `foto.jpg`); not asked on Windows, whose paths drop those at the end.
fn open_here(address: &str, handle: &tokio::runtime::Handle) -> Opened {
    let trimmed = address.trim();
    let as_is = cfg!(not(windows)) && trimmed != address && std::path::Path::new(address).symlink_metadata().is_ok();
    let address = if as_is { address } else { trimmed };
    let opened = {
        let _guard = handle.enter();
        source::open(address)
    };
    #[cfg(windows)]
    if let Ok(s) = &opened {
        crate::devices::on_network(std::path::Path::new(&s.base));
    }
    opened
}

impl Job {
    /// Tests: an opening already done, that gave `opened`.
    #[cfg(test)]
    pub(crate) fn done(opened: Opened) -> Self {
        Self(Arc::new(Slot { result: Mutex::new(Some(opened)), done: Condvar::new() }))
    }

    /// What it gave, if done.
    pub(crate) fn ready(&self) -> Option<Opened> {
        self.0.result.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// What it gave, the window waiting at most `most` for it (tests: until done, unless held,
    /// `hold_openings`).
    pub(crate) fn first(&self, most: Duration) -> Option<Opened> {
        self.wait(window_wait(most))
    }

    /// What it gave, waiting at most `most` for it.
    fn wait(&self, most: Duration) -> Option<Opened> {
        let result = self.0.result.lock().unwrap_or_else(PoisonError::into_inner);
        let (result, _) = self.0.done.wait_timeout_while(result, most, |r| r.is_none()).unwrap_or_else(PoisonError::into_inner);
        result.clone()
    }
}

/// An opening the window did not wait for (`App::open_now_or_later`), and what follows it.
pub(crate) struct Pending {
    job: Job,
    address: String,
    back: bool,
    /// The status bar's note once it opens (`App::note_after_open`).
    note: Option<Option<String>>,
    /// A failure not said (`App::or_home`: the last place at the start, home behind it).
    quiet: bool,
    /// The share chosen by its own address (`App::choose_share`), for when it opens: a place
    /// opened meanwhile (home behind it at the start) took it, and a share removed from the
    /// Network block did not come back (R4 of 9/12).
    chosen: Option<String>,
    /// Of a share of the network (`share_wait::network_address`): given up after
    /// `share_wait::GIVE_UP`, from `since`.
    network: bool,
    since: Instant,
}

impl App {
    /// Opens `address` (`open_place`): a phone or a server at once; one of this computer on a
    /// thread, waited for a moment (`FIRST_WAIT`), then left to `poll_opening` with the grid
    /// turning and the address in the bar. A folder of a share seen before opens from what is
    /// remembered (`share_seen`). An opening still on its way is dropped.
    pub(crate) fn open_now_or_later(&mut self, ctx: &egui::Context, address: &str, back: bool) {
        self.opening = None;
        self.drop_bookmark_check(address);
        match self.seen_place(address) {
            Some(s) => self.reenter(ctx, address, back, s),
            None => self.open_fresh(ctx, address, back),
        }
    }

    /// `open_now_or_later` asking the disk, also for a folder of a share seen before.
    pub(crate) fn open_fresh(&mut self, ctx: &egui::Context, address: &str, back: bool) {
        self.opening = None;
        let trimmed = address.trim();
        if !away(trimmed) {
            let opened = {
                let _guard = self.rt.enter();
                source::open(trimmed)
            };
            return self.opened(ctx, address, back, opened);
        }
        let job = start(address, self.rt.handle(), ctx);
        match job.first(FIRST_WAIT) {
            Some(opened) => self.opened(ctx, address, back, opened),
            None => {
                log!(told: "opening {}: no answer yet, the window goes on", for_log(trimmed));
                self.address = trimmed.to_string();
                let chosen = self.shares.network_chosen.take();
                let (network, since) = (crate::share_wait::network_address(trimmed), Instant::now());
                self.opening = Some(Pending { job, address: address.to_string(), back, note: None, quiet: false, chosen, network, since });
            }
        }
    }

    /// Every frame: an opening on its way that is done goes on as `open_place` would have (turns
    /// not saved in the viewer asked about first, as there).
    pub(crate) fn poll_opening(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.opening else { return };
        let Some(opened) = p.job.ready() else { return self.opening_waited(ctx) };
        let Some(mut p) = self.opening.take() else { return };
        log!(told: "opening {}: done", for_log(&p.address));
        self.shares.network_chosen = p.chosen.take();
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Open(p.address.clone())) {
            return;
        }
        if p.quiet && let Err((id, detail)) = &opened {
            log!(told: "opening {} failed, not said: {id}, {:?}", for_log(&p.address), crate::fault::recognise(detail).map(|k| k.0));
            crate::address_log::log_cause(detail);
            self.address = self.display(&self.dir);
            return;
        }
        let ok = opened.is_ok();
        self.opened(ctx, &p.address, p.back, opened);
        if ok && let Some(note) = p.note {
            self.status.status_note = note;
        }
    }

    /// An opening of a share of the network with no answer within `share_wait::GIVE_UP` (Piero,
    /// 9/12, and 10/12 for its 10 seconds): given up as one that fails, the share out of reach said with
    /// the address. Its thread is left to end on its own; what it gives is dropped.
    fn opening_waited(&mut self, ctx: &egui::Context) {
        let Some(p) = self.opening.as_ref().filter(|p| p.network) else { return };
        let left = crate::share_wait::left(p.since, Instant::now());
        if !left.is_zero() {
            return ctx.request_repaint_after(left);
        }
        let Some(mut p) = self.opening.take() else { return };
        log!(told: "opening {}: no answer in {:?}, given up", for_log(&p.address), crate::share_wait::GIVE_UP);
        self.shares.network_chosen = p.chosen.take();
        if p.quiet {
            self.address = self.display(&self.dir);
            return;
        }
        let address = crate::address::typed_covered(p.address.trim());
        self.opened(ctx, &p.address, p.back, Err((source::NETWORK_UNREACHED, address)));
    }

    /// Whether an opening is on its way (the grid turns meanwhile).
    pub(crate) fn opening(&self) -> bool {
        self.opening.is_some()
    }

    /// The status bar's `note`, said once the place being opened has opened (opening clears the
    /// bar): at once if it is open already.
    pub(crate) fn note_after_open(&mut self, note: Option<String>) {
        match &mut self.opening {
            Some(p) => p.note = Some(note),
            None => self.status.status_note = note,
        }
    }

    /// At the start: if the address just asked does not open, `home` instead, with the address's
    /// error still said (`keep`) or not; without a source the tree and the grid spun for ever
    /// (#105). While that address still opens (a share that does not answer), home opens behind
    /// it at once, the grid turning, and the address goes on: it opens when it answers (unless the
    /// user went elsewhere meanwhile); failing, home stays, with its error said only if `keep`.
    pub(crate) fn or_home(&mut self, ctx: &egui::Context, home: &str, keep: bool) {
        match self.opening.take() {
            Some(mut p) => {
                log!(told: "start: {:?} behind {} still opening", home, for_log(&p.address));
                // At once, not left to wait in its turn: home is of this computer.
                let opened = open_here(home, self.rt.handle());
                self.opened(ctx, home, false, opened);
                p.quiet = !keep;
                self.address = p.address.trim().to_string();
                self.opening = Some(p);
            }
            None if self.loader.is_none() => self.open_home_after(ctx, home, keep),
            None => {}
        }
    }

    fn open_home_after(&mut self, ctx: &egui::Context, home: &str, keep: bool) {
        let error = self.error.take();
        self.open_source(ctx, home);
        if keep {
            self.error = error.or(self.error.take());
        }
    }
}

/// How long the window waits for an opening before going on: `most`. Tests wait until it is
/// done, as the window did before, unless they hold the openings back (`hold_openings`).
pub(crate) fn window_wait(most: Duration) -> Duration {
    #[cfg(test)]
    let _ = most;
    #[cfg(test)]
    return match GATE.with(|g| g.borrow().is_none()) {
        true => Duration::from_secs(600),
        false => Duration::ZERO,
    };
    #[cfg(not(test))]
    most
}

/// Tests: a door the openings wait at, as on a share that does not answer (`hold_openings`).
#[cfg(test)]
pub(crate) type Door = Arc<(Mutex<bool>, Condvar)>;

#[cfg(test)]
thread_local! {
    /// Tests: the door of the openings started by this thread, while held (`hold_openings`).
    static GATE: std::cell::RefCell<Option<Door>> = const { std::cell::RefCell::new(None) };
}

/// Tests: the door waited at by a thread opening (`start`), until it is let go.
#[cfg(test)]
pub(crate) fn wait_at(door: &Door) {
    let open = door.0.lock().unwrap_or_else(PoisonError::into_inner);
    drop(door.1.wait_while(open, |open| !*open).unwrap_or_else(PoisonError::into_inner));
}

/// Tests: the door of this thread's openings while held (`hold_openings`), for another thread
/// that asks the share as they do (`App::bookmark_gone`).
#[cfg(test)]
pub(crate) fn door() -> Option<Door> {
    GATE.with(|g| g.borrow().clone())
}

/// Tests: the openings started from now on by this thread wait, as on a share that does not
/// answer, and the window does not wait for them, until what is returned is dropped.
#[cfg(test)]
pub(crate) fn hold_openings() -> HeldOpenings {
    let door: Door = Default::default();
    GATE.with(|g| *g.borrow_mut() = Some(door.clone()));
    HeldOpenings(door)
}

/// `hold_openings`: dropped, the openings held go on, and the next ones open at once.
#[cfg(test)]
pub(crate) struct HeldOpenings(Door);

#[cfg(test)]
impl Drop for HeldOpenings {
    fn drop(&mut self) {
        GATE.with(|g| *g.borrow_mut() = None);
        *self.0.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.0.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// The app on the folder `name` (a.png), and the folder `name-b` (b.png) to open.
    fn two_folders(name: &str) -> (Harness, std::path::PathBuf, std::path::PathBuf) {
        let a = folder(name, &["a.png"]);
        let b = folder(&format!("{name}-b"), &["b.png"]);
        (Harness::new(&a), a, b)
    }

    fn open(h: &mut Harness, dir: &std::path::Path) {
        let ctx = h.ctx.clone();
        h.app.open_source(&ctx, &format!("{}/", dir.display()));
    }

    /// Audit of 9/12, item 1: a share that does not answer (a click on its row of the Network
    /// block, an address typed) stood the window still while it was opened. Now the window goes
    /// on, the folder open stays with the grid turning and the address in the bar, and the share
    /// opens when it answers.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_that_does_not_answer_leaves_the_window_free() {
        if own_folder("opening::tests::a_share_that_does_not_answer_leaves_the_window_free") {
            return;
        }
        let (mut h, a, b) = two_folders("share-slow");
        let held = super::hold_openings();
        open(&mut h, &b);
        let here = h.app.dir.clone();
        assert!(h.app.opening(), "the window waited for the share");
        assert_eq!(h.app.address, format!("{}/", b.display()), "the address being opened in the bar");
        h.keep_painted = true;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.opening() && h.app.dir == here && h.app.files().len() == 1, "still opening, the folder before behind");
        assert_eq!(h.app.address, format!("{}/", b.display()), "the address being opened still in the bar");
        assert!(!h.painted.iter().any(|(t, _)| t.contains("a.png")), "the folder before drawn, not the grid turning");
        drop(held);
        h.until(|app| !app.opening() && app.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the share opened once it answered");
        assert!(a.is_dir());
    }

    /// NET20 (Piero, 9/12; 10 seconds since 10/12): a share of the network that does not answer
    /// within `GIVE_UP` is given up, as an opening that fails: the folder before stays, the share
    /// out of reach said with the address. An address of this computer is waited for as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_with_no_answer_is_given_up() {
        if own_folder("opening::tests::a_share_with_no_answer_is_given_up") {
            return;
        }
        let (mut h, _a, b) = two_folders("share-gives-up");
        let here = (h.app.dir.clone(), h.app.address.clone());
        let age = |h: &mut Harness, by| h.app.opening.as_mut().expect("the opening did not wait").since -= by;
        let held = super::hold_openings();
        crate::watch::AS_NETWORK.set(true);
        open(&mut h, &b);
        age(&mut h, crate::share_wait::GIVE_UP / 2);
        h.frame(Vec::new());
        assert!(h.app.opening() && h.app.error.is_none(), "given up before its time");
        age(&mut h, crate::share_wait::GIVE_UP / 2);
        h.frame(Vec::new());
        let address = format!("{}/", b.display());
        assert!(!h.app.opening(), "not given up");
        assert_eq!(h.app.error, Some(h.app.i18n.error(crate::source::NETWORK_UNREACHED, &address)));
        assert_eq!((h.app.dir.clone(), h.app.address.clone()), here, "the folder before, its address in the bar");
        crate::watch::AS_NETWORK.set(false);
        h.app.error = None;
        open(&mut h, &b.join("sub"));
        age(&mut h, crate::share_wait::GIVE_UP * 2);
        h.frame(Vec::new());
        assert!(h.app.opening() && h.app.error.is_none(), "an address of this computer given up");
        drop(held);
    }

    /// Piero, 9/12: while a place opens, the grid turning, the keys on the items of the folder
    /// before do nothing (Delete and F2 acted on items not seen), nor does the status bar count them.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn while_a_share_opens_the_keys_on_the_items_do_nothing() {
        if own_folder("opening::tests::while_a_share_opens_the_keys_on_the_items_do_nothing") {
            return;
        }
        let (mut h, a, b) = two_folders("share-keys");
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        assert!(h.app.target().is_some(), "a.png not chosen before");
        let held = super::hold_openings();
        open(&mut h, &b);
        h.keep_painted = true;
        h.frame(Vec::new());
        let counted = h.app.i18n.t_args("status-images", &[("n", "1")]);
        assert!(!h.painted.iter().any(|(t, _)| t.contains(&counted)), "the status bar counts the items not shown");
        for key in [eframe::egui::Key::Delete, eframe::egui::Key::F2] {
            h.key(key);
            h.frame(Vec::new());
            assert!(h.app.delete_restore.delete_confirm.is_none() && h.app.rename.is_none(), "{key:?} acted on an item not shown");
        }
        drop(held);
        h.until(|app| !app.opening(), "the share opened");
        assert!(a.join("a.png").is_file());
    }

    /// A share that does not answer and in the end fails: the folder before stays, with the error
    /// in the bar as when it failed at once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_that_fails_late_says_so_as_before() {
        if own_folder("opening::tests::a_share_that_fails_late_says_so_as_before") {
            return;
        }
        let (mut h, _a, b) = two_folders("share-fails");
        let here = (h.app.dir.clone(), h.app.address.clone());
        let held = super::hold_openings();
        open(&mut h, &b.join("not-there"));
        h.frame(Vec::new());
        assert!(h.app.opening() && h.app.error.is_none());
        drop(held);
        h.until(|app| !app.opening(), "the opening back");
        h.frame(Vec::new());
        let missing = format!("{}/", b.join("not-there").display());
        let said = h.app.i18n.error(crate::source::ADDRESS_MISSING, &missing);
        assert_eq!(h.app.error.as_ref(), Some(&said));
        assert_eq!((h.app.dir.clone(), h.app.address.clone()), here, "the folder before, its address in the bar");
    }

    /// Going elsewhere while a share is still opening (another folder, F5, Up) drops the opening:
    /// it does not take the user away when it answers later.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn going_elsewhere_drops_the_opening() {
        if own_folder("opening::tests::going_elsewhere_drops_the_opening") {
            return;
        }
        let (mut h, _a, b) = two_folders("share-dropped");
        let held = super::hold_openings();
        open(&mut h, &b);
        let job = h.app.opening.as_ref().expect("the share opening").job.clone();
        h.app.refresh();
        assert!(!h.app.opening(), "F5 dropped it");
        drop(held);
        crate::test_wait::Wait::new().until("the share answered", || job.ready().is_some());
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.files().first().is_some_and(|f| f.path.ends_with("a.png")), "still the folder before");
    }

    /// At the start, an address (from outside, or the last place) on a share that does not answer:
    /// home opens behind it at once, the grid turning; the address opens when the share answers.
    /// One that fails leaves home, with its error said for an address from outside.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn at_the_start_home_behind_a_share_that_does_not_answer() {
        let home = std::env::temp_dir().join(format!("ecs-start-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let ran = crate::audit_family_1::own_folder_with("opening::tests::at_the_start_home_behind_a_share_that_does_not_answer", &[("HOME", home.as_os_str())]);
        if ran {
            let _ = std::fs::remove_dir_all(&home);
            return;
        }
        let b = folder("start-share", &["b.png"]);
        let home = std::env::home_dir().unwrap();
        std::fs::copy(b.join("b.png"), home.join("h.png")).unwrap();
        let in_home = |app: &crate::App| app.files().first().is_some_and(|f| f.path.ends_with("h.png"));
        let held = super::hold_openings();
        let mut h = Harness::start(&format!("{}/", b.display()));
        assert!(h.app.opening() && h.app.loader.is_some(), "no place behind the share");
        assert_eq!(h.app.address, format!("{}/", b.display()));
        h.until(|app| in_home(app) && app.opening(), "home listed behind");
        drop(held);
        h.until(|app| !app.opening() && app.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the share opened once it answered");
        drop(h);
        let missing = format!("{}/", b.join("not-there").display());
        let held = super::hold_openings();
        let mut h = Harness::start(&missing);
        drop(held);
        h.until(|app| !app.opening() && app.error.is_some(), "the share failed");
        // Home is the place at once; its files come once its listing is read, on the loader's
        // threads, and that can be after the share's error: let go, the share fails at once. On
        // the CI the error came first (16/12); here too, with a home slow to list.
        let place = std::path::PathBuf::from(format!("{}{}", h.app.base, h.app.dir));
        assert_eq!(place.canonicalize().ok(), home.canonicalize().ok(), "home stays the place");
        h.until(|app| in_home(app), "home stays, listed");
        assert_eq!(h.app.error, Some(h.app.i18n.error(crate::source::ADDRESS_MISSING, &missing)));
    }

    /// A file dragged over a row of a share that does not answer: the window does not wait for it,
    /// the drop is refused until the share has opened, then it goes there.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_drag_over_a_share_that_does_not_answer() {
        if own_folder("opening::tests::a_drag_over_a_share_that_does_not_answer") {
            return;
        }
        let (h, _a, b) = two_folders("share-drag");
        let ctx = h.ctx.clone();
        let mut d = crate::drag::Drag::new(vec!["a.png".into()], h.app.base.clone());
        let to = crate::drag::To::Address(format!("{}/", b.display()));
        let held = super::hold_openings();
        assert!(h.app.dest(&ctx, &mut d, &to).is_none(), "refused while the share does not answer");
        drop(held);
        let wait = crate::test_wait::Wait::new();
        let dest = loop {
            if let Some(dest) = h.app.dest(&ctx, &mut d, &to) {
                break dest;
            }
            wait.check(|| "the share opened".into());
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(format!("{}{}", dest.base, dest.dir).trim_end_matches('/'), b.display().to_string());
    }

    /// The open folder of a share is watched on a thread of its own: the window's watcher waited
    /// for the share when it did not answer (F5, Up, a subfolder).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_is_watched_away_from_the_window() {
        if own_folder("opening::tests::a_share_is_watched_away_from_the_window") {
            return;
        }
        crate::watch::AS_NETWORK.set(true);
        let (h, _a, _b) = two_folders("share-watched");
        assert!(h.app.share_watch.on() && h.app.watched.is_none(), "watched by the window's watcher");
        crate::watch::AS_NETWORK.set(false);
        let (h, _a, _b) = two_folders("this-computer-watched");
        assert!(!h.app.share_watch.on() && h.app.watched.is_some(), "a folder of this computer as before");
    }

    /// R4 of 9/12 with the opening away from the window: a share removed from the Network block,
    /// opened from its own address, that does not answer at once, comes back to the list when it
    /// opens, also with home opened behind it meanwhile (at the start), which took the share
    /// chosen. On Linux a share does not open by its address: a folder opens in its place, under
    /// the share's address, as `remember_share` would get it on Windows.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_removed_share_chosen_comes_back_when_it_opens_late() {
        if own_folder("opening::tests::a_removed_share_chosen_comes_back_when_it_opens_late") {
            return;
        }
        let (foto, film) = (r"\\nas-prova\foto", r"\\nas-prova\foto\Film");
        let (mut h, a, b) = two_folders("share-chosen-late");
        h.app.settings.network_recent.clear();
        h.app.settings.network_removed = vec![foto.into()];
        let held = super::hold_openings();
        h.app.choose_share(film);
        open(&mut h, &b);
        h.app.opening.as_mut().expect("the opening did not wait").address = film.into();
        let ctx = h.ctx.clone();
        h.app.or_home(&ctx, &format!("{}/", a.display()), false);
        drop(held);
        h.until(|app| !app.opening() && app.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the share opened once it answered");
        assert_eq!(h.app.settings.network_recent, [foto], "the share chosen not back in the list");
        assert!(h.app.settings.network_removed.is_empty(), "still a removed one");
    }
}
