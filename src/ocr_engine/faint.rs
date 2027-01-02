//! The lines the engine misses on a page that is not in shadow (#507). It looks for the lines with one
//! threshold of black and white for the whole page, and loses one nearly of the colour of its background
//! when there are others that stand out. So the page is read as it is, and what comes back stays as it is;
//! then a second picture is read, of how far each pixel is from the background around it, where the lines
//! already read are white (`picture`). Of that one only the sure lines that touch none of the others are
//! kept, and each is put in its place: among the lines of a text (`into_text`), or over itself in a layer
//! (`into_layer`).
//!
//! The engine takes small letters for stains, so to it the second picture is half as large again
//! (`for_small_letters`): in pixels, or a large one in the resolution it is told.
//!
//! The second picture takes one byte for each pixel, two and a quarter when it is larger, and the engine even so
//! no more for it than for the first in colours, but on a page full of small letters, a twentieth more: the
//! memory of a page (`ocr_job::reading::need`) has room for both.

use std::io::Write;
use std::sync::atomic::AtomicBool;

use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage};

use super::{CANCELLED, Engine, Languages, Page, content, middles, signs, words_of};
use crate::binary::{find, rfind};
use crate::source::Error;

/// Has the engine give the table of the words too, before the answer asked for, in the same reading.
const TABLE: &str = "tessedit_create_tsv=1";
/// From this confidence on, of 100, a line found by the first reading is one already read, and one found
/// by the second is added. Measured on 1/1/2027: on 36 screens with faint lines the words read go from 82 in
/// a hundred to all but one in five hundred; on 74 clean pages one word in 1400 is added that is not there.
const READ: f32 = 30.0;
const SURE: f32 = 60.0;
/// How many times as strong the second picture is.
const GAIN: f32 = 4.0;
/// The least dark pixels of a word of three letters: with fewer there is nothing to read.
const LEAST_INK: usize = 30;
/// Told a resolution over this one the engine loses letters under ten pixels high. Up to it the second picture is
/// as the page: one under 2000 pixels is never told more (`ocr_job::reading::told`, `larger`).
const FINE: u32 = 225;
/// With its longest side from here on, the second picture is told two thirds of the resolution, which takes no
/// time nor memory; under it, it is made larger, and its letters are read better too. Measured on 2/1/2027 on 162
/// made-up screens told to be at 300 dpi, with faint capitals of 7, 8 and 9 pixels: of the faint words 87 in a
/// hundred were read, and now 99. On 74 clean pages told the same it makes no difference to speak of: 5 words
/// fewer in ten thousand, and one fewer that is not there.
const LARGE: u32 = 3500;

/// A line of the table of an answer.
#[derive(Debug, PartialEq)]
pub(super) struct Line {
    /// Its left, top, right and bottom.
    at: [i64; 4],
    /// How sure its words are, on the average.
    sure: f32,
    words: Vec<String>,
}

/// An answer without its table, and the lines of that.
#[derive(Debug, PartialEq)]
pub(super) struct Reading {
    answer: Vec<u8>,
    lines: Vec<Line>,
}

/// Adds to the first reading the lines of the second that are `true`; `None`: not as the engine writes them.
pub(super) type Add = fn(&Reading, &Reading, &[bool]) -> Option<Vec<u8>>;

impl Engine {
    /// What the engine answers, with the `settings`, for `page`, with the lines it misses added by `add`. An
    /// error of the second reading leaves the first as it is.
    pub(super) fn with_faint(&self, page: Page, languages: Languages, settings: &[&str], add: Add, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let settings = [settings, &[TABLE]].concat();
        let read = |page| self.answer(page, languages, &settings, &[], cancel).map(apart);
        let base = match read(page)? {
            Ok(base) => base,
            Err(whole) => return Ok(whole),
        };
        let Some(image) = picture(page.image, &base.lines) else { return Ok(base.answer) };
        let (image, dpi) = for_small_letters(image, page.dpi);
        let mut more = match read(Page { image: &image, dpi }) {
            Ok(Ok(more)) => more,
            Ok(Err(_)) => return Ok(base.answer),
            Err(e) if e.0 == CANCELLED => return Err(e),
            Err(e) => {
                log!("ocr engine: the faint lines not read: {e:?}");
                return Ok(base.answer);
            }
        };
        // Where they are in the page.
        let [across, down] = [(page.image.width(), image.width()), (page.image.height(), image.height())].map(|(page, second)| f64::from(page) / f64::from(second));
        for line in &mut more.lines {
            let [left, top, right, bottom] = line.at.map(|v| v as f64);
            line.at = [left * across, top * down, right * across, bottom * down].map(|v| v.round() as i64);
        }
        let new: Vec<bool> = more.lines.iter().map(|l| l.to_add(&base.lines)).collect();
        if !new.contains(&true) {
            return Ok(base.answer);
        }
        let with = add(&base, &more, &new);
        log!("ocr engine: {} faint lines{}", new.iter().filter(|n| **n).count(), if with.is_some() { "" } else { " not added" });
        Ok(with.unwrap_or(base.answer))
    }
}

