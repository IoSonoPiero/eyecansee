//! The controls of the properties bar for the kinds of object with more than colour, width and
//! opacity: the bubble's shape and letters, the lens's shape and zoom, the stamp's icon, the
//! outline and the box of a text. And how a label with its slider or colours stays whole on the bar.

use eframe::egui;

use super::Window;
use super::picked::{Target, row};
use crate::edit::doc::{Back, Stamp, Style};
use crate::edit::geom::Kind;
use crate::i18n::I18n;
use crate::icons::{self, Line};

/// What `add` draws on a wrapped bar kept together on one row (a label with its slider, or with its
/// colours): a group of its own is not moved by the row to the next line, so at the end of a narrow
/// row it was cut at the right edge ("Opacity 100 %" of a text in a 900 px window). The group goes
/// to the next row when the width it had in the last pass does not fit; measured for the first time,
/// the pass is drawn again, so it is never shown cut. `salt`: which group of the bar it is.
pub(super) fn whole<R>(ui: &mut egui::Ui, salt: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let id = ui.scope_id().with(("bar-slider", salt));
    let last = ui.data(|d| d.get_temp::<f32>(id));
    let row_start = ui.cursor().min.x <= ui.max_rect().min.x + 0.5;
    if let Some(width) = last
        && !row_start
        && ui.available_size_before_wrap().x < width
    {
        ui.end_row();
    }
    // As tall as the buttons from the start: `horizontal` starts lower and grows down, out of line.
    let size = egui::vec2(ui.available_size_before_wrap().x, icons::BUTTON.y);
    let r = ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), add);
    let width = r.response.rect.width();
    ui.data_mut(|d| d.insert_temp(id, width));
    if last.is_none() {
        ui.ctx().request_discard("a group of the bar measured");
    }
    r.inner
}

/// A label and its slider, `whole`; `salt`: which slider of the bar it is; `label` may be empty.
/// With its `marks` under the rail (`ticked`).
pub(super) fn slider(ui: &mut egui::Ui, salt: &str, label: String, slider: egui::Slider, marks: &crate::ticked::Marks) -> egui::Response {
    whole(ui, salt, |ui| {
        let label = (!label.is_empty()).then(|| ui.label(label));
        // Clamped only when the user changes it: by default egui rounds and clamps the value
        // each time it is drawn, so a width or angle with a fraction changed by itself.
        let r = crate::ticked::add(ui, slider.clamping(egui::SliderClamping::Edits), marks);
        // Its name for a screen reader too, on the rail and on the number.
        match label {
            Some(label) => r.labelled_by(label.id),
            None => r,
        }
    })
}

/// A lens: round or square, how many times it magnifies.
pub(super) fn lens(ui: &mut egui::Ui, style: &mut Style, i18n: &I18n) {
    ui.separator();
    round_or_square(ui, style, i18n);
    ui.separator();
    ui.label(i18n.t("edit-zoom"));
    for zoom in [2, 3, 4] {
        if ui.add(egui::Button::new(i18n.t_args("edit-lens-times", &[("zoom", &zoom.to_string())])).selected(style.zoom == zoom)).clicked() {
            style.zoom = zoom;
        }
    }
    ui.separator();
    if ui.add(egui::Button::new(i18n.t("edit-lens-objects")).selected(style.with_objects)).on_hover_text(i18n.t("edit-lens-objects-hint")).clicked() {
        style.with_objects = !style.with_objects;
    }
}

/// A text: a line round its letters and a box behind them, each turned on by its button, with
/// its colour and sizes; in pixels of the image, kept as fractions of the letters' height
/// (`style.width` for a text), so they grow with them. Written back only when a slider is moved:
/// `frac * size / size` is not always `frac` in f32, and each Undo made a step of its own (219
/// with the outline, audit 5.7).
pub(super) fn text_look(ui: &mut egui::Ui, w: &mut Window, style: &mut Style, i18n: &I18n) {
    let size = style.width.max(1.0);
    let px = |ui: &mut egui::Ui, (salt, label): (&str, &str), frac: &mut f32, lo: f32, hi: f32| {
        let mut v = *frac * size;
        let range = lo..=hi.max(lo + 1.0);
        if slider(ui, salt, i18n.t(label), egui::Slider::new(&mut v, range.clone()).integer().suffix(crate::human::suffix(i18n, "unit-px")), &crate::ticked::Marks::whole(&range)).changed() {
            *frac = v / size;
        }
    };
    ui.separator();
    if ui.add(egui::Button::new(i18n.t("edit-outline")).selected(style.outline.is_some())).on_hover_text(i18n.t("edit-outline-hint")).clicked() {
        style.outline = if style.outline.is_some() { None } else { Some(([255, 255, 255], 0.08)) };
    }
    if style.outline.is_some() {
        row(ui, w, style, (Kind::Text, Target::Outline), i18n);
    }
    if let Some((_, width)) = &mut style.outline {
        px(ui, ("edit-outline", "edit-width"), width, 1.0, size / 3.0);
    }
    ui.separator();
    if ui.add(egui::Button::new(i18n.t("edit-text-back")).selected(style.back.is_some())).on_hover_text(i18n.t("edit-text-back-hint")).clicked() {
        style.back = if style.back.is_some() { None } else { Some(Back::default()) };
    }
    if style.back.is_some() {
        row(ui, w, style, (Kind::Text, Target::Back), i18n);
    }
    if let Some(back) = &mut style.back {
        let mut pct = back.opacity * 100.0;
        if slider(ui, "edit-text-back", i18n.t("edit-opacity"), egui::Slider::new(&mut pct, 5.0..=100.0).integer().suffix(crate::human::suffix(i18n, "unit-percent")), &crate::ticked::Marks::whole(&(5.0..=100.0))).changed() {
            back.opacity = pct / 100.0;
        }
        px(ui, ("edit-margin", "edit-margin"), &mut back.margin, 0.0, size);
        px(ui, ("edit-corners", "edit-corners"), &mut back.radius, 0.0, size);
    }
}

