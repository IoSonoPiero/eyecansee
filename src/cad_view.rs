//! A CAD drawing in the viewer: zoomed and moved as an image (`viewer`), and once the view stops,
//! the visible part drawn again from the drawing at the screen's size (`decode::cad_render`), in
//! the background, and laid over the picture: thin lines and small texts stay sharp at any zoom.
//! L and Shift+L go through the model and the layouts (paper space), drawn when first shown.
//! With layers turned on or off in the panel (`cad_layers_panel`), the model too is drawn again.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, TextureHandle};

use crate::App;
use crate::cad::Drawing;
use crate::mipmap::Picture;
use crate::model_view::background::Background;

/// Seconds without changes before drawing again.
const SETTLE: f64 = 0.2;
/// The pictures of sheets kept, the last ones shown: about 90 MB each on the graphics card.
const SHEETS_KEPT: usize = 4;

/// What is shown: the file, the part of the picture (pixels of `CAD_SIDE`) and the size on screen.
#[derive(Clone, PartialEq)]
struct Key {
    path: String,
    /// 0 the model, then the layouts.
    sheet: usize,
    region: [i32; 4],
    out: [u32; 2],
    /// The layers chosen (`State::layers`), by their count of changes.
    layers: u64,
}

/// A view drawn in the background: `None` if it could not be.
type Drawn = (Key, Option<egui::ColorImage>);
/// A whole sheet: path, sheet (0 the model), layers' count of changes.
type SheetKey = (String, usize, u64);
/// A sheet drawn in the background: `None` if it could not be.
type SheetDrawn = (SheetKey, Option<(egui::ColorImage, Vec<egui::ColorImage>)>);

#[derive(Default)]
pub(crate) struct State {
    /// Drawings read by the loader for the viewer, by path (`Msg::Drawing`).
    pub(crate) drawings: HashMap<String, Arc<Drawing>>,
    /// The sharp part on screen.
    sharp: Option<(Key, TextureHandle)>,
    /// The view waiting to be drawn, since when.
    waiting: Option<(Key, f64)>,
    /// The drawing under way and, when done, its result.
    job: Option<Key>,
    done: Background<Drawn>,
    /// A view that could not be drawn: not asked for again.
    failed: Option<Key>,
    /// The sheet shown of the open drawing (0 the model), and the pictures of the layouts and of
    /// the model with other layers, drawn when first shown (`None` while being drawn), and the
    /// one that could not be.
    pub(crate) sheet: (String, usize),
    sheets: HashMap<SheetKey, Option<Picture>>,
    /// The sheets shown last (`SHEETS_KEPT`), the latest at the end.
    recent: Vec<(String, usize)>,
    sheet_done: Background<SheetDrawn>,
    sheet_failed: Option<SheetKey>,
    /// The layers shown, by drawing, as chosen in the panel during the session, with a count of
    /// the changes; drawings not here are shown as their file has them.
    pub(crate) layers: HashMap<String, (u64, Vec<bool>)>,
    /// The changes of the layers of every drawing in the session: a count is never used again.
    changes: u64,
    /// The layers panel is open, and what it searches.
    pub(crate) panel: bool,
    pub(crate) search: String,
    /// The sheet shown with the layers chosen, kept while they stay so.
    chosen: Option<(SheetKey, Arc<Drawing>)>,
    /// Two drawings compared, shown in place of the first (`cad_compare_view`).
    pub(crate) compare: Option<crate::cad_compare_view::Comparison>,
    /// Drawings near the one shown not prepared in advance, their pictures over the memory of the
    /// drawings held (M15.1B): not asked for again until shown.
    pub(crate) not_ahead: std::collections::HashSet<String>,
}

impl State {
    /// The layers of `path` shown as `on`: its pictures are drawn again.
    pub(crate) fn choose_layers(&mut self, path: String, on: Vec<bool>) {
        self.changes += 1;
        self.layers.insert(path, (self.changes, on));
    }

    /// The sheet of `key` shown now: of the pictures drawn, only the last shown are kept.
    fn shown_last(&mut self, key: &SheetKey) {
        self.recent.retain(|(p, i)| (p, *i) != (&key.0, key.1));
        self.recent.push((key.0.clone(), key.1));
        let over = self.recent.len().saturating_sub(SHEETS_KEPT);
        self.recent.drain(..over);
        self.keep_recent();
    }

    /// The pictures of the sheets shown last kept, and those being drawn.
    fn keep_recent(&mut self) {
        let recent = &self.recent;
        self.sheets.retain(|k, t| t.is_none() || recent.iter().any(|(p, i)| (p, *i) == (&k.0, k.1)));
    }

