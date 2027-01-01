//! A PDF with the text OCR found in its pages (engine 1.7, `searchable`; `protocol` says how it is
//! asked and answered). Tesseract gives, for each page, a PDF of one page with invisible text alone
//! (`textonly_pdf=1`). Here each becomes a form, a small drawing of its own, that the page draws
//! before anything else: what the page itself draws comes after, as it was, so that nothing it leaves
//! open (a matrix, a clip) reaches the text. Its images and its contents say what they said: PDFium
//! copies every stream that has a filter byte for byte, and packs those without one. Text under an
//! image is found, selected and copied as text over it, being invisible either way.
//!
//! How, in three steps, the same for a file with a password or without:
//! 1. a helper, a PDF made from the first of Tesseract's (`helper`): a page for each form, and the one
//!    font they all use (Tesseract's has no shapes, and is in each of its PDFs). PDFium adds its
//!    pages at the end of the file and writes it: the new streams get the file's own encryption;
//! 2. each page is written again to draw its form (`drawing`), in an update added to those bytes
//!    (`layers::update`), which has no texts or streams of its own, and so needs no key;
//! 3. PDFium takes the pages of the helper out, turns those to be turned, and writes the file whole
//!    (`rewrite::made`).

use std::collections::{HashMap, HashSet};
use std::ffi::c_int;
use std::ops::Range;
use std::path::Path;

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, Name, ObjRef, Stream};
use pdfium_render::prelude::*;

use crate::pages::{Bytes, MAX_FILE, Pages, Password};
use crate::protocol::{Answer, Code};
use crate::rewrite::{Raw, failed, made};
use crate::sheet::{Bounds, Sheet, common, through};
use crate::{inherit, layers, lex};

/// What the forms are called in the pages: the first a page has not got. More than one only on a page
/// given text again.
const NAMES: [&str; 8] = ["EcsOcr", "EcsOcr1", "EcsOcr2", "EcsOcr3", "EcsOcr4", "EcsOcr5", "EcsOcr6", "EcsOcr7"];
/// The width of every letter of Tesseract's font, for a size of 1 (its `/DW`).
const LETTER: f64 = 0.5;
/// How much farther than to the start of the next a word reaches, when the space between them goes
/// (`tidied`): a hundredth of the way. A word of one character that the one before only touches is
/// for PDFium on another line, when the text goes up or down in its form: on a page seen turned a
/// quarter, and in a line written downwards.
const INTO: f64 = 1.01;

/// What `searchable` is given for a page: the quarters clockwise it is turned more than it is, and
/// Tesseract's PDF with its text; empty: none.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub page: u32,
    pub turn: u8,
    pub pdf: Vec<u8>,
}

impl Pages {
    /// The file at `path`, of `pages` pages, with the text `found` in them (`protocol`, `searchable`).
    pub fn searchable(&mut self, path: &Path, pages: u32, found: &[Found]) -> Answer {
        let there = match self.count(path) {
            Answer::Pages(n) => n,
            e => return e,
        };
        if there != pages {
            return Answer::Error(Code::Page, format!("{there} pages, not {pages}"));
        }
        let mut sheets: Vec<(u32, u8)> = (0..pages).map(|p| (p, 0)).collect();
        let mut named = HashSet::new();
        for f in found {
            let Some(sheet) = sheets.get_mut(f.page as usize) else { return Answer::Error(Code::Page, format!("{} of {pages}", f.page)) };
            if !named.insert(f.page) {
                return Answer::Error(Code::Request, format!("page {} twice", f.page));
            }
            sheet.1 = f.turn;
        }
        let lib = self.pdfium;
        let doc = match self.doc(path) {
            Ok(d) => d,
            Err(e) => return e,
        };
        let (Some(lib), Some(_)) = (lib, &doc.pdfium) else { return failed("not opened by PDFium") };
        match with_text(lib, &doc.data, doc.key.password.as_ref(), &sheets, found) {
            Ok(bytes) => Answer::Pdf { pages, bytes, stuck: false, words: false },
            Err(e) => e,
        }
    }
}

