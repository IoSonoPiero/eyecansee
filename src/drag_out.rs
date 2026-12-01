//! Files of the grid dragged out of the window to another program (#382): a file manager, the
//! desktop, an image viewer, a browser, a slicer. Inside the window the drag stays EyeCanSee's
//! own (#362, `drag.rs`); once the pointer leaves the window with the button still held, the same
//! items go on as a drag of the system, and the drag inside is over. Always a copy (Piero, 1/12).
//! Only items of this computer (`Store::local_file`: its disks, and what the desktop mounts with
//! gvfs), folders too; from a phone connected directly or a server nothing goes out, and the
//! status bar says to copy them to the computer first. For now only on Linux with Wayland
//! (`wayland.rs`); on X11 and Windows nothing happens outside the window, as before.

use std::path::PathBuf;

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect};

use crate::App;
use crate::drag::Drag;
use crate::source::Store;

#[cfg(target_os = "linux")]
mod wayland;

/// The format the other programs read: the `file://` addresses of the items.
#[cfg(target_os = "linux")]
const URI_LIST: &str = "text/uri-list";

/// Seconds the status bar keeps the message about phones and servers.
const NOTE_SECS: f64 = 8.0;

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

/// For egui, once the system took the drag: the left button let go at `pos` (the system took
/// the real release; without it egui thinks the button held until the next click, 1/12 P1),
/// then the pointer gone, as it is out of the window.
pub(crate) fn release_events(pos: Pos2) -> [Event; 2] {
    [Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }, Event::PointerGone]
}

/// Once, at the first frames: what the drag of the system needs, where there is one.
pub(crate) fn bind(frame: &eframe::Frame) {
    #[cfg(target_os = "linux")]
    wayland::bind(frame);
    #[cfg(not(target_os = "linux"))]
    let _ = frame;
}

impl App {
    /// `raw_input_hook`, first: the release egui did not see, after a drag handed to the system.
    pub(crate) fn drag_released(&mut self, raw: &mut egui::RawInput) {
        if let Some(pos) = self.drag.release_at.take() {
            raw.events.splice(0..0, release_events(pos));
        }
    }

    /// In `drag_end`, the button still held (`down`) and the pointer at `pos`: out of the window,
    /// the drag `d` goes on as the system's, or the status bar says why not.
    pub(crate) fn drag_out(&mut self, ctx: &egui::Context, d: &mut Drag, pos: Option<Pos2>, down: bool) -> Out {
        d.last = pos.or(d.last);
        let (viewport, latest, now) = ctx.input(|i| (i.viewport_rect(), i.pointer.latest_pos(), i.time));
        if !down || !outside(viewport, latest) {
            d.told = false;
            return Out::Inside;
        }
        if d.out_failed || !self.out_ready() {
            return Out::Inside;
        }
        let Some(files) = self.loader.as_ref().and_then(|l| local_files(&l.store(), &d.paths)) else {
            if !d.told {
                d.told = true;
                log!("drag out: not on this computer, nothing handed over");
                self.status_note = Some(crate::save_dialogs::plain(&self.i18n.t("drag-out-local")));
                self.note_until = Some(now + NOTE_SECS);
            }
            return Out::Refused;
        };
        match self.out_start(&files) {
            Ok(()) => {
                log!("drag out: {} items handed to the system, as a copy", files.len());
                self.drag.release_at = Some(d.last.unwrap_or(viewport.center()));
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

    fn out_ready(&self) -> bool {
        #[cfg(test)]
        if self.drag.out_test.is_some() {
            return true;
        }
        system_ready()
    }

    fn out_start(&mut self, files: &[PathBuf]) -> Result<(), String> {
        #[cfg(test)]
        if let Some(handed) = &mut self.drag.out_test {
            handed.extend_from_slice(files);
            return Ok(());
        }
        system_start(files)
    }
}

#[cfg(target_os = "linux")]
fn system_ready() -> bool {
    wayland::ready()
}

#[cfg(target_os = "linux")]
fn system_start(files: &[PathBuf]) -> Result<(), String> {
    wayland::start(files)
}

#[cfg(not(target_os = "linux"))]
fn system_ready() -> bool {
    false
}

#[cfg(not(target_os = "linux"))]
fn system_start(_: &[PathBuf]) -> Result<(), String> {
    Err("no drag of the system here".into())
}

#[cfg(test)]
mod tests {
    use super::{local_files, outside, release_events};
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::drag::tests::{cells, drag_to};
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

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
    #[cfg_attr(windows, ignore = "not tried on Windows, where nothing goes out yet")]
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
    /// to the computer first, and the drag goes on. Where there is no drag of the system (X11,
    /// Windows) nothing changes outside the window and nothing is said.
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
        assert!(h.app.drag.now.is_some() && h.app.status_note.is_none(), "outside the window without a drag of the system");
        h.frame(vec![Event::PointerButton { pos: pos2(1300.0, 300.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
        assert!(h.app.drag.now.is_none());
        // With one.
        h.app.drag.out_test = Some(Vec::new());
        h.frame(vec![Event::PointerMoved(c[0].center())]);
        drag_to(&mut h, c[0].center(), c[0].center() + vec2(40.0, 40.0));
        h.frame(vec![Event::PointerMoved(pos2(1300.0, 300.0))]);
        let said = crate::save_dialogs::plain(&h.app.i18n.t("drag-out-local"));
        assert_eq!(h.app.status_note.as_deref(), Some(said.as_str()));
        assert!(h.app.drag.now.is_some(), "the drag inside ended");
        assert_eq!(h.app.drag.out_test.as_deref(), Some(&[][..]), "a server's file handed over");
        // Back inside, it goes on.
        h.frame(vec![Event::PointerMoved(c[0].center() + vec2(60.0, 60.0))]);
        assert!(h.app.drag.now.is_some() && !h.app.drag.now.as_ref().unwrap().told);
    }
}
