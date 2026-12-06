//! The Measure tool on a 3D model (#141, `measure_view`): its overall size along X, Y and Z, its
//! surface and, when closed, its volume (`model_measure`, worked out in the background once per
//! model), and the distance between two points clicked on it.

use std::sync::Arc;

use eframe::egui::{self, pos2};

use crate::App;
use crate::cad_measure::number;
use crate::measure_view::{INK, Shown, draw_points, pointer_label};
use crate::model::Mesh;
use crate::model_measure::Sizes;

/// Above this many triangles the point under the pointer is looked for at every move only once
/// the index of the triangles is ready: looking at all of them would slow the view.
const LIVE_MAX: usize = 2_000_000;

/// Whether the line and the distance follow the pointer at every move, on a model of `tris`
/// triangles; `index_ready` when its index of the triangles is ready (`Finder::ready`).
fn follows(tris: usize, index_ready: bool) -> bool {
    tris <= LIVE_MAX || index_ready
}

fn distance3(a: [f32; 3], b: [f32; 3]) -> f64 {
    (0..3).map(|k| f64::from(b[k] - a[k]).powi(2)).sum::<f64>().sqrt()
}

impl App {
    /// Over the model drawn in `rect`: a click (not a drag) takes the point of the model under
    /// the pointer, two give a distance, written next to the pointer while choosing the second;
    /// the points and the line; the results go to the status bar (`measure_status`).
    pub(crate) fn model_measure(&mut self, ui: &egui::Ui, response: &egui::Response, path: &str, mesh: &Arc<Mesh>) {
        if !self.model.measure.on {
            return;
        }
        self.model.measure.finder.prepare(mesh);
        let rect = response.rect;
        let ppp = ui.ctx().pixels_per_point();
        let size = [rect.width() * ppp, rect.height() * ppp];
        let view = self.model.view;
        let under = |finder: &mut crate::model_measure::Finder, p: egui::Pos2| {
            let (origin, dir) = crate::render3d::ray(mesh, &view, size, [(p.x - rect.min.x) * ppp, (p.y - rect.min.y) * ppp]);
            finder.hit(mesh, origin, dir)
        };
        let m = &mut self.model.measure;
        if response.clicked()
            && let Some(hit) = response.interact_pointer_pos().and_then(|p| under(&mut m.finder, p))
        {
            if m.pts3.len() >= 2 {
                m.pts3.clear();
            }
            m.pts3.push(hit);
        }
        let screen = |p: [f32; 3]| crate::render3d::to_screen(mesh, &view, size, p).map(|[x, y]| pos2(rect.min.x + x / ppp, rect.min.y + y / ppp));
        let painter = ui.painter_at(rect);
        draw_points(&painter, &m.pts3.iter().filter_map(|&p| screen(p)).collect::<Vec<_>>(), false);
        let dec = self.i18n.t("decimal-separator");
        let with_unit = |d: f64| mesh.unit.map_or_else(|| number(d, &dec), |u| format!("{} {u}", number(d, &dec)));
        // With one point: the line and the distance to the point under the pointer (on very
        // large models once their index is ready, where finding it otherwise would slow the view).
        let live = follows(mesh.tris.len(), m.finder.ready(mesh));
        if let ([a], Some(p)) = (&m.pts3[..], response.hover_pos().filter(|_| live))
            && let Some(b) = under(&mut m.finder, p)
            && let (Some(sa), Some(sb)) = (screen(*a), screen(b))
        {
            painter.line_segment([sa, sb], egui::Stroke::new(1.0, INK.gamma_multiply(0.6)));
            pointer_label(&painter, p, &with_unit(distance3(*a, b)));
        }
        if let ([a, b], Some(sb)) = (&m.pts3[..], m.pts3.get(1).copied().and_then(screen)) {
            pointer_label(&painter, sb, &with_unit(distance3(*a, *b)));
        }
        let sizes = self.model_sizes(ui.ctx(), path, mesh);
        let lines = self.model_lines(sizes.as_ref(), mesh.unit);
        let hint = if sizes.is_none() && self.model.measure.sizes.measuring(path, mesh) { self.i18n.t("measure-measuring") } else { self.i18n.t("measure-hint-3d") };
        let more = if self.model.measure.pts3.len() < 2 { hint.clone() } else { String::new() };
        self.model.measure.shown = Some(Shown { what: self.i18n.t("measure-title"), lines, hint, no_unit: mesh.unit.is_none(), more });
    }

