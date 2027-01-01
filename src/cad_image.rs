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
/// once (audit 6.13), and every place shares it instead of a copy (audit M.1). One for the whole
/// file: the model and then each layout (`cad::Walk`) take it in turn, so a picture on several
/// sheets is read once and `MAX_BYTES` holds for the file (audit 15/12 M.1); `placed` and
/// `left_out` are of the sheet being drawn (`for_sheet`).
#[derive(Default)]
pub(crate) struct Pictures {
    /// By file, as its path next to the drawing in lower case (`key`): the picture, with its
    /// pixels, `None` when it is not one. A file named in several ways is read once.
    by: std::collections::HashMap<String, Option<(std::sync::Arc<str>, u64)>>,
    /// The names no file was found for.
    missing: std::collections::HashSet<String>,
    /// Pixels of the files decoded, whole (`MAX_DECODED`).
    decoded: u64,
    /// Bytes of the pictures kept by the file, and pixels of the pictures placed on the sheet,
    /// every place counted.
    bytes: usize,
    placed: u64,
    /// Pictures of the sheet beyond `MAX_BYTES` or `MAX_PLACED`, drawn as their frame (audit M.5).
    pub(crate) left_out: bool,
}

impl Pictures {
    /// The pictures of the file for one more sheet: nothing placed on it yet, nothing left out.
    pub(crate) fn for_sheet(self) -> Self {
        Pictures { placed: 0, left_out: false, ..self }
    }
}

/// Bytes of the different pictures of a file, its model and its layouts together (PNG in
/// base64), about 25 photos of 2048 pixels: the next ones are not read (audit 15/12 M.1, Piero:
/// for the whole file, not for each sheet). A sheet drawn holds two or three times as much (its
/// SVG, the pictures decoded), and so does every thumbnail of a drawing made at the same time;
/// 1 GiB before (audit 8/12 V8.1).
const MAX_BYTES: usize = 256 << 20;
/// Pixels of the pictures placed on a sheet, every place counted: the drawing decodes each place
/// again (resvg), about 100 million pixels a second [Inference, from audit M.5: 500 places of a
/// 512 × 512 picture, 1.3 s], so a sheet stays within about ten seconds: 238 places of a picture
/// of 2048 × 2048, 3814 of one of 512 × 512.
const MAX_PLACED: u64 = 1_000_000_000;
/// Pixels of the different pictures of a file decoded whole, before they are made smaller: 40
/// photos of 100 million pixels. Beyond, the next ones are not read, as past `MAX_BYTES`.
const MAX_DECODED: u64 = 4_000_000_000;

/// The picture of `r` as a base64 PNG, if its file is found and can be read; once for each
/// file (`seen`). `None` too beyond what the file may hold (`MAX_BYTES`) or a sheet may place
/// (`MAX_PLACED`), and for a file that is a model or another drawing, which is not even read (N24.1):
/// the picture is drawn as its frame, and `seen.left_out` says so.
pub(crate) fn picture(doc: &CadDocument, r: &RasterImage, sibling: Sibling, seen: &mut Pictures) -> Option<std::sync::Arc<str>> {
    let ObjectType::ImageDefinition(def) = doc.objects.get(&r.definition_handle?)? else { return None };
    let name = def.file_name.trim();
    let bare = name.rsplit(['/', '\\']).next()?;
    if crate::model::is_model(bare) || crate::cad::is_cad(bare) || seen.missing.contains(name) {
        return None;
    }
    let relative = !(name.starts_with(['/', '\\']) || name.contains(':'));
    let mut p = None;
    for file in relative.then_some(name).into_iter().chain([bare]) {
        if let Some(had) = seen.by.get(&key(file)) {
            p = Some(had.clone());
        } else if seen.bytes >= MAX_BYTES || seen.decoded >= MAX_DECODED || seen.placed >= MAX_PLACED {
            seen.left_out = true;
            return None;
        } else if let Some(bytes) = sibling(file) {
            let made = made(&bytes, bare, &mut seen.decoded).map(|(png, pixels)| (std::sync::Arc::<str>::from(png), pixels));
            seen.bytes += made.as_ref().map_or(0, |(png, _)| png.len());
            seen.by.insert(key(file), made.clone());
            p = Some(made);
        }
        if p.is_some() {
            break;
        }
    }
    let Some(p) = p else {
        seen.missing.insert(name.to_string());
        return None;
    };
    let (png, pixels) = p?;
    if seen.placed + pixels > MAX_PLACED {
        seen.left_out = true;
        return None;
    }
    seen.placed += pixels;
    Some(png)
}

