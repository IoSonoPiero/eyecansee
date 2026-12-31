//! The gain map of an Ultra HDR photo edited is made again, not left out: it must show nothing of
//! what an edit hides in the photo (29/12). Two photos the same but for their gain map, and that
//! only in the part hidden, must give the same gain map once saved. Photos and maps are made up.

use super::*;
use crate::edit::filter::Filter;

/// The part of the photo (256 × 192) that is hidden: whole blocks of the gain map (64 × 48), so
/// that what is in it does not reach the others in the JPEG. Its left, top, width and height.
const HIDDEN: [u32; 4] = [64, 64, 96, 64];

/// An Ultra HDR photo whose gain map holds a pattern in `HIDDEN`, or is flat there.
fn photo(pattern: bool) -> Vec<u8> {
    let [l, t, w, h] = HIDDEN.map(|v| v / 4);
    let gain = image::GrayImage::from_fn(64, 48, |x, y| {
        let inside = (l..l + w).contains(&x) && (t..t + h).contains(&y);
        image::Luma([if inside { if pattern && (x / 2 + y / 2) % 2 == 0 { 250 } else { 60 } } else { (90 + x + y) as u8 }])
    });
    crate::ultrahdr::tests::with_gain(&crate::ultrahdr::tests::sample(256, 192), &file(&DynamicImage::ImageLuma8(gain), Format::Jpeg, false))
}

/// The pixels of the gain map that differ between the two photos, once `doc` is saved.
fn seen(doc: &Doc) -> usize {
    let [a, b] = [true, false].map(|pattern| {
        let out = saved(&photo(pattern), "a.jpg", doc).data;
        image::load_from_memory(crate::ultrahdr::split(&out).expect("still Ultra HDR").1).unwrap().to_luma8()
    });
    assert_eq!(a.dimensions(), b.dimensions());
    a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count()
}

#[test]
fn gain_map_shows_nothing_hidden() {
    let [l, t, w, h] = HIDDEN.map(|v| v as f32);
    // Its centre from the photo's, as the document counts.
    let area = Area { centre: Pt::new(l + w / 2.0 - 128.0, t + h / 2.0 - 96.0), w, h, rot: 0.0 };
    let doc = |objects: Vec<Obj>| Doc { objects, ..Doc::new(256, 192, None) };
    let black = |opacity: f32| Style { color: [0; 3], opacity, ..Style::default() };
    let cover = obj(Shape::Cover(area), black(1.0));
    let filter = |filter, amount| doc(vec![obj(Shape::Filter { area, filter, amount, preview: Default::default() }, Style::default())]);
    let piece = |opacity| doc(vec![obj(Shape::Patch { area, pixels: Pixels::new(image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255]))), mirrored: false }, black(opacity))]);
    let spot = |round| doc(vec![obj(Shape::Spotlight(Area { centre: Pt::new(90.0, 60.0), w: 40.0, h: 30.0, rot: 20.0 }), Style { round, ..black(1.0) })]);
    let cases = [
        ("a cover box", doc(vec![cover.clone()])),
        ("a cover box, cropped off the grid of the gain map", Doc { crop: Crop { cx: 3.0, cy: -5.0, w: 201.0, h: 151.0 }, ..doc(vec![cover.clone()]) }),
        ("a cover box, cropped by one pixel", Doc { crop: Crop { cx: 0.5, cy: 0.5, w: 255.0, h: 191.0 }, ..doc(vec![cover.clone()]) }),
        ("a cover box, straightened", Doc { angle: 7.5, ..doc(vec![cover.clone()]) }),
        ("a cover box, turned", Doc { turn: Doc::new(1, 1, None).turn.then(Op::Cw), crop: Crop::centred(192.0, 256.0), ..doc(vec![obj(Shape::Cover(Area { centre: Pt::new(-area.centre.y, area.centre.x), w: h, h: w, rot: 0.0 }), black(1.0))]) }),
        ("a cut", Doc { crop: Crop { cx: 80.0, cy: 0.0, w: 96.0, h: 192.0 }, ..doc(Vec::new()) }),
        ("a blur", filter(Filter::Blur, 12.0)),
        ("big pixels", filter(Filter::Pixelate, 20.0)),
        ("all dark", filter(Filter::Brightness, -100.0)),
        ("all bright", filter(Filter::Brightness, 100.0)),
        ("no contrast", filter(Filter::Contrast, -100.0)),
        ("a pasted piece", piece(1.0)),
        ("a pasted piece half see-through", piece(0.5)),
        ("a rectangle half see-through", doc(vec![obj(Shape::Rect(area), Style { fill: Some([0; 3]), ..black(0.5) })])),
        ("an ellipse", doc(vec![obj(Shape::Ellipse(Area { w: w * 1.5, h: h * 1.5, ..area }), Style { fill: Some([0; 3]), ..black(1.0) })])),
        ("a black highlighter", doc(vec![obj(Shape::Highlight { area, preview: Default::default() }, black(1.0))])),
        ("a spotlight elsewhere, the rest black", spot(false)),
        ("a round spotlight elsewhere, the rest black", spot(true)),
    ];
    let mut found: Vec<String> = cases.iter().map(|(what, d)| (seen(d), what.to_string())).filter(|f| f.0 > 0).map(|(n, what)| format!("{what}: {n} pixels")).collect();
    // Off the grid of the gain map, whose pixels are then mixed with those beside them.
    for (angle, wide) in [(0.0, 203.0), (0.3, 201.0), (2.0, 203.0), (45.0, 200.0), (89.0, 201.0)] {
        let n = seen(&Doc { angle, crop: Crop { cx: 1.0, cy: 0.0, w: wide, h: 151.0 }, ..doc(vec![cover.clone()]) });
        found.extend((n > 0).then(|| format!("a cover box, turned by {angle}: {n} pixels")));
    }
    for (wide, angle) in [(100u32, 0.0), (333, 0.0), (511, 0.0), (900, 0.0), (400, 2.0)] {
        let k = wide as f32 / 256.0;
        let high = (192.0 * k).round() as u32;
        let scale = crate::edit::resize::Scale { w: wide, h: high, filter: crate::batch::Filter::Lanczos3 };
        let larger = Area { centre: Pt::new(area.centre.x * k, area.centre.y * k), w: w * k, h: h * k, rot: 0.0 };
        let n = seen(&Doc { scale: Some(scale), angle, objects: vec![obj(Shape::Cover(larger), black(1.0))], ..Doc::new(wide, high, None) });
        found.extend((n > 0).then(|| format!("a cover box, {wide} pixels wide, turned by {angle}: {n} pixels")));
    }
    assert!(found.is_empty(), "the gain map still shows what is hidden:\n{}", found.join("\n"));
    // What does not hide leaves the HDR as it was: the test tells one from the other.
    let line = obj(Shape::Line(Pt::new(100.0, 80.0), Pt::new(110.0, 80.0), None), black(1.0));
    let yellow = obj(Shape::Highlight { area, preview: Default::default() }, Style::highlighter());
    for d in [doc(vec![line]), doc(vec![yellow]), filter(Filter::Brightness, 20.0)] {
        assert!(seen(&d) > 0);
    }
}