/// `answer` and its table, or as it is without one. The engine writes the head of the table before anything
/// else, and its rows before what else it says of the page: in a PDF, after the fonts.
fn apart(answer: Vec<u8>) -> Result<Reading, Vec<u8>> {
    let rows = || {
        let head = answer.starts_with(b"level\tpage_num\t").then(|| find(&answer, b"\n")).flatten()? + 1;
        // The row of the page.
        let start = head + find(&answer[head..], b"1\t1\t0\t0\t0\t0\t")?;
        let row = |row: &&[u8]| row.iter().filter(|b| **b == b'\t').count() == 11;
        Some((head, start, start + answer[start..].split_inclusive(|b| *b == b'\n').take_while(row).map(<[u8]>::len).sum::<usize>()))
    };
    let Some((head, start, end)) = rows() else { return Err(answer) };
    Ok(Reading { lines: lines(&String::from_utf8_lossy(&answer[start..end])), answer: [&answer[head..start], &answer[end..]].concat() })
}

/// The lines of `table` that have words.
fn lines(table: &str) -> Vec<Line> {
    let words: Vec<[&str; 12]> = words_of(table).filter(|w| !w[11].trim().is_empty()).collect();
    let line = |line: &[[&str; 12]]| {
        let number = |w: &[&str; 12], n: usize| w[n].parse::<i64>().unwrap_or(0);
        let least = |n| line.iter().map(|w| number(w, n)).min().unwrap_or(0);
        let most = |n| line.iter().map(|w| number(w, n) + number(w, n + 2)).max().unwrap_or(0);
        let sure = line.iter().map(|w| w[10].parse().unwrap_or(0.0)).sum::<f32>() / line.len() as f32;
        Line { at: [least(6), least(7), most(6), most(7)], sure, words: line.iter().map(|w| w[11].trim().to_string()).collect() }
    };
    // The same block, paragraph and line.
    words.chunk_by(|a, b| a[2..5] == b[2..5]).map(line).collect()
}

impl Line {
    /// Of the first reading: a line already read, not a stain.
    fn read(&self) -> bool {
        self.sure >= READ && self.words.iter().any(|w| w.contains(char::is_alphanumeric))
    }

    /// Of the second: sure, with a word, and touching no line of the first.
    fn to_add(&self, base: &[Line]) -> bool {
        let [left, top, right, bottom] = self.at;
        let touches = |l: &&Line| l.at[0] < right && left < l.at[2] && l.at[1] < bottom && top < l.at[3];
        self.sure >= SURE && self.has_word() && !base.iter().filter(|l| l.read()).any(|l| touches(&l))
    }

    /// A word of three letters or more, which are seldom made of stains. Chinese, Japanese and Korean write
    /// one in two signs: two in the line. Thai, Lao, Burmese and Khmer have no spaces, and the engine may cut
    /// their words anywhere: three letters in the line.
    fn has_word(&self) -> bool {
        let letters = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).count();
        let all = |of: fn(&str) -> bool| self.words.iter().filter(|w| of(w)).map(|w| letters(w)).sum::<usize>();
        let no_spaces = |w: &str| w.contains(|c| matches!(c, '\u{E00}'..='\u{EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}'));
        self.words.iter().any(|w| letters(w) >= 3) || all(signs) >= 2 || all(no_spaces) >= 3
    }

    /// How many of the lines of `base`, in the order of their text, come before it: by the nearest, which is of
    /// the same column, and then the next ones over it in that column, and on its left at the same height.
    fn place(&self, base: &[Line]) -> usize {
        let [left, top, right, bottom] = self.at;
        let apart = |l: &Line| (l.at[0] - right).max(left - l.at[2]).max(0) + (l.at[1] - bottom).max(top - l.at[3]).max(0);
        let same_height = |l: &Line| l.at[1] < bottom && top < l.at[3];
        let after = |l: &Line| if same_height(l) { l.at[0] < left } else { l.at[1] < top };
        let Some((n, nearest)) = base.iter().enumerate().min_by_key(|(_, l)| apart(l)) else { return 0 };
        let same_column = |l: &Line| l.at[0] < nearest.at[2] && nearest.at[0] < l.at[2];
        let n = n + usize::from(after(nearest));
        n + base[n..].iter().take_while(|l| after(l) && (same_height(l) || same_column(l))).count()
    }
}

