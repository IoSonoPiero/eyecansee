//! Ctrl+F in a PDF in the viewer (PDF22, #425): its box at the top right of the viewer, Enter and
//! Shift+Enter, Esc, what was found painted over the pages and the result shown brought into view.
//! Called from the bar of the PDF (`pdf_view::pdf_bar`), its keys (`pdf_keys`), the keyboard
//! before egui (`input_hook`), the column (`pdf_column_view`) and the Keys list ("Now",
//! `keys_list`). The logic is in `pdf_find.rs`.
//!
//! egui's traps (checked on 7/12): Esc takes the keyboard from a text box before the viewer reads
//! the keys (`memory/mod.rs` of egui), and Enter takes it from a box of one line, also with Shift
//! (`text_edit/builder.rs`): with the box focused both are taken before egui sees them
//! (`pdf_find_input`), as the address bar's Esc (`address_complete::keys`), so the box keeps the
//! keyboard; its arrows give it back after a click. While the box has the keyboard the viewer's
//! keys do not run (`viewer_keys` stops when egui wants the keyboard).

use eframe::egui::{self, Color32, Key, Modifiers};

use crate::App;
use crate::i18n::I18n;
use crate::icons::{self, Line};
use crate::pdf_find::{Find, Said};
use crate::pdf_text::{TextAnswer, TextAsk};

/// The texts of the search (Piero, 7/12 20:15); "no text" is selecting's (`pdf_select_view::NO_TEXT`).
pub(crate) const HINT: &str = "pdf-find-hint";
pub(crate) const COUNT: &str = "pdf-find-count";
pub(crate) const SEARCHING: &str = "pdf-find-searching";
pub(crate) const NONE: &str = "pdf-find-none";
/// The search stopped, the engine not answering (PV.2, audit 8/12).
pub(crate) const STOPPED: &str = "pdf-find-stopped";
pub(crate) const PREV: &str = "pdf-find-prev";
pub(crate) const NEXT: &str = "pdf-find-next";
pub(crate) const CLOSE: &str = "pdf-find-close";

/// The results painted over the pages: all in yellow, the one shown in orange, as browsers do.
const HIT: Color32 = Color32::from_rgba_premultiplied(110, 95, 0, 110);
const SHOWN: Color32 = Color32::from_rgba_premultiplied(170, 80, 0, 170);

/// The id of the box's field.
pub(crate) fn field_id() -> egui::Id {
    egui::Id::unique("pdf-find-field")
}

/// What the box's controls asked in a pass.
#[derive(Default)]
struct Clicked {
    changed: bool,
    step: i32,
    close: bool,
}

/// What the box shows in a pass: taken from the search by `Shown::of`, drawn by `find_box`.
struct Shown {
    said: Said,
    /// The field takes the keyboard in this pass, with all its text selected (`select`).
    focus: bool,
    select: bool,
}

impl Shown {
    /// What the box shows of `find` in this pass; the keyboard it asked for is given once.
    fn of(find: &mut Find) -> Self {
        Shown { said: find.said(), focus: std::mem::take(&mut find.focus), select: std::mem::take(&mut find.select) }
    }
}

