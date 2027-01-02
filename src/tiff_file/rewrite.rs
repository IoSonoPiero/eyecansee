//! The pages of TIFFs written in a new one, without decoding them (#439): the compressed data of
//! each copied as they are, with all its tags, and only the addresses made anew. So a fax stays a
//! fax and a CMYK page CMYK, and a page left out is nowhere in the new file. A turn is the
//! Orientation tag of the page, over the one it has.
//!
//! What cannot be moved right is an error (`Error::Unsupported`, `Error::ByteOrder`), never a page
//! less; only what readers skip is left out: entries of a type nobody knows, the free space of
//! the old file, a maker note that counts from the start of the file (`movable_maker_note`). Data
//! that readers can find though the lengths do not say them all are such an error too (`all_there`).

use std::collections::HashMap;
use std::io::Cursor;

use image::metadata::Orientation;

use super::{BESIDE, Error, Kind, MOST_ENTRIES, NEW_SUBFILE_TYPE, Pages, REDUCED, SUBFILE_TYPE};
use crate::transform::Turn;

/// A page of a file, for `write`: the page `page` (from 0) of the TIFF `file`, turned by `turn`.
#[derive(Clone, Copy)]
pub(crate) struct Piece<'a> {
    pub(crate) file: &'a [u8],
    pub(crate) page: usize,
    pub(crate) turn: Turn,
}

/// A TIFF of `pieces`, in their order, each with its small copies and masks. In the byte order of
/// the first file when it can be, a BigTIFF if one of the files is. A file whose directories are
/// cut (`Pages::cut`) gives the pages that are there: they are asked for by number.
pub(crate) fn write(pieces: &[Piece]) -> Result<Vec<u8>, Error> {
    let first = pieces.first().ok_or(Error::NoPages)?;
    write_like(pieces, first.file)
}

/// The page `page` alone.
pub(crate) fn one(bytes: &[u8], page: usize) -> Result<Vec<u8>, Error> {
    write(&[Piece { file: bytes, page, turn: Turn::default() }])
}

/// The page `page` as a file of one picture, to decode it and read its metadata: alone (`one`), or,
/// when it cannot be moved (an old JPEG) or is not all there, the whole file with its header at
/// that page. A page that is not there gives the file as it is.
pub(crate) fn alone(bytes: &[u8], page: usize) -> Vec<u8> {
    one(bytes, page).unwrap_or_else(|e| {
        log!("page {} of a TIFF not taken out of it: {e:?}", page + 1);
        let mut whole = bytes.to_vec();
        if let Some(p) = super::pages(&mut Cursor::new(bytes)).ok().and_then(|p| Some(p.list.get(page)?.at)) {
            super::point_at(&mut whole, p);
        }
        whole
    })
}

/// The pages `pages`, in this order (Extract and Remove).
pub(crate) fn keep(bytes: &[u8], pages: &[usize]) -> Result<Vec<u8>, Error> {
    whole(bytes)?;
    write(&pages.iter().map(|&page| Piece { file: bytes, page, turn: Turn::default() }).collect::<Vec<_>>())
}

/// Every page, turned the page `only`, or all of them.
pub(crate) fn turn(bytes: &[u8], turn: Turn, only: Option<usize>) -> Result<Vec<u8>, Error> {
    let count = whole(bytes)?;
    if let Some(page) = only.filter(|page| *page >= count) {
        return Err(Error::NoSuchPage(page));
    }
    let turn_of = |page| if only.is_none_or(|only| only == page) { turn } else { Turn::default() };
    write(&(0..count).map(|page| Piece { file: bytes, page, turn: turn_of(page) }).collect::<Vec<_>>())
}

/// Every page, with the only one of the TIFF `new` in place of the page `page`; the small copies
/// and masks of the page before go with it. In the byte order of `bytes` when it can be.
pub(crate) fn replace_page(bytes: &[u8], page: usize, new: &[u8]) -> Result<Vec<u8>, Error> {
    let (count, found) = (whole(bytes)?, whole(new)?);
    if page >= count {
        return Err(Error::NoSuchPage(page));
    }
    if found != 1 {
        return Err(Error::Check { expected: 1, found });
    }
    let piece = |n| if n == page { Piece { file: new, page: 0, turn: Turn::default() } } else { Piece { file: bytes, page: n, turn: Turn::default() } };
    write_like(&(0..count).map(piece).collect::<Vec<_>>(), bytes)
}

/// Every page of every file, one file after the other.
pub(crate) fn join(files: &[Vec<u8>]) -> Result<Vec<u8>, Error> {
    let mut pieces = Vec::new();
    for file in files {
        pieces.extend((0..whole(file)?).map(|page| Piece { file, page, turn: Turn::default() }));
    }
    write(&pieces)
}

