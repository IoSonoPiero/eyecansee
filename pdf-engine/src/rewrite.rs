//! A PDF written anew with some of its pages, in another order, turned (engine 1.5, `writable` and
//! `rebuild`; `protocol` says how they are asked and answered). PDFium does it, on a second opening
//! of the bytes the engine holds: the document the viewer draws from is not touched. It changes the
//! tree of the pages and their /Rotate, and writes the whole file (`FPDF_SaveAsCopy` without flags,
//! never what changed added at its end, which would leave a page taken out in the file): the
//! bookmarks, the forms, the layers and all that hangs from the catalog stay. The new file goes
//! back to EyeCanSee as bytes: the engine writes no file.

use std::ffi::{c_int, c_ulong, c_void};
use std::path::Path;

use pdfium_render::prelude::*;

use crate::{forms, inherit, layers};
use crate::pages::{Bytes, MAX_FILE, Pages, Password};
use crate::protocol::{Answer, Code};
use crate::sheet::Sheet;

/// Pages `first` to `last` of the file in their order, each turned `turn` quarters clockwise more
/// than it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub first: u32,
    pub last: u32,
    pub turn: u8,
}

/// The plan of `rebuild` as written (`protocol`): `0-9 12r1 11`. What is wrong only for the file at
/// hand (a page twice, one it has not got) is seen by `sheets`.
pub fn plan(text: &[u8]) -> Result<Vec<Run>, String> {
    let bad = |what: &str| format!("bad plan: {:?}", what.chars().take(40).collect::<String>());
    // Digits alone: `parse` takes a sign too.
    let page = |s: &str| if s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<u32>().ok() } else { None };
    let run = |word: &str| {
        let (pages, turn) = match word.split_once('r') {
            None => (word, 0),
            Some((pages, turn)) => (pages, ["1", "2", "3"].iter().position(|t| *t == turn)? as u8 + 1),
        };
        let (first, last) = match pages.split_once('-') {
            None => (page(pages)?, page(pages)?),
            Some((a, b)) => (page(a)?, page(b)?),
        };
        (first < last || !pages.contains('-')).then_some(Run { first, last, turn })
    };
    let text = std::str::from_utf8(text).map_err(|_| "bad plan: not in ASCII".to_string())?;
    text.split(' ').map(|word| run(word).ok_or_else(|| bad(word))).collect()
}

/// The pages of `plan` one by one, with their turns, for a file of `pages`: each of the file, and
/// once at most.
fn sheets(plan: &[Run], pages: u32) -> Result<Vec<(u32, u8)>, Answer> {
    let mut named = vec![false; pages as usize];
    let mut all = Vec::new();
    for run in plan {
        if run.last >= pages {
            return Err(Answer::Error(Code::Page, format!("{} of {pages}", run.last)));
        }
        for page in run.first..=run.last {
            if std::mem::replace(&mut named[page as usize], true) {
                return Err(Answer::Error(Code::Request, format!("bad plan: page {page} twice")));
            }
            all.push((page, run.turn));
        }
    }
    if all.is_empty() {
        return Err(Answer::Error(Code::Request, "bad plan: no pages".into()));
    }
    Ok(all)
}

