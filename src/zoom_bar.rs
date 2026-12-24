//! The zoom in the status bars of the viewer and of the editor (issue #152), as in XnView MP and
//! Windows Photos: the percentage, which a click turns into a field to type another (Enter sets
//! it, Esc or a click elsewhere leaves it as it was), and beside it a slider on a logarithmic
//! scale with marks on round zooms (`ticked`). Both ask for a zoom: the viewer reaches it in the
//! same pass (`zoom::Bar::ask`), as the status bar is drawn before it, with the limits of the last
//! pass; the editor at once. The logic is in `zoom`.

use eframe::egui;

use crate::i18n::I18n;
use crate::zoom::{self, Ask};
use crate::App;

/// The slider's length, in points: room for a mark every 6 points over the zooms of the Options.
const SLIDER: f32 = 120.0;
/// The field's width, in points: "10000%" and a little more; the percentage takes as much, so
/// that the slider does not move when the field opens.
const FIELD: f32 = 52.0;

impl App {
    /// The viewer's zoom group, at the right of its status bar beside Keys: the zoom asked, of
    /// the file's pixels. Its place alone, blank, until the picture is `there`: the bar is as tall
    /// before it, on as many rows (D316).
    pub(crate) fn zoom_group(&self, ui: &mut egui::Ui, there: bool) -> Option<Ask> {
        ui.scope(|ui| {
            if !there {
                ui.set_invisible();
            }
            group(ui, &self.i18n, "viewer-zoom", self.zoom_shown, self.zoom_bar.range)
        })
        .inner
    }
}

// Where − and + were drawn in the last pass, for the tests.
#[cfg(test)]
thread_local! {
    static BUTTONS: std::cell::Cell<Option<[egui::Rect; 2]>> = const { std::cell::Cell::new(None) };
}

/// −, the percentage, the slider and + (#152), as in Paint, Paint.NET, Windows Photos and Word:
/// at the right of a status bar drawn from the right, beside Keys.
pub(crate) fn group(ui: &mut egui::Ui, i18n: &I18n, salt: &str, shown: f32, range: [f32; 2]) -> Option<Ask> {
    let ctx = ui.ctx().clone();
    let white = |icon| crate::icons::on_bar(&ctx, icon, 16.0);
    let hint = |id: &str, key: &str| format!("{} ({key})", i18n.t(id));
    let zoom_in = ui.add(white(crate::icons::Line::ZoomIn)).on_hover_text(hint("edit-zoom-in", "+"));
    let asked = controls(ui, i18n, salt, shown, range).map(Ask::To);
    let zoom_out = ui.add(white(crate::icons::Line::ZoomOut)).on_hover_text(hint("edit-zoom-out", "−"));
    #[cfg(test)]
    BUTTONS.with(|b| b.set(Some([zoom_out.rect, zoom_in.rect])));
    let (zoom_in, zoom_out) = (zoom_in.clicked(), zoom_out.clicked());
    match () {
        _ if zoom_in => Some(Ask::In),
        _ if zoom_out => Some(Ask::Out),
        _ => asked,
    }
}

/// The percentage of `shown` (1 = 100%) and the slider from `range[0]` to `range[1]`, kept
/// together on a row of the bar (`bar_rows`), in reading order also in a bar drawn from the
/// right: the zoom asked by either. `salt` tells the field of one bar from another's.
fn controls(ui: &mut egui::Ui, i18n: &I18n, salt: &str, shown: f32, range: [f32; 2]) -> Option<f32> {
    ui.horizontal(|ui| {
        if ui.layout().prefer_right_to_left() {
            let slid = slider(ui, i18n, shown, range);
            field(ui, i18n, salt, shown).or(slid)
        } else {
            let typed = field(ui, i18n, salt, shown);
            typed.or(slider(ui, i18n, shown, range))
        }
    })
    .inner
}

