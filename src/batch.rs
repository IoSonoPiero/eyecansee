//! Converting and resizing several images at once, without the interface: what each image
//! becomes (`convert`), and the whole job in the background (`run`). The originals are never
//! touched: the new files get free names, next to them, in a subfolder or in another folder,
//! also on another device.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use crate::encode::{self, Format, Options};
use crate::encoders::LeftOut;
use crate::meta_strip::Keep;
use crate::source::{self, Store};
use crate::transform::Turn;

mod grown;
mod made_dir;
pub(crate) mod pages;
pub(crate) mod pdf;
mod picture;
mod videos;
#[cfg(test)]
mod damaged;
#[cfg(test)]
mod on_stick;
#[cfg(all(test, target_os = "linux"))]
mod stick_full;
#[cfg(test)]
mod unplugged;

use picture::{away, decodes, picture, read_picture, saved_picture, too_large, without};
use videos::video;

// Moved to `batch_files.rs` (audit P.8); the rest of the program still finds them here.
pub use crate::batch_files::writing;
pub(crate) use crate::batch_files::{Phases, Writing, download, keep_thumbnail, upload, upload_as};

/// New size of the images. Kept in the settings by the presets of Resize (`presets`).
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Same,
    /// Percent of the original sides.
    Percent(u32),
    /// Inside this box, keeping the proportions.
    Fit(u32, u32),
    /// The long side, the short side, the width or the height this many pixels, keeping the
    /// proportions.
    Long(u32),
    Short(u32),
    Width(u32),
    Height(u32),
    /// Exactly this size: the middle of the image, cut to these proportions (`crop`).
    Crop(u32, u32),
    /// Exactly this size, stretched.
    Stretch(u32, u32),
}

impl Size {
    /// Every kind with its first measures, in the order the windows show them.
    pub const KINDS: [Size; 9] = [
        Size::Same,
        Size::Percent(50),
        Size::Fit(1920, 1080),
        Size::Long(1920),
        Size::Short(1080),
        Size::Width(1920),
        Size::Height(1080),
        Size::Crop(1920, 1080),
        Size::Stretch(1920, 1080),
    ];

    /// Fluent id of the kind; without its "batch-size-", the key of the kind (`presets::describe`).
    pub fn label(self) -> &'static str {
        match self {
            Size::Same => "batch-size-same",
            Size::Percent(_) => "batch-size-percent",
            Size::Fit(..) => "batch-size-fit",
            Size::Long(_) => "batch-size-long",
            Size::Short(_) => "batch-size-short",
            Size::Width(_) => "batch-size-width",
            Size::Height(_) => "batch-size-height",
            Size::Crop(..) => "batch-size-crop",
            Size::Stretch(..) => "batch-size-stretch",
        }
    }

    /// The same kind, whatever the measures.
    pub fn same_kind(self, other: Size) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// The kinds ffmpeg resizes videos to (`ffmpeg::scale`); the others are for pictures only.
    pub fn for_videos(self) -> bool {
        matches!(self, Size::Same | Size::Percent(_) | Size::Fit(..))
    }

    /// What the name of a copy says of its size, as "photo (1920 px).jpg" (`tagged`).
    pub fn tag(self) -> String {
        match self {
            Size::Same => String::new(),
            Size::Percent(p) => format!(" ({p}%)"),
            Size::Long(n) | Size::Short(n) | Size::Width(n) | Size::Height(n) => format!(" ({n} px)"),
            Size::Fit(w, h) | Size::Crop(w, h) | Size::Stretch(w, h) => format!(" ({w}x{h})"),
        }
    }
}

/// How the pixels are worked out when the size changes, from the sharpest to the plainest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    Lanczos3,
    CatmullRom,
    Gaussian,
    Bilinear,
    /// No smoothing: for pixel art.
    Nearest,
}

impl Filter {
    pub const ALL: [Filter; 5] = [Filter::Lanczos3, Filter::CatmullRom, Filter::Gaussian, Filter::Bilinear, Filter::Nearest];

    /// Fluent id of the name.
    pub fn label(self) -> &'static str {
        match self {
            Filter::Lanczos3 => "batch-filter-lanczos",
            Filter::CatmullRom => "batch-filter-catmull",
            Filter::Gaussian => "batch-filter-gaussian",
            Filter::Bilinear => "batch-filter-bilinear",
            Filter::Nearest => "batch-filter-nearest",
        }
    }

    pub(crate) fn kind(self) -> FilterType {
        match self {
            Filter::Lanczos3 => FilterType::Lanczos3,
            Filter::CatmullRom => FilterType::CatmullRom,
            Filter::Gaussian => FilterType::Gaussian,
            Filter::Bilinear => FilterType::Triangle,
            Filter::Nearest => FilterType::Nearest,
        }
    }
}

/// What to do with every image.
#[derive(Clone, PartialEq, Debug)]
pub struct Job {
    /// `None`: the format of each original, written as "Save" writes it.
    pub format: Option<Format>,
    pub options: Options,
    pub size: Size,
    pub filter: Filter,
    /// Flips and quarter turns, before the size changes.
    pub turn: Turn,
    /// Images smaller than the size asked for are made larger too.
    pub enlarge: bool,
    /// What the videos become, with the same size and turn; `None`: videos are left out.
    pub video: Option<crate::ffmpeg::Video>,
    /// Only the audio of the videos taken out or extracted, nothing else done (`audio_job`).
    pub audio: Option<crate::audio_job::AudioJob>,
    /// What the audio files become (#120); `None`: they are left out.
    pub sound: Option<crate::audio_convert::Sound>,
    /// The originals' source in the thumbnail cache: a video without its audio takes its thumbnail.
    pub base: String,
    /// "Export drawing": CAD drawings drawn again (`drawing`), nothing else done.
    pub drawing: Option<Drawn>,
    /// The layers chosen in the viewer's panel, by drawing; and those of the drawing being done
    /// (`cad_layers`). The others as their file has them.
    pub layers: Arc<std::collections::HashMap<String, Vec<bool>>>,
    pub shown: Option<Vec<bool>>,
    /// The picture being done was opened anyway, too large as it is (`view_memory::anyway`).
    pub anyway: bool,
    /// Added to the names of the pictures really resized, before the extension (Resize:
    /// `Size::tag`); a picture left at its size keeps its name (`Job::named`).
    pub tag: String,
    /// Added instead to the names of the pictures turned or flipped but not resized (Custom…).
    pub tag_turned: String,
    /// "page" in the user's language, in the name of the file of each page of a TIFF (`pages`).
    pub page: String,
    /// All the pictures in one PDF with this name, `format` being PDF (`pdf`, #22).
    pub one_pdf: Option<String>,
}

/// What a CAD drawing becomes: an SVG, or a picture in `Job::format` drawn at this many pixels
/// on its long side (sharp at any size: a drawing has no pixels of its own to enlarge).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drawn {
    Svg,
    Side(u32),
    /// The other AutoCAD format (`cad_convert`), only DWG and DXF files.
    Cad(crate::cad_convert::Target),
}

impl Default for Job {
    fn default() -> Self {
        Job { format: Some(Format::Jpeg), options: Options::default(), size: Size::Same, filter: Filter::Lanczos3, turn: Turn::default(), enlarge: false, video: None, audio: None, sound: None, base: String::new(), drawing: None, layers: Default::default(), shown: None, anyway: false, tag: String::new(), tag_turned: String::new(), page: "page".into(), one_pdf: None }
    }
}

impl Job {
    /// Same format, same size, not turned: every image would only be encoded again, losing quality.
    pub fn does_nothing(&self) -> bool {
        self.format.is_none() && self.size == Size::Same && self.turn.is_none()
    }

    /// The name of the copy of a picture: with `tag` when it was `resized`, with `tag_turned`
    /// when it was only turned, its own name when it was left at its size (#119).
    pub fn named(&self, name: String, resized: bool) -> String {
        let tag = if resized { &self.tag } else if self.turn.is_none() { "" } else { &self.tag_turned };
        if tag.is_empty() { name } else { tagged(&name, tag) }
    }
}

/// Size of an image of `w` × `h` pixels after the job; never below 1 pixel. Without `enlarge`
/// no side grows: a box larger than the image is cut down to it.
pub fn target(w: u32, h: u32, size: Size, enlarge: bool) -> (u32, u32) {
    let ratio = |to: u32, from: u32| to as f64 / from as f64;
    let scale = match size {
        Size::Same => return (w, h),
        Size::Percent(p) => p as f64 / 100.0,
        Size::Fit(bw, bh) => ratio(bw, w).min(ratio(bh, h)),
        Size::Long(n) => ratio(n, w.max(h)),
        Size::Short(n) => ratio(n, w.min(h)),
        Size::Width(n) => ratio(n, w),
        Size::Height(n) => ratio(n, h),
        Size::Crop(bw, bh) => ratio(bw, w).max(ratio(bh, h)),
        Size::Stretch(bw, bh) if enlarge => return (bw.max(1), bh.max(1)),
        Size::Stretch(bw, bh) => return (bw.min(w).max(1), bh.min(h).max(1)),
    };
    let scale = if enlarge { scale } else { scale.min(1.0) };
    let side = |v: u32| ((v as f64 * scale).round() as u32).max(1);
    match size {
        Size::Crop(bw, bh) => (side(w).min(bw.max(1)), side(h).min(bh.max(1))),
        _ => (side(w), side(h)),
    }
}

/// The part of an image of `w` × `h` pixels that `Size::Crop` keeps, in the middle: left, top,
/// width, height. `None` for the other sizes, or when nothing is cut.
pub fn crop(w: u32, h: u32, size: Size, enlarge: bool) -> Option<(u32, u32, u32, u32)> {
    let Size::Crop(..) = size else { return None };
    let (tw, th) = target(w, h, size, enlarge);
    // The side that fills the box sets the scale; the other side is cut.
    let scale = (tw as f64 / w as f64).max(th as f64 / h as f64);
    let (cw, ch) = (((tw as f64 / scale).round() as u32).clamp(1, w), ((th as f64 / scale).round() as u32).clamp(1, h));
    ((cw, ch) != (w, h)).then_some(((w - cw) / 2, (h - ch) / 2, cw, ch))
}

/// `name` with `tag` before its extension: "photo.jpg" and " (50%)" make "photo (50%).jpg".
pub fn tagged(name: &str, tag: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}{tag}.{ext}"),
        _ => format!("{name}{tag}"),
    }
}

/// Why an image was left out (Fluent ids), with its name.
pub const SKIP_FORMAT: &str = "batch-skip-format";
pub const SKIP_INSIDE: &str = "batch-skip-inside";
pub const SKIP_SAME_SIZE: &str = "batch-skip-same-size";
pub const SKIP_VIDEO: &str = "batch-skip-video";
pub const SKIP_NOT_AUTOCAD: &str = "drawing-skip-not-autocad";
pub const SKIP_WOULD_LOSE: &str = "drawing-skip-would-lose";
/// Over half the RAM once decoded (`view_memory`): left out, not asked about (Piero, 20/11/2026).
pub const SKIP_TOO_LARGE: &str = "batch-skip-too-large";
/// The copy asked for would be past the largest picture there is (`pixel_limit`), whatever the
/// original: "name\u{1}w × h", the size of the copy (R13.2).
pub(crate) const COPY_TOO_LARGE: &str = "batch-skip-copy-too-large";
/// Saved, but its EXIF, XMP or IPTC was too large for a JPEG (#217).
pub const META_TOO_LARGE: &str = "batch-meta-too-large";
/// Saved, without metadata of the original that cannot be read (METMUTI).
pub const META_UNREAD: &str = "batch-meta-unread";
/// Saved, from a file without its end: with the part of the picture there is (JXLTRONCO).
pub const END_MISSING: &str = "batch-end-missing";

/// The file `bytes` (named `name`) after the job: the new name, without the folder, and its
/// content. `Err((id, detail))`: a Fluent id with the name or the error.
#[cfg(test)]
pub fn convert(bytes: &[u8], name: &str, job: &Job) -> Result<(String, Vec<u8>), (&'static str, String)> {
    convert_with(bytes, name, job, &|_| None, None).map(|(name, data, _)| (name, data))
}

/// A file made by the job: its name, its content, and what its metadata left out, too large for
/// a JPEG (#217).
pub type Made = (String, Vec<u8>, LeftOut);

/// Like `convert`, reading the files next to a 3D model or a CAD drawing through `sibling`; a RAW
/// photo's copy has the XMP of its `sidecar` (#24). Also says what a JPEG made leaves out.
pub fn convert_with(bytes: &[u8], name: &str, job: &Job, sibling: crate::model::Sibling, sidecar: Option<&[u8]>) -> Result<Made, (&'static str, String)> {
    if let Some(drawn) = job.drawing {
        return drawing(bytes, name, job, drawn, sibling).map(|(name, data, pictures)| (name, data, LeftOut { pictures, ..Default::default() }));
    }
    // Copy with the metadata: the picture as it is, everything in it kept.
    if job.does_nothing() {
        return Ok((name.to_string(), bytes.to_vec(), LeftOut::default()));
    }
    picture_made(bytes, name, job, sibling, (sidecar, false)).map(|((name, data, left), resized)| (job.named(name, resized), data, left))
}

/// `convert_with` of a picture decoded: its name without the tags of the job (`Job::named`), and
/// whether it was resized. `page`: `bytes` are the page of a TIFF that `pages` asks for, though the
/// others may be there after it, when it cannot be taken out of its file (`rewrite::alone`).
fn picture_made(bytes: &[u8], name: &str, job: &Job, sibling: crate::model::Sibling, (sidecar, page): (Option<&[u8]>, bool)) -> Result<(Made, bool), (&'static str, String)> {
    // What it is, its name aside (#440): the new file keeps the name.
    let real = &*crate::inside::real_name(bytes, name);
    if job.format.is_none() && !encode::saves_back(real) {
        return Err((SKIP_FORMAT, name.to_string()));
    }
    // Only turned, in its own format: as "Save" does it, a JPEG without losing quality when
    // its size allows it.
    if job.format.is_none()
        && job.size == Size::Same
        && (crate::save_back::can_turn_in_place(bytes, name) || crate::ultrahdr::turns_whole(bytes))
        && let Ok((data, _)) = crate::save_back::turned_file_beside(bytes, name, job.turn, sidecar)
    {
        return Ok(((name.to_string(), data, LeftOut::default()), false));
    }
    let Prepared { image, cut, resized, light } = prepared(bytes, name, job, sibling, page)?;
    if let Some(format) = job.format.filter(|_| light) {
        let data = crate::decode::light::written(image, format).map_err(|e| crate::ffmpeg_files::failed(name, e))?;
        return Ok(((with_ext(name, format), data, LeftOut::default()), resized));
    }
    encoded(bytes, name, job, image, cut, sidecar).map(|made| (made, resized))
}

