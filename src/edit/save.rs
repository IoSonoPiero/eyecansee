//! Saving an edit, without the interface: from the document and the original to the bytes of the
//! copy and the name proposed for it. Nothing is written here (disk, phone or server: the caller).
//! The original is cloned and turned, rotated and cropped as "Rotate and crop" does it; the cover
//! boxes are written into the pixels, solid and on whole pixels; each other object is drawn on
//! its own box (`render`) and laid over the image, 8 bits, 16 bits or floating point. Metadata as
//! every save since 0.73.1 (`Original::encode`), without what described the parts not written
//! (Motion Photo video, gain map), unless the copy stays Ultra HDR.

use std::collections::HashSet;

use image::{DynamicImage, GenericImage, GenericImageView};
use resvg::{tiny_skia, usvg};

use super::doc::{Area, Doc, Obj, Pixels, Preview, Shape};
use super::render::{self, View};
use crate::encode::{Format, Options, Original};
use crate::encoders::LeftOut;
use crate::meta_strip::Keep;
use crate::source::Error;

/// What the copy keeps of the original's depth, for a line in the Save window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    Kept,
    /// 16 bits per colour (a RAW, a 16-bit TIFF…) in a format of 8 (JPEG…).
    To8Bits,
    /// Floating point (a TIFF, a JPEG XL) in 16 bits: what is brighter than white is cut.
    HdrCut,
    /// OpenEXR, Radiance HDR and PFM in 16 bits: what is brighter than white is made less bright (LN-C5).
    HdrDimmed,
}

/// A save as the tests look at it: the file made (`save_keeping`) and what the Save window said
/// of it before (`plan`).
#[cfg(test)]
#[derive(Debug)]
pub struct Saved {
    pub data: Vec<u8>,
    /// The name proposed, in the folder of the original.
    pub name: String,
    /// Encoded again with loss (the Save window says so).
    pub lossy: bool,
    pub depth: Depth,
}

/// What a save will write, known before the file is made (the slow part): the name proposed,
/// whether it is encoded again with loss, the depth kept; the file itself when it is already
/// made (flips and quarter turns alone, without encoding again: quick).
#[derive(Debug)]
pub struct Plan {
    pub name: String,
    /// What is written, which the name may not say: a copy keeps the extension of its original.
    pub format: Format,
    pub lossy: bool,
    pub depth: Depth,
    pub data: Option<Vec<u8>>,
    /// An Ultra HDR photo saved without its metadata: nothing holds its HDR part any more (#55).
    pub hdr_lost: bool,
    /// What the original carries besides its picture that the file made does not keep (#201).
    pub beyond: Beyond,
    /// The metadata of the original a JPEG has no room for (#217) or that cannot be read, and whether
    /// the original is without its end.
    pub meta_left_out: LeftOut,
}

/// The parts of a phone photo besides its picture that a save written from the picture leaves
/// out, for a line each in the confirmation (#201): the video of a Motion Photo or a MicroVideo,
/// and pictures of their own (a depth map, the other shots of a stereo photo). Not the previews,
/// which every save leaves out, nor the gain map of an Ultra HDR photo (`Plan::hdr_lost`); and
/// any other data after the end of the photo (the trailer of Samsung's portrait photos, audit E.7),
/// not the small trailer of a plain Samsung photo, metadata of the photo as it was taken
/// (`save_back::samsung_tail`, audit 6/12 E.1).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Beyond {
    pub video: bool,
    pub pictures: bool,
    pub other: bool,
}

impl Beyond {
    /// What a JPEG written from the picture alone leaves out of `bytes`; `hdr`: its gain map is
    /// written again (an Ultra HDR photo kept as one), and then only a video goes.
    fn of(bytes: &[u8], name: &str, hdr: bool) -> Beyond {
        if real_format(bytes, name) != Some(Format::Jpeg) {
            return Beyond::default();
        }
        let video = crate::ultrahdr::has_video(bytes);
        let pictures = !hdr && !crate::ultrahdr::is(bytes) && (crate::ultrahdr::other_pictures(bytes) || container_others(bytes));
        // Not after the pictures an MPF lists (its previews every save leaves out).
        let after = crate::save_back::jpeg_end(bytes).is_some_and(|(end, mpf)| !mpf && bytes[end..].iter().any(|&x| x != 0));
        let other = !video && !pictures && !hdr && !crate::ultrahdr::is(bytes) && after && crate::save_back::samsung_tail(bytes).is_none();
        Beyond { video, pictures, other }
    }
}

/// Items of the XMP container directory (Google's format) other than the photo, its gain map and
/// the video of a Motion Photo (a depth map, for one), with something after the photo's end.
fn container_others(b: &[u8]) -> bool {
    const KEY: &[u8] = b"Item:Semantic=\"";
    let head = &b[..b.len().min(256 << 10)];
    let after = crate::save_back::jpeg_end(b).is_some_and(|(end, _)| b[end..].iter().any(|&x| x != 0));
    after && head.windows(KEY.len()).enumerate().filter(|(_, w)| *w == KEY).any(|(at, _)| {
        let value = &head[at + KEY.len()..];
        let value = &value[..value.iter().position(|&c| c == b'"').unwrap_or(value.len())];
        !matches!(value, b"Primary" | b"GainMap" | b"MotionPhoto")
    })
}

