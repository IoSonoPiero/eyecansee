//! The pages of a TIFF in a print from the grid (#385): found before the print window by
//! following the file's directories, with nothing decoded, then each chosen page read on its own,
//! one at a time, with its own density and orientation. So a scan too long for the viewer, which
//! keeps its pages in memory (`frames::MAX_BYTES`), prints whole.
//!
//! Not `frames::page_offsets`, the viewer's: that one gives nothing when a page is broken, stops at
//! `frames::MAX_PAGES` and takes every directory for a page. Here the others still print, and the
//! small copies and masks some programs keep in directories of their own are left out.

use std::collections::HashSet;
use std::io::{Cursor, Read, Seek, SeekFrom};

use futures_util::StreamExt;
use tiff::decoder::{Decoder, ifd::Value};
use tiff::tags::Tag;

use super::Picture;
use super::app::Stop;
use super::sheets::Counted;
use crate::encode::Format;
use crate::encode::density::{Density, Unit};
use crate::settings::PrintScaling;
use crate::source::{File, Store};
use crate::view_memory::{self, Use};

/// A page is decoded as a TIFF, whatever the name of its file.
const NAME: &str = "page.tif";

/// Images of a phone or a server whose first bytes are asked for at the same time.
const AT_ONCE: usize = 8;

/// Most entries of a directory: more than a TIFF can have (BigTIFF writes their number in 8
/// bytes, and a damaged one could ask for any memory).
const MOST_ENTRIES: u64 = 65535;

/// The pages of a TIFF that print.
#[derive(Debug, PartialEq)]
pub(super) struct Pages {
    /// Where the directory of each is in the file, in their order.
    offsets: Vec<u64>,
    /// The directories stop before their end (a file cut short): how many are missing is not known.
    cut: bool,
}

impl Pages {
    pub(super) fn counted(&self) -> Counted {
        let n = self.offsets.len() as u32;
        if self.cut { Counted::Cut(n) } else { Counted::Pages(n) }
    }
}

/// The pages of each file of `paths` (`listed`: as their folders list them) that is a TIFF with
/// more than one; `None` for the others, one sheet each, and for those not looked at because of
/// `stop`. On the print's thread, blocking.
pub(super) fn find(rt: &tokio::runtime::Handle, store: &Store, paths: &[String], listed: &[Option<File>], stop: &Stop) -> Vec<Option<Pages>> {
    let files = || paths.iter().enumerate().map(|(i, p)| (p.as_str(), listed.get(i).and_then(Option::as_ref)));
    let tiffs: Vec<bool> = rt.block_on(futures_util::stream::iter(files().map(|(p, l)| async move { !stop.stopped() && starts_as_tiff(store, p, l).await })).buffered(AT_ONCE).collect());
    // Then the TIFFs one at a time: one of a phone or a server is read whole (its copy on this
    // computer serves the print too, `open_copy`).
    files().zip(tiffs).map(|((path, listed), tiff)| if tiff && !stop.stopped() { of_file(rt, store, path, listed) } else { None }).collect()
}

/// Whether the file is a TIFF by its first bytes, whatever its name (`inside::real_name`, #440);
/// not one called as a RAW photo, a TIFF inside with directories of its own.
async fn starts_as_tiff(store: &Store, path: &str, listed: Option<&File>) -> bool {
    if !super::printable(path) || listed.is_some_and(|f| f.size < 8) {
        return false;
    }
    crate::inside::head(store, path).await.is_ok_and(|head| Format::of_file(&crate::inside::real_name(&head, path)) == Some(Format::Tiff))
}

fn of_file(rt: &tokio::runtime::Handle, store: &Store, path: &str, listed: Option<&File>) -> Option<Pages> {
    let read = || rt.block_on(view_memory::read(store, path, listed, Use::Whole, false)).ok();
    let (bytes, pages) = match crate::occt::local(store, path) {
        // Most have one page, found without reading the file whole.
        Some(local) => (None, pages(&mut std::io::BufReader::new(std::fs::File::open(local).ok()?))?),
        None => {
            let bytes = read()?;
            let pages = pages(&mut Cursor::new(&bytes))?;
            (Some(bytes), pages)
        }
    };
    // A RAW photo called ".jpg" or ".tif": only the whole file tells it. One that cannot be read
    // keeps its pages, sheets not read.
    let raw = bytes.or_else(read).is_some_and(|b| crate::decode::is_raw(&crate::inside::real_name(&b, path)));
    (!raw).then_some(pages)
}

/// The pages of the TIFF `file`; `None` when it makes one sheet as any image: a single page, or
/// nothing but small copies.
fn pages(file: &mut (impl Read + Seek)) -> Option<Pages> {
    let mut r = Reader::new(file).ok()?;
    let (mut offsets, mut seen, mut cut) = (Vec::new(), HashSet::new(), false);
    let first = r.offset().ok()?;
    let mut at = first;
    // A chain that comes back on itself ends there.
    while at != 0 && seen.insert(at) {
        let Ok((page, next)) = r.directory(at) else {
            cut = true;
            break;
        };
        if page {
            offsets.push(at);
        }
        at = next;
    }
    let single = !cut && offsets == [first];
    (!offsets.is_empty() && !single).then_some(Pages { offsets, cut })
}

fn array<const N: usize>(r: &mut impl Read) -> std::io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

/// A TIFF or a BigTIFF read directory by directory.
struct Reader<'a, R> {
    file: &'a mut R,
    little: bool,
    big: bool,
}

