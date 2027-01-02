//! The eyedroppers of the properties bar, one for each colour (`picked`): where the colour taken
//! goes, the mark of the colour in use, the rows of the bar. The desktop's picker is never opened
//! here: its answer is sent as it would come. Colours made up.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, vec2};

use super::defects::{MIDDLE, white};
use super::names_tests::object;
use super::picked::Target;
use super::style_bar::{RING, style_bar};
use super::{Tool, Window, bar_fit};
use crate::audit_family_1::{Harness, own_folder};
use crate::edit::doc::{Doc, Style};
use crate::edit::geom::Kind;
use crate::i18n::I18n;
use crate::loader::Msg;

/// The colour of `white`'s picture, and one the desktop's picker would give.
const IMAGE: [u8; 3] = [250, 250, 250];
const SCREEN: [u8; 3] = [26, 43, 60];

/// Every kind with more than one colour, and one with a single one, each with its colours.
const COLOURED: [(Kind, &[Target]); 5] = [
    (Kind::Arrow, &[Target::Line]),
    (Kind::Rect, &[Target::Line, Target::Fill]),
    (Kind::Ellipse, &[Target::Line, Target::Fill]),
    (Kind::Bubble, &[Target::Line, Target::Fill, Target::Letters]),
    (Kind::Text, &[Target::Line, Target::Outline, Target::Back]),
];

fn open(name: &str) -> Harness {
    let mut h = Harness::new(&white(name));
    super::defects::editor(&mut h, "a.png", Tool::Select);
    h
}

fn editor(h: &mut Harness) -> &mut Window {
    h.app.editor.as_mut().unwrap()
}

/// One object of `kind`, selected; its style.
fn selected(h: &mut Harness, kind: Kind) -> Style {
    let w = editor(h);
    w.choose(Tool::Select);
    w.doc.objects = vec![object(w, kind)];
    w.selected = Some(0);
    (0..3).for_each(|_| h.frame(Vec::new()));
    editor(h).doc.objects[0].style
}

/// A click on the picture, away from the object, with `modifiers`.
fn click(h: &mut Harness, modifiers: Modifiers) {
    let pos = MIDDLE + vec2(220.0, 130.0);
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
    for e in [Event::PointerMoved(pos), button(true), button(false)] {
        h.frame(vec![e]);
    }
    h.frame(Vec::new());
}

fn with(style: Style, target: Target, colour: [u8; 3]) -> Style {
    let mut style = style;
    target.set(&mut style, colour);
    style
}

/// The defect of 1/1/2027: whatever was wanted, the colour taken went to the border. It goes to the
/// colour its eyedropper is beside and to no other, a fill that was not there is turned on, and
/// Undo takes it back in one step; the same with nothing selected, for the next object.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_colour_goes_where_its_eyedropper_is() {
    if own_folder("edit_page::picked_tests::the_colour_goes_where_its_eyedropper_is") {
        return;
    }
    let mut h = open("pick-target");
    for (kind, targets) in COLOURED {
        for &target in targets {
            let before = selected(&mut h, kind);
            assert_eq!(Target::all(kind, &before), targets, "{kind:?}");
            editor(&mut h).picking = Some(target);
            click(&mut h, Modifiers::NONE);
            let w = editor(&mut h);
            assert_eq!(w.doc.objects[0].style, with(before, target, IMAGE), "{kind:?}, {target:?}");
            assert_eq!(w.picking, None, "{kind:?}, {target:?}: still on");
            w.undo();
            assert_eq!(w.doc.objects[0].style, before, "{kind:?}, {target:?}: undone");
        }
    }
    for target in [Target::Line, Target::Fill] {
        let w = editor(&mut h);
        w.doc.objects.clear();
        w.choose(Tool::Draw(Kind::Rect));
        w.styles.clear();
        let before = w.style(Kind::Rect);
        w.picking = Some(target);
        click(&mut h, Modifiers::NONE);
        assert_eq!(editor(&mut h).style(Kind::Rect), with(before, target, IMAGE), "the next rectangle, {target:?}");
    }
}

/// I and Alt + click are of the first colour, as before, also with the eyedropper of the fill on.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_keys_are_of_the_first_colour() {
    if own_folder("edit_page::picked_tests::the_keys_are_of_the_first_colour") {
        return;
    }
    let mut h = open("pick-keys");
    selected(&mut h, Kind::Rect);
    for on in [Some(Target::Line), None, Some(Target::Line)] {
        h.key(Key::I);
        h.frame(Vec::new());
        assert_eq!(editor(&mut h).picking, on, "I");
    }
    editor(&mut h).picking = Some(Target::Fill);
    h.key(Key::I);
    h.frame(Vec::new());
    assert_eq!(editor(&mut h).picking, Some(Target::Line), "I with the eyedropper of the fill on");
    let w = editor(&mut h);
    w.choose(Tool::Draw(Kind::Bubble));
    (w.picking, w.doc.objects) = (None, Vec::new());
    let before = w.style(Kind::Bubble);
    click(&mut h, Modifiers::ALT);
    let w = editor(&mut h);
    assert_eq!((w.style(Kind::Bubble), w.tool, w.doc.objects.len()), (with(before, Target::Line, IMAGE), Tool::Draw(Kind::Bubble), 0), "Alt + click");
}

