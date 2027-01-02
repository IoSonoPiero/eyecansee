//! The picture of a page read whole: Save in another format and the editor, from a file, from what
//! the viewer shows of a drawing or of a 3D model, from the frame of a video. Moved out of
//! `loader.rs` on 2026-12-22, without changes.

use std::sync::Arc;

use super::{Loader, Msg, siblings};
use crate::decode;
use crate::replace::seen::Seen;
use crate::source::File;

/// The picture of a page, or why there is none.
type Picture = Result<(Arc<crate::encode::Original>, crate::mipmap::Halved, u64), String>;

/// The picture `make` gives, or its fault, sent to the page that asked with the number `asked`: it
/// was left on "Loading" for ever.
fn tell(tx: &std::sync::mpsc::Sender<Msg>, asked: u64, make: impl FnOnce() -> Picture) {
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(make));
    let _ = tx.send(Msg::Original(asked, made.unwrap_or_else(|p| Err(crate::edit_page::fault_text(p.as_ref())))));
}

/// The Ultra HDR photo `bytes` as Save as… writes it, with the memory it needs when that is over half of
/// `ram`: only the page asks, and only for a JPEG that keeps the gain map. `ram` `None`: opened anyway.
fn hdr_source(bytes: Arc<Vec<u8>>, sidecar: Option<Vec<u8>>, ram: Option<u64>) -> Option<Arc<crate::ultrahdr::Source>> {
    let large = ram.and_then(|ram| crate::save_back::edit_too_large(&bytes, ram));
    Some(Arc::new(crate::ultrahdr::Source::of(bytes, Vec::new(), Vec::new())?.beside(sidecar).needing(large)))
}

