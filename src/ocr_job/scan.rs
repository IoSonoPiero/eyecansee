//! A scanned PDF made searchable: the pages without their text drawn, read and given it, invisible; the
//! others, and all the rest of the file, as they are. And what the new PDFs of the OCR have in common,
//! also that of a picture (`picture`).

use super::reading::{self, Found, Sheet};
use super::{NO_TEXT, Progress, Reader, Save};
use crate::i18n::I18n;
use crate::pdf::Writable;
use crate::pdf_engine::ocr::OcrPage;
use crate::pdf_pages::remade::{Opened, Place, barred, memory_off};
use crate::source::{self, Error};

/// Every page has its text already, and they are to be left out.
pub(crate) const ALL_HAVE_TEXT: &str = "ocr-all-have-text";
/// A PDF engine before 1.7.
pub(crate) const OLD_ENGINE: &str = "ocr-pdf-engine-old";

/// The resolution Tesseract reads best, and that of a page drawn for it.
const DPI: f32 = 300.0;
/// The longest side of a page drawn: the engine's.
const MAX_SIDE: u32 = crate::pdf_engine::MAX_SIDE;
/// How many times its bytes writing a PDF takes: measured 4 to 5 in the engine, and the new one here.
pub(super) const WRITING: u64 = 6;

/// A page that could not be read, from 0, and why: it is in the new PDF as it was. Not one without text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unread {
    pub(crate) page: u32,
    pub(crate) error: Error,
}

/// A searchable PDF in the memory, to be written.
#[derive(Debug)]
pub(crate) struct Made {
    pub(crate) bytes: Vec<u8>,
    /// The pages given their text, those left out because they had it, those put upright.
    pub(crate) read: usize,
    pub(crate) skipped: usize,
    pub(crate) turned: usize,
    pub(crate) unread: Vec<Unread>,
}

/// Why there is no new PDF. `unread`: the pages that could not be read, when it is because of them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NotMade {
    pub(crate) error: Error,
    pub(crate) unread: Vec<Unread>,
}

impl From<Error> for NotMade {
    fn from(error: Error) -> Self {
        NotMade { error, unread: Vec::new() }
    }
}

/// The place of the new PDF beside `of`, "scan (with text).pdf"; `remade::write_new` gives it a number
/// if the name is taken.
pub(crate) fn beside(of: &Place, i18n: &I18n) -> Place {
    let name = crate::pages_jobs::new_name(source::name(&of.path), &[], &["pdf"], |_, _| i18n.t("ocr-name-word"));
    Place { path: source::parent(&of.path) + &name, ..of.clone() }
}

/// Why the PDF at `place`, of `len` bytes, of which the engine said `can`, is not made searchable and
/// saved as `save` (a Fluent id): as for "Edit pages…". `rule`: `App::pdf_change_rule`.
pub(crate) fn off(place: &Place, can: &Option<Writable>, len: u64, rule: bool, save: Save) -> Option<&'static str> {
    let kept_out = place.store.no_overwrite(&place.path);
    let signed = can.as_ref().is_some_and(|c| c.signatures > 0);
    match save {
        _ if barred(can, rule).is_some() => barred(can, rule),
        _ if source::in_trash(&place.path) => Some("off-trash-change"),
        // A new file next to a temporary copy of Windows would be lost with it.
        _ if kept_out == Some("save-temp-copy") => Some("pages-off-temp"),
        Save::Replace if signed => Some("pdfpages-signed"),
        Save::Replace if kept_out.is_some() => kept_out,
        _ => memory_off(len, crate::thumb_memory::ram()),
    }
}

/// An error of `pdf` (`id\u{1}detail`) as the others here.
pub(super) fn fault(e: String) -> Error {
    const KNOWN: [&str; 14] = [
        crate::pdf_engine::MISSING,
        crate::pdf_engine::UNSAFE,
        "pdf-engine-failed",
        "pdf-error-read",
        "pdf-error-open",
        "pdf-error-password",
        "pdf-error-page",
        "pdf-error-timeout",
        "pdf-error-size",
        "pdf-error-write",
        "save-file-changed",
        "save-changed-meanwhile",
        "pdfpages-too-large",
        "error-detail",
    ];
    let (id, detail) = e.split_once('\u{1}').unwrap_or(("", &e));
    match KNOWN.into_iter().find(|k| *k == id) {
        Some(id) => (id, detail.to_string()),
        None => ("pdf-engine-failed", e.replace('\u{1}', " ")),
    }
}

