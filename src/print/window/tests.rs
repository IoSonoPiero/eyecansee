use eframe::egui::{Event, Key, Modifiers, Pos2, RawInput};

use super::*;
use crate::print_layout::Item;

/// The window in a bare context with the app's fonts, without the app.
struct Bench {
    ctx: egui::Context,
    w: Window,
    i18n: I18n,
    paper: Paper,
    size: egui::Vec2,
    /// The texts of the last pass: where they are, where they are clipped, whether they were cut.
    texts: Vec<(String, Rect, Rect, bool)>,
    pictures: Vec<(Rect, Rect)>,
    /// The frames drawn: where they are, where they are clipped.
    frames: Vec<(Rect, Rect)>,
    out: Option<egui::FullOutput>,
}

/// A made-up sheet: an image of `width` × `height` pixels, without a density (96 dpi).
fn made((width, height): (u32, u32), pdf: bool) -> Preview {
    Preview { thumb: egui::ColorImage::filled([30, 20], Color32::LIGHT_BLUE), item: Item { width, height, density: None }, pdf }
}

impl Bench {
    fn new(lang: &str, size: [f32; 2], sheets: usize, current: Option<usize>, has: (bool, bool)) -> Bench {
        let mut b = Bench::opened(lang, size, sheets, current, has);
        // Measured, then drawn at its place.
        (0..3).for_each(|_| assert_eq!(b.pass(Vec::new()), Answer::None));
        b
    }

    /// Before its first pass.
    fn opened(lang: &str, size: [f32; 2], sheets: usize, current: Option<usize>, has: (bool, bool)) -> Bench {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        crate::theme::apply(&ctx, crate::settings::ThemeChoice::Light);
        let mut w = Window::new(Choices::default(), Which::All, sheets, current, has);
        w.inches = false;
        Bench { ctx, w, i18n: I18n::new(lang), paper: Paper::default(), size: size.into(), texts: Vec::new(), pictures: Vec::new(), frames: Vec::new(), out: None }
    }

    fn pass(&mut self, events: Vec<Event>) -> Answer {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), events, ..Default::default() };
        let mut answer = Answer::None;
        let mut out = self.ctx.run_ui(input, |ui| {
            // The first of the passes of a frame that says something: as the app, which acts on it.
            let said = draw(ui.ctx(), &mut self.w, &self.i18n, &self.paper);
            if answer == Answer::None {
                answer = said;
            }
        });
        out.textures_delta.clear();
        (self.texts, self.pictures, self.frames) = (Vec::new(), Vec::new(), Vec::new());
        for c in &out.shapes {
            self.keep(&c.shape, c.clip_rect);
        }
        self.out = Some(out);
        answer
    }

    fn keep(&mut self, shape: &egui::Shape, clip: Rect) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| self.keep(s, clip)),
            egui::Shape::Text(t) if !t.galley.text().is_empty() => self.texts.push((t.galley.text().into(), t.visual_bounding_rect(), clip, t.galley.elided)),
            egui::Shape::Rect(r) => self.frames.push((r.rect, clip)),
            egui::Shape::Mesh(m) if m.vertices.len() == 4 => {
                let around = |at: fn(&egui::epaint::Vertex) -> Pos2| Rect::from_points(&m.vertices.iter().map(at).collect::<Vec<_>>());
                self.pictures.push((around(|v| v.pos), around(|v| v.uv)));
            }
            _ => {}
        }
    }

    fn key(&mut self, key: Key) -> Answer {
        self.pass([true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }).to_vec())
    }

    fn click(&mut self, at: Pos2) -> Answer {
        self.pass(vec![Event::PointerMoved(at)]);
        let press = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.pass(vec![press(true)]);
        self.pass(vec![press(false)])
    }

    fn at(&self, text: &str) -> Rect {
        self.texts.iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text:?} not drawn: {:?}", self.texts)).1
    }

    fn click_on(&mut self, id: &str) -> Answer {
        let at = self.at(&self.i18n.t(id)).center();
        self.click(at)
    }

    /// `text` written in the field of the ranges, which is chosen with a click on "These:".
    fn write(&mut self, text: &str) {
        self.click_on("print-win-ranges");
        self.pass(Vec::new());
        assert!(self.ctx.text_edit_focused(), "the field has no keyboard, before {text:?}");
        self.pass(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
        self.pass(vec![if text.is_empty() { Event::Key { key: Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE } } else { Event::Text(text.into()) }]);
        self.pass(Vec::new());
    }

    /// The cards of the choices, from the top, each whole in sight.
    fn cards(&self) -> Vec<Rect> {
        let cards: Vec<_> = self.frames.iter().filter(|r| (r.0.width() - CHOICES).abs() < 1.5).collect();
        assert!(cards.iter().all(|(card, clip)| clip.contains_rect(*card)), "a card cut: {cards:?}");
        cards.iter().map(|r| r.0).collect()
    }

    fn window(&self) -> Rect {
        self.ctx.memory(|m| m.area_rect(egui::Id::unique(ID))).expect("the window drawn")
    }
}

