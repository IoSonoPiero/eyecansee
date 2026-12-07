//! PDFs read in the background (#396): the first page for a thumbnail and for the viewer, the
//! pages of the viewer's column as it asks for them, at the size it shows them (PDF35), ahead of
//! the thumbnails (`pdf_engine::for_viewer`). The engine blocks: called on blocking threads.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use eframe::egui::{ColorImage, Context};

use super::{Loader, Msg, THUMB_SIDE, with_id};
use crate::pdf::{Doc, Got, OnDisk, picture};
use crate::source::{File, Store};

/// What the engine is given of the PDF at `path`: the file of this computer where it is (not
/// through gvfs, `occt::local`), otherwise its bytes, to copy (`for_engine`).
async fn read(op: &Store, path: &str) -> Result<Result<PathBuf, Vec<u8>>, crate::source::Error> {
    match crate::occt::local(op, path) {
        Some(local) => Ok(Ok(local)),
        None => op.read(path).await.map(Err),
    }
}

/// The PDF as the engine reads it, from `read`: on a blocking thread (a copy is written).
fn for_engine(read: Result<PathBuf, Vec<u8>>) -> Result<OnDisk, String> {
    match read {
        Ok(local) => Ok(OnDisk::local(local)),
        Err(bytes) => OnDisk::copy(&bytes),
    }
}

/// The first page of the PDF at `path` for the viewer; the PDF itself, with its pages and its
/// copy kept while it is open, goes to the viewer before it (`Got::Doc`).
pub(super) async fn first_page(op: &Store, path: &str, tx: &Sender<Msg>, ctx: &Context) -> Result<ColorImage, String> {
    crate::pdf::ready()?;
    let read = read(op, path).await.map_err(with_id)?;
    let (tx, ctx, path) = (tx.clone(), ctx.clone(), path.to_string());
    tokio::task::spawn_blocking(move || {
        let (first, doc) = crate::pdf_engine::for_viewer(|| for_engine(read)?.opened())?;
        let _ = tx.send(Msg::Pdf(Got::Doc(path, Arc::new(doc))));
        ctx.request_repaint();
        Ok(first)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

/// The thumbnail of a PDF, its first page, saved in the cache as the others are. Without the
/// engine nothing is read nor saved: the error (`pdf::missing`) is kept in memory only, until
/// the engine arrives (`pdf_engine_arrived`).
pub(crate) async fn thumbnail(op: &Store, base: &str, file: File) -> Result<ColorImage, String> {
    crate::pdf::ready()?;
    let read = read(op, &file.path).await.map_err(|(_, detail)| format!("{}{detail}", crate::thumb_queue::NOT_TRIED))?;
    let base = base.to_string();
    tokio::task::spawn_blocking(move || {
        crate::pdf_engine::after_viewer();
        let img = image::DynamicImage::ImageRgba8(for_engine(read)?.page(0, THUMB_SIDE)?);
        crate::thumbcache::save(&base, &file, &img);
        Ok(crate::decode::to_color_image(img))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

impl Loader {
    /// Page `page` of the PDF `doc` open in the viewer at `path`, its long side `side` at most,
    /// sent as `Got::Page` with its smaller copies.
    pub(crate) fn pdf_page(&self, path: String, doc: Arc<Doc>, page: u32, side: u32) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn_blocking(move || {
            let image = crate::pdf_engine::for_viewer(|| doc.file.page(page, side)).map(|p| crate::mipmap::Halved::of(picture(p)));
            let _ = tx.send(Msg::Pdf(Got::Page { path, page, side, image }));
            ctx.request_repaint();
        });
    }

    /// `ask` about the text of the PDF `doc` open in the viewer at `path` (#425), answered as
    /// `Got::Text`, ahead of the thumbnails as its pages.
    pub(crate) fn pdf_text(&self, path: String, doc: Arc<Doc>, ask: crate::pdf_text::TextAsk) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn_blocking(move || {
            let answer = crate::pdf_engine::for_viewer(|| doc.file.text(&ask));
            let _ = tx.send(Msg::Pdf(Got::Text { path, ask, answer }));
            ctx.request_repaint();
        });
    }
}
