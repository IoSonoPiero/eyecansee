//! The pages of TIFFs made here, tag by tag, in the four kinds of a TIFF: found, and written in a
//! new file. Every size, text and place is made up. What is written is read by the `tiff` crate
//! and by the program's own decoding, not by the code under test.

use std::io::Cursor;

use image::DynamicImage;
use tiff::decoder::Decoder;
use tiff::tags::Tag;

use super::rewrite::{Piece, check, join, keep, one, replace_page, turn, write};
use super::{Error, Kind, Page, pages, point_at};
use crate::transform::{Op, Turn};

const II: Kind = Kind { little: true, big: false };
const MM: Kind = Kind { little: false, big: false };
const BIG_II: Kind = Kind { little: true, big: true };
const BIG_MM: Kind = Kind { little: false, big: true };
const KINDS: [Kind; 4] = [II, MM, BIG_II, BIG_MM];

/// A directory to write: its tags (number, type, value), the strips or tiles of its picture, and
/// the directories under it, by the tag that points at them.
#[derive(Clone, Default)]
struct Dir {
    tags: Vec<(u16, u16, Value)>,
    blocks: Vec<Vec<u8>>,
    tiles: bool,
    under: Vec<(u16, Vec<Dir>)>,
}

#[derive(Clone)]
enum Value {
    Numbers(Vec<u64>),
    Bytes(Vec<u8>),
}

fn number(tag: u16, v: u64) -> (u16, u16, Value) {
    (tag, 4, Value::Numbers(vec![v]))
}

fn shorts(tag: u16, v: &[u64]) -> (u16, u16, Value) {
    (tag, 3, Value::Numbers(v.to_vec()))
}

fn text(tag: u16, v: &str) -> (u16, u16, Value) {
    (tag, 2, Value::Bytes([v.as_bytes(), b"\0"].concat()))
}

/// A picture of `w` × `h` with `samples` of `bits` each, its data in one strip, written with
/// `compression`.
fn picture((w, h): (u64, u64), (samples, bits): (u64, u64), compression: u64, data: Vec<u8>) -> Dir {
    let photometric = match (samples, bits) {
        (1, _) => 1,
        (4, _) => 5,
        _ => 2,
    };
    let tags = vec![number(256, w), number(257, h), shorts(258, &vec![bits; samples as usize]), shorts(259, &[compression]), shorts(262, &[photometric]), shorts(277, &[samples]), number(278, h)];
    Dir { tags, blocks: vec![data], ..Dir::default() }
}

/// A grey page of 4 × 3, every pixel `grey`.
fn grey(grey: u8) -> Dir {
    picture((4, 3), (1, 8), 1, vec![grey; 12])
}

impl Dir {
    fn with(mut self, tag: (u16, u16, Value)) -> Dir {
        self.tags.push(tag);
        self
    }

    fn holding(mut self, tag: u16, dirs: Vec<Dir>) -> Dir {
        self.under.push((tag, dirs));
        self
    }
}

/// The file of `dirs`, one after the other.
fn file(kind: Kind, dirs: &[Dir]) -> Vec<u8> {
    let mut out = if kind.little { b"II".to_vec() } else { b"MM".to_vec() };
    if kind.big {
        out.extend([43, 8, 0].iter().flat_map(|v| kind.bytes(*v, 2).unwrap()));
    } else {
        out.extend(kind.bytes(42, 2).unwrap());
    }
    let mut link = out.len();
    out.resize(link + kind.offset_size(), 0);
    for dir in dirs {
        let (at, next) = put(&mut out, kind, dir);
        out[link..link + kind.offset_size()].copy_from_slice(&kind.bytes(at, kind.offset_size()).unwrap());
        link = next;
    }
    out
}

/// `dir` at the end of `out`: where it is, and where the address of the next goes.
fn put(out: &mut Vec<u8>, kind: Kind, dir: &Dir) -> (u64, usize) {
    let slot = kind.offset_size();
    let address = if kind.big { 16 } else { 4 };
    let mut tags = dir.tags.clone();
    if !dir.blocks.is_empty() {
        let mut at = Vec::new();
        for block in &dir.blocks {
            at.push(out.len() as u64);
            out.extend(block);
        }
        let (offsets, counts) = if dir.tiles { (324, 325) } else { (273, 279) };
        tags.push((offsets, address, Value::Numbers(at)));
        tags.push((counts, 4, Value::Numbers(dir.blocks.iter().map(|b| b.len() as u64).collect())));
    }
    for (tag, dirs) in &dir.under {
        let at = dirs.iter().map(|d| put(out, kind, d).0).collect();
        tags.push((*tag, address, Value::Numbers(at)));
    }
    tags.sort_by_key(|t| t.0);
    let mut table = kind.bytes(tags.len() as u64, kind.count_size()).unwrap();
    for (tag, ty, value) in tags {
        let size = [1, 1, 2, 4, 4, 1, 1, 2, 4, 4, 4, 8, 4, 0, 0, 8, 8, 8][usize::from(ty) - 1];
        let (count, mut value) = match value {
            // A rational: two numbers for each.
            Value::Numbers(v) => (v.len() / if ty == 5 { 2 } else { 1 }, v.iter().flat_map(|v| kind.bytes(*v, size).unwrap()).collect()),
            Value::Bytes(v) => (v.len() / size, v),
        };
        if value.len() > slot {
            let at = out.len() as u64;
            out.extend(&value);
            value = kind.bytes(at, slot).unwrap();
        }
        value.resize(slot, 0);
        table.extend([kind.bytes(tag.into(), 2).unwrap(), kind.bytes(ty.into(), 2).unwrap(), kind.bytes(count as u64, slot).unwrap(), value].concat());
    }
    let at = out.len() as u64;
    out.extend(table);
    out.resize(out.len() + slot, 0);
    (at, out.len() - slot)
}

/// How the picture of `see_through` is cut in its file: one strip, one a row, or tiles.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Blocks {
    One,
    Rows,
    Tiles,
}

/// A TIFF in each of the four kinds, with a page of 20 × 3 for each of `pages`: what its channels
/// after the colours are (ExtraSamples; empty, no such tag) and the samples of its one pixel, of
/// `bits` each (32: the bits of a float).
pub(crate) fn see_through(cut: Blocks, bits: u64, pages: &[(&[u64], &[u64])]) -> Vec<Vec<u8>> {
    let page = |kind: Kind, (extra, pixel): &(&[u64], &[u64])| {
        let n = pixel.len();
        let (blocks, pixels) = match cut {
            Blocks::One => (1, 60),
            Blocks::Rows => (3, 20),
            Blocks::Tiles => (2, 16 * 16),
        };
        let one: Vec<u8> = pixel.iter().flat_map(|v| kind.bytes(*v, bits as usize / 8).unwrap()).collect();
        let mut tags = vec![number(256, 20), number(257, 3), shorts(258, &vec![bits; n]), shorts(259, &[1]), shorts(262, &[2]), shorts(277, &[n as u64])];
        match cut {
            Blocks::One => tags.push(number(278, 3)),
            Blocks::Rows => tags.push(number(278, 1)),
            Blocks::Tiles => tags.extend([number(322, 16), number(323, 16)]),
        }
        if !extra.is_empty() {
            tags.push(shorts(338, extra));
        }
        if bits == 32 {
            tags.push(shorts(339, &vec![3; n]));
        }
        Dir { tags, blocks: vec![one.repeat(pixels); blocks], tiles: matches!(cut, Blocks::Tiles), ..Dir::default() }
    };
    KINDS.map(|kind| file(kind, &pages.iter().map(|p| page(kind, p)).collect::<Vec<_>>())).to_vec()
}

