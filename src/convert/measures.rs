//! Save as…: the numbers of its page, without the interface: how wide the panel and its columns are,
//! how its height is shared, where the line between the two images, its handle and the names over
//! them go.

use eframe::egui;
use egui::{Pos2, Rangef, Rect, Vec2, pos2, vec2};

/// The panel is this wide: four tenths of the page, between these.
const PANEL: (f32, f32) = (340.0, 460.0);
/// The preview keeps this width, in a page narrower than EyeCanSee's window goes.
const PREVIEW_LEAST: f32 = 120.0;
/// Between the preview and the panel.
pub(super) const GAP: f32 = 12.0;
/// Between two parts of the panel, one under the other.
pub(super) const BETWEEN: f32 = 8.0;
/// The column of the names before the controls, when the panel has room for it.
const NAMES: f32 = 140.0;
/// The least room for a control beside its name: with less the names go above the controls.
const FIELD_LEAST: f32 = 250.0;
/// The least height of the part of the panel that scrolls, two rows: with less all of it scrolls.
const MIDDLE_LEAST: f32 = 46.0;

/// The width of the panel in a page `page` wide.
pub(super) fn panel(page: f32) -> f32 {
    (page * 0.4).clamp(PANEL.0, PANEL.1).min(page - GAP - PREVIEW_LEAST).round()
}

/// The columns of the panel's rows: the names (0: above the controls) and the controls, which all
/// have this width: one right edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Columns {
    pub names: f32,
    pub field: f32,
}

/// The columns in a card `inner` wide inside, `gap` between them.
pub(super) fn columns(inner: f32, gap: f32) -> Columns {
    if inner >= NAMES + gap + FIELD_LEAST { Columns { names: NAMES, field: inner - NAMES - gap } } else { Columns { names: 0.0, field: inner } }
}

/// What the options have of a panel `all` high, between the card of the new file (`result`) and the
/// one of where it goes, with the room of its lines (`place`), over the row of the buttons (`row`);
/// `None`: too little, and everything but the buttons scrolls.
pub(super) fn middle(all: f32, result: f32, place: f32, row: f32) -> Option<f32> {
    let left = all - result - place - row - 3.0 * BETWEEN;
    (left >= MIDDLE_LEAST).then_some(left)
}

/// What the keyboard moves the line by, and with Shift.
const STEP: f32 = 0.02;
const LEAP: f32 = 0.1;

/// The keys pressed on the line in a frame.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Keys {
    /// → less ←.
    pub steps: i32,
    pub shift: bool,
    pub home: bool,
    pub end: bool,
}

/// Where the line goes from `at` (0: the left edge of the picture, 1: the right one) with `keys`.
pub(super) fn moved(at: f32, keys: Keys) -> f32 {
    let from = match keys {
        Keys { home: true, .. } => 0.0,
        Keys { end: true, .. } => 1.0,
        _ => at,
    };
    (from + keys.steps as f32 * if keys.shift { LEAP } else { STEP }).clamp(0.0, 1.0)
}

/// Where the line goes, dragged to `x` over the picture seen in `seen`.
pub(super) fn dragged(x: f32, seen: Rangef) -> f32 {
    ((x - seen.min) / seen.span().max(1.0)).clamp(0.0, 1.0)
}

/// The place on the screen of the line at `at` over `seen`, on a whole pixel.
pub(super) fn line_x(at: f32, seen: Rangef, pixels_per_point: f32) -> f32 {
    ((seen.min + at.clamp(0.0, 1.0) * seen.span()) * pixels_per_point).round() / pixels_per_point
}

/// The radius of the line's handle.
pub(super) const HANDLE: f32 = 15.0;

/// The height of the middle of the handle: that of the picture, or under a low one, which it would
/// hide, while `view` has room there.
pub(super) fn handle_y(seen: Rangef, view: Rangef) -> f32 {
    if seen.span() >= 8.0 * HANDLE { seen.center() } else { (seen.max + HANDLE + 4.0).min(view.max - HANDLE - 4.0) }
}

/// Around the names over the picture.
const TAG_EDGE: f32 = 8.0;

/// Where the names of the two images go, at the top: in the corners of the picture (`seen`), or of
/// the preview (`view`) when they, `names` large, would not fit side by side there or would hide a
/// low picture.
pub(super) fn tag_room(seen: Rect, view: Rect, names: [Vec2; 2]) -> Rect {
    let wide = names[0].x + names[1].x + 3.0 * TAG_EDGE;
    let tall = names[0].y + 2.0 * TAG_EDGE;
    if seen.width() >= wide && seen.height() >= 3.0 * tall { seen } else { view }
}

/// The widest that a name in `room` may be.
pub(super) fn tag_most(room: Rect) -> f32 {
    room.width() - 2.0 * TAG_EDGE
}

