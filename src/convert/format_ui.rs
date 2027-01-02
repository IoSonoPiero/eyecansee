//! The format of Save as… and its options: quality, colour detail, compression, metadata. The
//! options are also those of Convert… (`batch_page`).

use eframe::egui;

use super::measures::Columns;
use super::{Window, keeps_hdr};
use crate::batch::renamed;
use crate::confirm::FollowList;
use crate::encode::pdf::Paper;
use crate::encode::{Chroma, Format, Options, Original, PngFilter, TiffCompression};
use crate::i18n::I18n;
use crate::meta_strip::Keep;

/// Where the name of a control goes: after it, or before it, in a column of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Names {
    /// The options of Convert….
    After,
    /// The panel of Save as….
    Before(Columns),
}

/// "Quality:", the name of a control as written before it.
pub(super) fn before(i18n: &I18n, name: &str) -> String {
    i18n.t_plain("convert-named", &[("name", name)])
}

/// The width of `text` on one line.
pub(super) fn wide(ui: &egui::Ui, text: &str) -> f32 {
    egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x
}

/// A control with its name before it, in the column `c` gives it, or above it when it gives none.
/// `add` draws the control, and is given its label.
fn named<R>(ui: &mut egui::Ui, c: Columns, name: String, add: impl FnOnce(&mut egui::Ui, &egui::Response) -> R) -> R {
    if c.names <= 0.0 {
        let label = ui.label(name);
        return ui.horizontal(|ui| add(ui, &label)).inner;
    }
    // In the middle of the row, as the text of the control; a long name goes on two lines.
    let tall = egui::WidgetText::from(name.as_str()).into_galley(ui, Some(egui::TextWrapMode::Wrap), c.names, egui::TextStyle::Body).size().y;
    let above = ((ui.spacing().interact_size.y - tall) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        let label = ui.vertical(|ui| {
            ui.set_width(c.names);
            ui.add_space(above);
            ui.add(egui::Label::new(name).wrap())
        });
        add(ui, &label.inner)
    })
    .inner
}

/// A list as wide as its column whatever is chosen, its text cut rather than past the edge.
fn box_in(id: &str, c: Columns, shown: impl Into<egui::WidgetText>) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(id).width(c.field).truncate().selected_text(shown)
}

/// The output format; the name takes its extension.
pub(super) fn format_choice(ui: &mut egui::Ui, w: &mut Window, c: Columns, i18n: &I18n) {
    let o = &mut w.options;
    let was = o.format;
    named(ui, c, before(i18n, &i18n.t("convert-format")), |ui, label| {
        let list = box_in("convert-format", c, o.format.label()).show_list(ui, |ui| {
            format_entries(ui, Format::listed(), |ui, f| _ = format_entry(ui, &mut o.format, f, f, i18n));
        });
        list.response.labelled_by(label.id);
    });
    if o.format != was {
        w.name = renamed(&w.name, o.format);
    }
}

/// The entries of a list of output formats (`Format::listed`): the most used, a line, the others.
/// The line takes neither the keyboard nor a click.
pub(crate) fn format_entries<T>(ui: &mut egui::Ui, (usual, others): (Vec<T>, Vec<T>), mut entry: impl FnMut(&mut egui::Ui, T)) {
    for e in usual {
        entry(ui, e);
    }
    ui.separator();
    for e in others {
        entry(ui, e);
    }
}

/// The entry of `f` in a list of formats (`value` its choice there). HEIC, written by FFmpeg
/// (#388): "HEIC (needs FFmpeg)", greyed, when no FFmpeg here can and the downloaded one would
/// (choosing it offers it, `App::heic_needs_ffmpeg`); off while FFmpeg is tried (its plain name:
/// it may be there) or when none can be.
pub(crate) fn format_entry<V: PartialEq>(ui: &mut egui::Ui, current: &mut V, value: V, f: Format, i18n: &I18n) -> egui::Response {
    use crate::heic_write::State;
    let state = (f == Format::Heic).then(|| {
        let ctx = ui.ctx().clone();
        crate::heic_write::start_probe(move || ctx.request_repaint());
        crate::heic_write::state()
    });
    let text = format_text(state, f, i18n);
    let on = state.is_none_or(|s| matches!(s, State::Ready | State::Download));
    let r = ui.add_enabled_ui(on, |ui| crate::confirm::choice(ui, current, value, text)).inner;
    match state.and_then(|s| crate::heic_write::why_off(s, crate::engine::choice())) {
        Some(id) => r.on_disabled_hover_text(i18n.t(id)),
        None => r,
    }
}

