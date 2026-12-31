//! What tiny-skia 0.12.0 cannot draw of an SVG, found on its `usvg::Tree` before it is drawn
//! (audit 0.80.0, E.40, E.41, E.42). All measured on 30/12/2026, drawing at 2048 px:
//!
//! - a shape or a stroke that reaches about 2^30 pixels on both sides of the picture makes the
//!   anti-aliased fill panic (`alpha_runs.rs`, `pipeline/mod.rs`), and the panic of its blitter
//!   while it is dropped closes the program, `catch_unwind` or not;
//! - the outline of the stroke of a curve is made to a quarter of a pixel: for a curve, or a
//!   stroke, of a million pixels the numbers are no longer that fine and it is cut again and
//!   again, up to 3.4 million points and 100 MB a curve (4,000 curves in 82 KB: 5.4 GB, 25 s);
//!   usvg makes the same outline, at one unit a pixel, for the box of a group drawn on a layer;
//! - a dashed curve is measured before it is dashed, up to 2^20 pieces and 6 MB a curve;
//! - dashes are made and filled one by one: about a quarter of a microsecond for each, and for
//!   each pixel of the stroke's width where they are seen; with a period under half a pixel,
//!   14 µs for each pixel of the stroke's area (800 lines in 71 KB: 220 s).
//!
//! What only takes long, painted again and again, is counted by `svg_painted`.
//!
//! ponytail: an SVG beyond these is refused whole, a `usvg::Tree` cannot be changed; drawing it
//! without the shapes that are too far needs a walk of our own in place of `resvg::render`.

use resvg::{tiny_skia, usvg};
use tiny_skia::{PathSegment, Point, Transform};

/// The pixels from the picture's corner a shape or its stroke may reach: 16 times fewer than the
/// nearest panic measured (1.0e9 drew, 2.0e9 did not), and a picture whose numbers are fine to
/// a pixel cannot say a place beyond 2^24.
pub(super) const REACH_MOST: f32 = 67_108_864.0;
/// A curve that stays within these pixels of its path's origin, stroke included, is not
/// looked at: its outline is of a hundred points or so.
const NEAR: f32 = 16_384.0;
/// The points of the outline of a curve that are not counted: a curve of a map far from its
/// origin makes as many, and thousands of them are an ordinary drawing.
const ORDINARY: usize = 128;
/// The points counted of the outlines of the curves beyond `NEAR`, at most: about 1.3 s and
/// 730 MB when they are all of one path (0.32 µs and up to 182 bytes a point).
pub(super) const OUTLINE_MOST: usize = 4_000_000;
/// What a dashed curve wider than `MEASURED_FROM` pixels counts for the pieces it is measured
/// in: a curve of 2 million pixels is measured in a few, one of 20 million in a million.
const MEASURED: usize = 1 << 17;
const MEASURED_FROM: f32 = 1_048_576.0;
/// What the dashes of all the strokes may come to, about 2 s: one for a dash that is not seen
/// or is a pixel wide at most, one for each pixel of its stroke's width for one that is seen
/// (`FINE` for each pixel of its area when its period is under `FINE_PERIOD`).
pub(super) const DASHES_MOST: f32 = 8_000_000.0;
/// The period, in pixels, under which the dashes cost by the area of their stroke: the fill
/// goes back to the start of the row for each (0.51 px: 0.9 µs a pixel; 0.41 px: 14 µs).
const FINE_PERIOD: f32 = 0.55;
const FINE: f32 = 56.0;
/// The dashes tiny-skia makes of one path, at most: beyond, it draws none of it (`dash.rs`).
const DASHES_OF_ONE: f32 = 1_000_000.0;

/// Why an SVG is not drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TooMuch {
    Reach,
    Outline,
    Dashes,
}

/// What the shapes of a tree come to: how far they reach in pixels, the points of the outlines
/// of their strokes, their dashes.
#[derive(Debug, Default)]
pub(super) struct Strokes {
    pub reach: f32,
    pub outline: usize,
    pub dashes: f32,
}

/// `Ok` when tiny-skia can draw `tree` with `transform` on a picture of `size` pixels, as
/// `resvg::render` does.
pub(super) fn fit(tree: &usvg::Tree, transform: Transform, size: [u32; 2]) -> Result<Strokes, TooMuch> {
    let mut all = Strokes::default();
    all.nodes(tree.root(), Place { transform, picture: Some(size.map(|side| side as f32)), boxed: false, stroked: true })?;
    Ok(all)
}