/// The error of a picture animated or of several pages, sent as "name\u{1}" (`fault::with_name`):
/// only its first picture would be saved.
pub(crate) const ANIMATED: &str = "edit-animated";

/// A library's error, said as it is (`error-detail`).
fn detail(e: String) -> Error {
    ("error-detail", e)
}

/// `save`'s choices without making the file: the confirmation shows at once, the file is made
/// once confirmed (it took a second and a half on a large photo).
#[cfg(test)]
pub fn plan(doc: &Doc, original: &Original, bytes: &[u8], name: &str, word: &str, taken: &[String]) -> Result<Plan, Error> {
    plan_keeping(doc, original, bytes, name, word, taken, Keep::All)
}

/// `plan` with the metadata kept as `keep` says (#55): only with all of it are flips and quarter
/// turns written without encoding again (the file's own blocks, the place in them, are copied);
/// without any, an Ultra HDR photo is written as a plain picture.
pub fn plan_keeping(doc: &Doc, original: &Original, bytes: &[u8], name: &str, word: &str, taken: &[String], keep: Keep) -> Result<Plan, Error> {
    #[cfg(test)]
    PLANS.with(|n| n.set(n.get() + 1));
    if animated(bytes, name) {
        return Err((ANIMATED, format!("{name}\u{1}")));
    }
    let same = real_format(bytes, name);
    let size = photo_size(doc, original);
    if let Some(format) = same.filter(|_| keep == Keep::All && only_turned(doc, size) && (crate::save_back::can_turn_in_place(bytes, name) || crate::ultrahdr::turns_whole(bytes))) {
        let (data, lossy) = crate::save_back::turned_file_beside(bytes, name, doc.turn, original.sidecar.as_deref()).map_err(detail)?;
        return Ok(Plan { name: copy_name(name, None, word, taken), format, lossy, depth: Depth::Kept, data: Some(data), hdr_lost: false, beyond: Beyond::default(), meta_left_out: Default::default() });
    }
    let hdr = same == Some(Format::Jpeg) && crate::ultrahdr::is(bytes);
    if hdr && keep != Keep::Nothing {
        return Ok(Plan { name: copy_name(name, None, word, taken), format: Format::Jpeg, lossy: true, depth: Depth::Kept, data: None, hdr_lost: false, beyond: Beyond::of(bytes, name, true), meta_left_out: LeftOut { unread: left_out(doc, original, Format::Jpeg, keep).unread, ..Default::default() } });
    }
    let (float, deep) = (is_float(&original.image), is_deep(&original.image));
    let format = target(same, float, will_be_transparent(doc, &original.image, size));
    let lossy = matches!(format, Format::Jpeg | Format::Avif | Format::Gif) || (format == Format::Webp && !crate::save_back::lossless_webp(bytes));
    let ext = if same.is_some() { None } else { Some(format.ext()) };
    let meta_left_out = left_out(doc, original, format, keep);
    let depth = match depth(float, deep, format) {
        Depth::HdrCut if crate::decode::light::is(bytes) => Depth::HdrDimmed,
        depth => depth,
    };
    Ok(Plan { name: copy_name(name, ext, word, taken), format, lossy, depth, data: None, hdr_lost: hdr, beyond: Beyond::of(bytes, name, false), meta_left_out })
}

/// What the `format` file of `doc` goes without of the original (`Original::left_out`): of its metadata
/// alone, without these pixels, as `save_keeping` writes them (`Original::alone`).
pub fn left_out(doc: &Doc, original: &Original, format: Format, keep: Keep) -> LeftOut {
    let alone = original.with_image(DynamicImage::new_rgb8(1, 1)).changed(!only_turned(doc, photo_size(doc, original))).alone();
    alone.left_out(&Options { format, meta: keep, ..Options::default() })
}

