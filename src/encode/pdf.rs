//! Saving pictures as PDF (#22), without the interface: the only place that writes one. A page
//! is one picture, already compressed: the document keeps nothing else of it in memory. With a
//! quality it is a plain JPEG, with its metadata inside; without loss, its pixels compressed as a
//! PNG does it, the transparency in a mask of its own, the EXIF said again in the XMP; pixels only black and only white in one
//! bit each, without loss whatever was chosen: smaller, and nothing lost. The PDF engine is not
//! needed.
//!
//! The page is measured as in printing (`print_layout`): turned as the picture, the picture
//! centred, never larger than its natural size. That size comes from the density of the original,
//! not from the metadata kept: "None" does not change the page.

use std::borrow::Cow;
use std::io::{Cursor, Write};

use image::codecs::png;
use image::{DynamicImage, ImageBuffer, Luma};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Ref, types::Predictor};

use super::{Blocks, Chroma, Format, Options, Original, pixels, profile_fits};
use crate::print_layout::{self, Item, Sheet, mm};
use crate::settings::PrintScaling;
use crate::transform::Turn;

/// Refused (Fluent id): the picture is more than a JPEG holds.
pub(crate) const TOO_LARGE: &str = "pdf-save-too-large";
/// Refused (Fluent id), said with the name of the file: the PDF would be past `LIMIT`.
pub(crate) const PAST_LIMIT: &str = "batch-pdf-too-large";

/// The largest PDF made, 1 GB: the PDF engine opens none larger (`pdf_engine::MAX_FILE`). Well
/// under the 2 GB of a stream, past which `pdf-writer` panics.
pub(crate) const LIMIT: usize = 1 << 30;

/// The longest side libjpeg-turbo writes.
pub(crate) const JPEG_SIDE: u32 = 65_500;

/// The margins of A4, A3 and Letter, in millimetres.
const MARGIN: f64 = 10.0;
/// The sides of a page every reader takes, in points (ISO 32000-1, annex C).
const SIDES: (f64, f64) = (3.0, 14_400.0);

/// The page a picture goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Paper {
    #[default]
    A4,
    A3,
    Letter,
    /// As large as the picture, without margins.
    Image,
}

impl Paper {
    pub const ALL: [Paper; 4] = [Paper::A4, Paper::A3, Paper::Letter, Paper::Image];

    /// Upright; `None` for `Image`, which has no size of its own.
    fn sheet(self) -> Option<Sheet> {
        let (w, h) = match self {
            Paper::A4 => (mm(210.0), mm(297.0)),
            Paper::A3 => (mm(297.0), mm(420.0)),
            Paper::Letter => (612.0, 792.0),
            Paper::Image => return None,
        };
        let m = mm(MARGIN);
        Some(Sheet::with_margins(w, h, m, m, m, m))
    }

    /// The page of `item`, turned as it, and the place of the picture there, from the top left
    /// corner; `None` for a picture without pixels.
    fn place(self, item: &Item) -> Option<print_layout::Page> {
        match self.sheet() {
            Some(sheet) => print_layout::page(0, item, &sheet, PrintScaling::Shrink),
            None => as_large((item.width, item.height), print_layout::natural_dpi(item.density.as_ref())),
        }
    }
}

/// The page as large as a picture of `w` × `h` pixels at `dpi`; `None` for one without pixels.
fn as_large((w, h): (u32, u32), dpi: f64) -> Option<print_layout::Page> {
    if w == 0 || h == 0 {
        return None;
    }
    // Past the longest side it is the page that gets smaller, not the picture's pixels.
    let point = (print_layout::POINTS_PER_INCH / dpi).min(SIDES.1 / f64::from(w.max(h)));
    let (width, height) = (f64::from(w) * point, f64::from(h) * point);
    let sheet = Sheet::with_margins(width.max(SIDES.0), height.max(SIDES.0), 0.0, 0.0, 0.0, 0.0);
    let image = print_layout::Rect { x: (sheet.width - width) / 2.0, y: (sheet.height - height) / 2.0, width, height };
    Some(print_layout::Page { item: 0, sheet, image })
}

