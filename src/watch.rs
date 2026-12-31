//! Folders read again by themselves: the open local folder watched for changes made outside
//! EyeCanSee, and a phone without storage tried again.

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::loader::Msg;
use crate::{App, source};

/// How long the "file removed" note stays in the status bar.
pub(crate) const NOTE_SECS: f64 = 10.0;
/// Seconds without events from a phone before its open folder is read again (`phone_events`).
const PHONE_QUIET_SECS: f64 = 3.0;

/// Watcher of the open local folder: every change (not a mere read) that can alter the grid
/// sends `Msg::Changed`.
pub(crate) fn folder_watcher(tx: Sender<Msg>, ctx: egui::Context) -> Option<notify::RecommendedWatcher> {
    notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        let relevant = e.is_ok_and(|e| !e.kind.is_access() && (e.paths.is_empty() || e.paths.iter().any(|p| shown(p))));
        if relevant && tx.send(Msg::Changed).is_ok() {
            ctx.request_repaint();
        }
    })
    .inspect_err(|e| log!("folder watcher: ERROR {e}"))
    .ok()
}

/// The open folder of a share of the network, watched on a thread of its own, with a watcher of
/// its own: the watcher waits for its thread, and its thread looks at the folder first, which on
/// a share that does not answer waits as long as the share (audit of 9/12, item 1: F5, Up, a
/// subfolder stood the window still). The thread keeps its watcher until `stop`.
pub(crate) struct ShareWatch {
    tx: Sender<Msg>,
    ctx: egui::Context,
    /// The folder watched, and what tells its thread to let its watcher go, once dropped.
    keep: Option<(std::path::PathBuf, Sender<()>)>,
}

/// The folders of shares whose watcher is still waiting for them (`ShareWatch::start`): asked
/// again meanwhile, no second thread waits on the same share; the one that asked last waits here,
/// and its watcher starts once the share answered the one waiting (check of 16/12, D19: the folder
/// entered again stayed without a watcher until F5 or another folder).
static SHARE_WAITING: std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, Option<Asked>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Who asked for a watcher of a share: where its events go, and what tells the watcher's thread to
/// let it go, once dropped (`ShareWatch::keep`).
struct Asked {
    tx: Sender<Msg>,
    ctx: egui::Context,
    kept: std::sync::mpsc::Receiver<()>,
}

