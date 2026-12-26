//! #382 on Wayland: the drag of the system (`wl_data_device.start_drag`), for files of the grid
//! that leave the window. winit 0.30 has none, so the requests go out on winit's own connection
//! to the compositor, through a queue of its own, as `window_front.rs` does (#368): a `wl_seat`, a
//! `wl_pointer` of ours, a `wl_data_device_manager` (version 3, for the actions) and a
//! `wl_data_device`. The compositor starts a drag only with the serial of the press of the button
//! that is still held, and winit does not give it: our pointer gets the same press, with its
//! serial. The source offers `text/uri-list`, copy only (Piero, 1/12: never a move towards
//! other programs). A thread of its own reads the queue (the source writes the list there, when
//! the other program asks for it); the requests go out from winit's thread.
//!
//! The source also offers a type of its own, with this process's number (`own_type`): over the
//! window, an offer of that type is our own drag back, taken (`accept`, copy, the only action the
//! source has) so that the compositor sends its positions and the drop; they go to the drag
//! inside (`super::Back`, read by `App::drag_input`). The drop is finished at once: what it does is
//! EyeCanSee's own paste. Offers of other programs are not taken: winit 0.30 takes nothing in.
//!
//! Tried on GNOME 50 (1/12, `rapporti/trascina-fuori-382-2026-12-01/`): the files arrive
//! copied in Files. mutter tells what is on the clipboard only to the last data device a program
//! made, which is this one: egui's reader gets it through X11, and without X11 it is read here
//! (`paste`).
//!
//! The same data device puts the image copied in the viewer on the clipboard (#430, `clip`); for
//! it a keyboard of ours too, which says whether the window has the keyboard, and with our pointer
//! gives the serial of the latest key or click (`State::latest`).

pub(crate) mod clip;
pub(crate) mod paste;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};

/// The left button, as Linux numbers it (`BTN_LEFT`).
const BTN_LEFT: u32 = 0x110;

/// What was bound, kept for the whole run.
struct Bound {
    conn: Connection,
    qh: QueueHandle<State>,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    surface: WlSurface,
    /// The serial of the press of the left button still held on the window, if one is.
    serial: Arc<Mutex<Option<u32>>>,
}

static BOUND: OnceLock<Bound> = OnceLock::new();
/// Tried once; the thread reading the queue, while it runs.
static TRIED: AtomicBool = AtomicBool::new(false);
static ALIVE: AtomicBool = AtomicBool::new(false);
/// What the compositor said of our drag, for the next frame, and the context to wake it.
static BACK: Mutex<Vec<super::Back>> = Mutex::new(Vec::new());
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// The type only this process offers, that tells its own drag over the window.
fn own_type() -> String {
    format!("application/x-eyecansee-drag-{}", std::process::id())
}

