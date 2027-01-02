//! Ctrl+F in a PDF (PDF22, #425), without the interface: the search under way, its results and the
//! one shown. The interface is in `pdf_find_view.rs`, the engine's answers in `pdf_text.rs`
//! (`FoundBlock`, asked as `TextAsk::Find`, with `FIND_FLAGS`: case and accents ignored, a word
//! broken at the end of a line found whole, Piero's choices 8 and 9 of 7/12).
//!
//! The search goes through the document a block of pages at a time (`BLOCK`; the engine stops
//! sooner after about 2 s or 10,000 results, and the next block starts after the last page it
//! looked through), from the page shown when the query was typed to the end, then from the first
//! page back to it: the first result shown is the first from where the reader is. The results are
//! kept in the order of the document, the count grows as the blocks come.

use std::cell::Cell;

use crate::pdf_text::{Hit, TextAnswer, TextAsk};

/// Pages asked of the engine at a time: a block of text read for the first time takes about
/// 0.2 s (the study of 7/12, `us-budget-1224p`), so the pages waiting to be drawn are not held up
/// for long; the engine stops sooner by itself.
pub(crate) const BLOCK: u32 = 40;

/// The most results kept for a search, the whole document together (P.1, audit 15/12): about 70
/// bytes each, about 70 MB. The engine stops at 10,000 on a page, but a PDF made on purpose (the
/// same page of one letter thousands of times, small on the disk) would fill the memory with them.
/// Real PDFs are far below it: the most found in the collection is about 574,000 (8/12).
const MAX_FOUND: usize = 1_000_000;
/// Rows of the list whose sentences are read past those in sight: several screens of them, ready
/// before the list is scrolled there. All of them were read and kept (R23.2), the whole document for
/// a word that is on every page.
const AHEAD: usize = 300;

/// What the box says next to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Said {
    /// Nothing typed.
    Nothing,
    /// No result yet, page `page` (from 1) of `pages` being looked through.
    Searching { page: u32, pages: u32 },
    /// Result `n` (from 1) of the `total` found so far; `searching`: more may come.
    Count { n: usize, total: usize, searching: bool },
    /// The whole document looked through, nothing found.
    NoResults,
    /// The engine did not answer a block (an error, a page past its time, the engine gone): the
    /// search stopped there, with `total` results found before it, `n` the one shown (PV.2,
    /// audit 8/12; it said "No results", or the count as if done).
    Stopped { n: usize, total: usize },
    /// More results than the search keeps (`MAX_FOUND`, P.1 audit 15/12): it stopped there, with
    /// the `total` found before, `n` the one shown.
    TooMany { n: usize, total: usize },
    /// The document has no text (`pdf-no-text`): no page with characters.
    NoText,
    /// The engine cannot read the text (`pdf-text-old-engine`): before 1.2, or without PDFium
    /// (PM.1, audit 8/12).
    OldEngine,
}

/// The search in the PDF open in the viewer (`pdf_view::State::find`).
#[derive(Default)]
pub(crate) struct Find {
    /// The box is open, on the PDF at `path`.
    pub(crate) open: bool,
    pub(crate) path: String,
    /// The pages of that PDF.
    pages: u32,
    /// What is typed in the box.
    pub(crate) query: String,
    /// The search of what is typed, under way or done.
    search: Option<Search>,
    /// The PDF has no text: a search found no page with characters.
    no_text: bool,
    /// The engine cannot read the text: before 1.2, or without PDFium.
    old_engine: bool,
    /// The box takes the keyboard in the next pass (Ctrl+F, Enter, its arrows), with all its text
    /// selected (`select`, Ctrl+F).
    pub(crate) focus: bool,
    pub(crate) select: bool,
    /// Esc closed the box, or left the field of the page in the status bar (`pdf_page`), and has
    /// not been let go: its repeats are not the viewer's (they would close it,
    /// `window_close::on_esc`).
    pub(crate) esc_held: bool,
    /// The pieces of sentence of the results, for their list (PDF37).
    pub(crate) list: crate::pdf_find_list::Snippets,
    /// `MAX_FOUND` when `None`; smaller in the tests.
    pub(crate) most: Option<usize>,
}

