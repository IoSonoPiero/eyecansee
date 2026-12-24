//! What engine 1.5 does to the pages of a PDF: says whether they can be changed (`writable`), and
//! makes the PDF with the pages of a plan (`rebuild`): kept, left out, turned, in another order. It
//! writes no file: the new PDF comes back as bytes, and who asked saves them. What they say to each
//! other: `pdf-engine/src/protocol.rs`.
//!
//! A plan is ASCII, its entries separated by a space: `<a>`, or `<a>-<b>` (from `a` to `b`, `a` < `b`),
//! each with `r1`, `r2` or `r3` after it for its quarter turns clockwise. Pages from 0, as the file
//! has them now; those not named are left out.

use std::io::{BufRead, Read};
use std::path::Path;

use super::{Answer, Engine, MAX_FILE, MAX_PAGES, MAX_PATH, engine, failed, missing, path_bytes, program};

/// The new PDF was not made: the engine's `error write`, a plan too long, or pages that are not the
/// plan's.
pub(super) const NOT_MADE: &str = "pdf-error-write";

/// What can be done to the pages of a PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Writable {
    /// PDFium opens it: only hayro does otherwise, which writes nothing.
    pub(crate) pdfium: bool,
    /// Its owner allows changing its pages.
    pub(crate) change: bool,
    /// How many digital signatures it has.
    pub(crate) signatures: u32,
    pub(crate) pages: u32,
}

/// A new PDF (`rebuild`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewPdf {
    pub(crate) bytes: Vec<u8>,
    /// Fields of its form that were only on pages left out are still in it, with what is written in
    /// them: the engine takes them out, but not from every PDF (an encrypted one, some XFA forms).
    pub(crate) stuck: bool,
    /// The words its tags have for the pictures of the pages left out, and the notes they name, may
    /// still be in it: a PDF whose pages or tags the engine cannot follow. Said from protocol 3.
    pub(crate) words: bool,
}

/// What can be done to the pages of the PDF at `path`. `Ok(None)`: an engine before 1.5.
pub(crate) fn writable(path: &Path) -> Result<Option<Writable>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().writable(&program, path)
}

/// The PDF at `path`, of `pages` pages, with the pages of `plan`: the new PDF, its pages counted.
/// `Ok(None)`: an engine before 1.5. It may take `REBUILD_WAIT`, and the engine answers nobody else
/// meanwhile.
pub(crate) fn rebuild(path: &Path, pages: u32, plan: &str) -> Result<Option<NewPdf>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().rebuild(&program, path, pages, plan)
}

impl Engine {
    pub(super) fn writable(&'static self, program: &Path, path: &Path) -> Result<Option<Writable>, (String, String)> {
        match self.ask(program, "writable", path)? {
            Answer::Writable(w) => Ok(Some(w)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not what can be done to the pages")),
        }
    }

    pub(super) fn rebuild(&'static self, program: &Path, path: &Path, pages: u32, plan: &str) -> Result<Option<NewPdf>, (String, String)> {
        let not_made = |why: String| {
            log!("pdf engine: no new PDF: {why}");
            (NOT_MADE.to_string(), why)
        };
        // Before they are sent: an engine takes a plan it cannot read for one out of step, and the
        // rest of a request too long for others.
        let wanted = pages_of(plan).ok_or_else(|| failed("bad plan"))?;
        if plan.len() + path_bytes(path)?.len() > MAX_PATH {
            return Err(not_made("plan or path too long".into()));
        }
        match self.ask_with(program, &format!("rebuild {pages} {}", plan.len()), plan.as_bytes(), path)? {
            Answer::Pdf { pages, new } if pages == wanted => Ok(Some(new)),
            Answer::Pdf { pages, .. } => Err(not_made(format!("{pages} pages, not the {wanted} of the plan"))),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not a PDF")),
        }
    }
}

/// How many pages the PDF made with `plan` has; `None` for what is not a plan. A page named twice, or
/// not in the file, is left to the engine, which refuses it.
fn pages_of(plan: &str) -> Option<u32> {
    let number = |w: &str| w.bytes().all(|b| b.is_ascii_digit()).then(|| w.parse::<u32>().ok()).flatten();
    let mut all = 0u32;
    for entry in plan.split(' ') {
        let kept = match entry.split_once('r') {
            Some((kept, "1" | "2" | "3")) => kept,
            Some(_) => return None,
            None => entry,
        };
        let n = match kept.split_once('-') {
            Some((a, b)) => number(b)?.checked_sub(number(a)?).filter(|more| *more > 0)?.checked_add(1)?,
            None => number(kept).map(|_| 1)?,
        };
        all = all.checked_add(n)?;
    }
    Some(all)
}

/// The answer `kind` (`writable` or `pdf`) whose first line goes on with `rest`.
pub(super) fn answer(kind: &str, rest: &str, output: &mut impl BufRead) -> Result<Answer, String> {
    let bad = || format!("bad answer \"{kind} {rest}\"");
    let numbers: Option<Vec<u32>> = rest.split(' ').map(|w| w.parse().ok()).collect();
    match (kind, &numbers.ok_or_else(bad)?[..]) {
        ("writable", &[pdfium @ 0..=1, change @ 0..=1, signatures, pages @ 0..=MAX_PAGES]) => {
            Ok(Answer::Writable(Writable { pdfium: pdfium == 1, change: change == 1, signatures, pages }))
        }
        ("pdf", &[pages @ 1..=MAX_PAGES, len @ 1..=u32::MAX, left @ 0..=3]) if u64::from(len) <= MAX_FILE => {
            Ok(Answer::Pdf { pages, new: NewPdf { bytes: read(output, len as usize)?, stuck: left & 1 != 0, words: left & 2 != 0 } })
        }
        _ => Err(bad()),
    }
}

/// The `len` bytes of a new PDF. Without room for them it is an error, not the end of EyeCanSee.
fn read(output: &mut impl BufRead, len: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|e| format!("a PDF of {len} bytes: {e}"))?;
    let n = Read::take(output, len as u64).read_to_end(&mut bytes).map_err(|e| format!("PDF cut short: {e}"))?;
    if n < len { Err(format!("PDF cut short: {n} bytes of {len}")) } else { Ok(bytes) }
}
