//! Encoding an image again in another format, without the interface: every option each encoder
//! offers is there: libjpeg-turbo for JPEG, `image` for PNG, GIF, BMP and QOI, libwebp for WebP,
//! ravif for AVIF, FFmpeg and libheif for HEIC (`heic_write`), `tiff` for TIFF, `image` for ICO, TGA, PNM, OpenEXR, Radiance HDR and Farbfeld. Writing back over the original: `save_back`.


pub mod density;
pub mod jfif;
pub mod jpeg_quality;
pub(crate) mod pdf;
pub(crate) mod png_chunks;
pub mod texts;
use std::borrow::Cow;
use std::io::Cursor;

use image::codecs::{bmp, farbfeld, gif, hdr, ico, openexr, png, pnm, qoi, tga};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader};

use crate::decode::light;
use crate::encoders;
use crate::meta_strip::Keep;
use crate::transform::Turn;

/// Output formats, all with encoders in the program but HEIC, whose HEVC encoder is FFmpeg's
/// (patents, `heic_write`). No JPEG XL (no encoder yet).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
    Avif,
    /// Written by FFmpeg (#388): in the list greyed, or offering it, when none can (`heic_write`).
    Heic,
    Tiff,
    Bmp,
    Gif,
    Qoi,
    Ico,
    Tga,
    Pnm,
    Exr,
    Hdr,
    Farbfeld,
    /// One picture on a page (#22), written by `pdf`.
    Pdf,
}

impl Format {
    pub const ALL: [Format; 16] = [
        Format::Jpeg,
        Format::Png,
        Format::Webp,
        Format::Avif,
        Format::Heic,
        Format::Tiff,
        Format::Bmp,
        Format::Gif,
        Format::Qoi,
        Format::Ico,
        Format::Tga,
        Format::Pnm,
        Format::Exr,
        Format::Hdr,
        Format::Farbfeld,
        Format::Pdf,
    ];
    /// The most used, first in every list of output formats, in this order (Piero, 23/12).
    const USUAL: [Format; 7] = [Format::Jpeg, Format::Png, Format::Webp, Format::Avif, Format::Heic, Format::Tiff, Format::Pdf];

    /// The order of every list of output formats (Save as, Convert, Export drawing): the most used,
    /// then all the others by name, under a line (`convert::format_entries`).
    pub fn listed() -> (Vec<Format>, Vec<Format>) {
        let mut others: Vec<_> = Format::ALL.into_iter().filter(|f| !Format::USUAL.contains(f)).collect();
        others.sort_by_key(|f| f.label().to_lowercase());
        (Format::USUAL.to_vec(), others)
    }

    /// The formats "Save" writes back over an original. The others only as "Save as…": an ICO
    /// holds several sizes, OpenEXR and HDR more than what is shown.
    const BACK: [Format; 8] = [Format::Jpeg, Format::Png, Format::Webp, Format::Avif, Format::Tiff, Format::Bmp, Format::Gif, Format::Qoi];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
            Format::Webp => "webp",
            Format::Avif => "avif",
            Format::Heic => "heic",
            Format::Tiff => "tif",
            Format::Bmp => "bmp",
            Format::Gif => "gif",
            Format::Qoi => "qoi",
            Format::Ico => "ico",
            Format::Tga => "tga",
            Format::Pnm => "pnm",
            Format::Exr => "exr",
            Format::Hdr => "hdr",
            Format::Farbfeld => "ff",
            Format::Pdf => "pdf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Jpeg => "JPEG",
            Format::Png => "PNG",
            Format::Webp => "WebP",
            Format::Avif => "AVIF",
            Format::Heic => "HEIC",
            Format::Tiff => "TIFF",
            Format::Bmp => "BMP",
            Format::Gif => "GIF",
            Format::Qoi => "QOI",
            Format::Ico => "ICO",
            Format::Tga => "TGA",
            Format::Pnm => "PNM",
            Format::Exr => "OpenEXR",
            Format::Hdr => "Radiance HDR",
            Format::Farbfeld => "Farbfeld",
            Format::Pdf => "PDF",
        }
    }

    /// Can keep the metadata (the others drop it): EXIF, colour profile and XMP in all of them, IPTC
    /// in JPEG, PNG and TIFF (in WebP, AVIF and HEIC its fields go into the XMP). A PDF keeps them
    /// with each picture (`pdf`).
    pub fn holds_meta(self) -> bool {
        matches!(self, Format::Jpeg | Format::Png | Format::Webp | Format::Avif | Format::Heic | Format::Tiff | Format::Pdf)
    }

    /// No place for IPTC, nor for a density outside the EXIF. A PDF: its pages without loss (the
    /// JPEG of the others is written as a JPEG).
    fn iptc_in_xmp(self) -> bool {
        matches!(self, Format::Webp | Format::Avif | Format::Heic | Format::Pdf)
    }

    /// Of the metadata, keeps only the pixel density (with a unit), in its header: BMP. The
    /// other formats outside `holds_meta` keep nothing.
    pub fn holds_density_only(self) -> bool {
        self == Format::Bmp
    }

    /// The Fluent id of the "Keep the metadata" box for this format: it names what is kept.
    pub fn meta_label(self) -> &'static str {
        if self.holds_density_only() { "convert-keep-density" } else { "convert-keep-meta" }
    }

    /// The format a file can be saved back in after a turn ("Save"), from its name: that of
    /// `inside::real_name` where its content is at hand (what is inside, animated or not, is
    /// looked at by `save_back::can_turn_in_place`). The other names
    /// of a JPEG (`.jpeg`, `.jfif`, `.jpe`) and of a TIFF (`.tiff`) count as theirs.
    pub fn of_file(name: &str) -> Option<Format> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        let ext = match ext.as_str() {
            "jpeg" | "jfif" | "jpe" => "jpg",
            "tiff" => "tif",
            e => e,
        };
        Format::BACK.into_iter().find(|f| f.ext() == ext)
    }
}

/// Can an image with this name be saved over itself (its format written back)? What is inside
/// is looked at later, by `save_back::can_turn_in_place`.
pub fn saves_back(name: &str) -> bool {
    Format::of_file(name).is_some() || (crate::psd::writable() && crate::psd::is_psd(name))
}

/// JPEG colour resolution: full (4:4:4), half across (4:2:2), half both ways (4:2:0), or none (greys).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chroma {
    Full,
    Half,
    Quarter,
    Grey,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PngFilter {
    Adaptive,
    None,
    Sub,
    Up,
    Avg,
    Paeth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TiffCompression {
    None,
    Lzw,
    DeflateFast,
    Deflate,
    DeflateBest,
    PackBits,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    pub format: Format,
    /// What the new file keeps of the original's metadata (#55).
    pub meta: Keep,
    pub jpeg_quality: u8,
    pub chroma: Chroma,
    pub progressive: bool,
    pub optimize: bool,
    pub arithmetic: bool,
    pub jpeg_lossless: bool,
    /// 0 = no compression, 9 = the most.
    pub png_level: u8,
    pub png_filter: PngFilter,
    pub webp_lossless: bool,
    pub webp_quality: u8,
    /// libwebp "method": 0 fast … 6 slow and smaller.
    pub webp_effort: u8,
    /// Lossless only: 100 = off, lower = smaller file with slight changes.
    pub near_lossless: u8,
    pub sharp_yuv: bool,
    pub avif_quality: u8,
    pub avif_alpha_quality: u8,
    /// 1 slow and smaller … 10 fast.
    pub avif_speed: u8,
    pub avif_ten_bit: bool,
    /// RGB instead of YCbCr inside the file: larger, for graphics.
    pub avif_rgb: bool,
    /// 0-100, as libheif's own encoders take it (x265's CRF (100 − quality) / 2).
    pub heic_quality: u8,
    /// 10 bits, when FFmpeg's encoder has them (`heic_write::Ready::ten_bit`).
    pub heic_ten_bit: bool,
    pub tiff: TiffCompression,
    pub tiff_predictor: bool,
    /// GIF colour reduction: 1 fast … 30 best.
    pub gif_quality: u8,
    /// TGA with run-length compression (smaller; a few old programs read only uncompressed).
    pub tga_rle: bool,
    /// PDF: with a quality its pictures are JPEG, by `jpeg_quality` and `chroma`.
    pub pdf_paper: pdf::Paper,
    pub pdf_lossless: bool,
    /// Flips and quarter turns made in the viewer.
    pub turn: Turn,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            format: Format::Jpeg,
            meta: Keep::All,
            jpeg_quality: 90,
            chroma: Chroma::Quarter,
            progressive: false,
            optimize: true,
            arithmetic: false,
            jpeg_lossless: false,
            png_level: 6,
            png_filter: PngFilter::Adaptive,
            webp_lossless: false,
            webp_quality: 80,
            webp_effort: 4,
            near_lossless: 100,
            sharp_yuv: false,
            avif_quality: 80,
            avif_alpha_quality: 80,
            avif_speed: 6,
            avif_ten_bit: false,
            avif_rgb: false,
            heic_quality: 50,
            heic_ten_bit: false,
            tiff: TiffCompression::Lzw,
            tiff_predictor: true,
            gif_quality: 21,
            tga_rle: true,
            pdf_paper: pdf::Paper::A4,
            pdf_lossless: false,
            turn: Turn::default(),
        }
    }
}

/// The original, decoded once, with its metadata.
#[derive(Clone)]
pub struct Original {
    /// Already turned upright (EXIF orientation applied).
    pub image: DynamicImage,
    /// EXIF with the orientation set back to "upright", since the pixels are already turned.
    exif: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
    /// Photoshop block, with the IPTC.
    irb: Option<Vec<u8>>,
    /// The segments of a JPEG's extended XMP (`meta_write::jpeg_xmp_ext`).
    xmp_ext: Vec<Vec<u8>>,
    /// A JPEG's quality and subsampling, when they can be read (`jpeg_quality::of`).
    pub jpeg: Option<(u8, Chroma)>,
    /// The pixel density and its unit (`density::read`), written into every file made from it
    /// that can hold one.
    density: Option<density::Density>,
    /// An Ultra HDR photo opened in Save in another format: what writes it as JPEG still Ultra
    /// HDR (#66). Not used by `encode`, which writes the picture alone.
    pub hdr: Option<std::sync::Arc<crate::ultrahdr::Source>>,
    /// The OpenEXR, Radiance HDR or PFM file this picture is from, and how it was turned since: an EXR or
    /// HDR is made of its own values, over white too (LN-C5). Changed otherwise (`None`), of `image`.
    pub scene: Option<(std::sync::Arc<Vec<u8>>, Option<Turn>)>,
    /// The XMP of the sidecar of a photo that is not RAW (#24), as read: for the copies written
    /// from the file itself rather than from these blocks (an Ultra HDR photo, a lossless turn),
    /// which join it to the file's XMP (`xmp::joined`).
    pub sidecar: Option<Vec<u8>>,
    /// What was read differently from a 3D model's file (`Mesh::warnings`): Save as… says the
    /// new file has it so (#179). Not written into the file.
    pub notes: Vec<&'static str>,
    /// The texts of a PNG and its colour chunks, the comments of a JPEG or a GIF (#218).
    texts: texts::Texts,
    /// The small trailer of a plain Samsung photo (`save_back::samsung_tail`). Not written by
    /// `encode`: Save as… puts it back after a JPEG with all the metadata (audit 6/12 E.1).
    pub samsung_tail: Option<Vec<u8>>,
    /// Which page of a TIFF it is (#439): what saves over that file finds it there by this.
    pub mark: Option<crate::tiff_file::mark::Mark>,
    /// The editor changed the picture (more than flips and quarter turns), or Convert cut it: no picture of the
    /// original goes with the metadata, in none of their blocks (`blocks`), nor what may hold one
    /// and cannot be told: what a cover box hides, or a crop leaves out, could be seen there.
    pub edited: bool,
    /// What the file itself lacks, whatever is made from it: the end of its picture (`cut`,
    /// JXLTRONCO), metadata not read from it (`unread`, METMUTI).
    lacks: encoders::LeftOut,
}