/// One search: of `query` (as the engine takes it, `pdf_text::query`), from page `start`.
#[derive(Debug)]
struct Search {
    query: String,
    start: u32,
    /// The next page to look through.
    next: u32,
    /// Past the last page: from the first page back to `start`.
    wrapped: bool,
    done: bool,
    /// A page with characters looked through.
    text: bool,
    /// The engine could not answer: the search stopped there.
    failed: bool,
    /// More results than `MAX_FOUND`: the search stopped there, with the first ones kept.
    full: bool,
    /// The results, in the order of the document, each with its page.
    hits: Vec<(u32, Hit)>,
    /// The result shown, an index in `hits`.
    current: Option<usize>,
    /// The result shown changed: to bring into view (`take_show`).
    show: bool,
    /// The result shown changed by Enter, the box's arrows or the first result found: its row
    /// brought into the list's sight (`take_follow`, PDF37).
    follow: bool,
    /// The rows of the list found ready so far (`list_ready`), never fewer: a result comes only
    /// after them.
    ready: Cell<usize>,
}

impl Search {
    fn new(query: &str, start: u32) -> Self {
        Search { query: query.to_string(), start, next: start, wrapped: false, done: false, text: false, failed: false, full: false, hits: Vec::new(), current: None, show: false, follow: false, ready: Cell::new(0) }
    }

    /// Where this round of pages ends: the last page, or back at `start`.
    fn end(&self, pages: u32) -> u32 {
        if self.wrapped { self.start } else { pages }
    }

    /// After a block: past the last page, round to the first; back at the start, done.
    fn turn(&mut self, pages: u32) {
        if self.next >= self.end(pages) {
            if self.wrapped || self.start == 0 {
                self.done = true;
            } else {
                (self.wrapped, self.next) = (true, 0);
            }
        }
    }

    /// The results of a block of pages from `first`, in their place in the document; the one
    /// shown stays the same, or is the first from `start` once there is one.
    fn add(&mut self, first: u32, hits: Vec<(u32, Hit)>) {
        if hits.is_empty() {
            return;
        }
        let at = self.hits.partition_point(|(p, _)| *p < first);
        let added = hits.len();
        self.hits.splice(at..at, hits);
        match &mut self.current {
            Some(c) if *c >= at => *c += added,
            Some(_) => {}
            None => {
                let from = self.hits.partition_point(|(p, _)| *p < self.start);
                self.current = Some(if from < self.hits.len() { from } else { 0 });
                (self.show, self.follow) = (true, true);
            }
        }
    }
}

impl Find {
    /// Ctrl+F on the PDF at `path`, of `pages` pages: the box open with its text selected; on
    /// another PDF than the last, a new search.
    pub(crate) fn open_on(&mut self, path: &str, pages: u32) {
        if self.path != path {
            (self.path, self.search, self.no_text, self.old_engine) = (path.to_string(), None, false, false);
            self.list = Default::default();
        }
        self.pages = pages.max(1);
        (self.open, self.focus, self.select) = (true, true, true);
    }

    /// The PDF at `path`, of `pages` pages, read again (D4, 16/12: opened again, or F5): it may
    /// have changed, so what was found in it goes, and what was typed is looked for again from the
    /// page it was looked for from.
    pub(crate) fn read_again(&mut self, path: &str, pages: u32) {
        if self.path != path {
            return;
        }
        (self.pages, self.no_text, self.old_engine) = (pages.max(1), false, false);
        self.search = self.search.take().map(|s| Search::new(&s.query, s.start.min(self.pages - 1)));
        self.list = Default::default();
    }

    /// Esc or its ✕: the box closed, the results no longer painted. What was typed and found stays
    /// for Ctrl+F on the same PDF, looked for again if it is read again (`read_again`).
    pub(crate) fn close(&mut self) {
        (self.open, self.focus, self.select) = (false, false, false);
    }

