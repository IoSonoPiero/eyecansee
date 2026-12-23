//! How the editor's top bar is laid out: Undo, Redo and the options of the tool on the left,
//! wrapped in the room the right part leaves; Copy, Close and Save copy on the right, at the end of
//! the first row (`split`), their width summed from the parts they are drawn with (the square
//! buttons, the spacing of the style, the label of the main save button measured in the bar's
//! font). Until the tools went into their column (#423) the bar held them too, and its rows were
//! counted here: an estimate had put it on two rows where one was enough (issue #114), and Copy,
//! Close and Save copy alone on a third row (Windows at 110 %, a 900 px window).

use eframe::egui::{self, Color32};

use crate::icons;

/// Side of the icon of the arrow next to Save copy, with Save as… and Overwrite in its menu.
pub(crate) const ARROW_ICON: f32 = 16.0;
/// Least width of that arrow.
pub(crate) const ARROW_MIN: f32 = 24.0;
/// Room between the arrow, Save copy and Close: they stay together.
pub(crate) const SAVE_GAP: f32 = 1.0;
/// Width of a separator of the bar.
pub(crate) const SEPARATOR: f32 = 6.0;

/// The widths the top bar is made of, in points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BarParts {
    /// A square icon button: a tool, a turn, Undo, Close, Copy.
    button: f32,
    /// The arrow of Save copy's menu.
    arrow: f32,
    /// The main save button, with the label it has now.
    save: f32,
    /// The room after an item.
    spacing: f32,
    /// The spinner while a copy is being made, with its room; 0 when there is none.
    spinner: f32,
}

impl BarParts {
    /// From the style (button padding, item spacing, height of a control), the width of the main
    /// save button's label and whether the spinner of Copy is shown. A button is as wide as its
    /// icon or label with the padding on both sides, and at least its least width.
    pub(crate) fn new(padding: f32, spacing: f32, control: f32, label: f32, copying: bool) -> Self {
        Self {
            button: icons::BUTTON.x.max(icons::ICON + 2.0 * padding),
            arrow: ARROW_MIN.max(ARROW_ICON + 2.0 * padding),
            save: label + 2.0 * padding,
            spacing,
            spinner: if copying { control + spacing } else { 0.0 },
        }
    }

    /// Measured in `ui`: its style, and `label` laid out in the font of the buttons.
    pub(crate) fn measure(ui: &egui::Ui, label: String, copying: bool) -> Self {
        let s = ui.spacing();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let label = ui.painter().layout_no_wrap(label, font, Color32::WHITE).size().x;
        Self::new(s.button_padding.x, s.item_spacing.x, s.interact_size.y, label, copying)
    }
}

/// The width of the right part, drawn right to left: the arrow and Save copy, Close, the spinner
/// while copying, Copy (`App::right_row`).
pub(crate) fn group_width(p: BarParts) -> f32 {
    save_width(p) + p.spacing + p.spinner + p.button
}

/// The width of its end alone: Close, Save copy and the arrow.
pub(crate) fn save_width(p: BarParts) -> f32 {
    p.arrow + SAVE_GAP + p.save + SAVE_GAP + p.button
}

/// Room kept between the left part and the right one.
const GAP: f32 = 16.0;