/// Whether `tree` can be drawn at `scale`. Said as an SVG that would take too much memory; the
/// reason goes to the log.
pub(super) fn drawable(tree: &usvg::Tree, scale: f32) -> super::Result<()> {
    let size = [tree.size().width(), tree.size().height()].map(|side| (side * scale).ceil() as u32);
    fit(tree, Transform::from_scale(scale, scale), size).map(|_| ()).map_err(|why| {
        log!("decode: SVG not drawn: {why:?}");
        format!("{}\u{1}", crate::model_limit::MEMORY).into()
    })
}

/// Where a group is drawn: on the `picture` of this width and height, or on a tile of its own
/// (`None`); `boxed` inside a group drawn on a layer, whose box usvg makes from the outlines of
/// the strokes; `stroked` false inside a clip, drawn filled only.
#[derive(Clone, Copy)]
struct Place {
    transform: Transform,
    picture: Option<[f32; 2]>,
    boxed: bool,
    stroked: bool,
}

impl Strokes {
    fn nodes(&mut self, group: &usvg::Group, at: Place) -> Result<(), TooMuch> {
        for node in group.children() {
            match node {
                usvg::Node::Group(g) => self.group(g, at)?,
                usvg::Node::Text(t) => self.group(t.flattened(), at)?,
                usvg::Node::Path(p) => self.path(p, at)?,
                usvg::Node::Image(i) => {
                    self.reach(i.bounding_box(), at.transform, 0.0)?;
                    if let usvg::ImageKind::SVG(tree) = i.kind() {
                        self.nodes(tree.root(), Place { boxed: false, ..at })?;
                    }
                }
            }
        }
        Ok(())
    }

    /// resvg's `render_group`, with what it draws for the group: its clips, its masks, the
    /// pictures of its filters.
    fn group(&mut self, g: &usvg::Group, at: Place) -> Result<(), TooMuch> {
        let at = Place { transform: at.transform.pre_concat(g.transform()), boxed: at.boxed || g.should_isolate(), ..at };
        let mut clip = g.clip_path();
        let mut clipped = at.transform;
        while let Some(c) = clip {
            clipped = clipped.pre_concat(c.transform());
            self.nodes(c.root(), Place { transform: clipped, boxed: true, stroked: false, ..at })?;
            clip = c.clip_path();
        }
        let mut mask = g.mask();
        while let Some(m) = mask {
            self.reach(m.rect().to_rect(), at.transform, 0.0)?;
            self.nodes(m.root(), at)?;
            mask = m.mask();
        }
        let (sx, sy) = at.transform.get_scale();
        for primitive in g.filters().iter().flat_map(|f| f.primitives()) {
            if let usvg::filter::Kind::Image(image) = primitive.kind() {
                self.nodes(image.root(), Place { transform: Transform::from_scale(sx, sy), picture: None, ..at })?;
            }
        }
        self.nodes(g, at)
    }

