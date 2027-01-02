//! The places that are not this computer's disk (shares of the network, phones, servers) are
//! shown only while they answer (Piero, 10/12 evening: the files of such a place are
//! seen only if it has answered now). Every request to a place goes through `source::Store`, which
//! tells this module when it starts and how it ends (`start`, `Ticket::end`). The window looks at
//! the place shown every frame (`App::watch_place`): a request waiting with no answer from the
//! place for `GIVE_UP`, or an error that says it is out of reach confirmed by a check of its folder,
//! and the place is lost (`App::leave_place`): back to the home folder, said once in the bar; a
//! place being entered from another, back where it was (`share_wait`). With nothing asked, the
//! folder shown is checked every `CHECK_EVERY`, so that a place switched off is found within about
//! `GIVE_UP` (Piero, 10/12: 10 seconds, not 15); come back in front, a NAS or a server is checked
//! at once, never a phone (Piero, 11/12 evening).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::App;
use crate::source::Error;

/// How long a place may leave a request without any answer before it is lost.
pub(crate) const GIVE_UP: Duration = crate::share_wait::GIVE_UP;

/// With nothing asked of the place shown, how often its folder is checked (`State::Check`).
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(1);

/// What is known of a place: its requests waiting, by number, since when; its last answer; an
/// error that says it is out of reach since then (`doubt`), to be confirmed by a check.
struct Place {
    waiting: HashMap<u64, Instant>,
    answered: Instant,
    doubt: bool,
    /// The check after a doubt failed too.
    lost: bool,
    /// A phone's session opened anew after the one before broke (`renewed`, #40).
    renewed: bool,
}

impl Place {
    fn new(now: Instant) -> Self {
        Place { waiting: HashMap::new(), answered: now, doubt: false, lost: false, renewed: false }
    }
}

static PLACES: Mutex<Option<HashMap<String, Place>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The folders of this computer that are the top of a share of the network (or of a gvfs mount),
/// as written, found by the window (`note_share`): the requests below one go to its place.
/// ponytail: grows by the shares entered in a run, a handful.
static SHARES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn with<T>(f: impl FnOnce(&mut HashMap<String, Place>) -> T) -> T {
    let mut places = PLACES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(places.get_or_insert_with(HashMap::new))
}

/// A request to a place under way; `end` tells how it ended. Dropped without it (the request was
/// dropped), it is no longer waited for, and no answer.
pub(crate) struct Ticket {
    place: String,
    id: u64,
}

/// A request to `place` starts (`None`: this computer's disk, not watched).
pub(crate) fn start(place: Option<String>) -> Option<Ticket> {
    let place = place?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let now = Instant::now();
    with(|p| p.entry(place.clone()).or_insert_with(|| Place::new(now)).waiting.insert(id, now));
    Some(Ticket { place, id })
}

impl Ticket {
    /// Data came from the place, the request still under way (a copy, a piece at a time).
    pub(crate) fn alive(&self) {
        with(|p| {
            if let Some(place) = p.get_mut(&self.place).filter(|p| p.waiting.contains_key(&self.id)) {
                place.answered = Instant::now();
            }
        });
    }

    /// The request ended with `error`, or none: an error that says the place is out of reach is
    /// no answer, and makes it doubted (`State::Check`); any other is the place answering. One of
    /// a place left and entered again (`forget`), ended late, tells nothing of it now.
    pub(crate) fn end(self, error: Option<&Error>) {
        // A phone's session that broke is no answer either; its place is left only once a new
        // session failed too (`App::phone_lost`, #40).
        let unreached = error.is_some_and(out_of_reach);
        let no_phone = error.is_some_and(|(id, _)| NO_PHONE.contains(id));
        with(|p| {
            if let Some(place) = p.get_mut(&self.place)
                && place.waiting.remove(&self.id).is_some()
            {
                if unreached || no_phone && place.renewed {
                    place.doubt = true;
                } else {
                    (place.answered, place.doubt, place.lost) = (Instant::now(), false, false);
                }
            }
        });
    }

    /// `end` of a check of the place's folder (`App::watch_place`): an error that says it is out
    /// of reach, after one before (`doubted`, as when the check started: the check's own request,
    /// `Store::check_dir`, is watched too, and its error is no error before; audit 15/12 T15.3),
    /// and the place is lost.
    fn end_check(self, doubted: bool, error: Option<&Error>) {
        let place = self.place.clone();
        let doubted = doubted && with(|p| p.get(&place).is_some_and(|p| p.waiting.contains_key(&self.id)));
        let failed = error.is_some();
        self.end(error);
        with(|p| {
            // Another request can have doubted the place since `end`: a check answered never loses it
            // (audit 30/12 N29.d5).
            if let Some(p) = p.get_mut(&place).filter(|p| p.doubt) {
                p.lost |= doubted && failed;
            }
        });
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        with(|p| {
            if let Some(place) = p.get_mut(&self.place) {
                place.waiting.remove(&self.id);
            }
        });
    }
}

tokio::task_local! {
    /// What the request under way in this task (`watched`) has received so far (`arrived`).
    static GOT: std::sync::Arc<AtomicU64>;
}

/// `n` bytes (or items of a listing) came for the request under way in this task (`watched`): a
/// server or a share that goes on sending answers, however long the whole takes (Piero, 15/12:
/// «Un server che sta mandando dati sta rispondendo», audit 15/12 T.1). Also `n` bytes a write
/// got through (`writing`, 16/12 D2). Outside a request or a write, nothing.
pub(crate) fn arrived(n: u64) {
    let _ = GOT.try_with(|got| got.fetch_add(n, Ordering::Relaxed));
}

/// `arrived` for the request under way in this task, from another thread: a folder of this computer or
/// of a share is read there (audit 30/12 N29.1).
pub(crate) struct Receiving(Option<std::sync::Arc<AtomicU64>>);

pub(crate) fn receiving() -> Receiving {
    Receiving(GOT.try_with(std::sync::Arc::clone).ok())
}

impl Receiving {
    pub(crate) fn arrived(&self, n: u64) {
        if let Some(got) = &self.0 {
            got.fetch_add(n, Ordering::Relaxed);
        }
    }
}

/// A request to `place` run as `f`, watched (`start`, `Ticket::end`): what it receives meanwhile
/// (`arrived`) is an answer, as in a copy (`watched_counting`).
/// `f` goes on the heap, here and in `watched_counting` and `writing`, before anything is awaited:
/// held in the future returned, and so in the futures of all that ask a place (a whole paste), it
/// was there three times over (17 KB for every request), and a debug build, which gives each of
/// them a place of its own on the stack at every `await`, overflowed the 2 MB of a thread (24/12).
pub(crate) fn watched<T>(place: Option<String>, f: impl Future<Output = Result<T, Error>>) -> impl Future<Output = Result<T, Error>> {
    let f = Box::pin(f);
    async move {
        let got = std::sync::Arc::new(AtomicU64::new(0));
        GOT.scope(got.clone(), counting(place, &got, f)).await
    }
}

/// `watched` for a request that counts what it has received so far in `got` (a copy): every
/// change of it is an answer, so a slow one that goes on is not lost (Piero, 10/12: while
/// data comes, however slowly, the wait goes on).
pub(crate) fn watched_counting<T>(place: Option<String>, got: &AtomicU64, f: impl Future<Output = Result<T, Error>>) -> impl Future<Output = Result<T, Error>> {
    counting(place, got, Box::pin(f))
}

