//! Files of the grid dragged out of the window to another program (#382): a file manager, the
//! desktop, an image viewer, a browser, a slicer. Inside the window the drag stays EyeCanSee's
//! own (#362, `drag.rs`); once the pointer leaves the window with the button still held, the same
//! items go on as a drag of the system, and the drag inside is over. Always a copy (Piero, 1/12).
//! Only items of this computer (`Store::local_file`: its disks, and what the desktop mounts with
//! gvfs), folders too; from a phone connected directly or a server nothing goes out, and the
//! status bar says to copy them to the computer first. On Linux with Wayland (`wayland.rs`) and with
//! X11 (`x11.rs`, #448), and on Windows (`ole.rs`).
//!
//! On Wayland, brought back over the window, the system's drag is ours again, as in GNOME Files
//! and Dolphin: the window takes the offer of its own source, and the compositor's positions and
//! drop lead the drag of #362 (frames, label, springs, scrolling, the drop a `paste_dropped`); out
//! again, it is still the system's. During it the keyboard is the compositor's (Esc cancels the drag there): Ctrl
//! and Shift are read when the window has the keyboard back after the drop (winit says the keys held
//! on `wl_keyboard.enter`), waiting at most `KEYS_WAIT`.
//!
//! On X11 the same, but for the keyboard and the pointer, which stay with the window all along: Esc
//! gives the drag up here, Ctrl and Shift are known at once, and the pointer's shape over the other
//! programs is this window's (`Back::Takes`).

use std::path::PathBuf;

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect};

use crate::App;
use crate::drag::Drag;
use crate::source::Store;

#[cfg(windows)]
mod ole;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;

/// The image copied in the viewer offered on the clipboard on Wayland (#430).
#[cfg(target_os = "linux")]
pub(crate) use wayland::clip as wayland_clip;
/// The clipboard read from the same device, where egui's reader cannot (FLACLI).
#[cfg(target_os = "linux")]
pub(crate) use wayland::paste as wayland_paste;

/// The format the other programs read: the `file://` addresses of the items.
#[cfg(target_os = "linux")]
const URI_LIST: &str = "text/uri-list";

/// Seconds the status bar keeps the message about phones and servers.
const NOTE_SECS: f64 = 8.0;

/// Seconds a drop over the window waits for the keyboard to come back, to read Ctrl and Shift.
const KEYS_WAIT: f64 = 0.5;

/// What the compositor says of the drag handed to it; on X11, what our own thread sees of it.
// Only the code of Linux builds these; elsewhere they stay unused.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Back {
    /// Over the window, at this position (its logical pixels).
    Over(f32, f32),
    /// Out of the window again.
    Left,
    /// Let go over the window.
    Dropped,
    /// Let go in another program, or cancelled (Esc).
    Ended,
    /// Out of the window, whether what is under the pointer takes the files (X11 only: elsewhere
    /// the system shapes the pointer).
    Takes(bool),
}

/// The drag handed to the system: its items, and where it is over the window.
pub(crate) struct Handed {
    paths: Vec<String>,
    base: String,
    over: Option<Pos2>,
    /// When it was let go over the window (`egui` time).
    dropped: Option<f64>,
    /// The latest `Back::Takes`.
    takes: Option<bool>,
}

/// What leads the drag inside while the system has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Guide {
    /// Over the window, the button held.
    Over(Option<Pos2>),
    /// Let go, waiting for the keyboard.
    Wait,
    /// Let go, at this position.
    Dropped(Option<Pos2>),
}

/// Whether a drop over the window can go on: the keyboard is back (its keys are known), or it
/// waited `KEYS_WAIT` seconds.
pub(crate) fn keys_known(focused: bool, waited: f64) -> bool {
    focused || waited >= KEYS_WAIT
}

/// What became of a drag outside the window.
#[derive(Debug, PartialEq)]
pub(crate) enum Out {
    /// Not outside, or nothing to do there: the drag inside goes on as before.
    Inside,
    /// Handed to the system: the drag inside is over.
    Handed,
    /// Outside, with items of a phone or a server: the drag inside goes on.
    Refused,
}

/// Whether the pointer is out of the window (`viewport`): at a position outside it, or at none
/// after `PointerGone`. GNOME gave either (1/12, P1 and P2).
pub(crate) fn outside(viewport: Rect, latest: Option<Pos2>) -> bool {
    latest.is_none_or(|p| !viewport.contains(p))
}

