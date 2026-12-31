//! The rows of the window of Convert (`batch_page`): format, drawings, turn, size,
//! destination, and the buttons. Moved from `batch_page.rs` on 2026-11-14, unchanged.

use super::*;
use crate::confirm::FollowList;

/// The choices of the window; `Some(true)` Convert, `Some(false)` Cancel.
/// `names`: the subfolder's place is a folder of Windows, and takes a name with other capitals for
/// the same item (`Form::why_not`). `waits`: Convert pressed, for a folder that has not answered yet.
pub(super) fn form_ui(ui: &mut egui::Ui, f: &mut Form, dl: &mut crate::downloads::Slot, i18n: &I18n, names: (bool, bool), waits: bool) -> Option<bool> {
    let t = |id| i18n.t(id);
    ui.spacing_mut().item_spacing.y = 6.0;
    // On a low screen the choices scroll; the last sentence and the buttons stay in view.
    let max = (ui.ctx().content_rect().height() - 180.0).max(200.0);
    // Where it opens (`Form::part`): the top, or the size; not in the pass that measures the window.
    let scroll = f.scroll && !ui.is_sizing_pass();
    f.scroll &= !scroll;
    // All that height when they need it: a window starts as tall as `default_area_size` and never
    // grows for a list that scrolls, so the choices had 430 points on any screen.
    let mut area = egui::ScrollArea::vertical().max_height(max).min_scrolled_height(max);
    if scroll && f.part != Part::Resize {
        area = area.vertical_scroll_offset(0.0);
    }
    // A bar seen without the pointer over it, as in Options: what is under the edge was not known.
    let shown = crate::theme::solid_bars_shown(ui, area, |ui| {
        choices(ui, f, dl, i18n, scroll);
        crate::confirm::follow_focus(ui);
    });
    window_log::area(ui.ctx(), shown.inner_rect, shown.content_size);
    ui.add_space(2.0);
    ui.weak(t("batch-keep"));
    ui.add_space(4.0);
    let why_not = f.why_not(names);
    if let Some(id) = why_not {
        crate::error_bar::hint(ui, &t(id));
        ui.add_space(4.0);
    }
    let mut answer = None;
    ui.horizontal(|ui| {
        let start = crate::theme::main_button(ui, t(f.titles().1));
        if ui.add_enabled(why_not.is_none() && !waits, start).clicked() {
            answer = Some(true);
        }
        if ui.button(t("delete-no")).clicked() {
            answer = Some(false);
        }
        if waits {
            ui.spinner();
        }
    });
    answer
}

/// The parts of the window, a card each, one under the other; `scroll`: it opens now, on its own
/// part.
fn choices(ui: &mut egui::Ui, f: &mut Form, dl: &mut crate::downloads::Slot, i18n: &I18n, scroll: bool) {
    let t = |id| i18n.t(id);
    if let Some(job) = f.audio {
        card(ui, t("batch-video"), |ui| audio_rows(ui, dl, job, i18n));
    } else if f.drawing {
        card(ui, t("convert-format"), |ui| drawing_rows(ui, f, i18n));
    } else {
        if f.images {
            card(ui, t("convert-format"), |ui| format_rows(ui, f, i18n));
        }
        if f.videos {
            card(ui, t("batch-video"), |ui| video_rows(ui, &mut f.video, dl, i18n));
        }
        if f.audios {
            card(ui, t("batch-sound"), |ui| sound_rows(ui, &mut f.sound, dl, i18n));
        }
        // Audio files have no picture to turn or resize.
        if f.images || f.videos {
            shape_cards(ui, f, i18n, scroll);
        }
    }
    card(ui, t("batch-where"), |ui| where_rows(ui, f, i18n));
}

