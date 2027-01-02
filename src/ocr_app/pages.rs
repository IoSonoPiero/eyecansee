//! The document of the window "Recognize text", a PDF or a picture: read on a thread of its own, and its
//! pages drawn small for the preview, one at a time (`small_pages`).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::{self, ColorImage};

use super::Target;
use crate::App;
use crate::ocr_job::{self, Picture, Save};
use crate::pdf_pages::remade::Opened;
use crate::small_pages::{Pictures, Small};

/// The longest side of a page of the preview, in pixels: sharp also on a screen of twice the points.
const SIDE: u32 = 1200;

/// What is read, as the job takes it.
pub(super) enum Open {
    /// And why it cannot be saved in a new file, or over itself (Fluent ids).
    Pdf(Opened, [Option<&'static str>; 2]),
    Picture(Picture),
}

pub(super) struct Document {
    pub(super) open: Open,
    pub(super) pages: usize,
}

impl Document {
    /// Why it cannot be saved so (a Fluent id).
    pub(super) fn off(&self, save: Save) -> Option<&'static str> {
        match &self.open {
            Open::Pdf(_, off) => off[usize::from(save == Save::Replace)],
            Open::Picture(_) => None,
        }
    }

    fn drawn(&self, n: usize) -> Result<ColorImage, String> {
        let image = match &self.open {
            Open::Pdf(from, _) => crate::pdf_engine::for_viewer(|| from.doc.file.page(n as u32, SIDE))?,
            Open::Picture(picture) => picture.drawn(n, SIDE)?,
        };
        Ok(ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw()))
    }
}

/// The document while the window is open.
pub(super) struct Pages {
    come: Option<Receiver<Result<Document, String>>>,
    pub(super) document: Option<Arc<Document>>,
    /// The page of the preview, from 0.
    pub(super) shown: usize,
    small: Arc<Small>,
    pub(super) pictures: Pictures,
}

impl Pages {
    /// The document is there, or why it could not be read (as `I18n::load_error` has it).
    pub(super) fn follow(&mut self, ctx: &egui::Context) -> Result<(), String> {
        match self.come.as_ref().map(Receiver::try_recv) {
            Some(Ok(read)) => {
                let document = read?;
                self.shown = self.shown.min(document.pages.saturating_sub(1));
                (self.come, self.document) = (None, Some(Arc::new(document)));
            }
            Some(Err(TryRecvError::Disconnected)) => return Err("pdf-engine-failed\u{1}".into()),
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if let Some(document) = self.document.clone() {
            let shown = self.shown;
            self.small.come(ctx, &mut self.pictures);
            self.small.want(ctx, &mut self.pictures, [shown], |n| n.abs_diff(shown) <= 1, move |n| document.drawn(n));
        }
        Ok(())
    }

    /// Nothing is being read or drawn.
    #[cfg(all(test, target_os = "linux"))]
    pub(super) fn at_rest(&self) -> bool {
        self.document.is_some() && self.pictures.contains_key(&self.shown) && self.small.at_rest()
    }
}

impl App {
    /// The document of `target` read for the window, from the page the viewer shows.
    pub(super) fn ocr_pages(&self, ctx: &egui::Context, target: &Target) -> Pages {
        let (of, rt, rule) = (target.clone(), self.rt.handle().clone(), self.pdf_change_rule());
        let open = self.pdf.docs.get(&target.path).filter(|_| self.viewed(&target.path));
        let (doc, shown) = (open.map(|o| o.doc.clone()), open.map_or(target.page.unwrap_or(0), |o| o.shown));
        let (tx, come) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        crate::logging::spawn_named("ocr-open", move || {
            let _ = tx.send(read(&rt, of, doc, rule));
            repaint.request_repaint();
        });
        Pages { come: Some(come), document: None, shown, small: Arc::default(), pictures: Pictures::new() }
    }
}

fn read(rt: &tokio::runtime::Handle, target: Target, doc: Option<Arc<crate::pdf::Doc>>, rule: bool) -> Result<Document, String> {
    let (at, listed) = ((target.base.as_str(), target.path.as_str()), target.listed.as_ref());
    if !crate::decode::is_pdf(&target.path) {
        let picture = rt.block_on(Picture::read(&target.store, at, listed, (target.turn, target.page))).map_err(|(id, detail)| format!("{id}\u{1}{detail}"))?;
        return Ok(Document { pages: picture.count(), open: Open::Picture(picture) });
    }
    let doc = doc.map_or_else(|| crate::pdf_pages::read_doc(rt, &target.store, at, listed), Ok)?;
    let (can, seen) = (crate::pdf_engine::for_viewer(|| doc.file.writable())?, doc.file.seen());
    let (place, pages) = (target.place(), doc.pages as usize);
    let off = [Save::Beside, Save::Replace].map(|save| ocr_job::off(&place, &can, seen.len(), rule, save));
    Ok(Document { open: Open::Pdf(Opened { place, doc, seen }, off), pages })
}