/// What `format_entry` says of `f`, `state` that of HEIC.
fn format_text(state: Option<crate::heic_write::State>, f: Format, i18n: &I18n) -> egui::WidgetText {
    use crate::heic_write::State;
    match state {
        Some(State::Ready | State::Checking) | None => f.label().into(),
        Some(_) => egui::RichText::new(i18n.t("convert-heic-needs-ffmpeg")).weak().into(),
    }
}

/// HEIC remembered but not yet known to be writable when the picture came (`Window::heic_later`):
/// chosen once FFmpeg writes it, unless the format was changed meanwhile; forgotten when it cannot.
pub(super) fn heic_when_ready(w: &mut Window, state: crate::heic_write::State) {
    use crate::heic_write::State;
    let Some(proposed) = w.heic_later else { return };
    match state {
        State::Checking => {}
        State::Ready if w.options.format == proposed => {
            w.heic_later = None;
            w.choose(Format::Heic);
        }
        _ => w.heic_later = None,
    }
}

/// A slider of whole numbers with its name, its marks and its value; `hint` under the pointer.
fn whole<T: egui::emath::Numeric>(ui: &mut egui::Ui, v: &mut T, range: std::ops::RangeInclusive<T>, names: Names, name: String, hint: Option<&str>, i18n: &I18n) {
    let marks = crate::ticked::Marks::whole(&range);
    let slider = egui::Slider::new(v, range);
    let hint = |r: egui::Response| hint.map(|id| r.on_hover_text(i18n.t(id)));
    match names {
        Names::After => _ = hint(crate::ticked::add(ui, slider.text(name), &marks)),
        Names::Before(c) => named(ui, c, before(i18n, &name), |ui, label| {
            // With the number after it, as wide as a list.
            ui.spacing_mut().slider_width = c.field - ui.spacing().item_spacing.x - ui.spacing().interact_size.x;
            let r = crate::ticked::add(ui, slider, &marks).labelled_by(label.id);
            hint(r);
            hint(label.clone());
        }),
    }
}

fn quality(ui: &mut egui::Ui, v: &mut u8, names: Names, i18n: &I18n) {
    whole(ui, v, 1..=100, names, i18n.t("convert-quality"), None, i18n);
}

/// A drop-down list with its name, that of the text `id`.
fn list<V: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut V, entries: Vec<(V, String)>, names: Names, id: &str, i18n: &I18n) {
    let shown = entries.iter().find(|(v, _)| v == current).map(|(_, l)| l.clone()).unwrap_or_default();
    let choices = |ui: &mut egui::Ui| {
        for (v, label) in entries {
            crate::confirm::choice(ui, current, v, label);
        }
    };
    match names {
        Names::After => _ = egui::ComboBox::from_label(i18n.t(id)).selected_text(shown).show_list(ui, choices),
        Names::Before(c) => named(ui, c, before(i18n, &i18n.t(id)), |ui, label| _ = box_in(id, c, shown).show_list(ui, choices).response.labelled_by(label.id)),
    }
}

/// Lossy or lossless, side by side; with the names before the controls, under these.
fn lossless_choice(ui: &mut egui::Ui, lossless: &mut bool, names: Names, i18n: &I18n) {
    ui.horizontal(|ui| {
        if let Names::Before(c) = names
            && c.names > 0.0
        {
            ui.add_space(c.names + ui.spacing().item_spacing.x);
        }
        ui.radio_value(lossless, false, i18n.t("convert-lossy"));
        ui.radio_value(lossless, true, i18n.t("convert-lossless-mode"));
    });
}

/// What the format does to an image with transparency (`alpha`) or larger than an icon (`big`).
pub(super) fn format_note(o: &Options, alpha: bool, big: bool, i18n: &I18n) -> Option<String> {
    let id = match o.format {
        Format::Jpeg | Format::Hdr if alpha => "convert-on-white",
        // A PDF may keep it.
        Format::Pdf if alpha && !o.pdf_lossless => "convert-pdf-on-white",
        Format::Ico if big => "convert-ico-reduced",
        _ => return None,
    };
    Some(i18n.t(id))
}