/// In both languages, in the least window that must hold it and in a large one, with every
/// choice and the longest texts: no text cut or out of sight, the window inside the screen, and
/// as tall as what is in it (as the pages' window, Piero, 23/12) while the sheet comes, while a
/// range is written and when many print.
#[test]
fn everything_fits() {
    for lang in ["en", "it"] {
        for size in [[675.0, 550.0], [1280.0, 800.0]] {
            for (sheets, current, has) in [(1, None, (true, false)), (1224, Some(1199), (true, true))] {
                let mut b = Bench::new(lang, size, sheets, current, has);
                b.w.choices = Choices { images: PrintScaling::Shrink, pdf: PrintScaling::Shrink, position: Position::BottomLeft, margin_mm: 12.5 };
                let sheet = b.w.sheet;
                let mut heights = Vec::new();
                for state in 0..6 {
                    match state {
                        0 => {}
                        1 => b.w.came(sheet, Some(made((3000, 2000), false))),
                        2 => b.w.came(sheet, Some(made((2000, 3000), true))),
                        3 => b.w.came(sheet, None),
                        _ if sheets == 1 => break,
                        4 => b.w.which = Which::Current,
                        _ => {
                            b.w.typed = "1-3, 5-".into();
                            b.w.which = Which::Ranges(b.w.typed.clone());
                        }
                    }
                    (0..3).for_each(|_| assert_eq!(b.pass(Vec::new()), Answer::None));
                    let window = b.window();
                    let place = format!("{lang} {size:?} {sheets} sheets, state {state}");
                    assert!(Rect::from_min_size(Pos2::ZERO, b.size).contains_rect(window), "{place}: the window {window:?}");
                    for (text, rect, clip, cut) in &b.texts {
                        assert!(!cut && window.shrink(8.0).contains_rect(*rect) && clip.expand(1.0).contains_rect(*rect), "{place}: {text:?} at {rect:?} in {clip:?}, window {window:?}");
                    }
                    let about = b.at(&b.i18n.t_args("print-win-paper", &[("paper", "A4")]));
                    let cancel = b.at(&b.i18n.t("delete-no"));
                    let over = b.texts.iter().map(|t| t.1.bottom()).chain(b.frames.iter().map(|r| r.0.bottom())).filter(|y| *y <= about.top()).fold(0.0, f32::max);
                    assert!(cancel.top() - about.bottom() < 40.0 && window.bottom() - cancel.bottom() < 40.0, "{place}: empty room at the buttons");
                    assert!(about.top() - over < 40.0, "{place}: {} empty points under the choices", about.top() - over);
                    assert_eq!(b.cards().len(), if sheets > 1 { 2 } else { 1 }, "{place}: the cards");
                    heights.push(window.height());
                }
                assert!(heights.iter().all(|h| *h == heights[0]), "{lang} {size:?} {sheets}: the window jumps {heights:?}");
            }
        }
    }
}

