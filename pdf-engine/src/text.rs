//! The text of the pages, through PDFium (engine 1.2): `chars` (the characters of a page with
//! their boxes, for selecting), `text` (the text to copy) and `find` (`protocol` says how they are
//! asked and answered; `fold` has the rules of the text and of the search). hayro gives no text: a
//! file only hayro opens has none, as a scanned page.
//!
//! The characters of the pages read for `text` and `find` are kept with the file (`Kept`), so a
//! second search in a long PDF does not read it again.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pdfium_render::prelude::*;

use crate::fold::{self, Ch, Options};
use crate::pages::{Doc, Pages, Password};
use crate::protocol::{Answer, CharBox, Code, FoundPage, MAX_HITS};

/// How long a `text` or `find` answer goes on before it stops at the end of a page, well within
/// the engine's limit of 20 s (`main::LIMIT`); EyeCanSee asks for the rest.
pub const BLOCK: Duration = Duration::from_secs(2);
/// The characters kept for each open file, 4 bytes each: the 11.6 million of the largest PDF of
/// the collection (1 224 pages) fit.
const KEPT_CHARS: usize = 16 << 20;
/// The most characters of a page: past it, a page without text for selecting, copying and searching
/// alike, so that a page made for it fills neither the engine's memory nor EyeCanSee's, which keeps
/// the characters of the pages on screen (S8.1). Far more than any page of a real PDF: on 8/12/2026
/// the densest page of the collection (142 PDFs of `test-files`) has 65 213, a 1:24 000 topographic
/// map; the next 18 713, a page of tables of a budget of 1 224 pages; an A0 page filled with text of
/// 4 points, about 840 000.
pub const MAX_CHARS: usize = 1_000_000;

/// What is kept of an open file's text between requests.
#[derive(Default)]
pub struct Kept {
    copy: Option<bool>,
    pages: Vec<Option<Arc<[Ch]>>>,
    chars: usize,
}

impl Pages {
    /// Every character of `page` with its box (`protocol`, `chars`).
    pub fn chars(&mut self, path: &Path, page: u32) -> Answer {
        let lib = self.pdfium;
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let copy = copy(lib, doc);
        let Some(p) = &doc.pdfium else {
            let size = doc.hayro.as_ref().and_then(|h| h.pages().get(page as usize).map(|pg| pg.render_dimensions()));
            return size.map_or_else(|| Answer::Error(Code::Page, format!("{page}")), |size| Answer::Chars { copy, size, chars: Vec::new() });
        };
        let Some(index) = i32::try_from(page).ok().filter(|i| *i < p.pages().len()) else {
            return Answer::Error(Code::Page, format!("{page}"));
        };
        let pg = match p.pages().get(index) {
            Ok(pg) => pg,
            Err(e) => return Answer::Error(Code::Open, format!("PDFium: {e:?}")),
        };
        let size = (pg.width().value, pg.height().value);
        let Some(text) = pg.text().ok().filter(within) else {
            doc.kept.keep(page, Arc::from([]));
            return Answer::Chars { copy, size, chars: Vec::new() };
        };
        let map = Map::of(&pg);
        let (raw, bounds): (Vec<_>, Vec<_>) = text
            .chars()
            .iter()
            .map(|c| {
                let r = c.loose_bounds().or_else(|_| c.tight_bounds()).ok();
                (raw(&c), r.and_then(|r| map.as_ref().map(|m| m.rect(&r))).unwrap_or_default())
            })
            .unzip();
        let codes: Arc<[Ch]> = fold::from_pdfium(&raw).into();
        let chars = codes.iter().zip(bounds).map(|(&ch, bounds)| CharBox { ch, bounds }).collect();
        doc.kept.keep(page, codes);
        Answer::Chars { copy, size, chars }
    }

