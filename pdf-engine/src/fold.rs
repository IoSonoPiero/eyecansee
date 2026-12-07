//! The text of a page as words, without PDFium (engine 1.2): the rules of `text` (the text to copy)
//! and of `find` (the search that can ignore case and accents and finds a word broken by a hyphen
//! at the end of a line). PDFium's own search does neither of the last two (studied on 7/12/2026).
//!
//! A page is a list of `Ch`, one for each of PDFium's characters, in PDFium's order: the indices
//! are the same as those of `chars`, so a match is a range of those characters.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Flags of a character, as `chars` writes them.
/// Added by PDFium: the spaces between words and the line ends (`\r\n`) it puts in.
pub const GENERATED: u8 = 1;
/// The hyphen at the end of a line that breaks a word (PDFium's `is_hyphen`, code 2).
pub const HYPHEN: u8 = 2;
/// The second half of a character PDFium gave as two (a UTF-16 pair): its code is in the first.
pub const CONTINUED: u8 = 4;

/// One of PDFium's characters: a Unicode scalar and the flags, in 32 bits (a page of the largest
/// PDF of the collection has 9 500 of them, the whole file 11.6 million: they are kept).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ch(u32);

impl Ch {
    pub fn new(code: u32, flags: u8) -> Self {
        Ch((code & 0x00FF_FFFF) | (u32::from(flags) << 24))
    }

    pub fn code(self) -> u32 {
        self.0 & 0x00FF_FFFF
    }

    pub fn flags(self) -> u8 {
        (self.0 >> 24) as u8
    }

    fn is(self, flag: u8) -> bool {
        self.flags() & flag != 0
    }

    fn char(self) -> char {
        char::from_u32(self.code()).unwrap_or('\u{FFFD}')
    }
}

/// PDFium's characters as `Ch`: `(code, generated, hyphen)` for each. PDFium's unit is UTF-16, also
/// on Linux (PDFium 8193, 7/12/2026; Windows [Unverified]): a pair becomes the whole character in
/// the first and `CONTINUED` (code 0) in the second; half a pair, or a code that is not a
/// character, U+FFFD.
pub fn from_pdfium(raw: &[(u32, bool, bool)]) -> Vec<Ch> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let (code, generated, hyphen) = raw[i];
        let flags = if generated { GENERATED } else { 0 } | if hyphen || code == 2 { HYPHEN } else { 0 };
        let low = raw.get(i + 1).map(|r| r.0).filter(|l| (0xDC00..0xE000).contains(l));
        match (code, low) {
            (0xD800..0xDC00, Some(low)) => {
                out.push(Ch::new(0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00), flags));
                out.push(Ch::new(0, flags | CONTINUED));
                i += 2;
                continue;
            }
            _ => out.push(Ch::new(if char::from_u32(code).is_some() { code } else { 0xFFFD }, flags)),
        }
        i += 1;
    }
    out
}

/// The text to copy of `chars[from..to]` (clamped to the page): PDFium's line ends (`\r\n`, `\r`
/// or `\n`) as one `\n`; a word broken by a hyphen at the end of a line whole, without the hyphen
/// (and the line end that may follow it); soft hyphens (U+00AD) and control characters out, tabs
/// kept; the second half of a pair is already in the first. Everything else as PDFium has it,
/// the spaces it put between words included.
pub fn text(chars: &[Ch], from: usize, to: usize) -> String {
    let to = to.min(chars.len());
    let mut out = String::new();
    let mut i = from.min(to);
    while i < to {
        let c = chars[i];
        i += 1;
        if c.is(CONTINUED) {
            continue;
        }
        if c.is(HYPHEN) {
            while i < to && chars[i].is(GENERATED) && matches!(chars[i].code(), 10 | 13) {
                i += 1;
            }
            continue;
        }
        match c.char() {
            '\r' if i < to && chars[i].code() == 10 => {}
            '\r' | '\n' => out.push('\n'),
            '\t' => out.push('\t'),
            '\u{AD}' | '\u{FFFE}' | '\u{FFFF}' => {}
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    out
}

/// How `find` compares (the `<flags>` of the request).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// 1: «Perché» finds «perché» (and «PERCHÉ»).
    pub ignore_case: bool,
    /// 2: «perche» finds «perché»; without it, «perche» does not find «perché» nor «e» «é».
    pub ignore_accents: bool,
    /// 4: «internazionale» finds «inter-» at the end of a line and «nazionale» on the next.
    pub join_hyphens: bool,
    /// 8: only whole words: «cas» does not find «casa».
    pub whole_words: bool,
}

impl Options {
    /// Every flag this engine knows.
    pub const KNOWN: u32 = 15;

    pub fn from_flags(flags: u32) -> Option<Options> {
        (flags & !Self::KNOWN == 0).then_some(Options {
            ignore_case: flags & 1 != 0,
            ignore_accents: flags & 2 != 0,
            join_hyphens: flags & 4 != 0,
            whole_words: flags & 8 != 0,
        })
    }
}

/// Text made comparable: letters taken apart (NFKD, so the ligature «ﬁ» is «fi» and «é» is «e»
/// and its accent), typographic punctuation as typed (`typed`), then lower case and accents out
/// when asked; every run of spaces, tabs and line ends one space. `from[k]` is the character of the page `text[k]` comes from.
#[derive(Default)]
struct Folded {
    text: Vec<char>,
    from: Vec<u32>,
}

impl Folded {
    fn push(&mut self, c: char, at: u32) {
        if is_space(c) {
            // No space at the start, none twice.
            if self.text.last().is_none_or(|l| *l == ' ') {
                return;
            }
            self.text.push(' ');
        } else {
            self.text.push(c);
        }
        self.from.push(at);
    }

    fn add(&mut self, c: char, at: u32, o: Options) {
        if c.is_ascii() {
            return self.push(if o.ignore_case { c.to_ascii_lowercase() } else { c }, at);
        }
        if c == '\u{AD}' {
            return;
        }
        for d in std::iter::once(c).nfkd().map(typed) {
            if o.ignore_accents && is_accent(d) {
                continue;
            }
            if !o.ignore_case {
                self.push(d, at);
                continue;
            }
            for l in d.to_lowercase() {
                if !(o.ignore_accents && is_accent(l)) {
                    // The Greek final sigma is a sigma.
                    self.push(if l == 'ς' { 'σ' } else { l }, at);
                }
            }
        }
    }
}

/// The punctuation a keyboard types for the typographic one of a page, always: «dell'» finds
/// «dell’» (U+2019, nearly every apostrophe of the Italian PDFs of the collection), «"» the curly
/// quotes, «-» the dashes and the minus sign.
fn typed(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\u{2032}' | '\u{02BC}' => '\'',
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{2033}' => '"',
        '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}' | '\u{2015}' | '\u{2212}' => '-',
        c => c,
    }
}