    /// The pictures of layouts and of layers chosen (`sheets`, `chosen`) kept only for `paths`,
    /// the drawings near the one open, as the drawings themselves (`App::prefetch_full`); none
    /// once the viewer closes. Each is a texture of `CAD_SIDE` pixels and its halves on the
    /// graphics card (audit 6.9). The layers chosen stay: they are the user's for the session.
    pub(crate) fn keep_only(&mut self, paths: &[&String]) {
        self.sheets.retain(|k, _| paths.contains(&&k.0));
        self.not_ahead.retain(|p| paths.contains(&p));
        if self.chosen.as_ref().is_some_and(|(k, _)| !paths.contains(&&k.0)) {
            self.chosen = None;
        }
        if self.sheet_failed.as_ref().is_some_and(|k| !paths.contains(&&k.0)) {
            self.sheet_failed = None;
        }
        // Sheets drawn and not yet taken (taken only on a drawing): freed with their drawings.
        // With no sheet left (none being drawn either), the ones still being drawn are left in a
        // place nobody holds, freed as they end: the viewer closed has no frame to take them.
        if self.sheets.is_empty() {
            self.sheet_done = Background::default();
        } else {
            self.sheet_done.retain(|(k, _)| paths.contains(&&k.0));
        }
    }

    /// The pictures drawn of `path` beyond the loader's (layouts, other layers, a comparison),
    /// forgotten when what it shows changes.
    pub(crate) fn forget(&mut self, path: &str) {
        self.sheets.retain(|k, _| k.0 != path);
        if self.chosen.as_ref().is_some_and(|(k, _)| k.0 == path) {
            self.chosen = None;
        }
        if self.sheet_failed.as_ref().is_some_and(|k| k.0 == path) {
            self.sheet_failed = None;
        }
        self.sharp = None;
        self.waiting = None;
        self.failed = None;
    }
}