#[cfg(test)]
thread_local! {
    /// Saves planned on this thread (`plan_keeping`), which can make the file of a photo only
    /// turned: the editor's frame only asks for them (audit 6/12 E.2).
    pub static PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The edited image will have transparent pixels: the original has some, or the empty corners
/// of a free angle or of a crop past the image are left transparent (no fill colour). `size`:
/// the photo's, as the document has it (`photo_size`).
fn will_be_transparent(doc: &Doc, img: &DynamicImage, (w, h): (u32, u32)) -> bool {
    if transparent(img) {
        return true;
    }
    if doc.fill.is_some() {
        return false;
    }
    let (w, h) = if doc.turn.sideways() { (h as f32, w as f32) } else { (w as f32, h as f32) };
    let c = doc.crop;
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().any(|(sx, sy)| {
        let q = super::geom::turned(super::doc::Pt::new(c.cx + sx * c.w / 2.0, c.cy + sy * c.h / 2.0), -doc.angle);
        q.x.abs() > w / 2.0 + 0.5 || q.y.abs() > h / 2.0 + 0.5
    })
}

/// The copy of `name` with `doc` done to it and all its metadata, with what `plan` says of it:
/// its name (`word` is "edited" in the language of the interface, `edit-copy-word`, `taken` the
/// names in the folder), whether it is encoded with loss, the depth kept.
#[cfg(test)]
pub fn save(doc: &Doc, original: &Original, bytes: &[u8], name: &str, word: &str, taken: &[String], options: &usvg::Options) -> Result<Saved, Error> {
    let Plan { name: planned, lossy, depth, .. } = plan(doc, original, bytes, name, word, taken)?;
    let data = save_keeping(doc, original, bytes, name, options, Keep::All)?;
    Ok(Saved { data, name: planned, lossy, depth })
}

/// The copy of `name` (the file `bytes`, decoded as `original`, or that resampled to the
/// document's size: `resize::at_size`) with `doc` done to it: the file itself, as `plan_keeping`
/// planned it (its name, and what the Save window says of it, come from there). The metadata
/// kept as `keep` says (#55); `options` gives the fonts (`decode::usvg_options`).
pub fn save_keeping(doc: &Doc, original: &Original, bytes: &[u8], name: &str, options: &usvg::Options, keep: Keep) -> Result<Vec<u8>, Error> {
    if animated(bytes, name) {
        return Err((ANIMATED, format!("{name}\u{1}")));
    }
    let same = real_format(bytes, name);
    let size = photo_size(doc, original);
    // Flips and quarter turns alone: as the viewer's Save, a JPEG without re-encoding when its
    // size allows it, an Ultra HDR photo still HDR, a Motion Photo with its video.
    if keep == Keep::All && same.is_some() && only_turned(doc, size) && (crate::save_back::can_turn_in_place(bytes, name) || crate::ultrahdr::turns_whole(bytes)) {
        return crate::save_back::turned_file_beside(bytes, name, doc.turn, original.sidecar.as_deref()).map(|(data, _)| data).map_err(detail);
    }
    let given = original;
    let original = super::resize::at_size(given, doc.scale);
    let (mut o, float, holes) = done(doc, &original, options);
    if same == Some(Format::Jpeg) && crate::ultrahdr::is(bytes) && keep != Keep::Nothing {
        return crate::ultrahdr::edited(bytes, o.image, &[doc.edit()], &holes, doc.scale.map(|s| (s.w, s.h)), keep, (original.sidecar.as_deref(), o.edited)).map_err(detail);
    }
    // As `plan` chose it (the confirmation said it before the file was made): from the photo as
    // given, where `plan` looked; resampled, it can have lost its few pixels not opaque.
    let format = target(same, float, will_be_transparent(doc, &given.image, size));
    if float {
        o.image = in_16_bits(&o.image);
    }
    let webp_lossless = format == Format::Webp && crate::save_back::lossless_webp(bytes);
    let opts = Options { format, jpeg_quality: 95, webp_lossless, meta: keep, ..Options::default() };
    // A JPEG saved again as JPEG at its own quality and subsampling (not compressed harder a
    // second time); from another format at 95.
    let opts = if same == Some(Format::Jpeg) { crate::encode::jpeg_quality::like(bytes, opts) } else { opts };
    // Samsung's trailer is told by its end and its size: what is in it cannot be.
    let tail = if o.edited { None } else { crate::save_back::samsung_tail(bytes) };
    o.alone().encode(&opts).map(|out| crate::save_back::with_tail_as(out, tail, &opts)).map_err(detail)
}

/// `original` with `doc` done to it (`Original::edited` when more than turned), whether it was in
/// floating point, and the boxes of `paint`.
fn done(doc: &Doc, original: &Original, options: &usvg::Options) -> (Original, bool, Vec<[f32; 4]>) {
    let mut o = Original::clone(original).turned(doc.turn).changed(!turned_only(doc, original)).part(doc.edit().cuts(photo_size(doc, original)));
    let float = is_float(&o.image);
    let holes = edited(doc, &original.image, &mut o.image, options);
    (o, float, holes)
}

fn in_16_bits(image: &DynamicImage) -> DynamicImage {
    if image.color().has_alpha() { DynamicImage::ImageRgba16(image.to_rgba16()) } else { DynamicImage::ImageRgb16(image.to_rgb16()) }
}

/// The page `original` of a TIFF of several pages with `doc` done to it, a TIFF of its own for each
/// compression asked, as `save_keeping` writes one of a single picture.
pub(crate) fn tiff_page(doc: &Doc, original: &Original, options: &usvg::Options, keep: Keep) -> impl Fn(crate::encode::TiffCompression) -> Result<Vec<u8>, Error> + use<> {
    let (mut o, float, _) = done(doc, &super::resize::at_size(original, doc.scale), options);
    if float {
        o.image = in_16_bits(&o.image);
    }
    let o = o.alone();
    move |tiff| o.encode(&Options { format: Format::Tiff, tiff, meta: keep, ..Options::default() }).map_err(detail)
}

/// What `tiff_page` keeps of the depth of `original`.
pub(crate) fn tiff_depth(original: &Original) -> Depth {
    depth(is_float(&original.image), is_deep(&original.image), Format::Tiff)
}

/// `doc` only flips and turns `original`, by quarters.
pub(crate) fn turned_only(doc: &Doc, original: &Original) -> bool {
    only_turned(doc, photo_size(doc, original))
}

/// The format written back over the file `bytes` called `name`: its real one (#440).
fn real_format(bytes: &[u8], name: &str) -> Option<Format> {
    Format::of_file(&crate::inside::real_name(bytes, name))
}

/// The format of the copy: the original's (`same`) when EyeCanSee writes it back; otherwise (HEIC, JPEG
/// XL, RAW, PSD, OpenEXR…) PNG with transparency or floating point, JPEG without.
fn target(same: Option<Format>, float: bool, transparent: bool) -> Format {
    same.unwrap_or(if float || transparent { Format::Png } else { Format::Jpeg })
}

/// The result, as it would be saved: for the clipboard.
pub fn result(doc: &Doc, original: &Original, options: &usvg::Options) -> DynamicImage {
    result_with_holes(doc, original, options).0
}

/// The result with its metadata, for Save as… (`Original::alone`: the picture without what followed
/// it in its file). An Ultra HDR photo saved there as JPEG stays one, its gain map edited as the
/// photo (#66): for that `file`, what the photo was read from.
pub fn for_save_as(doc: &Doc, original: &Original, file: Option<std::sync::Arc<Vec<u8>>>, options: &usvg::Options) -> Original {
    let edited = !turned_only(doc, original);
    let (image, holes) = result_with_holes(doc, original, options);
    let mut o = Original::clone(original);
    o.image = image;
    let mut o = o.alone().changed(edited).upside(doc.turn).part(doc.edit().cuts(photo_size(doc, original)));
    if edited {
        o.samsung_tail = None;
    }
    // Only turned, the values over white of its file go into another that holds them (LN-C5).
    o.scene = original.scene.clone().map(|(file, _)| (file, (!edited).then_some(doc.turn)));
    let source = file.and_then(|f| crate::ultrahdr::Source::of(f, vec![doc.edit()], holes));
    o.hdr = source.map(|s| std::sync::Arc::new(s.sized(doc.scale.map(|s| (s.w, s.h))).beside(o.sidecar.clone()).changed(edited)));
    o
}

/// Tests: the result panics, as a fault in a filter would (audit 5.15). Set only by a test run in
/// a process of its own (`audit_family_1::own_folder`).
#[cfg(test)]
pub(crate) static FAULT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// As `result`, with the boxes that hide what was under them (`paint`): for the gain map of an
/// Ultra HDR photo (`ultrahdr::Source`).
pub fn result_with_holes(doc: &Doc, original: &Original, options: &usvg::Options) -> (DynamicImage, Vec<[f32; 4]>) {
    #[cfg(test)]
    if FAULT.load(std::sync::atomic::Ordering::Relaxed) {
        panic!("a fault made by a test");
    }
    let original = super::resize::at_size(original, doc.scale);
    let mut img = original.image.clone();
    let holes = edited(doc, &original.image, &mut img, options);
    (img, holes)
}

/// `img` (a copy of `photo`, upright as read) turned, rotated and cropped, with the objects; the
/// boxes of `paint`.
fn edited(doc: &Doc, photo: &DynamicImage, img: &mut DynamicImage, options: &usvg::Options) -> Vec<[f32; 4]> {
    doc.edit().apply(img);
    paint(doc, photo, img, options)
}

/// The photo's size, upright, as the document has it: resized, or the original's.
fn photo_size(doc: &Doc, original: &Original) -> (u32, u32) {
    doc.scale.map_or((original.image.width(), original.image.height()), |s| (s.w, s.h))
}

fn depth(float: bool, deep: bool, format: Format) -> Depth {
    match () {
        _ if float => Depth::HdrCut,
        _ if deep && !matches!(format, Format::Png | Format::Tiff) => Depth::To8Bits,
        _ => Depth::Kept,
    }
}

/// Animated or with several pages: only the first would be saved (the menu item is off for them).
/// Told by what the file holds, not by its name (#440).
pub(crate) fn animated(bytes: &[u8], name: &str) -> bool {
    matches!(real_format(bytes, name), Some(Format::Png | Format::Webp | Format::Tiff | Format::Avif | Format::Gif)) && !crate::save_back::can_turn_in_place(bytes, name)
}

/// Only flips and quarter turns: no angle, no object, the crop all the image, the size the
/// original's.
fn only_turned(doc: &Doc, size: (u32, u32)) -> bool {
    doc.scale.is_none() && doc.objects.is_empty() && !doc.edit().cuts(size)
}

/// "photo (edited).jpg", "photo (edited 2).jpg"… the first free in `taken` (letter case aside, as
/// on Windows and most phones); `ext` replaces the extension when the format changes. A copy of a
/// copy is numbered, not "(edited) (edited)".
pub fn copy_name(name: &str, ext: Option<&str>, word: &str, taken: &[String]) -> String {
    let (stem, old) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    };
    let ext = ext.unwrap_or(old);
    let stem = earlier_copy(stem, word).unwrap_or(stem);
    let taken: HashSet<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    (1..)
        .map(|n| {
            let label = if n == 1 { format!("{stem} ({word})") } else { format!("{stem} ({word} {n})") };
            if ext.is_empty() { label } else { format!("{label}.{ext}") }
        })
        .find(|full| !taken.contains(&full.to_lowercase()))
        .expect("a free name")
}

