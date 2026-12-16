//! What the loader read of a file of the open folder: its picture or its thumbnail, its metadata
//! for the panel, the details under its thumbnail, its model or drawing, and whether it is a
//! panorama. Moved out of `messages.rs` on 2026-12-04 (audit 1.17).

use std::sync::Arc;

use eframe::egui::{self, ColorImage};

use crate::mipmap::{self, Picture};
use crate::source::File;
use crate::{App, meta};

impl App {
    pub(super) fn on_loaded(&mut self, ctx: &egui::Context, index: usize, thumb: bool, image: Result<ColorImage, String>, halves: Vec<ColorImage>) {
        // A drawing near the one shown not prepared in advance (M15.1B): no error, nothing kept;
        // read when it is shown, also if it is shown already.
        if !thumb
            && let Err(e) = &image
            && crate::view_memory::not_ahead(e)
        {
            self.pending.remove(&index);
            if let Some(f) = self.files().get(index) {
                log!("image {index} {:?}: not prepared in advance", f.path);
                self.model.cad.not_ahead.insert(f.path.clone());
            }
            return;
        }
        let image = image.map_err(|e| super::kept_error(&self.i18n, e, thumb));
        let name = self.files().get(index).map(|f| f.path.clone()).unwrap_or_default();
        match &image {
            Err(e) => log!("{} {index} {name:?}: ERROR {e}", if thumb { "thumbnail" } else { "image" }),
            Ok(img) if !thumb => log!("image {index} {name:?}: {}x{}", img.size[0], img.size[1]),
            Ok(_) => {}
        }
        if thumb {
            self.thumb_state.generated.insert(index);
            // Its details are saved with it: asked again if they were not there before.
            if let Some(v) = self.files().get(index).map(crate::thumb_details::version)
                && !self.thumb_state.thumb_infos.contains_key(&v)
            {
                self.thumb_state.info_asked.remove(&v);
            }
            // Generated in the background far from the screen: it stays on disk only.
            if self.thumb_state.thumb_keep.contains(&index) {
                // Its halves here: small, and drawn down to 64 points (`mipmap`).
                let tex = image.map(|img| Picture::now(ctx, &name, img, mipmap::SMALLEST_THUMB));
                self.thumbs.insert(index, tex);
            }
        } else {
            self.pending.remove(&index);
            // A PDF's picture without the PDF (let go by `on_pdf_read`, or as the viewer moved far
            // from it): not kept, so that it is asked again, with the PDF, when it is shown.
            #[cfg(feature = "pdf")]
            if image.is_ok() && crate::decode::is_pdf(&name) && !self.pdf.docs.contains_key(&name) {
                log!("image {index} {name:?}: a PDF's first page come without it, let go");
                return;
            }
            match image.as_ref().ok().and_then(crate::decode::own_size) {
                Some(size) => self.own_sizes.insert(name.clone(), size),
                None => self.own_sizes.remove(&name),
            };
            let tex = image.map(|img| Picture::new(ctx, &name, img, halves));
            self.full.insert(index, tex);
        }
    }

    /// What the loader read of a PDF for the viewer; the PDF itself (`pdf::Got::Doc`) let go when
    /// it comes after the viewer was closed (and no slideshow shows it): kept, it held its copy of
    /// a file of a phone or a server in the temporary folder until the viewer opened again (PV.5).
    #[cfg(feature = "pdf")]
    pub(super) fn on_pdf_read(&mut self, ctx: &egui::Context, got: crate::pdf::Got) {
        if let crate::pdf::Got::Doc(path, _) = &got
            && self.viewing.is_none()
            && self.show.is_none()
        {
            log!("pdf: {path:?} read after the viewer was closed, let go");
            return;
        }
        self.on_pdf(ctx, got);
    }