    /// The text to copy from character `from.1` of page `from.0` up to `to.1` of page `to.0`
    /// (`protocol`, `text`): fewer pages when the document ends or `BLOCK` has gone by.
    pub fn text(&mut self, path: &Path, from: (u32, u32), to: (u32, u32)) -> Answer {
        let lib = self.pdfium;
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let copy = copy(lib, doc);
        let last = to.0.min(page_total(doc).saturating_sub(1));
        let start = Instant::now();
        let mut pages = Vec::new();
        for page in from.0..=last {
            if !pages.is_empty() && start.elapsed() > BLOCK {
                break;
            }
            let chars = doc.page_chars(page);
            let a = if page == from.0 { from.1 } else { 0 };
            let b = if page == to.0 { to.1 } else { u32::MAX };
            pages.push((page, fold::text(&chars, a as usize, b as usize)));
        }
        Answer::Text { copy, pages }
    }

    /// The matches of `query` in `count` pages from `first` (`protocol`, `find`): fewer pages when
    /// the document ends, `BLOCK` has gone by or `MAX_HITS` have been found.
    pub fn find(&mut self, path: &Path, first: u32, count: u32, options: Options, query: &str) -> Answer {
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let total = page_total(doc);
        let start = Instant::now();
        let (mut pages, mut hits) = (Vec::new(), 0);
        for page in first..first.saturating_add(count).min(total) {
            if !pages.is_empty() && (start.elapsed() > BLOCK || hits >= MAX_HITS) {
                break;
            }
            let found = doc.find_on(page, query, options);
            hits += found.hits.len();
            pages.push(found);
        }
        Answer::Found { pages, total }
    }
}

impl Doc {
    /// The characters of `page`: kept from before, or read now and kept while there is room. None
    /// (an empty list) for a page PDFium cannot read, a page past the end, or with hayro.
    fn page_chars(&mut self, page: u32) -> Arc<[Ch]> {
        if let Some(Some(c)) = self.kept.pages.get(page as usize) {
            return c.clone();
        }
        let Some(p) = &self.pdfium else { return Arc::from([]) };
        let read = || -> Option<Arc<[Ch]>> {
            let pg = p.pages().get(i32::try_from(page).ok()?).ok()?;
            let text = pg.text().ok().filter(within)?;
            let raw: Vec<_> = text.chars().iter().map(|c| raw(&c)).collect();
            Some(fold::from_pdfium(&raw).into())
        };
        let chars = read().unwrap_or_else(|| Arc::from([]));
        self.kept.keep(page, chars.clone());
        chars
    }

    /// The matches of `query` on `page` with their boxes. A page not kept is read once, for its
    /// characters and the boxes.
    fn find_on(&mut self, page: u32, query: &str, options: Options) -> FoundPage {
        let kept = self.kept.pages.get(page as usize).cloned().flatten();
        let found = |chars: &[Ch]| fold::find(chars, query, options, MAX_HITS);
        let Some(p) = &self.pdfium else { return FoundPage { page, chars: 0, hits: Vec::new() } };
        let load = || p.pages().get(i32::try_from(page).unwrap_or(i32::MAX)).ok();
        if let Some(chars) = kept {
            let hits = found(&chars);
            if hits.is_empty() {
                return FoundPage { page, chars: chars.len() as u32, hits: Vec::new() };
            }
            // Only a page with matches is read again, for their boxes.
            let pg = load();
            let text = pg.as_ref().and_then(|pg| Some((pg.text().ok()?, Map::of(pg))));
            return FoundPage { page, chars: chars.len() as u32, hits: with_boxes(text.as_ref(), hits) };
        }
        let pg = load();
        let text = pg.as_ref().and_then(|pg| Some((pg.text().ok().filter(within)?, Map::of(pg))));
        let chars: Arc<[Ch]> = text.as_ref().map_or_else(|| Arc::from([]), |(t, _)| fold::from_pdfium(&t.chars().iter().map(|c| raw(&c)).collect::<Vec<_>>()).into());
        let hits = with_boxes(text.as_ref(), found(&chars));
        self.kept.keep(page, chars.clone());
        FoundPage { page, chars: chars.len() as u32, hits }
    }
}

