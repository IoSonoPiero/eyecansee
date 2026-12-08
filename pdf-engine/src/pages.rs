//! Opening PDFs and drawing their pages: PDFium first, hayro when PDFium cannot open the file or
//! draw the page (or is not there). The last files opened stay open, so the pages of the one in
//! the viewer do not read it again.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use pdfium_render::prelude::*;

use crate::protocol::{Answer, Code};
use crate::text::Kept;

/// The longest side of a page drawn, whatever is asked (as EyeCanSee's `decode::MAX_SIDE`).
pub const MAX_SIDE: u32 = 8192;
/// The largest file opened: it is read whole into memory.
pub(crate) const MAX_FILE: u64 = 1 << 30;
/// Files kept open.
const KEPT: usize = 3;
/// The bytes of the files kept open, the one being opened with them (PM.3): each is held whole
/// in memory, by PDFium, and once more by hayro when it is needed, also when hayro opens it later
/// (R2P.2). Two of the largest the engine opens; more small ones.
const KEPT_BYTES: u64 = 2 * MAX_FILE;
/// What the engine says of a path that is not a file.
const NOT_A_FILE: &str = "not a file";

/// A file, as it was when opened: a file changed since is opened again; with the layers hidden
/// (`layers::with_hidden`), another copy of it; opened with the password given for it (`unlock`),
/// another password opens it again.
#[derive(Clone, PartialEq)]
pub(crate) struct Key {
    pub(crate) path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
    hidden: Option<Vec<u32>>,
    pub(crate) password: Option<Password>,
}

/// The password of a PDF that asks for one to be opened (`unlock`, engine 1.4): in memory only,
/// never written nor said (`{:?}` hides it).
#[derive(Clone, PartialEq, Eq)]
pub struct Password(pub String);

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(…)")
    }
}

impl Password {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// An open file: by PDFium, and by hayro once needed; what is kept of its text (`text`).
pub(crate) struct Doc {
    pub(crate) key: Key,
    pub(crate) pdfium: Option<PdfDocument<'static>>,
    pub(crate) hayro: Option<Pdf>,
    /// hayro read the file and would not open it (`hayro_of_last`): not tried again.
    hayro_refused: bool,
    pub(crate) kept: Kept,
}

impl Doc {
    /// The bytes it holds in memory: the file, once for each engine that has it open.
    fn bytes(&self) -> u64 {
        self.key.len * (u64::from(self.pdfium.is_some()) + u64::from(self.hayro.is_some()))
    }
}

/// The bytes the files `open` hold together.
fn held(open: &[Doc]) -> u64 {
    open.iter().map(Doc::bytes).sum()
}

pub struct Pages {
    pub(crate) pdfium: Option<&'static Pdfium>,
    open: Vec<Doc>,
    /// The passwords that opened files (`unlock`), by path, until the engine ends.
    passwords: HashMap<PathBuf, Password>,
    /// `KEPT_BYTES`, smaller in the tests.
    kept_bytes: u64,
}

impl Pages {
    /// With PDFium from `dir` (its `libpdfium.so` or `pdfium.dll`), or hayro alone when it is not
    /// there or does not load.
    pub fn new(dir: Option<&Path>) -> Self {
        let pdfium = dir.and_then(|d| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(d)).ok());
        Pages { pdfium: pdfium.map(|b| &*Box::leak(Box::new(Pdfium::new(b)))), open: Vec::new(), passwords: HashMap::new(), kept_bytes: KEPT_BYTES }
    }

    /// The files open, oldest first.
    #[cfg(test)]
    pub fn open_files(&self) -> Vec<&Path> {
        self.open.iter().map(|d| d.key.path.as_path()).collect()
    }

    /// `Pages::new(None)` keeping open files of at most `bytes` together.
    #[cfg(test)]
    pub fn keeping(bytes: u64) -> Self {
        Pages { kept_bytes: bytes, ..Pages::new(None) }
    }

    /// The bytes the files open hold together.
    #[cfg(test)]
    pub fn held(&self) -> u64 {
        held(&self.open)
    }

    /// `path` open as the newest file, by no engine yet: as one PDFium holds and cannot draw, but
    /// without PDFium (`room_is_made_before_hayro_opens_a_file_later`).
    #[cfg(test)]
    pub fn open_without_engine(&mut self, path: &Path) {
        let meta = std::fs::metadata(path).unwrap();
        let key = Key { path: path.to_path_buf(), len: meta.len(), modified: meta.modified().ok(), hidden: None, password: None };
        self.open.retain(|d| d.key != key);
        self.open.push(Doc { key, pdfium: None, hayro: None, hayro_refused: false, kept: Kept::default() });
    }