/// A picture as the job wants it, not yet written.
struct Prepared {
    image: image::DynamicImage,
    /// What was cut of it (`crop`).
    cut: Option<(u32, u32, u32, u32)>,
    resized: bool,
    /// The values of the file, not those shown, for another that holds them too (`light::scene`).
    light: bool,
}

/// The picture `bytes` (named `name`) decoded, turned, cut and resized as `job` asks, or why it is
/// left out. `page`: as in `picture_made`.
fn prepared(bytes: &[u8], name: &str, job: &Job, sibling: crate::model::Sibling, page: bool) -> Result<Prepared, (&'static str, String)> {
    let real = &*crate::inside::real_name(bytes, name);
    let scene = job.format.filter(|f| crate::decode::light::holds(*f)).and_then(|_| crate::decode::light::scene(bytes));
    let light = scene.is_some();
    let mut image = scene.map_or_else(|| crate::decode::decode_full_with(bytes, name, sibling), Ok).map_err(|crate::decode::Failed { text: e, damaged }| match e.split_once('\u{1}') {
        // As a video FFmpeg cannot read, the library's text only in the log (D436).
        _ if damaged => {
            log!("job: {name} is damaged: {e}");
            crate::fault::job_failed(name, crate::fault::JOB_UNREADABLE)
        }
        Some((_, size)) if crate::pixel_limit::is_too_large(&e) => (crate::pixel_limit::TOO_LARGE, format!("{name}, {size}")),
        Some((id, file)) if crate::model_gltf::is_error(id) => crate::model_gltf::convert_error(id, file, name),
        _ => crate::fault::not_opened(name, e),
    })?;
    // The other frames of an animation would be lost. After decoding, so that a file that is not
    // an image says so. A phone JPEG (HDR gain map, motion photo video) is not left out: the new
    // file is the picture, the original keeps the rest. Of a TIFF its other pages, which come here
    // one by one (`pages`); not the small copy of its page, made again by who needs it (#439).
    let more = match Format::of_file(real) {
        Some(Format::Tiff) => !page && crate::tiff_file::count(bytes, real) != Some(1),
        Some(Format::Jpeg) | None => false,
        Some(_) => !crate::save_back::can_turn_in_place(bytes, real),
    };
    if more {
        return Err((SKIP_INSIDE, name.to_string()));
    }
    job.turn.apply(&mut image);
    let (w, h) = target(image.width(), image.height(), job.size, job.enlarge);
    let cut = crop(image.width(), image.height(), job.size, job.enlarge);
    let resized = cut.is_some() || (w, h) != (image.width(), image.height());
    // Already of the size asked in its own format (or smaller, not enlarged): a copy would be
    // the original again, under a longer name at each Resize. None is made.
    if job.format.is_none() && job.turn.is_none() && !resized {
        return Err((SKIP_SAME_SIZE, name.to_string()));
    }
    if let Some((x, y, cw, ch)) = cut {
        image = image.crop_imm(x, y, cw, ch);
    }
    if (w, h) != (image.width(), image.height()) {
        grown::can_be_made(&image, (w, h), name, crate::thumb_memory::ram(), job.anyway)?;
        image = image.resize_exact(w, h, job.filter.kind());
    }
    Ok(Prepared { image, cut, resized, light })
}

/// The picture `image` made from `bytes` (named `name`, cut by `cut`, with the XMP of the RAW
/// photo's `sidecar`) written as `job` asks: the new name, without its tag, and the content.
fn encoded(bytes: &[u8], name: &str, job: &Job, image: image::DynamicImage, cut: Option<(u32, u32, u32, u32)>, sidecar: Option<&[u8]>) -> Result<Made, (&'static str, String)> {
    let failed = |e: String| crate::ffmpeg_files::failed(name, e);
    // Of a file written elsewhere (`ultrahdr`, `save_back`), from its metadata read here too.
    let unread = |format, meta| {
        let of = encode::Original::with_meta_beside(image::DynamicImage::new_rgb8(1, 1), bytes, name, sidecar).changed(cut.is_some());
        LeftOut { unread: of.left_out(&Options { format, meta, ..Options::default() }).unread, ..Default::default() }
    };
    // An Ultra HDR photo written as JPEG with its metadata stays Ultra HDR, its gain map turned
    // and resized with it (#65); without metadata there is nothing to hold the gain map.
    let real = Format::of_file(&crate::inside::real_name(bytes, name));
    let jpeg = real == Some(Format::Jpeg);
    let to_jpeg = job.format.map_or(jpeg, |f| f == Format::Jpeg);
    if to_jpeg && job.options.meta != Keep::Nothing && crate::ultrahdr::is(bytes) {
        let (out, options) = match job.format {
            None => (name.to_string(), crate::encode::jpeg_quality::like(bytes, Options::default())),
            Some(f) => (with_ext(name, f), Options { format: f, turn: Turn::default(), ..job.options }),
        };
        return Ok((out, crate::ultrahdr::resized(bytes, image, job.turn, cut, &options, sidecar).map_err(failed)?, unread(Format::Jpeg, options.meta)));
    }
    // Cut, no picture of the whole original goes with it (`Original::edited`).
    let cut = cut.is_some();
    // Encoded again, the file is the picture alone: the XMP of a gain map or a motion photo
    // video it no longer has goes (`Original::alone`); a JPEG not cut keeps Samsung's small trailer.
    let (out, options) = match job.format {
        // As "Save" writes them, at the original's quality (which would refuse a phone JPEG: it
        // writes over the original).
        None if jpeg => (name.to_string(), crate::encode::jpeg_quality::like(bytes, Options::default())),
        // Its small copy, if it has one, is of the picture before: `encoded_beside` refuses it.
        None if real == Some(Format::Tiff) => (name.to_string(), Options { format: Format::Tiff, ..Options::default() }),
        None => {
            let (data, _) = crate::save_back::encoded_beside(bytes, name, image, sidecar, job.turn, cut).map_err(|e| inside_or_missing(name, &e))?;
            // A PSD, written by itself, is none of these formats.
            return Ok((name.to_string(), data, real.map_or_else(LeftOut::default, |f| unread(f, Keep::All))));
        }
        Some(format) => (with_ext(name, format), Options { format, turn: Turn::default(), ..job.options }),
    };
    let original = encode::Original::with_meta_beside(image, bytes, name, sidecar).changed(cut).part(cut).alone().turned(job.turn);
    let data = original.encode(&options).map_err(|e| pdf::refused(&out, name, e))?;
    let data = if cut { data } else { crate::save_back::with_samsung_tail_as(data, bytes, &options) };
    Ok((out, data, original.left_out(&options)))
}

/// Why a picture turned in its own format was not written: what it holds would be lost, or, for a
/// PSD, ImageMagick that writes it is missing (#389), said as the viewer says it.
fn inside_or_missing(name: &str, e: &str) -> (&'static str, String) {
    if e == crate::decode::MAGICK_MISSING { crate::fault::not_opened(name, e) } else { (SKIP_INSIDE, name.to_string()) }
}

/// A CAD drawing as `drawn` says; its pictures read through `sibling`. Also says whether some of
/// them are drawn as their frame only, too many to draw (audit 15/12 M.3).
fn drawing(bytes: &[u8], name: &str, job: &Job, drawn: Drawn, sibling: crate::model::Sibling) -> Result<(String, Vec<u8>, bool), (&'static str, String)> {
    let failed = |e: String| crate::ffmpeg_files::failed(name, e);
    // Said as everywhere, with why under it (ERR2D).
    let not_opened = |e: String| crate::fault::not_opened(name, e);
    let side = match drawn {
        Drawn::Cad(_) if !crate::cad_convert::can_convert(name) => return Err((SKIP_NOT_AUTOCAD, name.to_string())),
        Drawn::Cad(to) => {
            use crate::cad_convert::Refused;
            return match crate::cad_convert::convert_checked(bytes, name, to) {
                Ok(data) => Ok((ext(name, to.ext()), data, false)),
                // A drawing that does not open is said as everywhere, not with its library's text.
                Err(Refused::NotRead(e)) => Err(not_opened(e)),
                Err(Refused::NotMade(e)) => Err(failed(e)),
                // Said in the user's language when shown (`cad_convert::said`).
                Err(Refused::WouldLose(lost)) => Err((SKIP_WOULD_LOSE, crate::cad_convert::would_lose(name, &lost))),
            };
        }
        Drawn::Svg => None,
        Drawn::Side(side) => Some(side),
    };
    let d = shown(crate::cad::read_model(bytes, name, sibling).map_err(not_opened)?, job);
    let Some(side) = side else {
        return Ok((ext(name, "svg"), d.svg(crate::decode::CAD_SIDE, 1.0).map_err(not_opened)?.into_bytes(), d.pictures_left_out));
    };
    let image = image::DynamicImage::ImageRgba8(crate::decode::cad_render(&d, side, None).map_err(not_opened)?);
    let format = job.format.unwrap_or(Format::Png);
    let options = Options { format, turn: Turn::default(), ..job.options };
    Ok((with_ext(name, format), encode::Original::with_meta(image, &[]).encode(&options).map_err(failed)?, d.pictures_left_out))
}

/// The drawing with the layers chosen in the viewer, if any.
fn shown(mut d: crate::cad::Drawing, job: &Job) -> crate::cad::Drawing {
    if let Some(on) = &job.shown {
        d.set_layers(on);
    }
    d
}

/// `name` with the extension of `format` in place of its own.
pub fn with_ext(name: &str, format: Format) -> String {
    ext(name, format.ext())
}

/// The name typed in Save as…, with the extension of `format` added ("photo", "Sea 12.30" →
/// "Sea 12.30.jpg"), unless it ends in that of a picture already, of this format or not (D555): a
/// file without one is not known as a picture.
pub fn typed_name(name: &str, format: Format) -> String {
    let name = name.trim().trim_end_matches('.');
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && (crate::decode::is_image(name) || ext.eq_ignore_ascii_case(format.ext())) => name.to_string(),
        _ => format!("{name}.{}", format.ext()),
    }
}

/// The name typed in Save as…, once the format is `format` instead of another: its extension in
/// place of that of a format, and after a dot that is only in the name.
pub fn renamed(name: &str, format: Format) -> String {
    let name = name.trim().trim_end_matches('.');
    let (usual, others) = Format::listed();
    if usual.into_iter().chain(others).any(|f| typed_name(name, f) == name) { with_ext(name, format) } else { typed_name(name, format) }
}

fn ext(name: &str, ext: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    format!("{stem}.{ext}")
}

