//! Ctrl+F in a PDF in the viewer (PDF22, #425): its box at the top right of the viewer, Enter and
//! Shift+Enter, Esc, what was found painted over the pages and the result shown brought into view.
//! The box is small and stays as it is whatever it says (`find_box`; Piero, 7/12: it was too wide,
//! it grew and shrank as its text changed, and the message of a scan could not be read).
//! Called from the viewer (`viewer`, over the pages), the PDF's keys (`pdf_keys`), the keyboard
//! before egui (`input_hook`), the column (`pdf_column_view`) and the Keys list ("Now",
//! `keys_list`). The logic is in `pdf_find.rs`.
//!
//! egui's traps (checked on 7/12): Esc takes the keyboard from a text box before the viewer reads
//! the keys (`memory/mod.rs` of egui), and Enter takes it from a box of one line, also with Shift
//! (`text_edit/builder.rs`): with the box focused both are taken before egui sees them
//! (`pdf_find_input`), as the address bar's Esc (`address_complete::keys`), so the box keeps the
//! keyboard; its arrows give it back after a click. While the box has the keyboard the viewer's
//! keys do not run (`viewer_keys` stops when egui wants the keyboard). Text selected on the page
//! takes the keyboard from the box, which stays open (`pdf_select_view::keys_to_the_page`).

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
pub(crate) const TOO_MANY: &str = "pdf-find-too-many";
pub(crate) const PREV: &str = "pdf-find-prev";
pub(crate) const NEXT: &str = "pdf-find-next";
pub(crate) const CLOSE: &str = "pdf-find-close";

/// The results painted over the pages: all in yellow, the one shown in orange, as browsers do.
pub(crate) const HIT: Color32 = Color32::from_rgba_premultiplied(110, 95, 0, 110);
const SHOWN: Color32 = Color32::from_rgba_premultiplied(170, 80, 0, 170);

/// The box: its width (narrower, down to `NARROWEST`, only in a window without the room), the
/// room around its rows, how far it is from the viewer's top and from its scroll bar, the room
/// between its controls and its rows, the side of its buttons (and the height of its field), the
/// side of the lens in the field and the height of the line under the field.
const WIDTH: f32 = 300.0;
const NARROWEST: f32 = 180.0;
const MARGIN: f32 = 8.0;
const EDGE: f32 = 10.0;
const GAP: f32 = 4.0;
const BUTTON: f32 = 26.0;
const LENS: f32 = 14.0;
const LINE: f32 = 2.0;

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
    /// While the search goes through the pages: how much of the document it has looked through.
    progress: Option<f32>,
    /// The field takes the keyboard in this pass, with all its text selected (`select`).
    focus: bool,
    select: bool,
}

impl Shown {
    /// What the box shows of `find` in this pass; the keyboard it asked for is given once.
    fn of(find: &mut Find) -> Self {
        Shown { said: find.said(), progress: find.progress(), focus: std::mem::take(&mut find.focus), select: std::mem::take(&mut find.select) }
    }

    /// The box saying `said`, for the tests of where it is drawn.
    #[cfg(test)]
    fn saying(said: Said) -> Self {
        let progress = matches!(said, Said::Searching { .. } | Said::Count { searching: true, .. }).then_some(0.4);
        Shown { said, progress, focus: false, select: false }
    }
}

/// Where the box and its controls were drawn in the last pass, for the tests: they stay still
/// whatever the box says (Piero, 7/12).
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    whole: egui::Rect,
    field: egui::Rect,
    prev: egui::Rect,
    next: egui::Rect,
    close: egui::Rect,
}

