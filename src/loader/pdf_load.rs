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

/// Why `read` gave nothing: the engine would refuse the file for its size (its own error), or the
/// read failed.
enum NotRead {
    Size(String),
    Read(crate::source::Error),
}

/// What the engine is given of the PDF at `path`: the file of this computer where it is (not
/// through gvfs, `occt::local`), otherwise its bytes, to copy (`for_engine`), unless its size in
/// its folder's listing (`listed`) is past what the engine opens: then neither read nor copied, a
/// read whole into memory and written whole to the temporary folder for nothing (PV.1).
async fn read(op: &Store, path: &str, listed: Option<&File>) -> Result<Result<PathBuf, Vec<u8>>, NotRead> {
    if let Some(local) = crate::occt::local(op, path) {
        return Ok(Ok(local));
    }
    if let Some(f) = listed.filter(|f| f.path == path) {
        crate::pdf::fits(f.size).map_err(NotRead::Size)?;
    }
    op.read(path).await.map(Err).map_err(NotRead::Read)
}

/// The PDF as the engine reads it, from `read`: on a blocking thread (a copy is written).
fn for_engine(read: Result<PathBuf, Vec<u8>>) -> Result<OnDisk, String> {
    match read {
        Ok(local) => Ok(OnDisk::local(local)),
        Err(bytes) => OnDisk::copy(&bytes),
    }
}

/// The PDF at `path` as the engine reads it, for a print (#385, PST) or its pages (`pdf_pages`,
/// #453): the file of this computer, or a copy of a phone's or a server's, kept while it is used.
/// `failed` is told the error of a read, before it is made text. Blocking: on a thread of the
/// caller's, the read through `rt`.
pub(crate) fn on_disk(rt: &tokio::runtime::Handle, op: &Store, path: &str, listed: Option<&File>, failed: impl FnOnce(&crate::source::Error)) -> Result<OnDisk, String> {
    crate::pdf::ready()?;
    let read = rt.block_on(read(op, path, listed)).map_err(|e| match e {
        NotRead::Size(e) => e,
        NotRead::Read(e) => {
            failed(&e);
            with_id(e)
        }
    })?;
    for_engine(read)
}