/// The choices of how it goes on the sheet are in a card without a title; with more than one sheet
/// a second card, "Sheets to print", has those of the sheets. The window is as large as before the
/// cards (Piero, 24/12), measured then: the choices are lower than the preview.
#[test]
fn a_card_for_the_sheet_and_one_for_the_sheets() {
    for lang in ["en", "it"] {
        // A photo, a PDF of four pages from the viewer, three photos and the PDF from the grid.
        for (sheets, current, has, height) in [(1, None, (true, false), 580.0), (4, Some(1), (false, true), 611.0), (7, None, (true, true), 611.0)] {
            let b = Bench::new(lang, [1200.0, 800.0], sheets, current, has);
            let place = format!("{lang}, {sheets} sheets");
            assert_eq!(b.window().size().round(), egui::vec2(782.0, height), "{place}: the window");
            let cards = b.cards();
            assert_eq!(cards.len(), if sheets > 1 { 2 } else { 1 }, "{place}: {cards:?}");
            let at = |id: &str| b.at(&b.i18n.t(id));
            let within = |card: Rect, ids: &[&str]| ids.iter().all(|id| card.shrink(11.0).contains_rect(at(id)));
            assert!(within(cards[0], &["print-win-position", "print-win-centre", "edit-margin"]), "{place}: {cards:?}");
            let title = b.i18n.t("print-win-which");
            if sheets > 1 {
                assert!(within(cards[1], &["print-win-which", "print-win-ranges"]) && at("print-win-which").top() < at("print-win-ranges").top(), "{place}: {cards:?}");
                assert_eq!((cards[1].top() - cards[0].bottom()).round(), 8.0, "{place}: {cards:?}");
            } else {
                assert!(!b.texts.iter().any(|t| t.0 == title), "{place}: a title with nothing under it");
            }
        }
    }
}

/// Tab goes on in the order the choices are read, as before the cards: the arrows of the preview,
/// how it goes on the sheet, which sheets, the buttons (from the right).
#[test]
fn tab_in_order() {
    let mut b = Bench::new("en", [1200.0, 800.0], 12, Some(2), (true, true));
    b.ctx.enable_accesskit();
    let mut names = Vec::new();
    for _ in 0..20 {
        b.key(Key::Tab);
        b.pass(Vec::new());
        let tree = b.out.as_mut().unwrap().platform_output.accesskit_update.take().expect("no tree");
        let label = |id| tree.nodes.iter().find(|(n, _)| *n == id).map(|(_, n)| n);
        let on = label(tree.focus).expect("the keyboard is nowhere");
        let own = |n: &egui::accesskit::Node| n.label().or(n.value()).unwrap_or_default().to_string();
        names.push(on.labelled_by().first().and_then(|id| label(*id)).map_or_else(|| own(on), own));
    }
    // Tab starts from any control: the list from ◀.
    let first = names.iter().position(|n| n == "Previous sheet").expect("no arrow");
    names.rotate_left(first);
    let positions = Position::ALL.map(|p| b.i18n.t(position_name(p)));
    let mut expected = vec!["Previous sheet".to_string(), "Next sheet".into(), "Image scaling".into(), "PDF scaling".into()];
    expected.extend(positions);
    expected.extend(["Margin", "All (12)", "Only the page open in the viewer (3)", "These:", "These:", "Cancel", "Print…"].map(String::from));
    assert_eq!(names, expected);
}

/// In a window as low as EyeCanSee's can be the choices scroll; the buttons stay in sight.
#[test]
fn the_buttons_stay_in_a_low_window() {
    let mut b = Bench::new("it", crate::frame::LEAST_WINDOW, 12, None, (true, true));
    let cancel = b.at(&b.i18n.t("delete-no"));
    assert!(Rect::from_min_size(Pos2::ZERO, b.size).contains_rect(cancel), "Cancel at {cancel:?}");
    assert_eq!(b.click(cancel.center()), Answer::Cancel);
}