/// The turn, closed at first, and the size (a picture's shape, after the format).
fn shape_cards(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n, scroll: bool) {
    // Copied streams keep their turn and size: with videos only there is nothing to choose.
    let fixed = f.videos && !f.images && f.video.codec == Codec::Copy;
    ui.add_enabled_ui(!fixed, |ui| {
        if scroll && f.part == Part::Resize {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        let (said, chosen) = turn_said(f, i18n);
        let mut open = f.turn_open;
        crate::theme::card_gap(ui);
        crate::theme::fold_card(ui, ui.available_width(), &i18n.t("batch-turn"), (&said, chosen), &mut open, |ui| turn_rows(ui, f, i18n));
        f.turn_open = open;
        card(ui, i18n.t("batch-size"), |ui| size_rows(ui, f, i18n));
    });
}

/// A part of the window: a card with its title and what is in it, a little under what is above it.
fn card(ui: &mut egui::Ui, title: String, add: impl FnOnce(&mut egui::Ui)) {
    crate::theme::card_gap(ui);
    crate::theme::titled_card(ui, ui.available_width(), &title, add);
}

fn format_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let label = |format: Option<Format>| format.map_or_else(|| t("batch-same-format"), |f| f.label().to_string());
    egui::ComboBox::from_id_salt("batch-format").selected_text(label(f.format)).show_list(ui, |ui| {
        crate::confirm::choice(ui, &mut f.format, None, t("batch-same-format"));
        crate::convert::format_entries(ui, Format::listed(), |ui, format| _ = crate::convert::format_entry(ui, &mut f.format, Some(format), format, i18n));
    })
    .response
    .accessible_name(t("convert-format"));
    match f.format {
        None => {
            ui.weak(t("batch-same-format-hint"));
        }
        Some(format) => {
            if format != Format::Jpeg && f.jpegs {
                ui.label(crate::theme::alert(t("batch-ultra-hdr-lost")));
            }
            if f.joins() {
                one_pdf_rows(ui, f, i18n);
            }
            format_options(ui, f, format, i18n);
        }
    }
}

/// All the pictures in one PDF, a page each, and its name (#22).
fn one_pdf_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    ui.checkbox(&mut f.one_pdf, i18n.t("batch-one-pdf"));
    if f.one_pdf {
        ui.horizontal(|ui| {
            let label = ui.label(i18n.t("batch-one-pdf-name"));
            ui.add(egui::TextEdit::singleline(&mut f.pdf_name).desired_width(300.0)).labelled_by(label.id);
            ui.weak(".pdf");
        });
    }
}

/// The quality and the other options of `format`, closed at first: the window stays short
/// enough to show every part.
fn format_options(ui: &mut egui::Ui, f: &mut Form, format: Format, i18n: &I18n) {
    f.options.format = format;
    let title = i18n.t_args("batch-format-options", &[("format", format.label())]);
    egui::CollapsingHeader::new(title).id_salt("batch-format-options").show(ui, |ui| {
        // Several images: the options shown as for one with transparency and larger than an icon.
        crate::convert::format_options(ui, &mut f.options, true, true, i18n);
        if format.holds_meta() {
            crate::convert::meta_choice(ui, &mut f.options.meta, i18n);
        } else if format.holds_density_only() {
            let mut keep = f.options.meta != crate::meta_strip::Keep::Nothing;
            if ui.checkbox(&mut keep, i18n.t(format.meta_label())).changed() {
                f.options.meta = if keep { crate::meta_strip::Keep::All } else { crate::meta_strip::Keep::Nothing };
            }
        }
    });
}

/// "Export drawing": a picture format and its width, SVG, or the other AutoCAD format.
fn drawing_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    // "Same as the original" and PDF stay chosen for Convert and resize: PNG here (`Form::format`).
    let format = f.format().unwrap_or(Format::Png);
    let label = KEPT.iter().find(|(d, _)| f.kept == Some(*d)).map_or(format.label(), |(_, l)| l);
    egui::ComboBox::from_id_salt("drawing-format").selected_text(label).show_list(ui, |ui| {
        crate::convert::format_entries(ui, drawing_entries(), |ui, entry| match entry {
            Entry::Picture(k) => {
                // The list's own choice is the format with nothing kept: `f.format` stays when SVG,
                // DWG or DXF is chosen, so it is not what tells which entry is on.
                let mut chosen = (f.kept.is_none() && k == format).then_some(k);
                if crate::convert::format_entry(ui, &mut chosen, Some(k), k, i18n).clicked() && chosen == Some(k) {
                    (f.kept, f.format) = (None, Some(k));
                }
            }
            Entry::Kept(d, label) => _ = crate::confirm::choice(ui, &mut f.kept, Some(d), label),
        });
    })
    .response
    .accessible_name(t("convert-format"));
    if let Some(kept) = f.kept {
        ui.weak(t(if kept == Drawn::Svg { "drawing-svg-hint" } else { "drawing-cad-hint" }));
        return;
    }
    ui.horizontal(|ui| {
        let label = ui.label(t("drawing-side"));
        ui.add(egui::DragValue::new(&mut f.side).range(MIN_SIDE..=MAX_SIDE)).labelled_by(label.id);
        ui.label(t("drawing-pixels"));
    });
    ui.weak(t("drawing-side-hint"));
    format_options(ui, f, format, i18n);
}