/// What was found in the pages `numbers`, for the engine, and those that could not be read. An error
/// when no page has a text: that of the first that could not be read, if any, else `NO_TEXT`.
pub(super) fn with_text(numbers: &[u32], found: Vec<Result<Found, Error>>) -> Result<(Vec<OcrPage>, Vec<Unread>), NotMade> {
    let (mut texts, mut unread) = (Vec::new(), Vec::new());
    for (&page, found) in numbers.iter().zip(found) {
        match found {
            Ok(Found { turn, text: Some(text) }) => texts.push(OcrPage { page, turn, text }),
            Ok(Found { text: None, .. }) => {}
            Err(error) => {
                log!("ocr: page {} not read: {error:?}", page + 1);
                unread.push(Unread { page, error });
            }
        }
    }
    match unread.first() {
        _ if !texts.is_empty() => Ok((texts, unread)),
        Some(first) => Err(NotMade { error: first.error.clone(), unread }),
        None => Err((NO_TEXT, String::new()).into()),
    }
}

/// A PDF to be made searchable.
pub(crate) struct Scan {
    /// Opened with its password, if it has one, as for "Edit pages…".
    pub(crate) from: Opened,
    /// The pages with their text already are left out (`Choices::skip`).
    pub(crate) skip: bool,
    pub(crate) save: Save,
    /// `App::pdf_change_rule`.
    pub(crate) rule: bool,
}

impl Scan {
    /// The new PDF; the file is only read. A page that cannot be read stays as it was, and is told
    /// (`Made::unread`); nothing is made when none has a text to recognize.
    pub(crate) fn make(&self, reader: &Reader, p: &Progress) -> Result<Made, NotMade> {
        let (file, pages) = (&self.from.doc.file, self.from.doc.pages);
        let (can, len) = (file.writable().map_err(fault)?, file.seen().len());
        if let Some(id) = off(&self.from.place, &can, len, self.rule, self.save) {
            return Err((id, source::name(self.from.path()).to_string()).into());
        }
        reader.enough(len.saturating_mul(WRITING))?;
        let wanted = self.wanted(p)?;
        log!("ocr: {:?}: {} of {pages} pages to read, in {:?}", self.from.path(), wanted.len(), reader.names);
        if wanted.is_empty() {
            return Err((ALL_HAVE_TEXT, String::new()).into());
        }
        let found = reading::pages(reader, p, &wanted, |&n| self.need(n, reader), |&n| self.draw(n));
        // First: a file changed meanwhile is why a page could not be drawn.
        self.from.same().map_err(fault)?;
        let (texts, unread) = with_text(&wanted, found?)?;
        reader.enough(len.saturating_mul(WRITING).saturating_add(2 * texts.iter().map(|t| t.text.len() as u64).sum::<u64>()))?;
        let made = self.from.make(|file| file.searchable(pages, &texts)).map_err(fault)?;
        // The engine is not stopped halfway: what it made is let go here.
        p.check()?;
        Ok(Made { bytes: made.bytes, read: texts.len(), skipped: pages as usize - wanted.len(), turned: texts.iter().filter(|t| t.turn > 0).count(), unread })
    }

    /// The pages to read, from 0. The engine is asked of one even when all are: one before 1.7 is told
    /// before the work, not after it.
    fn wanted(&self, p: &Progress) -> Result<Vec<u32>, Error> {
        let pages = self.from.doc.pages;
        let (mut wanted, mut at) = (Vec::new(), 0);
        while at < pages {
            p.check()?;
            crate::pdf_engine::after_viewer();
            let block = self.from.doc.file.letters(at, if self.skip { pages - at } else { 1 }).map_err(fault)?;
            let block = block.ok_or((OLD_ENGINE, String::new()))?;
            if !self.skip {
                return Ok((0..pages).collect());
            }
            if block.pages.is_empty() {
                return Err(("pdf-error-page", format!("{} pages, not {pages}", block.total)));
            }
            wanted.extend((at..).zip(&block.pages).filter(|(_, l)| !l.has_text()).map(|(n, _)| n));
            at += block.pages.len() as u32;
        }
        Ok(wanted)
    }

    /// The longest side to draw the page `n` at, the other one, and its resolution then.
    fn size(&self, n: u32) -> (u32, f64, u32) {
        let [w, h] = self.from.doc.sizes.get(n as usize).copied().unwrap_or([595.0, 842.0]);
        let long = w.max(h).max(1.0);
        let side = ((long / 72.0 * DPI).ceil() as u32).clamp(1, MAX_SIDE);
        (side, f64::from(side) * f64::from(w.min(h).max(0.0) / long), ((side as f32 * 72.0 / long).round() as u32).max(1))
    }

    /// The memory that reading the page `n` takes.
    fn need(&self, n: u32, reader: &Reader) -> u64 {
        let (side, other, _) = self.size(n);
        reader.need(side.into(), other.ceil() as u64)
    }

    fn draw(&self, n: u32) -> Result<Sheet, Error> {
        let (side, _, dpi) = self.size(n);
        // The viewer's requests first: the engine does one thing at a time.
        crate::pdf_engine::after_viewer();
        let image = self.from.doc.file.page(n, side).map_err(fault)?;
        Ok(Sheet { image: image::DynamicImage::ImageRgba8(image).into_rgb8().into(), dpi: reading::told(Some(dpi), side) })
    }
}