    /// The box open on the PDF at `path`.
    pub(crate) fn open_at(&self, path: &str) -> bool {
        self.open && self.path == path
    }

    /// `query` typed, the page `shown` (from 0) on screen: a new search from there; nothing to
    /// look for in spaces alone.
    pub(crate) fn typed(&mut self, query: &str, shown: u32) {
        self.query = query.to_string();
        let q = crate::pdf_text::query(query);
        self.search = (!q.trim().is_empty()).then(|| Search::new(q, shown.min(self.pages.saturating_sub(1))));
        self.list = Default::default();
    }

    /// The engine of this PDF cannot read the text (before 1.2, or without PDFium): no text to look
    /// through.
    pub(crate) fn old_engine(&mut self) {
        self.old_engine = true;
        if let Some(s) = &mut self.search {
            s.done = true;
        }
    }

    /// The next block to ask of the engine, while the search is not done.
    pub(crate) fn ask(&self) -> Option<TextAsk> {
        let s = self.search.as_ref().filter(|s| !s.done && !self.no_text && !self.old_engine)?;
        let count = s.end(self.pages).saturating_sub(s.next).min(BLOCK);
        (count > 0).then(|| TextAsk::Find { first: s.next, count, query: s.query.clone() })
    }

    /// The engine's `answer` to `ask`: taken when it is the block the search waits for (not one of
    /// a query typed before, nor of another PDF); true then. A block of no pages, one with pages not
    /// asked, or an error stop the search; an engine before 1.2 has no text. The boxes wholly off
    /// their page (`size` of each, `pdf_text::on_page`) are left out: PDFium gives some characters
    /// a box far from where they are drawn (Arabic, CJK in `chrome-print.pdf`, 7/12).
    pub(crate) fn got(&mut self, ask: &TextAsk, answer: &Result<TextAnswer, String>, size: impl Fn(u32) -> Option<[f32; 2]>) -> bool {
        let TextAsk::Find { first, count, query } = ask else { return false };
        let Some(s) = self.search.as_mut().filter(|s| !s.done && s.query == *query && s.next == *first) else { return false };
        match answer {
            Ok(TextAnswer::Found(None)) => {
                self.old_engine = true;
                s.done = true;
            }
            Ok(TextAnswer::Found(Some(block))) => {
                // Only pages asked, in order (PV.9, audit 8/12): another would be counted twice
                // after the round, out of the order of the results, or past the largest number.
                let in_order = block.pages.windows(2).all(|w| w[0].page < w[1].page);
                let asked = block.pages.iter().all(|p| (*first..first.saturating_add(*count)).contains(&p.page));
                let Some(last) = block.pages.last().map(|p| p.page).filter(|_| in_order && asked) else {
                    log!("pdf: the search of {count} pages from {first}: no page asked looked through, or pages not asked");
                    (s.done, s.failed) = (true, true);
                    return true;
                };
                if block.total > 0 {
                    self.pages = block.total;
                }
                s.text |= block.pages.iter().any(|p| p.chars > 0);
                let seen = |page: u32, h: &Hit| {
                    let size = size(page).unwrap_or_default();
                    Hit { boxes: h.boxes.iter().copied().filter(|b| crate::pdf_text::on_page(b, size)).collect(), ..h.clone() }
                };
                // At most `MAX_FOUND` kept (P.1): past it the first of the block, the search stopped.
                let room = self.most.unwrap_or(MAX_FOUND).saturating_sub(s.hits.len());
                let hits: Vec<(u32, Hit)> = block.pages.iter().flat_map(|p| p.hits.iter().map(move |h| (p.page, h))).take(room.saturating_add(1)).map(|(p, h)| (p, seen(p, h))).collect();
                s.full = hits.len() > room;
                s.add(*first, hits.into_iter().take(room).collect());
                s.next = last + 1;
                s.turn(self.pages);
                if s.full {
                    log!("pdf: the search stopped at {} results", s.hits.len());
                    s.done = true;
                }
            }
            Ok(_) | Err(_) => {
                log!("pdf: the search of {count} pages from {first} not answered: {answer:?}");
                (s.done, s.failed) = (true, true);
            }
        }
        if s.done && !s.text && !s.failed && s.hits.is_empty() {
            self.no_text = true;
        }
        true
    }