/// `data`, a PDF that `password` opens, with its pages turned as `sheets` says and the text `found`.
fn with_text(lib: &'static Pdfium, data: &Bytes, password: Option<&Password>, sheets: &[(u32, u8)], found: &[Found]) -> Result<Vec<u8>, Answer> {
    let pages = sheets.len() as u32;
    let raw = Raw::open(lib, data, password).ok_or_else(|| failed("not opened again"))?;
    let mut was = raw.locked(0..pages);
    let mut forms = Vec::new();
    for f in found.iter().filter(|f| !f.pdf.is_empty()) {
        let text = Text::read(&f.pdf).map_err(|why| failed(&format!("page {}: {why}", f.page)))?;
        if let Some(form) = form(&raw, f, text)? {
            forms.push(form);
        }
    }
    let Some(first) = forms.first() else {
        drop(raw);
        return made(lib, data, password, pages, sheets, &was);
    };
    let before: Vec<c_int> = forms.iter().map(|f| raw.drawn(f.page)).collect();
    drop(raw);
    if forms.iter().any(|f| f.text.fonts != first.text.fonts || f.text.font != first.text.font) {
        return Err(failed("the texts have not the same font"));
    }
    let pdf = found.iter().find(|f| f.page == first.page).map(|f| &f.pdf[..]).unwrap_or_default();
    let helper = helper(pdf, &forms).ok_or_else(|| failed("no helper"))?;
    // The one with the names is a page more.
    let extra = forms.len() as u32 + 1;
    let joined = joined(lib, data, password, pages, &helper, extra)?;
    let on: Vec<(u32, u8)> = forms.iter().map(|f| (f.page, sheets[f.page as usize].1)).collect();
    let (joined, drawing) = drawing(joined, password, pages, &on).map_err(failed)?;
    // One thing more is drawn on each of those pages.
    if let Some((_, drawn)) = &mut was {
        drawing.iter().for_each(|p| drawn[*p as usize] += 1);
    }
    let new = made(lib, &joined, password, pages + extra, sheets, &was)?;
    if was.is_none() {
        let raw = Raw::open(lib, &new, None).ok_or_else(|| failed("the new file does not open"))?;
        if on.iter().zip(before).any(|((page, _), n)| raw.drawn(*page) != n + 1) {
            return Err(failed("the text is not in the new file"));
        }
    }
    Ok(new)
}

/// `data` as PDFium writes it with the pages of `helper`, `extra`, after its own, `pages`.
fn joined(lib: &'static Pdfium, data: &Bytes, password: Option<&Password>, pages: u32, helper: &[u8], extra: u32) -> Result<Bytes, Answer> {
    let apart = layers::encrypt_apart(data);
    let raw = Raw::open(lib, apart.as_deref().unwrap_or(data), password).ok_or_else(|| failed("not opened again"))?;
    let more = Raw::open(lib, helper, None).ok_or_else(|| failed("the helper does not open"))?;
    // SAFETY: both documents are open; no list of pages (null): all of them.
    let done = unsafe { raw.b.FPDF_ImportPagesByIndex(raw.handle.cast(), more.handle.cast(), std::ptr::null(), 0, pages as c_int) };
    if done == 0 || raw.pages() != pages + extra {
        return Err(failed("the text not added"));
    }
    raw.save(MAX_FILE).map(Bytes::new)
}

/// A page's text, ready for it.
struct Form {
    page: u32,
    text: Text,
    /// From the space of `text` to that of the page.
    matrix: [f64; 6],
}

/// The text of `found` for its page, without the words that fall on text already there; `None` when
/// none is left.
fn form(raw: &Raw, found: &Found, mut text: Text) -> Result<Option<Form>, Answer> {
    let page = found.page;
    let sheet = Sheet::open(raw, page).ok_or_else(|| failed(&format!("page {page} not opened")))?;
    let bounds = sheet.bounds().ok_or_else(|| Answer::Error(Code::Size, format!("page {page} without a size")))?;
    let matrix = placed(&bounds, (sheet.rotation() + found.turn) % 4, text.size);
    let mut there = Vec::new();
    sheet.marks(|m| {
        there.push(m.bounds);
        true
    });
    if let Some(content) = tidied(&text.content, &mut text.words, |w| !falls_on(w, &matrix, &there)) {
        // PDFium packs it.
        (text.stream, text.filter) = (content, "");
    }
    Ok((!text.words.is_empty()).then_some(Form { page, text, matrix }))
}