/// The formats of `options`: the others have nothing to choose but the metadata.
pub(super) fn has_options(f: Format) -> bool {
    !matches!(f, Format::Bmp | Format::Qoi | Format::Ico | Format::Pnm | Format::Exr | Format::Hdr | Format::Farbfeld)
}

/// The options of the chosen format's encoder in Convert…, for an image with transparency (`alpha`)
/// or larger than an icon (`big`); with several images, as if they all were.
pub(crate) fn format_options(ui: &mut egui::Ui, o: &mut Options, alpha: bool, big: bool, i18n: &I18n) {
    if let Some(note) = format_note(o, alpha, big, i18n) {
        ui.weak(note);
    }
    options(ui, o, alpha, Names::After, i18n);
}

/// The options of the chosen format's encoder, for an image with transparency or not (`alpha`).
pub(super) fn options(ui: &mut egui::Ui, o: &mut Options, alpha: bool, names: Names, i18n: &I18n) {
    let t = |id| i18n.t(id);
    match o.format {
        Format::Jpeg => jpeg_options(ui, o, names, i18n),
        Format::Png => png_options(ui, o, names, i18n),
        Format::Webp => webp_options(ui, o, names, i18n),
        Format::Avif => {
            quality(ui, &mut o.avif_quality, names, i18n);
            if alpha {
                whole(ui, &mut o.avif_alpha_quality, 1..=100, names, t("convert-alpha-quality"), None, i18n);
            }
            whole(ui, &mut o.avif_speed, 1..=10, names, t("convert-speed"), Some("convert-speed-hint"), i18n);
            ui.checkbox(&mut o.avif_ten_bit, t("convert-ten-bit"));
            ui.checkbox(&mut o.avif_rgb, t("convert-avif-rgb"));
        }
        Format::Heic => {
            quality(ui, &mut o.heic_quality, names, i18n);
            ui.add_enabled(crate::heic_write::ready().is_some_and(|r| r.ten_bit), egui::Checkbox::new(&mut o.heic_ten_bit, t("convert-ten-bit")));
        }
        Format::Tiff => tiff_options(ui, o, names, i18n),
        Format::Pdf => pdf_options(ui, o, names, i18n),
        Format::Gif => whole(ui, &mut o.gif_quality, 1..=30, names, t("convert-gif-quality"), None, i18n),
        Format::Tga => _ = ui.checkbox(&mut o.tga_rle, t("convert-tga-rle")),
        Format::Bmp | Format::Qoi | Format::Ico | Format::Pnm | Format::Exr | Format::Hdr | Format::Farbfeld => {}
    }
}

fn jpeg_options(ui: &mut egui::Ui, o: &mut Options, names: Names, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.add_enabled_ui(!o.jpeg_lossless, |ui| {
        quality(ui, &mut o.jpeg_quality, names, i18n);
        chroma(ui, o, names, i18n);
    });
    ui.checkbox(&mut o.progressive, t("convert-progressive"));
    ui.checkbox(&mut o.optimize, t("convert-optimize"));
    ui.checkbox(&mut o.arithmetic, t("convert-arithmetic"));
    ui.checkbox(&mut o.jpeg_lossless, t("convert-jpeg-lossless"));
}

/// The colour detail of a JPEG file, or of the pictures of a PDF.
fn chroma(ui: &mut egui::Ui, o: &mut Options, names: Names, i18n: &I18n) {
    let kinds = [(Chroma::Full, "convert-chroma-full"), (Chroma::Half, "convert-chroma-half"), (Chroma::Quarter, "convert-chroma-quarter"), (Chroma::Grey, "convert-chroma-grey")];
    list(ui, &mut o.chroma, kinds.map(|(c, id)| (c, i18n.t(id))).into(), names, "convert-chroma", i18n);
}