/// A range written halfway or wrong never prints anything: Print is off, says how to write it, and
/// Enter leaves the keyboard in the field. "3-" too, which `parse_ranges` takes as "to the last".
#[test]
fn a_range_not_finished_does_not_print() {
    let mut b = Bench::new("en", [675.0, 550.0], 12, None, (true, false));
    let hint = b.i18n.t_args("print-win-ranges-hint", &[("total", "12")]);
    for text in ["", " ", ",", "3-", "1-", "1-3, 5-", "1 - ", "-", "x", "0", "13", "1-13", "1;2"] {
        b.write(text);
        assert_eq!((&b.w.which, b.w.ready()), (&Which::Ranges(text.into()), false), "{text:?}");
        assert!(b.texts.iter().any(|t| t.0 == hint), "{text:?}: it does not say why");
        for _ in 0..3 {
            assert_eq!(b.key(Key::Enter), Answer::None, "{text:?}: Enter");
            assert!(b.ctx.text_edit_focused(), "{text:?}: Enter left the field");
        }
        assert_eq!(b.click_on("menu-print"), Answer::None, "{text:?}: Print");
    }
    for (text, n) in [("1-3, 5", 4), ("5", 1), ("12,1", 2), ("1, ", 1), ("-4", 4)] {
        b.write(text);
        assert_eq!(b.w.chosen(), Some(n), "{text:?}");
        let said = b.i18n.t_args("print-win-count", &[("n", &n.to_string())]);
        assert!(b.texts.iter().any(|t| t.0 == said), "{text:?}: {said:?} not said");
        assert_eq!(b.key(Key::Enter), Answer::Print, "{text:?}");
    }
    // Another choice leaves what was written there, for coming back.
    b.w.which = Which::All;
    assert!(b.w.ready());
    b.pass(Vec::new());
    b.click_on("print-win-ranges");
    assert_eq!(b.w.which, Which::Ranges("-4".into()));
}

/// Enter prints and Esc cancels from the start; Esc on an open list closes the list only. Tab goes
/// through every control and stays in the window.
#[test]
fn keys() {
    let mut b = Bench::new("it", [675.0, 550.0], 12, Some(2), (true, true));
    assert_eq!(b.key(Key::Enter), Answer::Print);
    assert_eq!(b.key(Key::Escape), Answer::Cancel);
    let shrink = b.at(&b.i18n.t("opt-pdf-print-scaling-shrink")).center();
    b.click(shrink);
    b.pass(Vec::new());
    assert!(egui::Popup::is_any_open(&b.ctx), "the list is not open");
    assert_eq!(b.key(Key::Escape), Answer::None);
    b.pass(Vec::new());
    assert!(!egui::Popup::is_any_open(&b.ctx));
    assert_eq!(b.key(Key::Escape), Answer::Cancel);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..60 {
        b.key(Key::Tab);
        b.pass(Vec::new());
        let id = b.ctx.memory(|m| m.focused()).expect("the keyboard is nowhere");
        let rect = b.ctx.read_response(id).expect("the keyboard is on nothing drawn").rect;
        assert!(b.window().contains_rect(rect), "out of the window: {rect:?}");
        seen.insert(id);
    }
    // ◀ ▶, two scalings, nine positions, the margin, three radio buttons, the field, two buttons.
    assert_eq!(seen.len(), 20);
}

/// Every control has a name for a screen reader, the arrows, the lists and the positions too.
#[test]
fn every_control_has_a_name() {
    let mut b = Bench::new("it", [675.0, 550.0], 12, Some(2), (true, true));
    b.ctx.enable_accesskit();
    b.pass(Vec::new());
    b.pass(Vec::new());
    let update = b.out.as_mut().unwrap().platform_output.accesskit_update.take().expect("no tree");
    let nodes: Vec<_> = update.nodes.iter().filter(|(_, n)| n.supports_action(egui::accesskit::Action::Focus)).collect();
    assert!(nodes.len() >= 20, "{} controls", nodes.len());
    for (_, n) in &nodes {
        assert!(n.label().is_some_and(|l| !l.is_empty()) || !n.labelled_by().is_empty(), "without a name: {n:?}");
    }
    for id in ["print-win-previous", "print-win-next", "print-win-top-left", "print-win-bottom-right"] {
        let name = b.i18n.t(id);
        assert!(nodes.iter().any(|(_, n)| n.label() == Some(name.as_str())), "{name}");
    }
}

