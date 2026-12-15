//! The text of a PDF's pages (PDF22, #425), without the interface: what the PDF engine 1.2 says of
//! it (`chars`, `text`, `find`, written in `pdf-engine/src/protocol.rs`), the requests the viewer
//! has for it one at a time (`Texts`), and the logic of selecting and copying: the character under
//! a point of a page, the word around a character, the text of a selection (a word broken by a
//! hyphen at the end of a line whole, as the engine's `text`) and its boxes, one for each line.
//! The interface is in `pdf_select_view.rs` (selecting, copying) and `pdf_find_view.rs` (Ctrl+F).
//!
//! Places on a page are in PDF points in the page as the engine draws it: turned by /Rotate, the
//! origin at its top left corner, y downwards (`PageText::size` is the page's size so). On the
//! screen a page drawn in the rectangle `[left, top, right, bottom]` is that size scaled
//! (`to_screen`, `to_page`).
#![allow(dead_code, reason = "used by selecting and finding in the viewer, still to come (#425)")]

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::sync::Arc;

/// Flags of a character (the engine's `chars`): added by PDFium, a space between words or the
/// `\r\n` at the end of a line.
pub(crate) const GENERATED: u8 = 1;
/// The hyphen at the end of a line that breaks a word: PDFium joins the two lines.
pub(crate) const HYPHEN: u8 = 2;
/// The second half of a character PDFium gave as two (UTF-16, on Windows): in the one before.
pub(crate) const CONTINUED: u8 = 4;
/// The flags of `find` (`find_flags`) for Piero's choices 8 and 9 of 7/12: case and accents
/// ignored, a word broken at the end of a line found whole.
pub(crate) const FIND_FLAGS: u32 = 1 | 2 | 4;
/// The longest query the engine takes, in bytes of UTF-8 (`MAX_QUERY` of the engine).
pub(crate) const MAX_QUERY: usize = 1024;

/// A character of a page: its code, flags and box (left, top, right, bottom) in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextChar {
    pub(crate) code: u32,
    pub(crate) flags: u8,
    pub(crate) rect: [f32; 4],
}

impl TextChar {
    fn is(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    fn char(&self) -> char {
        char::from_u32(self.code).unwrap_or('\u{FFFD}')
    }

    /// Part of a word: a letter or a digit, an apostrophe inside it, its accent, the hyphen that
    /// breaks it at the end of a line.
    pub(crate) fn in_word(&self) -> bool {
        let c = self.char();
        self.is(HYPHEN) || self.is(CONTINUED) || c.is_alphanumeric() || matches!(c, '\'' | '’' | '_') || is_mark(c)
    }

    /// Something that is drawn: not a generated character (its box is empty).
    fn drawn(&self) -> bool {
        !self.is(GENERATED) && self.rect[2] > self.rect[0] && self.rect[3] > self.rect[1]
    }
}

/// A combining mark (an accent written apart, and the like).
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F | 0x3099 | 0x309A)
}

/// The text of a page with the box of each character (the engine's `chars`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PageText {
    /// The owner of the file lets its text be copied (choice 10: copying off when not).
    pub(crate) copy: bool,
    /// The page's size in points, as drawn.
    pub(crate) size: [f32; 2],
    pub(crate) chars: Vec<TextChar>,
}

impl PageText {
    /// A page with no text: a scan without OCR, or a file only the backup engine (hayro) opens.
    pub(crate) fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// The character whose box holds `point` (in points), if any.
    pub(crate) fn char_at(&self, [x, y]: [f32; 2]) -> Option<usize> {
        self.chars.iter().position(|c| c.drawn() && x >= c.rect[0] && x < c.rect[2] && y >= c.rect[1] && y < c.rect[3])
    }