/// The page, then as WebP: lossy, as a JPEG, or lossless.
fn pdf_options(ui: &mut egui::Ui, o: &mut Options, names: Names, i18n: &I18n) {
    let label = |p: Paper| match p {
        Paper::A4 => "A4".to_string(),
        Paper::A3 => "A3".to_string(),
        Paper::Letter => "Letter".to_string(),
        Paper::Image => i18n.t("convert-pdf-paper-image"),
    };
    list(ui, &mut o.pdf_paper, Paper::ALL.into_iter().map(|p| (p, label(p))).collect(), names, "convert-pdf-page", i18n);
    lossless_choice(ui, &mut o.pdf_lossless, names, i18n);
    if !o.pdf_lossless {
        quality(ui, &mut o.jpeg_quality, names, i18n);
        chroma(ui, o, names, i18n);
    }
}

fn png_options(ui: &mut egui::Ui, o: &mut Options, names: Names, i18n: &I18n) {
    let t = |id| i18n.t(id);
    whole(ui, &mut o.png_level, 0..=9, names, t("convert-png-level"), None, i18n);
    let filters = vec![
        (PngFilter::Adaptive, t("convert-filter-adaptive")),
        (PngFilter::None, t("convert-none")),
        (PngFilter::Sub, "Sub".to_string()),
        (PngFilter::Up, "Up".to_string()),
        (PngFilter::Avg, t("convert-filter-average")),
        (PngFilter::Paeth, "Paeth".to_string()),
    ];
    list(ui, &mut o.png_filter, filters, names, "convert-png-filter", i18n);
}

fn webp_options(ui: &mut egui::Ui, o: &mut Options, names: Names, i18n: &I18n) {
    let t = |id| i18n.t(id);
    lossless_choice(ui, &mut o.webp_lossless, names, i18n);
    if o.webp_lossless {
        whole(ui, &mut o.near_lossless, 0..=100, names, t("convert-near-lossless"), None, i18n);
    } else {
        quality(ui, &mut o.webp_quality, names, i18n);
        ui.checkbox(&mut o.sharp_yuv, t("convert-sharp-yuv"));
    }
    whole(ui, &mut o.webp_effort, 0..=6, names, t("convert-effort"), Some("convert-speed-hint"), i18n);
}

fn tiff_options(ui: &mut egui::Ui, o: &mut Options, names: Names, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let kinds = vec![
        (TiffCompression::None, t("convert-none")),
        (TiffCompression::Lzw, "LZW".to_string()),
        (TiffCompression::DeflateFast, t("convert-deflate-fast")),
        (TiffCompression::Deflate, "Deflate".to_string()),
        (TiffCompression::DeflateBest, t("convert-deflate-best")),
        (TiffCompression::PackBits, "PackBits".to_string()),
    ];
    list(ui, &mut o.tiff, kinds, names, "convert-compression", i18n);
    let predictor = matches!(o.tiff, TiffCompression::Lzw | TiffCompression::DeflateFast | TiffCompression::Deflate | TiffCompression::DeflateBest);
    ui.add_enabled(predictor, egui::Checkbox::new(&mut o.tiff_predictor, t("convert-predictor")));
}

/// What the new file keeps of the original's metadata (#55), as a list, in Convert and the
/// editor's confirmation.
/// In a narrow column the name goes under the list, and the list's text is cut rather than the
/// list going past the window's edge (G2, 30/11).
pub(crate) fn meta_choice(ui: &mut egui::Ui, keep: &mut Keep, i18n: &I18n) -> egui::Response {
    let name = i18n.t("meta-keep");
    let wide = ui.painter().layout_no_wrap(name.clone(), egui::TextStyle::Body.resolve(ui.style()), egui::Color32::WHITE).size().x;
    let mut under = false;
    let list = ui
        .horizontal(|ui| {
            let list = egui::ComboBox::from_id_salt("meta-keep").selected_text(i18n.t(keep.label())).truncate().show_list(ui, |ui| {
                for k in Keep::ALL {
                    crate::confirm::choice(ui, keep, k, i18n.t(k.label()));
                }
            });
            let list = list.response.accessible_name(name.as_str());
            under = ui.available_width() < wide + ui.spacing().item_spacing.x;
            if !under {
                ui.label(name.as_str()).on_hover_text(i18n.t("meta-keep-hint"));
            }
            list
        })
        .inner;
    if under {
        ui.label(name.as_str()).on_hover_text(i18n.t("meta-keep-hint"));
    }
    list
}

