//! The signed list of the languages' files, `ocr-languages.txt` in the release "ocr" with its
//! signature `ocr-languages.txt.minisig`. UTF-8 text: a first line `eyecansee-ocr 1 <yyyymmdd>`, then
//! a line for each file, `<SHA-256> <bytes> <name> <codes of the languages it loads, with commas, or ->`:
//!
//! ```text
//! eyecansee-ocr 1 20270101
//! 5d3f… 15400601 ben.best.traineddata eng
//! ```
//!
//! Signed with the key of the updates, whose trusted comment names the file and the same date, so
//! that the signature of another file, or of another day's list, is not good for this one:
//! `minisign -S -s ~/.minisign/eyecansee.key -m ocr-languages.txt -t "file:ocr-languages.txt version:<yyyymmdd>"`

use std::collections::HashSet;

use super::{Quality, names};
use crate::download_fault as dl;
use crate::fault::said;

pub(crate) const NAME: &str = "ocr-languages.txt";
/// The start of the first line.
pub(super) const FIRST_WORD: &str = "eyecansee-ocr ";
/// The format read here.
const FORMAT: &str = "1";
/// The largest list accepted (one of 324 files is about 35 kB), and the most files in it.
pub(super) const MAX: u64 = 1 << 20;
const MAX_FILES: usize = 2000;
/// The largest file: about five times the largest of today (101 MB).
const MAX_SIZE: u64 = 512 << 20;
/// The longest code (`script-Canadian_Aboriginal` has 26 letters).
const MAX_CODE: usize = 48;

/// A file of the release, a line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) sha256: String,
    pub(crate) size: u64,
    pub(crate) quality: Quality,
    /// Tesseract's, `ita`; an alphabet is `script-Latin`.
    pub(crate) code: String,
    /// The codes of the languages this one loads by itself, of the same quality.
    pub(crate) links: Vec<String>,
}

/// The name of a file in the release.
pub(super) fn file_name(quality: Quality, code: &str) -> String {
    format!("{code}.{}.traineddata", quality.id())
}

/// Only ASCII letters, digits, `_` and `-`, a letter or a digit first, and no name Windows keeps for
/// a device: it becomes the name of a file.
fn good_code(code: &str) -> bool {
    let bare = code.strip_prefix(names::SCRIPT).unwrap_or(code);
    code.len() <= MAX_CODE
        && bare.starts_with(|c: char| c.is_ascii_alphanumeric())
        && bare.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && crate::source::windows_name(bare)
}

impl Entry {
    /// A line of the list. The error is for the log.
    pub(super) fn parse(line: &str) -> Result<Entry, String> {
        let bad = |what: &str| Err(format!("{what}: {line:?}"));
        let parts: Vec<&str> = line.split(' ').collect();
        let [sha256, size, name, links] = parts[..] else { return bad("not four parts") };
        if sha256.len() != 64 || !sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return bad("not a SHA-256");
        }
        let Some(size) = size.parse().ok().filter(|s| (1..=MAX_SIZE).contains(s)) else { return bad("not a size") };
        let named = |q| name.strip_suffix(&file_name(q, "")).map(|code| (q, code.to_string()));
        let Some((quality, code)) = named(Quality::Fast).or_else(|| named(Quality::Best)).filter(|(_, c)| good_code(c)) else { return bad("not a name") };
        let links: Vec<String> = if links == "-" { Vec::new() } else { links.split(',').map(str::to_string).collect() };
        if links.iter().any(|l| !good_code(l)) {
            return bad("not languages");
        }
        Ok(Entry { sha256: sha256.to_string(), size, quality, code, links })
    }

    /// Its name in the release.
    pub(super) fn name(&self) -> String {
        file_name(self.quality, &self.code)
    }
}

/// The line `parse` reads.
impl std::fmt::Display for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let links = if self.links.is_empty() { "-".to_string() } else { self.links.join(",") };
        write!(f, "{} {} {} {links}", self.sha256, self.size, self.name())
    }
}

/// The list, read only once its signature is good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct List {
    /// The day it was made, 20270101.
    pub(crate) date: u32,
    files: Vec<Entry>,
}

impl List {
    /// The list `text` with its signature `minisig` by any of `keys`. The signature first: nothing of
    /// a text that is not ours is read.
    pub(super) fn open(text: &[u8], minisig: &str, keys: &[&str]) -> Result<List, String> {
        let comment = crate::update::signed_comment(&mut &text[..], minisig, NAME, keys)?;
        let list = std::str::from_utf8(text).map_err(|e| e.to_string()).and_then(List::parse).map_err(|e| dl::other("ocr languages: the list", e))?;
        if comment != format!("file:{NAME} version:{}", list.date) {
            log!("ocr languages: the signature is for {comment:?}, the list is of {}", list.date);
            return Err(said("update-signature-other", NAME));
        }
        Ok(list)
    }

    /// One line not as it should be and the whole list is refused. The error is for the log.
    pub(super) fn parse(text: &str) -> Result<List, String> {
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default();
        let date = first.strip_prefix(FIRST_WORD).and_then(|r| r.strip_prefix(FORMAT)).and_then(|r| r.strip_prefix(' ')).and_then(day);
        let Some(date) = date else { return Err(format!("the first line is not of this format: {first:?}")) };
        let files = lines.take(MAX_FILES + 1).map(Entry::parse).collect::<Result<Vec<_>, _>>()?;
        if files.is_empty() || files.len() > MAX_FILES {
            return Err(format!("{} files or more", files.len()));
        }
        // Without capitals: on Windows `ITA` and `ita` are one file.
        let mut seen = HashSet::new();
        if let Some(twice) = files.iter().find(|e| !seen.insert(e.name().to_ascii_lowercase())) {
            return Err(format!("{} twice", twice.name()));
        }
        let list = List { date, files };
        for e in &list.files {
            if let Some(l) = e.links.iter().find(|l| list.get(e.quality, l).is_none()) {
                return Err(format!("{} loads {l}, which is not in the list", e.name()));
            }
        }
        Ok(list)
    }

    pub(crate) fn get(&self, quality: Quality, code: &str) -> Option<&Entry> {
        self.files.iter().find(|e| e.quality == quality && e.code == code)
    }

    /// `code` with all the languages it loads, and those they load, `code` last; empty when it is
    /// not in the list.
    pub(super) fn with_links(&self, quality: Quality, code: &str) -> Vec<&Entry> {
        let mut found: Vec<&Entry> = self.get(quality, code).into_iter().collect();
        let mut next = 0;
        while let Some(e) = found.get(next).copied() {
            for l in e.links.iter().filter_map(|l| self.get(quality, l)) {
                // Two that load each other go round once.
                if !found.contains(&l) {
                    found.push(l);
                }
            }
            next += 1;
        }
        found.reverse();
        found
    }
}

/// "20270101" → 20270101; `None`: not a day.
fn day(text: &str) -> Option<u32> {
    let n: u32 = text.parse().ok().filter(|_| text.len() == 8 && text.bytes().all(|b| b.is_ascii_digit()))?;
    ((1..=12).contains(&(n / 100 % 100)) && (1..=31).contains(&(n % 100))).then_some(n)
}