/// Where a text of `size`, as the page is seen turned `turn` quarters clockwise, goes on the page,
/// whose box is `bounds`: the whole of one on the whole of the other.
fn placed(&[left, bottom, right, top]: &Bounds, turn: u8, [w, h]: [f64; 2]) -> [f64; 6] {
    let (x, y) = (right - left, top - bottom);
    match turn {
        0 => [x / w, 0.0, 0.0, y / h, left, bottom],
        // The left side of the page is up: what is seen from left to right goes from its bottom up.
        1 => [0.0, y / w, -x / h, 0.0, right, bottom],
        2 => [-x / w, 0.0, 0.0, -y / h, right, top],
        _ => [0.0, -y / w, x / h, 0.0, left, top],
    }
}

/// Whether `word`, drawn through `matrix`, is one of the texts already on the page, whose letters are
/// in the boxes `there`: those of about its size cover a third of it. Larger ones, as a word written
/// across a whole scan, are not what OCR read there, nor are smaller ones. A letter may be far wider
/// than high (Tesseract stretches them), or far higher than wide.
fn falls_on(word: &Word, matrix: &[f64; 6], there: &[Bounds]) -> bool {
    let at = through(matrix, &word.bounds());
    let size = word.size() * (matrix[0] * matrix[3] - matrix[1] * matrix[2]).abs().sqrt();
    let alike = |b: &&Bounds| {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        w.max(h) >= size / 2.0 && w.min(h) <= size * 2.0
    };
    let covered: f64 = there.iter().filter(alike).map(|b| common(&at, b)).sum();
    let area = (at[2] - at[0]) * (at[3] - at[1]);
    area > 0.0 && covered * 3.0 >= area
}

/// A word of Tesseract's.
#[derive(Debug)]
struct Word {
    /// Which of the page's it is.
    n: usize,
    /// Its letters in the content, the brackets with them, and the number that says how wide they are
    /// (`Tz`), when it is for this word alone.
    at: Range<usize>,
    wide: Option<Range<usize>>,
    letters: Vec<u16>,
    /// How many spaces come after them, in the same text.
    spaces: usize,
    /// The start of its line, and how far along it the word is.
    line: [f64; 6],
    along: f64,
    font: f64,
    width: f64,
}

impl Word {
    /// Its box on its page.
    fn bounds(&self) -> Bounds {
        through(&self.line, &[self.along, 0.0, self.along + self.width, self.font])
    }

    /// The size of its letters on its page.
    fn size(&self) -> f64 {
        let [a, b, c, d, ..] = self.line;
        self.font * (a * d - b * c).abs().sqrt()
    }

    /// How far along its line `next` begins, when that is the word after, on the same line, no farther
    /// than a letter from its end.
    fn reach(&self, next: &Word) -> Option<f64> {
        let [a, b, c, d, ..] = self.line;
        let (x, y) = (next.line[4] - self.line[4], next.line[5] - self.line[5]);
        let det = a * d - b * c;
        let (right, up) = ((x * d - y * c) / det - self.along, (y * a - x * b) / det);
        let same = next.n == self.n + 1 && next.along == 0.0 && next.line[..4] == self.line[..4];
        (same && up.abs() < self.font / 2.0 && right > 0.0 && right <= self.width + self.font).then_some(right)
    }

    /// Whether the space between it and `next` is only Tesseract's, which puts one after every word:
    /// Japanese and Chinese have none between their characters, nor by their marks. Beside another
    /// writing it stays, by a mark too: Korean has the same brackets, and its spaces are its own.
    fn runs_into(&self, next: &Word) -> bool {
        let han_or_kana = |c: char| {
            matches!(c, '\u{2e80}'..='\u{2fd5}' | '々' | '〇' | '〡'..='〩' | '〸'..='〻' | '\u{3041}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}')
                || matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}' | '\u{1aff0}'..='\u{1b16f}' | '\u{20000}'..='\u{3ffff}')
        };
        // CJK Symbols and Punctuation without its space, the forms for vertical lines and the small ones,
        // and the full and half width forms without their letters and digits, which are Latin.
        let mark = |c: char| {
            matches!(c, '\u{3001}'..='\u{303f}' | '\u{fe10}'..='\u{fe1f}' | '\u{fe30}'..='\u{fe6f}')
                || matches!(c, '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}' | '\u{ff3b}'..='\u{ff40}' | '\u{ff5b}'..='\u{ff65}')
        };
        let theirs = |c: char| han_or_kana(c) || mark(c);
        let (Some(a), Some(b)) = (char::decode_utf16(self.letters.iter().copied()).last().and_then(Result::ok), char::decode_utf16(next.letters.iter().copied()).next().and_then(Result::ok)) else { return false };
        theirs(a) && theirs(b)
    }
}

