//! #448 on X11: the drag of the system (the XDND protocol), for files of the grid that leave the
//! window. winit 0.30 only takes drags in, so they go out on a connection of our own to the X
//! server, with a window of our own never shown: it owns `XdndSelection` and gives the list
//! (`text/uri-list`, copy only, as on Wayland). A thread follows the pointer until the button is
//! let go, tells the window under it, and stays to give the list to the program that asks; what
//! it does and when is in `course.rs`, without the server.
//!
//! The pointer is only looked at (`QueryPointer`), never grabbed: the button was pressed on
//! EyeCanSee's window, and until it is let go the server gives the pointer to that window alone
//! and shows its cursor everywhere. If EyeCanSee closes halfway the server lets go of it by itself.
//! The keyboard stays with the window too: Esc comes through egui (`App::drag_input`), Ctrl and
//! Shift are known all along.
//!
//! In a Wayland session, for a window that goes through Xwayland, nothing goes out, as before:
//! the pointer over the windows of Wayland is not known there.

mod course;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, WindowClass};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use course::{Answer, Course, Do, Formats, Target, Windows};

/// How often the pointer is looked at, and the messages read.
const TICK: Duration = Duration::from_millis(10);

/// What a request needs besides the list itself, more than enough.
const REQUEST_HEAD: usize = 64;

/// EyeCanSee's window, or `None` where nothing goes out (not X11).
static OURS: OnceLock<Option<u32>> = OnceLock::new();
/// The number of the latest drag; one more when it is given up, and its thread stops.
static TURN: AtomicU64 = AtomicU64::new(0);

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        XdndAware,
        XdndProxy,
        XdndSelection,
        XdndEnter,
        XdndPosition,
        XdndStatus,
        XdndLeave,
        XdndDrop,
        XdndFinished,
        XdndActionCopy,
        XdndActionMove,
        TARGETS,
        TIMESTAMP,
        LIST: b"text/uri-list",
    }
}

/// Once, at the first frame: EyeCanSee's window, if it is one of X11 in a session of X11.
pub(super) fn bind(frame: &eframe::Frame) {
    OURS.get_or_init(|| {
        let window = match frame.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(w) => u32::try_from(w.window).ok()?,
            RawWindowHandle::Xcb(w) => w.window.get(),
            _ => return None,
        };
        let set = |name, value: Option<&str>| std::env::var_os(name).is_some_and(|v| value.map_or(!v.is_empty(), |value| v == value));
        if set("WAYLAND_DISPLAY", None) || set("XDG_SESSION_TYPE", Some("wayland")) {
            log!("drag out: an X11 window in a Wayland session; drags stay inside the window");
            return None;
        }
        log!("drag out: ready (X11)");
        Some(window)
    });
}

/// Whether a drag can go out on X11.
pub(super) fn ready() -> bool {
    ours().is_some()
}

fn ours() -> Option<u32> {
    OURS.get().copied().flatten()
}

/// The drag of the system with `files`, as a copy; `scale`: pixels of the window for one of its
/// logical pixels. The connection too is made in the thread: a server far away or busy held the
/// window (audit 30/12 N04.10); one that fails ends the drag.
pub(super) fn start(files: &[PathBuf], scale: f32) -> Result<(), String> {
    let ours = ours().ok_or("no X11 window")?;
    let list = super::uri_list(files);
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    crate::logging::spawn_named("drag-out-x11", move || {
        if let Err(e) = Wire::open(list).and_then(|wire| wire.run(turn, ours, scale)) {
            log!("drag out: {e}; the drag is over");
            tell(turn, super::Back::Ended);
        }
    });
    Ok(())
}

/// The drag under way given up (Esc).
pub(super) fn cancel() {
    TURN.fetch_add(1, Ordering::SeqCst);
}

/// To the drag inside, unless it was given up or another one began.
fn tell(turn: u64, b: super::Back) {
    if TURN.load(Ordering::SeqCst) == turn {
        super::wayland::tell(b);
    }
}

/// The connection of a drag, closed at its end.
struct Wire {
    conn: RustConnection,
    atoms: Atoms,
    root: u32,
    /// Our window, never shown, that the messages come from and go to.
    source: u32,
    list: String,
    /// The time of the server when the selection was taken, and when that was here.
    taken: (u32, Instant),
}

