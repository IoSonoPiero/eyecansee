//! The keys of the page of `pdf_pages`: what they ask, read before the page is drawn and done after
//! it. The arrows, Home, End, Page Up, Page Down and Space are those of the pages only while no
//! button of the bars has the keyboard; the others work from everywhere on the page.

use eframe::egui::{self, FocusDirection, InputState, Key, Modifiers};

use super::save::Ask;
use super::{Do, Page};

/// What the keys pressed in this frame ask; `page` not read yet: only Esc.
pub(super) fn read(ctx: &egui::Context, page: Option<&Page>) -> Vec<Do> {
    let mut asked = Vec::new();
    let Some(page) = page else {
        asked.extend(ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)).then_some(Do::Close));
        return asked;
    };
    // The drag under way first: Esc lets the page go where it was (`view`).
    if page.look.held.is_none() {
        asked.extend(ctx.input_mut(everywhere));
    }
    if page.look.has_keys(ctx, &page.order) {
        let (cols, rows, at) = (page.look.cols, page.look.rows, page.look.cursor);
        if let Some(what) = ctx.input_mut(|i| on_the_pages(i, at, [cols, cols * rows], page.order.sheets().len())) {
            // egui would take the arrow too, to another control.
            ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
            asked.push(what);
        }
    }
    asked
}

/// The commands, from wherever the keyboard is.
fn everywhere(i: &mut InputState) -> Option<Do> {
    let (ctrl, both) = (Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT);
    // With Shift first: Ctrl + R would match Ctrl + Shift + R too.
    let keys = [
        (both, Key::R, Do::Turn(3)),
        (ctrl, Key::R, Do::Turn(1)),
        (both, Key::Z, Do::Redo),
        (ctrl, Key::Y, Do::Redo),
        (ctrl, Key::Z, Do::Undo),
        (both, Key::S, Do::Ask(Ask::SaveAs)),
        (ctrl, Key::S, Do::Ask(Ask::Save)),
        (ctrl, Key::A, Do::All(true)),
        (ctrl, Key::ArrowLeft, Do::Shift(false)),
        (ctrl, Key::ArrowRight, Do::Shift(true)),
        (Modifiers::NONE, Key::Delete, Do::Remove),
        (Modifiers::NONE, Key::Escape, Do::Close),
    ];
    keys.into_iter().find_map(|(modifiers, key, what)| i.consume_key(modifiers, key).then_some(what))
}

/// The keyboard on the page at `at` of `len`: a row is `by[0]` pages, what is seen `by[1]`.
fn on_the_pages(i: &mut InputState, at: usize, by: [usize; 2], len: usize) -> Option<Do> {
    if i.consume_key(Modifiers::SHIFT, Key::Space) {
        return Some(Do::Tick { at, shift: true });
    }
    if i.consume_key(Modifiers::NONE, Key::Space) {
        return Some(Do::Tick { at, shift: false });
    }
    let back = |n: usize| if at >= n { at - n } else { at };
    let on = |n: usize| if at + n < len { at + n } else { at };
    let last = len.saturating_sub(1);
    // Down from the row before the last, which may be longer: the last page.
    let down = if at + by[0] < len || at / by[0] == last / by[0] { on(by[0]) } else { last };
    let keys = [
        (Key::ArrowLeft, back(1)),
        (Key::ArrowRight, on(1)),
        (Key::ArrowUp, back(by[0])),
        (Key::ArrowDown, down),
        (Key::Home, 0),
        (Key::End, last),
        (Key::PageUp, at.saturating_sub(by[1])),
        (Key::PageDown, (at + by[1]).min(last)),
    ];
    keys.into_iter().find_map(|(key, to)| i.consume_key(Modifiers::NONE, key).then_some(Do::Go(to)))
}
