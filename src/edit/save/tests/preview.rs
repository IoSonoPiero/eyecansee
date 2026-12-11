//! The preview of a save is the file written: resized pictures, pasted pieces, turned objects,
//! filters and brightness and contrast.

use super::*;

/// Issue #58: where filters and a highlighter overlap, the screen (the photo, with the previews
/// made by `photo::refresh_layers` drawn over it by `render`) is the saved file: each filter over
/// those before it, the highlighter over all of them, whatever their order in the list.
#[test]
fn preview_is_the_file() {
    use crate::edit::filter::Filter;
    let photo = motif();
    let mut doc = Doc::new(64, 48, None);
    let area = |x, w| Area { centre: Pt::new(x, 0.0), w, h: 20.0, rot: 0.0 };
    let filter = |x, w, filter, amount| obj(Shape::Filter { area: area(x, w), filter, amount, preview: Default::default() }, Style::default());
    doc.objects = vec![
        filter(-8.0, 24.0, Filter::Gray, 0.0),
        obj(Shape::Highlight { area: area(6.0, 24.0), preview: Default::default() }, Style { opacity: 0.6, ..Style::highlighter() }),
        filter(0.0, 16.0, Filter::Brightness, 40.0),
        // A negative contrast changes the colours only: its preview was see-through (audit 5.4).
        filter(20.0, 12.0, Filter::Contrast, -50.0),
    ];
    // At full size, as the file.
    assert_eq!(crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0), 4);
    assert_eq!(crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0), 0, "made once");
    let mut screen = photo.clone();
    doc.edit().apply(&mut screen);
    let drawn = render::render(&doc, (64, 48), &View { x: 0.0, y: 0.0, w: 64, h: 48, scale: 1.0 }, &options()).unwrap();
    over(&mut screen, &drawn, 0, 0, false);
    let file = result(&doc, &Original::with_meta(photo.clone(), &[]), &options());
    let (screen, file) = (screen.to_rgba8(), file.to_rgba8());
    for (x, y, a) in screen.enumerate_pixels() {
        let b = file.get_pixel(x, y);
        assert!(a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) <= 2), "at {x},{y}: screen {a:?}, file {b:?}");
    }
    // Where the three overlap the file is not the highlighter on the photo alone.
    let alone = |c: u8, k: usize| (c as f32 * crate::edit::photo::highlight_factor([255, 230, 0], 0.6)[k]).round() as u8;
    let (p, f) = (photo.get_pixel(30, 24), file.get_pixel(30, 24));
    assert!((0..3).any(|k| alone(p[k], k).abs_diff(f[k]) > 20), "{p:?} {f:?}");
}

/// Resize (#114): a phone JPEG halved with a cover box on it is saved at half its size, the box
/// halved with it, the EXIF with the new size and the rest kept; a plain JPEG turned and resized
/// is not the quick lossless turn (it would keep the old size).
#[test]
fn resized_with_the_objects() {
    use crate::batch::Filter;
    use crate::edit::resize::resized;
    let img = motif();
    let thumb = file(&DynamicImage::ImageRgb8(RgbImage::from_fn(16, 12, |x, y| Rgb([(x * 15) as u8, (y * 20) as u8, 7]))), Format::Jpeg, false);
    let bytes = motion_photo(&img, &thumb);
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(cover_at(0.0, 0.0, 32.0, 24.0));
    let doc = resized(&doc, (64, 48), (64, 48), (32, 24), Filter::Lanczos3);
    let out = saved(&bytes, "a.jpg", &doc);
    let back = crate::decode::decode_full(&out.data, "x.jpg").unwrap();
    assert_eq!(back.dimensions(), (32, 24));
    // The box now 8..24 × 6..18.
    for (x, y) in [(10, 8), (16, 12), (22, 16)] {
        let p = back.get_pixel(x, y);
        assert!(p[0] < 40 && p[1] < 40 && p[2] > 200, "at {x},{y}: {p:?}");
    }
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(&out.data)).unwrap();
    let get = |tag| exif.get_field(tag, In::PRIMARY).and_then(|f| f.value.get_uint(0));
    assert_eq!((get(Tag::PixelXDimension), get(Tag::PixelYDimension)), (Some(32), Some(24)));
    assert!(exif.get_field(Tag::Make, In::PRIMARY).is_some());
    assert!(String::from_utf8_lossy(&out.data).contains("<rdf:li>Ann</rdf:li>"), "author kept");
    let plain = file(&img, Format::Jpeg, false);
    assert!(crate::save_back::can_turn_in_place(&plain, "a.jpg"));
    let mut doc = Doc::new(64, 48, None);
    doc.turned(Op::Cw);
    let doc = resized(&doc, (64, 48), (64, 48), (24, 32), Filter::Bilinear);
    let out = saved(&plain, "a.jpg", &doc);
    assert!(out.lossy);
    assert_eq!(crate::decode::decode_full(&out.data, "x.jpg").unwrap().dimensions(), (24, 32));
}