/// The TIFF `made`, read again, has `pages` pages and its directories end as they should.
pub(crate) fn check(made: &[u8], pages: usize) -> Result<(), Error> {
    let read = super::pages(&mut Cursor::new(made))?;
    let found = read.list.len();
    if read.cut { Err(Error::Cut) } else if found != pages { Err(Error::Check { expected: pages, found }) } else { Ok(()) }
}

/// The memory that writing again a TIFF of `size` bytes takes, itself and the new one, when it is
/// over half of `ram`: nothing is decoded, but the file is read whole (Extract, Remove, Save).
pub(crate) fn too_large(size: u64, ram: u64) -> Option<u64> {
    let need = size.saturating_mul(2);
    crate::thumb_memory::over_half(need, ram).then_some(need)
}

/// How many pages the TIFF `bytes` has, when all of them are there: none is left out unsaid by
/// what writes the whole file again.
pub(crate) fn whole(bytes: &[u8]) -> Result<usize, Error> {
    let pages = super::pages(&mut Cursor::new(bytes))?;
    if pages.cut { Err(Error::Cut) } else { Ok(pages.list.len()) }
}

/// The whole numbers of the tag `tag` of the page `page`; none without it, or without the page.
pub(crate) fn numbers(bytes: &[u8], page: usize, tag: u16) -> Vec<u64> {
    let read = || {
        let source = Source { file: bytes, kind: Kind::of(bytes)?, pages: super::pages(&mut Cursor::new(bytes)).ok()? };
        let (entries, ..) = source.directory(source.pages.list.get(page)?.at).ok()?;
        Some(source.of(&entries, tag))
    };
    read().unwrap_or_default()
}

/// Whether the picture the header of the TIFF `bytes` points at has rows that are not in the file:
/// strips with no address, or whose data go on past the end of the file. No reader shows any of
/// such a picture, but only after asking for the memory of all of it: a file of a few MB can say
/// hundreds of megapixels. Only what is certain, `false` for the rest: without compression the
/// bytes the rows take (never the lengths said, which readers make up for when they are missing or
/// wrong), with it only that a strip starts in the file; the first plane, when each colour has its
/// own; not an old JPEG, with addresses of its own. Of tiles only that each says how many bytes it
/// has: without it ImageMagick gives an error, while it shows those that are there when one is past
/// the end of the file.
pub(crate) fn rows_outside(bytes: &[u8]) -> bool {
    const PLAIN: u64 = 1;
    const OLD_JPEG: u64 = 6;
    const YCBCR: u64 = 6;
    let read = || {
        let kind = Kind::of(bytes)?;
        let first = kind.number(bytes.get(kind.first())?);
        let source = Source { file: bytes, kind, pages: Pages { list: Vec::new(), cut: false, first } };
        let (entries, ..) = source.directory(first).ok()?;
        let number = |tag, or| source.of(&entries, tag).first().copied().unwrap_or(or);
        let (w, h) = (number(WIDTH, 0), number(HEIGHT, 0));
        let rows = number(ROWS_PER_STRIP, h).min(h);
        let (at, compression) = (source.of(&entries, STRIP_OFFSETS), number(COMPRESSION, PLAIN));
        let tiled = [TILE_WIDTH, TILE_HEIGHT, TILE_OFFSETS, TILE_COUNTS].iter().any(|tag| find(&entries, *tag).is_some());
        let (across, down) = (number(TILE_WIDTH, 0), number(TILE_HEIGHT, 0));
        if w > 0 && h > 0 && across > 0 && down > 0 && at.is_empty() && compression != OLD_JPEG {
            let (tiles, counts) = (w.div_ceil(across).saturating_mul(h.div_ceil(down)), source.of(&entries, TILE_COUNTS));
            return Some((counts.len() as u64) < tiles || (0..tiles).zip(&counts).any(|(_, n)| *n == 0));
        }
        if w == 0 || rows == 0 || at.is_empty() || tiled || compression == OLD_JPEG {
            return None;
        }
        let strips = h.div_ceil(rows);
        // The colours of a YCbCr have fewer pixels: only that its strips start in the file, too.
        let row = if compression == PLAIN && number(PHOTOMETRIC, 0) != YCBCR {
            let bits = source.of(&entries, BITS_PER_SAMPLE).into_iter().min().unwrap_or(1);
            let samples = if number(PLANAR, 1) == 2 { 1 } else { number(SAMPLES, 1) };
            w.saturating_mul(bits).saturating_mul(samples).div_ceil(8)
        } else {
            0
        };
        let past = |(n, at): (u64, &u64)| at.saturating_add(row.saturating_mul(rows.min(h - n * rows)).max(1)) > bytes.len() as u64;
        Some((at.len() as u64) < strips || (0..strips).zip(&at).any(past))
    };
    read().unwrap_or(false)
}

/// A file the pages come from.
struct Source<'a> {
    file: &'a [u8],
    kind: Kind,
    pages: Pages,
}

