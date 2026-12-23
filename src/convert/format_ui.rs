//! The format of Save as… and its options: quality, colour detail, compression, metadata. The
//! options are also those of Convert… (`batch_page`).

use eframe::egui;

use super::{Window, keeps_hdr};
use crate::batch::with_ext;
use crate::encode::pdf::Paper;
use crate::encode::{Chroma, Format, Options, Original, PngFilter, TiffCompression};
use crate::i18n::I18n;
use crate::meta_strip::Keep;
use crate::confirm::FollowList;

/// The output format; the name takes its extension.
pub(super) fn format_choice(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
    let o = &mut w.options;
    let before = o.format;
    egui::ComboBox::from_label(i18n.t("convert-format")).selected_text(o.format.label()).show_list(ui, |ui| {
        for f in Format::ALL {
            format_entry(ui, &mut o.format, f, f, i18n);
        }
    });
    if o.format != before {
        w.name = with_ext(&w.name, o.format);
    }
}

/// The entry of `f` in a list of formats (`value` its choice there). HEIC, written by FFmpeg
/// (#388): "HEIC (needs FFmpeg)", greyed, when no FFmpeg here can and the downloaded one would
/// (choosing it offers it, `App::heic_needs_ffmpeg`); off while FFmpeg is tried or when none can be.
pub(crate) fn format_entry<V: PartialEq>(ui: &mut egui::Ui, current: &mut V, value: V, f: Format, i18n: &I18n) -> egui::Response {
    use crate::heic_write::State;
    let state = (f == Format::Heic).then(|| {
        let ctx = ui.ctx().clone();
        crate::heic_write::start_probe(move || ctx.request_repaint());
        crate::heic_write::state()
    });
    let text = match state {
        Some(State::Ready) | None => egui::WidgetText::from(f.label()),
        Some(_) => egui::RichText::new(i18n.t("convert-heic-needs-ffmpeg")).weak().into(),
    };
    let on = state.is_none_or(|s| matches!(s, State::Ready | State::Download));
    let r = ui.add_enabled_ui(on, |ui| crate::confirm::choice(ui, current, value, text)).inner;
    match state.and_then(|s| crate::heic_write::why_off(s, crate::engine::choice())) {
        Some(id) => r.on_disabled_hover_text(i18n.t(id)),
        None => r,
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

/// A slider of whole numbers with its name, its marks and its value.
fn whole<T: egui::emath::Numeric>(ui: &mut egui::Ui, v: &mut T, range: std::ops::RangeInclusive<T>, label: String) -> egui::Response {
    let marks = crate::ticked::Marks::whole(&range);
    crate::ticked::add(ui, egui::Slider::new(v, range).text(label), &marks)
}

fn quality(ui: &mut egui::Ui, v: &mut u8, label: String) {
    whole(ui, v, 1..=100, label);
}

/// The options of the chosen format's encoder, for an image with transparency (`alpha`) or larger
/// than an icon (`big`); with several images, as if they all were.
pub(crate) fn format_options(ui: &mut egui::Ui, o: &mut Options, alpha: bool, big: bool, i18n: &I18n) {
    let t = |id| i18n.t(id);
    match o.format {
        Format::Jpeg | Format::Hdr if alpha => _ = ui.weak(t("convert-on-white")),
        // A PDF may keep it.
        Format::Pdf if alpha && !o.pdf_lossless => _ = ui.weak(t("convert-pdf-on-white")),
        _ => {}
    }
    match o.format {
        Format::Jpeg => jpeg_options(ui, o, i18n),
        Format::Png => png_options(ui, o, i18n),
        Format::Webp => webp_options(ui, o, i18n),
        Format::Avif => {
            quality(ui, &mut o.avif_quality, t("convert-quality"));
            if alpha {
                quality(ui, &mut o.avif_alpha_quality, t("convert-alpha-quality"));
            }
            whole(ui, &mut o.avif_speed, 1..=10, t("convert-speed")).on_hover_text(t("convert-speed-hint"));
            ui.checkbox(&mut o.avif_ten_bit, t("convert-ten-bit"));
            ui.checkbox(&mut o.avif_rgb, t("convert-avif-rgb"));
        }
        Format::Heic => {
            quality(ui, &mut o.heic_quality, t("convert-quality"));
            ui.add_enabled(crate::heic_write::ready().is_some_and(|r| r.ten_bit), egui::Checkbox::new(&mut o.heic_ten_bit, t("convert-ten-bit")));
        }
        Format::Tiff => tiff_options(ui, o, i18n),
        Format::Pdf => pdf_options(ui, o, i18n),
        Format::Gif => {
            whole(ui, &mut o.gif_quality, 1..=30, t("convert-gif-quality"));
        }
        Format::Tga => {
            ui.checkbox(&mut o.tga_rle, t("convert-tga-rle"));
        }
        Format::Ico if big => {
            ui.weak(t("convert-ico-reduced"));
        }
        Format::Bmp | Format::Qoi | Format::Ico | Format::Pnm | Format::Exr | Format::Hdr | Format::Farbfeld => {}
    }
}

/// The quality of a JPEG file, or of the pictures of a PDF.
fn jpeg_quality(ui: &mut egui::Ui, o: &mut Options, i18n: &I18n) {
    let t = |id| i18n.t(id);
    quality(ui, &mut o.jpeg_quality, t("convert-quality"));
    egui::ComboBox::from_label(t("convert-chroma"))
        .selected_text(t(match o.chroma {
            Chroma::Full => "convert-chroma-full",
            Chroma::Half => "convert-chroma-half",
            Chroma::Quarter => "convert-chroma-quarter",
            Chroma::Grey => "convert-chroma-grey",
        }))
        .show_list(ui, |ui| {
            crate::confirm::choice(ui, &mut o.chroma, Chroma::Full, t("convert-chroma-full"));
            crate::confirm::choice(ui, &mut o.chroma, Chroma::Half, t("convert-chroma-half"));
            crate::confirm::choice(ui, &mut o.chroma, Chroma::Quarter, t("convert-chroma-quarter"));
            crate::confirm::choice(ui, &mut o.chroma, Chroma::Grey, t("convert-chroma-grey"));
        });
}

fn jpeg_options(ui: &mut egui::Ui, o: &mut Options, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.add_enabled_ui(!o.jpeg_lossless, |ui| jpeg_quality(ui, o, i18n));
    ui.checkbox(&mut o.progressive, t("convert-progressive"));
    ui.checkbox(&mut o.optimize, t("convert-optimize"));
    ui.checkbox(&mut o.arithmetic, t("convert-arithmetic"));
    ui.checkbox(&mut o.jpeg_lossless, t("convert-jpeg-lossless"));
}

/// The page, then as WebP: lossy, as a JPEG, or lossless.
fn pdf_options(ui: &mut egui::Ui, o: &mut Options, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let label = |p: Paper| match p {
        Paper::A4 => "A4".to_string(),
        Paper::A3 => "A3".to_string(),
        Paper::Letter => "Letter".to_string(),
        Paper::Image => t("convert-pdf-paper-image"),
    };
    egui::ComboBox::from_label(t("convert-pdf-page")).selected_text(label(o.pdf_paper)).show_list(ui, |ui| {
        for p in Paper::ALL {
            crate::confirm::choice(ui, &mut o.pdf_paper, p, label(p));
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut o.pdf_lossless, false, t("convert-lossy"));
        ui.radio_value(&mut o.pdf_lossless, true, t("convert-lossless-mode"));
    });
    if !o.pdf_lossless {
        jpeg_quality(ui, o, i18n);
    }
}

fn png_options(ui: &mut egui::Ui, o: &mut Options, i18n: &I18n) {
    let t = |id| i18n.t(id);
    whole(ui, &mut o.png_level, 0..=9, t("convert-png-level"));
    let filters = [
        (PngFilter::Adaptive, t("convert-filter-adaptive")),
        (PngFilter::None, t("convert-none")),
        (PngFilter::Sub, "Sub".to_string()),
        (PngFilter::Up, "Up".to_string()),
        (PngFilter::Avg, t("convert-filter-average")),
        (PngFilter::Paeth, "Paeth".to_string()),
    ];
    let shown = filters.iter().find(|(f, _)| *f == o.png_filter).map(|(_, l)| l.clone()).unwrap_or_default();
    egui::ComboBox::from_label(t("convert-png-filter")).selected_text(shown).show_list(ui, |ui| {
        for (f, label) in filters {
            crate::confirm::choice(ui, &mut o.png_filter, f, label);
        }
    });
}

fn webp_options(ui: &mut egui::Ui, o: &mut Options, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.horizontal(|ui| {
        ui.radio_value(&mut o.webp_lossless, false, t("convert-lossy"));
        ui.radio_value(&mut o.webp_lossless, true, t("convert-lossless-mode"));
    });
    if o.webp_lossless {
        whole(ui, &mut o.near_lossless, 0..=100, t("convert-near-lossless"));
    } else {
        quality(ui, &mut o.webp_quality, t("convert-quality"));
        ui.checkbox(&mut o.sharp_yuv, t("convert-sharp-yuv"));
    }
    whole(ui, &mut o.webp_effort, 0..=6, t("convert-effort")).on_hover_text(t("convert-speed-hint"));
}

fn tiff_options(ui: &mut egui::Ui, o: &mut Options, i18n: &I18n) {
    let t = |id| i18n.t(id);
    let kinds = [
        (TiffCompression::None, t("convert-none")),
        (TiffCompression::Lzw, "LZW".to_string()),
        (TiffCompression::DeflateFast, t("convert-deflate-fast")),
        (TiffCompression::Deflate, "Deflate".to_string()),
        (TiffCompression::DeflateBest, t("convert-deflate-best")),
        (TiffCompression::PackBits, "PackBits".to_string()),
    ];
    let shown = kinds.iter().find(|(k, _)| *k == o.tiff).map(|(_, l)| l.clone()).unwrap_or_default();
    egui::ComboBox::from_label(t("convert-compression")).selected_text(shown).show_list(ui, |ui| {
        for (k, label) in kinds {
            crate::confirm::choice(ui, &mut o.tiff, k, label);
        }
    });
    let predictor = matches!(o.tiff, TiffCompression::Lzw | TiffCompression::DeflateFast | TiffCompression::Deflate | TiffCompression::DeflateBest);
    ui.add_enabled(predictor, egui::Checkbox::new(&mut o.tiff_predictor, t("convert-predictor")));
}

/// What the new file keeps of the original's metadata (#55), as a list: in Save as, Convert and
/// the editor's confirmation.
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
            under = ui.available_width() < wide + ui.spacing().item_spacing.x;
            if !under {
                ui.label(name.as_str()).on_hover_text(i18n.t("meta-keep-hint"));
            }
            list.response
        })
        .inner;
    if under {
        ui.label(name.as_str()).on_hover_text(i18n.t("meta-keep-hint"));
    }
    list
}