/// To the drag inside, at the next frame (also from `x11.rs`).
pub(super) fn tell(b: super::Back) {
    if let Ok(mut back) = BACK.lock() {
        back.push(b);
    }
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// What the compositor said since the last frame.
pub(super) fn take() -> Vec<super::Back> {
    BACK.lock().map(|mut b| std::mem::take(&mut *b)).unwrap_or_default()
}

/// Once, at the first frame: on a Wayland window, the thread that binds the protocols and reads
/// their events. Elsewhere (X11, the tests) nothing.
pub(super) fn bind(ctx: &egui::Context, frame: &eframe::Frame) {
    if TRIED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = CTX.set(ctx.clone());
    let Some((display, surface)) = handles(frame) else { return };
    crate::logging::spawn_named("drag-out", move || {
        if let Err(e) = run(display, surface) {
            log!("drag out: {e}; drags stay inside the window");
        }
        ALIVE.store(false, Ordering::SeqCst);
    });
}

/// Whether a drag can be handed to the compositor.
pub(super) fn ready() -> bool {
    ALIVE.load(Ordering::SeqCst) && BOUND.get().is_some()
}

/// The pointers of winit's `wl_display` and of the window's `wl_surface`, as numbers (they cross
/// to a thread); `None` if the window is not a Wayland one.
fn handles(frame: &eframe::Frame) -> Option<(usize, usize)> {
    let RawDisplayHandle::Wayland(display) = frame.display_handle().ok()?.as_raw() else { return None };
    let RawWindowHandle::Wayland(window) = frame.window_handle().ok()?.as_raw() else { return None };
    Some((display.display.as_ptr() as usize, window.surface.as_ptr() as usize))
}

fn run(display: usize, surface: usize) -> Result<(), String> {
    // SAFETY: winit's `wl_display`, open until the program closes; as a guest the backend never
    // closes it.
    let conn = Connection::from_backend(unsafe { Backend::from_foreign_display(display as *mut _) });
    // SAFETY: the `wl_surface` of eframe's window, made by winit through wayland-client: it lives
    // as long as the window, which lives until the program closes.
    let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface as *mut _) }.map_err(|e| format!("window surface: {e}"))?;
    let surface = WlSurface::from_id(&conn, id).map_err(|e| format!("window surface: {e}"))?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| format!("registry: {e}"))?;
    let qh = queue.handle();
    let seat = globals.bind::<WlSeat, State, ()>(&qh, 1..=7, ()).map_err(|e| format!("wl_seat: {e}"))?;
    let manager = globals.bind::<WlDataDeviceManager, State, ()>(&qh, 3..=3, ()).map_err(|e| format!("wl_data_device_manager 3: {e}"))?;
    let device = manager.get_data_device(&seat, &qh, ());
    let serial = Arc::new(Mutex::new(None));
    let mut state = State { serial: serial.clone(), pointer: None, keyboard: None, focus: false, latest: 0, offer: None, ours: false, own: own_type(), here: false, window: surface.id() };
    // Our pointer comes with the seat's capabilities; without it no serial, and `start` refuses.
    queue.roundtrip(&mut state).map_err(|e| format!("roundtrip: {e}"))?;
    let _ = BOUND.set(Bound { conn, qh, manager, device, surface, serial });
    ALIVE.store(true, Ordering::SeqCst);
    log!("drag out: ready (Wayland)");
    loop {
        queue.blocking_dispatch(&mut state).map_err(|e| format!("queue stopped: {e}"))?;
    }
}

/// The drag of the system with `files`, as a copy, from winit's thread.
pub(super) fn start(files: &[PathBuf]) -> Result<(), String> {
    let b = BOUND.get().ok_or("not bound")?;
    let serial = b.serial.lock().map_err(|_| "no serial")?.ok_or("no press of the button held")?;
    let source = b.manager.create_data_source(&b.qh, Source { list: super::uri_list(files).into(), over: AtomicBool::new(false) });
    source.offer(super::URI_LIST.into());
    source.offer(own_type());
    source.set_actions(DndAction::Copy);
    b.device.start_drag(Some(&source), &b.surface, None, serial);
    b.conn.flush().map_err(|e| format!("not sent: {e}"))
}

struct State {
    serial: Arc<Mutex<Option<u32>>>,
    pointer: Option<WlPointer>,
    /// Our keyboard; whether the window has it; the serial of the latest key, click or entry of
    /// the keyboard or the pointer, for the clipboard (`clip`).
    keyboard: Option<WlKeyboard>,
    focus: bool,
    latest: u32,
    /// What a drag that came over the window offers, destroyed when it leaves; whether it is
    /// ours (`own`, its type); whether ours was let go over the window.
    offer: Option<WlDataOffer>,
    ours: bool,
    own: String,
    here: bool,
    /// The window's own surface: its frame (title bar, borders) is drawn by sctk-adwaita in
    /// surfaces of their own, where positions are not the window's.
    window: ObjectId,
}

/// Whether a drag over a surface of ours is taken: ours back (`own_type` among its types), over
/// the window's content, not its frame (where a drop would land at a position of the frame).
fn taken(own_type: bool, content: bool) -> bool {
    own_type && content
}

impl State {
    fn forget_offer(&mut self) {
        if let Some(offer) = self.offer.take() {
            offer.destroy();
        }
        self.ours = false;
    }
}