impl<'a, R: Read + Seek> Reader<'a, R> {
    /// After the header, where the offset of the first directory is.
    fn new(file: &'a mut R) -> std::io::Result<Self> {
        let start = array::<4>(file)?;
        let mut r = Reader { file, little: start[0] == b'I', big: start[if start[0] == b'I' { 2 } else { 3 }] == 43 };
        if r.big {
            r.number(4)?;
        }
        Ok(r)
    }

    /// The number in `b`, of 2, 4 or 8 bytes.
    fn value(&self, b: &[u8]) -> u64 {
        let next = |n, b: &u8| n << 8 | u64::from(*b);
        if self.little { b.iter().rev().fold(0, next) } else { b.iter().fold(0, next) }
    }

    fn number(&mut self, size: usize) -> std::io::Result<u64> {
        let mut b = [0; 8];
        self.file.read_exact(&mut b[..size])?;
        Ok(self.value(&b[..size]))
    }

    fn offset(&mut self) -> std::io::Result<u64> {
        self.number(if self.big { 8 } else { 4 })
    }

    /// The directory at `at`: whether it is a page, and where the next one is (0: none).
    fn directory(&mut self, at: u64) -> std::io::Result<(bool, u64)> {
        self.file.seek(SeekFrom::Start(at))?;
        let (number, entry) = if self.big { (8, 20) } else { (2, 12) };
        let n = self.number(number)?;
        if n == 0 || n > MOST_ENTRIES {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut entries = vec![0; n as usize * entry];
        self.file.read_exact(&mut entries)?;
        let page = !entries.chunks_exact(entry).any(|e| self.beside(e));
        Ok((page, self.offset()?))
    }

    /// The entry `e` says that its directory is not a page but something beside one: NewSubfileType
    /// with the bit of a reduced copy (a thumbnail, a level of a pyramid) or of a transparency
    /// mask, or the older SubfileType of a reduced copy.
    fn beside(&self, e: &[u8]) -> bool {
        const NEW_SUBFILE_TYPE: u64 = 254;
        const SUBFILE_TYPE: u64 = 255;
        const SHORT: u64 = 3;
        let value = &e[if self.big { 12 } else { 8 }..];
        let value = self.value(&value[..if self.value(&e[2..4]) == SHORT { 2 } else { 4 }]);
        match self.value(&e[..2]) {
            NEW_SUBFILE_TYPE => value & 0b101 != 0,
            SUBFILE_TYPE => value == 2,
            _ => false,
        }
    }
}

/// The file whose pages are being printed, kept from a sheet to the next: its place among the
/// print's, and its bytes unless it could not be read.
pub(super) type Open = Option<(usize, Option<Vec<u8>>)>;

/// Page `page` of the file `file` of the print, `path`, as it is to be printed; `None` when it
/// cannot be read. On the print's thread.
pub(super) fn page(rt: &tokio::runtime::Handle, store: &Store, (path, listed): (&str, Option<&File>), pages: &Pages, (file, page): (usize, u32), open: &mut Open) -> Option<Picture> {
    if open.as_ref().is_none_or(|o| o.0 != file) {
        // The one before goes first: never two in memory.
        *open = None;
        let bytes = rt.block_on(view_memory::read(store, path, listed, Use::Whole, false));
        let bytes = bytes.map_err(|e| log!("print: {path} not read: {}", e.message(|e| format!("{e:?}")))).ok();
        *open = Some((file, bytes));
    }
    let bytes = open.as_mut()?.1.as_mut()?;
    picture(bytes, *pages.offsets.get(page as usize)?).map_err(|e| log!("print: {path}, page {page}: {e}")).ok()
}

/// The page whose directory is at `offset` in the TIFF `bytes`, upright, with its own density: the
/// header of `bytes` is left pointing at it (`frames::point_at`).
pub(super) fn picture(bytes: &mut [u8], offset: u64) -> Result<Picture, String> {
    crate::frames::point_at(bytes, offset).ok_or("not a TIFF header")?;
    // The page alone can be larger than the first one, which `view_memory::read` looked at.
    let size = bytes.len() as u64;
    if let Some(need) = view_memory::estimate(bytes, size, NAME, Use::Whole).over_half(bytes.len(), size, NAME, crate::thumb_memory::ram()) {
        return Err(view_memory::error(need));
    }
    let pixels = crate::decode::decode_full(bytes, NAME)?.into_rgba8();
    Ok(Picture { pixels, density: density(bytes), scaling: PrintScaling::Shrink })
}

/// The density of the page the header of `bytes` points at, from its own tags. Not
/// `Original::with_meta_of`, which copies the whole file to read its EXIF: at each page, gigabytes
/// for a long scan.
fn density(bytes: &[u8]) -> Option<Density> {
    let mut d = Decoder::new(Cursor::new(bytes)).ok()?;
    let mut ratio = |tag| match d.find_tag(tag) {
        Ok(Some(Value::Rational(n, d))) => Some((n, d)),
        _ => None,
    };
    let (x, y) = (ratio(Tag::XResolution)?, ratio(Tag::YResolution)?);
    let unit = match d.find_tag_unsigned::<u16>(Tag::ResolutionUnit).ok()? {
        None | Some(2) => Unit::Inch,
        Some(3) => Unit::Cm,
        _ => Unit::Aspect,
    };
    Density::new(unit, x, y)
}