#[cfg(test)]
thread_local! {
    static PLACED: std::cell::Cell<Option<Placed>> = const { std::cell::Cell::new(None) };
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
    /// keyboard (another field, a menu, a window that asks, the guide); with the box open, Enter and
    /// Shift+Enter go to the next and the previous result, also with the keyboard on the page after
    /// a selection (choice 7, changed by Piero on 9/12: only with the box closed Enter is the
    /// viewer's); with the box focused, Ctrl+F selects its text, Ctrl+L on a PDF with layers closes
    /// it and shows the layers (PDF38).
    pub(crate) fn pdf_find_input(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Another file shown, or the grid: the box closed.
        if self.pdf.find.open && self.pdf_open().is_none_or(|p| p != self.pdf.find.path) {
            self.pdf_find_close(ctx, false);
        }
        let focused = ctx.memory(|m| m.has_focus(field_id()));
        let layered = self.pdf_layers().is_some();
        let has_keys = self.pdf_find_has_keys(ctx);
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
        if !find.open || !has_keys {
            return;
        }
        let (mut step, mut close, mut released, mut select, mut layers) = (0, false, false, false, false);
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
                Key::Enter if (!modifiers.any() || modifiers.matches_exact(Modifiers::SHIFT)) => {
                    if *pressed {
                        step += if modifiers.shift { -1 } else { 1 };
                    }
                }
                Key::F if focused && modifiers.matches_logically(Modifiers::COMMAND) => select |= *pressed,
                Key::L if focused && layered && modifiers.matches_logically(Modifiers::COMMAND) => layers |= *pressed,
                _ => return true,
            }
            false
        });
        if step != 0 {
            find.step(step);
            // The keyboard stays where it was: in the box, or on the page with its selection.
            find.focus |= focused;
        }
        if select {
            (find.focus, find.select) = (true, true);
        }
        if close {
            self.pdf_find_close(ctx, !released);
        }
        if layers {
            self.pdf_layers_toggle();
            ctx.memory_mut(|m| m.surrender_focus(field_id()));
        }
    }

    /// The box closed (Esc, `held`: still down, or its ✕): the keyboard back to the viewer, no more
    /// pages looked through.
    fn pdf_find_close(&mut self, ctx: &egui::Context, held: bool) {
        self.pdf_find_stop();
        self.pdf.find.esc_held = held;
        ctx.memory_mut(|m| m.surrender_focus(field_id()));
        ctx.request_repaint();
    }

    /// The box closed, no more pages looked through (also for the layers panel, `pdf_layers_toggle`).
    pub(crate) fn pdf_find_stop(&mut self) {
        self.pdf.find.close();
        if let Some(open) = self.pdf.docs.get_mut(&self.pdf.find.path) {
            open.text.queue.retain(|a| !matches!(a, TextAsk::Find { .. }));
        }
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

    /// The box's Esc and Enter are its own (`pdf_find_input`): it has the keyboard, or nothing else
    /// has it (another field, a menu, a window that asks, the guide).
    pub(crate) fn pdf_find_has_keys(&self, ctx: &egui::Context) -> bool {
        let focused = ctx.memory(|m| m.has_focus(field_id()));
        let others = ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some()) || self.help.open || self.asking() || self.page_over();
        focused || !others
    }

    /// The answer to `ask` about the text of the PDF at `path` (`pdf_view::pdf_text_arrived`):
    /// finding takes those it asked (`TextAsk::Find`), and asks for the next block at once.
    pub(crate) fn pdf_find_got(&mut self, path: &str, ask: &TextAsk, answer: &Result<TextAnswer, String>) {
        let crate::pdf_view::State { find, docs, .. } = &mut self.pdf;
        if let (true, TextAsk::Chars(page)) = (find.path == path, ask) {
            find.chars_got(*page, answer);
        }
        let sizes = docs.get(path).map(|o| &o.column.sizes[..]).unwrap_or_default();
        if find.path == path && find.got(ask, answer, |page| sizes.get(page as usize).copied()) && find.open {
            self.pdf_find_ask(path);
        }
    }
}

/// The box at the top right of the viewer's rectangle `view`, with `query` in its field: always as
/// wide (`WIDTH`; narrower only in a window without the room) and, but for the message of a
/// document without text, as tall, whatever it says: the field and its buttons in a row, a line as
/// wide as the box, and under it a row of its own for what the box says, each text whole.
fn find_box(ctx: &egui::Context, view: egui::Rect, i18n: &I18n, query: &mut String, shown: &Shown) -> Clicked {
    let right = view.right() - crate::pdf_column::BAR - EDGE;
    let width = WIDTH.min(right - view.left() - EDGE - 2.0 * MARGIN).max(NARROWEST);
    let area = egui::Area::new(egui::Id::unique("pdf-find")).pivot(egui::Align2::RIGHT_TOP).fixed_pos(egui::pos2(right, view.top() + EDGE)).constrain_to(view);
    let drawn = area.show(ctx, |ui| {
        // Over the viewer, dark in both themes.
        crate::theme::on_dark(ui);
        let frame = egui::Frame::popup(ui.style()).inner_margin(MARGIN);
        frame.show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            ui.spacing_mut().button_padding = egui::Vec2::splat((BUTTON - icons::ICON) / 2.0);
            let clicked = find_row(ui, i18n, query, shown);
            progress_line(ui, shown.progress);
            says(ui, i18n, shown.said);
            clicked
        })
        .inner
    });
    #[cfg(test)]
    PLACED.with(|p| p.set(p.get().map(|placed| Placed { whole: drawn.response.rect, ..placed })));
    drawn.inner
}