/// `write`, in the byte order of the TIFF `like` when it can be.
fn write_like(pieces: &[Piece], like: &[u8]) -> Result<Vec<u8>, Error> {
    let like = Kind::of(like).ok_or(Error::NotTiff)?;
    let id = |file: &[u8]| (file.as_ptr() as usize, file.len());
    let mut sources = HashMap::new();
    for piece in pieces {
        if let std::collections::hash_map::Entry::Vacant(slot) = sources.entry(id(piece.file)) {
            let kind = Kind::of(piece.file).ok_or(Error::NotTiff)?;
            slot.insert(Source { file: piece.file, kind, pages: super::pages(&mut Cursor::new(piece.file))? });
        }
    }
    let size = sources.values().map(|s| s.file.len()).sum::<usize>();
    // Never more than the files, whatever the tags say, but for the directories, a little longer.
    let room = pieces.iter().fold(0, |room, p| sources[&id(p.file)].room(p.page, room, size as u64)) as usize;
    // Offsets of 4 bytes reach 4 GB: files that together are near it need the longer ones.
    let big = size > CLASSIC || sources.values().any(|s| s.kind.big);
    // The other order for pages whose data hold the one of their file.
    for little in [like.little, !like.little] {
        let mut writer = Writer::new(Kind { little, big }, size);
        writer.out.reserve_exact(room + 4096);
        match writer.pieces(pieces, |file| &sources[&id(file)]) {
            Err(Error::ByteOrder) => continue,
            r => r?,
        }
        check(&writer.out, pieces.len())?;
        return Ok(writer.out);
    }
    Err(Error::ByteOrder)
}

/// Size of the files put together up to which the new one is not a BigTIFF: 4 GB, less what the
/// directories can grow.
const CLASSIC: usize = 0xF000_0000;

pub(super) const COMPRESSION: u16 = 259;
pub(crate) const BITS_PER_SAMPLE: u16 = 258;
pub(crate) const PHOTOMETRIC: u16 = 262;
const SAMPLE_FORMAT: u16 = 339;
const WIDTH: u16 = 256;
const HEIGHT: u16 = 257;
const SAMPLES: u16 = 277;
const ROWS_PER_STRIP: u16 = 278;
/// 2: a plane for each colour, one after the other.
const PLANAR: u16 = 284;
const TILE_WIDTH: u16 = 322;
const TILE_HEIGHT: u16 = 323;
/// Of a YCbCr picture: how many pixels each of its colours is for, across and down.
const SUBSAMPLING: u16 = 530;
pub(super) const STRIP_OFFSETS: u16 = 273;
pub(super) const STRIP_COUNTS: u16 = 279;
const TILE_OFFSETS: u16 = 324;
const TILE_COUNTS: u16 = 325;
pub(super) const ORIENTATION: u16 = 274;
const PAGE_NUMBER: u16 = 297;
const SUB_DIRECTORIES: u16 = 330;
/// The picture of an old JPEG (compression 6), whole at one address, and its length.
const JPEG: u16 = 513;
const JPEG_LENGTH: u16 = 514;
/// Where the picture is and how long: never left out.
const PIXELS: [u16; 6] = [STRIP_OFFSETS, STRIP_COUNTS, TILE_OFFSETS, TILE_COUNTS, JPEG, JPEG_LENGTH];
const XMP: u16 = 700;
const IPTC: u16 = 33723;
const EXIF: u16 = 34665;
const GPS: u16 = 34853;
const INTEROPERABILITY: u16 = 40965;
const GLOBAL_PARAMETERS: u16 = 400;
const MAKER_NOTE: u16 = 37500;
/// Photoshop's layers: in the byte order of the file, though their type does not say it.
const LAYERS: u16 = 37724;
/// Where the free space of the file is, and its lengths: of no meaning in a new one.
const FREE: [u16; 2] = [288, 289];
/// Addresses in the file inside the data themselves: the tables of an old JPEG, the notes of a
/// Zeiss microscope.
const UNMOVABLE: [u16; 4] = [519, 520, 521, 34412];

const SHORT: u16 = 3;
const LONG: u16 = 4;
const LONG8: u16 = 16;
/// The types of an address of a directory.
const DIRECTORY: [u16; 2] = [13, 18];

/// Most strips or tiles of a picture, or directories under one: 4 million, a picture of a
/// thousand megapixels in the smallest tiles.
pub(super) const MOST_NUMBERS: u64 = 1 << 22;

/// What `Writer` reads of each picture (`Source::of`), a few numbers for a real one.
const READ: [u16; 13] = [WIDTH, HEIGHT, BITS_PER_SAMPLE, COMPRESSION, PHOTOMETRIC, ORIENTATION, SAMPLES, ROWS_PER_STRIP, PLANAR, TILE_WIDTH, TILE_HEIGHT, SUBSAMPLING, SAMPLE_FORMAT];

