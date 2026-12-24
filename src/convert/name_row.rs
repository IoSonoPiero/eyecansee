//! Save as…: the row of the name of the new file, with Save and Cancel, laid out on one, two or
//! three rows as the column allows, and under it the name the file will really get if taken, and
//! that its extension is not one of its format.

use eframe::egui;

use super::Window;
use crate::encode::Format;
use crate::i18n::I18n;

/// A button of the page clicked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Press {
    Save,
    /// Closes the page without saving, as Esc and the window's ✕ (issue #106).
    Cancel,
}

/// The field of the name is never wider than this.
const NAME_MOST: f32 = 420.0;
/// With less room than this after its label, the field goes under the label.
const NAME_LEAST: f32 = 100.0;

/// How the row of the name goes in its column (G2, 30/11: in Italian in a window 700 points
/// wide Cancel went past the window's edge). The fields are the width of the name field.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NameRow {
    /// Label, field, Save and Cancel on one row, the field narrowed first, to `FIELD_MIN`.
    One(f32),
    /// Label and field, Save and Cancel on the row under them.
    Two(f32),
    /// The label alone, the field under it, then the buttons.
    Three(f32),
}

/// `NameRow` for a column `room` wide, the field `natural` wide where it fits, the label and the
/// buttons (Save, Cancel and the spinner while saving, with the room between them) as wide as given.
fn name_layout(room: f32, natural: f32, label: f32, buttons: f32, gap: f32) -> NameRow {
    let left = room - label - buttons - 2.0 * gap;
    if left >= crate::toolbar_end::FIELD_MIN.min(natural) {
        return NameRow::One(natural.min(left));
    }
    let after_label = room - label - gap;
    if after_label >= NAME_LEAST {
        NameRow::Two(after_label.min(NAME_MOST))
    } else {
        NameRow::Three(room.min(NAME_MOST))
    }
}

/// Name of the new file, Save and Cancel (the one clicked).
pub(super) fn name_row(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, half: f32) -> Option<Press> {
    let t = |id| i18n.t(id);
    let mut press = None;
    let (label, save, cancel) = (t("convert-name"), t("convert-save"), t("convert-cancel"));
    let s = ui.spacing();
    let (gap, pad, spinner) = (s.item_spacing.x, 2.0 * s.button_padding.x, s.interact_size.y);
    let text = |s: &str, style: egui::TextStyle| ui.painter().layout_no_wrap(s.to_string(), style.resolve(ui.style()), egui::Color32::WHITE).size().x;
    let saving = w.saving;
    // The room of the spinner always: the field and the buttons moved as Save was pressed.
    let wide = text(&save, egui::TextStyle::Button) + text(&cancel, egui::TextStyle::Button) + 2.0 * (pad + gap) + spinner;
    let layout = name_layout(ui.available_width(), (half - 200.0).clamp(160.0, NAME_MOST), text(&label, egui::TextStyle::Body), wide, gap);
    let ready = w.result_ready() && !saving && !w.name.trim().is_empty() && !w.name.contains(['/', '\\']);
    let mut buttons = |ui: &mut egui::Ui| {
        if ui.add_enabled(ready, egui::Button::new(save.as_str())).clicked() {
            press = Some(Press::Save);
        }
        // Not while the file is being written: it would be written all the same.
        if ui.add_enabled(!saving, egui::Button::new(cancel.as_str())).clicked() {
            press = Some(Press::Cancel);
        }
        if saving {
            ui.spinner();
        }
    };
    let mut name = |ui: &mut egui::Ui, width: f32| {
        ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(width));
    };
    match layout {
        NameRow::One(field) => {
            ui.horizontal(|ui| {
                ui.label(label.as_str());
                name(ui, field);
                buttons(ui);
            });
        }
        NameRow::Two(field) => {
            ui.horizontal(|ui| {
                ui.label(label.as_str());
                name(ui, field);
            });
            ui.horizontal(buttons);
        }
        NameRow::Three(field) => {
            ui.label(label.as_str());
            name(ui, field);
            ui.horizontal(buttons);
        }
    }
    press
}

/// Under the field of the name, at most `width` wide: with the name `typed` taken, that the new file
/// will be called `got`.
/// Yellow, to be seen: grey it was hardly read (Piero, 28/11); long names wrap, inside the
/// column: the row above can be wider in a narrow window, and the line went with it. With the
/// name free its room stays, empty, as tall as the line would be were it taken: the images
/// above changed size as it came and went (#445). Gives back where the line is, or its room.
pub(crate) fn taken_line(ui: &mut egui::Ui, i18n: &I18n, width: f32, typed: &str, got: Option<&str>) -> egui::Rect {
    ui.scope(|ui| {
        ui.set_max_width(width);
        let line = |name: &str| crate::theme::alert(i18n.t_plain("convert-exists", &[("name", name)]));
        if let Some(got) = got {
            ui.add(egui::Label::new(line(got)).wrap());
        } else {
            let other = crate::source::free_name_by(|n| n == typed, typed);
            let room = egui::WidgetText::from(line(&other)).into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Body).size();
            ui.allocate_space(room);
        }
    })
    .response
    .rect
}