fn share_waiting() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<std::path::PathBuf, Option<Asked>>> {
    SHARE_WAITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl ShareWatch {
    pub(crate) fn new(tx: Sender<Msg>, ctx: egui::Context) -> Self {
        ShareWatch { tx, ctx, keep: None }
    }

    /// Watches `path` on a thread, in place of the folder watched before; the same folder (F5) stays
    /// watched as it is. `None`: none.
    pub(crate) fn only(&mut self, path: Option<std::path::PathBuf>) {
        if self.keep.as_ref().map(|(p, _)| p) == path.as_ref() {
            return;
        }
        self.keep = None;
        if let Some(path) = path {
            self.start(path);
        }
    }

    fn start(&mut self, path: std::path::PathBuf) {
        let (keep, kept) = std::sync::mpsc::channel::<()>();
        self.keep = Some((path.clone(), keep));
        let asked = Asked { tx: self.tx.clone(), ctx: self.ctx.clone(), kept };
        let mut waiting = share_waiting();
        if let Some(next) = waiting.get_mut(&path) {
            log!("watch {path:?}: still waiting for the share, watched once it answers");
            *next = Some(asked);
            return;
        }
        waiting.insert(path.clone(), None);
        drop(waiting);
        std::thread::spawn(move || watch_share(path, asked));
    }

    /// Whether a folder of a share is being watched (or its watcher still waits for it).
    #[cfg(test)]
    pub(crate) fn on(&self) -> bool {
        self.keep.is_some()
    }
}

/// The thread of `ShareWatch::start`: watches `path` for `asked` until it lets it go.
fn watch_share(path: std::path::PathBuf, asked: Asked) {
    use notify::Watcher;
    let watcher = folder_watcher(asked.tx, asked.ctx).and_then(|mut w| match w.watch(&path, notify::RecursiveMode::NonRecursive) {
        Ok(()) => Some(w),
        Err(e) => {
            log!("watch {path:?}: ERROR {e}");
            None
        }
    });
    share_answered(path);
    // Until `stop` (or the app's end): then the watcher goes, which waits for nothing.
    let _ = asked.kept.recv();
    drop(watcher);
}

/// The watcher of `path` no longer waits for the share (it watches, or failed): a window that
/// asked for it again meanwhile, and still has it open, gets a watcher of its own now.
fn share_answered(path: std::path::PathBuf) {
    let mut waiting = share_waiting();
    let next = waiting.remove(&path).flatten().filter(|next| next.kept.try_recv() != Err(std::sync::mpsc::TryRecvError::Disconnected));
    if let Some(next) = next {
        log!("watch {path:?}: the share answered, watched for the window that came back");
        waiting.insert(path.clone(), None);
        drop(waiting);
        std::thread::spawn(move || watch_share(path, next));
    }
}

/// The open folder of a disk of this computer, watched.
pub(crate) struct Watched {
    path: std::path::PathBuf,
    /// Where the disk that holds it is mounted (`devices::mount_of`): unmounted, `folder_gone`.
    pub(crate) mount: Option<String>,
    /// Looks for it (`App::look_for`) until dropped.
    _look: tokio::task::JoinSet<()>,
}

/// How often the open folder of a disk of this computer is looked for (`App::look_for`).
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// Whether a changed path can be in the grid: anything but an existing file that is not an
/// image (folders, images, and paths already gone, which may have been either). A file written
/// all the time in the open folder, such as the log of `EYECANSEE_LOG=1 … 2> registro.log`,
/// made it read the folder again every 0.3 s, and each reading wrote to the log. Neither a file
/// a conversion is writing: it is read again once closed (`batch_progress`). Nor the hidden name a
/// file is pasted under, gone as soon as it is whole (`trash::paste_name`).
fn shown(path: &std::path::Path) -> bool {
    !crate::batch::writing(path) && !path.file_name().is_some_and(|n| crate::trash::is_paste(&n.to_string_lossy())) && (!path.is_file() || path.file_name().is_some_and(|n| crate::decode::is_media(&n.to_string_lossy())))
}

/// The path of the folder `dir` of this computer's source `base` (`/`, `C:\`, `\\server\share\`)
/// as the watcher takes it.
pub(crate) fn watch_path(base: &str, dir: &str) -> std::path::PathBuf {
    std::iter::once(base).chain(dir.split('/').filter(|s| !s.is_empty())).collect()
}

/// The folder `path` in the form the watcher opens: on Windows, past its old limit, the one without
/// a limit (`past_limit`): `notify` hands the path to Windows as it is, and got "not found" (TD12B).
/// For the watcher alone: `devices::on_network_now` and the like know a disk by its plain root.
fn for_watcher(path: std::path::PathBuf) -> std::path::PathBuf {
    let long = cfg!(windows).then(|| past_limit(&path.to_string_lossy())).flatten();
    long.map_or(path, Into::into)
}

/// A path of Windows of 260 characters or more in the form that has no limit, `\\?\C:\…`, a share's
/// `\\?\UNC\server\share\…`, with backslashes only, as Windows changes nothing in it. `None` for a
/// shorter one, one already so (`\\?\`, `\\.\`) and one that does not start from a disk or a share.
fn past_limit(path: &str) -> Option<String> {
    // The limit, 260, counts the zero at the end: 259 characters still open.
    if path.encode_utf16().count() < 260 {
        return None;
    }
    let path = path.replace('/', "\\");
    match path.strip_prefix(r"\\") {
        Some(rest) if rest.starts_with(r"?\") || rest.starts_with(r".\") => None,
        Some(share) => Some(format!(r"\\?\UNC\{share}")),
        None => matches!(path.as_bytes(), [letter, b':', b'\\', ..] if letter.is_ascii_alphabetic()).then(|| format!(r"\\?\{path}")),
    }
}

/// Least time between two readings of the open folder of a network share (`NetworkReread`).
const NETWORK_EVERY: Duration = Duration::from_secs(5);

/// How long the open folder of a network share waits to be read again once its listing took
/// `took`: 5 s at least, and ten times its listing, as a phone's folder (`mtp::whole`), so that
/// reading it takes at most a tenth of the time. Changes made there by other computers send no
/// events: inotify(7) "does not catch remote events that occur on network filesystems", and on
/// Windows a server may not tell them (`ReadDirectoryChangesW`, ERROR_INVALID_FUNCTION).
pub(crate) fn network_wait(took: Duration) -> Duration {
    NETWORK_EVERY.max(took.saturating_mul(10))
}

/// What the open folder of a network share does next (`NetworkReread::turn`).
#[derive(Debug, PartialEq)]
pub(crate) enum Turn {
    /// Read it again now.
    Read,
    /// Wait this long.
    Wait(Duration),
    /// Wait for the listing on its way, which sets the next reading (`NetworkReread::listed`).
    Arrival,
    /// The window behind another: no reading until it is in front again, so that a NAS's disks
    /// can sleep (Piero, 9/12); then at once, if its turn came meanwhile.
    Behind,
}

/// The timed reading of the open folder of a network share: when its listing was asked, while
/// it is on its way; when to read it again; how long its last reading took.
#[derive(Debug)]
pub(crate) struct NetworkReread {
    asked: Option<Instant>,
    next: Option<Instant>,
    took: Duration,
    /// The last reading reached the share (`soon`, `App::ask_failed_again`).
    reached: bool,
    /// The next reading that reaches the share asks the failed pictures again, though the last
    /// one reached it too: one brought forward by `soon` (a picture found gone may only have
    /// been out of reach for a moment), or one whose turn came with the window behind (check of
    /// 9/12 D4: they stayed failed until F5).
    ask_again: bool,
    /// When `soon` last set `ask_again`: once in a wait at most, so that a file listed but not
    /// found on a share that answers, asked again, does not read the folder again and again.
    forward: Option<Instant>,
}

/// The readings of the folders of a share of the network, beyond the open one's turn
/// (`App::network_listed`).
#[derive(Default)]
pub(crate) struct NetworkFolders {
    /// Folders whose listing on its way was asked with F5: shown as it comes, also when it does
    /// not reach the share. Any other reading (the timed one, coming back, the watcher's, the
    /// one after a paste, a conversion or a deletion) that does not reach it keeps the grid.
    pub(crate) loud: std::collections::HashSet<String>,
    /// The folders found on a share of the network while open (`base` and folder), and so their
    /// subfolders: a reading of one of them that comes once it is left keeps its listing as the
    /// open one's (check of 9/12 D1: left while its reading hung, the folder came back empty).
    known: std::collections::HashSet<String>,
    /// The open folder waited for after a move (`share_wait`): the grid turns.
    pub(crate) waiting: Option<crate::share_wait::Wait>,
    /// The folders of a share seen in this run, shown at once when entered again by their address
    /// (`share_seen`).
    pub(crate) seen: crate::share_seen::Seen,
    /// The question about a server's key or certificate came as the user moved inside the server
    /// open, or after F5 there: no goes back to the home folder (`App::trust_refused`).
    pub(crate) trust_home: bool,
}

impl NetworkFolders {
    /// Whether the folder `at` (`base` and folder) is one of a share of the network found open.
    fn known(&self, at: &str) -> bool {
        self.known.iter().any(|k| at.starts_with(k.as_str()))
    }
}

impl NetworkReread {
    /// For a folder just opened, its listing on its way (`reading`) or already there.
    pub(crate) fn new(reading: bool, now: Instant) -> Self {
        let next = (!reading).then(|| now + network_wait(Duration::ZERO));
        NetworkReread { asked: reading.then_some(now), next, took: Duration::ZERO, reached: true, ask_again: false, forward: None }
    }

    /// A listing of the folder that reached the share arrived at `now`, also one asked by someone
    /// else (F5, the watcher). `true` when the failed pictures are asked again: the last reading
    /// did not reach the share, or `ask_again`.
    pub(crate) fn listed(&mut self, now: Instant) -> bool {
        if let Some(asked) = self.asked.take() {
            self.took = now.saturating_duration_since(asked);
        }
        self.next = Some(now + network_wait(self.took));
        let again = !self.reached || self.ask_again;
        (self.reached, self.ask_again) = (true, false);
        again
    }

    /// A reading of the folder did not reach the share at `now`: tried again at the next turn,
    /// which keeps the wait of the last reading that reached it (a server that takes 20 s to
    /// answer "not there" put it 200 s away).
    pub(crate) fn missed(&mut self, now: Instant) {
        (self.asked, self.reached) = (None, false);
        self.next = Some(now + network_wait(self.took));
    }

    /// A read found a file of the folder gone (`App::notice_gone`): its turn comes at `now`, unless
    /// a listing is on its way, which tells, or the last reading did not reach the share: then at
    /// its turn, not one reading after another for each thumbnail of a NAS switched off. The
    /// failed pictures are asked again after it, once in a wait at most (`forward`). `true` when
    /// brought forward.
    pub(crate) fn soon(&mut self, now: Instant) -> bool {
        let free = self.forward.is_none_or(|at| now >= at + network_wait(self.took));
        match &mut self.next {
            Some(next) if self.reached => {
                *next = (*next).min(now);
                if free {
                    (self.ask_again, self.forward) = (true, Some(now));
                }
                true
            }
            _ => false,
        }
    }

    /// At `now`, with a listing of the folder on its way (`reading`) or not, EyeCanSee's window
    /// in front (`front`) or not.
    pub(crate) fn turn(&mut self, now: Instant, reading: bool, front: bool) -> Turn {
        match self.next {
            Some(_) if reading => {
                self.next = None;
                Turn::Arrival
            }
            Some(next) if !front => {
                self.ask_again |= now >= next;
                Turn::Behind
            }
            Some(next) if now >= next => {
                (self.asked, self.next) = (Some(now), None);
                Turn::Read
            }
            Some(next) => Turn::Wait(next - now),
            None => Turn::Arrival,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: every folder of this computer taken for one of a network share (`on_network_share`).
    pub(crate) static AS_NETWORK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `App::on_this_computer` of the folder `dir` of `base`.
fn this_computer(base: &str, dir: &str) -> bool {
    !base.contains("://") && !source::in_gvfs(base, dir)
}

/// The name of the phone's call that moves a file (`mtp.rs`, `move_into`), as `mtp::waiting` and
/// `mtp::working` tell it: `across`, to its other storage, where the phone can take minutes,
/// "move", busy and not stalled (`working`, `phone_stall_on`); inside one storage (into its
/// trash, back from it) it is done at once, and a call that waits is WPD's stall (audit 27/11 T.4).
pub(crate) fn move_call(across: bool) -> &'static str {
    if across { "move" } else { "move-inside" }
}

impl App {
    /// Whether the folder `dir` of the source open is on this computer: not a phone nor a
    /// server, also through gvfs, whose changes do not reach the watcher and cost seconds to read.
    pub(crate) fn on_this_computer(&self, dir: &str) -> bool {
        this_computer(&self.base, dir)
    }

    /// Whether the folder `dir` of the source open is on a share of the network mounted as a
    /// folder (`devices::on_network`: on Windows `\\server\share` or a letter of one; on Linux SMB,
    /// NFS, sshfs, a share opened through gvfs, not a phone): another computer may change it.
    pub(crate) fn on_network_share(&self, dir: &str) -> bool {
        #[cfg(test)]
        if AS_NETWORK.get() {
            return true;
        }
        !self.base.contains("://") && crate::devices::on_network_now(&watch_path(&self.base, dir))
    }

    /// Watches the open folder if it is on this computer. Phones and servers send nothing (F5);
    /// gvfs mounts neither: changes on the phone do not reach inotify. One on a share of the
    /// network (`network`) is also read again in its time (`reread_network`), as the watcher may
    /// hear nothing of what other computers change there.
    pub(crate) fn watch(&mut self, network: bool) {
        use notify::Watcher;
        let reading = self.listing_pending.contains(&self.dir);
        self.network_reread = network.then(|| NetworkReread::new(reading, Instant::now()));
        let here = self.on_this_computer(&self.dir);
        // A share: watched away from the window, which waited for a share not answering.
        let share = (network && here).then(|| for_watcher(watch_path(&self.base, &self.dir)));
        self.share_watch.only(share);
        let Some(watcher) = &mut self.watcher else { return };
        let old = self.watched.take();
        if let Some(old) = &old {
            let _ = watcher.unwatch(&old.path);
        }
        self.changed_at = None;
        if !here || network {
            return;
        }
        let plain = watch_path(&self.base, &self.dir);
        let mount_now = crate::devices::mount_of(&plain.to_string_lossy());
        let path = for_watcher(plain);
        // The same folder read again (F5) keeps the disk it was on, perhaps unmounted meanwhile.
        let before = old.filter(|o| o.path == path).and_then(|o| o.mount);
        let mount = [before, mount_now].into_iter().flatten().max_by_key(String::len);
        if let Err(e) = watcher.watch(&path, notify::RecursiveMode::NonRecursive) {
            log!("watch {path:?}: ERROR {e}");
        }
        self.watched = Some(Watched { path, mount, _look: self.look_for(&self.dir) });
    }

    /// Looks for the open folder `dir` every `LOOK_EVERY`, away from the window, for as long as
    /// what it gives is kept. A folder above it renamed, or put in the trash by the file manager,
    /// sends it no event (inotify(7) follows the folder, not its path), and on Windows the folder
    /// itself renamed may send none either. Gone, or back after it was gone, it is told as a change
    /// on disk (`reread_changed`); as long as it is there, nothing is read nor drawn again. Not a
    /// trash, which comes and goes with what is in it.
    fn look_for(&self, dir: &str) -> tokio::task::JoinSet<()> {
        let mut look = tokio::task::JoinSet::new();
        // A name that is not valid text leads nowhere, though the folder is there (`bad_name`).
        if let Some(loader) = self.loader.as_ref().filter(|_| !source::of_trash(dir) && !dir.contains(char::REPLACEMENT_CHARACTER)) {
            let (store, dir) = (loader.store(), dir.to_string());
            let (tx, ctx) = (self.share_watch.tx.clone(), self.share_watch.ctx.clone());
            let looking = async move {
                let mut was_gone = false;
                loop {
                    tokio::time::sleep(LOOK_EVERY).await;
                    let gone = source::gone(&store, &dir).await;
                    if (gone || was_gone) && tx.send(Msg::Changed).is_ok() {
                        ctx.request_repaint();
                    }
                    was_gone = gone;
                }
            };
            look.spawn_on(looking, self.rt.handle());
        }
        look
    }

    /// The folder watched, deleted and made again under its name, is another one: the watcher
    /// heard the old one only. Before it is read, so that no change is missed in between.
    fn watch_again(&mut self) {
        use notify::Watcher;
        if let (Some(watcher), Some(Watched { path, .. })) = (&mut self.watcher, &self.watched) {
            let _ = watcher.unwatch(path);
            if let Err(e) = watcher.watch(path, notify::RecursiveMode::NonRecursive) {
                log!("watch {path:?}: ERROR {e}");
            }
        }
    }

    /// Reads the open folder of a network share again in its time (`NetworkReread`), only while
    /// the window is in front: focused again, it gets a frame, which reads at once if due.
    pub(crate) fn reread_network(&mut self, ctx: &egui::Context) {
        let (reading, front) = (self.listing_pending.contains(&self.dir), ctx.input(|i| i.focused));
        let Some(n) = &mut self.network_reread else { return };
        match n.turn(Instant::now(), reading, front) {
            Turn::Wait(wait) => ctx.request_repaint_after(wait),
            Turn::Arrival | Turn::Behind => {}
            Turn::Read => {
                log!("network folder {:?}: read again", self.dir);
                self.relist(self.dir.clone());
            }
        }
    }

    /// A listing `r` of `dir` arrived: if it is the open folder of a network share, its next
    /// reading is set from it. `true` when it is dropped: it did not reach the share (an error, or
    /// the folder not found: on Windows ERROR_BAD_NETPATH is NotFound, which `local_items` reads as
    /// empty), a listing is shown, and it was not asked with F5: the grid read before stays, the
    /// viewer too, until the next turn (Piero, 9/12). The timed reading, coming back, the
    /// watcher's (on Windows a share removed tells it at once, Windows 11 9/12), and the readings after
    /// a paste, a conversion or a deletion (they emptied the grid, check of 9/12 D5). F5 and a
    /// first opening show what came, as before. Also a folder left while its reading was on its
    /// way, if it was found on a share while open (`NetworkFolders::known`).
    pub(crate) fn network_listed(&mut self, dir: &str, r: &Result<crate::source::Listing, source::Error>) -> bool {
        let loud = self.network_folders.loud.remove(dir);
        let shown = matches!(self.listings.get(dir), Some(Ok(_)));
        let (open, at) = (dir == self.dir && self.network_reread.is_some(), format!("{}{dir}", self.base));
        if open {
            self.network_folders.known.insert(at.clone());
        }
        let reached = matches!(r, Ok(l) if !l.missing);
        let keep = shown && !loud && !reached && (open || self.network_folders.known(&at));
        if keep {
            log!("network folder {dir:?} not reached ({:?}): the grid stays", r.as_ref().err());
        }
        let Some(n) = self.network_reread.as_mut().filter(|_| open) else { return keep };
        // Also F5 or a first opening, shown as they came: the next reading in the wait of the last
        // one that reached the share, and once one does, the failed pictures asked again (check
        // of 9/12 D2: a NAS that took 20 s to fail put the next reading 200 s away).
        if !reached {
            n.missed(Instant::now());
            return keep;
        }
        if n.listed(Instant::now()) {
            self.ask_failed_again();
        }
        self.share_answered();
        false
    }

    /// A reading reached the share again after one that did not, or after a short outage
    /// (`NetworkReread::ask_again`): the thumbnails and the viewer's pictures of the open folder
    /// that failed, also while it could not be reached, are asked again, without F5 (Piero, 9/12:
    /// all of them, as which failed for that cannot be told).
    fn ask_failed_again(&mut self) {
        let failed: Vec<usize> = self.thumbs.iter().filter(|(_, r)| r.is_err()).map(|(i, _)| *i).collect();
        for i in &failed {
            self.thumbs.remove(i);
            self.thumb_state.generated.remove(i);
        }
        self.full.retain(|_, r| r.is_ok());
        self.thumb_state.thumb_queue_key = None;
        log!("network folder {:?} reached again: {} thumbnails failed asked again", self.dir, failed.len());
    }

    /// Reads the open folder again after a change on disk, once the events have calmed down. On a
    /// share of the network a reading that does not reach it keeps the grid (`network_listed`).
    pub(crate) fn reread_changed(&mut self, ctx: &egui::Context) {
        let Some(at) = self.changed_at else { return };
        let now = ctx.input(|i| i.time);
        if now < at {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(at - now));
            return;
        }
        if self.loader.is_none() {
            return;
        }
        // A listing already on its way may have been read before the change: try again after it.
        if !self.listing_pending.insert(self.dir.clone()) {
            self.changed_at = Some(now + 0.3);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.3));
            return;
        }
        self.changed_at = None;
        log!("changed on disk {:?}", self.dir);
        self.watch_again();
        self.relisting.insert(self.dir.clone());
        if let Some(loader) = &self.loader {
            loader.list(self.dir.clone());
        }
    }

    /// A read found a file of the open folder gone (deleted on the phone itself, say): the folder
    /// is read again, which drops it from the grid; if it was the file in the viewer, the viewer
    /// closes (no playing on with the next one); the status bar and a message
    /// say so. Phones send no events: this is how the app finds out. On a share of the network
    /// the file may only be out of reach, the NAS not answering: the timed reading comes at once,
    /// which keeps grid and viewer if it does not reach the share, and drops the file if it does,
    /// without a message (Piero, 9/12).
    pub(crate) fn notice_gone(&mut self, ctx: &egui::Context) {
        // The note goes away by itself a while after the message is closed.
        if let Some(until) = self.status.note_until {
            let now = ctx.input(|i| i.time);
            if self.notice.is_some() {
                self.status.note_until = Some(now + NOTE_SECS);
            } else if now >= until {
                (self.status.status_note, self.status.note_until) = (None, None);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
            }
        }
        let gone = source::take_gone();
        let Some(Ok(l)) = self.listings.get(&self.dir) else { return };
        // A read found it gone, and the folder is not being read again already.
        let Some(path) = gone.iter().find(|p| l.files.iter().any(|f| f.path == **p)) else { return };
        if self.relisting.contains(&self.dir) {
            return;
        }
        // A folder of a network share (`on_network_share`, asked when it was opened: asked now, its
        // `canonicalize` would wait on the share that does not answer).
        if let Some(n) = &mut self.network_reread {
            log!("gone or out of reach on a network share: {path:?}");
            if n.soon(Instant::now()) {
                ctx.request_repaint();
            }
            return;
        }
        log!("gone from the device: {path:?}");
        if self.viewed(path) {
            self.close_viewer();
        }
        self.relist(self.dir.clone());
        // On a disk of this computer the folder may be gone with it: said once it is read.
        if self.place_of(&self.dir).is_none() {
            self.gone_waiting.file = Some(path.clone());
            return;
        }
        self.tell_removed(ctx, path);
    }

    /// The file `path` of the open folder was removed by something else: in the status bar for a
    /// while, and in a message to close.
    pub(crate) fn tell_removed(&mut self, ctx: &egui::Context, path: &str) {
        let (line, text) = removed_texts(&self.i18n, path);
        self.status.status_note = Some(line);
        self.status.note_until = Some(ctx.input(|i| i.time) + NOTE_SECS);
        self.tell("file-removed-title", text);
    }

    /// Changes made on the open phone itself (`mtp::take_changes`): the open folder is read again,
    /// as for a local folder (`reread_changed`); a file removed while the viewer shows it closes
    /// the viewer with the message of `notice_gone`. Changes this app made, or already in the
    /// grid, read nothing. Called before `notice_gone`.
    pub(crate) fn phone_events(&mut self, ctx: &egui::Context) {
        let changes = crate::mtp::take_changes();
        let Some(serial) = self.base.strip_prefix("mtp://").map(|s| s.trim_end_matches('/')) else { return };
        let Some(Ok(l)) = self.listings.get(&self.dir) else {
            // Being read, maybe from before the change: read again after it (audit 30/12 N49.d5).
            if changes.iter().any(|(from, _)| from == serial) {
                self.changed_at = Some(ctx.input(|i| i.time) + PHONE_QUIET_SECS);
                ctx.request_repaint();
            }
            return;
        };
        let shown = |p: &str| l.files.iter().any(|f| f.path == p) || l.dirs.iter().any(|d| d == p) || l.trashed.iter().any(|f| f.path == p);
        let mut reread = false;
        for (from, change) in changes {
            match change {
                _ if from != serial => {}
                // Where is not known (`mtp::events`): the open folder is read again.
                crate::mtp::Change::Added => reread = true,
                crate::mtp::Change::Removed(p) if self.viewed(&p) => source::mark_gone(p),
                crate::mtp::Change::Removed(p) | crate::mtp::Change::Updated(p) => reread |= shown(&p),
            }
        }
        // Read once the phone has been quiet for a while, every event starting the wait again: a
        // Xiaomi camera adds the photo, removes it for a few seconds while it finishes it, then
        // writes it again (2026-10-29, POCO X7 Pro); read at once, the grid showed it half done.
        if reread {
            self.changed_at = Some(ctx.input(|i| i.time) + PHONE_QUIET_SECS);
            ctx.request_repaint();
        }
    }

    /// Windows only: a phone call stalled for `mtp::STALL_SECS` (WPD) opens a message
    /// window once, saying what to do; it closes by itself when the phone answers again.
    pub(crate) fn phone_stall(&mut self) {
        if !cfg!(windows) {
            return;
        }
        self.phone_stall_on(crate::mtp::waiting(crate::mtp::STALL_SECS));
    }

    /// `phone_stall` for the call `waiting` for `mtp::STALL_SECS` or more, if any (`mtp::waiting`).
    pub(crate) fn phone_stall_on(&mut self, waiting: Option<(String, u64, String)>) {
        // The phone copying or moving between its storages is busy, not stalled: no "unplug".
        match waiting.filter(|(_, _, what)| what != "copy" && what != "move") {
            Some((name, _, what)) if self.stall_notice.is_none() && self.notice.is_none() => {
                let text = if what == "upload" {
                    self.i18n.t_args("phone-stalled-upload", &[("name", &crate::save_dialogs::md(&name))])
                } else {
                    self.i18n.t("phone-stalled")
                };
                log!("phone stalled: message shown");
                // Shown at once, not behind another window: when the phone answers it closes by
                // itself, and once waiting it would come later, wrong.
                self.notice = Some(crate::save_dialogs::Notice::new(self.i18n.t("phone-stalled-title"), text.clone()));
                self.stall_notice = Some(text);
            }
            Some(_) => {}
            None => {
                // Answering again: our message goes, another one stays.
                if let Some(text) = self.stall_notice.take()
                    && self.notice.as_ref().is_some_and(|n| n.text == text)
                {
                    self.notice = None;
                    // The message that came meanwhile, waiting behind it (audit 27/11 F.5).
                    self.next_waiting();
                }
            }
        }
    }

    /// Phone without storage (locked, charging or not yet in "File transfer") or not found (it
    /// reconnects when switched to "File transfer", or was unplugged): the folder is
    /// read again by itself every `RETRY_SECS`, without F5. Until then the message stays.
    pub(crate) fn retry(&mut self, ctx: &egui::Context) {
        let Some(at) = self.retry_at else { return };
        let now = ctx.input(|i| i.time);
        if now < at {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(at - now));
            return;
        }
        self.retry_at = None;
        if let Some(loader) = &self.loader
            && self.listing_pending.insert(self.dir.clone())
        {
            log!("retry {:?}", self.dir);
            loader.list(self.dir.clone());
        }
    }
}