    /// Enter (1) and Shift+Enter (-1), and the box's arrows: the next or the previous result, round
    /// from the last to the first.
    pub(crate) fn step(&mut self, by: i32) {
        let Some(s) = self.search.as_mut().filter(|s| !s.hits.is_empty()) else { return };
        let len = s.hits.len() as i64;
        let at = s.current.map_or(if by > 0 { -1 } else { 0 }, |c| c as i64);
        s.current = Some((at + i64::from(by)).rem_euclid(len) as usize);
        (s.show, s.follow) = (true, true);
    }

    /// A row of the list clicked (PDF37): result `i` the one shown, brought into view.
    pub(crate) fn choose(&mut self, i: usize) {
        if let Some(s) = self.search.as_mut().filter(|s| i < s.hits.len()) {
            (s.current, s.show) = (Some(i), true);
        }
    }

    /// The results found so far, in the order of the document, each with its page; and the one
    /// shown (PDF37).
    pub(crate) fn results(&self) -> (&[(u32, Hit)], Option<usize>) {
        self.search.as_ref().map_or((&[][..], None), |s| (&s.hits[..], s.current))
    }

    /// The characters of `page` came (`TextAsk::Chars`, asked by the list or by selecting): the
    /// pieces of sentence of its results (PDF37). None came: its rows stay without one.
    pub(crate) fn chars_got(&mut self, page: u32, answer: &Result<TextAnswer, String>) {
        match answer {
            Ok(TextAnswer::Chars(Some(t))) => self.chars_read(page, Some(t)),
            _ => self.chars_read(page, None),
        }
    }

    /// The characters `t` of `page` read, kept already or just come (none: they could not be): the
    /// pieces of sentence of its results (PDF37).
    pub(crate) fn chars_read(&mut self, page: u32, t: Option<&crate::pdf_text::PageText>) {
        let Find { search, list, .. } = self;
        let hits = search.as_ref().map_or(&[][..], |s| &s.hits[..]);
        let on_page = &hits[hits.partition_point(|(p, _)| *p < page)..hits.partition_point(|(p, _)| *p <= page)];
        match t {
            Some(t) => list.page_read(page, t, on_page.iter().map(|(_, h)| h)),
            None => list.failed(page),
        }
    }

    /// The rows whose sentences to ask for, with the rows `sight` in sight in the list: those, and as
    /// many after the last one ready, up to `AHEAD` past those in sight (R23.2), or past the row to
    /// bring into sight (`take_follow`): the rows come from the top, each with its sentence (P72).
    pub(crate) fn list_ask(&self, sight: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let follow = self.search.as_ref().filter(|s| s.follow).and_then(|s| s.current).map_or(0, |c| c + 1);
        let most = sight.end.max(follow) + AHEAD;
        sight.start..sight.end.max((self.list_ready() + sight.len().max(1)).min(most))
    }

    /// The pages to read for the pieces of sentence of the results `rows` (in sight in the list),
    /// each once in a search (PDF37); those ready have theirs.
    pub(crate) fn list_wanted(&mut self, rows: std::ops::Range<usize>) -> Vec<u32> {
        let from = rows.start.max(self.list_ready());
        let Find { search, list, .. } = self;
        let hits = search.as_ref().map_or(&[][..], |s| &s.hits[..]);
        let rows = hits.get(from.min(hits.len())..rows.end.min(hits.len())).unwrap_or_default();
        list.wanted(rows.iter().map(|(p, h)| (*p, h)))
    }