impl Pages {
    /// Whether the file at `path` can be written anew, and what there is to know before
    /// (`protocol`, `writable`).
    pub fn writable(&mut self, path: &Path) -> Answer {
        let pages = match self.count(path) {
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
        match raw {
            Some(raw) => Answer::Writable { pdfium: true, change: raw.change_allowed(), signatures: raw.signatures(), pages },
            // hayro alone: what the owner allows and the signatures are not known.
            None => Answer::Writable { pdfium: false, change: true, signatures: 0, pages },
        }
    }

    /// The file at `path`, of `pages` pages, written anew as `plan` says (`protocol`, `rebuild`).
    pub fn rebuild(&mut self, path: &Path, pages: u32, plan: &[Run]) -> Answer {
        let there = match self.count(path) {
            Answer::Pages(n) => n,
            e => return e,
        };
        if there != pages {
            return Answer::Error(Code::Page, format!("{there} pages, not {pages}"));
        }
        let sheets = match sheets(plan, pages) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let told = self.words;
        let lib = self.pdfium;
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let (Some(lib), Some(_)) = (lib, &doc.pdfium) else { return failed("not opened by PDFium") };
        let new = rebuilt(lib, &doc.data, doc.key.password.as_ref(), pages, &sheets);
        new.map_or_else(|e| e, |New { bytes, stuck, words }| Answer::Pdf { pages: sheets.len() as u32, bytes, stuck, words: words && told })
    }
}

pub(crate) fn failed(why: &str) -> Answer {
    Answer::Error(Code::Write, why.into())
}

/// A PDF written anew, and what is still in it of the pages left out: fields of theirs (`stuck`),
/// and maybe the words of the tags, and the notes they name (`words`).
struct New {
    bytes: Vec<u8>,
    stuck: bool,
    words: bool,
}

/// `data`, a PDF of `pages` pages that `password` opens, with `sheets` alone, and without what its
/// document kept of the others (`forms`). A file without it that does not come out right is not
/// given: it is made again with it.
fn rebuilt(lib: &'static Pdfium, data: &Bytes, password: Option<&Password>, pages: u32, sheets: &[(u32, u8)]) -> Result<New, Answer> {
    // Closed at once: what PDFium read of its pages goes.
    let was = Raw::open(lib, data, password).ok_or_else(|| failed("not opened again"))?.locked(sheets.iter().map(|s| s.0));
    if sheets.len() == pages as usize {
        return Ok(New { bytes: made(lib, data, password, pages, sheets, &was)?, stuck: false, words: false });
    }
    let mended = mended(lib, data, password);
    let data = mended.as_ref().unwrap_or(data);
    let mut kept = vec![false; pages as usize];
    for &(page, _) in sheets {
        kept[page as usize] = true;
    }
    let form = || Raw::open(lib, data, password).is_none_or(|raw| raw.has_form());
    let taken = forms::without(data, password, &kept, form);
    let changed = taken.bytes.is_some();
    if let Some(clean) = taken.bytes
        && let Ok(new) = made(lib, &Bytes::new(clean), password, pages, sheets, &was)
        && let Some(bytes) = as_meant(new, password, &taken.fields)
    {
        let words = taken.words && has_tags(&bytes);
        return Ok(New { bytes, stuck: taken.stuck, words });
    }
    let bytes = made(lib, data, password, pages, sheets, &was)?;
    let words = (taken.words || changed) && has_tags(&bytes);
    Ok(New { bytes, stuck: taken.stuck || taken.went, words })
}

/// `data` written whole by PDFium when its end is broken, so that `forms` finds in it the objects
/// PDFium does. `None` when there is no need or it cannot be, and for an encrypted file, which
/// PDFium may write wrong (`layers::encrypt_apart`).
fn mended(lib: &'static Pdfium, data: &Bytes, password: Option<&Password>) -> Option<Bytes> {
    if layers::last_trailer(data).is_some() {
        return None;
    }
    let raw = Raw::open(lib, data, password).filter(|raw| raw.locked(std::iter::empty()).is_none())?;
    raw.save(MAX_FILE).ok().map(Bytes::new)
}

/// Whether `new`, written by PDFium, has tags. PDFium writes the catalog by itself, and its keys can
/// be read in an encrypted file too.
fn has_tags(new: &[u8]) -> bool {
    const KEY: &[u8] = b"/StructTreeRoot";
    new.windows(KEY.len()).any(|w| w == KEY)
}

/// `new` when its form has the fields meant, with their values, and no others.
fn as_meant(new: Vec<u8>, password: Option<&Password>, fields: &[forms::Field]) -> Option<Vec<u8>> {
    let new = Bytes::new(new);
    if forms::fields(&new, password)? != fields {
        return None;
    }
    Bytes::into_inner(new)
}

/// `data`, a PDF of `pages` pages that `password` opens, with `sheets` alone; the bytes made are
/// opened again (`checked`), with `was` what the original has on `sheets`.
pub(crate) fn made(lib: &'static Pdfium, data: &Bytes, password: Option<&Password>, pages: u32, sheets: &[(u32, u8)], was: &Locked) -> Result<Vec<u8>, Answer> {
    let moved = !sheets.is_sorted_by_key(|s| s.0);
    let own = if moved { inherit::own(data, password).map_err(failed)? } else { None };
    let data = own.as_deref().unwrap_or(data);
    let apart = layers::encrypt_apart(data);
    let raw = Raw::open(lib, apart.as_deref().unwrap_or(data), password).ok_or_else(|| failed("not opened again"))?;
    if raw.pages() != pages {
        return Err(failed("other pages when opened again"));
    }
    // Where each goes, before any is turned: a page the file lists twice is one, and turns once.
    let to = |&(page, turn): &(u32, u8)| Some((page, (Sheet::open(&raw, page)?.rotation() + turn) % 4));
    let turned: Option<Vec<_>> = sheets.iter().filter(|s| s.1 != 0).map(to).collect();
    for (page, to) in turned.ok_or_else(|| failed("a page to turn not opened"))? {
        raw.turn(page, to)?;
    }
    raw.keep(pages, sheets)?;
    let bytes = raw.save(MAX_FILE)?;
    drop(raw);
    checked(lib, &bytes, password, sheets.len(), was)?;
    Ok(bytes)
}

/// Whether `new` opens with `pages` pages and, for an encrypted file, is so still and has on each
/// page all that is drawn on that page of the original (`was`): what cannot be read is not given for
/// a new file.
fn checked(lib: &'static Pdfium, new: &[u8], password: Option<&Password>, pages: usize, was: &Locked) -> Result<(), Answer> {
    let again = Raw::open(lib, new, password).ok_or_else(|| failed("the new file does not open"))?;
    let n = again.pages();
    if n as usize != pages {
        return Err(failed(&format!("{n} pages in the new file, not {pages}")));
    }
    if again.locked(0..n) != *was {
        return Err(failed("the new file cannot be read"));
    }
    Ok(())
}

/// The revision of a file's encryption, and how many things are drawn on each of the pages asked
/// (-1: not opened); `None` when it is not encrypted.
pub(crate) type Locked = Option<(c_int, Vec<c_int>)>;

/// A PDF opened by PDFium's own functions, closed at the end: pdfium-render keeps the handle of its
/// documents to itself, and has nothing for signatures, moving pages or saving behind a limit.
pub(crate) struct Raw<'a> {
    pub(crate) b: &'static dyn PdfiumLibraryBindings,
    /// PDFium's `FPDF_DOCUMENT`, a type pdfium-render does not name outside; never null.
    pub(crate) handle: *mut c_void,
    /// What PDFium reads until the document is closed.
    _data: std::marker::PhantomData<&'a [u8]>,
}