/// The matrix that draws a picture, a square of side 1 in a PDF, turned by `turn` in the unit square.
fn unit_matrix(turn: Turn) -> [f64; 6] {
    let (flip, quarters) = turn.parts();
    let first = if flip { [-1.0, 0.0, 0.0, 1.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    // A quarter clockwise takes the point (x, y), from the bottom left, to (y, 1 - x).
    (0..quarters).fold(first, |[a, b, c, d, e, f], _| [b, -a, d, -c, f, 1.0 - e])
}

/// The size and whether it has one channel of a JPEG that every reader of PDF shows as it is:
/// baseline or progressive, 8 bits, greys or three colours that are not said to be RGB. It may be
/// turned by its EXIF, which a PDF does not read.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(crate) fn plain_jpeg(jpeg: &[u8]) -> Option<([u32; 2], bool)> {
    let (_, at, end) = crate::jpeg_segments::segments(jpeg).into_iter().find(|s| matches!(s.0, 0xC0..=0xC2))?;
    let &[8, h1, h0, w1, w0, channels @ (1 | 3), ref rest @ ..] = &jpeg[at + 4..end] else { return None };
    let named_rgb = channels == 3 && rest.iter().step_by(3).take(3).eq(b"RGB");
    (!named_rgb).then_some(([u16::from_be_bytes([w1, w0]).into(), u16::from_be_bytes([h1, h0]).into()], channels == 1))
}

/// How the bytes of a picture are compressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coding {
    /// A JPEG file as it is.
    Jpeg,
    /// The image data of a PNG: lines with a filter each.
    Png,
    /// Lines packed in bits, without filters.
    Bits,
}

/// A page already compressed: in memory only these bytes stay.
pub(crate) struct Page {
    size: (i32, i32),
    coding: Coding,
    /// One channel rather than three.
    grey: bool,
    /// Of each channel.
    pub(super) bits: u8,
    data: Vec<u8>,
    /// The transparency, compressed as the picture (`Coding::Png`).
    mask: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
    layout: print_layout::Page,
    /// How the picture is drawn turned on the page: a JPEG as it is, as its EXIF says.
    turn: Turn,
}

impl Page {
    fn streams(&self) -> impl Iterator<Item = &Vec<u8>> {
        std::iter::once(&self.data).chain(&self.mask).chain(&self.icc).chain(&self.xmp)
    }

    /// Its weight in the document, but for the few bytes that describe it.
    pub(crate) fn len(&self) -> usize {
        self.streams().map(Vec::len).sum()
    }
}

/// A PDF being written, one page after the other.
pub(crate) struct Document {
    pdf: Pdf,
    /// The next object.
    next: Ref,
    pages: Vec<Ref>,
    /// The XMP of the last picture.
    xmp: Option<Ref>,
    /// The most bytes the file may have.
    limit: usize,
}

const CATALOG: Ref = Ref::new(1);
const TREE: Ref = Ref::new(2);
const PICTURE: Name = Name(b"Im");

impl Document {
    pub(crate) fn new() -> Self {
        Self::within(LIMIT)
    }

    /// `new`, for a file of `limit` bytes at most.
    pub(crate) fn within(limit: usize) -> Self {
        Document { pdf: Pdf::with_settings(pdf_writer::Settings { pretty: false }), next: Ref::new(3), pages: Vec::new(), xmp: None, limit }
    }