/// The bar in `ui`: `left` (Undo, Redo, the options of the tool) laid out left to right in what the
/// right part leaves, wrapped onto more rows when it does not fit; `right` (`width` wide, as `group_width`)
/// drawn right to left at the right end of the first row, whatever the rows of the left part. Both
/// get `state`; what `right` gives is given back.
pub(crate) fn split<S, R>(ui: &mut egui::Ui, width: f32, state: &mut S, left: impl FnOnce(&mut egui::Ui, &mut S), right: impl FnOnce(&mut egui::Ui, &mut S) -> R) -> R {
    ui.horizontal_top(|ui| {
        let room = (ui.available_width() - width - GAP).max(0.0);
        let wrapped = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
        ui.allocate_ui_with_layout(egui::vec2(room, icons::BUTTON.y), wrapped, |ui| left(ui, state));
        let rest = egui::vec2(ui.available_width(), icons::BUTTON.y);
        ui.allocate_ui_with_layout(rest, egui::Layout::right_to_left(egui::Align::Center), |ui| right(ui, state)).inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::I18n;

    /// egui's default style: padding and spacing 8, controls 20 high.
    fn default_parts(label: f32, copying: bool) -> BarParts {
        BarParts::new(8.0, 8.0, 20.0, label, copying)
    }

    /// The right part, part by part: the arrow 32 wide, Save copy, Close and Copy 34 (18 + 8 +
    /// 8); with the spinner while copying its 20 points and the room after it.
    #[test]
    fn width_part_by_part() {
        let right = 32.0 + 1.0 + (60.0 + 16.0) + 1.0 + 34.0 + 8.0 + 34.0;
        assert_eq!(group_width(default_parts(60.0, false)), right);
        assert_eq!(group_width(default_parts(60.0, true)), right + 28.0);
    }

    /// Through egui with the app's fonts, a stand-in as wide as the right part for every label the
    /// main save button can have in every language (Overwrite the original… as the bar shows it,
    /// Overwrite…), and on the left Undo, Redo and the options of the arrow, the tool with most of
    /// them, or a long row of buttons: the right part always at the right end of the first row,
    /// inside the window, the left part never under it; the arrow's options on one row in a 1600 px
    /// window, the long row on more rows in a narrow one.
    #[test]
    fn real_window() {
        use super::super::{Tool, Window};
        use crate::edit::geom::Kind;
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let labels = ["edit-save-copy", "edit-update-copy", "menu-save-copy", super::super::tools::bar_label("edit-overwrite")];
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Draw(Kind::Arrow));
        w.doc = crate::edit::doc::Doc::new(640, 480, None);
        let mut checked = 0;
        for (ppp, px) in [(1.0, 1600.0), (1.0, 1200.0), (1.0, 900.0), (1.1, 900.0), (1.0, 700.0), (1.1, 700.0)] {
            ctx.set_pixels_per_point(ppp);
            let width = px / ppp;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.0))), ..Default::default() };
            for (lang, _) in crate::i18n::languages() {
                let i18n = I18n::new(lang);
                for id in labels {
                    for long in [false, true] {
                        let (mut bar, mut group, mut left) = (egui::Rect::NOTHING, egui::Rect::NOTHING, Vec::new());
                        // The fonts are ready from the second pass.
                        for _ in 0..3 {
                            // Debug builds check that the texture changes were taken: nobody draws them here.
                            ctx.run_ui(input.clone(), |ui| {
                                egui::Panel::top("edit-tools").show(ui, |ui| {
                                    let p = BarParts::measure(ui, i18n.t(id), false);
                                    let mut rects = Vec::new();
                                    let mut drawn = |ui: &mut egui::Ui, rects: &mut Vec<egui::Rect>| {
                                        if long {
                                            for _ in 0..40 {
                                                rects.push(ui.add(icons::button(ui, icons::Line::Pen)).rect);
                                            }
                                        } else {
                                            super::super::style_bar::style_bar(ui, &mut w, &i18n);
                                        }
                                        rects.push(ui.min_rect());
                                    };
                                    group = split(ui, group_width(p), &mut rects, |ui, rects| drawn(ui, rects), |ui, _| ui.allocate_exact_size(egui::vec2(group_width(p), icons::BUTTON.y), egui::Sense::hover()).0);
                                    left = rects;
                                    bar = ui.min_rect();
                                });
                            })
                            .textures_delta
                            .clear();
                        }
                        let what = format!("{px} px at {ppp}, {lang} {id}, long {long}");
                        assert!(group.right() <= width + 0.5 && group.left() >= 0.0, "{what}: {group:?}");
                        assert!((group.top() - bar.top()).abs() < 0.5 || (group.center().y - (bar.top() + icons::BUTTON.y / 2.0)).abs() < 0.5, "{what}: the right part on the first row, {group:?} in {bar:?}");
                        assert!(left.iter().all(|r| r.right() <= group.left()), "{what}: the left part under the right one");
                        let one_row = bar.height() < 2.0 * icons::BUTTON.y;
                        if px >= 1600.0 {
                            assert!(one_row || long, "{what}: {bar:?}");
                        }
                        if long && px <= 900.0 {
                            assert!(!one_row, "{what}: 40 buttons on one row");
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked >= 6 * 2 * labels.len() * 2);
    }
}
