//! What tiny-skia 0.12.0 takes to paint the shapes of an SVG, counted before it is drawn (audit
//! 0.80.0, E.53) by the same walk as its layers (`svg_layers`): a shape as large as the picture
//! takes 8.5 ms at 2048 px each time it is painted, and 3 KB of `<use>` paint one 10,000 times,
//! 119 s. In pixels painted with a colour that is not opaque: from 1 to 3.5 ns each for shapes,
//! gradients, patterns, thin lines and thousands of edges, measured on 30/12/2026.

use super::svg_strokes::{corners, least, most, pieces};
use resvg::{tiny_skia, usvg};
use tiny_skia::{PathStroker, Point, Transform};

/// The pixels painted at most, about 9 s: 1,024 times a picture of 2048 px a side.
pub(super) const PAINTED_MOST: u64 = 1 << 32;
/// What a pixel of a gradient, and one of a pattern or of a picture, takes for one of a colour.
const GRADIENT: f64 = 3.0;
const PICTURE: f64 = 20.0;
/// What an edge takes for each row of pixels it crosses: 1,000 edges as high as the picture take
/// as long as 15 pictures.
const EDGE: f64 = 24.0;
/// What a shape takes however small it is, 1 to 3 µs.
const SHAPE: f64 = 500.0;

/// What painting `p` with `transform` on a pixmap of `size` takes, its stroke as well when it is
/// `stroked`. The pixels are at most those of its box on the pixmap, and for a thin shape across
/// it (a river, a line) no more than its own; then its edges, two for a line.
pub(super) fn path(p: &usvg::Path, transform: Transform, size: [u32; 2], stroked: bool) -> u64 {
    let stroke = p.stroke().filter(|_| stroked);
    // A stroke thinner than a pixel is a line of a pixel.
    let wide = stroke.map_or(0.0, |s| (s.width().get() * PathStroker::compute_resolution_scale(&transform)).max(1.0));
    let bounds = corners(p.data().bounds(), transform);
    let Some([w, h]) = seen(&bounds, wide, size) else { return SHAPE as u64 };
    let (mut first, mut inside, mut along, mut rows) = (Point::zero(), 0.0, 0.0, 0.0);
    for (_, mut piece, n) in pieces(p.data()) {
        transform.map_points(&mut piece);
        let [from, a, b, to] = piece;
        if n == 0 {
            first = to;
            continue;
        }
        // Every point inside a shape is in one of the triangles from where it begins to each of
        // its pieces, or between a curve and its chord: in the triangles of its points.
        inside += triangle(first, from, to);
        if n > 1 {
            inside += triangle(from, a, b) + triangle(from, b, to) + triangle(from, a, to) + triangle(a, b, to);
        }
        // An edge beside the picture is followed as well.
        rows += f64::from(overlap(piece.map(|p| p.y), 0.0, size[1]).max(0.0));
        let [across, down] = seen(&piece, wide, size).unwrap_or_default();
        along += across + down;
    }
    let mut taken = SHAPE;
    if let Some(fill) = p.fill() {
        taken += inside.min(w * h) * shade(fill.paint()) + rows * EDGE;
    }
    if let Some(stroke) = stroke {
        taken += (along * f64::from(wide)).min(w * h) * shade(stroke.paint()) + 2.0 * rows * EDGE;
    }
    taken as u64
}

/// What drawing the picture `i`, not an SVG, takes: decoded each time, then painted.
pub(super) fn picture(i: &usvg::Image, transform: Transform, size: [u32; 2]) -> u64 {
    let [w, h] = seen(&corners(i.bounding_box(), transform), 0.0, size).unwrap_or_default();
    (SHAPE + w * h * PICTURE + f64::from(i.size().width()) * f64::from(i.size().height())) as u64
}

/// The width and height of what a pixmap of `size` shows of the box of `points`, with `width`
/// pixels more a side; none when it is out of it.
fn seen(points: &[Point; 4], width: f32, [w, h]: [u32; 2]) -> Option<[f64; 2]> {
    let [across, down] = [overlap(points.map(|p| p.x), width, w), overlap(points.map(|p| p.y), width, h)];
    (across >= 0.0 && down >= 0.0).then_some([across.into(), down.into()])
}

/// How much of the numbers from the least to the most of `v`, `width` more a side, is within 0
/// and `side`: below 0 when none is.
fn overlap(v: [f32; 4], width: f32, side: u32) -> f32 {
    (most(v) + width).min(side as f32) - (least(v) - width).max(0.0)
}

/// What a pixel painted with `paint` takes, for one of a colour.
fn shade(paint: &usvg::Paint) -> f64 {
    match paint {
        usvg::Paint::Color(_) => 1.0,
        usvg::Paint::LinearGradient(_) | usvg::Paint::RadialGradient(_) => GRADIENT,
        usvg::Paint::Pattern(_) => PICTURE,
    }
}

/// The area of a triangle.
fn triangle(a: Point, b: Point, c: Point) -> f64 {
    let [ux, uy, vx, vy] = [b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y].map(f64::from);
    (ux * vy - uy * vx).abs() / 2.0
}

