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
        let image = image.map_err(|e| super::kept_error(&self.i18n, e, thumb));
        let name = self.files().get(index).map(|f| f.path.clone()).unwrap_or_default();
        match &image {
            Err(e) => log!("{} {index} {name:?}: ERROR {e}", if thumb { "thumbnail" } else { "image" }),
            Ok(img) if !thumb => log!("image {index} {name:?}: {}x{}", img.size[0], img.size[1]),
            Ok(_) => {}
        }
        if thumb {
            self.generated.insert(index);
            // Its details are saved with it: asked again if they were not there before.
            if let Some(v) = self.files().get(index).map(crate::thumb_details::version)
                && !self.thumb_infos.contains_key(&v)
            {
                self.info_asked.remove(&v);
            }
            // Generated in the background far from the screen: it stays on disk only.
            if self.thumb_keep.contains(&index) {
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
            m => m,
        };
        self.meta = Some((index, meta));
    }

    /// The details of `file` for the line under its thumbnail, when it has some.
    pub(super) fn on_info(&mut self, file: File, info: Option<crate::thumb_details::Info>) {
        if let Some(info) = info {
            self.thumb_infos.insert(crate::thumb_details::version(&file), info);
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
