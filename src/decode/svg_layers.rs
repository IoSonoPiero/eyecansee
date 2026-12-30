//! The memory resvg 0.50.0 takes to draw an SVG, counted on its `usvg::Tree` before it is drawn
//! (DS2N). resvg draws each group with an opacity, a mask, a clip, a filter or a blend on a layer
//! of its own, as large as what the group holds and up to 5 times the canvas a side, and keeps
//! the layers of the groups one inside the other all at once: 126 of them, each as large as the
//! canvas, held 2 GB at 2048 px, from a file of 2.7 KB.
//!
//! The count follows resvg's own steps (`render.rs`, `mask.rs`, `clip.rs`, `image.rs`,
//! `path.rs`), with the same sizes; a filter's results are counted as one layer each.

use super::svg_painted;
use resvg::{tiny_skia, usvg};

/// Bytes of the layers resvg makes to draw a tree, added up to the largest number and no further
/// (audit 0.80.0, S30b.5: they went round to 0): the most held at once, and all of them made one after the other (their time: about 1.5 s a GB in a release build, measured 19/12/2026).
/// And the pixels its shapes paint on them (`svg_painted`, E.53).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Layers {
    pub held: u64,
    pub all: u64,
    pub painted: u64,
}

impl Layers {
    /// `self` made, then `next`: what they hold is not held together.
    fn then(self, next: Layers) -> Layers {
        Layers { held: self.held.max(next.held), all: self.all.saturating_add(next.all), painted: self.painted.saturating_add(next.painted) }
    }

    /// A layer of `bytes` held while `inside` is made.
    fn around(bytes: u64, inside: Layers) -> Layers {
        Layers { held: bytes.saturating_add(inside.held), all: bytes.saturating_add(inside.all), ..inside }
    }

    /// Whether this is no more than `most`.
    fn within(self, most: Layers) -> bool {
        self.held <= most.held && self.all <= most.all && self.painted <= most.painted
    }
}

/// The most the layers of one SVG may take (DS2N, Piero 19/12): 1 GiB at once, 4 GiB in all
/// (about 6 s). The 3101 SVGs of a Fedora system take at most about 150 MiB at once and 1.3 GiB
/// in all at 2048 px [measured 19/12/2026 with a first count]. And what may be painted on them
/// (E.53): drawn smaller beyond it as well.
pub(super) const LAYERS_MOST: Layers = Layers { held: 1 << 30, all: 4 << 30, painted: svg_painted::PAINTED_MOST };