/// The field of `salt` is taking the keys: Esc is its, not the page's.
pub(crate) fn typing(ctx: &egui::Context, salt: &str) -> bool {
    crate::bar_field::typing(ctx, field_id(salt))
}

fn field_id(salt: &str) -> egui::Id {
    egui::Id::unique(("zoom-field", salt))
}

/// The percentage, or the field it turns into when clicked (`bar_field`).
fn field(ui: &mut egui::Ui, i18n: &I18n, salt: &str, zoom: f32) -> Option<f32> {
    let shown = zoom::percent_text(zoom, &i18n.t("decimal-separator"), &i18n.t("unit-percent"));
    let hint = i18n.t("zoom-field-hint");
    let look = crate::bar_field::Look { width: FIELD, limit: 9, hint: Some(&hint), framed: false };
    crate::bar_field::show(ui, field_id(salt), &shown, shown.trim_end_matches('%'), &look).and_then(|typed| zoom::typed(&typed))
}

/// Where the slider's id is kept, for `slider_focused`.
pub(crate) const SLIDER_ID: &str = "zoom-slider-id";

/// The zoom slider has the keyboard: ← and → are its own (`App::viewer_bar_keys`).
pub(crate) fn slider_focused(ctx: &egui::Context) -> bool {
    let id = ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique(SLIDER_ID)));
    id.is_some() && ctx.memory(|m| m.focused()) == id
}

/// How tall the group is, by its slider: room for the marks under the rail (in a row of the bar
/// as tall as the text they were cut).
fn height(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body).max(ui.spacing().interact_size.y) + 6.0
}