impl Drop for Raw<'_> {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, closed only here.
        unsafe { self.b.FPDF_CloseDocument(self.handle.cast()) };
    }
}

impl<'a> Raw<'a> {
    pub(crate) fn open(lib: &'static Pdfium, data: &'a [u8], password: Option<&Password>) -> Option<Self> {
        let b = lib.bindings();
        // SAFETY: PDFium reads `data` until the document is closed, which `'a` outlives.
        let handle = unsafe { b.FPDF_LoadMemDocument64(data, password.map(Password::as_str)) };
        (!handle.is_null()).then(|| Raw { b, handle: handle.cast(), _data: std::marker::PhantomData })
    }

    /// Whether it has a form (`/AcroForm`), also one without fields: PDFium does not say more.
    fn has_form(&self) -> bool {
        // SAFETY: the document is open. 0 is `FORMTYPE_NONE`.
        unsafe { self.b.FPDF_GetFormType(self.handle.cast()) != 0 }
    }

    pub(crate) fn pages(&self) -> u32 {
        // SAFETY: the document is open.
        u32::try_from(unsafe { self.b.FPDF_GetPageCount(self.handle.cast()) }).unwrap_or(0)
    }

    /// The signatures made: PDFium counts every field for one, also those nobody has signed yet,
    /// which have no contents.
    fn signatures(&self) -> u32 {
        // SAFETY: the document is open, each signature is one it has (null, not used), and without
        // a buffer PDFium says only how long its contents are.
        unsafe {
            let fields = self.b.FPDF_GetSignatureCount(self.handle.cast());
            let made = |i: &c_int| {
                let s = self.b.FPDF_GetSignatureObject(self.handle.cast(), *i);
                !s.is_null() && self.b.FPDFSignatureObj_GetContents(s, std::ptr::null_mut(), 0) > 0
            };
            (0..fields).filter(made).count() as u32
        }
    }

    /// Whether the owner lets the pages be changed (`may_change`), as the file says it also with the
    /// owner's password, as `text::permission_bits`.
    fn change_allowed(&self) -> bool {
        // SAFETY: the document is open.
        unsafe { may_change(self.b.FPDF_GetSecurityHandlerRevision(self.handle.cast()), self.b.FPDF_GetDocUserPermissions(self.handle.cast())) }
    }

    /// `Locked` of `pages`, opened one at a time.
    pub(crate) fn locked(&self, pages: impl Iterator<Item = u32>) -> Locked {
        // SAFETY: the document is open.
        let revision = unsafe { self.b.FPDF_GetSecurityHandlerRevision(self.handle.cast()) };
        (revision >= 0).then(|| (revision, pages.map(|p| self.drawn(p)).collect()))
    }

    /// How many things are drawn on `page`; -1 when it does not open.
    pub(crate) fn drawn(&self, page: u32) -> c_int {
        // SAFETY: the document is open; a page not opened (null) is not used, and the page is closed
        // before the document.
        unsafe {
            let p = self.b.FPDF_LoadPage(self.handle.cast(), page as c_int);
            if p.is_null() {
                return -1;
            }
            let drawn = self.b.FPDFPage_CountObjects(p);
            self.b.FPDF_ClosePage(p);
            drawn
        }
    }

