//! Linux: the open window brought to the front when a later start hands it an address (#368).
//! On Wayland a window comes forward only with an activation token (xdg-activation-v1): the
//! program that starts EyeCanSee (a file manager) gives one in `XDG_ACTIVATION_TOKEN`, the start
//! hands it over with the address (`single.rs`), and here the copy open activates its window with
//! it, as Firefox and GTK (`gtk_window_present`) do. winit 0.30 uses a token only for a window
//! being made, and its `focus_window` does nothing on Wayland: the request goes out on winit's own
//! connection to the compositor, through a queue of its own. With no token, or one the request
//! could not use, the window asks for attention instead (GNOME: "EyeCanSee is ready"; KDE: the
//! task bar entry lights up). X11 keeps `ViewportCommand::Focus` (`messages.rs`, `on_open`).

use std::sync::{Mutex, OnceLock};

use eframe::egui::{self, Context};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

/// What the window does for an address handed over.
#[derive(Debug, PartialEq)]
enum Way {
    /// Wayland, with a token: activated with it.
    Activate(String),
    /// Wayland, no token: it asks for attention.
    Attention,
    /// Not Wayland (or no window, as in the tests): `ViewportCommand::Focus` does it.
    Nothing,
}

fn way(wayland: bool, token: Option<String>) -> Way {
    match (wayland, token) {
        (false, _) => Way::Nothing,
        (true, Some(token)) => Way::Activate(token),
        (true, None) => Way::Attention,
    }
}

/// The window brought to the front with `token`, the newest handed over (`App::answer_handed`).
pub(crate) fn bring(ctx: &Context, frame: &eframe::Frame, token: Option<String>) {
    let handles = wayland(frame);
    match way(handles.is_some(), token) {
        Way::Nothing => {}
        Way::Attention => {
            log!("window to the front: no activation token, attention asked");
            attention(ctx);
        }
        Way::Activate(token) => {
            let Some((display, surface)) = handles else { return };
            // On a thread of its own: binding the protocol waits for the compositor, and this is
            // winit's thread, which may hold the connection's reading.
            let ctx = ctx.clone();
            crate::logging::spawn_named("window-front", move || match activate(display, surface, &token) {
                Ok(()) => log!("window to the front: activated with the token handed over"),
                Err(e) => {
                    log!("window to the front: {e}, attention asked");
                    attention(&ctx);
                    ctx.request_repaint();
                }
            });
        }
    }
}

fn attention(ctx: &Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
}

/// The pointers of winit's `wl_display` and of the window's `wl_surface`, as numbers (they cross
/// to a thread); `None` if the window is not a Wayland one.
fn wayland(frame: &eframe::Frame) -> Option<(usize, usize)> {
    let RawDisplayHandle::Wayland(display) = frame.display_handle().ok()?.as_raw() else { return None };
    let RawWindowHandle::Wayland(window) = frame.window_handle().ok()?.as_raw() else { return None };
    Some((display.display.as_ptr() as usize, window.surface.as_ptr() as usize))
}

/// xdg-activation bound once on winit's connection, on a queue of its own (the protocol sends
/// no events: nothing to read there). Kept for the whole run: dropped, the queue would leave its
/// objects without one.
struct Bound {
    conn: Connection,
    global: XdgActivationV1,
    _queue: EventQueue<Quiet>,
}

/// `None` inside: the compositor has no xdg-activation, or the binding failed (said once).
static BOUND: OnceLock<Option<Mutex<Bound>>> = OnceLock::new();

fn activate(display: usize, surface: usize, token: &str) -> Result<(), String> {
    let bound = BOUND.get_or_init(|| bind(display).map_err(|e| log!("window to the front: {e}")).ok().map(Mutex::new));
    let Some(bound) = bound else { return Err("xdg-activation not available".into()) };
    let bound = bound.lock().map_err(|_| "xdg-activation not available".to_string())?;
    // SAFETY: `surface` is the `wl_surface` of eframe's window, made by winit through
    // wayland-client: it lives as long as the window, which lives until the program closes.
    let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface as *mut _) }.map_err(|e| format!("window surface: {e}"))?;
    let surface = WlSurface::from_id(&bound.conn, id).map_err(|e| format!("window surface: {e}"))?;
    bound.global.activate(token.to_owned(), &surface);
    bound.conn.flush().map_err(|e| format!("request not sent: {e}"))
}

fn bind(display: usize) -> Result<Bound, String> {
    // SAFETY: `display` is winit's `wl_display`, open until the program closes; as a guest
    // the backend never closes it.
    let conn = Connection::from_backend(unsafe { Backend::from_foreign_display(display as *mut _) });
    let (globals, queue) = registry_queue_init::<Quiet>(&conn).map_err(|e| format!("registry: {e}"))?;
    let global = globals.bind::<XdgActivationV1, Quiet, ()>(&queue.handle(), 1..=1, ()).map_err(|e| format!("xdg-activation: {e}"))?;
    Ok(Bound { conn, global, _queue: queue })
}

/// The state of the queue of its own: the events of the registry (new screens) are left there.
struct Quiet;

impl Dispatch<WlRegistry, GlobalListContents> for Quiet {
    fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

wayland_client::delegate_noop!(Quiet: ignore XdgActivationV1);

#[cfg(test)]
mod tests {
    use super::Way;

    /// #368: on Wayland the token activates the window, without one it asks for attention; on
    /// X11 (and with no window) nothing here, `ViewportCommand::Focus` does it.
    #[test]
    fn the_way_to_the_front() {
        assert_eq!(super::way(true, Some("t".into())), Way::Activate("t".into()));
        assert_eq!(super::way(true, None), Way::Attention);
        assert_eq!(super::way(false, Some("t".into())), Way::Nothing);
        assert_eq!(super::way(false, None), Way::Nothing);
    }
}