    /// The character nearest to `point`, for a selection dragged past the end of a line or into
    /// the margin: the one at the point, or else the closest box. None on a page without text.
    pub(crate) fn nearest(&self, [x, y]: [f32; 2]) -> Option<usize> {
        self.char_at([x, y]).or_else(|| {
            let dist = |c: &TextChar| {
                let dx = (c.rect[0] - x).max(x - c.rect[2]).max(0.0);
                let dy = (c.rect[1] - y).max(y - c.rect[3]).max(0.0);
                // A line above or below is further than the same line far to the side.
                dx + dy * 4.0
            };
            self.chars.iter().enumerate().filter(|(_, c)| c.drawn()).min_by(|a, b| dist(a.1).total_cmp(&dist(b.1))).map(|(i, _)| i)
        })
    }

    /// The word around character `i` (a double click): its letters, the hyphen that breaks it at
    /// the end of a line and the rest on the next one; a character that is not in a word alone.
    pub(crate) fn word_at(&self, i: usize) -> Range<usize> {
        let Some(c) = self.chars.get(i) else { return i..i };
        if !c.in_word() {
            return i..i + 1;
        }
        let start = self.chars[..i].iter().rposition(|c| !c.in_word()).map_or(0, |p| p + 1);
        let end = self.chars[i..].iter().position(|c| !c.in_word()).map_or(self.chars.len(), |p| i + p);
        start..end
    }

    /// The text to copy of the characters `range` (`text`).
    pub(crate) fn text(&self, range: Range<usize>) -> String {
        text(&self.chars, range)
    }

    /// The boxes of the characters `range` to highlight, one for each line (or each run of a line
    /// the text jumps out of): those drawn, each joined to the one before when it is next to it on
    /// its line, until a line ends. Boxes wholly off the page are left out: PDFium gives some
    /// characters a box far from where they are drawn (Arabic, a CJK character in `chrome-print`,
    /// 7/12), which joined to the others made a column over half the page.
    pub(crate) fn boxes(&self, range: Range<usize>) -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        let mut last: Option<[f32; 4]> = None;
        for c in self.chars.get(range).unwrap_or_default() {
            if c.is(GENERATED) && matches!(c.code, 10 | 13) {
                last = None;
                continue;
            }
            if !c.drawn() || !self.on_page(&c.rect) {
                continue;
            }
            match (out.last_mut(), last) {
                (Some(b), Some(prev)) if next_to(&prev, &c.rect) => *b = union(b, &c.rect),
                _ => out.push(c.rect),
            }
            last = (!c.is(HYPHEN)).then_some(c.rect);
        }
        out
    }

    /// Some of the box `r` is on the page (`on_page`).
    fn on_page(&self, r: &[f32; 4]) -> bool {
        on_page(r, self.size)
    }
}

/// Some of the box `r` is on a page of `size` points (a page of unknown size: always): PDFium gives
/// some characters a box far from where they are drawn (selecting, and the results of `find`).
pub(crate) fn on_page(r: &[f32; 4], [w, h]: [f32; 2]) -> bool {
    w <= 0.0 || h <= 0.0 || (r[2] > 0.0 && r[0] < w && r[3] > 0.0 && r[1] < h)
}

/// The box `r` follows `prev` on its line, whichever way the line runs: they overlap across the
/// line by half the smaller of the two, and along it they are at most two of its heights apart
/// (a space between two words; PDFium's spaces have no box).
fn next_to(prev: &[f32; 4], r: &[f32; 4]) -> bool {
    let line = |lo: usize, hi: usize| {
        let across = |a: usize, b: usize| prev[b].min(r[b]) - prev[a].max(r[a]) > 0.5 * (r[b] - r[a]).min(prev[b] - prev[a]);
        let along = (r[lo] - prev[hi]).max(prev[lo] - r[hi]).max(0.0);
        let (a, b) = if lo == 0 { (1, 3) } else { (0, 2) };
        across(a, b) && along <= 2.0 * (r[b] - r[a]).max(prev[b] - prev[a])
    };
    line(0, 2) || line(1, 3)
}

