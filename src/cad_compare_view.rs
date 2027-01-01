//! Two versions of a CAD drawing compared in the viewer (#143): chosen in the grid, read and
//! compared in the background (`Loader::compare_drawings`, `cad_compare`), then shown in place of
//! the first as a drawing of its own, so zoom, layouts, the layers panel (in both, only in the
//! first, only in the second: also the legend), Measure and Save as… work on it. N and Shift+N
//! go to the next and previous change. Moving to another file or leaving the viewer ends it.

use std::sync::Arc;

use eframe::egui;

use crate::App;
use crate::cad::Drawing;
use crate::cad_compare::Compared;

/// The comparison shown: the paths, the first drawing as read (back in its place at the end),
/// the places that changed and the one shown last.
pub(crate) struct Comparison {
    paths: [String; 2],
    first: Arc<Drawing>,
    /// The layers chosen for the first drawing before the comparison, back with it at the end.
    layers: Option<Vec<bool>>,
    units: [Option<&'static str>; 2],
    changes: Vec<[f64; 4]>,
    at: Option<usize>,
    /// A change to zoom to, asked by N or Shift+N, done by the viewer (`compare_jump`).
    jump: bool,
}

impl App {
    /// Why Compare drawings cannot start on the files chosen: two CAD drawings are needed.
    pub(crate) fn compare_off(&self, files: &[String]) -> Option<String> {
        let ok = files.len() == 2 && files.iter().all(|p| crate::cad::is_cad(p)) && self.loader.is_some();
        (!ok).then(|| self.i18n.t("compare-off"))
    }

    /// Compare drawings: the two drawings chosen read and compared in the background.
    pub(crate) fn start_compare(&mut self) {
        let files = self.files_chosen(None);
        if self.compare_off(&files).is_some() {
            return;
        }
        let Some(loader) = &self.loader else { return };
        let name = |p: &String| crate::source::name(p).to_string();
        let names = [self.i18n.t("compare-both"), self.i18n.t_args("compare-only", &[("name", &name(&files[0]))]), self.i18n.t_args("compare-only", &[("name", &name(&files[1]))])];
        loader.compare_drawings([files[0].clone(), files[1].clone()], names);
        self.status.status_note = Some(self.i18n.t("compare-reading"));
        // Until the comparison ends or another folder is opened, however long it takes (D535).
        self.status.note_until = None;
    }

    /// Another folder is opened: the comparison still being made is no more waited for, and what
    /// said so goes.
    pub(crate) fn compare_let_go(&mut self) {
        if self.status.status_note.as_ref() == Some(&self.i18n.t("compare-reading")) {
            self.status.status_note = None;
        }
    }

    /// The comparison read: shown in the viewer in place of the first drawing, with the layers
    /// panel open as its legend.
    pub(crate) fn on_compared(&mut self, r: Result<Compared, String>) {
        let c = match r {
            Ok(c) => c,
            // In the error bar, to close and to copy, as every error: it was a line in the status
            // bar that went after eight seconds.
            // The drawing that did not open is said as the viewer says it, the library's text
            // only in the log (`I18n::compare_failed`, Piero 7/12).
            Err(e) => {
                log!("compare: ERROR {}", e.replace('\u{1}', ": "));
                (self.status.status_note, self.status.note_until) = (None, None);
                self.error = Some(self.i18n.compare_failed(&e));
                return;
            }
        };
        self.status.status_note = None;
        // Another picture in the viewer with changes not saved: asked about first (D493).
        let other = self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| f.path != c.paths[0]);
        if other && self.hold_for_turn(crate::save_dialogs::After::Compared(Box::new(c.clone()))) {
            return;
        }
        self.show_compared(c);
    }