    /// `page` after the others, or `PAST_LIMIT`, which leaves the document as it was.
    pub(crate) fn add(&mut self, page: Page) -> Result<(), String> {
        if page.len() > self.room() {
            return Err(PAST_LIMIT.to_string());
        }
        let icc = page.icc.as_ref().map(|icc| {
            let id = self.next.bump();
            let mut p = self.pdf.icc_profile(id, icc);
            p.n(if page.grey { 1 } else { 3 });
            id
        });
        self.xmp = page.xmp.as_ref().map(|xmp| {
            let id = self.next.bump();
            self.pdf.metadata(id, xmp);
            id
        });
        let mask = page.mask.as_ref().map(|mask| self.picture(&page, mask, true, (None, None, None)));
        let picture = self.picture(&page, &page.data, page.grey, (icc, self.xmp, mask));
        self.sheet(&page, picture);
        Ok(())
    }

    /// The samples `data` of `page`, in one channel (`grey`) or three: the picture, or its
    /// transparency.
    fn picture(&mut self, page: &Page, data: &[u8], grey: bool, (icc, xmp, mask): (Option<Ref>, Option<Ref>, Option<Ref>)) -> Ref {
        let id = self.next.bump();
        let mut x = self.pdf.image_xobject(id, data);
        x.width(page.size.0).height(page.size.1).bits_per_component(i32::from(page.bits));
        match icc {
            Some(icc) => x.color_space().icc_based(icc),
            None if grey => x.color_space().device_gray(),
            None => x.color_space().device_rgb(),
        }
        x.filter(if page.coding == Coding::Jpeg { Filter::DctDecode } else { Filter::FlateDecode });
        if page.coding == Coding::Png {
            let colors = if grey { 1 } else { 3 };
            x.decode_parms().predictor(Predictor::PngOptimum).colors(colors).bits_per_component(i32::from(page.bits)).columns(page.size.0);
        }
        if let Some(xmp) = xmp {
            x.metadata(xmp);
        }
        if let Some(mask) = mask {
            x.s_mask(mask);
        }
        id
    }

    /// The page itself, with the `picture` in its place: a PDF measures from the bottom.
    fn sheet(&mut self, page: &Page, picture: Ref) {
        let (sheet, at) = (&page.layout.sheet, &page.layout.image);
        let mut content = Content::new();
        content.save_state();
        let [a, b, c, d, e, f] = unit_matrix(page.turn);
        let bottom = sheet.height - at.y - at.height;
        content.transform([a * at.width, b * at.height, c * at.width, d * at.height, at.x + e * at.width, bottom + f * at.height].map(|v| v as f32));
        content.x_object(PICTURE);
        content.restore_state();
        let (drawing, id) = (self.next.bump(), self.next.bump());
        self.pdf.stream(drawing, &content.finish());
        let mut p = self.pdf.page(id);
        p.parent(TREE).media_box(pdf_writer::Rect::new(0.0, 0.0, sheet.width as f32, sheet.height as f32)).contents(drawing);
        p.resources().x_objects().pair(PICTURE, picture);
        p.finish();
        self.pages.push(id);
    }

    pub(crate) fn pages(&self) -> usize {
        self.pages.len()
    }

    /// Its weight so far.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.pdf.len()
    }

    /// The bytes left for other pages.
    pub(crate) fn room(&self) -> usize {
        self.limit.saturating_sub(self.pdf.len())
    }

    /// The file. The XMP of a picture alone is the document's too, where the readers look for
    /// the title and the author. An error for a document without pages, or `PAST_LIMIT`.
    pub(crate) fn finish(mut self) -> Result<Vec<u8>, String> {
        if self.pages() == 0 {
            return Err("a PDF without pages".to_string());
        }
        let count = i32::try_from(self.pages()).map_err(|e| e.to_string())?;
        self.pdf.pages(TREE).kids(self.pages.iter().copied()).count(count);
        let mut catalog = self.pdf.catalog(CATALOG);
        catalog.pages(TREE);
        if let Some(xmp) = self.xmp.filter(|_| count == 1) {
            catalog.metadata(xmp);
        }
        catalog.finish();
        let file = self.pdf.finish();
        if file.len() > self.limit { Err(PAST_LIMIT.to_string()) } else { Ok(file) }
    }
}