/// `watched_counting`, the request on the heap.
async fn counting<T>(place: Option<String>, got: &AtomicU64, mut f: Pin<Box<impl Future<Output = Result<T, Error>>>>) -> Result<T, Error> {
    #[cfg(test)]
    if let Some(e) = held(place.as_deref()).await {
        return Err(e);
    }
    let Some(ticket) = start(place) else {
        return f.await;
    };
    let mut seen = got.load(Ordering::Relaxed);
    let r = loop {
        tokio::select! {
            r = &mut f => break r,
            () = tokio::time::sleep(Duration::from_millis(500)) => {
                #[cfg(test)]
                tests::LOOKS.fetch_add(1, Ordering::Relaxed);
                let now = got.load(Ordering::Relaxed);
                if now != seen {
                    seen = now;
                    ticket.alive();
                }
            }
        }
    };
    ticket.end(r.as_ref().err());
    r
}

/// A write to `place` run as `f`: what got through meanwhile (`arrived`: a piece a server
/// confirmed, or sent on its connection) is an answer of the place, as the pieces of a read. Not
/// a request waited for: a write that has nothing to send loses no place. Without it the check of
/// every second, behind the pieces of a paste on the same connection of a server, lost the place
/// on a slow line out while the data went up (16/12 D2).
pub(crate) fn writing<T>(place: Option<String>, f: impl Future<Output = T>) -> impl Future<Output = T> {
    let mut f = Box::pin(f);
    async move {
        let Some(place) = place else {
            return f.await;
        };
        let got = std::sync::Arc::new(AtomicU64::new(0));
        let told = got.clone();
        GOT.scope(got, async move {
            let mut seen = 0;
            loop {
                tokio::select! {
                    r = &mut f => break r,
                    () = tokio::time::sleep(Duration::from_millis(500)) => {
                        let now = told.load(Ordering::Relaxed);
                        if now != seen {
                            seen = now;
                            heard(&place);
                        }
                    }
                }
            }
        })
        .await
    }
}

/// `place`, still watched, answered now (`writing`).
fn heard(place: &str) {
    with(|p| {
        if let Some(p) = p.get_mut(place) {
            p.answered = Instant::now();
        }
    });
}

/// What the window does about the place shown (`state`).
#[derive(Debug, PartialEq)]
pub(crate) enum State {
    /// It answers: looked at again after this long.
    Fine(Duration),
    /// Nothing asked of it for `CHECK_EVERY`, or an error doubted: its folder is checked.
    Check,
    /// No answer for `GIVE_UP` with a request waiting, or a check failed after an error.
    Lost,
}

/// Whether `place` is a phone (or a camera), directly or through gvfs: lost only when unplugged
/// or by an error, never by silence: a big folder of a phone can take more than `GIVE_UP` to
/// list, with nothing coming meanwhile (Piero, 10/12 evening).
pub(crate) fn phone(place: &str) -> bool {
    place.starts_with("phone ") || crate::devices::gvfs_device(place)
}

/// The place `place` at `now`. The silence is counted from the later of its last answer and the
/// oldest request waiting: a place left alone for a while is not lost at its first request.
pub(crate) fn state(place: &str, now: Instant) -> State {
    with(|p| {
        let Some(p) = p.get(place) else {
            return State::Check;
        };
        if p.lost {
            return State::Lost;
        }
        match p.waiting.values().min() {
            Some(_) if phone(place) => State::Fine(CHECK_EVERY),
            Some(oldest) => {
                let silent = now.saturating_duration_since(p.answered.max(*oldest));
                if silent >= GIVE_UP { State::Lost } else { State::Fine((GIVE_UP - silent).min(CHECK_EVERY)) }
            }
            None if p.doubt => State::Check,
            None => {
                let quiet = now.saturating_duration_since(p.answered);
                if quiet >= CHECK_EVERY { State::Check } else { State::Fine(CHECK_EVERY - quiet) }
            }
        }
    })
}

/// What is known of `place` at `now`, for the log: requests waiting, since its last answer, the
/// oldest request, a check failed after an error.
fn describe(place: &str, now: Instant) -> String {
    let secs = |at: Instant| now.saturating_duration_since(at).as_secs_f64();
    with(|p| match p.get(place) {
        Some(p) => format!("{} waiting, last answer {:.1} s ago, oldest request {:.1} s, check failed after an error: {}", p.waiting.len(), secs(p.answered), p.waiting.values().min().map_or(0.0, |o| secs(*o)), p.lost),
        None => "never asked".into(),
    })
}

/// The place `place` is a phone's session opened anew after the one before broke (#40): from now
/// on "no device" and "not ready" say the phone is not there (Piero, 11/12: switched off, or its
/// connection off on Windows), not that it is reconnecting after "File transfer".
pub(crate) fn renewed(place: String) {
    with(|p| p.entry(place).or_insert_with(|| Place::new(Instant::now())).renewed = true);
}

/// Whether `error` says the place is out of reach: the network, or the session of a phone broken.
pub(crate) fn out_of_reach((id, detail): &Error) -> bool {
    matches!(*id, crate::source::NETWORK_UNREACHED | crate::mtp::DISCONNECTED) || crate::fault::unreached(cfg!(windows), detail)
}

/// The errors that say a phone is not there, once its session was opened anew (`renewed`).
pub(crate) const NO_PHONE: [&str; 2] = ["error-no-device", "error-not-ready"];

/// When `place` last answered, data that came meanwhile included (`alive`); `None`: never asked,
/// or left. A folder waited for counts its silence from there (`App::give_up_waiting`): the
/// pieces of a long listing are answers (audit 15/12 T.1).
pub(crate) fn last_answer(place: &str) -> Option<Instant> {
    with(|p| p.get(place).map(|p| p.answered))
}

/// Whether a request to `place` is waiting.
pub(crate) fn asked(place: &str) -> bool {
    with(|p| p.get(place).is_some_and(|p| !p.waiting.is_empty()))
}

/// Whether the window came in front at this frame, not at the one before.
fn back_in_front(ctx: &egui::Context) -> bool {
    let now = ctx.input(|i| i.focused);
    let before = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(egui::Id::unique("place-watch-in-front"), now), now));
    now && !before
}

/// Whether `place`, the window come back in front (`back`), is checked at once, without waiting
/// for the next check nor for a click: a NAS or a server with nothing asked of it; never a phone,
/// never asked by itself (Piero, 11/12 evening).
fn at_once(place: &str, back: bool) -> bool {
    back && !phone(place) && !asked(place)
}

/// The place `place` left (`App::leave_place`): forgotten, as if never asked; its requests still
/// waiting end on their own, as no answer.
pub(crate) fn forget(place: &str) {
    with(|p| p.remove(place));
}

/// The place of a path of this computer (`Store::place`): the top of a share found by the window
/// (`note_share`) that holds it, the deepest; `None`: this computer's disk.
pub(crate) fn share_of(path: &Path) -> Option<String> {
    let path = plain(path);
    let shares = SHARES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    shares.iter().filter(|s| path.starts_with(s)).max_by_key(|s| s.as_os_str().len()).map(|s| s.to_string_lossy().into_owned())
}