/// The matches `found` with their boxes: PDFium's, one for each line of a match
/// (`FPDFText_CountRects`), in the space of `chars`; none when the page's text or its map is
/// missing.
fn with_boxes(text: Option<&(PdfPageText, Option<Map>)>, found: Vec<(u32, u32)>) -> Vec<(u32, u32, Vec<[f32; 4]>)> {
    found
        .into_iter()
        .map(|(first, count)| {
            let boxes = match text {
                Some((t, Some(m))) => t.segments_subset(first as usize, count as usize).iter().map(|s| m.rect(&s.bounds())).collect(),
                _ => Vec::new(),
            };
            (first, count, boxes)
        })
        .collect()
}

impl Kept {
    fn keep(&mut self, page: u32, chars: Arc<[Ch]>) {
        let i = page as usize;
        if self.chars + chars.len() > KEPT_CHARS || i >= 1 << 20 {
            return;
        }
        if self.pages.len() <= i {
            self.pages.resize(i + 1, None);
        }
        if self.pages[i].is_none() {
            self.chars += chars.len();
            self.pages[i] = Some(chars);
        }
    }
}

/// Whether the page's `text` has no more characters than a page can (`MAX_CHARS`): otherwise it is
/// taken as a page without text, its characters not even listed.
fn within(text: &PdfPageText) -> bool {
    usize::try_from(text.len()).is_ok_and(|n| n <= MAX_CHARS)
}

/// A character as `fold::from_pdfium` takes it.
fn raw(c: &PdfPageTextChar) -> (u32, bool, bool) {
    (c.unicode_value(), c.is_generated().unwrap_or(false), c.is_hyphen().unwrap_or(false))
}

fn page_total(doc: &Doc) -> u32 {
    match (&doc.pdfium, &doc.hayro) {
        (Some(p), _) => u32::try_from(p.pages().len()).unwrap_or(0),
        (None, Some(h)) => u32::try_from(h.pages().len()).unwrap_or(u32::MAX),
        (None, None) => 0,
    }
}

impl Pages {
    /// What the owner of the file at `path` allows (`protocol`, `permissions`, engine 1.4).
    pub fn permissions(&mut self, path: &Path) -> Answer {
        let lib = self.pdfium;
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let a = match (lib, &doc.pdfium) {
            (Some(lib), Some(d)) => allowed(lib, d, &doc.data, doc.key.password.as_ref().map(Password::as_str)),
            // hayro alone: not known, allowed.
            _ => Allowed { print: true, copy: true },
        };
        Answer::Permissions { print: a.print, copy: a.copy }
    }
}

/// Whether `doc` lets its text be copied, asked once.
fn copy(lib: Option<&Pdfium>, doc: &mut Doc) -> bool {
    if let Some(c) = doc.kept.copy {
        return c;
    }
    let c = match (lib, &doc.pdfium) {
        (Some(lib), Some(d)) => copy_allowed(lib, d, &doc.data, doc.key.password.as_ref().map(Password::as_str)),
        // hayro alone: not known, allowed.
        _ => true,
    };
    doc.kept.copy = Some(c);
    c
}

/// Whether the owner of the file lets its text be copied: bit 5 of /P in its /Encrypt (PDF 32000,
/// table 22: "copy or otherwise extract text and graphics"), as PDFium reads it. Not
/// pdfium-render's `can_extract_text_and_graphics`, which for revisions 3 and 4 reads bit 10 (text
/// for accessibility) and says yes on a file that forbids copying, and does not know revisions 5
/// and 6. pdfium-render 0.9.7 keeps its handle of the document to itself: an encrypted file is
/// opened a second time, raw, for `FPDF_GetDocPermissions`. A file not encrypted, or one that
/// cannot be asked, is allowed. Tried on 7/12/2026: AES-128 (R4) owner-only of the collection,
/// RC4 R2 and R3 made by hand, with and without copying; AES-256 R5 and R6 of the collection
/// (`aes_256_with_only_the_owners_password`), which pdfium-render does not know (an error).
/// `data`: the bytes `doc` was opened from; `password`: the one that opened it (`Pages::unlock`).
pub fn copy_allowed(lib: &Pdfium, doc: &PdfDocument, data: &[u8], password: Option<&str>) -> bool {
    allowed(lib, doc, data, password).copy
}

