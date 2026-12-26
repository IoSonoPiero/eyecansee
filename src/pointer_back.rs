//! Windows: the pointer known again when what covered the window goes and the mouse stays still
//! (Alt + Tab and back, a window closed over a button). Every click was lost until the mouse moved
//! by a pixel: winit tells of the pointer that left the window, but not of one back at the very
//! place it left (a `WM_MOUSEMOVE` without a movement is dropped), and egui drops the buttons of a
//! mouse it does not know the place of.
//!
//! So, while the pointer is gone for egui and Windows has it over our window, the window is sent two
//! moves (`WM_MOUSEMOVE`): one a pixel away, for winit to take the next as a movement, and the true
//! one. The pointer on the screen does not move. Messages posted come before the clicks still in the
//! queue and before the next frame, so egui sees both moves in one pass: from no place to the true
//! one, which is no movement (`PointerState::delta`), and the bar of a video at full screen stays
//! hidden.
//!
//! The frame in which it is seen is there already: egui draws one when the window takes the keyboard
//! and when winit says the pointer entered, which it does for the message it drops too.

use eframe::egui::{Event, TouchPhase};

/// The least time between two askings, in seconds. A pointer that Windows says gone again at once
/// (held by another window) must not keep the window drawing.
const AGAIN: f64 = 0.5;

/// What is kept from a frame to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pointer {
    /// The mouse left the window, and has not moved over it since.
    gone: bool,
    /// When the moves were last sent.
    asked: Option<f64>,
}

impl Pointer {
    /// What winit and egui said in `events`. A finger lifted from the screen is a pointer gone too,
    /// but not of the mouse, which stays where it was: nothing is asked for it.
    fn note(&mut self, events: &[Event]) {
        let mut lifted = false;
        for e in events {
            match e {
                Event::Touch { phase, .. } => lifted = matches!(phase, TouchPhase::End | TouchPhase::Cancel),
                Event::PointerMoved(_) => self.gone = false,
                Event::PointerGone => self.gone = !std::mem::take(&mut lifted),
                _ => {}
            }
        }
    }

    /// How long to wait at `now` before the moves are sent again, in seconds; 0 when they may be.
    fn wait(&self, now: f64) -> f64 {
        self.asked.map_or(0.0, |at| (at + AGAIN - now).clamp(0.0, AGAIN))
    }
}

/// The pointer as Windows has it.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// In physical pixels from the corner of the inside of our window, and how large that is.
    at: (i32, i32),
    size: (i32, i32),
    /// The window under the pointer is ours: not covered there.
    ours: bool,
    /// A button of the mouse is held: a drag, ours or of another program.
    held: bool,
    /// Hidden by Windows since a finger touched the screen.
    touch: bool,
}

/// Where the two moves go, a pixel away and then the true place; `None` when nothing is sent.
fn moves(seen: Seen) -> Option<[(i32, i32); 2]> {
    let ((x, y), (width, height)) = (seen.at, seen.size);
    let inside = (0..width).contains(&x) && (0..height).contains(&y);
    let beside = if x > 0 { x - 1 } else { x + 1 };
    (inside && seen.ours && !seen.held && !seen.touch).then_some([(beside, y), (x, y)])
}

/// A place in a mouse message: x in the low 16 bits, y in the high ones.
fn packed((x, y): (i32, i32)) -> isize {
    ((y & 0xFFFF) << 16 | (x & 0xFFFF)) as isize
}

/// Before each frame, with the events as egui got them from the window.
#[cfg(windows)]
pub(crate) fn before_frame(ctx: &eframe::egui::Context, raw: &eframe::egui::RawInput) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_MOUSEMOVE};

    let id = eframe::egui::Id::unique("pointer-back");
    let mut pointer = ctx.data(|d| d.get_temp::<Pointer>(id)).unwrap_or_default();
    pointer.note(&raw.events);
    let hwnd = crate::system_theme::caption::handle();
    if pointer.gone
        && !hwnd.is_null()
        && let Some(to) = seen(hwnd).and_then(moves)
    {
        let now = raw.time.unwrap_or_else(|| ctx.input(|i| i.time));
        let wait = pointer.wait(now);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        } else {
            log!("pointer back over the window without a movement: at {:?}", to[1]);
            pointer.asked = Some(now);
            for at in to {
                // SAFETY: a message with two plain numbers to this process's main window, alive
                // while the app runs.
                unsafe { PostMessageW(hwnd, WM_MOUSEMOVE, 0, packed(at)) };
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, pointer));
}

