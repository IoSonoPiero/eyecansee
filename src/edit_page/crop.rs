//! Rotate and crop, the controls in the properties bar: angle, Straighten, proportions, the two
//! ready-made crops, fill. The quarter turns are in the toolbar. Moved from `rotate_page.rs` on
//! 2026-11-05, in a row since the bars of 2026-11-05.

use eframe::egui;

use super::{ASPECTS, Aspect, Follow, Window};
use crate::encode::Format;
use crate::i18n::I18n;
use crate::icons::{self, Line};
use crate::confirm::FollowList;

/// Everything in a row; `true` if the crop must be made again.
pub(super) fn controls(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) -> bool {
    angle_controls(ui, w, i18n);
    ui.separator();
    let changed = crop_controls(ui, w, i18n);
    ui.separator();
    fill_controls(ui, w, i18n);
    changed
}

/// The angle and back to zero, Straighten; the angle set by `Window::set_angle`.
fn angle_controls(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
    let mut angle = w.doc.angle;
    ui.spacing_mut().slider_width = 160.0;
    // The language's decimal separator, both shown and typed (a dot works too).
    let sep = i18n.t("decimal-separator");
    let slid = super::props::slider(
        ui,
        "rc-rotation",
        i18n.t("rc-rotation"),
        egui::Slider::new(&mut angle, -180.0..=180.0)
            .step_by(0.1)
            .suffix(i18n.t("unit-degrees"))
            .custom_formatter(move |v, _| format!("{v:.1}").replace('.', &sep))
            .custom_parser(|s| s.trim().replace(',', ".").parse().ok()),
        &crate::ticked::Marks::new(&(-180.0..=180.0), Some(0.1)).every(45.0),
    )
    .on_hover_text(i18n.t("rc-rotation-hint"))
    .changed();
    let reset = ui.add_enabled(w.doc.angle != 0.0, egui::Button::new(i18n.t("rc-reset"))).on_disabled_hover_text(i18n.t("rc-reset-off"));
    if reset.clicked() {
        angle = 0.0;
    }
    if slid || reset.clicked() {
        w.set_angle(angle);
    }
    // A framed button even when off (`toggle_value` looked like plain text then).
    if ui.add(egui::Button::new(i18n.t("rc-straighten")).selected(w.straighten)).on_hover_text(i18n.t("rc-straighten-hint")).clicked() {
        w.straighten = !w.straighten;
    }
}

impl Window {
    /// The one place the image's free angle is set: the slider and its field, Back to 0°, Shift +
    /// wheel, Straighten and the drags that turn the image (`crop_canvas`). Kept between -180 and
    /// 180, the range of the slider; the crop made again as the angle asks. `true` if it changed.
    pub(super) fn set_angle(&mut self, deg: f32) -> bool {
        let deg = within(deg);
        if deg == self.doc.angle {
            return false;
        }
        self.doc.angle = deg;
        self.refit();
        true
    }
}

/// `deg` between -180 and 180, as the slider has it.
fn within(deg: f32) -> f32 {
    if deg.abs() <= 180.0 { deg } else { (deg + 180.0).rem_euclid(360.0) - 180.0 }
}

/// Proportions and the two ready-made crops. `true` if the crop must be made again.
fn crop_controls(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) -> bool {
    let t = |id| i18n.t(id);
    let label = |a: Aspect| match a {
        Aspect::Free => t("rc-free"),
        Aspect::Original => t("rc-original"),
        Aspect::Ratio(x, y) => format!("{x}:{y}"),
        Aspect::Custom => t("rc-custom"),
    };
    let before = (w.aspect, w.custom, w.swapped, w.follow);
    let crop = ui.label(t("rc-crop"));
    egui::ComboBox::from_id_salt("rc-aspect").selected_text(label(w.aspect)).show_list(ui, |ui| {
        for a in ASPECTS {
            crate::confirm::choice(ui, &mut w.aspect, a, label(a));
        }
    })
    .response
    .labelled_by(crop.id);
    if w.aspect == Aspect::Custom {
        ui.add(crate::human::decimals(egui::DragValue::new(&mut w.custom[0]).range(1.0..=100.0).speed(0.05), i18n)).accessible_name(t("batch-size-width"));
        ui.label(":");
        ui.add(crate::human::decimals(egui::DragValue::new(&mut w.custom[1]).range(1.0..=100.0).speed(0.05), i18n)).accessible_name(t("batch-size-height"));
    }
    let square = matches!(w.aspect, Aspect::Free | Aspect::Ratio(1, 1));
    let swap = ui.add_enabled(!square, icons::button(ui, Line::Swap)).on_hover_text(t("rc-swap")).on_disabled_hover_text(format!("{}\n{}", t("rc-swap"), t("rc-swap-off")));
    if swap.clicked() {
        w.swapped = !w.swapped;
    }
    if ui.button(t("rc-inside")).on_hover_text(t("rc-inside-hint")).clicked() {
        w.follow = Follow::Inside;
    }
    if ui.button(t("rc-whole")).on_hover_text(t("rc-whole-hint")).clicked() {
        w.follow = Follow::Whole;
    }
    (w.aspect, w.custom, w.swapped, w.follow) != before
}

