//! Selecting and copying the text of a PDF in the viewer (PDF22, #425): the pointer over the text,
//! the selection painted over the pages, Ctrl+A and Ctrl+C, Esc, the right-click menu's Copy the
//! text and Select all the text, and their notes in the status bar. Called from the column
//! (`pdf_column_view`), the PDF's keys (`pdf_view::pdf_keys`), the keyboard before egui
//! (`input_hook`), the viewer's double click and menu (`viewer`, `browser::viewer_menu`,
//! `Act::PdfCopyText`, `Act::PdfSelectAll`). The logic is in `pdf_select.rs` and `pdf_text.rs`.
//!
//! egui's traps (checked on 7/12): Esc takes the keyboard from a text box before the viewer reads
//! the keys, so it is caught before egui (`pdf_select_input`), as the address bar's; `Event::Copy`
//! is taken only with text selected and no box having the keyboard; on a PDF it never copies the
//! file (`input_hook`, Piero 9/12).

use eframe::egui::{self, Color32, Key, Modifiers};

use crate::App;
use crate::browser::MenuItem;
use crate::pdf_select::{self as select, Tell};
use crate::pdf_text::{TextAnswer, TextAsk, to_screen};

/// The texts of selecting and copying (Piero, 7/12 20:15): a document without text (also for
/// Ctrl+F), copying forbidden by its author, the text copied, the gathering of Select all.
pub(crate) const NO_TEXT: &str = "pdf-no-text";
pub(crate) const COPY_DENIED: &str = "pdf-copy-denied";
pub(crate) const COPIED: &str = "pdf-copied";
/// Too much text for one copy: up to which page it goes (PDFTAG).
pub(crate) const COPIED_TO: &str = "pdf-copied-to";
/// An engine that cannot read the text (before 1.2, or without PDFium), for selecting and finding
/// (PM.1, audit 8/12).
pub(crate) const OLD_ENGINE: &str = "pdf-text-old-engine";
pub(crate) const SELECT_ALL_BUSY: &str = "pdf-select-all-busy";
/// Ctrl+C on several pages whose text the engine did not give (PV.4, audit 8/12).
pub(crate) const NOT_COPIED: &str = "pdf-copy-failed";
/// The right-click menu's entries (`pdf_menu_items`).
pub(crate) const COPY_TEXT: &str = "pdf-ctx-copy-text";
pub(crate) const SELECT_ALL: &str = "pdf-ctx-select-all";

/// How long "Text copied" stays in the status bar (Piero, 9/12: it goes after 2 seconds); the
/// other notes of selecting stay as the other notes of the bar (`watch::NOTE_SECS`).
pub(crate) const COPIED_SECS: f64 = 2.0;

/// The colour over the text selected, as a marker over the page's own colours.
const SELECTED: Color32 = Color32::from_rgba_premultiplied(0, 72, 166, 90);
/// Screen points scrolled in a pass for each point the pointer is past the top or the bottom of
/// the view while it drags a selection.
const DRAG_SCROLL: f32 = 0.4;

/// Text selected on the page (P77, Piero, 9/12): the keyboard goes to the page, the search's box
/// stays open, so that Ctrl+C copies the selection (or says copying is forbidden) and not the
/// box's text.
pub(crate) fn keys_to_the_page(ctx: &egui::Context) {
    ctx.memory_mut(|m| m.surrender_focus(crate::pdf_find_view::field_id()));
}

fn corners(r: egui::Rect) -> [f32; 4] {
    [r.min.x, r.min.y, r.max.x, r.max.y]
}