/// Directories one under the other: a page, a reduced copy under it, its EXIF, its
/// interoperability. More is a file that goes round.
const DEEPEST: usize = 6;

/// The bytes of a value of the type `ty`, and those of each number in it, which the byte order
/// moves; `None` for a type not known.
fn sizes(ty: u16) -> Option<(usize, usize)> {
    Some(match ty {
        // 129: the UTF-8 text of EXIF 3.
        1 | 2 | 6 | 7 | 129 => (1, 1),
        3 | 8 => (2, 2),
        4 | 9 | 11 | 13 => (4, 4),
        5 | 10 => (8, 4),
        12 | 16 | 17 | 18 => (8, 8),
        _ => return None,
    })
}

/// A tag of a directory, with its data as they are in the file.
#[derive(Clone, Copy)]
struct Entry<'a> {
    tag: u16,
    ty: u16,
    count: u64,
    data: &'a [u8],
}

/// `len` bytes of `file` from `at`.
fn slice(file: &[u8], at: u64, len: u64) -> Result<&[u8], Error> {
    let end = at.checked_add(len).ok_or(Error::Cut)?;
    file.get(usize::try_from(at).map_err(|_| Error::Cut)?..usize::try_from(end).map_err(|_| Error::Cut)?).ok_or(Error::Cut)
}

impl<'a> Source<'a> {
    /// The entries of the directory at `at`, by tag, each once, where the next directory is, and
    /// the bytes read.
    fn directory(&self, at: u64) -> Result<(Vec<Entry<'a>>, u64, usize), Error> {
        let kind = self.kind;
        let (size, after) = (kind.count_size() as u64, kind.offset_size() as u64);
        let n = kind.number(slice(self.file, at, size)?);
        if n > MOST_ENTRIES {
            return Err(Error::Cut);
        }
        let len = n * kind.entry_size() as u64;
        let table = slice(self.file, at + size, len)?;
        let next = kind.number(slice(self.file, at + size + len, after)?);
        let mut entries = Vec::with_capacity(n as usize);
        for e in table.chunks_exact(kind.entry_size()) {
            let (tag, ty) = (kind.number(&e[..2]) as u16, kind.number(&e[2..4]) as u16);
            let (count, value) = e[4..].split_at(kind.offset_size());
            let count = kind.number(count);
            // A reader skips what it does not know, as the specification asks.
            let Some((each, _)) = sizes(ty) else {
                if PIXELS.contains(&tag) {
                    return Err(Error::Unsupported(tag));
                }
                continue;
            };
            let len = count.checked_mul(each as u64).ok_or(Error::Cut)?;
            let data = if len <= after { &value[..len as usize] } else { slice(self.file, kind.number(value), len)? };
            entries.push(Entry { tag, ty, count, data });
        }
        if entries.len() < n as usize {
            log!("tiff: {} tags of types not known left out", n as usize - entries.len());
        }
        entries.sort_by_key(|e| e.tag);
        entries.dedup_by_key(|e| e.tag);
        Ok((entries, next, table.len()))
    }

    /// `room` and about the bytes the page `page` takes in a new file, with its small copies and masks:
    /// the directories, their data, the strips or tiles. Nothing more is read once they are `most`: in
    /// a made-up file thousands of directories have the same long lists.
    fn room(&self, page: usize, mut room: u64, most: u64) -> u64 {
        let Some(page) = self.pages.list.get(page) else { return room };
        for at in std::iter::once(page.at).chain(page.beside.iter().copied()) {
            if room >= most {
                break;
            }
            let Ok((entries, _, read)) = self.directory(at) else { continue };
            let pixels = [STRIP_COUNTS, TILE_COUNTS, JPEG_LENGTH].into_iter().flat_map(|tag| self.of(&entries, tag));
            room = entries.iter().map(|e| e.data.len() as u64).chain(pixels).fold(room.saturating_add(read as u64), u64::saturating_add);
        }
        room.min(most)
    }

    /// The whole numbers of `e`.
    fn numbers(&self, e: &Entry) -> Result<Vec<u64>, Error> {
        if e.count > MOST_NUMBERS {
            return Err(Error::TooLarge);
        }
        let each = sizes(e.ty).map_or(1, |(each, _)| each);
        Ok(e.data.chunks_exact(each).map(|b| self.kind.number(b)).collect())
    }

    /// The whole numbers of the tag `tag`; none without it.
    fn of(&self, entries: &[Entry], tag: u16) -> Vec<u64> {
        find(entries, tag).and_then(|e| self.numbers(e).ok()).unwrap_or_default()
    }