/// The metadata kept, in Save as…: the list, or for a format that holds none, or only the
/// resolution (BMP), a box. Greyed when there is nothing to choose, with why under the pointer.
pub(super) fn meta_row(ui: &mut egui::Ui, o: &mut Options, original: &Original, c: Columns, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let (can_meta, hint) = original.meta_box(o.format);
    // A format with metadata: all, all but the place, or only the colour profile (#55). A BMP
    // holds only the resolution: kept or not.
    let r = if o.format.holds_meta() {
        ui.add_enabled_ui(can_meta, |ui| {
            named(ui, c, before(i18n, &t("meta-keep")), |ui, label| {
                label.clone().on_hover_text(t("meta-keep-hint"));
                let list = box_in("meta-keep", c, t(o.meta.label())).show_list(ui, |ui| {
                    for k in Keep::ALL {
                        crate::confirm::choice(ui, &mut o.meta, k, t(k.label()));
                    }
                });
                list.response.labelled_by(label.id);
            });
        })
        .response
    } else {
        let mut keep = o.meta != Keep::Nothing;
        let r = ui.add_enabled(can_meta, egui::Checkbox::new(&mut keep, t(o.format.meta_label())));
        if r.changed() {
            o.meta = if keep { Keep::All } else { Keep::Nothing };
        }
        r
    };
    if let Some(hint) = hint {
        r.on_hover_text(t(hint)).on_disabled_hover_text(t(hint));
    }
}

/// Whether the new file has the very pixels of the original, or fewer bits for them (D498: said as
/// the editor does; from 32 bits to 16, nothing), or how many colours a GIF has.
pub(super) fn loss_note(o: &Options, original: &Original, i18n: &I18n) -> Option<String> {
    let lossless = match o.format {
        Format::Png | Format::Tiff | Format::Bmp | Format::Qoi | Format::Tga | Format::Pnm | Format::Exr | Format::Farbfeld => true,
        Format::Ico => original.image.width().max(original.image.height()) <= crate::encode::ICO_SIDE,
        Format::Webp => o.webp_lossless && o.near_lossless == 100,
        Format::Jpeg => o.jpeg_lossless,
        Format::Pdf => o.pdf_lossless,
        _ => false,
    };
    match o.format {
        _ if lossless => match crate::encode::fewer_bits(&original.image, o.format) {
            // `meta_alerts` says what changes.
            None if original.dims(o.format) => None,
            None => Some(i18n.t("convert-lossless")),
            Some(8) => Some(i18n.t_plain("edit-loss-8bit", &[])),
            Some(_) => None,
        },
        Format::Gif => Some(i18n.t("convert-gif")),
        _ => None,
    }
}

/// What of the original's metadata the user may not expect: the place still in the new file of a
/// picture with something covered (`covered`), an Ultra HDR photo that loses its HDR. Of an OpenEXR, HDR
/// or PFM file, that what is over white is made less bright.
pub(super) fn meta_alerts(o: &Options, original: &Original, w: &Window, i18n: &I18n) -> Vec<String> {
    let mut out = Vec::new();
    let has_place = || match w.place_seen.get() {
        Some((of, seen)) if of == o.format => seen,
        _ => {
            let seen = original.has_place(o.format);
            w.place_seen.set(Some((o.format, seen)));
            seen
        }
    };
    // A cover box of the editor hides pixels, not where the photo was taken (#359).
    if original.meta_box(o.format).0 && o.format.holds_meta() && crate::meta_strip::warn_place(w.covered, o.meta, has_place) {
        out.push(i18n.t("edit-place-kept"));
    }
    if original.hdr.is_some() && !keeps_hdr(o) {
        out.push(i18n.t("convert-ultra-hdr-lost"));
    }
    if original.dims(o.format) {
        out.push(i18n.t_plain("convert-over-white", &[]));
    }
    out
}

#[cfg(all(test, unix))]
mod tests {
    use eframe::egui;

    use crate::audit_family_1::{Harness, folder, own_folder_with_ffmpeg};
    use crate::encode::{Format, Options, Original};
    use crate::heic_write::State;
    use crate::i18n::I18n;

    /// HEIC while the FFmpeg of this computer is tried is not said to need one: it may be there.
    #[test]
    fn heic_while_ffmpeg_is_tried() {
        let i18n = I18n::new("en");
        let said = |state| super::format_text(state, Format::Heic, &i18n).text().to_string();
        assert_eq!([said(Some(State::Checking)), said(Some(State::Ready)), said(None)], ["HEIC"; 3]);
        assert_eq!([said(Some(State::Download)), said(Some(State::Unavailable))], [i18n.t("convert-heic-needs-ffmpeg"), i18n.t("convert-heic-needs-ffmpeg")]);
    }