/// How the job is going, read by the window; `cancel` stops it between two files, and the one under
/// way between two pieces of its download or upload (#74, CONFOT).
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub current: Mutex<String>,
    /// How far the file under way is, in thousandths.
    pub part: AtomicU32,
    pub cancel: AtomicBool,
    /// Paths of the new files.
    pub saved: Mutex<Vec<String>>,
    /// How many of `saved` the window has shown already (folder read again).
    pub listed: AtomicUsize,
    /// Images left out or failed: Fluent id and detail.
    pub failed: Mutex<Vec<(&'static str, String)>>,
    /// Names of the copies without audio saved without the camera's preview, which could not be
    /// written into them (#216).
    pub no_preview: Mutex<Vec<String>>,
    /// Names of the videos saved without the audio tracks FFmpeg cannot read (CST, 19/12).
    pub no_audio_tracks: Mutex<Vec<String>>,
    /// Names of the videos saved without subtitles the container chosen cannot hold (#442).
    pub no_subtitles: Mutex<Vec<String>>,
    /// Those of them with subtitles that MKV cannot hold either (EIA-608, teletext).
    pub no_subtitles_not_mkv: Mutex<Vec<String>>,
    /// Names of the videos saved without the camera's data tracks (VTR): the container chosen
    /// cannot hold them, or they could not be written.
    pub no_data_tracks: Mutex<Vec<String>>,
    pub data_not_written: Mutex<Vec<String>>,
    /// Images saved as JPEG without a part of their metadata, too large for it (#217): the id
    /// `META_TOO_LARGE` and the name with what was left out. With the id `META_UNREAD` or
    /// `END_MISSING` and the name, those saved without what of the original could not be read.
    pub left_out_meta: Mutex<Vec<(&'static str, String)>>,
    /// Names of the drawings saved with some of their pictures drawn as their frame only, too
    /// many to draw (audit 15/12 M.3).
    pub frames_only: Mutex<Vec<String>>,
    /// The pages of TIFFs left out, the others of the same file saved (#439), as `failed`.
    pub pages_left_out: Mutex<Vec<(&'static str, String)>>,
    /// How many of `saved` are pages of a TIFF, each in a file of its own, and how many TIFFs were
    /// all done so: the summary counts the originals.
    pub page_files: AtomicUsize,
    pub paged: AtomicUsize,
    /// The one PDF of the pictures (`Job::one_pdf`), once done with: its name, or why it was not
    /// made; how many pictures are in it, and how many pages (a TIFF may have several). It is one
    /// of `saved`.
    pub one_pdf: Mutex<Option<Result<String, source::Error>>>,
    pub in_pdf: AtomicUsize,
    pub pdf_pages: AtomicUsize,
    pub finished: AtomicBool,
    /// Bytes of the originals of the files saved, and of the new files (the summary at the end).
    pub bytes_before: AtomicU64,
    pub bytes_after: AtomicU64,
    /// A size could not be read: the summary leaves the sizes out.
    pub bytes_unknown: AtomicBool,
    /// The destination is a folder of Windows, which cannot hold some names of a phone or a
    /// server (`source::windows_name`); set by `run`, by the tests on any system.
    pub(crate) to_windows: AtomicBool,
}

impl Progress {
    /// The sizes of an original and of what it became, added; one unknown makes all unknown.
    fn sized(&self, before: Option<u64>, after: Option<u64>) {
        match (before, after) {
            (Some(b), Some(a)) => {
                self.bytes_before.fetch_add(b, Ordering::Relaxed);
                self.bytes_after.fetch_add(a, Ordering::Relaxed);
            }
            _ => self.bytes_unknown.store(true, Ordering::Relaxed),
        }
    }

    /// The new file `name` refused, with its name, when the destination cannot hold it
    /// (`source::new_name_fits`).
    pub(crate) fn fits(&self, name: &str) -> Result<(), source::Error> {
        source::new_name_fits(self.to_windows.load(Ordering::Relaxed), name).then_some(()).ok_or((crate::fault::NAME_NOT_HERE, name.to_string()))
    }

    /// The file under way not made for `e`, an error of one of `places`: said in the summary. That
    /// of a phone gone or answering nothing, or of a disk unplugged, stops the work (`phone_gone`); a
    /// disk unplugged with one file to make is said of it, by name.
    async fn not_made(&self, places: &[(&Store, &str)], e: source::Error) {
        let stores: Vec<&Store> = places.iter().map(|(op, _)| *op).collect();
        let alone = (self.total.load(Ordering::Relaxed) < 2).then(|| self.current.lock().unwrap().clone());
        let why = crate::mtp::stops(&stores, &e).await.or_else(|| crate::stick::stops(places, &e, alone.as_deref()));
        self.failed.lock().unwrap().push(why.unwrap_or(e));
    }

    /// A phone of the work is gone or answers nothing, or a disk of it is unplugged (`not_made`): the
    /// files left are not tried, as after Cancel (P267: each was, and was listed with that same reason).
    fn phone_gone(&self) -> bool {
        self.failed.lock().unwrap().iter().any(crate::mtp::unanswering)
    }

    /// The originals' bytes and the new files', for the summary; `None` when one was not read.
    pub fn sizes(&self) -> Option<(u64, u64)> {
        (!self.bytes_unknown.load(Ordering::Relaxed)).then(|| (self.bytes_before.load(Ordering::Relaxed), self.bytes_after.load(Ordering::Relaxed)))
    }
}

/// The sizes of the original `path` and of the files `saved` from it (a video, its audio) added
/// to `p`, read back where they are: what FFmpeg wrote is not in memory.
async fn add_sizes(p: &Progress, op: &Store, path: &str, out: &Store, saved: &[String]) {
    let mut after = Some(0);
    for s in saved {
        after = match (after, out.size(s).await) {
            (Some(a), Ok(n)) => Some(a + n),
            _ => None,
        };
    }
    p.sized(op.size(path).await.ok(), after);
}

/// Where the new files go: a folder of a source, made first if `create`. `home`: a server address
/// without a folder, whose files go into the folder the server starts in (its root may refuse them).
pub struct Dest {
    pub op: Store,
    pub dir: String,
    pub create: bool,
    pub home: bool,
}

/// Every image of `paths` (read from `op`) after `job`, written into `to` with a free name;
/// never over a file. A folder made for them in which nothing was saved goes again (`made_dir`).
pub async fn run(op: &Store, paths: Vec<String>, to: Dest, job: Job, p: Arc<Progress>) {
    p.total.store(paths.len(), Ordering::Relaxed);
    let Dest { op: out, dir, create, home } = to;
    let done = match made_dir::made(&out, dir, create, home).await {
        Ok((dest, new)) => {
            // On the heap: with it inside this one, a test's thread ran out of stack.
            let done = Box::pin(crate::replace::together(work(op, paths, (&out, &dest), job, &p))).await;
            if new && p.saved.lock().unwrap().is_empty() {
                made_dir::unused(&out, &dest).await;
            }
            done
        }
        Err(e) => Err(e),
    };
    p.failed.lock().unwrap().extend(done.err());
    p.finished.store(true, Ordering::Relaxed);
}

/// The work of `run` into the folder `dest` of `out`, there by now. `Err`: nothing was begun.
async fn work(op: &Store, paths: Vec<String>, (out, dest): (&Store, &str), job: Job, p: &Arc<Progress>) -> Result<(), source::Error> {
    // Without the names that are there nothing can be written "never over a file": the work stops.
    let mut taken: HashSet<String> = out.names(dest).await?;
    p.to_windows.fetch_or(source::windows_folder(cfg!(windows), out), Ordering::Relaxed);
    let job = std::sync::Arc::new(job);
    let mut one_pdf = pdf::One::of(&job, p);
    for path in paths {
        if p.cancel.load(Ordering::Relaxed) || p.phone_gone() {
            break;
        }
        let name = source::name(&path).to_string();
        *p.current.lock().unwrap() = name.clone();
        p.part.store(0, Ordering::Relaxed);
        if let Some(audio) = job.audio {
            match crate::audio_job::run(op, (&job.base, &path), out, dest, audio, &mut taken, p).await {
                Ok(saved) => {
                    add_sizes(p, op, &path, out, &saved).await;
                    p.saved.lock().unwrap().extend(saved);
                }
                Err(_) if p.cancel.load(Ordering::Relaxed) => break,
                Err(e) => p.not_made(&[(op, &path), (out, dest)], e).await,
            }
            p.done.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        if crate::decode::is_played(&path) {
            let r = match job.sound {
                _ if crate::decode::is_video(&path) => video(op, &path, (out, dest, &taken), &job, p).await,
                Some(s) => crate::audio_convert::run(op, &path, (out, dest, &taken), s, p).await,
                None => Err((crate::audio_convert::SKIP_AUDIO, name.clone())),
            };
            match r {
                Ok(new_name) => {
                    let to = format!("{dest}{new_name}");
                    add_sizes(p, op, &path, out, std::slice::from_ref(&to)).await;
                    p.saved.lock().unwrap().push(to);
                    taken.insert(new_name);
                }
                // Cancelled: neither saved nor "left out", the summary says where it stopped.
                Err(_) if p.cancel.load(Ordering::Relaxed) => break,
                Err(e) => p.not_made(&[(op, &path), (out, dest)], e).await,
            }
            p.done.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let done = match &mut one_pdf {
            Some(one) => one.add(op, &path, &name, &job, p).await,
            None => picture(op, &path, name, &job, p, (out, dest, &mut taken)).await,
        };
        match done {
            Ok(()) => {}
            Err(_) if p.cancel.load(Ordering::Relaxed) => break,
            Err(e) => p.not_made(&[(op, &path), (out, dest)], e).await,
        }
        p.done.fetch_add(1, Ordering::Relaxed);
    }
    // The file the phone went away at is one of those not done.
    if p.phone_gone() {
        p.done.fetch_sub(1, Ordering::Relaxed);
    }
    if let Some(one) = one_pdf {
        one.write(p, out, dest).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use image::DynamicImage;

    /// D17 (16/12): Convert reads the names of the destination once, at its start. A picture
    /// written under a name another program took since wrote over that file, without the trash.
    /// It stays; the picture goes beside it, under the first name free then.
    #[test]
    fn a_name_taken_since_the_start_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = super::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        // The names read at the start: none. Then "a.png" made by another program.
        let mut taken = std::collections::HashSet::new();
        std::fs::write(dir.join("a.png"), b"made after the start").unwrap();
        let p = super::Arc::new(Progress::default());
        let made = ("a.png".to_string(), b"converted".to_vec(), 9, Default::default());
        tokio::runtime::Runtime::new().unwrap().block_on(super::saved_picture(&p, 1000, (&out, "", &mut taken), "a.jpg", made)).unwrap();
        let read = |n: &str| std::fs::read(dir.join(n)).ok();
        let (there, beside) = (read("a.png"), read("a (2).png"));
        let (saved, failed) = (p.saved.lock().unwrap().clone(), p.failed.lock().unwrap().clone());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(there.as_deref(), Some(&b"made after the start"[..]), "the file made after the start written over");
        assert_eq!((beside.as_deref(), saved, failed), (Some(&b"converted"[..]), vec!["a (2).png".to_string()], vec![]));
        assert!(taken.contains("a (2).png"), "{taken:?}");
    }

    /// D17 (16/12): a video and an audio file converted by the real FFmpeg through `run`, on this
    /// computer: each new file is first made empty and hidden with `create_new` (`Output::free`, its handle
    /// closed before FFmpeg starts, as Windows needs), and FFmpeg's `-y` writes it whole. Clips
    /// made here by FFmpeg (a test pattern and a tone).
    /// `cargo test --release convert_through_names_taken_first_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs FFmpeg"]
    fn convert_through_names_taken_first_live() {
        use std::sync::Arc;
        crate::ffmpeg::start_probe(|| {});
        crate::ffmpeg::start_copy_probe(|| {});
        crate::test_wait::probed(crate::ffmpeg::copy_probed);
        let program = crate::test_wait::probed(crate::ffmpeg::probed).program.clone();
        let dir = std::env::temp_dir().join(format!("eyecansee-convert-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make = |args: &[&str], name: &str| {
            let r = crate::ffmpeg::command(&program).args(["-hide_banner", "-nostdin", "-y", "-v", "error"]).args(args).arg(dir.join(name)).output().unwrap();
            assert!(r.status.success(), "{name}: {}", String::from_utf8_lossy(&r.stderr));
        };
        make(&["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:v", "mpeg4", "-c:a", "aac"], "v.mp4");
        make(&["-f", "lavfi", "-i", "sine=frequency=440:duration=1"], "s.wav");
        let op = super::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let video = crate::ffmpeg::Video { container: 0, encoder: "copy", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        let sound = crate::audio_convert::Sound { format: 3, quality: crate::ffmpeg::Quality::Medium };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut made = Vec::new();
        for (sub, path, job) in [("video/", "v.mp4", super::Job { video: Some(video), ..Default::default() }), ("audio/", "s.wav", super::Job { sound: Some(sound), ..Default::default() })] {
            let p = Arc::new(super::Progress::default());
            let dest = super::Dest { op: op.clone(), dir: sub.into(), create: true, home: false };
            rt.block_on(super::run(&op, vec![path.into()], dest, job, p.clone()));
            let (saved, failed) = (p.saved.lock().unwrap().clone(), p.failed.lock().unwrap().clone());
            println!("{sub}: saved {saved:?}, failed {failed:?}");
            assert!(failed.is_empty() && saved.len() == 1, "{sub}: saved {saved:?}, failed {failed:?}");
            let file = dir.join(&saved[0]);
            let about = crate::ffmpeg::command(&program).args(["-hide_banner", "-i"]).arg(&file).output().unwrap();
            made.push((sub, std::fs::metadata(&file).map_or(0, |m| m.len()), String::from_utf8_lossy(&about.stderr).into_owned()));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        for (sub, size, about) in made {
            assert!(size > 0 && about.contains("Audio:"), "{sub}: {size} bytes\n{about}");
        }
    }

    /// A folder of its own for a test of the videos, with the store on it and a script that runs
    /// the real FFmpeg after writing down its arguments (`ran`). `None`: skipped, without FFmpeg
    /// or its MPEG-4 encoder.
    #[cfg(unix)]
    fn ffmpeg_folder(what: &str) -> Option<(std::path::PathBuf, super::Store, crate::ffmpeg::Probe)> {
        use std::os::unix::fs::PermissionsExt;
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4"]) {
            crate::test_skip::skip(&why);
            return None;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let script = dir.join("ffmpeg");
        std::fs::write(&script, format!("#!/bin/sh\ncase \"$*\" in *-progress*) printf '%s\\n' \"$@\" > '{}';; esac\nexec ffmpeg \"$@\"\n", dir.join("ran").display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let op = super::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let probe = crate::ffmpeg::Probe { program: script, video: vec!["mpeg4"], card: Vec::new(), audio: vec!["aac".into()] };
        Some((dir, op, probe))
    }

    /// A one-second clip with sound made by FFmpeg as `name` in `dir`, `moov` last; with `preview`,
    /// the made-up preview of a dashcam put in as such a camera stores it (`moov/udta/thmb`).
    #[cfg(unix)]
    fn clip(dir: &std::path::Path, name: &str, preview: Option<&[u8]>) {
        let made = std::process::Command::new("ffmpeg").current_dir(dir).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1"]).args(["-c:v", "mpeg4", "-c:a", "aac", name]).status();
        assert!(made.unwrap().success());
        if let Some(jpeg) = preview {
            crate::mp4::tests::put_camera_preview(&dir.join(name), jpeg);
        }
    }

    /// `name` of `dir` converted by `run_ffmpeg` with `v` (and `turn`) into `out/` as `new`, the
    /// preview written by `put`; the arguments FFmpeg ran with last.
    #[cfg(unix)]
    fn converted_with(dir: &std::path::Path, op: &super::Store, probe: &crate::ffmpeg::Probe, (name, new): (&str, &str), (v, turn): (&crate::ffmpeg::Video, Turn), put: crate::audio_job::Put) -> ((CameraPreview, DataTracks), Vec<String>) {
        use crate::ffmpeg_files::{Input, Output};
        let job = Job { video: Some(v.clone()), turn, ..Default::default() };
        let p = Arc::new(Progress::default());
        let preview = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let input = Input::fetch(op, name, (op, "out/"), &p).await.unwrap();
            let mut output = Output::free(op, "out/", new, new, input.aside).await.unwrap();
            let hidden = output.file.to_string_lossy().into_owned();
            let tracks = crate::ffmpeg_tracks::Tracks::read(std::path::Path::new("ffmpeg"), &input.file);
            let kept = run_ffmpeg(probe, v, &job, &input, &output, (&[], &tracks), put).await.unwrap();
            // Closed by `tags_not_written_lose_nothing`, only while the tags are written; whether it
            // was is tried here, by the test's own thread (`as_a_user`), and left as the file `closed`.
            match std::fs::File::create(dir.join("out/tried")) {
                Ok(_) => std::fs::remove_file(dir.join("out/tried")).unwrap(),
                Err(_) => std::fs::write(dir.join("closed"), "").unwrap(),
            }
            std::fs::set_permissions(dir.join("out"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            crate::ffmpeg_files::send(op, std::slice::from_mut(&mut output), &input.phases, Ok::<(), String>(()), |e| e).await.unwrap();
            (kept, hidden, output.file.to_string_lossy().into_owned())
        });
        // The hidden file FFmpeg wrote, told by the name it got once whole.
        let (kept, hidden, file) = preview;
        assert!(hidden.contains(".eyecansee-paste-") && hidden != file, "{hidden}");
        (kept, std::fs::read_to_string(dir.join("ran")).unwrap().lines().map(|a| if a == hidden { file.clone() } else { a.to_string() }).collect())
    }

    /// `converted_with` the preview written as Convert writes it.
    #[cfg(unix)]
    fn converted(dir: &std::path::Path, op: &super::Store, probe: &crate::ffmpeg::Probe, (name, new): (&str, &str), v: &crate::ffmpeg::Video, turn: Turn) -> Vec<String> {
        converted_with(dir, op, probe, (name, new), (v, turn), crate::audio_job::PUT).1
    }

    /// TD1 (16/12): a dashcam's video converted, or copied with the metadata ("Same as the
    /// original"), into MP4 or MOV lost the camera's own preview (`moov/udta/thmb`): the grid
    /// showed a frame of the video in place of the camera's picture. A video without such a
    /// preview is converted as before: the same arguments, `moov` first (`+faststart`).
    #[cfg(unix)]
    #[test]
    fn camera_preview_kept() {
        use crate::ffmpeg::{Quality, Video};
        use crate::mp4::tests::{camera_preview_of, top_boxes};
        let Some((dir, op, probe)) = ffmpeg_folder("preview") else { return };
        // A made-up preview: the start of a JPEG and a few bytes, as the tests of `mp4` use.
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
        clip(&dir, "cam.mp4", Some(&jpeg));
        clip(&dir, "phone.mp4", None);
        let mp4 = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
        let cases = [("cam.mp4", "a.mp4", mp4.clone()), ("cam.mp4", "b.mp4", Video { encoder: "copy", ..mp4.clone() }), ("cam.mp4", "c.mov", Video { container: 3, encoder: "copy", ..mp4.clone() })];
        for (name, new, v) in cases {
            converted(&dir, &op, &probe, (name, new), &v, Turn::default());
            let file = dir.join("out").join(new);
            assert_eq!(camera_preview_of(&file).as_deref(), Some(&jpeg[..]), "{new} ({}): the camera's preview lost", v.encoder);
            assert_eq!(top_boxes(&file).last().map(String::as_str), Some("moov"), "{new}");
        }
        // Without the camera's preview: as before.
        for (new, v) in [("d.mp4", mp4.clone()), ("e.mp4", Video { encoder: "copy", ..mp4.clone() }), ("f.mov", Video { container: 3, encoder: "copy", ..mp4.clone() })] {
            let ran = converted(&dir, &op, &probe, ("phone.mp4", new), &v, Turn::default());
            let (input, file) = (dir.join("phone.mp4"), dir.join("out").join(new));
            let before = crate::ffmpeg::args(&v, Size::Same, false, Turn::default(), false, (&input.to_string_lossy(), &file.to_string_lossy()), &probe.audio, (&[], &crate::ffmpeg_tracks::Tracks::default()));
            assert_eq!(ran, before, "{new}: not as before");
            let boxes = top_boxes(&file);
            assert!(boxes.iter().position(|b| b == "moov") < boxes.iter().position(|b| b == "mdat"), "{new}: {boxes:?}");
            assert_eq!(camera_preview_of(&file), None, "{new}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// TD1, decided on 16/12: with **Keep the metadata** off, or with the video turned or flipped
    /// on the way (the camera's preview would stay upright), the video is converted as before,
    /// without the camera's preview.
    #[cfg(unix)]
    #[test]
    fn camera_preview_left_out_as_before() {
        use crate::mp4::tests::camera_preview_of;
        let Some((dir, op, probe)) = ffmpeg_folder("preview-out") else { return };
        clip(&dir, "cam.mp4", Some(&[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4]));
        let v = crate::ffmpeg::Video { container: 0, encoder: "mpeg4", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        let no_meta = crate::ffmpeg::Video { meta: false, ..v.clone() };
        let turned = Turn::default().then(crate::transform::Op::Cw);
        for (new, v, turn) in [("a.mp4", no_meta, Turn::default()), ("b.mp4", v, turned)] {
            let ((preview, _), ran) = converted_with(&dir, &op, &probe, ("cam.mp4", new), (&v, turn), crate::audio_job::PUT);
            let (input, file) = (dir.join("cam.mp4"), dir.join("out").join(new));
            let before = crate::ffmpeg::args(&v, Size::Same, false, turn, false, (&input.to_string_lossy(), &file.to_string_lossy()), &probe.audio, (&[], &crate::ffmpeg_tracks::Tracks::default()));
            assert_eq!((preview, camera_preview_of(&file)), (CameraPreview::None, None), "{new}");
            assert_eq!(ran, before, "{new}: not as before");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The camera's preview that cannot be written into the new file (a disk that fills up half
    /// way through `moov`): the new file is made again as before, whole and with `moov` first,
    /// and said as saved without the preview (`summary-no-preview`), as Copy without sound does.
    #[cfg(unix)]
    #[test]
    fn camera_preview_not_written_leaves_a_whole_video() {
        use crate::mp4::tests::{camera_preview_of, top_boxes};
        let Some((dir, op, probe)) = ffmpeg_folder("preview-full") else { return };
        clip(&dir, "cam.mp4", Some(&[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4]));
        /// Writes a few bytes over the new file, then stops: a made-up full disk.
        fn full_disk(_: &std::path::Path, copy: &std::path::Path) -> std::io::Result<bool> {
            std::fs::write(copy, b"cut off")?;
            Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "no space left on device"))
        }
        let v = crate::ffmpeg::Video { container: 0, encoder: "mpeg4", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        let ((preview, _), ran) = converted_with(&dir, &op, &probe, ("cam.mp4", "a.mp4"), (&v, Turn::default()), crate::audio_job::Put { preview: full_disk, ..crate::audio_job::PUT });
        let (input, file) = (dir.join("cam.mp4"), dir.join("out").join("a.mp4"));
        let before = crate::ffmpeg::args(&v, Size::Same, false, Turn::default(), false, (&input.to_string_lossy(), &file.to_string_lossy()), &probe.audio, (&[], &crate::ffmpeg_tracks::Tracks::default()));
        let (boxes, kept) = (top_boxes(&file), camera_preview_of(&file));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(preview, CameraPreview::Lost);
        assert_eq!(ran, before, "made again as before");
        assert!(boxes.iter().position(|b| b == "moov") < boxes.iter().position(|b| b == "mdat"), "{boxes:?}");
        assert_eq!(kept, None);
    }

    /// What `ffmpeg -i` says of `file`, and whether FFmpeg reads all of it without an error.
    #[cfg(unix)]
    fn read_by_ffmpeg(file: &std::path::Path) -> (String, bool) {
        let about = std::process::Command::new("ffmpeg").args(["-hide_banner", "-i"]).arg(file).output().unwrap();
        let whole = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(file).args(["-f", "null", "-"]).output().unwrap();
        (String::from_utf8_lossy(&about.stderr).into_owned(), whole.status.success() && whole.stderr.is_empty())
    }

    /// A clip of `dir` with a camera's data track, `gps.mp4`: its made-up samples, as one chunk.
    #[cfg(unix)]
    fn gps_clip(dir: &std::path::Path) -> Vec<Vec<Vec<u8>>> {
        let samples: [&[u8]; 3] = [b"made-up GPS 1", b"made-up GPS 2", b"made-up GPS 3"];
        clip(dir, "gps.mp4", None);
        crate::mp4_data::tests::put_data_track(&dir.join("gps.mp4"), &samples);
        let want = vec![vec![samples.concat()]];
        assert_eq!(crate::mp4_data::tests::data_of(&dir.join("gps.mp4")), want);
        assert!(read_by_ffmpeg(&dir.join("gps.mp4")).0.contains("Data: "), "FFmpeg does not see the data track");
        want
    }

    /// VTR (Piero, 19/12): a camera's data track (a GoPro's GPS, made up here) went missing from a
    /// video converted or copied ("Same as the original"). Into MP4 and MOV it goes now, also
    /// with the video turned, with the same samples, `moov` last, and FFmpeg reads the whole new
    /// file; into MKV it cannot, and the summary will name the video (`NotHeld`).
    #[cfg(unix)]
    #[test]
    fn camera_data_tracks_kept() {
        use crate::ffmpeg::{Quality, Video};
        use crate::mp4::tests::top_boxes;
        let Some((dir, op, probe)) = ffmpeg_folder("data") else { return };
        let want = gps_clip(&dir);
        let mp4 = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
        let turned = Turn::default().then(crate::transform::Op::Cw);
        let cases = [
            ("a.mp4", mp4.clone(), Turn::default()),
            ("b.mp4", Video { encoder: "copy", ..mp4.clone() }, Turn::default()),
            ("c.mov", Video { container: 3, encoder: "copy", ..mp4.clone() }, Turn::default()),
            ("d.mp4", mp4.clone(), turned),
        ];
        for (new, v, turn) in cases {
            let ((_, data), _) = converted_with(&dir, &op, &probe, ("gps.mp4", new), (&v, turn), crate::audio_job::PUT);
            let file = dir.join("out").join(new);
            assert_eq!(data, DataTracks::Copied, "{new}");
            assert_eq!(crate::mp4_data::tests::data_of(&file), want, "{new}: the data track");
            assert_eq!(top_boxes(&file).last().map(String::as_str), Some("moov"), "{new}");
            let (about, whole) = read_by_ffmpeg(&file);
            assert!(whole && about.contains("Data: ") && about.contains("Audio: "), "{new}: {about}");
        }
        let mkv = Video { container: 1, ..mp4 };
        let ((_, data), _) = converted_with(&dir, &op, &probe, ("gps.mp4", "e.mkv"), (&mkv, Turn::default()), crate::audio_job::PUT);
        let (about, whole) = read_by_ffmpeg(&dir.join("out").join("e.mkv"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(data, DataTracks::NotHeld);
        assert!(whole && !about.contains("Data: "), "{about}");
    }

    /// SUBDEF (#442): the subtitles a video has turned off came out turned on in MP4 and MOV, and a
    /// player showed them by itself. They stay off, also with the camera's preview and data tracks
    /// written after FFmpeg, and with the video turned; one that is on stays on.
    #[cfg(unix)]
    #[test]
    fn subtitles_off_stay_off() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("subtitles-off") else { return };
        std::fs::write(dir.join("fake.srt"), "1\n00:00:00,000 --> 00:00:00,800\nMade-up line\n").unwrap();
        clip(&dir, "plain.mp4", None);
        let original = |name: &str, first: &str, second: &str| {
            let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-i", "plain.mp4", "-i", "fake.srt", "-i", "fake.srt", "-map", "0", "-map", "1", "-map", "2", "-c", "copy", "-c:s", "srt", "-default_mode", "passthrough", "-disposition:s:0", first, "-disposition:s:1", second, name]).status();
            assert!(made.unwrap().success());
        };
        original("off.mkv", "0", "0");
        original("second.mkv", "0", "default");
        // On or off, each subtitle track of a new file.
        let on = |new: &str| -> Vec<bool> { read_by_ffmpeg(&dir.join("out").join(new)).0.lines().filter(|l| l.contains(": Subtitle: ")).map(|l| l.contains("(default)")).collect() };
        let mp4 = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
        let (copy, mov) = (Video { encoder: "copy", ..mp4.clone() }, Video { container: 3, ..mp4.clone() });
        let mut wrong = Vec::new();
        let mut check = |name: &str, new: &str, v: &Video, turn: Turn, want: [bool; 2]| {
            let (kept, _) = converted_with(&dir, &op, &probe, (name, new), (v, turn), crate::audio_job::PUT);
            let (got, whole) = (on(new), read_by_ffmpeg(&dir.join("out").join(new)).1);
            if got != want || !whole {
                wrong.push(format!("{name} into {new}: on {got:?}, not {want:?}; whole {whole}"));
            }
            kept
        };
        for (name, want) in [("off.mkv", [false, false]), ("second.mkv", [false, true])] {
            for (new, v) in [("a.mp4", &mp4), ("b.mp4", &copy), ("c.mov", &mov)] {
                check(name, &format!("{name}-{new}"), v, Turn::default(), want);
            }
        }
        // An MP4 with its subtitles off, the preview of a dashcam and a GPS track, all made up.
        let camera = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-i", "off.mkv", "-map", "0", "-c", "copy", "-c:s", "mov_text", "cam.mp4"]).status();
        assert!(camera.unwrap().success());
        crate::ffmpeg_tracks::keep_off("mp4", &crate::ffmpeg_tracks::Tracks::read(std::path::Path::new("ffmpeg"), &dir.join("off.mkv")), &dir.join("cam.mp4"));
        crate::mp4::tests::put_camera_preview(&dir.join("cam.mp4"), &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4]);
        crate::mp4_data::tests::put_data_track(&dir.join("cam.mp4"), &[b"made-up gps"]);
        let kept = check("cam.mp4", "d.mp4", &copy, Turn::default(), [false, false]);
        let turned = check("cam.mp4", "e.mp4", &mp4, Turn::default().then(crate::transform::Op::Cw), [false, false]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert_eq!((kept, turned), ((CameraPreview::Copied, DataTracks::Copied), (CameraPreview::None, DataTracks::Copied)));
    }

    /// VTR, way A (Piero, 19/12): the data tracks of the other cameras exiftool reads went missing
    /// from the new MP4 without a word, and MKV did not name them; here a Rove or Chigee
    /// dashcam's (`ssmd`) and a Canon's (`CTMD`), with made-up samples. Into MP4 they go as a
    /// GoPro's do; into MKV they cannot, and the summary names the video (`NotHeld`).
    #[cfg(unix)]
    #[test]
    fn other_camera_data_tracks_kept() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("data-other") else { return };
        let samples: [&[u8]; 2] = [b"made-up camera data 1", b"made-up camera data 2"];
        let mp4 = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
        let mkv = Video { container: 1, ..mp4.clone() };
        let mut seen = Vec::new();
        for entry in [b"ssmd", b"CTMD"] {
            let kind = String::from_utf8_lossy(entry).into_owned();
            let name = format!("{kind}.mp4");
            clip(&dir, &name, None);
            crate::mp4_data::tests::put_meta_track(&dir.join(&name), &samples, entry);
            let (new_mp4, new_mkv) = (format!("{kind}-new.mp4"), format!("{kind}-new.mkv"));
            let ((_, in_mp4), _) = converted_with(&dir, &op, &probe, (&name, &new_mp4), (&mp4, Turn::default()), crate::audio_job::PUT);
            let ((_, in_mkv), _) = converted_with(&dir, &op, &probe, (&name, &new_mkv), (&mkv, Turn::default()), crate::audio_job::PUT);
            let (out_mp4, out_mkv) = (dir.join("out").join(&new_mp4), dir.join("out").join(&new_mkv));
            seen.push((kind, in_mp4, crate::mp4_data::tests::data_of(&out_mp4), read_by_ffmpeg(&out_mp4), in_mkv, read_by_ffmpeg(&out_mkv)));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        for (kind, in_mp4, data, (about, whole), in_mkv, (mkv_about, mkv_whole)) in seen {
            assert_eq!(in_mp4, DataTracks::Copied, "{kind} into MP4");
            assert_eq!(data, vec![vec![samples.concat()]], "{kind}: the data track in the new MP4");
            assert!(whole && about.contains("Data: "), "{kind}: {about}");
            assert_eq!(in_mkv, DataTracks::NotHeld, "{kind} into MKV: the summary would not name it");
            assert!(mkv_whole && !mkv_about.contains("Data: "), "{kind}: {mkv_about}");
        }
    }

    /// VTR, decided by Piero on 19/12: with **Keep the metadata** off the data tracks, which carry
    /// the place, stay out of the new file, in every format, and the summary says nothing.
    #[cfg(unix)]
    #[test]
    fn camera_data_tracks_left_out_without_the_metadata() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("data-off") else { return };
        gps_clip(&dir);
        let off = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: false };
        let cases = [("a.mp4", off.clone()), ("b.mp4", Video { encoder: "copy", ..off.clone() }), ("c.mov", Video { container: 3, encoder: "copy", ..off.clone() }), ("d.mkv", Video { container: 1, ..off })];
        for (new, v) in cases {
            let ((_, data), _) = converted_with(&dir, &op, &probe, ("gps.mp4", new), (&v, Turn::default()), crate::audio_job::PUT);
            let file = dir.join("out").join(new);
            let (about, whole) = read_by_ffmpeg(&file);
            assert_eq!(data, DataTracks::Nothing, "{new}: the summary would name it");
            assert!(whole && !about.contains("Data: "), "{new}: a data track in the new file\n{about}");
            assert!(crate::mp4_data::tests::data_of(&file).is_empty(), "{new}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// VTR: the data tracks that cannot be written into the new file (a disk that fills up): the
    /// file is left whole without them, as FFmpeg made it or made again as before, and said as
    /// `NotWritten` (the summary names it).
    #[cfg(unix)]
    #[test]
    fn camera_data_tracks_not_written_leave_a_whole_video() {
        let Some((dir, op, probe)) = ffmpeg_folder("data-full") else { return };
        gps_clip(&dir);
        /// Writes a few bytes over the new file, then stops: a made-up full disk.
        fn cut_off(_: &std::path::Path, copy: &std::path::Path, _: &AtomicBool) -> std::io::Result<DataTracks> {
            std::fs::write(copy, b"cut off")?;
            Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "no space left on device"))
        }
        let v = crate::ffmpeg::Video { container: 0, encoder: "mpeg4", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        for (new, data) in [("a.mp4", crate::mp4_data::tests::full_disk as crate::audio_job::PutData), ("b.mp4", cut_off)] {
            let ((_, kept), _) = converted_with(&dir, &op, &probe, ("gps.mp4", new), (&v, Turn::default()), crate::audio_job::Put { data, ..crate::audio_job::PUT });
            let file = dir.join("out").join(new);
            let (about, whole) = read_by_ffmpeg(&file);
            assert_eq!(kept, DataTracks::NotWritten, "{new}");
            assert!(whole && about.contains("Video: ") && !about.contains("Data: "), "{new}: {about}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit V.1 of the 0.80.0: Cancel while the data tracks are copied into the new file ends the
    /// work there: FFmpeg does not make the file again without them, and no file is left.
    #[cfg(unix)]
    #[test]
    fn cancel_while_the_data_tracks_are_copied() {
        use crate::ffmpeg_files::{Input, Output, send};
        let Some((dir, op, probe)) = ffmpeg_folder("data-cancel") else { return };
        gps_clip(&dir);
        let v = crate::ffmpeg::Video { container: 0, encoder: "mpeg4", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        let job = Job { video: Some(v.clone()), ..Default::default() };
        let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let input = Input::fetch(&op, "gps.mp4", (&op, "out/"), &Arc::new(Progress::default())).await.unwrap();
            let mut output = Output::free(&op, "out/", "a.mp4", "a.mp4", input.aside).await.unwrap();
            let put = crate::audio_job::Put { data: crate::mp4_data::tests::cancelled, ..crate::audio_job::PUT };
            let r = run_ffmpeg(&probe, &v, &job, &input, &output, (&[], &Default::default()), put).await;
            send(&op, std::slice::from_mut(&mut output), &input.phases, r.map(|_| ()), |e| e).await
        });
        let left = std::fs::read_dir(dir.join("out")).unwrap().count() > 0;
        std::fs::remove_dir_all(&dir).unwrap();
        // The copy's own error: that of an FFmpeg run again and stopped would be "cancelled".
        assert_eq!(r, Err(std::io::Error::from(std::io::ErrorKind::Interrupted).to_string()));
        assert!(!left, "the new file left");
    }

    /// The reviewer, 19/12 (VTR): the `meta` tracks of a phone (the timed metadata of an iPhone
    /// or an Android, `mebx`) are not a camera's data. Such a video is converted as before VTR:
    /// the same arguments (`moov` first, `+faststart`), nothing in the summary, in MP4, copied
    /// and in MKV; and Copy without audio leaves it to FFmpeg, as before.
    #[cfg(unix)]
    #[test]
    fn phone_meta_tracks_as_before() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("phone-meta") else { return };
        clip(&dir, "phone.mp4", None);
        // Made-up samples of a phone's timed metadata.
        crate::mp4_data::tests::put_meta_track(&dir.join("phone.mp4"), &[b"made-up phone meta 1", b"made-up phone meta 2"], b"mebx");
        let mp4 = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
        for (new, v) in [("a.mp4", mp4.clone()), ("b.mp4", Video { encoder: "copy", ..mp4.clone() }), ("c.mkv", Video { container: 1, ..mp4 })] {
            let ((_, data), ran) = converted_with(&dir, &op, &probe, ("phone.mp4", new), (&v, Turn::default()), crate::audio_job::PUT);
            let (input, file) = (dir.join("phone.mp4"), dir.join("out").join(new));
            let before = crate::ffmpeg::args(&v, Size::Same, false, Turn::default(), false, (&input.to_string_lossy(), &file.to_string_lossy()), &probe.audio, (&[], &crate::ffmpeg_tracks::Tracks::default()));
            assert_eq!(data, DataTracks::Nothing, "{new}: the summary would name it");
            assert_eq!(ran, before, "{new}: not as before");
        }
        let camera = crate::mp4_data::has_data_tracks(&dir.join("phone.mp4"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!camera, "Copy without audio would take it for a camera's data");
    }

    /// #457: a phone's video converted, or copied with the metadata, had its title where Windows'
    /// File Explorer does not look. Now the classic tags are there, with the phone's own keys and
    /// the tags added on the way; with Keep the metadata off, neither. All made up.
    #[cfg(unix)]
    #[test]
    fn classic_tags_and_the_phones() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("tags") else { return };
        clip(&dir, "plain.mp4", None);
        let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-i", "plain.mp4", "-c", "copy", "-metadata", "title=Made-up title", "-metadata", "com.android.version=99", "-movflags", "+use_metadata_tags", "phone.mp4"]).status();
        assert!(made.unwrap().success());
        let mp4 = Video { container: 0, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
        let cases = [("a.mp4", mp4.clone(), true), ("b.mov", Video { container: 3, encoder: "copy", ..mp4.clone() }, true), ("c.mp4", Video { meta: false, ..mp4 }, false)];
        let mut got = Vec::new();
        for (new, v, _) in &cases {
            converted(&dir, &op, &probe, ("phone.mp4", new), v, Turn::default());
            let (about, whole) = read_by_ffmpeg(&dir.join("out").join(new));
            let bytes = std::fs::read(dir.join("out").join(new)).unwrap();
            // The title in the box File Explorer reads: `©nam`, then its `data` box.
            let classic = bytes.windows(8).enumerate().any(|(i, w)| w[..4] == *b"\xA9nam" && bytes[i + 8..].starts_with(b"data"));
            got.push((*new, classic, about.contains("com.android.version: 99"), whole));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, cases.map(|(new, _, kept)| (new, kept, kept, true)));
    }

    /// R21.1 (D508): a picture written as a text among the tags of a video does not go into one whose
    /// frames are encoded again, whatever its container, nor for a moment into an MP4 (FFmpeg is told
    /// not to write it); the other tags do, and all of them where the streams are copied. All made up.
    #[cfg(unix)]
    #[test]
    fn r21_1_a_picture_among_the_tags_goes_into_no_converted_video() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("picture-tag") else { return };
        clip(&dir, "plain.mp4", None);
        let picture = format!("com.example.text={}", "QUJD".repeat(400));
        let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-i", "plain.mp4", "-c", "copy", "-metadata", "title=Made-up title", "-metadata", &picture, "-movflags", "+use_metadata_tags", "phone.mp4"]).status();
        assert!(made.unwrap().success());
        let video = |container, encoder| Video { container, encoder, quality: Quality::Medium, audio: true, meta: true };
        let cases = [("a.mkv", video(1, "mpeg4"), false), ("b.mp4", video(0, "mpeg4"), false), ("c.mkv", video(1, "copy"), true)];
        let mut got = Vec::new();
        for (new, v, _) in &cases {
            let ran = converted(&dir, &op, &probe, ("phone.mp4", new), v, Turn::default());
            let (about, whole) = read_by_ffmpeg(&dir.join("out").join(new));
            let told = ran.windows(2).any(|a| a == ["-map_metadata", "1"]);
            got.push((*new, about.contains("QUJDQUJD"), !told, about.contains("Made-up title"), whole));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, cases.map(|(new, _, kept)| (new, kept, kept, true, true)));
    }

    /// ETIUGU: nor does one whose tag has a "=" in its name, or that is a tag of a track or of a chapter: into
    /// no container. The other tags stay, each in its place, those with a "=", a line of their own or
    /// other marks too; a video without such a picture is converted as before. All made up.
    #[cfg(unix)]
    #[test]
    fn a_picture_in_any_tag_goes_into_no_converted_video() {
        use crate::ffmpeg::{Quality, Video};
        let Some((dir, op, probe)) = ffmpeg_folder("picture-any-tag") else { return };
        clip(&dir, "plain.mkv", None);
        let data = format!("MADEUP{}", "QUJD".repeat(400));
        let tags = |data: &str| {
            format!(
                ";FFMETADATA1\ntitle=Made-up title\nodd\\=name={data}\nkept\\=name=short\\=one\\; \\#2\\\nsecond line\n\
                 [STREAM]\ntitle=Made-up picture\nodd\\=video={data}\n[STREAM]\nlanguage=ita\ntitle=Made-up sound\nsound={data}\n\
                 [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=500\ntitle=Made-up part\nodd\\=part={data}\n"
            )
        };
        for (name, data) in [("tagged.mkv", data.as_str()), ("small.mkv", "short")] {
            std::fs::write(dir.join("tags.txt"), tags(data)).unwrap();
            let maps = ["-map", "0", "-map_metadata", "1", "-map_metadata:s:0", "1:s:0", "-map_metadata:s:1", "1:s:1", "-map_chapters", "1"];
            let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-i", "plain.mkv", "-f", "ffmetadata", "-i", "tags.txt"]).args(maps).args(["-c", "copy", name]).status();
            assert!(made.unwrap().success());
        }
        let about = |file: &str| read_by_ffmpeg(&dir.join(file));
        // FFmpeg cuts a long line short.
        assert_eq!(about("tagged.mkv").0.matches("MADEUPQUJD").count(), 4, "the picture is not in each place");
        let video = |container, encoder| Video { container, encoder, quality: Quality::Medium, audio: true, meta: true };
        let cases = [("tagged.mkv", "a.mkv", video(1, "mpeg4")), ("tagged.mkv", "b.avi", video(4, "mpeg4")), ("tagged.mkv", "c.mp4", video(0, "mpeg4")), ("tagged.mkv", "d.mkv", video(1, "copy")), ("small.mkv", "e.mkv", video(1, "mpeg4"))];
        let mut got = Vec::new();
        for (name, new, v) in &cases {
            assert_eq!(crate::ffmpeg::CONTAINERS[v.container].ext, new.rsplit_once('.').unwrap().1);
            let ran = converted(&dir, &op, &probe, (name, new), v, Turn::default());
            let (about, whole) = about(&format!("out/{new}"));
            let places = ["Made-up title", "short=one; #2", "second line", "Made-up picture", "(ita)", "Made-up sound", "Made-up part", "end 0.500000"];
            let kept = places.iter().filter(|p| about.contains(*p)).count();
            got.push((*new, about.contains("MADEUPQUJD"), kept, ran.iter().any(|a| a == "ffmetadata"), whole));
        }
        let left: Vec<_> = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).filter(|n| n.starts_with(&format!("{}-in-{}-", crate::test_copy::NAME, std::process::id())) && n.ends_with(".ffmeta")).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        // An AVI and an MP4 have no place for some of them.
        let places = |new| got.iter().find(|g| g.0 == new).unwrap().2;
        assert_eq!(got, [("a.mkv", false, 8, true, true), ("b.avi", false, places("b.avi"), true, true), ("c.mp4", false, places("c.mp4"), true, true), ("d.mkv", true, 8, false, true), ("e.mkv", false, 8, false, true)]);
        assert!(places("b.avi") > 0 && places("c.mp4") > 2, "{got:?}");
        assert!(left.is_empty(), "{left:?}");
    }

    /// #457 (Piero's rule: the original's metadata always go into the new file): when the classic tags
    /// cannot be written, here because no file can be made in the folder any more, the video is saved
    /// as FFmpeg made it, with the phone's keys, the place, the date, the title and the rotation, as
    /// before them. The first way FFmpeg wrote the classic tags alone, and lost the keys. All made up.
    #[cfg(unix)]
    #[test]
    fn tags_not_written_lose_nothing() {
        crate::test_skip::as_a_user();
        use crate::ffmpeg::{Quality, Video};
        use std::os::unix::fs::PermissionsExt;
        let Some((dir, op, mut probe)) = ffmpeg_folder("tags-closed") else { return };
        clip(&dir, "plain.mp4", None);
        let tags = ["title=Made-up title", "com.android.version=99", "com.apple.quicktime.make=FakeMake", "location=+01.2345+002.3456/", "creation_time=2001-02-03T04:05:06Z"];
        let mut make = std::process::Command::new("ffmpeg");
        make.current_dir(&dir).args(["-v", "error", "-i", "plain.mp4", "-c", "copy"]);
        assert!(make.args(tags.iter().flat_map(|t| ["-metadata", t])).args(["-movflags", "+use_metadata_tags", "phone.mp4"]).status().unwrap().success());
        // Turned by our own code: the FFmpeg of the CI, 4.4, has no `-display_rotation`.
        let mut phone = std::fs::OpenOptions::new().read(true).write(true).open(dir.join("phone.mp4")).unwrap();
        assert!(crate::mp4::turn_file(&mut phone, 1).unwrap());
        // FFmpeg, then the folder closed to new files.
        let closing = dir.join("closing");
        std::fs::write(&closing, format!("#!/bin/sh\nffmpeg \"$@\"\nr=$?\nchmod 555 '{}'\nexit $r\n", dir.join("out").display())).unwrap();
        std::fs::set_permissions(&closing, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("ran"), "").unwrap();
        probe.program = closing;
        let mut got = Vec::new();
        for (new, container) in [("a.mp4", 0), ("b.mov", 3)] {
            let v = Video { container, encoder: "copy", quality: Quality::Medium, audio: true, meta: true };
            converted(&dir, &op, &probe, ("phone.mp4", new), &v, Turn::default());
            let closed = std::fs::remove_file(dir.join("closed")).is_ok();
            let file = dir.join("out").join(new);
            let (about, whole) = read_by_ffmpeg(&file);
            let classic = std::fs::read(&file).unwrap().windows(4).any(|w| w == b"\xA9nam");
            let lost: Vec<&str> = ["Made-up title", "com.android.version: 99", "FakeMake", "+01.234", "2001-02-03T04:05:06", "rotation of -90"].into_iter().filter(|t| !about.contains(t)).collect();
            got.push((new, closed, whole, classic, lost));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, [("a.mp4", true, true, false, Vec::new()), ("b.mov", true, true, false, Vec::new())]);
    }

    /// Every file of `EYECANSEE_META_IN` converted to JPEG, PNG, WebP, TIFF and AVIF into
    /// `EYECANSEE_META_OUT`, as Convert and resize writes them, to compare the metadata with exiftool:
    /// `EYECANSEE_META_IN=<dir> EYECANSEE_META_OUT=<dir> cargo test --release meta_files_live -- --ignored --nocapture`
    /// (`EYECANSEE_META_FORMATS=jpg,tif` for only some of them). A RAW photo's sidecar is read as
    /// the app reads it (#24).
    #[test]
    #[ignore = "files of your own and exiftool: EYECANSEE_META_IN, EYECANSEE_META_OUT"]
    fn meta_files_live() {
        let (src, out) = (std::env::var("EYECANSEE_META_IN").unwrap(), std::env::var("EYECANSEE_META_OUT").unwrap());
        for entry in std::fs::read_dir(src).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let bytes = std::fs::read(entry.path()).unwrap();
            let only = std::env::var("EYECANSEE_META_FORMATS").unwrap_or_default();
            for format in [super::Format::Jpeg, super::Format::Png, super::Format::Webp, super::Format::Tiff, super::Format::Avif] {
                if !only.is_empty() && !only.split(',').any(|e| e == format.ext()) {
                    continue;
                }
                let path = entry.path().to_string_lossy().to_string();
                let sidecar = crate::sidecar::names(&path).into_iter().find_map(|p| std::fs::read(&p).ok().filter(|x| crate::sidecar::belongs(&path, &p, crate::sidecar::sidecar_for(x).as_deref(), false)));
                match super::convert_with(&bytes, &name, &super::Job { format: Some(format), ..Default::default() }, &|_| None, sidecar.as_deref()) {
                    // The original's extension kept in the name: a.miff and a.psb do not overwrite each other.
                    Ok((new, data, _)) => std::fs::write(format!("{out}/{name}.{}", new.rsplit_once('.').unwrap().1), data).unwrap(),
                    Err(e) => println!("{name} -> {format:?}: {e:?}"),
                }
            }
        }
    }

    // For the tests with FFmpeg, not made for Windows.
    #[cfg(unix)]
    use super::videos::{CameraPreview, run_ffmpeg};
    use super::*;
    #[cfg(unix)]
    use crate::mp4_data::DataTracks;

    /// A PSD turned in its own format without ImageMagick to write it (#389): said as missing, not
    /// as a picture that would lose what it holds.
    #[test]
    fn psd_turned_without_magick_says_missing() {
        let m = crate::decode::MAGICK_MISSING;
        assert_eq!(inside_or_missing("a.psd", m), crate::fault::not_opened("a.psd", m));
        assert_eq!(inside_or_missing("b.png", "animated"), (SKIP_INSIDE, "b.png".to_string()));
    }

    #[test]
    fn sizes() {
        assert_eq!(target(4000, 3000, Size::Same, false), (4000, 3000));
        assert_eq!(target(4000, 3000, Size::Percent(50), false), (2000, 1500));
        assert_eq!(target(4000, 3000, Size::Percent(200), false), (4000, 3000));
        assert_eq!(target(4000, 3000, Size::Percent(200), true), (8000, 6000));
        // Inside the box, the proportions kept: here the height decides.
        assert_eq!(target(4000, 3000, Size::Fit(1920, 1080), false), (1440, 1080));
        assert_eq!(target(3000, 4000, Size::Fit(1920, 1920), false), (1440, 1920));
        assert_eq!(target(800, 600, Size::Fit(1920, 1080), false), (800, 600));
        assert_eq!(target(800, 600, Size::Fit(1920, 1080), true), (1440, 1080));
        assert_eq!(target(5000, 10, Size::Percent(1), false), (50, 1));
        assert!(Job { format: None, ..Default::default() }.does_nothing());
        assert_eq!(with_ext("a.b.jpeg", Format::Png), "a.b.png");
        assert_eq!(with_ext("noext", Format::Webp), "noext.webp");
    }

    /// The sizes of Resize on a landscape and a portrait photo, smaller ones left as they are.
    #[test]
    fn sizes_of_each_kind() {
        for (w, h, size, out) in [
            (4000, 3000, Size::Long(1920), (1920, 1440)),
            (3000, 4000, Size::Long(1920), (1440, 1920)),
            (4000, 3000, Size::Short(1080), (1440, 1080)),
            (3000, 4000, Size::Short(1080), (1080, 1440)),
            (4000, 3000, Size::Width(1000), (1000, 750)),
            (3000, 4000, Size::Height(600), (450, 600)),
            (800, 600, Size::Long(1920), (800, 600)),
            (4000, 3000, Size::Stretch(500, 500), (500, 500)),
            // Not enlarged: each side at most the original's.
            (400, 300, Size::Stretch(500, 200), (400, 200)),
            (4000, 3000, Size::Crop(1920, 1920), (1920, 1920)),
            (3000, 4000, Size::Crop(1920, 1080), (1920, 1080)),
            (800, 600, Size::Crop(1920, 1080), (800, 600)),
            (3000, 500, Size::Crop(1920, 1080), (1920, 500)),
        ] {
            assert_eq!(target(w, h, size, false), out, "{w}x{h} {size:?}");
        }
        assert_eq!(target(800, 600, Size::Long(1920), true), (1920, 1440));
        assert_eq!(target(400, 300, Size::Stretch(500, 200), true), (500, 200));
        assert_eq!(target(800, 600, Size::Crop(1920, 1080), true), (1920, 1080));
        // The middle kept, cut on the side that is too long for the box.
        assert_eq!(crop(4000, 3000, Size::Crop(1920, 1920), false), Some((500, 0, 3000, 3000)));
        assert_eq!(crop(3000, 4000, Size::Crop(1920, 1080), false), Some((0, 1156, 3000, 1688)));
        assert_eq!(crop(3000, 500, Size::Crop(1920, 1080), false), Some((540, 0, 1920, 500)));
        assert_eq!(crop(800, 600, Size::Crop(1920, 1080), true), Some((0, 75, 800, 450)));
        assert_eq!(crop(800, 600, Size::Crop(1920, 1080), false), None);
        assert_eq!(crop(4000, 3000, Size::Fit(100, 100), false), None);
        // The names of the copies.
        assert_eq!(tagged("photo.jpg", &Size::Long(1920).tag()), "photo (1920 px).jpg");
        assert_eq!(tagged("a.b.png", &Size::Percent(50).tag()), "a.b (50%).png");
        assert_eq!(tagged("noext", &Size::Crop(800, 600).tag()), "noext (800x600)");
        assert_eq!(tagged(".hidden", " (1 px)"), ".hidden (1 px)");
        assert!(Size::KINDS.iter().all(|k| k.same_kind(*k) && k.for_videos() == matches!(k, Size::Same | Size::Percent(_) | Size::Fit(..))));
    }

    /// A destination whose names cannot be read stops the work: with no names every name would
    /// look free, and the file that is there would be written over. A folder that lets files in
    /// but does not let itself be listed (as a write-only folder of a server).
    #[cfg(unix)]
    #[test]
    fn a_destination_that_cannot_be_listed_stops_the_work() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-unlisted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])));
        std::fs::write(dir.join("a.png"), file(&img, image::ImageFormat::Png)).unwrap();
        std::fs::write(dir.join("out/a.png"), b"the one that is there").unwrap();
        std::fs::set_permissions(dir.join("out"), std::fs::Permissions::from_mode(0o300)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let p = Arc::new(Progress::default());
        let to = Dest { op: op.clone(), dir: "out/".into(), create: false, home: false };
        let job = Job { format: None, ..Default::default() };
        tokio::runtime::Runtime::new().unwrap().block_on(run(&op, vec!["a.png".into()], to, job, p.clone()));
        std::fs::set_permissions(dir.join("out"), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(p.finished.load(Ordering::Relaxed));
        assert_eq!(p.failed.lock().unwrap().len(), 1);
        assert!(p.saved.lock().unwrap().is_empty());
        assert_eq!(std::fs::read(dir.join("out/a.png")).unwrap(), b"the one that is there");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Converted next to the originals (audit 3.18): a camera's \"DSC_0001.JPG\" saved as JPEG is
    /// named \"DSC_0001.jpg\", the same name on Windows, on FAT and on phones: it gets \" (2)\" and
    /// the original stays as it was. Two pictures that become one name (\"b.png\" and \"b.bmp\" in
    /// JPEG) are both saved, the second with \" (2)\".
    #[test]
    fn names_alike_never_over_a_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-alike-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])));
        let jpeg = file(&img, image::ImageFormat::Jpeg);
        std::fs::write(dir.join("DSC_0001.JPG"), &jpeg).unwrap();
        std::fs::write(dir.join("b.png"), file(&img, image::ImageFormat::Png)).unwrap();
        std::fs::write(dir.join("b.bmp"), file(&img, image::ImageFormat::Bmp)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let p = Arc::new(Progress::default());
        let to = Dest { op: op.clone(), dir: String::new(), create: false, home: false };
        let job = Job { format: Some(Format::Jpeg), ..Default::default() };
        tokio::runtime::Runtime::new().unwrap().block_on(run(&op, vec!["DSC_0001.JPG".into(), "b.png".into(), "b.bmp".into()], to, job, p.clone()));
        assert!(p.failed.lock().unwrap().is_empty(), "{:?}", p.failed.lock().unwrap());
        assert_eq!(*p.saved.lock().unwrap(), ["DSC_0001 (2).jpg", "b.jpg", "b (2).jpg"]);
        assert_eq!(std::fs::read(dir.join("DSC_0001.JPG")).unwrap(), jpeg, "the original untouched");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A picture of a server named \"Beach 12:30.jpg\" converted into a folder of Windows: the new
    /// name keeps the \":\", which Windows takes as a hidden stream of an empty file \"Beach 12\"
    /// (audit 2.4, DS6). It is left out, said with its name, nothing written; elsewhere it is saved.
    /// Not on Windows, where the original itself cannot be made with that name.
    #[cfg(unix)]
    #[test]
    fn a_name_windows_cannot_hold_is_left_out() {
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-windows-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])));
        std::fs::write(dir.join("Beach 12:30.jpg"), file(&img, image::ImageFormat::Jpeg)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        for windows in [true, false] {
            let p = Arc::new(Progress::default());
            p.to_windows.store(windows, Ordering::Relaxed);
            let to = Dest { op: op.clone(), dir: "out/".into(), create: false, home: false };
            let job = Job { format: Some(Format::Png), ..Default::default() };
            rt.block_on(run(&op, vec!["Beach 12:30.jpg".into()], to, job, p.clone()));
            let written: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().flatten().map(|e| e.file_name()).collect();
            if windows {
                assert!(p.saved.lock().unwrap().is_empty() && written.is_empty(), "{written:?}");
                assert_eq!(*p.failed.lock().unwrap(), [(crate::fault::NAME_NOT_HERE, "Beach 12:30.png".to_string())]);
            } else {
                assert_eq!(*p.saved.lock().unwrap(), ["out/Beach 12:30.png"]);
                assert!(p.failed.lock().unwrap().is_empty());
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The names of the files of a video or an audio file keep the \":\" of the original's (audit
    /// 2.4): Windows cannot hold them, so they are asked before the work (`Progress::fits`).
    #[test]
    fn video_and_audio_names_keep_the_colon() {
        let sound = crate::audio_convert::Sound { format: 0, quality: crate::ffmpeg::Quality::Medium };
        let names = [
            ext("Beach 12:30.mov", "mp4"),
            crate::audio_convert::new_name("Beach 12:30.wav", sound),
            crate::audio_job::new_names(crate::audio_job::AudioJob::Strip, "Beach 12:30.mp4", &["aac".into()], &Default::default()).remove(0),
            crate::audio_job::new_names(crate::audio_job::AudioJob::Extract, "Beach 12:30.mp4", &["aac".into()], &Default::default()).remove(0),
        ];
        for name in names {
            assert!(name.starts_with("Beach 12:30.") && !source::windows_name(&name), "{name}");
        }
    }

    /// Convert and Resize leave out a picture too large for the memory of this computer, told from
    /// the start of its file, over `view_memory::ONCE` (a RAW, of bytes at random, whose estimate
    /// goes by its size: 64 bytes for every 72 of RAM it needs), and go on with the others; Copy
    /// with the metadata, which decodes nothing, copies it.
    #[test]
    fn too_large_left_out() {
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-large-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let size = crate::thumb_memory::ram() / 64;
        assert!(size > crate::view_memory::ONCE, "read from its start");
        // A small file stands for it: on Windows one of that size takes its room on the disk.
        let small = 2 * crate::view_memory::HEAD;
        std::fs::write(dir.join("huge.cr3"), vec![0; small as usize]).unwrap();
        crate::test_folders::EACH_BYTE.set(size.div_ceil(small));
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 9])));
        std::fs::write(dir.join("a.png"), file(&img, image::ImageFormat::Png)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let paths = vec!["huge.cr3".to_string(), "a.png".to_string()];
        let p = Arc::new(Progress::default());
        let to = Dest { op: op.clone(), dir: "out/".into(), create: true, home: false };
        crate::source::BYTES_READ.with(|n| n.set(0));
        rt.block_on(run(&op, paths, to, Job { format: Some(Format::Jpeg), ..Default::default() }, p.clone()));
        assert_eq!(*p.failed.lock().unwrap(), [(SKIP_TOO_LARGE, "huge.cr3".to_string())]);
        assert_eq!(*p.saved.lock().unwrap(), ["out/a.jpg"]);
        let read = crate::source::BYTES_READ.with(std::cell::Cell::get);
        assert!(read < 2 * crate::view_memory::HEAD, "{read} bytes read");
        let copy = Job { format: None, ..Default::default() };
        assert!(copy.does_nothing() && !decodes(&copy));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Copy with the metadata decodes nothing, but reads the file whole: one larger than half the
    /// memory of this computer by itself is left out before it is read (a small file stands for it).
    #[test]
    fn a_copy_larger_than_the_memory_left_out() {
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-large-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let small = 2 * crate::view_memory::HEAD;
        std::fs::write(dir.join("huge.cr3"), vec![0; small as usize]).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let copied = |each: u64| {
            crate::test_folders::EACH_BYTE.set(each);
            crate::source::BYTES_READ.with(|n| n.set(0));
            let p = Arc::new(Progress::default());
            let to = Dest { op: op.clone(), dir: "out/".into(), create: true, home: false };
            rt.block_on(run(&op, vec!["huge.cr3".to_string()], to, Job { format: None, ..Default::default() }, p.clone()));
            let failed = p.failed.lock().unwrap().clone();
            (failed, crate::source::BYTES_READ.with(std::cell::Cell::get))
        };
        let (failed, read) = copied(crate::thumb_memory::ram().div_ceil(small));
        let (whole, _) = copied(1);
        let same = std::fs::read(dir.join("out/huge.cr3")).map(|b| b.len() as u64).ok();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(failed, [(SKIP_TOO_LARGE, "huge.cr3".to_string())]);
        assert!(read <= crate::view_memory::HEAD, "{read} bytes read");
        assert_eq!((whole, same), (vec![], Some(small)));
    }

    /// Convert with only a turn (#177): a JPEG turned without re-encoding is never left out for
    /// the memory, and is looked at only whole; one encoded again, a JPEG converted to another
    /// format, a PNG turned, are when over half the RAM (here none).
    #[test]
    fn only_a_decoding_too_large() {
        let jpeg = |w: usize, h: usize| {
            let rgb = vec![90u8; w * h * 3];
            let mut c = turbojpeg::Compressor::new().unwrap();
            c.set_subsamp(turbojpeg::Subsamp::Sub2x2).unwrap();
            c.compress_to_vec(turbojpeg::Image { pixels: rgb.as_slice(), width: w, pitch: w * 3, height: h, format: turbojpeg::PixelFormat::RGB }).unwrap()
        };
        let turned = Job { format: None, turn: Turn::default().then(crate::transform::Op::Cw), ..Default::default() };
        let converted = Job { format: Some(Format::Png), ..turned.clone() };
        let (fits, not) = (jpeg(32, 32), jpeg(32, 40));
        let len = |b: &[u8]| b.len() as u64;
        assert_eq!(too_large(&turned, (&fits, len(&fits), "a.jpg"), 0), None);
        assert!(too_large(&turned, (&not, len(&not), "a.jpg"), 0).is_some());
        assert_eq!(too_large(&turned, (&not, len(&not) + 1, "a.jpg"), 0), None, "its start only");
        assert!(too_large(&converted, (&fits, len(&fits), "a.jpg"), 0).is_some());
        assert_eq!(too_large(&converted, (&fits, len(&fits), "a.jpg"), 1 << 40), None);
        // Made smaller, a phone photo that stays an Ultra HDR has its gain map decoded too.
        let hdr = crate::ultrahdr::tests::sample(64, 48);
        let smaller = |meta| Job { format: None, size: Size::Long(20), options: Options { meta, ..Default::default() }, ..Default::default() };
        let need = |meta| too_large(&smaller(meta), (&hdr, len(&hdr), "a.jpg"), 0).unwrap();
        assert!(need(Keep::All) > need(Keep::Nothing));
        let png = file(&DynamicImage::new_rgb8(8, 8), image::ImageFormat::Png);
        assert!(too_large(&turned, (&png, len(&png), "a.png"), 0).is_some());
    }

    /// Resize with a preset: copies next to the originals with the size in their names, a name
    /// taken gets " (2)", an image already of that size (or smaller) and a format not written are
    /// left out.
    #[test]
    fn resized_next_to_the_originals() {
        let dir = std::env::temp_dir().join(format!("eyecansee-resize-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(400, 300, |x, y| image::Rgb([x as u8, y as u8, 9])));
        let png = file(&img, image::ImageFormat::Png);
        std::fs::write(dir.join("a.png"), &png).unwrap();
        std::fs::write(dir.join("a (200 px).png"), b"taken").unwrap();
        std::fs::write(dir.join("t.tga"), file(&img, image::ImageFormat::Tga)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let resize = |size: Size| {
            let p = Arc::new(Progress::default());
            let to = Dest { op: op.clone(), dir: String::new(), create: false, home: false };
            let job = Job { format: None, size, tag: size.tag(), ..Default::default() };
            rt.block_on(run(&op, vec!["a.png".into(), "t.tga".into()], to, job, p.clone()));
            let failed = p.failed.lock().unwrap().clone();
            (p.saved.lock().unwrap().clone(), failed)
        };
        let (saved, failed) = resize(Size::Long(200));
        assert_eq!(saved, ["a (200 px) (2).png"]);
        assert_eq!(failed, [(SKIP_FORMAT, "t.tga".to_string())]);
        let back = crate::decode::decode_full(&std::fs::read(dir.join(&saved[0])).unwrap(), "x.png").unwrap();
        assert_eq!((back.width(), back.height()), (200, 150));
        // Larger than the image, or its size: no copy, said by name (#119).
        for size in [Size::Long(1920), Size::Long(400), Size::Fit(400, 400), Size::Stretch(400, 300), Size::Crop(400, 300), Size::Percent(100)] {
            let (saved, failed) = resize(size);
            assert!(saved.is_empty(), "{size:?}: {saved:?}");
            assert_eq!(failed[0], (SKIP_SAME_SIZE, "a.png".to_string()), "{size:?}");
        }
        assert!(!dir.join("a (1920 px).png").exists());
        // Custom… (#119): the size in the name only when the picture was resized; left at its
        // size in another format it keeps its name, and a name taken gets " (2)"; only turned,
        // what was done.
        let custom = |format: Option<Format>, size: Size, turn: Turn| {
            let p = Arc::new(Progress::default());
            let to = Dest { op: op.clone(), dir: String::new(), create: false, home: false };
            let job = Job { format, size, turn, tag: size.tag(), tag_turned: " (rotated)".into(), ..Default::default() };
            rt.block_on(run(&op, vec!["a.png".into()], to, job, p.clone()));
            assert!(p.failed.lock().unwrap().is_empty(), "{size:?}");
            p.saved.lock().unwrap().clone()
        };
        let none = Turn::default();
        assert_eq!(custom(Some(Format::Jpeg), Size::Long(1920), none), ["a.jpg"]);
        assert_eq!(custom(Some(Format::Jpeg), Size::Long(1920), none), ["a (2).jpg"]);
        assert_eq!(custom(Some(Format::Jpeg), Size::Long(200), none), ["a (200 px).jpg"]);
        let cw = none.then(crate::transform::Op::Cw);
        assert_eq!(custom(None, Size::Long(1920), cw), ["a (rotated).png"]);
        assert_eq!(custom(None, Size::Long(200), cw), ["a (200 px) (3).png"]);
        for f in ["a.jpg", "a (2).jpg", "a (200 px).jpg", "a (rotated).png", "a (200 px) (3).png"] {
            std::fs::remove_file(dir.join(f)).unwrap();
        }
        // Copy with the metadata: the file as it is, also in a format not written (TGA).
        let p = Arc::new(Progress::default());
        let job = Job { format: None, ..Default::default() };
        rt.block_on(run(&op, vec!["a.png".into(), "t.tga".into()], Dest { op: op.clone(), dir: String::new(), create: false, home: false }, job, p.clone()));
        assert_eq!(*p.saved.lock().unwrap(), ["a (2).png", "t (2).tga"]);
        assert_eq!(std::fs::read(dir.join("a (2).png")).unwrap(), png);
        assert!(p.failed.lock().unwrap().is_empty());
        // The summary's sizes (#134): a copy as it is weighs what its original does.
        let both = png.len() as u64 + std::fs::metadata(dir.join("t.tga")).unwrap().len();
        assert_eq!(p.sizes(), Some((both, both)));
        // Cropped in the middle: the left column of the copy comes from x = 50.
        let (saved, _) = resize(Size::Crop(100, 100));
        let back = crate::decode::decode_full(&std::fs::read(dir.join(&saved[0])).unwrap(), "x.png").unwrap().to_rgb8();
        assert_eq!((saved[0].as_str(), back.dimensions()), ("a (100x100).png", (100, 100)));
        assert!((48..=56).contains(&back.get_pixel(0, 50)[0]), "{:?}", back.get_pixel(0, 50));
        assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), png, "the original untouched");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn file(img: &DynamicImage, format: image::ImageFormat) -> Vec<u8> {
        let mut v = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut v), format).unwrap();
        v
    }

    #[test]
    fn convert_images() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(400, 300, |x, y| image::Rgb([x as u8, y as u8, 9])));
        let png = file(&img, image::ImageFormat::Png);
        // Another format and a smaller size.
        let job = Job { format: Some(Format::Webp), size: Size::Fit(200, 200), ..Default::default() };
        let (name, data) = convert(&png, "a.png", &job).unwrap();
        assert_eq!(name, "a.webp");
        let back = crate::decode::decode_full(&data, &name).unwrap();
        assert_eq!((back.width(), back.height()), (200, 150));
        // Its own format, half the size: still a PNG with the same name.
        let job = Job { format: None, size: Size::Percent(50), filter: Filter::Nearest, ..Default::default() };
        let (name, data) = convert(&png, "a.png", &job).unwrap();
        assert_eq!(name, "a.png");
        let back = crate::decode::decode_full(&data, &name).unwrap();
        assert_eq!((back.width(), back.height()), (200, 150));
        // Its own format cannot be written: left out, and said why.
        let tga = file(&img, image::ImageFormat::Tga);
        assert_eq!(convert(&tga, "a.tga", &job).unwrap_err(), (SKIP_FORMAT, "a.tga".to_string()));
        // An animation would lose its frames: left out, whatever the format.
        let apng = crate::encode::tests::apng(&png);
        assert_eq!(convert(&apng, "b.png", &Job::default()).unwrap_err(), (SKIP_INSIDE, "b.png".to_string()));
        // A phone JPEG with more after the picture (here: a motion photo video): converted.
        let jpeg = [file(&img, image::ImageFormat::Jpeg).as_slice(), b"\0\0\0\x18ftypmp42"].concat();
        let job = Job { format: None, size: Size::Percent(50), ..Default::default() };
        let (name, data) = convert(&jpeg, "p.jpg", &job).unwrap();
        assert_eq!(name, "p.jpg");
        assert!(crate::save_back::can_turn_in_place(&data, &name));
        // Turned a quarter and fitted: the box applies to the turned image.
        let job = Job { format: Some(Format::Png), size: Size::Fit(150, 1000), filter: Filter::Nearest, turn: Turn::default().then(crate::transform::Op::Cw), ..Default::default() };
        let (_, data) = convert(&png, "a.png", &job).unwrap();
        let back = crate::decode::decode_full(&data, "a.png").unwrap();
        assert_eq!((back.width(), back.height()), (150, 200));
        // The top left corner of the original (0, 0) is now at the top right.
        let corner = back.to_rgb8().get_pixel(149, 0).0;
        assert!(corner[0] <= 2 && corner[1] <= 2, "{corner:?}");
        // Only turned, own format: a JPEG of 16-pixel multiples turned without encoding again.
        let job = Job { format: None, turn: Turn::default().then(crate::transform::Op::Half), ..Default::default() };
        assert!(!job.does_nothing());
        let jpeg = file(&img.crop_imm(0, 0, 320, 240), image::ImageFormat::Jpeg);
        let (_, data) = convert(&jpeg, "q.jpg", &job).unwrap();
        assert_eq!(Some(data), crate::transform::jpeg_lossless(&jpeg, job.turn));
        // Not an image.
        assert_eq!(convert(b"nothing", "c.jpg", &Job::default()).unwrap_err().0, crate::fault::NOT_OPENED);
    }

    /// JPEG chosen in the window: the quality set there wins over the original's; Same as the
    /// original: the original's quality (there is no field for it).
    #[test]
    fn jpeg_quality_chosen_or_kept() {
        let jpeg = crate::encode::jpeg_quality::tests::jpeg(70, crate::encode::Chroma::Half);
        let quality = |data: &[u8]| crate::encode::jpeg_quality::of(data).map(|(q, _)| q);
        let chosen = Job { format: Some(Format::Jpeg), options: Options { format: Format::Jpeg, jpeg_quality: 40, ..Options::default() }, ..Default::default() };
        assert_eq!(quality(&convert(&jpeg, "a.jpg", &chosen).unwrap().1), Some(40));
        let kept = Job { format: None, size: Size::Fit(32, 32), ..Default::default() };
        assert_eq!(quality(&convert(&jpeg, "a.jpg", &kept).unwrap().1), Some(70));
    }

    /// An Ultra HDR photo resized as JPEG, or converted to JPEG, stays Ultra HDR (#65); in PNG, or
    /// without its metadata, it is the picture alone. Cropped, its gain map is cropped too.
    #[test]
    fn ultra_hdr_kept_in_jpeg() {
        let bytes = crate::ultrahdr::tests::sample(64, 32);
        let (_, cropped) = convert(&bytes, "a.jpg", &Job { format: None, size: Size::Crop(16, 16), ..Default::default() }).unwrap();
        let (photo, gain) = crate::ultrahdr::split(&cropped).expect("still Ultra HDR");
        let side = |b: &[u8]| image::load_from_memory(b).map(|i| (i.width(), i.height())).unwrap();
        assert_eq!(side(photo), (16, 16));
        let g = side(gain);
        assert_eq!(g.0, g.1, "the gain map square as the photo: {g:?}");
        let fit = Job { format: None, size: Size::Fit(32, 32), ..Default::default() };
        let jpeg = Job { format: Some(Format::Jpeg), options: Options { format: Format::Jpeg, jpeg_quality: 70, ..Options::default() }, ..Default::default() };
        for job in [fit, jpeg] {
            let (_, data) = convert(&bytes, "a.jpg", &job).unwrap();
            assert!(crate::ultrahdr::is(&data), "{:?}", job.format);
        }
        let (_, png) = convert(&bytes, "a.jpg", &Job { format: Some(Format::Png), ..Default::default() }).unwrap();
        assert!(!crate::ultrahdr::is(&png) && png.starts_with(b"\x89PNG"));
        let bare = Job { format: Some(Format::Jpeg), options: Options { format: Format::Jpeg, meta: Keep::Nothing, ..Options::default() }, ..Default::default() };
        assert!(!crate::ultrahdr::is(&convert(&bytes, "a.jpg", &bare).unwrap().1));
    }

    /// A plain Samsung photo converted to JPEG or resized keeps its trailer (SEF: the time, the
    /// country) with all the metadata, as the viewer's Save does; without the place or without
    /// any metadata it goes with them; another format has no room for it (audit 6/12 E.1).
    #[test]
    fn samsung_trailer_kept_in_jpeg() {
        let tail = crate::save_back::tests::SAMSUNG_TAIL;
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 * 6, y as u8 * 8, 9])));
        let photo = [file(&img, image::ImageFormat::Jpeg).as_slice(), tail].concat();
        let after = |data: &[u8]| data[crate::save_back::jpeg_end(data).unwrap().0..].to_vec();
        for keep in Keep::ALL {
            let job = Job { format: Some(Format::Jpeg), options: Options { format: Format::Jpeg, meta: keep, ..Options::default() }, ..Default::default() };
            let (_, data) = convert(&photo, "a.jpg", &job).unwrap();
            assert_eq!(after(&data), if keep == Keep::All { tail.to_vec() } else { Vec::new() }, "{keep:?}");
        }
        let (_, halved) = convert(&photo, "a.jpg", &Job { format: None, size: Size::Percent(50), ..Default::default() }).unwrap();
        assert_eq!(after(&halved), tail, "resized in its own format");
        let (_, png) = convert(&photo, "a.jpg", &Job { format: Some(Format::Png), ..Default::default() }).unwrap();
        assert!(png.starts_with(b"\x89PNG") && !png.ends_with(b"SEFT"));
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// The real Ultra HDR photos halved as JPEG (#65): the Apple one of the test files
    /// (`notes/test-files/online/telefono`) and a Pixel's Motion Photo of `EYECANSEE_SAMPLES`
    /// (the same folder), written to `EYECANSEE_SAMPLES_OUT` to look at. Each stays Ultra HDR with
    /// its gain map halved, MPF lengths adding up to the file, and no video after it.
    #[test]
    #[ignore = "phone photos of the private collection: EYECANSEE_SAMPLES"]
    fn ultra_hdr_resized_live() {
        use image::GenericImageView;
        let out_dir = std::env::var("EYECANSEE_SAMPLES_OUT").expect("EYECANSEE_SAMPLES_OUT");
        let samples = std::env::var("EYECANSEE_SAMPLES").expect("EYECANSEE_SAMPLES");
        let apple = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files/online/telefono/apple_gainmap_new.jpg");
        // Found by what they are: a real name says when the photo was taken.
        let with_video = |p: &std::path::PathBuf| {
            p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("PXL_"))
                && std::fs::read(p).is_ok_and(|b| crate::ultrahdr::is(&b) && b.windows(4).any(|w| w == b"ftyp"))
        };
        let pixel = std::fs::read_dir(&samples).unwrap().map(|f| f.unwrap().path()).find(with_video).expect("an Ultra HDR Motion Photo");
        for path in [apple, pixel] {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let bytes = std::fs::read(&path).unwrap();
            let (w, h) = image::load_from_memory(&bytes).unwrap().dimensions();
            let (gw, _) = image::load_from_memory(crate::ultrahdr::split(&bytes).unwrap().1).unwrap().dimensions();
            let job = Job { format: None, size: Size::Percent(50), ..Default::default() };
            let (_, d) = convert(&bytes, &name, &job).unwrap();
            let (photo, gain) = crate::ultrahdr::split(&d).expect("still Ultra HDR");
            assert_eq!(photo.len() + gain.len(), d.len(), "{name}: nothing after the gain map");
            let p = image::load_from_memory(photo).unwrap().dimensions();
            let g = image::load_from_memory(gain).unwrap().dimensions();
            assert_eq!(p, (w / 2, h / 2), "{name}");
            assert!(g.0.abs_diff(gw / 2) <= 1, "{name}: gain map {g:?}, was {gw} wide");
            let text = String::from_utf8_lossy(photo);
            assert!(!text.contains("MotionPhoto") && !text.contains("MicroVideo"), "{name}: video described");
            std::fs::write(std::path::Path::new(&out_dir).join(&name), &d).unwrap();
            println!("{name}: {w}x{h} -> {p:?}, gain map {gw} -> {g:?}, {} bytes", d.len());
        }
    }

    /// A phone photo converted (resized in JPEG, or PNG) is the picture alone: the XMP no longer
    /// describes a gain map (`Container:Directory`, `hdrgm:`), the rest of it stays.
    #[test]
    fn converted_without_gain_map_xmp() {
        let xmp = concat!(
            "http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" ",
            "xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" hdrgm:Version=\"1.0\">",
            "<dc:creator><rdf:Seq><rdf:li>Ann</rdf:li></rdf:Seq></dc:creator>",
            "<Container:Directory><rdf:Seq><rdf:li><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li>",
            "<rdf:li><Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"100\"/></rdf:li></rdf:Seq></Container:Directory>",
            "</rdf:Description></rdf:RDF></x:xmpmeta>"
        );
        let jpeg = crate::encode::jpeg_quality::tests::jpeg(90, crate::encode::Chroma::Quarter);
        let len = (xmp.len() + 2) as u16;
        let bytes = [&jpeg[..2], &[0xFF, 0xE1], &len.to_be_bytes(), xmp.as_bytes(), &jpeg[2..]].concat();
        for job in [Job { format: None, size: Size::Fit(32, 32), ..Default::default() }, Job { format: Some(Format::Png), ..Default::default() }] {
            let (name, data) = convert(&bytes, "a.jpg", &job).unwrap();
            let text = String::from_utf8_lossy(&data);
            for gone in ["Container:Directory", "Container:Item", "hdrgm:Version"] {
                assert!(!text.contains(gone), "{name}: {gone} still there");
            }
            assert!(text.contains("<rdf:li>Ann</rdf:li>"), "{name}: the rest of the XMP");
        }
    }

    #[test]
    fn a_model_with_the_files_next_to_it() {
        // An OBJ square whose material, in the .mtl next to it, is red.
        let obj = b"mtllib m.mtl\nusemtl red\nv -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nf 1 2 3 4\n";
        let next = |rel: &str| (rel == "m.mtl").then(|| b"newmtl red\nKd 1 0 0\n".to_vec());
        let job = Job { format: Some(Format::Png), ..Default::default() };
        let red = |data: &[u8]| {
            let img = crate::decode::decode_full(data, "x.png").unwrap().to_rgb8();
            img.pixels().filter(|p| p[0] > 120 && p[1] < 60 && p[2] < 60).count()
        };
        assert!(red(&convert_with(obj, "q.obj", &job, &next, None).unwrap().1) > 1000);
        assert_eq!(red(&convert(obj, "q.obj", &job).unwrap().1), 0);
    }

    #[test]
    fn a_drawing_drawn_again_at_the_size_asked() {
        let dxf = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nENDSEC\n0\nEOF\n";
        let job = Job { format: Some(Format::Png), drawing: Some(Drawn::Side(6000)), ..Default::default() };
        let (name, data) = convert(dxf, "plan.dxf", &job).unwrap();
        let back = crate::decode::decode_full(&data, &name).unwrap();
        assert_eq!((name.as_str(), back.width()), ("plan.png", 6000));
        let job = Job { drawing: Some(Drawn::Svg), ..job };
        let (name, data) = convert(dxf, "plan.dxf", &job).unwrap();
        assert!(name == "plan.svg" && data.starts_with(b"<svg"));
        // As the other AutoCAD format; a plotter file has no document to save so.
        let job = Job { drawing: Some(Drawn::Cad(crate::cad_convert::Target::Dwg)), ..job };
        let (name, data) = convert(dxf, "plan.dxf", &job).unwrap();
        assert_eq!((name.as_str(), crate::cad::read(&data, "x.dwg").unwrap().items.len()), ("plan.dwg", 1));
        assert_eq!(convert(b"IN;PU0,0;PD100,100;", "p.plt", &job).unwrap_err().0, SKIP_NOT_AUTOCAD);
        // A drawing that does not open (a text file renamed, R13 of 2026-11-21) is said as by
        // the other exports, with why, in the summary as in Copy; the library's text is in the log.
        let (id, detail) = convert(b"This is not a DWG drawing.\n", "broken.dwg", &Job { drawing: Some(Drawn::Cad(crate::cad_convert::Target::Dxf)), ..Default::default() }).unwrap_err();
        assert!(id == crate::fault::NOT_OPENED && detail.starts_with("broken.dwg\u{1}"), "{id} {detail}");
        let (shown, copied) = crate::batch_summary::item(&crate::i18n::I18n::new("it"), id, &detail, false);
        assert!(crate::save_dialogs::plain(&shown) == "Impossibile aprire broken.dwg: il file è rovinato o non si legge" && copied == shown, "{shown} / {copied}");
    }

    /// Audit 15/12 M.3: Export drawing and Convert and resize saved a drawing with frames in place
    /// of its pictures beyond the cap (`cad_image::MAX_PLACED`) and said nothing at the end. Two
    /// drawings exported as SVG and as PNG, one with a large picture placed once too many: its
    /// name, for the summary; the other is not named.
    #[test]
    fn m3_a_drawing_saved_with_frames_is_told() {
        let dir = std::env::temp_dir().join(format!("eyecansee-m3-frames-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("logo.png"), crate::cad_image::tests::large_png()).unwrap();
        std::fs::write(dir.join("many.dxf"), crate::cad_image::tests::placed(crate::cad_image::tests::FIT_LARGE + 1)).unwrap();
        std::fs::write(dir.join("few.dxf"), crate::cad_image::tests::placed(2)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        for (out, drawn) in [("svg/", Drawn::Svg), ("png/", Drawn::Side(64))] {
            let p = Arc::new(Progress::default());
            let dest = Dest { op: op.clone(), dir: out.into(), create: true, home: false };
            let job = Job { format: Some(Format::Png), drawing: Some(drawn), ..Default::default() };
            tokio::runtime::Runtime::new().unwrap().block_on(run(&op, vec!["many.dxf".into(), "few.dxf".into()], dest, job, p.clone()));
            assert!(p.failed.lock().unwrap().is_empty(), "{out} {:?}", p.failed.lock().unwrap());
            assert_eq!(p.saved.lock().unwrap().len(), 2, "{out}");
            assert_eq!(*p.frames_only.lock().unwrap(), ["many.dxf"], "{out}: drawings told as saved with frames");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_drawing_exported_with_the_layers_chosen() {
        // Layer A red and shown, B green and off in the file: as the file has them, then A
        // hidden and B shown, as chosen in the viewer.
        let dxf = crate::cad_layers::tests::DXF.as_bytes();
        let job = Job { drawing: Some(Drawn::Svg), ..Default::default() };
        let svg = String::from_utf8(convert(dxf, "l.dxf", &job).unwrap().1).unwrap();
        assert!(svg.contains("#ff0000") && !svg.contains("#00ff00"));
        let d = crate::cad::read(dxf, "l.dxf").unwrap();
        let shown = d.layers.iter().map(|l| l.name != "A").collect();
        let job = Job { shown: Some(shown), ..job };
        let svg = String::from_utf8(convert(dxf, "l.dxf", &job).unwrap().1).unwrap();
        assert!(!svg.contains("#ff0000") && svg.contains("#00ff00"));
    }

    /// A name typed gets the extension of the format, unless it ends in that of a picture already
    /// (D555): "Sea 12.30" was saved so, and not known as a picture afterwards.
    #[test]
    fn typed_name_gets_the_extension() {
        use super::{Format, typed_name};
        assert_eq!(typed_name("save-as", Format::Jpeg), "save-as.jpg");
        assert_eq!(typed_name(" save-as. ", Format::Png), "save-as.png");
        assert_eq!(typed_name(".hidden", Format::Png), ".hidden.png");
        for kept in ["photo.JPEG", "photo.png", "photo.svg", "photo.cr2"] {
            assert_eq!(typed_name(kept, Format::Jpeg), kept);
        }
        for (name, format, whole) in [("v1.2", Format::Webp, "v1.2.webp"), ("Sea 12.30", Format::Jpeg, "Sea 12.30.jpg"), ("clip.mp4", Format::Gif, "clip.mp4.gif"), ("a.pdf", Format::Pdf, "a.pdf")] {
            assert_eq!(typed_name(name, format), whole);
        }
        // Whatever the parts it is built with, each format keeps its own.
        let (usual, others) = Format::listed();
        for f in usual.into_iter().chain(others) {
            let name = format!("photo.{}", f.ext());
            assert_eq!(typed_name(&name, f), name);
        }
    }

    /// The format changed after the name was typed: the extension of a format goes, what comes
    /// after a dot in the name stays.
    #[test]
    fn the_name_typed_in_another_format() {
        use super::{Format, renamed};
        let cases = [("photo.jpg", Format::Png, "photo.png"), ("a.b.JPEG", Format::Pdf, "a.b.pdf"), ("photo.pdf", Format::Jpeg, "photo.jpg"), ("Sea 12.30", Format::Png, "Sea 12.30.png"), ("photo", Format::Webp, "photo.webp")];
        for (name, format, whole) in cases {
            assert_eq!(renamed(name, format), whole);
        }
    }

    /// The names of the pictures a Convert puts in a folder of this computer are written to the disk
    /// together, as a paste does; on a USB stick, which may be pulled out, after each picture.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_names_of_a_convert_go_to_the_disk_together() {
        use super::*;
        use crate::source::fat_names::steps;
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-together-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("stick")).unwrap();
        std::fs::create_dir_all(dir.join("disk")).unwrap();
        let dir = dir.canonicalize().unwrap();
        crate::stick::pretend::plug(&dir.join("stick"));
        steps::watch(&dir);
        let paths: Vec<String> = (0..5).map(|n| format!("{n}.png")).collect();
        for path in &paths {
            DynamicImage::new_rgb8(8, 6).save(dir.join(path)).unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let written = |to: &str| {
            let p = Arc::new(Progress::default());
            let dest = Dest { op: op.clone(), dir: format!("{to}/"), create: false, home: false };
            rt.block_on(run(&op, paths.clone(), dest, Job { format: Some(Format::Jpeg), ..Job::default() }, p.clone()));
            assert_eq!((p.failed.lock().unwrap().len(), p.saved.lock().unwrap().len()), (0, 5), "{to}");
            let folder = format!("folder {to}");
            steps::taken(&dir).iter().filter(|s| **s == folder).count()
        };
        let (disk, stick) = (written("disk"), written("stick"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(disk, 1, "the folder on a disk");
        assert!(stick >= 5, "the folder on a stick, written {stick} times");
    }

    /// A picture converted to JPEG whose EXIF has no room in it is saved, and said (#217); the
    /// same picture to PNG keeps it.
    #[test]
    fn meta_too_large_for_a_jpeg_said() {
        use image::ImageEncoder;
        let mut png = Vec::new();
        let mut e = image::codecs::png::PngEncoder::new(&mut png);
        e.set_exif_metadata(crate::encode::tests::caption_exif(70_000)).unwrap();
        e.write_image(&[90; 8 * 6 * 3], 8, 6, image::ExtendedColorType::Rgb8).unwrap();
        let to = |format| convert_with(&png, "a.png", &Job { format: Some(format), ..Job::default() }, &|_| None, None).unwrap();
        let (name, jpeg, left) = to(Format::Jpeg);
        assert_eq!((name.as_str(), left.parts("and").as_str()), ("a.jpg", "EXIF"));
        assert_eq!(crate::decode::decode_full(&jpeg, "a.jpg").unwrap().width(), 8);
        assert!(!to(Format::Png).2.any());
    }
}
