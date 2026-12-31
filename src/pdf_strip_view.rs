//! The strip of page thumbnails at the left of a PDF's pages (PDF36, #396): a panel of its own at
//! the viewer's left, beside the column (`pdf_column_view`), on a PDF of more than one page, not
//! at full screen. A thumbnail for each page with its number under it, the page shown
//! highlighted and followed; a click goes to the page; the wheel scrolls the strip alone. F9 and
//! the button beside the page number in the status bar (`pdf_page`) show and hide it, kept in the
//! settings. The thumbnails are asked of the engine one at a time, after the pages of the column,
//! only those in sight and a few ahead, within a memory of their own. The logic is in `pdf_strip`.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, ColorImage};

use crate::App;
use crate::pdf_strip::{self as strip, Layout, Place};
use crate::pdf_view::Open;

/// The strip's background, a little lighter than the viewer's (`frame::panels`, grey 18), and its
/// edge on the right.
const FILL: Color32 = Color32::from_gray(30);
const EDGE: Color32 = Color32::from_gray(52);
/// A sheet not drawn yet, as the column's.
const SHEET: Color32 = Color32::from_gray(205);

#[cfg(test)]
thread_local! {
    /// The rows of the strip drawn in the last pass, with where and whether highlighted (PDF36):
    /// none when it is not shown.
    pub(crate) static ROWS: std::cell::RefCell<Vec<(usize, egui::Rect, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The strip of a PDF open in the viewer.
#[derive(Default)]
pub(crate) struct Strip {
    /// The thumbnails drawn, still being drawn or that could not be, by page.
    pub(crate) thumbs: HashMap<usize, Thumb>,
    /// The thumbnail asked of the engine and not come yet: one at a time.
    pub(crate) asking: Option<usize>,
    pub(crate) place: Place,
    /// Where the thumbnails are, until a page's size changes (`Column::drawn`).
    layout: Option<Arc<Layout>>,
    /// The thumbnails to have drawn, from the last pass (`pdf_strip::wanted`).
    wanted: Vec<usize>,
}

impl Strip {
    /// A page's size changed (`Column::drawn`): the thumbnails laid out again.
    pub(crate) fn sizes_changed(&mut self) {
        self.layout = None;
    }

    fn layout(&mut self, sizes: &[[f32; 2]]) -> Arc<Layout> {
        match &self.layout {
            Some(l) if l.pages() == sizes.len() => l.clone(),
            _ => self.layout.insert(Arc::new(Layout::new(sizes))).clone(),
        }
    }

    /// All to be drawn again (other layers, `Open::layers_changed`): each thumbnail shown until the
    /// new one replaces it.
    pub(crate) fn redraw(&mut self) {
        self.thumbs.values_mut().for_each(|t| t.stale = true);
        self.asking = None;
    }

    /// Page `page`'s thumbnail is to be asked for: none yet, or one of before (`redraw`).
    pub(crate) fn wants(&self, page: usize) -> bool {
        self.thumbs.get(&page).is_none_or(|t| t.stale)
    }

    /// The thumbnails let go: another PDF is shown.
    pub(crate) fn let_go(&mut self) {
        self.thumbs.clear();
        self.wanted.clear();
    }
}

/// A page's thumbnail: asked, drawn, or said it could not be.
#[derive(Default)]
pub(crate) struct Thumb {
    pub(crate) picture: Option<egui::TextureHandle>,
    pub(crate) failed: Option<String>,
    pub(crate) bytes: usize,
    /// Drawn with other layers (`Strip::redraw`): shown until the new one comes, asked for again.
    pub(crate) stale: bool,
}

/// What a row of the strip shows, for `paint_row`.
struct Row<'a> {
    page: usize,
    /// The row and its thumbnail, on the screen.
    rect: egui::Rect,
    thumb: egui::Rect,
    current: bool,
    hovered: bool,
    /// The thumbnail, or the column's small copy of the page until it comes.
    picture: Option<&'a egui::TextureHandle>,
    failed: bool,
}

impl App {
    /// The PDF open in the viewer has a strip to show: more than one page, as the page number in
    /// the status bar.
    pub(crate) fn pdf_strip_offered(&self) -> bool {
        self.pdf_open().and_then(|p| self.pdf.docs.get(&p)).is_some_and(|o| o.doc.pages > 1)
    }

    /// The strip is shown: offered, chosen (`Settings::pdf_strip`), not at full screen.
    pub(crate) fn pdf_strip_shown(&self, ctx: &egui::Context) -> bool {
        self.settings.pdf_strip && !crate::viewer::bare(ctx) && self.pdf_strip_offered()
    }

    /// F9 and the status bar's button: the strip shown or hidden, and the choice kept.
    pub(crate) fn pdf_strip_toggle(&mut self, ctx: &egui::Context) {
        self.settings.pdf_strip = !self.settings.pdf_strip;
        log!("pdf strip shown: {}", self.settings.pdf_strip);
        self.settings.save();
        ctx.request_repaint();
    }

    /// The strip at the viewer's left, when shown (`pdf_strip_shown`): before the viewer's
    /// panel, which takes the room left.
    pub(crate) fn pdf_strip(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        ROWS.with(|r| r.borrow_mut().clear());
        if !self.pdf_strip_shown(ui.ctx()) {
            return;
        }
        let frame = egui::Frame::NONE.fill(FILL).stroke(egui::Stroke::new(1.0, EDGE));
        let went = egui::Panel::left("pdf-strip").exact_size(strip::WIDTH).resizable(false).frame(frame).show(ui, |ui| self.pdf_strip_inside(ui)).inner;
        if let Some(page) = went {
            self.pdf_move(ui.ctx(), vec![crate::pdf_column::Move::To(page)]);
        }
    }

    /// Inside the strip: the rows in sight, the strip brought to the page shown when it changed;
    /// the page clicked.
    fn pdf_strip_inside(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let path = self.pdf_open()?;
        crate::theme::on_dark(ui);
        // A bar of its own beside the thumbnails, seen as soon as there is more to scroll, as the
        // grid's (`theme::solid_bars`): egui's floating one was a thin line on the dark strip.
        crate::grid_bar::bar_style(ui, egui::style::ScrollStyle::solid());
        let open = self.pdf.docs.get_mut(&path)?;
        let l = open.strip.layout(&open.column.sizes);
        let height = ui.available_height();
        let mut area = egui::ScrollArea::vertical().id_salt(("pdf-strip", &path)).auto_shrink(false).content_margin(0.0);
        if let Some(top) = open.strip.place.follow(&l, height, open.shown) {
            area = area.vertical_scroll_offset(top);
        }
        let out = area.show_viewport(ui, |ui, viewport| rows(ui, open, &l, viewport, &self.i18n));
        open.strip.place.top = out.state.clamped_offset().y;
        out.inner
    }

    /// A thumbnail drawn for the strip, or why it could not be.
    pub(crate) fn pdf_thumb_arrived(&mut self, ctx: &egui::Context, path: &str, page: usize, image: Result<ColorImage, String>) {
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        let s = &mut open.strip;
        if s.asking == Some(page) {
            s.asking = None;
        }
        let thumb = s.thumbs.entry(page).or_default();
        match image {
            Ok(img) => {
                thumb.bytes = img.resolution()[0] * img.resolution()[1] * 4;
                thumb.picture = Some(ctx.load_texture("pdf thumb", img, egui::TextureOptions::LINEAR));
                thumb.failed = None;
            }
            Err(e) => {
                log!("thumbnail of page {page} of {path:?}: {e}");
                thumb.failed = Some(e);
            }
        }
        ctx.request_repaint();
    }
}

/// The rows of the strip in `viewport` (in the strip's content), drawn; the thumbnails wanted and
/// those let go past their memory; the page clicked.
fn rows(ui: &mut egui::Ui, open: &mut Open, l: &Layout, viewport: egui::Rect, i18n: &crate::i18n::I18n) -> Option<usize> {
    let origin = ui.max_rect().min;
    let width = ui.max_rect().width();
    ui.set_min_size(egui::vec2(width, l.total));
    let seen = l.visible(viewport.top(), viewport.height());
    let mut went = None;
    for page in seen.clone() {
        let (top, bottom) = l.row(page);
        let rect = egui::Rect::from_min_max(origin + egui::vec2(0.0, top), origin + egui::vec2(width, bottom));
        let [x, y] = l.thumb_at(page, width);
        let thumb = egui::Rect::from_min_size(origin + egui::vec2(x, y), l.sizes[page].into());
        let response = ui.interact(rect, egui::Id::unique(("pdf-strip-row", page)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, i18n.t_args("pages-page", &[("n", &(page + 1).to_string())])));
        if response.clicked() {
            went = Some(page);
        }
        #[cfg(test)]
        ROWS.with(|r| r.borrow_mut().push((page, rect, page == open.shown)));
        let got = open.strip.thumbs.get(&page);
        let picture = got.and_then(|t| t.picture.as_ref()).or_else(|| open.pages.get(&page).and_then(|d| d.small.as_ref()));
        let failed = got.is_some_and(|t| t.failed.is_some());
        paint_row(ui, &Row { page, rect, thumb, current: page == open.shown, hovered: response.hovered(), picture, failed });
    }
    let s = &mut open.strip;
    s.wanted = strip::wanted(seen.clone(), l.pages(), open.shown);
    let held: Vec<(usize, usize)> = s.thumbs.iter().filter(|(_, t)| t.picture.is_some()).map(|(p, t)| (*p, t.bytes)).collect();
    for page in strip::to_drop(&held, &s.wanted, (seen.start + seen.end) / 2) {
        s.thumbs.remove(&page);
    }
    went
}

/// One row: the page shown on the accent's colour, a row under the pointer lighter; the thumbnail
/// (a grey sheet until drawn, with a warning when it could not be), framed; its number under it.
fn paint_row(ui: &egui::Ui, row: &Row) {
    let painter = ui.painter();
    let accent = crate::theme::accent(ui.visuals());
    let back = match (row.current, row.hovered) {
        (true, _) => Some(accent.gamma_multiply(0.45)),
        (false, true) => Some(Color32::from_gray(48)),
        _ => None,
    };
    if let Some(fill) = back {
        painter.rect_filled(row.rect.shrink2(egui::vec2(8.0, 2.0)), 6.0, fill);
    }
    let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    match row.picture {
        Some(t) if !row.failed => {
            painter.image(t.id(), row.thumb, whole, Color32::WHITE);
        }
        _ => {
            painter.rect_filled(row.thumb, 0.0, SHEET);
        }
    }
    if row.failed {
        let side = row.thumb.width().min(row.thumb.height()).min(28.0);
        crate::theme::paint_warning(painter, egui::Rect::from_center_size(row.thumb.center(), egui::Vec2::splat(side)));
    }
    let frame = if row.current { egui::Stroke::new(2.0, accent) } else { egui::Stroke::new(1.0, Color32::from_gray(70)) };
    painter.rect_stroke(row.thumb, 0.0, frame, egui::StrokeKind::Outside);
    let colour = if row.current { Color32::WHITE } else { Color32::from_gray(190) };
    let at = egui::pos2(row.rect.center().x, row.thumb.bottom() + strip::NUMBER / 2.0);
    painter.text(at, egui::Align2::CENTER_CENTER, (row.page + 1).to_string(), egui::FontId::proportional(13.0), colour);
}

/// The next thumbnail of the strip asked of the engine for the PDF `open` at `path`, when none is
/// being drawn: after the pages of the column, before the text (`pdf_ask`). True when one was.
pub(crate) fn ask(open: &mut Open, loader: &crate::loader::Loader, path: &str, ppp: f32) -> bool {
    let s = &mut open.strip;
    if s.asking.is_some() {
        return false;
    }
    let Some(l) = s.layout.clone() else { return false };
    let Some(page) = strip::next_ask(&s.wanted, |p| !s.wants(p)).filter(|p| *p < l.pages()) else { return false };
    s.thumbs.entry(page).or_default().stale = false;
    s.asking = Some(page);
    loader.pdf_thumb(path.to_string(), open.doc.clone(), page as u32, strip::side(l.sizes[page], ppp), open.hidden());
    true
}

#[cfg(test)]
#[path = "pdf_strip_view_tests.rs"]
mod tests;