/// The slider from the smallest zoom to the largest, at `zoom`.
fn slider(ui: &mut egui::Ui, i18n: &I18n, zoom: f32, range: [f32; 2]) -> Option<f32> {
    if range[1] <= range[0] {
        // Before the first pass of the viewer the limits are not known: its place all the same.
        ui.allocate_exact_size(egui::vec2(SLIDER, height(ui)), egui::Sense::hover());
        return None;
    }
    let mut at = zoom::to_slider(zoom, range);
    ui.spacing_mut().slider_width = SLIDER;
    let slider = egui::Slider::new(&mut at, 0.0..=1.0).show_value(false);
    let r = crate::ticked::styled(ui, |ui| ui.add_sized([SLIDER, height(ui)], slider)).on_hover_text(i18n.t("zoom-slider-hint"));
    ui.data_mut(|d| d.insert_temp(egui::Id::unique(SLIDER_ID), r.id));
    let marks: Vec<f64> = zoom::slider_marks(range).into_iter().map(|z| f64::from(zoom::to_slider(z, range))).collect();
    crate::ticked::paint(ui, &r, 0.0..=1.0, &marks);
    // The arrows change the image (or move what is selected): a slider focused by a click would
    // move as well, it lets the keyboard go. Reached with Tab it keeps it, and the arrows move it:
    // letting it go, Tab was lost there (#311).
    // Shift+Tab gives it the keyboard at the end of the frame, after it is drawn: the Tab of the
    // frame before counts too (the frame it came in; `u64::MAX` once kept).
    let (by_tab, now, tab) = (r.id.with("by-tab"), ui.ctx().cumulative_frame_nr(), ui.input(|i| i.key_pressed(egui::Key::Tab)));
    // A click or a drag with the mouse ends what Tab gave: kept from before, the slider held the
    // keyboard after a drag too, and ← → changed the zoom (Piero's test W5.2, 24/11).
    if r.clicked() || r.drag_started() || r.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<u64>(by_tab));
    }
    let tabbed = ui.data(|d| d.get_temp::<u64>(by_tab)).is_some_and(|f| f.saturating_add(1) >= now);
    if r.has_focus() && !(tab || tabbed) {
        r.surrender_focus();
    }
    let keep = match (r.has_focus(), tab) {
        (true, _) => Some(u64::MAX),
        (false, true) => Some(now),
        (false, false) => None,
    };
    ui.data_mut(|d| match keep {
        Some(frame) => {
            d.insert_temp(by_tab, frame);
        }
        None => {
            d.remove::<u64>(by_tab);
        }
    });
    r.changed().then(|| zoom::from_slider(at, range))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons_ui::tests::{click, frame, headless};

    /// #311: the zoom slider reached with Tab keeps the keyboard; dragged or clicked with the mouse
    /// afterwards it lets it go, so ← and → change the picture again (Piero's test W5.2 on
    /// Windows, 24/11: once reached with Tab it kept the keyboard after a drag too).
    #[test]
    fn the_slider_lets_the_keyboard_go_after_a_click() {
        let (ctx, _) = headless();
        let i18n = I18n::new("en");
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        let mut draw = |ui: &mut egui::Ui| {
            ui.add_space(20.0);
            slider(ui, &i18n, 1.0, [0.1, 8.0]);
            rect.set(ctx_slider_rect(ui));
        };
        let tab = egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(&ctx, Vec::new(), &mut draw);
        frame(&ctx, vec![tab], &mut draw);
        frame(&ctx, Vec::new(), &mut draw);
        assert!(slider_focused(&ctx), "Tab did not give the slider the keyboard");
        let at = rect.get().center();
        click(&ctx, at, &mut draw);
        frame(&ctx, Vec::new(), &mut draw);
        assert!(!slider_focused(&ctx), "after a click the slider kept the keyboard");
    }

    /// PDF39: the zoom of the status bar works on the pages of a PDF as on a picture (− and +, the
    /// percentage typed), beside the page's controls; the whole app without a screen with the
    /// stand-in engine.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_zoom_of_a_pdf_in_the_status_bar() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        use crate::pdf::fake;
        if own_folder_with("zoom_bar::tests::the_zoom_of_a_pdf_in_the_status_bar", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-zoom-bar", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(5, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.i18n = I18n::new("en");
        h.app.activate(1);
        let b = h.app.files()[1].path.clone();
        h.until(|a| a.pdf_status(&b).is_some(), "the PDF shown");
        h.keep_painted = true;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let zoom = |h: &Harness| h.app.pdf.places.get(&b).map_or(1.0, |p| p.zoom.unwrap_or(h.app.zoom_shown));
        let start = h.app.zoom_shown;
        assert!(h.painted.iter().any(|(t, _)| t.contains("/ 5")), "the page's controls beside the zoom");
        let [out, zoom_in] = BUTTONS.with(|b| b.get()).expect("− and + in the status bar");
        h.click(zoom_in.center());
        h.frame(Vec::new());
        assert!((zoom(&h) - start * 1.5).abs() < 0.01, "+: {} from {start}", zoom(&h));
        assert!((h.app.zoom_shown - zoom(&h)).abs() < 0.01, "the bar says another zoom");
        h.click(out.center());
        h.frame(Vec::new());
        h.click(out.center());
        h.frame(Vec::new());
        assert!(zoom(&h) < start * 1.5 - 0.01, "−: {}", zoom(&h));
        // Typed over the percentage, which a click selects: 200%.
        let field = h.painted.iter().find(|(t, _)| t.ends_with('%')).map(|(_, r)| *r).expect("the percentage");
        h.click(field.center());
        h.frame(Vec::new());
        h.frame(vec![egui::Event::Text("200".into())]);
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        assert!((zoom(&h) - 2.0).abs() < 0.01, "200% typed: {}", zoom(&h));
        assert_eq!(h.app.viewing, Some(1), "the viewer left");
    }

    /// The rectangle of the slider drawn last (`SLIDER_ID`).
    fn ctx_slider_rect(ui: &egui::Ui) -> egui::Rect {
        let id = ui.data(|d| d.get_temp::<egui::Id>(egui::Id::unique(SLIDER_ID)));
        id.and_then(|id| ui.ctx().read_response(id)).map_or(egui::Rect::NOTHING, |r| r.rect)
    }
}