/// The metadata of a file being written, made to fit its pixels (`Original::blocks`).
#[derive(Default)]
pub(crate) struct Blocks {
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
    pub irb: Option<Vec<u8>>,
    /// The original's pixel density, turned with the pixels; each encoder writes it where its
    /// format keeps it (the EXIF already has it).
    pub density: Option<density::Density>,
    /// The text chunks of a PNG for a PNG, its colour chunks (`texts::Texts`).
    pub png_text: Vec<([u8; 4], Vec<u8>)>,
    pub png_color: Vec<([u8; 4], Vec<u8>)>,
    /// The comments of a JPEG for a JPEG.
    pub jpeg_comments: Vec<Vec<u8>>,
}

impl Original {

    /// `image` with the metadata of the file `bytes` (not decoded again).
    pub fn with_meta(image: DynamicImage, bytes: &[u8]) -> Original {
        Original::with_meta_of(image, bytes, "")
    }

    /// As `with_meta`; the file's `name` tells the formats ImageMagick reads, whose metadata only
    /// ImageMagick gives.
    pub fn with_meta_of(image: DynamicImage, bytes: &[u8], name: &str) -> Original {
        Original::with_meta_beside(image, bytes, name, None)
    }

    /// As `with_meta_of`, with the XMP of the photo's `sidecar` (#24): for a RAW photo in place of
    /// the file's own, as Lightroom reads it, and its position in the EXIF; for another photo
    /// added to the file's own, its values first, as digiKam reads it (`xmp::with_sidecar`).
    pub fn with_meta_beside(image: DynamicImage, bytes: &[u8], name: &str, sidecar: Option<&[u8]>) -> Original {
        let name = &*crate::inside::real_name(bytes, name);
        // RAW: the EXIF of every maker (`raw_meta`), the profile of the decoded pixels, the XMP,
        // the IPTC where it is in a TIFF tag. Only for a RAW file as it is decoded, by its name or
        // what it holds (`inside`): rawler also takes for a RAW a TIFF with a camera's make and
        // model (#215).
        let place = sidecar.map(crate::xmp_fields::read).and_then(|f| Some((f.gps?, f.altitude)));
        if let Some(raw) = crate::decode::is_raw(name).then(|| crate::raw_meta::read_placed(bytes, place)).flatten() {
            let x = crate::meta_write::read(bytes, None);
            let density = density::read(bytes, raw.exif.as_deref(), x.irb.as_deref());
            // Its Camera Raw settings (and darktable's history) are not in the pixels EyeCanSee
            // develops: they go.
            let xmp = sidecar.map(<[u8]>::to_vec).or(raw.xmp).or(x.xmp).map(|m| crate::xmp::without_camera_raw(&m, image.width(), image.height()));
            return Original { density, ..Original::upright(image, raw.exif, raw.icc, xmp, x.irb) };
        }
        // As found in the formats `image` reads (JPEG, PNG, WebP, TIFF), then in the file itself
        // (`meta_write::read`, JPEG XL too), then from ImageMagick for the formats it reads.
        let mut d = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok().and_then(|r| r.into_decoder().ok());
        let (exif, icc) = d.as_mut().map(|d| (d.exif_metadata().ok().flatten(), d.icc_profile().ok().flatten())).unwrap_or_default();
        let mut x = crate::meta_write::read(bytes, d.as_mut().map(|d| d as &mut dyn ImageDecoder));
        if crate::decode::is_magick(name) {
            let m = crate::decode::magick_meta(bytes);
            x = crate::meta_write::Extra { xmp: x.xmp.or(m.xmp), irb: x.irb.or(m.irb), icc: x.icc.or(m.icc), exif: x.exif.or(m.exif) };
        }
        // Some programs write the EXIF of a WebP or a PNG with the start of a JPEG's segment before it.
        let exif = exif.or(x.exif).map(|e| e.strip_prefix(b"Exif\0\0").map(<[u8]>::to_vec).unwrap_or(e)).or_else(|| crate::meta::exif_chunk(bytes));
        // The sidecar's position in the EXIF too, as for a RAW photo: one place in the copy.
        let exif = match (exif, place) {
            (Some(e), Some(p)) => Some(crate::exif_place::placed(&e, p).unwrap_or(e)),
            (e, _) => e,
        };
        let xmp_ext = x.xmp.as_deref().map_or_else(Vec::new, |m| crate::meta_write::jpeg_xmp_ext(bytes, m));
        // With a sidecar, an XMP that cannot be read is not joined to it.
        let unread = crate::meta_unread::in_file(bytes, (exif.is_some(), x.xmp.is_some())) || sidecar.is_some() && !x.xmp.as_deref().is_none_or(crate::xmp::readable);
        let lacks = encoders::LeftOut { cut: crate::decode::cut::end_missing(bytes), unread, ..Default::default() };
        // The sidecar's development settings (darktable's history) are not in these pixels either.
        if let Some(side) = sidecar {
            x.xmp = Some(crate::xmp::joined(x.xmp.as_deref(), side, image.width(), image.height()));
        }
        let density = density::read(bytes, exif.as_deref(), x.irb.as_deref());
        let sidecar = sidecar.map(<[u8]>::to_vec);
        let texts = texts::read(bytes);
        Original { xmp_ext, jpeg: jpeg_quality::of(bytes), density, sidecar, texts, samsung_tail: crate::save_back::samsung_tail(bytes).map(<[u8]>::to_vec), lacks, ..Original::upright(image, exif, icc.or(x.icc), x.xmp, x.irb) }
    }

    /// A picture made here (a video's frame, #16) with the EXIF made for it.
    pub fn with_exif(image: DynamicImage, exif: Option<Vec<u8>>) -> Original {
        Original::upright(image, exif, None, None, None)
    }

    /// The pixels are already turned upright: the EXIF orientation is set back to "upright".
    fn upright(image: DynamicImage, mut exif: Option<Vec<u8>>, icc: Option<Vec<u8>>, xmp: Option<Vec<u8>>, irb: Option<Vec<u8>>) -> Original {
        if let Some(chunk) = &mut exif {
            let _ = Orientation::remove_from_exif_chunk(chunk);
        }
        Original { image, exif, icc, xmp, irb, xmp_ext: Vec::new(), jpeg: None, density: None, hdr: None, scene: None, sidecar: None, notes: Vec::new(), texts: texts::Texts::default(), samsung_tail: None, mark: None, edited: false, lacks: Default::default() }
    }

    #[cfg(test)]
    pub fn with_xmp(self, xmp: &[u8]) -> Original {
        Original { xmp: Some(xmp.to_vec()), ..self }
    }

    /// For a picture written without what followed it in the file (Motion Photo video, Ultra HDR
    /// gain map): the XMP that describes those goes (`xmp::alone`).
    pub fn alone(mut self) -> Original {
        let (w, h) = (self.image.width(), self.image.height());
        self.xmp = self.xmp.map(|x| crate::xmp::alone(&x, w, h));
        self
    }

    /// `image` with this one's metadata, without copying these pixels (the editor's Resize).
    pub fn with_image(&self, image: DynamicImage) -> Original {
        let (exif, icc, xmp, irb, xmp_ext) = (self.exif.clone(), self.icc.clone(), self.xmp.clone(), self.irb.clone(), self.xmp_ext.clone());
        let texts = self.texts.clone();
        Original { image, exif, icc, xmp, irb, xmp_ext, jpeg: self.jpeg, density: self.density, hdr: self.hdr.clone(), scene: None, sidecar: self.sidecar.clone(), notes: self.notes.clone(), texts, samsung_tail: self.samsung_tail.clone(), mark: self.mark, edited: self.edited, lacks: self.lacks }
    }

    /// Changed by the editor, or cut by Convert, or not (`edited`).
    pub fn changed(mut self, edited: bool) -> Original {
        self.edited = edited;
        self
    }

    /// The pixel density of the file (`density::read`): the size of an image on paper (#385).
    #[cfg(feature = "print")]
    pub fn density(&self) -> Option<density::Density> {
        self.density
    }

    /// The pixels were turned by `turn` after this was made (the editor, Convert and resize):
    /// a quarter turn exchanges the density across and down.
    pub fn turned(mut self, turn: Turn) -> Original {
        if turn.sideways() {
            self.density = self.density.map(density::Density::swapped);
        }
        self.upside(turn)
    }

    /// The pixels were turned by `turn`: upside down, the Photo Sphere tags of a panorama go
    /// (#188, `xmp::without_pano`); turned on its side, its size says it (`xmp_pano`).
    pub fn upside(self, turn: Turn) -> Original {
        self.part(turn.upside_down())
    }

    /// With `part`, no longer the whole picture (cropped, turned by an angle): the Photo Sphere tags
    /// go, as a part has at times the shape of the whole (D562).
    pub fn part(mut self, part: bool) -> Original {
        if part {
            self.xmp = self.xmp.map(|x| crate::xmp::without_pano(&x));
        }
        self
    }

    /// Has something "Keep the metadata" keeps: a pixel density alone counts too, so that it can
    /// be left out.
    pub fn has_meta(&self) -> bool {
        self.exif.is_some() || self.icc.is_some() || self.xmp.is_some() || self.irb.is_some() || self.density.is_some() || !self.texts.is_empty()
    }

    /// Records the place where the photo was taken, in a `format` file: a position in the EXIF, or
    /// a place that "All but the place" would take out of the XMP or the Photoshop block. An EXIF or
    /// an XMP that cannot be read counts, as that choice leaves it out whole.
    pub fn has_place(&self, format: Format) -> bool {
        #[cfg(test)]
        PLACES_ASKED.with(|n| n.set(n.get() + 1));
        if self.exif.as_deref().is_some_and(crate::meta_strip::exif_has_position) {
            return true;
        }
        let (w, h) = (self.image.width(), self.image.height());
        let (all, other) = (self.blocks(format, w, h, false, Keep::All), self.blocks(format, w, h, false, Keep::NoPlace));
        // Not whether the EXIF, the XMP or the block change: the copies of metadata in them, and the
        // comments of the XMP, go also without a place.
        all.exif.is_some() != other.exif.is_some()
            || all.exif.as_deref().is_some_and(crate::meta_strip::exif_copies_have_place)
            || all.xmp.as_deref().is_some_and(crate::xmp::has_place)
            || all.irb.as_deref().is_some_and(crate::meta_write::irb_has_place)
            || (format == Format::Jpeg && self.hdr.as_ref().is_some_and(|hdr| hdr.gain_has_place()))
    }

    /// "Keep the metadata" for a `format` file: whether it can be changed (something of this
    /// original would be kept) and the Fluent id of what pointing at it says. A BMP keeps a
    /// density with a unit and nothing else.
    pub fn meta_box(&self, format: Format) -> (bool, Option<&'static str>) {
        if !self.has_meta() {
            (false, Some("convert-no-meta"))
        } else if format.holds_meta() {
            (true, None)
        } else if format.holds_density_only() {
            (self.density.is_some_and(|d| d.per_metre_counts().is_some()), Some("convert-meta-density-only"))
        } else {
            (false, Some("convert-meta-unsupported"))
        }
    }

