//! The list of the results of Ctrl+F in a PDF in the viewer (PDF37): a panel on the right of the
//! pages while the search box is open on the PDF shown, as wide as its edge is dragged; there from
//! the start, so that the box does not move when the first result comes (Piero, 7/12: the box
//! stays where it is). A row for each result: a piece of its sentence, the match highlighted as on the
//! page, and its page's number; a click shows it, as Enter would, and gives the keyboard back to
//! the box; the row of the result shown follows Enter. The rows come from the top, each with its
//! sentence, and never move (P72, `Find::list_ready`); under them one still "…" while more are to
//! come. Only the rows in sight and the next ones ask for their sentences. The logic is in
//! `pdf_find_list.rs`. Also the panels of the PDF on the right of the viewer together
//! (`pdf_panels`), each at most a third of the viewer wide (P72, `panel_most`).

use std::ops::Range;

use eframe::egui::{self, text::LayoutJob};

use crate::App;
use crate::pdf_find_list::{CUT, Snippet, fit_before, panel_most};
use crate::pdf_text::TextAsk;

/// The texts of the list.
const TITLE: &str = "pdf-find-list-title";
const PAGE: &str = "pdf-find-list-page";
/// The panel's width when it first opens.
const WIDTH: f32 = 280.0;
/// The room above and under the text of a row, and at its sides.
const PAD: f32 = 4.0;
/// The share of a row's room the text before the match may take: the match and what follows it
/// are seen.
const BEFORE_SHARE: f32 = 0.4;

// Where the rows were drawn in the last pass, for the tests.
#[cfg(test)]
thread_local! {
    pub(crate) static ROWS: std::cell::RefCell<Vec<(usize, egui::Rect)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What a row shows of its result.
struct Row<'a> {
    page: u32,
    /// None when the engine could not read its page.
    snippet: Option<&'a Snippet>,
    /// The result shown.
    shown: bool,
}

impl App {
    /// The panels of the PDF shown on the right of the viewer, before its pages are laid out: the
    /// list of the results of Ctrl+F (PDF37) and the layers (PDF38).
    pub(crate) fn pdf_panels(&mut self, ui: &mut egui::Ui) {
        self.pdf_find_list(ui);
        self.pdf_layers_panel(ui);
    }

    /// The list of results, while the box of Ctrl+F is open on the PDF shown: drawn, a row clicked
    /// shown, the sentences of the rows in sight asked for.
    fn pdf_find_list(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.pdf_open() else { return };
        if !self.pdf.find.open_at(&path) {
            return;
        }
        let mut drawn = (None, 0..0);
        let range = egui::Rangef::new(crate::pdf_find_list::PANEL_LEAST, panel_most(ui.available_width()));
        egui::Panel::right("pdf-find-list").resizable(true).default_size(WIDTH).size_range(range).show(ui, |ui| drawn = self.pdf_find_rows(ui));
        let (clicked, in_sight) = drawn;
        if let Some(i) = clicked {
            self.pdf.find.choose(i);
            self.pdf.find.focus = true;
            ui.ctx().request_repaint();
        }
        self.pdf_find_list_ask(&path, in_sight);
    }

    /// The title and the rows in sight; the row clicked, and the rows whose sentences to ask for:
    /// those in sight and as many after the last one shown.
    fn pdf_find_rows(&mut self, ui: &mut egui::Ui) -> (Option<usize>, Range<usize>) {
        ui.add_space(PAD);
        ui.strong(self.i18n.t(TITLE));
        ui.separator();
        let follow = self.pdf.find.take_follow();
        let find = &self.pdf.find;
        let (hits, current) = find.results();
        let (ready, waiting) = (find.list_ready(), find.list_waiting());
        let height = ui.text_style_height(&egui::TextStyle::Body) + 2.0 * PAD;
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        // The row of the result shown, out of sight: brought to the middle.
        let last = ui.data(|d| d.get_temp::<Range<usize>>(sight_id()));
        if let Some(i) = follow.filter(|i| last.as_ref().is_none_or(|r| !r.contains(i))) {
            area = area.vertical_scroll_offset((i as f32 * height - ui.available_height() / 2.0).max(0.0));
        }
        let mut clicked = None;
        let mut in_sight = 0..0;
        area.show_rows(ui, height, ready + usize::from(waiting), |ui, range| {
            #[cfg(test)]
            ROWS.with(|r| r.borrow_mut().clear());
            for i in range.clone() {
                if i == ready {
                    waiting_row(ui, height);
                    continue;
                }
                let (page, hit) = &hits[i];
                let row = Row { page: *page, snippet: find.list.get(*page, hit.first), shown: current == Some(i) };
                let r = row_ui(ui, &self.i18n, &row, height);
                if follow == Some(i) {
                    r.scroll_to_me(None);
                }
                #[cfg(test)]
                ROWS.with(|rows| rows.borrow_mut().push((i, r.rect)));
                if r.clicked() {
                    clicked = Some(i);
                }
            }
            in_sight = range;
        });
        ui.data_mut(|d| d.insert_temp(sight_id(), in_sight.clone()));
        let ask = in_sight.start..in_sight.end.max(ready + in_sight.len().max(1));
        (clicked, ask)
    }