    /// The comparison in the viewer, in place of the first drawing.
    pub(crate) fn show_compared(&mut self, c: Compared) {
        self.end_compare();
        let Some(index) = self.files().iter().position(|f| f.path == c.paths[0]) else { return };
        let path = c.paths[0].clone();
        self.forget_pictures(&path);
        let s = &mut self.model.cad;
        s.drawings.insert(path.clone(), c.drawing.clone());
        // A choice of layers of its own (its three), which also has the viewer draw it again.
        let layers = s.layers.get(&path).map(|(_, on)| on.clone());
        s.choose_layers(path.clone(), c.drawing.layers_shown());
        s.sheet = (path, 0);
        s.panel = true;
        s.compare = Some(Comparison { layers, units: [c.first.unit.map(|u| u.symbol), c.second.unit.map(|u| u.symbol)], paths: c.paths, first: c.first, changes: c.changes, at: None, jump: false });
        self.viewing = Some(index);
        self.zoom = None;
    }

    /// The comparison ended: the first drawing back in its place.
    pub(crate) fn end_compare(&mut self) {
        let Some(c) = self.model.cad.compare.take() else { return };
        let path = c.paths[0].clone();
        self.forget_pictures(&path);
        let s = &mut self.model.cad;
        s.layers.remove(&path);
        s.drawings.insert(path.clone(), c.first);
        if let Some(on) = c.layers {
            s.choose_layers(path, on);
        }
    }

    /// `path` shows a comparison.
    pub(crate) fn comparing(&self, path: &str) -> bool {
        self.model.cad.compare.as_ref().is_some_and(|c| c.paths[0] == path)
    }

    /// Each frame of the viewer: the comparison ends once another file is shown.
    pub(crate) fn compare_left(&mut self, current: usize) {
        if let Some(c) = &self.model.cad.compare
            && self.files().get(current).is_none_or(|f| f.path != c.paths[0])
        {
            self.end_compare();
        }
    }

    /// N and Shift+N ask for the next or previous change.
    pub(crate) fn compare_keys(&mut self, ctx: &egui::Context) {
        if self.model.cad.compare.is_none() {
            return;
        }
        // Shift+N first: egui's N alone takes it too, with Shift held (#341).
        let back = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::N));
        let next = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::N));
        let Some(c) = &mut self.model.cad.compare else { return };
        let n = c.changes.len();
        if n > 0 && (next || back) {
            c.at = Some(match (c.at, next) {
                (None, true) => 0,
                (None, false) => n - 1,
                (Some(i), true) => (i + 1) % n,
                (Some(i), false) => (i + n - 1) % n,
            });
            c.jump = true;
        }
    }

    /// The zoom and the centre (in pixels of the picture `tex` × of the drawing) that show the
    /// change asked for, in the viewer's `rect`; taken once.
    pub(crate) fn compare_jump(&mut self, tex: egui::Vec2, rect: egui::Rect, ppp: f32) -> Option<(f32, egui::Vec2)> {
        let c = self.model.cad.compare.as_mut().filter(|c| c.jump)?;
        c.jump = false;
        let b = *c.changes.get(c.at?)?;
        let d = self.model.cad.drawings.get(&c.paths[0])?;
        let place = d.placement(crate::decode::CAD_SIDE)?;
        // At least a tenth of the drawing, so a small change is seen with what is around it.
        let least = place.size[0].max(place.size[1]) / place.scale / 10.0;
        let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let (w, h) = ((b[2] - b[0]).max(least), (b[3] - b[1]).max(least));
        let (lo, hi) = (place.uv([mid[0] - w / 2.0, mid[1] + h / 2.0]), place.uv([mid[0] + w / 2.0, mid[1] - h / 2.0]));
        let px = |uv: [f64; 2]| egui::vec2(uv[0] as f32 * tex.x, uv[1] as f32 * tex.y);
        let (lo, hi) = (px(lo), px(hi));
        let zoom = (rect.width() * ppp / (hi.x - lo.x) / 2.0).min(rect.height() * ppp / (hi.y - lo.y) / 2.0);
        Some((zoom, (lo + hi) / 2.0))
    }

    /// For the status bar: what the drawing is compared with and its changes.
    pub(crate) fn compare_text(&self, current: usize) -> Option<String> {
        let c = self.compared(current)?;
        let name = crate::source::name(&c.paths[1]);
        let at = c.at.map_or(String::new(), |i| format!(" {}/{}", i + 1, c.changes.len()));
        Some(self.i18n.t_args("compare-status", &[("name", name), ("n", &c.changes.len().to_string())]) + &at)
    }

    /// For the status bar, as a warning: the two drawings have different units (or one has
    /// none), and are compared as they are, not converted.
    pub(crate) fn compare_units(&self, current: usize) -> Option<String> {
        let c = self.compared(current).filter(|c| c.units[0] != c.units[1])?;
        let unit = |u: Option<&str>| u.map_or_else(|| self.i18n.t("compare-no-unit"), str::to_string);
        let name = |i: usize| crate::source::name(&c.paths[i]).to_string();
        Some(self.i18n.t_args("compare-units", &[("first", &name(0)), ("a", &unit(c.units[0])), ("second", &name(1)), ("b", &unit(c.units[1]))]))
    }

    /// The comparison shown on `current`.
    fn compared(&self, current: usize) -> Option<&Comparison> {
        let c = self.model.cad.compare.as_ref()?;
        (self.files().get(current)?.path == c.paths[0]).then_some(c)
    }

    /// The pictures of `path` drawn with other layers or another drawing, forgotten.
    fn forget_pictures(&mut self, path: &str) {
        self.model.cad.forget(path);
    }
}