impl App {
    /// Lays the sharp drawing over the picture shown in `dest` (the part `uv` of it), or asks for
    /// it once the view stops. Nothing for a turned picture (Image > Transform).
    pub(crate) fn cad_sharpen(&mut self, ui: &egui::Ui, current: usize, tex_size: egui::Vec2, dest: egui::Rect, uv: egui::Rect) {
        let Some(path) = self.files().get(current).map(|f| f.path.clone()) else { return };
        if !self.turn.is_none() {
            return;
        }
        let Some(drawing) = self.cad_drawn(&path) else { return };
        let sheet = self.cad_sheet(&path);
        let ppp = ui.ctx().pixels_per_point();
        let out = [(dest.width() * ppp).round() as u32, (dest.height() * ppp).round() as u32];
        let r = [uv.min.x * tex_size.x, uv.min.y * tex_size.y, uv.width() * tex_size.x, uv.height() * tex_size.y];
        let layers = self.cad_change(&path);
        let key = Key { path, sheet, region: r.map(|v| v.round() as i32), out, layers };
        let s = &mut self.model.cad;
        if let Some((k, img)) = s.done.take() {
            s.job = None;
            match img {
                Some(img) if k == key => s.sharp = Some((k, ui.ctx().load_texture("cad-sharp", img, egui::TextureOptions::LINEAR))),
                Some(_) => {}
                None => s.failed = Some(k),
            }
        }
        if s.failed.as_ref() == Some(&key) {
            return;
        }
        // Same view with other layers: the old sharp drawing stays until the new one is ready,
        // otherwise the faded picture underneath flashed for a moment.
        if let Some((k, tex)) = &s.sharp
            && (Key { layers: key.layers, ..k.clone() }) == key
        {
            crate::paint::paint_frame(&ui.painter_at(dest), tex.id(), dest, Default::default());
            if *k == key {
                return;
            }
        }
        let now = ui.input(|i| i.time);
        let since = match &s.waiting {
            Some((k, t)) if *k == key => *t,
            _ => {
                s.waiting = Some((key.clone(), now));
                now
            }
        };
        // The first view of a drawing or layout at once: its picture, 4096 pixels shown much smaller,
        // has thin lines faded or dotted, and the wait made them noticed.
        let first = s.sharp.as_ref().is_none_or(|(k, _)| k.path != key.path || k.sheet != key.sheet || k.layers != key.layers);
        if (now - since < SETTLE && !first) || s.job.is_some() || out[0] == 0 || out[1] == 0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(SETTLE));
            return;
        }
        s.job = Some(key.clone());
        let (ctx, lost) = (ui.ctx().clone(), key.clone());
        let draw = move || {
            // Not drawn: the picture stays.
            let img = crate::decode::cad_render(&drawing, crate::decode::CAD_SIDE, Some((r, out)))
                .ok()
                .map(|img| egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()));
            (key, img)
        };
        // A panic while drawing: as a view that could not be drawn.
        s.done.run_or("cad-render", (lost, None), draw, move || ctx.request_repaint());
    }

    /// The sheet shown of a drawing: 0 the model, then the layouts. A layout the drawing read
    /// again no longer has (saved meanwhile with fewer) is its model (audit 27/11, D.2).
    pub(crate) fn cad_sheet(&self, path: &str) -> usize {
        let (p, i) = &self.model.cad.sheet;
        let has = self.model.cad.drawings.get(path).is_none_or(|d| *i <= d.sheets.len());
        if p == path && has { *i } else { 0 }
    }

    /// The drawing of the sheet shown, with the layers of the file.
    fn cad_shown(&self, path: &str) -> Option<Arc<Drawing>> {
        let d = self.model.cad.drawings.get(path)?;
        match self.cad_sheet(path) {
            0 => Some(d.clone()),
            i => d.sheets.get(i - 1).map(|(_, s)| s.clone()),
        }
    }

    /// How many times the layers of the drawing were changed in the panel: 0 as in the file.
    pub(crate) fn cad_change(&self, path: &str) -> u64 {
        self.model.cad.layers.get(path).map_or(0, |(n, _)| *n)
    }

    /// The drawing of the sheet shown, with the layers chosen in the panel.
    pub(crate) fn cad_drawn(&mut self, path: &str) -> Option<Arc<Drawing>> {
        let shown = self.cad_shown(path)?;
        let Some((n, on)) = self.model.cad.layers.get(path).map(|(n, on)| (*n, on.clone())) else { return Some(shown) };
        let key = (path.to_string(), self.cad_sheet(path), n);
        let s = &mut self.model.cad;
        match &s.chosen {
            Some((k, d)) if *k == key => Some(d.clone()),
            _ => {
                let d = Arc::new(shown.with_layers(&on));
                s.chosen = Some((key, d.clone()));
                Some(d)
            }
        }
    }

    /// For the status bar: the size of the drawing or sheet shown, in its unit.
    pub(crate) fn cad_size_text(&self, current: usize) -> Option<String> {
        let d = self.cad_shown(&self.files().get(current)?.path)?;
        let (w, h) = d.size()?;
        let unit = d.unit.map_or_else(|| self.i18n.t("cad-units"), |u| u.symbol.to_string());
        let (w, h, unit) = crate::cad::readable(w, h, &unit);
        Some(crate::cad::size_text(w, h, unit, &self.i18n.t("decimal-separator")))
    }

    /// For the status bar: the sheet shown has pictures drawn as their frame only, too many to
    /// draw (audit M.5).
    pub(crate) fn cad_pictures_note(&self, current: usize) -> Option<String> {
        let d = self.cad_shown(&self.files().get(current)?.path)?;
        d.pictures_left_out.then(|| self.i18n.t("cad-pictures-left-out"))
    }

    /// For the status bar: the name of the sheet shown, when the drawing has layouts.
    pub(crate) fn cad_sheet_name(&self, current: usize) -> Option<String> {
        let path = &self.files().get(current)?.path;
        let d = self.model.cad.drawings.get(path)?;
        if d.sheets.is_empty() {
            return None;
        }
        let i = self.cad_sheet(path);
        let name = match i.checked_sub(1).and_then(|k| d.sheets.get(k)) {
            Some((name, _)) => name.clone(),
            None => self.i18n.t("cad-model"),
        };
        Some(format!("{name} ({}/{})", i + 1, d.sheets.len() + 1))
    }

    /// The drawing has layouts to go through with L.
    pub(crate) fn cad_has_sheets(&self, current: usize) -> bool {
        self.files().get(current).and_then(|f| self.model.cad.drawings.get(&f.path)).is_some_and(|d| !d.sheets.is_empty())
    }

    /// L the next sheet, Shift+L the one before; the view starts fitted. Ctrl+L the layers.
    pub(crate) fn cad_keys(&mut self, ctx: &egui::Context, current: usize) {
        self.compare_keys(ctx);
        // Ctrl+L the layers panel, open and closed.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::L)) && self.cad_layers_off().is_none() {
            self.model.cad.panel = !self.model.cad.panel;
        }
        let Some(path) = self.files().get(current).map(|f| f.path.clone()) else { return };
        let Some(count) = self.model.cad.drawings.get(&path).map(|d| d.sheets.len() + 1).filter(|&n| n > 1) else { return };
        // Shift as it was at the press (`presses`); the presses with Ctrl are taken above.
        if let Some(held) = ctx.input(|i| crate::viewer::presses(i, egui::Key::L).next()) {
            let i = self.cad_sheet(&path);
            self.model.cad.sheet = (path, if held.shift { (i + count - 1) % count } else { (i + 1) % count });
            self.zoom = None;
        }
    }

    /// A layout is chosen and no picture of it is drawn yet.
    pub(crate) fn cad_sheet_waiting(&self, current: usize) -> bool {
        let Some(path) = self.files().get(current).map(|f| f.path.clone()) else { return false };
        let sheet = self.cad_sheet(&path);
        sheet > 0 && self.cad_earlier(&(path, sheet, 0)).is_none()
    }

    /// The picture of the sheet, with any choice of layers, drawn last: shown while the one with
    /// the layers chosen now is drawn.
    fn cad_earlier(&self, key: &SheetKey) -> Option<Picture> {
        let s = &self.model.cad;
        s.sheets.iter().filter(|(k, t)| k.0 == key.0 && k.1 == key.1 && t.is_some()).max_by_key(|(k, _)| k.2).and_then(|(_, t)| t.clone())
    }

    /// The picture of the sheet shown in place of the one the loader read: a layout, or the model
    /// with the layers chosen in the panel; drawn in the background the first time. `None` for
    /// the model as in the file, or while the first picture of a layout is being drawn.
    pub(crate) fn cad_sheet_texture(&mut self, ctx: &egui::Context, current: usize) -> Option<Picture> {
        let path = self.files().get(current)?.path.clone();
        if self.cad_sheets_drawn(ctx) {
            return None;
        }
        let key = (path.clone(), self.cad_sheet(&path), self.cad_change(&path));
        if (key.1, key.2) == (0, 0) || self.model.cad.sheet_failed.as_ref() == Some(&key) {
            return None;
        }
        let s = &mut self.model.cad;
        s.shown_last(&key);
        match s.sheets.get(&key) {
            Some(Some(tex)) => return Some(tex.clone()),
            // One at a time for each sheet: with the layers changed again meanwhile, the last
            // choice is drawn once this one is done, and those between never.
            _ if s.sheets.iter().any(|(k, t)| t.is_none() && (&k.0, k.1) == (&key.0, key.1)) => return self.cad_earlier(&key),
            _ => {}
        }
        let drawing = self.cad_drawn(&path)?;
        let s = &mut self.model.cad;
        s.sheets.insert(key.clone(), None);
        let (ctx, lost) = (ctx.clone(), key.clone());
        let earlier = self.cad_earlier(&key);
        let draw = move || {
            let img = crate::decode::cad_render(&drawing, crate::decode::CAD_SIDE, None)
                .ok()
                .map(|img| egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
                .map(|img| {
                    let halves = crate::mipmap::picture_halves(&img);
                    (img, halves)
                });
            (key, img)
        };
        // A panic while drawing: as a sheet that could not be drawn.
        self.model.cad.sheet_done.run_or("cad-sheet", (lost, None), draw, move || ctx.request_repaint());
        earlier
    }

    /// Takes every sheet drawn in the background since the frame before: more can be drawn at a
    /// time (L pressed again before the first was drawn), each kept for its own sheet. `true` if
    /// one could not be drawn.
    fn cad_sheets_drawn(&mut self, ctx: &egui::Context) -> bool {
        let s = &mut self.model.cad;
        let mut gave_up = false;
        for (done, img) in s.sheet_done.drain() {
            match img {
                // Drawn for a drawing freed meanwhile (`keep_only` took its place away): not kept.
                Some(_) if !s.sheets.contains_key(&done) => {}
                Some((img, halves)) => {
                    let tex = Picture::new(ctx, &format!("cad-sheet-{}", done.1), img, halves);
                    // The pictures with the layers chosen before are no longer needed.
                    s.sheets.retain(|k, _| k.0 != done.0 || k.1 != done.1 || k.2 >= done.2);
                    s.sheets.insert(done, Some(tex));
                    s.keep_recent();
                }
                // Not drawn: a layout goes back to the model, the model stays as the file has it.
                None => {
                    s.sheets.remove(&done);
                    if done.1 > 0 {
                        s.sheet = (done.0.clone(), 0);
                    }
                    s.sheet_failed = Some(done);
                    gave_up = true;
                }
            }
        }
        gave_up
    }
}

