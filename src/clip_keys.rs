//! The keys of copy, cut and paste, read here instead of in egui-winit (C9-21): Ctrl + C, X and V,
//! the keys of their own that some keyboards have, and on Windows Ctrl + Ins, Shift + Ins and
//! Shift + Del. egui-winit read the clipboard at the press of Ctrl + V, before anything could be
//! asked: with the image copied in the viewer still there it read back and decoded the whole PNG on
//! the window's thread, only for EyeCanSee to tell it is its own, and over about 134 MP it gave
//! nothing on Linux, so the files copied before were not pasted. eframe leaves the keys alone now
//! (`NativeOptions::clipboard_shortcuts`, `app_start`); `clip_keys` turns each press into the event
//! egui-winit made of it, in its place among the others, so the text fields of egui, the texts
//! selected, the editor and the grid get what they always got.

use std::sync::Arc;

use eframe::egui::{self, Event, Key, Modifiers};
use egui_winit::clipboard::Clipboard;

use crate::App;

/// Reads the clipboard for a paste: its text, or, asked with `true`, its image when it has no text.
/// `None`: nothing there (or an image not asked for).
pub(crate) type Read = Box<dyn FnMut(bool) -> Option<Event>>;

/// The clipboard of an app without a window (the tests): never the desktop's.
pub(crate) fn no_clipboard() -> Read {
    Box::new(|_| None)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Clip {
    Copy,
    Cut,
    Paste,
}

/// What a press of `key` with `m` held is for the clipboard: the same keys as egui-winit
/// (`is_cut_command`, `is_copy_command`, `is_paste_command` of 0.38), in its order. `key` is the
/// letter on the keyboard's own layout, or, on one without Latin letters, the one at that place on a
/// US keyboard: egui-winit has chosen it already. Not with Alt (AltGr is Ctrl + Alt on Windows) nor
/// Ctrl + Shift (Ctrl + Shift + C takes files out of the copy, `clip_edit`).
fn clip_key(key: Key, m: Modifiers, windows: bool) -> Option<Clip> {
    let ctrl = m.command_only();
    match key {
        Key::Cut => Some(Clip::Cut),
        Key::X if ctrl => Some(Clip::Cut),
        Key::Delete if windows && m.shift => Some(Clip::Cut),
        Key::Copy => Some(Clip::Copy),
        Key::C if ctrl => Some(Clip::Copy),
        Key::Insert if windows && m.ctrl => Some(Clip::Copy),
        Key::Paste => Some(Clip::Paste),
        Key::V if ctrl => Some(Clip::Paste),
        Key::Insert if windows && m.shift => Some(Clip::Paste),
        _ => None,
    }
}

/// The clipboard read as eframe reads it for a paste asked from a menu (`RequestPaste`); where that
/// has nothing to read it with, by our own device (`ours`).
fn read(clipboard: &mut Clipboard, image: bool) -> Option<Event> {
    let text = clipboard.get();
    system_first(text, image, || clipboard.get_image(), ours)
}

/// What egui-winit's reader gives, its `text` or its image; `ours`, asked as `Read`, only for an
/// empty text. That is what egui-winit says when arboard did not start (no X11 and no data-control
/// protocol) and its Wayland reader got nothing; with arboard, nothing there is `None`, and it
/// stays nothing.
pub(crate) fn system_first(text: Option<String>, image: bool, get_image: impl FnOnce() -> Option<egui::ColorImage>, ours: impl FnOnce(bool) -> Option<Event>) -> Option<Event> {
    match text {
        Some(text) if text.is_empty() => ours(image),
        Some(text) => Some(Event::Paste(text.replace("\r\n", "\n"))),
        None if image => get_image().map(|i| Event::PasteImage(Arc::new(i))),
        None => None,
    }
}

/// The clipboard from our own Wayland device; elsewhere there is none.
fn ours(image: bool) -> Option<Event> {
    #[cfg(target_os = "linux")]
    return crate::drag_out::wayland_paste::event(image);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = image;
        None
    }
}

/// Whether eframe's own reader (`RequestPaste`) has nothing to read the clipboard with, and our
/// device has: GNOME on Wayland without X11 (FLACLI).
pub(crate) fn eframe_blind() -> bool {
    #[cfg(target_os = "linux")]
    return crate::drag_out::wayland_clip::ready() && crate::edit::clip_limit::no_arboard();
    #[cfg(not(target_os = "linux"))]
    false
}

