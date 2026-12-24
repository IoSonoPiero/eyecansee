//! The page of the PDF open in the viewer, in the status bar (Piero, 8/12): «Page n / total» with
//! the number in a thin frame that a click turns into a field (`bar_field`, as the zoom's
//! percentage): Enter goes to the page typed, Esc leaves the page as it is; at its sides the
//! arrows to the page before and after, then a spinner while a page on screen is drawn, and why
//! the page shown could not be drawn. It took the place of the bar drawn over the bottom of the
//! pages, which said the page a second time. The pages of a TIFF and the frames of an animation
//! keep their bar over the picture (`frames_view`).

use eframe::egui;

use crate::App;
use crate::i18n::I18n;
use crate::icons::Line;
use crate::pdf_column::Move;

/// The side of the arrows and of the spinner, in points, as the zoom's − and +.
const SIDE: f32 = 16.0;
/// Where the number goes in the text of the page (`frames-page`), to split it around the field.
const MARK: &str = "\u{1}";
/// What the pointer over the number says (Piero, 8/12).
const FIELD_HINT: &str = "pdf-page-field-hint";

/// What the page's controls ask in a pass: kept in egui's memory until the bar is drawn
/// (`pdf_page_asked`), as the status bar is drawn without changing the app.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    Go(Move),
    /// The strip of the thumbnails shown or hidden (PDF36), as F9.
    Strip,
    /// Esc left the field and is still down: its repeats are not the viewer's.
    EscHeld,
}

/// The id of the number and of its field (`bar_field`).
pub(crate) fn field_id() -> egui::Id {
    egui::Id::unique("pdf-page-field")
}

fn asked_id() -> egui::Id {
    egui::Id::unique("pdf-page-asked")
}

/// Where the page's controls were drawn in the last pass, for the tests.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    back: egui::Rect,
    field: egui::Rect,
    forward: egui::Rect,
}

#[cfg(test)]
thread_local! {
    static PLACED: std::cell::Cell<Option<Placed>> = const { std::cell::Cell::new(None) };
    /// Where the button of the strip of the thumbnails was drawn in the last pass (PDF36).
    pub(crate) static STRIP_BUTTON: std::cell::Cell<Option<egui::Rect>> = const { std::cell::Cell::new(None) };
}

/// The page typed in the field, from 0, of a document of `pages` pages: a number before the first
/// page is the first, one past the last is the last; nothing, or anything but a number, is no page.
pub(crate) fn typed(text: &str, pages: usize) -> Option<usize> {
    let text = text.trim();
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    // More digits than a number holds: past the last page.
    Some(text.parse::<usize>().unwrap_or(usize::MAX).clamp(1, pages.max(1)) - 1)
}

impl App {
    /// In the viewer's status bar, the page of the PDF at `path` when it is the one open, else
    /// their place alone (false: not a PDF, nothing drawn). Of one page too, "Page 1 / 1", with
    /// the arrows and the button of the strip, which it has not, off (D325).
    pub(crate) fn pdf_page_status(&self, ui: &mut egui::Ui, path: &str) -> bool {
        if !crate::decode::is_pdf(path) {
            return false;
        }
        // Not read yet: their place alone, blank, so that the bar has as many rows before the pages
        // are known as after (D316).
        let there = self.pdf_status(path).zip(self.pdf.docs.get(path));
        let ((id, place), open) = there.map_or((("frames-page", (1, 1)), None), |(status, open)| (status, Some(open)));
        ui.add_visible(open.is_some(), egui::Separator::default());
        // At the left of the page, as the strip at the left of the pages (PDF36).
        let tip = if self.settings.pdf_strip { "pdf-strip-hide" } else { "pdf-strip-show" };
        // White with the icon in the bar's blue, as Keys, Layers and the ✕ of the copy (XB2).
        let icon = crate::icons::bar_icon(ui, Line::Pages, SIDE);
        let (strip, asked) = crate::bar_rows::whole(ui, "pdf-page", |ui| {
            let strip = if open.is_some() { ui.add_enabled(place.1 > 1, icon) } else { ui.add_visible(false, icon) };
            (strip.on_hover_text(self.i18n.t(tip)), page_group(ui, &self.i18n, id, place, open.map(|o| o.drawing)))
        });
        if strip.clicked() {
            ui.data_mut(|d| d.insert_temp(asked_id(), Asked::Strip));
        }
        #[cfg(test)]
        STRIP_BUTTON.with(|b| b.set(Some(strip.rect)));
        if let Some(asked) = asked {
            ui.data_mut(|d| d.insert_temp(asked_id(), asked));
            ui.ctx().request_repaint();
        }
        if let Some(open) = open
            && let Some(e) = open.pages.get(&open.shown).and_then(|d| d.failed.as_ref())
        {
            ui.separator();
            ui.label(crate::theme::alert(self.i18n.load_error(e)));
        }
        true
    }

