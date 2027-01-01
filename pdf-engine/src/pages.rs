//! Opening PDFs and drawing their pages: PDFium first, hayro when PDFium cannot open the file or
//! draw the page (or is not there). The last files opened stay open, so the pages of the one in
//! the viewer do not read it again. A file is held once in memory: PDFium and hayro read the same
//! bytes (`Bytes`), also when hayro opens it later.
//!
//! Where the bytes come from: read here from the path asked (protocol 1), or given by EyeCanSee
//! (protocol 2, `give`), and then the engine opens no file by itself.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use pdfium_render::prelude::*;

use crate::inherit;
use crate::protocol::{Answer, Code};
use crate::text::Kept;

/// The longest side of a page drawn, whatever is asked (as EyeCanSee's `decode::MAX_SIDE`).
pub const MAX_SIDE: u32 = 8192;
/// The largest file opened: it is read whole into memory.
pub(crate) const MAX_FILE: u64 = 1 << 30;
/// Files kept open.
const KEPT: usize = 3;
/// The bytes of the files kept open, the one being opened with them (PM.3): each is held whole
/// in memory, once for PDFium and hayro together (R2P.2: hayro opened later held it once more), and
/// a copy with layers hidden once more (`Doc::bytes`). Two of the largest the engine opens; more
/// small ones.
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

/// The bytes of a file in memory, shared by PDFium, hayro and the copies of the file open with
/// another password or other layers.
pub(crate) type Bytes = Arc<Vec<u8>>;

/// `Bytes` as PDFium reads them: through a reader, so that it keeps no copy of its own.
struct Shared(Bytes);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// An open file: by PDFium, and by hayro once needed; what is kept of its text (`text`).
pub(crate) struct Doc {
    pub(crate) key: Key,
    /// The file as read or given, its layers as the file has them: what a copy of it with another
    /// password or other layers is made from.
    raw: Bytes,
    /// What PDFium and hayro read: `raw`, or a copy of it with the layers `key.hidden` off.
    pub(crate) data: Bytes,
    /// PDFium and hayro have opened it: a file given (protocol 2) waits for its first request.
    tried: bool,
    pub(crate) pdfium: Option<PdfDocument<'static>>,
    pub(crate) hayro: Option<Pdf>,
    /// hayro read the file and would not open it (`hayro_of_last`): not tried again.
    hayro_refused: bool,
    pub(crate) kept: Kept,
}

impl Doc {
    /// The file of `key` from `raw`, its layers hidden as `key` says; not opened yet.
    fn new(key: Key, raw: Bytes) -> Result<Self, Answer> {
        let data = match &key.hidden {
            None => raw.clone(),
            Some(hidden) => Arc::new(crate::layers::with_hidden(raw.clone(), hidden).ok_or_else(|| Answer::Error(Code::Request, "layers not changeable".into()))?),
        };
        Ok(Doc { key, raw, data, tried: false, pdfium: None, hayro: None, hayro_refused: false, kept: Kept::default() })
    }

    /// The bytes it holds in memory: the file once, whichever engines read it, and its copy with
    /// layers hidden. A file shared with another copy of it is counted with each.
    fn bytes(&self) -> u64 {
        let own = if Arc::ptr_eq(&self.raw, &self.data) { 0 } else { self.data.len() as u64 };
        self.raw.len() as u64 + own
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
    /// Protocol 2: the files are given (`give`), none is opened here.
    given: bool,
    /// Protocol 3: EyeCanSee is told of the words left in a file written anew (`rewrite`).
    pub(crate) words: bool,
}

impl Pages {
    /// With PDFium from `dir` (its `libpdfium.so` or `pdfium.dll`), or hayro alone when it is not
    /// there or does not load.
    pub fn new(dir: Option<&Path>) -> Self {
        let pdfium = dir.and_then(|d| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(d)).ok());
        let pdfium = pdfium.map(|b| &*Box::leak(Box::new(Pdfium::new(b))));
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(p) = pdfium {
            crate::fonts::set(p);
        }
        Pages { pdfium, open: Vec::new(), passwords: HashMap::new(), kept_bytes: KEPT_BYTES, given: false, words: false }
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