impl App {
    /// The keys of the PDF open in the viewer (from `pdf_keys`, the viewer having the keyboard):
    /// Ctrl+F opens the box, or gives it the keyboard with its text selected. Its Esc is taken
    /// before egui (`pdf_find_input`).
    pub(crate) fn pdf_find_keys(&mut self, ctx: &egui::Context) {
        let Some(path) = self.pdf_open() else { return };
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            let pages = self.pdf.docs.get(&path).map_or(1, |o| o.doc.pages);
            self.pdf.find.open_on(&path, pages);
            ctx.request_repaint();
        }
    }

    /// What the keyboard gives before egui (`input_hook`): the repeats of the Esc that closed the
    /// box left out; with the box open, Esc closes it, before the selection takes it
    /// (`pdf_select_input`, after this) and the viewer (choice 6), unless something else has the
    /// keyboard (another field, a menu, a window that asks, the guide); with the box focused,
    /// Enter and Shift+Enter go to the next and the previous result (choice 7), Ctrl+F selects its
    /// text.
    pub(crate) fn pdf_find_input(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Another file shown, or the grid: the box closed.
        if self.pdf.find.open && self.pdf_open().is_none_or(|p| p != self.pdf.find.path) {
            self.pdf_find_close(ctx, false);
        }
        let focused = ctx.memory(|m| m.has_focus(field_id()));
        let others = ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some()) || self.help.open || self.asking();
        let find = &mut self.pdf.find;
        if find.esc_held {
            raw_input.events.retain(|e| match e {
                egui::Event::Key { key: Key::Escape, pressed: true, repeat: true, .. } => false,
                egui::Event::Key { key: Key::Escape, .. } => {
                    find.esc_held = false;
                    true
                }
                _ => true,
            });
        }
        if !find.open || !(focused || !others) {
            return;
        }
        let (mut step, mut close, mut released, mut select) = (0, false, false, false);
        raw_input.events.retain(|e| {
            let egui::Event::Key { key, pressed, modifiers, .. } = e else { return true };
            match key {
                Key::Escape if !modifiers.any() => {
                    if *pressed {
                        close = true;
                    } else {
                        released = close;
                    }
                }
                Key::Enter if focused && (!modifiers.any() || modifiers.matches_exact(Modifiers::SHIFT)) => {
                    if *pressed {
                        step += if modifiers.shift { -1 } else { 1 };
                    }
                }
                Key::F if focused && modifiers.matches_logically(Modifiers::COMMAND) => select |= *pressed,
                _ => return true,
            }
            false
        });
        if step != 0 {
            find.step(step);
            find.focus = true;
        }
        if select {
            (find.focus, find.select) = (true, true);
        }
        if close {
            self.pdf_find_close(ctx, !released);
        }
    }

    /// The box closed (Esc, `held`: still down, or its ✕): the keyboard back to the viewer, no more
    /// pages looked through.
    fn pdf_find_close(&mut self, ctx: &egui::Context, held: bool) {
        self.pdf.find.close();
        self.pdf.find.esc_held = held;
        ctx.memory_mut(|m| m.surrender_focus(field_id()));
        if let Some(open) = self.pdf.docs.get_mut(&self.pdf.find.path) {
            open.text.queue.retain(|a| !matches!(a, TextAsk::Find { .. }));
        }
        ctx.request_repaint();
    }

    /// The next block of pages the search waits for, in the queue of the PDF at `path` (once; not
    /// with an engine before 1.2, which has no text).
    fn pdf_find_ask(&mut self, path: &str) {
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        if open.text.old_engine {
            self.pdf.find.old_engine();
            return;
        }
        if let Some(ask) = self.pdf.find.ask() {
            open.text.ask(ask);
        }
    }

    /// The box, at the top right of the viewer's rectangle `rect`, while it is open on the PDF shown
    /// (closed when another file is shown, `pdf_find_input`).
    pub(crate) fn pdf_find_box(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(path) = self.pdf_open() else { return };
        if !self.pdf.find.open_at(&path) {
            return;
        }
        self.pdf_find_ask(&path);
        let ctx = ui.ctx().clone();
        let find = &mut self.pdf.find;
        let shown = Shown::of(find);
        let clicked = find_box(&ctx, rect, &self.i18n, &mut find.query, &shown);
        if clicked.changed {
            let shown = self.pdf.docs.get(&path).map_or(0, |o| o.shown as u32);
            let query = find.query.clone();
            find.typed(&query, shown);
            if let Some(open) = self.pdf.docs.get_mut(&path) {
                open.text.queue.retain(|a| !matches!(a, TextAsk::Find { .. }));
            }
            self.pdf_find_ask(&path);
        }
        let find = &mut self.pdf.find;
        if clicked.step != 0 {
            find.step(clicked.step);
            find.focus = true;
        }
        if clicked.close {
            self.pdf_find_close(&ctx, false);
            return;
        }
        if let (Some((page, rect)), Some(open)) = (self.pdf.find.take_show(), self.pdf.docs.get_mut(&path)) {
            open.moves.push(crate::pdf_column::Move::Show { page: page as usize, rect });
            ctx.request_repaint();
        }
        if self.pdf.find.searching() {
            ctx.request_repaint();
        }
    }

    /// Over the pages of the PDF at `path` drawn in `view` (`pdf_view::Open::on_screen`), before
    /// the selection: what was found, the result shown apart.
    pub(crate) fn pdf_find_paint(&mut self, ui: &egui::Ui, view: egui::Rect, path: &str) {
        let find = &self.pdf.find;
        let Some(open) = self.pdf.docs.get(path).filter(|_| find.open_at(path)) else { return };
        let painter = ui.painter_at(view);
        for (page, dest) in &open.on_screen {
            let Some(size) = open.column.sizes.get(*page) else { continue };
            let rect = [dest.min.x, dest.min.y, dest.max.x, dest.max.y];
            for (hit, shown) in find.hits_on(*page as u32) {
                for b in &hit.boxes {
                    let [l, t, r, bt] = crate::pdf_text::to_screen(*b, rect, *size);
                    painter.rect_filled(egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, bt)), 1.0, if shown { SHOWN } else { HIT });
                }
            }
        }
    }

    /// The box is open on the PDF shown: its keys in the Keys list, under "Now".
    pub(crate) fn pdf_find_open(&self) -> bool {
        self.pdf_open().is_some_and(|p| self.pdf.find.open_at(&p))
    }

    /// The answer to `ask` about the text of the PDF at `path` (`pdf_view::pdf_text_arrived`):
    /// finding takes those it asked (`TextAsk::Find`), and asks for the next block at once.
    pub(crate) fn pdf_find_got(&mut self, path: &str, ask: &TextAsk, answer: &Result<TextAnswer, String>) {
        let crate::pdf_view::State { find, docs, .. } = &mut self.pdf;
        let sizes = docs.get(path).map(|o| &o.column.sizes[..]).unwrap_or_default();
        if find.path == path && find.got(ask, answer, |page| sizes.get(page as usize).copied()) && find.open {
            self.pdf_find_ask(path);
        }
    }
}