/// `path` in the form the window writes it: Windows' long form, which OpenDAL gives the root of a
/// folder (`\\?\UNC\nas\Media`, `\\?\C:\`), as `\\nas\Media`, `C:\`. A share of Windows was never
/// a place, the window's `\\nas\Media\` not found in it (P96W, 10/12, seen on Windows 11).
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(rest), _) => PathBuf::from(format!(r"\\{rest}")),
        (None, Some(rest)) => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// The window found `top`, a folder of this computer, to be the top of a share: the requests
/// below it go to its place.
pub(crate) fn note_share(top: PathBuf) {
    let top = plain(&top);
    let mut shares = SHARES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !shares.contains(&top) {
        shares.push(top);
    }
}

/// The top of the share that holds `path`, a folder of this computer on a share of the network
/// (`network`, asked by the window): a gvfs mount's own folder, or the highest folder above it
/// still on the network, as written (through a link, the link's side). Never asks the share.
pub(crate) fn share_top(path: &Path, network: bool) -> Option<PathBuf> {
    #[cfg(test)]
    if crate::watch::AS_NETWORK.get() {
        return Some(TEST_TOP.with_borrow(|t| t.clone().filter(|t| path.starts_with(t)).unwrap_or_else(|| path.to_path_buf())));
    }
    if let Some(top) = gvfs_top(path) {
        return Some(top);
    }
    network.then(|| path.ancestors().filter(|a| crate::devices::on_network_now(a)).last().unwrap_or(path).to_path_buf())
}

/// The folder of the gvfs mount that holds `path` (`/run/user/1000/gvfs/smb-share:…`), if any.
fn gvfs_top(path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    let (before, rest) = text.split_once("/gvfs/")?;
    let mount = rest.split('/').next().filter(|m| m.contains(':') && m.contains('='))?;
    crate::source::in_gvfs("/", &text).then(|| PathBuf::from(format!("{before}/gvfs/{mount}")))
}

/// Tests: what a place held does to every request (`hold`).
#[cfg(test)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Held {
    /// No answer until let go, as a NAS switched off.
    Silent,
    /// An error at once, as gvfs after its 40 s.
    Failing,
    /// A phone's session that broke: "disconnected" at once, as Windows (WPD) says it (#40).
    Disconnected,
}

#[cfg(test)]
static HELD: Mutex<Vec<(String, Held)>> = Mutex::new(Vec::new());

/// Tests: every request to `place` (a folder taken for the top of a share, `TEST_TOP`) does as
/// `how` until the guard is dropped.
#[cfg(test)]
pub(crate) fn hold(place: &Path, how: Held) -> impl Drop + use<> {
    struct Guard(String);
    impl Drop for Guard {
        fn drop(&mut self) {
            HELD.lock().unwrap().retain(|(p, _)| *p != self.0);
        }
    }
    let place = place.to_string_lossy().into_owned();
    HELD.lock().unwrap().push((place.clone(), how));
    Guard(place)
}

