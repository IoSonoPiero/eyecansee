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

/// The clipboard read as eframe reads it for a paste asked from a menu (`RequestPaste`).
fn read(clipboard: &mut Clipboard, image: bool) -> Option<Event> {
    match clipboard.get() {
        Some(text) => Some(text.replace("\r\n", "\n")).filter(|t| !t.is_empty()).map(Event::Paste),
        None if image => clipboard.get_image().map(|i| Event::PasteImage(Arc::new(i))),
        None => None,
    }
}

impl App {
    /// With the desktop's clipboard, for Ctrl + V: a reader of its own, as eframe's is out of reach.
    /// On GNOME both get the text through Xwayland (seen on 23/12, mutter 51.2): mutter offers what is
    /// copied to one Wayland data device per program, the last one made, that of the drags out.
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
    pub(crate) fn clip_keys(&mut self, raw: &mut egui::RawInput) -> bool {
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
        own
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
        (self.copy_image.clipboard)(editor || self.clip.is_some())
    }
}

#[cfg(all(test, windows))]
mod live;
#[cfg(test)]
mod tests;
