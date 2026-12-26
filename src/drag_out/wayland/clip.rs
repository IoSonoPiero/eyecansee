//! #430 on Wayland: the image copied in the viewer offered on the clipboard by EyeCanSee itself
//! (`wl_data_device.set_selection`), on the same connection and data device as the drag of files
//! (`super`). arboard goes through Xwayland where the compositor has no data-control protocol
//! (GNOME), and there an image larger than about 16 MB never reaches the program pasting it; here
//! the PNG is written in pieces into each program's pipe, from a thread of its own, without that
//! limit.
//!
//! The compositor takes a selection only from the program with the keyboard (mutter cancels the
//! source of any other) and with the serial of an input event newer than the selection's: our own
//! keyboard and pointer give the latest (`State::latest`), as `smithay-clipboard` does for egui's
//! text. The selection is set on the queue's thread, where the focus and the serial are known: an
//! image ready while another window has the keyboard waits for EyeCanSee's window to have it back.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::{BOUND, State};

/// The type the image is offered as: the one every program that pastes images reads.
pub(crate) const PNG: &str = "image/png";

/// The PNG waiting for the window to have the keyboard, and whether it is the viewer's (or the
/// editor's, `offer`).
static PENDING: Mutex<Option<(Arc<[u8]>, bool)>> = Mutex::new(None);
/// What became of the editor's and of the viewer's since the app last looked (`take`): `ON` the
/// clipboard, or `NEVER`, the other's having taken its place while it waited; 0 nothing yet.
static SET: [AtomicU8; 2] = [const { AtomicU8::new(0) }; 2];
const ON: u8 = 1;
const NEVER: u8 = 2;
/// The number of the viewer's image that is the clipboard's selection now, 0 for none: set with it, back
/// to 0 when another copy takes its place (its `cancelled`; an older source's, arriving after a
/// newer one is set, changes nothing). Numbers from `NEXT`.
static HELD: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The image of the clipboard source: what is written to each program that pastes it, and the
/// source's number (`HELD`).
pub(super) struct Image(Arc<[u8]>, u64);

/// What became of the image offered: the app is told at its next frame.
fn tell_set(viewers: bool, what: u8) {
    SET[usize::from(viewers)].store(what, Ordering::SeqCst);
    if let Some(ctx) = super::CTX.get() {
        ctx.request_repaint();
    }
}

/// Whether the image offered went on the clipboard since the last frame (`Some(false)`: it never
/// will); the `viewers` or the editor's.
pub(crate) fn take(viewers: bool) -> Option<bool> {
    match SET[usize::from(viewers)].swap(0, Ordering::SeqCst) {
        0 => None,
        what => Some(what == ON),
    }
}

/// `png` waits for the queue's thread, in place of the one before.
fn wait(png: Arc<[u8]>, viewers: bool) -> Result<(), String> {
    let mut pending = PENDING.lock().map_err(|_| "pending image")?;
    // What was said of one before is not of this one.
    SET[usize::from(viewers)].store(0, Ordering::SeqCst);
    if let Some((_, before)) = pending.replace((png, viewers))
        && before != viewers
    {
        tell_set(before, NEVER);
    }
    Ok(())
}

/// Whether the clipboard holds our image still, asked without reading it (#430, C3): no other
/// copy, here or in another program, has taken its place since it was set. Only while the thread
/// reading the queue runs: without it no `cancelled` would arrive.
pub(crate) fn holds() -> bool {
    HELD.load(Ordering::SeqCst) != 0 && ready()
}

/// Whether the image can be offered here: a Wayland window, its data device bound.
pub(crate) fn ready() -> bool {
    super::ready()
}

/// `png` on the clipboard, from any thread: handed to the queue's thread, which sets it at once
/// when the window has the keyboard, or when it gets it back (`take` says so then). Only the
/// `viewers` is told by `holds`: the editor's ends a copy of files, as any other image.
pub(crate) fn offer(png: Arc<[u8]>, viewers: bool) -> Result<(), String> {
    let b = BOUND.get().ok_or("not bound")?;
    wait(png, viewers)?;
    // An empty round trip wakes the queue's thread (`Dispatch<WlCallback>`).
    b.conn.display().sync(&b.qh, ());
    b.conn.flush().map_err(|e| format!("not sent: {e}"))
}