    #[cfg(test)]
    pub fn has_pdfium(&self) -> bool {
        self.pdfium.is_some()
    }

    /// Forgets the open files (after a panic, which may have left one half done).
    pub fn forget(&mut self) {
        self.open.clear();
    }

    pub fn count(&mut self, path: &Path) -> Answer {
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let n = match (&doc.pdfium, &doc.hayro) {
            (Some(p), _) => u32::try_from(p.pages().len()).unwrap_or(0),
            (None, Some(h)) => u32::try_from(h.pages().len()).unwrap_or(u32::MAX),
            (None, None) => 0,
        };
        Answer::Pages(n)
    }

    /// Page `page` at most `max_side` pixels on its longer side, the layers `hidden` off and the
    /// others on (`None`: as the file shows them).
    pub fn render(&mut self, path: &Path, page: u32, max_side: u32, hidden: Option<&[u32]>) -> Answer {
        let doc = match self.doc_hiding(path, hidden) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let side = max_side.clamp(1, MAX_SIDE) as f32;
        let mut first = None;
        if let Some(p) = &doc.pdfium {
            match pdfium_page(p, page, side) {
                Ok(a) => return a,
                // A page PDFium has not got, hayro has not either.
                Err(e @ Answer::Error(Code::Page | Code::Size, _)) => return e,
                Err(e) => first = Some(e),
            }
        }
        match self.hayro_of_last() {
            Some(h) => hayro_page(h, page, side).unwrap_or_else(|e| first.unwrap_or(e)),
            None => first.unwrap_or_else(|| Answer::Error(Code::Open, String::new())),
        }
    }

    /// hayro's copy of the file last asked (`doc`), opened now when needed: room first, as `doc`
    /// makes it (R2P.2, audit 8/12), the files opened before it let go, oldest first, until the
    /// bytes held with hayro's copy fit `kept_bytes`; the file asked stays (one file of `MAX_FILE`
    /// open by both engines fits `KEPT_BYTES`). A file hayro read and would not open is not tried
    /// again, so room is made for it once, not at every page asked (Z8.2, audit 8/12); one it
    /// could not read is (a passing error).
    fn hayro_of_last(&mut self) -> Option<&Pdf> {
        let last = self.open.last()?;
        let len = last.key.len;
        if last.hayro.is_none() && !last.hayro_refused {
            while self.open.len() > 1 && held(&self.open).saturating_add(len) > self.kept_bytes {
                self.open.remove(0);
            }
            let d = self.open.last_mut()?;
            match open_hayro(&d.key) {
                Ok(h) => d.hayro = Some(h),
                Err(Answer::Error(Code::Open | Code::Password, _)) => d.hayro_refused = true,
                Err(_) => {}
            }
        }
        self.open.last()?.hayro.as_ref()
    }

    /// The size of every page in points, turned by its /Rotate as `render` draws it, without
    /// drawing or loading the pages (PDFium's `FPDF_GetPageSizeByIndexF`). One entry per page of
    /// `count`; a page PDFium cannot measure is asked of hayro, as `render` would draw it; `0 0`
    /// (written by `protocol`) when neither knows.
    pub fn sizes(&mut self, path: &Path) -> Answer {
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let Some(p) = &doc.pdfium else {
            let Some(h) = self.hayro_of_last() else { return Answer::Sizes(Vec::new()) };
            return Answer::Sizes(h.pages().iter().map(|page| page.render_dimensions()).collect());
        };
        let pdfium: Vec<Option<(f32, f32)>> = p.pages().as_range().map(|i| p.pages().page_size(i).ok().map(|r| (r.width().value, r.height().value))).collect();
        let h = if pdfium.iter().any(Option::is_none) { self.hayro_of_last() } else { None };
        let hayro = |i: usize| h.and_then(|h| h.pages().get(i)).map(|page| page.render_dimensions());
        Answer::Sizes(pdfium.iter().enumerate().map(|(i, s)| s.or_else(|| hayro(i)).unwrap_or((0.0, 0.0))).collect())
    }