/// That the file `path` was removed from the device: the line of the status bar, as it is, and the
/// text of the message, with the name in bold (Piero, 28/11).
fn removed_texts(i18n: &crate::i18n::I18n, path: &str) -> (String, String) {
    let name = source::name(path);
    (i18n.t_plain("status-file-removed", &[("name", name)]), i18n.t_args("status-file-removed", &[("name", &crate::save_dialogs::md(name))]))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    /// D19 (16/12): a folder of a share left and entered again while its first watcher still
    /// waited for the share had no watcher once the share answered, until F5 or another folder.
    /// A folder of this computer stands for the share; the test plays the first watcher, still
    /// waiting, then the share answering it.
    #[test]
    fn a_share_entered_again_while_its_watcher_waits_is_watched_once_it_answers() {
        let dir = std::env::temp_dir().join(format!("eyecansee-share-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        // The first watcher of the folder, waiting for the share.
        super::share_waiting().insert(dir.clone(), None);
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watch = super::ShareWatch::new(tx, eframe::egui::Context::default());
        // Entered again (left before: the first watcher's window let it go).
        watch.only(Some(dir.clone()));
        assert!(watch.on());
        // The share answers the first watcher.
        super::share_answered(dir.clone());
        // The new watcher no longer waits once it watches.
        let since = Instant::now();
        while super::share_waiting().contains_key(&dir) && since.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::fs::write(dir.join("new.png"), b"made up for the test").unwrap();
        let changed = rx.recv_timeout(Duration::from_secs(10));
        watch.only(None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(changed, Ok(crate::loader::Msg::Changed)), "no watcher once the share answered");
    }

    /// The file gone from a phone: its name in bold in the message, as it is in the status bar.
    #[test]
    fn removed_name_in_bold_in_the_message_only() {
        let (line, text) = super::removed_texts(&crate::i18n::I18n::new("en"), "DCIM/a_b*.jpg");
        assert_eq!(line, "a_b*.jpg was removed from the device.");
        assert_eq!(text, format!("**{}** was removed from the device.", crate::save_dialogs::md("a_b*.jpg")));
    }

    /// A folder of a network share opened on Windows (`\\?\UNC\server\share\…` once made
    /// canonical) is shown, titled and watched as Windows writes it, `\\server\share\…`: as
    /// `UNC\server\share\…` the title was wrong and the watcher found no such path (log of 9/12).
    #[test]
    fn a_network_share_shown_and_watched_as_windows_writes_it() {
        let base = crate::source::shown_path(r"\\?\UNC\nas\Media\").to_string();
        assert_eq!(base, r"\\nas\Media\");
        let folder = crate::navigation::shown(&base, "Film/Old/");
        assert_eq!(crate::navigation::window_title(None, None, &folder), r"\\nas\Media\Film\Old\ - EyeCanSee");
        let watched = super::watch_path(&base, "Film/Old/");
        assert!(watched.to_string_lossy().starts_with(r"\\nas\Media\"), "{watched:?}");
        #[cfg(windows)]
        assert_eq!(watched, std::path::Path::new(r"\\nas\Media\Film\Old"));
        // A disk of this computer as before.
        assert_eq!(crate::source::shown_path(r"\\?\C:\").to_string(), r"C:\");
        assert_eq!(crate::source::shown_path("/").to_string(), "/");
        assert_eq!(super::watch_path("/", "home/me/"), std::path::Path::new("/home/me"));
    }

    /// A folder of a network drive (`Z:\`, kept on its letter by `source::open`) is watched on
    /// its letter, as File Explorer writes it: Windows takes the letter of a network drive as it
    /// takes its share (`devices::on_network` tells it with `GetDriveTypeW` on the letter).
    #[test]
    fn a_network_drive_watched_on_its_letter() {
        let watched = super::watch_path(r"Z:\", "foto/2026/");
        assert!(watched.to_string_lossy().starts_with(r"Z:\") && !watched.to_string_lossy().contains("UNC"), "{watched:?}");
        #[cfg(windows)]
        assert_eq!(watched, std::path::Path::new(r"Z:\foto\2026"));
    }

    /// TD12B: past the 260 characters of Windows' old limit the watcher gets the form of the path
    /// that has none; up to it, and off Windows, the path as it was. Names made up for the test.
    #[test]
    fn a_path_past_260_characters_for_the_watcher() {
        let long = "a-folder-with-a-long-name\\".repeat(12);
        let past = super::past_limit;
        assert_eq!(past(&format!(r"C:\{long}")), Some(format!(r"\\?\C:\{long}")));
        assert_eq!(past(&format!(r"\\nas-prova\foto\{long}")), Some(format!(r"\\?\UNC\nas-prova\foto\{long}")), "a share");
        // Slashes: Windows does not turn them into backslashes in this form.
        let slashes = long.replace('\\', "/");
        assert_eq!(past(&format!("C:/{slashes}")), Some(format!(r"\\?\C:\{long}")));
        assert_eq!(past(&format!("//nas-prova/foto/{slashes}")), Some(format!(r"\\?\UNC\nas-prova\foto\{long}")));
        for same in [format!(r"\\?\C:\{long}"), format!(r"\\?\UNC\nas-prova\foto\{long}"), format!(r"\\.\X:\{long}"), long.clone(), format!("/{slashes}")] {
            assert_eq!(past(&same), None, "{same}");
        }
        // The limit itself, in the units Windows counts: "è" is one, "😀" two.
        let of = |n: usize| format!(r"C:\{}", "è".repeat(n - 3));
        assert_eq!((past(&of(259)), past(&of(260)).is_some()), (None, true));
        assert!(past(&format!(r"C:\{}", "😀".repeat(129))).is_some(), "261 units");
        // What the watcher gets: short, the path as it was; long, changed on Windows only.
        let short = super::watch_path(r"C:\", "foto/2026/");
        assert_eq!(super::for_watcher(short.clone()), short);
        let whole = super::watch_path(r"C:\", &slashes);
        assert_eq!(super::for_watcher(whole.clone()) == whole, cfg!(not(windows)));
    }

    /// The open folder of a network share read again by itself: at least every 5 s, and ten
    /// times its listing (109 files of a NAS read in 0.78 s: every 7.8 s); while a listing is on
    /// its way, its arrival sets the next one.
    #[test]
    fn a_network_folder_read_again_in_its_time() {
        use super::{NetworkReread, Turn, network_wait};
        let s = Duration::from_secs_f64;
        assert_eq!((network_wait(s(0.1)), network_wait(s(0.78)), network_wait(s(3.0))), (s(5.0), s(7.8), s(30.0)));
        let t0 = Instant::now();
        let mut n = NetworkReread::new(true, t0);
        assert_eq!(n.turn(t0 + s(0.5), true, true), Turn::Arrival, "its first listing on its way");
        n.listed(t0 + s(0.78));
        assert_eq!(n.turn(t0 + s(5.0), false, true), Turn::Wait(s(3.58)));
        assert_eq!(n.turn(t0 + s(8.58), false, true), Turn::Read);
        assert_eq!(n.turn(t0 + s(8.6), true, true), Turn::Arrival, "read again: wait for it");
        n.listed(t0 + s(8.98));
        assert_eq!(n.turn(t0 + s(9.0), false, true), Turn::Wait(s(4.98)), "0.4 s to read: 5 s");
        // F5 meanwhile: its listing sets the time, without changing how long a reading takes.
        assert_eq!(n.turn(t0 + s(10.0), true, true), Turn::Arrival);
        n.listed(t0 + s(10.4));
        assert_eq!(n.turn(t0 + s(10.4), false, true), Turn::Wait(s(5.0)));
        // A folder whose listing is already there: read again in 5 s, with the window in front;
        // behind another, when it comes in front again.
        let mut n = NetworkReread::new(false, t0);
        assert_eq!(n.turn(t0 + s(1.0), false, false), Turn::Behind);
        assert_eq!(n.turn(t0 + s(60.0), false, false), Turn::Behind);
        assert_eq!(n.turn(t0 + s(61.0), false, true), Turn::Read);
    }

    /// A timed reading that did not reach the share, after 20 s: the next one in 5 s, the wait of
    /// the last reading that reached it, not 200 s.
    #[test]
    fn a_reading_that_missed_keeps_its_wait() {
        use super::{NetworkReread, Turn};
        let (s, t0) = (Duration::from_secs_f64, Instant::now());
        let mut n = NetworkReread::new(true, t0);
        n.listed(t0 + s(0.4));
        assert_eq!(n.turn(t0 + s(5.4), false, true), Turn::Read);
        n.missed(t0 + s(25.4));
        assert_eq!(n.turn(t0 + s(26.4), false, true), Turn::Wait(s(4.0)));
    }

    /// A file found gone brings the timed reading forward (Piero, 9/12), not while a listing is on
    /// its way, nor after a reading that did not reach the share: a NAS switched off would be read
    /// again for each thumbnail that fails.
    #[test]
    fn a_file_gone_brings_the_timed_reading_forward() {
        use super::{NetworkReread, Turn};
        let (s, t0) = (Duration::from_secs_f64, Instant::now());
        let mut n = NetworkReread::new(false, t0);
        assert!(n.soon(t0 + s(1.0)));
        assert_eq!(n.turn(t0 + s(1.0), false, true), Turn::Read);
        assert!(!n.soon(t0 + s(1.5)), "brought forward with its reading on its way");
        n.missed(t0 + s(2.0));
        assert!(!n.soon(t0 + s(3.0)), "brought forward after a reading that missed");
        assert_eq!(n.turn(t0 + s(3.0), false, true), Turn::Wait(s(4.0)));
        assert_eq!(n.turn(t0 + s(7.0), false, true), Turn::Read);
        n.listed(t0 + s(7.2));
        assert!(n.soon(t0 + s(8.0)), "the share reached again: brought forward");
        assert_eq!(n.turn(t0 + s(8.0), false, true), Turn::Read);
    }

    /// Check of 9/12 D4: after a short outage, the next reading that reaches the share asks the
    /// failed pictures again also when none missed it: one brought forward by a file found gone,
    /// one whose turn came with the window behind; not one in its plain turn. A file found gone
    /// again within the wait brings the reading forward without asking them again.
    #[test]
    fn failed_pictures_asked_again_after_a_short_outage() {
        use super::{NetworkReread, Turn};
        let (s, t0) = (Duration::from_secs_f64, Instant::now());
        let mut n = NetworkReread::new(true, t0);
        assert!(!n.listed(t0 + s(0.4)), "the first listing");
        assert_eq!(n.turn(t0 + s(5.4), false, true), Turn::Read);
        assert!(!n.listed(t0 + s(5.8)), "a plain turn");
        // A thumbnail found its file gone; the reading brought forward reaches the share.
        assert!(n.soon(t0 + s(6.0)));
        assert_eq!(n.turn(t0 + s(6.0), false, true), Turn::Read);
        assert!(n.listed(t0 + s(6.4)), "brought forward: failed pictures not asked again");
        assert!(n.soon(t0 + s(7.0)), "found gone again: not brought forward");
        assert_eq!(n.turn(t0 + s(7.0), false, true), Turn::Read);
        assert!(!n.listed(t0 + s(7.4)), "asked again twice in a wait");
        assert_eq!(n.turn(t0 + s(12.4), false, true), Turn::Read);
        assert!(!n.listed(t0 + s(12.8)), "a plain turn");
        assert!(n.soon(t0 + s(13.0)), "a wait later: not brought forward");
        assert_eq!(n.turn(t0 + s(13.0), false, true), Turn::Read);
        assert!(n.listed(t0 + s(13.4)), "a wait later: failed pictures not asked again");
        // Its turn come with the window behind.
        assert_eq!(n.turn(t0 + s(14.0), false, false), Turn::Behind);
        assert_eq!(n.turn(t0 + s(30.0), false, false), Turn::Behind);
        assert_eq!(n.turn(t0 + s(31.0), false, true), Turn::Read);
        assert!(n.listed(t0 + s(31.4)), "its turn come behind: failed pictures not asked again");
        // Behind for a moment, before its turn: nothing.
        assert_eq!(n.turn(t0 + s(32.0), false, false), Turn::Behind);
        assert_eq!(n.turn(t0 + s(36.4), false, true), Turn::Read);
        assert!(!n.listed(t0 + s(36.8)), "behind before its turn");
    }

    /// A folder of this run with `files`, open as one of a network share; its watcher off: its
    /// events would read it again when they come, not when a test asks (`watcher_reading`).
    fn network_folder(name: &str, files: &[&str]) -> (crate::audit_family_1::Harness, std::path::PathBuf) {
        super::AS_NETWORK.set(true);
        let dir = crate::audit_family_1::folder(name, files);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.listing_pending.is_empty() && (0..files.len()).all(|i| matches!(app.thumbs.get(&i), Some(Ok(_)))), "listed, with its thumbnails");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        (h, dir)
    }

    /// The timed reading of the open folder, its turn come, asked and back. Looked at in its turn,
    /// not in `listing_pending`: a frame of two passes (egui) reads the listing in the same frame.
    fn timed_reading(h: &mut crate::audit_family_1::Harness) {
        due(h);
        h.until(|app| read_back(app) && app.listing_pending.is_empty(), "the timed reading back");
    }

    /// The timed reading came back: its next turn is set, ahead.
    fn read_back(app: &crate::App) -> bool {
        app.network_reread.as_ref().is_some_and(|n| n.next.is_some_and(|t| t > Instant::now()))
    }

    /// The turn of the timed reading come. After the reading on its way, if any: its arrival
    /// would set the next turn.
    fn due(h: &mut crate::audit_family_1::Harness) {
        h.until(|app| app.listing_pending.is_empty(), "no reading on its way");
        h.app.network_reread = Some(super::NetworkReread::new(false, Instant::now() - Duration::from_secs(10)));
    }

    /// Piero, 9/12 (point 5): a NAS that cannot be reached at the timed reading (on Windows
    /// ERROR_BAD_NETPATH comes as "not found", which our listing reads as an empty folder) left
    /// an empty grid and closed the viewer. The grid and the viewer stay, and it is tried again
    /// at its next turn; F5 shows the folder as it is, as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_not_found_at_its_timed_reading_stays() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_not_found_at_its_timed_reading_stays") {
            return;
        }
        let (mut h, dir) = network_folder("nas-not-found", &["a.png"]);
        h.app.viewing = Some(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        timed_reading(&mut h);
        assert_eq!((h.app.files().len(), h.app.viewing), (1, Some(0)), "the grid or the viewer changed");
        let next = h.app.network_reread.as_mut().map(|n| n.turn(Instant::now(), false, true));
        assert!(matches!(next, Some(super::Turn::Wait(_))), "not tried again at its next turn: {next:?}");
        h.key(eframe::egui::Key::F5);
        h.until(|a| a.files().is_empty() && a.listing_pending.is_empty(), "F5: the folder as it is");
        std::fs::rename(&away, &dir).unwrap();
    }

    /// Check of 9/12 D5: a reading after a paste, a conversion or a deletion (`relist`) of a folder
    /// of a NAS that cannot be reached emptied the grid and closed the viewer: it keeps them, as
    /// the timed reading.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_not_found_after_an_operation_stays() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_not_found_after_an_operation_stays") {
            return;
        }
        let (mut h, dir) = network_folder("nas-op-gone", &["a.png"]);
        h.app.viewing = Some(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        far(&mut h);
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        h.app.relist(h.app.dir.clone());
        h.until(read_again, "the folder read again");
        let kept = (h.app.files().len(), h.app.viewing);
        std::fs::rename(&away, &dir).unwrap();
        assert_eq!(kept, (1, Some(0)), "the grid or the viewer changed");
    }

    /// A NAS that answers with an error at the timed reading (on Linux a cifs mount whose server
    /// is gone): the grid stays, no error in its place; F5 over a timed reading on its way shows
    /// the error, as before.
    #[test]
    #[cfg(unix)]
    fn a_network_folder_failing_at_its_timed_reading_stays() {
        use std::os::unix::fs::PermissionsExt;
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_failing_at_its_timed_reading_stays") {
            return;
        }
        crate::test_skip::as_a_user();
        /// The folder readable again at the end, also after a failure: left without
        /// permissions, the folder of the run could not be deleted.
        struct Unlocked(std::path::PathBuf);
        impl Drop for Unlocked {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let (mut h, dir) = network_folder("nas-failing", &["a.png"]);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        let _unlocked = Unlocked(dir.clone());
        timed_reading(&mut h);
        assert!(matches!(h.app.listings.get(&h.app.dir), Some(Ok(l)) if l.files.len() == 1), "the grid not kept");
        due(&mut h);
        h.frame(Vec::new());
        h.key(eframe::egui::Key::F5);
        h.until(|a| a.listing_pending.is_empty(), "F5 back");
        let shown = h.app.listings.get(&h.app.dir).map(|r| r.as_ref().map(|l| l.files.len()));
        assert!(matches!(shown, Some(Err(_))), "F5: no error shown: {shown:?}");
    }

    /// Check of 9/12 D2: F5 with the NAS gone, its answer after 20 s: the next reading came 200 s
    /// later (ten times the failure), and the share was taken for reached.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_not_reached_at_f5_read_again_in_its_time() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_not_reached_at_f5_read_again_in_its_time") {
            return;
        }
        let (mut h, dir) = network_folder("nas-f5-late", &["a.png"]);
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        h.app.refresh();
        h.app.network_reread.as_mut().expect("a network folder").asked = Some(Instant::now() - Duration::from_secs(20));
        h.until(|a| a.listing_pending.is_empty(), "F5 back");
        let n = h.app.network_reread.as_ref().expect("a network folder");
        let (near, reached) = (n.next.is_some_and(|t| t < Instant::now() + Duration::from_secs(10)), n.reached);
        let shown = h.app.files().len();
        std::fs::rename(&away, &dir).unwrap();
        assert_eq!(shown, 0, "F5: the folder not shown as it is");
        assert!(near && !reached, "next reading near: {near}, the share taken for reached: {reached}");
    }

    /// Piero, 9/12 (point 6): the timed reading only while EyeCanSee's window is in front, so that
    /// a NAS's disks can sleep; the window in front again, its turn come meanwhile, it reads at once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_read_again_only_in_front() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_read_again_only_in_front") {
            return;
        }
        let (mut h, _dir) = network_folder("nas-front", &["a.png"]);
        h.away = true;
        due(&mut h);
        let still_due = |app: &crate::App| app.network_reread.as_ref().is_some_and(|n| n.next.is_some_and(|t| t <= Instant::now()));
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(still_due(&h.app) && h.app.listing_pending.is_empty(), "read again with the window behind another");
        h.away = false;
        h.frame(Vec::new());
        assert!(!still_due(&h.app), "not read at once with the window in front again");
        h.until(|app| read_back(app) && app.listing_pending.is_empty(), "the reading back");
    }

    /// A folder of a NAS really emptied by another computer empties at its timed reading.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_emptied_empties_at_its_timed_reading() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_emptied_empties_at_its_timed_reading") {
            return;
        }
        let (mut h, dir) = network_folder("nas-emptied", &["a.png"]);
        std::fs::remove_file(dir.join("a.png")).unwrap();
        timed_reading(&mut h);
        assert!(h.app.files().is_empty(), "the file removed still in the grid");
    }

    /// The watcher's reading of the open folder (`reread_changed`), its events calmed down, back;
    /// the timed reading an hour away before it (`far`), so that it is the watcher's that comes.
    fn watcher_reading(h: &mut crate::audit_family_1::Harness) {
        far(h);
        h.app.changed_at = Some(0.0);
        h.until(read_again, "the watcher's reading back");
    }

    /// Windows 11, 9/12: a share removed (Remove-SmbShare) told the watcher at once, and its reading,
    /// "not found", emptied the grid of the folder open, which the timed readings then kept
    /// empty. Piero, 9/12: the watcher's reading keeps the grid and the viewer as the timed one,
    /// and it is tried again at the next turn.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_not_found_at_a_watcher_reading_stays() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_not_found_at_a_watcher_reading_stays") {
            return;
        }
        let (mut h, dir) = network_folder("nas-watch-gone", &["a.png"]);
        h.app.viewing = Some(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        watcher_reading(&mut h);
        let kept = (h.app.files().len(), h.app.viewing);
        std::fs::rename(&away, &dir).unwrap();
        assert_eq!(kept, (1, Some(0)), "the grid or the viewer changed");
        assert!(h.app.network_reread.as_ref().is_some_and(|n| !n.reached), "the share taken for reached");
    }

    /// A NAS that answers with an error at the watcher's reading: the grid stays, no error in its
    /// place.
    #[test]
    #[cfg(unix)]
    fn a_network_folder_failing_at_a_watcher_reading_stays() {
        use std::os::unix::fs::PermissionsExt;
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_failing_at_a_watcher_reading_stays") {
            return;
        }
        crate::test_skip::as_a_user();
        /// The folder readable again at the end, also after a failure.
        struct Unlocked(std::path::PathBuf);
        impl Drop for Unlocked {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            }
        }
        let (mut h, dir) = network_folder("nas-watch-failing", &["a.png"]);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        let _unlocked = Unlocked(dir.clone());
        watcher_reading(&mut h);
        assert!(matches!(h.app.listings.get(&h.app.dir), Some(Ok(l)) if l.files.len() == 1), "the grid not kept");
    }

    /// A folder of a NAS really emptied by another computer, the share answering: the watcher's
    /// reading empties the grid, as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_emptied_empties_at_a_watcher_reading() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_emptied_empties_at_a_watcher_reading") {
            return;
        }
        let (mut h, dir) = network_folder("nas-watch-emptied", &["a.png"]);
        std::fs::remove_file(dir.join("a.png")).unwrap();
        watcher_reading(&mut h);
        assert!(h.app.files().is_empty(), "the file removed still in the grid");
    }

    /// Coming back to a folder of a NAS that cannot be reached: the grid read before stays. Only a
    /// subfolder in it: a thumbnail asked again on coming back comes from the cache, or finds its
    /// file gone (`a_file_gone_on_a_network_share_out_of_reach_keeps_grid_and_viewer`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_not_found_on_coming_back_stays() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_not_found_on_coming_back_stays") {
            return;
        }
        super::AS_NETWORK.set(true);
        let sub = crate::audit_family_1::folder("nas-back/sub", &["b.png"]);
        let dir = sub.parent().unwrap().to_path_buf();
        let mut h = crate::audit_family_1::Harness::start(&format!("{}/", dir.display()));
        h.until(|a| a.listing_pending.is_empty() && a.files().is_empty() && matches!(a.listings.get(&a.dir), Some(Ok(l)) if l.dirs.len() == 1), "listed");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        let top = h.app.dir.clone();
        h.app.set_dir(format!("{top}sub/"));
        h.until(|a| a.listing_pending.is_empty() && matches!(a.thumbs.get(&0), Some(Ok(_))), "the subfolder listed, with its thumbnail");
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        h.app.go_up();
        assert!(h.app.listing_pending.contains(&top), "not read again on coming back");
        h.until(|a| a.listing_pending.is_empty(), "the reading of coming back");
        assert!(matches!(h.app.listings.get(&top), Some(Ok(l)) if l.dirs.len() == 1), "the grid read before not kept");
        std::fs::rename(&away, &dir).unwrap();
    }

    /// A folder of a NAS with a subfolder `sub` holding `b.png`, the app open on it, listed.
    fn network_folder_with_sub(name: &str) -> (crate::audit_family_1::Harness, std::path::PathBuf, String) {
        super::AS_NETWORK.set(true);
        let sub = crate::audit_family_1::folder(&format!("{name}/sub"), &["b.png"]);
        let dir = sub.parent().unwrap().to_path_buf();
        let mut h = crate::audit_family_1::Harness::start(&format!("{}/", dir.display()));
        h.until(|a| a.listing_pending.is_empty() && matches!(a.listings.get(&a.dir), Some(Ok(l)) if l.dirs.len() == 1), "listed");
        h.app.watcher = None;
        h.app.share_watch.only(None);
        let top = h.app.dir.clone();
        (h, dir, top)
    }

    /// Check of 9/12 D1 (a): coming back to a folder of a NAS that does not answer while its timed
    /// reading still hangs. The one of coming back waits for it (`relist_again`): the first kept
    /// the grid, the second emptied it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_left_and_back_while_its_reading_hangs_stays() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_left_and_back_while_its_reading_hangs_stays") {
            return;
        }
        let (mut h, dir, top) = network_folder_with_sub("nas-hang");
        far(&mut h);
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        // The timed reading, its answer not taken yet (no frame), as from a NAS that hangs.
        h.app.relist(top.clone());
        h.app.set_dir(format!("{top}sub/"));
        h.app.set_dir(top.clone());
        assert!(h.app.relist_again.contains(&top), "coming back did not wait for the reading on its way");
        h.until(|a| a.listing_pending.is_empty() && a.relist_again.is_empty(), "both readings back");
        let kept = matches!(h.app.listings.get(&top), Some(Ok(l)) if l.dirs.len() == 1);
        std::fs::rename(&away, &dir).unwrap();
        assert!(kept, "the grid read before not kept");
    }

    /// Check of 9/12 D1 (b): a folder of a NAS left while its reading hangs; its answer, "not
    /// found", comes with another folder open, and the folder came back empty.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_left_while_its_reading_hangs_stays() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_left_while_its_reading_hangs_stays") {
            return;
        }
        let (mut h, dir, top) = network_folder_with_sub("nas-left");
        let sub = format!("{top}sub/");
        h.app.set_dir(sub.clone());
        h.until(|a| a.listing_pending.is_empty() && matches!(a.listings.get(&sub), Some(Ok(l)) if l.files.len() == 1), "the subfolder listed");
        far(&mut h);
        let away = dir.join("sub.away");
        std::fs::rename(dir.join("sub"), &away).unwrap();
        // Its timed reading, its answer not taken yet (no frame), as from a NAS that hangs.
        h.app.relist(sub.clone());
        h.app.go_up();
        h.until(|a| a.listing_pending.is_empty(), "the readings back");
        let kept = matches!(h.app.listings.get(&sub), Some(Ok(l)) if l.files.len() == 1);
        std::fs::rename(&away, dir.join("sub")).unwrap();
        assert!(kept, "the listing of the folder left not kept");
    }

    /// Check of 9/12 D1-D2 with the opening away from the window (audit of 9/12, item 1): a folder
    /// of a share that opens late, once it answers, has its first listing taken as the open
    /// network folder's: its timed reading set from it, and the folder known as one of a share,
    /// so that left while a reading hangs it keeps its listing (`network_listed`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_network_folder_opened_late_is_known_at_its_first_listing() {
        if crate::audit_family_1::own_folder("watch::tests::a_network_folder_opened_late_is_known_at_its_first_listing") {
            return;
        }
        let (mut h, _dir) = network_folder("nas-late-a", &["a.png"]);
        let b = crate::audit_family_1::folder("nas-late-b", &["b.png"]);
        let held = crate::opening::hold_openings();
        let ctx = h.ctx.clone();
        h.app.open_source(&ctx, &format!("{}/", b.display()));
        assert!(h.app.opening(), "the opening did not wait");
        drop(held);
        h.until(|a| !a.opening() && a.listing_pending.is_empty() && a.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the share opened and listed");
        let at = format!("{}{}", h.app.base, h.app.dir);
        let n = h.app.network_reread.as_ref().expect("no timed reading");
        assert!(n.asked.is_none() && n.next.is_some() && n.reached, "the first listing not taken by the timed reading: {n:?}");
        assert!(h.app.network_folders.known(&at), "the folder opened late not known as one of a share");
    }

    /// The timed reading set an hour away: a reading that comes back sets it near (`read_again`).
    fn far(h: &mut crate::audit_family_1::Harness) {
        h.until(|app| app.listing_pending.is_empty(), "no reading on its way");
        h.app.network_reread = Some(super::NetworkReread::new(false, Instant::now() + Duration::from_secs(3600)));
    }

    /// A reading of the folder came back after `far`.
    fn read_again(app: &crate::App) -> bool {
        app.listing_pending.is_empty() && app.network_reread.as_ref().is_some_and(|n| n.next.is_some_and(|t| t < Instant::now() + Duration::from_secs(600)))
    }

    /// Piero, 9/12: a thumbnail or the viewer's image of a NAS that does not answer finds its file
    /// "not found": the folder is read again as at the timed reading, which keeps grid and viewer
    /// when it does not reach the share, without «… was removed» (it emptied the grid and closed
    /// the viewer).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_file_gone_on_a_network_share_out_of_reach_keeps_grid_and_viewer() {
        if crate::audit_family_1::own_folder("watch::tests::a_file_gone_on_a_network_share_out_of_reach_keeps_grid_and_viewer") {
            return;
        }
        let (mut h, dir) = network_folder("nas-gone-away", &["a.png", "b.png"]);
        h.app.viewing = Some(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        far(&mut h);
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        crate::source::mark_gone(h.app.files()[0].path.clone());
        h.until(read_again, "the folder read again");
        assert_eq!((h.app.files().len(), h.app.viewing), (2, Some(0)), "the grid or the viewer changed");
        assert!(h.app.notice.is_none() && h.app.status.status_note.is_none(), "a message: {:?}", h.app.notice.as_ref().map(|n| &n.text));
        std::fs::rename(&away, &dir).unwrap();
    }

    /// The NAS answers and the file is really gone: the grid drops it, the viewer goes to the file
    /// that took its place, as at the timed reading, without a message.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_file_gone_on_a_network_share_that_answers_leaves_the_grid() {
        if crate::audit_family_1::own_folder("watch::tests::a_file_gone_on_a_network_share_that_answers_leaves_the_grid") {
            return;
        }
        let (mut h, dir) = network_folder("nas-gone-really", &["a.png", "b.png"]);
        h.app.viewing = Some(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        far(&mut h);
        std::fs::remove_file(dir.join("a.png")).unwrap();
        crate::source::mark_gone(h.app.files()[0].path.clone());
        h.until(read_again, "the folder read again");
        assert_eq!((h.app.files().len(), h.app.viewing), (1, Some(0)), "the file gone still in the grid, or the viewer closed");
        assert!(h.app.notice.is_none() && h.app.status.status_note.is_none(), "a message: {:?}", h.app.notice.as_ref().map(|n| &n.text));
    }

    /// The turn of the timed reading come, keeping what it knows (`due` starts it anew).
    #[cfg(unix)]
    fn due_keeping(h: &mut crate::audit_family_1::Harness) {
        h.until(|app| app.listing_pending.is_empty(), "no reading on its way");
        h.app.network_reread.as_mut().expect("a network folder").next = Some(Instant::now() - Duration::from_secs(10));
        h.until(|app| read_back(app) && app.listing_pending.is_empty(), "the timed reading back");
    }

    /// Piero, 9/12: a thumbnail and the viewer's image that failed while the NAS did not answer
    /// are asked again by themselves when a reading reaches it again; they stayed failed until F5.
    /// The file unreadable stands for the NAS gone: its thumbnail never made, nothing in the cache.
    #[test]
    #[cfg(unix)]
    fn failed_pictures_asked_again_when_the_nas_answers_again() {
        use std::os::unix::fs::PermissionsExt;
        if crate::audit_family_1::own_folder("watch::tests::failed_pictures_asked_again_when_the_nas_answers_again") {
            return;
        }
        crate::test_skip::as_a_user();
        /// The file readable again at the end, also after a failure.
        struct Unlocked(std::path::PathBuf);
        impl Drop for Unlocked {
            fn drop(&mut self) {
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o644));
            }
        }
        let (mut h, dir) = network_folder("nas-again", &["a.png"]);
        let b = dir.join("b.png");
        std::fs::copy(dir.join("a.png"), &b).unwrap();
        std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o000)).unwrap();
        let _unlocked = Unlocked(b.clone());
        timed_reading(&mut h);
        h.until(|a| a.files().len() == 2 && matches!(a.thumbs.get(&1), Some(Err(_))), "b.png listed, its thumbnail failed");
        h.app.viewing = Some(1);
        h.until(|a| matches!(a.full.get(&1), Some(Err(_))), "b.png failed in the viewer");
        // The NAS gone at the timed reading, back at the next one.
        let away = dir.with_extension("away");
        std::fs::rename(&dir, &away).unwrap();
        due_keeping(&mut h);
        assert!(h.app.network_reread.as_ref().is_some_and(|n| !n.reached) && h.app.files().len() == 2, "the share reached, or the grid not kept");
        std::fs::rename(&away, &dir).unwrap();
        std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o644)).unwrap();
        due_keeping(&mut h);
        h.until(|a| matches!(a.full.get(&1), Some(Ok(_))), "the picture asked again");
        // The grid asks for its thumbnails when it is drawn, not under the viewer.
        h.app.close_viewer();
        h.until(|a| matches!(a.thumbs.get(&1), Some(Ok(_))), "the thumbnail asked again");
    }

    /// A file gone from a folder of this computer: as before, the viewer closes and a message says so.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_file_gone_on_this_computer_is_told() {
        if crate::audit_family_1::own_folder("watch::tests::a_file_gone_on_this_computer_is_told") {
            return;
        }
        let dir = crate::audit_family_1::folder("gone-here", &["a.png", "b.png"]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|a| a.listing_pending.is_empty() && a.files().len() == 2, "listed");
        // Its events would read the folder again before the read that finds the file gone.
        h.app.watcher = None;
        h.app.viewing = Some(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        std::fs::remove_file(dir.join("a.png")).unwrap();
        crate::source::mark_gone(h.app.files()[0].path.clone());
        h.until(|a| a.notice.is_some() && a.listing_pending.is_empty() && a.files().len() == 1, "the file gone told");
        assert_eq!(h.app.viewing, None, "the viewer still open");
    }

    #[test]
    fn shown() {
        let dir = std::env::temp_dir().join(format!("eyecansee-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("registro.log"), "x").unwrap();
        std::fs::write(dir.join("a.jpg"), "x").unwrap();
        assert!(!super::shown(&dir.join("registro.log")), "a file not shown");
        assert!(super::shown(&dir.join("a.jpg")), "an image");
        assert!(super::shown(&dir), "a folder");
        assert!(super::shown(&dir.join("gone")), "something removed");
        let writing = crate::batch::Writing::start(dir.join("a.jpg"));
        assert!(!super::shown(&dir.join("a.jpg")), "an image a conversion is writing");
        drop(writing);
        assert!(super::shown(&dir.join("a.jpg")), "closed again");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #207: a subfolder of the folder open deleted by another program (with a file in it, as
    /// from a terminal) is told by the watcher, so the grid is read again. On Linux it is; on
    /// Windows (ReadDirectoryChangesW) the grid of a test copy kept it: this test tells which
    /// part fails there.
    #[test]
    fn subfolder_deleted_told() {
        use notify::Watcher;
        let dir = std::env::temp_dir().join(format!("eyecansee-watch-sub-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("a.jpg"), "x").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = super::folder_watcher(tx, eframe::egui::Context::default()).unwrap();
        watcher.watch(&dir, notify::RecursiveMode::NonRecursive).unwrap();
        std::fs::remove_dir_all(dir.join("sub")).unwrap();
        let told = rx.recv_timeout(std::time::Duration::from_secs(10));
        assert!(matches!(told, Ok(crate::loader::Msg::Changed)), "the subfolder deleted not told");
        drop(watcher);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 27/11 T.4 (Windows, #353): a call stalled while the phone moves a file inside one
    /// storage (into its trash, the way it deletes) is WPD's stall, and its message comes; only
    /// the move to the other storage, which the phone takes minutes over, is busy, not stalled.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_stalled_move_inside_a_storage_is_told() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("watch::tests::a_stalled_move_inside_a_storage_is_told") {
            return;
        }
        let mut h = Harness::new(&folder("stall-move", &["a.png"]));
        let stalled = |across| Some(("a.jpg".to_string(), 20, super::move_call(across).to_string()));
        h.app.phone_stall_on(stalled(true));
        assert!(h.app.notice.is_none(), "a move to the other storage taken for a stall");
        h.app.phone_stall_on(stalled(false));
        assert!(h.app.stall_notice.is_some() && h.app.notice.is_some(), "a move inside a storage stalled: no message");
    }

    /// TD12B: a folder whose path is longer than the 260 characters of Windows' old limit, open in
    /// the grid: a picture another program puts there comes in by itself, one it deletes goes.
    /// First, printed only, the watcher alone on the path in the form the app gives it
    /// (`watch_path`) and in the one that has no limit (`\\?\`), to tell which part fails.
    #[test]
    #[ignore = "for Windows, whose paths had a limit of 260 characters (TD12B)"]
    fn a_folder_past_260_characters_updates_live() {
        use crate::audit_family_1::{Harness, folder, own_folder_phases};
        use notify::Watcher;
        // In phases: their output is shown also when they pass.
        if own_folder_phases("watch::tests::a_folder_past_260_characters_updates_live", &[("EYECANSEE_LOG", std::ffi::OsStr::new("1"))], &["alone", "grid"]) {
            return;
        }
        // Names made up for the test.
        let top = folder(&format!("long-{}", crate::audit_family_1::phase()), &["a.png"]);
        let dir = (0..6).fold(top.clone(), |d, i| d.join(format!("{i}-a-folder-with-a-long-name-to-pass-the-old-limit")));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(top.join("a.png"), dir.join("a.png")).unwrap();
        let long = dir.as_os_str().len();
        assert!(long > 260, "{long} characters");

        if crate::audit_family_1::phase() == "alone" {
            for (form, path) in [("as the app gives it", dir.clone()), ("canonical", dir.canonicalize().unwrap())] {
                let (tx, rx) = std::sync::mpsc::channel();
                let mut watcher = super::folder_watcher(tx, eframe::egui::Context::default()).unwrap();
                let watching = watcher.watch(&path, notify::RecursiveMode::NonRecursive);
                std::fs::copy(top.join("a.png"), dir.join("c.png")).unwrap();
                let told = matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(crate::loader::Msg::Changed));
                std::fs::remove_file(dir.join("c.png")).unwrap();
                println!("TD12B: {long} characters, the path {form}: watch {watching:?}, a new file told: {told}");
            }
            return;
        }

        let mut h = Harness::new(&dir);
        let watched = h.app.watched.as_ref().map(|w| w.path.clone());
        assert!(watched.as_ref().is_some_and(|w| w.as_os_str().len() > 260), "the folder open is another one: {watched:?}");
        // At rest: nothing on its way that would read the folder again without the watcher.
        let rest = |h: &mut Harness, n: usize| {
            h.until(|a| a.files().len() == n && (0..n).all(|i| a.thumbs.contains_key(&i)) && a.listing_pending.is_empty() && a.changed_at.is_none(), "the grid at rest");
            // Past the 0.3 s of `changed_at`, for an event told late.
            for _ in 0..30 {
                h.frame(Vec::new());
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(h.app.listing_pending.is_empty() && h.app.changed_at.is_none(), "the folder read again with nothing changed");
        };
        rest(&mut h, 1);
        std::fs::copy(top.join("a.png"), dir.join("b.png")).unwrap();
        h.until(|a| a.files().len() == 2, "the new file in the grid by itself");
        println!("TD12B: {long} characters, the new file came by itself");
        rest(&mut h, 2);
        std::fs::remove_file(dir.join("b.png")).unwrap();
        h.until(|a| a.files().len() == 1, "the deleted file gone from the grid by itself");
        println!("TD12B: {long} characters, the deleted file went by itself");
    }

    /// Audit 30/12 N49.d5: a photo taken on the phone while its folder is still being read may not be in the listing
    /// that comes: the folder is read again after it, and the photo shows. Not for another phone. Made-up serials.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_photo_taken_while_its_folder_is_read_is_not_lost() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("watch::tests::a_photo_taken_while_its_folder_is_read_is_not_lost") {
            return;
        }
        let on_disk = folder("phone-reading", &["a.png"]);
        let mut h = Harness::new(&on_disk);
        h.until(|a| a.files().len() == 1 && a.listing_pending.is_empty(), "the folder read");
        (h.app.watcher, h.app.changed_at) = (None, None);
        let base = std::mem::replace(&mut h.app.base, "mtp://made-up/".into());
        // Read before the photo, and still on its way.
        let dir = h.app.dir.clone();
        let read_before = h.app.listings.remove(&dir).unwrap();
        h.app.listing_pending.insert(dir.clone());
        for (serial, again) in [("another-made-up", false), ("made-up", true)] {
            crate::mtp::pretend_change(serial, crate::mtp::Change::Added);
            let ctx = h.ctx.clone();
            h.app.phone_events(&ctx);
            assert_eq!(h.app.changed_at.is_some(), again, "{serial}");
        }
        // The folder of the test is on this computer: its place is back, to be read again there.
        h.app.base = base;
        std::fs::copy(on_disk.join("a.png"), on_disk.join("b.png")).unwrap();
        h.app.changed_at = Some(0.0);
        h.frame(Vec::new());
        assert!(h.app.changed_at.is_some(), "the change dropped with a listing on its way");
        h.app.listing_pending.remove(&dir);
        h.app.listings.insert(dir, read_before);
        h.until(|a| a.files().len() == 2, "the photo in the grid, from a second reading");
    }
}