/// The second picture `image` of a page at `dpi`, and the resolution to tell of it, so that small letters are not
/// lost: see `FINE` and `LARGE`.
fn for_small_letters(image: DynamicImage, dpi: u32) -> (DynamicImage, u32) {
    match image.as_luma8() {
        Some(grey) if dpi > FINE && grey.width().max(grey.height()) < LARGE => (larger_by_half(grey).into(), dpi),
        _ if dpi > FINE => (image, dpi / 3 * 2),
        _ => (image, dpi),
    }
}

/// `image` one and a half times as large. A band at a time: made at once it would take 24 bytes more for each of
/// its pixels, more than the engine.
fn larger_by_half(image: &GrayImage) -> GrayImage {
    // Even, so that each band starts at a whole row of the larger one; and the rows around it the filter looks at.
    const BAND: u32 = 256;
    const AROUND: u32 = 4;
    let (w, h) = image.dimensions();
    let half_more = |v: u32| v * 3 / 2;
    let mut rows = Vec::with_capacity(half_more(w) as usize * half_more(h) as usize);
    for top in (0..h).step_by(BAND as usize) {
        let bottom = (top + BAND).min(h);
        let (from, to) = (top.saturating_sub(AROUND), (bottom + AROUND).min(h));
        let band = imageops::crop_imm(image, 0, from, w, to - from);
        let band = imageops::resize(&*band, half_more(w), half_more(to - from), FilterType::Lanczos3);
        let (start, end) = (half_more(top - from), half_more(top - from) + half_more(bottom - top));
        rows.extend_from_slice(&band.as_raw()[(start * half_more(w)) as usize..(end * half_more(w)) as usize]);
    }
    GrayImage::from_raw(half_more(w), half_more(h), rows).expect("all its rows")
}

/// How far each pixel of `image` (`pixels`) is from the background around it, in the channel where it is
/// farthest, `GAIN` times as much, black on white, with the lines `read` white. The background is the middle
/// colour of each block (`middles`), and between their centres goes from one to the other. `None`: no ink left.
fn picture(image: &DynamicImage, read: &[Line]) -> Option<DynamicImage> {
    let (w, h, channels) = (image.width(), image.height(), usize::from(image.color().channel_count()));
    let bytes = image.as_bytes();
    let blocks: Vec<_> = (0..channels).map(|c| middles(w, h, |x, y| bytes[(y as usize * w as usize + x as usize) * channels + c])).collect();
    let (across, down) = (blocks[0].0, blocks[0].1);
    // The two blocks the place `v` of `side` is between, and how near it is to the second.
    let between = |v: u32, side: u32, blocks: u32| {
        let at = ((v as f32 + 0.5) * blocks as f32 / side as f32 - 0.5).clamp(0.0, (blocks - 1) as f32);
        (at as usize, (at as usize + 1).min(blocks as usize - 1), at.fract())
    };
    let columns: Vec<_> = (0..w).map(|x| between(x, w, across)).collect();
    let mut grey = Vec::with_capacity(w as usize * h as usize);
    for (y, row) in (0..h).zip(bytes.chunks_exact(w as usize * channels)) {
        let (above, below, near) = between(y, h, down);
        let background: Vec<Vec<f32>> = blocks
            .iter()
            .map(|(.., middles)| (0..across as usize).map(|x| [above, below].map(|y| f32::from(middles[y * across as usize + x]))).map(|[a, b]| a + (b - a) * near).collect())
            .collect();
        grey.extend(row.chunks_exact(channels).zip(&columns).map(|(pixel, (a, b, near))| {
            let far = pixel.iter().zip(&background).map(|(v, row)| (f32::from(*v) - row[*a] - (row[*b] - row[*a]) * near).abs()).fold(0.0, f32::max);
            (255.0 - far * GAIN) as u8
        }));
    }
    for [left, top, right, bottom] in read.iter().filter(|l| l.read()).map(|l| l.at) {
        let margin = ((bottom - top) / 4).max(2);
        let within = |v: i64, side: u32| v.clamp(0, side.into()) as usize;
        let (from, to) = (within(left - margin, w), within(right + margin + 1, w));
        for y in within(top - margin, h)..within(bottom + margin + 1, h) {
            grey[y * w as usize..][from..to].fill(255);
        }
    }
    let ink = grey.iter().filter(|v| **v < 128).count();
    if ink < LEAST_INK { None } else { Some(DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, grey)?)) }
}

