//! An eyedropper for each colour of the properties bar, beside it, and where a colour taken goes:
//! to the colour its eyedropper is beside (it was always the border's, or the only colour), of the
//! object it was asked for. One place for the colours taken on the image (`pick`) and on the
//! screen (`App::on_edit_picked`), whose answer may come once that object is no longer there.

use eframe::egui;

use super::style_bar::{boxed, coloured, colours, pick_sizes};
use super::{Tool, Window};
use crate::edit::doc::{Shape, Style};
use crate::edit::geom::Kind;
use crate::i18n::I18n;
use crate::icons::{self, Line};

/// A colour of a style, each with its row in the bar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    /// The border, or the only colour: that of I and of Alt + click.
    Line,
    Fill,
    /// The letters of a bubble.
    Letters,
    /// The line round the letters of a text, and the box behind them.
    Outline,
    Back,
}

impl Target {
    /// The colours an object of `kind` with this style has, in the order of the bar. The fill also
    /// when there is none: a colour turns it on.
    pub(super) fn all(kind: Kind, style: &Style) -> Vec<Target> {
        let text = kind == Kind::Text;
        let has = [
            (coloured(kind), Target::Line),
            (boxed(kind), Target::Fill),
            (kind == Kind::Bubble, Target::Letters),
            (text && style.outline.is_some(), Target::Outline),
            (text && style.back.is_some(), Target::Back),
        ];
        has.into_iter().filter(|t| t.0).map(|t| t.1).collect()
    }

    /// Its colour now; `None`: no fill.
    pub(super) fn get(self, style: &Style) -> Option<[u8; 3]> {
        match self {
            Target::Line => Some(style.color),
            Target::Fill => style.fill,
            Target::Letters => Some(style.ink),
            Target::Outline => style.outline.map(|o| o.0),
            Target::Back => style.back.map(|b| b.color),
        }
    }

    pub(super) fn set(self, style: &mut Style, colour: [u8; 3]) {
        match self {
            Target::Line => style.color = colour,
            Target::Fill => style.fill = Some(colour),
            Target::Letters => style.ink = colour,
            Target::Outline => style.outline.iter_mut().for_each(|o| o.0 = colour),
            Target::Back => style.back.iter_mut().for_each(|b| b.color = colour),
        }
    }

    /// Fluent ids: what it is called in an object of `kind`, `None` for an only colour; the name of
    /// its eyedropper.
    fn names(self, kind: Kind) -> (Option<&'static str>, &'static str) {
        match self {
            Target::Line if boxed(kind) => (Some("edit-border"), "edit-pick-border"),
            Target::Letters => (Some("edit-letters"), "edit-pick-letters"),
            Target::Line if kind == Kind::Text => (Some("edit-letters"), "edit-pick-letters"),
            Target::Line => (None, "edit-pick-name"),
            Target::Fill => (Some("edit-fill"), "edit-pick-fill"),
            Target::Outline => (Some("edit-outline"), "edit-pick-outline"),
            Target::Back => (Some("edit-text-back"), "edit-pick-back"),
        }
    }

    /// What it is called, without the colon of its label on the bar.
    pub(super) fn label(self, kind: Kind, i18n: &I18n) -> Option<String> {
        self.names(kind).0.map(|id| i18n.t(id).trim_end_matches(':').to_string())
    }
}

/// Where a colour being taken goes: to `target` of the object with this shape, or of the next one
/// drawn of that kind (`None`).
pub(super) struct Aim {
    shape: Option<Shape>,
    kind: Kind,
    target: Target,
}

/// A colour of the bar: its label if it has one on the bar, the swatches, any other colour, its
/// eyedropper, all on one row, and while that one is on the sizes it takes. The label is given back.
pub(super) fn row(ui: &mut egui::Ui, w: &mut Window, style: &mut Style, (kind, target): (Kind, Target), i18n: &I18n) -> Option<egui::Response> {
    let (name, pick) = target.names(kind);
    let label = super::props::whole(ui, pick, |ui| {
        // The swatches in the middle of the eyedropper, taller than them.
        ui.set_min_height(icons::BUTTON.y);
        // A text's rows are named by the buttons before them, its letters by nothing.
        let label = name.filter(|_| kind != Kind::Text).map(|id| ui.label(i18n.t(id)));
        colours(ui, style, (kind, target), i18n);
        eyedropper(ui, w, target, &i18n.t(pick), i18n);
        label
    });
    if w.picking == Some(target) {
        pick_sizes(ui, w, i18n);
    }
    label
}