    /// After the status bar is drawn: what the page's controls asked in it.
    pub(crate) fn pdf_page_asked(&mut self, ctx: &egui::Context) {
        let asked = ctx.data_mut(|d| {
            let asked = d.get_temp::<Asked>(asked_id());
            d.remove::<Asked>(asked_id());
            asked
        });
        match asked {
            Some(Asked::Go(mv)) => self.pdf_move(ctx, vec![mv]),
            Some(Asked::Strip) => self.pdf_strip_toggle(ctx),
            Some(Asked::EscHeld) => self.pdf.find.esc_held = true,
            None => {}
        }
    }
}

/// The page's controls, kept together on a row of the bar: the arrow back, the text of the page
/// (`id`, `frames-page`) with page `n` (from 1) of `pages` as a number to click and type over, the
/// arrow forward, and the spinner's place (taken also when nothing is drawn, so what follows on
/// the bar stays still). As wide as with `WIDEST` pages; blank with no document (`drawing` `None`).
fn page_group(ui: &mut egui::Ui, i18n: &I18n, id: &str, (n, pages): (usize, usize), drawing: Option<bool>) -> Option<Asked> {
    let total = pages.to_string();
    let text = i18n.t_args(id, &[("n", MARK), ("total", &total)]);
    let (before, after) = text.split_once(MARK).unwrap_or(("", &text));
    let spare = spare_width(ui, i18n, id, total.len());
    ui.horizontal(|ui| {
        if drawing.is_none() {
            ui.set_invisible();
        }
        let ctx = ui.ctx().clone();
        let arrow = |ui: &mut egui::Ui, icon, tip: &str, on: bool| ui.add_enabled(on, crate::icons::on_bar(&ctx, icon, SIDE)).on_hover_text(i18n.t(tip));
        let back = arrow(ui, Line::Back, "frames-page-prev", n > 1);
        if !before.trim().is_empty() {
            ui.label(before.trim());
        }
        let was = crate::bar_field::typing(ui.ctx(), field_id());
        let hint = i18n.t(FIELD_HINT);
        let look = crate::bar_field::Look { width: number_width(ui, total.len()), limit: 9, hint: Some(&hint), framed: true };
        let number = n.to_string();
        let left = ui.min_rect().right();
        let entered = crate::bar_field::show(ui, field_id(), &number, &number, &look);
        let field = egui::Rect::from_x_y_ranges(left + ui.spacing().item_spacing.x..=ui.min_rect().right(), back.rect.y_range());
        if !after.trim().is_empty() {
            ui.label(after.trim());
        }
        let forward = arrow(ui, Line::Forward, "frames-page-next", n < pages);
        let (spot, _) = ui.allocate_exact_size(egui::Vec2::splat(SIDE), egui::Sense::hover());
        ui.add_space(spare);
        if drawing == Some(true) {
            egui::Spinner::new().color(ui.visuals().text_color()).paint_at(ui, spot);
        }
        #[cfg(test)]
        PLACED.with(|p| p.set(Some(Placed { back: back.rect, field, forward: forward.rect })));
        let _ = field;
        // Esc left the field: held down, it does not close the viewer too.
        let left = was && !crate::bar_field::typing(ui.ctx(), field_id()) && entered.is_none();
        match () {
            _ if back.clicked() => Some(Asked::Go(Move::Page(-1))),
            _ if forward.clicked() => Some(Asked::Go(Move::Page(1))),
            _ if left && ui.input(|i| i.key_down(egui::Key::Escape)) => Some(Asked::EscHeld),
            _ => entered.and_then(|text| typed(&text, pages)).map(|page| Asked::Go(Move::To(page))),
        }
    })
    .inner
}

/// The pages of a long document: the controls of one of fewer are as wide as its own.
const WIDEST: usize = 9999;

/// How much narrower than with `WIDEST` pages the controls are with a total of `digits` digits.
fn spare_width(ui: &egui::Ui, i18n: &I18n, id: &str, digits: usize) -> f32 {
    let text = |total: String| {
        let whole = i18n.t_args(id, &[("n", MARK), ("total", &total)]);
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().layout_no_wrap(whole, font, egui::Color32::WHITE).size().x
    };
    let most = WIDEST.to_string();
    (text(most.clone()) - text("9".repeat(digits)) + number_width(ui, most.len()) - number_width(ui, digits)).max(0.0)
}

/// The width of the number and of its field: the widest number of `digits` digits, and the room
/// around it.
fn number_width(ui: &egui::Ui, digits: usize) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = |d: char| ui.painter().layout_no_wrap(d.to_string().repeat(digits), font.clone(), egui::Color32::WHITE).size().x;
    ('0'..='9').map(width).fold(0.0, f32::max).ceil() + 2.0 * ui.spacing().button_padding.x + 4.0
}

#[cfg(test)]
#[path = "pdf_page_tests.rs"]
mod tests;