    /// That the strips or tiles of the picture `entries`, as many and as long as `lengths` (of the
    /// tag `tag`), are all those its measures ask for, and, without compression, long enough for
    /// their rows: a reader that goes by the measures finds the rest in the file, and it would not
    /// be in the new one. More of them, or longer, are copied as they are. A block at no address
    /// and of no length is an empty one.
    fn all_there(&self, entries: &[Entry], tag: u16, at: &[u64], lengths: &[u64]) -> Result<(), Error> {
        const YCBCR: u64 = 6;
        let number = |tag, or| self.of(entries, tag).first().copied().unwrap_or(or);
        let bits = self.of(entries, BITS_PER_SAMPLE);
        let samples = number(SAMPLES, bits.len().max(1) as u64);
        let (w, h) = (number(WIDTH, 0), number(HEIGHT, 0));
        let tiled = find(entries, TILE_WIDTH).is_some();
        let (across, down) = match number(ROWS_PER_STRIP, 0) {
            _ if tiled => (number(TILE_WIDTH, 0), number(TILE_HEIGHT, 0)),
            0 => (w, h),
            rows => (w, rows.min(h)),
        };
        // Without its measures no reader shows it.
        if [w, h, across, down].contains(&0) {
            return Ok(());
        }
        let apart = number(PLANAR, 1) == 2;
        let plane = w.div_ceil(across).saturating_mul(h.div_ceil(down));
        let blocks = plane.saturating_mul(if apart { samples } else { 1 });
        if (lengths.len() as u64) < blocks {
            return Err(Error::Cut);
        }
        if number(COMPRESSION, 1) != 1 {
            return Ok(());
        }
        let depth = |sample: u64| bits.get(sample as usize).or(bits.first()).copied().unwrap_or(1);
        // Of a pixel; of a YCbCr one, of its grey alone.
        let ycbcr = number(PHOTOMETRIC, 0) == YCBCR;
        let pixel = if bits.len() as u64 == samples { bits.iter().fold(0, |all: u64, b| all.saturating_add(*b)) } else { depth(0).saturating_mul(samples) };
        let by = self.of(entries, SUBSAMPLING);
        let (x, y) = if ycbcr { (by.first().map_or(2, |x| (*x).max(1)), by.get(1).map_or(2, |y| (*y).max(1))) } else { (1, 1) };
        for (n, (at, length)) in at.iter().zip(lengths).enumerate().take(blocks as usize) {
            let n = n as u64;
            let rows = if tiled { down } else { down.min(h - n % plane * down) };
            let (units, rows, depth) = match n / plane {
                0 if apart => (across, rows, depth(0)),
                sample if apart => (across.div_ceil(x), rows.div_ceil(y), depth(sample)),
                // A row of blocks: the greys of each, and its two colours.
                _ if ycbcr => (across.div_ceil(x), rows.div_ceil(y), x.saturating_mul(y).saturating_add(2).saturating_mul(depth(0))),
                _ => (across, rows, pixel),
            };
            let least = units.saturating_mul(depth).div_ceil(8).saturating_mul(rows);
            if *length < least && (*at, *length) != (0, 0) {
                return Err(Error::Unsupported(tag));
            }
        }
        Ok(())
    }

    /// The bytes of each number in the pixels of the picture `entries`, for them to go in the
    /// other byte order: 1 when they are the same in both; `None` when they cannot go without
    /// being decoded (more than 8 bits, compressed).
    fn sample(&self, entries: &[Entry]) -> Option<usize> {
        /// Compressions with an order of their own: JPEG, JPEG 2000, LogLuv, WebP, JPEG XL.
        const OWN: [u64; 11] = [6, 7, 33003, 33004, 33005, 34676, 34677, 34712, 34892, 50001, 50002];
        /// Of SampleFormat: a whole or a floating number; not a complex one, two in one.
        const PLAIN: [u64; 4] = [1, 2, 3, 4];
        // 12 bits and the like are written as one row of bits; 128 are two numbers.
        let bytes = |bits: &u64| match bits {
            16 | 24 | 32 | 64 => Some(*bits as usize / 8),
            128 => None,
            _ => Some(1),
        };
        let compression = self.of(entries, COMPRESSION).first().copied().unwrap_or(1);
        let bits = self.of(entries, BITS_PER_SAMPLE);
        if find(entries, LAYERS).is_some() {
            return None;
        }
        if OWN.contains(&compression) || bits.iter().all(|b| bytes(b) == Some(1)) {
            return Some(1);
        }
        let alike = bits.iter().all(|b| b == &bits[0]) && self.of(entries, SAMPLE_FORMAT).iter().all(|f| PLAIN.contains(f));
        bytes(bits.first()?).filter(|_| compression == 1 && alike)
    }
}

fn find<'e, 'a>(entries: &'e [Entry<'a>], tag: u16) -> Option<&'e Entry<'a>> {
    entries.iter().find(|e| e.tag == tag)
}

