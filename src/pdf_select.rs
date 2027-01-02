//! Selecting and copying the text of a PDF's pages (PDF22, #425), without the interface: what is
//! selected in an open PDF, from a place of its text to another (dragging, a double click on a
//! word, Ctrl+A for the whole document), what Ctrl+C copies of it, and the text of several pages
//! gathered from the engine a block at a time. The interface is in `pdf_select_view.rs`; the text
//! of the pages and the logic it rests on (character under a point, word, text to copy) in
//! `pdf_text.rs`.
//!
//! Piero's choices of 7/12, 20:09: dragging over the text selects, outside it moves the page; a
//! double click on a word selects it; Ctrl+C copies the text selected, a word broken by a hyphen
//! at the end of a line whole; Ctrl+A all the text of the document; a document whose author forbids
//! copying keeps its text: copying is off, with a note. Text from right to left is a limit said:
//! the place under the pointer is found from left to right.

use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::pdf_text::{CONTINUED, PageText, TextAnswer, TextAsk, Texts, to_page};

/// A place in the text of a PDF: before character `at` of page `page`, the characters numbered as
/// the engine's `chars` numbers them (`u32::MAX`: the end of the page).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Spot {
    pub(crate) page: u32,
    pub(crate) at: u32,
}

/// What the selection has to say, through the interface (`App::pdf_select_tell`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tell {
    /// This text on the clipboard, then "Text copied".
    Copied(String),
    /// This text on the clipboard, which ends with this page (from 1): `MAX_GATHERED` was reached
    /// (PDFTAG, D556; it said "Text copied" as for all of it).
    CopiedTo(String, u32),
    /// The author of the document does not allow copying its text.
    Denied,
    /// The document has no text to select (a scan).
    NoText,
    /// The engine cannot read the text: before 1.2, or without PDFium (PM.1, audit 8/12; it said
    /// "no text, it may be a scan" on every PDF).
    OldEngine,
    /// Gathering the text of so many pages (Ctrl+A, or a selection over several pages).
    Busy(u32),
    /// The gathering of so many pages ended: its note goes.
    Gathered(u32),
    /// Ctrl+C was pressed but the engine did not give the text: nothing copied, said (PV.4,
    /// audit 8/12; the clipboard kept what it had, without a word).
    NotCopied,
}

/// Pages of text asked of the engine at a time, as the search asks them (`pdf_find::BLOCK`): the
/// pages waiting to be drawn are not held up for long (PV.3, audit 8/12; the engine stops sooner by
/// itself, after about two seconds).
const BLOCK: u32 = crate::pdf_find::BLOCK;
/// "Gathering…" is said once the gathering has gone on this long: when the engine's first answer
/// came back short, before the blocks of pages.
const NOTE_AFTER: Duration = Duration::from_secs(2);
/// The most bytes of text gathered, all pages together: past them the pages are taken as pages
/// without text and what was gathered is copied, saying up to which page (`Tell::CopiedTo`). The
/// largest PDF of the collection (a budget of 1 224 pages) has 11.6 million characters, about 12 MB.
/// Besides it, the block being read (`BLOCK` pages, each at most `pdf_engine::text::MAX_TEXT`) and
/// the text copied.
const MAX_GATHERED: usize = 128 << 20;

/// The text of several pages asked of the engine (`TextAsk::Text`) a block at a time (`BLOCK`
/// pages, fewer when the engine stops sooner), the next block from the page after.
#[derive(Debug)]
struct Gather {
    from: Spot,
    to: Spot,
    started: Instant,
    /// The block asked and not answered yet.
    asked: TextAsk,
    pages: Vec<(u32, String)>,
    /// The bytes of `pages`.
    bytes: usize,
    done: bool,
    /// Ended by `MAX_GATHERED`, with pages of the selection left out (`Tell::CopiedTo`).
    cut: bool,
    /// Ctrl+C was pressed: copied once gathered.
    then_copy: bool,
    /// Said "Gathering…": the gathering has gone on for `NOTE_AFTER`.
    busy: bool,
    /// The author lets the text be copied, as each block says.
    copy: bool,
}