/// Transparent or a colour where the crop goes past the image.
fn fill_controls(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
    ui.label(i18n.t("rc-empty"));
    let jpeg = w.format == Some(Format::Jpeg);
    let r = ui.radio_value(&mut w.transparent, true, i18n.t("rc-transparent"));
    if jpeg {
        r.on_hover_text(i18n.t("rc-jpeg-white"));
    }
    ui.radio_value(&mut w.transparent, false, i18n.t("rc-color"));
    ui.add_enabled_ui(!w.transparent, |ui| egui::color_picker::color_edit_button_srgba(ui, &mut w.color, egui::color_picker::Alpha::Opaque))
        .response
        .on_disabled_hover_text(i18n.t("rc-color-off"));
}

#[cfg(test)]
mod tests {
    use super::super::Tool;
    use super::*;
    use crate::edit::doc::Doc;

    /// The angle set from anywhere is kept between -180 and 180 as the slider has it, and the
    /// crop follows it (the largest with no empty corner, at first); the same angle again is no
    /// change. Shift + wheel went past 180 before.
    #[test]
    fn one_place_sets_the_angle() {
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Crop);
        let tex = egui::Context::default().load_texture("t", egui::ColorImage::filled([1, 1], egui::Color32::WHITE), Default::default());
        let image = std::sync::Arc::new(crate::encode::Original::with_meta(image::DynamicImage::ImageLuma8(image::GrayImage::new(64, 48)), &[]));
        w.original = Some(Ok((image, tex.into(), 0)));
        w.doc = Doc::new(64, 48, None);
        let whole = w.doc.crop;
        assert!(w.set_angle(10.0));
        assert_eq!(w.doc.angle, 10.0);
        assert!(w.doc.crop.w < whole.w && w.doc.crop.h < whole.h, "the crop made again: {:?}", w.doc.crop);
        assert!(!w.set_angle(10.0) && !w.set_angle(370.0));
        assert!(w.set_angle(180.1));
        assert!((w.doc.angle + 179.9).abs() < 1e-3, "{}", w.doc.angle);
        assert!(w.set_angle(-540.0) && w.doc.angle == -180.0);
        // The right end of the slider stays there.
        assert!(w.set_angle(180.0) && w.doc.angle == 180.0, "{}", w.doc.angle);
        assert!(w.set_angle(0.0));
        assert_eq!(w.doc.crop, whole);
    }

    /// MBN: the custom proportions with the language's decimal separator, shown and typed (in
    /// Italian a dot works too); before, "1.5" in Italian, and "2,5" typed was not taken.
    #[test]
    fn custom_proportions_in_the_language() {
        for (lang, sep, typed) in [("en", ".", "2.5"), ("it", ",", "2,5"), ("it", ",", "2.5")] {
            let i18n = I18n::new(lang);
            let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Crop);
            w.aspect = Aspect::Custom;
            w.custom = [1.5, 1.0];
            let shown = crate::human::type_in_first_field(
                |ui| {
                    crop_controls(ui, &mut w, &i18n);
                },
                typed,
            );
            let other = if sep == "." { "," } else { "." };
            assert!(shown.iter().any(|t| t.starts_with(&format!("1{sep}5"))), "{lang}: {shown:?}");
            assert!(!shown.iter().any(|t| t.starts_with(&format!("1{other}5"))), "{lang}: {shown:?}");
            assert_eq!(w.custom[0], 2.5, "{lang}: {typed} typed");
        }
    }
}