    /// The new file without loss of a picture with more than 8 bits per colour: "the same pixels"
    /// only where they are; with 8 bits, the words of the editor (D498).
    #[test]
    fn fewer_bits_are_not_the_same_pixels() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let said = |image: image::DynamicImage, format| super::loss_note(&Options { format, jpeg_lossless: true, webp_lossless: true, pdf_lossless: true, ..Options::default() }, &Original::with_meta(image, &[]), &i18n);
            let (same, eight) = (Some(i18n.t("convert-lossless")), Some(i18n.t_plain("edit-loss-8bit", &[])));
            assert!(eight.as_ref().is_some_and(|t| t.contains('8') && !t.contains('*')), "{eight:?}");
            for format in [Format::Png, Format::Tiff, Format::Exr, Format::Pdf] {
                assert_eq!(said(image::DynamicImage::new_rgb16(4, 3), format), same, "{format:?}");
            }
            for format in [Format::Bmp, Format::Qoi, Format::Webp, Format::Jpeg, Format::Tga] {
                assert_eq!(said(image::DynamicImage::new_rgb16(4, 3), format), eight, "{format:?}");
                assert_eq!(said(image::DynamicImage::new_rgb8(4, 3), format), same, "{format:?}");
            }
            // From 32 bits to 16: neither.
            assert_eq!(said(image::DynamicImage::new_rgb32f(4, 3), Format::Farbfeld), None);
        }
    }

    /// The control that has the keyboard: its text, seen whole on screen. With a list open only
    /// the list's texts count (painted last, all with its clip), not those of the window behind it.
    fn focused(h: &Harness) -> Option<String> {
        let r = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id))?.rect;
        let list = h.painted_clip.last().filter(|_| egui::Popup::is_any_open(&h.ctx));
        let shown = h.painted.iter().zip(&h.painted_clip).rev().find(|((_, t), clip)| r.contains(t.center()) && clip.expand(0.5).contains_rect(*t) && list.is_none_or(|l| l == *clip));
        shown.map(|((text, _), _)| text.clone())
    }

    /// `key`, then some frames: the focus moves, the list scrolls to it (animated).
    fn press(h: &mut Harness, key: egui::Key) {
        h.key(key);
        for i in 0..40 {
            h.frame(Vec::new());
            if i > 1 && focused(h).is_some() {
                break;
            }
        }
    }

    /// The list that shows `chosen` opened with the keyboard: Tab to it, then Space.
    fn open(h: &mut Harness, chosen: &str) {
        for _ in 0..60 {
            press(h, egui::Key::Tab);
            // The box, not its name nor a line of text that says the same.
            if focused(h).as_deref() == Some(chosen) {
                press(h, egui::Key::Space);
                if egui::Popup::is_any_open(&h.ctx) {
                    return;
                }
            }
        }
        panic!("no list that shows {chosen}: {:?}", h.painted);
    }

    /// The list open on `chosen`, its first entry, walked with ↓ to the end and back with ↑: it has
    /// `names`, each seen when the keyboard is on it, and a line above `after`, on which the
    /// keyboard never stops. Esc leaves the choice as it was. `heic`: whether HEIC can be chosen;
    /// when it cannot the keyboard goes over it, and it stays in its place.
    fn walk(h: &mut Harness, chosen: &str, names: &[&str], after: &str, heic: bool) {
        open(h, chosen);
        let at = |h: &Harness, name: &str| h.painted.iter().rev().find(|(t, _)| t.starts_with(name)).map(|(_, r)| r.center().y).unwrap_or_else(|| panic!("{name} not drawn"));
        let (avif, heic_at, tiff) = (at(h, "AVIF"), at(h, "HEIC"), at(h, "TIFF"));
        assert!(avif < heic_at && heic_at < tiff, "HEIC in its place: {avif} {heic_at} {tiff}");
        let mut names: Vec<&str> = names.iter().copied().filter(|n| heic || !n.starts_with("HEIC")).collect();
        let short = |t: String| if t.starts_with("HEIC") { "HEIC".to_string() } else { t };
        for back in [false, true] {
            let key = if back { egui::Key::ArrowUp } else { egui::Key::ArrowDown };
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    press(h, key);
                }
                assert_eq!(focused(h).map(short).as_deref(), Some(*name), "{key:?}, entry {i} of {names:?}");
                if !back && *name == after {
                    // The line, across the list, between this entry and the one above.
                    let above = at(h, names[i - 1]);
                    let line = h.shapes.iter().filter(|s| matches!(s, egui::Shape::LineSegment { points: [a, b], .. } if a.y == b.y && a.y > above && a.y < at(h, after) && b.x - a.x > 50.0)).count();
                    assert_eq!(line, 1, "the line above {after}");
                }
            }
            names.reverse();
        }
        // Home and End, not keys of egui's lists, leave the keyboard on an entry.
        for key in [egui::Key::End, egui::Key::Home] {
            press(h, key);
            assert!(focused(h).is_some_and(|t| names.contains(&short(t).as_str())), "{key:?}");
        }
        press(h, egui::Key::Escape);
        assert!(!egui::Popup::is_any_open(&h.ctx));
    }

    /// Save as, Convert and Export drawing in a small window, with HEIC offered (FFmpeg to download)
    /// and off (the system's only, which cannot): the three lists have the same order, walked
    /// with the arrows, and the formats chosen before stay.
    #[test]
    fn the_lists_with_the_keyboard() {
        // An FFmpeg that writes nothing.
        if own_folder_with_ffmpeg("convert::format_ui::tests::the_lists_with_the_keyboard", "exit 1") {
            return;
        }
        let usual = ["JPEG", "PNG", "WebP", "AVIF", "HEIC", "TIFF", "PDF"];
        let others = ["BMP", "Farbfeld", "GIF", "ICO", "OpenEXR", "PNM", "QOI", "Radiance HDR", "TGA"];
        let all = [&usual[..], &others].concat();
        let mut h = Harness::new(&folder("format-lists", &["a.png", "b.png", "flat.dxf"]));
        h.keep_painted = true;
        h.size = egui::vec2(675.0, 550.0);
        let path = |h: &Harness, name: &str| h.app.files().iter().find(|f| f.path.ends_with(name)).unwrap().path.clone();
        crate::heic_write::start_probe(|| {});
        h.until(|_| crate::heic_write::state() != State::Checking, "FFmpeg tried");
        for engine in [crate::settings::EngineChoice::SystemIfRecent, crate::settings::EngineChoice::System] {
            crate::engine::set_choice(engine);
            crate::heic_write::start_probe(|| {});
            h.until(|_| crate::heic_write::state() != State::Checking, "FFmpeg tried");
            let heic = crate::heic_write::state() == State::Download;
            let a = path(&h, "a.png");
            h.app.open_convert(Some(a));
            h.app.convert.as_mut().unwrap().choose(Format::Jpeg);
            h.until(|app| app.convert.as_ref().is_some_and(super::Window::result_ready), "the picture encoded");
            walk(&mut h, "JPEG", &all, "BMP", heic);
            assert_eq!(h.app.convert.take().unwrap().options.format, Format::Jpeg);

            h.app.select_all();
            let (a, dxf) = (path(&h, "a.png"), path(&h, "flat.dxf"));
            h.app.open_batch(Some(a));
            h.app.batch_form.as_mut().unwrap().format = None;
            let same = h.app.i18n.t("batch-same-format");
            walk(&mut h, &same, &[&[same.as_str()][..], &all].concat(), "BMP", heic);
            assert_eq!(h.app.batch_form.as_ref().unwrap().format, None);
            press(&mut h, egui::Key::Escape);

            h.app.open_drawings(Some(dxf));
            h.app.batch_form.as_mut().unwrap().format = Some(Format::Jpeg);
            let drawing = [&usual[..6], &["BMP", "DWG", "DXF", "Farbfeld", "GIF", "ICO", "OpenEXR", "PNM", "QOI", "Radiance HDR", "SVG", "TGA"]].concat();
            walk(&mut h, "JPEG", &drawing, "BMP", heic);
            assert_eq!(h.app.batch_form.as_ref().unwrap().format, Some(Format::Jpeg));
            press(&mut h, egui::Key::Escape);
        }
    }
}