/// What is selected in an open PDF (`pdf_view::Open::select`).
#[derive(Debug, Default)]
pub(crate) struct Selection {
    /// Where the selection began (the press of a drag, the start of a word).
    anchor: Option<Spot>,
    /// Where it ends now (the pointer while dragging).
    head: Option<Spot>,
    /// The left button went down on the text and is held: the pointer moves the selection, not
    /// the page.
    pub(crate) dragging: bool,
    gather: Option<Gather>,
    told: Vec<Tell>,
    /// "No text" said once for this document while dragging (not at every drag).
    pub(crate) no_text_told: bool,
    /// Esc took the selection away and is still held down: its repeats are not the viewer's.
    pub(crate) esc_held: bool,
    /// The last double click of the viewer selected a word: not the viewer's (back to the grid).
    /// Taken once read (`pdf_takes_double_click`), so it never stays from a pass before.
    pub(crate) took_double: Cell<bool>,
    /// The owner's rule on copying not kept (Options > PDF): the text is copied anyway.
    pub(crate) copy_anyway: bool,
    /// `MAX_GATHERED` when `None`; smaller in the tests.
    pub(crate) most_gathered: Option<usize>,
}

impl Selection {
    /// The start and the end of the selection, in order; none when nothing is selected.
    pub(crate) fn bounds(&self) -> Option<(Spot, Spot)> {
        let (a, h) = (self.anchor?, self.head?);
        let (from, to) = if a <= h { (a, h) } else { (h, a) };
        (from < to).then_some((from, to))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.bounds().is_none()
    }

    /// The characters selected on page `page` of `len` characters, if any.
    pub(crate) fn range_on(&self, page: u32, len: usize) -> Option<Range<usize>> {
        let (from, to) = self.bounds()?;
        if page < from.page || page > to.page {
            return None;
        }
        let start = if page == from.page { (from.at as usize).min(len) } else { 0 };
        let end = if page == to.page { (to.at as usize).min(len) } else { len };
        (start < end).then_some(start..end)
    }

    /// Nothing selected; a gathering under way forgotten (its answer is not taken).
    pub(crate) fn clear(&mut self) {
        (self.anchor, self.head, self.dragging, self.gather) = (None, None, false, None);
    }

    /// The left button down on the text at `spot`: a new selection, dragged from there.
    pub(crate) fn press(&mut self, spot: Spot) {
        self.clear();
        (self.anchor, self.head, self.dragging) = (Some(spot), Some(spot), true);
    }

    /// The pointer dragged to `spot`: the selection ends there.
    pub(crate) fn drag_to(&mut self, spot: Spot) {
        if self.head != Some(spot) {
            self.head = Some(spot);
            self.gather = None;
        }
    }

    /// A double click on character `i` of page `page`: its word selected (a word broken by a
    /// hyphen at the end of a line whole, a character PDFium gave as two whole).
    pub(crate) fn word(&mut self, page: u32, text: &PageText, i: usize) {
        let range = text.word_at(i);
        self.clear();
        self.anchor = Some(Spot { page, at: range.start as u32 });
        self.head = Some(Spot { page, at: past_halves(text, range.end) as u32 });
    }

    /// Ctrl+A on a document of `pages` pages: all its text, gathered from the engine a block at a
    /// time (the first request to send), unless its author is known to forbid copying it (`copy`).
    pub(crate) fn all(&mut self, pages: u32, copy: Option<bool>) -> Option<TextAsk> {
        self.clear();
        let (from, to) = (Spot { page: 0, at: 0 }, Spot { page: pages.saturating_sub(1), at: u32::MAX });
        (self.anchor, self.head) = (Some(from), Some(to));
        (copy != Some(false) || self.copy_anyway).then(|| self.gather(from, to, false))
    }

    fn gather(&mut self, from: Spot, to: Spot, then_copy: bool) -> TextAsk {
        let asked = text_block((from.page, from.at), to);
        self.gather = Some(Gather { from, to, started: Instant::now(), asked: asked.clone(), pages: Vec::new(), bytes: 0, done: false, cut: false, then_copy, busy: false, copy: true });
        asked
    }

    /// The block of text the gathering waits for, if any: the only `TextAsk::Text` to keep in the
    /// queue (`Texts::drop_text`).
    pub(crate) fn asked(&self) -> Option<&TextAsk> {
        self.gather.as_ref().filter(|g| !g.done).map(|g| &g.asked)
    }

