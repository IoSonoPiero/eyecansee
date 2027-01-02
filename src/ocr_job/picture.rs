//! The text of a picture, or of a part of it, and a picture, or all the pages of a TIFF, as a new PDF
//! with their text: each page as large as its picture, a JPEG in it byte for byte and shown as its EXIF
//! says, any other picture without loss, with its metadata (`encode::pdf`). The file is only read.

use image::DynamicImage;

use super::reading::told;
use super::{NO_TEXT, Progress, Reader};
use crate::ocr_engine::{Page, TOO_LARGE};
use crate::source::{self, Error, File, Store};
use crate::transform::Turn;
use crate::view_memory::{self, NotRead, Use};

/// A picture read for the OCR.
pub(crate) struct Picture {
    pub(super) bytes: Vec<u8>,
    name: String,
    /// The XMP of its sidecar.
    pub(super) sidecar: Option<Vec<u8>>,
    /// How the viewer shows it turned, not saved in the file: of a TIFF of several pages, its page `shown`.
    pub(super) turn: Turn,
    pub(super) shown: Option<usize>,
}

impl Picture {
    /// How its page `n` is seen: only the one the viewer shows is turned there.
    fn turn_of(&self, n: Option<usize>) -> Turn {
        if n.is_some() && self.shown.is_some() && n != self.shown { Turn::default() } else { self.turn }
    }

    /// The file `path` of `store`, whose place is `base`: `listed`, `turn` and the page `shown` as the viewer has them.
    /// One the user opened although too large for the memory is read all the same.
    pub(crate) async fn read(store: &Store, (base, path): (&str, &str), listed: Option<&File>, (turn, shown): (Turn, Option<usize>)) -> Result<Picture, Error> {
        let bytes = match view_memory::read(store, path, listed, Use::Whole, view_memory::anyway(base, path, false)).await {
            Ok(bytes) => bytes,
            Err(NotRead::TooLarge(need)) => return Err((TOO_LARGE, format!("{need} bytes"))),
            Err(NotRead::Failed(e)) => return Err(store.told(e).await),
        };
        let sidecar = crate::sidecar::read(store, path).await.map(|s| s.xmp);
        Ok(Picture { bytes, name: source::name(path).to_string(), sidecar, turn, shown })
    }

    /// A picture of the tests.
    #[cfg(all(test, any(target_os = "linux", all(windows, feature = "pdf"))))]
    pub(super) fn made_up(bytes: Vec<u8>, name: &str, turn: Turn) -> Picture {
        Picture { bytes, name: name.to_string(), sidecar: None, turn, shown: None }
    }

    /// The text of the picture, or of `area` of it: left, top, right and bottom as it is seen, from 0
    /// to 1. `page`: of a TIFF of several, from 0. `NO_TEXT` without any.
    pub(crate) fn text(&self, page: Option<usize>, area: Option<[f32; 4]>, reader: &Reader, p: &Progress) -> Result<String, Error> {
        let page = crate::tiff_file::count(&self.bytes, &self.name).map(|n| page.unwrap_or(0).min(n.saturating_sub(1)));
        let original = self.decoded(page, reader)?;
        // Of the whole picture, not of the part.
        let dpi = told(original.said_dpi(), original.image.width().max(original.image.height()));
        let mut image = original.image;
        self.turn_of(page).apply(&mut image);
        if let Some(area) = area {
            image = cut(&image, area).ok_or((NO_TEXT, String::new()))?;
            // A small part of a large picture is made larger, and that picture is not.
            reader.enough(reader.need(image.width().into(), image.height().into()))?;
        }
        let (image, _) = reader.upright(image, dpi, &p.cancel)?;
        let text = reader.engine.text(Page { image: &image, dpi }, reader.languages(), &p.cancel)?;
        if text.trim().is_empty() { Err((NO_TEXT, String::new())) } else { Ok(text) }
    }