/// A file next to the drawing, in whatever way it is named: AutoCAD's names have no case.
fn key(file: &str) -> String {
    crate::model::sibling_path("", file).unwrap_or_else(|| file.to_string()).to_lowercase()
}

/// The picture in `bytes`, of the file `bare`, as a base64 PNG, with its pixels; those decoded
/// added to `decoded`.
fn made(bytes: &[u8], bare: &str, decoded: &mut u64) -> Option<(String, u64)> {
    let img = crate::decode::decode_full(bytes, bare).ok()?;
    *decoded += u64::from(img.width()) * u64::from(img.height());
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
pub(crate) mod tests {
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

    /// Places of a picture of `SIDE` × `SIDE` within `MAX_PLACED` (238).
    pub(crate) const FIT_LARGE: u32 = (super::MAX_PLACED / (super::SIDE as u64 * super::SIDE as u64)) as u32;

    /// A made-up picture of `SIDE` × `SIDE` pixels, one colour, as a PNG.
    pub(crate) fn large_png() -> Vec<u8> {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(super::SIDE, super::SIDE, image::Rgba([200, 30, 30, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    }

    /// A DXF with `places` places of the picture "logo.png".
    pub(crate) fn placed(places: u32) -> Vec<u8> {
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
        let png = large_png();
        let next = |n: &str| (n == "logo.png").then(|| png.clone());
        let fit = FIT_LARGE as usize;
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

    /// A DXF whose model places the pictures `model` and whose layouts, by name, place theirs on
    /// the sheet (paper space, out of any window); one definition for each file.
    pub(crate) fn sheets_placing(model: &[&str], layouts: &[(&str, &[&str])]) -> Vec<u8> {
        use acadrust::entities::{EntityType, RasterImage};
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let mut defs = std::collections::HashMap::new();
        let mut place = |doc: &mut acadrust::CadDocument, file: &str, x: f64| {
            let h = *defs.entry(file.to_string()).or_insert_with(|| {
                let h = doc.allocate_handle();
                let mut def = ImageDefinition::new(file);
                def.handle = h;
                doc.objects.insert(h, ObjectType::ImageDefinition(def));
                h
            });
            let mut r = RasterImage::new(file, acadrust::types::Vector3::new(x, 0.0, 0.0), 10.0, 10.0);
            r.definition_handle = Some(h);
            EntityType::RasterImage(r)
        };
        for (i, file) in model.iter().enumerate() {
            let e = place(&mut doc, file, i as f64 * 20.0);
            doc.add_entity(e).unwrap();
        }
        for (name, files) in layouts {
            doc.add_layout(name).unwrap();
            for (i, file) in files.iter().enumerate() {
                let e = place(&mut doc, file, i as f64 * 20.0);
                doc.add_entity_to_layout(e, name).unwrap();
            }
        }
        acadrust::DxfWriter::new(&doc).write_to_vec().unwrap()
    }

    /// A made-up picture of 2 × 2 pixels, as a PNG.
    fn tiny_png() -> Vec<u8> {
        let mut png = Vec::new();
        image::RgbaImage::new(2, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    }

    /// The pictures of a sheet, by where their PNG is kept.
    fn kept(d: &crate::cad::Drawing) -> Vec<*const u8> {
        d.items.iter().filter_map(|i| if let crate::cad::Item::Image { png, .. } = i { Some(png.as_ptr()) } else { None }).collect()
    }

    /// Audit 15/12 M.1: every layout had a cache of its own, so a picture on the model and on the
    /// sheet of three layouts was read, decoded and kept four times, and the cap of 256 MiB held for
    /// each sheet. The same picture in the model and in three layouts: one read, one copy.
    #[test]
    fn m1_a_picture_on_every_sheet_is_read_once() {
        let dxf = sheets_placing(&["logo.png"], &[("A", &["logo.png"]), ("B", &["logo.png"]), ("C", &["logo.png"])]);
        let png = tiny_png();
        let asked = std::cell::Cell::new(0);
        let next = |n: &str| {
            let logo = n == "logo.png";
            asked.set(asked.get() + usize::from(logo));
            logo.then(|| png.clone())
        };
        let d = crate::cad::read_with(&dxf, "a.dxf", &next).unwrap();
        assert_eq!(d.sheets.len(), 3, "layouts");
        let mut all = kept(&d);
        for (name, s) in &d.sheets {
            assert_eq!(kept(s).len(), 1, "pictures on the sheet of {name}");
            all.extend(kept(s));
        }
        assert_eq!(asked.get(), 1, "reads of a picture on the model and on three sheets");
        all.dedup();
        assert_eq!(all.len(), 1, "copies of the picture in the model and the sheets");
    }

    /// Audit 15/12 M.1: with the bytes of the file's pictures already at `MAX_BYTES` after the
    /// model, no sheet reads another file: its picture is drawn as its frame, and that sheet says so.
    /// A picture the file already has is still drawn, and a sheet drawing only those says nothing,
    /// even when the model left pictures out and placed all it could.
    #[test]
    fn m1_no_sheet_reads_past_the_bytes_of_the_file() {
        let dxf = sheets_placing(&["logo.png"], &[("A", &["logo.png"]), ("B", &["other.png"])]);
        let doc = acadrust::DxfReader::from_reader(std::io::Cursor::new(dxf)).and_then(|r| r.read()).unwrap();
        let (layers, index) = crate::cad_layers::table(&doc);
        let fonts = std::rc::Rc::new(std::collections::HashMap::new());
        let logo: std::sync::Arc<str> = "made-up base64 of logo.png, for the tests".into();
        let mut file = super::Pictures { bytes: super::MAX_BYTES, placed: super::MAX_PLACED, left_out: true, ..Default::default() };
        file.by.insert("logo.png".into(), Some((logo.clone(), 4)));
        let asked = std::cell::Cell::new(0);
        let next = |_: &str| {
            asked.set(asked.get() + 1);
            Some(tiny_png())
        };
        let mut spent = crate::cad::Spent::default();
        let sheets = crate::cad_layout::sheets(&doc, &next, &fonts, (&layers[..], &std::rc::Rc::new(index)), &mut spent, &mut file);
        let names: Vec<&str> = sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        assert_eq!(asked.get(), 0, "files read past the bytes of the file");
        assert_eq!((kept(&sheets[0].1), sheets[0].1.pictures_left_out), (vec![logo.as_ptr()], false), "the sheet with the picture the file has");
        assert_eq!((kept(&sheets[1].1).len(), sheets[1].1.pictures_left_out), (0, true), "the sheet with a picture past the bytes");
    }

    #[test]
    fn the_unit_square_lands_on_the_corners() {
        // A picture from (10, 50) to (30, 40) in pixels (y down): top-left (10, 40).
        let m = super::matrix([(10.0, 50.0), (30.0, 50.0), (30.0, 40.0), (10.0, 40.0)]);
        assert_eq!(m, [20.0, 0.0, 0.0, 10.0, 10.0, 40.0]);
    }

    /// A made-up DXF with `places` pictures, each from its own file `p<i % files>.png`.
    fn spread(places: u32, files: u32) -> Vec<u8> {
        use acadrust::entities::{EntityType, RasterImage};
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        let defs: Vec<_> = (0..files)
            .map(|i| {
                let h = doc.allocate_handle();
                let mut def = ImageDefinition::new(format!("p{i}.png"));
                def.handle = h;
                doc.objects.insert(h, ObjectType::ImageDefinition(def));
                (format!("p{i}.png"), h)
            })
            .collect();
        for i in 0..places {
            let (name, h) = &defs[(i % files) as usize];
            let at = acadrust::types::Vector3::new(f64::from(i % 200) * 2.0, f64::from(i / 200) * 2.0, 0.0);
            let mut r = RasterImage::new(name, at, 1.0, 1.0);
            r.definition_handle = Some(*h);
            doc.add_entity(EntityType::RasterImage(r)).unwrap();
        }
        acadrust::DxfWriter::new(&doc).write_to_vec().unwrap()
    }

    /// NV (doubts of 16/12, other 9; 16/12 CQI): `cad_svg::options` looked for each picture placed
    /// among all those kept one by one: a made-up drawing of 4000 different tiny pictures, each
    /// placed once, looked at 7 998 000 of them, and the time to draw grew as the square of the
    /// pictures (16 000: 1.1 s, 64 000: 17.7 s on a desktop PC, against 0.2 and 0.6 s for as many
    /// places of one picture: `nv_many_tiny_pictures`). 1000 different pictures: each found with a
    /// few looks.
    #[test]
    fn a_picture_is_found_without_looking_at_all_the_others() {
        let pngs: Vec<Vec<u8>> = (0..1_000u32)
            .map(|i| {
                let mut png = Vec::new();
                let [_, r, g, b] = i.to_be_bytes();
                image::RgbaImage::from_pixel(1, 1, image::Rgba([r, g, b, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
                png
            })
            .collect();
        let next = |n: &str| n.strip_prefix('p')?.strip_suffix(".png")?.parse::<usize>().ok().and_then(|i| pngs.get(i)).cloned();
        let d = crate::cad::read_with(&spread(1_000, 1_000), "a.dxf", &next).unwrap();
        crate::cad_svg::COMPARED.with(|n| n.set(0));
        crate::decode::cad_render(&d, 512, None).unwrap();
        let looked = crate::cad_svg::COMPARED.with(std::cell::Cell::get);
        assert!(looked <= 4 * 1_000, "pictures kept looked at to place 1000 different ones: {looked}");
    }

    /// NV (doubts of 16/12, other 9): `cad_svg::options` finds a picture among those kept one by
    /// one, for every place (`kept.iter().find`). A measure, not a check: a made-up drawing with N
    /// different tiny pictures (1 × 1, each of its own colour), each placed once, against the
    /// same N places of one picture; the time to read it (`cad::read_with`) and to draw it as the
    /// viewer does (`decode::cad_render`, 2048 pixels).
    /// `cargo test --release nv_many_tiny_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "a measure for NV other 9 (doubts of 16/12)"]
    fn nv_many_tiny_pictures() {
        let pngs: Vec<Vec<u8>> = (0..64_000u32)
            .map(|i| {
                let mut png = Vec::new();
                let [_, r, g, b] = i.to_be_bytes();
                image::RgbaImage::from_pixel(1, 1, image::Rgba([r, g, b, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
                png
            })
            .collect();
        let next = |n: &str| n.strip_prefix('p')?.strip_suffix(".png")?.parse::<usize>().ok().and_then(|i| pngs.get(i)).cloned();
        for n in [4_000, 8_000, 16_000, 32_000, 64_000] {
            for files in [1, n] {
                let dxf = spread(n, files);
                let t = std::time::Instant::now();
                let d = crate::cad::read_with(&dxf, "a.dxf", &next).unwrap();
                let read = t.elapsed();
                let t = std::time::Instant::now();
                crate::decode::cad_render(&d, 2048, None).unwrap();
                println!("{n} places of {files} pictures: read {read:.2?}, drawn {:.2?}", t.elapsed());
            }
        }
    }
}
