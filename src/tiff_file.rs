//! What a page of a TIFF is (#439), for everything that shows, prints or writes the pages: its
//! directories followed one by one, with nothing decoded. The small copies and the masks some
//! programs keep in directories of their own are not pages: each goes with its page. Writing the
//! pages, without decoding them either, is in `rewrite.rs`.
//!
//! The files come from outside: a chain of directories that goes round, past the end of the file
//! or over itself ends there (`Pages::cut`), and nothing is ever read twice.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Seek, SeekFrom};

#[cfg(feature = "magick")]
use image::metadata::Orientation;

use crate::encode::Format;

pub(crate) mod mark;
pub(crate) mod rewrite;

/// Most directories followed: far beyond any document, so that a made-up file of hundreds of MB
/// does not keep a thread for long.
const MOST_DIRECTORIES: usize = 100_000;

/// Most entries of a directory: more than a TIFF can have (BigTIFF writes their number in 8
/// bytes, and a damaged one could ask for any memory).
const MOST_ENTRIES: u64 = 65535;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Error {
    NotTiff,
    /// The directories, or the data they point at, go on past the end of the file, come back on
    /// themselves or lie one over the other.
    Cut,
    /// No page with this number, from 0.
    NoSuchPage(usize),
    /// The new file would have no pages.
    NoPages,
    /// A tag whose data cannot be moved to another file (an old JPEG, 519 to 521), by its number.
    Unsupported(u16),
    /// Pages written in the two byte orders, that only decoding could put in one file.
    ByteOrder,
    TooLarge,
    /// The file made, read again, does not have its pages.
    Check { expected: usize, found: usize },
}

impl Error {
    /// As the errors of the sources: its Fluent id, and the detail.
    pub(crate) fn source(&self) -> crate::source::Error {
        match self {
            Error::NotTiff => ("tiff-error-not-tiff", String::new()),
            Error::Cut => ("tiff-error-cut", String::new()),
            Error::NoSuchPage(n) => ("tiff-error-no-such-page", (n + 1).to_string()),
            Error::NoPages => ("tiff-error-no-pages", String::new()),
            Error::Unsupported(tag) => ("tiff-error-unsupported", tag.to_string()),
            Error::ByteOrder => ("tiff-error-byte-order", String::new()),
            Error::TooLarge => ("tiff-error-too-large", String::new()),
            Error::Check { expected, found } => ("tiff-error-check", format!("{found} / {expected}")),
        }
    }
}

/// A page: where its directory is, and those of its small copies and masks (`beside`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) at: u64,
    pub(crate) beside: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pages {
    /// In their order, one at least.
    pub(crate) list: Vec<Page>,
    /// The directories stop before their end (`Error::Cut`): the pages of `list` are there, how
    /// many are missing is not known.
    pub(crate) cut: bool,
    /// The directory the header points at: what a reader that knows nothing of pages shows.
    pub(crate) first: u64,
}

/// The pages of the TIFF `file`, one too; of a file with nothing but small copies, the first.
pub(crate) fn pages(file: &mut (impl Read + Seek)) -> Result<Pages, Error> {
    let len = file.seek(SeekFrom::End(0)).map_err(|_| Error::Cut)?;
    file.seek(SeekFrom::Start(0)).map_err(|_| Error::Cut)?;
    let mut head = Vec::new();
    file.by_ref().take(16).read_to_end(&mut head).map_err(|_| Error::Cut)?;
    let kind = Kind::of(&head).ok_or(Error::NotTiff)?;
    let first = kind.number(head.get(kind.first()).ok_or(Error::Cut)?);
    let (mut list, mut before, mut cut) = (Vec::<Page>::new(), Vec::new(), false);
    // Where each directory starts and ends: none over another, so none twice.
    let mut taken = BTreeMap::new();
    let (mut at, mut read) = (first, 0);
    while at != 0 {
        // Those read, not those in `taken`: the end does not rest on `free` alone.
        if read == MOST_DIRECTORIES {
            return Err(Error::TooLarge);
        }
        read += 1;
        let Some(d) = directory(file, kind, at, len).filter(|d| free(&taken, at, d.end)) else {
            cut = true;
            break;
        };
        taken.insert(at, d.end);
        match list.last_mut() {
            _ if d.page => list.push(Page { at, beside: std::mem::take(&mut before) }),
            Some(page) => page.beside.push(at),
            None => before.push(at),
        }
        at = d.next;
    }
    if list.is_empty() {
        let mut all = before.into_iter();
        let at = all.next().ok_or(if cut { Error::Cut } else { Error::NoPages })?;
        list.push(Page { at, beside: all.collect() });
    }
    Ok(Pages { list, cut, first })
}