/// The stem before " (edited)" or " (edited 3)", if `stem` is a copy already.
fn earlier_copy<'a>(stem: &'a str, word: &str) -> Option<&'a str> {
    let inner = stem.strip_suffix(')')?;
    let (before, label) = inner.rsplit_once(" (")?;
    let rest = label.strip_prefix(word)?;
    (rest.is_empty() || rest.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok())).then_some(before)
}

/// The filters, highlighters and spotlights on the photo, then cover boxes into the pixels and
/// the other objects over them, in their order (a lens with its picture made from `photo` at
/// full size, the filters and the cover boxes on it). Returns the boxes whose gain an Ultra HDR photo sets to the lowest: every cover
/// box, every object drawn and the filters, highlighters and spotlights that hide (left, top, right, bottom in pixels of the
/// result).
fn paint(doc: &Doc, photo: &DynamicImage, img: &mut DynamicImage, options: &usvg::Options) -> Vec<[f32; 4]> {
    let size = (photo.width(), photo.height());
    if doc.objects.is_empty() {
        return Vec::new();
    }
    in_colour(img);
    let (iw, ih) = if doc.turn.sideways() { (size.1, size.0) } else { size };
    let corner = crate::rotate::corner(iw as f32, ih as f32, doc.crop);
    let mut holes = Vec::new();
    // The filters first, at full size on the photo: the objects drawn stay over them.
    for o in &doc.objects {
        if let Shape::Filter { area, filter, amount, .. } = &o.shape {
            let b = filter_in_place(img, area, doc.angle, corner, *filter, *amount);
            if filter.hides() || filter.flattens(*amount) {
                holes.push(b);
            }
        }
    }
    // The highlighters, multiplied into the pixels; an Ultra HDR photo keeps its gain there, unless
    // the colour is so dark that it hides them.
    for o in &doc.objects {
        if let Shape::Highlight { area, .. } = &o.shape {
            let f = super::photo::highlight_factor(o.style.color, o.style.opacity);
            let b = highlight_in_place(img, area, doc.angle, corner, f);
            if f.iter().all(|&f| f <= FAINT) {
                holes.push(b);
            }
        }
    }
    // The spotlights over the whole result, the transparent pixels left as they are; an Ultra HDR
    // photo keeps its gain there (darkened, the HDR one is darkened as much), unless they hide it.
    let spots: Vec<Obj> = doc.objects.iter().filter(|o| matches!(o.shape, Shape::Spotlight(_))).cloned().collect();
    if !spots.is_empty() {
        let all = Doc { turn: doc.turn, angle: doc.angle, crop: doc.crop, fill: doc.fill, objects: spots, scale: doc.scale };
        if let Some(p) = render::render(&all, size, &View { x: 0.0, y: 0.0, w: img.width(), h: img.height(), scale: 1.0 }, options) {
            over(img, &p, 0, 0, true);
            hidden_by(&p, &mut holes);
        }
    }
    // In the order they were drawn: a cover box hides what was drawn before it, what comes after
    // it stays on top (as layers).
    for (i, o) in doc.objects.iter().enumerate().filter(|(_, o)| !o.shape.is_layer()) {
        if let Shape::Cover(area) = &o.shape {
            holes.push(cover(img, area, doc.angle, corner, o.style.color));
            continue;
        }
        let one = Doc { turn: doc.turn, angle: doc.angle, crop: doc.crop, fill: doc.fill, objects: vec![full_size(doc, photo, i, options)], scale: doc.scale };
        let Some(b) = render::bounds(&one, size, options) else { continue };
        let (x0, y0) = (b[0].floor().max(0.0), b[1].floor().max(0.0));
        let (x1, y1) = (b[2].ceil().min(img.width() as f32), b[3].ceil().min(img.height() as f32));
        if x1 > x0 && y1 > y0 {
            let view = View { x: x0, y: y0, w: (x1 - x0) as u32, h: (y1 - y0) as u32, scale: 1.0 };
            if let Some(p) = render::render(&one, size, &view, options) {
                over(img, &p, x0 as u32, y0 as u32, false);
            }
        }
        holes.push(b);
    }
    holes
}