impl Original {
    /// The page of this picture, turned as `o` says.
    pub(crate) fn pdf_page(&self, o: &Options) -> Result<Page, String> {
        let turned = o.turn.turned(&self.image);
        self.pdf_page_of(turned.as_ref().unwrap_or(&self.image), o)
    }

    /// What goes on the page, already turned, as a file to look at: a JPEG, or a PNG for a page
    /// without loss. For the preview, without the PDF engine.
    pub(crate) fn pdf_picture(&self, o: &Options) -> Result<Vec<u8>, String> {
        let turned = o.turn.turned(&self.image);
        let image = turned.as_ref().unwrap_or(&self.image);
        if o.pdf_lossless || only_black_and_white(image) {
            return self.encode(&Options { format: Format::Png, png_level: 6, png_filter: super::PngFilter::Adaptive, ..*o });
        }
        self.pdf_jpeg(image, o).map(|(file, ..)| file)
    }

    /// This picture alone in a PDF, its pixels `image` already turned.
    pub(super) fn pdf_file(&self, image: &DynamicImage, o: &Options) -> Result<Vec<u8>, String> {
        let mut d = Document::new();
        d.add(self.pdf_page_of(image, o)?)?;
        d.finish()
    }

    fn pdf_page_of(&self, image: &DynamicImage, o: &Options) -> Result<Page, String> {
        let (width, height) = (image.width(), image.height());
        let density = self.density.map(|d| if o.turn.sideways() { d.swapped() } else { d });
        let layout = o.pdf_paper.place(&Item { width, height, density }).ok_or("a picture without pixels")?;
        let side = |v: u32| i32::try_from(v).map_err(|_| TOO_LARGE.to_string());
        let size = (side(width)?, side(height)?);
        let bits = only_black_and_white(image).then(|| in_bits(image)).transpose()?;
        if bits.is_none() && !o.pdf_lossless {
            let (data, b, grey) = self.pdf_jpeg(image, o)?;
            let xmp = b.xmp.map(|x| crate::xmp::without_format(x, width, height));
            return Ok(Page { size, coding: Coding::Jpeg, grey, bits: 8, data, mask: None, icc: b.icc, xmp, layout, turn: Turn::default() });
        }
        let b = self.blocks_turned(Format::Pdf, width, height, o);
        let xmp = described(&b, width, height);
        if let Some(data) = bits {
            let icc = b.icc.filter(|p| profile_fits(p, true));
            return Ok(Page { size, coding: Coding::Bits, grey: true, bits: 1, data, mask: None, icc, xmp, layout, turn: Turn::default() });
        }
        let image = pixels(image, Format::Png);
        let grey = !image.color().has_color();
        let bits = if image.color().bytes_per_pixel() / image.color().channel_count() == 2 { 16 } else { 8 };
        let (colour, mask) = apart(&image);
        let (data, mask) = (compressed(&colour)?, mask.map(|m| compressed(&m)).transpose()?);
        Ok(Page { size, coding: Coding::Png, grey, bits, data, mask, icc: b.icc.filter(|p| profile_fits(p, grey)), xmp, layout, turn: Turn::default() })
    }

    /// The resolution of a page of its own for a scan or a photo (Piero, 1/1/2027): what its file
    /// says, if it is one a scanner has, else 300 dpi.
    #[cfg(feature = "pdf")]
    pub(crate) fn scan_dpi(&self) -> u32 {
        self.said_dpi().unwrap_or(300)
    }

    /// What the file says of a scanner's resolution.
    pub(crate) fn said_dpi(&self) -> Option<u32> {
        self.density.as_ref().and_then(print_layout::dpi).map(|d| d.round() as u32).filter(|d| (150..=1200).contains(d))
    }