impl App {
    /// "Save in another format" from the viewer on a layout, or on a drawing with layers chosen in
    /// the panel: what is shown. `false` for the model as the file has it.
    pub(crate) fn convert_sheet(&mut self, path: &str, asked: u64) -> bool {
        if self.viewing.is_none() || (self.cad_sheet(path) == 0 && self.cad_change(path) == 0) {
            return false;
        }
        let Some(drawing) = self.cad_drawn(path) else { return false };
        let Some(loader) = &self.loader else { return false };
        let size = self.files().iter().find(|f| f.path == path).map_or(0, |f| f.size);
        loader.drawing_original(asked, drawing, size);
        true
    }
}

/// The axes of a drawing in the bottom left corner, as AutoCAD's UCS icon: X to the right in red,
/// Y up in green (drawings are seen from above).
pub(crate) fn ucs_corner(painter: &egui::Painter, rect: egui::Rect) {
    const LEN: f32 = 40.0;
    let o = rect.left_bottom() + egui::vec2(28.0, -28.0);
    for (dir, color, label) in [(egui::vec2(1.0, 0.0), egui::Color32::from_rgb(235, 80, 80), "X"), (egui::vec2(0.0, -1.0), egui::Color32::from_rgb(100, 210, 100), "Y")] {
        let tip = o + dir * LEN;
        painter.arrow(o, dir * LEN, egui::Stroke::new(2.5, color));
        painter.text(tip + dir * 10.0, egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(14.0), color);
    }
    painter.rect_filled(egui::Rect::from_center_size(o, egui::vec2(7.0, 7.0)), 0.0, egui::Color32::from_gray(220));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use eframe::egui;

    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::cad::Drawing;

    /// A line 100 long and 50 high.
    const LINE: &[u8] = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nENDSEC\n0\nEOF\n";

    /// Waits for `done`, for 30 seconds at most (three times as long on the CI).
    fn wait(mut done: impl FnMut() -> bool, what: &str) {
        let wait = crate::test_wait::Wait::within(30);
        while !done() {
            wait.check(|| what.to_string());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The app on a folder with `a.dxf`, showing `drawing` for it, on its sheet `sheet`.
    fn showing(name: &str, drawing: Drawing, sheet: usize) -> (Harness, String) {
        let dir = folder(name, &["a.dxf"]);
        let mut h = Harness::new(&dir);
        let path = h.app.files()[0].path.clone();
        h.app.model.cad.drawings.insert(path.clone(), Arc::new(drawing));
        // Its picture still to come: without the viewer the drawing goes with it (`beside_pictures_go`).
        h.app.pending.insert(0);
        h.app.model.cad.sheet = (path.clone(), sheet);
        (h, path)
    }

    /// A drawing whose layout `A` is `layout`.
    fn with_layout(layout: Drawing) -> Drawing {
        Drawing { sheets: vec![("A".to_string(), Arc::new(layout))], ..Default::default() }
    }

    /// Audit 6.17: a layout is drawn in a thread of its own the first time it is shown, and kept.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_layout_drawn_in_the_background() {
        if own_folder("cad_view::tests::audit_6_17_layout_drawn_in_the_background") {
            return;
        }
        let (mut h, path) = showing("layout-drawn", with_layout(crate::cad::read(LINE, "a.dxf").unwrap()), 1);
        // A frame: the context knows the largest picture, which a sheet's is.
        h.frame(Vec::new());
        let ctx = h.ctx.clone();
        // Nothing to show while it is drawn the first time.
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        assert!(h.app.cad_sheet_waiting(0));
        wait(|| h.app.cad_sheet_texture(&ctx, 0).is_some(), "the layout drawn");
        assert!(matches!(h.app.model.cad.sheets.get(&(path.clone(), 1, 0)), Some(Some(_))));
        assert!(!h.app.cad_sheet_waiting(0));
        assert_eq!((h.app.cad_sheet(&path), h.app.model.cad.sheet_failed.clone()), (1, None));
        // The model as in the file: the loader's picture.
        h.app.model.cad.sheet = (path, 0);
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
    }

    /// C30b.6: each layout gone through with L kept its picture, about 90 MB on the graphics card,
    /// as long as its drawing was near. The last four shown are kept.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn c30b_6_the_pictures_of_the_last_sheets_kept() {
        if own_folder("cad_view::tests::c30b_6_the_pictures_of_the_last_sheets_kept") {
            return;
        }
        let sheet = |n: usize| (format!("S{n}"), Arc::new(Drawing::default()));
        let (mut h, path) = showing("many-layouts", Drawing { sheets: (1..=9).map(sheet).collect(), ..Default::default() }, 1);
        let ctx = h.ctx.clone();
        let small = || crate::mipmap::Picture::new(&ctx, "made-up", egui::ColorImage::filled([2, 2], egui::Color32::WHITE), Vec::<egui::ColorImage>::new());
        for n in 1..=9 {
            h.app.model.cad.sheet = (path.clone(), n);
            h.app.model.cad.sheets.insert((path.clone(), n, 0), Some(small()));
            assert!(h.app.cad_sheet_texture(&ctx, 0).is_some(), "layout {n}");
        }
        let mut kept: Vec<usize> = h.app.model.cad.sheets.keys().map(|k| k.1).collect();
        kept.sort_unstable();
        assert_eq!(kept, [6, 7, 8, 9]);
    }

    /// Ten changes of the layers in a row.
    fn change_layers(h: &mut Harness, path: &str, mut each: impl FnMut(&mut Harness, u64)) {
        for n in 1..=10 {
            h.app.model.cad.layers.insert(path.to_string(), (n, vec![n % 2 == 0]));
            each(h, n);
        }
    }

    /// N55.2: every tick in the layers panel started one more drawing of the whole sheet, all
    /// together. One at a time, and at the end the one with the last choice.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn n55_2_one_sheet_drawn_at_a_time() {
        if own_folder("cad_view::tests::n55_2_one_sheet_drawn_at_a_time") {
            return;
        }
        let mut drawing = crate::cad::read(LINE, "a.dxf").unwrap();
        // One layer more, with nothing on it: the drawing can be drawn whatever is chosen.
        drawing.layers = vec![crate::cad_layers::Layer { name: "MADE-UP".into(), color: [255; 3], shown: true }];
        drawing.sets = vec![Vec::new()];
        let (mut h, path) = showing("fast-layers", drawing, 0);
        h.frame(Vec::new());
        let ctx = h.ctx.clone();
        change_layers(&mut h, &path, |h, n| {
            let _ = h.app.cad_sheet_texture(&ctx, 0);
            let drawing = h.app.model.cad.sheets.values().filter(|t| t.is_none()).count();
            assert!(drawing <= 1, "{drawing} drawings of the sheet at once after {n} changes");
        });
        wait(
            || {
                let _ = h.app.cad_sheet_texture(&ctx, 0);
                matches!(h.app.model.cad.sheets.get(&(path.clone(), 0, 10)), Some(Some(_)))
            },
            "the sheet with the last choice",
        );
        assert_eq!(h.app.model.cad.sheets.len(), 1);
    }

    /// N55.2: each change of the layers copied everything drawn, on the thread of the window.
    #[test]
    fn n55_2_a_choice_of_layers_copies_nothing_drawn() {
        let d = crate::cad::read(LINE, "a.dxf").unwrap();
        assert_eq!(d.with_layers(&d.layers_shown()).items.as_ptr(), d.items.as_ptr());
    }

    /// Audit 6.17: a layout that cannot be drawn is not asked for again, and the model is shown.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_layout_not_drawn() {
        if own_folder("cad_view::tests::audit_6_17_layout_not_drawn") {
            return;
        }
        let (mut h, path) = showing("layout-not-drawn", with_layout(Drawing::default()), 1);
        let ctx = egui::Context::default();
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        wait(
            || {
                let _ = h.app.cad_sheet_texture(&ctx, 0);
                h.app.model.cad.sheet_failed.is_some()
            },
            "the layout given up",
        );
        assert_eq!(h.app.model.cad.sheet_failed, Some((path.clone(), 1, 0)));
        assert_eq!(h.app.model.cad.sheet, (path.clone(), 0));
        assert!(h.app.model.cad.sheets.is_empty());
        // Asked again: still the model, nothing drawn.
        h.app.model.cad.sheet = (path, 1);
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        assert!(h.app.model.cad.sheets.is_empty());
    }

    /// Audit 6.17 (LY): two layouts asked for one after the other (L pressed twice) and both drawn
    /// before a frame took a picture: the picture of one took the place of the other, which stayed
    /// "being drawn" until the drawing was forgotten (`forget`, `keep_only`). Now each layout
    /// keeps its own.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_two_layouts_drawn_at_once() {
        if own_folder("cad_view::tests::audit_6_17_two_layouts_drawn_at_once") {
            return;
        }
        let line = || Arc::new(crate::cad::read(LINE, "a.dxf").unwrap());
        let drawing = Drawing { sheets: vec![("A".to_string(), line()), ("B".to_string(), line())], ..Default::default() };
        let (mut h, path) = showing("two-layouts", drawing, 1);
        // A context of its own, which knows the largest picture (a sheet's), to count the wakes.
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput { max_texture_side: Some(16384), ..Default::default() }, |_| {});
        // No painter: the textures are dropped as handled.
        out.textures_delta.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        ctx.set_repaint_observer(move |_| {
            let _ = tx.send(());
        });
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        h.app.model.cad.sheet = (path.clone(), 2);
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        for _ in 0..2 {
            rx.recv_timeout(Duration::from_secs(30)).expect("a layout drawn");
        }
        // The next frames, on the second layout, then on the first.
        let _ = h.app.cad_sheet_texture(&ctx, 0);
        h.app.model.cad.sheet = (path.clone(), 1);
        let _ = h.app.cad_sheet_texture(&ctx, 0);
        let drawn = |n: usize| matches!(h.app.model.cad.sheets.get(&(path.clone(), n, 0)), Some(Some(_)));
        assert!(drawn(1) && drawn(2), "layout A drawn: {}, layout B drawn: {}", drawn(1), drawn(2));
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_some() && !h.app.cad_sheet_waiting(0));
    }

    /// LQ (after LY): the sheets drawn in the background wait for the next frame on a drawing.
    /// Leaving the drawings (`keep_only`, `close_viewer`) kept them waiting: pictures of up to
    /// about 90 MB each in memory until a drawing was shown again. Now the ones of the drawings
    /// left go with them; those of the drawings kept stay.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_lq_sheets_drawn_freed_with_the_drawings() {
        if own_folder("cad_view::tests::audit_lq_sheets_drawn_freed_with_the_drawings") {
            return;
        }
        let line = || Arc::new(crate::cad::read(LINE, "a.dxf").unwrap());
        let drawing = Arc::new(Drawing { sheets: vec![("A".to_string(), line()), ("B".to_string(), line())], ..Default::default() });
        let (mut h, path) = showing("sheets-freed", (*drawing).clone(), 1);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput { max_texture_side: Some(16384), ..Default::default() }, |_| {});
        out.textures_delta.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        ctx.set_repaint_observer(move |_| {
            let _ = tx.send(());
        });
        // Both layouts drawn, then the drawing kept: they stay, to be shown.
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        h.app.model.cad.sheet = (path.clone(), 2);
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        for _ in 0..2 {
            rx.recv_timeout(Duration::from_secs(30)).expect("a layout drawn");
        }
        h.app.model.cad.keep_only(&[&path]);
        assert_eq!(h.app.model.cad.sheet_done.drain().len(), 2, "the drawing kept");
        // Drawn again, then the drawing left as the viewer moves on.
        h.app.model.cad.sheets.clear();
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        rx.recv_timeout(Duration::from_secs(30)).expect("a layout drawn");
        h.app.model.cad.keep_only(&[]);
        assert!(h.app.model.cad.sheet_done.drain().is_empty(), "left with the drawing (keep_only)");
        // Drawn again, then the viewer closed.
        h.app.model.cad.drawings.insert(path.clone(), drawing);
        h.app.model.cad.sheet = (path, 2);
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        rx.recv_timeout(Duration::from_secs(30)).expect("a layout drawn");
        h.app.viewing = Some(0);
        h.app.close_viewer();
        assert!(h.app.model.cad.sheet_done.drain().is_empty(), "left with the drawing (close_viewer)");
    }

    /// LQ: the viewer closed while a sheet is still being drawn. Its picture, left after the
    /// close, waited in memory until a drawing was shown again (no frame of the viewer to take
    /// it). Now nobody waits for it, and it goes when it is done.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_lq_sheet_drawn_after_the_close_not_kept() {
        if own_folder("cad_view::tests::audit_lq_sheet_drawn_after_the_close_not_kept") {
            return;
        }
        let (mut h, _) = showing("sheet-after-close", with_layout(crate::cad::read(LINE, "a.dxf").unwrap()), 1);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput { max_texture_side: Some(16384), ..Default::default() }, |_| {});
        out.textures_delta.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        ctx.set_repaint_observer(move |_| {
            let _ = tx.send(());
        });
        assert!(h.app.cad_sheet_texture(&ctx, 0).is_none());
        h.app.viewing = Some(0);
        h.app.close_viewer();
        rx.recv_timeout(Duration::from_secs(30)).expect("the layout drawn");
        assert!(h.app.model.cad.sheet_done.drain().is_empty(), "drawn after the close and kept");
    }

    /// One frame in which the viewer asks for the sharp drawing over the whole picture of the
    /// sheet shown, on 200 × 100 points of the screen.
    fn sharpen(h: &mut Harness) {
        let (ctx, app) = (h.ctx.clone(), &mut h.app);
        let dest = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 100.0));
        let side = crate::decode::CAD_SIDE as f32;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.cad_sharpen(ui, 0, egui::vec2(side, side), dest, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))));
        // No painter: the textures are dropped as handled.
        out.textures_delta.clear();
    }

    /// Audit 6.17: the sharp drawing of the view comes from a thread of its own, at once the first
    /// time; drawn, it is not asked for again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_sharp_drawn_in_the_background() {
        if own_folder("cad_view::tests::audit_6_17_sharp_drawn_in_the_background") {
            return;
        }
        let (mut h, path) = showing("sharp-drawn", crate::cad::read(LINE, "a.dxf").unwrap(), 0);
        sharpen(&mut h);
        let asked = h.app.model.cad.job.clone().expect("drawn at once the first time");
        assert_eq!((asked.path.as_str(), asked.sheet, asked.layers), (path.as_str(), 0, 0));
        wait(
            || {
                sharpen(&mut h);
                h.app.model.cad.sharp.is_some()
            },
            "the sharp drawing",
        );
        let shown = h.app.model.cad.sharp.as_ref().map(|(k, _)| k.clone());
        assert!(shown == Some(asked) && h.app.model.cad.job.is_none() && h.app.model.cad.failed.is_none());
        sharpen(&mut h);
        assert!(h.app.model.cad.job.is_none(), "drawn again");
    }

    /// Audit 6.17: a view that cannot be drawn sharp is not asked for again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_sharp_not_drawn() {
        if own_folder("cad_view::tests::audit_6_17_sharp_not_drawn") {
            return;
        }
        let (mut h, _) = showing("sharp-not-drawn", Drawing::default(), 0);
        sharpen(&mut h);
        let asked = h.app.model.cad.job.clone().expect("drawn at once the first time");
        wait(
            || {
                sharpen(&mut h);
                h.app.model.cad.failed.is_some()
            },
            "the view given up",
        );
        assert!(h.app.model.cad.failed == Some(asked) && h.app.model.cad.sharp.is_none());
        sharpen(&mut h);
        assert!(h.app.model.cad.job.is_none(), "asked again");
    }

    /// Audit 6.9: the pictures of layouts and of layers chosen (`State::sheets`), one per drawing
    /// looked at, stayed on the graphics card for the whole session. Moving in the viewer keeps
    /// only those of the drawings near the one open, as for the drawings; closing it frees them all.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_9_sheets_freed() {
        if own_folder("cad_view::tests::audit_6_9_sheets_freed") {
            return;
        }
        let names: Vec<String> = (0..12).map(|i| format!("d{i:02}.png")).collect();
        let dir = folder("sheets", &names.iter().map(String::as_str).collect::<Vec<_>>());
        let mut h = Harness::new(&dir);
        let paths: Vec<String> = h.app.files().iter().map(|f| f.path.clone()).collect();
        assert_eq!(paths.len(), 12);
        for p in &paths {
            h.app.model.cad.sheets.insert((p.clone(), 1, 0), None);
        }
        h.app.viewing = Some(0);
        h.app.prefetch_full(0);
        let kept = |h: &Harness| h.app.model.cad.sheets.keys().map(|k| k.0.clone()).collect::<std::collections::BTreeSet<_>>();
        // Around the first, among twelve: the three after it and the three before (from the end).
        let near: std::collections::BTreeSet<String> = [0, 1, 2, 3, 9, 10, 11].iter().map(|&i| paths[i].clone()).collect();
        assert_eq!(kept(&h), near);
        h.app.close_viewer();
        assert!(h.app.model.cad.sheets.is_empty(), "{:?}", kept(&h));
    }

    /// Audit 27/11, D.2: layout 3 remembered for a drawing saved again with two layouts; the
    /// status bar asked for the third and the interface panicked. Now the model is shown.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_d2_fewer_layouts() {
        if own_folder("cad_view::tests::audit_d2_fewer_layouts") {
            return;
        }
        let dir = folder("layouts", &["a.dxf"]);
        let mut h = Harness::new(&dir);
        let path = h.app.files()[0].path.clone();
        let layout = |name: &str| (name.to_string(), std::sync::Arc::new(crate::cad::Drawing::default()));
        let drawing = crate::cad::Drawing { sheets: vec![layout("A"), layout("B")], ..Default::default() };
        h.app.model.cad.drawings.insert(path.clone(), std::sync::Arc::new(drawing));
        h.app.model.cad.sheet = (path.clone(), 3);
        let model = h.app.i18n.t("cad-model");
        assert_eq!(h.app.cad_sheet_name(0), Some(format!("{model} (1/3)")));
        assert_eq!((h.app.cad_sheet(&path), h.app.cad_sheet_waiting(0)), (0, false));
        // A layout the drawing has stays.
        h.app.model.cad.sheet = (path.clone(), 2);
        assert_eq!(h.app.cad_sheet_name(0), Some("B (3/3)".to_string()));
    }
}