/// A picture of a format not written back (its copy is a PNG when it has pixels not opaque, a
/// JPEG otherwise), saved at another size from the photo not resampled yet: the one pixel not
/// opaque is lost in the smaller picture, and the file is still the PNG the Save window named.
#[test]
fn the_format_planned_when_the_resize_loses_the_transparency() {
    use crate::edit::resize::resized;
    let mut img = image::RgbaImage::from_pixel(64, 48, image::Rgba([10, 20, 30, 255]));
    img.put_pixel(5, 5, image::Rgba([10, 20, 30, 254]));
    let original = Original::with_meta(DynamicImage::ImageRgba8(img), &[]);
    let doc = resized(&Doc::new(64, 48, None), (64, 48), (64, 48), (32, 24), crate::batch::Filter::Bilinear);
    let out = save(&doc, &original, &[], "a.psd", "edited", &[], &options()).unwrap();
    assert_eq!(out.name, "a (edited).png");
    assert_eq!(image::guess_format(&out.data).ok(), Some(image::ImageFormat::Png), "the file made is not what its name says");
}

/// Resize (#114) of an Ultra HDR photo: still HDR, the gain map resized with it (half the photo,
/// as it was), also in Save in another format (`ultrahdr::Source`).
#[test]
fn resized_ultra_hdr() {
    use crate::edit::resize::resized;
    let bytes = crate::ultrahdr::tests::sample(64, 32);
    let doc = resized(&Doc::new(64, 32, None), (64, 32), (64, 32), (32, 16), crate::batch::Filter::Lanczos3);
    let out = saved(&bytes, "a.jpg", &doc);
    let (photo, gain) = crate::ultrahdr::split(&out.data).expect("still Ultra HDR");
    let dims = |b: &[u8]| image::load_from_memory(b).unwrap().dimensions();
    assert_eq!((dims(photo), dims(gain)), ((32, 16), (16, 8)));
    let original = Original::with_meta(crate::decode::decode_full(&bytes, "a.jpg").unwrap(), &bytes);
    let (image, holes) = result_with_holes(&doc, &original, &options());
    let source = crate::ultrahdr::Source::of(std::sync::Arc::new(bytes), vec![doc.edit()], holes).unwrap().sized(doc.scale.map(|s| (s.w, s.h)));
    let out = source.write(&image, &Options::default()).unwrap();
    let (photo, gain) = crate::ultrahdr::split(&out).expect("still Ultra HDR");
    assert_eq!((dims(photo), dims(gain)), ((32, 16), (16, 8)));
}

/// A pasted piece (`edit::patch`) half red on the left, half blue on the right.
fn piece() -> crate::edit::doc::Pixels {
    crate::edit::doc::Pixels::new(image::RgbaImage::from_fn(8, 4, |x, _| if x < 4 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) }))
}

fn patch_doc(area: Area, mirrored: bool, opacity: f32) -> Doc {
    let mut doc = Doc::new(64, 48, None);
    doc.objects = vec![obj(Shape::Patch { area, pixels: piece(), mirrored }, Style { opacity, ..Style::default() })];
    doc
}