/// The desktop's picker answers later: the colour goes to the object it was asked for, selected or
/// not; to none when that object, its colour or its page is gone, and never to another.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_late_answer_goes_to_its_object_or_nowhere() {
    if own_folder("edit_page::picked_tests::a_late_answer_goes_to_its_object_or_nowhere") {
        return;
    }
    let mut h = open("pick-late");
    type Meanwhile = fn(&mut Window);
    let cases: [(&str, Kind, Target, Meanwhile, bool); 4] = [
        ("still there", Kind::Rect, Target::Fill, |_| {}, true),
        ("not selected any more", Kind::Rect, Target::Fill, |w| w.selected = None, true),
        ("another in its place", Kind::Rect, Target::Fill, |w| w.doc.objects[0] = object(w, Kind::Ellipse), false),
        ("its outline taken off", Kind::Text, Target::Outline, |w| w.doc.objects[0].style.outline = None, false),
    ];
    for (what, kind, target, meanwhile, goes) in cases {
        selected(&mut h, kind);
        let w = editor(&mut h);
        w.screen_picking = w.aim(target);
        meanwhile(w);
        let (before, asked) = (w.doc.objects[0].style, w.asked);
        h.app.tx.send(Msg::EditPicked(asked, Ok(SCREEN))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.copied.as_deref(), Some("#1A2B3C"), "{what}: the code");
        let w = editor(&mut h);
        assert!(w.screen_picking.is_none(), "{what}: still waiting");
        assert_eq!(w.doc.objects[0].style, if goes { with(before, target, SCREEN) } else { before }, "{what}");
    }
    // Another page, which waits for a colour of its own: the first answer is not it.
    let before = selected(&mut h, Kind::Rect);
    let w = editor(&mut h);
    w.screen_picking = w.aim(Target::Line);
    let asked = w.asked;
    h.app.tx.send(Msg::EditPicked(asked - 1, Ok(SCREEN))).unwrap();
    h.frame(Vec::new());
    let w = editor(&mut h);
    assert!(w.screen_picking.is_some() && w.doc.objects[0].style == before, "the answer to another page");
    assert_eq!(h.app.settings.edit_colours, [SCREEN], "among the colours taken, once");
    h.app.editor = None;
    h.app.tx.send(Msg::EditPicked(asked, Ok(IMAGE))).unwrap();
    h.frame(Vec::new());
    assert_eq!((h.copied.as_deref(), &h.app.error), (Some("#FAFAFA"), &None), "the page closed");
    assert_eq!(h.app.settings.edit_colours, [IMAGE, SCREEN], "the page closed: among the colours taken");
}

/// The bar of an object drawn without the app, as in a window `width` wide: what a pass gave.
struct Bar {
    ctx: egui::Context,
    i18n: I18n,
    w: Window,
    width: f32,
    /// Where the left part ends.
    room: f32,
    asked: Option<Target>,
}

impl Bar {
    fn new(lang: &str, kind: Kind, width: f32) -> Bar {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        ctx.enable_accesskit();
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Select);
        w.doc = Doc::new(640, 480, None);
        w.doc.objects = vec![object(&w, kind)];
        w.selected = Some(0);
        let mut bar = Bar { ctx, i18n: I18n::new(lang), w, width, room: 0.0, asked: None };
        // The fonts are ready from the second pass.
        (0..3).for_each(|_| drop(bar.pass(Vec::new())));
        bar
    }

    fn pass(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(self.width, 800.0))), events, ..Default::default() };
        let (w, i18n) = (&mut self.w, &self.i18n);
        let (mut room, mut asked) = (0.0, None);
        let mut out = self.ctx.run_ui(input, |ui| {
            egui::Panel::top("edit-tools").show(ui, |ui| {
                // The longest label of the main save button, on the right.
                let right = bar_fit::group_width(bar_fit::BarParts::measure(ui, i18n.t("edit-overwrite-short"), false));
                bar_fit::split(ui, right, &mut (), |ui, ()| asked = style_bar(ui, w, i18n), |ui, ()| room = ui.max_rect().left());
            });
        });
        out.textures_delta.clear();
        (self.room, self.asked) = (room, asked);
        out
    }

    /// Where what a screen reader calls `name` is.
    fn place(&mut self, name: &str) -> egui::Rect {
        let nodes = self.pass(Vec::new()).platform_output.accesskit_update.expect("no accessibility tree").nodes;
        let named = |n: &egui::accesskit::Node| n.label().or(n.value()) == Some(name);
        let b = nodes.iter().find(|(_, n)| named(n)).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("no {name:?}"));
        egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))
    }

    /// How many swatches are ringed, and how wide each is.
    fn rings(&mut self) -> Vec<f32> {
        let ring = egui::Stroke::new(RING, self.ctx.global_style().visuals.selection.stroke.color);
        let shapes = self.pass(Vec::new()).shapes;
        shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = &s.shape { (r.stroke == ring).then_some(r.rect.width()) } else { None }).collect()
    }
}

