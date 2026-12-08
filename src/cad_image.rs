//! Pictures attached to a CAD drawing (IMAGE entities): the file they name, looked for next to
//! the drawing (by its relative path, then by its bare name: drawings keep absolute paths of the
//! computer they were made on), made smaller and kept as PNG for the drawing's SVG.
// ponytail: brightness, contrast, fade and clipping outlines of the picture not applied

use acadrust::entities::RasterImage;
use acadrust::objects::ObjectType;
use acadrust::CadDocument;
use base64::Engine;

use crate::cad_geom::P;
use crate::model::Sibling;

/// Long side of a picture in the drawing: enough for the 4096-pixel view.
const SIDE: u32 = 2048;

/// No files next to the drawing (tests, *Convert and resize*).
pub(crate) fn none(_: &str) -> Option<Vec<u8>> {
    None
}

/// The pictures of a drawing made so far, by the file their definition names: one placed several
/// times (a logo in a block, or several definitions of one file) is read, decoded and made PNG
/// once (audit 6.13), and every place shares it instead of a copy (audit M.1). Each sheet drawn
/// (`cad::Walk`) has its own.
#[derive(Default)]
pub(crate) struct Pictures {
    /// By file: the picture, with its pixels.
    by: std::collections::HashMap<String, Option<(std::sync::Arc<str>, u64)>>,
    /// Bytes of the pictures kept, and pixels of the pictures placed, every place counted.
    bytes: usize,
    placed: u64,
    /// Pictures beyond `MAX_BYTES` or `MAX_PLACED`, drawn as their frame (audit M.5).
    pub(crate) left_out: bool,
}

/// Bytes of the different pictures of a sheet (PNG in base64), about 25 photos of 2048 pixels:
/// the next ones are not read. A sheet drawn holds two or three times as much (its SVG, the
/// pictures decoded), and so does every thumbnail of a drawing made at the same time; 1 GiB before
/// (audit 8/12 V8.1).
const MAX_BYTES: usize = 256 << 20;
/// Pixels of the pictures placed on a sheet, every place counted: the drawing decodes each place
/// again (resvg), about 100 million pixels a second [Inference, from audit M.5: 500 places of a
/// 512 × 512 picture, 1.3 s], so a sheet stays within about ten seconds: 238 places of a picture
/// of 2048 × 2048, 3814 of one of 512 × 512.
const MAX_PLACED: u64 = 1_000_000_000;

/// The picture of `r` as a base64 PNG, if its file is found and can be read; once for each
/// file (`seen`). `None` too beyond what a sheet may hold (`MAX_BYTES`, `MAX_PLACED`): the
/// picture is drawn as its frame, and `seen.left_out` says so.
pub(crate) fn picture(doc: &CadDocument, r: &RasterImage, sibling: Sibling, seen: &mut Pictures) -> Option<std::sync::Arc<str>> {
    let ObjectType::ImageDefinition(def) = doc.objects.get(&r.definition_handle?)? else { return None };
    let name = def.file_name.trim();
    let p = match seen.by.get(name) {
        Some(p) => p.clone(),
        None if seen.bytes >= MAX_BYTES => {
            seen.left_out = true;
            return None;
        }
        None => {
            let p: Option<(std::sync::Arc<str>, u64)> = made(name, sibling).map(|(png, pixels)| (png.into(), pixels));
            seen.bytes += p.as_ref().map_or(0, |(png, _)| png.len());
            seen.by.insert(name.to_string(), p.clone());
            p
        }
    };
    let (png, pixels) = p?;
    if seen.placed + pixels > MAX_PLACED {
        seen.left_out = true;
        return None;
    }
    seen.placed += pixels;
    Some(png)
}

/// The picture of the file `name` as a base64 PNG, with its pixels.
fn made(name: &str, sibling: Sibling) -> Option<(String, u64)> {
    let bare = name.rsplit(['/', '\\']).next()?;
    let relative = !(name.starts_with(['/', '\\']) || name.contains(':'));
    let bytes = relative.then(|| sibling(name)).flatten().or_else(|| sibling(bare))?;
    let img = crate::decode::decode_full(&bytes, bare).ok()?;
    let img = if img.width().max(img.height()) > SIDE { img.thumbnail(SIDE, SIDE) } else { img };
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some((base64::engine::general_purpose::STANDARD.encode(png), u64::from(img.width()) * u64::from(img.height())))
}

/// Bytes a pixel of a picture decoded whole for a drawing (`decode_full`, then made smaller):
/// four bytes and the decoder's copies, as `thumb_memory`'s other formats (2.3 times).
const DECODED: u64 = 10;
/// Bytes a pixel of a picture made smaller (at most `SIDE` × `SIDE`) kept until its sheet is drawn:
/// its PNG in base64 in the drawing and again in the SVG (at most 5.4 each, noise), and its pixels
/// in the tree drawn (4).
const KEPT: u64 = 16;