/// A pasted piece mirrored shows its right half on the left; turned, mirrored, sized and back
/// many times it is saved as at the start, pixel for pixel: drawn each time from the pixels
/// pasted, never from a result already resampled.
#[test]
fn pasted_piece_from_its_pixels() {
    use crate::edit::{patch, turn};
    let original = Original::with_meta(motif(), &[]);
    let area = Area { centre: Pt::new(0.0, 0.0), w: 24.0, h: 12.0, rot: 0.0 };
    let red = |p: &image::Rgba<u8>| p[0] > 200 && p[2] < 60;
    let blue = |p: &image::Rgba<u8>| p[2] > 200 && p[0] < 60;
    let plain = result(&patch_doc(area, false, 1.0), &original, &options()).to_rgba8();
    assert!(red(plain.get_pixel(24, 24)) && blue(plain.get_pixel(40, 24)));
    let (a, m) = patch::flipped(&area, false, true, 0.0);
    let mirrored = result(&patch_doc(a, m, 1.0), &original, &options()).to_rgba8();
    assert!(blue(mirrored.get_pixel(24, 24)) && red(mirrored.get_pixel(40, 24)));
    // Top to bottom, the halves stay where they were (left red, right blue).
    let (a, m) = patch::flipped(&area, false, false, 0.0);
    let upside = result(&patch_doc(a, m, 1.0), &original, &options()).to_rgba8();
    assert!(red(upside.get_pixel(24, 24)) && blue(upside.get_pixel(40, 24)));
    // Four quarter turns, the handle to 90° and back to 0° with Shift, larger and back, four flips.
    let (mut b, mut m) = (area, false);
    for _ in 0..4 {
        b = patch::quarter(&b, false);
    }
    b.rot = turn::turned_to(&b, Pt::new(30.0, 1.0), 0.0, true);
    assert_eq!(b.rot, 90.0);
    b.rot = turn::turned_to(&b, Pt::new(-1.0, -30.0), 0.0, true);
    b = patch::sized(&patch::sized(&b, 200.0, true, true), 24.0, true, true);
    for horizontal in [true, false, true, false] {
        (b, m) = patch::flipped(&b, m, horizontal, 0.0);
    }
    assert!(!m && b.rot.rem_euclid(360.0) == 0.0 && (b.w, b.h) == (24.0, 12.0), "{b:?}");
    assert_eq!(result(&patch_doc(b, m, 1.0), &original, &options()).to_rgba8(), plain);
}

/// The screen is the saved file for a piece turned by 30°, a quarter, mirrored and at 70%; and
/// the image turned a quarter with it shows the same piece turned with the image.
#[test]
fn pasted_piece_preview_is_the_file() {
    use crate::edit::patch;
    let photo = motif();
    let original = Original::with_meta(photo.clone(), &[]);
    let area = Area { centre: Pt::new(-6.0, 3.0), w: 24.0, h: 12.0, rot: 30.0 };
    let (a, m) = patch::flipped(&patch::quarter(&area, true), false, false, 0.0);
    let doc = patch_doc(a, m, 0.7);
    let mut screen = photo.clone();
    doc.edit().apply(&mut screen);
    let drawn = render::render(&doc, (64, 48), &View { x: 0.0, y: 0.0, w: 64, h: 48, scale: 1.0 }, &options()).unwrap();
    over(&mut screen, &drawn, 0, 0, false);
    let file = result(&doc, &original, &options()).to_rgba8();
    for (x, y, a) in screen.to_rgba8().enumerate_pixels() {
        let b = file.get_pixel(x, y);
        assert!(a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) <= 2), "at {x},{y}: screen {a:?}, file {b:?}");
    }
    // The whole image turned clockwise: the file is the one before, turned (but a few pixels on
    // the slanted edges of the piece, smoothed on another grid).
    let mut turned = doc.clone();
    turned.turned(Op::Cw);
    let after = result(&turned, &original, &options()).to_rgba8();
    let before = image::imageops::rotate90(&file);
    assert_eq!(after.dimensions(), before.dimensions());
    let off = after.pixels().zip(before.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 40)).count();
    assert!(off < 30, "{off} pixels differ");
}