    /// The sentences of the rows `in_sight`: from the characters kept of their pages, or asked of
    /// the engine after what the pages on screen wait for (`pdf_text::Texts`).
    fn pdf_find_list_ask(&mut self, path: &str, in_sight: Range<usize>) {
        let crate::pdf_view::State { find, docs, .. } = &mut self.pdf;
        let Some(open) = docs.get_mut(path) else { return };
        for page in find.list_wanted(in_sight) {
            match open.text.pages.get(&page).cloned() {
                Some(t) => find.chars_read(page, Some(&t)),
                None => open.text.ask(TextAsk::Chars(page)),
            }
        }
    }
}

/// Where the rows in sight of the last pass are kept.
fn sight_id() -> egui::Id {
    egui::Id::unique("pdf-find-list-sight")
}

/// A row of the list, `height` tall and as wide as the panel: highlighted when its result is the
/// one shown, or under the pointer; the number of its page on the right, its sentence in the room
/// left (the whole sentence when pointed at).
fn row_ui(ui: &mut egui::Ui, i18n: &crate::i18n::I18n, row: &Row, height: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    let v = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    if row.shown {
        painter.rect_filled(rect, 2.0, v.selection.bg_fill);
    } else if response.hovered() {
        painter.rect_filled(rect, 2.0, v.widgets.hovered.weak_bg_fill);
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let number = painter.layout_no_wrap(i18n.t_args(PAGE, &[("page", &(row.page + 1).to_string())]), font.clone(), crate::theme::faint(&v));
    let size = number.size();
    painter.galley(egui::pos2(rect.right() - PAD - size.x, rect.center().y - size.y / 2.0), number, v.text_color());
    let room = (rect.width() - size.x - 3.0 * PAD).max(0.0);
    let job = row.snippet.map_or_else(LayoutJob::default, |s| sentence(ui, s, room, &font));
    let text = painter.layout_job(job);
    painter.galley(egui::pos2(rect.left() + PAD, rect.center().y - text.size().y / 2.0), text, v.text_color());
    match row.snippet {
        Some(s) => response.on_hover_text(format!("{}{}{}", s.before, s.found, s.after)),
        None => response,
    }
}

/// Under the last row shown while more are to come: one still "…".
fn waiting_row(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    let v = ui.visuals();
    let text = ui.painter().layout_no_wrap(CUT.into(), egui::TextStyle::Body.resolve(ui.style()), crate::theme::faint(v));
    ui.painter().galley(egui::pos2(rect.left() + PAD, rect.center().y - text.size().y / 2.0), text, v.text_color());
}

/// The sentence of a row in `room` points: what comes before the match cut from the left to a
/// share of the room (`fit_before`), the match highlighted as on the page, what follows cut at the
/// right edge.
fn sentence(ui: &egui::Ui, s: &Snippet, room: f32, font: &egui::FontId) -> LayoutJob {
    let v = ui.visuals();
    let width = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), v.text_color()).size().x;
    let most = (room * BEFORE_SHARE).min(room - width(&s.found)).max(0.0);
    let before = fit_before(&s.before, |b| width(b) <= most);
    let plain = egui::TextFormat::simple(font.clone(), v.text_color());
    let mut job = LayoutJob::default();
    job.append(&before, 0.0, plain.clone());
    job.append(&s.found, 0.0, egui::TextFormat { background: crate::pdf_find_view::HIT, ..plain.clone() });
    job.append(&s.after, 0.0, plain);
    job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    job
}

#[cfg(test)]
#[path = "pdf_find_list_view_tests.rs"]
mod tests;