/// The types an offer has: whether ours is among them, and those a paste can read (`paste`).
#[derive(Default)]
struct Types {
    own: AtomicBool,
    known: paste::Known,
}

/// A drag's list, and whether it ended (`dnd_finished` and `cancelled` may both come).
struct Source {
    list: Arc<str>,
    over: AtomicBool,
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = event {
            if c.contains(Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if c.contains(Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    /// Our pointer gets the presses on the window only: the serial of the left one, while held;
    /// of every press, release and entry, the latest, for the clipboard.
    fn event(state: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Button { serial, button, state: s, .. } => {
                state.input_serial(serial);
                if button == BTN_LEFT
                    && let Ok(mut held) = state.serial.lock()
                {
                    *held = matches!(s, WEnum::Value(ButtonState::Pressed)).then_some(serial);
                }
            }
            wl_pointer::Event::Enter { serial, .. } => state.input_serial(serial),
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    /// A drag over the window (ours coming back, or another program's) is not taken: winit 0.30
    /// takes nothing in on Wayland, and of drags this device only gives. What the clipboard offers
    /// is kept, for a paste egui's own reader gives nothing for (`paste`).
    fn event(state: &mut Self, _: &WlDataDevice, event: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_device::Event::Enter { serial, surface, x, y, id } => {
                state.forget_offer();
                let own = id.as_ref().is_some_and(|o| o.data::<Types>().is_some_and(|t| t.own.load(Ordering::SeqCst)));
                let content = surface.id() == state.window;
                if own && !content {
                    log!("drag out: over the window's frame, not taken");
                }
                if let Some(offer) = &id
                    && taken(own, content)
                {
                    offer.accept(serial, Some(state.own.clone()));
                    offer.set_actions(DndAction::Copy, DndAction::Copy);
                    state.ours = true;
                    tell(super::Back::Over(x as f32, y as f32));
                }
                state.offer = id;
            }
            wl_data_device::Event::Motion { x, y, .. } if state.ours => tell(super::Back::Over(x as f32, y as f32)),
            wl_data_device::Event::Leave => {
                if state.ours {
                    tell(super::Back::Left);
                }
                state.forget_offer();
            }
            wl_data_device::Event::Drop => {
                if state.ours
                    && let Some(offer) = state.offer.take()
                {
                    state.here = true;
                    tell(super::Back::Dropped);
                    offer.finish();
                    offer.destroy();
                }
                state.forget_offer();
            }
            wl_data_device::Event::Selection { id } => paste::selection(id),
            _ => {}
        }
    }

    wayland_client::event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Types::default()),
    ]);
}

impl Dispatch<WlDataOffer, Types> for State {
    fn event(_: &mut Self, _: &WlDataOffer, event: wl_data_offer::Event, types: &Types, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if mime_type == own_type() {
                types.own.store(true, Ordering::SeqCst);
            }
            types.known.note(&mime_type);
        }
    }
}

