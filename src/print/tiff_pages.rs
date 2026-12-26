//! The pages of a TIFF in a print from the grid (#385): found before the print window by
//! following the file's directories, with nothing decoded, then each chosen page read on its own,
//! one at a time, with its own density and orientation. So a scan too long for the viewer, which
//! keeps its pages in memory (`frames::MAX_BYTES`), prints whole.
//!
//! What a page is, is what `tiff_file` says, for the viewer too: the small copies and masks some
//! programs keep in directories of their own are left out, and when a page is broken the others
//! still print.

use std::io::{Cursor, Read, Seek};

use futures_util::StreamExt;
use tiff::decoder::{Decoder, ifd::Value};
use tiff::tags::Tag;

use super::Picture;
use super::app::Stop;
use super::phone::PhoneGone;
use super::sheets::Counted;
use crate::encode::Format;
use crate::encode::density::{Density, Unit};
use crate::print_layout::Layout;
use crate::source::{File, Store};
use crate::view_memory::{self, Use};

/// A page is decoded as a TIFF, whatever the name of its file.
const NAME: &str = "page.tif";

/// Images of a server whose first bytes are asked for at the same time.
const AT_ONCE: usize = 8;

/// The pages of a TIFF that print.
#[derive(Clone, Debug, PartialEq)]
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
/// `stop` or of `phone`. On the print's thread, blocking.
pub(super) fn find(rt: &tokio::runtime::Handle, store: &Store, paths: &[String], listed: &[Option<File>], stop: &Stop, phone: &PhoneGone) -> Vec<Option<Pages>> {
    // A phone answers one call at a time: none is to be waiting when it goes away.
    let at_once = if matches!(store, Store::Mtp(_)) { 1 } else { AT_ONCE };
    let files = || paths.iter().enumerate().map(|(i, p)| (p.as_str(), listed.get(i).and_then(Option::as_ref)));
    let tiffs: Vec<bool> = rt.block_on(futures_util::stream::iter(files().map(|(p, l)| async move { !stop.stopped() && !phone.stopped() && starts_as_tiff(store, p, l, phone).await })).buffered(at_once).collect());
    // Then the TIFFs one at a time: one of a phone or a server is read whole (its copy on this
    // computer serves the print too, `open_copy`).
    files().zip(tiffs).map(|((path, listed), tiff)| if tiff && !stop.stopped() { of_file(rt, store, path, listed, phone) } else { None }).collect()
}

/// Whether the file is a TIFF by its first bytes, whatever its name (`inside::real_name`, #440);
/// not one called as a RAW photo, a TIFF inside with directories of its own.
async fn starts_as_tiff(store: &Store, path: &str, listed: Option<&File>, phone: &PhoneGone) -> bool {
    if !super::printable(path) || listed.is_some_and(|f| f.size < 8) {
        return false;
    }
    match crate::inside::head(store, path).await {
        Ok(head) => Format::of_file(&crate::inside::real_name(&head, path)) == Some(Format::Tiff),
        Err(e) => {
            phone.failed(store, &e).await;
            false
        }
    }
}

fn of_file(rt: &tokio::runtime::Handle, store: &Store, path: &str, listed: Option<&File>, phone: &PhoneGone) -> Option<Pages> {
    let read = || phone.read(rt, store, path, listed);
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
    let found = crate::tiff_file::pages(file).ok()?;
    let single = !found.cut && matches!(found.list.as_slice(), [page] if page.at == found.first);
    (!single).then(|| Pages { offsets: found.list.iter().map(|page| page.at).collect(), cut: found.cut })
}

/// The file whose pages are being printed, kept from a sheet to the next: its place among the
/// print's, and its bytes unless it could not be read.
pub(super) type Open = Option<(usize, Option<Vec<u8>>)>;

/// Page `page` of the file `file` of the print, `path`, as it is to be printed; `None` when it
/// cannot be read. On the print's thread.
pub(super) fn page(rt: &tokio::runtime::Handle, store: &Store, (path, listed): (&str, Option<&File>), pages: &Pages, (file, page): (usize, u32), layout: Layout, (open, phone): (&mut Open, &PhoneGone)) -> Option<Picture> {
    if open.as_ref().is_none_or(|o| o.0 != file) {
        // The one before goes first: never two in memory.
        *open = None;
        *open = Some((file, phone.read(rt, store, path, listed)));
    }
    let bytes = open.as_mut()?.1.as_mut()?;
    picture(bytes, *pages.offsets.get(page as usize)?, layout).map_err(|e| log!("print: {path}, page {page}: {e}")).ok()
}

/// The page whose directory is at `offset` in the TIFF `bytes`, upright, with its own density: the
/// header of `bytes` is left pointing at it (`tiff_file::point_at`).
pub(super) fn picture(bytes: &mut [u8], offset: u64, layout: Layout) -> Result<Picture, String> {
    crate::tiff_file::point_at(bytes, offset).ok_or("not a TIFF header")?;
    // The page alone can be larger than the first one, which `view_memory::read` looked at.
    let size = bytes.len() as u64;
    if let Some(need) = view_memory::estimate(bytes, size, NAME, Use::Whole).over_half(bytes.len(), size, NAME, crate::thumb_memory::ram()) {
        return Err(view_memory::error(need));
    }
    let pixels = crate::decode::decode_full(bytes, NAME)?.into_rgba8();
    Ok(Picture { pixels, density: density(bytes), layout })
}

/// The density of the page the header of `bytes` points at, from its own tags, as the page is
/// shown: of one lying on its side (Orientation 5 to 8) the tags say it of the picture as stored,
/// and a fax has twice the dots across. Not `Original::with_meta_of`, which copies the whole file
/// to read its EXIF: at each page, gigabytes for a long scan.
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
    let sideways = matches!(d.find_tag_unsigned::<u16>(Tag::Orientation), Ok(Some(5..=8)));
    let density = Density::new(unit, x, y)?;
    Some(if sideways { density.swapped() } else { density })
}