    /// Ctrl+C (or Copy the text) with text selected: copied at once when it is on one page whose
    /// characters are here, otherwise gathered from the engine (the request to send) and copied
    /// once all there; refused when the author forbids copying (choice 10).
    pub(crate) fn copy(&mut self, texts: &Texts) -> Option<TextAsk> {
        let (from, to) = self.bounds()?;
        if texts.copy == Some(false) && !self.copy_anyway {
            self.told.push(Tell::Denied);
            return None;
        }
        if from.page == to.page
            && let Some(page) = texts.pages.get(&from.page)
        {
            let text = page.text(from.at as usize..to.at as usize);
            if !text.is_empty() {
                self.told.push(Tell::Copied(text));
            }
            return None;
        }
        let done = self.gather.as_mut().filter(|g| (g.from, g.to) == (from, to)).map(|g| {
            g.then_copy = true;
            g.done
        });
        match done {
            Some(true) => self.finish(),
            Some(false) => self.told.push(Tell::Busy(to.page - from.page + 1)),
            None => return Some(self.gather(from, to, true)),
        }
        None
    }

    /// The engine's answer to `ask`: a block of the text being gathered taken, and the next block
    /// to ask, if any. An error, an engine without text, or a block of no pages end the gathering
    /// (the same block is never asked again); so does `MAX_GATHERED`, the pages past it without
    /// text.
    pub(crate) fn got(&mut self, ask: &TextAsk, answer: &Result<TextAnswer, String>) -> Option<TextAsk> {
        let most = self.most_gathered.unwrap_or(MAX_GATHERED);
        let g = self.gather.as_mut().filter(|g| !g.done && g.asked == *ask)?;
        let block = match answer {
            Ok(TextAnswer::Text(Some(block))) => block,
            Ok(a) if a.old_engine() => {
                self.told.push(Tell::OldEngine);
                self.clear();
                return None;
            }
            _ => {
                if g.then_copy {
                    self.told.push(Tell::NotCopied);
                }
                self.gather = None;
                return None;
            }
        };
        g.copy &= block.copy;
        let mut full = false;
        for (page, text) in &block.pages {
            full = g.bytes.saturating_add(text.len()) > most;
            if full {
                break;
            }
            g.bytes += text.len();
            g.pages.push((*page, text.clone()));
        }
        let pages = g.to.page - g.from.page + 1;
        match block.pages.last() {
            Some((last, _)) if *last < g.to.page && !full => {
                g.asked = text_block((last + 1, 0), g.to);
                g.busy |= g.started.elapsed() >= NOTE_AFTER;
                let (next, busy) = (g.asked.clone(), g.busy);
                // Said again at every block, so the note stays while the gathering lasts.
                if busy {
                    self.told.push(Tell::Busy(pages));
                }
                Some(next)
            }
            _ => {
                (g.done, g.cut) = (true, full);
                if g.busy {
                    self.told.push(Tell::Gathered(pages));
                }
                self.finish();
                None
            }
        }
    }

    /// The gathering ended: copied if Ctrl+C asked for it; a document without any text said so.
    fn finish(&mut self) {
        let anyway = self.copy_anyway;
        let Some(g) = self.gather.as_mut().filter(|g| g.done) else { return };
        let text: Vec<&str> = g.pages.iter().map(|(_, t)| t.as_str()).filter(|t| !t.trim().is_empty()).collect();
        let tell = match (text.is_empty(), std::mem::take(&mut g.then_copy), g.copy || anyway) {
            (true, ..) => Tell::NoText,
            (false, false, _) => return,
            (false, true, true) => match g.pages.last().filter(|_| g.cut) {
                Some((last, _)) => Tell::CopiedTo(text.join("\n"), last + 1),
                None => Tell::Copied(text.join("\n")),
            },
            (false, true, false) => Tell::Denied,
        };
        if tell == Tell::NoText {
            self.clear();
        }
        self.told.push(tell);
    }

    /// The text of several pages is being gathered.
    pub(crate) fn gathering(&self) -> bool {
        self.gather.as_ref().is_some_and(|g| !g.done)
    }

    /// Something to say (`Tell`), for the interface; taken once.
    pub(crate) fn told(&mut self) -> Vec<Tell> {
        std::mem::take(&mut self.told)
    }

    pub(crate) fn tell(&mut self, tell: Tell) {
        self.told.push(tell);
    }
}

/// The block of text from `from` (page and character) towards `to`: at most `BLOCK` pages.
fn text_block(from: (u32, u32), to: Spot) -> TextAsk {
    let end = from.0.saturating_add(BLOCK - 1);
    let to = if end < to.page { (end, u32::MAX) } else { (to.page, to.at) };
    TextAsk::Text { from, to }
}