/// What a directory is in the new file.
#[derive(Clone, Copy)]
enum Role {
    /// The page `at` of `of`.
    Page { turn: Turn, at: usize, of: usize },
    /// A small copy or a mask of a page: turned with it.
    Beside { turn: Turn },
    /// Under another one.
    Under,
}

/// An entry of the new file: its tag, type and count, its value in the new byte order.
type Made = (u16, u16, u64, Vec<u8>);

/// The new file, as it is written.
struct Writer {
    out: Vec<u8>,
    kind: Kind,
    /// Bytes that may still be read and written: a made-up file whose tags all point at the same
    /// data, or at directories in a ring, would grow without end.
    left: usize,
    /// Data already written, by where they were in memory, their length and what was changed in
    /// them: what several pages share (a colour profile) is there once, as before.
    copied: HashMap<(usize, usize, usize), u64>,
}

impl Writer {
    /// For files of `size` bytes together. Twice that is more than any real one takes: an old JPEG
    /// has its strips inside its whole picture.
    fn new(kind: Kind, size: usize) -> Writer {
        let mut out = match kind.little {
            true => b"II".to_vec(),
            false => b"MM".to_vec(),
        };
        let mut put = |v, size| out.extend(kind.bytes(v, size).unwrap_or_default());
        let version: &[u64] = if kind.big { &[43, 8, 0] } else { &[42] };
        version.iter().for_each(|v| put(*v, 2));
        put(0, kind.offset_size());
        Writer { out, kind, left: size.saturating_mul(2).saturating_add(1 << 20), copied: HashMap::new() }
    }

