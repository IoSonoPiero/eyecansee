//! What engine 1.7 does for the OCR of a PDF: says how much text its pages have already (`letters`),
//! and makes the PDF with the text Tesseract found in them (`searchable`), invisible, to be searched,
//! selected and copied. It writes no file: the new PDF comes back as bytes, and who asked saves them,
//! after the same questions as for a PDF whose pages are changed (`write::writable`: signatures, what
//! its owner allows). What they say to each other: `pdf-engine/src/protocol.rs`.

use std::io::BufRead;
use std::path::Path;

use super::write::NOT_MADE;
use super::{Answer, Engine, MAX_PAGES, NewPdf, engine, failed, missing, program, read_line};

/// The first protocol with these requests: an older engine is not sent the texts, which it would take
/// for requests.
pub(super) const PROTOCOL: u32 = 4;
/// The most the engine takes of the texts of a PDF, all together (its `protocol::MAX_FOUND`): a page
/// of Tesseract's is about 5 KB.
const MAX_FOUND: usize = 256 << 20;

/// How much text a page has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageLetters {
    /// Its letters and digits (1000: as many or more), and those of them drawn invisible.
    pub(crate) letters: u32,
    pub(crate) hidden: u32,
    /// How much of it its images cover, from 0 to 100.
    pub(crate) images: u32,
}

impl PageLetters {
    /// Whether the page has its text already, and OCR leaves it out (Piero, 1/1/2027): written, or read
    /// by an OCR before, however little it found. Not a scan with a page number or a stamp on it: an
    /// image on half of it at least, and fewer than 100 letters that are seen. A page without any
    /// letter is read, whatever it is made of.
    pub(crate) fn has_text(&self) -> bool {
        self.hidden > 0 || self.letters >= 100 || (self.letters > 0 && self.images < 50)
    }
}

/// The pages `letters` has looked at, from the first asked on, and how many the PDF has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LettersBlock {
    pub(crate) pages: Vec<PageLetters>,
    pub(crate) total: u32,
}

/// What OCR has for a page of a PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OcrPage {
    /// From 0.
    pub(crate) page: u32,
    /// The quarters clockwise, 0 to 3, it is turned more than it is, to be upright.
    pub(crate) turn: u8,
    /// The PDF Tesseract made (`textonly_pdf=1`) of the picture of the page, already turned by
    /// `turn`: the whole page, at any size. Empty: no text, the page is only turned.
    pub(crate) text: Vec<u8>,
}

/// How much text `count` pages from `first` of the PDF at `path` have: fewer than asked when the
/// engine stopped (after 2 s), ask again from the next. `Ok(None)`: an engine before 1.7.
pub(crate) fn letters(path: &Path, first: u32, count: u32) -> Result<Option<LettersBlock>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().letters(&program, path, first, count)
}

/// The PDF at `path`, of `pages` pages, with what OCR found in some of them, each once at most; the
/// others stay as they are. `Ok(None)`: an engine before 1.7. It may take `REBUILD_WAIT`, and the
/// engine answers nobody else meanwhile.
pub(crate) fn searchable(path: &Path, pages: u32, found: &[OcrPage]) -> Result<Option<NewPdf>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().searchable(&program, path, pages, found)
}

impl Engine {
    pub(super) fn letters(&'static self, program: &Path, path: &Path, first: u32, count: u32) -> Result<Option<LettersBlock>, (String, String)> {
        match self.ask(program, &format!("letters {first} {count}"), path)? {
            // None of them, when there are some, would be asked for without end.
            Answer::Letters(b) if b.pages.len() <= count as usize && (!b.pages.is_empty() || count == 0 || first >= b.total) => Ok(Some(b)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not how much text pages have")),
        }
    }

    pub(super) fn searchable(&'static self, program: &Path, path: &Path, pages: u32, found: &[OcrPage]) -> Result<Option<NewPdf>, (String, String)> {
        let not_made = |why: String| {
            log!("pdf engine: no PDF with its text: {why}");
            (NOT_MADE.to_string(), why)
        };
        let heads: Vec<String> = found.iter().map(|f| format!("{} {} {}\n", f.page, f.turn, f.text.len())).collect();
        let len = heads.iter().map(String::len).chain(found.iter().map(|f| f.text.len())).sum::<usize>();
        // Before it is sent: the engine ends at a body it does not take.
        if len > MAX_FOUND {
            return Err(not_made(format!("{len} bytes of text")));
        }
        let mut body = Vec::with_capacity(len);
        for (head, f) in heads.iter().zip(found) {
            body.extend_from_slice(head.as_bytes());
            body.extend_from_slice(&f.text);
        }
        match self.ask_with_body(program, &format!("searchable {pages} {len}"), b"", &body, path)? {
            Answer::Pdf { pages: n, new } if n == pages => Ok(Some(new)),
            Answer::Pdf { pages: n, .. } => Err(not_made(format!("{n} pages, not the {pages} there were"))),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not a PDF")),
        }
    }
}

/// The answer `letters`, whose first line goes on with `rest`.
pub(super) fn answer(rest: &str, output: &mut impl BufRead) -> Result<Answer, String> {
    fn numbers<const N: usize>(line: &str) -> Option<[u32; N]> {
        line.split(' ').map(|w| w.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok()
    }
    let [n, total] = numbers(rest).filter(|[n, total]| n <= total && *total <= MAX_PAGES).ok_or_else(|| format!("bad answer \"letters {rest}\""))?;
    let (mut pages, mut line) = (Vec::new(), String::new());
    for _ in 0..n {
        line.clear();
        if read_line(output, &mut line).map_err(|e| e.to_string())? == 0 {
            return Err("letters cut short".into());
        }
        let [letters, hidden, images] = numbers(line.trim_end_matches('\n')).filter(|[l, h, i]| h <= l && *i <= 100).ok_or_else(|| format!("bad letters {line:?}"))?;
        pages.push(PageLetters { letters, hidden, images });
    }
    Ok(Answer::Letters(LettersBlock { pages, total }))
}