/// `image`, in grey of 16 bits, as a big-endian TIFF compressed with PackBits.
pub(crate) fn big_endian_16(image: &DynamicImage) -> Vec<u8> {
    let grey = image.to_luma16();
    let row = |row: &[u16]| {
        let raw: Vec<u8> = row.iter().flat_map(|v| v.to_be_bytes()).collect();
        raw.chunks(128).flat_map(|c| [&[c.len() as u8 - 1][..], c].concat()).collect::<Vec<_>>()
    };
    let data = grey.as_raw().chunks(grey.width() as usize).flat_map(row).collect();
    file(MM, &[picture((grey.width().into(), grey.height().into()), (1, 16), 32773, data)])
}

/// The II TIFF `bytes`, its directory `n` marked as a small copy (NewSubfileType, in place of
/// the tag before the width, which is the first).
pub(crate) fn reduced(bytes: Vec<u8>, n: usize) -> Vec<u8> {
    let at = read(&bytes).list[n].at as usize;
    let count = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let end = at + 2 + 12 * usize::from(count);
    // Written again at the end of the file, one entry longer.
    let mut out = bytes;
    let to = out.len() as u32;
    let table = [&(count + 1).to_le_bytes()[..], &[254, 0, 4, 0, 1, 0, 0, 0, 1, 0, 0, 0], &out[at + 2..end + 4]].concat();
    out.extend(table);
    let link = if n == 0 { 4 } else { links(&out, II)[n - 1] };
    out[link..link + 4].copy_from_slice(&to.to_le_bytes());
    out
}

fn read(bytes: &[u8]) -> super::Pages {
    pages(&mut Cursor::new(bytes)).unwrap()
}

/// The `tiff` crate at the page `page` of `bytes`.
fn at_page(bytes: &[u8], page: usize) -> Decoder<Cursor<Vec<u8>>> {
    let mut b = bytes.to_vec();
    point_at(&mut b, read(bytes).list[page].at).unwrap();
    Decoder::new(Cursor::new(b)).unwrap()
}

/// The strips or tiles of the page `page`, as they are in the file.
pub(crate) fn blocks(bytes: &[u8], page: usize) -> Vec<Vec<u8>> {
    let mut d = at_page(bytes, page);
    let tiles = d.find_tag(Tag::TileOffsets).unwrap().is_some();
    let (offsets, counts) = if tiles { (Tag::TileOffsets, Tag::TileByteCounts) } else { (Tag::StripOffsets, Tag::StripByteCounts) };
    let (at, counts) = (d.get_tag_u64_vec(offsets).unwrap(), d.get_tag_u64_vec(counts).unwrap());
    at.iter().zip(counts).map(|(at, n)| bytes[*at as usize..(*at + n) as usize].to_vec()).collect()
}

/// Every tag of the page `page` but the addresses, with its value: the text the crate gives.
pub(crate) fn tags(bytes: &[u8], page: usize) -> Vec<(u16, String)> {
    let mut d = at_page(bytes, page);
    let mut all: Vec<_> = d.tag_iter().map(Result::unwrap).map(|(tag, v)| (tag.to_u16(), format!("{v:?}"))).collect();
    all.retain(|t| ![273, 324, 330, 513, 34665, 34853].contains(&t.0));
    all.sort();
    all
}

pub(crate) fn decoded(bytes: &[u8], page: usize) -> DynamicImage {
    let mut b = bytes.to_vec();
    point_at(&mut b, read(bytes).list[page].at).unwrap();
    crate::decode::decode_full(&b, "page.tif").unwrap()
}

/// The first pixel of each page, grey.
fn greys(bytes: &[u8]) -> Vec<u8> {
    (0..read(bytes).list.len()).map(|n| decoded(bytes, n).to_luma8().get_pixel(0, 0)[0]).collect()
}

const REDUCED: (u16, u64) = (254, 1);
const MASK: (u16, u64) = (254, 4);

fn marked(dir: Dir, (tag, v): (u16, u64)) -> Dir {
    dir.with(number(tag, v))
}

/// Each directory that is not a small copy or a mask is a page, in the four kinds of a TIFF; the
/// others go with the page before them, those at the start with the first.
#[test]
fn pages_without_small_copies_and_masks() {
    for kind in KINDS {
        let dirs = [marked(grey(1), REDUCED), marked(grey(10), (254, 2)), marked(grey(2), REDUCED), marked(grey(3), MASK), grey(20), marked(grey(4), (255, 2)), marked(grey(30), (255, 3))];
        let bytes = file(kind, &dirs);
        let p = read(&bytes);
        assert_eq!(p.list.iter().map(|p| p.beside.len()).collect::<Vec<_>>(), [3, 1, 0], "{kind:?}");
        assert!(!p.cut && p.first == p.list[0].beside[0], "{kind:?}");
        assert_eq!(greys(&bytes), [10, 20, 30], "{kind:?}");
        assert!(super::is_paged(&bytes, "a.jpg") && super::is_paged(&bytes, "a.tif") && !super::is_paged(&bytes, "a.dng"), "{kind:?}");
        // One page with its small copy is one page; nothing but small copies, the first.
        let one = file(kind, &[grey(10), marked(grey(2), REDUCED)]);
        assert!(read(&one).list.len() == 1 && !super::is_paged(&one, "a.tif"));
        let small = file(kind, &[marked(grey(1), REDUCED), marked(grey(2), REDUCED)]);
        assert_eq!(read(&small).list, [Page { at: read(&small).first, beside: vec![read(&small).list[0].beside[0]] }]);
    }
    assert_eq!(pages(&mut Cursor::new(b"\x89PNG\r\n\x1a\n")).unwrap_err(), Error::NotTiff);
    assert_eq!(pages(&mut Cursor::new(b"")).unwrap_err(), Error::NotTiff);
    assert_eq!(pages(&mut Cursor::new(b"II*\0\0\0\0\0")).unwrap_err(), Error::NoPages);
    assert_eq!(pages(&mut Cursor::new(b"II*\0\x08")).unwrap_err(), Error::Cut);
}

/// Where the address of the directory after each page is in `bytes`.
fn links(bytes: &[u8], kind: Kind) -> Vec<usize> {
    let entries = |at: usize| kind.number(&bytes[at..at + kind.count_size()]) as usize;
    read(bytes).list.iter().map(|p| p.at as usize).map(|at| at + kind.count_size() + entries(at) * kind.entry_size()).collect()
}

/// A chain of directories that goes round, over itself or past the end, and a file cut short: the
/// pages that are there are found, one can be taken out, and nothing writes the whole file again
/// with less than it had.
#[test]
fn broken_chains_end_and_are_not_written() {
    for kind in KINDS {
        let whole = file(kind, &[grey(10), grey(20), grey(30)]);
        let (at, links) = (read(&whole).list.iter().map(|p| p.at).collect::<Vec<_>>(), links(&whole, kind));
        let to = |link: usize, at: u64| {
            let mut b = whole.clone();
            b[link..link + kind.offset_size()].copy_from_slice(&kind.bytes(at, kind.offset_size()).unwrap());
            b
        };
        let huge = if kind.big { u64::MAX - 3 } else { u64::from(u32::MAX) - 3 };
        let broken = [
            ("round to the first", to(links[2], at[0]), 3),
            ("to itself", to(links[0], at[0]), 1),
            ("over the second", to(links[1], at[1] + 2), 2),
            ("past the end", to(links[1], whole.len() as u64 + 9), 2),
            ("far past the end", to(links[1], huge), 2),
            ("cut", whole[..at[2] as usize + 5].to_vec(), 2),
        ];
        for (what, bytes, there) in broken {
            let p = read(&bytes);
            assert!(p.cut && p.list.len() == there, "{kind:?}, {what}: {p:?}");
            assert_eq!(keep(&bytes, &[0]), Err(Error::Cut), "{what}");
            assert_eq!(turn(&bytes, Turn::default().then(Op::Cw), None), Err(Error::Cut), "{what}");
            assert_eq!(replace_page(&bytes, 0, &whole), Err(Error::Cut), "{what}");
            assert_eq!(join(&[whole.clone(), bytes.clone()]), Err(Error::Cut), "{what}");
            assert_eq!(check(&bytes, there), Err(Error::Cut), "{what}");
            assert_eq!(greys(&one(&bytes, 0).unwrap()), [10], "{what}");
            assert_eq!(one(&bytes, there), Err(Error::NoSuchPage(there)), "{what}");
        }
        // A first directory that is not there, or says it has more entries than any.
        assert_eq!(pages(&mut Cursor::new(&whole[..at[0] as usize + 3])).unwrap_err(), Error::Cut);
        let mut many = whole.clone();
        many[at[0] as usize..at[0] as usize + kind.count_size()].fill(0xFF);
        assert_eq!(pages(&mut Cursor::new(&many)).unwrap_err(), Error::Cut);
    }
}