/// The paths on this computer of all `paths` of `store`, or `None` when they are not there (a
/// phone connected directly, a server).
pub(crate) fn local_files(store: &Store, paths: &[String]) -> Option<Vec<PathBuf>> {
    paths.iter().map(|p| store.local_file(p)).collect()
}

/// `files` as `text/uri-list`: a `file://` address each, percent-encoded but for the letters,
/// digits, `-._~` and `/`, every line ending in CRLF (RFC 2483).
#[cfg(target_os = "linux")]
fn uri_list(files: &[PathBuf]) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut s = String::new();
    for f in files {
        s.push_str("file://");
        for &b in f.as_os_str().as_bytes() {
            if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
                s.push(b as char);
            } else {
                s.push_str(&format!("%{b:02X}"));
            }
        }
        s.push_str("\r\n");
    }
    s
}

/// `path` as Windows programs read it in `CF_HDROP`: backslashes, and no `\\?\` in front
/// (`Store::local_file` gives it; File Explorer copied without it, 2/12), a network share's
/// `\\?\UNC\` back to `\\` (`source::shown_path`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn hdrop_path(path: &str) -> String {
    crate::source::shown_path(&path.replace('/', "\\")).into_owned()
}

/// The `CF_HDROP` block of `paths`: a `DROPFILES` (where the list starts, no point, wide
/// characters), then each path in UTF-16 with its zero, and one more zero at the end.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn hdrop_bytes(paths: &[String]) -> Vec<u8> {
    // pFiles (u32), pt (two i32), fNC and fWide (BOOL, i32 each).
    const HEAD: u32 = 20;
    let mut b = Vec::new();
    for v in [HEAD, 0, 0, 0, 1] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for p in paths {
        for u in p.encode_utf16().chain([0]) {
            b.extend_from_slice(&u.to_le_bytes());
        }
    }
    b.extend_from_slice(&[0, 0]);
    b
}

/// Pixels of 32 bits (blue, green, red, alpha) made opaque when every alpha is 0: Windows gives
/// photo thumbnails so, and beside the pointer they would not show (#382).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn opaque_without_alpha(pixels: &mut [u8]) {
    if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        for p in pixels.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
    }
}

/// For egui, once the system took the drag: the left button let go at `pos` (the system took
/// the real release; without it egui thinks the button held until the next click, 1/12 P1),
/// then the pointer gone, as it is out of the window.
pub(crate) fn release_events(pos: Pos2) -> [Event; 2] {
    [Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }, Event::PointerGone]
}

/// Once, at the first frames: what the drag of the system needs, where there is one.
pub(crate) fn bind(ctx: &egui::Context, frame: &eframe::Frame) {
    #[cfg(target_os = "linux")]
    {
        wayland::bind(ctx, frame);
        x11::bind(frame);
    }
    #[cfg(windows)]
    ole::bind();
    #[cfg(not(target_os = "linux"))]
    let _ = (ctx, frame);
}