/// `content` with only those of its `words` that `keep` wants, and without the spaces that are only
/// Tesseract's (`Word::runs_into`): each word before one is made as wide as to reach the next, and a
/// little into it (`INTO`), or PDFium would put a space there by itself, or the end of a line. `None`
/// when it stays as it is.
fn tidied(content: &[u8], words: &mut Vec<Word>, keep: impl Fn(&Word) -> bool) -> Option<Vec<u8>> {
    let mut new: Vec<(Range<usize>, String)> = Vec::new();
    words.retain(|w| {
        let kept = keep(w);
        if !kept {
            // As far along as its letters went: each is half the size, written in thousandths.
            new.push((w.at.clone(), format!("[ -{} ]", (w.letters.len() + w.spaces) * 500)));
        }
        kept
    });
    for pair in words.windows(2) {
        let [a, b] = pair else { continue };
        let (Some(wide), Some(_), true, true) = (&a.wide, &b.wide, a.spaces > 0, a.runs_into(b)) else { continue };
        let Some(reach) = a.reach(b) else { continue };
        let hex: String = a.letters.iter().map(|u| format!("{u:04X}")).collect();
        new.push((wide.clone(), format!("{:.3}", reach * INTO / (a.letters.len() as f64 * LETTER * a.font) * 100.0)));
        new.push((a.at.clone(), format!("[ <{hex}> ]")));
    }
    if new.is_empty() {
        return None;
    }
    new.sort_by_key(|(at, _)| at.start);
    let (mut all, mut done) = (Vec::with_capacity(content.len()), 0);
    for (at, text) in new {
        all.extend_from_slice(&content[done..at.start]);
        all.extend_from_slice(text.as_bytes());
        done = at.end;
    }
    all.extend_from_slice(&content[done..]);
    Some(all)
}

/// The text of one of Tesseract's PDFs.
struct Text {
    /// Of its page, in points.
    size: [f64; 2],
    /// Its `/Font`, as written, and every byte of what that leads to: the same for all.
    fonts: Vec<u8>,
    font: Vec<u8>,
    /// Its content, and that as the PDF has it, and with which filter.
    content: Vec<u8>,
    stream: Vec<u8>,
    filter: &'static str,
    words: Vec<Word>,
}

impl Text {
    /// The text of `pdf`, which must be as Tesseract writes it, with nothing on its page that is
    /// seen.
    fn read(pdf: &[u8]) -> Result<Text, &'static str> {
        const NOT: &str = "not a PDF of Tesseract's";
        let pdf = Pdf::new(pdf.to_vec()).map_err(|_| NOT)?;
        let pages = inherit::pages(&pdf).ok_or(NOT)?;
        let [(_, page)] = &pages[..] else { return Err("not one page") };
        let size: Vec<f64> = page.get::<Array>(b"MediaBox").ok_or(NOT)?.iter::<f64>().collect();
        let [0.0, 0.0, w, h] = size[..] else { return Err(NOT) };
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
            return Err(NOT);
        }
        let stream: Stream = page.get(b"Contents").ok_or(NOT)?;
        let filter = match (lex::get(stream.dict().data(), b"Filter"), lex::get(stream.dict().data(), b"DecodeParms")) {
            (None, None) => "",
            (Some(b"/FlateDecode"), None) => "/Filter /FlateDecode ",
            _ => return Err(NOT),
        };
        let content = stream.decoded().map_err(|_| NOT)?.into_owned();
        const SEEN: &str = "its page has text, or more, that is seen";
        let words = words(&content).ok_or(SEEN)?;
        let fonts: Dict = page.get::<Dict>(b"Resources").and_then(|r| r.get(b"Font")).ok_or(NOT)?;
        // Invisible is not for the shapes of a Type 3 font (ISO 32000, 9.3.6).
        let composite = |k: &[u8]| fonts.get::<Dict>(k).and_then(|f| f.get::<Name>(b"Subtype")).is_some_and(|s| s.as_ref() == b"Type0");
        if !lex::entries(fonts.data()).ok_or(NOT)?.iter().all(|(k, _)| composite(&lex::name(k))) {
            return Err(SEEN);
        }
        let font = whole(&pdf, fonts.data()).ok_or(NOT)?;
        Ok(Text { size: [w, h], fonts: fonts.data().to_vec(), font, content, stream: stream.raw_data().into_owned(), filter, words })
    }

    /// The form that draws it through `matrix`.
    fn form(&self, matrix: &[f64; 6]) -> Vec<u8> {
        let [w, h] = self.size;
        let [a, b, c, d, e, f] = matrix;
        let head = format!("<< /Type /XObject /Subtype /Form /BBox [0 0 {w} {h}] /Matrix [{a:.6} {b:.6} {c:.6} {d:.6} {e:.3} {f:.3}] {}/Length {} /Resources << /Font ", self.filter, self.stream.len());
        [head.as_bytes(), &self.fonts, b" >> >>\nstream\n", &self.stream, b"\nendstream"].concat()
    }
}

