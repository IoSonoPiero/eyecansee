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
            Ok(img) if !thumb => log!("image {index} {name:?}: {}x{}", img.resolution()[0], img.resolution()[1]),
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
            if self.page_in_place(index, &name) {
                return;
            }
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
            // Come after the viewer was closed (24/12): kept, it stayed in memory until the viewer
            // opened again, which reads it again (`prefetch_full`). A slideshow shows it, but models.
            if self.viewing.is_none() && (self.show.is_none() || crate::model::is_model(&name)) {
                log!("image {index} {name:?}: come after the viewer was closed, let go");
                return;
            }
            let tex = image.map(|img| Picture::new(ctx, &name, img, halves));
            self.full.insert(index, tex);
            self.frames.first_drawn(&name);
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
        // Nor that of a page of a TIFF asked before the one shown now (#439); a page no longer
        // there is answered with the first.
        if let Ok(Some(m)) = &meta
            && let Some((at, total)) = m.page()
            && at != self.meta_wait.page
            && self.meta_wait.page < total
        {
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

    /// An error reading the details of the file `index`, as the panel says it (defect 5 seen on Windows 11,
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

    /// The details of `file` for the line under its thumbnail, when it has some. None for a file
    /// whose thumbnail is made (the cache not open, or not written yet) left it asked, with its
    /// size only, until the folder was opened again: asked again, once (MIN, 16/12). Before its
    /// thumbnail none is the answer, and `on_loaded` asks again.
    pub(super) fn on_info(&mut self, file: File, info: Option<crate::thumb_details::Info>) {
        let v = crate::thumb_details::version(&file);
        let Some(info) = info else {
            let made = self.files().iter().position(|f| (&f.path, f.size, &f.modified) == (&file.path, file.size, &file.modified)).is_some_and(|i| self.thumb_state.generated.contains(&i));
            if made && self.thumb_state.info_retried.insert(v.clone()) {
                self.thumb_state.info_asked.remove(&v);
            }
            return;
        };
        self.thumb_state.thumb_infos.insert(v, info);
    }

    /// What the viewer is to hold: the pictures around the one shown, or nothing once it is closed.
    pub(crate) fn hold_for_viewer(&mut self) {
        match self.viewing {
            Some(_) if self.closing_itself() => {}
            Some(current) => self.prefetch_full(current),
            None => self.beside_pictures_go(),
        }
    }

    /// With the viewer closed, what comes with a file's picture for the viewer alone (its model or
    /// drawing, its frames or pages, the video of a motion photo, its panorama) goes once that
    /// picture came (24/12): kept, it stayed in memory until the viewer opened again. Not before:
    /// opened again meanwhile, the file is not read again, and would be without it. A slideshow
    /// shows none of it.
    pub(crate) fn beside_pictures_go(&mut self) {
        let empty = self.model.meshes.is_empty() && self.model.cad.drawings.is_empty() && self.frames.read.is_empty() && self.motion.read.is_empty() && self.pano.read.is_empty();
        if self.viewing.is_some() || empty {
            return;
        }
        let coming: std::collections::HashSet<String> = self.pending.iter().filter_map(|&i| Some(self.files().get(i)?.path.clone())).collect();
        self.model.meshes.retain(|p, _| coming.contains(p));
        self.model.cad.drawings.retain(|p, _| coming.contains(p));
        self.frames.read.retain(|p, _| coming.contains(p));
        self.motion.read.retain(|p, _| coming.contains(p));
        self.pano.read.retain(|p, _| coming.contains(p));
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
mod info_tests {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::loader::INFOS_ASKED;
    use crate::thumb_details::version;

    /// Question 5 of 16/12 (MIN): a thumbnail just made comes to the grid before the cache's
    /// writer has written it and its details; the grid asked its details again at once, found
    /// nothing in the cache, and the file stayed asked, with its size only, until the folder was
    /// read again. Here the writer is held, as on a slow disk, until the details are asked again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn details_of_a_thumbnail_just_made_come() {
        if own_folder("messages::read::info_tests::details_of_a_thumbnail_just_made_come") {
            return;
        }
        let dir = folder("details-just-made", &["a.png"]);
        let held = crate::thumbcache::Held::new();
        let mut h = Harness::new(&dir);
        let v = version(&h.app.files()[0]);
        h.until(|app| app.thumb_state.generated.contains(&0), "the thumbnail of a.png made");
        h.until(|app| app.thumb_state.info_asked.contains(&v), "its details asked again");
        // Waiting for the writer; asked without waiting, the answer without details would come first.
        h.until(|_| crate::thumbcache::WRITTEN_ASKED.load(std::sync::atomic::Ordering::SeqCst) > 0, "the details waiting for the cache's writer");
        drop(held);
        h.until(|app| app.thumb_state.thumb_infos.get(&v).and_then(|i| i.pixels) == Some([8, 6]), "the pixels of a.png under its thumbnail");
    }

    /// MIN, the same seen another way: details on their way when the folder is read again and
    /// found changed (a new generation) were dropped with the answers of the generation before,
    /// and their files stayed asked, with their size only, until the folder was opened again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn details_on_their_way_when_the_folder_changes_come() {
        if own_folder("messages::read::info_tests::details_on_their_way_when_the_folder_changes_come") {
            return;
        }
        let dir = folder("details-folder-changes", &["a.png"]);
        let mut h = Harness::new(&dir);
        let v = version(&h.app.files()[0]);
        h.until(|app| app.thumb_state.thumb_infos.get(&v).and_then(|i| i.pixels).is_some(), "the details of a.png");
        // As if asked and not answered yet: its answer is of the generation before the new listing.
        h.app.thumb_state.thumb_infos.clear();
        h.app.thumb_state.info_asked.insert(v.clone());
        let Some(Ok(mut changed)) = h.app.listings.get(&h.app.dir).cloned() else { panic!("a.png not listed") };
        let b = crate::source::File { path: h.app.files()[0].path.replace("a.png", "b.png"), ..h.app.files()[0].clone() };
        std::fs::copy(dir.join("a.png"), dir.join("b.png")).unwrap();
        changed.files.push(b);
        let open = h.app.dir.clone();
        h.app.swap_listing(&open, changed);
        h.until(|app| app.thumb_state.thumb_infos.get(&v).and_then(|i| i.pixels) == Some([8, 6]), "the pixels of a.png after the folder changed");
    }

    /// MIN (16/12): no details for a file whose thumbnail is made (the cache not open, or not
    /// written yet) left it asked, with its size only, until the folder was opened again. Asked
    /// again once; a second answer without details leaves it as it is (not asked at every frame).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn no_details_for_a_thumbnail_made_asks_them_again_once() {
        if own_folder("messages::read::info_tests::no_details_for_a_thumbnail_made_asks_them_again_once") {
            return;
        }
        let dir = folder("details-none", &["a.png"]);
        let mut h = Harness::new(&dir);
        let (file, v) = (h.app.files()[0].clone(), version(&h.app.files()[0]));
        h.until(|app| app.thumb_state.generated.contains(&0) && app.thumb_state.thumb_infos.get(&v).and_then(|i| i.pixels).is_some(), "the details of a.png");
        let none = |h: &mut Harness| {
            h.app.thumb_state.thumb_infos.clear();
            h.app.thumb_state.info_asked.insert(v.clone());
            h.app.tx.send(crate::loader::Msg::Info { generation: h.app.generation, file: file.clone(), info: None }).unwrap();
            // In the window at the first of them; the grid asks what it asks at the next one.
            let asked = INFOS_ASKED.get();
            for _ in 0..5 {
                h.frame(Vec::new());
            }
            INFOS_ASKED.get() - asked
        };
        assert_eq!(none(&mut h), 1, "not asked again");
        h.until(|app| app.thumb_state.thumb_infos.get(&v).and_then(|i| i.pixels) == Some([8, 6]), "the pixels of a.png asked again");
        assert_eq!(none(&mut h), 0, "asked again a second time");
        assert!(h.app.thumb_state.info_asked.contains(&v) && !h.app.thumb_state.thumb_infos.contains_key(&v), "asked again a second time");
    }
}