/// More directories than any document has: an error, not a thread kept for long.
#[test]
fn directories_have_a_ceiling() {
    let most = super::MOST_DIRECTORIES;
    // Each of one entry, of a type of no use here: 18 bytes.
    let of = |n: usize| {
        let mut b = b"II*\0\x08\0\0\0".to_vec();
        for k in 1..=n {
            let next = if k == n { 0 } else { 8 + 18 * k as u32 };
            b.extend([&[1, 0, 0, 1, 3, 0, 1, 0, 0, 0, 1, 0, 0, 0][..], &next.to_le_bytes()].concat());
        }
        b
    };
    assert_eq!(read(&of(most)).list.len(), most);
    assert_eq!(pages(&mut Cursor::new(of(most + 1))).unwrap_err(), Error::TooLarge);
}

/// Three rows of 8 white pixels in the G4 of a fax: each as the one above (V0, one bit), then the
/// end of the page.
const G4: [u8; 4] = [0b1110_0000, 0b0000_0010, 0b0000_0000, 0b0010_0000];

/// Pages of every kind a scanner or a program writes: in black and white, a fax, CMYK, 16 bits,
/// tiles, more strips, an old JPEG whole at one address.
fn of_every_kind(kind: Kind) -> Vec<(&'static str, Dir)> {
    let deep = [0x1234u64, 0xABCD, 0x0102, 0xFFFE].iter().flat_map(|v| kind.bytes(*v, 2).unwrap()).collect::<Vec<_>>();
    let mut tiles = picture((20, 16), (1, 8), 1, Vec::new());
    tiles.tags.retain(|t| t.0 != 278);
    (tiles.tiles, tiles.blocks) = (true, vec![vec![70; 256], vec![80; 256]]);
    let mut strips = picture((4, 3), (1, 8), 1, Vec::new());
    strips.tags.retain(|t| t.0 != 278);
    strips.blocks = vec![vec![1, 2, 3, 4], vec![5, 6, 7, 8], vec![9, 10, 11, 12]];
    vec![
        ("black and white", picture((12, 3), (1, 1), 1, vec![0xF0, 0x0F, 0x55, 0x50, 0xAA, 0xA0])),
        ("fax", picture((8, 3), (1, 1), 4, G4.to_vec()).with((282, 5, Value::Numbers(vec![204, 1]))).with((283, 5, Value::Numbers(vec![98, 1])))),
        ("CMYK", picture((2, 2), (4, 8), 1, (0..16).map(|n| n * 16).collect())),
        ("16 bits", picture((2, 2), (1, 16), 1, deep)),
        ("tiles", tiles.with(number(322, 16)).with(number(323, 16))),
        ("strips", strips.with(number(278, 1))),
        ("LZW and a predictor", picture((4, 3), (1, 16), 5, vec![0x80, 7, 7, 7, 9]).with(shorts(317, &[2]))),
    ]
}

/// The data of every kind of page are the same bytes in the new file, compressed or not, with the
/// same tags; the pages are read as before.
#[test]
fn data_and_tags_kept_byte_for_byte() {
    for kind in KINDS {
        let (names, dirs): (Vec<_>, Vec<_>) = of_every_kind(kind).into_iter().unzip();
        let whole = file(kind, &dirs);
        let again = keep(&whole, &(0..dirs.len()).collect::<Vec<_>>()).unwrap();
        assert_eq!(&again[..4], &whole[..4], "the kind of file");
        for (n, name) in names.iter().enumerate() {
            let alone = one(&whole, n).unwrap();
            for (file, page) in [(&again, n), (&alone, 0)] {
                assert_eq!(blocks(file, page), dirs[n].blocks, "{kind:?}, {name}");
                assert_eq!(tags(file, page), tags(&whole, n), "{kind:?}, {name}");
                if !name.starts_with("LZW") {
                    assert_eq!(decoded(file, page), decoded(&whole, n), "{kind:?}, {name}");
                }
            }
        }
        // An old JPEG: its whole picture, and its strips inside it.
        let mut old = picture((8, 8), (1, 8), 6, vec![1, 2, 3, 4, 5]);
        old.tags.push((900, 7, Value::Bytes(vec![0; 300])));
        let mut bytes = file(kind, &[old.clone().with(number(513, if kind.big { 16 } else { 8 })).with(number(514, 5))]);
        let made = one(&bytes, 0).unwrap();
        let at = at_page(&made, 0).get_tag_u64(Tag::Unknown(513)).unwrap() as usize;
        assert_eq!(made[at..at + 5], [1, 2, 3, 4, 5]);
        bytes = file(kind, &[old.with(number(519, 8))]);
        assert_eq!(one(&bytes, 0), Err(Error::Unsupported(519)));
    }
}

/// A made-up camera's directories under a page: EXIF with its interoperability, a place that does
/// not exist, two small copies in a SubIFDs.
fn with_under(kind: Kind, dir: Dir) -> Dir {
    let long: Vec<u64> = (1..40).collect();
    let exif = Dir { tags: vec![text(37510, "made-up comment"), (33434, 5, Value::Numbers(vec![1, 250])), (37500, 7, Value::Bytes(b"Apple iOS\0 made-up note".to_vec()))], ..Dir::default() };
    let exif = exif.holding(40965, vec![Dir { tags: vec![text(1, "R98")], ..Dir::default() }]);
    let gps = Dir { tags: vec![text(1, "N"), (2, 5, Value::Numbers(vec![1, 1, 2, 1, 3, 1]))], ..Dir::default() };
    let small = |grey| marked(picture((2, 2), (1, 8), 1, vec![grey; 4]), REDUCED);
    let dir = dir.with(shorts(700 + 1, &long)).with((34675, 7, Value::Bytes(vec![9; 77])));
    dir.holding(34665, vec![exif]).holding(34853, vec![gps]).holding(330, vec![small(50), small(60)]).with((33723, 4, Value::Bytes(if kind.little { b"iptcdata".to_vec() } else { b"IPTCDATA".to_vec() })))
}