/// The memory a picture next to a drawing takes while a thumbnail of the drawing is made (audit
/// 8/12 V8.1), from its header: its file, its decoding whole, what is kept until the sheet is
/// drawn; for a format whose header is not read, the thumbnail's own estimate and the most kept.
/// `None` for a file that is not a picture (a font, a drawing referenced).
pub(crate) fn memory(bytes: &[u8], name: &str) -> Option<u64> {
    let most = u64::from(SIDE) * u64::from(SIDE);
    let Some(h) = crate::decode::header(bytes, name) else {
        return crate::decode::is_image(name).then(|| crate::thumb_memory::estimate(bytes, name).saturating_add(most * KEPT));
    };
    let px = u64::from(h.size[0]) * u64::from(h.size[1]);
    let own = (bytes.len() as u64).saturating_add(px.saturating_mul(DECODED)).saturating_add(px.min(most) * KEPT);
    Some(own.max(crate::thumb_memory::estimate(bytes, name)))
}

/// The SVG `matrix` that puts a 1×1 picture (y down) on its corners in the picture's pixels:
/// bottom-left, bottom-right, top-right, top-left.
pub(crate) fn matrix(c: [(f64, f64); 4]) -> [f64; 6] {
    let (tl, tr, bl) = (c[3], c[2], c[0]);
    [tr.0 - tl.0, tr.1 - tl.1, bl.0 - tl.0, bl.1 - tl.1, tl.0, tl.1]
}

/// Corners of the picture in drawing units, as `RasterImage::corners`.
pub(crate) fn corners(r: &RasterImage) -> [P; 4] {
    r.corners().map(|v| [v.x, v.y])
}

#[cfg(test)]
mod tests {
    /// Audit 6.13: a picture placed several times (a logo in a block) was read, decoded and made
    /// PNG again for each place. Three places of one picture: one read of its file.
    #[test]
    fn audit_6_13_picture_read_once() {
        use acadrust::entities::{EntityType, RasterImage};
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let h = doc.allocate_handle();
        let mut def = ImageDefinition::new("logo.png");
        def.handle = h;
        doc.objects.insert(h, ObjectType::ImageDefinition(def));
        for i in 0..3 {
            let mut r = RasterImage::new("logo.png", acadrust::types::Vector3::new(f64::from(i) * 20.0, 0.0, 0.0), 10.0, 10.0);
            r.definition_handle = Some(h);
            doc.add_entity(EntityType::RasterImage(r)).unwrap();
        }
        let dxf = acadrust::DxfWriter::new(&doc).write_to_vec().unwrap();
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let asked = std::cell::Cell::new(0);
        let next = |n: &str| {
            let logo = n == "logo.png";
            asked.set(asked.get() + usize::from(logo));
            logo.then(|| png.clone())
        };
        let d = crate::cad::read_with(&dxf, "a.dxf", &next).unwrap();
        assert_eq!(d.items.iter().filter(|i| matches!(i, crate::cad::Item::Image { .. })).count(), 3);
        assert_eq!(asked.get(), 1, "reads of a picture placed three times");
    }

    /// Audit M.1: a picture placed many times was copied whole (its PNG in base64, up to
    /// 2048 × 2048) into every place and written again into the SVG for every place: 500 places
    /// of a 1 MB picture took 1.9 GB. Two definitions of the same file, placed 30 times: one copy
    /// of the picture in the drawing and one in its SVG.
    #[test]
    fn a_picture_placed_many_times_is_kept_once() {
        use acadrust::entities::{EntityType, RasterImage};
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let defs: Vec<_> = (0..2)
            .map(|_| {
                let h = doc.allocate_handle();
                let mut def = ImageDefinition::new("logo.png");
                def.handle = h;
                doc.objects.insert(h, ObjectType::ImageDefinition(def));
                h
            })
            .collect();
        for i in 0..30 {
            let mut r = RasterImage::new("logo.png", acadrust::types::Vector3::new(f64::from(i) * 20.0, 0.0, 0.0), 10.0, 10.0);
            r.definition_handle = Some(defs[i as usize % 2]);
            doc.add_entity(EntityType::RasterImage(r)).unwrap();
        }
        let dxf = acadrust::DxfWriter::new(&doc).write_to_vec().unwrap();
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let next = |n: &str| (n == "logo.png").then(|| png.clone());
        let d = crate::cad::read_with(&dxf, "a.dxf", &next).unwrap();
        let mut kept: Vec<*const u8> = d.items.iter().filter_map(|i| if let crate::cad::Item::Image { png, .. } = i { Some(png.as_ptr()) } else { None }).collect();
        assert_eq!(kept.len(), 30);
        kept.sort_unstable();
        kept.dedup();
        assert_eq!(kept.len(), 1, "copies of the picture in the drawing");
        assert_eq!(d.svg(256, 1.0).unwrap().matches("base64,").count(), 1, "copies of the picture in the SVG");
    }