fn union(a: &[f32; 4], b: &[f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// The text to copy of `chars[range]` (clamped), by the engine's rules (`fold::text` of
/// `pdf-engine`, which `text` uses: the two must say the same): PDFium's line ends as `\n`; a word
/// broken by a hyphen at the end of a line whole, without the hyphen; soft hyphens and control
/// characters out, tabs kept.
pub(crate) fn text(chars: &[TextChar], range: Range<usize>) -> String {
    let to = range.end.min(chars.len());
    let mut out = String::new();
    let mut i = range.start.min(to);
    while i < to {
        let c = chars[i];
        i += 1;
        if c.is(CONTINUED) {
            continue;
        }
        if c.is(HYPHEN) {
            while i < to && chars[i].is(GENERATED) && matches!(chars[i].code, 10 | 13) {
                i += 1;
            }
            continue;
        }
        match c.char() {
            '\r' if i < to && chars[i].code == 10 => {}
            '\r' | '\n' => out.push('\n'),
            '\t' => out.push('\t'),
            '\u{AD}' | '\u{FFFE}' | '\u{FFFF}' => {}
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    out
}

/// A point of the screen to points of a page drawn in `rect` (`[left, top, right, bottom]`), of
/// `size` points.
pub(crate) fn to_page([x, y]: [f32; 2], rect: [f32; 4], size: [f32; 2]) -> [f32; 2] {
    let (sx, sy) = scale(rect, size);
    [(x - rect[0]) / sx, (y - rect[1]) / sy]
}

/// A box of a page of `size` points drawn in `rect`, on the screen.
pub(crate) fn to_screen(b: [f32; 4], rect: [f32; 4], size: [f32; 2]) -> [f32; 4] {
    let (sx, sy) = scale(rect, size);
    [rect[0] + b[0] * sx, rect[1] + b[1] * sy, rect[0] + b[2] * sx, rect[1] + b[3] * sy]
}

fn scale(rect: [f32; 4], [w, h]: [f32; 2]) -> (f32, f32) {
    let s = |len: f32, pts: f32| if pts > 0.0 { len / pts } else { 1.0 };
    (s(rect[2] - rect[0], w), s(rect[3] - rect[1], h))
}

/// The text of pages, from the engine's `text`: each page's, from the first asked; fewer pages
/// than asked when the engine stopped (ask again from the next).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TextBlock {
    pub(crate) copy: bool,
    pub(crate) pages: Vec<(u32, String)>,
}

/// A match of `find`: its characters (as `chars` numbers them) and its boxes, one for each line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hit {
    pub(crate) first: u32,
    pub(crate) count: u32,
    pub(crate) boxes: Vec<[f32; 4]>,
}

/// A page looked through by `find`: `chars` 0, a page without text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FoundPage {
    pub(crate) page: u32,
    pub(crate) chars: u32,
    pub(crate) hits: Vec<Hit>,
}

/// The pages looked through by a `find` (fewer than asked when the engine stopped: ask again from
/// the page after the last) and the pages of the document.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FoundBlock {
    pub(crate) pages: Vec<FoundPage>,
    pub(crate) total: u32,
}

/// The query as the engine takes it: at most `MAX_QUERY` bytes, cut at a character.
pub(crate) fn query(q: &str) -> &str {
    let mut end = q.len().min(MAX_QUERY);
    while !q.is_char_boundary(end) {
        end -= 1;
    }
    &q[..end]
}

/// A request about the text, as the viewer asks it of the engine (through the loader). Its `{:?}`,
/// in the log when the engine does not answer, says how long the query of `Find` is, not what it
/// is (S.3, audit 15/12: no letters typed in a field in the log, #350).
#[derive(Clone, PartialEq)]
pub(crate) enum TextAsk {
    /// The characters of a page with their boxes.
    Chars(u32),
    /// The text from character `from.1` of page `from.0` to `to.1` (not included) of page `to.0`.
    Text { from: (u32, u32), to: (u32, u32) },
    /// `query` in `count` pages from `first`, with `FIND_FLAGS`.
    Find { first: u32, count: u32, query: String },
}