/// A paste asked from a menu, to be read here at the next frame (`App::request_paste`).
fn asked_id() -> egui::Id {
    egui::Id::unique("clip-keys-asked")
}

impl App {
    /// With the desktop's clipboard, for Ctrl + V: a reader of its own, as eframe's is out of reach.
    /// On GNOME both get the text through Xwayland (seen on 23/12, mutter 51.2): mutter offers what is
    /// copied to one Wayland data device per program, the last one made, that of the drags out.
    /// Without Xwayland this one reads it from there (`read`); eframe's cannot (`request_paste`).
    pub(crate) fn with_clipboard(mut self, cc: &eframe::CreationContext) -> Self {
        #[cfg(target_os = "linux")]
        let display = raw_window_handle::HasDisplayHandle::display_handle(cc).ok().map(|h| h.as_raw());
        #[cfg(not(target_os = "linux"))]
        let display = {
            let _ = cc;
            None
        };
        // SAFETY: winit's connection to the desktop lives as long as its event loop, which eframe
        // keeps in the thread after the app and its reader are dropped.
        let mut clipboard = unsafe { Clipboard::new(display) };
        self.copy_image.clipboard = Box::new(move |image| read(&mut clipboard, image));
        self
    }

    /// Before the frame, first of all: the presses of copy, cut and paste in `raw` become the events
    /// of egui, each in its place (what is typed after Ctrl + V stays after the paste). A press that
    /// pastes nothing goes, as with egui-winit. `true`: a Ctrl + V found the image copied in the
    /// viewer on the clipboard, or on its way there, known without reading it (`own_image_held`):
    /// there is no event for it, and only the grid does something with it, pasting the files copied
    /// before (#430).
    pub(crate) fn clip_keys(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) -> bool {
        let mut own = false;
        let events = std::mem::take(&mut raw.events);
        raw.events = events
            .into_iter()
            .filter_map(|e| {
                let Event::Key { key, pressed: true, modifiers, .. } = &e else { return Some(e) };
                match clip_key(*key, *modifiers, cfg!(windows)) {
                    None => Some(e),
                    Some(Clip::Cut) => Some(Event::Cut),
                    Some(Clip::Copy) => Some(Event::Copy),
                    Some(Clip::Paste) => self.read_to_paste(&mut own),
                }
            })
            .collect();
        self.read_asked(ctx, raw);
        own
    }

    /// The clipboard asked for from a menu or a button: it comes as a paste in a later frame. eframe
    /// reads it (`RequestPaste`), or, where it cannot (`eframe_blind`), `read_asked`.
    pub(crate) fn request_paste(&self, ctx: &egui::Context) {
        if (self.copy_image.blind)() {
            ctx.data_mut(|d| d.insert_temp(asked_id(), true));
            ctx.request_repaint();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
    }

    /// The clipboard asked for in the frame before (`request_paste`), after the presses of the keys.
    fn read_asked(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if ctx.data_mut(|d| d.remove_temp::<bool>(asked_id())).is_some() {
            raw.events.extend((self.copy_image.clipboard)(true));
        }
    }

    /// The clipboard for a Ctrl + V; `own` as `clip_keys` says. The editor pastes images: it always
    /// gets them, but while the viewer's is going on the clipboard (`clipboard_taken`). Elsewhere an image only tells that the copy of files is over (`forget_stale_clip`):
    /// without one it is not read (a large one stops the window while it is).
    fn read_to_paste(&mut self, own: &mut bool) -> Option<Event> {
        let editor = self.editor.is_some() && self.convert.is_none();
        if self.clipboard_taken() || (!editor && self.own_image_held()) {
            log!("Ctrl + V: the viewer's image still on the clipboard, not read");
            *own = true;
            return None;
        }
        // What is there is older than the editor's copy: V let go pastes that (`edit_paste`).
        if editor && self.copy_image.own_source.going() {
            log!("Ctrl + V: the editor's image on its way to the clipboard, not read");
            return None;
        }
        (self.copy_image.clipboard)(editor || self.clip.is_some())
    }
}

#[cfg(all(test, windows))]
mod live;
#[cfg(test)]
mod tests;