    /// `path` open as the newest file, by no engine but tried: as one PDFium holds and cannot draw,
    /// but without PDFium (`hayro_opened_later_holds_the_file_once`).
    #[cfg(test)]
    pub fn open_without_engine(&mut self, path: &Path) {
        let meta = std::fs::metadata(path).unwrap();
        let key = Key { path: path.to_path_buf(), len: meta.len(), modified: meta.modified().ok(), hidden: None, password: None };
        self.open.retain(|d| d.key != key);
        self.make_room(key.len);
        let mut d = Doc::new(key, Arc::new(std::fs::read(path).unwrap())).unwrap();
        d.tried = true;
        self.open.push(d);
    }

    #[cfg(test)]
    pub fn has_pdfium(&self) -> bool {
        self.pdfium.is_some()
    }

    /// Forgets the open files (after a panic, which may have left one half done); the files given
    /// with them, which EyeCanSee gives again.
    pub fn forget(&mut self) {
        self.open.clear();
    }

    /// The version of the protocol spoken from now on, the highest of `asked` and ours: from 2,
    /// the files are given (`give`) and none is opened here any more.
    pub fn speak(&mut self, asked: u32) -> Answer {
        let n = asked.clamp(1, crate::protocol::PROTOCOL);
        self.given = n >= 2;
        self.words = n >= 3;
        Answer::Protocol(n, self.pdfium.is_some())
    }

    /// The file read by EyeCanSee at `path` (protocol 2): its `len` bytes read from `input` once
    /// there is room for them, and kept as the newest file open, opened at its first request; the
    /// file given before for `path` let go. `None` when the input ended before them.
    pub fn give(&mut self, path: PathBuf, len: u64, input: &mut impl Read) -> Option<Answer> {
        if !self.given {
            std::io::copy(&mut input.take(len), &mut std::io::sink()).ok().filter(|n| *n == len)?;
            return Some(Answer::Error(Code::Request, "a file given before protocol 2".into()));
        }
        self.open.retain(|d| d.key.path != path);
        self.make_room(len);
        let mut data = Vec::new();
        input.take(len).read_to_end(&mut data).ok().filter(|n| *n as u64 == len)?;
        let password = self.passwords.get(&path).cloned();
        let key = Key { path, len, modified: None, hidden: None, password };
        self.open.push(Doc::new(key, Arc::new(data)).ok()?);
        Some(Answer::Given(len))
    }

    /// Lets the oldest files go until `len` bytes more fit, with fewer than `KEPT` files open.
    fn make_room(&mut self, len: u64) {
        while !self.open.is_empty() && (self.open.len() >= KEPT || held(&self.open).saturating_add(len) > self.kept_bytes) {
            self.open.remove(0);
        }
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
            Some(h) => {
                // PDFium counted the pages when it opened the file (`first`).
                let page = first.as_ref().and_then(|_| u32::try_from(*inherit::hayro_s(h).get(page as usize)?).ok()).unwrap_or(page);
                hayro_page(h, page, side).unwrap_or_else(|e| first.unwrap_or(e))
            }
            None => first.unwrap_or_else(|| Answer::Error(Code::Open, String::new())),
        }
    }