    /// A page as large as this picture at `dpi`, with nothing lost and all its metadata. `image`: its
    /// pixels already turned by `turn`, as they are seen. `file`: what it was read from, which goes
    /// into the page byte for byte if it is a JPEG (`plain_jpeg`), turned there as its EXIF and then
    /// `turn` say.
    #[cfg(feature = "pdf")]
    pub(crate) fn scan_page(&self, image: &DynamicImage, file: Option<&[u8]>, turn: Turn, dpi: u32) -> Result<Page, String> {
        let layout = as_large((image.width(), image.height()), f64::from(dpi.max(1))).ok_or("a picture without pixels")?;
        let options = Options { turn, pdf_lossless: true, pdf_paper: Paper::Image, ..Default::default() };
        let Some((file, grey, turn)) = file.and_then(|file| as_it_is(file, image, turn)) else {
            return Ok(Page { layout, ..self.pdf_page_of(image, &options)? });
        };
        let b = self.blocks_turned(Format::Jpeg, image.width(), image.height(), &options);
        let size = plain_jpeg(file).map(|(size, _)| size.map(|v| v as i32)).ok_or("not a JPEG")?;
        let xmp = b.xmp.map(|x| crate::xmp::without_format(x, image.width(), image.height()));
        Ok(Page { size: size.into(), coding: Coding::Jpeg, grey, bits: 8, data: file.to_vec(), mask: None, icc: b.icc.filter(|p| profile_fits(p, grey)), xmp, layout, turn })
    }

    /// The JPEG of a page with a quality, what of the metadata is written with it, and whether it
    /// has one channel. A plain JPEG, whatever was left ticked for a JPEG file: readers of PDF
    /// know neither the arithmetic coding nor the lossless mode. A grey picture in greys, so that
    /// its profile stays with it.
    fn pdf_jpeg(&self, image: &DynamicImage, o: &Options) -> Result<(Vec<u8>, Blocks, bool), String> {
        if image.width().max(image.height()) > JPEG_SIDE {
            return Err(TOO_LARGE.to_string());
        }
        let grey = o.chroma == Chroma::Grey || !image.color().has_color();
        let chroma = if grey { Chroma::Grey } else { o.chroma };
        let o = Options { format: Format::Jpeg, chroma, jpeg_lossless: false, arithmetic: false, progressive: false, optimize: true, ..*o };
        let mut b = self.blocks_turned(Format::Jpeg, image.width(), image.height(), &o);
        b.icc = b.icc.filter(|p| profile_fits(p, grey));
        let file = crate::encoders::jpeg(&pixels(image, Format::Jpeg), &o, &b)?;
        Ok((file, b, grey))
    }
}

/// The JPEG `file` if it goes into a PDF as it is, whether it has one channel, and how it is turned
/// there to be seen as `image`: as its EXIF says, then by `turn`. One that does not end, or of another
/// size than `image`, does not.
#[cfg(feature = "pdf")]
fn as_it_is<'a>(file: &'a [u8], image: &DynamicImage, turn: Turn) -> Option<(&'a [u8], bool, Turn)> {
    let ([w, h], grey) = plain_jpeg(file)?;
    crate::save_back::jpeg_end(file)?;
    let turn = turn.after(crate::transform::exif_turn(file));
    let seen = if turn.sideways() { (h, w) } else { (w, h) };
    (seen == (image.width(), image.height())).then_some((file, grey, turn))
}

/// The XMP of a picture without loss, whose pixels have no place for an EXIF or an IPTC: the
/// IPTC is already in it (`Format::iptc_in_xmp`), and what the EXIF says joins it here. Both are
/// already without the place, or empty, as "Metadata" asks (`Original::blocks`).
fn described(b: &Blocks, w: u32, h: u32) -> Option<Vec<u8>> {
    let xmp = match &b.exif {
        Some(exif) => crate::xmp::with_exif(b.xmp.as_deref(), exif, w, h),
        None => b.xmp.clone(),
    };
    xmp.map(|x| crate::xmp::without_format(x, w, h))
}