impl App {
    /// `raw_input_hook`, first: the release egui did not see, after a drag handed to the system;
    /// what the compositor said of it since.
    pub(crate) fn drag_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(pos) = self.drag.release_at.take() {
            raw.events.splice(0..0, release_events(pos));
        }
        if self.out_on_x11() {
            self.drag_input_x11(raw);
        }
        #[allow(unused_mut)]
        let mut back = system_back();
        #[cfg(test)]
        back.append(&mut self.drag.out_events);
        for b in back {
            self.on_back(ctx, raw, b);
        }
    }

    /// On X11 the pointer and the keyboard stay the window's while the button is held. The pointer
    /// gone is then really out of what is seen of the window, also over another one that covers it
    /// in part, where the positions that follow are inside this one. Esc gives up the drag handed
    /// over, and does nothing else.
    fn drag_input_x11(&mut self, raw: &mut egui::RawInput) {
        if let Some(d) = &mut self.drag.now {
            d.gone = raw.events.iter().any(|e| matches!(e, Event::PointerGone));
        }
        if !self.drag.handed.as_ref().is_some_and(|h| h.dropped.is_none()) {
            return;
        }
        let esc = |e: &Event| matches!(e, Event::Key { key: egui::Key::Escape, pressed: true, .. });
        if raw.events.iter().any(esc) {
            raw.events.retain(|e| !esc(e));
            #[cfg(target_os = "linux")]
            x11::cancel();
            self.drag.handed = None;
            self.drag.now = None;
        }
    }

    /// In `drag_end`, the drag out of the window: on X11 the pointer says whether the files are
    /// taken where it is.
    pub(crate) fn drag_out_pointer(&self, ctx: &egui::Context) {
        if let Some(takes) = self.drag.handed.as_ref().and_then(|h| h.takes) {
            ctx.set_cursor_icon(if takes { egui::CursorIcon::Copy } else { egui::CursorIcon::NoDrop });
        }
    }

    /// The window is one of X11, and drags go out of it.
    fn out_on_x11(&self) -> bool {
        #[cfg(test)]
        let tried = self.drag.out_x11;
        #[cfg(not(test))]
        let tried = false;
        tried || system_x11()
    }

    fn on_back(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput, b: Back) {
        let Some(h) = &mut self.drag.handed else { return };
        match b {
            Back::Over(x, y) => {
                let at = Pos2::new(x, y) / ctx.zoom_factor();
                raw.events.push(Event::PointerMoved(at));
                h.over = Some(at);
                if self.drag.now.is_none() {
                    log!("drag out: back over the window");
                    self.drag.now = Some(Drag::new(h.paths.clone(), h.base.clone()));
                }
            }
            Back::Left => {
                raw.events.push(Event::PointerGone);
                h.over = None;
                self.drag.now = None;
            }
            Back::Dropped => h.dropped = Some(ctx.input(|i| i.time)),
            Back::Takes(takes) => h.takes = Some(takes),
            // After a drop over the window, `drag_end` ends it.
            Back::Ended if h.dropped.is_some() => {}
            Back::Ended => {
                self.drag.handed = None;
                self.drag.now = None;
            }
        }
    }

    /// In `drag_end`: while the system has the drag, where it is over the window and whether it
    /// was let go; `None` when it does not have it.
    pub(crate) fn drag_guided(&mut self, ctx: &egui::Context) -> Option<Guide> {
        let h = self.drag.handed.as_ref()?;
        let Some(since) = h.dropped else { return Some(Guide::Over(h.over)) };
        let (focused, now) = ctx.input(|i| (i.focused, i.time));
        if !keys_known(focused, now - since) {
            ctx.request_repaint();
            return Some(Guide::Wait);
        }
        let at = h.over;
        self.drag.handed = None;
        Some(Guide::Dropped(at))
    }

    /// In `drag_end`, the button still held (`down`) and the pointer at `pos`: out of the window,
    /// the drag `d` goes on as the system's, or the status bar says why not.
    pub(crate) fn drag_out(&mut self, ctx: &egui::Context, d: &mut Drag, pos: Option<Pos2>, down: bool) -> Out {
        d.last = pos.or(d.last);
        let (viewport, latest, now) = ctx.input(|i| (i.viewport_rect(), i.pointer.latest_pos(), i.time));
        if !down || !(d.gone || outside(viewport, latest)) {
            d.told = false;
            return Out::Inside;
        }
        if d.out_failed || !self.out_ready() {
            return Out::Inside;
        }
        // Another place opened meanwhile: the paths of the items would be read as its own (R03.3).
        if d.base != self.base {
            return Out::Inside;
        }
        let Some(files) = self.loader.as_ref().and_then(|l| local_files(&l.store(), &d.paths)).filter(|_| !self.originals_in_use()) else {
            if !d.told {
                d.told = true;
                let id = self.out_refused_id();
                log!("drag out: {id}, nothing handed over");
                self.status.status_note = Some(crate::save_dialogs::plain(&self.i18n.t(id)));
                self.status.note_until = Some(now + NOTE_SECS);
            }
            return Out::Refused;
        };
        // Pixels of the window for one of its logical pixels, without the zoom of the program.
        let scale = ctx.pixels_per_point() / ctx.zoom_factor();
        match self.out_start(&files, scale) {
            Ok(()) => {
                log!("drag out: {} items handed to the system, as a copy", files.len());
                self.drag.release_at = Some(d.last.unwrap_or(viewport.center()));
                self.drag.handed = Some(Handed { paths: d.paths.clone(), base: d.base.clone(), over: None, dropped: None, takes: None });
                ctx.request_repaint();
                Out::Handed
            }
            Err(e) => {
                log!("drag out: {e}; the drag stays inside the window");
                d.out_failed = true;
                Out::Inside
            }
        }
    }

    /// Why nothing goes out of the window (`Out::Refused`): the originals being destroyed, which the
    /// other program would read, or items not on this computer.
    pub(crate) fn out_refused_id(&self) -> &'static str {
        if self.originals_in_use() { "tb-off-busy" } else { "drag-out-local" }
    }

    fn out_ready(&self) -> bool {
        #[cfg(test)]
        if self.drag.out_test.is_some() {
            return true;
        }
        system_ready()
    }

    fn out_start(&mut self, files: &[PathBuf], scale: f32) -> Result<(), String> {
        #[cfg(test)]
        if let Some(handed) = &mut self.drag.out_test {
            handed.extend_from_slice(files);
            return Ok(());
        }
        system_start(files, scale)
    }
}