#[cfg(test)]
mod tests {
    use super::PAINTED_MOST;
    use crate::decode::svg_layers::{LAYERS_MOST, fit, layers};
    use resvg::{tiny_skia::Transform, usvg};

    /// The made-up SVG `body`, 100 units a side.
    fn tree(body: &str) -> usvg::Tree {
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100">{body}</svg>"#);
        usvg::Tree::from_str(&text, &crate::decode::usvg_plain()).unwrap()
    }

    /// What is counted of it at `side` pixels. Nothing is drawn.
    fn painted(body: &str, side: u32) -> u64 {
        let scale = side as f32 / 100.0;
        layers(&tree(body), Transform::from_scale(scale, scale), [side, side]).painted
    }

    /// `body` used 10 times by a group used 10 times, and so on, `levels` times.
    fn again(body: &str, levels: usize) -> String {
        let uses = |id: usize| format!(r##"<use xlink:href="#g{id}"/>"##).repeat(10);
        let groups: String = (0..levels).map(|k| format!(r#"<g id="g{}">{}</g>"#, k + 1, uses(k))).collect();
        format!(r##"<defs><g id="g0">{body}</g>{groups}</defs><use xlink:href="#g{levels}"/>"##)
    }

    const FULL: &str = r#"<rect width="100" height="100" fill-opacity="0.5"/>"#;
    const PIXELS: u64 = 2048 * 2048;

    /// E.53: 3 KB of shapes as large as the picture painted 10,000 times: drawn smaller, as an SVG
    /// with too many layers, within the limit.
    #[test]
    fn e53_what_is_painted_again_and_again_is_drawn_smaller() {
        let once = painted(FULL, 2048);
        // The picture and its two edges.
        assert!((PIXELS..PIXELS * 11 / 10).contains(&once), "{once}");
        let scale = |body: &str| fit(&tree(body), 20.48, LAYERS_MOST);
        assert_eq!(scale(&again(FULL, 2)), Some(20.48));
        let text = again(FULL, 4);
        assert!(painted(&text, 2048) > PAINTED_MOST);
        let smaller = scale(&text).unwrap();
        assert!(smaller < 20.48 && smaller > 2.0, "{smaller}");
        assert!(painted(&text, (smaller * 100.0).ceil() as u32) <= PAINTED_MOST);
    }

    /// Counted wherever resvg paints: a tile, a clip, a mask, a picture inside, a filter's; and the
    /// edges of a shape of no area.
    #[test]
    fn e53_counted_wherever_it_is_painted() {
        let one = r#"<rect width="1" height="1""#;
        let inside = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">{}</svg>"#, FULL.replace('"', "'")).replace('"', "'").replace('<', "%3C").replace('>', "%3E");
        let places = [
            ("a tile", format!(r##"<pattern id="p" width="100" height="100" patternUnits="userSpaceOnUse">{FULL}</pattern>{one} fill="url(#p)"/>"##)),
            ("a clip", format!(r##"<clipPath id="c">{FULL}</clipPath><rect width="100" height="100" clip-path="url(#c)"/>"##)),
            ("a mask", format!(r##"<mask id="m" maskUnits="userSpaceOnUse" width="100" height="100">{FULL}</mask><rect width="100" height="100" mask="url(#m)"/>"##)),
            ("a picture", format!(r#"<image width="100" height="100" xlink:href="data:image/svg+xml;utf8,{inside}"/>"#)),
            ("a filter", format!(r##"<defs><g id="g">{FULL}</g></defs><filter id="f" x="0" y="0" width="1" height="1"><feImage xlink:href="#g"/></filter><rect width="100" height="100" filter="url(#f)"/>"##)),
            ("edges", format!(r#"<path d="M50 0{}"/>"#, "L51 100L50 0".repeat(50))),
        ];
        for (what, body) in places {
            let taken = painted(&body, 2048);
            // The clip, the mask and the filter with the shape they are for.
            let least = if ["a clip", "a mask", "a filter"].contains(&what) { 2 * PIXELS } else { PIXELS };
            assert!(taken >= least, "{what}: {taken}");
        }
    }

    /// Out of the picture nothing is painted; a thin shape across it paints its own pixels, not
    /// those of its box: thousands of rivers and roads from side to side are a map.
    #[test]
    fn maps_are_not_drawn_smaller() {
        assert!(painted(r#"<rect x="200" width="100" height="100"/>"#, 2048) < 1000);
        for thin in [r#"<path d="M0 0L100 100L99 100z"/>"#, r#"<path fill="none" stroke="red" stroke-width="0.5" d="M0 0L100 100"/>"#] {
            let taken = painted(thin, 2048);
            assert!(taken < PIXELS / 20, "{taken} {thin}");
        }
        let roads: String = (0..5000).map(|k| format!(r#"<path fill="none" stroke="red" stroke-width="0.1" d="M0 {}L100 {}"/>"#, k % 100, (k * 7) % 100)).collect();
        let taken = painted(&roads, 2048);
        assert!(taken < PAINTED_MOST / 4, "{taken}");
    }
}