    /// The metadata for a `format` file of `w` × `h` pixels: sizes set, the old thumbnails out
    /// (they showed the original), the Camera Raw settings of the XMP marked as already in the
    /// pixels (`xmp::fix`). As `keep` says (#55): without the place, the GPS of the EXIF and the
    /// place in the XMP and the IPTC go (an XMP that cannot be read goes whole); with nothing, only
    /// the colour profile stays, which the picture needs to look right (and the colour chunks of
    /// a PNG, #218). The texts of a PNG and the comments of a JPEG stay in a file of the same
    /// format, and go into the XMP of the others (`texts::Texts::for_xmp`). Of an `edited` picture
    /// the EXIF is written again from its standard fields, without the maker note, and of the
    /// Photoshop block only what is known to hold no picture stays.
    fn blocks(&self, format: Format, w: u32, h: u32, sideways: bool, keep: Keep) -> Blocks {
        let png_color = self.texts.png_color.clone();
        let icc = if self.edited { self.icc.clone().and_then(whole_profile) } else { self.icc.clone() };
        if keep == Keep::Nothing {
            return Blocks { icc, png_color, ..Blocks::default() };
        }
        let no_place = keep == Keep::NoPlace;
        let mut exif = if self.edited { self.exif.as_deref().and_then(crate::meta::exif_of_fields) } else { self.exif.clone() };
        if let Some(e) = &mut exif {
            crate::meta::fit_exif(e, w, h);
            // One that cannot be walked may still have the place: it goes whole, as such an XMP.
            if no_place && !crate::meta_strip::exif_without_gps(e) {
                exif = None;
            }
        }
        let density = self.density.map(|d| if sideways { d.swapped() } else { d });
        if let Some(d) = density {
            let with = density::set_exif(exif.clone(), d, format.iptc_in_xmp());
            // A JPEG's EXIF that its new directory makes too large (#217): first without the
            // thumbnail's bytes at its end, which the directory would follow (`meta::without_tail`).
            exif = match with {
                Some(e) if format == Format::Jpeg && e.len() > crate::meta::JPEG_EXIF_MAX => density::set_exif(exif.map(crate::meta::without_tail), d, false),
                with => with,
            };
        }
        let irb = self.irb.as_deref().and_then(if self.edited { crate::meta_write::irb_without_pictures } else { crate::meta_write::fit_irb });
        let irb = if no_place { irb.and_then(|i| crate::meta_write::irb_without_place(&i)) } else { irb };
        // WebP, AVIF and HEIC have no place for IPTC: its fields go into the XMP.
        let iim = if format.iptc_in_xmp() { irb.as_deref().and_then(crate::meta_write::iim) } else { None };
        // The extended XMP of a JPEG joins the main packet, fitted and without the place as it; a
        // JPEG written splits it again when it is too large for one segment (`xmp_ext::split`).
        let ext = crate::meta_write::xmp_ext_packet(&self.xmp_ext);
        let texts = if self.edited { self.texts.without_data() } else { self.texts.clone() };
        let fields = texts.for_xmp(format);
        let (own, ext) = (self.xmp.as_deref(), ext.as_deref());
        let xmp = match (self.edited, no_place) {
            (true, _) => crate::xmp::fit_edited(own, w, h, (iim, fields), ext, no_place),
            (false, true) => crate::xmp::fit_without_place(own, w, h, iim, ext, fields),
            (false, false) => crate::xmp::fit_with(own, w, h, iim, ext, fields),
        };
        let (png_text, jpeg_comments) = (texts.png_text, texts.jpeg_comments);
        Blocks { exif, icc, xmp, irb, density, png_text, png_color, jpeg_comments }
    }

    /// `blocks` for the pixels turned by `o.turn`: upside down, without the Photo Sphere tags (#188).
    fn blocks_turned(&self, format: Format, w: u32, h: u32, o: &Options) -> Blocks {
        let mut b = self.blocks(format, w, h, o.turn.sideways(), o.meta);
        if o.turn.upside_down() {
            b.xmp = b.xmp.map(|x| crate::xmp::without_pano(&x));
        }
        b
    }

    /// What a file written with `o` leaves out of this original's metadata, too large for a
    /// JPEG's segments (#217), or not read (`unread`), and whether the picture itself is not whole
    /// (`cut`). Known before encoding: the metadata do not need the pixels.
    pub fn left_out(&self, o: &Options) -> encoders::LeftOut {
        let (cut, unread) = (self.lacks.cut, self.unread(o));
        // The pictures of a PDF with a quality are JPEG files; their XMP and profile are whole beside them.
        let pdf = o.format == Format::Pdf && !o.pdf_lossless;
        if !(o.format == Format::Jpeg || pdf) || o.meta == Keep::Nothing {
            return encoders::LeftOut { cut, unread, ..Default::default() };
        }
        let (w, h) = (self.image.width(), self.image.height());
        let (w, h) = if o.turn.sideways() { (h, w) } else { (w, h) };
        let left = encoders::jpeg_left_out(&self.blocks_turned(Format::Jpeg, w, h, o));
        encoders::LeftOut { xmp: left.xmp && !pdf, icc: left.icc && !pdf, cut, unread, ..left }
    }

    /// Whether a file written with `o` goes without metadata the original has and that cannot be read
    /// (METMUTI): not found in it (`meta_unread`), or a block that `blocks` leaves out because it cannot
    /// tell what it holds. One copied as it was is not said, nor anything with nothing kept.
    fn unread(&self, o: &Options) -> bool {
        if o.meta == Keep::Nothing || !o.format.holds_meta() {
            return false;
        }
        let no_place = o.meta == Keep::NoPlace;
        let not_read = |e: &[u8]| crate::meta::lenient(|r| r.read_raw(e.to_vec())).is_none();
        // Written field by field: of an edited picture, in a TIFF, and as XMP in a PDF without loss.
        let by_field = self.edited || o.format == Format::Tiff || (o.format == Format::Pdf && o.pdf_lossless);
        let exif = self.exif.as_deref().filter(|e| !e.is_empty());
        let exif_goes = exif.is_some_and(|e| by_field && not_read(e) || no_place && !self.edited && !crate::meta_strip::exif_without_gps(&mut e.to_vec()));
        let xmp_goes = (self.edited || no_place) && !self.xmp.as_deref().is_none_or(crate::xmp::readable);
        self.lacks.unread || exif_goes || xmp_goes
    }

    /// Whether what is over white in the file of this picture is less bright in the new one in `format`
    /// (LN-C5): made of the picture as shown, and not of the values of the file (`scene`).
    pub(crate) fn dims(&self, format: Format) -> bool {
        self.scene.as_ref().is_some_and(|(_, turn)| turn.is_none() || !light::holds(format))
    }

    /// The file as it would be saved.
    pub fn encode(&self, o: &Options) -> Result<Vec<u8>, String> {
        if let Some((file, Some(turn))) = self.scene.as_ref().filter(|_| light::holds(o.format))
            && let Some(mut scene) = light::scene(file)
        {
            turn.apply(&mut scene);
            o.turn.apply(&mut scene);
            return light::written(scene, o.format);
        }
        // Turned from the picture itself, not from a copy of it (audit 3.11).
        let turned = o.turn.turned(&self.image);
        let image = turned.as_ref().unwrap_or(&self.image);
        let img = pixels(image, o.format);
        let mut b = self.blocks_turned(o.format, img.width(), img.height(), o);
        // The profile only with pixels of its colour space (#214): a CMYK JPEG is decoded to RGB,
        // a grey picture becomes RGB in most formats, a JPEG in greys has one channel.
        let grey = !img.color().has_color() || (o.format == Format::Jpeg && o.chroma == Chroma::Grey && !o.jpeg_lossless);
        b.icc = b.icc.filter(|p| profile_fits(p, grey));
        let mut out = Cursor::new(Vec::new());
        match o.format {
            Format::Jpeg => return encoders::jpeg(&img, o, &b),
            Format::Webp => return encoders::webp(&img, o, &b),
            Format::Avif => return encoders::avif(&img, o, &b),
            Format::Heic => return crate::heic_write::encode(&img, o, &b),
            Format::Pdf => return self.pdf_file(image, o),
            Format::Tiff => encoders::tiff(&img, o, &b, &mut out).map_err(|e| e.to_string())?,
            Format::Png => {
                let level = if o.png_level == 0 { png::CompressionType::Uncompressed } else { png::CompressionType::Level(o.png_level) };
                let filter = match o.png_filter {
                    PngFilter::Adaptive => png::FilterType::Adaptive,
                    PngFilter::None => png::FilterType::NoFilter,
                    PngFilter::Sub => png::FilterType::Sub,
                    PngFilter::Up => png::FilterType::Up,
                    PngFilter::Avg => png::FilterType::Avg,
                    PngFilter::Paeth => png::FilterType::Paeth,
                };
                let mut e = png::PngEncoder::new_with_quality(&mut out, level, filter);
                if let Some(icc) = &b.icc {
                    let _ = e.set_icc_profile(icc.clone());
                }
                if let Some(exif) = &b.exif {
                    let _ = e.set_exif_metadata(exif.clone());
                }
                img.write_with_encoder(e).map_err(|e| e.to_string())?;
                let file = crate::meta_write::png_chunks(out.into_inner(), b.xmp.as_deref(), b.irb.as_deref());
                // The colour chunks only without a profile: the profile says it all.
                let file = texts::set_png(file, &b.png_text, if b.icc.is_none() { &b.png_color } else { &[] });
                return Ok(match b.density {
                    Some(d) => density::set_png(file, d),
                    None => file,
                });
            }
            Format::Bmp => {
                img.write_with_encoder(bmp::BmpEncoder::new(&mut out)).map_err(|e| e.to_string())?;
                if let Some(d) = b.density {
                    density::set_bmp(out.get_mut(), d);
                }
            }
            Format::Gif => img.write_with_encoder(gif::GifEncoder::new_with_speed(&mut out, 31 - o.gif_quality.clamp(1, 30) as i32)).map_err(|e| e.to_string())?,
            Format::Qoi => img.write_with_encoder(qoi::QoiEncoder::new(&mut out)).map_err(|e| e.to_string())?,
            Format::Ico => img.write_with_encoder(ico::IcoEncoder::new(&mut out)).map_err(|e| e.to_string())?,
            Format::Tga if o.tga_rle => img.write_with_encoder(tga::TgaEncoder::new(&mut out)).map_err(|e| e.to_string())?,
            Format::Tga => img.write_with_encoder(tga::TgaEncoder::new(&mut out).disable_rle()).map_err(|e| e.to_string())?,
            // PPM, PGM or, with transparency, PAM: chosen from the pixels.
            Format::Pnm => img.write_with_encoder(pnm::PnmEncoder::new(&mut out).with_dynamic_header()).map_err(|e| e.to_string())?,
            Format::Exr => img.write_with_encoder(openexr::OpenExrEncoder::new(&mut out)).map_err(|e| e.to_string())?,
            Format::Hdr => img.write_with_encoder(hdr::HdrEncoder::new(&mut out)).map_err(|e| e.to_string())?,
            Format::Farbfeld => img.write_with_encoder(farbfeld::FarbfeldEncoder::new(&mut out)).map_err(|e| e.to_string())?,
        }
        Ok(out.into_inner())
    }
}