/// Whether the format loses quality, and the metadata kept when both the original and the format have some.
pub(super) fn meta_options(ui: &mut egui::Ui, o: &mut Options, (original, covered): (&Original, bool), i18n: &I18n) {
    let t = |id| i18n.t(id);
    let lossless = match o.format {
        Format::Png | Format::Tiff | Format::Bmp | Format::Qoi | Format::Tga | Format::Pnm | Format::Exr | Format::Farbfeld => true,
        Format::Ico => original.image.width().max(original.image.height()) <= crate::encode::ICO_SIDE,
        Format::Webp => o.webp_lossless && o.near_lossless == 100,
        Format::Jpeg => o.jpeg_lossless,
        Format::Pdf => o.pdf_lossless,
        _ => false,
    };
    if lossless {
        ui.weak(t("convert-lossless"));
    } else if o.format == Format::Gif {
        ui.weak(t("convert-gif"));
    }
    let (can_meta, hint) = original.meta_box(o.format);
    // A format with metadata: all, all but the place, or only the colour profile (#55). A BMP
    // holds only the resolution: kept or not.
    let r = if o.format.holds_meta() {
        ui.add_enabled_ui(can_meta, |ui| meta_choice(ui, &mut o.meta, i18n)).response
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
    // A cover box of the editor hides pixels, not where the photo was taken (#359).
    if can_meta && o.format.holds_meta() && crate::meta_strip::warn_place(covered, o.meta, || original.has_place(o.format)) {
        ui.label(crate::theme::alert(t("edit-place-kept")));
    }
    if original.hdr.is_some() && !keeps_hdr(o) {
        ui.label(crate::theme::alert(t("convert-ultra-hdr-lost")));
    }
}
