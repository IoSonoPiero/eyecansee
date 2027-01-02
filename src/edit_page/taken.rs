//! Colours taken: the last ones the eyedroppers took, kept in the settings. One button after the
//! colours of the bar opens their list: the codes of each, to copy with a click, and a button for
//! each colour of the object, to use it there.

use eframe::egui::{self, containers::menu, vec2};

use super::Window;
use super::picked::Target;
use super::style_bar::{EDGE, paint_swatch};
use crate::edit::doc::Style;
use crate::edit::geom::Kind;
use crate::i18n::I18n;
use crate::icons::{self, Line};

/// How many are kept.
pub(crate) const MOST: usize = 10;

/// `colour` at the top of `list`, there once.
pub(super) fn push(list: &mut Vec<[u8; 3]>, colour: [u8; 3]) {
    list.retain(|c| *c != colour);
    list.insert(0, colour);
    list.truncate(MOST);
}

/// The button, with the last colour taken and an arrow; off when there is none.
pub(super) fn button(ui: &mut egui::Ui, w: &mut Window, style: &mut Style, kind: Kind, i18n: &I18n) {
    ui.separator();
    super::props::whole(ui, "edit-taken", |ui| {
        let last = w.taken.first().copied();
        if last.is_none() {
            ui.disable();
        }
        let swatch = egui::Atom::paint(vec2(18.0, 18.0), move |ui, args| match last {
            Some(c) => paint_swatch(ui.painter(), args.rect, c, EDGE),
            None => _ = ui.painter().rect_stroke(args.rect, 3.0, EDGE, egui::StrokeKind::Inside),
        });
        let button = egui::Button::new((swatch, icons::line(ui, Line::Down, 14.0))).min_size(icons::BUTTON);
        // Open while the codes are copied; its buttons with their frame, unlike the items of a menu.
        let config = menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).style(egui::style::StyleModifier::default());
        let (r, _) = menu::MenuButton::from_button(button).config(config).ui(ui, |ui| list(ui, w, style, kind, i18n));
        let name = i18n.t("edit-taken");
        r.accessible_name(&name).on_hover_text(name).on_disabled_hover_text(i18n.t("edit-taken-none"));
    });
}

/// What the button of `target` does, by its Fluent id.
fn use_name(kind: Kind, target: Target) -> &'static str {
    match target {
        Target::Letters => "edit-use-letters",
        Target::Line if kind == Kind::Text => "edit-use-letters",
        Target::Line => "edit-use-border",
        Target::Fill => "edit-use-fill",
        Target::Outline => "edit-use-outline",
        Target::Back => "edit-use-back",
    }
}

fn list(ui: &mut egui::Ui, w: &mut Window, style: &mut Style, kind: Kind, i18n: &I18n) {
    ui.horizontal(|ui| {
        ui.strong(i18n.t("edit-taken"));
        ui.weak(i18n.t("edit-taken-hint"));
    });
    let targets = Target::all(kind, style);
    let (mut copied, mut used) = (None, None);
    let grid = egui::Grid::new("edit-taken-list").min_col_width(0.0).spacing([8.0, 4.0]).show(ui, |ui| {
        for &colour in &w.taken {
            let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
            paint_swatch(ui.painter(), rect, colour, EDGE);
            for code in crate::eyedropper::codes(colour).lines() {
                let name = i18n.t_args("edit-taken-copy", &[("value", code)]);
                if ui.add(egui::Button::new(code).frame_when_inactive(false)).accessible_name(&name).on_hover_text(name).clicked() {
                    copied = Some(code.to_string());
                }
            }
            ui.horizontal(|ui| {
                for &target in &targets {
                    let (label, name) = match target.label(kind, i18n).filter(|_| targets.len() > 1) {
                        Some(label) => (label, i18n.t(use_name(kind, target))),
                        None => (i18n.t("edit-use"), i18n.t("edit-use")),
                    };
                    // The eyes have the colour beside it; a screen reader is told which it is.
                    let said = format!("{name}, {}", crate::eyedropper::codes(colour).lines().next().unwrap_or_default());
                    if ui.button(label).accessible_name(said).on_hover_text(name).clicked() {
                        used = Some((target, colour));
                    }
                }
            });
            ui.end_row();
        }
    });
    let end = vec2(grid.response.rect.width(), icons::BUTTON.y);
    let clear = ui.allocate_ui_with_layout(end, egui::Layout::right_to_left(egui::Align::Center), |ui| ui.button(i18n.t("edit-taken-clear")).clicked()).inner;
    if let Some(text) = copied {
        w.note = Some((i18n.t_args("edit-taken-copied", &[("value", &text)]), ui.input(|i| i.time) + 8.0));
        ui.ctx().copy_text(text);
    }
    if let Some((target, colour)) = used {
        target.set(style, colour);
    }
    if clear {
        w.taken.clear();
    }
    if clear || used.is_some() {
        ui.close();
    }
}
