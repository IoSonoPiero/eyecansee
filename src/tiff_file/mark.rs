//! Which page of a TIFF is which (#439): what a page opened is known by when the file is read again
//! to save it, as pages may have been taken out or moved meanwhile. By its picture, as it is in
//! the file: the compressed data, and the tags that say how they are read and which way up.

use std::io::Cursor;

use ring::digest::{Context, SHA256};

use super::rewrite::MOST_NUMBERS;
use super::{Kind, Page};

/// The page of a TIFF opened: its picture and the whole file, as SHA-256.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    file: [u8; 32],
    /// Where it was in that file, from 0.
    at: usize,
    /// `None` when another page of the file has the same picture (a blank one), when its data are
    /// not all there, or when finding out is too much work (`Reader::left`): then only the very
    /// same file tells which it is.
    page: Option<[u8; 32]>,
    /// The file had more than one page.
    pub(crate) several: bool,
}

impl Mark {
    /// The page `at` (from 0) of the TIFF `bytes`; `None` when it has no such page.
    pub(crate) fn of(bytes: &[u8], at: usize) -> Option<Mark> {
        let (mut reader, list) = Reader::of(bytes)?;
        list.get(at)?;
        let all = reader.pictures(&list);
        let page = all.and_then(|all| all[at].filter(|own| all.iter().flatten().filter(|p| *p == own).count() == 1));
        Some(Mark { file: sha256(bytes), at, page, several: list.len() > 1 })
    }

    /// Where that page is in the TIFF `bytes`: in its own file where it was; in another, where its
    /// picture is, when it is there once.
    pub(crate) fn find(&self, bytes: &[u8]) -> Option<usize> {
        if sha256(bytes) == self.file {
            return Some(self.at);
        }
        self.page?;
        let (mut reader, list) = Reader::of(bytes)?;
        let all = reader.pictures(&list)?;
        let mut found = (0..all.len()).filter(|n| all[*n] == self.page);
        found.next().filter(|_| found.next().is_none())
    }
}

/// Whether the TIFFs `a` and `b` have as many pages, and the page `at` of both the same picture,
/// the same way up: in a file read again (`b`), is it the page seen? `None` when the picture of
/// one of them does not tell (`Reader::picture`). Only that page is read, not those that share
/// its data.
pub(crate) fn same_page(a: &[u8], b: &[u8], at: usize) -> Option<bool> {
    let ((mut a, in_a), (mut b, in_b)) = (Reader::of(a)?, Reader::of(b)?);
    if in_a.len() != in_b.len() {
        return Some(false);
    }
    let (Some(in_a), Some(in_b)) = (in_a.get(at), in_b.get(at)) else { return Some(false) };
    Some(a.picture(in_a.at)? == b.picture(in_b.at)?)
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

/// What a strip or a tile costs (`Reader::left`) besides its data: no more than twice what its
/// address and its length take in a file.
const BLOCK: usize = 8;

/// Reads the pictures of the pages of a TIFF.
struct Reader<'a> {
    bytes: &'a [u8],
    kind: Kind,
    /// Bytes that may still be read, for all the pages together; at 0 nothing more is. A made-up
    /// file whose pages all have the same data, or the same long lists of them, would take for
    /// ever. As `rewrite::Writer`, twice the file: an old JPEG has its strips inside its whole
    /// picture.
    left: usize,
}

impl<'a> Reader<'a> {
    /// For the TIFF `bytes`, and its pages.
    fn of(bytes: &'a [u8]) -> Option<(Reader<'a>, Vec<Page>)> {
        let (kind, pages) = (Kind::of(bytes)?, super::pages(&mut Cursor::new(bytes)).ok()?);
        Some((Reader { bytes, kind, left: bytes.len().saturating_mul(2).saturating_add(1 << 20) }, pages.list))
    }

    /// Takes `n` of the bytes left.
    fn spend(&mut self, n: usize) -> Option<()> {
        self.left = self.left.saturating_sub(n);
        (self.left > 0).then_some(())
    }

    /// The picture of each page of `list`, with its orientation; `None` in the place of one that
    /// has none (`picture`). None at all once the work is too much: one not read could be the twin
    /// of another.
    fn pictures(&mut self, list: &[Page]) -> Option<Vec<Option<[u8; 32]>>> {
        let one = |page: &Page| {
            let picture = self.picture(page.at);
            (self.left > 0).then_some(picture)
        };
        list.iter().map(one).collect()
    }

