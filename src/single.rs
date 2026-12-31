//! One EyeCanSee at a time: a phone can be held by one program only, so a second window could
//! not reach it. The first instance listens on a local socket (Linux: abstract Unix socket,
//! Windows: named pipe) from the start of `main`, before its window is made, so starts close
//! together find it (one process per file chosen in a file manager); a later one hands it the
//! address to open and exits once the window of that copy has taken it (#192). A copy whose
//! window does not take it in time does not count: the new start opens its own window.
//! `EYECANSEE_MULTI=1` turns this off for one process (see `multi`).
//!
//! The exchange: the start sends the address and a line end; the copy answers `wait` while its
//! window is not made yet (then the start waits longer), then `ok` once the window took it, `no`
//! if it did not in time, `again` if the copy is closing (the start tries again for a second or
//! so), `full` if it serves `AT_ONCE` starts already (the start tries again for as long as after
//! `wait`), `own` if the window has the editor or Save as open (#130): the start opens the file in
//! a window of its own, next to it. The connection ending without an `ok` is never "taken" (D348):
//! that copy is gone, and the start becomes the copy, or opens its own window.
//!
//! Other versions: a copy of 0.77.0 or before closes without a word once it read the address, and
//! opens it too. One of 0.78.0 or 0.79.0 says `again` also when it is full; a start of those takes
//! `full` for `again`, and one of 0.78.0 also `own`: after its tries it opens its own window.
//!
//! Linux: after the address the start sends a second line, `activation <token>`, with the token the
//! program that started it gave (`XDG_ACTIVATION_TOKEN`, empty if none): on Wayland the copy's
//! window comes to the front only with it (#368, `window_front.rs`). A copy of 0.78.0 or before
//! reads the first line only; a start of 0.78.0 or before sends no second line, and the copy waits
//! `NEXT` for it. Windows: the address alone, as before (named pipes have no time limits).
//!
//! Who is on the other side: the name can be made first by someone else, and a start then talks to
//! it. Both sides check that the other runs as this user, and nothing is sent or taken otherwise
//! (`same_user_as_me`): Linux by the user ID of the socket's peer; Windows, where the named pipes
//! of every user of the computer share one space, by the user SID of the other process, and the
//! pipe is made open to its user only (S.6). A start that finds another user's name opens its own
//! window (`Handover::Foreign`). Not told apart on Linux: a program of the same user, also one in a
//! sandbox that shares the network (the abstract name is in the network namespace).

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::Context;
#[cfg(unix)]
use interprocess::local_socket::ListenerNonblockingMode;
use interprocess::local_socket::{GenericNamespaced, Listener, ListenerOptions, Name, Stream, prelude::*};

use crate::App;
use crate::loader::Msg;

mod route;

/// The longest address read: a connection that sends more is dropped (audit 1.10).
const LONGEST: u64 = 64 * 1024;
/// A connection that sends nothing is dropped after this. Named pipes have no time limits: there
/// it only keeps its own thread until the other side closes it.
#[cfg(not(test))]
const READ: Duration = Duration::from_secs(2);
#[cfg(test)]
const READ: Duration = tests::TIMES.answer;
/// Linux: how long the copy waits for the line of the token once it has the address. A start
/// writes both at once, so they arrive together; one of 0.78.0 or before sends no token, and
/// waits for its answer meanwhile (`TIMES`).
#[cfg(unix)]
const NEXT: Duration = Duration::from_millis(300);
/// The line of the token begins with this word and a space.
#[cfg(unix)]
const ACTIVATION: &str = "activation";
/// The longest token taken: compositors give a few dozen characters. winit writes it to an X server in
/// one property of 4096 bytes at most, or it panics (audit 30/12, N31.3).
const TOKEN_LONGEST: usize = 1024;
/// Connections served at once; more are told `full`.
const AT_ONCE: usize = 64;
/// Hand-over and listening tried in turn: the name can be taken between the two, or a copy
/// closing lets it go.
const ATTEMPTS: usize = 10;
/// Before trying again after `again`.
const PAUSE: Duration = Duration::from_millis(100);
/// Between two rounds on a name taken that nobody listens on yet.
const SOON: Duration = Duration::from_millis(10);
/// How long the copy waits for its window less than the start waits for the answer, so its `no`
/// arrives in time.
const MARGIN: Duration = Duration::from_millis(500);
/// How long the copy waits for the first answer and the ack of the window (`answer`), and for
/// the ack once it said `wait` (`starting`); Linux: how long a start waits for a name taken that
/// nobody listens on yet (`bound`).
#[derive(Clone, Copy)]
struct Times {
    answer: Duration,
    starting: Duration,
    bound: Duration,
}

/// D2 (#192): 2-3 s for a copy running. 10 s for one still making its window: some 25 times what
/// was measured on Windows (Windows 11, 4/12/2026, DC6: the first start after
/// installing, not after a restart of the PC). A second copy started 0.4 s after the first handed
/// its address over and exited in 0.15 s; the first took the address 0.38 s after its own start.
/// `bound`: a copy listens right after taking the name; another user's program may keep it for good.
const TIMES: Times = Times { answer: Duration::from_secs(3), starting: Duration::from_secs(10), bound: Duration::from_millis(500) };

const WAIT: &str = "wait";
const OK: &str = "ok";
const NO: &str = "no";
const AGAIN: &str = "again";
const FULL: &str = "full";
const OWN: &str = "own";

/// One name per user: abstract sockets and named pipes are visible to every user of the computer.
/// `socket`: `socket()`, or a name of a test's own.
fn ns_name(socket: &str) -> Option<Name<'static>> {
    socket.to_owned().to_ns_name::<GenericNamespaced>().ok()
}

/// "eyecansee-<user>.sock" (the test copy's has its own name: `test_copy::NAME`).
pub(crate) fn socket() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    format!("{}-{user}.sock", crate::test_copy::NAME)
}

/// `EYECANSEE_MULTI=1` (any value but empty or `0`): this process runs on its own, for tests that
/// need several windows at once. It neither hands its address to a running EyeCanSee nor listens,
/// so a normal one started later does not hand its address to it either; at start it leaves the
/// video copies in the temporary folder alone (another instance may be playing them).
/// Give each such instance its own settings and cache: Linux `XDG_CONFIG_HOME` and
/// `XDG_CACHE_HOME`, Windows `APPDATA` and `LOCALAPPDATA` (there the downloaded components and the
/// kept edits move with it), and its own `EYECANSEE_LOG` file. Otherwise settings.json and
/// servers.json are rewritten whole by whichever closes or saves last; thumbs.db can be shared
/// (SQLite WAL, 5 s busy timeout). A phone is held by one program only, whichever instance opens it.
pub fn multi() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| on(std::env::var_os("EYECANSEE_MULTI").as_deref()))
}

