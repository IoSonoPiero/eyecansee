//! How much text the pages of a PDF have already, for EyeCanSee to leave out of an OCR those that
//! need none (engine 1.7, `letters`; `protocol` says how it is asked and answered). Only said here,
//! as numbers: what is a page with text and what a scan with a stamp on it, EyeCanSee decides.

use std::path::Path;
use std::time::Instant;

use crate::pages::Pages;
use crate::protocol::Answer;
use crate::rewrite::Raw;
use crate::sheet::Sheet;
use crate::text::BLOCK;

/// The most letters counted on a page: past them it has text, whatever else is on it.
pub const MOST: u32 = 1000;

/// What there is on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Its letters and digits, up to `MOST`, and how many of them are invisible.
    pub letters: u32,
    pub hidden: u32,
    /// How much of it its images cover, from 0 to 100; 0 when `letters` is `MOST`.
    pub images: u8,
}

impl Look {
    fn of(raw: &Raw, page: u32) -> Look {
        let mut look = Look::default();
        let Some(sheet) = Sheet::open(raw, page) else { return look };
        sheet.marks(|m| {
            if m.char.is_alphanumeric() {
                look.letters += 1;
                look.hidden += u32::from(m.hidden);
            }
            look.letters < MOST
        });
        if look.letters < MOST {
            look.images = sheet.images();
        }
        look
    }
}

impl Pages {
    /// `Look` of `count` pages from `first`: fewer when the document ends or `BLOCK` has gone by. A
    /// file only hayro opens has no text, as for `chars`, and no images are looked for.
    pub fn letters(&mut self, path: &Path, first: u32, count: u32) -> Answer {
        let total = match self.count(path) {
            Answer::Pages(n) => n,
            e => return e,
        };
        let lib = self.pdfium;
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let raw = match (lib, &doc.pdfium) {
            (Some(lib), Some(_)) => Raw::open(lib, &doc.data, doc.key.password.as_ref()),
            _ => None,
        };
        let (start, mut pages) = (Instant::now(), Vec::new());
        for page in first..first.saturating_add(count).min(total) {
            if !pages.is_empty() && start.elapsed() > BLOCK {
                break;
            }
            pages.push(raw.as_ref().map_or_else(Look::default, |raw| Look::of(raw, page)));
        }
        Answer::Letters { pages, total }
    }
}