    /// The picture of the page whose directory is at `at`, with its orientation; `None` when its data are not all there, or not said by their lengths, or the work is too much.
    fn picture(&mut self, at: u64) -> Option<[u8; 32]> {
        let (bytes, kind, entries) = (self.bytes, self.kind, self.entries(at)?);
        let value = |tag: u16| entries.iter().find(|e| e.0 == tag).map(|(_, ty, v)| (*ty, *v));
        let mut sha = Context::new(&SHA256);
        // The order of the bytes is that of the values and of the pixels.
        sha.update(&[u8::from(kind.little)]);
        // Without the tag, as it is.
        let own = value(ORIENTATION).and_then(|(ty, v)| numbers(kind, ty, v)?.next());
        sha.update(&own.unwrap_or(1).to_le_bytes());
        for (tag, ty, v) in HOW.iter().filter_map(|tag| value(*tag).map(|(ty, v)| (*tag, ty, v))) {
            self.spend(v.len())?;
            sha.update(&[tag.to_le_bytes(), ty.to_le_bytes()].concat());
            sha.update(&(v.len() as u64).to_le_bytes());
            sha.update(v);
        }
        let mut any = false;
        for (at, len) in DATA {
            let (Some((at_ty, at)), Some((len_ty, len))) = (value(at), value(len)) else { continue };
            let (at, len) = (numbers(kind, at_ty, at)?, numbers(kind, len_ty, len)?);
            if at.len() != len.len() || at.len() as u64 > MOST_NUMBERS {
                return None;
            }
            for (at, len) in at.zip(len) {
                // Some data are there, and nothing says how long.
                if at != 0 && len == 0 {
                    return None;
                }
                let data = slice(bytes, at, len)?;
                self.spend(data.len().saturating_add(BLOCK))?;
                sha.update(&len.to_le_bytes());
                sha.update(data);
                any |= len > 0;
            }
        }
        any.then(|| sha.finish().as_ref().try_into().expect("32 bytes"))
    }

