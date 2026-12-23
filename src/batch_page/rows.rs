//! The rows of the window of Convert (`batch_page`): format, drawings, turn, size,
//! destination, and the buttons. Moved from `batch_page.rs` on 2026-11-14, unchanged.

use super::*;
use crate::confirm::FollowList;

/// The choices of the window; `Some(true)` Convert, `Some(false)` Cancel.
/// `names`: the subfolder's place is a folder of Windows, and takes a name with other capitals for
/// the same item (`Form::why_not`).
pub(super) fn form_ui(ui: &mut egui::Ui, f: &mut Form, dl: &mut crate::downloads::Slot, i18n: &I18n, names: (bool, bool)) -> Option<bool> {
    let t = |id| i18n.t(id);
    ui.spacing_mut().item_spacing.y = 6.0;
    // On a low screen the choices scroll, the buttons stay in view.
    let max = (ui.ctx().content_rect().height() - 170.0).max(200.0);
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
    ui.add_space(14.0);
    let why_not = f.why_not(names);
    if let Some(id) = why_not {
        crate::error_bar::hint(ui, &t(id));
        ui.add_space(4.0);
    }
    let mut answer = None;
    ui.horizontal(|ui| {
        let start = crate::theme::main_button(ui, t(f.titles().1));
        if ui.add_enabled(why_not.is_none(), start).clicked() {
            answer = Some(true);
        }
        if ui.button(t("delete-no")).clicked() {
            answer = Some(false);
        }
    });
    answer
}

/// The parts of the window, one under the other; `scroll`: it opens now, on its own part.
fn choices(ui: &mut egui::Ui, f: &mut Form, dl: &mut crate::downloads::Slot, i18n: &I18n, scroll: bool) {
    let t = |id| i18n.t(id);
    if let Some(job) = f.audio {
        section(ui, t("batch-video"), |ui| audio_rows(ui, dl, job, i18n));
        section(ui, t("batch-where"), |ui| where_rows(ui, f, i18n));
        return;
    }
    if f.drawing {
        section(ui, t("convert-format"), |ui| drawing_rows(ui, f, i18n));
        section(ui, t("batch-where"), |ui| where_rows(ui, f, i18n));
        return;
    }
    if f.images {
        section(ui, t("convert-format"), |ui| format_rows(ui, f, i18n));
    }
    if f.videos {
        section(ui, t("batch-video"), |ui| video_rows(ui, &mut f.video, dl, i18n));
    }
    if f.audios {
        section(ui, t("batch-sound"), |ui| sound_rows(ui, &mut f.sound, dl, i18n));
    }
    // Audio files have no picture to turn or resize.
    if !f.images && !f.videos {
        section(ui, t("batch-where"), |ui| where_rows(ui, f, i18n));
        return;
    }
    // Copied streams keep their turn and size: with videos only there is nothing to choose.
    let fixed = f.videos && !f.images && f.video.codec == Codec::Copy;
    ui.add_enabled_ui(!fixed, |ui| {
        // The size, with the turn above it (a picture's shape, after the format).
        if scroll && f.part == Part::Resize {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        section(ui, t("batch-turn"), |ui| turn_rows(ui, f, i18n));
        section(ui, t("batch-size"), |ui| size_rows(ui, f, i18n));
    });
    section(ui, t("batch-where"), |ui| where_rows(ui, f, i18n));
}

/// A part of the window: its title, then what is in it, set in a little.
fn section(ui: &mut egui::Ui, title: String, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(14.0);
    ui.label(egui::RichText::new(title).strong().size(15.0));
    ui.add_space(4.0);
    ui.indent(ui.next_auto_id(), add);
}

fn format_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let label = |format: Option<Format>| format.map_or_else(|| t("batch-same-format"), |f| f.label().to_string());
    egui::ComboBox::from_id_salt("batch-format").selected_text(label(f.format)).show_list(ui, |ui| {
        crate::confirm::choice(ui, &mut f.format, None, t("batch-same-format"));
        crate::convert::format_entries(ui, Format::listed(), |ui, format| _ = crate::convert::format_entry(ui, &mut f.format, Some(format), format, i18n));
    });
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
    });
    if let Some(kept) = f.kept {
        ui.weak(t(if kept == Drawn::Svg { "drawing-svg-hint" } else { "drawing-cad-hint" }));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(t("drawing-side"));
        ui.add(egui::DragValue::new(&mut f.side).range(MIN_SIDE..=MAX_SIDE));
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

fn turn_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.horizontal_wrapped(|ui| {
        for (q, id) in [(0, "batch-turn-none"), (1, "batch-turn-cw"), (2, "batch-turn-180"), (3, "batch-turn-ccw")] {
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

fn size_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    for i in 0..f.sizes.len() {
        // Videos are resized only by percent or into a box (`Size::for_videos`).
        let on = !f.videos || f.sizes[i].for_videos();
        let row = ui.add_enabled_ui(on, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut f.size, i, t(f.sizes[i].label()));
                size_fields(ui, &mut f.sizes[i], f.size == i, false, i18n);
            })
        });
        row.response.on_disabled_hover_text(t("batch-size-images-only"));
    }
    ui.add_space(4.0);
    ui.add_enabled_ui(f.size != 0, |ui| {
        ui.checkbox(&mut f.enlarge, t("batch-enlarge"));
        if !f.images {
            return;
        }
        egui::ComboBox::from_label(t("batch-filter")).selected_text(t(f.filter.label())).show_list(ui, |ui| {
            for filter in Filter::ALL {
                crate::confirm::choice(ui, &mut f.filter, filter, t(filter.label()));
            }
        });
    });
}