    fn pieces<'a, 's>(&mut self, pieces: &[Piece<'a>], source: impl Fn(&[u8]) -> &'s Source<'a>) -> Result<(), Error>
    where
        'a: 's,
    {
        let mut link = self.kind.first().start;
        for (at, piece) in pieces.iter().enumerate() {
            let source = source(piece.file);
            let page = source.pages.list.get(piece.page).ok_or(Error::NoSuchPage(piece.page))?;
            link = self.linked(link, source, page.at, Role::Page { turn: piece.turn, at, of: pieces.len() })?.0;
            for &beside in &page.beside {
                link = self.linked(link, source, beside, Role::Beside { turn: piece.turn })?.0;
            }
        }
        Ok(())
    }

    /// The directory at `at` of `source` copied, its address written at `link`: where that of the
    /// one after it goes, and where that one is in `source`.
    fn linked(&mut self, link: usize, source: &Source, at: u64, role: Role) -> Result<(usize, u64), Error> {
        let (new, next_link, next) = self.directory(source, at, role, 0)?;
        self.link(link, new)?;
        Ok((next_link, next))
    }

    fn link(&mut self, link: usize, at: u64) -> Result<(), Error> {
        let size = self.kind.offset_size();
        let at = self.kind.bytes(at, size).ok_or(Error::TooLarge)?;
        self.out[link..link + size].copy_from_slice(&at);
        Ok(())
    }

    /// Takes `n` of the bytes left.
    fn spend(&mut self, n: usize) -> Result<(), Error> {
        self.left = self.left.checked_sub(n).ok_or(Error::TooLarge)?;
        Ok(())
    }

    /// `data` at the end of the file, at an even address as TIFF asks: where they are.
    fn append(&mut self, data: &[u8]) -> Result<u64, Error> {
        self.spend(data.len())?;
        if self.out.len() % 2 == 1 {
            self.out.push(0);
        }
        let at = self.out.len() as u64;
        // Past the room reserved (`Source::room`), a little at a time: doubled, a file of 2 GB asks for 4.
        if self.out.capacity() - self.out.len() < data.len() {
            self.out.reserve_exact(data.len().max(self.out.len() / 16));
        }
        self.out.extend_from_slice(data);
        Ok(at)
    }

    /// `data`, of one of the files, in the new one, changed there by `change`: where they are. `how`
    /// tells that change from the others made to the same data: the bytes of each number turned
    /// round (1: as they were), or 100 and the orientation written in an XMP.
    fn data(&mut self, data: &[u8], how: usize, change: impl FnOnce(&mut [u8])) -> Result<u64, Error> {
        if data.is_empty() {
            return Ok(0);
        }
        let key = (data.as_ptr() as usize, data.len(), how);
        if let Some(at) = self.copied.get(&key) {
            return Ok(*at);
        }
        let at = self.append(data)?;
        change(&mut self.out[at as usize..]);
        self.copied.insert(key, at);
        Ok(at)
    }

    /// The directory at `at` of `source` copied, with what it points at: where it is, where the
    /// address of the one after it goes, and where that one is in `source`.
    fn directory(&mut self, source: &Source, at: u64, role: Role, depth: usize) -> Result<(u64, usize, u64), Error> {
        if depth > DEEPEST {
            return Err(Error::Cut);
        }
        let (entries, next, read) = source.directory(at)?;
        // Read for each page, also when several share them and they are written once.
        let lists = entries.iter().filter(|e| READ.contains(&e.tag) && e.data.len() > source.kind.offset_size());
        self.spend(lists.fold(read, |all, e| all.saturating_add(e.data.len())))?;
        if let Some(e) = entries.iter().find(|e| UNMOVABLE.contains(&e.tag)) {
            return Err(Error::Unsupported(e.tag));
        }
        let mut made = Vec::with_capacity(entries.len() + 1);
        for e in &entries {
            made.extend(self.entry(source, &entries, e, role, depth)?);
        }
        if let Role::Page { turn, .. } | Role::Beside { turn } = role
            && !turn.is_none()
            && find(&entries, ORIENTATION).is_none()
        {
            made.push((ORIENTATION, SHORT, 1, self.numbers([turn.orientation().into()], SHORT)?));
            made.sort_by_key(|e| e.0);
        }
        let (at, link) = self.made(made)?;
        Ok((at, link, next))
    }

    /// The entries `made` written as a directory, their values before it: where it is, and where
    /// the address of the next one goes.
    fn made(&mut self, made: Vec<Made>) -> Result<(u64, usize), Error> {
        let slot = self.kind.offset_size();
        let kind = self.kind;
        let number = |v: u64, size: usize| kind.bytes(v, size).ok_or(Error::TooLarge);
        let mut table = number(made.len() as u64, kind.count_size())?;
        for (tag, ty, count, mut value) in made {
            if value.len() > slot {
                value = number(self.append(&value)?, slot)?;
            }
            value.resize(slot, 0);
            table.extend([number(tag.into(), 2)?, number(ty.into(), 2)?, number(count, slot)?, value].concat());
        }
        table.resize(table.len() + slot, 0);
        let at = self.append(&table)?;
        Ok((at, self.out.len() - slot))
    }

    /// `numbers` as the value of a tag of the type `ty`.
    fn numbers(&self, numbers: impl IntoIterator<Item = u64>, ty: u16) -> Result<Vec<u8>, Error> {
        let size = sizes(ty).map_or(1, |(each, _)| each);
        let mut value = Vec::new();
        for n in numbers {
            value.extend(self.kind.bytes(n, size).ok_or(Error::TooLarge)?);
        }
        Ok(value)
    }

    /// The type of an address in the new file.
    fn address(&self) -> u16 {
        if self.kind.big { LONG8 } else { LONG }
    }

    /// The entry `e`, one of `entries`, in the new file, with the data it points at; `None` when it
    /// has no place there.
    fn entry(&mut self, source: &Source, entries: &[Entry], e: &Entry, role: Role, depth: usize) -> Result<Option<Made>, Error> {
        let swap = source.kind.little != self.kind.little;
        // IPTC is written as LONGs, but they are its bytes, in their order.
        let unit = if swap && e.tag != IPTC { sizes(e.ty).map_or(1, |(_, unit)| unit) } else { 1 };
        // Of the tags that say it alone: a made-up orientation can be as long as the file.
        let turn = match role {
            Role::Page { turn, .. } | Role::Beside { turn } if !turn.is_none() && [ORIENTATION, XMP].contains(&e.tag) => Some(turned(source, entries, turn)),
            _ => None,
        };
        let value = match (e.tag, role) {
            (tag, _) if FREE.contains(&tag) => return Ok(None),
            (STRIP_OFFSETS | TILE_OFFSETS | JPEG, _) => {
                let at = self.pixels(source, entries, e, swap)?;
                return Ok(Some((e.tag, self.address(), at.len() as u64, self.numbers(at, self.address())?)));
            }
            (SUB_DIRECTORIES | EXIF | GPS | INTEROPERABILITY | GLOBAL_PARAMETERS, _) => return self.under(source, e, depth).map(Some),
            _ if DIRECTORY.contains(&e.ty) => return self.under(source, e, depth).map(Some),
            (MAKER_NOTE, _) if !movable(e) => {
                log!("tiff: a maker note that counts from the start of its file left out");
                return Ok(None);
            }
            (ORIENTATION, _) if let Some(orientation) = turn => return Ok(Some((ORIENTATION, SHORT, 1, self.numbers([orientation], SHORT)?))),
            (XMP, _) if let Some(orientation) = turn.filter(|_| e.data.len() > self.kind.offset_size()) => {
                let how = 100 + orientation as usize;
                self.data(e.data, how, |xmp| turn_xmp(xmp, orientation)).and_then(|at| self.numbers([at], self.address()))?
            }
            // A page, also when it was a small copy, the only thing in its file.
            (NEW_SUBFILE_TYPE, Role::Page { .. }) => self.numbers(source.numbers(e)?.iter().map(|v| v & !BESIDE), e.ty)?,
            (SUBFILE_TYPE, Role::Page { .. }) => self.numbers(source.numbers(e)?.iter().map(|v| if *v == REDUCED { 1 } else { *v }), e.ty)?,
            (PAGE_NUMBER, Role::Page { at, of, .. }) if e.ty == SHORT && e.count == 2 => {
                self.numbers([at, of].map(|n| n.min(usize::from(u16::MAX)) as u64), SHORT)?
            }
            _ if e.data.len() > self.kind.offset_size() => {
                let at = self.data(e.data, unit, |data| turn_round(data, unit))?;
                self.numbers([at], self.address())?
            }
            _ => {
                let mut value = e.data.to_vec();
                turn_round(&mut value, unit);
                value
            }
        };
        Ok(Some((e.tag, e.ty, e.count, value)))
    }

    /// The strips or tiles of the picture `entries`, or its old JPEG, whose addresses are in `e`,
    /// copied: where each is.
    fn pixels(&mut self, source: &Source, entries: &[Entry], e: &Entry, swap: bool) -> Result<Vec<u64>, Error> {
        let sizes: &[u16] = match e.tag {
            JPEG => &[JPEG_LENGTH],
            STRIP_OFFSETS => &[STRIP_COUNTS, TILE_COUNTS],
            _ => &[TILE_COUNTS, STRIP_COUNTS],
        };
        let lengths = sizes.iter().find_map(|tag| find(entries, *tag)).ok_or(Error::Unsupported(e.tag))?;
        let (at, counts) = (source.numbers(e)?, source.numbers(lengths)?);
        if at.len() != counts.len() {
            return Err(Error::Cut);
        }
        // Some data are there, and nothing says how long.
        if at.iter().zip(&counts).any(|(at, count)| *at != 0 && *count == 0) {
            return Err(Error::Unsupported(lengths.tag));
        }
        // An old JPEG is copied whole, its strips are inside it.
        if find(entries, JPEG).is_none() {
            source.all_there(entries, lengths.tag, &at, &counts)?;
        }
        let unit = if swap { source.sample(entries).ok_or(Error::ByteOrder)? } else { 1 };
        at.iter().zip(counts).map(|(at, count)| self.data(slice(source.file, *at, count)?, unit, |data| turn_round(data, unit))).collect()
    }

    /// The directories the entry `e` points at, copied; those of a SubIFDs with the ones after them.
    fn under(&mut self, source: &Source, e: &Entry, depth: usize) -> Result<Made, Error> {
        let mut new = Vec::new();
        for at in source.numbers(e)? {
            if at == 0 {
                new.push(0);
                continue;
            }
            let (first, mut link, mut next) = self.directory(source, at, Role::Under, depth + 1)?;
            // The next one of an EXIF directory is often what was in memory.
            while next != 0 && e.tag == SUB_DIRECTORIES {
                let made = self.directory(source, next, Role::Under, depth + 1)?;
                self.link(link, made.0)?;
                (link, next) = (made.1, made.2);
            }
            new.push(first);
        }
        let ty = match (self.kind.big, DIRECTORY.contains(&e.ty)) {
            (false, false) => LONG,
            (false, true) => DIRECTORY[0],
            (true, false) => LONG8,
            (true, true) => DIRECTORY[1],
        };
        Ok((e.tag, ty, new.len() as u64, self.numbers(new, ty)?))
    }
}

/// Each number of `unit` bytes in `data` turned round.
fn turn_round(data: &mut [u8], unit: usize) {
    if unit > 1 {
        data.chunks_exact_mut(unit).for_each(<[u8]>::reverse);
    }
}

/// The Orientation of the picture `entries` turned by `turn` after its own.
fn turned(source: &Source, entries: &[Entry], turn: Turn) -> u64 {
    let own = source.of(entries, ORIENTATION).first().and_then(|o| Orientation::from_exif(u8::try_from(*o).ok()?));
    turn.after(own.map(Turn::from_orientation).unwrap_or_default()).orientation().into()
}

/// The orientation the XMP `data` has of its own, when it has one, as the tag: the two are to
/// agree.
fn turn_xmp(data: &mut [u8], orientation: u64) {
    const NAME: &[u8] = b"tiff:Orientation";
    let Some(after) = crate::binary::find(data, NAME).map(|at| &mut data[at + NAME.len()..]) else { return };
    let digit = after.iter_mut().find(|b| !b" =\"'>\r\n\t".contains(b));
    if let Some(digit) = digit.filter(|b| matches!(b, b'1'..=b'8')) {
        *digit = b'0' + orientation as u8;
    }
}

/// A maker note right in another place of a file (`meta::movable_maker_note`), by how it begins.
fn movable(e: &Entry) -> bool {
    let start = e.data[..e.data.len().min(64)].to_vec();
    crate::meta::movable_maker_note(&exif::Field { tag: exif::Tag::MakerNote, ifd_num: exif::In::PRIMARY, value: exif::Value::Undefined(start, 0) })
}