/// What is left of the light of the photo, at most, where a dark layer hides it.
const FAINT: f32 = 0.1;

/// The parts of the photo that the spotlights `p`, as large as it, darken until nothing is seen,
/// added to `holes` row by row: they are all that is around boxes and ellipses, turned too.
fn hidden_by(p: &tiny_skia::Pixmap, holes: &mut Vec<[f32; 4]>) {
    let dark = ((1.0 - FAINT) * 255.0) as u8;
    for (y, row) in p.pixels().chunks_exact(p.width() as usize).enumerate() {
        let mut x = 0;
        for run in row.chunk_by(|a, b| (a.alpha() >= dark) == (b.alpha() >= dark)) {
            if run[0].alpha() >= dark {
                holes.push([x as f32, y as f32, (x + run.len()) as f32, y as f32 + 1.0]);
            }
            x += run.len();
        }
    }
}

/// The object `i` as drawn in the saved file: a lens with its picture at full size, the filters on
/// it at full size too (and the objects before it, if it shows them).
fn full_size(doc: &Doc, photo: &DynamicImage, i: usize, options: &usvg::Options) -> Obj {
    let o = &doc.objects[i];
    match &o.shape {
        Shape::Lens { area, .. } => {
            let zoom = o.style.zoom.max(1) as f32;
            // Each filter over those before it, as the file has them.
            let mut filters: Vec<(Area, Area, image::RgbaImage)> = Vec::new();
            for (a, f, amount) in doc.objects.iter().filter_map(|f| if let Shape::Filter { area, filter, amount, .. } = &f.shape { Some((*area, *filter, *amount)) } else { None }) {
                let filtered: Vec<super::photo::Filtered> = filters.iter().map(|(a, at, p)| (*a, *at, p)).collect();
                let at = super::photo::layer_box(doc, &a, f == super::filter::Filter::Pixelate, photo);
                let part = super::photo::under(doc, photo, &at, 1.0, &filtered);
                filters.push((a, at, super::filter::apply(&DynamicImage::ImageRgba8(part), f, amount, 1.0).to_rgba8()));
            }
            let filtered: Vec<super::photo::Filtered> = filters.iter().map(|(a, at, p)| (*a, *at, p)).collect();
            let before = o.style.with_objects.then_some((&doc.objects[..i], options));
            let pixels = Pixels::new(super::photo::lens(doc, photo, area, (zoom, 8000), &filtered, before));
            Obj { shape: Shape::Lens { area: *area, preview: Preview(Some((*area, zoom.to_bits() as u64, pixels))) }, style: o.style }
        }
        _ => o.clone(),
    }
}