/// EXIF, place, interoperability and the pictures under a page go with it.
#[test]
fn directories_under_a_page_go_with_it() {
    for kind in KINDS {
        let whole = file(kind, &[grey(10), with_under(kind, grey(20))]);
        let made = one(&whole, 1).unwrap();
        assert_eq!(tags(&made, 0), tags(&whole, 1), "{kind:?}");
        if !kind.big {
            let exif = |bytes: &[u8], n: usize| {
                let mut b = bytes.to_vec();
                point_at(&mut b, read(bytes).list[n].at).unwrap();
                let e = exif::Reader::new().read_raw(b).unwrap();
                let mut all: Vec<_> = e.fields().filter(|f| ![273, 330].contains(&f.tag.number())).map(|f| format!("{:?} {:?} {}", f.tag, f.ifd_num, f.display_value())).collect();
                all.sort();
                all
            };
            let (before, after) = (exif(&whole, 1), exif(&made, 0));
            assert_eq!(after, before, "{kind:?}");
            assert!(["Exif, 37510", "Exif, 37500", "Gps, 2", "Interop, 1"].iter().all(|t| after.iter().any(|f| f.contains(t))), "{after:?}");
        }
        for (n, grey) in [50, 60].into_iter().enumerate() {
            let at = at_page(&made, 0).get_tag_u64_vec(Tag::SubIfd).unwrap()[n];
            let mut b = made.clone();
            point_at(&mut b, at).unwrap();
            assert_eq!(crate::decode::decode_full(&b, "a.tif").unwrap().to_luma8().as_raw(), &vec![grey; 4], "{kind:?}");
        }
        assert!(crate::binary::find(&made, if kind.little { b"iptcdata" } else { b"IPTCDATA" }).is_some());
    }
}

/// A maker note that counts from the start of its file points at the wrong bytes in another one:
/// left out, as in the files the program writes otherwise.
#[test]
fn maker_note_of_the_old_file_left_out() {
    let exif = |note: &[u8]| Dir { tags: vec![text(37510, "kept"), (37500, 7, Value::Bytes(note.to_vec()))], ..Dir::default() };
    for (note, kept) in [(&b"Apple iOS\0 made-up"[..], true), (b"made-up offsets", false)] {
        let made = one(&file(II, &[grey(10).holding(34665, vec![exif(note)])]), 0).unwrap();
        assert_eq!(crate::binary::find(&made, note).is_some(), kept);
        assert!(crate::binary::find(&made, b"kept").is_some());
    }
}

/// A page left out is nowhere in the new file: not its pixels, its texts, its small copy, what is
/// under it; the others are as they were. What several pages share is there once.
#[test]
fn page_left_out_is_gone_from_the_bytes() {
    let secret = |n: u8| picture((4, 4), (1, 8), 1, [b"SECRETPIXELS".as_slice(), &[n; 4]].concat()).with(text(270, "SECRETTEXT here"));
    let hidden = secret(1).holding(34665, vec![Dir { tags: vec![text(37510, "SECRETEXIF in it")], ..Dir::default() }]);
    let small = marked(secret(2), REDUCED);
    for kind in KINDS {
        let whole = file(kind, &[grey(10), hidden.clone(), small.clone(), grey(30)]);
        let made = keep(&whole, &[0, 2]).unwrap();
        assert_eq!(greys(&made), [10, 30]);
        assert!(crate::binary::find(&whole, b"SECRETEXIF").is_some() && crate::binary::find(&made, b"SECRET").is_none(), "{kind:?}");
        assert_eq!(greys(&keep(&whole, &[2, 0]).unwrap()), [30, 10], "in the order asked");
        assert_eq!(keep(&whole, &[0, 3]), Err(Error::NoSuchPage(3)));
        assert_eq!(keep(&whole, &[]), Err(Error::NoPages));
        // The page with its small copy.
        assert_eq!(read(&one(&whole, 1).unwrap()).list[0].beside.len(), 1);
    }
    let profile = vec![7u8; 5000];
    let whole = file(II, &[grey(1).with((34675, 7, Value::Bytes(profile.clone())))]);
    let made = write(&[Piece { file: &whole, page: 0, turn: Turn::default() }; 50]).unwrap();
    assert!(made.len() < profile.len() + 50 * 200, "{} bytes", made.len());
}

/// Files of the two byte orders together: numbers and pixels of more than 8 bits turned round, in
/// the order of the pages that cannot be when some are compressed; an error when they cannot.
#[test]
fn both_byte_orders_in_one_file() {
    let deep = |kind| file(kind, &[of_every_kind(kind).swap_remove(3).1, with_under(kind, grey(20))]);
    let lzw = |kind| file(kind, &[of_every_kind(kind).swap_remove(6).1]);
    for (a, b) in [(II, MM), (MM, II), (II, BIG_MM), (BIG_II, MM), (MM, BIG_MM)] {
        let made = join(&[deep(a), deep(b)]).unwrap();
        assert_eq!(made[..2], deep(a)[..2], "{a:?} {b:?}: the order of the first");
        assert_eq!(super::is_tiff(&made).then_some(made[2].max(made[3])), Some(if a.big || b.big { 43 } else { 42 }));
        for page in 0..4 {
            assert_eq!(decoded(&made, page), decoded(&deep(II), page % 2), "{a:?} {b:?}, {page}");
        }
        let mut said = tags(&made, 3);
        said.retain(|t| t.0 != 33723);
        assert!(said.iter().all(|t| tags(&deep(b), 1).contains(t)), "{said:?}");
        // Of the second file too, whose own words are written in its order.
        let words: &[u8] = if b.little { b"iptcdata" } else { b"IPTCDATA" };
        assert!(crate::binary::find(&made, words).is_some(), "{a:?} {b:?}: IPTC turned round");
    }
    let made = join(&[deep(II), lzw(MM)]).unwrap();
    assert_eq!(&made[..2], b"MM");
    assert_eq!(decoded(&made, 0), decoded(&deep(II), 0));
    assert_eq!(join(&[lzw(II), lzw(MM)]), Err(Error::ByteOrder));
    // The page of an editor, in this computer's order, in a file of the other.
    assert_eq!(&replace_page(&deep(MM), 0, &deep(II)[..]).unwrap_err(), &Error::Check { expected: 1, found: 2 });
    let new = one(&deep(II), 0).unwrap();
    let made = replace_page(&deep(MM), 1, &new).unwrap();
    assert_eq!((&made[..2], decoded(&made, 1), read(&made).list.len()), (&b"MM"[..], decoded(&new, 0), 2));
    assert_eq!(replace_page(&deep(MM), 2, &new), Err(Error::NoSuchPage(2)));
}

/// The new page takes the place of the old one, whose pixels and small copy go; its tag of a
/// small copy, if it had one, does not leave the file with a page less.
#[test]
fn page_replaced_the_others_kept() {
    let whole = file(II, &[grey(10), grey(20), marked(grey(21), REDUCED), grey(30)]);
    let made = replace_page(&whole, 1, &file(MM, &[marked(grey(99), REDUCED)])).unwrap();
    assert_eq!(greys(&made), [10, 99, 30]);
    assert!(read(&made).list.iter().all(|p| p.beside.is_empty()));
    for (page, before) in [(0, 0), (2, 2)] {
        assert_eq!((tags(&made, page), blocks(&made, page)), (tags(&whole, before), blocks(&whole, before)));
    }
}

/// The new file is written in the room it takes, not in one doubled each time it is full: writing
/// a TIFF of 2 GB again could ask for 4. A page of 1000 × 2100 in 35 strips.
#[test]
fn the_new_file_takes_its_own_room() {
    let tags = vec![number(256, 1000), number(257, 2100), shorts(258, &[8]), shorts(259, &[1]), shorts(262, &[1]), shorts(277, &[1]), number(278, 60)];
    let whole = file(II, &[Dir { tags, blocks: vec![vec![7; 60_000]; 35], ..Dir::default() }, grey(10)]);
    for (what, pieces) in [("both pages", vec![0, 1]), ("the large one", vec![0])] {
        let (made, most) = crate::test_alloc::peak(|| keep(&whole, &pieces).unwrap());
        assert_eq!(decoded(&made, 0).width(), 1000);
        assert!(most < made.len() * 5 / 4, "{what}: {most} bytes for a file of {}", made.len());
    }
    let (made, most) = crate::test_alloc::peak(|| keep(&whole, &[1]).unwrap());
    assert!(most < whole.len() / 4, "the small one: {most} bytes for a file of {}", made.len());
}