impl Wire {
    /// The connection, our window and the selection of the drags, with the list ready to be asked.
    fn open(list: String) -> Result<Wire, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|e| format!("no connection to the X server: {e}"))?;
        // In one piece: a longer list would need `INCR`, for some hundred thousand files.
        let most = conn.maximum_request_bytes();
        if list.len() + REQUEST_HEAD > most {
            return Err(format!("the list of the files is too long for the X server ({} bytes, at most {most})", list.len()));
        }
        let root = conn.setup().roots.get(screen).ok_or("no X screen")?.root;
        let (atoms, source, time) = Self::window(&conn, root).map_err(|e| format!("our X window: {e}"))?;
        Ok(Wire { conn, atoms, root, source, list, taken: (time, Instant::now()) })
    }

    fn window(conn: &RustConnection, root: u32) -> Result<(Atoms, u32, u32), Box<dyn std::error::Error>> {
        let atoms = Atoms::new(conn)?.reply()?;
        let source = conn.generate_id()?;
        let aux = CreateWindowAux::new().override_redirect(1).event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, source, root, -10, -10, 1, 1, 0, WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT, &aux)?.check()?;
        // The time of the server, which a selection is taken with: that of a change of our own.
        conn.change_property8(PropMode::REPLACE, source, atoms.TIMESTAMP, AtomEnum::STRING, &[])?.check()?;
        let time = loop {
            if let Event::PropertyNotify(e) = conn.wait_for_event()? {
                break e.time;
            }
        };
        conn.set_selection_owner(source, atoms.XdndSelection, time)?.check()?;
        if conn.get_selection_owner(atoms.XdndSelection)?.reply()?.owner != source {
            return Err("another program is dragging".into());
        }
        Ok((atoms, source, time))
    }

    /// The drag, from here to its end.
    fn run(&self, turn: u64, ours: u32, scale: f32) -> Result<(), String> {
        let lost = |e: &dyn std::fmt::Display| format!("the X server: {e}");
        let mut course = Course::new(scale);
        loop {
            while let Some(e) = self.conn.poll_for_event().map_err(|e| lost(&e))? {
                self.event(&mut course, &e).map_err(|e| lost(&e))?;
            }
            if TURN.load(Ordering::SeqCst) != turn {
                course.cancel(false);
            }
            if course.held() {
                let p = self.conn.query_pointer(self.root).map_err(|e| lost(&e))?.reply().map_err(|e| lost(&e))?;
                let under = course::under(self, self.root, p.child, ours);
                course.see(under, (p.root_x, p.root_y), p.mask.contains(KeyButMask::BUTTON1), Instant::now());
            }
            course.tick(Instant::now());
            for d in course.todo() {
                self.carry_out(turn, d).map_err(|e| lost(&e))?;
            }
            self.conn.flush().map_err(|e| lost(&e))?;
            if let Some(how) = course.over() {
                log!("drag out: {how}");
                return Ok(());
            }
            std::thread::sleep(TICK);
        }
    }

    fn carry_out(&self, turn: u64, d: Do) -> Result<(), x11rb::errors::ConnectionError> {
        let a = &self.atoms;
        match d {
            Do::Tell(b) => {
                tell(turn, b);
                Ok(())
            }
            Do::Enter(t) => self.send(t, a.XdndEnter, course::enter(self.source, t, a.LIST)),
            Do::Position(t, at) => self.send(t, a.XdndPosition, course::position(self.source, at, self.time(), a.XdndActionCopy)),
            Do::Leave(t) => self.send(t, a.XdndLeave, [self.source, 0, 0, 0, 0]),
            Do::Drop(t) => self.send(t, a.XdndDrop, [self.source, 0, self.time(), 0, 0]),
        }
    }

    /// The time of the server now, a little behind at most: one ahead of it would be refused.
    fn time(&self) -> u32 {
        #[allow(clippy::cast_possible_truncation)]
        let since = self.taken.1.elapsed().as_millis() as u32;
        self.taken.0.wrapping_add(since)
    }

    /// A message to the window `t`. One that is gone gives an error among the events, left there.
    fn send(&self, t: Target, message: Atom, data: [u32; 5]) -> Result<(), x11rb::errors::ConnectionError> {
        self.conn.send_event(false, t.to, EventMask::NO_EVENT, ClientMessageEvent::new(32, t.window, message, data)).map(drop)
    }

    fn event(&self, course: &mut Course, e: &Event) -> Result<(), x11rb::errors::ConnectionError> {
        match e {
            Event::ClientMessage(m) if m.format == 32 => {
                let data = m.data.as_data32();
                if m.type_ == self.atoms.XdndStatus {
                    course.status(data[0], course::takes(&data, self.atoms.XdndActionMove), Instant::now());
                } else if m.type_ == self.atoms.XdndFinished {
                    course.finished(data[0]);
                }
            }
            Event::SelectionRequest(r) => self.give(r)?,
            Event::SelectionClear(c) if c.selection == self.atoms.XdndSelection => course.lost(),
            _ => {}
        }
        Ok(())
    }

    /// What a program asks of the selection (`course::answer`), written on its own window, and the
    /// word that it is there, or that it is not.
    fn give(&self, r: &SelectionRequestEvent) -> Result<(), x11rb::errors::ConnectionError> {
        let a = &self.atoms;
        // Programs older than the ICCCM name no property.
        let property = if r.property == x11rb::NONE { r.target } else { r.property };
        let formats = Formats { targets: a.TARGETS, timestamp: a.TIMESTAMP, list: a.LIST };
        let answer = if r.selection == a.XdndSelection { course::answer(r.target, &formats) } else { Answer::No };
        match answer {
            Answer::Formats => drop(self.conn.change_property32(PropMode::REPLACE, r.requestor, property, AtomEnum::ATOM, &[a.TARGETS, a.TIMESTAMP, a.LIST])?),
            Answer::Time => drop(self.conn.change_property32(PropMode::REPLACE, r.requestor, property, AtomEnum::INTEGER, &[self.taken.0])?),
            Answer::List => drop(self.conn.change_property8(PropMode::REPLACE, r.requestor, property, a.LIST, self.list.as_bytes())?),
            Answer::No => {}
        }
        let property = if answer == Answer::No { x11rb::NONE } else { property };
        let said = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property };
        self.conn.send_event(false, r.requestor, EventMask::NO_EVENT, said).map(drop)
    }

    /// The first number of a property of a window; `None` also if the window is gone.
    fn number(&self, window: u32, property: Atom, kind: AtomEnum) -> Option<u32> {
        self.conn.get_property(false, window, property, kind, 0, 1).ok()?.reply().ok()?.value32()?.next()
    }
}

impl Windows for Wire {
    fn look(&self, window: u32) -> Option<(u32, i16, i16)> {
        let p = self.conn.query_pointer(window).ok()?.reply().ok()?;
        Some((p.child, p.win_x, p.win_y))
    }

    fn aware(&self, window: u32) -> Option<u32> {
        self.number(window, self.atoms.XdndAware, AtomEnum::ATOM)
    }

    fn proxy(&self, window: u32) -> Option<u32> {
        self.number(window, self.atoms.XdndProxy, AtomEnum::WINDOW)
    }
}
