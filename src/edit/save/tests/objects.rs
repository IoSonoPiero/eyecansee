//! The objects of the editor saved into the picture: covers, filters, shapes, lenses, stamps,
//! highlighters and text boxes.

use super::*;

/// Layers: a cover box hides the line drawn before it, and a line drawn after it stays on top.
#[test]
fn cover_hides_what_is_under_it() {
    let line = |y| obj(Shape::Line(Pt::new(-20.0, y), Pt::new(20.0, y), None), Style { color: [255, 0, 0], width: 2.0, ..Style::default() });
    let mut doc = Doc::new(64, 48, None);
    doc.objects = vec![line(-2.0), cover_at(0.0, 0.0, 30.0, 12.0), line(2.0)];
    let img = result(&doc, &Original::with_meta(motif(), &[]), &options());
    let at = |x, y| img.get_pixel(x, y);
    // Centre at 32, 24: the first line at y 22 is under the box, the second at 26 over it.
    assert_eq!(at(32, 22).0[..3], BLUE);
    assert_eq!(at(32, 26).0[..3], [255, 0, 0]);
}

/// A filter is applied to the photo at full size in the saved image, under the objects drawn
/// (also those drawn before it): black and white on the whole image, the red line still red.
#[test]
fn filter_under_the_objects() {
    use crate::edit::filter::Filter;
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(obj(Shape::Line(Pt::new(-20.0, 0.0), Pt::new(20.0, 0.0), None), Style { color: [255, 0, 0], width: 2.0, ..Style::default() }));
    doc.objects.push(obj(Shape::Filter { area: Area { centre: Pt::new(0.0, 0.0), w: 64.0, h: 48.0, rot: 0.0 }, filter: Filter::Gray, amount: 0.0, preview: Default::default() }, Style::default()));
    let img = result(&doc, &Original::with_meta(motif(), &[]), &options());
    let p = img.get_pixel(32, 24).0;
    assert_eq!(p[..3], [255, 0, 0], "the line over the filter");
    for (x, y) in [(5, 5), (40, 30), (20, 15)] {
        let [r, g, b, _] = img.get_pixel(x, y).0;
        assert!(r.abs_diff(g) <= 1 && g.abs_diff(b) <= 1, "grey at {x},{y}: {r} {g} {b}");
    }
}

/// An ellipse in the saved image: its fill inside, the photo in the corners of its box.
#[test]
fn ellipse_saved() {
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(obj(Shape::Ellipse(Area { centre: Pt::new(0.0, 0.0), w: 40.0, h: 20.0, rot: 0.0 }), Style { width: 2.0, fill: Some(BLUE), ..Style::default() }));
    let photo = motif();
    let img = result(&doc, &Original::with_meta(photo.clone(), &[]), &options());
    assert_eq!(img.get_pixel(32, 24).0[..3], BLUE);
    assert_eq!(img.get_pixel(13, 15), photo.get_pixel(13, 15), "corner of the box");
}

/// A stroke by hand in the saved image, where it was drawn.
#[test]
fn by_hand_saved() {
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(obj(Shape::Pen(vec![Pt::new(-20.0, -10.0), Pt::new(0.0, 0.0), Pt::new(20.0, -10.0)]), Style { color: BLUE, width: 3.0, ..Style::default() }));
    let img = result(&doc, &Original::with_meta(motif(), &[]), &options());
    assert_eq!(img.get_pixel(12, 14).0[..3], BLUE);
    assert_eq!(img.get_pixel(52, 14).0[..3], BLUE);
}

/// A step in the saved image: its disc in its colour around the white number.
#[test]
fn step_saved() {
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(crate::edit::geom::step(Pt::new(0.0, 0.0), 2, 0.0, Style { color: BLUE, width: 30.0, ..Style::default() }));
    let img = result(&doc, &Original::with_meta(motif(), &[]), &options());
    assert_eq!(img.get_pixel(32, 11).0[..3], BLUE);
    let white = (24..40).flat_map(|x| (16..32).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0[..3].iter().all(|&v| v > 180)).count();
    assert!(white > 15, "{white}");
}