/// The pointer now, for our window `hwnd`.
#[cfg(windows)]
fn seen(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<Seen> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CURSOR_SUPPRESSED, CURSORINFO, GetClientRect, GetCursorInfo, WindowFromPoint};

    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    let mut inside = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `hwnd` is this process's main window, alive while the app runs; the structures are
    // plain data on the stack, `info` with its size as asked.
    unsafe {
        if GetCursorInfo(&mut info) == 0 {
            return None;
        }
        let mut at = info.ptScreenPos;
        let ours = WindowFromPoint(at) == hwnd;
        if ScreenToClient(hwnd, &mut at) == 0 || GetClientRect(hwnd, &mut inside) == 0 {
            return None;
        }
        // The high bit, so a negative number: held now.
        let held = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2].into_iter().any(|b| GetAsyncKeyState(i32::from(b)) < 0);
        Some(Seen { at: (at.x, at.y), size: (inside.right, inside.bottom), ours, held, touch: info.flags & CURSOR_SUPPRESSED != 0 })
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase, pos2, vec2};

    use super::{AGAIN, Pointer, Seen, moves, packed};

    /// Over the middle of a window of 800 × 600, nothing over it, no button held.
    const OVER: Seen = Seen { at: (400, 300), size: (800, 600), ours: true, held: false, touch: false };

    #[test]
    fn a_pixel_away_and_then_the_true_place() {
        assert_eq!(moves(OVER), Some([(399, 300), (400, 300)]));
        // In every corner both are inside the window: winit takes one outside as the pointer that leaves.
        for at in [(0, 0), (799, 0), (0, 599), (799, 599)] {
            let [beside, to] = moves(Seen { at, ..OVER }).expect("inside the window");
            assert!(to == at && beside != at && (0..800).contains(&beside.0) && beside.1 == at.1, "{at:?}: {beside:?}, {to:?}");
        }
    }

    #[test]
    fn nothing_where_the_pointer_is_not_ours() {
        for (what, seen) in [
            ("another window over it", Seen { ours: false, ..OVER }),
            ("a button held", Seen { held: true, ..OVER }),
            ("a finger used last", Seen { touch: true, ..OVER }),
            ("on the title bar", Seen { at: (400, -10), ..OVER }),
            ("left of the inside", Seen { at: (-1, 300), ..OVER }),
            ("on the right border", Seen { at: (800, 300), ..OVER }),
            ("below", Seen { at: (400, 600), ..OVER }),
            ("a minimized window", Seen { at: (0, 0), size: (0, 0), ..OVER }),
        ] {
            assert_eq!(moves(seen), None, "{what}");
        }
    }

    /// As winit reads it: x and y as signed 16-bit numbers.
    #[test]
    fn a_place_in_a_message() {
        for at in [(0, 0), (1, 0), (0, 1), (399, 300), (7679, 4319)] {
            let l = packed(at) as u32;
            assert_eq!((i32::from(l as u16 as i16), i32::from((l >> 16) as u16 as i16)), at);
        }
    }

    fn touch(phase: TouchPhase) -> Event {
        Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase, pos: pos2(5.0, 5.0), force: None }
    }

    fn button(pressed: bool) -> Event {
        Event::PointerButton { pos: pos2(5.0, 5.0), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    #[test]
    fn gone_is_of_the_mouse_alone() {
        let moved = || Event::PointerMoved(pos2(5.0, 5.0));
        // As egui gives them: the touch, then the mouse it makes of it.
        let tap = || vec![touch(TouchPhase::Start), moved(), button(true), touch(TouchPhase::End), button(false), Event::PointerGone];
        for (what, before, events, gone) in [
            ("at the start", false, vec![], false),
            ("left", false, vec![moved(), Event::PointerGone], true),
            ("still gone", true, vec![Event::WindowFocused(true)], true),
            ("back", true, vec![moved()], false),
            ("left and back in one frame", false, vec![Event::PointerGone, moved()], false),
            ("a tap", false, tap(), false),
            ("a finger lifted alone", false, vec![touch(TouchPhase::End), button(false), Event::PointerGone], false),
            ("a touch taken away", false, vec![touch(TouchPhase::Cancel), Event::PointerGone], false),
            ("a tap, then the mouse that leaves", false, [tap(), vec![moved(), Event::PointerGone]].concat(), true),
        ] {
            let mut p = Pointer { gone: before, asked: None };
            p.note(&events);
            assert_eq!(p.gone, gone, "{what}");
        }
    }

    #[test]
    fn not_asked_again_at_once() {
        let mut p = Pointer::default();
        assert_eq!(p.wait(10.0), 0.0);
        p.asked = Some(10.0);
        assert_eq!((p.wait(10.0), p.wait(10.0 + AGAIN / 2.0), p.wait(10.0 + AGAIN)), (AGAIN, AGAIN / 2.0, 0.0));
    }

    /// The two moves in a pass, after the pointer left: egui knows the pointer again and the click
    /// arrives, and it has not moved (`video::bar_shown` shows the bar for a movement).
    #[test]
    fn egui_sees_the_pointer_and_no_movement() {
        let ctx = egui::Context::default();
        let at = pos2(5.0, 5.0);
        let mut clicks = 0;
        let mut pass = |events: Vec<Event>| {
            let raw = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| clicks += u32::from(ui.allocate_rect(ui.max_rect(), egui::Sense::click()).clicked()));
            out.textures_delta.clear();
            ctx.input(|i| (i.pointer.latest_pos(), i.pointer.delta()))
        };
        pass(vec![Event::PointerMoved(at)]);
        assert_eq!(pass(vec![Event::PointerGone]).0, None);
        assert_eq!(pass(vec![Event::PointerMoved(at - vec2(1.0, 0.0)), Event::PointerMoved(at)]), (Some(at), egui::Vec2::ZERO));
        pass(vec![button(true)]);
        pass(vec![button(false)]);
        assert_eq!(clicks, 1);
    }
}