/// Issue #137: objects turned by their handle are saved as the screen shows them, on an image
/// upright or straightened by a free angle: a cover box over the edge of the image, a blur, a
/// highlighter, a pixelate whose blocks turn with its box, a rectangle, and every other filter
/// and a step, which turn since 2026-12-10. Only the pixels on their
/// slanted edges, smoothed on another grid, may differ. The blur goes over the edge of the image,
/// by the empty corners on the straightened one (`filters_by_the_empty_corners`).
#[test]
fn turned_objects_preview_is_the_file() {
    use crate::edit::filter::Filter;
    let photo = motif();
    let original = Original::with_meta(photo.clone(), &[]);
    let at = |x, y, w, h, rot| Area { centre: Pt::new(x, y), w, h, rot };
    let filter = |area, filter, amount| obj(Shape::Filter { area, filter, amount, preview: Default::default() }, Style::default());
    for angle in [0.0, 7.0] {
        let objects = [
            ("pixelate", filter(at(6.0, -4.0, 24.0, 16.0, 35.0), Filter::Pixelate, 6.0), 10),
            ("blur", filter(at(28.0, 12.0, 16.0, 12.0, -20.0), Filter::Blur, 2.0), 10),
            ("highlighter", obj(Shape::Highlight { area: at(-10.0, 12.0, 20.0, 8.0, 25.0), preview: Default::default() }, Style { opacity: 0.6, ..Style::highlighter() }), 10),
            // The file covers every pixel the box touches even in part (nothing of what is under
            // it is left), the screen those it mostly covers: a ring round its slanted sides.
            ("cover", obj(Shape::Cover(at(-30.0, -10.0, 16.0, 10.0, 30.0)), Style { color: BLUE, ..Style::default() }), 40),
            ("rectangle", obj(Shape::Rect(at(-12.0, -12.0, 14.0, 8.0, -40.0)), Style { width: 2.0, ..Style::default() }), 10),
            // Since 2026-12-10 every filter turns, and the steps; over the squares of two pixels
            // in the middle of the motif: `turned_previews_as_sharp_as_the_file`.
            ("gray", filter(at(-24.0, -10.0, 8.0, 18.0, 30.0), Filter::Gray, 0.0), 10),
            ("sepia", filter(at(-24.0, 8.0, 8.0, 16.0, -35.0), Filter::Sepia, 0.0), 10),
            ("brightness", filter(at(-24.0, -6.0, 8.0, 18.0, 20.0), Filter::Brightness, 40.0), 10),
            ("contrast", filter(at(-24.0, 4.0, 8.0, 18.0, -15.0), Filter::Contrast, 60.0), 10),
            ("sharpen", filter(at(-24.0, 0.0, 8.0, 18.0, 25.0), Filter::Sharpen, 2.0), 10),
            ("step", obj(Shape::Step { area: at(4.0, 2.0, 20.0, 20.0, 40.0), n: 7 }, Style::default()), 10),
        ];
        for (name, o, most) in objects {
            let mut doc = Doc::new(64, 48, None);
            doc.angle = angle;
            doc.objects = vec![o];
            crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0);
            let mut screen = photo.clone();
            doc.edit().apply(&mut screen);
            let (w, h) = (screen.width(), screen.height());
            let drawn = render::render(&doc, (64, 48), &View { x: 0.0, y: 0.0, w, h, scale: 1.0 }, &options()).unwrap();
            over(&mut screen, &drawn, 0, 0, false);
            let file = result(&doc, &original, &options()).to_rgba8();
            let screen = screen.to_rgba8();
            assert_eq!(screen.dimensions(), file.dimensions());
            let off = screen.enumerate_pixels().filter(|(x, y, a)| a.0.iter().zip(file.get_pixel(*x, *y).0).any(|(a, b)| a.abs_diff(b) > 48)).count();
            assert!(off <= most, "{name} {angle}°: {off} pixels differ");
        }
    }
}