fn on(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// What `start` found.
pub enum Start {
    /// A copy running took the address: this one exits.
    HandedOver,
    /// This is the copy: the later starts hand their addresses to it.
    Listening(Inbox),
    /// Neither (`EYECANSEE_MULTI`, a screenshot, a name that could not be made): a window of its own.
    Alone,
    /// A window of its own next to a copy that holds the name but did not take the address in
    /// time, or is another user's, or said to open it in a window of its own (#130), or started
    /// by File > New window: that copy may be using its files.
    NextTo,
}

/// At the start of `main`: hands `address` ("" = none: just come forward) to a copy running, or
/// becomes the copy, before the window is made. The activation token is handed over with it, and
/// left in the environment: a start that opens its own window uses it there (egui-winit).
pub fn start(address: &str) -> Start {
    if multi() {
        log!("single instance: off (EYECANSEE_MULTI)");
        return Start::Alone;
    }
    if crate::new_window::asked() {
        log!("single instance: a new window (File > New window)");
        return Start::NextTo;
    }
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok().filter(|t| token_ok(t));
    log!("single instance: activation token {}", if token.is_some() { "given" } else { "not given" });
    start_in(route::dir().as_deref(), &socket(), address, token.as_deref(), TIMES)
}

/// `start` with the list of the windows in `dir` (none: no list) and the first window's name `socket`.
fn start_in(dir: Option<&std::path::Path>, socket: &str, address: &str, token: Option<&str>, times: Times) -> Start {
    // To the window used last that is not editing (#130); an address with a line end travels to
    // none (`start_within`).
    if let Some(dir) = dir.filter(|_| !address.contains(['\n', '\r'])) {
        match route::route_in(dir, socket, address, token, times) {
            route::Routed::Taken => return Start::HandedOver,
            route::Routed::AllEditing | route::Routed::Stuck => return Start::NextTo,
            route::Routed::Nobody => {}
        }
    }
    start_within(socket, address, token, times)
}

/// `start` on `socket`. Two starts at once both find nobody: one makes the name, the other finds
/// it taken and hands its address over to it (audit 1.10).
#[cfg(test)]
fn start_on(socket: &str, address: &str, token: Option<&str>) -> Start {
    start_within(socket, address, token, tests::TIMES)
}

fn start_within(socket: &str, address: &str, token: Option<&str>, times: Times) -> Start {
    // An address travels as one line: one with a line end in it (a name on Linux) would arrive
    // cut. Its own window, which is the copy if nobody else is.
    if address.contains(['\n', '\r']) {
        log!("single instance: an address with a line end, not handed over");
        return listen_within(socket, times).map_or(Start::NextTo, Start::Listening);
    }
    start_by(socket, address, token, times, || listen_within(socket, times))
}

/// The rounds of `start_within`: the address handed over, or else the name made by `listen` (a
/// test's own, to see each round).
fn start_by(socket: &str, address: &str, token: Option<&str>, times: Times, mut listen: impl FnMut() -> std::io::Result<Inbox>) -> Start {
    // Since when the name is seen taken with nobody listening on it.
    let mut held: Option<Instant> = None;
    // Since when the copy serves all the starts it can.
    let mut full: Option<Instant> = None;
    let mut attempt = 1;
    while attempt <= ATTEMPTS {
        let handover = hand_over_within(socket, address, token, times);
        match handover {
            Handover::Done => return Start::HandedOver,
            Handover::Silent | Handover::Foreign | Handover::Own => return Start::NextTo,
            Handover::Again | Handover::Full | Handover::Gone => std::thread::sleep(PAUSE),
            Handover::Nobody => {}
        }
        match listen() {
            Ok(inbox) => return Start::Listening(inbox),
            // Still running: a copy of 0.77.0 or before, which has the address. Not given it again.
            Err(_) if handover == Handover::Gone => return Start::NextTo,
            // Linux: another start took the name (`bind`) and does not listen on it yet (`listen`).
            // Not counted, for `Times::bound`; the first time tried again at once.
            Err(e) if handover == Handover::Nobody && e.kind() == std::io::ErrorKind::AddrInUse && held.is_none_or(|h| h.elapsed() < times.bound) => {
                if held.is_some() {
                    std::thread::sleep(SOON);
                }
                held.get_or_insert_with(Instant::now);
            }
            // Not counted either, for as long as a copy has to make its window.
            Err(_) if handover == Handover::Full && full.get_or_insert_with(Instant::now).elapsed() < times.starting => {}
            Err(e) => {
                log!("single instance: {e} (attempt {attempt})");
                attempt += 1;
            }
        }
    }
    Start::NextTo
}

/// How a hand-over went.
#[derive(Debug, PartialEq)]
enum Handover {
    Done,
    /// Nobody listens: this start may become the copy.
    Nobody,
    /// The copy is closing, or was gone after its `wait`: try again.
    Again,
    /// The copy serves `AT_ONCE` starts already: try again, for longer.
    Full,
    /// The connection ended without a word: the copy is gone, or is one of 0.77.0 or before (D348).
    Gone,
    /// No answer in time (#192): the window of that copy does not work.
    Silent,
    /// The name is another user's, or its user could not be read: nothing is sent to it.
    Foreign,
    /// The window has the editor or Save as open: the address goes to a window of this start's
    /// own (#130).
    Own,
}

/// What the thread of `deliver` says.
enum Step {
    /// The copy is making its window: the start waits `Times::starting`.
    Wait,
    End(Handover),
}

/// `address` given to the copy listening on `socket` (#192).
#[cfg(test)]
fn hand_over_to(socket: &str, address: &str) -> Handover {
    hand_over_within(socket, address, None, tests::TIMES)
}

/// The whole exchange in a thread of its own, so connecting (on Windows with no time limit),
/// writing and reading never hold the start longer than `times`. Late, the thread sends nothing
/// more: this start has opened its own window.
fn hand_over_within(socket: &str, address: &str, token: Option<&str>, times: Times) -> Handover {
    #[cfg(test)]
    tests::HANDED.set(tests::HANDED.get() + 1);
    let (tx, rx) = mpsc::channel();
    let late = Arc::new(AtomicBool::new(false));
    let (socket, message, gave_up) = (socket.to_owned(), message(address, token), Arc::clone(&late));
    crate::logging::spawn_named("single-hand-over", move || deliver(&socket, &message, &gave_up, &tx));
    let (mut until, mut waited) = (Instant::now() + times.answer, false);
    loop {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            // Only the first `wait` gives the copy `starting`: a copy says it once, and one that
            // says it again and again must not hold this start for ever (audit A.1).
            Ok(Step::Wait) if !waited => (until, waited) = (Instant::now() + times.starting, true),
            Ok(Step::Wait) => {}
            Ok(Step::End(handover)) => return handover,
            Err(_) => {
                late.store(true, Ordering::SeqCst);
                log!("single instance: no answer in time");
                return Handover::Silent;
            }
        }
    }
}

/// What a start writes, at once: the address and, on Linux, the line of the token.
fn message(address: &str, token: Option<&str>) -> String {
    #[cfg(unix)]
    let message = format!("{address}\n{ACTIVATION} {}\n", token.unwrap_or_default());
    #[cfg(windows)]
    let message = {
        let _ = token;
        format!("{address}\n")
    };
    message
}

/// A token as compositors give it: not empty, not too long, no line ends or other control
/// characters (it travels as a line).
fn token_ok(token: &str) -> bool {
    !token.is_empty() && token.len() <= TOKEN_LONGEST && !token.chars().any(char::is_control)
}

fn deliver(socket: &str, message: &str, late: &AtomicBool, tx: &Sender<Step>) {
    let end = |handover| drop(tx.send(Step::End(handover)));
    let Some(Ok(conn)) = ns_name(socket).map(Stream::connect) else { return end(Handover::Nobody) };
    if !same_user_as_me(&conn) {
        log!("single instance: {socket} is another user's");
        return end(Handover::Foreign);
    }
    if late.load(Ordering::SeqCst) {
        return;
    }
    end(exchange(&conn, message, tx));
}

/// The message written on `conn`, and the answer. Also when it cannot be written: a copy that is
/// full or closing answers at once and closes, maybe before the start writes.
fn exchange(mut conn: &Stream, message: &str, tx: &Sender<Step>) -> Handover {
    let sent = conn.write_all(message.as_bytes()).is_ok();
    let mut waiting = false;
    for line in BufReader::new(conn.take(LONGEST)).lines() {
        match line.as_deref() {
            Ok(WAIT) => {
                waiting = true;
                drop(tx.send(Step::Wait));
            }
            Ok(OK) => return Handover::Done,
            Ok(NO) => return Handover::Silent,
            Ok(OWN) => {
                log!("single instance: the window is editing, a window of its own");
                return Handover::Own;
            }
            Ok(FULL) => return Handover::Full,
            // `again`, or the connection broken.
            _ => return Handover::Again,
        }
    }
    // Ended without an answer: nobody said that the window took it.
    log!("single instance: the connection ended without an answer");
    if waiting || !sent { Handover::Again } else { Handover::Gone }
}

/// An address handed over, with the activation token of its start, and where the window says
/// whether it took it (`true`) or the start opens it in a window of its own (`false`, #130).
struct Handed {
    address: String,
    token: Option<String>,
    taken: SyncSender<bool>,
}

/// What the listening threads and the window share.
struct Shared {
    /// The window, once made: woken when an address arrives.
    ctx: OnceLock<Context>,
    /// The window has taken the addresses once (`Inbox::take`): no more `wait` (D9).
    running: AtomicBool,
    /// Closing (`Inbox` dropped): the listening stops.
    closing: AtomicBool,
    busy: AtomicUsize,
    times: Times,
}

/// This copy listens: the addresses handed over wait here, each start with its connection open,
/// until the window takes them (`App::answer_handed`), also those that came before it was made.
/// Dropped, it stops listening first, so a copy still closing does not catch the next starts.
pub struct Inbox {
    rx: Receiver<Handed>,
    shared: Arc<Shared>,
    socket: String,
    /// The listening thread let the name go.
    stopped: Receiver<()>,
}

impl Inbox {
    /// The addresses waiting, with their tokens, each said taken to its start; those whose start
    /// no longer waits are left (it opened its own window). `editing` (the editor or Save as
    /// open): each start with an address told to open it in a window of its own (#130); one with
    /// none (just come forward) is taken.
    fn take(&self, editing: bool) -> Vec<(String, Option<String>)> {
        self.shared.running.store(true, Ordering::SeqCst);
        let told = |h: &Handed| {
            let here = here(editing, &h.address);
            h.taken.send(here).is_ok() && here
        };
        self.rx.try_iter().filter(told).map(|h| (h.address, h.token)).collect()
    }
}

