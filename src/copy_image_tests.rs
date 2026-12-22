use eframe::egui::ColorImage;
use image::{DynamicImage, Rgba, RgbaImage};

use super::*;
use crate::i18n::I18n;

fn facts() -> Facts {
    Facts::default()
}

/// What Ctrl + C copies for each kind of file in the viewer (choices 1 and 4 of the draft, Piero
/// 9/12): a video's frame once its player is there, the frame or page shown of an animation or a
/// TIFF with pages, the picture Save as… reads for anything else (a photo, a RAW, a 360°
/// panorama, a motion photo, a 3D model, a CAD drawing); nothing on a sound, on a PDF (its text's,
/// #425), or while a copy is being prepared.
#[test]
fn what_each_kind_copies() {
    assert_eq!(plan(&facts()), Plan::Asked, "a photo");
    assert_eq!(plan(&Facts { frame_shown: true, ..facts() }), Plan::Shown, "an animation");
    assert_eq!(plan(&Facts { played: true, player: true, ..facts() }), Plan::Frame, "a video");
    assert_eq!(plan(&Facts { played: true, ..facts() }), Plan::Off("off-copy-frame-wait"), "a video not open yet");
    assert_eq!(plan(&Facts { played: true, sound_only: true, ..facts() }), Plan::Off("video-sound-only"), "a video with sound only");
    assert_eq!(plan(&Facts { played: true, audio: true, player: true, ..facts() }), Plan::Off("off-copy-image-audio"));
    assert_eq!(plan(&Facts { pdf: true, ..facts() }), Plan::Off("off-copy-image-pdf"));
    assert_eq!(plan(&Facts { busy: true, ..facts() }), Plan::Off("off-copy-image-busy"));
    assert_eq!(plan(&Facts { busy: true, played: true, player: true, ..facts() }), Plan::Off("off-copy-image-busy"));
    assert_eq!((label(true, false), label(false, false), label(true, true)), ("menu-copy-frame", "menu-copy-image", "menu-copy-image"));
}

/// The image goes on the clipboard turned as the viewer shows it, at its own size, in RGBA 8 bits:
/// a 16-bit picture or one without alpha too.
#[test]
fn turned_as_shown_in_rgba() {
    let mut img = RgbaImage::new(4, 2);
    img.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
    let turn = Turn::default().then(crate::transform::Op::Cw);
    let out = prepared(DynamicImage::ImageRgba8(img.clone()), turn);
    assert_eq!(out.dimensions(), (2, 4));
    assert_eq!(out.get_pixel(1, 0).0, [255, 0, 0, 255], "the top left corner turned to the top right");
    assert_eq!(prepared(DynamicImage::ImageRgba8(img), Turn::default()).dimensions(), (4, 2));
    let deep = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(3, 3, image::Rgb([65535u16, 0, 0])));
    assert_eq!(prepared(deep, Turn::default()).get_pixel(2, 2).0, [255, 0, 0, 255]);
}

/// The memory of a copy (choice 5 C): the picture decoded, its RGBA pixels and the PNG, on Windows
/// the bitmap too; refused over half the RAM, as elsewhere in EyeCanSee.
#[test]
fn memory_of_a_copy() {
    let gb = 1u64 << 30;
    // 100 megapixels: 400 MB of RGBA.
    let (w, h) = (10_000, 10_000);
    assert_eq!(need(w, h, 300_000_000, false), 300_000_000 + 800_000_000);
    assert_eq!(need(w, h, 0, true), 1_200_000_000);
    assert!(!crate::thumb_memory::over_half(need(w, h, 300_000_000, true), 8 * gb), "100 MP fits a PC with 8 GB");
    // 512 megapixels (a large panorama) on a PC with 8 GB: refused.
    assert!(crate::thumb_memory::over_half(need(32_000, 16_000, 1_536_000_000, false), 8 * gb));
    assert_eq!(need(u32::MAX, u32::MAX, u64::MAX, true), u64::MAX, "no overflow");
    assert_eq!(need(u32::MAX, u32::MAX, 0, true), u64::MAX, "no overflow");
}

/// The way to the clipboard (choice 7 C): our own Wayland source when it is bound (GNOME, KDE);
/// arboard through X11 with its limit where there is none; arboard otherwise (Windows).
#[test]
fn way_to_the_clipboard() {
    assert_eq!(way(true, true), Way::Wayland, "GNOME: arboard would go through Xwayland");
    assert_eq!(way(true, false), Way::Wayland);
    assert_eq!(way(false, true), Way::X11);
    assert_eq!(way(false, false), Way::System);
}