/// Whether `start..end` touches none of the ranges of `taken`.
fn free(taken: &BTreeMap<u64, u64>, start: u64, end: u64) -> bool {
    taken.range(..end).next_back().is_none_or(|(_, before)| *before <= start)
}

/// A directory as `pages` needs it.
struct Directory {
    page: bool,
    next: u64,
    end: u64,
}

/// The directory at `at` of a file of `len` bytes; `None` when it is not all there.
fn directory(file: &mut (impl Read + Seek), kind: Kind, at: u64, len: u64) -> Option<Directory> {
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut bytes = vec![0; kind.count_size()];
    file.read_exact(&mut bytes).ok()?;
    let n = kind.number(&bytes);
    let size = (n.min(MOST_ENTRIES) as usize * kind.entry_size() + kind.offset_size()) as u64;
    let end = at.checked_add(kind.count_size() as u64)?.checked_add(size)?;
    if n == 0 || n > MOST_ENTRIES || end > len {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    file.read_exact(&mut bytes).ok()?;
    let (entries, next) = bytes.split_at(bytes.len() - kind.offset_size());
    let page = !entries.chunks_exact(kind.entry_size()).any(|e| kind.beside(e));
    Some(Directory { page, next: kind.number(next), end })
}

/// Whether the file `bytes` called `name` is a TIFF (not a camera's RAW photo, a TIFF inside with
/// directories of its own), whatever its name, with two pages or more.
pub(crate) fn is_paged(bytes: &[u8], name: &str) -> bool {
    count(bytes, name).is_some_and(|n| n > 1)
}

/// How many pages the file `bytes` called `name` has; `None` when it is not a TIFF, as `is_paged`
/// says, or has none that can be found.
pub(crate) fn count(bytes: &[u8], name: &str) -> Option<usize> {
    is_tiff(bytes).then(|| crate::inside::real_name(bytes, name)).filter(|real| Format::of_file(real) == Some(Format::Tiff))?;
    pages(&mut Cursor::new(bytes)).ok().map(|p| p.list.len())
}

/// Whether `bytes`, the start of a file or all of it, are those of a TIFF, a RAW photo too.
pub(crate) fn is_tiff(bytes: &[u8]) -> bool {
    Kind::of(bytes).is_some()
}

/// The TIFF `bytes` with its header pointed at the directory at `at`: read as a single picture,
/// it is that page.
pub(crate) fn point_at(bytes: &mut [u8], at: u64) -> Option<()> {
    let kind = Kind::of(bytes)?;
    let field = bytes.get_mut(kind.first())?;
    field.copy_from_slice(&kind.bytes(at, kind.offset_size())?);
    Some(())
}

/// The TIFF `bytes`, when the picture its header points at is a Group 3 fax or in YCbCr (TPYCC)
/// with an Orientation, without it, and that Orientation: ImageMagick (7.1.2, by libtiff) turns
/// such a page, all or in part, as it reads it, then by the whole tag, and it came the wrong way up.
#[cfg(feature = "magick")]
pub(crate) fn without_orientation(bytes: &[u8]) -> Option<(Vec<u8>, Orientation)> {
    const GROUP_3: u64 = 3;
    const YCBCR: u64 = 6;
    let kind = Kind::of(bytes)?;
    let at = usize::try_from(kind.number(bytes.get(kind.first())?)).ok()?;
    let table = at.checked_add(kind.count_size())?;
    let n = kind.number(bytes.get(at..table)?).min(MOST_ENTRIES) as usize;
    // Where the number of a tag of one SHORT is.
    let value = |tag: u16| {
        let e = (0..n).map(|e| table + e * kind.entry_size()).find(|e| bytes.get(*e..e + 2).is_some_and(|b| kind.number(b) == u64::from(tag)))?;
        let value = e + if kind.big { 12 } else { 8 };
        bytes.get(value..value + 2).map(|b| (value, kind.number(b)))
    };
    let (place, own) = value(rewrite::ORIENTATION)?;
    let own = Orientation::from_exif(own as u8).filter(|o| *o != Orientation::NoTransforms)?;
    let is = |tag, of| value(tag).is_some_and(|v| v.1 == of);
    if !is(rewrite::COMPRESSION, GROUP_3) && !is(rewrite::PHOTOMETRIC, YCBCR) {
        return None;
    }
    let mut flat = bytes.to_vec();
    flat[place..place + 2].copy_from_slice(&kind.bytes(1, 2)?);
    Some((flat, own))
}

/// The TIFF `bytes`, when the picture its header points at is in one strip said to be of 0 bytes, as some old programs
/// wrote it, with that strip up to the end of the file, as libtiff takes it.
pub(crate) fn strip_to_the_end(bytes: &[u8]) -> Option<Vec<u8>> {
    const SHORT: u64 = 3;
    const LONG: u64 = 4;
    let kind = Kind::of(bytes)?;
    let table = usize::try_from(kind.number(bytes.get(kind.first())?)).ok()?;
    let entries = table.checked_add(kind.count_size())?;
    let n = kind.number(bytes.get(table..entries)?).min(MOST_ENTRIES) as usize;
    // Where the entry of a tag of one number is, where that number, and the number.
    let one = |tag: u16| {
        let e = (0..n).map(|e| entries + e * kind.entry_size()).find(|e| bytes.get(*e..e + 2).is_some_and(|b| kind.number(b) == u64::from(tag)))?;
        let value = e + 4 + kind.offset_size();
        let size = match kind.number(bytes.get(e + 2..e + 4)?) {
            SHORT => 2,
            LONG => 4,
            _ => kind.offset_size(),
        };
        (kind.number(bytes.get(e + 4..value)?) == 1).then_some((e, value, kind.number(bytes.get(value..value + size)?)))
    };
    let (_, _, start) = one(rewrite::STRIP_OFFSETS)?;
    let (entry, value, _) = one(rewrite::STRIP_COUNTS).filter(|(.., count)| *count == 0)?;
    let left = kind.bytes((bytes.len() as u64).checked_sub(start)?, 4)?;
    let mut file = bytes.to_vec();
    file[entry + 2..entry + 4].copy_from_slice(&kind.bytes(LONG, 2)?);
    file.get_mut(value..value + 4)?.copy_from_slice(&left);
    Some(file)
}

/// How the numbers of a TIFF are written: its byte order, and a BigTIFF or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Kind {
    little: bool,
    big: bool,
}