/// Every flip and quarter turn, over every orientation a page has: the page shown is the one
/// turned, its data the same bytes, the other pages as they were. The XMP says the same.
#[test]
fn turn_goes_over_the_orientation_there() {
    let uneven = || picture((3, 2), (1, 8), 1, vec![10, 60, 110, 160, 210, 250]);
    let xmp = |n: u64| format!("<x tiff:Orientation=\"{n}\" made=\"up\"/>");
    for kind in [II, MM, BIG_MM] {
        for own in 0..=8u64 {
            let page = if own == 0 { uneven() } else { uneven().with(shorts(274, &[own])).with((700, 1, Value::Bytes(xmp(own).into_bytes()))) };
            let whole = file(kind, &[page.clone(), marked(grey(5), REDUCED), page.clone(), grey(30)]);
            for op in [Op::FlipH, Op::FlipV, Op::Cw, Op::Ccw, Op::Half] {
                let by = Turn::default().then(op);
                let mut want = decoded(&whole, 0);
                by.apply(&mut want);
                let only = turn(&whole, by, Some(0)).unwrap();
                assert_eq!(decoded(&only, 0), want, "{kind:?}, {own}, {op:?}");
                for page in [1, 2] {
                    assert_eq!((decoded(&only, page), tags(&only, page)), (decoded(&whole, page), tags(&whole, page)), "{own}, {op:?}: page {page} changed");
                }
                assert_eq!(blocks(&only, 0), blocks(&whole, 0));
                let all = turn(&whole, by, None).unwrap();
                assert!((0..2).all(|n| decoded(&all, n) == want), "{own}, {op:?}");
                if own != 0 {
                    let o = at_page(&all, 0).get_tag_u64(Tag::Orientation).unwrap();
                    assert!(crate::binary::find(&all, xmp(o).as_bytes()).is_some(), "{own}, {op:?}: the XMP says another");
                }
            }
        }
        let whole = file(kind, &[grey(1)]);
        assert_eq!(turn(&whole, Turn::default().then(Op::Cw), Some(1)), Err(Error::NoSuchPage(1)));
    }
}

/// A Group 3 fax, that only ImageMagick reads: turned, it is shown as any other page turned, not
/// upside down.
#[test]
#[cfg(feature = "magick")]
fn turned_fax_shown_as_turned() {
    // Each row after its end-of-line mark: 1 white, 7 black and 8 white pixels, or 16 white.
    let page = |kind| {
        let row = "000000000001".to_string() + "000111" + "00011" + "10011";
        let blank = "000000000001".to_string() + "101010";
        let bits = [row.clone(), row, blank.clone(), blank.clone(), blank].concat();
        let data = bits.as_bytes().chunks(8).map(|b| (0..8).fold(0, |n, i| n << 1 | u8::from(b.get(i) == Some(&b'1')))).collect();
        let dir = picture((16, 5), (1, 1), 3, data);
        file(kind, &[grey(10), Dir { tags: dir.tags.into_iter().map(|t| if t.0 == 262 { shorts(262, &[0]) } else { t }).collect(), ..dir }])
    };
    // Not a BigTIFF: ImageMagick is not let read one of this kind (`magick_policy`).
    for kind in [II, MM] {
        let whole = page(kind);
        let upright = decoded(&whole, 1).to_luma8();
        let black: Vec<_> = upright.enumerate_pixels().filter(|p| p.2[0] < 128).map(|p| (p.0, p.1)).collect();
        assert_eq!(black, (0..2).flat_map(|y| (1..8).map(move |x| (x, y))).collect::<Vec<_>>(), "the page made here");
        for op in [Op::FlipH, Op::FlipV, Op::Cw, Op::Ccw, Op::Half] {
            let by = Turn::default().then(op);
            let mut want = decoded(&whole, 1);
            by.apply(&mut want);
            assert!(decoded(&turn(&whole, by, Some(1)).unwrap(), 1) == want, "{kind:?}, {op:?}");
        }
    }
}

/// TPYCC: a YCbCr picture not compressed as a JPEG, that only ImageMagick reads: its Orientation
/// was applied twice, so one turned and saved showed the wrong way up. Each corner of a colour of
/// its own; with one colour for each pixel and with one for four, not compressed and in Zip.
#[test]
#[cfg(feature = "magick")]
fn turned_ycbcr_shown_as_turned() {
    // Red, green, blue and grey as Y, Cb, Cr (made up, near enough).
    let corner = |x: usize, y: usize| [[76u8, 85, 255], [150, 44, 21], [29, 255, 107], [200, 128, 128]][usize::from(x >= 8) + 2 * usize::from(y >= 4)];
    let each: Vec<u8> = (0..8).flat_map(|y| (0..16).flat_map(move |x| corner(x, y))).collect();
    // Of each 2 × 2 pixels their four greys, then the two colours.
    let four: Vec<u8> = (0..4).flat_map(|y| (0..8).flat_map(move |x| { let [l, cb, cr] = corner(2 * x, 2 * y); [l, l, l, l, cb, cr] })).collect();
    let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut zip, &each).unwrap();
    for (what, by, compression, data) in [("each", 1, 1, each), ("four", 2, 1, four), ("Zip", 1, 8, zip.finish().unwrap())] {
        let mut dir = picture((16, 8), (3, 8), compression, data).with(shorts(530, &[by, by]));
        dir.tags.iter_mut().filter(|t| t.0 == 262).for_each(|t| *t = shorts(262, &[6]));
        for kind in [II, MM] {
            let whole = file(kind, &[dir.clone()]);
            let upright = decoded(&whole, 0);
            let [red, green, blue] = [(2, 1), (13, 1), (2, 6)].map(|(x, y)| upright.to_rgb8().get_pixel(x, y).0);
            assert!(red[0] > 200 && red[1] < 60 && green[1] > 200 && green[0] < 60 && blue[2] > 200 && blue[0] < 60, "{what}, the picture made here: {red:?} {green:?} {blue:?}");
            for op in [Op::FlipH, Op::FlipV, Op::Cw, Op::Ccw, Op::Half] {
                let by = Turn::default().then(op);
                let mut want = upright.clone();
                by.apply(&mut want);
                let turned = turn(&whole, by, None).unwrap();
                assert!(decoded(&turned, 0) == want, "{what}, {kind:?}, {op:?}");
                // Turned back too: the two orientations one over the other.
                assert!(decoded(&turn(&turned, Turn::default().then(op), None).unwrap(), 0) == { by.apply(&mut want); want }, "{what}, {kind:?}, {op:?} twice");
            }
        }
    }
}

/// The number of each page and how many they are (tag 297) are those of the new file.
#[test]
fn page_numbers_made_anew() {
    let whole = file(II, &[grey(1).with(shorts(297, &[0, 3])), grey(2).with(shorts(297, &[1, 3])), grey(3)]);
    let made = keep(&whole, &[1, 2]).unwrap();
    assert_eq!(at_page(&made, 0).get_tag_u64_vec(Tag::Unknown(297)).unwrap(), [0, 2]);
    assert!(at_page(&made, 1).find_tag(Tag::Unknown(297)).unwrap().is_none());
}

