//! The viewer of a PDF (PDF35, #396; Piero's choices of 7/12): its pages one under the other, a
//! thin dark strip between them, a scroll bar at the right (and one at the bottom when the pages
//! are wider than the window). The wheel and two fingers on a touchpad scroll, also when the
//! Options set the wheel to change image; Ctrl and the wheel, and the pinch, zoom around the
//! pointer; dragging moves. Only the pages on screen are drawn, at the size they are shown (again
//! sharp once the zoom stops), one asked of the engine at a time; the far ones are let go. The
//! logic is in `pdf_column`, the keys, the bar with the page and the pages that come in `pdf_view`.

use eframe::egui::{self, Color32};

use crate::App;
use crate::pdf_column::{self as column, BAR, Frame, Layout, Look, Move, Place, Zooming};
use crate::pdf_view::Open;

/// Seconds the zoom stays still before the pages on screen are drawn again at its size.
const SHARPEN: f64 = 0.3;

/// What the wheel, the touchpad and the pointer ask of the column in a pass (`column_input`).
struct Input {
    /// Screen points to scroll, positive down and right.
    scroll: [f32; 2],
    zooming: Zooming,
}

impl App {
    /// The PDF open in the viewer, in `response`'s rectangle; false when the file shown is not a
    /// PDF read with its pages (the viewer then draws it as a picture).
    pub(crate) fn pdf_column(&mut self, ui: &egui::Ui, response: &egui::Response, current: usize) -> bool {
        let Some(path) = self.pdf_open() else { return false };
        let rect = response.rect;
        let size = [rect.width(), rect.height()];
        let now = ui.input(|i| i.time);
        let mut input = column_input(ui, response, egui::Rect::from_min_size(rect.min, column::window(size, false).into()));
        input.zooming.ask = self.zoom_bar.ask.take();
        // Over the text the pointer selects it (#425): dragging there does not move the pages.
        let selecting = self.pdf_select_pointer(ui, response, &path);
        // The pages drawn of the PDFs next to it go: only the one on screen keeps its pages, and
        // its thumbnails (PDF36).
        for (p, open) in self.pdf.docs.iter_mut().filter(|(p, _)| **p != path) {
            if !open.pages.is_empty() {
                log!("pdf: the pages of {p:?} let go");
                open.pages.clear();
            }
            open.strip.let_go();
        }
        let max_zoom = self.settings.max_zoom;
        let Some(open) = self.pdf.docs.get_mut(&path) else { return false };
        let pages = open.column.pages();
        let mut place = self.pdf.places.get(&path).copied().unwrap_or_default().within(pages);
        // Pages wider than the window leave the strip at the bottom to its scroll bar (PDF-P5).
        let mut f = Frame { column: &open.column, window: column::window(size, false), max_zoom };
        f.window = column::window(size, place.layout(&f).wide(f.window[0]));
        for mv in open.moves.drain(..) {
            place.go(&f, mv);
        }
        if input.scroll != [0.0, 0.0] {
            place.go(&f, Move::By(input.scroll));
        }
        if place.zoom_by(&f, input.zooming) {
            open.zoomed = now;
        }
        if !selecting && let Some(d) = crate::input_hook::drag_moved(ui, response) {
            place.go(&f, Move::By([-d.x, -d.y]));
            if response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        // The zoom of this pass may have made the pages wider than the window, or no longer.
        f.window = column::window(size, place.layout(&f).wide(f.window[0]));
        let window = f.window;
        let view = egui::Rect::from_min_size(rect.min, window.into());
        if let Some(mv) = scroll_bars(ui, rect, &place.layout(&f), &place, window, &self.i18n) {
            place.go(&f, mv);
        }
        let b = f.bounds();
        let l = place.layout(&f);
        let (top, left) = (place.top(&l), place.left(&l, window[0]));
        open.shown = place.shown(&l, window[1]);
        (self.zoom_shown, self.zoom_bar.range, self.zoom_of) = (place.zoom(&f), [b.low, b.max], Some(current));
        self.pdf.places.insert(path.clone(), place);
        self.pdf_paint(ui, view, &path, current, &l, [top, left]);
        // Over the pages: what Ctrl+F found, then the text selected (#425).
        self.pdf_find_paint(ui, view, &path);
        self.pdf_select_paint(ui, view, &path);
        self.pdf_ask(ui.ctx(), &path, &l, top, window[1], now);
        true
    }

    /// The pages on screen, from `top` and `left` of the column of `l`: each drawn, or a grey page
    /// with a spinner while it is drawn, or with why it could not be; the first page is the
    /// viewer's picture of the file until drawn at another size.
    fn pdf_paint(&mut self, ui: &egui::Ui, view: egui::Rect, path: &str, current: usize, l: &Layout, [top, left]: [f32; 2]) {
        let painter = ui.painter_at(view);
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        // With other layers chosen (PDF38), not the picture of the file as it is.
        let first = match self.full.get(&current) {
            Some(Ok(p)) if open.hidden().is_none() => Some(p.clone()),
            _ => None,
        };
        let mut drawing = false;
        let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        open.on_screen.clear();
        for page in l.visible(top, view.height()) {
            let min = view.min + egui::vec2(l.left_of(page, view.width()) - left, l.tops[page] - top);
            let dest = egui::Rect::from_min_size(min, l.sizes[page].into());
            open.on_screen.push((page, dest));
            let drawn = open.pages.get(&page);
            let picture = drawn.and_then(|d| d.picture.as_ref()).or(if page == 0 { first.as_ref() } else { None });
            let small = drawn.and_then(|d| d.small.as_ref());
            match (Look::of(picture.is_some(), small.is_some()), picture, small) {
                (Look::Sharp, Some(p), _) => {
                    crate::paint::paint_turned(&painter, p, dest, whole, Default::default());
                    continue;
                }
                (Look::Small, _, Some(t)) => {
                    painter.image(t.id(), dest, whole, Color32::WHITE);
                }
                _ => {
                    painter.rect_filled(dest, 0.0, Color32::from_gray(205));
                }
            }
            let seen = dest.intersect(view);
            match drawn.and_then(|d| d.failed.as_ref()) {
                Some(e) => {
                    let text = self.i18n.load_error(e);
                    painter.text(seen.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(15.0), Color32::from_gray(40));
                }
                None => {
                    drawing = true;
                    egui::Spinner::new().color(Color32::from_gray(90)).paint_at(ui, egui::Rect::from_center_size(seen.center(), egui::vec2(32.0, 32.0)));
                }
            }
        }
        open.drawing = drawing;
        if drawing {
            ui.ctx().request_repaint();
        }
    }

    /// The next page to ask of the engine, when none is being drawn (`pdf_column::next_ask`), and
    /// the pages drawn let go (`pdf_column::to_drop`).
    fn pdf_ask(&mut self, ctx: &egui::Context, path: &str, l: &Layout, top: f32, height: f32, now: f64) {
        let ppp = ctx.pixels_per_point();
        let strip = self.pdf_strip_shown(ctx);
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        let wanted = column::wanted(l, top, height, open.shown);
        let still = now - open.zoomed;
        if still < SHARPEN {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SHARPEN - still));
        }
        if open.asking.is_none() {
            let Open { column: col, pages, .. } = &*open;
            let need = |p: usize, on| column::need(column::side(col.sizes[p], l.scale, ppp), on);
            let asked = |p| pages.get(&p).filter(|d| d.is_asked()).map(|d| if d.failed.is_some() { column::MOST } else { d.asked });
            let ask = column::next_ask(&wanted, need, asked, still >= SHARPEN);
            if let (Some((page, side)), Some(loader)) = (ask, &self.loader) {
                open.pages.entry(page).or_default().asked = side;
                open.asking = Some((page, side));
                loader.pdf_page(path.to_string(), open.doc.clone(), page as u32, side, open.hidden());
            } else if let Some(loader) = self.loader.as_ref().filter(|_| !open.layers_asked) {
                // Its layers (PDF38), once, before the strip and the text; not those that kept the
                // engine past its time before (S15.5).
                open.layers_asked = true;
                if !self.pdf.layers_too_slow.contains(&(self.base.clone(), path.to_string())) {
                    loader.pdf_layers(path.to_string(), open.doc.clone());
                }
            } else if let Some(loader) = &self.loader
                && !(strip && crate::pdf_strip_view::ask(open, loader, path, ppp))
            {
                // No page to draw: a thumbnail of the strip (PDF36), then the text (#425), the
                // characters of the pages on screen first.
                let on_screen: Vec<u32> = open.on_screen.iter().map(|(p, _)| *p as u32).collect();
                open.text.want_chars(&on_screen);
                if let Some(ask) = open.text.next() {
                    loader.pdf_text(path.to_string(), open.doc.clone(), ask);
                }
            }
        }
        let held: Vec<(usize, usize)> = open.pages.iter().filter(|(_, d)| d.picture.is_some()).map(|(p, d)| (*p, d.bytes)).collect();
        let kept: Vec<usize> = wanted.iter().map(|(p, _)| *p).collect();
        for page in column::to_drop(&held, &kept, open.shown, column::MEMORY) {
            if let Some(d) = open.pages.get_mut(&page) {
                d.let_go();
            }
        }
        let smalls: Vec<(usize, usize)> = open.pages.iter().filter(|(_, d)| d.small.is_some()).map(|(p, d)| (*p, d.small_bytes)).collect();
        for page in column::small_to_drop(&smalls, &kept, open.shown) {
            if let Some(d) = open.pages.get_mut(&page) {
                d.small = None;
            }
        }
        open.pages.retain(|_, d| d.picture.is_some() || d.small.is_some() || d.is_asked());
    }
}