    /// Page `page` turned `to` quarters clockwise, however it was.
    fn turn(&self, page: u32, to: u8) -> Result<(), Answer> {
        let to = c_int::from(to);
        // SAFETY: the document is open; a page not opened (null) is not used, and the page is closed
        // before the document.
        let done = unsafe {
            let p = self.b.FPDF_LoadPage(self.handle.cast(), page as c_int);
            if p.is_null() {
                return Err(failed(&format!("page {page} not opened")));
            }
            self.b.FPDFPage_SetRotation(p, to);
            let done = self.b.FPDFPage_GetRotation(p) == to;
            self.b.FPDF_ClosePage(p);
            done
        };
        if done { Ok(()) } else { Err(failed(&format!("page {page} not turned"))) }
    }

    /// Of the `pages` pages only `sheets`, in their order: the others taken out from the last to the
    /// first, so that the numbers of those before stay, then those left moved once, all together.
    fn keep(&self, pages: u32, sheets: &[(u32, u8)]) -> Result<(), Answer> {
        // Where each page is once the others are out.
        let mut left: Vec<u32> = sheets.iter().map(|s| s.0).collect();
        left.sort_unstable();
        for page in (0..pages).rev().filter(|p| left.binary_search(p).is_err()) {
            // SAFETY: the document is open, the page is one it has.
            unsafe { self.b.FPDFPage_Delete(self.handle.cast(), page as c_int) };
        }
        if self.pages() as usize != left.len() {
            return Err(failed("pages not taken out"));
        }
        let order: Vec<c_int> = sheets.iter().map(|s| left.partition_point(|p| *p < s.0) as c_int).collect();
        if order.is_sorted() {
            return Ok(());
        }
        // SAFETY: the document is open, `order` lives until the call returns, with its length.
        let moved = unsafe { self.b.FPDF_MovePages(self.handle.cast(), order.as_ptr(), order.len() as c_ulong, 0) };
        if moved == 0 { Err(failed("pages not moved")) } else { Ok(()) }
    }

    /// The whole file as it is now, at most `most` bytes.
    pub(crate) fn save(&self, most: u64) -> Result<Vec<u8>, Answer> {
        let mut out = Out { version: 1, write: write_block, bytes: Vec::new(), most, full: false };
        // SAFETY: the document is open; `out` begins as PDFium's `FPDF_FILEWRITE` and lives until
        // the call returns, which alone uses it.
        let saved = unsafe { self.b.FPDF_SaveAsCopy(self.handle.cast(), (&raw mut out).cast(), 0) };
        if out.full {
            return Err(Answer::Error(Code::Size, format!("the new file is over {most} bytes, or over the memory there is")));
        }
        if saved == 0 { Err(failed("not saved")) } else { Ok(out.bytes) }
    }
}

/// Whether /P lets the pages be changed, in a file whose encryption is of `revision` (below 0: not
/// encrypted): bit 4 (modify), or bit 11 (assemble: "insert, rotate, or delete pages", also with bit
/// 4 off; ISO 32000, table 22), which revision 2 has not got: it is on there, whatever the owner
/// said.
fn may_change(revision: c_int, p: c_ulong) -> bool {
    revision < 0 || p & (1 << 3) != 0 || (revision >= 3 && p & (1 << 10) != 0)
}

/// Where PDFium writes the new file: its `FPDF_FILEWRITE` (the first two fields), then ours.
#[repr(C)]
struct Out {
    version: c_int,
    write: unsafe extern "C" fn(*mut Out, *const c_void, c_ulong) -> c_int,
    bytes: Vec<u8>,
    most: u64,
    /// It did not fit: over `most`, or no memory.
    full: bool,
}

/// Adds `size` bytes at `data` to `out`: 1, or 0 when they do not fit, and PDFium stops.
unsafe extern "C" fn write_block(out: *mut Out, data: *const c_void, size: c_ulong) -> c_int {
    // SAFETY: PDFium gives back the `Out` it was given, which nothing else uses meanwhile.
    let out = unsafe { &mut *out };
    let size = size as usize;
    if out.full || (out.bytes.len() as u64).saturating_add(size as u64) > out.most || out.bytes.try_reserve(size).is_err() {
        out.full = true;
        return 0;
    }
    if size > 0 {
        // SAFETY: PDFium gives `size` bytes at `data`.
        out.bytes.extend_from_slice(unsafe { std::slice::from_raw_parts(data.cast(), size) });
    }
    1
}

#[cfg(test)]
#[path = "rewrite_tests.rs"]
pub(crate) mod tests;