/// Blur, pixelate, sharpen and a negative contrast over the empty corners of a straightened photo
/// (no colour for them), their box upright or turned: the corners stay transparent and the edge
/// of the photo by them stays as opaque as it was, in the saved file as on the screen. The file
/// blurred the edge of the photo into the corners, see-through there, and the screen did not
/// (seen on 2026-11-15); a negative contrast made its whole box see-through (audit 5.4).
#[test]
fn filters_by_the_empty_corners() {
    use crate::edit::filter::Filter;
    let photo = motif();
    let original = Original::with_meta(photo.clone(), &[]);
    for (filter, amount) in [(Filter::Blur, 2.0), (Filter::Pixelate, 6.0), (Filter::Sharpen, 2.0), (Filter::Contrast, -50.0)] {
        for rot in [0.0, -20.0] {
            let mut doc = Doc::new(64, 48, None);
            doc.angle = 7.0;
            doc.objects = vec![obj(Shape::Filter { area: Area { centre: Pt::new(28.0, 12.0), w: 16.0, h: 12.0, rot }, filter, amount, preview: Default::default() }, Style::default())];
            crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0);
            let mut screen = photo.clone();
            doc.edit().apply(&mut screen);
            let bare = screen.to_rgba8();
            let (w, h) = bare.dimensions();
            let drawn = render::render(&doc, (64, 48), &View { x: 0.0, y: 0.0, w, h, scale: 1.0 }, &options()).unwrap();
            over(&mut screen, &drawn, 0, 0, false);
            let (screen, file) = (screen.to_rgba8(), result(&doc, &original, &options()).to_rgba8());
            // A pixel of an empty corner next to the photo: the screen draws the turned preview
            // smoothed, half a pixel past its edge.
            let by_photo = |x: u32, y: u32| (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|i| (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|j| bare.get_pixel(i, j)[3] > 0));
            for (x, y, b) in bare.enumerate_pixels() {
                let (s, f) = (screen.get_pixel(x, y), file.get_pixel(x, y));
                assert_eq!(f[3], b[3], "{filter:?} {rot}° at {x},{y}: file {f:?}, before {b:?}");
                assert!(b[3] > 0 || by_photo(x, y) || s[3] < 16, "{filter:?} {rot}° at {x},{y}: screen {s:?} in an empty corner");
            }
            // Where the photo is opaque, the screen is the file. On its smoothed edge the file keeps
            // its alpha, the screen lays the preview over it (a little more opaque there).
            let opaque = bare.enumerate_pixels().filter(|(.., b)| b[3] == 255);
            let off = opaque.filter(|(x, y, _)| screen.get_pixel(*x, *y).0.iter().zip(file.get_pixel(*x, *y).0).any(|(a, b)| a.abs_diff(b) > 48)).count();
            assert!(off <= 10, "{filter:?} {rot}°: {off} pixels differ");
        }
    }
}

/// Brightness and Contrast, each way, on a photo of 8 bits, of 8 bits with alpha (part of it half
/// see-through) and of 16 bits: the screen (the 8-bit preview over the photo) is the saved file,
/// and the file keeps the photo's alpha. `preview_is_the_file` had Brightness +40 and Contrast -50
/// on 8 bits only: a 16-bit file got 257 times less Brightness than the screen showed (audit
/// 5.5), a negative Contrast made its box see-through (audit 5.4).
#[test]
fn brightness_and_contrast_preview_is_the_file() {
    use crate::edit::filter::Filter;
    let eight = motif();
    // Rows 20..26 half see-through, across the box.
    let mut alpha = eight.to_rgba8();
    for (_, y, p) in alpha.enumerate_pixels_mut() {
        if (20..26).contains(&y) {
            p[3] = 128;
        }
    }
    let photos = [eight.clone(), DynamicImage::ImageRgba8(alpha), DynamicImage::ImageRgb16(eight.to_rgb16())];
    // The box: 12..52 × 9..39.
    let inside = |x: u32, y: u32| (12..52).contains(&x) && (9..39).contains(&y);
    for photo in photos {
        let original = Original::with_meta(photo.clone(), &[]);
        let bare = photo.to_rgba8();
        for (filter, amount) in [(Filter::Brightness, 40.0), (Filter::Brightness, -40.0), (Filter::Contrast, 50.0), (Filter::Contrast, -50.0)] {
            let what = format!("{:?} {filter:?} {amount}", photo.color());
            let mut doc = Doc::new(64, 48, None);
            doc.objects = vec![obj(Shape::Filter { area: Area { centre: Pt::new(0.0, 0.0), w: 40.0, h: 30.0, rot: 0.0 }, filter, amount, preview: Default::default() }, Style::default())];
            assert_eq!(crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0), 1, "{what}");
            let mut screen = photo.clone();
            doc.edit().apply(&mut screen);
            let drawn = render::render(&doc, (64, 48), &View { x: 0.0, y: 0.0, w: 64, h: 48, scale: 1.0 }, &options()).unwrap();
            over(&mut screen, &drawn, 0, 0, false);
            let file = result(&doc, &original, &options());
            assert_eq!(file.color(), photo.color(), "{what}: the same depth");
            let (screen, file) = (screen.to_rgba8(), file.to_rgba8());
            let mut changed = 0;
            for (x, y, b) in bare.enumerate_pixels() {
                let f = file.get_pixel(x, y);
                assert_eq!(f[3], b[3], "{what} at {x},{y}: file {f:?}, photo {b:?}");
                if b[3] == 255 {
                    let s = screen.get_pixel(x, y);
                    assert!(s.0.iter().zip(f.0).all(|(a, b)| a.abs_diff(b) <= 2), "{what} at {x},{y}: screen {s:?}, file {f:?}");
                }
                if inside(x, y) && f.0[..3].iter().zip(&b.0[..3]).any(|(a, b)| a.abs_diff(*b) > 10) {
                    changed += 1;
                } else if !inside(x, y) {
                    assert_eq!(f, b, "{what} at {x},{y}: outside the box");
                }
            }
            assert!(changed > 600, "{what}: {changed} of 1200 pixels changed");
        }
    }
}