/// `scale`, or the largest smaller one found at which drawing `tree` takes no more than `most`.
/// The layers go with the square of the scale, but for the 2 pixels resvg adds a side: tried
/// again, a little smaller, until they fit. `None` when they do not after eight times, not a scale at
/// which they would take more (audit 0.80.0, V30b.4): groups with a filter one inside the other, each
/// turned, make layers that grow with each at any scale.
pub(super) fn fit(tree: &usvg::Tree, scale: f32, most: Layers) -> Option<f32> {
    let size = tree.size();
    let mut scale = scale;
    for _ in 0..=8 {
        let canvas = [(size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32];
        let taken = layers(tree, tiny_skia::Transform::from_scale(scale, scale), canvas);
        if taken.within(most) {
            return Some(scale);
        }
        let share = [(most.held, taken.held), (most.all, taken.all), (most.painted, taken.painted)].map(|(most, taken)| most as f64 / taken as f64).into_iter().fold(1.0, f64::min);
        scale *= (share.sqrt() * 0.95) as f32;
    }
    None
}

/// The layers resvg makes to draw `tree` with `transform` on a pixmap of `size` pixels.
pub(super) fn layers(tree: &usvg::Tree, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
    let walk = Walk { most: most_layer(size) };
    walk.nodes(tree.root(), transform, size)
}

/// resvg's `max_filter_bbox`: no layer is larger than this, 5 times a pixmap a side.
fn most_layer([w, h]: [u32; 2]) -> tiny_skia::IntRect {
    let side = |n: u32| i32::try_from(n).unwrap_or(i32::MAX).saturating_mul(-2);
    tiny_skia::IntRect::from_xywh(side(w), side(h), w.saturating_mul(5), h.saturating_mul(5))
        .unwrap_or_else(|| tiny_skia::IntRect::from_ltrb(i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2).unwrap())
}

fn bytes([w, h]: [u32; 2]) -> u64 {
    (4 * u64::from(w)).saturating_mul(u64::from(h))
}

/// No layer, but `pixels` painted.
fn painted(pixels: u64) -> Layers {
    Layers { painted: pixels, ..Layers::default() }
}

/// One drawing, with resvg's `Context`: the largest layer of the pixmap it began on.
struct Walk {
    most: tiny_skia::IntRect,
}

impl Walk {
    fn nodes(&self, group: &usvg::Group, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
        group.children().iter().fold(Layers::default(), |done, node| done.then(self.node(node, transform, size)))
    }

    fn node(&self, node: &usvg::Node, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
        match node {
            usvg::Node::Group(g) => self.group(g, transform, size),
            usvg::Node::Text(t) => self.group(t.flattened(), transform, size),
            usvg::Node::Path(p) if p.is_visible() => self.path(p, transform).then(painted(svg_painted::path(p, transform, size, true))),
            usvg::Node::Path(_) => Layers::default(),
            usvg::Node::Image(i) if !i.is_visible() => Layers::default(),
            // An SVG inside: drawn on a pixmap as large as the one it is drawn on (`image.rs`).
            usvg::Node::Image(i) => match i.kind() {
                usvg::ImageKind::SVG(tree) => Layers::around(bytes(size), layers(tree, transform, size)),
                _ => painted(svg_painted::picture(i, transform, size)),
            },
        }
    }

    /// A pattern's tile is drawn on a pixmap of its own, each time a path is filled or stroked
    /// with it (`path.rs`, `render_pattern_pixmap`).
    fn path(&self, path: &usvg::Path, transform: tiny_skia::Transform) -> Layers {
        let paints = path.fill().map(|f| f.paint()).into_iter().chain(path.stroke().map(|s| s.paint()));
        paints.fold(Layers::default(), |done, paint| {
            let usvg::Paint::Pattern(pattern) = paint else { return done };
            let (sx, sy) = transform.pre_concat(pattern.transform()).get_scale();
            let rect = pattern.rect();
            let tile = [(rect.width() * sx).round() as u32, (rect.height() * sy).round() as u32];
            if tile.contains(&0) {
                return done;
            }
            done.then(Layers::around(bytes(tile), self.nodes(pattern.root(), tiny_skia::Transform::from_scale(sx, sy), tile)))
        })
    }

    /// resvg's `render_group`: a group that is not isolated draws on the pixmap it is in; one
    /// that is, on a layer as large as what it holds, 2 pixels more a side without a filter,
    /// within `most`. A group with a filter is drawn on its layer not turned (nor skewed), only
    /// scaled, and put turned on the pixmap after (`rest`, since resvg 0.50).
    fn group(&self, g: &usvg::Group, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
        let transform = transform.pre_concat(g.transform());
        if !g.should_isolate() {
            return self.nodes(g, transform, size);
        }
        let Some((walk, transform)) = self.unturned(g, transform) else { return Layers::default() };
        walk.isolated(g, transform)
    }

    /// resvg's `rest` of `render_group`: for a group with a filter, the turn of `transform` taken
    /// away, with the largest layer turned back as well; for one without, as they are.
    fn unturned(&self, g: &usvg::Group, transform: tiny_skia::Transform) -> Option<(Walk, tiny_skia::Transform)> {
        let rest = if g.filters().is_empty() {
            tiny_skia::Transform::identity()
        } else {
            let (sx, sy) = (transform.sx.hypot(transform.ky), transform.kx.hypot(transform.sy));
            tiny_skia::Transform::from_row(transform.sx / sx, transform.ky / sx, transform.kx / sy, transform.sy / sy, 0.0, 0.0)
        };
        let back = rest.invert()?;
        let most = self.most.to_rect().transform(back)?.round_out()?;
        Some((Walk { most }, back.pre_concat(transform)))
    }

    /// resvg's `render_layer`: the layer of the isolated group `g` and what is drawn on it.
    fn isolated(&self, g: &usvg::Group, transform: tiny_skia::Transform) -> Layers {
        let Some(area) = self.layer(g, transform) else { return Layers::default() };
        let shifted = tiny_skia::Transform::from_translate(-area.x() as f32, -area.y() as f32).pre_concat(transform);
        let own = [area.width(), area.height()];
        let mut inside = self.nodes(g, shifted, own);
        // Each result of a filter is a copy of the region, kept to the end of the filter
        // (`filter/mod.rs`) [Inference]: an Adwaita icon with one filter primitive on a layer of
        // 400 MiB held 811 MiB, measured, about one copy more.
        let results: usize = g.filters().iter().map(|f| f.primitives().len()).sum();
        let copies = (results as u64).saturating_mul(bytes(own));
        inside = inside.then(Layers { held: copies, all: copies, painted: 0 });
        // What a filter takes from elsewhere in the file, drawn on its region (`filter/mod.rs`).
        let (sx, sy) = transform.get_scale();
        for primitive in g.filters().iter().flat_map(|f| f.primitives()) {
            if let usvg::filter::Kind::Image(image) = primitive.kind() {
                inside = inside.then(self.nodes(image.root(), tiny_skia::Transform::from_scale(sx, sy), own));
            }
        }
        if let Some(clip) = g.clip_path() {
            inside = inside.then(self.clip(clip, shifted, own));
        }
        if let Some(mask) = g.mask() {
            inside = inside.then(self.mask(mask, shifted, own));
        }
        Layers::around(bytes(own), inside)
    }

    /// resvg's `mask::apply`: a pixmap as large as the layer, held while its alpha (a byte a
    /// pixel) and what the mask holds are drawn, then while the mask's own mask is applied.
    fn mask(&self, mask: &usvg::Mask, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
        let drawn = Layers::around(bytes(size) / 4, self.nodes(mask.root(), transform, size));
        let next = mask.mask().map(|m| self.mask(m, transform, size)).unwrap_or_default();
        Layers::around(bytes(size), drawn.then(next))
    }

    /// The layer resvg makes for the isolated group `g`, or none when it makes none.
    fn layer(&self, g: &usvg::Group, transform: tiny_skia::Transform) -> Option<tiny_skia::IntRect> {
        let b = g.layer_bounding_box()?.transform(transform)?;
        let area = if g.filters().is_empty() {
            tiny_skia::IntRect::from_xywh(
                (b.x().floor() as i32).checked_sub(2)?,
                (b.y().floor() as i32).checked_sub(2)?,
                (b.width().ceil() as u32).checked_add(4)?,
                (b.height().ceil() as u32).checked_add(4)?,
            )?
        } else {
            tiny_skia::IntRect::from_xywh(b.x().floor() as i32, b.y().floor() as i32, b.width().ceil().max(1.0) as u32, b.height().ceil().max(1.0) as u32)?
        };
        within(area, self.most)
    }

    /// resvg's `clip::apply`: a pixmap as large as the layer, one more for each group inside
    /// with a clip of its own, and the clip's own clip after.
    fn clip(&self, clip: &usvg::ClipPath, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
        let transform = transform.pre_concat(clip.transform());
        let mut done = Layers::around(bytes(size), self.clipped(clip.root(), transform, size));
        if let Some(next) = clip.clip_path() {
            done = done.then(self.clip(next, transform, size));
        }
        done
    }

    /// The shapes of a clip, filled only, and the groups with a clip inside it, each drawn on a
    /// pixmap as large as the layer.
    fn clipped(&self, group: &usvg::Group, transform: tiny_skia::Transform, size: [u32; 2]) -> Layers {
        group.children().iter().fold(Layers::default(), |done, node| {
            let g = match node {
                usvg::Node::Group(g) => g,
                usvg::Node::Text(t) => t.flattened(),
                usvg::Node::Path(p) => return done.then(painted(svg_painted::path(p, transform, size, false))),
                usvg::Node::Image(_) => return done,
            };
            let transform = transform.pre_concat(g.transform());
            done.then(match g.clip_path() {
                Some(clip) => Layers::around(bytes(size), self.clipped(g, transform, size).then(self.clip(clip, transform, size))),
                None => self.clipped(g, transform, size),
            })
        })
    }
}

/// resvg's `fit_to_rect`: `r` cut to `bounds`.
fn within(r: tiny_skia::IntRect, bounds: tiny_skia::IntRect) -> Option<tiny_skia::IntRect> {
    let (left, top) = (r.left().max(bounds.left()), r.top().max(bounds.top()));
    let (right, bottom) = (r.right().min(bounds.right()), r.bottom().min(bounds.bottom()));
    tiny_skia::IntRect::from_ltrb(left, top, right, bottom)
}

#[cfg(test)]
mod tests {
    use super::Layers;
    use crate::decode::{decode, svg_within, usvg_options};

    /// Limits smaller than `LAYERS_MOST`, for tests that stay quick in a debug build (resvg
    /// draws about 45 s a GB there).
    const SMALL: Layers = Layers { held: 64 << 20, all: 128 << 20, ..super::LAYERS_MOST };

    /// A made-up SVG of 10 × 10 around `body` (test data, nothing real).
    fn svg(body: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"#)
    }

    /// `levels` groups with an opacity one inside the other, around `inside`.
    fn nested(levels: usize, inside: &str) -> String {
        svg(&(r#"<g opacity="0.99">"#.repeat(levels) + inside + &"</g>".repeat(levels)))
    }

    /// The SVG `text` drawn at 2048 px within `most`: its size, whether its middle is drawn, and
    /// the memory held at most and asked for in all, beyond what an empty SVG takes.
    fn drawn(text: &str, most: Layers) -> ([u32; 2], bool, usize, usize) {
        drop(usvg_options());
        let draw = |t: &str| crate::test_alloc::peak_and_asked(|| svg_within(t.as_bytes(), 2048.0, crate::decode::usvg_plain(), most, true).unwrap().0);
        let (_, base_held, base_asked) = draw(&svg(""));
        let (img, held, asked) = draw(text);
        let img = img.to_rgba8();
        let middle = img.get_pixel(img.width() / 2, img.height() / 2)[3] > 0;
        ([img.width(), img.height()], middle, held.saturating_sub(base_held), asked.saturating_sub(base_asked))
    }

    /// DS2N: 32 groups with an opacity one inside the other, around a square as large as the
    /// canvas, made 32 layers of 16 MiB at once, 512 MiB, measured; within a limit the SVG is
    /// drawn smaller, with what it holds still shown, and takes no more than the limit.
    #[test]
    fn ds2n_nested_layers_drawn_smaller_within_the_limit() {
        let (size, middle, held, _) = drawn(&nested(32, r#"<rect width="10" height="10"/>"#), SMALL);
        assert!(held as u64 <= SMALL.held, "{} MiB held", held >> 20);
        assert!(middle && size[0] < 2048 && size[0] > 256, "drawn at {size:?}, middle shown {middle}");
    }

    /// DS2N: a square well beyond the canvas makes layers up to 5 times the canvas a side, 400
    /// MiB at 2048 px: 4 groups one inside the other held 848 MiB, measured. Within the limit.
    #[test]
    fn ds2n_layers_beyond_the_canvas_within_the_limit() {
        let (size, middle, held, _) = drawn(&nested(4, r#"<rect x="-20" y="-20" width="50" height="50"/>"#), SMALL);
        assert!(held as u64 <= SMALL.held, "{} MiB held", held >> 20);
        assert!(middle && size[0] < 2048, "drawn at {size:?}, middle shown {middle}");
    }

    /// DS2N: groups with an opacity side by side hold one layer at once, but each is made in
    /// turn: 64 as large as the canvas, 1 GiB asked for in all. Within the limit.
    #[test]
    fn ds2n_layers_side_by_side_within_the_limit() {
        let (size, middle, _, asked) = drawn(&svg(&r#"<g opacity="0.9"><rect width="10" height="10"/></g>"#.repeat(64)), SMALL);
        assert!(asked as u64 <= SMALL.all, "{} MiB asked for", asked >> 20);
        assert!(middle && size[0] < 2048, "drawn at {size:?}, middle shown {middle}");
    }

    /// The layers counted for the SVG `text` at `scale`, and the scale `fit` finds for it from there
    /// with what it counts at that one. Nothing is drawn.
    fn counted(text: &str, scale: f32) -> (Layers, Option<(f32, Layers)>) {
        let tree = super::super::svg_tree(text.as_bytes(), crate::decode::usvg_plain()).unwrap();
        let at = |s: f32| {
            let side = |n: f32| (n * s).ceil() as u32;
            super::layers(&tree, resvg::tiny_skia::Transform::from_scale(s, s), [side(tree.size().width()), side(tree.size().height())])
        };
        (at(scale), super::fit(&tree, scale, super::LAYERS_MOST).map(|s| (s, at(s))))
    }

    /// Audit 0.80.0, S30b.5: a pattern of 4 GiB of pixels filled with one of 2^64 - 2^32 bytes: the
    /// two counted together went round to 0, and the first was then made whole. A made-up SVG,
    /// only counted.
    #[test]
    fn s30b_5_patterns_beyond_the_numbers_are_not_zero() {
        let text = svg(concat!(
            r#"<defs><pattern id="b" patternUnits="userSpaceOnUse" width="8589934592" height="1073741824"><rect width="1" height="1"/></pattern>"#,
            r##"<pattern id="a" patternUnits="userSpaceOnUse" width="32768" height="32768"><rect width="9" height="9" fill="url(#b)"/></pattern></defs>"##,
            r##"<rect width="10" height="10" fill="url(#a)"/>"##
        ));
        let (taken, found) = counted(&text, 1.0);
        assert!(taken.held > super::LAYERS_MOST.held && taken.all > super::LAYERS_MOST.all, "{taken:?}");
        if let Some((scale, taken)) = found {
            assert!(taken.held <= super::LAYERS_MOST.held && taken.all <= super::LAYERS_MOST.all, "at {scale}: {taken:?}");
        }
    }

    /// Audit 0.80.0, V30b.4: groups with a filter one inside the other, each turned by 45 degrees,
    /// make layers that grow with each whatever the scale: `fit` tried eight times and gave a scale
    /// all the same. None is found, and the SVG is refused, not drawn. Made up, only counted.
    #[test]
    fn v30b_4_no_scale_found_is_refused() {
        let text = |n: usize| {
            let group = r##"<g filter="url(#f)" transform="rotate(45)">"##;
            svg(&format!(
                r#"<defs><filter id="f" filterUnits="userSpaceOnUse" x="-5000000" y="-5000000" width="10000000" height="10000000"><feOffset dx="0"/></filter></defs>{}<rect width="10" height="10"/>{}"#,
                group.repeat(n),
                "</g>".repeat(n)
            ))
        };
        let mut refused = Vec::new();
        for n in 1..=28 {
            match counted(&text(n), 204.8).1 {
                Some((scale, taken)) => assert!(taken.held <= super::LAYERS_MOST.held && taken.all <= super::LAYERS_MOST.all, "{n} groups, drawn at {scale}: {taken:?}"),
                None => refused.push(n),
            }
        }
        // A few are drawn, smaller; some are not at all.
        assert!(refused.first().is_some_and(|n| *n > 8), "{refused:?}");
        let error = decode(text(refused[0]).as_bytes(), "x.svg").map(|_| ()).unwrap_err();
        assert_eq!(error, format!("{}\u{1}", crate::model_limit::MEMORY));
    }

    /// resvg 0.50 draws a group with a filter on a layer that is not turned with it: turned by 45
    /// degrees, the same square with a blur takes as large a layer as upright (resvg 0.48 made it
    /// as large as the turned square's box, twice as many pixels), counted and measured.
    /// Made-up test SVGs.
    #[test]
    fn filtered_group_turned_takes_the_layer_of_the_upright_one() {
        let text = |turn: &str| svg(&format!(r#"<defs><filter id="f"><feGaussianBlur stdDeviation="0.2"/></filter></defs><g filter="url(#f)"{turn}><rect x="3" y="3" width="4" height="4"/></g>"#));
        let layers_of = |turn: &str| {
            let tree = super::super::svg_tree(text(turn).as_bytes(), crate::decode::usvg_plain()).unwrap();
            super::layers(&tree, resvg::tiny_skia::Transform::from_scale(100.0, 100.0), [1000, 1000])
        };
        let turn = r#" transform="rotate(45 5 5)""#;
        let (upright, turned) = (layers_of(""), layers_of(turn));
        assert!(upright.held > 0, "no layer counted");
        let ratio = turned.held as f64 / upright.held as f64;
        assert!((0.95..1.05).contains(&ratio), "counted: turned {} bytes, upright {} bytes", turned.held, upright.held);
        let ((_, _, upright, _), (_, _, turned, _)) = (drawn(&text(""), super::LAYERS_MOST), drawn(&text(turn), super::LAYERS_MOST));
        let ratio = turned as f64 / upright as f64;
        assert!((0.8..1.25).contains(&ratio), "measured: turned {turned} bytes, upright {upright} bytes");
    }

    /// DS2N: an SVG within `LAYERS_MOST`, a few groups with an opacity, a mask and a filter, is
    /// drawn at 2048 px exactly as resvg draws it.
    #[test]
    fn ds2n_svg_within_the_limit_drawn_as_before() {
        use resvg::{tiny_skia, usvg};
        let text = svg(concat!(
            r#"<defs><filter id="f"><feGaussianBlur stdDeviation="0.2"/></filter><mask id="m"><rect width="8" height="8" fill="white"/></mask></defs>"#,
            r#"<g opacity="0.5"><g opacity="0.7" mask="url(#m)"><rect width="10" height="10" fill="red"/></g></g>"#,
            r#"<g filter="url(#f)"><circle cx="5" cy="5" r="3" fill="blue"/></g>"#
        ));
        let shown = decode(text.as_bytes(), "x.svg").unwrap();
        let tree = usvg::Tree::from_data(text.as_bytes(), &usvg::Options::default()).unwrap();
        let mut pixmap = tiny_skia::Pixmap::new(2048, 2048).unwrap();
        resvg::render(&tree, tiny_skia::Transform::from_scale(204.8, 204.8), &mut pixmap.as_mut());
        let before = crate::decode::preview(&image::DynamicImage::ImageRgba8(crate::decode::pixmap_rgba(&pixmap)));
        assert_eq!(shown.resolution(), [2048, 2048]);
        assert!(shown.pixels() == before.pixels(), "drawn otherwise");
    }

    /// The system SVGs known to ask for more than `LAYERS_MOST` at 2048 px, by the end of their path:
    /// rightly drawn smaller. In Fedora 45, an icon with 27 masks and 9 pictures, 42 s at 2048 px: at
    /// 1819 px for its layers (25/12), at about 1150 for what it paints (E.53).
    const KNOWN_BEYOND: [&str; 1] = ["/Adwaita/symbolic/legacy/preferences-desktop-appearance-symbolic.svg"];

    /// DS2N: no SVG of the system is drawn smaller but those that do ask for more than the limit
    /// (`KNOWN_BEYOND`): each within `LAYERS_MOST` at 2048 px, so drawn as before. Only where there
    /// are system SVGs (`/usr/share`), so not by default.
    #[test]
    #[ignore = "reads the SVGs of the system, /usr/share: a long check, by hand"]
    fn ds2n_system_svgs_within_the_limit() {
        let out = std::process::Command::new("find").args(["/usr/share", "-name", "*.svg", "-type", "f", "-size", "-20M"]).output().unwrap();
        let (mut read, mut largest, mut smaller) = (0, Layers::default(), Vec::new());
        for path in String::from_utf8_lossy(&out.stdout).lines() {
            let Ok(tree) = std::fs::read(path).map_err(|_| ()).and_then(|b| super::super::svg_tree(&b, usvg_options()).map_err(|_| ())) else { continue };
            let size = tree.size();
            let scale = crate::decode::SVG_SIDE / size.width().max(size.height());
            let canvas = [(size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32];
            let taken = super::layers(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), canvas);
            let beyond = !taken.within(super::LAYERS_MOST);
            let drawn = super::fit(&tree, scale, super::LAYERS_MOST).unwrap_or_else(|| panic!("{path}: refused"));
            assert_eq!(drawn < scale, beyond, "{path}: drawn at {drawn} of {scale}, {} MiB at once, {} MiB in all", taken.held >> 20, taken.all >> 20);
            read += 1;
            if beyond {
                println!("{path}: {} px, {} MiB at once, {} MiB in all", (size.width().max(size.height()) * drawn).round(), taken.held >> 20, taken.all >> 20);
                smaller.push(path.to_string());
                continue;
            }
            largest = Layers { held: largest.held.max(taken.held), all: largest.all.max(taken.all), painted: largest.painted.max(taken.painted) };
        }
        println!("{read} system SVGs, the others at most {} MiB at once, {} MiB in all", largest.held >> 20, largest.all >> 20);
        smaller.retain(|path| !KNOWN_BEYOND.iter().any(|known| path.ends_with(known)));
        assert!(smaller.is_empty(), "drawn smaller, not known to be beyond the limit: {smaller:?}");
    }

    /// DS2N: every SVG of the system (`/usr/share`) as `decode` gives it now against drawn as
    /// before (resvg at the full scale, no `fit`): how many are the same, which differ.
    #[test]
    #[ignore = "reads and draws every SVG of the system, /usr/share, twice: a long check, by hand"]
    fn ds2n_system_svgs_same_pixels_as_before() {
        const SKIP_HELD: u64 = 3 << 30;
        let out = std::process::Command::new("find").args(["/usr/share", "-name", "*.svg", "-type", "f", "-size", "-20M"]).output().unwrap();
        let (mut same, mut unreadable) = (0, Vec::new());
        let (mut different, mut skipped) = (Vec::new(), Vec::new());
        for path in String::from_utf8_lossy(&out.stdout).lines() {
            let Ok(bytes) = std::fs::read(path) else { unreadable.push(path.to_string()); continue };
            let (Ok(tree), Ok(shown)) = (super::super::svg_tree(&bytes, usvg_options()), decode(&bytes, path)) else { unreadable.push(path.to_string()); continue };
            let size = tree.size();
            let scale = crate::decode::SVG_SIDE / size.width().max(size.height());
            let canvas = [(size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32];
            let taken = super::layers(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), canvas);
            if taken.held > SKIP_HELD {
                skipped.push(format!("{path}: {} MiB held", taken.held >> 20));
                continue;
            }
            let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(canvas[0].max(1), canvas[1].max(1)) else { unreadable.push(path.to_string()); continue };
            resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
            let before = crate::decode::preview(&image::DynamicImage::ImageRgba8(crate::decode::pixmap_rgba(&pixmap)));
            if before.resolution() == shown.resolution() && before.pixels() == shown.pixels() {
                same += 1;
            } else {
                different.push(format!("{path}: before {:?}, now {:?}", before.resolution(), shown.resolution()));
            }
        }
        println!("same {same}, different {}, skipped {}, unreadable {}", different.len(), skipped.len(), unreadable.len());
        for line in different.iter().map(|l| format!("DIFFERENT {l}")).chain(skipped.iter().map(|l| format!("SKIPPED {l}"))).chain(unreadable.iter().map(|l| format!("UNREADABLE {l}"))) {
            println!("{line}");
        }
    }
}