    fn path(&mut self, p: &usvg::Path, at: Place) -> Result<(), TooMuch> {
        // A path that is not drawn is not stroked, but usvg still makes its outline for the box.
        let at = Place { stroked: at.stroked && p.is_visible(), ..at };
        // The scale tiny-skia makes the stroke at, and the smallest one in any direction: a
        // squeezed dash is as fine as a short one.
        let (scale, fine) = (tiny_skia::PathStroker::compute_resolution_scale(&at.transform), least_scale(at.transform));
        let stroke = p.stroke().filter(|_| at.stroked || at.boxed);
        let width = stroke.map_or(0.0, |s| s.width().get());
        if p.is_visible() {
            // A pattern's tile is drawn on a pixmap of its own, scaled and not moved (`path.rs`).
            for paint in p.fill().map(|f| f.paint()).into_iter().chain(p.stroke().map(|s| s.paint())) {
                if let usvg::Paint::Pattern(pattern) = paint {
                    let (sx, sy) = at.transform.pre_concat(pattern.transform()).get_scale();
                    self.nodes(pattern.root(), Place { transform: Transform::from_scale(sx, sy), picture: None, ..at })?;
                }
            }
            self.reach(p.data().bounds(), at.transform, if at.stroked { width * scale } else { 0.0 })?;
        }
        let Some(stroke) = stroke else { return Ok(()) };
        let pen = tiny_skia::Stroke { dash: None, ..stroke.to_tiny_skia() };
        let dashes = stroke.dasharray().filter(|_| at.stroked);
        let thin = hairline(width, p.rendering_mode().use_shape_antialiasing(), at.transform);
        // The length of the pieces that cannot touch the picture, and of the others.
        let mut length = [0.0_f32; 2];
        for (segment, piece, n) in pieces(p.data()) {
            if n > 1 {
                let far = piece.iter().map(|p| p.x.abs().max(p.y.abs())).fold(0.0, f32::max) + width;
                // The outline for the drawing, at its scale, and the one for usvg's box, at 1.
                for scale in [(at.stroked && !thin).then_some(scale), at.boxed.then_some(1.0)].into_iter().flatten() {
                    if far * scale > NEAR {
                        self.outline = self.outline.saturating_add(outline(piece[0], segment, &pen, scale).saturating_sub(ORDINARY));
                    }
                }
                let [across, down] = [piece.map(|p| p.x), piece.map(|p| p.y)].map(|v| most(v) - least(v));
                if dashes.is_some() && (across.max(down) + width) * scale > MEASURED_FROM {
                    self.outline = self.outline.saturating_add(MEASURED);
                }
                if self.outline > OUTLINE_MOST {
                    return Err(TooMuch::Outline);
                }
            }
            if n > 0 && dashes.is_some() {
                let long: f32 = piece[..=n].windows(2).map(|two| two[0].distance(two[1])).sum();
                // Of a piece that touches the picture, no more is seen than fits across it.
                let seen = match at.picture {
                    Some(size) if !touches(piece, at.transform, width * scale, size) => 0.0,
                    Some([w, h]) => long.min((w.hypot(h) + 2.0 * width * scale) / fine),
                    None => long,
                };
                length[0] += long - seen;
                length[1] += seen;
            }
        }
        match dashes {
            Some(dashes) => self.dashed(dashes, length, if thin { 1.0 } else { (width * scale).max(2.0) }, [fine, scale]),
            None => Ok(()),
        }
    }

    /// The dashes of a path whose pieces are `length` long, unseen and seen, with a stroke
    /// `wide` pixels wide: `dashes` is its pattern, in units of `fine` to `scale` pixels.
    fn dashed(&mut self, dashes: &[f32], length: [f32; 2], wide: f32, [fine, scale]: [f32; 2]) -> Result<(), TooMuch> {
        let period: f32 = dashes.iter().sum();
        // tiny-skia's own count.
        let [unseen, mut seen] = length.map(|l| l * (dashes.len() / 2) as f32 / period);
        let cut = (DASHES_OF_ONE / (unseen + seen)).min(1.0);
        seen *= wide * if wide > 1.0 && period * fine < FINE_PERIOD { FINE * period * scale } else { 1.0 };
        self.dashes += (seen + unseen) * cut;
        // Not a number is too much as well.
        if self.dashes <= DASHES_MOST { Ok(()) } else { Err(TooMuch::Dashes) }
    }

    /// The corners of `bounds` drawn with `transform`, and `width` pixels of stroke around them,
    /// within `REACH_MOST`; numbers that are not numbers are too far as well.
    fn reach(&mut self, bounds: tiny_skia::Rect, transform: Transform, width: f32) -> Result<(), TooMuch> {
        // `f32::max` would pass over a corner that is not a number.
        let farther = |far: f32, v: f32| if v.is_nan() || v > far { v } else { far };
        let far = corners(bounds, transform).iter().flat_map(|p| [p.x.abs(), p.y.abs()]).fold(0.0, farther) + width;
        self.reach = self.reach.max(far);
        if far <= REACH_MOST { Ok(()) } else { Err(TooMuch::Reach) }
    }
}

/// The corners of `bounds` drawn with `transform`.
pub(super) fn corners(bounds: tiny_skia::Rect, transform: Transform) -> [Point; 4] {
    let mut corners = [(bounds.left(), bounds.top()), (bounds.right(), bounds.top()), (bounds.left(), bounds.bottom()), (bounds.right(), bounds.bottom())].map(|(x, y)| Point::from_xy(x, y));
    transform.map_points(&mut corners);
    corners
}

/// The pieces of a path: each with its points from where it starts (an end said more than once
/// changes nothing) and how many it adds, none for a move.
pub(super) fn pieces(path: &tiny_skia::Path) -> impl Iterator<Item = (PathSegment, [Point; 4], usize)> + '_ {
    let (mut from, mut start) = (Point::zero(), Point::zero());
    path.segments().map(move |segment| {
        let ([a, b, to], n) = match segment {
            PathSegment::MoveTo(to) => {
                start = to;
                ([to; 3], 0)
            }
            PathSegment::LineTo(to) => ([to; 3], 1),
            PathSegment::QuadTo(a, to) => ([a, to, to], 2),
            PathSegment::CubicTo(a, b, to) => ([a, b, to], 3),
            // The line back to where the piece began.
            PathSegment::Close => ([start; 3], 1),
        };
        (segment, [std::mem::replace(&mut from, to), a, b, to], n)
    })
}