    /// A DXF with `places` places of the picture "logo.png".
    fn placed(places: u32) -> Vec<u8> {
        use acadrust::entities::{EntityType, RasterImage};
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let h = doc.allocate_handle();
        let mut def = ImageDefinition::new("logo.png");
        def.handle = h;
        doc.objects.insert(h, ObjectType::ImageDefinition(def));
        for i in 0..places {
            let mut r = RasterImage::new("logo.png", acadrust::types::Vector3::new(f64::from(i) * 20.0, 0.0, 0.0), 10.0, 10.0);
            r.definition_handle = Some(h);
            doc.add_entity(EntityType::RasterImage(r)).unwrap();
        }
        acadrust::DxfWriter::new(&doc).write_to_vec().unwrap()
    }

    /// Audit M.5: a large picture placed many times was decoded again at every place while the
    /// drawing was drawn, for seconds or minutes. Beyond `MAX_PLACED` pixels placed the next
    /// places are drawn as their frame, and the drawing says so; below, all of them as before.
    #[test]
    fn m5_places_beyond_the_cap_drawn_as_frames() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(super::SIDE, super::SIDE, image::Rgba([200, 30, 30, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let next = |n: &str| (n == "logo.png").then(|| png.clone());
        let fit = (super::MAX_PLACED / u64::from(super::SIDE * super::SIDE)) as usize;
        let images = |d: &crate::cad::Drawing| d.items.iter().filter(|i| matches!(i, crate::cad::Item::Image { .. })).count();
        let d = crate::cad::read_with(&placed(fit as u32), "a.dxf", &next).unwrap();
        assert_eq!((images(&d), d.pictures_left_out), (fit, false), "{fit} places, within the cap");
        let d = crate::cad::read_with(&placed(fit as u32 + 30), "a.dxf", &next).unwrap();
        assert_eq!(images(&d), fit, "pictures drawn of {} places", fit + 30);
        assert_eq!(d.items.len(), fit + 30, "a frame for each place left out");
        assert!(d.pictures_left_out, "the drawing does not say that pictures were left out");
    }

    /// Audit M.5: thousands of different pictures were each read, decoded and kept. Beyond
    /// `MAX_BYTES` of pictures kept the next files are not even read.
    #[test]
    fn m5_no_file_read_beyond_the_bytes() {
        use acadrust::entities::RasterImage;
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let h = doc.allocate_handle();
        let mut def = ImageDefinition::new("other.png");
        def.handle = h;
        doc.objects.insert(h, ObjectType::ImageDefinition(def));
        let mut r = RasterImage::new("other.png", acadrust::types::Vector3::new(0.0, 0.0, 0.0), 10.0, 10.0);
        r.definition_handle = Some(h);
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let asked = std::cell::Cell::new(0);
        let next = |_: &str| {
            asked.set(asked.get() + 1);
            Some(png.clone())
        };
        let mut seen = super::Pictures::default();
        assert!(super::picture(&doc, &r, &next, &mut seen).is_some() && !seen.left_out);
        let mut full = super::Pictures { bytes: super::MAX_BYTES, ..Default::default() };
        asked.set(0);
        assert!(super::picture(&doc, &r, &next, &mut full).is_none());
        assert_eq!(asked.get(), 0, "a file read beyond the bytes");
        assert!(full.left_out);
    }

    /// Audit 8/12 V8.1: up to 1 GiB of pictures was kept for a sheet, two or three times that while
    /// it was drawn, in the viewer and in every thumbnail made at the same time. Past 256 MiB of
    /// pictures kept, the next files are not read: drawn as their frame, as beyond `MAX_PLACED`.
    #[test]
    fn v8_1_no_file_read_past_256_mib() {
        use acadrust::entities::RasterImage;
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let h = doc.allocate_handle();
        let mut def = ImageDefinition::new("other.png");
        def.handle = h;
        doc.objects.insert(h, ObjectType::ImageDefinition(def));
        let mut r = RasterImage::new("other.png", acadrust::types::Vector3::new(0.0, 0.0, 0.0), 10.0, 10.0);
        r.definition_handle = Some(h);
        let asked = std::cell::Cell::new(0);
        let next = |_: &str| {
            asked.set(asked.get() + 1);
            None
        };
        let mut full = super::Pictures { bytes: 256 << 20, ..Default::default() };
        assert!(super::picture(&doc, &r, &next, &mut full).is_none());
        assert_eq!(asked.get(), 0, "a file read past 256 MiB of pictures");
        assert!(full.left_out);
    }

    #[test]
    fn the_unit_square_lands_on_the_corners() {
        // A picture from (10, 50) to (30, 40) in pixels (y down): top-left (10, 40).
        let m = super::matrix([(10.0, 50.0), (30.0, 50.0), (30.0, 40.0), (10.0, 40.0)]);
        assert_eq!(m, [20.0, 0.0, 0.0, 10.0, 10.0, 40.0]);
    }
}