/// A bubble in the saved image: its border, its fill, its tail.
#[test]
fn bubble_saved() {
    let mut doc = Doc::new(64, 48, None);
    let style = Style { color: BLUE, width: 2.0, fill: Some([255, 255, 255]), letters: 8.0, ..Style::default() };
    doc.objects.push(obj(Shape::Bubble { area: Area { centre: Pt::new(0.0, -8.0), w: 40.0, h: 20.0, rot: 0.0 }, tail: Pt::new(-10.0, 20.0), text: String::new(), font: None }, style));
    let img = result(&doc, &Original::with_meta(motif(), &[]), &options());
    // The box 12..52 × 6..26: the border above it, white inside, the tail under it.
    assert_eq!(img.get_pixel(32, 5).0[..3], BLUE);
    assert_eq!(img.get_pixel(40, 12).0[..3], [255; 3]);
    assert_eq!(img.get_pixel(25, 34).0[..3], [255; 3]);
}

/// A lens in the saved image shows the photo magnified at full size: on a gradient, 8 pixels
/// right of its centre the photo of 4 pixels right of it; outside it the photo as it was. Its box
/// is one where an Ultra HDR photo loses its gain (what it shows is from elsewhere).
#[test]
fn lens_saved() {
    let photo = DynamicImage::ImageRgb8(RgbImage::from_fn(64, 48, |x, _| Rgb([(x * 4) as u8; 3])));
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(obj(Shape::Lens { area: Area { centre: Pt::new(0.0, 0.0), w: 24.0, h: 24.0, rot: 0.0 }, preview: Default::default() }, Style { width: 0.0, zoom: 2, ..Style::default() }));
    let img = result(&doc, &Original::with_meta(photo.clone(), &[]), &options());
    let v = img.get_pixel(40, 24).0[0];
    assert!(v.abs_diff(144) <= 4, "magnified: {v}");
    assert_eq!(img.get_pixel(50, 24), photo.get_pixel(50, 24));
    let mut copy = photo.clone();
    doc.edit().apply(&mut copy);
    assert_eq!(paint(&doc, &photo, &mut copy, &options()).len(), 1);
}

/// Spotlights in the saved image: inside them the photo as it was, outside it darkened by the
/// darker one, a line drawn over the darkening; a transparent pixel stays transparent.
#[test]
fn spotlight_saved() {
    let photo = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(64, 48, |x, _| if x < 4 { image::Rgba([0; 4]) } else { image::Rgba([200, 100, 50, 255]) }));
    let mut doc = Doc::new(64, 48, None);
    let spot = |x, opacity| obj(Shape::Spotlight(Area { centre: Pt::new(x, 0.0), w: 12.0, h: 12.0, rot: 0.0 }), Style { opacity, ..Style::default() });
    doc.objects = vec![obj(Shape::Line(Pt::new(-20.0, 16.0), Pt::new(20.0, 16.0), None), Style { color: BLUE, width: 2.0, ..Style::default() }), spot(-14.0, 0.25), spot(14.0, 0.5)];
    let img = result(&doc, &Original::with_meta(photo, &[]), &options());
    assert_eq!((img.get_pixel(18, 24).0, img.get_pixel(46, 24).0), ([200, 100, 50, 255], [200, 100, 50, 255]));
    assert_eq!(img.get_pixel(32, 24).0, [100, 50, 25, 255]);
    assert_eq!(img.get_pixel(32, 40).0[..3], BLUE);
    assert_eq!(img.get_pixel(1, 24).0[3], 0);
}

/// A stamp in the saved image, in its colour where its icon has lines; the photo between them.
#[test]
fn stamp_saved() {
    let mut doc = Doc::new(64, 48, None);
    doc.objects.push(crate::edit::geom::stamp(Pt::new(0.0, 0.0), 0.0, Style { color: BLUE, width: 40.0, ..Style::default() }));
    let photo = motif();
    let img = result(&doc, &Original::with_meta(photo.clone(), &[]), &options());
    let blue = (12..52).flat_map(|x| (4..44).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0[..3] == BLUE).count();
    assert!(blue > 50, "{blue}");
    assert_eq!(img.get_pixel(14, 6), photo.get_pixel(14, 6));
}