impl Dispatch<WlDataSource, Source> for State {
    /// The other program asks for the list (`send`), when the files are let go over it.
    fn event(state: &mut Self, source: &WlDataSource, event: wl_data_source::Event, data: &Source, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            // In a thread of its own: this one reads the compositor's events, and a program that
            // reads the list slowly, or never, must not hold them (audit 6/12 S.D2).
            wl_data_source::Event::Send { mime_type, fd } => {
                let list = Arc::clone(&data.list);
                crate::logging::spawn_named("drag-out-send", move || {
                    if let Err(e) = write_within(std::fs::File::from(fd), list.as_bytes(), IDLE) {
                        log!("drag out: {mime_type} not written: {e}");
                    }
                });
            }
            wl_data_source::Event::DndFinished | wl_data_source::Event::Cancelled => {
                if !data.over.swap(true, Ordering::SeqCst) {
                    let how = match (event, std::mem::take(&mut state.here)) {
                        (wl_data_source::Event::Cancelled, _) => "cancelled",
                        (_, true) => "let go over the window",
                        _ => "let go in another program",
                    };
                    log!("drag out: {how}");
                    tell(super::Back::Ended);
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(State: WlDataDeviceManager);

/// How long the other program may read nothing of the list before it is left.
const IDLE: std::time::Duration = std::time::Duration::from_secs(10);

/// `list` written to `file`, the other program's end of a pipe, never waiting more than `idle`
/// for it to read: a list longer than the pipe holds, to a program that does not read it, is left.
fn write_within(file: std::fs::File, mut list: &[u8], idle: std::time::Duration) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    never_waiting(&file)?;
    while !list.is_empty() {
        match (&file).write(list) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => list = &list[n..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if !ready_within(&file, libc::POLLOUT, idle)? {
                    return Err(Error::new(ErrorKind::TimedOut, format!("nothing read in {idle:?}")));
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Our end `file` of a pipe never holds a read or a write: they say `WouldBlock` instead.
fn never_waiting(file: &std::fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = file.as_raw_fd();
    // SAFETY: the flags of a descriptor `file` owns, open for the call.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    // SAFETY: as above.
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Waits at most `at_most` for the other end of the pipe (`POLLIN`, `POLLOUT`): `false` when it
/// did nothing. A signal ends the wait as if it had: the caller tries again.
fn ready_within(file: &std::fs::File, events: libc::c_short, at_most: std::time::Duration) -> std::io::Result<bool> {
    use std::os::fd::AsRawFd;
    let wait = i32::try_from(at_most.as_millis()).unwrap_or(i32::MAX);
    let mut ready = libc::pollfd { fd: file.as_raw_fd(), events, revents: 0 };
    // SAFETY: one `pollfd`, alive for the call.
    let n = unsafe { libc::poll(&mut ready, 1, wait) };
    if n < 0 {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::Interrupted { Ok(true) } else { Err(e) };
    }
    Ok(n > 0)
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::time::{Duration, Instant};

    /// A pipe as the other program makes it, blocking: (its end to read, ours to write).
    fn pipe() -> (std::fs::File, std::fs::File) {
        let mut fds = [0; 2];
        // SAFETY: two ints for the two ends, written by the call.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        // SAFETY: the two ends just made, owned here only.
        let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        (read.into(), write.into())
    }

    /// Audit 6/12 S.D2: a program that never read the list of a drag let go over it held the
    /// thread of the compositor's events for ever, once the list was more than a pipe holds (some
    /// hundreds of files). It is left after the time given.
    #[test]
    fn a_program_that_does_not_read_is_left() {
        let (_unread, ours) = pipe();
        let list = vec![b'a'; 1 << 20];
        let (tx, rx) = std::sync::mpsc::channel();
        let start = Instant::now();
        std::thread::spawn(move || tx.send(super::write_within(ours, &list, Duration::from_millis(200))));
        let written = rx.recv_timeout(crate::test_wait::limit(60));
        assert!(written.as_ref().is_ok_and(Result::is_err), "{written:?} after {:?}", start.elapsed());
    }

    /// The list arrives whole to a program that reads it, also one longer than a pipe holds.
    #[test]
    fn a_program_that_reads_gets_it_all() {
        let (mut theirs, ours) = pipe();
        let list: Vec<u8> = (0..1 << 20).map(|i: u32| (i % 251) as u8).collect();
        let sent = list.clone();
        let writer = std::thread::spawn(move || super::write_within(ours, &sent, crate::test_wait::limit(60)));
        let mut got = Vec::new();
        theirs.read_to_end(&mut got).unwrap();
        assert!(writer.join().unwrap().is_ok());
        assert!(got == list, "{} bytes of {}", got.len(), list.len());
    }

    /// #382: our drag back is taken only over the window's content: over its frame (title bar,
    /// borders, other surfaces) the positions are the frame's, and a drop there would land on
    /// whatever folder of the window is at that position. Another program's drag never.
    #[test]
    fn taken_only_over_the_content() {
        assert!(super::taken(true, true));
        assert!(!super::taken(true, false));
        assert!(!super::taken(false, true));
        assert!(!super::taken(false, false));
    }
}
