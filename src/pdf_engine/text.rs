//! The answers of engine 1.2 about the text of the pages (#425): `chars`, `text` and `found`, read
//! as `pdf-engine/src/protocol.rs` writes them. Anything else ends the engine, as for `sizes`.

use std::io::BufRead;
use std::str::FromStr;

use super::{Answer, MAX_PAGES};
use crate::pdf_text::{FoundBlock, FoundPage, Hit, PageText, TextBlock, TextChar};

/// The most bytes of one page's text: past it the answer is wrong.
const MAX_TEXT: usize = 64 << 20;
/// The most bytes of text in one answer (C.1, audit 15/12): the engine stops after 2 s at the end of
/// a page, and the whole text of the largest PDF of the collection is about 12 MB.
const MOST_TEXT: usize = 2 * MAX_TEXT;
/// The most matches on a page (the engine's `MAX_HITS`).
const MAX_HITS: usize = 10_000;
/// The most matches in one answer (C.1, audit 15/12): the engine stops once it has `MAX_HITS`, at
/// the end of a page.
const MOST_HITS: usize = 2 * MAX_HITS;
/// The most boxes of the matches of one answer (M30.1, audit 30/12): one for each line a match is on.
const MOST_BOXES: usize = 10 * MOST_HITS;
/// The most characters of a page (the engine's `text::MAX_CHARS`, which says why): past it, a page
/// without text, its lines read and let go. 24 bytes each, about 24 MB a page; all the pages the
/// viewer keeps together have their own ceiling (`pdf_text::KEPT_CHARS`, about 96 MB), those on
/// screen too.
pub(super) const MAX_CHARS: u32 = 1_000_000;

/// The answer `kind` (`chars`, `text` or `found`) whose first line goes on with `rest`.
pub(super) fn answer(kind: &str, rest: &str, output: &mut impl BufRead) -> Result<Answer, String> {
    match kind {
        "chars" => chars(rest, output),
        "text" => text(rest, output),
        _ => found(rest, output),
    }
}

fn line(output: &mut impl BufRead) -> Result<String, String> {
    let mut line = String::new();
    match super::read_line(output, &mut line) {
        Ok(0) => Err("text answer cut short".into()),
        Err(e) => Err(e.to_string()),
        Ok(_) => Ok(line.trim_end_matches('\n').to_string()),
    }
}

/// The words of `line` as numbers, exactly `n` of them (any count when `n` is 0).
fn numbers<T: FromStr>(line: &str, n: usize) -> Result<Vec<T>, String> {
    let all: Option<Vec<T>> = line.split(' ').map(|w| w.parse().ok()).collect();
    all.filter(|v| n == 0 || v.len() == n).ok_or_else(|| format!("bad text answer {line:?}"))
}

/// Places in points: finite (negative too, a box a little out of its page).
fn places(line: &str, words: &[&str]) -> Result<Vec<f32>, String> {
    let v: Option<Vec<f32>> = words.iter().map(|w| w.parse::<f32>().ok().filter(|f| f.is_finite())).collect();
    v.ok_or_else(|| format!("bad place in {line:?}"))
}

fn copy(word: &str) -> Result<bool, String> {
    match word {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!("bad copy flag {word:?}")),
    }
}

/// `chars <n> <copy> <width> <height>` and n lines `<code> <flags> <l> <t> <r> <b>`.
fn chars(rest: &str, output: &mut impl BufRead) -> Result<Answer, String> {
    let w: Vec<&str> = rest.split(' ').collect();
    let [n, c, width, height] = w[..] else { return Err(format!("bad chars {rest:?}")) };
    let n: u32 = n.parse().map_err(|_| format!("bad chars {rest:?}"))?;
    let size = places(rest, &[width, height])?;
    let kept = n <= MAX_CHARS;
    // Not `n` at once: a wrong `n` ends with the input, not with the memory.
    let mut chars = Vec::with_capacity(if kept { n.min(65_536) as usize } else { 0 });
    for _ in 0..n {
        let l = line(output)?;
        let w: Vec<&str> = l.split(' ').collect();
        let [code, flags, ..] = w[..] else { return Err(format!("bad char {l:?}")) };
        let (Ok(code), Ok(flags), 6) = (code.parse::<u32>(), flags.parse::<u8>(), w.len()) else { return Err(format!("bad char {l:?}")) };
        let b = places(&l, &w[2..])?;
        if kept {
            chars.push(TextChar { code, flags, rect: [b[0], b[1], b[2], b[3]] });
        }
    }
    if !kept {
        log!("pdf engine: a page of {n} characters, more than {MAX_CHARS}: taken as a page without text");
    }
    Ok(Answer::Chars(PageText { copy: copy(c)?, size: [size[0], size[1]], chars }))
}