/// Whether a piece through `points`, drawn with `transform` and `width` pixels of stroke,
/// can touch a picture of `size`.
fn touches(mut points: [Point; 4], transform: Transform, width: f32, [w, h]: [f32; 2]) -> bool {
    transform.map_points(&mut points);
    let (xs, ys) = (points.map(|p| p.x), points.map(|p| p.y));
    most(xs) + width >= 0.0 && least(xs) - width <= w && most(ys) + width >= 0.0 && least(ys) - width <= h
}

pub(super) fn least(v: [f32; 4]) -> f32 {
    v.into_iter().fold(f32::MAX, f32::min)
}

pub(super) fn most(v: [f32; 4]) -> f32 {
    v.into_iter().fold(f32::MIN, f32::max)
}

/// The smallest scale of `t` in any direction (the largest is at most 1.42 times tiny-skia's
/// `compute_resolution_scale`).
fn least_scale(t: Transform) -> f32 {
    let half = (t.sx * t.sx + t.ky * t.ky + t.kx * t.kx + t.sy * t.sy) / 2.0;
    let area = (t.sx * t.sy - t.kx * t.ky).abs();
    area / (half + (half * half - area * area).max(0.0).sqrt()).sqrt()
}

/// tiny-skia's `treat_as_hairline`: a stroke under a pixel wide is drawn as a line, and no
/// outline is made of it.
fn hairline(width: f32, smooth: bool, transform: Transform) -> bool {
    let long = |x: f32, y: f32| x.abs().max(y.abs()) + x.abs().min(y.abs()) / 2.0;
    width == 0.0 || (smooth && long(transform.sx * width, transform.ky * width) <= 1.0 && long(transform.kx * width, transform.sy * width) <= 1.0)
}