/// What the owner allows: bits 3 (print) and 5 (copy) of /P, read as `copy_allowed` says. Bit 12
/// (printing at full quality) is not asked: a file that allows printing at all is printed.
pub fn allowed(lib: &Pdfium, doc: &PdfDocument, data: &[u8], password: Option<&str>) -> Allowed {
    let p = permission_bits(lib, doc, data, password);
    Allowed { print: p & (1 << 2) != 0, copy: p & (1 << 4) != 0 }
}

/// Whether the owner of a file allows printing it and copying its text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Allowed {
    pub print: bool,
    pub copy: bool,
}

/// /P as PDFium reads it, the file opened again with the `password` that opened `doc`; every bit
/// on for a file not encrypted or one that cannot be asked. /P as the file says it also when the
/// password is its owner's (`FPDF_GetDocUserPermissions`; `FPDF_GetDocPermissions` says then every
/// bit on): the password opens the file, the owner's limits stay (PDFPW). Opened again from the
/// bytes `doc` was opened from (it read the file again, which the engine no longer does). Before, a file that
/// asks a password to open was opened here without it, not opened, and allowed all.
/// In PDFium's own type, `c_ulong`: 64 bits on Linux, 32 on Windows (no cast, which clippy finds
/// useless on one of them, CI of 0b699d43).
fn permission_bits(lib: &Pdfium, doc: &PdfDocument, data: &[u8], password: Option<&str>) -> std::ffi::c_ulong {
    const ALL: std::ffi::c_ulong = std::ffi::c_ulong::MAX;
    if matches!(doc.permissions().security_handler_revision(), Ok(PdfSecurityHandlerRevision::Unprotected)) {
        return ALL;
    }
    let b = lib.bindings();
    // SAFETY: `data` lives until after the document is closed; a document not opened (null) is
    // not used.
    unsafe {
        let h = b.FPDF_LoadMemDocument64(data, password);
        if h.is_null() {
            return ALL;
        }
        let p = b.FPDF_GetDocUserPermissions(h);
        b.FPDF_CloseDocument(h);
        p
    }
}

/// From PDFium's page space to the page as `render` draws it, in points (turned by /Rotate, the
/// origin at the top left, y downwards): PDFium's own mapping (`FPDF_PageToDevice`, which also
/// knows a box not starting at 0,0), measured once for each page on a page drawn up to 64 times
/// larger, as it gives whole pixels.
struct Map {
    o: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Map {
    fn of(page: &PdfPage) -> Option<Map> {
        let (w, h) = (page.width().value, page.height().value);
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
            return None;
        }
        let k = (1.0e6 / w.max(h)).min(64.0);
        let cfg = PdfRenderConfig::new().scale_page_by_factor(k);
        // Points for each pixel of the page PDFium measures on (its size is rounded).
        let (sx, sy) = (f64::from(w) / f64::from((w * k).round()), f64::from(h) / f64::from((h * k).round()));
        let at = |x: f32, y: f32| page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &cfg).ok().map(|(a, b)| [f64::from(a) * sx, f64::from(b) * sy]);
        let (o, ex, ey) = (at(0.0, 0.0)?, at(1000.0, 0.0)?, at(0.0, 1000.0)?);
        let per = |e: [f64; 2]| [(e[0] - o[0]) / 1000.0, (e[1] - o[1]) / 1000.0];
        Some(Map { o, x: per(ex), y: per(ey) })
    }

    fn point(&self, px: f32, py: f32) -> [f64; 2] {
        let (px, py) = (f64::from(px), f64::from(py));
        [self.o[0] + self.x[0] * px + self.y[0] * py, self.o[1] + self.x[1] * px + self.y[1] * py]
    }

    /// `r` as left, top, right, bottom.
    fn rect(&self, r: &PdfRect) -> [f32; 4] {
        let a = self.point(r.left().value, r.bottom().value);
        let b = self.point(r.right().value, r.top().value);
        [a[0].min(b[0]) as f32, a[1].min(b[1]) as f32, a[0].max(b[0]) as f32, a[1].max(b[1]) as f32]
    }
}