/// A grey image gets colours, for objects that have them.
fn in_colour(img: &mut DynamicImage) {
    *img = match img {
        DynamicImage::ImageLuma8(_) => DynamicImage::ImageRgb8(img.to_rgb8()),
        DynamicImage::ImageLumaA8(_) => DynamicImage::ImageRgba8(img.to_rgba8()),
        DynamicImage::ImageLuma16(_) => DynamicImage::ImageRgb16(img.to_rgb16()),
        DynamicImage::ImageLumaA16(_) => DynamicImage::ImageRgba16(img.to_rgba16()),
        _ => return,
    };
}

/// A box of the document as it lies on the result: its centre there, its half sides, the sine
/// and cosine of its angle there. Filters, highlighters and cover boxes are written into the
/// pixels whose centre it holds.
struct Placed {
    cx: f32,
    cy: f32,
    hw: f32,
    hh: f32,
    sin: f32,
    cos: f32,
}

impl Placed {
    /// `area` turned with the document by `angle` and moved by the crop's corner `left`, `top`;
    /// `rot` its angle on the result.
    fn new(area: &Area, angle: f32, (left, top): (f32, f32), rot: f32) -> Placed {
        let (s, c) = angle.to_radians().sin_cos();
        let (cx, cy) = (area.centre.x * c - area.centre.y * s - left, area.centre.x * s + area.centre.y * c - top);
        let (sin, cos) = rot.to_radians().sin_cos();
        Placed { cx, cy, hw: area.w / 2.0, hh: area.h / 2.0, sin, cos }
    }

    /// The upright box around it: left, top, right, bottom.
    fn bounds(&self) -> [f32; 4] {
        let (rs, rc) = (self.sin.abs(), self.cos.abs());
        let (ex, ey) = (rc * self.hw + rs * self.hh, rs * self.hw + rc * self.hh);
        [self.cx - ex, self.cy - ey, self.cx + ex, self.cy + ey]
    }

    /// The columns and rows of `img` under `bounds`, empty when it is out of the picture.
    fn range(&self, img: &DynamicImage) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
        let b = self.bounds();
        let range = |lo: f32, hi: f32, max: u32| (lo.floor().max(0.0) as u32).min(max)..(hi.ceil().max(0.0) as u32).min(max);
        (range(b[0], b[2], img.width()), range(b[1], b[3], img.height()))
    }

    /// The centre of the pixel `x`, `y` along the box's sides, from its centre, if it is inside
    /// the box grown by `reach` on every side.
    fn inside(&self, x: u32, y: u32, reach: f32) -> Option<(f32, f32)> {
        let (dx, dy) = (x as f32 + 0.5 - self.cx, y as f32 + 0.5 - self.cy);
        let (u, v) = (dx * self.cos + dy * self.sin, -dx * self.sin + dy * self.cos);
        (u.abs() < self.hw + reach && v.abs() < self.hh + reach).then_some((u, v))
    }
}