/// Every object `raw` leads to, as written, one after the other.
fn whole(pdf: &Pdf, raw: &[u8]) -> Option<Vec<u8>> {
    let (mut all, mut next, mut seen) = (Vec::new(), lex::references(raw)?, HashSet::new());
    while let Some((n, g)) = next.pop() {
        if !seen.insert(n) {
            continue;
        }
        let at = ObjRef::new(n, g).into();
        let stream: Option<Stream> = pdf.xref().get(at);
        let dict = stream.as_ref().map_or_else(|| pdf.xref().get::<Dict>(at), |s| Some(s.dict().clone()))?;
        next.extend(lex::references(dict.data())?);
        all.extend_from_slice(dict.data());
        all.extend(stream.iter().flat_map(|s| s.raw_data().into_owned()));
    }
    Some(all)
}

/// The words of `content`, as Tesseract's `textonly_pdf` writes it; `None` when it draws anything that
/// is seen, or that Tesseract does not draw.
fn words(content: &[u8]) -> Option<Vec<Word>> {
    let (mut all, mut args, mut i) = (Vec::<Word>::new(), Vec::<Range<usize>>::new(), lex::skip_white(content, 0));
    // `q`s open; invisible text; the start of the line, the letters' size and how wide they are, and how
    // far along the line; where the `Tz` right before is.
    let (mut open, mut hidden, mut line, mut font, mut wide, mut along) = (0u32, false, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0.0, 1.0, 0.0);
    let mut just = None;
    while i < content.len() {
        let at = i..lex::value_end(content, i)?;
        i = lex::skip_white(content, at.end);
        let word = &content[at.clone()];
        if !word[0].is_ascii_alphabetic() {
            args.push(at);
            continue;
        }
        let number = |k: usize| std::str::from_utf8(&content[args.get(k)?.clone()]).ok()?.parse::<f64>().ok().filter(|v| v.is_finite());
        let before = just.take();
        match (word, args.len()) {
            (b"q", 0) => open += 1,
            // What it gives back may be text that is seen.
            (b"Q", 0) => (open, hidden) = (open.checked_sub(1)?, false),
            (b"cm", 6) if open > 0 => {}
            (b"BT", 0) if open == 0 => (line, along) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0.0),
            (b"ET", 0) => {}
            (b"Tr", 1) => hidden = number(0)? == 3.0,
            (b"Tf", 2) => font = number(1)?,
            (b"Tz", 1) => (wide, just) = (number(0)? / 100.0, Some(args[0].clone())),
            (b"Tm", 6) => (line, along) = ([number(0)?, number(1)?, number(2)?, number(3)?, number(4)?, number(5)?], 0.0),
            (b"Td", 2) => (line, along) = (crate::sheet::product(&[1.0, 0.0, 0.0, 1.0, number(0)?, number(1)?], &line), 0.0),
            (b"TJ", 1) if hidden && open == 0 => {
                let at = args[0].clone();
                let mut letters = letters(content[at.clone()].strip_prefix(b"[")?.strip_suffix(b"]")?)?;
                let whole = letters.len();
                letters.truncate(letters.iter().rposition(|u| *u != 0x20).map_or(0, |last| last + 1));
                let width = |n: usize| n as f64 * LETTER * font * wide;
                let (spaces, its) = (whole - letters.len(), width(letters.len()));
                if !letters.is_empty() {
                    all.push(Word { n: all.len(), at, wide: before, letters, spaces, line, along, font, width: its });
                }
                along += width(whole);
            }
            _ => return None,
        }
        args.clear();
    }
    (open == 0 && args.is_empty()).then_some(all)
}