impl std::fmt::Debug for TextAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TextAsk::Chars(page) => f.debug_tuple("Chars").field(page).finish(),
            TextAsk::Text { from, to } => f.debug_struct("Text").field("from", from).field("to", to).finish(),
            TextAsk::Find { first, count, query } => {
                f.debug_struct("Find").field("first", first).field("count", count).field("query", &format_args!("{} bytes", query.len())).finish()
            }
        }
    }
}

/// What the engine answered (`Got::Text`); `None` inside: an engine before 1.2, without text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TextAnswer {
    Chars(Option<PageText>),
    Text(Option<TextBlock>),
    Found(Option<FoundBlock>),
}

impl TextAnswer {
    /// The engine does not know the request: an engine before 1.2.
    pub(crate) fn old_engine(&self) -> bool {
        matches!(self, TextAnswer::Chars(None) | TextAnswer::Text(None) | TextAnswer::Found(None))
    }
}

/// The most pages whose characters are kept for a PDF: those on screen and around them.
const KEPT_PAGES: usize = 24;
/// The most characters kept for a PDF, all its pages together, those on screen too: 24 bytes
/// each, about 96 MB (and the page arriving, at most `pdf_engine::text::MAX_CHARS`). Real PDFs are
/// far below it: 24 pages in a row of the collection's densest PDF (a budget of 1 224 pages) have
/// at most about 360 000, 24 pages as dense as its densest page (65 213, a topographic map) 1.6
/// million.
const KEPT_CHARS: usize = 4_000_000;

/// What the viewer keeps of the text of an open PDF (in `pdf_view::Open`) and the requests about
/// it waiting for the engine, one at a time (a request asked cannot be taken back; the engine
/// answers one at a time, the pages' pictures in between).
#[derive(Default)]
pub(crate) struct Texts {
    /// The characters of the pages read, by page.
    pub(crate) pages: HashMap<u32, Arc<PageText>>,
    /// Pages whose characters the engine could not give: not asked again while they stay on
    /// screen; once gone from it, asked again when they come back (PV.4, audit 8/12: such a page
    /// could not be selected any more).
    pub(crate) failed: HashSet<u32>,
    /// Pages on screen let go for `KEPT_CHARS` (`keep_within`) while the screen showed the pages
    /// `let_go_on`: not asked again while it shows the same pages, which would let them go again;
    /// asked again once it shows others (Z8.1, audit 8/12: a page zoomed in on alone stayed
    /// without text until the PDF was opened again).
    pub(crate) let_go: HashSet<u32>,
    pub(crate) let_go_on: Vec<u32>,
    /// Waiting their turn.
    pub(crate) queue: VecDeque<TextAsk>,
    /// Asked of the engine, not answered yet.
    pub(crate) asking: Option<TextAsk>,
    /// The engine is older than 1.2: no text, nothing more asked.
    pub(crate) old_engine: bool,
    /// The file lets its text be copied, once the engine has said it.
    pub(crate) copy: Option<bool>,
    /// `KEPT_CHARS` when `None`; smaller in the tests.
    pub(crate) kept_chars: Option<usize>,
}

impl Texts {
    /// `Texts::default()` keeping at most `chars` characters together.
    #[cfg(test)]
    pub(crate) fn keeping(chars: usize) -> Self {
        Texts { kept_chars: Some(chars), ..Texts::default() }
    }

    /// `ask` in the queue, once.
    pub(crate) fn ask(&mut self, ask: TextAsk) {
        if !self.old_engine && self.asking.as_ref() != Some(&ask) && !self.queue.contains(&ask) {
            self.queue.push_back(ask);
        }
    }