impl Loader {
    /// Original for "Save in another format": decoded in full, with a preview no larger than a texture.
    /// `edit`: for the editor, which does not take animations (`edit_page::ANIMATED`), and of a
    /// TIFF of several pages takes the page `at`. A picture too large for the memory is not decoded (over 32 MB not
    /// read past the header that tells so), unless `anyway` now or before: the page asks first.
    /// `at`: the frame or page the viewer shows (`App::frame_at`), else the first is read.
    pub fn load_original(&self, asked: u64, path: String, listed: Option<File>, edit: bool, at: Option<usize>, anyway: bool) {
        let (op, tx, ctx, anyway) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), crate::view_memory::anyway(&self.base, &path, anyway));
        self.rt.spawn(async move {
            let (sibling, local) = (siblings(op.clone(), path.clone()), crate::occt::local(&op, &path));
            let sidecar = crate::sidecar::read(&op, &path).await.map(|s| s.xmp);
            let told = tx.clone();
            // For the editor's saves over it: from its listing on a phone or a server, where the bytes
            // may come from the copy kept of the file so listed, and nothing is asked for them.
            let seen = match &listed {
                _ if !edit => None,
                Some(f) if crate::kept::remote(&op) => Some(Seen::listed(f)),
                _ => Some(Seen::of(&op, &path).await),
            };
            let r = match crate::view_memory::read(&op, &path, listed.as_ref(), crate::view_memory::Use::Whole, anyway).await {
                Ok(bytes) => tokio::task::spawn_blocking(move || {
                    let _ = told.send(Msg::RealName(path.clone(), crate::inside::real_name(&bytes, &path).into_owned()));
                    let pages = crate::tiff_file::count(&bytes, &path);
                    if let Some(pages) = pages {
                        let _ = told.send(Msg::Paged(path.clone(), pages));
                    }
                    let at = if edit { at.filter(|_| crate::save_back::pages::in_pages(&bytes, &path)) } else { at };
                    if edit && at.is_none() && crate::edit::save::animated(&bytes, &path) {
                        return Err(crate::edit_page::ANIMATED.to_string());
                    }
                    // The memory was asked of the first page (`view_memory::read`): this one may be larger.
                    if let Some(need) = at.filter(|at| edit && *at > 0 && !anyway).and_then(|at| crate::edit_page::page_too_large(&bytes, &path, at)) {
                        return Err(crate::view_memory::error(need));
                    }
                    // Nor was the gain map counted, that the editor's saves decode too (E.60).
                    if let Some(need) = (edit && !anyway).then(|| crate::save_back::edit_too_large(&bytes, crate::thumb_memory::ram())).flatten() {
                        return Err(crate::view_memory::error(need));
                    }
                    // Before the picture: Save as… says that it saves only this one.
                    if !edit && crate::edit::save::animated(&bytes, &path) {
                        let _ = told.send(Msg::Animated(path.clone()));
                    }
                    // The frame or page shown, its metadata from the file with that page first.
                    let (image, file, notes) = match at {
                        Some(at) => crate::frames::picture(&bytes, &path, at, anyway).map(|(image, file)| (image, file, Vec::new()))?,
                        None => {
                            let (image, notes) = crate::occt::from_file(local, || decode::decode_full_noted(&bytes, &path, &sibling))?;
                            (image, std::borrow::Cow::Borrowed(&bytes[..]), notes)
                        }
                    };
                    let mut original = crate::encode::Original::with_meta_beside(image, &file, &path, sidecar.as_deref());
                    drop(file);
                    original.notes = notes;
                    // To know this page again in the file as it is when it is saved.
                    original.mark = pages.and_then(|_| crate::tiff_file::mark::Mark::of(&bytes, at.unwrap_or(0)));
                    // Save in another format writes the picture alone (`Original::alone`); the
                    // editor needs the whole XMP to save a phone photo as it was.
                    let mut original = if edit { original } else { original.alone() };
                    let size = bytes.len() as u64;
                    // A page of several is looked for in the file as it is at each save (`edit_page::pages`).
                    let several = original.mark.is_some_and(|m| m.several);
                    let bytes = Arc::new(bytes);
                    original.scene = decode::light::is(&bytes).then(|| (bytes.clone(), Some(crate::transform::Turn::default())));
                    if let Some(seen) = seen.filter(|_| !several) {
                        let seen = seen.with(crate::tiff_file::mark::sha256(&bytes));
                        let _ = told.send(Msg::EditRead(asked, bytes, seen));
                    } else if !edit {
                        // An Ultra HDR photo saved as JPEG stays one (#66).
                        original.hdr = hdr_source(bytes, original.sidecar.clone(), (!anyway).then(crate::thumb_memory::ram));
                    }
                    let preview = crate::mipmap::Halved::of(decode::preview(&original.image));
                    Ok((Arc::new(original), preview, size))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string())),
                Err(e) => Err(e.message(|(_, detail)| detail)),
            };
            let _ = tx.send(Msg::Original(asked, r));
            ctx.request_repaint();
        });
    }

    /// A layout of a CAD drawing, as the viewer shows it, for "Save in another format".
    pub fn drawing_original(&self, asked: u64, drawing: Arc<crate::cad::Drawing>, file_size: u64) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn_blocking(move || {
            tell(&tx, asked, || {
                decode::cad_render(&drawing, decode::CAD_SIDE, None).map(|img| {
                    let image = image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(img).into_rgb8());
                    let preview = crate::mipmap::Halved::of(decode::preview(&image));
                    (Arc::new(crate::encode::Original::with_meta(image, &[])), preview, file_size)
                })
            });
            ctx.request_repaint();
        });
    }

    /// The 3D model in the viewer as the camera shows it, for "Save in another format" (as `load_original`).
    pub fn model_original(&self, asked: u64, mesh: Arc<crate::model::Mesh>, view: crate::render3d::View, size: [u32; 2], file_size: u64) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn_blocking(move || {
            tell(&tx, asked, || {
                // Opaque: no note about transparency in the window.
                let image = image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(crate::render3d::render(&mesh, &view, size[0], size[1], 2)).into_rgb8());
                let preview = crate::mipmap::Halved::of(decode::preview(&image));
                let mut original = crate::encode::Original::with_meta(image, &[]);
                original.notes = mesh.warnings.clone();
                Ok((Arc::new(original), preview, file_size))
            });
            ctx.request_repaint();
        });
    }

    /// The frame of a paused video (#16), sent by the player to `image`, as the original of
    /// Save as…, with the video's metadata (`video_frame::original`).
    pub fn frame_original(&self, asked: u64, path: String, at: f64, image: std::sync::mpsc::Receiver<image::RgbaImage>) {
        let (op, tx, ctx) = (self.op.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = crate::video_frame::original(&op, &path, at, image).await;
            if let Err(e) = &r {
                log!("frame of {path:?}: ERROR {e}");
            }
            let _ = tx.send(Msg::Original(asked, r));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fault while the picture of a drawing or of a model is made is told to the page that asked,
    /// which was left on "Loading" for ever.
    #[test]
    fn a_fault_is_told_to_the_page() {
        let (tx, rx) = std::sync::mpsc::channel();
        let made = std::thread::spawn(move || tell(&tx, 7, || panic!("made up by the test"))).join();
        assert!(matches!(rx.try_recv(), Ok(Msg::Original(7, Err(e))) if e == "made up by the test"), "nothing told");
        assert!(made.is_ok());
    }

    /// HDRJPG: a photo with a gain map larger than itself (made up, small) is counted with it, and its size
    /// asked about, not refused; not once opened anyway.
    #[test]
    fn the_gain_map_counted_for_save_as() {
        let gain = crate::ultrahdr::tests::sample(640, 480);
        let hdr = crate::ultrahdr::tests::with_gain(&crate::ultrahdr::tests::sample(64, 48), &gain);
        let need = crate::save_back::edit_too_large(&hdr, 0).unwrap();
        let large = |ram| super::hdr_source(std::sync::Arc::new(hdr.clone()), None, ram).unwrap().large;
        assert_eq!((large(Some(2 * need - 2)), large(Some(2 * need)), large(None)), (Some(need), None, None));
    }
}
