//! "Copy the text of an area": a rectangle drawn with the pointer on the picture in the viewer, read when
//! the button is let go. Esc leaves it, and so does another picture.

use eframe::egui::{self, Color32, Key, Modifiers, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::App;

/// The least side of an area, in points: less is a click.
const LEAST: f32 = 6.0;

/// An area about to be drawn, or being drawn.
pub(super) struct Area {
    path: String,
    /// Where it began, in the picture as it is seen (0 to 1).
    from: Option<Pos2>,
}

impl Area {
    pub(super) fn new(path: String) -> Area {
        Area { path, from: None }
    }
}

/// `p`, a point of the screen, in the picture of which the part `uv` is shown in `dest`; and back.
fn to_picture(p: Pos2, dest: Rect, uv: Rect) -> Pos2 {
    (uv.min + (p - dest.min) / dest.size() * uv.size()).clamp(Pos2::ZERO, pos2(1.0, 1.0))
}

fn to_screen(p: Pos2, dest: Rect, uv: Rect) -> Pos2 {
    dest.min + (p - uv.min) / uv.size() * dest.size()
}

impl App {
    /// The pointer draws an area: it does not move the picture.
    pub(crate) fn ocr_area_on(&self) -> bool {
        self.ocr.area.is_some()
    }

    /// Esc leaves it, before it closes the viewer.
    pub(crate) fn ocr_area_keys(&mut self, ctx: &egui::Context) {
        if self.ocr_area_on() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.ocr.area = None;
        }
    }

    /// The area over the file `current`, whose part `uv` was drawn in `dest`: followed, drawn, and read at
    /// its end.
    pub(crate) fn ocr_area(&mut self, ui: &egui::Ui, response: &egui::Response, current: usize, dest: Rect, uv: Rect) {
        let same = self.files().get(current).is_some_and(|f| self.ocr.area.as_ref().is_some_and(|a| a.path == f.path));
        self.ocr.area.take_if(|_| !same);
        let Some(area) = &mut self.ocr.area else { return };
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            area.from = ui.input(|i| i.pointer.press_origin()).map(|p| to_picture(p, dest, uv));
        }
        let painter = ui.painter_at(response.rect);
        hint(&painter, response.rect, &self.i18n.t("ocr-area-hint"));
        let (Some(from), Some(at)) = (area.from, ui.input(|i| i.pointer.latest_pos())) else { return };
        let to = to_picture(at, dest, uv);
        let drawn = Rect::from_two_pos(to_screen(from, dest, uv), to_screen(to, dest, uv));
        let accent = crate::theme::accent(ui.visuals());
        painter.rect(drawn, 0.0, accent.gamma_multiply(0.2), Stroke::new(1.5, accent), StrokeKind::Inside);
        if response.dragged() {
            return;
        }
        area.from = None;
        if drawn.width() < LEAST || drawn.height() < LEAST {
            return;
        }
        let (read, path) = (Rect::from_two_pos(from, to), area.path.clone());
        self.ocr.area = None;
        if let Some(target) = self.ocr_target(path) {
            let area = Some([read.left(), read.top(), read.right(), read.bottom()]);
            self.ocr_text(ui.ctx(), super::Target { area, ..target });
        }
    }
}

/// What to do, at the bottom of the picture: also in full screen, where there is no status bar.
fn hint(painter: &egui::Painter, rect: Rect, text: &str) {
    let text = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(15.0), Color32::WHITE);
    let back = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 34.0), text.size() + vec2(24.0, 12.0));
    painter.rect_filled(back, 6.0, Color32::from_black_alpha(200));
    painter.galley(back.center() - text.size() / 2.0, text, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point of the screen is the same of the picture, zoomed or not, and back; outside it is its edge.
    #[test]
    fn a_point_of_the_screen_in_the_picture() {
        let dest = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
        let uv = Rect::from_min_max(pos2(0.25, 0.5), pos2(0.75, 1.0));
        let p = to_picture(pos2(200.0, 100.0), dest, uv);
        assert_eq!(p, pos2(0.5, 0.75));
        assert_eq!(to_screen(p, dest, uv), pos2(200.0, 100.0));
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        assert_eq!(to_picture(pos2(1000.0, -5.0), dest, whole), pos2(1.0, 0.0));
    }
}
