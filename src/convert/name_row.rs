//! Save as…: the buttons of the page, and under the name of the new file the one it will really get
//! if taken, and that its extension is not one of its format.

use eframe::egui;

use crate::encode::Format;
use crate::i18n::I18n;

/// A button of the page clicked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Press {
    Save,
    /// Closes the page without saving, as Esc and the window's ✕ (issue #106).
    Cancel,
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
            let other = crate::source::free_name_by(crate::trash::Count::HERE, |n| n == typed, typed);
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