/// The wheel, the touchpad and the keys of the zoom over the column `view` in this pass: the wheel
/// and two fingers scroll (choices 9 and 10; with Shift the wheel goes sideways), Ctrl and the
/// wheel and the pinch zoom around the pointer, + − 0 1 as on a picture (choice 12).
fn column_input(ui: &egui::Ui, response: &egui::Response, view: egui::Rect) -> Input {
    let mut input = Input { scroll: [0.0, 0.0], zooming: Zooming::default() };
    let pointer = ui.ctx().pointer_hover_pos().filter(|p| view.contains(*p) && response.contains_pointer());
    input.zooming.pointer = pointer.map(|p| (p - view.min).into());
    if response.contains_pointer() {
        ui.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.command => input.zooming.wheel += crate::viewer::notches(*unit, *delta),
                    egui::Event::MouseWheel { unit, delta, modifiers, .. } => {
                        let per = match unit {
                            egui::MouseWheelUnit::Point => 1.0,
                            egui::MouseWheelUnit::Line => column::LINE,
                            egui::MouseWheelUnit::Page => view.height(),
                        };
                        let [dx, dy] = [-delta.x * per, -delta.y * per];
                        let sideways = modifiers.shift && dx == 0.0;
                        input.scroll[0] += if sideways { dy } else { dx };
                        input.scroll[1] += if sideways { 0.0 } else { dy };
                    }
                    egui::Event::Zoom(f) => input.zooming.pinch *= f,
                    _ => {}
                }
            }
        });
    }
    if !ui.ctx().egui_wants_keyboard_input() {
        ui.input(|i| {
            let key = |k| crate::viewer::plain_press(i, k);
            let z = &mut input.zooming;
            (z.zoom_in, z.zoom_out, z.start, z.actual) = (key(egui::Key::Plus) || key(egui::Key::Equals), key(egui::Key::Minus), key(egui::Key::Num0), key(egui::Key::Num1));
        });
    }
    input
}