/// The name of the eyedropper of each colour, as a screen reader says it.
fn eyedropper(kind: Kind, target: Target) -> &'static str {
    match (kind, target) {
        (Kind::Arrow, _) => "edit-pick-name",
        (Kind::Text, Target::Line) | (_, Target::Letters) => "edit-pick-letters",
        (_, Target::Line) => "edit-pick-border",
        (_, Target::Fill) => "edit-pick-fill",
        (_, Target::Outline) => "edit-pick-outline",
        (_, Target::Back) => "edit-pick-back",
    }
}

/// The button of each eyedropper is of its own colour: the desktop's picker is asked for it, or
/// where there is none it is on for it, one at a time.
#[test]
fn each_button_asks_for_its_colour() {
    for (kind, targets) in COLOURED {
        let mut bar = Bar::new("en", kind, 1200.0);
        for &target in targets {
            let name = bar.i18n.t(eyedropper(kind, target));
            let pos = bar.place(&name).center();
            let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            bar.pass(vec![Event::PointerMoved(pos)]);
            bar.pass(vec![button(true)]);
            bar.pass(vec![button(false)]);
            let screen = crate::eyedropper::on_screen();
            assert_eq!((bar.asked, bar.w.picking), if screen { (Some(target), None) } else { (None, Some(target)) }, "{kind:?}: {name}");
        }
        // Waiting for the desktop's picker: no other is asked for, nor turned on (where there is none, ours stays).
        let on = bar.w.picking;
        bar.w.screen_picking = bar.w.aim(Target::Line);
        bar.w.ask_pick = Some((true, Target::Line));
        bar.pass(Vec::new());
        assert_eq!((bar.asked, bar.w.picking), (None, on), "{kind:?}: a second one");
    }
}

/// The colour in use is always marked, once a row: one of the eight, no fill, or any other colour
/// (it had no mark, and a dark one was lost on the dark bar).
#[test]
fn one_mark_a_row() {
    const RED: [u8; 3] = [255, 0, 0];
    for (kind, targets) in COLOURED {
        let mut bar = Bar::new("en", kind, 1200.0);
        for (colour, width) in [(RED, 20.0), ([255, 255, 255], 20.0), (SCREEN, 40.0), ([254, 254, 254], 40.0)] {
            targets.iter().for_each(|t| t.set(&mut bar.w.doc.objects[0].style, colour));
            assert_eq!(bar.rings(), vec![width; targets.len()], "{kind:?} of {colour:?}");
        }
    }
    let mut bar = Bar::new("en", Kind::Rect, 1200.0);
    bar.w.doc.objects[0].style = Style { color: SCREEN, fill: None, ..Style::default() };
    assert_eq!(bar.rings(), [40.0, 20.0], "no fill");
}

/// With an eyedropper on, in every language and down to 700 px: nothing of the bar past its room,
/// and every label on the row of its colours and of their eyedropper.
#[test]
fn the_rows_of_colours_stay_whole() {
    for (lang, _) in crate::i18n::languages() {
        for width in [1200.0, 1024.0, 900.0, 800.0, 700.0] {
            for (kind, targets) in COLOURED {
                let mut bar = Bar::new(lang, kind, width);
                bar.w.picking = targets.last().copied();
                (0..2).for_each(|_| drop(bar.pass(Vec::new())));
                let nodes = bar.pass(Vec::new()).platform_output.accesskit_update.unwrap().nodes;
                let edge = nodes.iter().filter(|(_, n)| n.label().or(n.value()).is_some()).filter_map(|(_, n)| n.bounds()).map(|b| b.x1 as f32).fold(0.0, f32::max);
                assert!(edge <= bar.room, "{lang}, {width} px, {kind:?}: drawn to {edge}, room to {}", bar.room);
                for &target in targets {
                    let pick = bar.i18n.t(eyedropper(kind, target));
                    let pick = bar.place(&pick);
                    let other = bar.i18n.t("edit-col-other");
                    let other = target.label(kind, &bar.i18n).map_or(other.clone(), |of| format!("{of}: {other}"));
                    let mut row = vec![bar.place(&other)];
                    let label = match target {
                        Target::Line if kind == Kind::Arrow || kind == Kind::Text => None,
                        Target::Line => Some("edit-border"),
                        Target::Fill => Some("edit-fill"),
                        Target::Letters => Some("edit-letters"),
                        Target::Outline | Target::Back => None,
                    };
                    if let Some(id) = label {
                        let label = bar.i18n.t(id);
                        row.push(bar.place(&label));
                    }
                    assert!(row.iter().all(|r| (r.center().y - pick.center().y).abs() < 3.0), "{lang}, {width} px, {kind:?}, {target:?}: {row:?} and {pick:?}");
                }
            }
        }
    }
}