    /// The picture upright as its file says, with its metadata, unless the memory is not enough for it
    /// and for its reading.
    fn decoded(&self, page: Option<usize>, reader: &Reader) -> Result<crate::encode::Original, Error> {
        reader.enough(self.need(page, reader))?;
        let alone = page.map(|n| crate::tiff_file::rewrite::alone(&self.bytes, n));
        let bytes = alone.as_deref().unwrap_or(&self.bytes);
        let image = crate::decode::decode_full(bytes, &self.name).map_err(|e| match () {
            _ if crate::pixel_limit::is_too_large(&e) => (TOO_LARGE, e),
            _ => crate::fault::not_opened(&self.name, e),
        })?;
        Ok(crate::encode::Original::with_meta_beside(image, bytes, &self.name, self.sidecar.as_deref()).alone())
    }

    /// The memory that decoding the picture and reading it take.
    fn need(&self, page: Option<usize>, reader: &Reader) -> u64 {
        let alone = page.filter(|n| *n > 0).map(|n| crate::tiff_file::rewrite::alone(&self.bytes, n));
        let bytes = alone.as_deref().unwrap_or(&self.bytes);
        let [w, h] = crate::decode::header(bytes, &crate::inside::real_name(bytes, &self.name)).map_or([0, 0], |h| h.size.map(|v| v as u64));
        view_memory::estimate(bytes, bytes.len() as u64, &self.name, Use::Whole).need.saturating_add(reader.need(w, h))
    }
}

/// The part `area` of `image` (`Picture::text`), whole pixels; `None` for one outside or without any.
fn cut(image: &DynamicImage, [left, top, right, bottom]: [f32; 4]) -> Option<DynamicImage> {
    let at = |v: f32, side: u32| (f64::from(v.clamp(0.0, 1.0)) * f64::from(side)).round() as u32;
    let (w, h) = (image.width(), image.height());
    let (x, y) = (at(left, w), at(top, h));
    let (w, h) = (at(right, w).checked_sub(x)?, at(bottom, h).checked_sub(y)?);
    (w > 0 && h > 0).then(|| image.crop_imm(x, y, w, h))
}

#[cfg(feature = "pdf")]
mod pdf {
    use super::super::reading::{self, Sheet};
    use super::super::scan::{Made, NotMade, OLD_ENGINE, Unread, WRITING, fault, with_text};
    use super::*;
    use crate::encode::Format;
    use crate::encode::pdf::{self, Document};
    use crate::ocr_engine::CANCELLED;
    use crate::pdf::OnDisk;
    use crate::pdf_engine::ocr::OcrPage;

    impl Picture {
        /// How many pages it has: those of a TIFF, or one.
        pub(crate) fn count(&self) -> usize {
            crate::tiff_file::count(&self.bytes, &self.name).unwrap_or(1).max(1)
        }

        /// The page `n` (from 0) as it is seen, `side` pixels at most on its longest side.
        pub(crate) fn drawn(&self, n: usize, side: u32) -> Result<image::RgbaImage, String> {
            let alone = (self.count() > 1).then(|| crate::tiff_file::rewrite::alone(&self.bytes, n));
            let mut image = crate::decode::decode_full(alone.as_deref().unwrap_or(&self.bytes), &self.name)?;
            self.turn_of(Some(n)).apply(&mut image);
            if image.width().max(image.height()) <= side { Ok(image.into_rgba8()) } else { Ok(crate::reduce::fit(&image, side)) }
        }

        /// The name of its PDF: "photo.pdf". `remade::write_new` gives it a number if it is taken.
        pub(crate) fn pdf_name(name: &str) -> String {
            crate::batch::with_ext(name, Format::Pdf)
        }