/// The preview is laid out as the print, on the paper given and turned as the picture, again at
/// every choice; with Fill only the part that prints is drawn.
#[test]
fn the_preview_is_the_print() {
    let mut b = Bench::new("en", [1280.0, 800.0], 1, None, (true, false));
    b.w.came(0, Some(made((3000, 2000), false)));
    for scaling in [PrintScaling::None, PrintScaling::Shrink, PrintScaling::Fit, PrintScaling::Fill] {
        for position in Position::ALL {
            b.w.choices = Choices { images: scaling, position, margin_mm: 10.0, ..Choices::default() };
            assert_eq!(b.pass(Vec::new()), Answer::None, "a choice asks for the sheet again");
            let (sheet, placed) = page_at(&b.w.preview.as_ref().unwrap().item, &b.paper.sheet(), &b.w.choices.layout(false)).unwrap();
            assert!(sheet.width > sheet.height, "the sheet not turned");
            let &(on, uv) = b.pictures.iter().max_by(|a, b| a.0.area().total_cmp(&b.0.area())).expect("no picture");
            let near = |a: f32, b: f64| (f64::from(a) - b).abs() < 0.01;
            assert!(near(on.aspect_ratio(), placed.image.width / placed.image.height), "{scaling:?} {position:?}: {on:?}, {placed:?}");
            assert!(near(uv.min.x, placed.keep.x) && near(uv.min.y, placed.keep.y) && near(uv.width(), placed.keep.width) && near(uv.height(), placed.keep.height), "{scaling:?} {position:?}: {uv:?}, {placed:?}");
        }
    }
    // Each kind has its own scaling.
    b.w.choices = Choices { images: PrintScaling::Shrink, pdf: PrintScaling::None, ..Choices::default() };
    let small = |b: &mut Bench, pdf| {
        b.w.came(0, Some(made((3000, 2000), pdf)));
        b.pass(Vec::new());
        b.pictures.iter().map(|p| p.0.area()).fold(0.0, f32::max)
    };
    assert!(small(&mut b, false) < small(&mut b, true));
}

/// While a sheet comes there is no paper, only the stage with the wheel: upright first, it would turn when a
/// wide picture came. With the picture the sheet lies as it prints, and one not read has its paper to say so.
#[test]
fn no_paper_before_the_sheet() {
    let mut b = Bench::new("en", [1280.0, 800.0], 2, None, (true, false));
    let papers = |b: &Bench, turned: bool| {
        let sheet = b.paper.sheet();
        let ratio = if turned { sheet.height / sheet.width } else { sheet.width / sheet.height } as f32;
        b.frames.iter().filter(|(r, _)| r.height() > 100.0 && (r.aspect_ratio() - ratio).abs() < 0.005).count()
    };
    let none = |b: &Bench, when: &str| assert_eq!((papers(b, false), papers(b, true)), (0, 0), "{when}: {:?}", b.frames);
    none(&b, "just opened");
    b.w.came(0, Some(made((3000, 2000), false)));
    b.pass(Vec::new());
    assert!(papers(&b, true) > 0 && papers(&b, false) == 0, "not turned: {:?}", b.frames);
    b.w.show(1);
    b.pass(Vec::new());
    none(&b, "the next sheet");
    b.w.came(1, None);
    b.pass(Vec::new());
    assert!(papers(&b, false) > 0, "no paper: {:?}", b.frames);
}

/// It opens as tall as it stays: each frame took its height from the one before, and it grew for five.
#[test]
fn it_opens_at_its_height() {
    for size in [[675.0, 550.0], [1280.0, 800.0]] {
        let mut b = Bench::opened("en", size, 3, None, (true, true));
        // The first frame only measures it, unseen.
        b.pass(Vec::new());
        let heights = [(); 8].map(|()| {
            b.pass(Vec::new());
            b.window().height()
        });
        assert!(heights.iter().all(|h| *h == heights[7]), "{size:?}: {heights:?}");
    }
}

/// A click on a cell chooses its position.
#[test]
fn a_position_by_the_mouse() {
    let mut b = Bench::new("en", [675.0, 550.0], 1, None, (true, false));
    let label = b.at(&b.i18n.t("print-win-centre"));
    // The last cell of the row in the middle is at the left of the name.
    b.click(Pos2::new(label.left() - 8.0 - CELL / 2.0, label.center().y));
    assert_eq!(b.w.choices.position, Position::Right);
}

