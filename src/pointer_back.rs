//! Windows: the pointer known again when what covered the window goes and the mouse stays still
//! (Alt + Tab and back, a window closed over a button). Every click was lost until the mouse moved
//! by a pixel: once the pointer has left the window (`WM_MOUSELEAVE`), egui drops the buttons of a
//! mouse it does not know the place of, and winit drops a `WM_MOUSEMOVE` at the very place it had
//! last, so the place never came back. A finger or a pen lifted (`WM_POINTERUP`) makes egui forget
//! the place too, and the clicks of a mouse not moved since were lost in the same way. The wheel then
//! reaches egui, as winit gives it no place, but it turned nothing: egui looks for what is under a
//! pointer it knows.
//!
//! So the messages of the main window are seen before winit (a subclass of the window), and winit is
//! given a move a pixel away just before the message it would drop, and before a button or the wheel
//! also the true place. Only from inside a message of the mouse that Windows has just given: moves
//! sent on our own at another time (when the window took the keyboard) were answered with another
//! `WM_MOUSELEAVE`, as Windows did not have the pointer over the window yet. The pointer on the screen does not move,
//! nothing runs on a timer and no frame is asked for. egui gets the moves in one pass: from no place
//! to the true one, which is no movement (`PointerState::delta`), and the bar of a video at full
//! screen stays hidden.

/// What Windows says of the mouse to the window, with the place inside it in physical pixels.
#[derive(Clone, Copy, Debug)]
enum Message {
    /// The mouse left the window, or a finger or a pen was lifted from it.
    Left,
    Moved((i32, i32)),
    /// A button pressed or let go, or the wheel turned.
    Button((i32, i32)),
}

/// The mouse as winit and egui have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mouse {
    /// egui does not know its place: it left the window, or a finger was lifted from it, and winit
    /// has told of no movement since.
    gone: bool,
    /// The last place given to winit, which drops a move to it.
    last: Option<(i32, i32)>,
}

impl Mouse {
    /// The moves winit is given before `message`, in order. With `alone` none is added (a button
    /// held, a finger, a place outside the window).
    fn before(&mut self, message: Message, alone: bool) -> [Option<(i32, i32)>; 2] {
        let (at, button) = match message {
            Message::Left => {
                self.gone = true;
                return [None; 2];
            }
            Message::Moved(at) => (at, false),
            Message::Button(at) => (at, true),
        };
        let same = self.last == Some(at);
        let taken = !button && !same;
        // winit sends itself a move to the corner at a click on the title bar: not the mouse.
        let corner = !button && at == (0, 0);
        if !taken && (!self.gone || alone || corner) {
            return [None; 2];
        }
        *self = Self { gone: false, last: Some(at) };
        // On the side where it stays inside the window: winit takes one outside as another leave.
        let beside = (if at.0 > 0 { at.0 - 1 } else { at.0 + 1 }, at.1);
        [(!taken && same).then_some(beside), button.then_some(at)]
    }
}

/// Another button of the mouse is held (a drag): `keys` as the message has them (`MK_LBUTTON` and
/// its like), with the button of the message itself among them when it is pressed (`down`). The wheel
/// has how far it turned in the high half.
fn held(keys: usize, down: bool) -> bool {
    (keys & 0x73).count_ones() > u32::from(down)
}

/// A place in a mouse message: x in the low 16 bits, y in the high ones.
fn packed((x, y): (i32, i32)) -> isize {
    ((y & 0xFFFF) << 16 | (x & 0xFFFF)) as isize
}

/// The place in a mouse message, as winit reads it: x and y as signed 16-bit numbers.
fn place(l: isize) -> (i32, i32) {
    let l = l as u32;
    (i32::from(l as u16 as i16), i32::from((l >> 16) as u16 as i16))
}

#[cfg(windows)]
pub(crate) use window::watch;