    /// The layers of the file at `path` (engine 1.3), read from its bytes.
    pub fn layers(&mut self, path: &Path) -> Answer {
        match read_file(path, MAX_FILE) {
            Ok(data) => Answer::Layers(crate::layers::read(data, self.passwords.get(path).map_or("", Password::as_str))),
            Err(e) => e,
        }
    }

    /// Opens the file at `path` with `password` (engine 1.4): its count of pages when the password
    /// opens it (that of its user or of its owner; also a file that asks none), kept for the next
    /// requests about `path` until the engine ends; `error password`, without a word more, when it
    /// does not, and the password before stays. Any other error as `pages` says it.
    pub fn unlock(&mut self, path: &Path, password: &Password) -> Answer {
        let before = self.passwords.insert(path.to_path_buf(), password.clone());
        let answer = self.count(path);
        if !matches!(answer, Answer::Pages(_)) {
            match before {
                Some(b) => self.passwords.insert(path.to_path_buf(), b),
                None => self.passwords.remove(path),
            };
        }
        match answer {
            Answer::Error(Code::Password, _) => Answer::Error(Code::Password, String::new()),
            a => a,
        }
    }

    /// The file at `path`, opened now or kept from before (moved to the end of `open`).
    pub(crate) fn doc(&mut self, path: &Path) -> Result<&mut Doc, Answer> {
        self.doc_hiding(path, None)
    }

    /// `doc`, the layers `hidden` off (`layers::with_hidden`): a copy of its own.
    fn doc_hiding(&mut self, path: &Path, hidden: Option<&[u32]>) -> Result<&mut Doc, Answer> {
        let meta = std::fs::metadata(path).map_err(|e| Answer::Error(Code::Read, e.to_string()))?;
        // A device or a FIFO (also through a link) says no length: not read (`read_file`).
        if !meta.is_file() {
            return Err(Answer::Error(Code::Read, NOT_A_FILE.into()));
        }
        if meta.len() > MAX_FILE {
            return Err(Answer::Error(Code::Size, format!("{} bytes", meta.len())));
        }
        let password = self.passwords.get(path).cloned();
        let key = Key { path: path.to_path_buf(), len: meta.len(), modified: meta.modified().ok(), hidden: hidden.map(<[u32]>::to_vec), password };
        if let Some(i) = self.open.iter().position(|d| d.key == key) {
            let d = self.open.remove(i);
            self.open.push(d);
        } else {
            // Room first, then the new file: never more than `KEPT` files and `kept_bytes` at once
            // (before, a fourth file was read while three stayed open); hayro opened later on a
            // file already open makes room too (`hayro_of_last`).
            while !self.open.is_empty() && (self.open.len() >= KEPT || held(&self.open).saturating_add(key.len) > self.kept_bytes) {
                self.open.remove(0);
            }
            let d = self.open_doc(key)?;
            self.open.push(d);
        }
        Ok(self.open.last_mut().expect("just pushed"))
    }

    fn open_doc(&self, key: Key) -> Result<Doc, Answer> {
        let data = file_bytes(&key)?;
        let mut first = None;
        if let Some(p) = self.pdfium {
            match p.load_pdf_from_byte_vec(data, key.password.as_ref().map(Password::as_str)) {
                // A file PDFium opens with no pages may have them for hayro (a fuzzed file of
                // pdf.js, 6/12).
                Ok(doc) if doc.pages().is_empty() => first = Some(Answer::Error(Code::Open, "PDFium: no pages".into())),
                Ok(doc) => return Ok(Doc { key, pdfium: Some(doc), hayro: None, hayro_refused: false, kept: Kept::default() }),
                Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => {
                    first = Some(Answer::Error(Code::Password, String::new()));
                }
                Err(e) => first = Some(Answer::Error(Code::Open, format!("PDFium: {e:?}"))),
            }
        }
        // PDFium kept the bytes it was given: read again for hayro (rare: PDFium opens nearly all).
        match open_hayro(&key) {
            Ok(h) => Ok(Doc { key, pdfium: None, hayro: Some(h), hayro_refused: false, kept: Kept::default() }),
            Err(e) => Err(match (first, e) {
                (Some(f @ Answer::Error(Code::Password, _)), _) | (_, f @ Answer::Error(Code::Password, _)) => f,
                (Some(f), _) => f,
                (None, e) => e,
            }),
        }
    }
}