/// `at`, past the second halves of a character PDFium gave as two (`CONTINUED`): a place never
/// falls between the two.
fn past_halves(text: &PageText, mut at: usize) -> usize {
    while text.chars.get(at).is_some_and(|c| c.flags & CONTINUED != 0) {
        at += 1;
    }
    at
}

/// The character under `point` (in points of the page), or one near it on the same line (the gap
/// between two words, PDFium's spaces having no box): the pointer is over the text there.
pub(crate) fn near_text(text: &PageText, point: [f32; 2]) -> Option<usize> {
    if let Some(i) = text.char_at(point) {
        return Some(i);
    }
    let i = text.nearest(point)?;
    let r = text.chars[i].rect;
    let [x, y] = point;
    let dx = (r[0] - x).max(x - r[2]).max(0.0);
    (y >= r[1] && y < r[3] && dx <= 0.6 * (r[3] - r[1])).then_some(i)
}

/// The place in the text nearest to `point` (in points of the page): before the nearest character,
/// or after it when the point is past its middle (from left to right).
pub(crate) fn caret(text: &PageText, point: [f32; 2]) -> Option<u32> {
    let i = text.nearest(point)?;
    let r = text.chars[i].rect;
    let at = if point[0] > (r[0] + r[2]) / 2.0 { i + 1 } else { i };
    Some(past_halves(text, at) as u32)
}

/// The pages on screen, each with where it is drawn (`[left, top, right, bottom]`).
pub(crate) type OnScreen = [(u32, [f32; 4])];

/// The page drawn under `point` of the screen, with where it is drawn.
pub(crate) fn page_at(on_screen: &OnScreen, [x, y]: [f32; 2]) -> Option<(u32, [f32; 4])> {
    on_screen.iter().copied().find(|(_, r)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
}

/// The page under `point`, or else the one nearest to it up or down (a drag in the gap between two
/// pages, or past the view).
fn page_toward(on_screen: &OnScreen, point: [f32; 2]) -> Option<(u32, [f32; 4])> {
    let y = point[1];
    page_at(on_screen, point).or_else(|| on_screen.iter().copied().min_by(|a, b| away(a.1, y).total_cmp(&away(b.1, y))))
}

fn away(r: [f32; 4], y: f32) -> f32 {
    (r[1] - y).max(y - r[3]).max(0.0)
}

/// The text of the pages read, by page (`Texts::pages`).
pub(crate) type Pages = HashMap<u32, Arc<PageText>>;

/// The character of the text under `point` of the screen (or near it on its line): the page and
/// the character, for a double click.
pub(crate) fn word_spot(on_screen: &OnScreen, pages: &Pages, point: [f32; 2]) -> Option<(u32, usize)> {
    let (page, rect) = page_at(on_screen, point)?;
    let text = pages.get(&page)?;
    near_text(text, to_page(point, rect, text.size)).map(|i| (page, i))
}

/// Where a drag pressed at `point` of the screen starts, when it is over the text.
pub(crate) fn press_spot(on_screen: &OnScreen, pages: &Pages, point: [f32; 2]) -> Option<Spot> {
    let (page, rect) = page_at(on_screen, point)?;
    let text = pages.get(&page)?;
    let p = to_page(point, rect, text.size);
    near_text(text, p)?;
    caret(text, p).map(|at| Spot { page, at })
}

/// Where a drag at `point` of the screen takes the end of the selection: the place nearest to it
/// on the page under it or nearest to it, when that page's text is here.
pub(crate) fn drag_spot(on_screen: &OnScreen, pages: &Pages, point: [f32; 2]) -> Option<Spot> {
    let (page, rect) = page_toward(on_screen, point)?;
    let text = pages.get(&page)?;
    caret(text, to_page(point, rect, text.size)).map(|at| Spot { page, at })
}

/// The document of `pages` pages has no text to select, for certain: an engine without text, or
/// every one of its pages read and without characters (a scan without OCR, a file only the backup
/// engine opens). Not for a first page without text alone, as the cover of a book (7/12).
pub(crate) fn without_text(texts: &Texts, pages: u32) -> bool {
    texts.old_engine || (texts.pages.len() >= pages as usize && texts.pages.values().all(|p| p.is_empty()))
}

#[cfg(test)]
#[path = "pdf_select_tests.rs"]
mod tests;
