//! The windows the desktop opens for us (the print window, a file to choose) told which window is
//! ours, so that they open in front of it. On X11, KWin left them under it: EyeCanSee seemed to do
//! nothing (Kubuntu 24.04, 13/12: the print window 4 times out of 4, #385). Each window of
//! EyeCanSee is a process of its own (`new_window`), so one id is enough; eframe keeps the window
//! it made. On Wayland, where they open in front anyway, and on Windows nothing is said, as before.

#[cfg(target_os = "linux")]
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, WindowHandle, XlibWindowHandle};

/// Our window's X11 id, kept when it is made (`remember`).
#[cfg(target_os = "linux")]
static X11: std::sync::OnceLock<std::ffi::c_ulong> = std::sync::OnceLock::new();

/// At the making of the window (`app_start`).
#[cfg(target_os = "linux")]
pub(crate) fn remember(window: &impl HasWindowHandle) {
    if let Some(id) = window.window_handle().ok().and_then(|h| x11_id(h.as_raw())) {
        log!("window: {}", name(Some(id)));
        let _ = X11.set(id);
    }
}

/// Our window for the X server, if it is an X11 one.
#[cfg(target_os = "linux")]
pub(crate) fn x11() -> Option<u32> {
    X11.get().and_then(|&id| u32::try_from(id).ok())
}

/// Whether our window is an X11 one (`remember`); never on Windows.
pub(crate) fn is_x11() -> bool {
    #[cfg(target_os = "linux")]
    return X11.get().is_some();
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(target_os = "linux")]
fn x11_id(handle: RawWindowHandle) -> Option<std::ffi::c_ulong> {
    match handle {
        RawWindowHandle::Xlib(w) => Some(w.window),
        RawWindowHandle::Xcb(w) => Some(w.window.get().into()),
        _ => None,
    }
}

/// Our window as the portal wants it (`parent_window`); empty when it is not an X11 one.
#[cfg(target_os = "linux")]
pub(crate) fn portal() -> String {
    name(X11.get().copied())
}

#[cfg(target_os = "linux")]
fn name(id: Option<std::ffi::c_ulong>) -> String {
    id.map(|id| format!("x11:{id:x}")).unwrap_or_default()
}

/// The system's window to choose a file, ours behind it: the only place that makes one.
pub(crate) fn file_dialog() -> rfd::AsyncFileDialog {
    let dialog = rfd::AsyncFileDialog::new();
    #[cfg(target_os = "linux")]
    if let Some(&id) = X11.get() {
        return dialog.set_parent(&X11Window(id));
    }
    dialog
}

/// Our X11 window for `rfd`, which only reads its id.
#[cfg(target_os = "linux")]
struct X11Window(std::ffi::c_ulong);

#[cfg(target_os = "linux")]
impl HasWindowHandle for X11Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: an X11 handle is a number, with no memory behind it; the window lives as long as
        // the process.
        Ok(unsafe { WindowHandle::borrow_raw(XlibWindowHandle::new(self.0).into()) })
    }
}

#[cfg(target_os = "linux")]
impl HasDisplayHandle for X11Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) mod tests {
    use super::*;

    /// A made-up window, the same for every test: the id is kept once a process.
    pub(crate) const MADE_UP: &str = "x11:3800004";

    pub(crate) fn remember_made_up() {
        remember(&X11Window(0x3800004));
    }

    #[test]
    fn the_windows_id() {
        assert_eq!(x11_id(XlibWindowHandle::new(0x3800004).into()), Some(0x3800004));
        let xcb = raw_window_handle::XcbWindowHandle::new(std::num::NonZeroU32::new(0x3800004).unwrap());
        assert_eq!(x11_id(xcb.into()), Some(0x3800004));
        let mut made_up = 0u8;
        let wayland = raw_window_handle::WaylandWindowHandle::new(std::ptr::NonNull::from(&mut made_up).cast());
        assert_eq!(x11_id(wayland.into()), None, "Wayland: nothing said, as before");
        assert_eq!((name(Some(0x3800004)).as_str(), name(None).as_str()), (MADE_UP, ""));
    }

    /// The window to choose a file knows ours.
    #[test]
    fn a_file_window_in_front_of_ours() {
        remember_made_up();
        let said = format!("{:?}", file_dialog());
        assert!(said.contains(&format!("{:?}", XlibWindowHandle::new(0x3800004))), "{said}");
    }

    /// Every window to choose a file is made here: one made elsewhere would open under ours.
    #[test]
    fn file_windows_made_only_here() {
        let mut dirs = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(dir) = dirs.pop() {
            for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("window_parent.rs") {
                    assert!(!std::fs::read_to_string(&path).unwrap().contains("FileDialog::new"), "{path:?}: window_parent::file_dialog");
                }
            }
        }
    }
}