impl Kind {
    /// By the header, of which the first 4 bytes are enough.
    fn of(head: &[u8]) -> Option<Kind> {
        Some(match head.get(..4)? {
            b"II*\0" => Kind { little: true, big: false },
            b"MM\0*" => Kind { little: false, big: false },
            b"II+\0" => Kind { little: true, big: true },
            b"MM\0+" => Kind { little: false, big: true },
            _ => return None,
        })
    }

    /// The bytes of an offset; those of a value held in an entry are as many.
    fn offset_size(self) -> usize {
        if self.big { 8 } else { 4 }
    }

    /// The bytes of the number of entries of a directory.
    fn count_size(self) -> usize {
        if self.big { 8 } else { 2 }
    }

    fn entry_size(self) -> usize {
        if self.big { 20 } else { 12 }
    }

    /// Where the header has the offset of the first directory.
    fn first(self) -> std::ops::Range<usize> {
        if self.big { 8..16 } else { 4..8 }
    }

    /// The number in `b`, of 8 bytes at most.
    fn number(self, b: &[u8]) -> u64 {
        let next = |n, b: &u8| n << 8 | u64::from(*b);
        if self.little { b.iter().rev().fold(0, next) } else { b.iter().fold(0, next) }
    }

    /// `v` in `size` bytes (8 at most); `None` when it does not fit.
    fn bytes(self, v: u64, size: usize) -> Option<Vec<u8>> {
        let (all, little) = (v.to_be_bytes(), v.to_le_bytes());
        let (over, fits) = all.split_at(8 - size);
        over.iter().all(|b| *b == 0).then(|| if self.little { little[..size].to_vec() } else { fits.to_vec() })
    }

    /// The entry `e` says that its directory is not a page but something beside one: NewSubfileType
    /// with the bit of a reduced copy (a thumbnail, a level of a pyramid) or of a transparency
    /// mask, or the older SubfileType of a reduced copy.
    fn beside(self, e: &[u8]) -> bool {
        const SHORT: u64 = 3;
        let value = &e[if self.big { 12 } else { 8 }..];
        let value = self.number(&value[..if self.number(&e[2..4]) == SHORT { 2 } else { 4 }]);
        match self.number(&e[..2]) as u16 {
            NEW_SUBFILE_TYPE => value & BESIDE != 0,
            SUBFILE_TYPE => value == REDUCED,
            _ => false,
        }
    }
}

const NEW_SUBFILE_TYPE: u16 = 254;
const SUBFILE_TYPE: u16 = 255;
/// Of NewSubfileType: a reduced copy (1) or a transparency mask (4); 2 is a page of several.
const BESIDE: u64 = 0b101;
/// Of SubfileType: a reduced copy.
const REDUCED: u64 = 2;

#[cfg(test)]
pub(crate) mod tests;
