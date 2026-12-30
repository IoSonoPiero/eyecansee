//! The font of the field where a text or a bubble's letters are typed on the image (#310): the
//! text's own, as `edit::render` draws it, so the letters keep their look and their width while
//! typed (until 0.77.0 the field showed them in the interface's font, thin, and a wide font was
//! seen only once typing ended). The face is the one the drawing takes (the same query of the
//! system's fonts: the family, then the sans-serif one), given to egui once, under a family of
//! its own with the interface's fonts after it for the characters it lacks.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use eframe::egui::{self, FontFamily, epaint::text::Blob};
use resvg::usvg::fontdb;

/// The faces egui could not read (a file it does not take): the field keeps the interface's font
/// for them. A face egui cannot read would close the program when its fonts are made again.
fn refused() -> &'static Mutex<HashSet<String>> {
    static REFUSED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    REFUSED.get_or_init(Default::default)
}

/// The family of the field for letters in `font` (`None`: the drawing's sans-serif one). The
/// interface's font until egui has the face, from the next frame, and for a face it cannot read.
pub(super) fn family(ctx: &egui::Context, font: Option<&str>) -> FontFamily {
    let options = crate::decode::usvg_options();
    let db = &options.fontdb;
    let families = [font.map_or(fontdb::Family::SansSerif, fontdb::Family::Name), fontdb::Family::SansSerif];
    let query = fontdb::Query { families: &families, weight: fontdb::Weight::NORMAL, stretch: fontdb::Stretch::Normal, style: fontdb::Style::Normal };
    let Some(id) = db.query(&query) else { return FontFamily::Proportional };
    let Some(face) = db.face(id) else { return FontFamily::Proportional };
    let name = format!("edit-letters:{}:{}", face.post_script_name, face.index);
    let family = FontFamily::Name(name.as_str().into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return family;
    }
    if refused().lock().is_ok_and(|r| r.contains(&name)) {
        return FontFamily::Proportional;
    }
    let index = face.index;
    let Some(bytes) = file_of(db, id, &face.source) else { return FontFamily::Proportional };
    if skrifa::FontRef::from_index((*bytes).as_ref(), index).is_err() {
        log!("edit: the font {name:?} cannot be shown while typing");
        if let Ok(mut r) = refused().lock() {
            r.insert(name);
        }
        return FontFamily::Proportional;
    }
    let mut fonts = ctx.fonts(|f| f.definitions().clone());
    fonts.font_data.insert(name.clone(), Arc::new(egui::FontData::from_blob(bytes, index)));
    let mut chain = vec![name];
    chain.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(family, chain);
    ctx.set_fonts(fonts);
    ctx.request_repaint();
    FontFamily::Proportional
}

/// The bytes of the file the face `id` is in, for egui: each face chosen copied its whole file,
/// kept until the program closed, and a collection (`.ttc`, the CJK ones 30-55 MB) is one file of
/// many faces (audit 16/12, D10). Now its faces share it: read once (`shared`), or the font
/// database's own bytes when it holds them.
fn file_of(db: &fontdb::Database, id: fontdb::ID, source: &fontdb::Source) -> Option<Blob> {
    match source {
        fontdb::Source::Binary(bytes) | fontdb::Source::SharedFile(_, bytes) => Some(bytes.clone()),
        fontdb::Source::File(path) => shared(path, || db.with_face_data(id, |data, _| data.to_vec())),
    }
}