/// The box at the top right of the viewer's rectangle `view`, with `query` in its field.
fn find_box(ctx: &egui::Context, view: egui::Rect, i18n: &I18n, query: &mut String, shown: &Shown) -> Clicked {
    let pos = egui::pos2(view.right() - crate::pdf_column::BAR - 10.0, view.top() + 10.0);
    let area = egui::Area::new(egui::Id::unique("pdf-find")).pivot(egui::Align2::RIGHT_TOP).fixed_pos(pos).constrain_to(view);
    area.show(ctx, |ui| egui::Frame::popup(ui.style()).show(ui, |ui| find_row(ui, i18n, query, shown)).inner).inner
}

/// The box's row: the field, what it says, the arrows to the previous and the next result, ✕.
fn find_row(ui: &mut egui::Ui, i18n: &I18n, query: &mut String, shown: &Shown) -> Clicked {
    let mut clicked = Clicked::default();
    ui.horizontal(|ui| {
        let field = ui.add(egui::TextEdit::singleline(query).id(field_id()).hint_text(i18n.t(HINT)).desired_width(220.0));
        if shown.focus {
            field.request_focus();
        }
        if shown.select {
            select_all(ui.ctx(), query);
        }
        clicked.changed = field.changed();
        let found = matches!(shown.said, Said::Count { .. } | Said::Stopped { total: 1.., .. });
        match shown.said {
            Said::Nothing => {}
            Said::Searching { page, pages } => {
                ui.label(i18n.t_args(SEARCHING, &[("page", &page.to_string()), ("pages", &pages.to_string())]));
                ui.spinner();
            }
            Said::Count { n, total, searching } => {
                crate::frames_view::counter(ui, i18n, COUNT, (n, total), egui::RichText::new);
                if searching {
                    ui.spinner();
                }
            }
            Said::NoResults => {
                ui.label(i18n.t(NONE));
            }
            Said::Stopped { n, total } => {
                if total > 0 {
                    crate::frames_view::counter(ui, i18n, COUNT, (n, total), egui::RichText::new);
                }
                ui.label(i18n.t(STOPPED));
            }
            Said::NoText => {
                ui.label(i18n.t(crate::pdf_select_view::NO_TEXT));
            }
            Said::OldEngine => {
                ui.label(i18n.t(crate::pdf_select_view::OLD_ENGINE));
            }
        }
        let prev = ui.add_enabled(found, icons::button(ui, Line::ChevronUp)).on_hover_text(i18n.t(PREV));
        let next = ui.add_enabled(found, icons::button(ui, Line::Down)).on_hover_text(i18n.t(NEXT));
        let close = ui.add(icons::small(ui, Line::Close)).on_hover_text(i18n.t(CLOSE));
        clicked.step = i32::from(next.clicked()) - i32::from(prev.clicked());
        clicked.close = close.clicked();
    });
    clicked
}

/// All the text of the box selected, as Ctrl+F in a browser leaves it: typing replaces it.
fn select_all(ctx: &egui::Context, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    if let Some(mut state) = egui::TextEdit::load_state(ctx, field_id()) {
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
        state.store(ctx, field_id());
    }
}

#[cfg(test)]
#[path = "pdf_find_view_tests.rs"]
mod tests;