/// The box's first row: the field, as wide as what the buttons leave, the arrows to the previous
/// and the next result, ✕.
fn find_row(ui: &mut egui::Ui, i18n: &I18n, query: &mut String, shown: &Shown) -> Clicked {
    let mut clicked = Clicked::default();
    ui.horizontal(|ui| {
        let size = egui::vec2(ui.available_width() - 3.0 * (BUTTON + GAP), BUTTON);
        let lens = icons::line_in(ui.ctx(), Line::Lens, LENS, ui.visuals().weak_text_color());
        let edit = egui::TextEdit::singleline(query).id(field_id()).hint_text(i18n.t(HINT)).prefix(lens);
        let field = ui.add_sized(size, edit.desired_width(f32::INFINITY).align(egui::Align2::LEFT_CENTER)).accessible_name(i18n.t(HINT));
        if shown.focus {
            field.request_focus();
        }
        if shown.select {
            select_all(ui.ctx(), query);
        }
        clicked.changed = field.changed();
        let found = matches!(shown.said, Said::Count { .. } | Said::Stopped { total: 1.., .. } | Said::TooMany { .. });
        let prev = ui.add_enabled(found, tool(ui, Line::ChevronUp)).on_hover_text(i18n.t(PREV));
        let next = ui.add_enabled(found, tool(ui, Line::Down)).on_hover_text(i18n.t(NEXT));
        let close = ui.add(tool(ui, Line::Close)).on_hover_text(i18n.t(CLOSE));
        #[cfg(test)]
        PLACED.with(|p| p.set(Some(Placed { whole: egui::Rect::NOTHING, field: field.rect, prev: prev.rect, next: next.rect, close: close.rect })));
        clicked.step = i32::from(next.clicked()) - i32::from(prev.clicked());
        clicked.close = close.clicked();
    });
    clicked
}

/// A button of the box: a line icon, framed only under the pointer.
fn tool(ui: &egui::Ui, icon: Line) -> egui::Button<'static> {
    egui::Button::image(icons::line(ui, icon, icons::ICON)).frame_when_inactive(false).min_size(egui::Vec2::splat(BUTTON))
}

/// The line under the field, as wide as the box: while the search goes through the pages, the part
/// of the document it has looked through (`progress`, 0 to 1) in the accent colour.
fn progress_line(ui: &mut egui::Ui, progress: Option<f32>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), LINE), egui::Sense::hover());
    let v = ui.visuals();
    ui.painter().rect_filled(rect, LINE / 2.0, v.widgets.noninteractive.bg_stroke.color);
    if let Some(done) = progress {
        // A piece from the start: the search is seen going before its first block is back.
        let part = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * done.clamp(0.04, 1.0), LINE));
        ui.painter().rect_filled(part, LINE / 2.0, crate::theme::accent(v));
    }
}

/// The box's last row, what it says, in a room as wide as the box and one line tall also when it
/// says nothing: the count, the pages looked through (fainter), no results (in the colour of a
/// warning). A text wider than the box goes on to the next line, as the messages of a document
/// without text, of an engine that cannot read the text and of a search stopped, each with its
/// triangle: nothing is cut. A search stopped after some results says their count above it.
fn says(ui: &mut egui::Ui, i18n: &I18n, said: Said) {
    let count = |n: usize, total: usize| i18n.t_args(COUNT, &[("n", &n.to_string()), ("total", &total.to_string())]);
    if let Said::Stopped { n, total: total @ 1.. } | Said::TooMany { n, total } = said {
        ui.label(egui::RichText::new(count(n, total)).color(ui.visuals().text_color()));
    }
    let v = ui.visuals();
    let (text, colour) = match said {
        Said::Nothing => (String::new(), v.text_color()),
        Said::Searching { page, pages } => (i18n.t_args(SEARCHING, &[("page", &page.to_string()), ("pages", &pages.to_string())]), crate::theme::faint(v)),
        Said::Count { n, total, .. } => (count(n, total), v.text_color()),
        Said::NoResults => (i18n.t(NONE), v.warn_fg_color),
        Said::Stopped { .. } => (i18n.t(STOPPED), v.text_color()),
        Said::TooMany { .. } => (i18n.t_plain(TOO_MANY, &[]), v.text_color()),
        Said::NoText => (i18n.t(crate::pdf_select_view::NO_TEXT), v.text_color()),
        Said::OldEngine => (i18n.t(crate::pdf_select_view::OLD_ENGINE), v.text_color()),
    };
    let line = ui.text_style_height(&egui::TextStyle::Body);
    ui.horizontal_top(|ui| {
        ui.set_min_height(line);
        if matches!(said, Said::NoText | Said::OldEngine | Said::Stopped { .. } | Said::TooMany { .. }) {
            crate::theme::warning_icon(ui, line);
        }
        ui.add(egui::Label::new(egui::RichText::new(text).color(colour)).wrap());
    });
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