#[cfg(test)]
mod keys {
    use std::sync::Arc;

    use eframe::egui::{self, Modifiers};

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// N pressed with `modifiers` held, read by the comparison's keys only; the change shown after.
    fn press(h: &mut Harness, modifiers: Modifiers) -> Option<usize> {
        let ev = |pressed| egui::Event::Key { key: egui::Key::N, physical_key: None, pressed, repeat: false, modifiers };
        let raw = egui::RawInput { events: vec![egui::Event::ModifiersChanged(modifiers), ev(true), ev(false)], ..Default::default() };
        let (ctx, app) = (h.ctx.clone(), &mut h.app);
        let _ = ctx.run_ui(raw, |ui| app.compare_keys(ui.ctx()));
        h.app.model.cad.compare.as_ref().and_then(|c| c.at)
    }

    /// #341: Shift+N in a comparison goes to the change before, N to the one after.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn shift_n_goes_back() {
        if own_folder("cad_compare_view::keys::shift_n_goes_back") {
            return;
        }
        let mut h = Harness::new(&folder("keys-341", &["a.png"]));
        let changes = vec![[0.0; 4]; 3];
        h.app.model.cad.compare = Some(super::Comparison { paths: ["a.dxf".into(), "b.dxf".into()], first: Arc::new(crate::cad::Drawing::default()), layers: None, units: [None, None], changes, at: Some(1), jump: false });
        assert_eq!(press(&mut h, Modifiers::SHIFT), Some(0), "Shift+N did not go to the change before");
        assert_eq!(press(&mut h, Modifiers::NONE), Some(1), "N did not go to the change after");
    }
}

#[cfg(test)]
mod arriving {
    use std::sync::Arc;

    use super::Compared;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::cad::Drawing;
    use crate::cad_layers::Layer;

    /// The app on a.dxf, b.dxf and c.png, made up and empty, with the comparison of the two.
    fn two_drawings(name: &str) -> (Harness, Compared) {
        let h = Harness::new(&folder(name, &["a.dxf", "b.dxf", "c.png"]));
        let layer = |name: &str| Layer { name: name.into(), color: [255; 3], shown: true };
        let drawing = || Arc::new(Drawing { layers: vec![layer("ONE"), layer("TWO")], ..Default::default() });
        let paths = [h.app.files()[0].path.clone(), h.app.files()[1].path.clone()];
        (h, Compared { paths, first: drawing(), second: drawing(), drawing: drawing(), changes: Vec::new() })
    }