/// `text <n> <copy>` and, for each page, `<page> <bytes>` and that many bytes of UTF-8.
fn text(rest: &str, output: &mut impl BufRead) -> Result<Answer, String> {
    text_within(rest, output, MOST_TEXT)
}

/// `text`, at most `most` bytes of text in all: past them the answer is wrong, the rest not read.
pub(super) fn text_within(rest: &str, output: &mut impl BufRead, most: usize) -> Result<Answer, String> {
    let (n, c) = rest.split_once(' ').ok_or_else(|| format!("bad text {rest:?}"))?;
    // Not past `MAX_PAGES`: its lines are not read (C.1, audit 15/12).
    let n: u32 = n.parse().ok().filter(|n| *n <= MAX_PAGES).ok_or_else(|| format!("bad text {rest:?}"))?;
    let (mut pages, mut all) = (Vec::with_capacity(n.min(4096) as usize), 0);
    for _ in 0..n {
        let l = line(output)?;
        let [page, bytes] = numbers::<u64>(&l, 2)?[..] else { unreachable!("two numbers") };
        let (Ok(page @ 0..MAX_PAGES), Ok(bytes @ 0..=MAX_TEXT)) = (u32::try_from(page), usize::try_from(bytes)) else { return Err(format!("bad page text {l:?}")) };
        all += bytes;
        if all > most {
            return Err(format!("more than {most} bytes of text in one answer"));
        }
        let mut raw = vec![0; bytes];
        output.read_exact(&mut raw).map_err(|e| format!("text cut short: {e}"))?;
        pages.push((page, String::from_utf8(raw).map_err(|_| "text not in UTF-8".to_string())?));
    }
    Ok(Answer::Text(TextBlock { copy: copy(c)?, pages }))
}

/// `found <n> <total>` and, for each page, `<page> <chars> <hits>` and a line for each match:
/// `<first> <count>` and its boxes, four numbers each.
fn found(rest: &str, output: &mut impl BufRead) -> Result<Answer, String> {
    let [n, total] = numbers::<u32>(rest, 2)?[..] else { unreachable!("two numbers") };
    if total > MAX_PAGES || n > MAX_PAGES {
        return Err(format!("bad found {rest:?}"));
    }
    let (mut pages, mut all, mut boxes) = (Vec::with_capacity(n.min(4096) as usize), 0, 0);
    for _ in 0..n {
        let l = line(output)?;
        let [page, chars, hits] = numbers::<u32>(&l, 3)?[..] else { unreachable!("three numbers") };
        all += hits as usize;
        if hits as usize > MAX_HITS || all > MOST_HITS {
            return Err(format!("too many matches {l:?}"));
        }
        // A page of the document: the next block is asked from the one after it.
        if page >= total {
            return Err(format!("page past the document {l:?}"));
        }
        let mut list = Vec::with_capacity(hits as usize);
        for _ in 0..hits {
            let l = line(output)?;
            let w: Vec<&str> = l.split(' ').collect();
            let (Some(Ok(first)), Some(Ok(count))) = (w.first().map(|w| w.parse::<u32>()), w.get(1).map(|w| w.parse::<u32>())) else { return Err(format!("bad match {l:?}")) };
            if w.len() % 4 != 2 {
                return Err(format!("bad match {l:?}"));
            }
            boxes += w.len() / 4;
            if boxes > MOST_BOXES {
                return Err(format!("more than {MOST_BOXES} boxes in one answer"));
            }
            let b = places(&l, &w[2..])?;
            list.push(Hit { first, count, boxes: b.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect() });
        }
        pages.push(FoundPage { page, chars, hits: list });
    }
    Ok(Answer::Found(FoundBlock { pages, total }))
}