/// The highlighter in the saved image multiplies the photo: black stays black, white becomes its
/// colour, at its opacity half way; a line drawn before it stays red over it (it is under the
/// objects); 16 bits stay 16 bits.
#[test]
fn highlighter_multiplies() {
    let photo = DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(64, 48, |x, _| image::Rgb([if x < 32 { 0 } else { 65535 }; 3])));
    let mut doc = Doc::new(64, 48, None);
    let mark = |y, opacity| obj(Shape::Highlight { area: Area { centre: Pt::new(0.0, y), w: 40.0, h: 8.0, rot: 0.0 }, preview: Default::default() }, Style { opacity, ..Style::highlighter() });
    doc.objects = vec![obj(Shape::Line(Pt::new(4.0, -20.0), Pt::new(4.0, -12.0), None), Style { width: 2.0, ..Style::default() }), mark(-16.0, 1.0), mark(10.0, 0.5)];
    let img = result(&doc, &Original::with_meta(photo, &[]), &options());
    let DynamicImage::ImageRgb16(b) = &img else { panic!("{:?}", img.color()) };
    assert_eq!((b.get_pixel(20, 8).0, b.get_pixel(44, 8).0), ([0, 0, 0], [65535, 59110, 0]));
    assert_eq!(b.get_pixel(44, 34).0, [65535, 62323, 32768]);
    assert_eq!(b.get_pixel(36, 8).0, [65535, 0, 0], "the line over it");
    assert_eq!(b.get_pixel(44, 24).0, [65535; 3], "outside");
}

/// A text with an outline and a box in the saved image: the box in its colour round the letters,
/// the photo past it.
#[test]
fn text_box_saved() {
    use crate::edit::doc::Back;
    let mut doc = Doc::new(64, 48, None);
    let style = Style { color: [255, 0, 0], outline: Some(([255, 255, 255], 0.1)), back: Some(Back { color: BLUE, opacity: 1.0, margin: 0.3, radius: 0.0 }), ..Style::default() };
    doc.objects.push(obj(Shape::Text { at: Pt::new(0.0, 0.0), text: "Hi".into(), size: 16.0, rot: 0.0, font: None, path: None }, style));
    let photo = motif();
    let img = result(&doc, &Original::with_meta(photo.clone(), &[]), &options());
    // Letters 16 high round 32, 24, a line 19.2 high, the box 4.8 past it: from y 9.6.
    assert_eq!(img.get_pixel(32, 11).0[..3], BLUE);
    assert_eq!(img.get_pixel(32, 8), photo.get_pixel(32, 8));
}

/// A lens over a cover box never shows what the box hides: in the saved PNG, wherever the lens
/// is drawn before or after the box, every pixel inside the lens is the box's colour (the lens
/// shows a part 15 wide, inside the box) and none of the pattern is left; over Pixelate it shows
/// the blocks, not the 2-pixel squares of the pattern.
#[test]
fn lens_over_a_cover() {
    use crate::edit::filter::Filter;
    let bytes = file(&motif(), Format::Png, false);
    let lens = obj(Shape::Lens { area: Area { centre: Pt::new(0.0, -6.0), w: 30.0, h: 30.0, rot: 0.0 }, preview: Default::default() }, Style { width: 0.0, zoom: 2, ..Style::default() });
    for before in [true, false] {
        let mut doc = Doc::new(64, 48, None);
        let cover = cover_at(0.0, -6.0, 20.0, 18.0);
        doc.objects = if before { vec![lens.clone(), cover] } else { vec![cover, lens.clone()] };
        let img = image::load_from_memory(&saved(&bytes, "a.png", &doc).data).unwrap();
        for (x, y) in (18..46).flat_map(|x| (5..31).map(move |y| (x, y))) {
            assert_eq!(img.get_pixel(x, y).0[..3], BLUE, "lens {} the box, at {x},{y}", if before { "before" } else { "after" });
        }
        assert!(correlation(&img, &motif()) < 0.5);
    }
    let mut doc = Doc::new(64, 48, None);
    doc.objects = vec![obj(Shape::Filter { area: Area { centre: Pt::new(0.0, -6.0), w: 32.0, h: 24.0, rot: 0.0 }, filter: Filter::Pixelate, amount: 8.0, preview: Default::default() }, Style::default()), lens];
    let img = image::load_from_memory(&saved(&bytes, "a.png", &doc).data).unwrap();
    // The squares of the pattern would make neighbours differ by 255 every 4 pixels in the lens.
    let jumps = (18..45).flat_map(|x| (6..30).map(move |y| (x, y))).filter(|&(x, y)| (luma(img.get_pixel(x, y)) - luma(img.get_pixel(x + 1, y))).abs() > 100.0).count();
    assert!(jumps < 40, "{jumps} jumps");
}