/// The icon of a stamp: the first ones on the bar, the others in a grid behind "…" (shown
/// selected when the stamp in use is one of them).
pub(super) fn stamp(ui: &mut egui::Ui, style: &mut Style, i18n: &I18n) {
    ui.separator();
    let (shown, more) = Stamp::ALL.split_at(Stamp::SHOWN);
    for &stamp in shown {
        if ui.add(icons::toggle(ui, style.stamp == stamp, Line::Mark(stamp))).on_hover_text(i18n.t(stamp.label())).clicked() {
            style.stamp = stamp;
        }
    }
    let button = icons::toggle(ui, more.contains(&style.stamp), if more.contains(&style.stamp) { Line::Mark(style.stamp) } else { Line::More });
    let (r, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        egui::Grid::new("edit-stamps").spacing([4.0, 4.0]).show(ui, |ui| {
            for (n, &stamp) in more.iter().enumerate() {
                if ui.add(icons::toggle(ui, style.stamp == stamp, Line::Mark(stamp))).on_hover_text(i18n.t(stamp.label())).clicked() {
                    style.stamp = stamp;
                    ui.close();
                }
                if n % 10 == 9 {
                    ui.end_row();
                }
            }
        });
    });
    r.on_hover_text(i18n.t("edit-stamp-more"));
}

/// Round or square (a lens, a spotlight).
pub(super) fn round_or_square(ui: &mut egui::Ui, style: &mut Style, i18n: &I18n) {
    for (round, icon, id) in [(true, Line::Circle, "edit-round"), (false, Line::Rect, "edit-square")] {
        if ui.add(icons::toggle(ui, style.round == round, icon)).on_hover_text(i18n.t(id)).clicked() {
            style.round = round;
        }
    }
}

/// A bubble: rounded or oval, the colour and size of its letters.
pub(super) fn bubble(ui: &mut egui::Ui, w: &mut Window, style: &mut Style, i18n: &I18n) {
    ui.separator();
    use crate::edit::bubble::Balloon;
    for (balloon, id) in Balloon::ALL.into_iter().zip(["edit-bubble-rounded", "edit-bubble-oval", "edit-bubble-square", "edit-bubble-cloud", "edit-bubble-shout"]) {
        if ui.add(icons::toggle(ui, style.balloon == balloon, Line::Balloon(balloon))).on_hover_text(i18n.t(id)).clicked() {
            style.balloon = balloon;
        }
    }
    ui.separator();
    let letters = row(ui, w, style, (Kind::Bubble, Target::Letters), i18n);
    let range = 4.0..=(w.long() / 4.0).max(100.0);
    let r = slider(ui, "edit-letters", String::new(), egui::Slider::new(&mut style.letters, range.clone()).integer().suffix(crate::human::suffix(i18n, "unit-px")), &crate::ticked::Marks::whole(&range));
    if let Some(letters) = letters {
        r.labelled_by(letters.id);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    /// A value with a fraction (a width from the remembered styles, an angle on a straightened
    /// image) stays as it is when its whole-number slider is drawn: rounded and written back, the
    /// object changed by itself and each Undo made a step of its own (the pasted piece, 2026-11-14).
    #[test]
    fn drawing_keeps_a_fraction() {
        let ctx = egui::Context::default();
        let mut v = 2.37_f32;
        for _ in 0..3 {
            ctx.run_ui(Default::default(), |ui| {
                super::slider(ui, "t", String::new(), egui::Slider::new(&mut v, 0.0..=10.0).integer(), &crate::ticked::Marks::whole(&(0.0..=10.0)));
            })
            .textures_delta
            .clear();
        }
        assert_eq!(v, 2.37);
    }

    /// The outline and the box of a text are fractions of its size, shown in pixels: drawn as
    /// they are, never written back. At size 219 an outline of 0.08 came back one bit off at each
    /// frame (so did the margin 0.3 at 111), and each Undo made a step of its own (audit 5.7).
    #[test]
    fn text_look_keeps_its_fractions() {
        use crate::edit::doc::{Back, Style};
        let i18n = crate::i18n::I18n::new("en");
        let ctx = egui::Context::default();
        for (size, outline, margin, opacity) in [(219.0, 0.08, 0.3, 0.8), (111.0, 0.08, 0.3, 0.07), (27.0, 0.08, 0.3, 0.8), (217.0, 0.11, 0.3, 0.55)] {
            let back = Back { margin, radius: 0.25, opacity, ..Back::default() };
            let mut style = Style { width: size, outline: Some(([255, 255, 255], outline)), back: Some(back), ..Style::default() };
            let before = style;
            let mut w = super::Window::new("p/a.png".into(), Default::default(), super::super::Tool::Draw(super::Kind::Text));
            for _ in 0..3 {
                ctx.run_ui(Default::default(), |ui| super::text_look(ui, &mut w, &mut style, &i18n)).textures_delta.clear();
            }
            assert_eq!(style, before, "size {size}");
        }
    }
}