impl State {
    /// On the queue's thread: the image waiting, set as the selection if the window has the
    /// keyboard; otherwise it keeps waiting for `wl_keyboard.enter`.
    fn set_pending(&mut self, qh: &QueueHandle<State>) {
        if !self.focus {
            return;
        }
        let Some((png, viewers)) = PENDING.lock().ok().and_then(|mut p| p.take()) else { return };
        let Some(b) = BOUND.get() else { return };
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let source = b.manager.create_data_source(qh, Image(png, n));
        source.offer(PNG.into());
        b.device.set_selection(Some(&source), self.latest);
        HELD.store(if viewers { n } else { 0 }, Ordering::SeqCst);
        log!("clipboard image: offered (serial {})", self.latest);
        tell_set(viewers, ON);
    }

    /// The serial of an input event of the window: the newest is the one a selection needs.
    pub(super) fn input_serial(&mut self, serial: u32) {
        self.latest = serial;
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn event(state: &mut Self, _: &WlCallback, event: wl_callback::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_callback::Event::Done { .. } = event {
            state.set_pending(qh);
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    /// Our keyboard: whether the window has it, and the serials of its keys.
    fn event(state: &mut Self, _: &WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Enter { serial, .. } => {
                state.focus = true;
                state.input_serial(serial);
                state.set_pending(qh);
            }
            wl_keyboard::Event::Leave { .. } => state.focus = false,
            wl_keyboard::Event::Key { serial, .. } | wl_keyboard::Event::Modifiers { serial, .. } => state.input_serial(serial),
            // The keymap's file is closed when its descriptor is dropped.
            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, Image> for State {
    /// A program pastes the image (`send`): written in a thread of its own, as the drag's list;
    /// another copy took its place (`cancelled`): the source goes, and its PNG with it.
    fn event(_: &mut Self, source: &WlDataSource, event: wl_data_source::Event, data: &Image, _: &Connection, _: &QueueHandle<Self>) {
        match event {
            // Only the PNG offered: a program may ask for any type (GNOME asked for text, tried
            // on 9/12), and gets nothing (its descriptor closed) for another.
            wl_data_source::Event::Send { mime_type, fd } if mime_type != PNG => {
                log!("clipboard image: {mime_type} asked, not offered");
                drop(fd);
            }
            wl_data_source::Event::Send { mime_type, fd } => {
                let png = Arc::clone(&data.0);
                crate::logging::spawn_named("clipboard-image-send", move || {
                    match super::write_within(std::fs::File::from(fd), &png, super::IDLE) {
                        Ok(()) => log!("clipboard image: {} bytes of {mime_type} written", png.len()),
                        Err(e) => log!("clipboard image: {mime_type} not written: {e}"),
                    }
                });
            }
            // Another copy took its place, here or in another program (`holds` says so from now).
            wl_data_source::Event::Cancelled => {
                let _ = HELD.compare_exchange(data.1, 0, Ordering::SeqCst, Ordering::SeqCst);
                log!("clipboard image: off the clipboard");
                source.destroy();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each copy is told of its own image: put on the clipboard, or never, when the other's took
    /// its place while it waited for the keyboard; one told before a new copy is not of that one.
    #[test]
    fn each_is_told_of_its_own() {
        let png = || Arc::from(&b"made up"[..]);
        assert_eq!((take(true), take(false)), (None, None));
        wait(png(), true).unwrap();
        wait(png(), false).unwrap();
        assert_eq!((take(true), take(true), take(false)), (Some(false), None, None));
        tell_set(false, ON);
        assert_eq!((take(true), take(false), take(false)), (None, Some(true), None));
        tell_set(false, ON);
        wait(png(), false).unwrap();
        assert_eq!(take(false), None, "the one before taken for the new one");
    }
}