/// A magnifier with the objects shows those drawn before it, magnified around its centre (a
/// line through it stays level, twice as wide), also when the lens is turned by a free angle;
/// not those drawn after it (they stay over it at their size); without the option, the photo
/// alone.
#[test]
fn lens_with_objects() {
    let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 48, Rgb([255; 3])));
    // A blue line across the middle (y 24), 2 wide: in a lens 2 times, 4 wide (22..26).
    let line = obj(Shape::Line(Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), None), Style { color: BLUE, width: 2.0, ..Style::default() });
    let lens = |rot, with_objects| obj(Shape::Lens { area: Area { centre: Pt::new(0.0, 0.0), w: 24.0, h: 24.0, rot }, preview: Default::default() }, Style { width: 0.0, zoom: 2, with_objects, ..Style::default() });
    let shown = |objects: Vec<Obj>| {
        let doc = Doc { objects, ..Doc::new(64, 48, None) };
        result(&doc, &Original::with_meta(photo.clone(), &[]), &options())
    };
    for rot in [0.0, 30.0] {
        let img = shown(vec![line.clone(), lens(rot, true)]);
        // Turned, the lens's picture is drawn turned: its edges soften by a pixel at most.
        let blue = |y| img.get_pixel(40, y).0[..3].iter().zip(BLUE).all(|(a, b)| a.abs_diff(b) <= 60);
        assert!(blue(22) && blue(23) && blue(24) && blue(25) && img.get_pixel(40, 27).0[0] == 255, "{rot}°");
        // Without the option the lens shows the photo: white over the line drawn before it.
        let plain = shown(vec![line.clone(), lens(rot, false)]);
        assert_eq!(plain.get_pixel(40, 24).0[..3], [255; 3], "{rot}°");
    }
    // Drawn after the lens: over it at its own width (23..25), not magnified.
    let img = shown(vec![lens(0.0, true), line]);
    assert_eq!((img.get_pixel(40, 24).0[..3].to_vec(), img.get_pixel(40, 26).0[0]), (BLUE.to_vec(), 255));
}

/// A text with a control character pasted in it (U+000B, a manual line break from Word) is in
/// the saved file: XML has no such characters, and the text was left out without a word
/// (audit 5.3).
#[test]
fn text_with_a_control_character_saved() {
    let original = Original::with_meta(motif(), &[]);
    let text = |s: &str| {
        let mut doc = Doc::new(64, 48, None);
        doc.objects.push(obj(Shape::Text { at: Pt::new(0.0, 0.0), text: s.into(), size: 20.0, rot: 0.0, font: None, path: None }, Style { color: BLUE, ..Style::default() }));
        result(&doc, &original, &options()).to_rgba8()
    };
    let (bad, good, bare) = (text("a\u{b}b"), text("ab"), motif().to_rgba8());
    assert_ne!(good, bare, "the letters drawn");
    assert_eq!(bad, good);
}