/// The scroll bar at the right of `rect`, and the one at its bottom when the pages are wider than
/// the window: drawn, and where they take the view when dragged or clicked (a click on the track
/// moves by a window).
fn scroll_bars(ui: &egui::Ui, rect: egui::Rect, l: &Layout, place: &Place, window: [f32; 2], i18n: &crate::i18n::I18n) -> Option<Move> {
    let [width, height] = window;
    let wide = l.wide(width);
    let right = egui::Rect::from_min_max(egui::pos2(rect.right() - BAR, rect.top()), egui::pos2(rect.right(), rect.bottom() - if wide { BAR } else { 0.0 }));
    let bottom = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - BAR), egui::pos2(rect.right() - BAR, rect.bottom()));
    let down = bar(ui, right, 1, [height, l.total, place.top(l)], &i18n.t("pdf-scroll-down")).map(Move::Top);
    let across = if wide { bar(ui, bottom, 0, [width, l.width(width), place.left(l, width)], &i18n.t("pdf-scroll-across")).map(Move::Left) } else { None };
    down.or(across)
}

/// One scroll bar in `track` along `axis` (1 down, 0 across) for a window `view` long over a column
/// `content` long at `offset`: the offset it asks for. Always drawn, in the colours of
/// `theme::viewer_bar`, the thumb lighter under the pointer and while dragged. `name`: for a screen
/// reader.
fn bar(ui: &egui::Ui, track: egui::Rect, axis: usize, [view, content, offset]: [f32; 3], name: &str) -> Option<f32> {
    let along = |r: egui::Rect| if axis == 1 { (r.top(), r.height()) } else { (r.left(), r.width()) };
    let (start, len) = along(track);
    let (at, thumb) = column::thumb(len, view, content, offset)?;
    let r = ui.interact(track, egui::Id::unique(("pdf-scroll-bar", axis)), egui::Sense::click_and_drag());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, name));
    let thumb_rect = if axis == 1 {
        egui::Rect::from_min_size(egui::pos2(track.left() + 2.0, start + at), egui::vec2(track.width() - 4.0, thumb))
    } else {
        egui::Rect::from_min_size(egui::pos2(start + at, track.top() + 2.0), egui::vec2(thumb, track.height() - 4.0))
    };
    let painter = ui.painter();
    let [fill, edge, idle, hover, held] = crate::theme::viewer_bar();
    painter.rect_filled(track, 0.0, fill);
    painter.rect_stroke(track, 0.0, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    let colour = if r.dragged() { held } else if r.hovered() { hover } else { idle };
    painter.rect_filled(thumb_rect, 4.0, colour);
    let pointer = r.interact_pointer_pos().map(|p| if axis == 1 { p.y } else { p.x });
    // A click whose pointer slipped off the bar is a drag for egui too: it stays a click.
    if let Some(d) = crate::input_hook::drag_moved(ui, &r).filter(|_| !r.clicked()) {
        let moved = if axis == 1 { d.y } else { d.x };
        return (moved != 0.0).then(|| column::thumb_to(len, view, content, at + moved, thumb));
    }
    if r.clicked() && let Some(p) = pointer {
        let (lo, hi) = (start + at, start + at + thumb);
        let by = if p < lo { -view } else if p > hi { view } else { return None };
        return Some((offset + by).clamp(0.0, (content - view).max(0.0)));
    }
    None
}
