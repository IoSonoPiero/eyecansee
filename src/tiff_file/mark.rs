//! Which page of a TIFF is which (#439): what a page opened is known by when the file is read again
//! to save it, as pages may have been taken out or moved meanwhile. By its picture, as it is in
//! the file: the compressed data, and the tags that say how they are read and which way up.

use std::io::Cursor;

use ring::digest::{Context, SHA256};

use super::{Kind, Pages};

/// The page of a TIFF opened: its picture and the whole file, as SHA-256.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    file: [u8; 32],
    /// Where it was in that file, from 0.
    at: usize,
    /// `None` when another page of the file has the same picture (a blank one), or its data are
    /// not all there: then only the very same file tells which it is.
    page: Option<[u8; 32]>,
    /// The file had more than one page.
    pub(crate) several: bool,
}

impl Mark {
    /// The page `at` (from 0) of the TIFF `bytes`; `None` when it has no such page.
    pub(crate) fn of(bytes: &[u8], at: usize) -> Option<Mark> {
        let all = pictures(bytes, true)?;
        let own = *all.get(at)?;
        let page = own.filter(|_| all.iter().filter(|p| **p == own).count() == 1);
        Some(Mark { file: sha256(bytes), at, page, several: all.len() > 1 })
    }

    /// Where that page is in the TIFF `bytes`: in its own file where it was; in another, where its
    /// picture is, when it is there once.
    pub(crate) fn find(&self, bytes: &[u8]) -> Option<usize> {
        if sha256(bytes) == self.file {
            return Some(self.at);
        }
        self.page?;
        let all = pictures(bytes, true)?;
        let mut found = (0..all.len()).filter(|n| all[*n] == self.page);
        found.next().filter(|_| found.next().is_none())
    }
}

/// Whether the TIFFs `a` and `b` have as many pages, and the page `at` of both the same picture,
/// whichever way up each has it. For a file turned (`b`): is it the page seen?
pub(crate) fn same_page(a: &[u8], b: &[u8], at: usize) -> bool {
    let (Some(a), Some(b)) = (pictures(a, false), pictures(b, false)) else { return false };
    a.len() == b.len() && a.get(at).is_some_and(|p| p.is_some() && b.get(at) == Some(p))
}

pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    ring::digest::digest(&SHA256, data).as_ref().try_into().expect("32 bytes")
}

/// The tags that say how the data of a page are read: sizes, bits, compression, colours and their
/// table, order of the bits, samples, rows and tiles, planes, predictor, extra samples and their
/// format, the tables of a JPEG, YCbCr.
const HOW: [u16; 23] = [256, 257, 258, 259, 262, 266, 277, 278, 284, 292, 293, 317, 320, 322, 323, 332, 338, 339, 347, 529, 530, 531, 532];
const ORIENTATION: u16 = super::rewrite::ORIENTATION;
/// Where the data are, and their lengths: strips, tiles, an old JPEG.
const DATA: [(u16, u16); 3] = [(273, 279), (324, 325), (513, 514)];

/// The picture of each page of `bytes`, `upright` with its orientation; `None` in the place of one
/// whose data are not all there.
fn pictures(bytes: &[u8], upright: bool) -> Option<Vec<Option<[u8; 32]>>> {
    let (kind, Pages { list, .. }) = (Kind::of(bytes)?, super::pages(&mut Cursor::new(bytes)).ok()?);
    // As `rewrite::Writer`: a made-up file whose pages all have the same data would take for ever.
    let mut left = bytes.len().saturating_mul(2).saturating_add(1 << 20);
    Some(list.iter().map(|page| picture(bytes, kind, page.at, upright, &mut left)).collect())
}

fn picture(bytes: &[u8], kind: Kind, at: u64, upright: bool, left: &mut usize) -> Option<[u8; 32]> {
    let entries = entries(bytes, kind, at)?;
    let value = |tag: u16| entries.iter().find(|e| e.0 == tag);
    let mut sha = Context::new(&SHA256);
    // The order of the bytes is that of the values and of the pixels.
    sha.update(&[u8::from(kind.little)]);
    if upright {
        // Without the tag, as it is.
        let own = value(ORIENTATION).and_then(|(_, ty, v)| numbers(kind, *ty, v)?.first().copied());
        sha.update(&own.unwrap_or(1).to_le_bytes());
    }
    let mut take = |data: &[u8]| {
        *left = left.checked_sub(data.len())?;
        sha.update(&(data.len() as u64).to_le_bytes());
        sha.update(data);
        Some(())
    };
    for (tag, ty, v) in HOW.iter().filter_map(|tag| value(*tag)) {
        take(&[tag.to_le_bytes(), ty.to_le_bytes()].concat())?;
        take(v)?;
    }
    let mut any = false;
    for (at, len) in DATA {
        let (Some((_, at_ty, at)), Some((_, len_ty, len))) = (value(at), value(len)) else { continue };
        let (at, len) = (numbers(kind, *at_ty, at)?, numbers(kind, *len_ty, len)?);
        if at.len() != len.len() {
            return None;
        }
        for (at, len) in at.into_iter().zip(len) {
            take(slice(bytes, at, len)?)?;
            any |= len > 0;
        }
    }
    any.then(|| sha.finish().as_ref().try_into().expect("32 bytes"))
}