    /// The tags `picture` looks at of the directory at `at`: number, type, value.
    fn entries(&mut self, at: u64) -> Option<Vec<(u16, u16, &'a [u8])>> {
        let (bytes, kind) = (self.bytes, self.kind);
        let (size, slot) = (kind.count_size() as u64, kind.offset_size());
        let table = kind.number(slice(bytes, at, size)?).checked_mul(kind.entry_size() as u64)?;
        let table = slice(bytes, at.checked_add(size)?, table)?;
        self.spend(table.len())?;
        let mut all = Vec::new();
        for e in table.chunks_exact(kind.entry_size()) {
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

/// The numbers of `value`, read one by one: a list can be as long as the file.
fn numbers(kind: Kind, ty: u16, value: &[u8]) -> Option<impl ExactSizeIterator<Item = u64> + '_> {
    Some(value.chunks_exact(each(ty)?).map(move |b| kind.number(b)))
}

#[cfg(test)]
pub(crate) mod tests {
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
                assert_eq!(same_page(&before, &turn(at), at), Some(false));
                if count > 1 {
                    let other = (at + 1) % count;
                    assert_eq!(mark.find(&turn(other)), Some(at), "page {other} turned");
                    assert_eq!(same_page(&before, &turn(other), at), Some(true));
                    assert_eq!(same_page(&before, &rewrite::keep(&before, &back[1..]).unwrap(), at), Some(false));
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

    /// An entry of `raw`: tag, type, count, and the value, or its address when it is more than one.
    type Entry = (u16, u16, u64, u64);

    /// Where the zone of a file of `raw` is.
    const ZONE: u64 = 16;

    /// A TIFF made up entry by entry: `zone`, then a directory for each of `pages`.
    fn raw(kind: Kind, zone: &[u8], pages: &[Vec<Entry>]) -> Vec<u8> {
        let slot = kind.offset_size();
        let mut out = if kind.little { b"II".to_vec() } else { b"MM".to_vec() };
        let version: &[u64] = if kind.big { &[43, 8, 0] } else { &[42] };
        version.iter().for_each(|v| out.extend(kind.bytes(*v, 2).unwrap()));
        let mut link = out.len();
        out.resize(ZONE as usize, 0);
        out.extend(zone);
        for page in pages {
            let at = kind.bytes(out.len() as u64, slot).unwrap();
            out[link..link + slot].copy_from_slice(&at);
            out.extend(kind.bytes(page.len() as u64, kind.count_size()).unwrap());
            for (tag, ty, count, value) in page {
                let mut value = kind.bytes(*value, if *count == 1 { each(*ty).unwrap() } else { slot }).unwrap();
                value.resize(slot, 0);
                out.extend([kind.bytes((*tag).into(), 2).unwrap(), kind.bytes((*ty).into(), 2).unwrap(), kind.bytes(*count, slot).unwrap(), value].concat());
            }
            link = out.len();
            out.resize(link + slot, 0);
        }
        out
    }

    const KINDS: [Kind; 4] = [Kind { little: true, big: false }, Kind { little: false, big: false }, Kind { little: true, big: true }, Kind { little: false, big: true }];

    /// A page of grey, 256 pixels wide, its `len` bytes of data at the start of the zone.
    fn grey(len: u64) -> Vec<Entry> {
        vec![(256, 4, 1, 256), (257, 4, 1, len / 256), (258, 3, 1, 8), (259, 3, 1, 1), (262, 3, 1, 1), (273, 4, 1, ZONE), (277, 3, 1, 1), (278, 4, 1, len / 256), (279, 4, 1, len)]
    }

    /// `count` pages all with the same 64 KB, but the last, with half of them: far more, page by
    /// page, than the file holds.
    fn sharing(kind: Kind, count: usize) -> Vec<u8> {
        let zone: Vec<u8> = (0..1u32 << 16).map(|n| (n % 251) as u8).collect();
        let mut pages = vec![grey(1 << 16); count - 1];
        pages.push(grey(1 << 15));
        raw(kind, &zone, &pages)
    }

    /// Files whose last page is hard to know: after 300 others that share their data; all its
    /// blocks empty, as GDAL writes them, so that its picture does not tell.
    pub(crate) fn hard_to_know() -> [Vec<u8>; 2] {
        let empty = |w| vec![(256, 4, 1, w), (257, 4, 1, 16), (258, 3, 1, 8), (259, 3, 1, 1), (262, 3, 1, 1), (273, 4, 1, 0), (277, 3, 1, 1), (278, 4, 1, 16), (279, 4, 1, 0)];
        [sharing(KINDS[0], 301), raw(KINDS[0], &[0; 256], &[grey(256), empty(16), empty(32)])]
    }

    /// Hundreds of pages with the same data, in a file nobody touched: the page is known there. It
    /// was not, the work for all of them being more than allowed: Save said that the file had changed.
    #[test]
    fn data_shared_by_many_pages() {
        for kind in KINDS {
            let bytes = sharing(kind, 300);
            for at in [0, 150, 299] {
                assert_eq!(Mark::of(&bytes, at).unwrap().find(&bytes), Some(at), "{kind:?}");
                let turned = rewrite::turn(&bytes, Turn::default().then(Op::Cw), Some(at)).unwrap();
                assert_eq!((same_page(&bytes, &bytes, at), same_page(&bytes, &turned, at)), (Some(true), Some(false)), "{kind:?}, page {at}");
                // Another file, and pages alike in it: none is taken for the one opened.
                let fewer = rewrite::keep(&bytes, &(1..300).collect::<Vec<_>>()).unwrap();
                assert!(Mark::of(&bytes, at).unwrap().find(&fewer).is_none_or(|n| n + 1 == at && at == 299), "{kind:?}, page {at}");
                assert_eq!(same_page(&bytes, &fewer, at), Some(false));
            }
            assert_eq!(same_page(&bytes, &rewrite::keep(&bytes, &(0..300).rev().collect::<Vec<_>>()).unwrap(), 0), Some(false));
        }
    }

    /// Files made up to keep the program busy: thousands of directories with the same long lists,
    /// of blocks of no length, of the same large data, of one byte each or past the end, or with
    /// other tags of any length. To know a page, and to turn one, takes the work the size of the
    /// file is worth, whatever it says.
    #[test]
    fn made_up_files_end_soon() {
        for kind in [KINDS[0], KINDS[2]] {
            for (what, bytes) in made_up(kind, 2 << 20, 2000) {
                let start = std::time::Instant::now();
                let mark = Mark::of(&bytes, 1).unwrap();
                assert_eq!((mark.page, mark.several, mark.find(&bytes)), (None, true, Some(1)), "{kind:?}, {what}");
                // Written since, by one byte more: not known which it is.
                let after = [&bytes[..], &[0]].concat();
                assert_eq!(mark.find(&after), None, "{kind:?}, {what}");
                Mark { page: Some([0; 32]), ..mark }.find(&after);
                same_page(&bytes, &after, 1);
                let known = start.elapsed();
                let turned = rewrite::turn(&bytes, Turn::default().then(Op::Cw), Some(1)).map(|made| made.len());
                let took = start.elapsed();
                println!("{kind:?}, {what}, {} KB: known {known:?}, with the turn {took:?}, {turned:?}", bytes.len() >> 10);
                assert!(took.as_secs() < 20, "{kind:?}, {what}: {took:?}");
            }
        }
    }

    /// The files of `made_up_files_end_soon`: a zone of `size` bytes, that the tags of `count`
    /// directories point at.
    fn made_up(kind: Kind, size: usize, count: usize) -> Vec<(&'static str, Vec<u8>)> {
        let (zeros, all) = (vec![0; size], size as u64);
        // A length for each number of a list.
        let lengths = |v: u32| v.to_le_bytes().repeat(size / 4);
        let lists = |ty: u16, count: u64| [(273, ty, count, ZONE), (279, ty, count, ZONE)];
        let with = |more: &[Entry]| [&grey(256)[..5], more].concat();
        let and = |more: &[Entry]| [&grey(256)[..], more].concat();
        let same = |zone: &[u8], page: Vec<Entry>| raw(kind, zone, &vec![page; count]);
        let huge = if kind.big { u64::MAX } else { u64::from(u32::MAX) };
        let address = if kind.big { 16 } else { 4 };
        // As many tags as there are after those of the picture, and a long orientation.
        let tags: Vec<Entry> = and(&[(274, 1, all / 4, ZONE)]).into_iter().chain((1000..33000).map(|tag| (tag, 3, 1, 0))).collect();
        vec![
            ("lists of nothing", same(&zeros, with(&lists(4, all / 4)))),
            ("lists of nothing, in bytes", same(&zeros, with(&lists(1, all)))),
            ("tiles of nothing", same(&zeros, with(&[(324, 3, all / 2, ZONE), (325, 3, all / 2, ZONE)]))),
            ("blocks of a byte", same(&lengths(1), with(&lists(4, all / 4)))),
            ("blocks of half the zone", same(&lengths(size as u32 / 2), with(&lists(4, all / 4)))),
            ("the same data", same(&zeros, grey(all))),
            ("orientations", same(&zeros, and(&[(274, 1, all, ZONE)]))),
            ("tables of colours", same(&zeros, and(&[(320, 3, all / 2, ZONE)]))),
            ("bits", same(&zeros, [&grey(256)[..2], &[(258, 1, all, ZONE)], &grey(256)[3..]].concat())),
            ("maker notes", same(&zeros, and(&[(37500, 7, all, ZONE)]))),
            ("lists past the end", same(&zeros, with(&lists(4, huge)))),
            ("a block past the end", same(&zeros, with(&[(273, address, 1, huge), (279, address, 1, huge)]))),
            ("many tags", raw(kind, &zeros, &[tags.clone(), tags])),
        ]
    }

    /// The same, much larger: how long, and how much memory (`/usr/bin/time -v`).
    #[test]
    #[ignore = "a measure: EYECANSEE_TIFF_MB and EYECANSEE_TIFF_PAGES, in --release"]
    fn made_up_files_measured() {
        let number = |name| std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok());
        let (size, count) = (number("EYECANSEE_TIFF_MB").unwrap_or(64) << 20, number("EYECANSEE_TIFF_PAGES").unwrap_or(99_000));
        for kind in [KINDS[0], KINDS[2]] {
            for (what, bytes) in made_up(kind, size, count) {
                let start = std::time::Instant::now();
                let found = Mark::of(&bytes, 1).unwrap().find(&bytes);
                let known = start.elapsed();
                let turned = rewrite::turn(&bytes, Turn::default().then(Op::Cw), Some(1)).map(|made| made.len());
                println!("{kind:?}, {what}, {} MB: {found:?} in {known:?}, with the turn {:?}, {turned:?}", bytes.len() >> 20, start.elapsed());
            }
        }
    }
}