    pub(crate) fn on_meta(&mut self, index: usize, meta: Result<Option<meta::Meta>, String>) {
        if let Err(e) = &meta {
            log!("metadata {index}: ERROR {e}");
        }
        // The answers do not come in the order asked (one from the cache overtakes a slow one):
        // that of a file selected before would stay in the panel under the file selected now,
        // which is not asked again. It is in the cache for when its file is selected.
        if self.meta_asked != Some((self.generation, index)) {
            return;
        }
        // A video or an audio file without the engine: why, in words, not libmpv's error.
        let played = self.files().get(index).is_some_and(|f| crate::decode::is_played(&f.path));
        let meta = match meta {
            Err(_) if played && !crate::mpv::available() => Err(self.engine_note()),
            Err(e) => Err(self.meta_error(index, e)),
            m => m,
        };
        self.meta = Some((index, meta));
    }

    /// An error reading the details of the file `index`, as the panel says it (defect 5 of winvm,
    /// 9/12: OpenDAL's text was shown): one of the source, sent with its Fluent id
    /// (`id\u{1}detail`), in the user's words, the share out of reach with its folder
    /// (`fault::unreached`); ours of `TOLD`, and any other text, as they came (`I18n::told`).
    fn meta_error(&self, index: usize, e: String) -> String {
        let Some((id, detail)) = e.split_once('\u{1}').filter(|(id, _)| !crate::fault::TOLD.iter().any(|(k, _)| k == id)) else { return e };
        let folder = self.files().get(index).map(|f| crate::source::parent(&f.path));
        match folder.filter(|d| crate::fault::unreached(cfg!(windows), detail) && self.on_network_share(d)) {
            Some(d) => self.i18n.error(crate::source::NETWORK_UNREACHED, &self.display(&d)),
            None => self.i18n.error(id, detail),
        }
    }

    /// The details of `file` for the line under its thumbnail, when it has some.
    pub(super) fn on_info(&mut self, file: File, info: Option<crate::thumb_details::Info>) {
        if let Some(info) = info {
            self.thumb_state.thumb_infos.insert(crate::thumb_details::version(&file), info);
        }
    }

    pub(super) fn on_mesh(&mut self, index: usize, mesh: Arc<crate::model::Mesh>) {
        if let Some(f) = self.files().get(index) {
            self.model.meshes.insert(f.path.clone(), mesh);
        }
    }

    pub(super) fn on_drawing(&mut self, index: usize, drawing: Arc<crate::cad::Drawing>) {
        // The first of two drawings compared shows the comparison (`cad_compare_view`).
        if let Some(f) = self.files().get(index).filter(|f| !self.comparing(&f.path)) {
            self.model.cad.drawings.insert(f.path.clone(), drawing);
        }
    }

    /// `pano`: the part of the sphere the picture at `path` covers; `None`, not a panorama.
    pub(super) fn on_pano(&mut self, path: String, pano: Option<crate::pano::Pano>) {
        match pano {
            Some(pano) => {
                log!("panorama {path:?}: {pano:?}");
                self.pano.read.insert(path, pano);
            }
            None => {
                self.pano.read.remove(&path);
            }
        }
    }
}

#[cfg(all(test, feature = "pdf"))]
mod tests {
    use std::sync::Arc;

    use crate::audit_family_1::{Harness, folder, own_folder_with};
    use crate::loader::Msg;
    use crate::pdf::{Got, OnDisk, fake};