/// The tags `pictures` looks at of the directory at `at`: number, type, value.
fn entries(bytes: &[u8], kind: Kind, at: u64) -> Option<Vec<(u16, u16, &[u8])>> {
    let (size, slot) = (kind.count_size() as u64, kind.offset_size());
    let table = kind.number(slice(bytes, at, size)?).checked_mul(kind.entry_size() as u64)?;
    let mut all = Vec::new();
    for e in slice(bytes, at.checked_add(size)?, table)?.chunks_exact(kind.entry_size()) {
        let (tag, ty) = (kind.number(&e[..2]) as u16, kind.number(&e[2..4]) as u16);
        if tag != ORIENTATION && !HOW.contains(&tag) && !DATA.iter().any(|d| d.0 == tag || d.1 == tag) {
            continue;
        }
        let (count, value) = e[4..].split_at(slot);
        let len = kind.number(count).checked_mul(each(ty)? as u64)?;
        let value = if len <= slot as u64 { &value[..len as usize] } else { slice(bytes, kind.number(value), len)? };
        all.push((tag, ty, value));
    }
    Some(all)
}

fn slice(bytes: &[u8], at: u64, len: u64) -> Option<&[u8]> {
    bytes.get(usize::try_from(at).ok()?..usize::try_from(at.checked_add(len)?).ok()?)
}

/// The bytes of a value of the type `ty`.
fn each(ty: u16) -> Option<usize> {
    match ty {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 | 16 | 17 | 18 => Some(8),
        _ => None,
    }
}

fn numbers(kind: Kind, ty: u16, value: &[u8]) -> Option<Vec<u64>> {
    Some(value.chunks_exact(each(ty)?).map(|b| kind.number(b)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiff_file::rewrite;
    use crate::tiff_file::tests::{deep_and_compressed, document, one_with_thumbnail};
    use crate::transform::{Op, Turn};

    /// Each page found in the file written again without some, in another order or in two; not once
    /// it is turned, nor when it is gone.
    #[test]
    fn found_where_it_is_now() {
        for before in [document(true), document(false), deep_and_compressed(), one_with_thumbnail()] {
            let count = rewrite::whole(&before).unwrap();
            for at in 0..count {
                let mark = Mark::of(&before, at).unwrap();
                assert_eq!((mark.several, mark.find(&before)), (count > 1, Some(at)));
                let back: Vec<usize> = (0..count).rev().collect();
                assert_eq!(mark.find(&rewrite::keep(&before, &back).unwrap()), Some(count - 1 - at));
                assert_eq!(mark.find(&rewrite::one(&before, at).unwrap()), Some(0));
                let turn = |only| rewrite::turn(&before, Turn::default().then(Op::Cw), Some(only)).unwrap();
                assert_eq!(mark.find(&turn(at)), None, "page {at} turned");
                assert!(same_page(&before, &turn(at), at));
                if count > 1 {
                    let other = (at + 1) % count;
                    assert_eq!(mark.find(&turn(other)), Some(at), "page {other} turned");
                    assert!(!same_page(&before, &rewrite::keep(&before, &back[1..]).unwrap(), at));
                    let rest: Vec<usize> = (0..count).filter(|n| *n != at).collect();
                    assert_eq!(mark.find(&rewrite::keep(&before, &rest).unwrap()), None, "page {at} gone");
                }
            }
            assert_eq!(Mark::of(&before, count), None);
        }
    }

    /// Two pages alike, or one found twice: not known which. In the very same file it is.
    #[test]
    fn alike_is_not_the_same() {
        let one = document(true);
        let twice = rewrite::keep(&one, &[1, 1, 2]).unwrap();
        let mark = Mark::of(&twice, 1).unwrap();
        assert_eq!((mark.find(&twice), mark.find(&rewrite::keep(&twice, &[1, 2]).unwrap())), (Some(1), None));
        assert_eq!(Mark::of(&one, 1).unwrap().find(&twice), None);
    }

    /// Files cut anywhere, and none at all: no panic, no page found that is not there.
    #[test]
    fn cut_files() {
        let whole = document(false);
        let mark = Mark::of(&whole, 1).unwrap();
        for end in 0..whole.len() {
            if let Some(at) = mark.find(&whole[..end]) {
                assert_eq!(at, 1);
            }
            Mark::of(&whole[..end], 0);
        }
        assert_eq!(mark.find(b"not a TIFF"), None);
    }

    /// Many pages with the same large data: the work stays within the size of the file.
    #[test]
    fn data_shared_by_many_pages() {
        let mut left = 100;
        let bytes = document(true);
        let page = crate::tiff_file::pages(&mut Cursor::new(&bytes)).unwrap().list[1].at;
        assert_eq!(picture(&bytes, Kind::of(&bytes).unwrap(), page, true, &mut left), None);
    }
}