    /// hayro's reading of the file last asked (`doc`), opened now when needed: on the bytes PDFium
    /// reads, nothing more held (R2P.2, audit 8/12: it read the file again, and held it twice). A
    /// file hayro would not open is not tried again (Z8.2, audit 8/12).
    fn hayro_of_last(&mut self) -> Option<&Pdf> {
        let d = self.open.last_mut()?;
        if d.hayro.is_none() && !d.hayro_refused {
            match open_hayro(&d.data, d.key.password.as_ref()) {
                Ok(h) => d.hayro = Some(h),
                Err(_) => d.hayro_refused = true,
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
        let its = h.map(inherit::hayro_s).unwrap_or_default();
        let hayro = |i: usize| h.and_then(|h| h.pages().get(its.get(i).copied().unwrap_or(i))).map(|page| page.render_dimensions());
        Answer::Sizes(pdfium.iter().enumerate().map(|(i, s)| s.or_else(|| hayro(i)).unwrap_or((0.0, 0.0))).collect())
    }

    /// The layers of the file at `path` (engine 1.3), read from its bytes.
    pub fn layers(&mut self, path: &Path) -> Answer {
        let raw = match self.stamp(path) {
            Ok((_, _, Some(raw))) => raw,
            Ok(_) => match read_file(path, MAX_FILE) {
                Ok(data) => Arc::new(data),
                Err(e) => return e,
            },
            Err(e) => return e,
        };
        Answer::Layers(crate::layers::read(raw, self.passwords.get(path).map_or("", Password::as_str)))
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
        let (len, modified, given) = self.stamp(path)?;
        let password = self.passwords.get(path).cloned();
        let key = Key { path: path.to_path_buf(), len, modified, hidden: hidden.map(<[u32]>::to_vec), password };
        if let Some(i) = self.open.iter().position(|d| d.key == key) {
            let mut d = self.open.remove(i);
            // A file given, opened at its first request; kept as it is when it does not open.
            let opened = if d.tried { Ok(()) } else { self.open_engines(&mut d) };
            self.open.push(d);
            opened?;
        } else {
            // Room first, then the new file: never more than `KEPT` files and `kept_bytes` at once
            // (before, a fourth file was read while three stayed open). The bytes of a file given
            // are held here meanwhile, also when the file they are kept with goes.
            self.make_room(if hidden.is_some() { 2 * len } else { len });
            let raw = match given {
                Some(raw) => raw,
                None => Arc::new(read_file(path, MAX_FILE)?),
            };
            let mut d = Doc::new(key, raw)?;
            self.open_engines(&mut d)?;
            self.open.push(d);
        }
        Ok(self.open.last_mut().expect("just pushed"))
    }

    /// The length and time of the file at `path` as the engine knows it, and its bytes when they
    /// were given: on the disk (protocol 1), or the file given for it (protocol 2), `error absent`
    /// when there is none (never given, or let go since).
    fn stamp(&self, path: &Path) -> Result<(u64, Option<SystemTime>, Option<Bytes>), Answer> {
        if self.given {
            let d = self.open.iter().rev().find(|d| d.key.path == path).ok_or_else(|| Answer::Error(Code::Absent, String::new()))?;
            return Ok((d.raw.len() as u64, None, Some(d.raw.clone())));
        }
        let meta = std::fs::metadata(path).map_err(|e| Answer::Error(Code::Read, e.to_string()))?;
        // A device or a FIFO (also through a link) says no length: not read (`read_file`).
        if !meta.is_file() {
            return Err(Answer::Error(Code::Read, NOT_A_FILE.into()));
        }
        if meta.len() > MAX_FILE {
            return Err(Answer::Error(Code::Size, format!("{} bytes", meta.len())));
        }
        Ok((meta.len(), meta.modified().ok(), None))
    }

    /// Opens `d` by PDFium, or by hayro when PDFium cannot (or is not there), both on its bytes.
    fn open_engines(&self, d: &mut Doc) -> Result<(), Answer> {
        let password = d.key.password.as_ref();
        let mut first = None;
        if let Some(p) = self.pdfium {
            match p.load_pdf_from_reader(Cursor::new(Shared(d.data.clone())), password.map(Password::as_str)) {
                // A file PDFium opens with no pages may have them for hayro (a fuzzed file of
                // pdf.js, 6/12).
                Ok(doc) if doc.pages().is_empty() => first = Some(Answer::Error(Code::Open, "PDFium: no pages".into())),
                Ok(doc) => {
                    (d.pdfium, d.tried) = (Some(doc), true);
                    return Ok(());
                }
                Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => {
                    first = Some(Answer::Error(Code::Password, String::new()));
                }
                Err(e) => first = Some(Answer::Error(Code::Open, format!("PDFium: {e:?}"))),
            }
        }
        match open_hayro(&d.data, password) {
            Ok(h) => {
                (d.hayro, d.tried) = (Some(h), true);
                Ok(())
            }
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

fn open_hayro(data: &Bytes, password: Option<&Password>) -> Result<Pdf, Answer> {
    Pdf::new_with_password(data.clone(), password.map_or("", Password::as_str)).map_err(|e| match e {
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