    /// The copies of PDFs of phones and servers in the temporary folder.
    fn copies() -> usize {
        let prefix = crate::pdf::temp_prefix();
        std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&prefix)).count()
    }

    /// PV.5: a PDF whose reading ends after the viewer was closed (Esc on a PDF of a server, still
    /// coming) is let go with its copy and its picture, not kept until the viewer opens again;
    /// opened again, it is read again and shown with its pages.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_pdf_read_after_the_viewer_closed_is_let_go() {
        if own_folder_with("messages::read::tests::a_pdf_read_after_the_viewer_closed_is_let_go", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("pdf-closed", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(3, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        let b = h.app.files()[1].path.clone();
        h.until(|a| a.pdf.docs.contains_key(&b) && a.full.get(&1).is_some_and(Result::is_ok), "the PDF shown");
        h.app.close_viewer();
        h.frame(Vec::new());
        // As the loader sends them for a PDF of a server: the PDF with its copy, then its first page.
        let before = copies();
        let (first, doc) = OnDisk::copy(&fake::file(3, None)).unwrap().opened().unwrap();
        assert_eq!(copies(), before + 1);
        h.app.tx.send(Msg::Pdf(Got::Doc(b.clone(), Arc::new(doc)))).unwrap();
        h.app.tx.send(Msg::Loaded { generation: h.app.generation, index: 1, thumb: false, image: Ok(first), halves: Vec::new() }).unwrap();
        h.frame(Vec::new());
        assert!(h.app.pdf.docs.is_empty(), "the PDF kept with the viewer closed");
        assert_eq!(copies(), before, "its copy left in the temporary folder");
        assert!(!h.app.full.contains_key(&1), "its first page kept without it");
        h.app.activate(1);
        h.until(|a| a.pdf.docs.contains_key(&b) && a.full.get(&1).is_some_and(Result::is_ok), "the PDF shown again, with its pages");
    }
}

#[cfg(test)]
mod meta_tests {
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// Defect 5 of winvm (9/12): with the NAS switched off the boxes of the metadata showed
    /// OpenDAL's text, "NotFound (permanent) at read, context: { service: fs … } (os error 53)".
    /// The share out of reach is said with its folder (only of a share: a server's error is its own).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_metadata_of_a_share_out_of_reach_say_so() {
        if own_folder("messages::read::meta_tests::the_metadata_of_a_share_out_of_reach_say_so") {
            return;
        }
        crate::watch::AS_NETWORK.set(true);
        let mut h = Harness::new(&folder("meta-nas", &["a.png"]));
        let raw = if cfg!(windows) { "NotFound (permanent) at read, context: { service: fs, path: a.png } => The network path was not found. (os error 53)" } else { "Unexpected (permanent) at read, context: { service: fs, path: a.png } => No route to host (os error 113)" };
        h.app.meta_asked = Some((h.app.generation, 0));
        h.app.on_meta(0, Err(format!("{}\u{1}{raw}", crate::source::NOT_FOUND)));
        let said = h.app.i18n.error(crate::source::NETWORK_UNREACHED, &h.app.display(&h.app.dir));
        assert_eq!(h.app.meta.as_ref().map(|(_, m)| m.as_ref().err().cloned()), Some(Some(said)));
    }

    /// The same for a file gone meanwhile: what the loader read with its Fluent id, said in the
    /// user's words, not OpenDAL's text. Asked of the loader for a file not there, as the panel
    /// asks for the one selected (`meta_asked`): the cache of the real one cannot answer.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_metadata_of_a_file_gone_say_it_in_words() {
        if own_folder("messages::read::meta_tests::the_metadata_of_a_file_gone_say_it_in_words") {
            return;
        }
        let mut h = Harness::new(&folder("meta-gone", &["a.png", "b.png"]));
        (h.app.selected, h.app.cursor) = (1, true);
        h.app.meta_asked = Some((h.app.generation, 1));
        let gone = crate::source::File { path: h.app.files()[1].path.replace("b.png", "gone.png"), size: 10, modified: "gone".into() };
        h.app.loader.as_ref().unwrap().load_meta(h.app.generation, 1, gone);
        h.until(|app| matches!(app.meta, Some((1, Err(_)))), "the metadata of the file gone not read");
        let Some((_, Err(e))) = &h.app.meta else { unreachable!() };
        assert!(!e.contains("(permanent)") && !e.contains("os error"), "OpenDAL's text shown: {e}");
        assert!(e.contains("gone.png"), "the file not named: {e}");
    }
}
