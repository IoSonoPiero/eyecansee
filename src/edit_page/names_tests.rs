//! The controls the editor shows only for a tool, an object or a choice: each has a name for a
//! screen reader. The bars as they open are in `window_keys::round`.

use eframe::egui;

use super::{Tool, Window};
use crate::audit_family_1::{Harness, own_folder};
use crate::edit::doc::{Area, Back, Obj, Pixels, Pt, Shape, Style};
use crate::edit::geom::{self, Kind};
use crate::window_keys::{both_ways, controls_named};

fn editing(name: &str, tool: Tool) -> Harness {
    let mut h = Harness::new(&super::defects::white(name));
    super::defects::editor(&mut h, "a.png", tool);
    h
}

fn editor(h: &mut Harness) -> &mut Window {
    h.app.editor.as_mut().unwrap()
}

/// Every control of the editor's page as it is now has a name.
#[track_caller]
fn named(h: &mut Harness, what: &str) {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    controls_named(h, what, |l| l.order == egui::Order::Background, 10);
}

/// An object of `kind`, with every part its bar has controls for.
pub(super) fn object(w: &Window, kind: Kind) -> Obj {
    let (from, to, style) = (Pt::new(-60.0, -40.0), Pt::new(60.0, 40.0), w.style(kind));
    let area = Area { centre: Pt::new(0.0, 0.0), w: 40.0, h: 40.0, rot: 0.0 };
    match kind {
        Kind::Step => geom::step(from, 1, 0.0, style),
        Kind::Stamp => geom::stamp(from, 0.0, style),
        Kind::Patch => Obj { shape: Shape::Patch { area, pixels: Pixels::new(image::RgbaImage::new(2, 2)), mirrored: false }, style },
        Kind::Text => {
            let style = Style { outline: Some(([255, 255, 255], 0.08)), back: Some(Back::default()), ..style };
            let mut o = geom::drawn(kind, from, to, 0.0, style, false).unwrap();
            o.shape.text_mut().unwrap().push_str("Abc");
            o
        }
        _ => geom::drawn(kind, from, to, 0.0, style, false).unwrap(),
    }
}

/// The bar of every kind of object, selected, and of the filters; the text typed on the image.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_bar_of_every_object_has_its_names() {
    if own_folder("edit_page::names_tests::the_bar_of_every_object_has_its_names") {
        return;
    }
    let mut h = editing("names-objects", Tool::Select);
    use Kind::*;
    for kind in [Line, Arrow, Pen, Rect, Ellipse, Step, Bubble, Lens, Spotlight, Stamp, Highlight, Text, Cover, Patch] {
        let w = editor(&mut h);
        w.doc.objects = vec![object(w, kind)];
        w.selected = Some(0);
        named(&mut h, &format!("editor, {kind:?} selected"));
        // The list of the fonts has its own, not its hint; on Linux the font chosen comes after it.
        let font = h.app.i18n.t("edit-font");
        let is_font = |n: &String| n.strip_prefix(&font).is_some_and(|rest| rest.is_empty() || rest.starts_with(", "));
        assert_eq!(h.names().values().any(is_font), matches!(kind, Text | Bubble), "{kind:?}: the list of the fonts");
    }
    for filter in crate::edit::filter::Filter::ALL {
        let w = editor(&mut h);
        w.doc.objects.clear();
        w.add_filter(filter);
        named(&mut h, &format!("editor, the filter {filter:?}"));
    }
    let w = editor(&mut h);
    w.doc.objects = vec![object(w, Text)];
    (w.selected, w.editing, w.focus_text) = (Some(0), Some(0), true);
    named(&mut h, "editor, a text typed on the image");
    assert_eq!(editor(&mut h).editing, Some(0), "the typing ended");
}

/// Tab in the bar of an object and in Crop with proportions of one's own: their fields are in
/// the round.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_the_bars_with_their_fields() {
    if own_folder("edit_page::names_tests::tab_goes_through_the_bars_with_their_fields") {
        return;
    }
    let mut h = editing("names-step", Tool::Select);
    let w = editor(&mut h);
    w.doc.objects = vec![object(w, Kind::Step)];
    w.selected = Some(0);
    both_ways(&mut h, "editor, a step selected", 20);
    let mut h = editing("names-crop", Tool::Crop);
    editor(&mut h).aspect = super::Aspect::Custom;
    both_ways(&mut h, "editor, Crop with its own proportions", 12);
}