/// What "Export drawing" writes besides pictures: SVG and the AutoCAD formats, with their names.
const KEPT: [(Drawn, &str); 3] = [(Drawn::Svg, "SVG"), (Drawn::Cad(Target::Dwg), "DWG"), (Drawn::Cad(Target::Dxf), "DXF")];

/// An entry of the list of "Export drawing".
#[derive(Clone, Copy)]
enum Entry {
    Picture(Format),
    Kept(Drawn, &'static str),
}

impl Entry {
    fn label(self) -> &'static str {
        match self {
            Entry::Picture(f) => f.label(),
            Entry::Kept(_, label) => label,
        }
    }
}

/// The list of "Export drawing": the pictures in the order of the other lists, with SVG, DWG and
/// DXF by name among the others. Not PDF, whose drawing would be pixels and not lines (Piero,
/// 23/12; #140).
fn drawing_entries() -> (Vec<Entry>, Vec<Entry>) {
    let (usual, others) = Format::listed();
    let pictures = |formats: Vec<Format>| formats.into_iter().filter(|f| *f != Format::Pdf).map(Entry::Picture);
    let mut others: Vec<_> = pictures(others).chain(KEPT.map(|(d, label)| Entry::Kept(d, label))).collect();
    others.sort_by_key(|e| e.label().to_lowercase());
    (pictures(usual).collect(), others)
}

/// The long side of an exported drawing: 16384² pixels in RGBA are 1 GB.
const MIN_SIDE: u32 = 256;
const MAX_SIDE: u32 = 16384;

/// What the turn and the flips do, by the names of their boxes and in the order they are done, and
/// whether there is any.
fn turn_said(f: &Form, i18n: &I18n) -> (String, bool) {
    let done = [(f.flip_h, "tf-flip-h"), (f.flip_v, "tf-flip-v"), (f.quarter != 0, TURNS[usize::from(f.quarter)])];
    let done: Vec<_> = done.into_iter().filter(|(on, _)| *on).map(|(_, id)| i18n.t(id)).collect();
    if done.is_empty() { (i18n.t(TURNS[0]), false) } else { (done.join(", "), true) }
}

/// The names of the turns, by their clockwise quarters (`Form::quarter`).
const TURNS: [&str; 4] = ["batch-turn-none", "batch-turn-cw", "batch-turn-180", "batch-turn-ccw"];

fn turn_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.horizontal_wrapped(|ui| {
        for (q, id) in (0..).zip(TURNS) {
            ui.radio_value(&mut f.quarter, q, t(id));
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut f.flip_h, t("tf-flip-h"));
        ui.checkbox(&mut f.flip_v, t("tf-flip-v"));
    });
    if f.quarter != 0 && (f.flip_h || f.flip_v) {
        ui.weak(t("batch-turn-order"));
    }
}

/// The kind of size in a list, its measures beside it; what goes with a size only once there is one.
fn size_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    // Videos are resized only by percent or into a box (`Size::for_videos`).
    let off = |size: &Size| (f.videos && !size.for_videos()).then(|| t("batch-size-images-only"));
    let entries = f.sizes.iter().enumerate().map(|(i, size)| (i, t(size.label()), off(size))).collect();
    ui.horizontal(|ui| {
        crate::confirm::list(ui, "batch-size", &mut f.size, entries).accessible_name(t("batch-size"));
        size_fields(ui, &mut f.sizes[f.size], false, i18n);
    });
    if f.size == 0 {
        return;
    }
    ui.checkbox(&mut f.enlarge, t("batch-enlarge"));
    if f.images {
        egui::ComboBox::from_label(t("batch-filter")).selected_text(t(f.filter.label())).show_list(ui, |ui| {
            for filter in Filter::ALL {
                crate::confirm::choice(ui, &mut f.filter, filter, t(filter.label()));
            }
        });
    }
}