/// An accent of the Latin, Greek and Cyrillic letters, taken apart by NFKD (the blocks of the
/// combining diacritical marks). The other marks stay, also when accents are ignored: they make
/// other letters (the dakuten of «が», the vowel signs of Indian scripts).
fn is_accent(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || c.is_control()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c)
}

fn fold_page(chars: &[Ch], o: Options) -> Folded {
    let mut f = Folded { text: Vec::with_capacity(chars.len()), from: Vec::with_capacity(chars.len()) };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let at = i as u32;
        i += 1;
        if c.is(CONTINUED) {
            continue;
        }
        if c.is(HYPHEN) && o.join_hyphens {
            while i < chars.len() && chars[i].is(GENERATED) && matches!(chars[i].code(), 10 | 13) {
                i += 1;
            }
            continue;
        }
        let ch = if c.is(HYPHEN) { '-' } else { c.char() };
        f.add(ch, at, o);
    }
    f
}

/// The query made comparable as the page is, without the spaces at its ends.
fn fold_query(query: &str, o: Options) -> Vec<char> {
    let mut f = Folded::default();
    for c in query.chars() {
        f.add(c, 0, o);
    }
    if f.text.last() == Some(&' ') {
        f.text.pop();
    }
    f.text
}

/// The places of `query` in the page, as ranges of its characters `(first, count)`, left to right
/// and not overlapping, at most `max`. A query empty once made comparable finds nothing.
pub fn find(chars: &[Ch], query: &str, o: Options, max: usize) -> Vec<(u32, u32)> {
    let q = fold_query(query, o);
    let Some(&first) = q.first() else { return Vec::new() };
    let f = fold_page(chars, o);
    let (t, m) = (&f.text, q.len());
    let mut found = Vec::new();
    let mut p = 0;
    while p + m <= t.len() && found.len() < max {
        if t[p] != first || t[p..p + m] != q[..] || !fits(t, p, &q, o) {
            p += 1;
            continue;
        }
        let start = f.from[p];
        let mut last = f.from[p + m - 1] as usize;
        // With it the second half of a pair, and an accent written apart that the query skipped.
        while chars.get(last + 1).is_some_and(|c| c.is(CONTINUED) || is_combining_mark(c.char())) {
            last += 1;
        }
        found.push((start, last as u32 - start + 1));
        p += m;
    }
    found
}

/// The match of `q` at `p` in `t` holds: when accents count, it does not stop before an accent
/// («e» is not found in «é»); for whole words, no letter just before or after it.
fn fits(t: &[char], p: usize, q: &[char], o: Options) -> bool {
    let after = t.get(p + q.len()).copied();
    if !o.ignore_accents && after.is_some_and(is_combining_mark) {
        return false;
    }
    if o.whole_words {
        let before = p.checked_sub(1).map(|b| t[b]);
        if before.is_some_and(is_word) && is_word(q[0]) {
            return false;
        }
        if after.is_some_and(is_word) && is_word(q[q.len() - 1]) {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "fold_tests.rs"]
mod tests;