#[cfg(test)]
mod phone_info_tests {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::thumb_details::version;

    /// MIN (16/12) on a phone: a folder never seen of mtp-rs's virtual phone, made of folders of
    /// this computer, with ten photos made up here (noise, of ten sizes), and a new cache file.
    /// Its openings answer busy for a while (`thumbcache::Busy`), as when the loader's threads open
    /// the new file at the same moment (one time in two in the scene of the guide); the opening
    /// tried then stayed failed for the whole session, and the details never came. Once the ten
    /// thumbnails are made, the pixels of each must come under it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn details_of_a_new_folder_of_a_phone_come() {
        if own_folder("messages::read::phone_info_tests::details_of_a_new_folder_of_a_phone_come") {
            return;
        }
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = folder("phone-details", &[]);
        let camera = root.join("phone/DCIM/Camera");
        std::fs::create_dir_all(&camera).unwrap();
        for i in 0..10u32 {
            let (w, h) = (320 + 160 * i, 240 + 120 * i);
            let noise = |x: u32, y: u32| (x.wrapping_mul(2_654_435_761).wrapping_add(y.wrapping_mul(40_503)).wrapping_mul(i + 1) >> 13) as u8;
            let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([noise(x, y), noise(y, x), noise(x + 7, y + 3)]));
            let mut jpeg = Vec::new();
            image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
            std::fs::write(camera.join(format!("IMG_{i:02}.jpg")), jpeg).unwrap();
        }
        // A made-up serial number, of no phone.
        let serial = format!("eyecansee-test-details-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], ..Default::default() };
        let device = register_virtual_device(&config);
        let busy = crate::thumbcache::Busy::for_a_while(std::time::Duration::from_secs(1));
        let mut h = Harness::start(&format!("mtp://{serial}/Internal storage/DCIM/Camera/"));
        h.until(|app| app.files().len() == 10, "the folder of the phone listed");
        h.until_within(120, |app| (0..10).all(|i| app.thumb_state.generated.contains(&i)), "the thumbnails made");
        let with_pixels = |app: &crate::App| app.files().iter().filter(|f| app.thumb_state.thumb_infos.get(&version(f)).and_then(|i| i.pixels).is_some()).count();
        let wait = crate::test_wait::Wait::new();
        while with_pixels(&h.app) < 10 && !wait.over() {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let got = with_pixels(&h.app);
        drop(h);
        drop(busy);
        unregister_virtual_device(device.location_id);
        assert!(got == 10, "{} of 10 without pixels, long after the last thumbnail", 10 - got);
    }
}

#[cfg(test)]
mod meta_tests {
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// Defect 5 seen on Windows 11 (9/12): with the NAS switched off the boxes of the metadata showed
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
        h.app.loader.as_ref().unwrap().load_meta(h.app.generation, 1, gone, 0);
        h.until(|app| matches!(app.meta, Some((1, Err(_)))), "the metadata of the file gone not read");
        let Some((_, Err(e))) = &h.app.meta else { unreachable!() };
        assert!(!e.contains("(permanent)") && !e.contains("os error"), "OpenDAL's text shown: {e}");
        assert!(e.contains("gone.png"), "the file not named: {e}");
    }
}