/// Every pixel is pure black or pure white, and opaque.
fn only_black_and_white(image: &DynamicImage) -> bool {
    use DynamicImage::*;
    let color = image.color();
    let (channels, bytes) = (usize::from(color.channel_count()), usize::from(color.bytes_per_pixel()));
    if bytes == 0 || !matches!(image, ImageLuma8(_) | ImageLumaA8(_) | ImageRgb8(_) | ImageRgba8(_) | ImageLuma16(_) | ImageLumaA16(_) | ImageRgb16(_) | ImageRgba16(_)) {
        return false;
    }
    // In 8 and in 16 bits alike: every byte 0, or every byte 255.
    let colours = if color.has_alpha() { bytes / channels * (channels - 1) } else { bytes };
    image.as_bytes().chunks_exact(bytes).all(|p| (p[0] == 0 || p[0] == 255) && p[1..colours].iter().all(|b| *b == p[0]) && p[colours..].iter().all(|b| *b == 255))
}

/// The pixels of a picture `only_black_and_white`, one bit each, white 1, compressed.
fn in_bits(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let bytes = usize::from(image.color().bytes_per_pixel());
    let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let mut packed = Vec::new();
    for line in image.as_bytes().chunks_exact(bytes * image.width() as usize) {
        packed.clear();
        packed.resize((image.width() as usize).div_ceil(8), 0u8);
        for (i, p) in line.chunks_exact(bytes).enumerate() {
            packed[i / 8] |= (p[0] & 0x80) >> (i % 8);
        }
        out.write_all(&packed).map_err(|e| e.to_string())?;
    }
    out.finish().map_err(|e| e.to_string())
}

/// The colours of `image` and, when some of it is transparent, its transparency.
fn apart(image: &DynamicImage) -> (Cow<'_, DynamicImage>, Option<DynamicImage>) {
    use DynamicImage::*;
    let (w, h) = (image.width(), image.height());
    // The last channel of each pixel.
    fn last<T: image::Primitive>(samples: &[T], channels: usize, (w, h): (u32, u32)) -> Option<ImageBuffer<Luma<T>, Vec<T>>> {
        let mask: Vec<T> = samples.chunks_exact(channels).map(|p| p[channels - 1]).collect();
        if mask.iter().all(|a| *a == T::DEFAULT_MAX_VALUE) { None } else { ImageBuffer::from_raw(w, h, mask) }
    }
    match image {
        ImageLumaA8(i) => (Cow::Owned(ImageLuma8(image.to_luma8())), last(i.as_raw(), 2, (w, h)).map(ImageLuma8)),
        ImageRgba8(i) => (Cow::Owned(ImageRgb8(image.to_rgb8())), last(i.as_raw(), 4, (w, h)).map(ImageLuma8)),
        ImageLumaA16(i) => (Cow::Owned(ImageLuma16(image.to_luma16())), last(i.as_raw(), 2, (w, h)).map(ImageLuma16)),
        ImageRgba16(i) => (Cow::Owned(ImageRgb16(image.to_rgb16())), last(i.as_raw(), 4, (w, h)).map(ImageLuma16)),
        _ => (Cow::Borrowed(image), None),
    }
}

/// The image data of the PNG of `image`: what a PDF reads as `Coding::Png`, 16 bits with the high
/// byte first as it wants them.
fn compressed(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut file = Cursor::new(Vec::new());
    let encoder = png::PngEncoder::new_with_quality(&mut file, png::CompressionType::Level(6), png::FilterType::Adaptive);
    image.write_with_encoder(encoder).map_err(|e| e.to_string())?;
    let file = file.into_inner();
    Ok(super::png_chunks::walk(&file).filter(|(_, kind, _)| *kind == b"IDAT").flat_map(|(.., data)| data).copied().collect())
}

#[cfg(test)]
mod tests;