/// Over the limit of X11 the image is not copied: the message gives its size.
#[test]
fn too_large_for_x11_not_copied() {
    let (w, h) = (3000, 2000);
    let mut seed = 7u32;
    let noise = RgbaImage::from_fn(w, h, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Rgba([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8, 255])
    });
    assert!(matches!(put(&noise, Way::X11), Copied::Not(Failure::TooLargeForX11(n)) if n > crate::edit::clip_limit::LIMIT));
    let small = RgbaImage::from_pixel(10, 10, Rgba([1, 2, 3, 255]));
    assert_eq!(put(&small, Way::X11), Copied::Done(fingerprint_rgba(&small)));
}

/// The image pasted back (egui's `PasteImage`, as arboard reads the PNG) has the fingerprint of
/// the one copied, transparent pixels too; another image, or the same one turned, does not.
#[test]
fn the_image_copied_known_when_pasted_back() {
    let img = RgbaImage::from_fn(300, 200, |x, y| Rgba([x as u8, y as u8, (x ^ y) as u8, (x % 7 * 36) as u8]));
    let back = ColorImage::from_rgba_unmultiplied([300, 200], img.as_raw());
    assert_eq!(fingerprint_pasted(&back), fingerprint_rgba(&img));
    let other = RgbaImage::from_fn(300, 200, |x, y| Rgba([y as u8, x as u8, 0, 255]));
    assert_ne!(fingerprint_rgba(&other), fingerprint_rgba(&img));
    let turned = prepared(DynamicImage::ImageRgba8(img.clone()), Turn::default().then(crate::transform::Op::Cw));
    assert_ne!(fingerprint_rgba(&turned), fingerprint_rgba(&img));
    // An empty image does not panic.
    assert_eq!(fingerprint_pasted(&ColorImage::new([0, 0], Vec::new())), fingerprint_rgba(&RgbaImage::new(0, 0)));
}

/// The messages of the error bar, with their numbers, in both languages.
#[test]
fn messages_of_a_copy_not_made() {
    let gb = 1u64 << 30;
    for lang in ["en", "it"] {
        let i18n = I18n::new(lang);
        let x11 = Failure::TooLargeForX11(25 << 20).text(&i18n, 8 * gb);
        assert!(x11.contains("16 MB") && x11.contains(&crate::human::size(&i18n, 25 << 20)), "{x11}");
        let memory = Failure::Memory(5 * gb).text(&i18n, 8 * gb);
        assert!(memory.contains(&crate::view_memory::gigabytes(&i18n, 5 * gb)) && memory.contains(&crate::view_memory::gigabytes(&i18n, 8 * gb)), "{memory}");
        let failed = Failure::Failed("no clipboard".into()).text(&i18n, gb);
        assert_eq!(failed, format!("{}\n(no clipboard)", i18n.t("image-copy-failed-other")));
        for id in ["status-image-copying", "status-image-copied", "status-frame-copied", "off-copy-image-audio", "off-copy-image-busy", "off-copy-frame-wait", "off-copy-image-pdf", "menu-copy-image", "menu-copy-frame", "menu-copy-file"] {
            assert_ne!(i18n.t(id), id, "{id} missing in {lang}");
        }
    }
}

/// An image not copied, as the error bar says it (audit 15/12, E.2): an image that could not be
/// read in the viewer's words, a refusal of the system in ours, inside "Image not copied: …";
/// anything else our sentence, and under it in brackets the text as it came (`bar_parts`: the
/// detail, small and fainter), never the form `id\u{1}text` of the program's own errors.
#[test]
fn copy_failed_said_plainly() {
    for lang in ["en", "it"] {
        let i18n = I18n::new(lang);
        let said = |e: &str| Failure::Failed(e.to_string()).text(&i18n, 1 << 30);
        let other = i18n.t("image-copy-failed-other");
        assert!(!other.contains('*') && other.contains(": "), "{lang}: {other}");
        // Too large to be read (`pixel_limit`, made-up sizes): the viewer's words.
        let large = crate::pixel_limit::check_all(crate::pixel_limit::MAX_PIXELS + 1, 99_999, 99_999).unwrap_err();
        assert_eq!(said(&large), i18n.t_args("image-copy-failed", &[("detail", &i18n.load_error(&large))]), "{lang}");
        assert!(!said(&large).contains('\u{1}') && !said(&large).contains(crate::pixel_limit::TOO_LARGE), "{lang}");
        // Refused by the system: in our words.
        let denied = std::io::Error::from_raw_os_error(if cfg!(windows) { 5 } else { 13 }).to_string();
        assert_eq!(said(&denied), i18n.t_args("image-copy-failed", &[("detail", &i18n.t("fault-denied-brief"))]), "{lang}");
        // A decoder's or the clipboard's own text (made up for the tests): our sentence, it under.
        for raw in ["Format error decoding Png: made-up fault for the tests", "Unknown error while interacting with the clipboard: made up"] {
            let text = said(raw);
            assert_eq!(text, format!("{other}\n({raw})"), "{lang}");
            assert_eq!(crate::error_bar::bar_parts(&text).detail, vec![format!("({raw})").as_str()], "{lang}");
        }
    }
}