        /// The new PDF. A page whose text cannot be read is in it all the same, and is told
        /// (`Made::unread`); none is made when a page cannot be decoded, which would be missing, nor
        /// when none has a text.
        pub(crate) fn searchable(&self, reader: &Reader, p: &Progress) -> Result<Made, NotMade> {
            engine_reads()?;
            let wanted = self.pages()?;
            let (mut doc, mut broken) = (Document::new(), None);
            let need = |n: &Option<usize>| self.need(*n, reader);
            let found = reading::pages(reader, p, &wanted, need, |&n| {
                self.sheet(n, reader, &mut doc).map_err(|error| {
                    // The job ends: the page would be missing from the PDF.
                    broken = Some(Unread { page: n.unwrap_or(0) as u32, error });
                    (CANCELLED, String::new())
                })
            });
            if let Some(unread) = broken {
                return Err(NotMade { error: unread.error.clone(), unread: vec![unread] });
            }
            let numbers: Vec<u32> = (0..wanted.len() as u32).collect();
            let (texts, unread) = with_text(&numbers, found?)?;
            let doc = doc.finish().map_err(|e| self.refused(e))?;
            let bytes = self.with(&doc, &texts, reader)?;
            p.check()?;
            Ok(Made { bytes, read: texts.len(), skipped: 0, turned: texts.iter().filter(|t| t.turn > 0).count(), unread })
        }

        /// Its pages: those of a TIFF, or the only one.
        fn pages(&self) -> Result<Vec<Option<usize>>, Error> {
            let Some(count) = crate::tiff_file::count(&self.bytes, &self.name) else { return Ok(vec![None]) };
            if crate::tiff_file::pages(&mut std::io::Cursor::new(&self.bytes)).is_ok_and(|p| p.cut) {
                return Err((crate::batch::pages::PAGES_CUT_PDF, self.name.clone()));
            }
            Ok((0..count).map(Some).collect())
        }

        /// The page `n` put in `doc`, and as it is to be read.
        fn sheet(&self, n: Option<usize>, reader: &Reader, doc: &mut Document) -> Result<Sheet, Error> {
            let original = self.decoded(n, reader)?;
            let dpi = told(original.said_dpi(), original.image.width().max(original.image.height()));
            let turn = self.turn_of(n);
            let turned = turn.turned(&original.image);
            let image = turned.as_ref().unwrap_or(&original.image);
            let file = n.is_none().then_some(&self.bytes[..]);
            doc.add(original.scan_page(image, file, turn, original.scan_dpi()).map_err(|e| self.refused(e))?).map_err(|e| self.refused(e))?;
            Ok(Sheet { image: turned.unwrap_or(original.image), dpi })
        }

        /// The PDF `doc` with its `texts`, by the PDF engine.
        fn with(&self, doc: &[u8], texts: &[OcrPage], reader: &Reader) -> Result<Vec<u8>, Error> {
            reader.enough((doc.len() as u64).saturating_mul(WRITING))?;
            let file = OnDisk::copy(doc).map_err(fault)?;
            let pages = file.pages().map_err(fault)?;
            let made = crate::pdf_engine::for_viewer(|| file.searchable(pages, texts)).map_err(fault)?.ok_or((OLD_ENGINE, String::new()))?;
            if made.bytes.starts_with(b"%PDF-") { Ok(made.bytes) } else { Err(("pdf-error-write", String::new())) }
        }

        fn refused(&self, e: String) -> Error {
            match e.as_str() {
                pdf::PAST_LIMIT => (pdf::PAST_LIMIT, Self::pdf_name(&self.name)),
                pdf::TOO_LARGE => (pdf::TOO_LARGE, String::new()),
                _ => ("error-detail", e),
            }
        }
    }

    /// The PDF engine there is puts a text in a PDF: asked of a small one made here, before the work and
    /// not after it.
    fn engine_reads() -> Result<(), Error> {
        let small = crate::encode::Original::with_meta(DynamicImage::new_luma8(8, 8), &[]);
        let mut doc = Document::new();
        let page = small.scan_page(&small.image, None, Turn::default(), 300).and_then(|page| doc.add(page)).and_then(|()| doc.finish());
        let file = OnDisk::copy(&page.map_err(|e| ("error-detail", e))?).map_err(fault)?;
        file.letters(0, 1).map_err(fault)?.map(|_| ()).ok_or((OLD_ENGINE, String::new()))
    }
}