/// A filter or a highlighter turned on the image shows on the screen what the file has, also over
/// fine detail (the squares of two pixels in the middle of the motif): grey, brighter, sharpened
/// or highlighted, every pixel well inside its box as the file has it. The preview took the photo
/// along the box and was drawn turned back, smoothed twice, softer than the file (found on
/// 2026-12-10, with every filter turning).
#[test]
fn turned_previews_as_sharp_as_the_file() {
    use crate::edit::filter::Filter;
    let photo = motif();
    let original = Original::with_meta(photo.clone(), &[]);
    let a = Area { centre: Pt::new(0.0, -6.0), w: 20.0, h: 8.0, rot: 30.0 };
    let filter = |filter, amount| obj(Shape::Filter { area: a, filter, amount, preview: Default::default() }, Style::default());
    // By the right edge of the image, part of it past it: the file filters only what is on the
    // image, so must the preview.
    let edge = Area { centre: Pt::new(28.0, 10.0), w: 16.0, h: 6.0, rot: 30.0 };
    let objects = [
        ("sharpen by the edge", obj(Shape::Filter { area: edge, filter: Filter::Sharpen, amount: 2.0, preview: Default::default() }, Style::default())),
        ("gray", filter(Filter::Gray, 0.0)),
        ("brightness", filter(Filter::Brightness, 40.0)),
        ("sharpen", filter(Filter::Sharpen, 2.0)),
        ("highlighter", obj(Shape::Highlight { area: a, preview: Default::default() }, Style { opacity: 0.6, ..Style::highlighter() })),
    ];
    for (name, o) in objects {
        let mut doc = Doc::new(64, 48, None);
        doc.objects = vec![o];
        crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0);
        let a = *doc.objects[0].shape.area().unwrap();
        let mut screen = photo.clone();
        doc.edit().apply(&mut screen);
        let drawn = render::render(&doc, (64, 48), &View { x: 0.0, y: 0.0, w: 64, h: 48, scale: 1.0 }, &options()).unwrap();
        over(&mut screen, &drawn, 0, 0, false);
        let (screen, file) = (screen.to_rgba8(), result(&doc, &original, &options()).to_rgba8());
        // Not made again as the image turns (the slider, a drag): its box is the document's.
        doc.angle = 10.0;
        assert_eq!(crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0), 0, "{name}");
        let mut inside = 0;
        for (x, y, s) in screen.enumerate_pixels() {
            let d = crate::edit::geom::turned(Pt::new(x as f32 + 0.5 - 32.0 - a.centre.x, y as f32 + 0.5 - 24.0 - a.centre.y), -a.rot);
            if d.x.abs() > a.w / 2.0 - 1.5 || d.y.abs() > a.h / 2.0 - 1.5 {
                continue;
            }
            inside += 1;
            let f = file.get_pixel(x, y);
            assert!(s.0.iter().zip(f.0).all(|(s, f)| s.abs_diff(f) <= 2), "{name} at {x},{y}: screen {s:?}, file {f:?}");
        }
        assert!(inside > 30, "{name}: {inside}");
    }
}