/// The first page of the PDF at `path` for the viewer (`listed`: as its folder lists it); the PDF
/// itself, with its pages and its copy kept while it is open, goes to the viewer before it
/// (`Got::Doc`). One that asks a password is opened with the one given for it in the folder `base`
/// (`pdf_password`), or says that the viewer should ask it.
pub(super) async fn first_page(op: &Store, base: &str, path: &str, listed: Option<&File>, tx: &Sender<Msg>, ctx: &Context) -> Result<ColorImage, String> {
    crate::pdf::ready()?;
    let read = read(op, path, listed).await.map_err(|e| match e {
        NotRead::Size(e) => e,
        NotRead::Read(e) => with_id(e),
    })?;
    let (tx, ctx, path, place) = (tx.clone(), ctx.clone(), path.to_string(), (base.to_string(), path.to_string()));
    tokio::task::spawn_blocking(move || {
        let (first, doc) = crate::pdf_engine::for_viewer(|| {
            let file = for_engine(read)?;
            crate::pdf_password::open(&file, &place)?;
            file.opened()
        })?;
        let _ = tx.send(Msg::Pdf(Got::Doc(path, Arc::new(doc))));
        ctx.request_repaint();
        Ok(first)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

/// The thumbnail of a PDF, its first page, saved in the cache as the others are. Without the
/// engine nothing is read nor saved: the error (`pdf::missing`) is kept in memory only, until
/// the engine arrives (`pdf_engine_state`). One opened with a password (`pdf_password`) has
/// none, as before it: its first page is not written on disk (PDFPW, Piero 8/12); asked once its
/// page is drawn, as the password may have come in between.
pub(crate) async fn thumbnail(op: &Store, base: &str, file: File) -> Result<ColorImage, String> {
    crate::pdf::ready()?;
    let read = read(op, &file.path, Some(&file)).await.map_err(|e| match e {
        NotRead::Size(e) => e,
        NotRead::Read((_, detail)) => format!("{}{detail}", crate::thumb_queue::NOT_TRIED),
    })?;
    let base = base.to_string();
    tokio::task::spawn_blocking(move || {
        crate::pdf_engine::after_viewer();
        let pdf = for_engine(read)?;
        let page = pdf.page(0, THUMB_SIDE)?;
        if pdf.unlocked() {
            return Err(crate::pdf_password::LOCKED.to_string());
        }
        let img = image::DynamicImage::ImageRgba8(page);
        crate::thumbcache::save(&base, &file, &img);
        Ok(crate::decode::to_color_image(img))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()))
}

/// Tests only: how many times the layers of a PDF were asked for (`Loader::pdf_layers`).
#[cfg(test)]
pub(crate) static LAYERS_ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Loader {
    /// Whether the viewer reads the file `f` in advance, as a neighbour of the one shown: not a
    /// PDF that `read` would read whole into memory and copy (a phone's, a server's) when its
    /// listing says it is over `view_memory::ONCE`; that one is read when it is shown (PV.1).
    pub(crate) fn pdf_ahead(&self, f: &File) -> bool {
        !(crate::decode::is_pdf(&f.path) && f.size > crate::view_memory::ONCE && crate::occt::local(&self.op, &f.path).is_none())
    }

    /// Page `page` of the PDF `doc` open in the viewer at `path`, its long side `side` at most, the
    /// layers `hidden` off (PDF38), sent as `Got::Page` with its smaller copies.
    pub(crate) fn pdf_page(&self, path: String, doc: Arc<Doc>, page: u32, side: u32, hidden: Option<Vec<u32>>) {
        let (tx, ctx, from) = (self.tx.clone(), self.ctx.clone(), Arc::downgrade(&doc));
        self.rt.spawn_blocking(move || {
            let image = crate::pdf_engine::for_viewer(|| doc.file.page_hiding(page, side, hidden.as_deref())).map(|p| crate::mipmap::Halved::of(picture(p)));
            let _ = tx.send(Msg::Pdf(Got::Page { path, from, page, side, hidden, image }));
            ctx.request_repaint();
        });
    }

    /// The layers of the PDF `doc` open in the viewer at `path` (PDF38), sent as `Got::Layers`.
    pub(crate) fn pdf_layers(&self, path: String, doc: Arc<Doc>) {
        #[cfg(test)]
        LAYERS_ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (tx, ctx, from) = (self.tx.clone(), self.ctx.clone(), Arc::downgrade(&doc));
        self.rt.spawn_blocking(move || {
            let known = crate::pdf_engine::for_viewer(|| doc.file.layers());
            let _ = tx.send(Msg::Pdf(Got::Layers { path, from, known }));
            ctx.request_repaint();
        });
    }

    /// The thumbnail of page `page` of the PDF `doc` open in the viewer at `path`, its long side
    /// `side` at most, for the strip at the pages' left (PDF36), sent as `Got::Thumb`; ahead of the
    /// thumbnails of the grid as the pages, with the same layers `hidden` (PDF38).
    pub(crate) fn pdf_thumb(&self, path: String, doc: Arc<Doc>, page: u32, side: u32, hidden: Option<Vec<u32>>) {
        let (tx, ctx, from) = (self.tx.clone(), self.ctx.clone(), Arc::downgrade(&doc));
        self.rt.spawn_blocking(move || {
            let image = crate::pdf_engine::for_viewer(|| doc.file.page_hiding(page, side, hidden.as_deref())).map(picture);
            let _ = tx.send(Msg::Pdf(Got::Thumb { path, from, page, hidden, image }));
            ctx.request_repaint();
        });
    }

    /// `ask` about the text of the PDF `doc` open in the viewer at `path` (#425), answered as
    /// `Got::Text`, ahead of the thumbnails as its pages.
    pub(crate) fn pdf_text(&self, path: String, doc: Arc<Doc>, ask: crate::pdf_text::TextAsk) {
        let (tx, ctx, from) = (self.tx.clone(), self.ctx.clone(), Arc::downgrade(&doc));
        self.rt.spawn_blocking(move || {
            let answer = crate::pdf_engine::for_viewer(|| doc.file.text(&ask));
            let _ = tx.send(Msg::Pdf(Got::Text { path, from, ask, answer }));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use eframe::egui::Context;

    use crate::source::{File, READS, Store};

    /// A PDF of a phone or a server that its folder says is larger than the engine opens: refused
    /// with the engine's own error before a byte is read or copied, in the viewer and for the
    /// thumbnail; one as large as the engine opens is read.
    #[test]
    fn a_remote_pdf_too_large_for_the_engine_is_not_read() {
        let _engine = crate::pdf::pretend_engine();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        rt.block_on(dal.write("big.pdf", crate::pdf::fake::file(2, None))).unwrap();
        let op = Store::Dal(dal);
        let big = crate::pdf_engine::MAX_FILE + 1;
        let listed = |size| File { path: "big.pdf".into(), size, modified: String::new() };
        let (tx, _rx) = channel();
        READS.with(|n| n.set(0));
        let viewer = rt.block_on(super::first_page(&op, "", "big.pdf", Some(&listed(big)), &tx, &Context::default()));
        assert_eq!(viewer.err(), crate::pdf::fits(big).err(), "the viewer");
        let thumb = rt.block_on(super::thumbnail(&op, "", listed(big)));
        assert_eq!(thumb.err(), crate::pdf::fits(big).err(), "the thumbnail");
        assert_eq!(READS.get(), 0, "read before it was refused");
        // The size of another file is not this one's; as large as the engine opens, it is read.
        let other = File { path: "other.pdf".into(), ..listed(big) };
        for f in [other, listed(crate::pdf_engine::MAX_FILE)] {
            assert!(matches!(rt.block_on(super::read(&op, "big.pdf", Some(&f))), Ok(Err(_))), "{} of {} bytes", f.path, f.size);
        }
        assert_eq!(READS.get(), 2);
    }
}