/// The eyedropper of `target`, called `name`. Its button takes the colour anywhere on the screen
/// where the system allows it, with the desktop's picker (Linux: user, 2026-11-06, it shows no
/// codes), elsewhere with a click on the image, as the I key everywhere (what is drawn on it too,
/// with a live box of the colour). The keys are of the first colour.
fn eyedropper(ui: &mut egui::Ui, w: &mut Window, target: Target, name: &str, i18n: &I18n) {
    let (id, key) = match (crate::eyedropper::on_screen(), target) {
        (true, Target::Line) => ("edit-pick", Some("key-pick-screen")),
        (true, _) => ("edit-pick-other", None),
        (false, Target::Line) => ("edit-pick-image", Some("key-pick")),
        (false, _) => ("edit-pick-image", None),
    };
    let mut hint = i18n.t_args(id, &[("name", name)]);
    if let Some(key) = key {
        hint = format!("{hint} ({})", i18n.t(key));
    }
    let on = w.picking == Some(target) || w.screen_picking.as_ref().is_some_and(|a| a.target == target);
    let r = ui.add_enabled(w.screen_picking.is_none(), icons::toggle(ui, on, Line::Pipette)).accessible_name(name).on_hover_text(&hint);
    if r.on_disabled_hover_text(format!("{hint}\n{}", i18n.t("edit-pick-screen-busy"))).clicked() {
        w.ask_pick = Some((true, target));
    }
}

impl Window {
    /// The button or the key of an eyedropper, pressed: on or off on the image, or the colour it is
    /// for when the desktop's picker is asked for. One at a time.
    pub(super) fn pick_asked(&mut self) -> Option<Target> {
        let (whole, target) = self.ask_pick.take().filter(|_| self.screen_picking.is_none())?;
        if whole && crate::eyedropper::on_screen() {
            self.picking = None;
            return Some(target);
        }
        self.picking = (self.picking != Some(target)).then_some(target);
        None
    }

    /// Where a colour taken now for `target` goes: to the object selected, or to the next one of
    /// the tool; `None` with neither.
    pub(super) fn aim(&self, target: Target) -> Option<Aim> {
        let object = self.selected.and_then(|i| self.doc.objects.get(i));
        let kind = match (object, self.tool) {
            (Some(o), _) => Kind::of(o),
            (None, Tool::Draw(kind)) => kind,
            _ => return None,
        };
        Some(Aim { shape: object.map(|o| o.shape.clone()), kind, target })
    }

    /// A colour taken: to where it was asked for, its hex code on the clipboard, its codes in the
    /// status bar.
    pub(super) fn take_colour(&mut self, ctx: &egui::Context, colour: [u8; 3], aim: Option<Aim>) {
        if let Some(aim) = aim {
            self.give(&aim, colour);
        }
        self.just_picked = Some(colour);
        copy_hex(ctx, colour);
    }

    /// `colour` to where `aim` says; nowhere when that object is gone, or has no such colour any more.
    fn give(&mut self, aim: &Aim, colour: [u8; 3]) {
        let Some(shape) = &aim.shape else {
            let mut style = self.style(aim.kind);
            if Target::all(aim.kind, &style).contains(&aim.target) {
                aim.target.set(&mut style, colour);
                self.remember(aim.kind, style);
            }
            return;
        };
        let objects = &mut self.doc.objects;
        // The one selected first: two can be one over the other, the same.
        let selected = self.selected.filter(|&i| objects.get(i).is_some_and(|o| o.shape == *shape));
        if let Some(i) = selected.or_else(|| objects.iter().position(|o| o.shape == *shape))
            && Target::all(aim.kind, &objects[i].style).contains(&aim.target)
        {
            aim.target.set(&mut objects[i].style, colour);
        }
    }
}

/// The hex code of `colour` on the clipboard.
pub(super) fn copy_hex(ctx: &egui::Context, [r, g, b]: [u8; 3]) {
    ctx.copy_text(format!("#{r:02X}{g:02X}{b:02X}"));
}