    /// The characters of `pages` (those on screen) not read nor asked: in the queue, ahead of
    /// the rest. A page that failed and left the screen is tried again when it comes back; one let
    /// go for the ceiling, once the screen shows other pages.
    pub(crate) fn want_chars(&mut self, pages: &[u32]) {
        self.failed.retain(|p| pages.contains(p));
        if self.let_go_on != pages {
            self.let_go.clear();
        }
        for &p in pages.iter().rev() {
            let ask = TextAsk::Chars(p);
            if self.old_engine || self.pages.contains_key(&p) || self.failed.contains(&p) || self.let_go.contains(&p) || self.asking.as_ref() == Some(&ask) || self.queue.contains(&ask) {
                continue;
            }
            self.queue.push_front(ask);
        }
    }

    /// The text of a gathering that is no more (the selection taken away or changed, PV.3) out of
    /// the queue: of the `TextAsk::Text`, only `wanted` stays, the block the gathering waits for.
    pub(crate) fn drop_text(&mut self, wanted: Option<&TextAsk>) {
        self.queue.retain(|a| !matches!(a, TextAsk::Text { .. }) || Some(a) == wanted);
    }

    /// The next request to send, when none is being answered.
    pub(crate) fn next(&mut self) -> Option<TextAsk> {
        if self.asking.is_some() || self.old_engine {
            return None;
        }
        self.asking = self.queue.pop_front();
        self.asking.clone()
    }

    /// `answer` to `ask` arrived: kept (the characters of a page; past `KEPT_PAGES` those of the
    /// pages furthest from `shown`, the pages on screen, which stay; past `KEPT_CHARS` also those on
    /// screen, `keep_within`), and handed back for the one who asked. An older engine stops all.
    pub(crate) fn arrived(&mut self, ask: &TextAsk, answer: &TextAnswer, shown: &[u32]) {
        if self.asking.as_ref() == Some(ask) {
            self.asking = None;
        }
        if answer.old_engine() {
            self.old_engine = true;
            self.queue.clear();
            return;
        }
        match (ask, answer) {
            (TextAsk::Chars(page), TextAnswer::Chars(Some(t))) => {
                self.copy = Some(t.copy);
                self.pages.insert(*page, Arc::new(t.clone()));
                let near = shown.first().copied().unwrap_or(*page);
                while self.pages.len() > KEPT_PAGES {
                    let Some(far) = self.pages.keys().copied().filter(|p| !shown.contains(p)).max_by_key(|p| p.abs_diff(near)) else { break };
                    self.pages.remove(&far);
                }
                self.keep_within(near, shown);
            }
            (_, TextAnswer::Text(Some(t))) => self.copy = Some(t.copy),
            _ => {}
        }
    }

    /// At most `KEPT_CHARS` characters kept: the pages furthest from `near` go, those off the
    /// screen first. A page on screen let go is not asked again while the screen shows the same
    /// pages (`let_go`), or it would be asked at every pass: no real PDF gets here.
    fn keep_within(&mut self, near: u32, shown: &[u32]) {
        let most = self.kept_chars.unwrap_or(KEPT_CHARS);
        let mut held: usize = self.pages.values().map(|p| p.chars.len()).sum();
        while held > most {
            let far = |on: bool| self.pages.keys().copied().filter(|p| shown.contains(p) == on).max_by_key(|p| p.abs_diff(near));
            let Some(page) = far(false).or_else(|| far(true)) else { break };
            if shown.contains(&page) {
                if self.let_go_on != shown {
                    (self.let_go, self.let_go_on) = (HashSet::new(), shown.to_vec());
                }
                self.let_go.insert(page);
            }
            held -= self.pages.remove(&page).map_or(0, |p| p.chars.len());
        }
    }

    /// An error instead of the answer to `ask`: not asked again by itself.
    pub(crate) fn not_answered(&mut self, ask: &TextAsk) {
        if self.asking.as_ref() == Some(ask) {
            self.asking = None;
        }
        if let TextAsk::Chars(page) = ask {
            self.failed.insert(*page);
        }
    }
}

#[cfg(test)]
#[path = "pdf_text_tests.rs"]
mod tests;