/// A text with the `new` lines of another, each after the lines that come before it (`Line::place`).
pub(super) fn into_text(base: &Reading, more: &Reading, new: &[bool]) -> Option<Vec<u8>> {
    let blank = |row: &str| row.trim().is_empty();
    // As many as the lines of its table, in the same order.
    let rows = |of: &Reading| std::str::from_utf8(&of.answer).is_ok_and(|t| t.split_inclusive('\n').filter(|r| !blank(r)).count() == of.lines.len());
    if !rows(base) || !rows(more) {
        return None;
    }
    let [text, other] = [base, more].map(|r| String::from_utf8_lossy(&r.answer));
    let mut added = vec![String::new(); base.lines.len() + 1];
    for ((row, line), _) in other.split_inclusive('\n').filter(|r| !blank(r)).zip(&more.lines).zip(new).filter(|(_, new)| **new) {
        added[line.place(&base.lines)] += row;
    }
    let mut added = added.into_iter();
    let mut all = added.next()?;
    for row in text.split_inclusive('\n') {
        all += row;
        if !blank(row) {
            all += &added.next()?;
        }
    }
    Some(all.into_bytes())
}

/// The layer of a page with the words of the `new` lines of another, each where it is.
pub(super) fn into_layer(base: &Reading, more: &Reading, new: &[bool]) -> Option<Vec<u8>> {
    const END: &[u8] = b"> ] TJ";
    let (at, mut all) = content(&base.answer)?;
    let (_, more_content) = content(&more.answer)?;
    // The second picture may be larger than the page, or told another resolution: as large as the page.
    let ([w, h], [more_w, more_h]) = (size(&all)?, size(&more_content)?);
    let more_content = resized(&more_content, [w / more_w, h / more_h])?;
    all.push(b'\n');
    let mut kept = more.lines.iter().zip(new).flat_map(|(line, new)| line.words.iter().map(move |_| *new));
    // Where a word is, which comes before it, stays: the next one is so far from there.
    let mut rest = &more_content[..];
    while let Some(end) = find(rest, END) {
        let word = &rest[..end + END.len()];
        all.extend_from_slice(if kept.next()? { word } else { &word[..rfind(word, b"[ <")?] });
        rest = &rest[word.len()..];
    }
    all.extend_from_slice(rest);
    if kept.next().is_some() { None } else { with_content(&base.answer, at, &all) }
}

/// `content` with its text `across` and `down` times as large: in the matrix each block starts with (`Tm`),
/// from which the rest goes on (`Td`). Not with a `q … cm … Q` around it: the PDF engine takes no text in one,
/// for what comes after it could be seen.
fn resized(content: &[u8], [across, down]: [f64; 2]) -> Option<Vec<u8>> {
    const MATRIX: &str = " Tm ";
    let content = std::str::from_utf8(content).ok()?;
    let mut all = String::with_capacity(content.len());
    for part in content.split_inclusive(MATRIX) {
        let Some(before) = part.strip_suffix(MATRIX) else {
            // Without a matrix before its words they would be where they are not.
            if all.is_empty() {
                return None;
            }
            all += part;
            continue;
        };
        let (rest, matrix) = before.rmatch_indices(' ').nth(5).map(|(at, _)| before.split_at(at))?;
        all += rest;
        for (n, v) in matrix.split_whitespace().enumerate() {
            let v = v.parse::<f64>().ok()? * if n % 2 == 0 { across } else { down };
            all += &format!(" {v:.6}");
        }
        all += MATRIX;
    }
    Some(all.into_bytes())
}

/// The width and the height of a page, in points, by its `content`, which starts with them:
/// `q 614.4 0 0 345.6 0 0 cm`.
fn size(content: &[u8]) -> Option<[f64; 2]> {
    let first = std::str::from_utf8(content.split(|b| *b == b'\n').next()?).ok()?;
    let side = |n| first.split(' ').nth(n)?.parse().ok().filter(|v: &f64| *v > 0.0);
    Some([side(1)?, side(4)?])
}

/// `pdf`, one of the engine's, whose page has now `content` and not the one that starts at `at`: in an update
/// at its end.
fn with_content(pdf: &[u8], at: usize, content: &[u8]) -> Option<Vec<u8>> {
    let object = pdf[..at].rsplit(|b| *b == b'\n').find_map(|row| row.strip_suffix(b" 0 obj"))?;
    let object: u32 = std::str::from_utf8(object).ok()?.parse().ok()?;
    let (trailer, end) = std::str::from_utf8(&pdf[rfind(pdf, b"trailer")?..]).ok()?.split_once(">>")?;
    let before: usize = end.trim_start().strip_prefix("startxref")?.split_whitespace().next()?.parse().ok()?;
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    packed.write_all(content).ok()?;
    let packed = packed.finish().ok()?;
    let mut new = pdf.to_vec();
    let start = new.len();
    write!(new, "{object} 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n", packed.len()).ok()?;
    new.extend(packed);
    new.extend_from_slice(b"\nendstream\nendobj\n");
    let table = new.len();
    write!(new, "xref\n{object} 1\n{start:010} 00000 n \n{trailer}/Prev {before}\n>>\nstartxref\n{table}\n%%EOF\n").ok()?;
    Some(new)
}

#[cfg(test)]
mod tests;