    /// The sizes of the model, asked once and worked out in the background: `None` meanwhile.
    pub(crate) fn model_sizes(&mut self, ctx: &egui::Context, path: &str, mesh: &Arc<Mesh>) -> Option<Sizes> {
        let ctx = ctx.clone();
        self.model.measure.sizes.get(path, mesh, move || ctx.request_repaint())
    }

    /// The lines of a model's measures: size, surface, volume or why there is none, and the
    /// distance between the two points clicked.
    fn model_lines(&self, sizes: Option<&Sizes>, unit: Option<&str>) -> Vec<(String, String)> {
        let dec = self.i18n.t("decimal-separator");
        let n = |v: f64| number(v, &dec);
        let with = |text: String, power: &str| match unit {
            Some(u) => format!("{text} {u}{power}"),
            None => text,
        };
        let t = |id: &str| self.i18n.t(id);
        let mut lines = Vec::new();
        // The distance first: the status bar may cut what follows.
        if let [a, b] = &self.model.measure.pts3[..] {
            lines.push((t("measure-distance"), with(n(distance3(*a, *b)), "")));
        }
        if let Some(s) = sizes {
            lines.push((t("measure-size"), with(s.size.map(n).join(" × "), "")));
            lines.push((t("measure-surface"), with(n(s.surface), "²")));
            let volume = match s.volume {
                Some(v) => with(n(v), "³"),
                None if s.open_edges == 0 && s.flipped > 0 => self.i18n.t_args("measure-flipped", &[("n", &s.flipped.to_string())]),
                None => self.i18n.t_args("measure-open", &[("n", &s.open_edges.to_string())]),
            };
            lines.push((t("measure-volume"), volume));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Q37 (after R6): on a model above `LIVE_MAX` triangles the line and the distance follow
    /// the pointer once the index of its triangles is ready, not before; up to `LIVE_MAX` always.
    #[test]
    fn q37_line_follows_on_a_large_model_with_its_index() {
        let m = Arc::new(crate::model_measure::hills(1001));
        assert!(m.tris.len() > LIVE_MAX, "{}", m.tris.len());
        let mut finder = crate::model_measure::Finder::default();
        finder.wait(&m);
        assert!(follows(m.tris.len(), finder.ready(&m)), "no line on {} triangles with the index ready", m.tris.len());
        assert!(!follows(LIVE_MAX + 1, false), "a line without the index above LIVE_MAX");
        assert!(follows(LIVE_MAX, false) && follows(LIVE_MAX, true));
    }

    /// Audit 6/12, M.2: back in the grid after measuring a large model, the index of its
    /// triangles (about 10 bytes each) stayed in memory, until Measure was turned off.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn m2_the_index_goes_with_the_viewer() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("measure_model::tests::m2_the_index_goes_with_the_viewer") {
            return;
        }
        let mut h = Harness::new(&folder("m2-index", &["a.stl"]));
        let m = Arc::new(crate::model_measure::hills(200));
        let path = h.app.files()[0].path.clone();
        h.app.model.meshes.insert(path, m.clone());
        h.app.viewing = Some(0);
        h.app.model.measure.on = true;
        h.app.model.measure.finder.wait(&m);
        assert!(h.app.model.measure.finder.holds(), "no index on {} triangles", m.tris.len());
        h.app.close_viewer();
        assert!(!h.app.model.measure.finder.holds(), "the index kept after the viewer was closed");
    }
}