/// Whether the window takes `address` (#130): not while editing, when it opens in a new window.
fn here(editing: bool, address: &str) -> bool {
    !editing || address.is_empty()
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.shared.closing.store(true, Ordering::SeqCst);
        // `accept` is waiting: a connection of its own wakes it.
        let socket = self.socket.clone();
        crate::logging::spawn_named("single-stop", move || drop(ns_name(&socket).map(Stream::connect)));
        if self.stopped.recv_timeout(Duration::from_secs(1)).is_err() {
            log!("single instance: still listening after 1 s");
        }
    }
}

/// Listens on `socket`; `Err` when the name is taken (or cannot be made).
#[cfg(test)]
fn listen_on(socket: &str) -> std::io::Result<Inbox> {
    listen_within(socket, tests::TIMES)
}

fn listen_within(socket: &str, times: Times) -> std::io::Result<Inbox> {
    let name = ns_name(socket).ok_or_else(|| std::io::Error::other("no name"))?;
    let listener = listen_options(name).create_sync()?;
    let (tx, rx) = mpsc::channel();
    let (stop, stopped) = mpsc::channel();
    let shared = Arc::new(Shared { ctx: OnceLock::new(), running: AtomicBool::new(false), closing: AtomicBool::new(false), busy: AtomicUsize::new(0), times });
    let both = Arc::clone(&shared);
    crate::logging::spawn_named("single-listen", move || {
        accept_all(&listener, &tx, &both);
        drop(listener);
        let _ = stop.send(());
    });
    Ok(Inbox { rx, shared, socket: socket.to_owned(), stopped })
}