    /// N55.1 (D493): the comparison ready while another picture is turned and not saved took its
    /// place, and the turn was lost. The question about it comes first, then the comparison.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn n55_1_a_turn_not_saved_is_asked_about_first() {
        if own_folder("cad_compare_view::arriving::n55_1_a_turn_not_saved_is_asked_about_first") {
            return;
        }
        let (mut h, compared) = two_drawings("compared-turned");
        let path = compared.paths[0].clone();
        h.app.activate(2);
        h.until(|a| a.zoom_of == Some(2), "c.png shown");
        h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
        h.frame(Vec::new());
        assert!(h.app.turn_unsaved(), "c.png turned, not saved");
        h.app.on_compared(Ok(compared));
        h.frame(Vec::new());
        assert!(h.app.viewing == Some(2) && h.app.turn_unsaved(), "c.png left with its turn");
        let then = h.app.after_turn.take().expect("the question about the turn");
        // Its answer "Don't save".
        let ctx = h.ctx.clone();
        h.app.run_after(&ctx, then);
        assert!(h.app.viewing == Some(0) && h.app.comparing(&path), "the comparison after the answer");
    }

    /// Without a turn to save the comparison is shown at once, from the grid and over a picture.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn n55_1_shown_at_once_with_nothing_to_save() {
        if own_folder("cad_compare_view::arriving::n55_1_shown_at_once_with_nothing_to_save") {
            return;
        }
        let (mut h, compared) = two_drawings("compared-plain");
        let path = compared.paths[0].clone();
        h.app.activate(2);
        h.until(|a| a.zoom_of == Some(2), "c.png shown");
        h.app.on_compared(Ok(compared));
        assert!(h.app.viewing == Some(0) && h.app.comparing(&path) && h.app.after_turn.is_none());
    }

    /// N55.d3 (D535): "Comparing the drawings…" went away after 30 seconds, with the comparison
    /// still going on: it stays until that ends, or another folder is opened.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn n55_d3_said_until_the_end_or_another_folder() {
        if own_folder("cad_compare_view::arriving::n55_d3_said_until_the_end_or_another_folder") {
            return;
        }
        let (mut h, compared) = two_drawings("compared-said");
        let paths = compared.paths.clone();
        let start = |h: &mut Harness| {
            paths.iter().for_each(|p| _ = h.app.marked.insert(p.clone()));
            h.app.start_compare();
            assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("compare-reading")));
            assert_eq!(h.app.status.note_until, None, "it goes away by itself");
        };
        start(&mut h);
        h.app.on_compared(Ok(compared));
        assert_eq!(h.app.status.status_note, None, "after the end");
        h.app.close_viewer();
        start(&mut h);
        h.app.go_up();
        assert_eq!(h.app.status.status_note, None, "in another folder");
    }

    /// N55.3: the layers chosen for a drawing were lost after a comparison, and the count of the
    /// changes went back to one already used, which a picture still being drawn could take.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn n55_3_the_layers_chosen_come_back() {
        if own_folder("cad_compare_view::arriving::n55_3_the_layers_chosen_come_back") {
            return;
        }
        let (mut h, compared) = two_drawings("compared-layers");
        let path = compared.paths[0].clone();
        h.app.model.cad.drawings.insert(path.clone(), compared.first.clone());
        h.app.model.cad.layers.insert(path.clone(), (1, vec![false, true]));
        h.app.on_compared(Ok(compared));
        let during = h.app.cad_change(&path);
        h.app.end_compare();
        assert_eq!(h.app.cad_layer_choices().get(&path), Some(&vec![false, true]));
        assert!(during > 0 && h.app.cad_change(&path) > during, "{during}, then {}", h.app.cad_change(&path));
    }
}