/// The bytes of the font file `path`, `read` only when no face given to egui holds them still:
/// one copy of a file for all its faces, gone with the last of them.
fn shared(path: &Path, read: impl FnOnce() -> Option<Vec<u8>>) -> Option<Blob> {
    /// The files read, each while a face holds it.
    type Files = HashMap<PathBuf, Weak<dyn AsRef<[u8]> + Send + Sync>>;
    static FILES: OnceLock<Mutex<Files>> = OnceLock::new();
    let mut files = FILES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(bytes) = files.get(path).and_then(Weak::upgrade) {
        return Some(bytes);
    }
    let bytes: Blob = Arc::new(read()?);
    files.retain(|_, kept| kept.strong_count() > 0);
    files.insert(path.to_path_buf(), Arc::downgrade(&bytes));
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, FontFamily};

    /// The face of the default letters (`None`: the drawing's sans-serif one) and of a font of
    /// the list is given to egui once, under a family of its own, with the interface's fonts after
    /// it; the interface's font only in the frame it is given.
    #[test]
    fn the_texts_face_in_a_family_of_its_own() {
        let first = crate::decode::font_families().first().cloned();
        for font in [None, first] {
            let ctx = egui::Context::default();
            let mut got = Vec::new();
            for _ in 0..3 {
                ctx.run_ui(Default::default(), |ui| got.push(super::family(ui.ctx(), font.as_deref()))).textures_delta.clear();
            }
            if got[0] == FontFamily::Proportional && got[2] == FontFamily::Proportional {
                crate::test_skip::say(&format!("SKIPPED the_texts_face_in_a_family_of_its_own: no font for {font:?} on this system"));
                continue;
            }
            assert_eq!((&got[0], got[1] == got[2]), (&FontFamily::Proportional, true), "{font:?}: {got:?}");
            let chain = ctx.fonts(|f| f.definitions().families[&got[2]].clone());
            let ui_fonts = ctx.fonts(|f| f.definitions().families[&FontFamily::Proportional].clone());
            assert!(chain[0].starts_with("edit-letters:") && chain[1..] == ui_fonts[..], "{font:?}: {chain:?}");
        }
    }

    /// The bytes of a font file are read once while a face holds them, then read again (D10).
    #[test]
    fn a_font_file_is_read_once_while_held() {
        // Made-up paths: nothing is read from them, `read` gives the bytes.
        let (a, b) = (std::path::Path::new("/made-up/fonts/a.ttc"), std::path::Path::new("/made-up/fonts/b.ttf"));
        let reads = std::cell::Cell::new(0);
        let read = |n: u8| {
            reads.set(reads.get() + 1);
            Some(vec![n; 8])
        };
        let first = super::shared(a, || read(1)).unwrap();
        let again = super::shared(a, || read(9)).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &again) && reads.get() == 1, "read {} times", reads.get());
        let other = super::shared(b, || read(2)).unwrap();
        assert_eq!(((*other).as_ref(), reads.get()), (&[2u8; 8][..], 2));
        // Gone with the last face that held it: read again.
        drop((first, again));
        let later = super::shared(a, || read(3)).unwrap();
        assert_eq!(((*later).as_ref(), reads.get()), (&[3u8; 8][..], 3));
        assert!(super::shared(std::path::Path::new("/made-up/fonts/unreadable.ttf"), || None).is_none());
    }

    /// Audit 16/12, D10 (#310): each face chosen for the letters copied its whole font file, kept
    /// until the program closed; two faces of one collection (the CJK ones are files of 30-55 MB
    /// with a face for each language) were two copies of it. Now the faces of a file share it.
    #[test]
    fn the_faces_of_one_file_share_it() {
        use resvg::usvg::fontdb::{self, Source};
        let options = crate::decode::usvg_options();
        let db = &options.fontdb;
        // Two families of this system whose face (the one `family` takes) is in the same file.
        let mut by_file: std::collections::HashMap<std::path::PathBuf, Vec<String>> = Default::default();
        for name in crate::decode::font_families().iter().cloned() {
            let families = [fontdb::Family::Name(&name)];
            let query = fontdb::Query { families: &families, weight: fontdb::Weight::NORMAL, stretch: fontdb::Stretch::Normal, style: fontdb::Style::Normal };
            if let Some(face) = db.query(&query).and_then(|id| db.face(id))
                && let Source::File(path) | Source::SharedFile(path, _) = &face.source
            {
                by_file.entry(path.clone()).or_default().push(name);
            }
        }
        // The same collection at every run: the first by name.
        let mut by_file: Vec<_> = by_file.into_iter().filter(|(_, f)| f.len() > 1).collect();
        by_file.sort();
        let Some((file, families)) = by_file.into_iter().next() else {
            // Said, not `skip`: the Linux CI, where a skip is a failure, may have no collection.
            crate::test_skip::say("SKIPPED the_faces_of_one_file_share_it: no font collection with two families on this system");
            return;
        };
        let ctx = egui::Context::default();
        let mut got = Vec::new();
        for family in &families[..2] {
            for _ in 0..2 {
                ctx.run_ui(Default::default(), |ui| got.push(super::family(ui.ctx(), Some(family)))).textures_delta.clear();
            }
        }
        let data = ctx.fonts(|f| f.definitions().font_data.clone());
        let ours: Vec<_> = data.iter().filter(|(k, _)| k.starts_with("edit-letters:")).collect();
        // A face egui cannot read keeps the interface's font (`refused`): nothing to share.
        if ours.len() < 2 {
            crate::test_skip::say(&format!("SKIPPED the_faces_of_one_file_share_it: egui does not take the faces of {families:?} in {file:?}"));
            return;
        }
        assert_eq!(ours.len(), 2, "{file:?} {families:?}: {:?}", ours.iter().map(|(k, _)| k).collect::<Vec<_>>());
        assert!(std::sync::Arc::ptr_eq(&ours[0].1.font, &ours[1].1.font), "{file:?}: two copies of the file for {families:?}");
    }
}