/// The points of the outline tiny-skia makes of the stroke of one curve.
fn outline(from: Point, curve: PathSegment, pen: &tiny_skia::Stroke, scale: f32) -> usize {
    let mut alone = tiny_skia::PathBuilder::new();
    alone.move_to(from.x, from.y);
    match curve {
        PathSegment::QuadTo(a, to) => alone.quad_to(a.x, a.y, to.x, to.y),
        PathSegment::CubicTo(a, b, to) => alone.cubic_to(a.x, a.y, b.x, b.y, to.x, to.y),
        _ => return 0,
    }
    alone.finish().and_then(|path| path.stroke(pen, scale)).map_or(0, |made| made.points().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `fit` says of the made-up SVG `body`: a picture of 100 units a side, drawn at 2048 px
    /// as the viewer and the thumbnails draw it. Every number in these tests is made up.
    fn said(body: &str) -> Result<Strokes, TooMuch> {
        said_in("0 0 100 100", body)
    }

    fn said_in(view: &str, body: &str) -> Result<Strokes, TooMuch> {
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100" viewBox="{view}">{body}</svg>"#);
        let tree = usvg::Tree::from_str(&text, &crate::decode::usvg_plain()).unwrap();
        let scale = 2048.0 / tree.size().width();
        fit(&tree, Transform::from_scale(scale, scale), [2048, 2048])
    }

    /// A path of `pairs` pairs of curves `size` units wide, with a stroke `width` wide.
    fn curves(size: &str, pairs: usize, width: &str) -> String {
        let pair = format!("C{size} 0 {size} {size} 50 {size}C-{size} {size} -{size} 0 0 0");
        format!(r#"<path fill="none" stroke="red" stroke-width="{width}" d="M0 0{}"/>"#, pair.repeat(pairs))
    }

    /// E.41: tiny-skia panics on these, and the program closes on some (a ring of 1e8 units).
    #[test]
    fn e41_what_reaches_too_far_is_refused() {
        let far = [
            ("a rect", r#"<rect x="-1e8" y="-1e8" width="2e8" height="2e8"/>"#.to_string()),
            ("a ring", r#"<path d="M-1e8 -1e8H1e8V1e8H-1e8ZM10 10V90H90V10Z"/>"#.to_string()),
            ("a circle", r#"<circle r="1e8"/>"#.to_string()),
            ("a wide stroke", r#"<path fill="none" stroke="red" stroke-width="2e8" d="M10 10H90V90H10Z"/>"#.to_string()),
            ("a wide stroke far away", r#"<path fill="none" stroke="red" stroke-width="1e18" d="M0 0L1e20 1e20L0 2e20"/>"#.to_string()),
            ("scaled", r#"<g transform="scale(1e8)"><rect x="-1" y="-1" width="2" height="2"/></g>"#.to_string()),
            ("a clip", r##"<clipPath id="c"><rect x="-1e8" y="-1e8" width="2e8" height="2e8"/></clipPath><rect clip-path="url(#c)" width="100" height="100"/>"##.to_string()),
            ("used", r##"<defs><circle id="c" r="1e8"/></defs><use xlink:href="#c"/>"##.to_string()),
            ("curves", curves("1e8", 1, "10")),
        ];
        for (what, body) in far {
            assert_eq!(said(&body).err(), Some(TooMuch::Reach), "{what}");
        }
        // A background far larger than the picture, a line that leaves it, a stroke that covers it.
        for body in [r#"<rect x="-1e5" y="-1e5" width="2e5" height="2e5"/>"#, r#"<path stroke="red" d="M0 0L1e6 3e6"/>"#, r#"<path stroke="red" stroke-width="1e4" d="M0 0L100 100"/>"#] {
            assert!(said(body).is_ok(), "{body}");
        }
    }

    /// E.65: a corner that is not a number (`f32::max` passes over it) is too far as well.
    #[test]
    fn e65_a_corner_that_is_no_number_is_too_far() {
        let square = tiny_skia::Rect::from_ltrb(0.0, 0.0, 1.0, 1.0).unwrap();
        let reach = |t: Transform| Strokes::default().reach(square, t, 0.0);
        assert_eq!(reach(Transform::identity()), Ok(()));
        let (nan, inf) = (f32::NAN, f32::INFINITY);
        // All the corners, one number of each, only some corners (infinite times 0).
        for t in [[nan; 6], [1.0, 0.0, 0.0, 1.0, nan, 0.0], [1.0, 0.0, 0.0, 1.0, 0.0, nan], [1.0, 0.0, 0.0, inf, 0.0, 0.0], [inf, 0.0, 0.0, 1.0, 0.0, 0.0]] {
            let [sx, ky, kx, sy, tx, ty] = t;
            assert_eq!(reach(Transform::from_row(sx, ky, kx, sy, tx, ty)), Err(TooMuch::Reach), "{t:?}");
        }
        // As a file says it: scales whose product is infinite, and one more, 0 times it. It was
        // said to reach nowhere.
        let scales = r#"<g transform="scale(1e30)">"#.repeat(3) + r#"<rect width="1" height="1"/></g></g></g>"#;
        assert_eq!(said(&scales).err(), Some(TooMuch::Reach));
    }

    /// What `far_drawing` can put on its layer FAR.
    const FAR_KINDS: [&str; 9] = ["a solid", "a filled hatch", "a hatch of lines", "a dashed line", "a thick line", "a circle", "a small text", "a huge text", "a picture"];

    /// A made-up drawing of 100 units, with on a layer off in the file one thing of each kind that
    /// reaches `d` units, around the drawing or (`away`) on one side of it.
    fn far_drawing(kind: &str, d: f64, away: bool) -> crate::cad::Drawing {
        let (lo, hi) = if away { (d * 0.9, d) } else { (-d, d) };
        let ring = format!("10\n{lo:e}\n20\n{lo:e}\n10\n{hi:e}\n20\n{lo:e}\n10\n{hi:e}\n20\n{hi:e}\n10\n{lo:e}\n20\n{hi:e}\n");
        let hatch = |name: &str, solid: u8, lines: &str| format!("0\nHATCH\n8\nFAR\n10\n0\n20\n0\n30\n0\n2\n{name}\n70\n{solid}\n71\n0\n91\n1\n92\n2\n72\n0\n73\n1\n93\n4\n{ring}97\n0\n75\n0\n76\n1\n{lines}98\n0\n");
        let line = |more: &str| format!("0\nLINE\n8\nFAR\n{more}10\n{lo:e}\n20\n{lo:e}\n30\n0\n11\n{hi:e}\n21\n{hi:e}\n31\n0\n");
        let text = |h: f64| format!("0\nTEXT\n8\nFAR\n10\n{lo:e}\n20\n{hi:e}\n30\n0\n40\n{h:e}\n50\n30\n1\nFAR AWAY\n");
        let entity = match kind {
            "a solid" => format!("0\nSOLID\n8\nFAR\n10\n{lo:e}\n20\n{lo:e}\n30\n0\n11\n{hi:e}\n21\n{lo:e}\n31\n0\n12\n{lo:e}\n22\n{hi:e}\n32\n0\n13\n{hi:e}\n23\n{hi:e}\n33\n0\n"),
            "a filled hatch" => hatch("SOLID", 1, ""),
            "a hatch of lines" => hatch("MADEUP", 0, &format!("52\n0\n41\n1\n77\n0\n78\n1\n53\n45\n43\n0\n44\n0\n45\n0\n46\n{:e}\n79\n0\n", d / 10.0)),
            "a dashed line" => line(&format!("6\nDASHED\n48\n{:e}\n", d / 1000.0)),
            "a thick line" => line("370\n211\n"),
            "a circle" => format!("0\nCIRCLE\n8\nFAR\n10\n{:e}\n20\n0\n30\n0\n40\n{:e}\n", (lo + hi) / 2.0, (hi - lo) / 2.0),
            "a small text" => text(1.0),
            "a huge text" => text(d / 10.0),
            // The rest of its layer; the picture is put below.
            _ => line(""),
        };
        let dxf = format!("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n1\n0\nLTYPE\n2\nDASHED\n70\n0\n3\nmade up\n72\n65\n73\n2\n40\n15\n49\n10\n74\n0\n49\n-5\n74\n0\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n70\n2\n0\nLAYER\n2\nNEAR\n70\n0\n62\n1\n6\nCONTINUOUS\n0\nLAYER\n2\nFAR\n70\n0\n62\n-3\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nNEAR\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n{entity}0\nENDSEC\n0\nEOF\n");
        let mut drawing = crate::cad::read(dxf.as_bytes(), "far.dxf").unwrap();
        if kind == "a picture" {
            let mut png = Vec::new();
            image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            let png: std::sync::Arc<str> = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png).into();
            let place = crate::cad::Item::Image { corners: [[lo, lo], [hi, lo], [hi, hi], [lo, hi]], png };
            *std::sync::Arc::make_mut(&mut drawing.items).last_mut().unwrap() = place;
        }
        drawing
    }

    /// The views of `drawing` the program makes: as in the file, FAR turned on, off again, and
    /// only FAR.
    fn far_views(drawing: &crate::cad::Drawing) -> [crate::cad::Drawing; 4] {
        let far = drawing.layers.iter().position(|l| l.name == "FAR").unwrap();
        let with = |near: bool, on: bool| (0..drawing.layers.len()).map(|i| if i == far { on } else { near }).collect::<Vec<_>>();
        let on = drawing.with_layers(&with(true, true));
        assert!(on.shown_items().count() > drawing.shown_items().count(), "nothing turned on");
        [drawing.clone(), on.clone(), on.with_layers(&with(true, false)), drawing.with_layers(&with(false, true))]
    }

    /// E.64: a CAD drawing is not looked at by `drawable`, as what it draws is inside its picture:
    /// also what is on a layer off in the file, however far, when it is turned on. The box is made
    /// larger (`Drawing::with_layers`), whole and zoomed as much as the viewer can (100 times, on a
    /// screen of 4 pixels a point). Looked at only, never drawn: drawn by mistake it would close the
    /// whole test run.
    #[test]
    fn e64_a_far_thing_on_a_layer_turned_on_stays_in_the_picture() {
        const SIDE: f32 = crate::decode::CAD_SIDE as f32;
        for kind in FAR_KINDS {
            for (times, away) in [1e6, 1e9, 1e12, 1e30, 1e300].into_iter().flat_map(|t| [(t, false), (t, true)]) {
                for (view, d) in far_views(&far_drawing(kind, 100.0 * times, away)).iter().enumerate() {
                    for zoom in [1.0, 400.0_f32] {
                        let part = (zoom > 1.0).then_some([f64::from(SIDE) / 2.0, f64::from(SIDE) / 2.0, 5.0, 5.0]);
                        let svg = d.svg_part(crate::decode::CAD_SIDE, 1.0 / zoom, part).unwrap();
                        let tree = usvg::Tree::from_data(svg.as_bytes(), &crate::cad_svg::options()).unwrap();
                        let at = part.map_or(Transform::identity(), |[x, y, ..]| Transform::from_row(zoom, 0.0, 0.0, zoom, -x as f32 * zoom, -y as f32 * zoom));
                        let mut all = Strokes::default();
                        let within = all.nodes(tree.root(), Place { transform: at, picture: Some([SIDE; 2]), boxed: false, stroked: true });
                        assert!(within.is_ok() && all.reach < 1.5 * SIDE * zoom, "{kind} {times:e} times as far, away {away}, view {view}, zoom {zoom}: {within:?}, {all:?}");
                    }
                }
            }
        }
    }

    /// E.40: 82 KB of curves of a million units held 5.4 GB for 25 s.
    #[test]
    fn e40_many_huge_curves_are_refused() {
        assert_eq!(said(&curves("1e6", 2000, "10")).err(), Some(TooMuch::Outline));
        // The same, dashed: measured before they are dashed, 6 MB each.
        let dashed = curves("1e6", 100, "10").replace("<path", r#"<path stroke-dasharray="1e6""#);
        assert_eq!(said(&dashed).err(), Some(TooMuch::Outline));
        // A few are a drawing: an arc of a very large radius.
        assert!(said(&curves("1e6", 20, "10")).is_ok());
    }

    /// The curves are counted wherever resvg draws them, and where usvg makes their outline.
    #[test]
    fn e40_huge_curves_are_counted_wherever_they_are_drawn() {
        let one = curves("1e5", 1, "10");
        let alone = said(&one).unwrap().outline;
        assert!(alone > 5000, "{alone}");
        let places = [
            ("used twice", format!(r##"<defs><g id="g">{one}</g></defs><use xlink:href="#g"/><use xlink:href="#g"/>"##), 2),
            ("a pattern", format!(r##"<pattern id="p" width="100" height="100" patternUnits="userSpaceOnUse">{one}</pattern><rect width="100" height="100" fill="url(#p)"/>"##), 1),
            ("a mask", format!(r##"<mask id="m">{one}</mask><rect width="100" height="100" mask="url(#m)"/>"##), 1),
            ("a marker", format!(r##"<marker id="k" overflow="visible">{one}</marker><path d="M10 10L50 50L90 10" stroke="black" marker-mid="url(#k)"/>"##), 1),
        ];
        for (what, body, times) in places {
            let counted = said(&body).unwrap().outline;
            assert!(counted >= alone * times * 9 / 10, "{what}: {counted} for {alone}");
        }
        // In a drawing of very large units they are small on the picture, and counted only where
        // usvg makes their outline at one unit a pixel: in a group drawn on a layer.
        let small = curves("1e6", 2, "10");
        assert_eq!(said_in("0 0 1e7 1e7", &small).unwrap().outline, 0);
        let boxed = said_in("0 0 1e7 1e7", &format!(r#"<g opacity="0.5">{small}</g>"#)).unwrap().outline;
        assert!(boxed > 5000, "{boxed}");
        // There even when they are not drawn.
        let hidden = small.replace("<path", r#"<path visibility="hidden""#);
        assert_eq!(said_in("0 0 1e7 1e7", &format!(r#"<g opacity="0.5">{hidden}</g>"#)).unwrap().outline, boxed);
        assert_eq!(said(&hidden).unwrap().outline, 0);
        // A stroke under a pixel wide is drawn as a line: no outline.
        assert_eq!(said(&curves("1e5", 1, "0.01")).unwrap().outline, 0);
    }

    /// E.42: dashes.
    #[test]
    fn e42_dashes_are_counted_by_what_they_cost() {
        let line = |more: &str, d: &str| format!(r#"<path fill="none" stroke="red" {more} d="{d}"/>"#);
        // 20 dashes of a stroke 2.048 pixels wide (0.1 units).
        let few = said(&line(r#"stroke-width="0.1" stroke-dasharray="3 2""#, "M0 50H100")).unwrap().dashes;
        assert!((few - 40.96).abs() < 0.1, "{few}");
        // Ten times as wide: ten times as much.
        let wide = said(&line(r#"stroke-width="1" stroke-dasharray="3 2""#, "M0 50H100")).unwrap().dashes;
        assert!((wide - 409.6).abs() < 1.0, "{wide}");
        // Out of the picture: one each, whatever the width; of a line through it, what fits across.
        let unseen = said(&line(r#"stroke-width="1" stroke-dasharray="3 2""#, "M0 300H1000")).unwrap().dashes;
        assert!((unseen - 200.0).abs() < 0.5, "{unseen}");
        let through = said(&line(r#"stroke-width="1" stroke-dasharray="3 2""#, "M0 50H100000")).unwrap().dashes;
        assert!(through > 20000.0 && through < 21000.0, "{through}");
        // 71 KB of lines with dashes of a fifth of a pixel took 220 s; one such line as wide as the picture, 5 s.
        assert_eq!(said(&line(r#"stroke-width="0.5" stroke-dasharray="0.01""#, "M0 50H100").repeat(800)).err(), Some(TooMuch::Dashes));
        assert_eq!(said(&line(r#"stroke-width="9" stroke-dasharray="0.01""#, "M0 50H100")).err(), Some(TooMuch::Dashes));
        // The same fine dashes, made by a scale in one direction only: 11 s.
        let squeezed = format!(r#"<g transform="scale(0.001 1)">{}</g>"#, line(r#"stroke-width="9" stroke-dasharray="10""#, "M0 50H100000"));
        assert_eq!(said(&squeezed).err(), Some(TooMuch::Dashes));
        // 9 KB of the same long dashed line used 400 times took 50 s.
        let used = format!(r##"<defs>{}</defs>{}"##, line(r#"id="a" stroke-dasharray="1""#, "M0 300H9e5"), r##"<use xlink:href="#a"/>"##.repeat(400));
        assert_eq!(said(&used).err(), Some(TooMuch::Dashes));
        // 5,000 dashed lines across the picture are a drawing.
        let drawing: String = (0..5000).map(|k| line(r#"stroke-width="0.1" stroke-dasharray="3 2""#, &format!("M0 {}H100", k % 100))).collect();
        assert!(said(&drawing).is_ok());
    }

    /// What must open: a map in its own coordinates, far from the origin, and a technical drawing
    /// with arcs of a very large radius and centre lines.
    #[test]
    fn maps_and_technical_drawings_are_drawn() {
        let (x, y) = (500_000, 4_000_000);
        let mut map = r#"<rect x="-1e7" y="-1e7" width="2e7" height="2e7" fill="white"/>"#.to_string();
        for k in 0..2000 {
            let (px, py) = (x + (k * 37) % 20000 - 10000, y + (k * 91) % 20000 - 10000);
            map += &format!(r#"<path fill="none" stroke="black" stroke-width="2" d="M{px} {py}c30 0 60 20 80 80s40 90 120 60"/>"#);
            map += &format!(r#"<path fill="none" stroke="black" stroke-dasharray="5 3" d="M{px} {py}l900 400l-300 800"/>"#);
        }
        let mut sheet = String::new();
        for k in 0..300 {
            let (r, y) = ([500, 5000, 50000, 100_000][k % 4], 10 + k % 270);
            sheet += &format!(r#"<path fill="none" stroke="black" stroke-width="0.35" d="M10 {y}A{r} {r} 0 0 1 410 {y}"/>"#);
            sheet += &format!(r#"<path fill="none" stroke="black" stroke-width="0.25" stroke-dasharray="8 2 1 2" d="M-200 {y}H620"/>"#);
        }
        sheet += &r#"<circle fill="none" stroke="black" stroke-width="0.5" cx="-3000" cy="100" r="20000"/>"#.repeat(40);
        for counted in [said_in(&format!("{x} {y} 1000 1000"), &map).unwrap(), said_in("0 0 420 297", &sheet).unwrap()] {
            assert!(counted.outline < OUTLINE_MOST / 8 && counted.dashes < DASHES_MOST / 8.0, "{counted:?}");
        }
    }

    /// Such a file is refused by `decode`, in the words of an SVG that would take too much
    /// memory, and an ordinary one with curves and dashes is drawn. Never the ring or the wide
    /// stroke of `e41_what_reaches_too_far_is_refused` here: drawn by mistake, they close the
    /// whole test run and not this test only.
    #[test]
    fn e40_e42_decode_refuses_what_cannot_be_drawn() {
        let file = |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">{body}</svg>"#);
        for body in [r#"<rect x="-1e8" y="-1e8" width="2e8" height="2e8"/>"#, r#"<path fill="none" stroke="red" stroke-width="9" stroke-dasharray="0.01" d="M0 50H100"/>"#] {
            let error = crate::decode::decode(file(body).as_bytes(), "x.svg").map(|_| ()).unwrap_err();
            assert_eq!(error, format!("{}\u{1}", crate::model_limit::MEMORY), "{body}");
        }
        let ordinary = r#"<path fill="none" stroke="red" stroke-width="2" stroke-dasharray="3 2" d="M10 10C40 0 60 100 90 90"/>"#;
        assert!(crate::decode::decode(file(ordinary).as_bytes(), "x.svg").is_ok());
    }
}