/// The measures of `size`, to change: a percent, one side or a box, in pixels. Also in
/// the Options, for the presets of Resize (`options`: what is typed counts on Enter or leaving
/// the box, as in every box of the Options, `app_dialogs::typed`). For a screen reader a single
/// measure has the name of its kind, those of a box are the width and the height.
pub(crate) fn size_fields(ui: &mut egui::Ui, size: &mut Size, options: bool, i18n: &I18n) {
    fn field(d: egui::DragValue<'_>, options: bool) -> egui::DragValue<'_> {
        if options { crate::app_dialogs::typed(d) } else { d }
    }
    let side = |ui: &mut egui::Ui, v: &mut u32, name: &str| ui.add(field(egui::DragValue::new(v).range(1..=65535), options)).accessible_name(i18n.t(name));
    let kind = size.label();
    // Only a box keeps the proportions.
    let unit = i18n.t(if matches!(size, Size::Fit(..)) { "batch-pixels" } else { "batch-px" });
    match size {
        Size::Same => {}
        Size::Percent(p) => {
            ui.add(field(egui::DragValue::new(p).range(1..=1000).suffix(crate::human::suffix(i18n, "unit-percent")), options)).accessible_name(i18n.t(kind));
        }
        Size::Long(n) | Size::Short(n) | Size::Width(n) | Size::Height(n) => {
            side(ui, n, kind);
            ui.label(unit);
        }
        Size::Fit(w, h) | Size::Crop(w, h) | Size::Stretch(w, h) => {
            side(ui, w, "batch-size-width");
            ui.label("×");
            side(ui, h, "batch-size-height");
            ui.label(unit);
        }
    }
}

fn where_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.radio_value(&mut f.place, Place::Next, t("batch-same-folder"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut f.place, Place::Sub, t("batch-subfolder"));
        ui.add_enabled(f.place == Place::Sub, egui::TextEdit::singleline(&mut f.sub_name).desired_width(200.0)).accessible_name(t("batch-subfolder"));
    });
    ui.radio_value(&mut f.place, Place::Other, t("batch-other"));
    if f.place != Place::Other {
        return;
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut f.other).desired_width(360.0)).accessible_name(t("batch-other"));
        if ui.button(t("batch-browse")).clicked() {
            f.browse = true;
        }
    });
    ui.weak(t("batch-other-hint"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// Convert… open on two pictures, its choices changed by `change`, drawn until it stands still.
    fn window(name: &str, height: f32, change: impl FnOnce(&mut Form)) -> Harness {
        let mut h = Harness::new(&folder(name, &["a.png", "b.png"]));
        h.keep_painted = true;
        h.size.y = height;
        h.app.select_all();
        h.app.open_batch(None);
        change(h.app.batch_form.as_mut().unwrap());
        frames(&mut h);
        h
    }

    fn frames(h: &mut Harness) {
        for _ in 0..12 {
            h.frame(Vec::new());
        }
    }

    fn form(h: &mut Harness) -> &mut Form {
        h.app.batch_form.as_mut().unwrap()
    }

    /// The words of the Fluent id seen on the screen.
    fn says(h: &Harness, id: &str) -> bool {
        h.visible(&h.app.i18n.t(id))
    }

    /// The middle of the text painted last, as a list over the window is.
    fn at(h: &Harness, text: &str) -> egui::Pos2 {
        h.painted.iter().rev().find(|(t, _)| t == text).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("{text:?} not painted"))
    }

    fn click(h: &mut Harness, id: &str) {
        let at = at(h, &h.app.i18n.t(id));
        h.click(at);
        frames(h);
    }

    /// The cards of the window, from the top.
    fn cards(h: &Harness) -> Vec<egui::Rect> {
        let card = crate::theme::card(&h.ctx.global_style().visuals);
        h.shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { (r.fill == card.fill && r.corner_radius == card.corner_radius && (600.0..700.0).contains(&r.rect.width())).then_some(r.rect) } else { None }).collect()
    }

    /// With choices under the edge, a bar beside them says so without the pointer over it; none when
    /// they all fit, as those of pictures do at 800, in a PDF too. The last sentence and the buttons
    /// never scroll.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_bar_when_there_is_more() {
        if own_folder("batch_page::rows::tests::a_bar_when_there_is_more") {
            return;
        }
        for (format, one, height, more) in [(Format::Jpeg, false, 800.0, false), (Format::Pdf, true, 800.0, false), (Format::Jpeg, false, 480.0, true), (Format::Pdf, true, 480.0, true)] {
            let h = window(&format!("batch-bar-{format:?}-{height}"), height, |f| {
                f.as_pdf(one);
                f.format = Some(format);
            });
            let inside = egui::Rect::from_center_size(egui::pos2(h.size.x / 2.0, height / 2.0), egui::vec2(700.0, height));
            // The bar and its handle, of any colour: the window may still be fading in.
            let bar = h.shapes.iter().filter(|s| matches!(s, egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.height() > 100.0 && r.rect.width() < 20.0 && inside.contains_rect(r.rect))).count();
            assert_eq!((says(&h, "batch-other"), bar), (!more, 2 * usize::from(more)), "{format:?}, {height}");
            assert!(says(&h, "batch-keep") && says(&h, "delete-no"), "{format:?}, {height}");
        }
    }

    /// A card for each part the files ask for, one under the other, all as wide, each with its title.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_card_for_each_part() {
        if own_folder("batch_page::rows::tests::a_card_for_each_part") {
            return;
        }
        let shape = ["batch-turn", "batch-size", "batch-where"];
        type Case = (&'static str, fn(&mut Form), Vec<&'static str>);
        let cases: [Case; 6] = [
            ("photos", |_| (), [&["convert-format"][..], &shape].concat()),
            ("videos", |f| (f.images, f.videos) = (false, true), [&["batch-video"][..], &shape].concat()),
            ("all", |f| (f.videos, f.audios) = (true, true), [&["convert-format", "batch-video", "batch-sound"][..], &shape].concat()),
            ("audio", |f| (f.images, f.audios) = (false, true), vec!["batch-sound", "batch-where"]),
            ("strip", |f| f.audio = Some(AudioJob::Strip), vec!["batch-video", "batch-where"]),
            ("drawing", |f| (f.images, f.drawing) = (false, true), vec!["convert-format", "batch-where"]),
        ];
        for (name, change, titles) in cases {
            // Tall: whatever FFmpeg this computer has, every part is in view.
            let h = window(&format!("batch-cards-{name}"), 1400.0, change);
            let cards = cards(&h);
            assert_eq!(cards.len(), titles.len(), "{name}: {cards:?}");
            for (card, id) in cards.iter().zip(titles) {
                let title = h.app.i18n.t(id);
                assert_eq!(card.x_range(), cards[0].x_range(), "{name}: {id}");
                assert!(h.painted.iter().any(|(t, r)| *t == title && card.contains_rect(*r) && r.top() - card.top() < 20.0), "{name}: {title:?} not on its card {card:?}");
            }
            for two in cards.windows(2) {
                assert!((two[1].top() - two[0].bottom() - 8.0).abs() < 1.0, "{name}: {two:?}");
            }
            let keep = at(&h, &h.app.i18n.t("batch-keep"));
            assert!(cards.last().unwrap().bottom() < keep.y, "{name}: the last sentence is in a card");
        }
    }

    /// The row of the turn tells what is chosen in it: the flips first, then the turn, as they are done.
    #[test]
    fn the_closed_row_tells_the_turn() {
        let en = I18n::new("en");
        let mut f = Form::new("converted".into());
        assert_eq!(turn_said(&f, &en), ("No rotation".into(), false));
        (f.quarter, f.flip_h) = (1, true);
        assert_eq!(turn_said(&f, &en), ("Flip horizontally, 90° clockwise".into(), true));
        assert_eq!(turn_said(&f, &I18n::new("it")).0, "Rifletti orizzontalmente, 90° in senso orario");
        (f.quarter, f.flip_h, f.flip_v) = (0, false, true);
        assert_eq!(turn_said(&f, &en), ("Flip vertically".into(), true));
        for (quarter, id) in (0..).zip(TURNS) {
            (f.quarter, f.flip_v) = (quarter, false);
            assert_eq!(turn_said(&f, &en), (en.t(id), quarter != 0));
        }
    }

    /// The row of the turn opens with a click, and with Space and Enter once Tab is on it, without
    /// starting the work; it is closed again the next time the window opens.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_turn_opens_and_closes() {
        if own_folder("batch_page::rows::tests::the_turn_opens_and_closes") {
            return;
        }
        let mut h = window("batch-turn-row", 800.0, |_| ());
        let open = |h: &Harness| (says(h, "batch-turn-cw"), says(h, "tf-flip-h"), says(h, "batch-turn-none"));
        assert_eq!(open(&h), (false, false, true));
        click(&mut h, "batch-turn");
        assert_eq!(open(&h), (true, true, true));
        click(&mut h, "batch-turn-cw");
        click(&mut h, "batch-turn");
        assert_eq!((form(&mut h).quarter, open(&h)), (1, (true, false, false)), "closed, it tells the turn chosen");
        // The format, its options, the row of the turn.
        h.blur();
        for _ in 0..3 {
            h.key(egui::Key::Tab);
            h.frame(Vec::new());
        }
        // An edge around it, as the lists and the buttons with the keyboard have.
        let row = at(&h, &h.app.i18n.t("batch-turn"));
        let edge = h.ctx.global_style().visuals.widgets.hovered.bg_stroke.color;
        assert!(h.shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.stroke.color == edge && r.rect.contains(row) && r.rect.height() < 30.0)), "Tab is not seen on the row");
        for (key, shown) in [(egui::Key::Space, true), (egui::Key::Enter, false), (egui::Key::Enter, true)] {
            h.key(key);
            frames(&mut h);
            assert_eq!(says(&h, "tf-flip-h"), shown, "{key:?}");
            assert!(h.app.batch.as_ref().is_some_and(super::super::Window::asking), "{key:?} started the work");
        }
        h.key(egui::Key::Escape);
        frames(&mut h);
        assert!(h.app.batch.is_none(), "Esc on the row did not close the window");
        h.app.open_batch(None);
        frames(&mut h);
        assert_eq!(open(&h), (false, false, true));
    }

    /// Beside the list only the measures of the size chosen, and what goes with a size only once
    /// there is one; the filter is for pictures.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn only_the_boxes_of_the_size_chosen() {
        if own_folder("batch_page::rows::tests::only_the_boxes_of_the_size_chosen") {
            return;
        }
        let mut h = window("batch-size-boxes", 800.0, |_| ());
        for i in 0..Size::KINDS.len() {
            form(&mut h).size = i;
            frames(&mut h);
            let size = Size::KINDS[i];
            let (sides, unit) = match size {
                Size::Same | Size::Percent(_) => (0, None),
                Size::Fit(..) => (2, Some("batch-pixels")),
                Size::Crop(..) | Size::Stretch(..) => (2, Some("batch-px")),
                _ => (1, Some("batch-px")),
            };
            let boxes = h.painted.iter().filter(|(t, _)| t == "1920" || t == "1080").count();
            let units = ["batch-px", "batch-pixels"].map(|id| says(&h, id));
            assert_eq!((boxes, units), (sides, ["batch-px", "batch-pixels"].map(|id| unit == Some(id))), "{size:?}");
            let names = Size::KINDS.iter().filter(|k| says(&h, k.label())).count();
            assert_eq!((names, says(&h, size.label())), (1, true), "{size:?}: another size is shown");
            assert_eq!((says(&h, "batch-enlarge"), says(&h, "batch-filter")), (i != 0, i != 0), "{size:?}");
        }
        (form(&mut h).images, form(&mut h).videos) = (false, true);
        form(&mut h).size = 1;
        frames(&mut h);
        assert_eq!((says(&h, "batch-enlarge"), says(&h, "batch-filter")), (true, false), "videos");
    }

    /// With videos among the files the sizes for pictures only are in the list and cannot be chosen.
    #[test]
    #[cfg(unix)]
    fn with_videos_the_sizes_of_pictures_are_off() {
        // An FFmpeg that writes nothing, and known to before any click: the part of the videos
        // changed height while the real one was tried, and the window moved from under the pointer.
        if crate::audit_family_1::own_folder_with_ffmpeg("batch_page::rows::tests::with_videos_the_sizes_of_pictures_are_off", "exit 1") {
            return;
        }
        for videos in [false, true] {
            let mut h = window(&format!("batch-size-list-{videos}"), 1200.0, |f| f.videos = videos);
            h.until(|_| !videos || crate::ffmpeg::system_looked_up() && (crate::ffmpeg::program().is_none() || crate::ffmpeg::probed().is_some()), "FFmpeg tried");
            for (i, size) in Size::KINDS.into_iter().enumerate() {
                form(&mut h).size = usize::from(i == 0);
                frames(&mut h);
                let shown = Size::KINDS[usize::from(i == 0)].label();
                click(&mut h, shown);
                assert!(egui::Popup::is_any_open(&h.ctx) && Size::KINDS.iter().all(|k| says(&h, k.label())), "the list does not show every size");
                click(&mut h, size.label());
                assert_eq!(form(&mut h).size == i, !videos || size.for_videos(), "videos {videos}, {size:?}");
                if egui::Popup::is_any_open(&h.ctx) {
                    h.key(egui::Key::Escape);
                    frames(&mut h);
                }
                assert!(h.app.batch.is_some());
            }
        }
    }

    /// The box of the other folder and its sentence are there only once it is chosen.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_other_folder_only_when_chosen() {
        if own_folder("batch_page::rows::tests::the_other_folder_only_when_chosen") {
            return;
        }
        let mut h = window("batch-other-folder", 800.0, |_| ());
        for (id, there) in [("batch-same-folder", false), ("batch-other", true), ("batch-subfolder", false)] {
            click(&mut h, id);
            assert_eq!((says(&h, "batch-browse"), says(&h, "batch-other-hint")), (there, there), "{id}");
        }
    }

    /// Tab goes through the window from the top down and comes round again, each control once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_from_the_top_down() {
        if own_folder("batch_page::rows::tests::tab_from_the_top_down") {
            return;
        }
        let mut h = window("batch-tab", 800.0, |f| f.size = LONG);
        h.blur();
        let mut seen: Vec<(egui::Id, egui::Rect)> = Vec::new();
        loop {
            h.key(egui::Key::Tab);
            h.frame(Vec::new());
            let id = h.ctx.memory(|m| m.focused()).expect("nothing focused");
            let rect = h.ctx.read_response(id).unwrap().rect;
            if seen.first().is_some_and(|(first, _)| *first == id) {
                break;
            }
            assert!(seen.iter().all(|(other, _)| *other != id) && seen.len() < 30, "round and round: {seen:?}");
            if let Some((_, above)) = seen.last() {
                let row = (rect.center().y - above.center().y).abs() < 4.0;
                assert!(if row { rect.left() > above.left() } else { rect.top() > above.top() }, "{rect:?} after {above:?}");
            }
            seen.push((id, rect));
        }
        // Format and options; the turn; size, its box, enlarge, filter; the three places and the name
        // of the subfolder; Convert, Cancel.
        assert_eq!(seen.len(), 2 + 1 + 4 + 4 + 2, "{seen:?}");
    }

    /// The list of "Export drawing": every picture format but PDF, with SVG, DWG and DXF by name
    /// among the others.
    #[test]
    fn the_list_of_a_drawing() {
        let (usual, others) = drawing_entries();
        let names = |entries: Vec<Entry>| entries.into_iter().map(Entry::label).collect::<Vec<_>>();
        assert_eq!(names(usual), ["JPEG", "PNG", "WebP", "AVIF", "HEIC", "TIFF"]);
        assert_eq!(names(others), ["BMP", "DWG", "DXF", "Farbfeld", "GIF", "ICO", "OpenEXR", "PNM", "QOI", "Radiance HDR", "SVG", "TGA"]);
    }

    /// Convert… with each of its choices that show other fields, and Export drawing: every control
    /// has a name for a screen reader; Tab goes through those of the drawing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn every_control_has_a_name() {
        if own_folder("batch_page::rows::tests::every_control_has_a_name") {
            return;
        }
        let on = || crate::window_keys::modal("batch-ask");
        let mut h = window("batch-names", 800.0, |f| f.turn_open = true);
        for i in 0..Size::KINDS.len() {
            form(&mut h).size = i;
            frames(&mut h);
            crate::window_keys::controls_named(&mut h, &format!("Convert, {:?}", Size::KINDS[i]), on(), 8);
        }
        for format in [Format::Jpeg, Format::Pdf, Format::Avif, Format::Tiff] {
            let f = form(&mut h);
            (f.format, f.one_pdf, f.place) = (Some(format), true, Place::Other);
            frames(&mut h);
            crate::window_keys::controls_named(&mut h, &format!("Convert, {format:?} in another folder"), on(), 8);
        }
        let mut h = crate::viewer_keys_tests::showing("batch-drawing-names", "c.dxf");
        h.app.open_drawings(None);
        frames(&mut h);
        assert!(h.app.batch.is_some() && form(&mut h).drawing, "Export drawing did not open");
        crate::window_keys::tab_goes_through(&mut h, on(), |a| a.batch.is_some(), 6, true);
        form(&mut h).kept = Some(Drawn::Svg);
        frames(&mut h);
        crate::window_keys::controls_named(&mut h, "Export drawing, SVG", on(), 4);
    }
}