/// Tags that point past the end, ask for any memory, go round or point at the same data again and
/// again: an error, soon, with no more memory than the file is worth.
#[test]
fn made_up_addresses_are_errors() {
    let ty = |kind: Kind| if kind.big { 16 } else { 4 };
    for kind in KINDS {
        let size = kind.offset_size() as u32;
        let huge = if kind.big { u64::MAX } else { u64::from(u32::MAX) };
        let mut no_counts = grey(1);
        (no_counts.blocks, no_counts.tags) = (Vec::new(), [no_counts.tags, vec![number(273, 8)]].concat());
        let mut fewer = no_counts.clone();
        fewer.tags.push((279, 4, Value::Numbers(vec![1, 2, 3])));
        let mut past = no_counts.clone();
        past.tags.push((279, ty(kind), Value::Numbers(vec![huge])));
        for (what, dir, want) in [("no lengths", no_counts, Error::Unsupported(273)), ("fewer lengths", fewer, Error::Cut), ("past the end", past, Error::Cut)] {
            assert_eq!(one(&file(kind, &[dir]), 0), Err(want), "{kind:?}, {what}");
        }
        for tag in [330, 34665, 34853] {
            let bytes = file(kind, &[grey(1).with((tag, ty(kind), Value::Numbers(vec![huge - 1])))]);
            assert_eq!(one(&bytes, 0), Err(Error::Cut), "{kind:?}, {tag}");
            // The directory under the page is the page.
            let mut round = file(kind, &[grey(1).with((tag, ty(kind), Value::Numbers(vec![0x55AA_55AA])))]);
            let (at, mark) = (read(&round).first, kind.bytes(0x55AA_55AA, size as usize).unwrap());
            let field = crate::binary::find(&round, &mark).unwrap();
            round[field..field + size as usize].copy_from_slice(&kind.bytes(at, size as usize).unwrap());
            assert_eq!(one(&round, 0), Err(Error::Cut), "{kind:?}, {tag} goes round");
        }
        // A text of the largest length there is.
        let mut long = file(kind, &[grey(1).with(text(270, "made-up text of some length"))]);
        let entry = crate::binary::find(&long, &[kind.bytes(270, 2).unwrap(), kind.bytes(2, 2).unwrap()].concat()).unwrap();
        long[entry + 4..entry + 4 + size as usize].fill(0xFF);
        assert_eq!(one(&long, 0), Err(Error::Cut), "{kind:?}");
        // 60000 strips, each nearly the whole file, one byte after the other.
        let mut many = grey(1);
        many.blocks.clear();
        many.tags.push((273, 4, Value::Numbers((8..60008).collect())));
        many.tags.push((279, 4, Value::Numbers(vec![400_000; 60000])));
        assert_eq!(one(&file(kind, &[many]), 0), Err(Error::TooLarge), "{kind:?}");
    }
}

/// `dir`, its strips or tiles said to be `lengths` long, whatever is there; at address 0 with
/// `nowhere`.
fn said_long(kind: Kind, dir: &Dir, lengths: &[u64], nowhere: bool) -> Vec<u8> {
    let mut bytes = file(kind, std::slice::from_ref(dir));
    let (offsets, counts) = if dir.tiles { (324, 325) } else { (273, 279) };
    let at = read(&bytes).first as usize + kind.count_size();
    let mut set = |tag: u16, numbers: &[u64]| {
        let entry = (0..).map(|n| at + n * kind.entry_size()).find(|e| kind.number(&bytes[*e..e + 2]) == u64::from(tag)).unwrap();
        let size = if kind.number(&bytes[entry + 2..entry + 4]) == 16 { 8 } else { 4 };
        let value = entry + 4 + kind.offset_size();
        let start = if size * numbers.len() > kind.offset_size() { kind.number(&bytes[value..value + kind.offset_size()]) as usize } else { value };
        for (n, v) in numbers.iter().enumerate() {
            bytes[start + n * size..start + (n + 1) * size].copy_from_slice(&kind.bytes(*v, size).unwrap());
        }
    };
    set(counts, lengths);
    if nowhere {
        set(offsets, &vec![0; lengths.len()]);
    }
    bytes
}

/// Strips and tiles whose data are in the file but not all said by their lengths (none, too short
/// for a picture without compression), or fewer than the picture has: some readers find the rest
/// by the measures, and it would not be in the new file. Refused, by the pages and by what is
/// beside and under them; a tile at no address and of no length is an empty one, and stays.
#[test]
fn data_not_said_by_the_lengths_are_not_left_out_unsaid() {
    let of = |name| of_every_kind(II).into_iter().find(|d| d.0 == name).unwrap().1;
    let without = |mut dir: Dir, tag| {
        dir.tags.retain(|t| t.0 != tag);
        dir
    };
    let (strips, tiles, fax) = (of("strips"), of("tiles"), of("fax"));
    let refused = [
        ("no length", grey(9), &[0][..], Error::Unsupported(279)),
        ("no length of a fax", fax.clone(), &[0][..], Error::Unsupported(279)),
        ("a strip without", strips.clone(), &[4, 0, 4][..], Error::Unsupported(279)),
        ("a tile without", tiles.clone(), &[256, 0][..], Error::Unsupported(325)),
        ("a strip short", grey(9), &[11][..], Error::Unsupported(279)),
        ("the last short", strips.clone(), &[4, 4, 3][..], Error::Unsupported(279)),
        ("a tile short", tiles.clone(), &[255, 256][..], Error::Unsupported(325)),
        ("CMYK short", of("CMYK"), &[15][..], Error::Unsupported(279)),
        ("1 bit short", of("black and white"), &[5][..], Error::Unsupported(279)),
        ("one strip said, three there", without(strips.clone(), 278), &[4, 4, 4][..], Error::Unsupported(279)),
    ];
    let cw = Turn::default().then(Op::Cw);
    for (what, dir, lengths, want) in refused {
        for kind in KINDS {
            let bytes = said_long(kind, &dir, lengths, false);
            for made in [one(&bytes, 0), keep(&bytes, &[0]), turn(&bytes, cw, None), join(&[bytes.clone(), bytes.clone()])] {
                assert_eq!(made, Err(want.clone()), "{kind:?}, {what}");
            }
        }
    }
    for kind in KINDS {
        // Two strips of three.
        let mut two = strips.clone();
        two.blocks.pop();
        assert_eq!(one(&file(kind, &[two]), 0), Err(Error::Cut), "{kind:?}");
        // Beside a page, and under it.
        let short = marked(picture((4, 3), (1, 8), 1, vec![1; 11]), REDUCED);
        assert_eq!(one(&file(kind, &[grey(1), short.clone()]), 0), Err(Error::Unsupported(279)), "{kind:?}, beside");
        assert_eq!(one(&file(kind, &[grey(1).holding(330, vec![short])]), 0), Err(Error::Unsupported(279)), "{kind:?}, under");
        // Addresses of a type nobody knows: skipped, they left a page without its picture.
        let mut odd = grey(1);
        odd.blocks.clear();
        odd.tags.push((273, 14, Value::Numbers(Vec::new())));
        assert_eq!(one(&file(kind, &[odd]), 0), Err(Error::Unsupported(273)), "{kind:?}, type");
        // Empty tiles; more in a strip than its rows; compressed, any length.
        let empty = said_long(kind, &tiles, &[0, 0], true);
        assert_eq!(tags(&one(&empty, 0).unwrap(), 0), tags(&empty, 0), "{kind:?}");
        assert_eq!(at_page(&one(&empty, 0).unwrap(), 0).get_tag_u64_vec(Tag::TileOffsets).unwrap(), [0, 0]);
        let padded = picture((4, 3), (1, 8), 1, vec![7; 16]);
        assert_eq!(blocks(&one(&file(kind, &[padded]), 0).unwrap(), 0), [vec![7; 16]]);
        assert!(one(&said_long(kind, &fax, &[2], false), 0).is_ok());
    }
}