/// The letters the texts of an array have, two bytes each, all in hexadecimal.
fn letters(list: &[u8]) -> Option<Vec<u16>> {
    let mut hex = Vec::new();
    for item in lex::items(list)? {
        hex.extend_from_slice(item.strip_prefix(b"<")?.strip_suffix(b">")?);
    }
    let (all, rest) = hex.as_chunks::<4>();
    if !rest.is_empty() || !hex.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    all.iter().map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

/// A PDF made from `first`, Tesseract's of the first of `forms`, whose font they all use: a page whose
/// contents are those that draw a form, one for each of `NAMES`, and then a page for each form, which
/// has it as `T`.
fn helper(first: &[u8], forms: &[Form]) -> Option<Vec<u8>> {
    let pdf = Pdf::new(first.to_vec()).ok()?;
    let root: Dict = pdf.xref().get(pdf.xref().root_id())?;
    let parent = root.get_ref(b"Pages")?;
    let mut trailer = layers::trailer(first)?;
    let n = forms.len() as u32;
    let names = trailer.room(NAMES.len() + 1 + 2 * forms.len())?;
    let (named, pages) = (names + NAMES.len() as u32, names + NAMES.len() as u32 + 1);
    let object = |n: u32, body: Vec<u8>| (ObjRef::new(n, 0), body);
    let list = |of: std::ops::Range<u32>| of.map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
    let page = |more: String| format!("<< /Type /Page /Parent {parent} /MediaBox [0 0 1 1] {more} >>").into_bytes();
    let mut objects = vec![(parent, format!("<< /Type /Pages /Kids [{}] /Count {} >>", list(named..pages + n), n + 1).into_bytes())];
    for (i, name) in (names..).zip(NAMES) {
        let draws = draws(name);
        objects.push(object(i, format!("<< /Length {} >>\nstream\n{draws}\nendstream", draws.len()).into_bytes()));
    }
    objects.push(object(named, page(format!("/Resources << >> /Contents [{}]", list(names..named)))));
    for (i, form) in (0..).zip(forms) {
        objects.push(object(pages + i, page(format!("/Resources << /XObject << /T {} 0 R >> >>", pages + n + i))));
        objects.push(object(pages + n + i, form.text.form(&form.matrix)));
    }
    Some(layers::update(first, &trailer, objects))
}

/// The content that draws the form `name`.
fn draws(name: &str) -> String {
    format!("q /{name} Do Q")
}

/// `joined`, the file of `pages` pages with those of the helper after them, each page of `on` (with
/// its turn) drawing the form of its page of the helper, in their order; and the pages that do. A page
/// the file lists twice is given the first text alone, and turns one way.
fn drawing(joined: Bytes, password: Option<&Password>, pages: u32, on: &[(u32, u8)]) -> Result<(Bytes, Vec<u32>), &'static str> {
    const UNKNOWN: &str = "its pages cannot be followed";
    let trailer = layers::last_trailer(&joined).ok_or(UNKNOWN)?;
    let pdf = Pdf::new_with_password(joined.clone(), password.map_or("", Password::as_str)).map_err(|_| UNKNOWN)?;
    let all = inherit::pages_given(&pdf).filter(|p| p.len() == pages as usize + 1 + on.len()).ok_or(UNKNOWN)?;
    let (own, helpers) = all.split_at(pages as usize);
    let contents: Array = helpers[0].1.get(b"Contents").ok_or(UNKNOWN)?;
    let draws = lex::items(contents.data()).filter(|d| d.len() == NAMES.len()).ok_or(UNKNOWN)?;
    let (mut objects, mut done) = (Vec::new(), HashMap::new());
    for ((page, turn), (_, helper, _)) in on.iter().zip(&helpers[1..]) {
        let (at, dict, given) = &own[*page as usize];
        match done.insert(*at, *turn) {
            None => {}
            Some(before) if before == *turn => continue,
            Some(_) => return Err("a page listed twice, turned in two ways"),
        }
        let form = helper.get::<Dict>(b"Resources").and_then(|r| r.get::<Dict>(b"XObject")).and_then(|x| x.get_ref(b"T")).ok_or(UNKNOWN)?;
        objects.push((*at, page_with(&pdf, dict, given.as_deref(), form, &draws, trailer.encrypted)?));
    }
    let with = (0..pages).filter(|p| done.contains_key(&own[*p as usize].0)).collect();
    let new = layers::update(&joined, &trailer, objects);
    Ok((Bytes::new(new), with))
}