/// Tests: a request to a place held waits until let go, or fails (`hold`).
#[cfg(test)]
async fn held(place: Option<&str>) -> Option<Error> {
    let how = |p: &str| HELD.lock().unwrap().iter().find(|(h, _)| h == p).map(|(_, how)| *how);
    let place = place?;
    let failed: Option<Error> = match how(place) {
        Some(Held::Failing) => Some(("error-detail", "Input/output error (os error 5)".into())),
        Some(Held::Disconnected) => Some((crate::mtp::DISCONNECTED, "HRESULT 0x802a0002: shut down".into())),
        _ => None,
    };
    if let Some(e) = failed {
        // Through a request of its own, as a real one that fails (audit 15/12 T15.3).
        if let Some(t) = start(Some(place.to_string())) {
            t.end(Some(&e));
        }
        return Some(e);
    }
    if how(place) == Some(Held::Silent) {
        let _ticket = start(Some(place.to_string()));
        while how(place) == Some(Held::Silent) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    None
}

#[cfg(test)]
thread_local! {
    /// Tests with `AS_NETWORK`: the folder taken for the top of the share (`share_top`).
    pub(crate) static TEST_TOP: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

impl App {
    /// The place of the folder `dir` of the source open, if it is not this computer's disk
    /// (`Store::place`).
    pub(crate) fn place_of(&self, dir: &str) -> Option<String> {
        self.loader.as_ref()?.store().place(dir)
    }

    /// `set_dir`: a folder of this computer on a share, its top noted before its listing is asked,
    /// so that its requests are watched.
    pub(crate) fn note_place(&self, dir: &str, network: bool) {
        if !self.base.contains("://") {
            let path = crate::watch::watch_path(&self.base, dir);
            if let Some(top) = share_top(&path, network) {
                note_share(top);
            }
        }
        // Which place the folder's requests go to, none for this computer's disk (P96W, 10/12).
        log!("place of {}{dir}: {:?} (network: {network})", self.base, self.place_of(dir));
    }

    /// Every frame: the place shown, if not this computer's disk, lost (`State::Lost`) is left
    /// (`leave_place`). Left alone, its folder is checked, only with the window in front, so that
    /// a NAS's disks can sleep (Piero, 9/12); come back in front, a NAS or a server at once
    /// (`at_once`), a phone never. A phone busy with a copy or a deletion of ours is not counted
    /// (Piero, 10/12: while a job of ours runs on that phone, it does not count as not answering).
    pub(crate) fn watch_place(&mut self, ctx: &egui::Context) {
        let back = back_in_front(ctx);
        let Some(place) = self.place_of(&self.dir) else {
            return;
        };
        if self.base.starts_with("mtp://") && (self.transfer.is_some() || self.deleting.left > 0) {
            return;
        }
        let state = match state(&place, Instant::now()) {
            State::Fine(_) if at_once(&place, back) => State::Check,
            state => state,
        };
        match state {
            State::Fine(wait) => ctx.request_repaint_after(wait),
            State::Lost => {
                log!("place {place:?}: left, {}", describe(&place, Instant::now()));
                forget(&place);
                if !self.phone_lost() {
                    self.leave_place(ctx);
                }
            }
            State::Check if !ctx.input(|i| i.focused) => {}
            State::Check => {
                let Some(loader) = &self.loader else { return };
                let (op, dir, repaint) = (loader.store(), self.dir.clone(), ctx.clone());
                let doubted = with(|p| p.get(&place).is_some_and(|p| p.doubt));
                let ticket = start(Some(place));
                loader.spawn(async move {
                    let r = op.check_dir(&dir).await;
                    if let Some(t) = ticket {
                        t.end_check(doubted, r.as_ref().err());
                    }
                    repaint.request_repaint();
                });
                ctx.request_repaint_after(CHECK_EVERY);
            }
        }
    }

    /// The place shown is lost (`watch_place`). Its folder being entered, waited for: given up
    /// (`share_wait`), back to the place before if entered from another. Else back to the home
    /// folder (`go_home_lost`); a turn not saved is lost, as with a phone unplugged: Save as…
    /// would read the original again from the place (Piero, 10/12 evening). The editor stays
    /// open: its picture is in memory, saved with Save copy on this computer.
    pub(crate) fn leave_place(&mut self, ctx: &egui::Context) {
        if self.give_up_now(ctx) {
            return;
        }
        let name = self.place_name();
        self.go_home_lost(ctx, &name);
    }

    /// Back to the home folder from the place `name` out of reach: its files no longer on screen,
    /// said once in the bar (Piero, 10/12 evening).
    pub(crate) fn go_home_lost(&mut self, ctx: &egui::Context, name: &str) {
        let said = self.i18n.t_plain("place-unreached-home", &[("place", name)]);
        self.go_home_saying(ctx, said);
    }

    /// Back to the home folder from the place shown, `said` in the bar (`go_home_lost`), under the
    /// error of a work that failed there, if the bar still shows it (`say_failed`): not of one on
    /// another place, that ended with this one open.
    pub(crate) fn go_home_saying(&mut self, ctx: &egui::Context, said: String) {
        // Before the home folder opens, which empties the bar.
        let left = self.place_root();
        let failed = self.status.failed_said.take().filter(|(failed, at)| self.error.as_ref() == Some(failed) && at.iter().any(|a| under(&left, a)));
        self.network_folders.waiting = None;
        let emptying = self.emptying_left();
        self.drop_deletion_wait();
        self.turn = Default::default();
        self.open_source(ctx, &crate::navigation::home_or("/"));
        let home = emptying.into_iter().fold(said, |said, e| format!("{said}\n{e}"));
        self.error = Some(failed.map_or_else(|| home.clone(), |(failed, _)| format!("{failed}\n{home}")));
        self.status.home_said = Some((home, left));
    }

    /// The address the place shown starts with (`under`): the server's or the phone's, the top of the
    /// share, or where the disk was mounted when its folder opened (a drive on Windows). Nothing is
    /// asked of the place, which may be gone.
    pub(crate) fn place_root(&self) -> String {
        if self.base.contains("://") {
            return self.base.clone();
        }
        let dir = crate::watch::watch_path(&self.base, &self.dir);
        let mount = || self.watched.as_ref().and_then(|w| w.mount.clone()).filter(|m| dir.starts_with(m));
        share_of(&dir).or_else(mount).unwrap_or_else(|| dir.ancestors().last().unwrap_or(&dir).to_string_lossy().into_owned())
    }

    /// The place shown as the left panel names it (`place_name_of`).
    pub(crate) fn place_name(&self) -> String {
        self.place_name_of(&self.dir)
    }

    /// The place of the folder `dir` of the source open as the left panel names it: a share of
    /// the Network block, a device, a saved server; else the folder's address.
    pub(crate) fn place_name_of(&self, dir: &str) -> String {
        let at = self.display(dir);
        if let Some(s) = self.shares.network.iter().find(|s| at.starts_with(s.path.as_str()) || at == s.path.trim_end_matches(['/', '\\'])) {
            return s.name.clone();
        }
        let serial = self.base.strip_prefix("mtp://").map(|s| s.trim_end_matches('/'));
        let device = self.devices.iter().find(|d| (serial.is_some() && d.serial.as_deref() == serial) || (!d.path.is_empty() && at.starts_with(d.path.as_str())));
        if let Some(d) = device {
            return d.name.clone();
        }
        if let Some(s) = crate::servers::find(&self.base) {
            return s.name;
        }
        at
    }

    /// The folder at `address` in a few words, for the message at the end of a work (Piero, 23/12):
    /// its own name, or at the top of a place (a disk, a phone, a server, a share) the name the left
    /// panel gives it; without one, the address without its password.
    pub(crate) fn folder_called(&self, address: &str) -> String {
        let at = address.trim_end_matches(['/', '\\']);
        let top = |path: &str| !path.is_empty() && path.trim_end_matches(['/', '\\']) == at;
        if let Some(s) = self.shares.network.iter().find(|s| top(&s.path)) {
            return s.name.clone();
        }
        let phone = |d: &crate::devices::Device| d.serial.as_deref().is_some_and(|s| at.strip_prefix("mtp://") == Some(s));
        if let Some(d) = self.devices.iter().find(|d| top(&d.path) || phone(d)) {
            return d.name.clone();
        }
        if let Some(name) = own_name(&crate::navigation::as_text(address)) {
            return name.to_string();
        }
        crate::servers::find(address).map_or_else(|| crate::address::without_password(address), |s| s.name)
    }
}

/// Whether `address` (`navigation::shown`) is in the place that starts with `root` (`App::place_root`);
/// a server's may come with its password or with "***" in place of it.
pub(crate) fn under(root: &str, address: &str) -> bool {
    if !root.contains("://") {
        return Path::new(address).starts_with(root);
    }
    let [root, address] = [root, address].map(|a| format!("{}/", crate::address::without_password(a).trim_end_matches('/')));
    address.starts_with(&root)
}

/// The name of the folder at `address`; `None` at the top of a disk or of a server.
fn own_name(address: &str) -> Option<&str> {
    let path = match address.split_once("://") {
        Some((_, rest)) => rest.split_once('/')?.1,
        None => address,
    };
    // Only a path of Windows has no "/": elsewhere a name can hold a "\".
    let sep = if address.contains('/') { '/' } else { '\\' };
    path.trim_end_matches(sep).rsplit(sep).next().filter(|n| !n.is_empty() && !(sep == '\\' && n.ends_with(':')))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How many times what a request under way received so far was looked at (`counting`).
    pub(crate) static LOOKS: AtomicU64 = AtomicU64::new(0);

    fn place(name: &str) -> String {
        format!("test place {name} {:?}", std::thread::current().id())
    }

    /// Since when `place` is silent, as `state` counts it: what a test asks of `state` is told from
    /// here, not from the clock, which goes on while the test does.
    fn silent_from(place: &str) -> Instant {
        with(|m| {
            let p = m.get(place).expect("never asked");
            p.waiting.values().min().map_or(p.answered, |oldest| p.answered.max(*oldest))
        })
    }

    /// `place` as if its requests waiting and its last answer were `by` earlier.
    pub(crate) fn age(place: &str, by: Duration) {
        with(|m| {
            if let Some(p) = m.get_mut(place) {
                p.answered -= by;
                for at in p.waiting.values_mut() {
                    *at -= by;
                }
            }
        });
    }

    /// `place` as if its last answer came no later than `at`.
    pub(crate) fn silent_since(place: &str, at: Instant) {
        with(|m| {
            if let Some(p) = m.get_mut(place) {
                p.answered = p.answered.min(at);
            }
        });
    }

    /// Audit 15/12 T.1: `place` seen while `request` to it goes on, its pieces given by `steps`: the
    /// request as if asked `GIVE_UP` and a second before, then one piece of it come. How the place
    /// is when that piece came, and `GIVE_UP` and a second from now, as if nothing came any more.
    /// The request is left after, and the place forgotten.
    pub(crate) async fn seen_under_way<T: Send + 'static>(place: &str, steps: &crate::test_wait::Steps, request: impl Future<Output = T> + Send + 'static) -> (State, State) {
        let task = tokio::spawn(request);
        let (wait, late) = (crate::test_wait::Wait::new(), GIVE_UP + Duration::from_secs(1));
        while !steps.held() {
            wait.check(|| format!("the first piece of {place:?} asked"));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        age(place, late);
        let aged = Instant::now();
        assert_eq!(state(place, aged), State::Lost, "silent for {late:?} and not lost: the case is not shown");
        steps.give();
        let came = loop {
            if let Some(at) = last_answer(place).filter(|at| *at > aged) {
                break at;
            }
            wait.check(|| format!("a piece of {place:?} told"));
            tokio::time::sleep(Duration::from_millis(5)).await;
        };
        let seen = (state(place, came), state(place, Instant::now() + late));
        task.abort();
        steps.open();
        forget(place);
        seen
    }

    /// `f` run as a request (`watched`), with what it told to have received (`arrived`).
    pub(crate) async fn counted<T>(f: impl Future<Output = T>) -> (T, u64) {
        let got = std::sync::Arc::new(AtomicU64::new(0));
        let r = GOT.scope(got.clone(), f).await;
        (r, got.load(Ordering::Relaxed))
    }

    /// The request watched is on the heap (24/12): the future that watches it holds none of it,
    /// however large. Held there, three times over, in the futures of a whole paste, it overflowed
    /// the stack of a thread in a debug build (`transfer::tests::sidecars_follow`).
    #[test]
    fn a_request_is_not_held_in_the_future_that_watches_it() {
        const LARGE: usize = 16 * 1024;
        let large = || async {
            let held = [1u8; LARGE];
            tokio::task::yield_now().await;
            Ok::<u8, Error>(held[0])
        };
        assert!(size_of_val(&large()) >= LARGE);
        let got = AtomicU64::new(0);
        let sizes = [size_of_val(&watched(None, large())), size_of_val(&watched_counting(None, &got, large())), size_of_val(&writing(None, large()))];
        assert!(sizes.iter().all(|s| *s < 1024), "{sizes:?}");
        // And still run: what the request answers comes back.
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        assert_eq!(rt.block_on(async { (watched(Some(place("heap")), large()).await, writing(Some(place("heap")), large()).await) }), (Ok(1), Ok(1)));
        forget(&place("heap"));
    }

    /// A folder by its own name, at the top of a disk, a phone, a share or a server by theirs, never
    /// a password (Piero, 23/12). Made-up places.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_called_by_its_name() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_folder_called_by_its_name") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("called", &["a.png"]));
        let device = |name: &str, path: &str, serial: Option<&str>| crate::devices::Device { name: name.into(), path: path.into(), phone: serial.is_some(), serial: serial.map(String::from), block: None, internal: false };
        h.app.devices = vec![device("USB STICK", "/run/media/demo/USB STICK/", None), device("Made-up phone", "/gvfs/mtp:host=x/", Some("MADEUP1")), device("Dischi (E:)", r"E:\", None)];
        h.app.shares.network = vec![crate::network::Share { name: "foto (nas-prova)".into(), path: "/gvfs/smb-share:server=nas-prova,share=foto/".into(), unc: None }];
        for (address, name) in [
            ("/home/demo/Vacanze 2025/", "Vacanze 2025"),
            ("/home/demo/Vacanze 2025", "Vacanze 2025"),
            ("/run/media/demo/USB STICK/", "USB STICK"),
            ("/run/media/demo/USB STICK/Foto/", "Foto"),
            ("mtp://MADEUP1/", "Made-up phone"),
            ("mtp://MADEUP1/Internal storage/DCIM/", "DCIM"),
            ("/gvfs/smb-share:server=nas-prova,share=foto/", "foto (nas-prova)"),
            ("/gvfs/smb-share:server=nas-prova,share=foto/2025/", "2025"),
            ("sftp://demo:madeup@nas.example.com/Foto/", "Foto"),
            ("sftp://demo:madeup@nas.example.com/", "sftp://demo:***@nas.example.com/"),
            (r"C:\Foto\In\", "In"),
            (r"E:\", "Dischi (E:)"),
            (r"D:\", r"D:\"),
            ("/", "/"),
        ] {
            assert_eq!(h.app.folder_called(address), name, "{address}");
        }
    }

    #[test]
    fn a_place_that_answers_is_fine_and_checked_when_left_alone() {
        let p = place("fine");
        let t = start(Some(p.clone())).unwrap();
        assert!(matches!(state(&p, silent_from(&p)), State::Fine(_)));
        t.end(None);
        assert!(matches!(state(&p, silent_from(&p)), State::Fine(_)));
        assert_eq!(state(&p, silent_from(&p) + CHECK_EVERY), State::Check);
        forget(&p);
    }

    #[test]
    fn a_request_with_no_answer_for_ten_seconds_loses_the_place() {
        let p = place("silent");
        let _t = start(Some(p.clone())).unwrap();
        let asked = silent_from(&p);
        assert!(matches!(state(&p, asked + GIVE_UP - Duration::from_millis(1)), State::Fine(_)));
        assert_eq!(state(&p, asked + GIVE_UP), State::Lost);
        forget(&p);
    }

    #[test]
    fn a_place_left_alone_is_not_lost_at_its_first_request() {
        let p = place("alone");
        start(Some(p.clone())).unwrap().end(None);
        with(|m| m.get_mut(&p).unwrap().answered -= Duration::from_secs(60));
        let _t = start(Some(p.clone())).unwrap();
        let asked = with(|m| *m[&p].waiting.values().min().unwrap());
        assert!(matches!(state(&p, asked), State::Fine(_)));
        forget(&p);
    }

    #[test]
    fn data_coming_slowly_keep_the_place() {
        let p = place("slow");
        let t = start(Some(p.clone())).unwrap();
        with(|m| {
            let place = m.get_mut(&p).unwrap();
            for at in place.waiting.values_mut() {
                *at -= Duration::from_secs(30);
            }
            place.answered -= Duration::from_secs(30);
        });
        assert_eq!(state(&p, Instant::now()), State::Lost);
        t.alive();
        assert!(matches!(state(&p, last_answer(&p).unwrap()), State::Fine(_)));
        forget(&p);
    }

    #[test]
    fn an_error_out_of_reach_is_checked_and_a_failed_check_loses_the_place() {
        let p = place("error");
        // Out of reach as each system says it: EIO of gvfs, ERROR_BAD_NETPATH of Windows.
        let eio: Error = ("error-detail", if cfg!(windows) { "(os error 53)" } else { "Input/output error (os error 5)" }.into());
        start(Some(p.clone())).unwrap().end(Some(&eio));
        assert_eq!(state(&p, Instant::now()), State::Check);
        start(Some(p.clone())).unwrap().end_check(true, Some(&eio));
        assert_eq!(state(&p, Instant::now()), State::Lost);
        forget(&p);
    }

    /// #40 (Piero, 11/12): once a phone's session was changed after it broke (`renewed`), "no
    /// device" or "not ready" says the phone is not there: no answer, checked, and a failed check
    /// loses it, the "try again every 2 s" no longer keeping it. Before, as the phone reconnecting
    /// after "File transfer": an answer.
    #[test]
    fn no_device_is_no_answer_for_a_phone_opened_anew() {
        let (plain, anew) = (place("phone-plain"), place("phone-anew"));
        renewed(anew.clone());
        for id in ["error-no-device", "error-not-ready"] {
            let none: Error = (id, "no device found".into());
            start(Some(plain.clone())).unwrap().end(Some(&none));
            assert!(matches!(state(&plain, silent_from(&plain)), State::Fine(_)), "{id}: a phone reconnecting doubted");
            start(Some(anew.clone())).unwrap().end(Some(&none));
            assert_eq!(state(&anew, Instant::now()), State::Check, "{id}: the phone opened anew not doubted");
            start(Some(anew.clone())).unwrap().end_check(true, Some(&none));
            assert_eq!(state(&anew, Instant::now()), State::Lost, "{id}");
            forget(&anew);
            renewed(anew.clone());
        }
        forget(&plain);
        forget(&anew);
    }

    #[test]
    fn an_error_the_place_answers_keeps_it() {
        let p = place("answers");
        let gone: Error = (crate::source::NOT_FOUND, "not found".into());
        start(Some(p.clone())).unwrap().end(Some(&gone));
        assert!(matches!(state(&p, silent_from(&p)), State::Fine(_)));
        let eio: Error = ("error-detail", "Input/output error (os error 5)".into());
        start(Some(p.clone())).unwrap().end(Some(&eio));
        start(Some(p.clone())).unwrap().end_check(true, None);
        assert!(matches!(state(&p, silent_from(&p)), State::Fine(_)), "a check answered keeps the place");
        forget(&p);
    }

    use crate::audit_family_1::Harness;

    /// A folder taken for one of a share of the network (`AS_NETWORK`, its top `TEST_TOP`),
    /// listed with its thumbnails.
    fn on_share(name: &str, files: &[&str]) -> (Harness, PathBuf) {
        crate::watch::AS_NETWORK.set(true);
        let dir = crate::audit_family_1::folder(name, files);
        TEST_TOP.set(Some(dir.clone()));
        let mut h = Harness::new(&dir);
        h.until(|a| a.listing_pending.is_empty() && (0..files.len()).all(|i| matches!(a.thumbs.get(&i), Some(Ok(_)))), "listed, with its thumbnails");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        (h, dir)
    }

    /// The share of the folder `dir`, held (`Held::Silent`), once something is asked of it: as if it had been
    /// silent for longer than `GIVE_UP`, which is not waited for (audit 30/12 N29.3).
    fn silent_too_long(h: &mut Harness, dir: &Path) {
        let place = dir.to_string_lossy().into_owned();
        h.until(|_| asked(&place), "the share asked");
        age(&place, GIVE_UP + Duration::from_secs(1));
    }

    pub(crate) fn at_home(a: &crate::App) -> bool {
        let home = crate::navigation::home_or("/");
        // As paths: on Windows `C:\` and `Users/…` are the home folder too.
        std::path::Path::new(&format!("{}{}", a.base, a.dir)) == std::path::Path::new(&home) && !a.opening()
    }

    /// The bar says the place out of reach, and the home folder open (`go_home_lost`).
    pub(crate) fn said_unreached(a: &crate::App) -> bool {
        let text = a.i18n.t_plain("place-unreached-home", &[("place", "\u{1}")]);
        let tail = text.rsplit('\u{1}').next().unwrap_or_default().to_string();
        a.error.as_deref().is_some_and(|e| e.ends_with(&tail) && !e.contains("**"))
    }

    /// A folder of a share really empty, the share answering (Piero, 10/12 evening: it must
    /// still be seen empty): it stays, empty, past `GIVE_UP`, nothing said.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_empty_folder_of_a_share_answering_stays_empty() {
        if crate::audit_family_1::own_folder("place_watch::tests::an_empty_folder_of_a_share_answering_stays_empty") {
            return;
        }
        crate::watch::AS_NETWORK.set(true);
        let dir = crate::audit_family_1::folder("empty-answering", &[]);
        TEST_TOP.set(Some(dir.clone()));
        let mut h = Harness::start(&format!("{}/", dir.display()));
        h.until(|a| matches!(a.listings.get(&a.dir), Some(Ok(_))), "listed");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        // Three checks of it answered, each after `GIVE_UP` with nothing from it.
        let place = h.app.place_of(&h.app.dir).expect("not a place");
        for _ in 0..3 {
            if let Some(w) = h.app.network_folders.waiting.as_mut() {
                w.since -= GIVE_UP;
            }
            silent_since(&place, Instant::now() - GIVE_UP - Duration::from_secs(1));
            let aged = Instant::now();
            h.until(|a| at_home(a) || last_answer(&place).is_some_and(|at| at > aged), "a check of the folder answered");
            h.frame(Vec::new());
        }
        assert!(!at_home(&h.app) && h.app.error.is_none(), "left, or something said: {:?}", h.app.error);
        assert_eq!(crate::watch::watch_path(&h.app.base, &h.app.dir), dir, "not in the folder");
        assert!(matches!(h.app.listings.get(&h.app.dir), Some(Ok(l)) if l.files.is_empty() && l.dirs.is_empty() && !l.missing), "not shown empty");
    }

    /// Defect A (Piero, 10/12): a folder of a share that stops answering, nothing asked of it,
    /// stayed on screen as if reached. Back home within about `GIVE_UP`, said once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_that_stops_answering_goes_home() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_share_that_stops_answering_goes_home") {
            return;
        }
        let (mut h, dir) = on_share("lost-silent", &["a.png"]);
        let _held = hold(&dir, Held::Silent);
        // By `GIVE_UP` alone: the share, held, never answers, not even with an error.
        silent_too_long(&mut h, &dir);
        h.until(at_home, "back home");
        h.until(|a| matches!(a.listings.get(&a.dir), Some(Ok(_))), "home listed");
        assert!(said_unreached(&h.app), "not said: {:?} {:?}", h.app.status.status_note, h.app.error);
    }

    /// Defect A with gvfs' error (os error 5, after its 40 s): the timed reading failing kept the
    /// grid (`network_listed`, «the grid stays»).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_that_answers_with_an_error_goes_home() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_share_that_answers_with_an_error_goes_home") {
            return;
        }
        let (mut h, dir) = on_share("lost-failing", &["a.png"]);
        let _held = hold(&dir, Held::Failing);
        h.app.relist(h.app.dir.clone());
        // At the error and the check after it: every request ends at once, so none waits long enough
        // to be given up by `GIVE_UP` (audit 15/12 TW15).
        h.until(at_home, "back home");
        h.until(|a| matches!(a.listings.get(&a.dir), Some(Ok(_))), "home listed");
        assert!(said_unreached(&h.app), "not said: {:?} {:?}", h.app.status.status_note, h.app.error);
    }

    /// The place of an address: another disk, another server or a name that only starts the same is
    /// not it. All made up.
    #[test]
    fn an_address_under_a_place() {
        for (root, inside, outside) in [
            ("/run/media/someone/MADE-UP", "/run/media/someone/MADE-UP/photos/a.png", "/run/media/someone/MADE-UP 2/a.png"),
            ("/", "/home/someone/a.png", "mtp://FAKE-SERIAL/DCIM/a.png"),
            ("mtp://FAKE-SERIAL/", "mtp://FAKE-SERIAL/DCIM/a.png", "mtp://FAKE-SERIAL-2/DCIM/a.png"),
            ("sftp://someone:made-up@fake-host", "sftp://someone:***@fake-host/photos/a.png", "/photos/a.png"),
            ("sftp://someone@fake-host", "sftp://someone@fake-host/a.png", "sftp://someone@fake-host-2/a.png"),
        ] {
            let with = |address| super::under(root, address);
            assert_eq!((with(inside), with(outside)), (true, false), "{root}");
        }
    }

    /// D439 (Piero, 27/12): a save that failed on the share is still said once the home folder opens
    /// in its place, over the sentence that says so.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_save_failed_on_a_share_lost_is_still_said_at_home() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_save_failed_on_a_share_lost_is_still_said_at_home") {
            return;
        }
        let (mut h, dir) = on_share("lost-save", &["a.png"]);
        let eio: Error = ("error-detail", "Input/output error (os error 5)".into());
        let failed = h.app.i18n.save_failed_of(Some("a.png"), &eio);
        h.app.tx.send(crate::loader::Msg::Replaced(h.app.base.clone(), h.app.files()[0].path.clone(), Err(eio))).unwrap();
        h.until(|a| a.error.is_some(), "the save said");
        assert_eq!(h.app.error.as_ref(), Some(&failed));
        let home = h.app.i18n.t_plain("place-unreached-home", &[("place", &h.app.place_name())]);
        let _held = hold(&dir, Held::Failing);
        h.app.relist(h.app.dir.clone());
        h.until(at_home, "back home");
        assert_eq!(h.app.error, Some(format!("{failed}\n{home}")));
    }

    /// A subfolder of the share entered from the share itself, no answer: the folder above is of
    /// the same place, so not gone back to: back home (Piero, 10/12 evening).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_subfolder_of_a_share_not_answering_goes_home() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_subfolder_of_a_share_not_answering_goes_home") {
            return;
        }
        let (mut h, dir) = on_share("lost-sub", &["a.png"]);
        std::fs::create_dir(dir.join("sub")).unwrap();
        let _held = hold(&dir, Held::Silent);
        let sub = format!("{}sub/", h.app.dir);
        h.app.set_dir(sub);
        h.frame(Vec::new());
        assert!(h.app.list_hidden(), "the grid not turning");
        silent_too_long(&mut h, &dir);
        h.until(at_home, "back home");
        assert!(said_unreached(&h.app), "not said: {:?}", h.app.error);
    }

    /// Delete on a share that stops answering (P96 step 8): back home, and the deletion's own wait
    /// says nothing more over the bar afterwards.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_on_a_share_not_answering_goes_home_said_once() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_deletion_on_a_share_not_answering_goes_home_said_once") {
            return;
        }
        let (mut h, dir) = on_share("lost-delete", &["a.png"]);
        let _held = hold(&dir, Held::Silent);
        let path = h.app.files()[0].path.clone();
        h.app.start_delete(vec![path], crate::source::Deletion::Permanent);
        silent_too_long(&mut h, &dir);
        h.until(at_home, "back home");
        let said = h.app.error.clone();
        assert!(said_unreached(&h.app), "not said: {said:?}");
        if let Some(w) = h.app.deleting.wait.as_mut() {
            w.since -= GIVE_UP;
        }
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.error, said, "something else said over it");
    }

    /// WIN2A (Windows 11, 9/12; Piero 16/12, also for the network folders GNOME opens): the place left
    /// for the home folder while a deletion there had no answer, the system gives it up later
    /// (Windows "not found" after 56 s, gvfs EIO after 40 s). It said the share's folder out of
    /// reach, read as one of the home folder on Linux, and nothing on Windows: the file not deleted
    /// is said, with its place named as the bar said it out of reach (Piero, 17/12: the same
    /// readable name in both messages), and nothing deleted again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_deletion_given_up_on_a_place_left_is_said_not_done() {
        if crate::audit_family_1::own_folder("place_watch::tests::a_deletion_given_up_on_a_place_left_is_said_not_done") {
            return;
        }
        let (mut h, dir) = on_share("lost-delete-late", &["a.png"]);
        let _held = hold(&dir, Held::Silent);
        let (base, path) = (h.app.base.clone(), h.app.files()[0].path.clone());
        let folder = h.app.display(&h.app.dir);
        // A made-up name of the share in the Network block, clearly not a real one, so that the
        // place's name is not its path.
        let share = crate::network::Share { name: "fake-share (fake-nas)".into(), path: format!("{}/", folder.trim_end_matches(['/', '\\'])), unc: None };
        h.app.shares.network = vec![share];
        let name = h.app.place_name();
        assert_eq!(name, "fake-share (fake-nas)", "the share not named from the Network block");
        let first = h.app.i18n.t_plain("place-unreached-home", &[("place", &name)]);
        let said = h.app.i18n.t_plain("delete-not-done-unreached", &[("n", "1"), ("name", "a.png"), ("folder", &name)]);
        h.app.start_delete(vec![path.clone()], crate::source::Deletion::Permanent);
        silent_too_long(&mut h, &dir);
        h.until(at_home, "back home");
        assert_eq!(h.app.error, Some(first), "the place out of reach not said by its name");
        let eio = ("error-detail", "Input/output error (os error 5)".to_string());
        h.app.tx.send(crate::loader::Msg::At(base, Box::new(crate::loader::Msg::Deleted(path, crate::source::Deletion::Permanent, Err(eio))))).unwrap();
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.error, Some(said), "the file not deleted not said");
        assert!(dir.join("a.png").exists() && h.app.deleting.left == 0, "deleted again");
    }

    /// Defect B (P93 step 5, 10/12): the metadata saved of a file of a share that does not answer
    /// were shown as if it had. None until it answers.
    fn saved_meta_not_shown(name: &str, how: Held) {
        let (mut h, dir) = on_share(name, &["a.png"]);
        let file = h.app.files()[0].clone();
        crate::thumbcache::save_meta(&h.app.base, &file, "{}".into());
        let _held = hold(&dir, how);
        // No frame from here: nothing else is asked of the share meanwhile.
        let (place, wait) = (dir.to_string_lossy().into_owned(), crate::test_wait::Wait::new());
        wait.until("the requests of before over", || !asked(&place));
        let generation = h.app.generation;
        (h.app.meta, h.app.meta_asked) = (None, Some((generation, 0)));
        h.app.loader.as_ref().unwrap().load_meta(generation, 0, file, 0);
        // The share asked before the metadata saved, and not answering; or its error in the window.
        match how {
            Held::Silent => wait.until("the share asked for the file", || asked(&place)),
            _ => h.until(|a| a.meta.is_some() || at_home(a), "the error of the file"),
        }
        for _ in 0..5 {
            h.frame(Vec::new());
            assert!(!matches!(h.app.meta, Some((0, Ok(Some(_))))), "the saved metadata shown");
        }
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn saved_metadata_of_a_share_not_answering_are_not_shown() {
        if crate::audit_family_1::own_folder("place_watch::tests::saved_metadata_of_a_share_not_answering_are_not_shown") {
            return;
        }
        saved_meta_not_shown("meta-silent", Held::Silent);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn saved_metadata_of_a_share_failing_are_not_shown() {
        if crate::audit_family_1::own_folder("place_watch::tests::saved_metadata_of_a_share_failing_are_not_shown") {
            return;
        }
        saved_meta_not_shown("meta-failing", Held::Failing);
    }

    /// A request of a place left (`forget`) and entered again, ending late with an error (gvfs'
    /// EIO after 40 s), does not make the place entered again lost.
    #[test]
    fn a_late_answer_of_a_place_left_tells_nothing() {
        let p = place("late");
        let eio: Error = ("error-detail", "Input/output error (os error 5)".into());
        let old = start(Some(p.clone())).unwrap();
        let old_check = start(Some(p.clone())).unwrap();
        forget(&p);
        start(Some(p.clone())).unwrap().end(None);
        old.end(Some(&eio));
        old_check.end_check(true, Some(&eio));
        assert!(matches!(state(&p, silent_from(&p)), State::Fine(_)), "lost by an answer of before");
        forget(&p);
    }

    /// A phone is not lost by silence, only by an error confirmed (or unplugged, `on_devices`).
    #[test]
    fn a_phone_silent_for_long_is_not_lost() {
        let p = format!("phone {}", place("silent"));
        let _t = start(Some(p.clone())).unwrap();
        assert!(matches!(state(&p, Instant::now() + GIVE_UP * 6), State::Fine(_)));
        assert!(phone("/run/user/1000/gvfs/mtp:host=Phone_X") && !phone("/run/user/1000/gvfs/smb-share:server=nas,share=media"));
        forget(&p);
    }

    /// How many requests to `place` are waiting.
    fn waiting(place: &str) -> usize {
        with(|p| p.get(place).map_or(0, |p| p.waiting.len()))
    }

    /// Audit 15/12 T15.3: a check of the folder (`watch_place`) failing once with an error that says
    /// out of reach only makes the place doubted, the check after it decides («after one before»).
    /// It was lost at once: the check is a request around another (`Store::check_dir` is watched),
    /// and the error of the inner one was taken for one before it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn one_failed_check_does_not_lose_the_place() {
        if crate::audit_family_1::own_folder("place_watch::tests::one_failed_check_does_not_lose_the_place") {
            return;
        }
        let (mut h, dir) = on_share("one-check", &["a.png"]);
        let place = h.app.place_of(&h.app.dir).expect("not a place");
        let wait = crate::test_wait::Wait::new();
        while waiting(&place) > 0 {
            wait.check(|| format!("requests of the share still under way: {}", describe(&place, Instant::now())));
            std::thread::sleep(Duration::from_millis(10));
        }
        let held = hold(&dir, Held::Failing);
        with(|m| m.get_mut(&place).expect("never asked").answered -= CHECK_EVERY);
        h.frame(Vec::new());
        let wait = crate::test_wait::Wait::new();
        while waiting(&place) > 0 || !with(|m| m.get(&place).is_some_and(|p| p.doubt)) {
            wait.check(|| format!("the check not ended with its error: {}", describe(&place, Instant::now())));
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(held);
        let wait = crate::test_wait::Wait::new();
        while !at_home(&h.app) && with(|m| m.get(&place).is_some_and(|p| p.doubt)) {
            wait.check(|| format!("the check after it not ended: {}", describe(&place, Instant::now())));
            h.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!at_home(&h.app) && h.app.error.is_none(), "one failed check lost the place: {:?}", h.app.error);
        assert!(with(|m| m.get(&place).is_some_and(|p| !p.doubt)), "the check after it did not clear the doubt: {}", describe(&place, Instant::now()));
    }

    /// Piero (11/12 evening): EyeCanSee back in front, the share shown (a NAS, a server) is checked
    /// at once, not after what is left of `CHECK_EVERY`, nor at a click: here it answered just
    /// before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn back_in_front_a_share_is_checked_at_once() {
        if crate::audit_family_1::own_folder("place_watch::tests::back_in_front_a_share_is_checked_at_once") {
            return;
        }
        let (mut h, dir) = on_share("in-front", &["a.png"]);
        let place = h.app.place_of(&h.app.dir).expect("not a place");
        h.away = true;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let _held = hold(&dir, Held::Silent);
        start(Some(place.clone())).unwrap().end(None);
        assert_eq!(waiting(&place), 0, "asked while away");
        h.away = false;
        h.frame(Vec::new());
        assert!(waiting(&place) > 0, "not checked at once back in front");
    }

    /// Back in front with a request of ours waiting (a big folder read, a copy), no check starts:
    /// the request is the place's check (Piero, 10/12 evening).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn back_in_front_with_a_request_waiting_nothing_more_is_asked() {
        if crate::audit_family_1::own_folder("place_watch::tests::back_in_front_with_a_request_waiting_nothing_more_is_asked") {
            return;
        }
        let (mut h, dir) = on_share("in-front-asked", &["a.png"]);
        let place = h.app.place_of(&h.app.dir).expect("not a place");
        h.away = true;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let _held = hold(&dir, Held::Silent);
        let _request = start(Some(place.clone())).unwrap();
        assert_eq!(waiting(&place), 1, "asked while away");
        h.away = false;
        h.frame(Vec::new());
        assert_eq!(waiting(&place), 1, "checked back in front with a request waiting");
    }

    /// Piero (11/12 evening): a phone is never checked by itself back in front, directly or
    /// through gvfs, even if it answered just before; a share in the same case is.
    #[test]
    fn back_in_front_a_phone_is_not_asked() {
        let phones = [format!("phone {}", place("in-front")), "/run/user/1000/gvfs/mtp:host=Phone_In_Front".into()];
        for p in &phones {
            start(Some(p.clone())).unwrap().end(None);
            assert!(!at_once(p, true), "{p}: asked back in front");
            forget(p);
        }
        let share = place("in-front-share");
        start(Some(share.clone())).unwrap().end(None);
        assert!(at_once(&share, true) && !at_once(&share, false), "a share not checked at once back in front");
        forget(&share);
    }

    /// P96W (10/12 evening): a folder of a share of Windows (`\\server\share\`), opened as the
    /// window opens it, is a place: its requests are watched. Live: it needs the computer's own
    /// administrative share (`\\localhost\C$`), as Windows 11 has it.
    #[cfg(windows)]
    #[test]
    #[ignore = "live: needs the share localhost C$"]
    fn a_folder_of_a_windows_share_is_a_place_live() {
        let s = crate::source::open(r"\\localhost\C$\Windows\").expect("not opened");
        let path = crate::watch::watch_path(&s.base, &s.dir);
        let network = crate::devices::on_network_now(&path);
        let top = share_top(&path, network);
        eprintln!("base {:?} dir {:?} path {path:?} network {network} top {top:?}", s.base, s.dir);
        note_share(top.expect("no top"));
        let file = format!("{}win.ini", s.dir);
        let crate::source::Store::Dal(op) = &s.op else { panic!("not a folder of this computer") };
        assert!(s.op.place(&file).is_some(), "not a place: {:?} root {:?}", crate::source::local_path(op, &file), op.info().root());
    }

    /// Windows' long form of a folder, as OpenDAL gives its root, is the window's (P96W, 10/12).
    #[test]
    fn the_long_form_of_windows_is_plain() {
        assert_eq!(plain(Path::new(r"\\?\UNC\nas\Media\Film\a.jpg")), PathBuf::from(r"\\nas\Media\Film\a.jpg"));
        assert_eq!(plain(Path::new(r"\\?\C:\Foto")), PathBuf::from(r"C:\Foto"));
        assert_eq!(plain(Path::new("/run/user/1000/gvfs/x")), PathBuf::from("/run/user/1000/gvfs/x"));
    }

    #[test]
    fn the_top_of_a_gvfs_share() {
        let p = Path::new("/run/user/1000/gvfs/smb-share:server=nas,share=media/Film/a.jpg");
        assert_eq!(gvfs_top(p), Some(PathBuf::from("/run/user/1000/gvfs/smb-share:server=nas,share=media")));
        assert_eq!(gvfs_top(Path::new("/home/me/Pictures")), None);
    }

}