impl App {
    /// In the column of the PDF at `path`, before it moves the pages: the pointer over the text
    /// (`pdf_view::Open::on_screen`, the pages as drawn in the last pass) selects, by dragging or
    /// with a double click on a word; a click elsewhere takes the selection away. True: the
    /// pointer is the selection's, the column does not move the pages with it.
    pub(crate) fn pdf_select_pointer(&mut self, ui: &egui::Ui, response: &egui::Response, path: &str) -> bool {
        let Some(open) = self.pdf.docs.get_mut(path) else { return false };
        let view = egui::Rect::from_min_max(response.rect.min, egui::pos2(response.rect.right() - crate::pdf_column::BAR, response.rect.bottom()));
        let on_screen: Vec<(u32, [f32; 4])> = open.on_screen.iter().map(|(p, r)| (*p as u32, corners(*r))).collect();
        let (pages, sel) = (&open.text.pages, &mut open.select);
        let inside = |p: &egui::Pos2| view.contains(*p);
        let primary = egui::PointerButton::Primary;
        if response.double_clicked()
            && let Some((page, i)) = response.interact_pointer_pos().filter(inside).and_then(|p| select::word_spot(&on_screen, pages, p.into()))
        {
            sel.word(page, &pages[&page], i);
            sel.took_double.set(true);
            keys_to_the_page(ui.ctx());
        } else if response.clicked() {
            sel.clear();
        }
        if response.drag_started_by(primary) {
            let origin = ui.input(|i| i.pointer.press_origin()).filter(inside);
            match origin.and_then(|o| select::press_spot(&on_screen, pages, o.into())) {
                Some(spot) => {
                    sel.press(spot);
                    keys_to_the_page(ui.ctx());
                }
                None if origin.is_some_and(|o| select::page_at(&on_screen, o.into()).is_some()) && !sel.no_text_told && select::without_text(&open.text, open.doc.pages) => {
                    sel.no_text_told = true;
                    sel.tell(if open.text.old_engine { Tell::OldEngine } else { Tell::NoText });
                }
                None => {}
            }
        }
        if sel.gathering() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if sel.dragging {
            // Let go: the last move may have come in this same pass, up to there.
            let end = response.drag_stopped().then(|| ui.input(crate::input_hook::drag_let_go)).flatten();
            sel.dragging = response.dragged_by(primary);
            match response.interact_pointer_pos().filter(|_| sel.dragging) {
                Some(p) => {
                    if let Some(spot) = select::drag_spot(&on_screen, pages, p.into()) {
                        sel.drag_to(spot);
                    }
                    // Past the top or the bottom of the view the pages scroll under the pointer.
                    let past = (p.y - view.bottom()).max(0.0) + (p.y - view.top()).min(0.0);
                    if past != 0.0 {
                        open.moves.push(crate::pdf_column::Move::By([0.0, past * DRAG_SCROLL]));
                        ui.ctx().request_repaint();
                    }
                }
                None => {
                    if let Some(spot) = end.and_then(|(p, _)| select::drag_spot(&on_screen, pages, p.into())) {
                        sel.drag_to(spot);
                    }
                }
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            return true;
        }
        let hover = ui.ctx().pointer_hover_pos().filter(|p| inside(p) && response.hovered());
        if hover.is_some_and(|p| select::word_spot(&on_screen, pages, p.into()).is_some()) && !response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        false
    }

    /// Over the pages of the PDF at `path` drawn in `view`, after them: the text selected; and
    /// what the selection has to say, said (`pdf_select_tell`). Before the requests of the pass
    /// are sent (`pdf_ask`), the text of a gathering no longer wanted leaves the queue.
    pub(crate) fn pdf_select_paint(&mut self, ui: &egui::Ui, view: egui::Rect, path: &str) {
        if let Some(open) = self.pdf.docs.get_mut(path) {
            open.text.drop_text(open.select.asked());
            // As chosen in Options > PDF now.
            open.select.copy_anyway = !self.settings.pdf_copy_rule;
        }
        self.pdf_select_tell(ui.ctx(), path);
        let Some(open) = self.pdf.docs.get(path).filter(|o| !o.select.is_empty()) else { return };
        let painter = ui.painter_at(view);
        for (page, rect) in &open.on_screen {
            let Some(text) = open.text.pages.get(&(*page as u32)) else { continue };
            let Some(range) = open.select.range_on(*page as u32, text.chars.len()) else { continue };
            for b in text.boxes(range) {
                let [l, t, r, bottom] = to_screen(b, corners(*rect), text.size);
                painter.rect_filled(egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, bottom)), 0.0, SELECTED);
            }
        }
    }

    /// What the selection of the PDF at `path` has to say (`pdf_select::Tell`): the text on the
    /// clipboard, and the notes in the status bar (`pdf_note`).
    fn pdf_select_tell(&mut self, ctx: &egui::Context, path: &str) {
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        for tell in open.select.told() {
            let busy = |n: u32| self.i18n.t_args(SELECT_ALL_BUSY, &[("pages", &n.to_string())]);
            let mut secs = crate::watch::NOTE_SECS;
            let note = match tell {
                Tell::Copied(text) => {
                    ctx.copy_text(text);
                    secs = COPIED_SECS;
                    self.i18n.t(COPIED)
                }
                Tell::CopiedTo(text, page) => {
                    ctx.copy_text(text);
                    self.i18n.t_args(COPIED_TO, &[("page", &page.to_string())])
                }
                Tell::Denied => self.i18n.t(COPY_DENIED),
                Tell::NotCopied => self.i18n.t(NOT_COPIED),
                Tell::NoText => self.i18n.t(NO_TEXT),
                Tell::OldEngine => self.i18n.t(OLD_ENGINE),
                Tell::Busy(n) => busy(n),
                Tell::Gathered(n) => {
                    if self.status.status_note == Some(busy(n)) {
                        (self.status.status_note, self.status.note_until) = (None, None);
                    }
                    continue;
                }
            };
            self.pdf_note(ctx, note, secs);
        }
    }

    /// A short note in the status bar of the viewer (and of the grid), gone after a while
    /// (`watch::NOTE_SECS`), as the other notes of the bar: "Text copied" and the like, for
    /// selecting and for finding in a PDF, and why Ctrl + E opens no pages. Not seen at full screen, where the bar is not shown.
    /// It stays `secs` ("Text copied" less, `COPIED_SECS`); `notice_gone` takes it away.
    pub(crate) fn pdf_note(&mut self, ctx: &egui::Context, note: String, secs: f64) {
        self.status.status_note = Some(note);
        self.status.note_until = Some(ctx.input(|i| i.time) + secs);
        ctx.request_repaint();
    }

    /// The keys of the PDF open in the viewer (from `pdf_keys`, the viewer having the keyboard):
    /// Ctrl+A selects all its text.
    pub(crate) fn pdf_select_keys(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            self.pdf_select_all();
            ctx.request_repaint();
        }
    }

    /// Text of the PDF shown is selected: Esc takes it away first (`pdf_select_input`), said under
    /// "Now" in the Keys list (G15.2, audit 15/12).
    pub(crate) fn pdf_text_selected(&self) -> bool {
        self.pdf_open().and_then(|p| self.pdf.docs.get(&p)).is_some_and(|o| !o.select.is_empty())
    }

    /// The keyboard is the viewer's: no text box has it, no menu, window or page is over the
    /// viewer: the guide, the Options or a window that asks (`asking`), Measure's results (the same
    /// as `input_hook` asks before it copies the files).
    pub(crate) fn pdf_select_has_keys(&self, ctx: &egui::Context) -> bool {
        let over = self.convert.is_some() || self.page_over() || self.show.is_some() || self.editor.is_some() || self.rename.is_some() || self.new_folder.is_some();
        let windows = self.help.open || self.asking() || self.measure_copies();
        let egui = ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some());
        let label = ctx.plugin::<egui::text_selection::LabelSelectionState>().lock().has_selection();
        !(over || windows || egui || label)
    }

    /// What the keyboard gives before egui (`input_hook`), the viewer on a PDF with text selected:
    /// Ctrl+C copies it, taken out of `raw_input` (without a selection `input_hook` drops it);
    /// Esc takes the selection away (after the search's box, which takes it first), not the
    /// viewer's, its repeats neither while it is held. Without a selection, or with a text box,
    /// a menu or a window having the keyboard, they are left.
    pub(crate) fn pdf_select_input(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let Some(path) = self.pdf_open() else { return };
        if !self.pdf_select_has_keys(ctx) {
            return;
        }
        let Some(open) = self.pdf.docs.get_mut(&path) else { return };
        let selected = !open.select.is_empty();
        let (mut held, mut esc, mut copy) = (open.select.esc_held, false, false);
        raw_input.events.retain(|e| match e {
            egui::Event::Key { key: Key::Escape, pressed: true, repeat, modifiers, .. } if modifiers.is_none() && ((selected && !esc) || (*repeat && held)) => {
                (esc, held) = (true, true);
                false
            }
            egui::Event::Key { key: Key::Escape, pressed: false, .. } => {
                held = false;
                true
            }
            egui::Event::Copy if selected => {
                copy = true;
                false
            }
            _ => true,
        });
        open.select.esc_held = held;
        if copy && let Some(ask) = open.select.copy(&open.text) {
            open.text.ask(ask);
        }
        if esc {
            open.select.clear();
        }
        if esc || copy {
            ctx.request_repaint();
        }
    }

    /// The double click of the viewer was on the text, a word selected: not the viewer's (back to
    /// the grid or full screen). Read once.
    pub(crate) fn pdf_takes_double_click(&self) -> bool {
        let path = self.pdf_open();
        path.and_then(|p| self.pdf.docs.get(&p)).is_some_and(|o| o.select.took_double.take())
    }

    /// The viewer's right-click menu on a PDF, after Full screen: Copy the text (`COPY_TEXT`, with
    /// text selected) and Select all the text (`SELECT_ALL`, unless the engine has no text).
    pub(crate) fn pdf_menu_items(&self) -> Vec<MenuItem> {
        let Some(open) = self.pdf_open().and_then(|p| self.pdf.docs.get(&p)) else { return Vec::new() };
        let t = |id| self.i18n.t(id);
        let mut items = Vec::new();
        if !open.select.is_empty() {
            items.push(Some((t(COPY_TEXT), t("key-copy"), crate::actions::Act::PdfCopyText)));
        }
        if !open.text.old_engine {
            items.push(Some((t(SELECT_ALL), t("key-select-all"), crate::actions::Act::PdfSelectAll)));
        }
        items
    }

    /// Copy the text, from the right-click menu: as Ctrl+C.
    pub(crate) fn pdf_copy_text(&mut self, ctx: &egui::Context) {
        let Some(open) = self.pdf_open().and_then(|p| self.pdf.docs.get_mut(&p)) else { return };
        if let Some(ask) = open.select.copy(&open.text) {
            open.text.ask(ask);
        }
        ctx.request_repaint();
    }

    /// Select all the text, from the right-click menu and Ctrl+A: the whole document, its text
    /// gathered from the engine; with an engine without text, that it needs updating.
    pub(crate) fn pdf_select_all(&mut self) {
        let Some(open) = self.pdf_open().and_then(|p| self.pdf.docs.get_mut(&p)) else { return };
        if open.text.old_engine {
            open.select.clear();
            open.select.tell(Tell::OldEngine);
        } else if let Some(ask) = open.select.all(open.doc.pages, open.text.copy) {
            open.text.ask(ask);
        }
    }

    /// The answer to `ask` about the text of the PDF at `path` (`pdf_view::pdf_text_arrived`):
    /// selecting takes those it asked (`TextAsk::Text`), the others are for finding.
    pub(crate) fn pdf_select_got(&mut self, path: &str, ask: &TextAsk, answer: &Result<TextAnswer, String>) {
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        if let Some(next) = open.select.got(ask, answer) {
            open.text.ask(next);
        }
    }
}

#[cfg(test)]
#[path = "pdf_select_view_tests.rs"]
mod tests;