#[cfg(windows)]
mod window {
    use std::cell::Cell;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetMessageExtraInfo, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
        WM_NCDESTROY, WM_POINTERUP, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
    };

    use super::{Message, Mouse, held, packed, place};

    /// The number of our subclass, told from others of the same procedure: there is one.
    const ID: usize = 1;

    thread_local! {
        /// The mouse over the main window: its messages all come on the thread that made it.
        static MOUSE: Cell<Mouse> = const { Cell::new(Mouse { gone: false, last: None }) };
    }

    /// Sees the messages of the main window from now on. On the thread that made it, before it is shown.
    pub(crate) fn watch(hwnd: HWND) {
        // SAFETY: `hwnd` is this process's main window, just made on this thread (null is refused);
        // `messages` lives as long as the program and takes itself away when the window goes.
        if unsafe { SetWindowSubclass(hwnd, Some(messages), ID, 0) } == 0 {
            log!("pointer back: the messages of the window cannot be seen");
        }
    }

    /// Every message of the window, before winit: all go on to it as they are. Nothing in here
    /// panics, and nothing is held while `DefSubclassProc` runs: it may come back in here.
    unsafe extern "system" fn messages(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        let down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN);
        let wheel = matches!(msg, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
        // The wheel brings the place of the mouse on the screen, the other messages the one in the window.
        let at = if wheel { in_window(hwnd, place(lparam)) } else { place(lparam) };
        let message = match msg {
            // A finger or a pen lifted: egui-winit forgets the place then, as at a leave.
            WM_MOUSELEAVE | WM_POINTERUP => Some(Message::Left),
            WM_MOUSEMOVE => Some(Message::Moved(at)),
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => Some(Message::Button(at)),
            _ if down || wheel => Some(Message::Button(at)),
            _ => None,
        };
        if let Some(message) = message {
            let alone = held(wparam, down) || by_touch() || !inside(hwnd, at);
            let mut mouse = MOUSE.get();
            let moves = mouse.before(message, alone);
            // Kept before winit is called.
            MOUSE.set(mouse);
            if moves != [None; 2] {
                log!("pointer back over the window without a movement: {message:?}");
            }
            for at in moves.into_iter().flatten() {
                // SAFETY: called from the subclass procedure of `hwnd`, with a message of two plain numbers.
                unsafe { DefSubclassProc(hwnd, WM_MOUSEMOVE, 0, packed(at)) };
            }
        }
        if msg == WM_NCDESTROY {
            // SAFETY: the subclass set by `watch`, taken away on the window's thread at its last message.
            unsafe { RemoveWindowSubclass(hwnd, Some(messages), ID) };
        }
        // SAFETY: called from the subclass procedure of `hwnd`, with the message as it came.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    /// The message being served was made by Windows from a finger or a pen (`MI_WP_SIGNATURE`), which
    /// winit reads by themselves.
    fn by_touch() -> bool {
        // SAFETY: takes nothing, and gives a number kept for this thread.
        let extra = unsafe { GetMessageExtraInfo() };
        extra as u32 & 0xFFFF_FF00 == 0xFF51_5700
    }

    /// A place on the screen as one in the window; one outside it when Windows cannot say.
    pub(super) fn in_window(hwnd: HWND, (x, y): (i32, i32)) -> (i32, i32) {
        let mut point = POINT { x, y };
        // SAFETY: the window being given a message, and plain data on the stack.
        if unsafe { ScreenToClient(hwnd, &mut point) } == 0 { (-1, -1) } else { (point.x, point.y) }
    }

    fn inside(hwnd: HWND, (x, y): (i32, i32)) -> bool {
        let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: the window being given a message, and plain data on the stack.
        unsafe { GetClientRect(hwnd, &mut area) != 0 && (0..area.right).contains(&x) && (0..area.bottom).contains(&y) }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Vec2, pos2, vec2};

    use super::{Message, Mouse, held, packed, place};

    const SIZE: (i32, i32) = (400, 300);

    /// The main window as Windows gives it messages: `Mouse`, then the rules of winit 0.30.13
    /// (`event_loop.rs`, `WM_MOUSEMOVE`, `WM_MOUSELEAVE` and the buttons) and of egui-winit 0.38.1
    /// (`lib.rs`, `CursorLeft`, `CursorMoved`, `on_mouse_button_input`, `on_mouse_wheel` and
    /// `on_touch`), then egui itself with a button as large as the window.
    #[derive(Default)]
    struct Window {
        mouse: Mouse,
        /// winit: the last place it was given.
        last_position: Option<(i32, i32)>,
        /// egui-winit: where the pointer is, if known.
        pointer: Option<Pos2>,
        events: Vec<Event>,
        /// The moves that `Mouse` added.
        added: Vec<(i32, i32)>,
        ctx: egui::Context,
        clicks: u32,
        /// The notches of the wheel that reached what is under the pointer.
        notches: u32,
    }

    impl Window {
        fn winit_moved(&mut self, at: (i32, i32)) {
            if self.last_position.replace(at) != Some(at) {
                let to = pos2(at.0 as f32, at.1 as f32);
                self.pointer = Some(to);
                self.events.push(Event::PointerMoved(to));
            }
        }

        fn before(&mut self, message: Message, alone: bool) {
            for at in self.mouse.before(message, alone).into_iter().flatten() {
                self.added.push(at);
                self.winit_moved(at);
            }
        }

        fn left(&mut self) {
            self.before(Message::Left, false);
            self.pointer = None;
            self.events.push(Event::PointerGone);
        }

        fn moved(&mut self, at: (i32, i32)) {
            self.before(Message::Moved(at), false);
            self.winit_moved(at);
        }

        fn button(&mut self, at: (i32, i32), pressed: bool, alone: bool) {
            self.before(Message::Button(at), alone);
            if let Some(pos) = self.pointer {
                self.events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            }
        }

        /// A notch of the wheel: winit gives it no place, and egui-winit hands it on whether it knows
        /// where the pointer is or not.
        fn wheel(&mut self, at: (i32, i32), alone: bool) {
            self.before(Message::Button(at), alone);
            self.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, -1.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            });
        }

        /// A frame: where egui has the pointer, and how far it says it moved.
        fn frame(&mut self) -> (Option<Pos2>, Vec2) {
            let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(SIZE.0 as f32, SIZE.1 as f32)));
            let raw = egui::RawInput { events: std::mem::take(&mut self.events), screen_rect, ..Default::default() };
            let (clicks, notches) = (&mut self.clicks, &mut self.notches);
            let mut out = self.ctx.run_ui(raw, |ui| {
                let all = ui.allocate_rect(ui.max_rect(), egui::Sense::click());
                *clicks += u32::from(all.clicked());
                // As the viewer (`wheel_input`) and the scroll areas of egui take the wheel.
                if all.hovered() && ui.rect_contains_pointer(all.rect) {
                    *notches += ui.input(|i| i.events.iter().filter(|e| matches!(e, Event::MouseWheel { .. })).count()) as u32;
                }
            });
            out.textures_delta.clear();
            self.ctx.input(|i| (i.pointer.latest_pos(), i.pointer.delta()))
        }

        fn click(&mut self, at: (i32, i32)) {
            for pressed in [true, false] {
                self.button(at, pressed, false);
                self.frame();
            }
        }

        /// A finger down and up at `at`. winit makes `Touch` events of `WM_POINTERDOWN` and
        /// `WM_POINTERUP` (`last_position` stays as it was), egui-winit the place and the button of
        /// the pointer, and no place at all once the finger is lifted.
        fn tap(&mut self, at: (i32, i32)) {
            let pos = pos2(at.0 as f32, at.1 as f32);
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.pointer = Some(pos);
            self.events.extend([Event::PointerMoved(pos), button(true)]);
            self.frame();
            self.events.push(button(false));
            // `WM_POINTERUP`.
            self.left();
            self.frame();
        }

        /// The mouse at (200, 150), then a tap at `finger`: one click, nothing added, no place left.
        fn tapped(finger: (i32, i32)) -> Self {
            let mut w = Self::default();
            w.moved((200, 150));
            w.frame();
            w.tap(finger);
            assert_eq!((w.clicks, w.added.len(), w.pointer), (1, 0, None), "{finger:?}");
            w
        }

        /// Clicked once at `at`, then covered by another window.
        fn covered(at: (i32, i32)) -> Self {
            let mut w = Self::default();
            w.moved(at);
            w.frame();
            w.click(at);
            assert_eq!((w.clicks, w.added.len()), (1, 0));
            w.left();
            assert_eq!(w.frame().0, None);
            w
        }
    }

    /// Back with the mouse still: Windows gives a move to the same place, then the click. For egui the
    /// pointer is there again without having moved (`video::bar_shown` shows the bar for a movement).
    #[test]
    fn the_first_click_after_the_window_was_covered() {
        // In every corner the pixel beside is inside the window.
        for at in [(200, 150), (1, 1), (399, 0), (0, 299), (399, 299)] {
            let mut w = Window::covered(at);
            w.moved(at);
            assert_eq!(w.frame(), (Some(pos2(at.0 as f32, at.1 as f32)), Vec2::ZERO), "{at:?}");
            w.click(at);
            assert_eq!(w.clicks, 2, "{at:?}");
            assert!(matches!(w.added[..], [(x, y)] if (0..SIZE.0).contains(&x) && (x - at.0).abs() == 1 && y == at.1), "{at:?}: {:?}", w.added);
        }
    }

    /// The click is the first thing Windows says after the leave: it brings its own place.
    #[test]
    fn a_click_without_a_move_before_it() {
        for (at, added) in [((200, 150), vec![(199, 150), (200, 150)]), ((0, 0), vec![(1, 0), (0, 0)]), ((210, 150), vec![(210, 150)])] {
            let mut w = Window::covered(if at.0 == 210 { (200, 150) } else { at });
            w.click(at);
            assert_eq!((w.clicks, &w.added, w.pointer), (2, &added, Some(pos2(at.0 as f32, at.1 as f32))));
        }
    }

    #[test]
    fn nothing_added_when_winit_takes_the_message() {
        // Never left: moves to the same place are dropped as they were.
        let mut w = Window::default();
        for at in [(200, 150), (200, 150), (201, 150), (0, 0), (0, 0)] {
            w.moved(at);
            w.frame();
            w.click(at);
        }
        assert_eq!((w.clicks, w.added.len()), (5, 0));
        // Back somewhere else.
        let mut w = Window::covered((200, 150));
        w.moved((90, 80));
        w.click((90, 80));
        assert_eq!((w.clicks, w.added.len()), (2, 0));
    }

    /// A drag, a finger or a pen, a place outside the window: as Windows gave them, and the first click
    /// of the mouse after them still arrives.
    #[test]
    fn left_alone() {
        let at = (200, 150);
        let mut w = Window::covered(at);
        w.before(Message::Moved(at), true);
        w.winit_moved(at);
        for pressed in [true, false] {
            w.button(at, pressed, true);
            assert_eq!(w.frame().0, None);
        }
        assert_eq!((w.clicks, w.added.len()), (1, 0));
        w.click(at);
        assert_eq!(w.clicks, 2);
    }

    /// The move to the corner that winit sends itself at each click on the title bar.
    #[test]
    fn the_corner_is_not_the_mouse() {
        let mut w = Window::covered((200, 150));
        w.moved((0, 0));
        w.left();
        w.frame();
        w.moved((0, 0));
        assert_eq!((w.frame().0, w.added.len()), (None, 0));
    }

    /// The mouse not moved since the finger was lifted, wherever each of them was.
    #[test]
    fn the_first_click_of_the_mouse_after_a_finger() {
        for (finger, at, added) in [((200, 150), (200, 150), vec![(199, 150), (200, 150)]), ((90, 80), (90, 80), vec![(90, 80)]), ((90, 80), (200, 150), vec![(199, 150), (200, 150)])] {
            let mut w = Window::tapped(finger);
            w.click(at);
            assert_eq!((w.clicks, &w.added, w.pointer), (2, &added, Some(pos2(at.0 as f32, at.1 as f32))), "{finger:?} {at:?}");
        }
    }

    /// The wheel with the mouse not moved since the finger was lifted: every notch arrives, once, and
    /// the click after it.
    #[test]
    fn the_wheel_of_the_mouse_after_a_finger() {
        for (finger, at, added) in [((200, 150), (200, 150), vec![(199, 150), (200, 150)]), ((90, 80), (90, 80), vec![(90, 80)]), ((90, 80), (200, 150), vec![(199, 150), (200, 150)])] {
            let mut w = Window::tapped(finger);
            let place = Some(pos2(at.0 as f32, at.1 as f32));
            for notches in [1, 2] {
                w.wheel(at, false);
                assert_eq!(w.frame(), (place, Vec2::ZERO), "{finger:?} {at:?}");
                assert_eq!((w.notches, &w.added), (notches, &added), "{finger:?} {at:?}");
            }
            w.click(at);
            assert_eq!((w.clicks, w.notches, &w.added), (2, 2, &added), "{finger:?} {at:?}");
        }
    }

    #[test]
    fn the_wheel_after_the_window_was_covered() {
        let at = (200, 150);
        let mut w = Window::covered(at);
        w.wheel(at, false);
        assert_eq!(w.frame(), (Some(pos2(200.0, 150.0)), Vec2::ZERO));
        assert_eq!((w.notches, w.clicks), (1, 1));
    }

    #[test]
    fn the_wheel_adds_nothing_when_the_pointer_is_known() {
        let at = (200, 150);
        let mut w = Window::default();
        w.moved(at);
        w.frame();
        for _ in 0..3 {
            w.wheel(at, false);
            w.frame();
        }
        assert_eq!((w.notches, w.added.len()), (3, 0));
    }

    /// A button held, or the mouse outside the window: as Windows gave it, and the wheel after arrives.
    #[test]
    fn the_wheel_left_alone() {
        let at = (200, 150);
        let mut w = Window::tapped(at);
        w.wheel(at, true);
        assert_eq!((w.frame().0, w.notches, w.added.len()), (None, 0, 0));
        w.wheel(at, false);
        w.frame();
        assert_eq!(w.notches, 1);
    }

    #[test]
    fn a_finger_adds_nothing() {
        let mut w = Window::default();
        // egui gives a press to what the frame before drew.
        w.frame();
        for at in [(200, 150), (90, 80), (300, 20)] {
            w.tap(at);
        }
        assert_eq!((w.clicks, w.added.len()), (3, 0));
    }

    #[test]
    fn after_a_finger_the_mouse_moved() {
        let mut w = Window::tapped((200, 150));
        w.moved((90, 80));
        w.click((90, 80));
        assert_eq!((w.clicks, w.added.len()), (2, 0));
    }

    #[test]
    fn after_a_finger_a_move_to_the_same_place() {
        let at = (200, 150);
        let mut w = Window::tapped(at);
        w.moved(at);
        assert_eq!(w.frame(), (Some(pos2(200.0, 150.0)), Vec2::ZERO));
        assert_eq!(w.added, [(199, 150)]);
    }

    /// What Windows makes of the finger itself, or a drag: left as given, and the click after arrives.
    #[test]
    fn left_alone_after_a_finger() {
        let at = (200, 150);
        let mut w = Window::tapped(at);
        w.before(Message::Moved(at), true);
        w.winit_moved(at);
        for pressed in [true, false] {
            w.button(at, pressed, true);
            assert_eq!(w.frame().0, None);
        }
        assert_eq!((w.clicks, w.added.len()), (1, 0));
        w.click(at);
        assert_eq!(w.clicks, 2);
    }

    #[test]
    fn buttons_held() {
        // Left 1, right 2, Shift 4, Ctrl 8, middle 16, the two others 32 and 64; the high half says which of those two.
        for (keys, down, is) in [(0, false, false), (1, false, true), (1, true, false), (3, true, true), (12, false, false), (13, true, false), (64, false, true), (0x2_0040, true, false), (0x2_0000, false, false)] {
            assert_eq!(held(keys, down), is, "{keys:#x} {down}");
        }
        // The wheel, a notch away and a notch back: alone, with Ctrl, with the left button.
        for (keys, is) in [(0x0078_0000, false), (0xFF88_0000, false), (0xFF88_0008, false), (0xFF88_0001, true)] {
            assert_eq!(held(keys, false), is, "{keys:#x}");
        }
    }

    #[test]
    fn a_place_in_a_message() {
        for at in [(0, 0), (1, 0), (0, 1), (399, 300), (7679, 4319), (-1, 5), (5, -1), (-3840, -2160)] {
            assert_eq!(place(packed(at)), at);
        }
    }

    /// The wheel on a screen to the left of the main one and above it: two signed halves, whatever
    /// Windows has in the bits over the 32.
    #[test]
    fn a_place_on_a_screen_left_and_above() {
        let l = 0xFDA8_FC7C_u32;
        for (l, at) in [(l as isize, (-900, -600)), (l as i32 as isize, (-900, -600)), (0x0032_FC7C, (-900, 50)), (0xFDA8_0032_u32 as isize, (50, -600))] {
            assert_eq!(place(l), at, "{l:#x}");
        }
    }

    /// The same place in a window over there: a real one, never shown.
    #[cfg(windows)]
    #[test]
    fn a_place_on_the_screen_in_the_window() {
        use std::ptr::{null, null_mut};

        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};

        use super::window::in_window;

        // SAFETY: a window of a class of the system, without a parent, a menu or data.
        let hwnd = unsafe { CreateWindowExW(0, windows_sys::w!("STATIC"), null(), WS_POPUP, -1000, -700, 400, 300, null_mut(), null_mut(), null_mut(), null()) };
        assert!(!hwnd.is_null());
        let places = [(-900, -600), (-1000, -700), (-1001, 50)].map(|at| in_window(hwnd, place(packed(at))));
        // SAFETY: the window made above, on this thread.
        unsafe { DestroyWindow(hwnd) };
        assert_eq!(places, [(100, 100), (0, 0), (-1, 750)]);
        // The window is not there any more: a place outside it.
        assert_eq!(in_window(hwnd, (-900, -600)), (-1, -1));
    }
}