/// The extension of `name`, as typed, when it is one of a file EyeCanSee opens and not one of
/// `format` ("photo.png" for a JPEG). The other names of the format are its own (".jfif", ".TIFF"),
/// and what comes after a dot in "photo.2024" is no extension.
pub(super) fn other_ext(name: &str, format: Format) -> Option<&str> {
    let typed = name.rsplit_once('.')?.1;
    let ext = typed.to_lowercase();
    let image = |e: &str| image::ImageFormat::from_extension(crate::decode::image_alias(e));
    let own = ext == format.ext() || format == Format::Heic && matches!(ext.as_str(), "heif" | "hif") || image(&ext).is_some_and(|f| image(format.ext()) == Some(f));
    // A build without PDF pages still writes PDFs.
    (!own && (ext == "pdf" || crate::decode::is_media(name))).then_some(typed)
}

/// What the page says of a name that ends in `ext`, that of another format: the file is written as
/// chosen all the same (Piero, 24/12).
pub(super) fn other_ext_text(i18n: &I18n, ext: &str, format: Format) -> egui::RichText {
    crate::theme::alert(i18n.t_plain("convert-other-ext", &[("ext", ext), ("format", format.label())]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The row of the name: on one row with the field narrowed to `FIELD_MIN` at most, then the
    /// buttons under it, then the label alone.
    #[test]
    fn name_row_layout() {
        let (natural, label, buttons, gap) = (280.0, 90.0, 120.0, 8.0);
        assert_eq!(name_layout(600.0, natural, label, buttons, gap), NameRow::One(natural));
        assert_eq!(name_layout(90.0 + 120.0 + 16.0 + 200.0, natural, label, buttons, gap), NameRow::One(200.0));
        assert_eq!(name_layout(90.0 + 120.0 + 16.0 + 160.0, natural, label, buttons, gap), NameRow::One(160.0));
        assert_eq!(name_layout(90.0 + 120.0 + 16.0 + 159.0, natural, label, buttons, gap), NameRow::Two(287.0));
        assert_eq!(name_layout(90.0 + 8.0 + 100.0, natural, label, buttons, gap), NameRow::Two(100.0));
        assert_eq!(name_layout(90.0 + 8.0 + 99.0, natural, label, buttons, gap), NameRow::Three(197.0));
        assert_eq!(name_layout(1000.0, 500.0, label, buttons, gap), NameRow::One(500.0));
    }

    #[test]
    fn an_extension_of_another_format() {
        use Format::*;
        let other = [("photo.png", Jpeg, "png"), ("photo.PNG", Jpeg, "PNG"), ("photo.jpg", Png, "jpg"), ("photo.pdf", Jpeg, "pdf"), ("photo.jpg", Pdf, "jpg"), ("photo.heic", Avif, "heic"), ("photo.avif", Heic, "avif"), ("photo.tif", Webp, "tif"), ("photo.dng", Tiff, "dng"), ("photo.svg", Png, "svg"), ("photo.mp4", Gif, "mp4"), ("part.stl", Jpeg, "stl"), ("plan.dxf", Pdf, "dxf"), ("a.jpg.png", Jpeg, "png")];
        for (name, format, ext) in other {
            assert_eq!(other_ext(name, format), Some(ext), "{name} {format:?}");
        }
        let own = [("photo.jpg", Jpeg), ("photo.JPEG", Jpeg), ("photo.jpe", Jpeg), ("photo.Jfif", Jpeg), ("photo.tif", Tiff), ("photo.TIFF", Tiff), ("photo.heif", Heic), ("photo.ppm", Pnm), ("photo.png.jpg", Jpeg)];
        // No extension at all, or a dot in the name.
        let none = [("photo", Jpeg), ("", Jpeg), ("photo.2024", Jpeg), ("holiday.sea", Png), ("v1.2", Webp), ("photo.", Jpeg), ("photo.p ng", Jpeg)];
        for (name, format) in own.into_iter().chain(none) {
            assert_eq!(other_ext(name, format), None, "{name} {format:?}");
        }
        let (usual, others) = Format::listed();
        for f in usual.into_iter().chain(others) {
            assert_eq!(other_ext(&format!("photo.{}", f.ext()), f), None, "{f:?}");
        }
    }
}
