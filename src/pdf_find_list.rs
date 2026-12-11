//! The list of the results of Ctrl+F in a PDF (PDF37), without the interface: for each result a
//! piece of the sentence it is in, read from the characters of its page (the engine's `chars`, as
//! for selecting: engine 1.2, nothing new asked of it), and which pages to ask for them. The pages
//! are asked only for the rows in sight, once for each search; the pieces stay for the search.
//! The panel is in `pdf_find_list_view.rs`, the search in `pdf_find.rs`.

use std::collections::{HashMap, HashSet};

use crate::pdf_text::{Hit, PageText, text};

/// Characters before a match kept for its row, at most: the panel cuts them to its width from the
/// left (`fit_before`), so that the match is always seen.
const BEFORE: usize = 40;
/// Characters after a match kept for its row, at most: the panel cuts them at its right edge.
const AFTER: usize = 80;
/// The least width of a panel on the right of the viewer (egui's own), and its largest share of
/// the viewer: a third (P72, Piero 8/12: the pages stay in sight).
pub(crate) const PANEL_LEAST: f32 = 96.0;
const PANEL_SHARE: f32 = 1.0 / 3.0;

/// How wide a panel on the right of a viewer `width` points wide may be dragged: a third of it,
/// never under `PANEL_LEAST`.
pub(crate) fn panel_most(width: f32) -> f32 {
    (width * PANEL_SHARE).max(PANEL_LEAST)
}

/// What stands for a piece of sentence cut.
pub(crate) const CUT: &str = "…";

/// The piece of sentence of a result: what comes before the match, the match, what follows; on
/// one line, the spaces and line ends between words as one space.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Snippet {
    pub(crate) before: String,
    pub(crate) found: String,
    pub(crate) after: String,
}

/// The piece of sentence around the match of `count` characters from `first` of the page `t`: up
/// to `BEFORE` characters before it, from the start of a word, and `AFTER` after it, `CUT` where
/// the sentence goes on. The text by the rules of copying (`pdf_text::text`): a word broken by a
/// hyphen at the end of a line whole.
pub(crate) fn snippet(t: &PageText, first: usize, count: usize) -> Snippet {
    let chars = &t.chars;
    let len = chars.len();
    let first = first.min(len);
    let end = first.saturating_add(count).min(len);
    let mut start = first.saturating_sub(BEFORE);
    // Cut inside a word: from the next one.
    if start > 0 && chars[start - 1].in_word() {
        start = chars[start..first].iter().position(|c| !c.in_word()).map_or(first, |p| start + p);
    }
    let after_end = end.saturating_add(AFTER).min(len);
    let mut before = one_line(&text(chars, start..first));
    let mut after = one_line(&text(chars, end..after_end));
    if start > 0 {
        before = format!("{CUT}{}", before.trim_start());
    }
    if after_end < len && !after.trim().is_empty() {
        after = format!("{}{CUT}", after.trim_end());
    }
    Snippet { before, found: one_line(&text(chars, first..end)).trim().to_string(), after }
}

/// `s` on one line: each run of spaces, tabs and line ends as one space.
fn one_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    if space {
        out.push(' ');
    }
    out
}

/// `before` as much of it as `fits` from its end: its first words left out, `CUT` in their place,
/// so that the match after it is seen in a narrow panel. Nothing when not even its last word fits.
pub(crate) fn fit_before(before: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(before) {
        return before.to_string();
    }
    let body = before.strip_prefix(CUT).unwrap_or(before);
    let mut from = 0;
    while let Some(space) = body[from..].find(' ') {
        from += space + 1;
        let shorter = format!("{CUT}{}", &body[from..]);
        if fits(&shorter) {
            return shorter;
        }
    }
    String::new()
}

/// The pieces of sentence of the results of a search, by page and first character of the match,
/// and the pages asked of the engine for them.
#[derive(Default)]
pub(crate) struct Snippets {
    by: HashMap<(u32, u32), Snippet>,
    /// Pages asked for the list, once for each search.
    asked: HashSet<u32>,
    /// Pages the engine could not read: their rows without a sentence.
    failed: HashSet<u32>,
}

impl Snippets {
    pub(crate) fn get(&self, page: u32, first: u32) -> Option<&Snippet> {
        self.by.get(&(page, first))
    }

    /// The engine could not give the characters of `page`: its rows stay without a sentence.
    pub(crate) fn failed(&mut self, page: u32) {
        self.failed.insert(page);
    }

    pub(crate) fn is_failed(&self, page: u32) -> bool {
        self.failed.contains(&page)
    }

    /// The characters `t` of `page` read: the pieces of sentence of its results `hits`.
    pub(crate) fn page_read<'a>(&mut self, page: u32, t: &PageText, hits: impl Iterator<Item = &'a Hit>) {
        for h in hits {
            self.by.entry((page, h.first)).or_insert_with(|| snippet(t, h.first as usize, h.count as usize));
        }
    }

    /// Of the results `rows` in sight (page and match), the pages to read for their sentences: not
    /// read, not asked before in this search, nor failed; each once, in the order of the rows.
    pub(crate) fn wanted<'a>(&mut self, rows: impl Iterator<Item = (u32, &'a Hit)>) -> Vec<u32> {
        let mut pages = Vec::new();
        for (page, h) in rows {
            if self.by.contains_key(&(page, h.first)) || self.failed.contains(&page) || !self.asked.insert(page) {
                continue;
            }
            pages.push(page);
        }
        pages
    }
}

#[cfg(test)]
#[path = "pdf_find_list_tests.rs"]
mod tests;