/// Whether the colour profile `icc` describes grey pixels (`grey`) or RGB ones: its colour space,
/// bytes 16-20 of its header. A CMYK or Lab profile describes neither.
pub(crate) fn profile_fits(icc: &[u8], grey: bool) -> bool {
    icc.get(16..20) == Some(if grey { b"GRAY" } else { b"RGB " })
}

/// The colour profile `icc` up to the end its header says, for a picture the editor changed: what
/// follows it is not colour, and can be a picture (audit N46.3). `None` for one cut short.
pub(crate) fn whole_profile(mut icc: Vec<u8>) -> Option<Vec<u8>> {
    let len = u32::from_be_bytes(icc.get(..4)?.try_into().ok()?) as usize;
    (128..=icc.len()).contains(&len).then(|| {
        icc.truncate(len);
        icc
    })
}

/// The largest side an ICO holds.
pub const ICO_SIDE: u32 = 256;

#[cfg(test)]
thread_local! {
    /// How many times `Original::has_place` was asked on this thread.
    pub(crate) static PLACES_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The bits per colour of a file of `format` without loss, when they are fewer than those of `image`:
/// what `pixels` leaves, told without making them (asked at every frame).
pub(crate) fn fewer_bits(image: &DynamicImage, format: Format) -> Option<u16> {
    let color = image.color();
    let has = 8 * u16::from(color.bytes_per_pixel()) / u16::from(color.channel_count());
    let left = match format {
        Format::Exr => 32,
        Format::Farbfeld => 16,
        Format::Png | Format::Pdf if has == 16 => 16,
        Format::Tiff | Format::Pnm if has == 16 && !matches!(image, DynamicImage::ImageLumaA16(_)) => 16,
        _ => 8,
    };
    (left < has).then_some(left)
}

/// Pixels the format can store: JPEG has no transparency (laid on white, not on black), and
/// only PNG and TIFF take 16 bits (and HEIC, for its 10); floating point (EXR, HDR) becomes 8 bits.
/// The picture itself when its pixels are already those (audit 3.11: a copy of a large picture
/// for nothing), otherwise the pixels made.
pub(crate) fn pixels(img: &DynamicImage, format: Format) -> Cow<'_, DynamicImage> {
    use DynamicImage::*;
    let made = |same: bool, make: &dyn Fn() -> DynamicImage| if same { Cow::Borrowed(img) } else { Cow::Owned(make()) };
    let alpha = img.color().has_alpha();
    let deep = matches!(img, ImageRgb16(_) | ImageRgba16(_) | ImageLuma16(_));
    match format {
        // ICO holds at most 256 × 256 pixels: larger images are reduced (the page says so).
        Format::Ico if img.width().max(img.height()) > ICO_SIDE => Cow::Owned(pixels(&img.resize(ICO_SIDE, ICO_SIDE, image::imageops::FilterType::Lanczos3), format).into_owned()),
        // Always RGBA: readers of icons (`image` too) expect the PNG inside in RGBA.
        Format::Ico => made(matches!(img, ImageRgba8(_)), &|| ImageRgba8(img.to_rgba8())),
        // In linear light, as these two hold it.
        Format::Exr if alpha => Cow::Owned(light::linear(ImageRgba32F(img.to_rgba32f()))),
        Format::Exr => Cow::Owned(light::linear(ImageRgb32F(img.to_rgb32f()))),
        // No transparency in HDR: on white, as JPEG.
        Format::Hdr => Cow::Owned(light::linear(ImageRgb32F(pixels(img, Format::Jpeg).to_rgb32f()))),
        Format::Farbfeld => made(matches!(img, ImageRgba16(_)), &|| ImageRgba16(img.to_rgba16())),
        Format::Pnm if deep && alpha => made(matches!(img, ImageRgba16(_)), &|| ImageRgba16(img.to_rgba16())),
        Format::Pnm if deep => made(matches!(img, ImageRgb16(_)), &|| ImageRgb16(img.to_rgb16())),
        Format::Jpeg if alpha => {
            let mut rgba = img.to_rgba8();
            for p in rgba.pixels_mut() {
                let a = p[3] as u16;
                for c in 0..3 {
                    p[c] = ((p[c] as u16 * a + 255 * (255 - a)) / 255) as u8;
                }
            }
            Cow::Owned(ImageRgb8(ImageRgba8(rgba).to_rgb8()))
        }
        Format::Png | Format::Tiff if deep || matches!(img, ImageLuma8(_)) => Cow::Borrowed(img),
        Format::Heic if deep => Cow::Borrowed(img),
        // Chosen by `pdf`, page by page.
        Format::Pdf => Cow::Borrowed(img),
        Format::Png if matches!(img, ImageLumaA8(_) | ImageLumaA16(_)) => Cow::Borrowed(img),
        _ if alpha && format != Format::Jpeg => made(matches!(img, ImageRgba8(_)), &|| ImageRgba8(img.to_rgba8())),
        _ => made(matches!(img, ImageRgb8(_)), &|| ImageRgb8(img.to_rgb8())),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashSet;

    use super::*;

    /// The order of every list of output formats: the most used, then the others by name; each once.
    /// A format added to the program and not to `ALL` (so to no list) is found here.
    #[test]
    fn the_order_of_the_lists() {
        let (usual, others) = Format::listed();
        let names = |l: &[Format]| l.iter().map(|f| f.label()).collect::<Vec<_>>();
        assert_eq!(names(&usual), ["JPEG", "PNG", "WebP", "AVIF", "HEIC", "TIFF", "PDF"]);
        assert_eq!(names(&others), ["BMP", "Farbfeld", "GIF", "ICO", "OpenEXR", "PNM", "QOI", "Radiance HDR", "TGA"]);
        let mut listed: Vec<String> = usual.iter().chain(&others).map(|f| format!("{f:?}")).collect();
        let (_, body) = include_str!("encode.rs").split_once("pub enum Format {").unwrap();
        let (body, _) = body.split_once("\n}").unwrap();
        let mut known: Vec<String> = body.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).map(|l| l.trim_end_matches(',').to_string()).collect();
        listed.sort();
        known.sort();
        assert_eq!(listed, known);
    }

    /// A PNG made animated (APNG): an acTL chunk after IHDR.
    pub(crate) fn apng(png: &[u8]) -> Vec<u8> {
        let crc = |data: &[u8]| {
            let mut c = !0u32;
            for &b in data {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        };
        let body = [&b"acTL"[..], &1u32.to_be_bytes(), &0u32.to_be_bytes()].concat();
        let chunk = [&8u32.to_be_bytes()[..], &body, &crc(&body).to_be_bytes()].concat();
        let mut apng = png.to_vec();
        apng.splice(33..33, chunk);
        apng
    }

    /// An animated WebP of one frame: the lossless frame of `img` (8×8) inside VP8X, ANIM and ANMF chunks.
    pub(crate) fn animated_webp(img: &DynamicImage) -> Vec<u8> {
        let mut still = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut still).write_image(img.as_bytes(), 8, 8, image::ExtendedColorType::Rgb8).unwrap();
        let frame = &still[12..];
        let chunk = |id: &[u8], data: &[u8]| {
            let pad: &[u8] = if data.len() % 2 == 1 { &[0] } else { &[] };
            [id, &(data.len() as u32).to_le_bytes(), data, pad].concat()
        };
        let side = [7, 0, 0, 7, 0, 0];
        let anmf = [&[0, 0, 0, 0, 0, 0][..], &side, &[100, 0, 0, 0], frame].concat();
        let chunks = [chunk(b"VP8X", &[&[0x02, 0, 0, 0][..], &side].concat()), chunk(b"ANIM", &[0; 6]), chunk(b"ANMF", &anmf)].concat();
        [&b"RIFF"[..], &(4 + chunks.len() as u32).to_le_bytes(), b"WEBP", &chunks].concat()
    }

    /// A TIFF with two pages of `img`.
    pub(crate) fn tiff_pages(img: &DynamicImage) -> Vec<u8> {
        let mut pages = Vec::new();
        let mut enc = tiff::encoder::TiffEncoder::new(Cursor::new(&mut pages)).unwrap();
        for _ in 0..2 {
            enc.write_image::<tiff::encoder::colortype::RGB8>(img.width(), img.height(), img.to_rgb8().as_raw()).unwrap();
        }
        pages
    }

    /// An original with these metadata, as read from a file: the EXIF orientation set back to
    /// upright, the pixels being upright (the HEIC tests).
    pub(crate) fn original_with(image: DynamicImage, exif: Option<Vec<u8>>, icc: Option<Vec<u8>>, xmp: Option<Vec<u8>>, irb: Option<Vec<u8>>) -> Original {
        Original::upright(image, exif, icc, xmp, irb)
    }

    fn read_meta(bytes: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        let mut d = ImageReader::new(Cursor::new(bytes)).with_guessed_format().unwrap().into_decoder().unwrap();
        (d.exif_metadata().unwrap(), d.icc_profile().unwrap())
    }

    /// Audit 3.11: a large picture was copied two or three times on its way to the encoder
    /// (`pixels` always, the encoder again, the viewer's turn on a clone, the preview of Save as…
    /// on a clone, the PSD's check for transparency): with 100 megapixels, 0.6-1.2 GB more than
    /// needed. Now no copy of pixels already as the format takes them, and with a turn only the
    /// turned picture, beside what the encoder itself holds: nothing counted here for the C
    /// libraries (libjpeg-turbo, libwebp, ImageMagick), what `tiff` and the PNG of `image` hold
    /// on the same pixels when called directly.
    #[test]
    fn pictures_not_copied_on_their_way_to_the_encoder() {
        use crate::transform::{Op, Turn};
        let (w, h) = (1600, 1200);
        let rgb = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([200, 120, 40])));
        let rgba = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(w, h, image::Rgba([200, 120, 40, 100])));
        let d = Options::default();
        let cw = Turn::default().then(Op::Cw);
        // What `tiff` holds itself on these pixels, with the compression and predictor of Save as….
        let tiff_own = |img: &DynamicImage| {
            use tiff::encoder::{Compression, Predictor, TiffEncoder, colortype};
            let mut out = Cursor::new(Vec::new());
            crate::test_alloc::peak(|| {
                let mut e = TiffEncoder::new(&mut out).unwrap().with_compression(Compression::Lzw).with_predictor(Predictor::Horizontal);
                match img {
                    DynamicImage::ImageRgba8(i) => e.write_image::<colortype::RGBA8>(w, h, i.as_raw()).unwrap(),
                    i => e.write_image::<colortype::RGB8>(w, h, i.as_rgb8().unwrap().as_raw()).unwrap(),
                }
            })
            .1
        };
        // The picture, the options, how many copies of it are needed at most, and the encoder's own.
        let cases = [
            ("JPEG", &rgb, Options { format: Format::Jpeg, ..d }, 0, 0),
            ("JPEG turned", &rgb, Options { format: Format::Jpeg, turn: cw, ..d }, 1, 0),
            ("WebP", &rgb, Options { format: Format::Webp, ..d }, 0, 0),
            ("WebP with transparency", &rgba, Options { format: Format::Webp, ..d }, 0, 0),
            ("TIFF", &rgb, Options { format: Format::Tiff, ..d }, 0, tiff_own(&rgb)),
            ("TIFF with transparency", &rgba, Options { format: Format::Tiff, ..d }, 0, tiff_own(&rgba)),
        ];
        let mut too_much = Vec::new();
        for (what, img, o, copies, own) in cases {
            let original = Original::with_meta(img.clone(), &[]);
            let (r, most) = crate::test_alloc::peak(|| original.encode(&o).map(|f| f.len()));
            r.unwrap();
            let one = img.as_bytes().len();
            println!("{what}: {most} bytes at most, {:.2} copies of the picture beside the encoder's own {own}", most.saturating_sub(own) as f64 / one as f64);
            if most >= own + one * copies + one / 2 {
                too_much.push(format!("{what}: {most} bytes, {copies} copies of {one} needed beside {own}"));
            }
        }
        // The preview of Save as… and of the editor: its own pixels, no copy of the picture.
        let (p, most) = crate::test_alloc::peak(|| crate::decode::preview(&rgb).resolution());
        let shown = p[0] * p[1] * 4;
        println!("preview: {most} bytes at most for {shown} shown");
        if most >= shown + rgb.as_bytes().len() / 2 {
            too_much.push(format!("preview: {most} bytes, {shown} needed"));
        }
        #[cfg(feature = "magick")]
        {
            // The PNG handed to ImageMagick is made by `image`, and counted.
            let own = crate::test_alloc::peak(|| rgb.write_to(&mut Cursor::new(Vec::new()), image::ImageFormat::Png).unwrap()).1;
            let (r, most) = crate::test_alloc::peak(|| crate::psd::encode(&rgb, &[], false).map(|f| f.len()));
            r.unwrap();
            let one = rgb.as_bytes().len();
            println!("PSD: {most} bytes at most, {:.2} copies of the picture beside the PNG's own {own}", most.saturating_sub(own) as f64 / one as f64);
            if most >= own + one / 2 {
                too_much.push(format!("PSD: {most} bytes, beside {own}"));
            }
        }
        assert!(too_much.is_empty(), "{too_much:#?}");
    }

    /// AVIF (audit 3.11, audit 28/11 R7): ravif is lent the picture's own pixels, without a copy,
    /// in colour and opaque with an alpha channel. rav1e's own memory is on its threads, not
    /// counted here.
    #[test]
    fn avif_peak() {
        let rgb = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1600, 1200, image::Rgb([200, 120, 40])));
        let rgba = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(1600, 1200, image::Rgba([200, 120, 40, 255])));
        let o = Options { format: Format::Avif, avif_speed: 10, ..Options::default() };
        let mut too_much = Vec::new();
        for img in [rgb, rgba] {
            let one = img.as_bytes().len();
            let original = Original::with_meta(img, &[]);
            let (r, most) = crate::test_alloc::peak(|| original.encode(&o).map(|f| f.len()));
            r.unwrap();
            println!("AVIF {:?}: {most} bytes at most, {:.2} copies of the picture", original.image.color(), most as f64 / one as f64);
            if most >= one / 2 {
                too_much.push(format!("{:?}: {most} bytes for a picture of {one}", original.image.color()));
            }
        }
        assert!(too_much.is_empty(), "{too_much:#?}");
    }

    /// Every format, with its main variants, encodes; what is written decodes back to the same
    /// size (and, when lossless, the same pixels); EXIF and colour profile survive where the
    /// format holds them, and are gone when not kept. A JPEG in greys has one channel: the RGB
    /// profile stays out (#214).
    #[test]
    fn every_format() {
        // 1200 different colours: the GIF must bring them down to 256.
        let mut img = image::RgbaImage::new(40, 30);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba([(x * 6) as u8, (y * 8) as u8, (x * y) as u8, if x < 20 { 255 } else { 100 }]);
        }
        let mut exif = b"II*\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00".to_vec();
        assert_eq!(Orientation::remove_from_exif_chunk(&mut exif), Some(Orientation::Rotate90));
        // Only bytes to carry, with "RGB " where a profile names its colour space (#214).
        let icc = b"not a real one: RGB bytes to carry".to_vec();
        // XMP with sizes, orientation and Camera Raw settings; a Photoshop block with a thumbnail
        // and IPTC, with a made-up author and town (whole LONGs, as a TIFF keeps them: no padding).
        let xmp = crate::xmp::tests::SAMPLE.as_bytes().to_vec();
        let iim = crate::xmp::tests::iim(&[(80, "Ann"), (90, "Madeüp")]);
        let irb = [crate::meta_write::resource(1036, &[1; 9]), crate::meta_write::irb_of_iim(&iim)].concat();
        let original = Original { image: DynamicImage::ImageRgba8(img), exif: Some(exif.clone()), icc: Some(icc.clone()), xmp: Some(xmp), irb: Some(irb), xmp_ext: Vec::new(), jpeg: None, density: None, hdr: None, scene: None, sidecar: None, notes: Vec::new(), texts: texts::Texts::default(), samsung_tail: None, mark: None, edited: false, lacks: Default::default() };
        let d = Options::default();
        let variants = [
            Options { format: Format::Jpeg, ..d },
            Options { format: Format::Jpeg, progressive: true, chroma: Chroma::Full, optimize: false, ..d },
            Options { format: Format::Jpeg, chroma: Chroma::Grey, ..d },
            Options { format: Format::Png, ..d },
            Options { format: Format::Png, png_level: 0, png_filter: PngFilter::Paeth, ..d },
            Options { format: Format::Webp, ..d },
            Options { format: Format::Webp, webp_lossless: true, ..d },
            Options { format: Format::Avif, ..d },
            Options { format: Format::Tiff, ..d },
            Options { format: Format::Tiff, tiff: TiffCompression::DeflateBest, ..d },
            Options { format: Format::Tiff, tiff: TiffCompression::PackBits, ..d },
            Options { format: Format::Tiff, tiff: TiffCompression::None, ..d },
            Options { format: Format::Bmp, ..d },
            Options { format: Format::Gif, ..d },
            Options { format: Format::Qoi, ..d },
            Options { format: Format::Ico, ..d },
            Options { format: Format::Tga, ..d },
            Options { format: Format::Tga, tga_rle: false, ..d },
            Options { format: Format::Pnm, ..d },
            Options { format: Format::Exr, ..d },
            Options { format: Format::Hdr, ..d },
            Options { format: Format::Farbfeld, ..d },
        ];
        for o in variants {
            let format = o.format;
            let bytes = original.encode(&o).unwrap_or_else(|e| panic!("{o:?}: {e}"));
            if format == Format::Avif {
                assert_eq!(&bytes[4..12], b"ftypavif");
                // `image` has no AVIF decoder: it is read back through libheif, when built with it.
                if cfg!(feature = "heif") {
                    let back = crate::decode::decode_full(&bytes, "x.avif").unwrap_or_else(|e| panic!("{o:?}: {e}"));
                    assert_eq!((back.width(), back.height()), (40, 30), "{o:?}");
                    // Colour profile and XMP (with the IPTC fields) read back, EXIF too.
                    let meta = Original::with_meta(back, &bytes);
                    assert_eq!(meta.icc.as_ref(), Some(&icc), "{o:?}");
                    assert!(meta.exif.is_some(), "{o:?}");
                    kept_xmp_and_iptc(&bytes, format, &iim);
                }
                continue;
            }
            // Read as the program reads it (TGA has no signature to be recognised by).
            let back = crate::decode::decode_full(&bytes, &format!("x.{}", format.ext())).unwrap_or_else(|e| panic!("{o:?}: {e}"));
            assert_eq!((back.width(), back.height()), (40, 30), "{o:?}");
            if format == Format::Gif {
                let colours: HashSet<[u8; 4]> = back.to_rgba8().pixels().map(|p| p.0).collect();
                assert!(colours.len() <= 256, "GIF with {} colours", colours.len());
            }
            let lossless = matches!(format, Format::Png | Format::Tiff | Format::Qoi | Format::Ico | Format::Tga | Format::Pnm | Format::Exr | Format::Farbfeld);
            if lossless || (format == Format::Webp && o.webp_lossless) {
                assert_eq!(back.to_rgba8(), original.image.to_rgba8(), "{o:?}");
            }
            if !format.holds_meta() && format != Format::Gif {
                continue;
            }
            let ((e, i), icc_kept) = (read_meta(&bytes), (format != Format::Jpeg || o.chroma != Chroma::Grey || o.jpeg_lossless).then(|| icc.clone()));
            if matches!(format, Format::Jpeg | Format::Png | Format::Webp) {
                assert_eq!(e.as_ref(), Some(&exif), "{o:?}");
            }
            if matches!(format, Format::Jpeg | Format::Png | Format::Webp | Format::Tiff) {
                assert_eq!(i, icc_kept, "{o:?}");
                kept_xmp_and_iptc(&bytes, format, &iim);
            }
            place_left_out(&original, o);
            // Nothing (#55): only the colour profile, which the picture needs.
            let bare = original.encode(&Options { meta: Keep::Nothing, ..o }).unwrap();
            if format != Format::Gif {
                assert_eq!(read_meta(&bare), (None, icc_kept.filter(|_| matches!(format, Format::Jpeg | Format::Png | Format::Webp | Format::Tiff))), "{o:?}");
                let back = Original::with_meta(original.image.clone(), &bare);
                assert!(back.xmp.is_none() && back.irb.is_none(), "{o:?}");
            }
        }
    }

    /// `fewer_bits` against what is written, for pictures of 8, 16 and 32 bits per colour: none said
    /// when the pixels come back as they were, some when they do not (D498).
    #[test]
    fn the_bits_a_format_without_loss_keeps() {
        use DynamicImage::*;
        // Every value apart from the ones 8 bits hold; opaque or not.
        let deep = |x: u32, y: u32| (x * 997 + y * 4001 + 13) as u16;
        let float = |x: u32, y: u32| (x * 7 + y * 11 + 1) as f32 / 130.3;
        let pictures = [
            ImageRgb8(image::RgbImage::from_fn(9, 7, |x, y| image::Rgb([x as u8, y as u8, 77]))),
            ImageRgb16(image::ImageBuffer::from_fn(9, 7, |x, y| image::Rgb([deep(x, y), 5, 60_001]))),
            ImageRgba16(image::ImageBuffer::from_fn(9, 7, |x, y| image::Rgba([deep(x, y), 5, 60_001, 40_003]))),
            ImageLuma16(image::ImageBuffer::from_fn(9, 7, |x, y| image::Luma([deep(x, y)]))),
            ImageLumaA16(image::ImageBuffer::from_fn(9, 7, |x, y| image::LumaA([deep(x, y), 40_003]))),
            ImageRgb32F(image::ImageBuffer::from_fn(9, 7, |x, y| image::Rgb([float(x, y), 0.123_456_7, 0.5]))),
        ];
        use image::ImageFormat as F;
        let formats = [(Format::Png, F::Png), (Format::Tiff, F::Tiff), (Format::Bmp, F::Bmp), (Format::Qoi, F::Qoi), (Format::Tga, F::Tga), (Format::Pnm, F::Pnm), (Format::Exr, F::OpenExr), (Format::Farbfeld, F::Farbfeld), (Format::Ico, F::Ico), (Format::Webp, F::WebP)];
        for image in pictures {
            let before = image.to_rgba32f();
            for (format, reads) in formats {
                let file = Original::with_meta(image.clone(), &[]).encode(&Options { format, webp_lossless: true, ..Options::default() }).unwrap();
                // An EXR is in linear light (LN-C5): as the program reads it.
                let back = if format == Format::Exr { crate::decode::decode_full(&file, "a.exr").unwrap() } else { image::load_from_memory_with_format(&file, reads).unwrap() };
                let back = back.to_rgba32f();
                let same = before.as_raw().iter().zip(back.as_raw()).all(|(a, b)| (a - b).abs() < 1e-6);
                assert_eq!(fewer_bits(&image, format).is_none(), same, "{:?} in {format:?}", image.color());
            }
            // Without loss by their own options; a page of a PDF says its bits.
            let page = Original::with_meta(image.clone(), &[]).pdf_page(&Options { format: Format::Pdf, pdf_lossless: true, ..Options::default() }).unwrap();
            let color = image.color();
            let had = 8 * u16::from(color.bytes_per_pixel()) / u16::from(color.channel_count());
            assert_eq!(fewer_bits(&image, Format::Pdf).unwrap_or(had), u16::from(page.bits), "{color:?} in a PDF");
            assert_eq!(fewer_bits(&image, Format::Jpeg).unwrap_or(had), 8, "{color:?} in a JPEG");
        }
    }

    /// Without the place (#55), in a format with metadata: the city of the IPTC gone from the IPTC
    /// and the XMP, the author kept.
    fn place_left_out(original: &Original, o: Options) {
        if !o.format.holds_meta() {
            return;
        }
        let shared = original.encode(&Options { meta: Keep::NoPlace, ..o }).unwrap();
        let back = Original::with_meta(original.image.clone(), &shared);
        let text = format!("{:?} {:?}", back.xmp.as_deref().map(String::from_utf8_lossy), back.irb.as_deref().map(String::from_utf8_lossy));
        assert!(!text.contains("Made") && !text.contains("City"), "{o:?}: {text}");
        assert!(text.contains("Ann"), "{o:?}: {text}");
        // The Camera Raw settings of a photo stay, marked as applied (they go only with None).
        assert!(text.contains("crs:AlreadyApplied"), "{o:?}: {text}");
    }

    /// #359: a photo records its place when "All but the place" would take something out: a GPS
    /// position, or a city with no position; not a photo with a title only, nor the copy saved
    /// without the place.
    #[test]
    fn records_the_place() {
        // Made-up position, in the open sea, and city.
        let xmp = |props: &str| format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" {props}>
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">Sea</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"#);
        let img = DynamicImage::new_rgb8(8, 8);
        let jpeg = Original::with_meta(img.clone(), &[]).encode(&Options::default()).unwrap();
        assert!(!Original::with_meta(img.clone(), &jpeg).has_place(Format::Jpeg), "no metadata");
        for (what, props, place) in [("GPS", r#"exif:GPSLatitude="12,20.74N" exif:GPSLongitude="67,52.5E""#, true), ("city", r#"photoshop:City="Sampletown""#, true), ("title", "", false)] {
            let side = xmp(props);
            let original = Original::with_meta_beside(img.clone(), &jpeg, "a.jpg", Some(side.as_bytes()));
            for format in [Format::Jpeg, Format::Png, Format::Webp] {
                assert_eq!(original.has_place(format), place, "{what}, {format:?}");
            }
            let shared = original.encode(&Options { meta: Keep::NoPlace, ..Options::default() }).unwrap();
            assert!(!Original::with_meta(img.clone(), &shared).has_place(Format::Jpeg), "{what}: saved without the place");
        }
    }

    /// A photo's sidecar (#24) follows the metadata choice (#55): its title kept without the
    /// place, its position and city gone; with nothing, no XMP at all.
    #[test]
    fn sidecar_without_the_place() {
        // Made-up position, in the open sea, and city.
        let side = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/"
 exif:GPSLatitude="12,20.74N" exif:GPSLongitude="67,52.5E" photoshop:City="Sampletown">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">Sea</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let img = DynamicImage::new_rgb8(8, 8);
        let jpeg = Original::with_meta(img.clone(), &[]).encode(&Options::default()).unwrap();
        let original = Original::with_meta_beside(img.clone(), &jpeg, "a.jpg", Some(side.as_bytes()));
        let xmp = |keep: Keep| Original::with_meta(img.clone(), &original.encode(&Options { meta: keep, ..Options::default() }).unwrap()).xmp.map(|x| String::from_utf8(x).unwrap());
        let all = xmp(Keep::All).unwrap();
        assert!(all.contains("GPSLatitude") && all.contains("Sampletown") && all.contains("Sea"), "{all}");
        let shared = xmp(Keep::NoPlace).unwrap();
        assert!(!shared.contains("GPS") && !shared.contains("Sampletown") && shared.contains("Sea"), "{shared}");
        assert_eq!(xmp(Keep::Nothing), None);
    }

    /// XMP and IPTC of a file written from `every_format`'s original, read back as the program
    /// reads them: sizes of the pixels, no Camera Raw, the author kept; the IPTC without the
    /// thumbnail, or in the XMP where the format has no IPTC (WebP, AVIF).
    pub(crate) fn kept_xmp_and_iptc(bytes: &[u8], format: Format, iim: &[u8]) {
        let back = Original::with_meta(DynamicImage::new_rgb8(1, 1), bytes);
        let xmp = kept_xmp_like(bytes, 40, 30);
        if matches!(format, Format::Webp | Format::Avif) {
            assert!(xmp.contains("<photoshop:City>Madeüp</photoshop:City>"), "{format:?}: {xmp}");
            assert!(back.irb.is_none(), "{format:?}");
        } else {
            assert_eq!(back.irb.as_deref(), Some(crate::meta_write::irb_of_iim(iim).as_slice()), "{format:?}");
        }
    }

    /// The XMP of `xmp::tests::SAMPLE` in a written file: sizes `w` × `h`, upright, no thumbnail,
    /// the author kept, the Camera Raw settings kept and marked as already applied.
    pub(crate) fn kept_xmp_like(bytes: &[u8], w: u32, h: u32) -> String {
        let back = Original::with_meta(DynamicImage::new_rgb8(1, 1), bytes);
        let xmp = String::from_utf8(back.xmp.clone().expect("no XMP")).unwrap();
        for kept in [format!("exif:PixelXDimension=\"{w}\""), format!("<exif:PixelYDimension>{h}</exif:PixelYDimension>"), "tiff:Orientation=\"1\"".into(), "Ann &lt;Author&gt;".into()] {
            assert!(xmp.contains(&kept), "{kept} not in {xmp}");
        }
        assert!(xmp.contains("crs:HasCrop=\"True\"") && xmp.contains("crs:AlreadyApplied=\"True\"") && !xmp.contains("Thumbnails"), "{xmp}");
        xmp
    }

    /// The extended XMP of a JPEG: put into the main packet (without the GUID, which would point
    /// to nothing), in a JPEG too when it fits in one segment.
    #[test]
    fn extended_xmp() {
        let guid = "0123456789ABCDEF0123456789ABCDEF";
        let rdf = |body: &str| format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">{body}</rdf:RDF></x:xmpmeta>");
        let main = rdf(&format!("<rdf:Description rdf:about=\"\" xmlns:xmpNote=\"http://ns.adobe.com/xmp/note/\" xmpNote:HasExtendedXMP=\"{guid}\"/>"));
        let ext = rdf(&format!("<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:source>{}</dc:source></rdf:Description>", "a".repeat(100)));
        let (a, b) = ext.as_bytes().split_at(60);
        let piece = |offset: u32, data: &[u8]| [guid.as_bytes(), &(ext.len() as u32).to_be_bytes(), &offset.to_be_bytes(), data].concat();
        let segments = vec![piece(0, a), piece(60, b)];
        let original = Original { xmp: Some(main.into_bytes()), xmp_ext: segments.clone(), ..Original::upright(DynamicImage::new_rgb8(8, 6), None, None, None, None) };
        let jpeg = original.encode(&Options { format: Format::Jpeg, ..Default::default() }).unwrap();
        let back = Original::with_meta(DynamicImage::new_rgb8(8, 6), &jpeg);
        assert!(back.xmp_ext.is_empty());
        let png = back.encode(&Options { format: Format::Png, ..Default::default() }).unwrap();
        for file in [jpeg, png] {
            let xmp = String::from_utf8(Original::with_meta(DynamicImage::new_rgb8(1, 1), &file).xmp.unwrap()).unwrap();
            assert!(xmp.contains(&format!("<dc:source>{}</dc:source>", "a".repeat(100))) && !xmp.contains(guid), "{xmp}");
        }
        // Pieces that do not make up the length they declare are not put together.
        assert!(crate::meta_write::xmp_ext_packet(&segments[..1]).is_none());
    }

    /// A TIFF keeps the EXIF in its own directories: camera, shot and GPS fields read back.
    #[test]
    fn tiff_exif() {
        use exif::{Field, In, Tag, Value};
        let mut w = exif::experimental::Writer::new();
        let fields = [
            Field { tag: Tag::Make, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"Maker".to_vec()]) },
            Field { tag: Tag::DateTimeOriginal, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"2024:01:02 03:04:05".to_vec()]) },
            Field { tag: Tag::FNumber, ifd_num: In::PRIMARY, value: Value::Rational(vec![(28, 10).into()]) },
            Field { tag: Tag::GPSLatitudeRef, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"N".to_vec()]) },
            Field { tag: Tag::Orientation, ifd_num: In::PRIMARY, value: Value::Short(vec![1]) },
        ];
        for f in &fields {
            w.push_field(f);
        }
        // A maker note that can move (`meta::movable_maker_note`) goes in too.
        let note = b"Apple iOS\0\0\x01MM\0\0".to_vec();
        let maker = Field { tag: Tag::MakerNote, ifd_num: In::PRIMARY, value: Value::Undefined(note.clone(), 0) };
        w.push_field(&maker);
        for little in [false, true] {
            let mut exif = Cursor::new(Vec::new());
            w.write(&mut exif, little).unwrap();
            let original = Original { image: DynamicImage::new_rgb8(8, 6), exif: Some(exif.into_inner()), icc: None, xmp: None, irb: None, xmp_ext: Vec::new(), jpeg: None, density: None, hdr: None, scene: None, sidecar: None, notes: Vec::new(), texts: texts::Texts::default(), samsung_tail: None, mark: None, edited: false, lacks: Default::default() };
            let bytes = original.encode(&Options { format: Format::Tiff, ..Default::default() }).unwrap();
            let back = exif::Reader::new().read_from_container(&mut Cursor::new(&bytes)).unwrap();
            for f in &fields {
                assert_eq!(back.get_field(f.tag, In::PRIMARY).map(|b| format!("{:?}", b.value)), Some(format!("{:?}", f.value)), "{:?}", f.tag);
            }
            assert!(matches!(back.get_field(Tag::MakerNote, In::PRIMARY).map(|f| &f.value), Some(Value::Undefined(v, _)) if *v == note), "maker note");
            assert_eq!(crate::decode::decode_full(&bytes, "x.tif").unwrap().width(), 8);
        }
    }

    /// ICO holds at most 256 × 256 pixels: a larger image is reduced, keeping its shape. The
    /// formats only "Save as…" writes are not saved back over an original.
    #[test]
    fn ico_and_save_back() {
        let original = Original { image: DynamicImage::ImageRgb8(image::RgbImage::new(600, 300)), exif: None, icc: None, xmp: None, irb: None, xmp_ext: Vec::new(), jpeg: None, density: None, hdr: None, scene: None, sidecar: None, notes: Vec::new(), texts: texts::Texts::default(), samsung_tail: None, mark: None, edited: false, lacks: Default::default() };
        let bytes = original.encode(&Options { format: Format::Ico, ..Default::default() }).unwrap();
        let back = crate::decode::decode_full(&bytes, "x.ico").unwrap();
        assert_eq!((back.width(), back.height()), (256, 128));
        assert_eq!(Format::of_file("a.TIFF"), Some(Format::Tiff));
        for name in ["a.jpg", "a.JPEG", "a.jfif", "a.JPE"] {
            assert_eq!(Format::of_file(name), Some(Format::Jpeg), "{name}");
            assert!(saves_back(name), "{name}");
        }
        for name in ["a.ico", "a.tga", "a.pnm", "a.exr", "a.hdr", "a.ff"] {
            assert_eq!(Format::of_file(name), None, "{name}");
        }
    }

    /// HEIC is written by Save as… and Convert only (#388): Save never writes a HEIC over itself,
    /// whatever FFmpeg can do; it says so ("save-format") and offers Save as….
    #[test]
    fn heic_not_saved_back() {
        for name in ["a.heic", "a.HEIC", "a.heif", "a.hif"] {
            assert_eq!(Format::of_file(name), None, "{name}");
            assert!(!saves_back(name), "{name}");
        }
    }

    /// A TIFF (not a RAW file) with the make and model of a camera rawler knows keeps its own
    /// colour profile and XMP when saved (#215): it is not taken for a RAW file by its content.
    #[test]
    fn camera_tiff_is_not_raw() {
        let fields = [(exif::Tag::Make, "Hasselblad"), (exif::Tag::Model, "Hasselblad X1D")].map(|(tag, v)| exif::Field { tag, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![v.as_bytes().to_vec()]) });
        let exif = crate::meta::write_exif(&fields, false).unwrap();
        let icc = include_bytes!("../assets/icc/AdobeCompat-v2.icc").to_vec();
        let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="+0.50"/></rdf:RDF></x:xmpmeta>"#.to_vec();
        // Large enough that `image` hands out a TIFF's profile: it gives none when the profile is
        // not much smaller than the pixel data.
        let image = DynamicImage::ImageRgb16(image::ImageBuffer::new(64, 48));
        let made = Original { exif: Some(exif), icc: Some(icc.clone()), xmp: Some(xmp), ..Original::with_meta(image.clone(), &[]) };
        let tiff = made.encode(&Options { format: Format::Tiff, ..Default::default() }).unwrap();
        let own = crate::meta_write::read(&tiff, None).xmp.unwrap();
        assert!(String::from_utf8_lossy(&own).contains("crs:Exposure2012"));
        // rawler takes it for a Hasselblad 3FR.
        assert!(crate::raw_meta::read(&tiff).is_some());
        let saved = Original::with_meta_beside(image, &tiff, "a.tif", None);
        assert_eq!(saved.icc, Some(icc));
        assert_eq!(saved.xmp, Some(own));
    }

    /// A colour profile goes into a file only when its colour space is that of the pixels written
    /// (#214): a CMYK JPEG is decoded to RGB, a grey picture becomes RGB in WebP or a colour JPEG.
    #[test]
    fn profile_fits_the_pixels() {
        let space = |name: &[u8; 4]| {
            let mut icc = include_bytes!("../assets/icc/sRGB-v2-micro.icc").to_vec();
            icc[16..20].copy_from_slice(name);
            icc
        };
        let (rgb, cmyk, gray) = (space(b"RGB "), space(b"CMYK"), space(b"GRAY"));
        let back = |file: &[u8]| Original::with_meta(DynamicImage::new_rgb8(1, 1), file).icc;
        let to = |f: Format| Options { format: f, avif_speed: 10, ..Default::default() };
        // A CMYK JPEG with its profile in APP2, as Photoshop writes it.
        let mut c = turbojpeg::Compressor::new().unwrap();
        c.set_subsamp(turbojpeg::Subsamp::None).unwrap();
        let ink = vec![40u8; 160 * 160 * 4];
        let mut jpeg = c.compress_to_vec(turbojpeg::Image { pixels: ink.as_slice(), width: 160, pitch: 160 * 4, height: 160, format: turbojpeg::PixelFormat::CMYK }).unwrap();
        let body = [&b"ICC_PROFILE\0\x01\x01"[..], &cmyk].concat();
        jpeg.splice(2..2, [&[0xFF, 0xE2][..], &(body.len() as u16 + 2).to_be_bytes(), &body].concat());
        let original = Original::with_meta(crate::decode::decode_full(&jpeg, "a.jpg").unwrap(), &jpeg);
        assert_eq!(original.icc.as_ref(), Some(&cmyk));
        for f in [Format::Png, Format::Jpeg, Format::Webp, Format::Avif, Format::Tiff] {
            assert_eq!(back(&original.encode(&to(f)).unwrap()), None, "CMYK in {f:?}");
        }
        // A grey picture with a grey profile: kept in a grey PNG, TIFF or JPEG, not in an RGB file.
        // Large enough that `image` hands out a TIFF's profile: it gives none when the profile is
        // not much smaller than the pixel data.
        let grey = Original { icc: Some(gray.clone()), ..Original::with_meta(DynamicImage::new_luma8(160, 160), &[]) };
        for f in [Format::Png, Format::Tiff] {
            assert_eq!(back(&grey.encode(&to(f)).unwrap()).as_ref(), Some(&gray), "grey in {f:?}");
        }
        let grey_jpeg = Options { chroma: Chroma::Grey, ..to(Format::Jpeg) };
        assert_eq!(back(&grey.encode(&grey_jpeg).unwrap()).as_ref(), Some(&gray), "grey JPEG");
        for f in [Format::Webp, Format::Avif, Format::Jpeg] {
            assert_eq!(back(&grey.encode(&to(f)).unwrap()), None, "grey in {f:?}");
        }
        // An RGB profile stays in an RGB file.
        let colour = Original { icc: Some(rgb.clone()), ..Original::with_meta(DynamicImage::new_rgb8(160, 160), &[]) };
        for f in [Format::Png, Format::Jpeg, Format::Webp, Format::Tiff] {
            assert_eq!(back(&colour.encode(&to(f)).unwrap()).as_ref(), Some(&rgb), "RGB in {f:?}");
        }
    }

    /// TD14: a small picture whose colour profile is not much smaller than its pixel data keeps
    /// the profile in every copy (Convert, Save as…, a turn saved over the file), in each format
    /// that holds one: `image` gives no profile for such a TIFF.
    #[test]
    fn small_pictures_keep_their_profile() {
        use crate::transform::{Op, Turn};
        let rgb = include_bytes!("../assets/icc/AdobeCompat-v2.icc").to_vec();
        let mut gray = include_bytes!("../assets/icc/sRGB-v2-micro.icc").to_vec();
        gray[16..20].copy_from_slice(b"GRAY");
        // Not a real profile: the RGB one followed by 1.5 MiB of bytes to carry.
        let large = [&rgb[..], &vec![7; 1536 * 1024]].concat();
        // 288 bytes of pixels with a 374-byte profile, one pixel, 4096 grey bytes with 456.
        let pictures = [(DynamicImage::ImageRgb16(image::ImageBuffer::new(8, 6)), &rgb), (DynamicImage::new_rgb8(1, 1), &rgb), (DynamicImage::new_luma8(64, 64), &gray), (DynamicImage::new_rgb8(2, 2), &large)];
        let d = Options { avif_speed: 10, ..Options::default() };
        let tiffs = [TiffCompression::None, TiffCompression::Lzw, TiffCompression::Deflate, TiffCompression::PackBits].map(|tiff| Options { format: Format::Tiff, tiff, ..d });
        let others = [Format::Png, Format::Jpeg, Format::Webp, Format::Avif].map(|format| Options { format, ..d });
        for (image, icc) in pictures {
            let made = Original { icc: Some(icc.clone()), ..Original::with_meta(image.clone(), &[]) };
            for o in tiffs.iter().chain(&others) {
                let grey_in_rgb = image.color().channel_count() == 1 && matches!(o.format, Format::Jpeg | Format::Webp | Format::Avif);
                if grey_in_rgb || (o.format == Format::Avif && !cfg!(feature = "heif")) {
                    continue;
                }
                let what = format!("{:?} {:?} {:?}", image.color(), o.format, o.tiff);
                let file = made.encode(o).unwrap_or_else(|e| panic!("{what}: {e}"));
                let name = format!("a.{}", o.format.ext());
                let back = crate::decode::decode_full(&file, &name).unwrap_or_else(|e| panic!("{what}: {e}"));
                assert_eq!(Original::with_meta_of(back, &file, &name).icc.as_ref(), Some(icc), "{what}: copy");
                if o.format == Format::Tiff {
                    // From the file's own tag, the large one too.
                    assert_eq!(crate::meta_write::read(&file, None).icc.as_ref(), Some(icc), "{what}: tag");
                }
                // A turn saved over the file, then read again.
                let (turned, _) = crate::save_back::turned_file(&file, &name, Turn::default().then(Op::Cw)).unwrap_or_else(|e| panic!("{what}: {e}"));
                let back = crate::decode::decode_full(&turned, &name).unwrap();
                assert_eq!(Original::with_meta_of(back, &turned, &name).icc.as_ref(), Some(icc), "{what}: turned");
            }
        }
    }

    /// Every chunk of a PNG up to IEND: kind and data.
    pub(crate) fn png_all_chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        let mut v = Vec::new();
        let mut i = 8;
        while let Some(head) = png.get(i..i + 8) {
            let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
            v.push((head[4..8].try_into().unwrap(), png[i + 8..i + 8 + len].to_vec()));
            i += 12 + len;
        }
        v
    }

    /// A PNG with the texts a program writes (a title in tEXt, a description compressed in zTXt,
    /// an author in UTF-8 in iTXt, a copyright, the parameters of an image generator) and a gamma
    /// chunk, without a colour profile.
    pub(crate) fn png_with_texts() -> Vec<u8> {
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(8, 6)).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut z, b"A walk by the sea").unwrap();
        let mut extra = Vec::new();
        crate::meta_write::chunk(&mut extra, b"gAMA", &45455u32.to_be_bytes());
        crate::meta_write::chunk(&mut extra, b"tEXt", b"Title\0Sea \xe0 l'aube");
        crate::meta_write::chunk(&mut extra, b"zTXt", &[&b"Description\0\0"[..], &z.finish().unwrap()].concat());
        crate::meta_write::chunk(&mut extra, b"iTXt", "Author\0\0\0it\0Autore\0Mädeup Author".as_bytes());
        crate::meta_write::chunk(&mut extra, b"tEXt", b"Copyright\0CC BY 4.0");
        crate::meta_write::chunk(&mut extra, b"tEXt", b"parameters\0a lighthouse, steps 30");
        crate::meta_write::chunk(&mut extra, b"tEXt", b"Comment\0made at dawn");
        let at = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
        png.splice(at..at, extra);
        png
    }

    /// The texts of a PNG and its gamma reach a PNG made from it as they were, and the XMP of
    /// the other formats as title, author, description, copyright and comment (#218). A JPEG's
    /// comment stays in a JPEG written again, and goes into the XMP of the other formats, as a
    /// GIF's.
    #[test]
    fn texts_and_comments_kept() {
        let png = png_with_texts();
        let original = Original::with_meta(crate::decode::decode_full(&png, "x.png").unwrap(), &png);
        let copy = original.encode(&Options { format: Format::Png, ..Default::default() }).unwrap();
        let kept = png_all_chunks(&copy);
        for c in png_all_chunks(&png).into_iter().filter(|(k, _)| matches!(k, b"gAMA" | b"tEXt" | b"zTXt" | b"iTXt")) {
            assert!(kept.contains(&c), "{} {:?} not in the copy", String::from_utf8_lossy(&c.0), String::from_utf8_lossy(&c.1));
        }
        for format in [Format::Jpeg, Format::Webp, Format::Tiff, Format::Avif] {
            let file = original.encode(&Options { format, ..Default::default() }).unwrap();
            let xmp = Original::with_meta(DynamicImage::new_rgb8(1, 1), &file).xmp.map(|x| String::from_utf8(x).unwrap()).unwrap_or_default();
            for text in ["<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Sea à l&apos;aube</rdf:li>", "<dc:creator><rdf:Seq><rdf:li>Mädeup Author</rdf:li>", ">A walk by the sea</rdf:li>", ">CC BY 4.0</rdf:li>", "<exif:UserComment><rdf:Alt><rdf:li xml:lang=\"x-default\">made at dawn</rdf:li>"] {
                assert!(xmp.contains(text), "{format:?}: {text} not in {xmp}");
            }
        }
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(8, 6)).write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let jpeg = [&jpeg[..2], &[0xFF, 0xFE, 0, 8], b"a note", &jpeg[2..]].concat();
        let again = Original::with_meta(crate::decode::decode_full(&jpeg, "x.jpg").unwrap(), &jpeg).encode(&Options::default()).unwrap();
        assert!(crate::jpeg_segments::segments(&again).iter().any(|&(m, s, e)| m == 0xFE && &again[s + 4..e] == b"a note"), "the comment is lost");
        let mut gif = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(8, 6)).write_to(&mut Cursor::new(&mut gif), image::ImageFormat::Gif).unwrap();
        let end = gif.len() - 1;
        gif.splice(end..end, [&[0x21, 0xFE, 7][..], b"a frame", &[0]].concat());
        for (file, name, comment) in [(jpeg, "x.jpg", "a note"), (gif, "x.gif", "a frame")] {
            let other = Original::with_meta(crate::decode::decode_full(&file, name).unwrap(), &file).encode(&Options { format: Format::Png, ..Default::default() }).unwrap();
            let xmp = Original::with_meta(DynamicImage::new_rgb8(1, 1), &other).xmp.map(|x| String::from_utf8(x).unwrap()).unwrap_or_default();
            assert!(xmp.contains(&format!("<exif:UserComment><rdf:Alt><rdf:li xml:lang=\"x-default\">{comment}</rdf:li>")), "{name}: {xmp}");
        }
    }

    /// A JPEG comment and a PNG text with characters XML does not allow (binary bytes some
    /// cameras write, a control character): the XMP of a copy in another format is still XML,
    /// with the text but them (audit E.5).
    #[test]
    fn control_characters_out_of_the_xmp() {
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(8, 6)).write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let jpeg = [&jpeg[..2], &[0xFF, 0xFE, 0, 5], b"a\x01b", &jpeg[2..]].concat();
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(8, 6)).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut extra = Vec::new();
        crate::meta_write::chunk(&mut extra, b"tEXt", b"Comment\0a\x0bb");
        let at = png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
        png.splice(at..at, extra);
        for (file, name, format) in [(jpeg, "x.jpg", Format::Png), (png, "x.png", Format::Jpeg)] {
            let copy = Original::with_meta(crate::decode::decode_full(&file, name).unwrap(), &file).encode(&Options { format, ..Default::default() }).unwrap();
            let xmp = Original::with_meta(DynamicImage::new_rgb8(1, 1), &copy).xmp.map(|x| String::from_utf8(x).unwrap()).unwrap_or_default();
            let parsed = roxmltree::Document::parse(xmp.trim_end_matches(['\0', ' ', '\n']));
            assert!(parsed.is_ok(), "{name}: {parsed:?} in {xmp:?}");
            assert!(xmp.contains(">ab</rdf:li>"), "{name}: {xmp}");
        }
    }

    /// An EXIF with the camera, the date, a GPS position, a maker note that can move (Apple's) of
    /// `note` bytes and, if `thumb` is not 0, a thumbnail of `thumb` bytes.
    pub(crate) fn large_exif(note: usize, thumb: usize) -> Vec<u8> {
        large_exif_of(b"Apple iOS\0\0\x01MM", note, thumb)
    }

    /// As `large_exif`, with a maker note that begins with `maker`.
    pub(crate) fn large_exif_of(maker: &[u8], note: usize, thumb: usize) -> Vec<u8> {
        use exif::{Field, In, Tag, Value};
        let mut w = exif::experimental::Writer::new();
        let maker = [maker, &vec![7; note]].concat();
        let fields = [
            Field { tag: Tag::Make, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"Maker".to_vec()]) },
            Field { tag: Tag::DateTimeOriginal, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"2024:01:02 03:04:05".to_vec()]) },
            Field { tag: Tag::GPSLatitudeRef, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"N".to_vec()]) },
            Field { tag: Tag::GPSLatitude, ifd_num: In::PRIMARY, value: Value::Rational(vec![(45, 1).into(), (0, 1).into(), (0, 1).into()]) },
            Field { tag: Tag::MakerNote, ifd_num: In::PRIMARY, value: Value::Undefined(maker, 0) },
        ];
        fields.iter().for_each(|f| w.push_field(f));
        let thumbnail = [&[0xFF, 0xD8][..], &vec![1; thumb.saturating_sub(4)], &[0xFF, 0xD9]].concat();
        if thumb > 0 {
            w.set_jpeg(&thumbnail, In::THUMBNAIL);
        }
        let mut out = Cursor::new(Vec::new());
        w.write(&mut out, false).unwrap();
        out.into_inner()
    }

    /// An EXIF too large for a JPEG segment (64 KB) is made smaller, not left out (#217): first
    /// without its thumbnail, then without the maker note; the camera, the date and the GPS
    /// stay, and without the place the GPS goes as ever. So for an EXIF at the limit that the
    /// pixel density makes larger.
    #[test]
    fn large_exif_in_a_jpeg() {
        use exif::{In, Tag};
        let jpeg = |exif: Vec<u8>, density: Option<density::Density>, meta: Keep| {
            let original = Original { density, ..Original::upright(DynamicImage::new_rgb8(8, 6), Some(exif), None, None, None) };
            let file = original.encode(&Options { meta, ..Default::default() }).unwrap();
            exif::Reader::new().read_from_container(&mut Cursor::new(&file)).ok()
        };
        let has = |e: &exif::Exif, tag| e.get_field(tag, In::PRIMARY).is_some();
        let with_thumbnail = large_exif(60_000, 10_000);
        assert!(with_thumbnail.len() > 70_000);
        let e = jpeg(with_thumbnail, None, Keep::All).expect("EXIF left out");
        assert!(has(&e, Tag::Make) && has(&e, Tag::DateTimeOriginal) && has(&e, Tag::GPSLatitude) && has(&e, Tag::MakerNote));
        assert!(e.fields().all(|f| f.ifd_num != In::THUMBNAIL));
        let without = large_exif(70_000, 0);
        let e = jpeg(without.clone(), None, Keep::All).expect("EXIF left out");
        assert!(has(&e, Tag::Make) && has(&e, Tag::DateTimeOriginal) && has(&e, Tag::GPSLatitude) && !has(&e, Tag::MakerNote));
        let e = jpeg(without, None, Keep::NoPlace).expect("EXIF left out");
        assert!(has(&e, Tag::Make) && !has(&e, Tag::GPSLatitude));
        // At the limit with a small thumbnail; the density adds a directory after it.
        let mut note = 65_000;
        let at_limit = loop {
            let e = large_exif(note, 300);
            if e.len() >= 65_520 {
                break e;
            }
            note += 65_520 - e.len();
        };
        assert!(at_limit.len() <= 65_527);
        let dpi = density::Density::new(density::Unit::Inch, (300, 1), (300, 1));
        let mut fitted = at_limit.clone();
        crate::meta::fit_exif(&mut fitted, 8, 6);
        assert!(density::set_exif(Some(fitted), dpi.unwrap(), false).unwrap().len() > 65_527, "the density no longer makes it too large");
        let e = jpeg(at_limit, dpi, Keep::All).expect("EXIF left out");
        assert!(has(&e, Tag::Make) && has(&e, Tag::MakerNote) && has(&e, Tag::XResolution));
    }
    /// An EXIF with a caption of `len` letters: it cannot be made smaller.
    pub(crate) fn caption_exif(len: usize) -> Vec<u8> {
        use exif::{Field, In, Tag, Value};
        let mut w = exif::experimental::Writer::new();
        let caption = Field { tag: Tag::ImageDescription, ifd_num: In::PRIMARY, value: Value::Ascii(vec![b"caption ".iter().copied().cycle().take(len).collect()]) };
        w.push_field(&caption);
        let mut exif = Cursor::new(Vec::new());
        w.write(&mut exif, false).unwrap();
        exif.into_inner()
    }

    /// What cannot fit even made smaller is said before the file is written, for a JPEG only
    /// and never when nothing is kept: a caption of 70 KB, an XMP that is not XML of 70 KB, a
    /// Photoshop block of 70 KB.
    #[test]
    fn too_large_said() {
        use crate::encoders::LeftOut;
        let irb = crate::meta_write::irb_of_iim(&vec![0x1C; 70_000]);
        let original = Original::upright(DynamicImage::new_rgb8(8, 6), Some(caption_exif(70_000)), None, Some(vec![b'<'; 70_000]), Some(irb));
        let jpeg = Options::default();
        assert_eq!(original.left_out(&jpeg), LeftOut { exif: true, xmp: true, iptc: true, ..Default::default() });
        assert_eq!(original.left_out(&jpeg).parts("and"), "EXIF, XMP and IPTC");
        assert_eq!(original.left_out(&Options { meta: Keep::Nothing, ..jpeg }), LeftOut::default());
        assert_eq!(original.left_out(&Options { format: Format::Png, ..jpeg }), LeftOut::default());
        let small = Original::upright(DynamicImage::new_rgb8(8, 6), Some(large_exif(70_000, 0)), None, None, None);
        assert!(!small.left_out(&jpeg).any());
    }
    /// A maker note that cannot move (Canon's and most others count from the start of the EXIF)
    /// stays when the thumbnail's bytes at the end are enough (#217): left out, not moved, also
    /// when the pixel density adds its directory to an EXIF at the limit.
    #[test]
    fn fixed_maker_note_kept_in_a_jpeg() {
        use exif::{In, Tag};
        let jpeg = |exif: Vec<u8>, density: Option<density::Density>| {
            let original = Original { density, ..Original::upright(DynamicImage::new_rgb8(8, 6), Some(exif), None, None, None) };
            let file = original.encode(&Options::default()).unwrap();
            exif::Reader::new().read_from_container(&mut Cursor::new(&file)).expect("EXIF left out")
        };
        let note = |e: &exif::Exif| e.get_field(Tag::MakerNote, In::PRIMARY).is_some();
        let with_thumbnail = large_exif_of(b"Canon", 60_000, 10_000);
        assert!(with_thumbnail.len() > 70_000);
        let e = jpeg(with_thumbnail, None);
        assert!(note(&e) && e.fields().all(|f| f.ifd_num != In::THUMBNAIL));
        let mut size = 65_000;
        let at_limit = loop {
            let e = large_exif_of(b"Canon", size, 300);
            if e.len() >= 65_520 {
                break e;
            }
            size += 65_520 - e.len();
        };
        let e = jpeg(at_limit, density::Density::new(density::Unit::Inch, (300, 1), (300, 1)));
        assert!(note(&e) && e.get_field(Tag::XResolution, In::PRIMARY).is_some());
    }
}