/// Whole pictures without compression laid out in less usual ways: the last strip shorter, a plane
/// for each colour, colours of half the measure; none refused, one byte less is.
#[test]
fn whole_pictures_of_every_layout_are_written() {
    let of = |tags: Vec<(u16, u16, Value)>, lengths: &[usize]| {
        let mut dir = picture((5, 7), (3, 8), 1, Vec::new());
        dir.tags.retain(|t| !tags.iter().any(|new| new.0 == t.0) && t.0 != 278);
        dir.tags.extend(tags);
        dir.blocks = lengths.iter().map(|n| vec![5; *n]).collect();
        dir
    };
    let ycc = |v: u64| shorts(262, &[v]);
    let layouts = [
        ("the last strip of one row", of(vec![number(278, 3)], &[45, 45, 15])),
        ("all rows in one", of(vec![number(278, u64::from(u32::MAX))], &[105])),
        ("planes", of(vec![number(278, 4), shorts(284, &[2])], &[20, 15, 20, 15, 20, 15])),
        // Blocks of 2 × 2: 4 greys and 2 colours, 3 blocks in a row, 4 rows of them.
        ("YCbCr, 2 × 2 unsaid", of(vec![ycc(6)], &[72])),
        ("YCbCr, 2 × 1", of(vec![ycc(6), shorts(530, &[2, 1])], &[84])),
        ("YCbCr, whole", of(vec![ycc(6), shorts(530, &[1, 1])], &[105])),
        ("4 bits a colour", of(vec![shorts(258, &[4, 4, 4])], &[56])),
    ];
    for (what, dir) in layouts {
        for kind in KINDS {
            let bytes = file(kind, std::slice::from_ref(&dir));
            assert_eq!(blocks(&one(&bytes, 0).unwrap_or_else(|e| panic!("{kind:?}, {what}: {e:?}")), 0), dir.blocks, "{kind:?}, {what}");
            for n in 0..dir.blocks.len() {
                let mut less = dir.clone();
                less.blocks[n].pop();
                assert_eq!(one(&file(kind, &[less]), 0), Err(Error::Unsupported(279)), "{kind:?}, {what}, {n}");
            }
        }
    }
}

/// Rows whose data are not in the file, told before a picture is asked for: in each kind of a
/// TIFF, with more rows than there are, a strip past the end, a file cut short, a tile of no length
/// (TIFFRAW). Never in a file that opens: whole, compressed far below the size of its pixels, with a
/// wrong length.
#[test]
fn rows_outside_the_file() {
    use super::rewrite::rows_outside;
    let set = |dir: &Dir, tag: u16, v: u64| {
        let mut dir = dir.clone();
        dir.tags.retain(|t| t.0 != tag);
        dir.with(number(tag, v))
    };
    // Where the value of the tag `tag` of the only directory of `bytes` is.
    let value = |kind: Kind, bytes: &[u8], tag: u16| {
        let table = kind.number(&bytes[kind.first()]) as usize + kind.count_size();
        (0..).map(|n| table + n * kind.entry_size()).find(|e| kind.number(&bytes[*e..e + 2]) == u64::from(tag)).unwrap() + 4 + kind.offset_size()
    };
    for kind in KINDS {
        for (what, dir) in of_every_kind(kind) {
            let whole = file(kind, std::slice::from_ref(&dir));
            assert!(!rows_outside(&whole), "{kind:?}, {what}");
            let taller = file(kind, &[set(&dir, 257, 5000)]);
            assert!(crate::decode::decode_full(&taller, "a.tif").is_err(), "{kind:?}, {what}: opened");
            assert!(rows_outside(&taller), "{kind:?}, {what}");
            // A compressed strip that says it has every row is not judged.
            let compressed = ["fax", "LZW and a predictor"].contains(&what);
            assert_eq!(rows_outside(&file(kind, &[set(&set(&dir, 257, 5000), 278, 5000)])), !compressed, "{kind:?}, {what}, in one strip");
            if dir.tiles {
                // A tile of no length: no reader shows the others. One with a length, wherever it is, may be shown.
                for nowhere in [false, true] {
                    let empty = said_long(kind, &dir, &[256, 0], nowhere);
                    assert!(crate::decode::decode_full(&empty, "a.tif").is_err(), "{kind:?}: opened");
                    assert!(rows_outside(&empty), "{kind:?}, {what}: an empty tile");
                }
                assert!(!rows_outside(&said_long(kind, &dir, &[256, 1 << 20], true)), "{kind:?}, {what}: a wrong length");
            }
            if dir.blocks.len() == 1 {
                let mut out = whole.clone();
                let (at, end) = (value(kind, &whole, 273), kind.bytes(whole.len() as u64, kind.offset_size()).unwrap());
                out[at..at + end.len()].copy_from_slice(&end);
                assert!(rows_outside(&out), "{kind:?}, {what}: a strip at the end of the file");
                // Readers make up for a length that is wrong.
                let (mut long, at) = (whole.clone(), value(kind, &whole, 279));
                long[at..at + 4].copy_from_slice(&kind.bytes(1 << 30, 4).unwrap());
                assert!(!rows_outside(&long), "{kind:?}, {what}: a wrong length");
            }
        }
        // Rows by the thousand in a file far smaller: 128 zeros in two bytes (PackBits).
        let small = file(kind, &[picture((128, 3000), (1, 8), 32773, [0x81, 0].repeat(3000))]);
        assert!(small.len() * 50 < 128 * 3000 && !rows_outside(&small));
        assert_eq!(decoded(&small, 0).height(), 3000);
        // The file cut in its data, which come last.
        let mut whole = file(kind, &[picture((40, 30), (3, 8), 1, vec![7; 3600])]);
        let (at, end) = (value(kind, &whole, 273), kind.bytes(whole.len() as u64, kind.offset_size()).unwrap());
        whole[at..at + end.len()].copy_from_slice(&end);
        whole.extend([7; 3600]);
        let cut = &whole[..whole.len() - 1];
        assert!(!rows_outside(&whole) && rows_outside(cut), "{kind:?}: cut");
        assert!(crate::decode::decode_full(&whole, "a.tif").is_ok() && crate::decode::decode_full(cut, "a.tif").is_err());
    }
    assert!(!rows_outside(b"") && !rows_outside(b"II*\0") && !rows_outside(b"made up"));
}

/// Files changed at random: never a panic, and what is written has the pages asked for.
#[test]
fn files_changed_at_random_are_written_whole_or_not_at_all() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let (mut written, mut refused) = (0, 0);
    for kind in KINDS {
        let dirs = [with_under(kind, grey(1)), marked(grey(2), REDUCED), of_every_kind(kind).swap_remove(4).1, of_every_kind(kind).swap_remove(3).1];
        let whole = file(kind, &dirs);
        for _ in 0..3000 {
            let mut bytes = whole.clone();
            for _ in 0..1 + random(4) {
                let at = random(bytes.len());
                bytes[at] = [0, 1, 0x7F, 0xFF, random(256) as u8][random(5)];
            }
            bytes.truncate(whole.len() - random(3) * random(whole.len()) / 8);
            let Ok(p) = pages(&mut Cursor::new(&bytes)) else { continue };
            let n = p.list.len();
            let cw = Turn::default().then(Op::Cw);
            let made = [(one(&bytes, n - 1), 1), (turn(&bytes, cw, None), n), (replace_page(&bytes, 0, &file(MM, &[grey(9)])), n), (join(&[bytes.clone(), bytes.clone()]), 2 * n)];
            for (made, n) in made {
                match made {
                    Ok(made) => {
                        assert_eq!(read(&made).list.len(), n);
                        written += 1;
                    }
                    Err(_) => refused += 1,
                }
            }
        }
    }
    assert!(written > 1000 && refused > 1000, "{written} written, {refused} refused");
}