/// The page `dict`, whose group gives it the resources `given`, drawing `form` before the rest, by one
/// of `draws`.
fn page_with(pdf: &Pdf, dict: &Dict, given: Option<&[u8]>, form: ObjRef, draws: &[&[u8]], encrypted: bool) -> Result<Vec<u8>, &'static str> {
    const UNKNOWN: &str = "what a page is made of cannot be followed";
    let object = |v: &[u8]| lex::reference(v).map(|(n, g)| ObjRef::new(n, g));
    // The dictionary written as `v`, or that it refers to: then in another object, whose texts
    // another key of an encrypted file would read.
    let read = |v: Option<&[u8]>, elsewhere: bool| -> Result<Vec<u8>, &'static str> {
        let (new, elsewhere) = match v {
            None | Some(b"null") => return Ok(b"<< >>".to_vec()),
            Some(v) => match object(v) {
                Some(at) => (pdf.xref().get::<Dict>(at.into()).ok_or(UNKNOWN)?.data(), true),
                None => (v, elsewhere),
            },
        };
        if encrypted && elsewhere && lex::has_text(new) {
            return Err("encrypted, and what its pages share cannot be changed");
        }
        Ok(new.to_vec())
    };
    let raw = dict.data();
    let own = lex::get(raw, b"Resources");
    let resources = read(own.or(given), own.is_none())?;
    let forms = read(lex::get(&resources, b"XObject"), false)?;
    let taken: HashSet<_> = lex::entries(&forms).ok_or(UNKNOWN)?.into_iter().map(|(k, _)| lex::name(k).into_owned()).collect();
    let free = NAMES.iter().position(|n| !taken.contains(n.as_bytes())).ok_or("given text too many times")?;
    let forms = lex::rewrite(&forms, &[], &[(NAMES[free].as_bytes(), form.to_string().as_bytes())]).ok_or(UNKNOWN)?;
    let resources = lex::rewrite(&resources, &[], &[(b"XObject", &forms)]).ok_or(UNKNOWN)?;
    // One stream, a list of them, or where the list is.
    let list = match lex::get(raw, b"Contents") {
        None | Some(b"null") => Vec::new(),
        Some(v) => match object(v) {
            Some(at) => pdf.xref().get::<Array>(at.into()).map_or(v, |a| a.data()).to_vec(),
            None => v.strip_prefix(b"[").and_then(|v| v.strip_suffix(b"]")).ok_or(UNKNOWN)?.to_vec(),
        },
    };
    let contents = [b"[", draws[free], b" ", &list, b"\n]"].concat();
    lex::rewrite(raw, &[], &[(b"Resources", &resources), (b"Contents", &contents)]).ok_or(UNKNOWN)
}

#[cfg(test)]
pub mod tests {
    /// `super::words`: the box and the size of each.
    pub fn words(content: &[u8]) -> Option<Vec<[f64; 5]>> {
        super::words(content).map(|all| all.iter().map(|w| (w.bounds(), w.size())).map(|([l, b, r, t], size)| [l, b, r, t, size]).collect())
    }

    /// `super::falls_on` for each word of `content`, drawn through `matrix`.
    pub fn fall_on(content: &str, matrix: &[f64; 6], there: &[[f64; 4]]) -> Vec<bool> {
        super::words(content.as_bytes()).unwrap().iter().map(|w| super::falls_on(w, matrix, there)).collect()
    }

    /// `super::tidied`, without the words that begin with `without`.
    pub fn tidied(content: &str, without: char) -> Option<String> {
        let mut words = super::words(content.as_bytes()).unwrap();
        let new = super::tidied(content.as_bytes(), &mut words, |w| w.letters[0] != without as u16);
        new.map(|n| String::from_utf8(n).unwrap())
    }
}