/// The bytes of the file at `path`, at most `most`: past them (a file grown since it was measured)
/// a `Code::Size` error. What is not a file (a device, a FIFO, also through a link) is not opened:
/// a device may never end, a FIFO with no one writing waits for ever, already to be opened.
pub(crate) fn read_file(path: &Path, most: u64) -> Result<Vec<u8>, Answer> {
    let read = |e: std::io::Error| Answer::Error(Code::Read, e.to_string());
    if !std::fs::metadata(path).map_err(read)?.is_file() {
        return Err(Answer::Error(Code::Read, NOT_A_FILE.into()));
    }
    let mut data = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(most.saturating_add(1)).read_to_end(&mut data)).map_err(read)?;
    if data.len() as u64 > most {
        return Err(Answer::Error(Code::Size, format!("over {most} bytes")));
    }
    Ok(data)
}

/// The bytes of the file of `key`, its layers hidden as it says.
fn file_bytes(key: &Key) -> Result<Vec<u8>, Answer> {
    let data = read_file(&key.path, MAX_FILE)?;
    let Some(hidden) = &key.hidden else { return Ok(data) };
    crate::layers::with_hidden(data, hidden).ok_or_else(|| Answer::Error(Code::Request, "layers not changeable".into()))
}

fn open_hayro(key: &Key) -> Result<Pdf, Answer> {
    let data = file_bytes(key)?;
    Pdf::new_with_password(data, key.password.as_ref().map_or("", Password::as_str)).map_err(|e| match e {
        LoadPdfError::Decryption(hayro::hayro_syntax::DecryptionError::PasswordProtected) => Answer::Error(Code::Password, String::new()),
        e => Answer::Error(Code::Open, format!("hayro: {e:?}")),
    })
}

/// The size in pixels of a page of `w` × `h` points drawn at most `side` pixels on its longer side.
pub fn fit(w: f32, h: f32, side: f32) -> Result<(u32, u32), Answer> {
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return Err(Answer::Error(Code::Size, format!("page of {w} × {h} points")));
    }
    let scale = side / w.max(h);
    let px = |v: f32| ((v * scale).round() as u32).clamp(1, MAX_SIDE);
    Ok((px(w), px(h)))
}

fn pdfium_page(doc: &PdfDocument, page: u32, side: f32) -> Result<Answer, Answer> {
    let index = i32::try_from(page).ok().filter(|i| *i < doc.pages().len());
    let Some(index) = index else { return Err(Answer::Error(Code::Page, format!("{page}"))) };
    let p = doc.pages().get(index).map_err(|e| Answer::Error(Code::Open, format!("PDFium: {e:?}")))?;
    // Already turned by the page's /Rotate.
    let (width, height) = fit(p.width().value, p.height().value, side)?;
    let cfg = PdfRenderConfig::new().set_target_width(width as i32).set_target_height(height as i32).render_form_data(true).render_annotations(true);
    let bitmap = p.render_with_config(&cfg).map_err(|e| Answer::Error(Code::Open, format!("PDFium: {e:?}")))?;
    let (width, height) = (bitmap.width() as u32, bitmap.height() as u32);
    image(width, height, "pdfium", bitmap.as_rgba_bytes())
}

fn hayro_page(pdf: &Pdf, page: u32, side: f32) -> Result<Answer, Answer> {
    let p = pdf.pages().get(page as usize).ok_or_else(|| Answer::Error(Code::Page, format!("{page}")))?;
    let (w, h) = p.render_dimensions();
    let (width, height) = fit(w, h, side)?;
    // hayro cuts the size it draws to whole pixels downwards: half a pixel more on each side
    // keeps the size `fit` chose, also the one pixel of a very thin page.
    let (x_scale, y_scale) = ((width as f32 + 0.5) / w, (height as f32 + 0.5) / h);
    let px = hayro::render(p, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &PixmapSettings { x_scale, y_scale, bg_color: WHITE });
    // On a white background every pixel is opaque: premultiplied is the same as straight.
    let rgba = px.data().iter().flat_map(|c| [c.r, c.g, c.b, c.a]).collect();
    image(u32::from(px.width()), u32::from(px.height()), "hayro", rgba)
}

fn image(width: u32, height: u32, engine: &'static str, rgba: Vec<u8>) -> Result<Answer, Answer> {
    if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
        return Err(Answer::Error(Code::Size, format!("{width} × {height}, {} bytes", rgba.len())));
    }
    Ok(Answer::Image { width, height, engine, rgba })
}