/// What `check` refuses: another number of pages, a chain that does not end, no TIFF.
#[test]
fn check_counts_the_pages() {
    let two = file(II, &[grey(1), marked(grey(2), REDUCED), grey(3)]);
    assert_eq!(check(&two, 2), Ok(()));
    assert_eq!(check(&two, 3), Err(Error::Check { expected: 3, found: 2 }));
    assert_eq!(check(&two[..two.len() - 6], 2), Err(Error::Cut));
    assert_eq!(check(b"", 1), Err(Error::NotTiff));
    assert!(point_at(&mut b"XX\0\0\0\0\0\0".to_vec(), 8).is_none());
}

/// Every error is said in the user's language, with no English of a library nor a number of ours.
#[test]
fn every_error_is_said() {
    let all = [Error::NotTiff, Error::Cut, Error::NoSuchPage(2), Error::NoPages, Error::Unsupported(519), Error::ByteOrder, Error::TooLarge, Error::Check { expected: 3, found: 2 }];
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        for e in &all {
            let (id, detail) = e.source();
            let said = i18n.error(id, &detail);
            assert!(said.len() > 15 && !said.contains("tiff-error") && !said.contains("519") && !said.contains('('), "{lang}: {said}");
        }
        assert!(i18n.error("tiff-error-no-such-page", "3").contains('3'));
    }
}

// `notes/test-files` is the developer's private collection: left out on purpose.
/// Real TIFFs, of `EYECANSEE_TIFF_SAMPLES` (a folder): each written again, turned and joined to
/// itself has the same pictures. The new files are left in `EYECANSEE_TIFF_OUT`, when set, for
/// other programs to read.
#[test]
#[ignore = "real files: EYECANSEE_TIFF_SAMPLES, in --release"]
fn real_files_written_again_live() {
    let out = std::env::var_os("EYECANSEE_TIFF_OUT").map(std::path::PathBuf::from);
    let mut seen = 0;
    for entry in std::fs::read_dir(std::env::var_os("EYECANSEE_TIFF_SAMPLES").expect("EYECANSEE_TIFF_SAMPLES")).unwrap().flatten() {
        let (name, Ok(bytes)) = (entry.file_name().to_string_lossy().into_owned(), std::fs::read(entry.path())) else { continue };
        let Some(count) = super::count(&bytes, &name) else { continue };
        seen += 1;
        let cw = Turn::default().then(Op::Cw);
        let made = [("again", keep(&bytes, &(0..count).collect::<Vec<_>>())), ("turned", turn(&bytes, cw, None)), ("joined", join(&[bytes.clone(), bytes.clone()]))];
        for (how, made) in made {
            let made = made.unwrap_or_else(|e| panic!("{name}, {how}: {e:?}"));
            println!("{name}, {how}: {count} pages, {} bytes, before {}", made.len(), bytes.len());
            for page in 0..read(&made).list.len() {
                let mut want = decoded(&bytes, page % count);
                if how == "turned" {
                    cw.apply(&mut want);
                }
                assert!(decoded(&made, page) == want, "{name}, {how}: page {page} is another picture");
            }
            if let Some(out) = &out {
                std::fs::write(out.join(format!("{how}-{name}")), made).unwrap();
            }
        }
    }
    assert!(seen > 0);
}

/// For the tests of what saves over a TIFF: a document of four pages unlike each other. 1 bit,
/// 16 × 8; CMYK, 4 × 3; 16 bits per colour, 6 × 4, lying on its side (orientation 6); grey, 4 × 3,
/// with its thumbnail beside. Each has an author of its own, made up.
pub(crate) fn document(little: bool) -> Vec<u8> {
    let by = |dir: Dir, who: &str| dir.with(text(315, who));
    let deep = |v: u16| if little { v.to_le_bytes() } else { v.to_be_bytes() };
    let pages = [
        by(picture((16, 8), (1, 1), 1, [0xF0, 0x0F].repeat(8)), "Made Up One"),
        by(picture((4, 3), (4, 8), 1, [0, 100, 200, 10].repeat(12)), "Made Up Two"),
        by(picture((6, 4), (3, 16), 1, (0..72u16).flat_map(|v| deep(v * 900)).collect()), "Made Up Three").with(shorts(274, &[6])),
        by(grey(90), "Made Up Four"),
        marked(grey(91), (254, 1)),
    ];
    file(if little { II } else { MM }, &pages)
}

/// TIFFs of one plain picture, of every kind (`of_every_kind`; not the LZW, whose data are none) and
/// already lying on their side, with an author, a made-up colour profile (its colour space alone is
/// true) and an XMP that says the orientation too.
pub(crate) fn plain(little: bool) -> Vec<(&'static str, Vec<u8>)> {
    let kind = if little { II } else { MM };
    let icc = |space: &[u8; 4]| [&[0; 16][..], space, &[0; 108]].concat();
    let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" tiff:Orientation="6"/></rdf:RDF></x:xmpmeta>"#;
    let made = |(name, dir): (&'static str, Dir)| {
        let space = if name == "CMYK" { b"CMYK" } else { b"GRAY" };
        let dir = dir.with(text(315, "Made Up")).with(shorts(274, &[6])).with((34675, 7, Value::Bytes(icc(space)))).with((700, 1, Value::Bytes(xmp.into())));
        (name, file(kind, &[dir]))
    };
    of_every_kind(kind).into_iter().filter(|k| !k.0.starts_with("LZW")).map(made).collect()
}

/// A page and its thumbnail beside it.
pub(crate) fn one_with_thumbnail() -> Vec<u8> {
    file(II, &[picture((4, 3), (1, 8), 1, (0..12).collect()), marked(grey(9), (254, 1))])
}

/// Two pages of 16 bits per colour, 6 × 4, compressed (PackBits), in the byte order of Motorola:
/// they cannot go in the other one without being decoded.
pub(crate) fn deep_and_compressed() -> Vec<u8> {
    // Each row as it is, after its length less one.
    let row = |r: u16| [35].into_iter().chain((0..18u16).flat_map(move |v| (r * 9000 + v * 500).to_be_bytes()));
    file(MM, &[0, 1].map(|n| picture((6, 4), (3, 16), 32773, (0..4).flat_map(|r| row(r + n)).collect())))
}

/// A page for each of `greys`, 64 × 48, as an old JPEG (compression 6) whose length is not said:
/// only ImageMagick reads it, and the page cannot go to another file as it is.
#[cfg(feature = "magick")]
pub(crate) fn old_jpegs(greys: &[u8]) -> Vec<u8> {
    let page = |grey: &u8| {
        let pixels = [*grey; 64 * 48];
        let image = turbojpeg::Image { pixels: &pixels[..], width: 64, pitch: 64, height: 48, format: turbojpeg::PixelFormat::GRAY };
        let mut to = turbojpeg::Compressor::new().unwrap();
        to.set_subsamp(turbojpeg::Subsamp::Gray).unwrap();
        // Where the JPEG is, known once written.
        picture((64, 48), (1, 8), 6, to.compress_to_vec(image).unwrap()).with(number(513, 0))
    };
    let mut bytes = file(II, &greys.iter().map(page).collect::<Vec<_>>());
    for page in read(&bytes).list {
        let entry = |tag: u16| (0..).map(|n| page.at as usize + 2 + 12 * n).find(|e| bytes[*e..e + 2] == tag.to_le_bytes()).unwrap() + 8;
        let (strip, jpeg) = (entry(273), entry(513));
        bytes.copy_within(strip..strip + 4, jpeg);
    }
    bytes
}