/// The pixels of `xs` × `ys`, row by row.
fn pixels(xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> impl Iterator<Item = (u32, u32)> {
    ys.flat_map(move |y| xs.clone().map(move |x| (x, y)))
}

/// The filter on the pixels of the result under the box, at full size; returns its box. A box
/// upright in the result is filtered in one piece, keeping the depth of the image; a turned one
/// pixel by pixel inside it (through 8 bits there).
fn filter_in_place(img: &mut DynamicImage, area: &Area, angle: f32, corner: (f32, f32), f: crate::edit::filter::Filter, amount: f32) -> [f32; 4] {
    let rot = area.rot + angle;
    let placed = Placed::new(area, angle, corner, rot);
    let bounds = placed.bounds();
    let (xs, ys) = placed.range(img);
    if xs.is_empty() || ys.is_empty() {
        return bounds;
    }
    let upright = (rot / 90.0 - (rot / 90.0).round()).abs() * 90.0 < 1e-3;
    if !upright && f == crate::edit::filter::Filter::Pixelate {
        pixelate_turned(img, area, &placed, amount, (xs, ys));
        return bounds;
    }
    let (x0, y0) = (xs.start, ys.start);
    let part = crate::edit::filter::apply(&img.crop_imm(x0, y0, xs.end - x0, ys.end - y0), f, amount, 1.0);
    if upright {
        image::imageops::replace(img, &part, x0 as i64, y0 as i64);
    } else {
        for (x, y) in pixels(xs, ys).filter(|&(x, y)| placed.inside(x, y, 0.0).is_some()) {
            img.put_pixel(x, y, part.get_pixel(x - x0, y - y0));
        }
    }
    bounds
}

/// Pixelate in a box turned on the result (`placed`): the blocks along the box's own sides, as
/// the preview has them (`photo::refresh_layers` takes the photo along them), not along the
/// image's (issue #137). The pixels of the result under the box, read along its sides (the edge
/// of the image repeated past it), pixelated, and each pixel of the result whose centre is inside
/// the box takes its block's colour (through 8 bits there).
fn pixelate_turned(img: &mut DynamicImage, area: &Area, placed: &Placed, amount: f32, (xs, ys): (std::ops::Range<u32>, std::ops::Range<u32>)) {
    let Placed { cx, cy, hw, hh, sin: rs, cos: rc } = *placed;
    let (w, h) = (area.w.round().clamp(1.0, 8000.0) as u32, area.h.round().clamp(1.0, 8000.0) as u32);
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let src = &*img;
    let part = image::RgbaImage::from_fn(w, h, |u, v| {
        let (bx, by) = ((u as f32 + 0.5) * area.w / w as f32 - hw, (v as f32 + 0.5) * area.h / h as f32 - hh);
        let (x, y) = (cx + bx * rc - by * rs, cy + bx * rs + by * rc);
        image::imageops::interpolate_bilinear(src, (x - 0.5).clamp(0.0, iw - 1.0), (y - 0.5).clamp(0.0, ih - 1.0)).unwrap_or_else(|| src.get_pixel((x.max(0.0) as u32).min(src.width() - 1), (y.max(0.0) as u32).min(src.height() - 1)))
    });
    let part = crate::edit::filter::apply(&DynamicImage::ImageRgba8(part), crate::edit::filter::Filter::Pixelate, amount, 1.0).to_rgba8();
    for (x, y) in pixels(xs, ys) {
        if let Some((u, v)) = placed.inside(x, y, 0.0) {
            let (pu, pv) = ((((u + hw) * w as f32 / area.w) as u32).min(w - 1), (((v + hh) * h as f32 / area.h) as u32).min(h - 1));
            // The block's colour, the pixel's own alpha (an empty corner stays empty).
            let mut px = *part.get_pixel(pu, pv);
            px[3] = img.get_pixel(x, y)[3];
            img.put_pixel(x, y, px);
        }
    }
}

/// The highlighter multiplied into the pixels of the result whose centre is inside its box, in
/// the image's own depth (`f` from `photo::highlight_factor`); returns its box.
fn highlight_in_place(img: &mut DynamicImage, area: &Area, angle: f32, corner: (f32, f32), f: [f32; 3]) -> [f32; 4] {
    let placed = Placed::new(area, angle, corner, area.rot + angle);
    let (xs, ys) = placed.range(img);
    for (x, y) in pixels(xs, ys).filter(|&(x, y)| placed.inside(x, y, 0.0).is_some()) {
        times(img, x, y, f);
    }
    placed.bounds()
}

/// The colours of the pixel at `x`, `y` times `f`, its alpha as it was.
fn times(img: &mut DynamicImage, x: u32, y: u32, f: [f32; 3]) {
    fn each<S: Copy + Into<f32>>(p: &mut [S], f: [f32; 3], back: fn(f32) -> S) {
        for (v, k) in p.iter_mut().zip(f) {
            *v = back((*v).into() * k);
        }
    }
    match img {
        DynamicImage::ImageRgb8(b) => each(&mut b.get_pixel_mut(x, y).0, f, |v| v.round() as u8),
        DynamicImage::ImageRgba8(b) => each(&mut b.get_pixel_mut(x, y).0, f, |v| v.round() as u8),
        DynamicImage::ImageRgb16(b) => each(&mut b.get_pixel_mut(x, y).0, f, |v| v.round() as u16),
        DynamicImage::ImageRgba16(b) => each(&mut b.get_pixel_mut(x, y).0, f, |v| v.round() as u16),
        DynamicImage::ImageRgb32F(b) => each(&mut b.get_pixel_mut(x, y).0, f, |v| v),
        DynamicImage::ImageRgba32F(b) => each(&mut b.get_pixel_mut(x, y).0, f, |v| v),
        _ => {}
    }
}

/// The cover box solid in the pixels of the result: every pixel it touches even in part, opaque,
/// no soft edge, so nothing of what was under it is left. Returns its box, left, top, right,
/// bottom.
fn cover(img: &mut DynamicImage, area: &Area, angle: f32, corner: (f32, f32), [r, g, b]: [u8; 3]) -> [f32; 4] {
    // Its angle in the result, exactly upright when it is within a thousandth of a degree.
    let mut rot = area.rot + angle;
    if (rot / 90.0 - (rot / 90.0).round()).abs() * 90.0 < 1e-3 {
        rot = (rot / 90.0).round() * 90.0;
    }
    let placed = Placed::new(area, angle, corner, rot);
    // A pixel touches the box when they overlap along its sides too (along x and y the loop's
    // range sees to it); `reach` is half a pixel measured along a side of the box.
    let reach = 0.5 * (placed.cos.abs() + placed.sin.abs());
    let (xs, ys) = placed.range(img);
    for (x, y) in pixels(xs, ys).filter(|&(x, y)| placed.inside(x, y, reach).is_some()) {
        img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
    }
    placed.bounds()
}

/// The pixmap `p` (premultiplied) laid over `img` with its top left corner at `x0`, `y0`, in the
/// image's own depth; with `keep_alpha` the transparency of `img` stays as it was ("atop").
fn over(img: &mut DynamicImage, p: &tiny_skia::Pixmap, x0: u32, y0: u32, keep_alpha: bool) {
    let w = img.width();
    // As three channels, the alpha is not touched.
    let c = |n: usize| if keep_alpha { 3 } else { n };
    match img {
        DynamicImage::ImageRgb8(b) => blend(b, (3, 3), w, 255.0, |v| v as u8, p, x0, y0),
        DynamicImage::ImageRgba8(b) => blend(b, (4, c(4)), w, 255.0, |v| v as u8, p, x0, y0),
        DynamicImage::ImageRgb16(b) => blend(b, (3, 3), w, 65535.0, |v| v as u16, p, x0, y0),
        DynamicImage::ImageRgba16(b) => blend(b, (4, c(4)), w, 65535.0, |v| v as u16, p, x0, y0),
        DynamicImage::ImageRgb32F(b) => blend(b, (3, 3), w, 1.0, |v| v, p, x0, y0),
        DynamicImage::ImageRgba32F(b) => blend(b, (4, c(4)), w, 1.0, |v| v, p, x0, y0),
        other => {
            *other = DynamicImage::ImageRgba8(other.to_rgba8());
            over(other, p, x0, y0, keep_alpha);
        }
    }
}

/// "Over" of `p` on the samples (`stride` 3 or 4 a pixel, `channels` blended: 3 leaves the
/// alpha alone, `max` the largest value); `back` from a value already rounded to a sample.
#[allow(clippy::too_many_arguments)]
fn blend<S: Copy + Into<f32>>(data: &mut [S], (stride, channels): (usize, usize), width: u32, max: f32, back: fn(f32) -> S, p: &tiny_skia::Pixmap, x0: u32, y0: u32) {
    let round = |v: f32| if max > 1.0 { (v * max + 0.5).clamp(0.0, max) } else { v };
    for (i, px) in p.pixels().iter().enumerate() {
        let a = px.alpha() as f32 / 255.0;
        if a == 0.0 {
            continue;
        }
        let (x, y) = (x0 + i as u32 % p.width(), y0 + i as u32 / p.width());
        let at = (y as usize * width as usize + x as usize) * stride;
        let Some(dst) = data.get_mut(at..at + channels) else { continue };
        let below = if channels == 4 { dst[3].into() / max } else { 1.0 };
        let out = a + below * (1.0 - a);
        for (k, src) in [px.red(), px.green(), px.blue()].into_iter().enumerate() {
            let v = (src as f32 / 255.0 + dst[k].into() / max * below * (1.0 - a)) / out;
            dst[k] = back(round(v));
        }
        if channels == 4 {
            dst[3] = back(round(out));
        }
    }
}

fn is_float(img: &DynamicImage) -> bool {
    matches!(img, DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_))
}

fn is_deep(img: &DynamicImage) -> bool {
    matches!(img, DynamicImage::ImageRgb16(_) | DynamicImage::ImageRgba16(_) | DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA16(_))
}

/// Some pixel not opaque.
fn transparent(img: &DynamicImage) -> bool {
    match img {
        DynamicImage::ImageRgba8(b) => b.pixels().any(|p| p[3] < u8::MAX),
        DynamicImage::ImageLumaA8(b) => b.pixels().any(|p| p[1] < u8::MAX),
        DynamicImage::ImageRgba16(b) => b.pixels().any(|p| p[3] < u16::MAX),
        DynamicImage::ImageLumaA16(b) => b.pixels().any(|p| p[1] < u16::MAX),
        DynamicImage::ImageRgba32F(b) => b.pixels().any(|p| p[3] < 1.0),
        _ => false,
    }
}

#[cfg(test)]
mod placed_tests;
#[cfg(test)]
pub(crate) mod tests;