/// The measures of `size`, to change (`on`): a percent, one side or a box, in pixels. Also in
/// the Options, for the presets of Resize (`options`: what is typed counts on Enter or leaving
/// the box, as in every box of the Options, `app_dialogs::typed`).
pub(crate) fn size_fields(ui: &mut egui::Ui, size: &mut Size, on: bool, options: bool, i18n: &I18n) {
    fn field(d: egui::DragValue<'_>, options: bool) -> egui::DragValue<'_> {
        if options { crate::app_dialogs::typed(d) } else { d }
    }
    let side = |ui: &mut egui::Ui, v: &mut u32| ui.add_enabled(on, field(egui::DragValue::new(v).range(1..=65535), options));
    // Only a box keeps the proportions.
    let unit = i18n.t(if matches!(size, Size::Fit(..)) { "batch-pixels" } else { "batch-px" });
    match size {
        Size::Same => {}
        Size::Percent(p) => {
            ui.add_enabled(on, field(egui::DragValue::new(p).range(1..=1000).suffix(crate::human::suffix(i18n, "unit-percent")), options));
        }
        Size::Long(n) | Size::Short(n) | Size::Width(n) | Size::Height(n) => {
            side(ui, n);
            ui.label(unit);
        }
        Size::Fit(w, h) | Size::Crop(w, h) | Size::Stretch(w, h) => {
            side(ui, w);
            ui.label("×");
            side(ui, h);
            ui.label(unit);
        }
    }
}

fn where_rows(ui: &mut egui::Ui, f: &mut Form, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.radio_value(&mut f.place, Place::Next, t("batch-same-folder"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut f.place, Place::Sub, t("batch-subfolder"));
        ui.add_enabled(f.place == Place::Sub, egui::TextEdit::singleline(&mut f.sub_name).desired_width(200.0));
    });
    ui.radio_value(&mut f.place, Place::Other, t("batch-other"));
    ui.add_enabled_ui(f.place == Place::Other, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut f.other).desired_width(360.0));
            if ui.button(t("batch-browse")).clicked() {
                f.browse = true;
            }
        });
        ui.weak(t("batch-other-hint"));
    });
    ui.add_space(4.0);
    ui.weak(t("batch-keep"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With choices under the edge, a bar beside them says so without the pointer over it: at a
    /// height of 800 in every format, with the options of a PDF or without; none when the window is tall
    /// enough for them all.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_bar_when_there_is_more() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("batch_page::rows::tests::a_bar_when_there_is_more") {
            return;
        }
        for (format, one, height, more) in [(Format::Jpeg, false, 800.0, true), (Format::Pdf, true, 800.0, true), (Format::Pdf, true, 1080.0, false)] {
            let mut h = Harness::new(&folder(&format!("batch-bar-{format:?}-{height}"), &["a.png", "b.png"]));
            h.keep_painted = true;
            h.size.y = height;
            h.app.select_all();
            h.app.open_batch(None);
            h.app.batch_form.as_mut().unwrap().as_pdf(one);
            h.app.batch_form.as_mut().unwrap().format = Some(format);
            for _ in 0..4 {
                h.frame(Vec::new());
            }
            let last = h.app.i18n.t("batch-keep");
            let inside = egui::Rect::from_center_size(egui::pos2(h.size.x / 2.0, height / 2.0), egui::vec2(700.0, height));
            // The bar and its handle, of any colour: the window may still be fading in.
            let bar = h.shapes.iter().filter(|s| matches!(s, egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.height() > 100.0 && r.rect.width() < 20.0 && inside.contains_rect(r.rect))).count();
            assert_eq!((h.visible(&last), bar), (!more, 2 * usize::from(more)), "{format:?}, {height}");
            // The buttons under the choices stay on the screen.
            assert!(h.visible(&h.app.i18n.t("delete-no")), "{format:?}, {height}");
        }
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
}
