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
//! copied in Files, and the clipboard keeps working with this second data device.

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

fn tell(b: super::Back) {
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
    let mut state = State { serial: serial.clone(), pointer: None, offer: None, ours: false, own: own_type(), here: false, window: surface.id() };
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
    let source = b.manager.create_data_source(&b.qh, Source { list: super::uri_list(files), over: AtomicBool::new(false) });
    source.offer(super::URI_LIST.into());
    source.offer(own_type());
    source.set_actions(DndAction::Copy);
    b.device.start_drag(Some(&source), &b.surface, None, serial);
    b.conn.flush().map_err(|e| format!("not sent: {e}"))
}

struct State {
    serial: Arc<Mutex<Option<u32>>>,
    pointer: Option<WlPointer>,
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

/// The types an offer has: whether ours is among them.
#[derive(Default)]
struct Types(AtomicBool);

/// A drag's list, and whether it ended (`dnd_finished` and `cancelled` may both come).
struct Source {
    list: String,
    over: AtomicBool,
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = event
            && c.contains(Capability::Pointer)
            && state.pointer.is_none()
        {
            state.pointer = Some(seat.get_pointer(qh, ()));
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    /// Our pointer gets the presses on the window only: the serial of the left one, while held.
    fn event(state: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, button: BTN_LEFT, state: s, .. } = event
            && let Ok(mut held) = state.serial.lock()
        {
            *held = matches!(s, WEnum::Value(ButtonState::Pressed)).then_some(serial);
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    /// A drag over the window (ours coming back, or another program's) is not taken: winit 0.30
    /// takes nothing in on Wayland, and this device only gives. What the clipboard offers is
    /// left to egui's own device.
    fn event(state: &mut Self, _: &WlDataDevice, event: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_device::Event::Enter { serial, surface, x, y, id } => {
                state.forget_offer();
                let own = id.as_ref().is_some_and(|o| o.data::<Types>().is_some_and(|t| t.0.load(Ordering::SeqCst)));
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
            wl_data_device::Event::Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }

    wayland_client::event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Types::default()),
    ]);
}

impl Dispatch<WlDataOffer, Types> for State {
    fn event(_: &mut Self, _: &WlDataOffer, event: wl_data_offer::Event, types: &Types, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && mime_type == own_type()
        {
            types.0.store(true, Ordering::SeqCst);
        }
    }
}

impl Dispatch<WlDataSource, Source> for State {
    /// The other program asks for the list (`send`), when the files are let go over it.
    fn event(state: &mut Self, source: &WlDataSource, event: wl_data_source::Event, data: &Source, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                if let Err(e) = std::fs::File::from(fd).write_all(data.list.as_bytes()) {
                    log!("drag out: {mime_type} not written: {e}");
                }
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

#[cfg(test)]
mod tests {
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