    /// How many rows of the list are shown (P72): from the top, each with its sentence (or on a
    /// page the engine could not read), and only on pages looked through from the first one, so
    /// that no result comes later above them; the rows shown never change nor move.
    pub(crate) fn list_ready(&self) -> usize {
        let Some(s) = &self.search else { return 0 };
        let settled = if s.done { u32::MAX } else if s.start == 0 || s.wrapped { s.next } else { 0 };
        let has = |p: u32, h: &Hit| self.list.get(p, h.first).is_some() || self.list.is_failed(p);
        // From those ready already: asked a few times in every frame, over all the results (N09.2).
        let before = s.ready.get();
        let more = s.hits[before..].iter().take_while(|(p, h)| *p < settled && has(*p, h)).count();
        s.ready.set(before + more);
        before + more
    }

    /// Rows still to come in the list: results without their sentence yet, or pages not looked
    /// through (the list's sign of waiting, P72).
    pub(crate) fn list_waiting(&self) -> bool {
        self.search.as_ref().is_some_and(|s| !s.done || self.list_ready() < s.hits.len())
    }

    /// The result shown changed by the keys or the box: its row to bring into the list's sight;
    /// once.
    /// Kept while its row is not in the list yet (P72, `list_ready`).
    pub(crate) fn take_follow(&mut self) -> Option<usize> {
        let ready = self.list_ready();
        let s = self.search.as_mut()?;
        let current = s.current.filter(|c| s.follow && *c < ready)?;
        s.follow = false;
        Some(current)
    }

    /// What the box says.
    pub(crate) fn said(&self) -> Said {
        if self.old_engine {
            return Said::OldEngine;
        }
        if self.no_text {
            return Said::NoText;
        }
        let Some(s) = &self.search else { return Said::Nothing };
        let (n, total) = (s.current.map_or(0, |c| c + 1), s.hits.len());
        if s.failed {
            return Said::Stopped { n, total };
        }
        if s.full {
            return Said::TooMany { n, total };
        }
        match (s.hits.len(), s.done) {
            (0, false) => Said::Searching { page: s.next + 1, pages: self.pages },
            (0, true) => Said::NoResults,
            (total, done) => Said::Count { n: s.current.map_or(0, |c| c + 1), total, searching: !done },
        }
    }

    /// The search is going through the pages.
    pub(crate) fn searching(&self) -> bool {
        self.search.as_ref().is_some_and(|s| !s.done) && !self.no_text && !self.old_engine
    }

    /// While the search goes through the pages: how much of the document it has looked through,
    /// from 0 to 1 (from the page it started at to the end, then from the first page back to it).
    pub(crate) fn progress(&self) -> Option<f32> {
        let s = self.search.as_ref().filter(|s| !s.done && !self.no_text && !self.old_engine)?;
        let looked = if s.wrapped { self.pages.saturating_sub(s.start) + s.next } else { s.next.saturating_sub(s.start) };
        Some((looked as f32 / self.pages.max(1) as f32).min(1.0))
    }

    /// The results on page `page`, each with whether it is the one shown.
    pub(crate) fn hits_on(&self, page: u32) -> impl Iterator<Item = (&Hit, bool)> {
        let s = self.search.as_ref();
        let hits = s.map_or(&[][..], |s| &s.hits[..]);
        let from = hits.partition_point(|(p, _)| *p < page);
        let to = hits.partition_point(|(p, _)| *p <= page);
        let current = s.and_then(|s| s.current);
        hits[from..to].iter().enumerate().map(move |(i, (_, h))| (h, current == Some(from + i)))
    }

    /// The result shown changed: its page and its first box (in points), to bring into view; once.
    /// A result whose boxes were all off its page (`got`) brings the top of its page (PV.6, audit
    /// 8/12: Enter on it did not move the view).
    pub(crate) fn take_show(&mut self) -> Option<(u32, [f32; 4])> {
        let s = self.search.as_mut()?;
        if !std::mem::take(&mut s.show) {
            return None;
        }
        let (page, hit) = &s.hits[s.current?];
        Some((*page, hit.boxes.first().copied().unwrap_or_default()))
    }
}

#[cfg(test)]
#[path = "pdf_find_tests.rs"]
mod tests;
