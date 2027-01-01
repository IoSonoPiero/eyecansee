//! The details of a file: the metadata panel and the lines under the thumbnails. Moved out of
//! `loader.rs` on 2026-12-22, without changes.

use std::sync::atomic::Ordering;

use super::{Loader, Msg, WRITTEN_WITHIN, with_id};
use crate::source::File;
use crate::video_read::video_meta;
use crate::{decode, thumbcache};

impl Loader {
    /// Metadata for the panel: saved in the cache with the thumbnails, otherwise read from the file
    /// (the thumbnail may come from the cache, without having read it); on the phone it goes
    /// through the same queue as the viewer images.
    /// The details of `files` (the thumbnails on screen) for the lines under them, one after the
    /// other: from the cache, or read from the file once (`thumb_queue::file_info`).
    /// `read`: how much of a file whose details are not kept may be read for them.
    pub fn load_infos(&self, generation: u64, files: Vec<File>, read: crate::thumb_details::Read) {
        #[cfg(test)]
        super::INFOS_ASKED.set(super::INFOS_ASKED.get() + 1);
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        let current = self.generation.clone();
        self.rt.spawn(async move {
            // A thumbnail just made comes to the grid before the cache's writer has written it and
            // its details, which the grid then asks: they are read once written (MIN, 16/12).
            if !tokio::task::spawn_blocking(|| crate::thumbcache::written(WRITTEN_WITHIN)).await.unwrap_or(true) {
                log!("thumbnail details: the cache still writing after {WRITTEN_WITHIN:?}, read as it is");
            }
            for file in files {
                if current.load(Ordering::Relaxed) != generation {
                    return;
                }
                let info = crate::thumb_queue::file_info(&op, &base, &file, read).await;
                let _ = tx.send(Msg::Info { generation, file, info });
                ctx.request_repaint();
            }
        });
    }

    /// `page`: of a TIFF of several pages, whose data (from 0); the answer says it (`meta::page_of`).
    pub fn load_meta(&self, generation: u64, index: usize, file: File, page: usize) {
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        let current = self.generation.clone();
        let permits = self.full.clone();
        self.rt.spawn(async move {
            // A place that is not this computer's disk: nothing of the file, not even what was read
            // before, until it answers now (Piero, 10/12 evening).
            if op.place(&file.path).is_some()
                && let Err(e) = op.size(&file.path).await
            {
                let _ = tx.send(Msg::Meta { generation, index, meta: Err(with_id(e)) });
                ctx.request_repaint();
                return;
            }
            // From the cache first: what was read once comes at once. A video's key counts the
            // files beside it too (`video_read::meta_key`).
            let key = crate::video_read::meta_key(&op, &file).await;
            let saved = {
                let (base, key) = (base.clone(), key.clone());
                tokio::task::spawn_blocking(move || thumbcache::load_meta(&base, &key)).await.ok().flatten()
            };
            // Those of the first page: of another one only when the file has no other, as when they
            // were read before the pages were counted (#439).
            let of_page = |m: &crate::meta::Meta| !m.tiff_not_counted() && (page == 0 || m.page().is_none_or(|(_, total)| total < 2));
            if let Some(meta) = saved.as_deref().and_then(crate::meta::Meta::from_json).filter(of_page) {
                let _ = tx.send(Msg::Meta { generation, index, meta: Ok(Some(meta)) });
                ctx.request_repaint();
                return;
            }
            let _permit = permits.acquire_owned().await;
            if current.load(Ordering::Relaxed) != generation {
                return;
            }
            let path = file.path.clone();
            // No EXIF in videos, and they are not read whole.
            let meta = if decode::is_played(&path) {
                video_meta(&op, &path).await
            } else if decode::is_pdf(&path) || decode::is_encrypted(&path) {
                // Not a photo: its details are not looked for in it (#396).
                Ok(None)
            } else {
                let sidecar = crate::sidecar::read(&op, &path).await;
                match crate::meta_read::read(&op, &path, file.size).await {
                    Ok(bytes) => tokio::task::spawn_blocking(move || read_page(&bytes, &path, sidecar.as_ref(), page)).await.map_err(|e| e.to_string()),
                    // With its Fluent id, said in the panel in the user's words (`on_meta`).
                    Err(e) => Err(with_id(e)),
                }
            };
            if let Ok(Some(m)) = &meta
                && m.page().is_none_or(|(at, _)| at == 0)
            {
                thumbcache::save_meta(&base, &key, m.to_json());
            }
            let _ = tx.send(Msg::Meta { generation, index, meta });
            ctx.request_repaint();
        });
    }
}

/// The details in `bytes`, of the page `page` (from 0; the first when it is not there) when it is
/// a TIFF of several: each has its own, and alone, as the XMP is searched in the whole file.
fn read_page(bytes: &[u8], name: &str, sidecar: Option<&crate::sidecar::Sidecar>, page: usize) -> Option<crate::meta::Meta> {
    let total = crate::tiff_file::count(bytes, name).unwrap_or(1);
    let at = if page < total { page } else { 0 };
    let alone = (total > 1).then(|| crate::tiff_file::rewrite::alone(bytes, at));
    let mut meta = crate::meta::read_file_with(alone.as_deref().unwrap_or(bytes), name, sidecar)?;
    if total > 1 || meta.tiff_not_counted() {
        meta.set_page(at, total);
    }
    Some(meta)
}

#[cfg(test)]
mod tests;
