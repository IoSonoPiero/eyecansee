//! A picture under the name of another format, in the app (#440).

use std::path::Path;

use eframe::egui::Key;

use crate::actions::Act;
use crate::audit_family_1::{Harness, enter, folder, own_folder};
use crate::encode::Format;

/// The app on a folder with one JPEG called `name`, 32 × 16, open in the viewer.
fn viewed(dir: &Path, name: &str) -> Harness {
    let mut jpeg = Vec::new();
    image::DynamicImage::new_rgb8(32, 16).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
    std::fs::write(dir.join(name), jpeg).unwrap();
    let mut h = Harness::new(dir);
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "the picture shown");
    h
}

/// Save in the viewer: the file stays a JPEG and keeps its name, also under the name of a format
/// Save does not write (".heic").
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn saved_in_its_own_format_from_the_viewer() {
    if own_folder("inside::app_tests::saved_in_its_own_format_from_the_viewer") {
        return;
    }
    for name in ["a.png", "a.heic"] {
        let dir = folder(&format!("wrong-name-{}", name.replace('.', "-")), &[]);
        let mut h = viewed(&dir, name);
        h.app.act = Some(Act::Transform(crate::transform::Op::Cw, None));
        h.frame(Vec::new());
        assert!(h.app.can_save(), "{name}: Save off");
        h.app.act = Some(Act::Save);
        h.until(|a| a.save_ready.is_some() || a.notice.is_some(), "the confirmation of Save");
        assert!(h.app.notice.is_none(), "{name}: refused");
        let path = h.app.files()[0].path.clone();
        let how = h.app.loader.as_ref().unwrap().deletion(&path, h.app.settings.local_permanent, h.app.settings.remote_delete, crate::recycle_bin::Check::Keep);
        if how == crate::source::Deletion::Permanent {
            h.key(Key::Tab);
        }
        h.key(enter());
        h.until(|a| a.saving.is_empty() && !a.turn_unsaved(), "saved");
        let out = std::fs::read(dir.join(name)).unwrap();
        assert_eq!(image::guess_format(&out).unwrap(), image::ImageFormat::Jpeg, "{name}");
        let saved = image::load_from_memory(&out).unwrap();
        assert_eq!((saved.width(), saved.height()), (16, 32), "{name}: turned");
    }
}

/// The editor opens it and can write over it, as a JPEG: white where it has no pixels.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn edited_in_its_own_format() {
    if own_folder("inside::app_tests::edited_in_its_own_format") {
        return;
    }
    for name in ["a.png", "a.heic"] {
        let dir = folder(&format!("wrong-name-edited-{}", name.replace('.', "-")), &[]);
        let mut h = viewed(&dir, name);
        assert!(!h.app.animated.contains(&h.app.files()[0].path), "{name}: taken for an animation");
        h.app.open_editor(None, crate::edit_page::Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(|w| w.photo().is_some()), "the picture in the editor");
        let w = h.app.editor.as_ref().unwrap();
        assert_eq!(w.format, Some(Format::Jpeg), "{name}");
        assert_eq!(h.app.why_never_overwrite(w), None, "{name}");
    }
}