/// The arrows ask for the sheet beside, never one that is not there; a sheet that comes late, no
/// longer the one shown, is dropped.
#[test]
fn the_sheets_one_at_a_time() {
    let mut b = Bench::new("en", [675.0, 550.0], 3, Some(1), (true, false));
    b.w.came(1, Some(made((300, 200), false)));
    b.pass(Vec::new());
    let middle = b.at("Sheet 2 of 3");
    let stage = b.window().left() + 20.0;
    let previous = Pos2::new(stage + 16.0, middle.center().y);
    let next = Pos2::new(2.0 * middle.center().x - previous.x, previous.y);
    assert_eq!(b.click(next), Answer::Show(2));
    assert!(b.w.sheet == 2 && b.w.preview.is_none());
    b.w.came(1, Some(made((300, 200), false)));
    assert!(b.w.preview.is_none(), "a sheet no longer shown");
    b.pass(Vec::new());
    assert_eq!(b.click(next), Answer::None, "after the last");
    assert_eq!((b.click(previous), b.click(previous), b.click(previous)), (Answer::Show(1), Answer::Show(0), Answer::None));
    // Which sheets print does not change with the one looked at.
    assert_eq!((b.w.current, &b.w.which), (Some(1), &Which::All));
}

/// Over 200 sheets a line says it, for those that print, not for all there are; no question.
#[test]
fn a_long_print_is_said() {
    let mut b = Bench::new("it", [675.0, 550.0], 1224, Some(0), (false, true));
    let long = b.i18n.t_args("print-win-long", &[("n", "1224")]);
    let said = |b: &Bench| b.texts.iter().any(|t| t.0 == long);
    assert!(said(&b));
    assert_eq!(b.key(Key::Enter), Answer::Print);
    b.w.which = Which::Current;
    b.pass(Vec::new());
    assert!(!said(&b));
}

/// The numbers under the preview, and the paper's name; inches in the English of the United States.
#[test]
fn sizes_and_papers() {
    let (en, it) = (I18n::new("en"), I18n::new("it"));
    // 960 × 480 pixels at 96 dpi: 10 × 5 inches; an A4 without margins is 8.27 wide.
    let item = Item { width: 960, height: 480, density: None };
    let paper = Paper { width: 210.0, height: 297.0, margins: [0.0; 4] };
    let on = |scaling, inches, i18n: &I18n| {
        let choices = Choices { images: scaling, ..Choices::default() };
        on_paper(&item, &page_at(&item, &paper.sheet(), &choices.layout(false)).unwrap().1, inches, i18n)
    };
    assert_eq!(on(PrintScaling::None, false, &it), "Misura stampata: 25,4 × 12,7 cm (100%)");
    assert_eq!(on(PrintScaling::None, true, &en), "Printed size: 10 × 5 in (100%)");
    assert_eq!(on(PrintScaling::Fit, false, &en), "Printed size: 29.7 × 14.9 cm (117%)");
    assert_eq!(on(PrintScaling::Fill, false, &en), "Printed size: 29.7 × 21 cm (165%)");
    let name = |width, height, inches| paper_name(&Paper { width, height, margins: [0.0; 4] }, inches, &it);
    assert_eq!((name(210.0, 297.0, false), name(215.9, 279.4, false), name(100.0, 150.0, false)), ("A4".into(), "Lettera".into(), "10 × 15 cm".into()));
    assert_eq!((name(101.6, 152.4, true), name(0.0, f64::NAN, false)), ("4 × 6 in".into(), "A4".into()));
    assert_eq!(["en-US", "en_US.UTF-8", "en-GB", "it-IT"].map(american), [true, true, false, false]);
}

/// In a list opened with the mouse the arrows go on from the entry chosen, and Enter chooses one: it
/// printed, with the list still open.
#[test]
fn a_list_opened_by_the_mouse() {
    let mut b = Bench::new("en", [1200.0, 800.0], 1, None, (true, false));
    b.w.came(0, Some(made((3000, 2000), false)));
    b.click_on("opt-pdf-print-scaling-shrink");
    (0..20).for_each(|_| assert_eq!(b.pass(Vec::new()), Answer::None));
    assert!(egui::Popup::is_any_open(&b.ctx), "the list is not open");
    for _ in 0..2 {
        assert_eq!(b.key(Key::ArrowDown), Answer::None);
        (0..3).for_each(|_| assert_eq!(b.pass(Vec::new()), Answer::None));
    }
    assert_eq!(b.key(Key::Enter), Answer::None, "Enter in the list printed");
    assert_eq!(b.w.choices.images, PrintScaling::Fill);
}