/// The corners of the names of the original, `first` large, and of the new file, `second`: at the
/// other end, under it when both do not fit side by side.
pub(super) fn tags(room: Rect, first: Vec2, second: Vec2) -> [Pos2; 2] {
    let at = room.min + vec2(TAG_EDGE, TAG_EDGE);
    let beside = first.x + second.x + 3.0 * TAG_EDGE <= room.width() + 0.5;
    let y = if beside { at.y } else { at.y + first.y + TAG_EDGE / 2.0 };
    [at, pos2(room.right() - TAG_EDGE - second.x, y)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Piero's drawing of 24/12: 340 points in the narrowest window, 460 from about 1150, and all
    /// that is more goes to the preview.
    #[test]
    fn the_panel_and_its_columns() {
        for (page, wide) in [(659.0, 340.0), (849.0, 340.0), (1000.0, 400.0), (1150.0, 460.0), (1184.0, 460.0), (2544.0, 460.0), (5000.0, 460.0)] {
            assert_eq!(panel(page), wide, "{page}");
        }
        // Narrower than the window goes: the preview is still there.
        for page in [384.0, 444.0, 500.0] {
            assert!(page - GAP - panel(page) >= PREVIEW_LEAST - 0.5, "{page}");
        }
        assert_eq!(columns(434.0, 8.0), Columns { names: 140.0, field: 286.0 });
        assert_eq!(columns(398.0, 8.0), Columns { names: 140.0, field: 250.0 });
        assert_eq!(columns(397.0, 8.0), Columns { names: 0.0, field: 397.0 });
    }

    /// The options have what the two cards and the buttons leave; under two rows of it all scrolls.
    #[test]
    fn the_height_of_the_options() {
        assert_eq!(middle(748.0, 86.0, 190.0, 20.0), Some(428.0));
        assert_eq!(middle(366.0, 86.0, 190.0, 20.0), Some(46.0));
        assert_eq!(middle(365.0, 86.0, 190.0, 20.0), None);
    }

    #[test]
    fn the_keys_move_the_line() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} for {b}");
        let right = Keys { steps: 1, ..Default::default() };
        near(moved(0.5, right), 0.52);
        near(moved(0.5, Keys { steps: -1, ..right }), 0.48);
        near(moved(0.5, Keys { shift: true, ..right }), 0.6);
        near(moved(0.5, Keys { shift: true, steps: -3, ..right }), 0.2);
        near(moved(0.99, right), 1.0);
        near(moved(0.05, Keys { shift: true, steps: -1, ..right }), 0.0);
        near(moved(0.3, Keys { home: true, ..Default::default() }), 0.0);
        near(moved(0.3, Keys { end: true, ..Default::default() }), 1.0);
        near(moved(0.3, Keys::default()), 0.3);
    }

    #[test]
    fn the_line_on_the_screen() {
        let seen = Rangef::new(100.0, 300.0);
        assert_eq!([50.0, 100.0, 150.0, 300.0, 900.0].map(|x| dragged(x, seen)), [0.0, 0.0, 0.25, 1.0, 1.0]);
        assert_eq!([0.0, 0.25, 1.0, 7.0].map(|at| line_x(at, seen, 1.0)), [100.0, 150.0, 300.0, 300.0]);
        // On a whole pixel of a screen at 150%.
        assert_eq!((line_x(0.333, seen, 1.5) * 1.5).fract(), 0.0);
        // A picture with no width: no division by nothing.
        assert_eq!(dragged(5.0, Rangef::new(5.0, 5.0)), 0.0);
    }

    /// The handle, 30 points, is in the middle of a picture, and under an icon: it would hide it.
    #[test]
    fn the_handle_does_not_hide_a_small_picture() {
        let view = Rangef::new(40.0, 740.0);
        assert_eq!(handle_y(Rangef::new(140.0, 640.0), view), 390.0);
        assert_eq!(handle_y(Rangef::new(382.0, 398.0), view), 417.0);
        // No room under it: at the foot of the preview.
        assert_eq!(handle_y(Rangef::new(40.0, 140.0), Rangef::new(40.0, 145.0)), 126.0);
    }

    /// The names are in the corners of the picture; of the preview where the picture is too narrow
    /// or too low for them; and never one over the other.
    #[test]
    fn the_names_over_the_images() {
        let view = Rect::from_min_size(pos2(8.0, 40.0), vec2(712.0, 716.0));
        let (first, second) = (vec2(74.0, 23.0), vec2(82.0, 23.0));
        let photo = Rect::from_center_size(view.center(), vec2(712.0, 473.0));
        assert_eq!(tag_room(photo, view, [first, second]), photo);
        for small in [vec2(16.0, 12.0), vec2(150.0, 600.0), vec2(712.0, 60.0)] {
            assert_eq!(tag_room(Rect::from_center_size(view.center(), small), view, [first, second]), view, "{small:?}");
        }
        assert_eq!(tags(photo, first, second), [photo.min + vec2(8.0, 8.0), pos2(photo.right() - 90.0, photo.top() + 8.0)]);
        // The words of the work under way, over a narrow preview: under the first name.
        let narrow = Rect::from_min_size(pos2(8.0, 40.0), vec2(307.0, 200.0));
        let long = vec2(250.0, 23.0);
        let [a, b] = tags(narrow, first, long);
        assert!(b.y >= a.y + first.y && b.x >= narrow.left() && b.x + long.x <= narrow.right(), "{a:?} {b:?}");
        assert!(long.x <= tag_most(narrow));
    }
}