/// The listening of `listen_within`.
#[cfg(not(windows))]
fn listen_options(name: Name<'_>) -> ListenerOptions<'_> {
    ListenerOptions::new().name(name)
}

/// Windows: a pipe only this user can open, not even to read (S.6); if its rights cannot be made,
/// the default ones (other users may read only, and the copy refuses them: `take_in`). The name
/// made by another user first is not taken over: `interprocess` makes the first instance with
/// `FILE_FLAG_FIRST_PIPE_INSTANCE`, so the listening fails, and a start does not hand over to it.
#[cfg(windows)]
fn listen_options(name: Name<'_>) -> ListenerOptions<'_> {
    use interprocess::os::windows::local_socket::ListenerOptionsExt;
    let options = ListenerOptions::new().name(name);
    match owner_only_descriptor() {
        Ok(rights) => options.security_descriptor(rights),
        Err(e) => {
            log!("single instance: the pipe with the default rights ({e})");
            options
        }
    }
}

/// The rights of `owner_only` for the user of this process.
#[cfg(windows)]
fn owner_only_descriptor() -> std::io::Result<interprocess::os::windows::security_descriptor::SecurityDescriptor> {
    let me = sid::me()?;
    let sddl = owner_only(&me).ok_or_else(|| std::io::Error::other(format!("not a SID: {me}")))?;
    let sddl = widestring::U16CString::from_str(sddl).map_err(std::io::Error::other)?;
    interprocess::os::windows::security_descriptor::SecurityDescriptor::deserialize(&sddl)
}

/// Each connection served by a thread of its own, so one that sends nothing stops no other.
fn accept_all(listener: &Listener, tx: &Sender<Handed>, shared: &Arc<Shared>) {
    let mut errors = 0;
    loop {
        let conn = listener.accept();
        if shared.closing.load(Ordering::SeqCst) {
            return let_go(listener, conn.ok());
        }
        let conn = match conn {
            Ok(conn) => conn,
            Err(e) => {
                errors += 1;
                let Some(pause) = pause_after(errors) else {
                    log!("single instance: no longer listening ({e})");
                    return;
                };
                std::thread::sleep(pause);
                continue;
            }
        };
        errors = 0;
        if shared.busy.fetch_add(1, Ordering::SeqCst) >= AT_ONCE {
            shared.busy.fetch_sub(1, Ordering::SeqCst);
            say(&conn, FULL);
            continue;
        }
        let (tx, shared) = (tx.clone(), Arc::clone(shared));
        crate::logging::spawn_named("single-serve", move || {
            serve(&conn, &tx, &shared);
            shared.busy.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Closing: the starts already connected are told `again` (a close without a word would be
/// `Handover::Gone`), so that they try again once the name is free. Linux: also those still waiting
/// to be accepted. Not on Windows, where a nonblocking `accept` is not tried: a start that
/// connected in that instant reads the close as `Gone` [Unverified].
fn let_go(listener: &Listener, first: Option<Stream>) {
    first.iter().for_each(|conn| say(conn, AGAIN));
    #[cfg(unix)]
    if listener.set_nonblocking(ListenerNonblockingMode::Accept).is_ok() {
        for conn in std::iter::from_fn(|| listener.accept().ok()).take(AT_ONCE) {
            say(&conn, AGAIN);
        }
    }
    #[cfg(windows)]
    let _ = listener;
}

/// `accept` failing again and again: a pause that grows, so it does not spin, and after 50 in a
/// row the listening stops (`None`).
fn pause_after(errors: u32) -> Option<Duration> {
    (errors < 50).then(|| Duration::from_millis(100 * u64::from(errors.min(10))))
}

/// One start: its address to the window, and the window's answer back, in time (#192).
fn serve(conn: &Stream, tx: &Sender<Handed>, shared: &Shared) {
    let Some((address, token)) = take_in(conn) else { return say(conn, NO) };
    log!("single instance: an address handed over, activation token {}", if token.is_some() { "given" } else { "not given" });
    // `wait` only before the window has taken anything (D9): a window stuck later gets no more time.
    let starting = !shared.running.load(Ordering::SeqCst);
    if starting {
        say(conn, WAIT);
    }
    let (taken, answer) = mpsc::sync_channel(1);
    if shared.closing.load(Ordering::SeqCst) || tx.send(Handed { address, token, taken }).is_err() {
        return say(conn, AGAIN);
    }
    if let Some(ctx) = shared.ctx.get() {
        ctx.request_repaint();
    }
    let times = shared.times;
    let wait = if starting { times.starting } else { times.answer };
    match answer.recv_timeout(wait.saturating_sub(MARGIN)) {
        Ok(true) => say(conn, OK),
        Ok(false) => say(conn, OWN),
        // The inbox dropped: closing.
        Err(RecvTimeoutError::Disconnected) => say(conn, AGAIN),
        Err(RecvTimeoutError::Timeout) => {
            log!("single instance: the window did not take an address in time");
            say(conn, NO);
        }
    }
}

/// One line of the answer; a start that no longer reads it (late, or of 0.77.0 or before) is no
/// matter.
fn say(conn: &Stream, line: &str) {
    let _ = writeln!(&*conn, "{line}");
}

/// The address a connection sends, if it is this user's and sends one line, not too long,
/// in time; on Linux with the token of the line after it, if that comes within `NEXT` and is one.
fn take_in(conn: &Stream) -> Option<(String, Option<String>)> {
    if !same_user_as_me(conn) {
        log!("single instance: a connection of another user refused");
        return None;
    }
    // Named pipes have no time limits (`READ`).
    let _ = conn.set_recv_timeout(Some(READ));
    let mut reader = BufReader::new(conn);
    let address = read_line(&mut reader, LONGEST)?;
    #[cfg(unix)]
    let token = {
        let _ = conn.set_recv_timeout(Some(NEXT));
        read_line(&mut reader, (ACTIVATION.len() + 1 + TOKEN_LONGEST) as u64).as_deref().and_then(token_in)
    };
    #[cfg(windows)]
    let token = None;
    Some((address, token))
}

/// The token of a line `activation <token>`; none if it is empty or not one (`token_ok`).
#[cfg(unix)]
fn token_in(line: &str) -> Option<String> {
    line.strip_prefix(ACTIVATION)?.strip_prefix(' ').filter(|t| token_ok(t)).map(str::to_owned)
}

/// One line of at most `LONGEST` bytes, without its end, as a copy of 0.78.0 or before reads it.
#[cfg(test)]
fn read_address(conn: impl Read) -> Option<String> {
    read_line(&mut BufReader::new(conn), LONGEST)
}

/// One line of at most `longest` bytes, without its end; what comes after it stays in `reader`.
fn read_line(reader: &mut impl BufRead, longest: u64) -> Option<String> {
    let mut line = Vec::new();
    (&mut *reader).take(longest + 1).read_until(b'\n', &mut line).ok()?;
    if line.pop() != Some(b'\n') {
        return None;
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    String::from_utf8(line).ok()
}

/// Linux: the other side of `conn` runs as this user (`SO_PEERCRED`, both ways: the copy listening
/// refuses other users, and a start does not hand its address to another user's name; D3).
#[cfg(unix)]
fn same_user_as_me(conn: &Stream) -> bool {
    // SAFETY: geteuid has no failure and no side effects.
    same_user(peer_cred(conn).as_ref(), unsafe { libc::geteuid() })
}

/// Windows (S.6): the process on the other side of `conn` runs as this user: the server of the pipe
/// for a start (`GetNamedPipeServerProcessId`), the start for the copy. Named pipes are seen by
/// every user of the computer, and another user may make this user's name first: a start then
/// finds it another user's and opens its own window (`Handover::Foreign`). A process that cannot
/// be read counts as another user's.
#[cfg(windows)]
fn same_user_as_me(conn: &Stream) -> bool {
    let peer = conn.peer_creds().and_then(|c| c.pid().ok_or_else(|| std::io::Error::other("no pid"))).and_then(sid::of_process);
    let me = sid::me();
    if let Err(e) = peer.as_ref().and(me.as_ref()) {
        log!("single instance: user of the other side not read ({e})");
    }
    same_sid(peer.ok().as_deref(), me.ok().as_deref())
}

/// Windows: the user SIDs of processes, as text ("S-1-5-21-…"), for `same_user_as_me` and the
/// rights of the pipe (S.6).
#[cfg(windows)]
mod sid {
    use std::io;

    use widestring::U16CStr;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};

    /// A handle opened here, closed when dropped.
    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle was opened here, is valid and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// The user this process runs as.
    pub(super) fn me() -> io::Result<String> {
        // SAFETY: no arguments; the pseudo-handle of this process needs no closing.
        user_of(unsafe { GetCurrentProcess() })
    }

    /// The user process `pid` runs as; an error when it cannot be opened (gone, or another user's,
    /// whose processes and tokens this user may not query).
    pub(super) fn of_process(pid: u32) -> io::Result<String> {
        // SAFETY: no pointers; a null handle is the failure.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = Handle(process);
        user_of(process.0)
    }

    /// The user of the token of `process` (`TokenUser`), as text.
    fn user_of(process: HANDLE) -> io::Result<String> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: `process` is open for `PROCESS_QUERY_LIMITED_INFORMATION`; `token` is valid for writes.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = Handle(token);
        let mut len = 0u32;
        // SAFETY: with no buffer it only writes the size needed into `len` (and fails, as expected).
        unsafe { GetTokenInformation(token.0, TokenUser, std::ptr::null_mut(), 0, &raw mut len) };
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        // `u64`: aligned for `TOKEN_USER`, which begins with a pointer.
        let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: `buffer` holds at least `len` bytes; `len` is valid for writes.
        if unsafe { GetTokenInformation(token.0, TokenUser, buffer.as_mut_ptr().cast(), len, &raw mut len) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `buffer` now begins with a `TOKEN_USER`, aligned; its SID points inside `buffer`,
        // which lives until the end of this function.
        let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut text = std::ptr::null_mut();
        // SAFETY: `sid` is a valid SID; `text` is valid for writes.
        if unsafe { ConvertSidToStringSidW(sid, &raw mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `text` is a string ending with a 0, made by the system, read once, then freed
        // once with `LocalFree` as its documentation says.
        let user = unsafe { U16CStr::from_ptr_str(text) }.to_string_lossy();
        // SAFETY: as above.
        unsafe { LocalFree(text.cast()) };
        Ok(user)
    }
}

/// What the kernel says of the other side of `conn` (`SO_PEERCRED`), as it says it; `None` if it
/// cannot be read.
#[cfg(unix)]
fn peer_cred(conn: &Stream) -> Option<libc::ucred> {
    use std::os::fd::{AsFd, AsRawFd};
    let Stream::UdSocket(conn) = conn;
    // What an unconnected socket gives: nobody.
    let mut cred = libc::ucred { pid: 0, uid: libc::uid_t::MAX, gid: libc::gid_t::MAX };
    let size = size_of::<libc::ucred>() as libc::socklen_t;
    let mut len = size;
    // SAFETY: the descriptor is open as long as `conn` is borrowed; `cred` and `len` are valid
    // for writes, and `len` is the size of `cred`.
    let read = unsafe {
        libc::getsockopt(conn.as_fd().as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut cred).cast(), &raw mut len)
    };
    (read == 0 && len == size).then_some(cred)
}

/// D3: only the same user, never one whose credentials are unknown. The user alone decides: the
/// pid is 0 when the other side is in another PID namespace, as between two `flatpak run`, and the
/// kernel still gives its user (#361; `peer_creds` of `interprocess` gives an error then). With no
/// credentials at all the user is -1, and 65534 for one this user namespace cannot name: never
/// this user.
#[cfg(unix)]
fn same_user(peer: Option<&libc::ucred>, me: libc::uid_t) -> bool {
    peer.is_some_and(|c| c.uid == me)
}

/// Windows (S.6): the other side of a pipe runs as this user when the user SIDs of both
/// processes are known and the same; one that cannot be read (`None`) is another user's.
#[cfg(any(windows, test))]
fn same_sid(peer: Option<&str>, me: Option<&str>) -> bool {
    peer.is_some_and(|peer| me == Some(peer))
}

/// Windows (S.6): the rights of the named pipe, as an SDDL string: everything for the user `sid`,
/// nothing for anyone else, not even reading (`P`: nothing inherited). `None` for a text that is
/// not a SID as Windows writes it (`S-1-` and numbers), so nothing else gets into the string.
#[cfg(any(windows, test))]
fn owner_only(sid: &str) -> Option<String> {
    let parts = sid.strip_prefix("S-1-")?;
    let numbers = parts.split('-').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    numbers.then(|| format!("D:P(A;;GA;;;{sid})"))
}

/// What a window listens on: the first window's name, when it holds it, and its own, with its
/// place in the list of the windows (#130). Dropped in this order.
#[derive(Default)]
pub(crate) struct Listening {
    pub(crate) first: Option<Inbox>,
    own: Option<route::Listed>,
}

impl Listening {
    fn inboxes(&self) -> impl Iterator<Item = &Inbox> {
        self.first.iter().chain(self.own.as_ref().and_then(|l| l.inbox.as_ref()))
    }
}

impl App {
    /// The listening started in `main`, taken by the window, and its own name (#130; not with
    /// `EYECANSEE_MULTI` nor for a screenshot, which keep to themselves).
    pub(crate) fn with_single(mut self, ctx: &Context, inbox: Option<Inbox>) -> Self {
        let own = (!multi() && std::env::var_os("EYECANSEE_SCREENSHOT").is_none()).then(|| route::join(&socket(), inbox.is_some())).flatten();
        self.single = Listening { first: inbox, own };
        for inbox in self.single.inboxes() {
            let _ = inbox.shared.ctx.set(ctx.clone());
            ctx.request_repaint();
        }
        self
    }

    /// Every pass, also with the window hidden (`App::logic`): the addresses handed over go to the
    /// window as `Msg::Open`, and their starts are told so (#192). The window comes to the front
    /// here, with the newest token, before the address may wait behind a question (#368).
    pub(crate) fn answer_handed(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if let Some(own) = &self.single.own {
            route::note_focus(own, ctx.input(|i| i.focused));
        }
        let editing = self.holds_outside();
        let handed: Vec<_> = self.single.inboxes().flat_map(|inbox| inbox.take(editing)).collect();
        if handed.is_empty() {
            return;
        }
        let token = handed.iter().rev().find_map(|(_, token)| token.clone());
        for (address, _) in handed {
            let _ = self.tx.send(Msg::Open(address));
        }
        ctx.request_repaint();
        #[cfg(target_os = "linux")]
        crate::window_front::bring(ctx, frame, token);
        #[cfg(not(target_os = "linux"))]
        let _ = (frame, token);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::io::Write;
    use std::time::{Duration, Instant};

    use interprocess::local_socket::{Stream, prelude::*};

    use super::{Handover, Inbox, Start, Times};
    use crate::test_wait::Wait;

    thread_local! {
        /// The windows a start on this thread handed its address to (`hand_over_within`).
        pub(super) static HANDED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The waits of the tests, for the program's `TIMES`: far longer than any test takes, so that a
    /// slow computer does not end one of them.
    pub(super) const TIMES: Times = Times { answer: Duration::from_secs(600), starting: Duration::from_secs(600), bound: Duration::from_secs(600) };
    /// The waits of a test of what happens at their end: whatever comes late changes nothing there.
    pub(super) const SHORT: Times = Times { answer: Duration::from_millis(500), starting: Duration::from_millis(500), bound: Duration::from_millis(500) };

    /// How `start_within` on `socket` ends, by the usual limit of the tests, and after how long; the
    /// waits it is given are `starting` for a copy that said `wait`, `TIMES.answer` for the first word.
    fn start_ends(socket: &str, starting: Duration) -> (bool, Duration) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (socket, times) = (socket.to_owned(), Times { starting, ..TIMES });
        std::thread::spawn(move || {
            let start = Instant::now();
            let next_to = matches!(super::start_within(&socket, "/w", None, times), Start::NextTo);
            let _ = tx.send((next_to, start.elapsed()));
        });
        rx.recv_timeout(crate::test_wait::limit(60)).expect("the start still waits for a copy that only says `wait`")
    }

    /// A name of the test's own, never the user's copy (`socket`).
    fn test_socket(tag: &str) -> String {
        format!("eyecansee-test-{}-{tag}.sock", std::process::id())
    }

    /// A folder of the list of the windows of the test's own.
    fn test_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-single-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The addresses handed over, once `n` have arrived, within `Wait`'s limit.
    fn arrived(inbox: &Inbox, n: usize) -> Vec<String> {
        arrived_with_tokens(inbox, n).into_iter().map(|(address, _)| address).collect()
    }

    /// `arrived`, with the token of each.
    fn arrived_with_tokens(inbox: &Inbox, n: usize) -> Vec<(String, Option<String>)> {
        let wait = Wait::new();
        let mut all = Vec::new();
        while all.len() < n && !wait.over() {
            all.extend(inbox.take(false));
            std::thread::sleep(Duration::from_millis(10));
        }
        all
    }

    /// `hand_over_to` in a thread: it waits for the window, which the test plays (`arrived`).
    fn handing(socket: &str, address: &str) -> std::sync::mpsc::Receiver<Handover> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (socket, address) = (socket.to_owned(), address.to_owned());
        std::thread::spawn(move || tx.send(super::hand_over_to(&socket, &address)));
        rx
    }

    /// Audit 1.10: a connection that sends nothing stopped the listening, and every later start
    /// handed its address to nobody.
    #[test]
    fn a_silent_connection_does_not_stop_the_next() {
        let socket = test_socket("silent");
        let inbox = super::listen_on(&socket).unwrap();
        let _silent = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
        let handed = handing(&socket, "/next");
        assert_eq!(arrived(&inbox, 1), ["/next"]);
        assert_eq!(handed.recv_timeout(crate::test_wait::limit(60)), Ok(Handover::Done));
    }

    /// Audit 1.10: a connection was read with no limit; one longer than `LONGEST` is dropped,
    /// and the next one arrives.
    #[test]
    fn a_long_line_is_dropped() {
        let socket = test_socket("long");
        let inbox = super::listen_on(&socket).unwrap();
        let mut long = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
        // Dropped after `LONGEST`. Only a little more than that is written, and the answer read:
        // on a named pipe a writer the copy no longer reads waits for ever, and the copy's side,
        // flushing its answer as it closes, waits for it to be read; the two held each other and
        // every pipe closed later in the process (seen in a Windows 11 VM, 22/11). A thread of its
        // own, so the next start is tried meanwhile.
        std::thread::spawn(move || {
            let _ = long.write_all(&vec![b'a'; super::LONGEST as usize + 16]);
            let _ = long.write_all(b"\n");
            let _ = std::io::copy(&mut long, &mut std::io::sink());
        });
        let handed = handing(&socket, "/next");
        let first = arrived(&inbox, 1);
        assert_eq!(first, ["/next"], "{} bytes arrived first", first.first().map_or(0, String::len));
        assert_eq!(handed.recv_timeout(crate::test_wait::limit(60)), Ok(Handover::Done));
    }

    /// Audit 1.10: starts at the same moment (a file manager starts one per file chosen) all
    /// missed each other and opened a window each; now one listens and the others hand over.
    /// The window of the one listening comes 0.3 s later: the others wait for it (D9).
    #[test]
    fn starts_at_once_give_one_copy() {
        for round in 0..10 {
            let socket = test_socket(&format!("race-{round}"));
            let gate = std::sync::Arc::new(std::sync::Barrier::new(6));
            let starts: Vec<_> = (0..6)
                .map(|i| {
                    let (socket, gate) = (socket.clone(), gate.clone());
                    std::thread::spawn(move || {
                        gate.wait();
                        match super::start_on(&socket, &format!("/{i}"), None) {
                            Start::Listening(inbox) => {
                                std::thread::sleep(Duration::from_millis(300));
                                Some(arrived(&inbox, 5))
                            }
                            Start::HandedOver => None,
                            _ => panic!("round {round}: start {i} opened a window of its own"),
                        }
                    })
                })
                .collect();
            let ends: Vec<_> = starts.into_iter().map(|s| s.join().unwrap()).collect();
            let windows: Vec<_> = ends.into_iter().flatten().collect();
            assert_eq!(windows.len(), 1, "round {round}: one copy listens, the others hand over");
            assert_eq!(windows[0].len(), 5, "round {round}");
        }
    }

    /// #192: a copy whose window does not take the address (stuck, or gone while the process
    /// lives on) took it all the same, and the new start showed nothing.
    #[test]
    fn a_copy_that_does_not_answer_is_not_handed_over() {
        let socket = test_socket("mute");
        let dir = test_dir("mute");
        // The first window: on the first window's name and on its own, in the list.
        let inbox = super::listen_on(&socket).unwrap();
        let own = super::route::join_in(&dir, &socket, "00000000000000a1", true, SHORT).unwrap();
        // Its window ran once, then got stuck: no more `wait` (D9).
        assert!(inbox.take(false).is_empty());
        assert!(own.inbox.as_ref().unwrap().take(false).is_empty());
        let asked = HANDED.get();
        assert!(matches!(super::start_in(Some(&dir), &socket, "/x", None, SHORT), Start::NextTo));
        // D12 (16/12): asked once, not on its own name and then on the first window's name, each
        // asking a wait of `TIMES.answer`.
        assert_eq!(HANDED.get() - asked, 1);
        drop((own, inbox));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// D12: the file of a first window closed by force, left in the list, does not make a stuck
    /// window that is not the first count as the first: the copy now on the first window's name
    /// (here one of 0.78.0, not in the list) takes the address.
    #[test]
    fn a_first_window_closed_by_force_is_not_taken_for_a_stuck_one() {
        let socket = test_socket("first-gone");
        let dir = test_dir("first-gone");
        // Gone without leaving the list: it listens on nothing.
        std::fs::write(dir.join("00000000000000b1"), b"first").unwrap();
        let stuck = super::route::join_in(&dir, &socket, "00000000000000b2", false, SHORT).unwrap();
        assert!(stuck.inbox.as_ref().unwrap().take(false).is_empty());
        let copy = super::listen_on(&socket).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (d, s) = (dir.clone(), socket.clone());
        std::thread::spawn(move || tx.send(matches!(super::start_in(Some(&d), &s, "/y", None, TIMES), Start::HandedOver)));
        assert_eq!(arrived(&copy, 1), ["/y"]);
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(60)), Ok(true));
        assert!(!dir.join("00000000000000b1").exists(), "a window gone left in the list");
        drop((stuck, copy));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #192: a name nobody accepts on: the new start waited with no limit (Windows), or handed
    /// its address to nobody (Linux).
    #[test]
    fn a_name_nobody_accepts_on() {
        let socket = test_socket("deaf");
        let name = super::ns_name(&socket).unwrap();
        let _deaf = interprocess::local_socket::ListenerOptions::new().name(name).create_sync().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(super::hand_over_within(&socket, "/x", None, SHORT)));
        let handed = rx.recv_timeout(crate::test_wait::limit(60));
        assert!(handed.as_ref().is_ok_and(|h| *h != Handover::Done), "{handed:?}");
    }

    /// #192: closing, the copy stops listening first, so the next start becomes the copy.
    #[test]
    fn closing_lets_the_name_go() {
        let socket = test_socket("closing");
        drop(super::listen_on(&socket).unwrap());
        assert!(matches!(super::start_on(&socket, "/y", None), Start::Listening(_)));
    }

    /// Audit 6/12 A.3 (left from 27/11): an address travels as a line, and one with a line end in
    /// its name (Linux) arrived cut there: the copy said the file did not exist. A start with such
    /// an address opens its own window; with no copy running, it is the copy.
    #[test]
    fn an_address_with_a_line_end_is_not_handed_over() {
        let socket = test_socket("line-end");
        let inbox = super::listen_on(&socket).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let s = socket.clone();
        std::thread::spawn(move || tx.send(matches!(super::start_on(&s, "/a\nb.png", None), Start::NextTo)));
        let (mut got, wait) = (Vec::new(), Wait::new());
        let next_to = loop {
            got.extend(inbox.take(false));
            if let Ok(next_to) = rx.try_recv() {
                break Some(next_to);
            }
            if wait.over() {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!((next_to, got), (Some(true), vec![]));
        assert!(matches!(super::start_on(&test_socket("line-end-alone"), "/a\nb.png", None), Start::Listening(_)));
    }

    /// A copy whose window takes the address: handed over.
    #[test]
    fn a_copy_that_answers_takes_it() {
        let socket = test_socket("answers");
        let inbox = super::listen_on(&socket).unwrap();
        let handed = handing(&socket, "/z");
        assert_eq!(arrived(&inbox, 1), ["/z"]);
        assert_eq!(handed.recv_timeout(crate::test_wait::limit(60)), Ok(Handover::Done));
    }

    /// #130: a window with the editor or Save as open does not take a file from outside: its
    /// start opens it in a window of its own. "Just come forward" (no address) is taken.
    #[test]
    fn an_editing_window_sends_the_file_to_a_window_of_its_own() {
        let socket = test_socket("editing");
        let inbox = super::listen_on(&socket).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let s = socket.clone();
        std::thread::spawn(move || tx.send(matches!(super::start_on(&s, "/edited-elsewhere.png", None), Start::NextTo)));
        let (mut got, wait) = (Vec::new(), Wait::new());
        let next_to = loop {
            got.extend(inbox.take(true));
            if let Ok(next_to) = rx.try_recv() {
                break Some(next_to);
            }
            if wait.over() {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!((next_to, got), (Some(true), vec![]));
        let forward = handing(&socket, "");
        let wait = Wait::new();
        let mut taken = Vec::new();
        while taken.is_empty() && !wait.over() {
            taken.extend(inbox.take(true));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(taken, [(String::new(), None)]);
        assert_eq!(forward.recv_timeout(crate::test_wait::limit(60)), Ok(Handover::Done));
    }

    /// D9: a copy that says `wait` and never `ok`: the start opens its own window in time.
    #[test]
    fn a_copy_that_only_says_wait() {
        let socket = test_socket("waits");
        let fake = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let (end, ended) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let conns: Vec<_> = fake.incoming().take(1).flatten().collect();
            for conn in &conns {
                assert!(super::read_address(conn).is_some());
                super::say(conn, super::WAIT);
            }
            // Silent, the connection open, until the test ends.
            let _ = ended.recv();
        });
        let (next_to, took) = start_ends(&socket, Duration::from_secs(1));
        drop(end);
        assert!(next_to && took >= Duration::from_secs(1), "{next_to} {took:?}");
    }

    /// Audit A.1 (1): a copy that keeps saying `wait` does not make the start wait without end:
    /// after the first `wait` the start waits `starting` in all, the later ones add nothing.
    #[test]
    fn a_copy_that_says_wait_again_and_again() {
        let socket = test_socket("waits-again");
        let fake = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let (end, ended) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let conns: Vec<_> = fake.incoming().take(1).flatten().collect();
            for conn in &conns {
                assert!(super::read_address(conn).is_some());
                // Until the test ends.
                while matches!(ended.recv_timeout(Duration::from_millis(200)), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
                    super::say(conn, super::WAIT);
                }
            }
        });
        let (next_to, took) = start_ends(&socket, Duration::from_secs(1));
        drop(end);
        assert!(next_to && took >= Duration::from_secs(1), "{next_to} {took:?}");
    }

    /// The name `socket` taken (`bind`) and not listened on.
    #[cfg(target_os = "linux")]
    fn bound_only(socket: &str) -> std::os::fd::OwnedFd {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        // `bind` alone: the standard library and `interprocess` always listen at once too.
        // SAFETY: no pointers; the descriptor is checked, and owned once.
        let bound = unsafe {
            let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            assert!(fd >= 0);
            OwnedFd::from_raw_fd(fd)
        };
        // SAFETY: all zeros is a valid `sockaddr_un`.
        let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
        // An abstract name: after a 0.
        for (to, from) in addr.sun_path[1..].iter_mut().zip(socket.bytes()) {
            *to = from as libc::c_char;
        }
        let len = (std::mem::offset_of!(libc::sockaddr_un, sun_path) + 1 + socket.len()) as libc::socklen_t;
        // SAFETY: the descriptor is open; `addr` is valid for reads of `len` bytes.
        assert_eq!(unsafe { libc::bind(bound.as_raw_fd(), (&raw const addr).cast(), len) }, 0);
        bound
    }

    /// Audit 30/12 A30.1: on Linux another user can take this user's name and never listen on it. Each start
    /// waited for it as long as for a window that does not answer; and the window it then opens, in the list of the
    /// windows, takes the files of the next starts.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_taken_for_good_holds_a_start_for_a_moment() {
        assert!(super::TIMES.bound <= Duration::from_secs(1), "{:?}", super::TIMES.bound);
        let (socket, dir) = (test_socket("held"), test_dir("held"));
        let _held = bound_only(&socket);
        assert!(matches!(super::start_in(Some(&dir), &socket, "/a", None, Times { bound: Duration::ZERO, ..TIMES }), Start::NextTo));
        let own = super::route::join_in(&dir, &socket, "00000000000000c1", false, TIMES).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (d, s) = (dir.clone(), socket.clone());
        std::thread::spawn(move || tx.send(matches!(super::start_in(Some(&d), &s, "/b", None, TIMES), Start::HandedOver)));
        assert_eq!(arrived(own.inbox.as_ref().unwrap(), 1), ["/b"]);
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(60)), Ok(true));
        drop(own);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Linux: the name is taken by one call (`bind`) and listened on by the next (`listen`). A start
    /// that finds a copy held between the two (here for more than `ATTEMPTS` rounds) waits for it,
    /// and hands its address over: it opened a second window.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_taken_and_not_listened_on_yet() {
        use std::os::fd::AsRawFd;
        use std::os::unix::net::UnixListener;

        let socket = test_socket("bound");
        let mut bound = Some(UnixListener::from(bound_only(&socket)));
        let (tx, rx) = std::sync::mpsc::channel();
        let mut rounds = 0;
        let start = super::start_by(&socket, "/bound", None, TIMES, || {
            rounds += 1;
            let taken = super::listen_on(&socket);
            assert!(taken.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::AddrInUse), "round {rounds}: the name is not taken");
            if rounds == super::ATTEMPTS + 1 {
                let copy = bound.take().unwrap();
                // SAFETY: the descriptor is open; no pointers.
                assert_eq!(unsafe { libc::listen(copy.as_raw_fd(), 8) }, 0);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let conn = interprocess::local_socket::Listener::UdSocket(copy.into()).accept().unwrap();
                    let _ = tx.send(super::read_address(&conn));
                    super::say(&conn, super::OK);
                });
            }
            taken
        });
        assert!(matches!(start, Start::HandedOver), "a second window, after {rounds} rounds");
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(60)), Ok(Some("/bound".to_string())));
    }

    /// How a start ends with a copy that reads its address, says `words` and is gone (closed by
    /// force), its name let go.
    fn start_on_a_copy_gone(tag: &str, words: &'static [&'static str]) -> Start {
        let socket = test_socket(tag);
        let copy = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        std::thread::spawn(move || {
            let conn = copy.accept().unwrap();
            drop(copy);
            assert_eq!(super::read_address(&conn).as_deref(), Some("/gone"));
            words.iter().for_each(|word| super::say(&conn, word));
        });
        super::start_on(&socket, "/gone", None)
    }

    /// A copy closed by force after it said `wait`: its window never took the address. The start
    /// read the end of the connection as "taken", and the file did not open.
    #[test]
    fn a_copy_gone_after_wait_does_not_lose_the_address() {
        assert!(matches!(start_on_a_copy_gone("gone-wait", &[super::WAIT]), Start::Listening(_)));
    }

    /// D348: a copy gone without a word once it read the address (closed by force, or closing before
    /// it could answer): the same.
    #[test]
    fn a_copy_gone_without_a_word_does_not_lose_the_address() {
        assert!(matches!(start_on_a_copy_gone("gone-mute", &[]), Start::Listening(_)));
    }

    /// D348: a copy of 0.77.0 or before, still running, takes the address and closes without a word: it
    /// cannot be told from one that is gone, so the start opens its own window. It does not hand
    /// the address over again and again meanwhile: that copy would open it each time.
    #[test]
    fn a_copy_of_before_is_asked_once() {
        let socket = test_socket("old");
        let old = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // Until a connection with no address: the test's own, at its end.
            for address in old.incoming().flatten().map_while(|conn| super::read_address(&conn)) {
                let _ = tx.send(address);
            }
        });
        // The line of the token after it (#368) does not end up in the address.
        assert!(matches!(super::start_on(&socket, "/old", Some("token-1")), Start::NextTo));
        drop(Stream::connect(super::ns_name(&socket).unwrap()).unwrap());
        assert_eq!(rx.iter().collect::<Vec<_>>(), ["/old"]);
    }

    /// A copy with `AT_ONCE` starts waiting for its window (many files opened at once from a file
    /// manager): the next ones wait too, more than `ATTEMPTS` rounds; they opened a window each.
    #[test]
    fn a_start_beyond_those_served_at_once_waits() {
        use std::sync::atomic::Ordering;
        let socket = test_socket("many");
        let inbox = super::listen_on(&socket).unwrap();
        inbox.shared.busy.store(super::AT_ONCE, Ordering::SeqCst);
        let shared = std::sync::Arc::clone(&inbox.shared);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut rounds = 0;
            let start = super::start_by(&socket, "/many", None, TIMES, || {
                rounds += 1;
                if rounds == super::ATTEMPTS + 1 {
                    shared.busy.store(0, Ordering::SeqCst);
                }
                super::listen_on(&socket)
            });
            let _ = tx.send(matches!(start, Start::HandedOver));
        });
        let (mut got, wait) = (Vec::new(), Wait::new());
        let handed = loop {
            got.extend(inbox.take(false));
            if let Ok(handed) = rx.try_recv() {
                break Some(handed);
            }
            if wait.over() {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!((handed, got), (Some(true), vec![("/many".to_string(), None)]));
    }

    /// How many rounds a start does on a copy that always answers `word`, and that it then opens its
    /// own window.
    fn rounds_on(tag: &str, word: &'static str, times: Times) -> usize {
        let socket = test_socket(tag);
        let copy = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        // Until the test's process ends.
        std::thread::spawn(move || copy.incoming().flatten().for_each(|conn| super::say(&conn, word)));
        let mut rounds = 0;
        let start = super::start_by(&socket, "/x", None, times, || {
            rounds += 1;
            assert!(rounds <= 2 * super::ATTEMPTS, "{word}: no end");
            super::listen_on(&socket)
        });
        assert!(matches!(start, Start::NextTo), "{word}");
        rounds
    }

    /// Only a copy that is full is waited for as long as `Times::starting` (here 600 s): one that is
    /// closing is not, so that EyeCanSee closed and opened again at once does not keep one waiting.
    /// Past that time a full one is not waited for either.
    #[test]
    fn a_copy_closing_is_not_waited_for_as_a_full_one() {
        assert_eq!(rounds_on("again", super::AGAIN, TIMES), super::ATTEMPTS);
        assert_eq!(rounds_on("full", super::FULL, Times { starting: Duration::ZERO, ..TIMES }), super::ATTEMPTS);
    }

    /// A copy that answers and closes before the start has written: its word is read all the same.
    #[test]
    fn an_answer_before_the_address_is_read() {
        for (word, end) in [(super::FULL, Handover::Full), (super::AGAIN, Handover::Again)] {
            let socket = test_socket(&format!("early-{word}"));
            let copy = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
            let start = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
            let conn = copy.accept().unwrap();
            super::say(&conn, word);
            drop(conn);
            let (tx, _rx) = std::sync::mpsc::channel();
            assert_eq!(super::exchange(&start, "/early\n", &tx), end);
        }
    }

    /// A copy of 0.78.0 answers `ok` once its window took the address, and closes reading only
    /// that line: the start that also sent the token is handed over.
    #[test]
    fn a_copy_of_0_78_takes_it() {
        let socket = test_socket("old-ok");
        let old = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for conn in old.incoming().take(1).flatten() {
                let _ = tx.send(super::read_address(&conn));
                super::say(&conn, super::OK);
            }
        });
        assert_eq!(super::hand_over_within(&socket, "/old", Some("token-1"), TIMES), Handover::Done);
        assert_eq!(rx.recv_timeout(crate::test_wait::limit(60)), Ok(Some("/old".to_string())));
    }

    /// #368: the activation token of the start arrives with its address (Linux), so the copy
    /// can bring its window to the front on Wayland; a start without one hands over none.
    #[cfg(unix)]
    #[test]
    fn the_token_goes_with_the_address() {
        let socket = test_socket("token");
        let inbox = super::listen_on(&socket).unwrap();
        let handed = std::thread::spawn({
            let socket = socket.clone();
            move || super::hand_over_within(&socket, "/t", Some("gnome-shell/Files/1234-5-host_TIME42"), TIMES)
        });
        assert_eq!(arrived_with_tokens(&inbox, 1), [("/t".to_string(), Some("gnome-shell/Files/1234-5-host_TIME42".to_string()))]);
        assert_eq!(handed.join().unwrap(), Handover::Done);
        let handed = handing(&socket, "/u");
        assert_eq!(arrived_with_tokens(&inbox, 1), [("/u".to_string(), None)]);
        assert_eq!(handed.recv_timeout(crate::test_wait::limit(60)), Ok(Handover::Done));
    }

    /// #368: a start of 0.78.0 or before sends the address only, and waits for the answer: the copy
    /// does not wait for a token longer than `NEXT`, and the start is told `ok` in time.
    #[cfg(unix)]
    #[test]
    fn a_start_of_before_is_answered_in_time() {
        use std::io::BufRead;
        let socket = test_socket("old-start");
        let inbox = super::listen_on(&socket).unwrap();
        // Its window is running: no `wait` (D9).
        assert!(inbox.take(false).is_empty());
        let mut old = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
        old.write_all(b"/old\n").unwrap();
        assert_eq!(arrived_with_tokens(&inbox, 1), [("/old".to_string(), None)]);
        let mut answer = String::new();
        std::io::BufReader::new(&old).read_line(&mut answer).unwrap();
        assert_eq!(answer, "ok\n");
        // The wait for the token is `NEXT`, not `READ`, that of a connection that sends nothing: read
        // from the connection itself, not measured.
        use std::os::fd::AsFd;
        let socket = test_socket("old-start-wait");
        let copy = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let mut old = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
        old.write_all(b"/old\n").unwrap();
        let conn = copy.accept().unwrap();
        assert_eq!(super::take_in(&conn), Some(("/old".to_string(), None)));
        let Stream::UdSocket(conn) = &conn;
        let conn = std::os::unix::net::UnixStream::from(conn.as_fd().try_clone_to_owned().unwrap());
        assert_eq!(conn.read_timeout().unwrap(), Some(super::NEXT));
        assert!(super::NEXT * 4 < super::TIMES.answer, "the start is told in time");
    }

    /// #368: a line of the token that is not one leaves the address alone, without a token.
    #[cfg(unix)]
    #[test]
    fn a_bad_token_is_left_out() {
        let socket = test_socket("bad-token");
        let inbox = super::listen_on(&socket).unwrap();
        for line in ["activation a\u{7}b", "token x", "activation ", &format!("activation {}", "a".repeat(super::TOKEN_LONGEST + 1))] {
            let mut start = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
            start.write_all(format!("/bad\n{line}\n").as_bytes()).unwrap();
            assert_eq!(arrived_with_tokens(&inbox, 1), [("/bad".to_string(), None)], "{line:?}");
        }
    }

    /// The token a start hands over: as compositors give it, nothing that breaks the line. The tokens are made up.
    #[test]
    fn token_kept_or_not() {
        assert!(super::token_ok("11111111-2222-3333-4444-555555555555"));
        assert!(super::token_ok("gnome-shell/Files/1234-5-host_TIME42"));
        assert!(!super::token_ok(""));
        assert!(!super::token_ok("a\nb"));
        assert!(!super::token_ok("a\rb"));
        assert!(!super::token_ok(&"a".repeat(super::TOKEN_LONGEST + 1)));
        assert!(super::token_ok(&"a".repeat(super::TOKEN_LONGEST)));
        // Audit 30/12 N31.3: the longest one fits in a message of Wayland, 4096 bytes in all: a header of 8, the length and
        // the surface of 4 each, the token with its final zero, up to a multiple of 4. A longer request closed the
        // connection of the window.
        assert!(16 + (super::TOKEN_LONGEST + 1).next_multiple_of(4) <= 4096);
    }

    /// A copy closing while a start waits for its window: the start tries again, and becomes the
    /// copy once the name is free.
    #[test]
    fn a_start_waiting_on_a_copy_closing_becomes_the_copy() {
        let socket = test_socket("closes");
        let inbox = super::listen_on(&socket).unwrap();
        let s = socket.clone();
        let start = std::thread::spawn(move || super::start_on(&s, "/c", None));
        let wait = Wait::new();
        while inbox.shared.busy.load(std::sync::atomic::Ordering::SeqCst) == 0 && !wait.over() {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(inbox);
        assert!(matches!(start.join().unwrap(), Start::Listening(_)));
    }

    /// The whole way in the app: the listening kept by the window (as `with_single` does), the address
    /// taken in `App::logic` (`answer_handed`), opened as `Msg::Open`, and the start told `ok`. With
    /// a token (#368), which a window that is not a Wayland one leaves to `ViewportCommand::Focus`.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_window_takes_the_address() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("single::tests::the_window_takes_the_address") {
            return;
        }
        let other = folder("single-other", &["b.png"]);
        let mut h = Harness::new(&folder("single-first", &["a.png"]));
        let socket = test_socket("window");
        let inbox = super::listen_on(&socket).unwrap();
        let _ = inbox.shared.ctx.set(h.ctx.clone());
        h.app.single = super::Listening { first: Some(inbox), ..Default::default() };
        let target = format!("{}/", other.display());
        let (tx, handed) = std::sync::mpsc::channel();
        let (s, t) = (socket.clone(), target.clone());
        std::thread::spawn(move || tx.send(super::hand_over_within(&s, &t, Some("token-1"), TIMES)));
        let wait = Wait::new();
        let mut answer = None;
        while answer.is_none() && !wait.over() {
            eframe::App::logic(&mut h.app, &h.ctx.clone(), &mut eframe::Frame::_new_kittest());
            h.frame(Vec::new());
            answer = handed.try_recv().ok();
        }
        assert_eq!(answer, Some(Handover::Done));
        h.until(|a| a.dir.trim_end_matches('/').ends_with("single-other"), "the folder handed over opened");
    }

    /// One line, not too long, without its end; anything else is no address.
    #[test]
    fn address_read() {
        let read = |bytes: &[u8]| super::read_address(bytes);
        assert_eq!(read(b"/a b \n").as_deref(), Some("/a b "));
        assert_eq!(read(b"C:\\x\r\n").as_deref(), Some("C:\\x"));
        assert_eq!(read(b"\n").as_deref(), Some(""));
        assert_eq!(read(b"/cut"), None);
        assert_eq!(read(&[b'a'; super::LONGEST as usize + 1]), None);
        let mut longest = vec![b'a'; super::LONGEST as usize];
        longest.push(b'\n');
        assert_eq!(read(&longest).map(|a| a.len()), Some(super::LONGEST as usize));
    }

    /// `accept` failing again and again pauses, longer and longer, then stops.
    #[test]
    fn accept_errors_pause() {
        assert_eq!(super::pause_after(1), Some(Duration::from_millis(100)));
        assert_eq!(super::pause_after(30), Some(Duration::from_secs(1)));
        assert_eq!(super::pause_after(50), None);
    }

    #[cfg(unix)]
    fn cred(pid: libc::pid_t, uid: libc::uid_t) -> libc::ucred {
        libc::ucred { pid, uid, gid: uid }
    }

    /// D3: only the same user, never one whose credentials are unknown.
    #[cfg(unix)]
    #[test]
    fn same_user_only() {
        assert!(super::same_user(Some(&cred(4242, 1000)), 1000));
        assert!(!super::same_user(Some(&cred(4242, 1001)), 1000));
        assert!(!super::same_user(Some(&cred(4242, 0)), 1000));
        assert!(!super::same_user(None, 1000));
    }

    /// #361: the kernel gives a pid of 0 for a process in another PID namespace (each `flatpak run`
    /// has its own) and still its user: the user alone decides. Another user stays refused there
    /// too, and so does a socket with no credentials (pid 0, uid -1).
    #[cfg(unix)]
    #[test]
    fn same_user_in_another_pid_namespace() {
        assert!(super::same_user(Some(&cred(0, 1000)), 1000));
        assert!(!super::same_user(Some(&cred(0, 1001)), 1000));
        assert!(!super::same_user(Some(&cred(0, 0)), 1000));
        assert!(!super::same_user(Some(&cred(0, libc::uid_t::MAX)), 1000));
        // The user the kernel gives for one it cannot name in this user namespace.
        assert!(!super::same_user(Some(&cred(0, 65534)), 1000));
    }

    /// The credentials read on a real socket, on both sides: this process and this user.
    #[cfg(unix)]
    #[test]
    fn peer_cred_read() {
        let socket = test_socket("cred");
        let listener = interprocess::local_socket::ListenerOptions::new().name(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let start = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
        let copy = listener.accept().unwrap();
        // SAFETY: geteuid has no failure and no side effects.
        let me = unsafe { libc::geteuid() };
        for side in [&start, &copy] {
            let cred = super::peer_cred(side).unwrap();
            assert_eq!((cred.pid, cred.uid), (std::process::id() as libc::pid_t, me));
            assert!(super::same_user_as_me(side));
        }
    }

    /// S.6, Windows: only the same user SID, never one that could not be read (the other process
    /// gone, or another user's, which this one may not open). The SIDs of the users are made up.
    #[test]
    fn same_sid_only() {
        let me = "S-1-5-21-1111111111-2222222222-3333333333-1001";
        assert!(super::same_sid(Some(me), Some(me)));
        assert!(!super::same_sid(Some("S-1-5-21-1111111111-2222222222-3333333333-1002"), Some(me)));
        assert!(!super::same_sid(Some("S-1-5-18"), Some(me)));
        assert!(!super::same_sid(None, Some(me)));
        assert!(!super::same_sid(Some(me), None));
        assert!(!super::same_sid(None, None));
    }

    /// S.6, Windows: the pipe open to its user only; a text that is not a SID gives no rights at all.
    #[test]
    fn owner_only_rights() {
        // Made up.
        let me = "S-1-5-21-1111111111-2222222222-3333333333-1001";
        assert_eq!(super::owner_only(me).as_deref(), Some("D:P(A;;GA;;;S-1-5-21-1111111111-2222222222-3333333333-1001)"));
        assert_eq!(super::owner_only("S-1-5-18").as_deref(), Some("D:P(A;;GA;;;S-1-5-18)"));
        for bad in ["", "S-1-", "S-1-5-", "S-1-5--18", "WD", "S-1-5-18)(A;;GA;;;WD", "s-1-5-18", "S-1-5-18 "] {
            assert_eq!(super::owner_only(bad), None, "{bad:?}");
        }
    }

    /// S.6, Windows: the user read for this process and for the other side of a real pipe, on both
    /// sides; a process that cannot be opened (pid 0, the idle process) is nobody's.
    #[cfg(windows)]
    #[test]
    fn pipe_user_read() {
        let me = super::sid::me().unwrap();
        assert!(super::owner_only(&me).is_some(), "{me}");
        assert_eq!(super::sid::of_process(std::process::id()).unwrap(), me);
        assert!(super::sid::of_process(0).is_err());
        assert!(super::owner_only_descriptor().is_ok());
        let socket = test_socket("sid");
        let listener = super::listen_options(super::ns_name(&socket).unwrap()).create_sync().unwrap();
        let start = Stream::connect(super::ns_name(&socket).unwrap()).unwrap();
        let copy = listener.accept().unwrap();
        for side in [&start, &copy] {
            assert!(super::same_user_as_me(side));
        }
    }

    /// The start of `in_another_pid_namespace`, run by it in a PID namespace of its own.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "run by a_start_in_another_pid_namespace_hands_over"]
    fn in_another_pid_namespace() {
        let Ok(socket) = std::env::var(NAMESPACE_SOCKET) else { return };
        assert_eq!(std::process::id(), 1, "not in a PID namespace of its own");
        assert_eq!(super::hand_over_to(&socket, "/sandbox"), Handover::Done);
    }

    #[cfg(target_os = "linux")]
    const NAMESPACE_SOCKET: &str = "EYECANSEE_TEST_NAMESPACE_SOCKET";

    /// #361 on real sockets: a start in another PID namespace (as a second `flatpak run`) sees a
    /// pid of 0 for the copy listening, and still hands its address over.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs unshare and user namespaces open to users: cargo test a_start_in_another_pid_namespace -- --ignored"]
    fn a_start_in_another_pid_namespace_hands_over() {
        let socket = test_socket("namespace");
        let inbox = super::listen_on(&socket).unwrap();
        // SAFETY: geteuid has no failure and no side effects.
        let me = unsafe { libc::geteuid() };
        let mut start = std::process::Command::new("unshare")
            .args(["--user", &format!("--map-user={me}"), "--pid", "--fork"])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "single::tests::in_another_pid_namespace", "--ignored", "--nocapture"])
            .env(NAMESPACE_SOCKET, &socket)
            .spawn()
            .unwrap();
        assert_eq!(arrived(&inbox, 1), ["/sandbox"]);
        assert!(start.wait().unwrap().success());
    }

    #[test]
    fn multi_value() {
        assert!(!super::on(None));
        assert!(!super::on(Some(OsStr::new(""))));
        assert!(!super::on(Some(OsStr::new("0"))));
        assert!(super::on(Some(OsStr::new("1"))));
        assert!(super::on(Some(OsStr::new("yes"))));
    }
}