#[cfg(target_os = "linux")]
fn system_x11() -> bool {
    x11::ready()
}

#[cfg(not(target_os = "linux"))]
fn system_x11() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn system_ready() -> bool {
    wayland::ready() || x11::ready()
}

#[cfg(target_os = "linux")]
fn system_start(files: &[PathBuf], scale: f32) -> Result<(), String> {
    if x11::ready() { x11::start(files, scale) } else { wayland::start(files) }
}

#[cfg(target_os = "linux")]
fn system_back() -> Vec<Back> {
    wayland::take()
}

#[cfg(windows)]
fn system_ready() -> bool {
    ole::ready()
}

#[cfg(windows)]
fn system_start(files: &[PathBuf], _: f32) -> Result<(), String> {
    ole::start(files)
}

/// On Windows the drag of the system ends inside `system_start`; its end comes at the next frame.
#[cfg(windows)]
fn system_back() -> Vec<Back> {
    if ole::take_ended() { vec![Back::Ended] } else { Vec::new() }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_back() -> Vec<Back> {
    Vec::new()
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_ready() -> bool {
    false
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_start(_: &[PathBuf], _: f32) -> Result<(), String> {
    Err("no drag of the system here".into())
}

#[cfg(test)]
mod tests {
    use super::{Back, keys_known, local_files, outside, release_events};
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::drag::tests::{cells, drag_to};
    use eframe::egui::{CursorIcon, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

    /// #382: out of the window is a position outside it, or none (`PointerGone`).
    #[test]
    fn out_of_the_window() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
        assert!(!outside(window, Some(pos2(640.0, 400.0))));
        assert!(!outside(window, Some(pos2(0.0, 0.0))));
        assert!(outside(window, Some(pos2(1300.0, 400.0))));
        assert!(outside(window, Some(pos2(640.0, -3.0))));
        assert!(outside(window, None));
    }

    /// #382: the addresses other programs read, encoded, one a line with CRLF; a folder without
    /// its final "/".
    #[test]
    #[cfg(target_os = "linux")]
    fn the_list_for_other_programs() {
        let files: Vec<std::path::PathBuf> = ["/home/me/Bees on flowers.webm", "/home/me/Trip #2 (sea)/è.jpg", "/run/media/me/Disk/Album"].iter().map(std::path::PathBuf::from).collect();
        let list = super::uri_list(&files);
        assert_eq!(list, "file:///home/me/Bees%20on%20flowers.webm\r\nfile:///home/me/Trip%20%232%20%28sea%29/%C3%A8.jpg\r\nfile:///run/media/me/Disk/Album\r\n");
    }

    /// #382: only items of this computer go out, folders too; none of a server.
    #[test]
    #[cfg_attr(windows, ignore = "the folder of the test written the Linux way, not tried on Windows")]
    fn only_files_of_the_computer() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();
        let dir = std::env::temp_dir();
        let here = crate::source::open(&format!("{}/", dir.display())).unwrap();
        let (a, sub) = (format!("{}a.png", here.dir), format!("{}sub/", here.dir));
        let got = local_files(&here.op, &[a, sub]).expect("files of the computer");
        assert_eq!(got, vec![dir.join("a.png"), dir.join("sub")]);
        let server = crate::source::open("ftp://me:x@127.0.0.1:9/album/").unwrap();
        assert!(local_files(&server.op, &["album/a.png".to_string()]).is_none(), "a server's file handed over");
    }

    /// #382 on Windows: the paths in `CF_HDROP` without `\\?\`, a share as `\\server`.
    #[test]
    fn the_paths_windows_programs_read() {
        assert_eq!(super::hdrop_path(r"\\?\C:\Users\me\Trip #2 (sea)\è.jpg"), r"C:\Users\me\Trip #2 (sea)\è.jpg");
        assert_eq!(super::hdrop_path(r"\\?\UNC\nas\photos\a.png"), r"\\nas\photos\a.png");
        assert_eq!(super::hdrop_path("C:/Users/me/Album"), r"C:\Users\me\Album");
        assert_eq!(super::hdrop_path(r"D:\a b.png"), r"D:\a b.png");
    }

    /// #382 on Windows: `DROPFILES` (list at byte 20, wide characters), then each path in UTF-16
    /// with its zero, and a last zero.
    #[test]
    fn the_list_windows_programs_read() {
        let b = super::hdrop_bytes(&["C:\\è".to_string(), "D:\\🐝".to_string()]);
        let head: Vec<u32> = b[..20].chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(head, [20, 0, 0, 0, 1]);
        let wide: Vec<u16> = b[20..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let want: Vec<u16> = "C:\\è\0D:\\🐝\0\0".encode_utf16().collect();
        assert_eq!(wide, want);
    }

    /// #382 on Windows: a thumbnail without transparency made opaque; one with it left as it is.
    #[test]
    fn a_thumbnail_that_shows() {
        let mut photo = vec![10, 20, 30, 0, 40, 50, 60, 0];
        super::opaque_without_alpha(&mut photo);
        assert_eq!(photo, [10, 20, 30, 255, 40, 50, 60, 255]);
        let mut icon = vec![10, 20, 30, 0, 40, 50, 60, 128];
        super::opaque_without_alpha(&mut icon);
        assert_eq!(icon, [10, 20, 30, 0, 40, 50, 60, 128]);
    }

    /// #382: the release given to egui at the last position, then the pointer gone.
    #[test]
    fn the_release_egui_did_not_see() {
        let [up, gone] = release_events(pos2(1279.0, 300.0));
        assert_eq!(up, Event::PointerButton { pos: pos2(1279.0, 300.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        assert_eq!(gone, Event::PointerGone);
    }

    fn click(h: &mut Harness, at: Pos2, mods: Modifiers) {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: mods };
        h.frame(vec![Event::ModifiersChanged(mods), Event::PointerMoved(at)]);
        h.frame(vec![button(true)]);
        h.frame(vec![button(false)]);
        h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// #382: a folder and a photo dragged past the right edge with the button held go to the
    /// system (the drag inside ends, nothing is moved), and egui gets the release at the last
    /// position; another photo the same when the pointer is just gone (GNOME, P2 of 1/12).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dragged_out_of_the_window() {
        if own_folder("drag_out::tests::dragged_out_of_the_window") {
            return;
        }
        let dir = folder("drag-out", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 2 && a.listings.get(&a.dir).is_some_and(|l| l.as_ref().is_ok_and(|l| l.dirs.len() == 1)), "the folder and sub/ listed");
        h.frame(Vec::new());
        h.app.drag.out_test = Some(Vec::new());
        let c = cells(&h);
        assert_eq!(c.len(), 3, "sub/, a.png, b.png: {c:?}");
        click(&mut h, c[0].center(), Modifiers::COMMAND);
        click(&mut h, c[1].center(), Modifiers::COMMAND);
        drag_to(&mut h, c[1].center(), c[1].center() + vec2(40.0, 0.0));
        assert!(h.app.drag.now.is_some(), "the drag did not start");
        let out = pos2(1300.0, 300.0);
        h.frame(vec![Event::PointerMoved(out)]);
        let mut handed = h.app.drag.out_test.replace(Vec::new()).unwrap();
        handed.sort();
        assert_eq!(handed, vec![dir.join("a.png"), dir.join("sub")]);
        assert!(h.app.drag.now.is_none(), "the drag inside goes on");
        assert_eq!(h.app.drag.release_at, Some(out));
        h.frame(Vec::new());
        let (down, latest) = h.ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        assert!(!down && latest.is_none() && h.app.drag.release_at.is_none(), "egui still holds the button: down {down}, at {latest:?}");
        assert!(dir.join("a.png").exists() && dir.join("sub").is_dir() && h.app.transfer.is_none(), "something was moved");
        // b.png: the pointer gone at the edge.
        h.frame(vec![Event::PointerMoved(c[2].center())]);
        let edge = pos2(1270.0, c[2].center().y);
        drag_to(&mut h, c[2].center(), edge);
        h.frame(vec![Event::PointerGone]);
        assert_eq!(h.app.drag.out_test.as_deref(), Some(&[dir.join("b.png")][..]));
        assert_eq!(h.app.drag.release_at, Some(edge));
        h.frame(Vec::new());
        assert!(!h.ctx.input(|i| i.pointer.primary_down()), "egui still holds the button");
    }

    /// #382: photos of a server stay inside: out of the window the status bar says to copy them
    /// to the computer first, and the drag goes on. Where there is no drag of the system nothing
    /// changes outside the window and nothing is said.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_servers_files_stay_inside() {
        if own_folder("drag_out::tests::a_servers_files_stay_inside") {
            return;
        }
        use crate::audit_family_1::fake_ftp;
        let local = folder("drag-out-server", &["x.png"]);
        let png = std::fs::read(local.join("x.png")).unwrap();
        let mut tree = fake_ftp::Tree::default();
        tree.folder("/album", &[("a.png", &png)]);
        let (target, _tree) = fake_ftp::start(tree);
        let mut h = Harness::new(&local);
        let ctx = h.ctx.clone();
        h.app.open_source(&ctx, &format!("ftp://tester:x@127.0.0.1:{}/album/", target.port));
        h.until(|a| a.base.starts_with("ftp://") && a.files().len() == 1, "the server's album listed");
        h.frame(Vec::new());
        let c = cells(&h);
        // No drag of the system.
        drag_to(&mut h, c[0].center(), c[0].center() + vec2(40.0, 40.0));
        h.frame(vec![Event::PointerMoved(pos2(1300.0, 300.0))]);
        assert!(h.app.drag.now.is_some() && h.app.status.status_note.is_none(), "outside the window without a drag of the system");
        h.frame(vec![Event::PointerButton { pos: pos2(1300.0, 300.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        assert!(h.app.drag.now.is_none());
        // With one.
        h.app.drag.out_test = Some(Vec::new());
        h.frame(vec![Event::PointerMoved(c[0].center())]);
        drag_to(&mut h, c[0].center(), c[0].center() + vec2(40.0, 40.0));
        h.frame(vec![Event::PointerMoved(pos2(1300.0, 300.0))]);
        let said = crate::save_dialogs::plain(&h.app.i18n.t("drag-out-local"));
        assert_eq!(h.app.status.status_note.as_deref(), Some(said.as_str()));
        assert!(h.app.drag.now.is_some(), "the drag inside ended");
        assert_eq!(h.app.drag.out_test.as_deref(), Some(&[][..]), "a server's file handed over");
        // Back inside, it goes on.
        h.frame(vec![Event::PointerMoved(c[0].center() + vec2(60.0, 60.0))]);
        assert!(h.app.drag.now.is_some() && !h.app.drag.now.as_ref().unwrap().told);
    }

    /// #382: a drop over the window goes on when the keyboard is back, or after a short wait.
    #[test]
    fn a_drop_waits_for_the_keys() {
        assert!(keys_known(true, 0.0));
        assert!(!keys_known(false, 0.1));
        assert!(keys_known(false, 0.6));
    }

    /// #382: handed to the system and brought back over the window, the drag is EyeCanSee's
    /// again (as in GNOME Files and Dolphin): let go on sub/ without keys, a.png moves there (the
    /// same disk); b.png, let go there with Ctrl, is copied. Out again after coming back, the
    /// system still has it, and its end (in another program, or Esc) ends it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn brought_back_over_the_window() {
        if own_folder("drag_out::tests::brought_back_over_the_window") {
            return;
        }
        let dir = folder("drag-back", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 2 && a.listings.get(&a.dir).is_some_and(|l| l.as_ref().is_ok_and(|l| l.dirs.len() == 1)), "the folder and sub/ listed");
        h.frame(Vec::new());
        h.app.drag.out_test = Some(Vec::new());
        let out = |h: &mut Harness, from: Pos2| {
            h.frame(vec![Event::PointerMoved(from)]);
            drag_to(h, from, from + vec2(40.0, 0.0));
            h.frame(vec![Event::PointerMoved(pos2(1300.0, 300.0))]);
            assert!(h.app.drag.now.is_none() && h.app.drag.handed.is_some(), "not handed to the system");
            h.frame(Vec::new());
        };
        let back = |h: &mut Harness, at: Pos2| {
            for _ in 0..2 {
                h.app.drag.out_events.push(Back::Over(at.x, at.y));
                h.frame(Vec::new());
            }
            let d = h.app.drag.now.as_ref().expect("not the app's drag again");
            assert!(d.seen.iter().any(|(r, _)| r.contains(at)), "sub/ not a place to drop: {:?}", d.seen);
        };
        let c = cells(&h);
        out(&mut h, c[1].center());
        back(&mut h, c[0].center());
        h.app.drag.out_events.push(Back::Dropped);
        h.frame(Vec::new());
        h.app.drag.out_events.push(Back::Ended);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && dir.join("sub/a.png").exists(), "a.png moved into sub/");
        assert!(!dir.join("a.png").exists(), "a.png was copied, not moved");
        assert!(h.app.drag.handed.is_none() && h.app.drag.now.is_none());
        h.until(|a| a.files().len() == 1, "a.png gone from the grid");
        h.frame(Vec::new());
        // b.png, let go with Ctrl.
        let c = cells(&h);
        out(&mut h, c[1].center());
        back(&mut h, c[0].center());
        h.app.drag.out_events.push(Back::Dropped);
        h.frame(vec![Event::ModifiersChanged(Modifiers::COMMAND)]);
        h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && dir.join("sub/b.png").exists(), "b.png copied into sub/");
        assert!(dir.join("b.png").exists(), "b.png was moved, not copied");
        // Out, back, out again, and let go in another program: nothing here.
        out(&mut h, c[1].center());
        back(&mut h, c[0].center());
        h.app.drag.out_events.push(Back::Left);
        h.frame(Vec::new());
        assert!(h.app.drag.now.is_none() && h.app.drag.handed.is_some(), "out again, not the system's");
        h.app.drag.out_events.push(Back::Ended);
        h.frame(Vec::new());
        assert!(h.app.drag.handed.is_none() && h.app.drag.now.is_none() && h.app.transfer.is_none());
    }

    /// #448, X11: over a window that covers part of ours the pointer leaves ours, but its
    /// positions stay inside: the drag goes out all the same. There the pointer says whether the
    /// files are taken; Esc, which comes here, gives the drag up and touches nothing else (in the
    /// grid it would take the files out of the copy).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn out_on_x11() {
        if own_folder("drag_out::tests::out_on_x11") {
            return;
        }
        let dir = folder("drag-out-x11", &["a.png", "b.png"]);
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 2, "the folder listed");
        h.frame(Vec::new());
        h.app.drag.out_test = Some(Vec::new());
        h.app.drag.out_x11 = true;
        let from = cells(&h)[0].center();
        drag_to(&mut h, from, from + vec2(40.0, 0.0));
        assert!(h.app.drag.now.is_some() && h.app.drag.handed.is_none(), "inside, the drag is not the app's");
        // The pointer leaves for the window above, still at positions of ours.
        h.frame(vec![Event::PointerGone, Event::PointerMoved(from + vec2(60.0, 0.0))]);
        assert_eq!(h.app.drag.out_test.as_deref(), Some(&[dir.join("a.png")][..]));
        assert!(h.app.drag.now.is_none() && h.app.drag.handed.is_some());
        let ctx = h.ctx.clone();
        for (takes, icon) in [(true, CursorIcon::Copy), (false, CursorIcon::NoDrop)] {
            h.app.drag.out_events.push(Back::Takes(takes));
            h.frame(Vec::new());
            // The frame took what it gave egui: asked again after it.
            h.app.drag_end(&ctx);
            assert_eq!(ctx.output(|o| o.cursor_icon), icon);
        }
        let esc = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let mut raw = eframe::egui::RawInput { events: vec![Event::PointerMoved(from), esc], ..Default::default() };
        h.app.drag_input(&ctx, &mut raw);
        assert_eq!(raw.events, [Event::PointerMoved(from)], "Esc also reaches the grid");
        assert!(h.app.drag.handed.is_none() && h.app.drag.now.is_none(), "Esc did not give the drag up");
        h.frame(Vec::new());
        assert!(dir.join("a.png").exists() && h.app.transfer.is_none());
    }
}