/// Copy of the part chosen (a lens at zoom 1 over the whole image, `edit_page::clip`) has a
/// turned filter as the file has it, as sharp: it reads the filter's preview, made on the
/// upright box around it.
#[test]
fn a_copied_part_has_turned_filters_as_sharp() {
    use crate::edit::filter::Filter;
    let photo = motif();
    let original = Original::with_meta(photo.clone(), &[]);
    let a = Area { centre: Pt::new(0.0, -6.0), w: 20.0, h: 8.0, rot: 30.0 };
    let mut doc = Doc::new(64, 48, None);
    doc.objects = vec![obj(Shape::Filter { area: a, filter: Filter::Gray, amount: 0.0, preview: Default::default() }, Style::default())];
    crate::edit::photo::refresh_layers(&mut doc, &photo, |_| 8000.0);
    let all = Area { centre: Pt::new(0.0, 0.0), w: 64.0, h: 48.0, rot: 0.0 };
    let copied = crate::edit::photo::lens(&doc, &photo, &all, (1.0, 8000), &crate::edit::photo::filtered(&doc), Some((&doc.objects, &options())));
    let file = result(&doc, &original, &options()).to_rgba8();
    for (x, y, c) in copied.enumerate_pixels() {
        let d = crate::edit::geom::turned(Pt::new(x as f32 + 0.5 - 32.0 - a.centre.x, y as f32 + 0.5 - 24.0 - a.centre.y), -a.rot);
        if d.x.abs() <= a.w / 2.0 - 1.5 && d.y.abs() <= a.h / 2.0 - 1.5 {
            let f = file.get_pixel(x, y);
            assert!(c.0.iter().zip(f.0).all(|(c, f)| c.abs_diff(f) <= 2), "at {x},{y}: copied {c:?}, file {f:?}");
        }
    }
}

/// A magnifier in the saved file shows a turned filter under it as the file has it, as sharp: it
/// reads the filter made on the upright box around it (`save::full_size`).
#[test]
fn a_saved_magnifier_has_turned_filters_as_sharp() {
    use crate::edit::filter::Filter;
    let photo = motif();
    let original = Original::with_meta(photo.clone(), &[]);
    let a = Area { centre: Pt::new(0.0, -6.0), w: 20.0, h: 8.0, rot: 30.0 };
    let gray = obj(Shape::Filter { area: a, filter: Filter::Gray, amount: 0.0, preview: Default::default() }, Style::default());
    let mut doc = Doc::new(64, 48, None);
    doc.objects = vec![gray.clone()];
    let file = result(&doc, &original, &options()).to_rgba8();
    let at = Area { centre: Pt::new(0.0, -6.0), w: 32.0, h: 24.0, rot: 0.0 };
    doc.objects.push(obj(Shape::Lens { area: at, preview: Default::default() }, Style { zoom: 1, width: 0.0, ..Style::default() }));
    let Shape::Lens { preview: crate::edit::doc::Preview(Some((.., pixels))), .. } = full_size(&doc, &photo, 1, &options()).shape else { panic!("no picture") };
    let lens = pixels.image();
    assert_eq!(lens.dimensions(), (32, 24));
    for (u, v, c) in lens.enumerate_pixels() {
        let (x, y) = (u + 16, v + 6);
        let d = crate::edit::geom::turned(Pt::new(x as f32 + 0.5 - 32.0 - a.centre.x, y as f32 + 0.5 - 24.0 - a.centre.y), -a.rot);
        if d.x.abs() <= a.w / 2.0 - 1.5 && d.y.abs() <= a.h / 2.0 - 1.5 {
            let f = file.get_pixel(x, y);
            assert!(c.0.iter().zip(f.0).all(|(c, f)| c.abs_diff(f) <= 2), "at {x},{y}: magnifier {c:?}, file {f:?}");
        }
    }
}
