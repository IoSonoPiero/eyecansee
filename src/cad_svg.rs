//! A CAD drawing (`cad::Drawing`) written as SVG for resvg: its box, the lines with their
//! weights and dashes, filled areas, texts and attached pictures, on the dark background.

use std::fmt::Write;

use crate::cad::{Anchor, BACKGROUND, Baseline, Drawing, Item, Stroke, THIN};
use crate::cad_geom::P;

/// The corners of a text's box, estimated (0.7 of the height a letter, lines 1.75 heights apart
/// as `svg` writes them), aligned as the text and turned with it.
pub(crate) fn text_box(at: P, h: f64, angle: f64, text: &str, anchor: (Anchor, Baseline)) -> [P; 4] {
    let w = 0.7 * h * text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let below = 1.75 * h * text.lines().count().saturating_sub(1) as f64;
    let x0 = match anchor.0 {
        Anchor::Start => 0.0,
        Anchor::Middle => -w / 2.0,
        Anchor::End => -w,
    };
    // Rows from the top of the letters to the bottom of the descenders of the last line.
    let (top, bottom) = match anchor.1 {
        Baseline::Alphabetic => (1.4 * h, -0.4 * h - below),
        Baseline::Middle => (0.8 * h, -0.8 * h - below),
        Baseline::Hanging => (0.0, -1.6 * h - below),
    };
    let (s, c) = angle.sin_cos();
    [[x0, bottom], [x0 + w, bottom], [x0 + w, top], [x0, top]].map(|[x, y]| [at[0] + x * c - y * s, at[1] + x * s + y * c])
}

/// A drawing in its picture: the drawing's point at the top left corner, pixels per drawing
/// unit, and the picture's width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub origin: P,
    pub scale: f64,
    pub size: [f64; 2],
}

impl Placement {
    /// The drawing's point at `uv` (0 to 1 across the picture, down from the top).
    pub(crate) fn point(&self, uv: [f64; 2]) -> P {
        [self.origin[0] + uv[0] * self.size[0] / self.scale, self.origin[1] - uv[1] * self.size[1] / self.scale]
    }

    /// Where the drawing's point `p` is in the picture, 0 to 1 (`point` backwards).
    pub(crate) fn uv(&self, p: P) -> [f64; 2] {
        [(p[0] - self.origin[0]) * self.scale / self.size[0], (self.origin[1] - p[1]) * self.scale / self.size[1]]
    }
}

#[cfg(test)]
thread_local! {
    /// Items written as SVG on this thread (audit 6.13).
    pub(crate) static WRITTEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// Pictures of a drawing's SVG given to the tree as the copy it already had (audit M.1).
    pub(crate) static SHARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// Pictures kept that `options` looked at to find a picture (NV, doubts of 16/12).
    pub(crate) static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Drawing {
    /// Box around what is shown, or the frame kept while layers are turned on and off.
    pub(crate) fn bounds(&self) -> Option<[f64; 4]> {
        self.frame.or_else(|| self.bounds_of_shown())
    }

    /// Box around what is shown: lines, and the text positions with an estimate of their size.
    pub(crate) fn bounds_of_shown(&self) -> Option<[f64; 4]> {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut add = |p: P| {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        };
        for item in self.shown_items() {
            match item {
                Item::Line { pts, .. } => pts.iter().filter(|p| !p[0].is_nan()).for_each(|&p| add(p)),
                Item::Text { at, height, angle, text, anchor, .. } => text_box(*at, *height, *angle, text, *anchor).into_iter().for_each(&mut add),
                Item::Image { corners, .. } => corners.iter().for_each(|&p| add(p)),
            }
        }
        (b[0] <= b[2] && b[1] <= b[3]).then_some(b)
    }

    /// Where the drawing goes in a picture whose long side is `side` pixels: a margin of 2%
    /// around; a drawing that is one point or one line still gets a size.
    pub(crate) fn placement(&self, side: u32) -> Option<Placement> {
        let [x0, y0, x1, y1] = self.bounds()?;
        let (w, h) = ((x1 - x0).max(f64::MIN_POSITIVE), (y1 - y0).max(f64::MIN_POSITIVE));
        let span = w.max(h) * 1.04;
        let s = f64::from(side) / span;
        let (pw, ph) = (((w * 1.04).max(span * 0.01) * s).ceil().max(1.0), ((h * 1.04).max(span * 0.01) * s).ceil().max(1.0));
        Some(Placement { origin: [x0 - w * 0.02, y1 + h * 0.02], scale: s, size: [pw, ph] })
    }

    /// The drawing as an SVG whose long side is `side` pixels, lines `stroke` pixels wide (less
    /// than 1 when the SVG will be drawn larger, so that they stay 1 pixel on the screen).
    pub fn svg(&self, side: u32, stroke: f32) -> Result<String, String> {
        self.svg_part(side, stroke, None)
    }

    /// As `svg`, with only the items that reach `part` of the picture (x, y, width, height in its
    /// pixels): at a high zoom most of the drawing is neither written nor parsed (audit 6.13).
    pub(crate) fn svg_part(&self, side: u32, stroke: f32, part: Option<[f64; 4]>) -> Result<String, String> {
        let Placement { origin: [ox, oy], scale: s, size: [pw, ph] } = self.placement(side).ok_or_else(crate::occt_engine::empty_drawing)?;
        let px = |p: P| ((p[0] - ox) * s, (oy - p[1]) * s);
        let rgb = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let [br, bg, bb] = BACKGROUND;
        let mut out = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {pw} {ph}"><rect width="100%" height="100%" fill="#{br:02x}{bg:02x}{bb:02x}"/><g fill="none" stroke-width="{stroke}" stroke-linejoin="round" stroke-linecap="round" font-family="sans-serif">"##);
        let mut pictures = std::collections::HashMap::new();
        for item in self.shown_items() {
            if part.is_some_and(|r| !reaches(item, &px, s, stroke, r)) {
                continue;
            }
            #[cfg(test)]
            WRITTEN.with(|n| n.set(n.get() + 1));
            match item {
                Item::Line { pts, color, fill, stroke: line } => {
                    let c = rgb(*color);
                    let _ = write!(out, r#"<path{} d="M"#, stroke_attributes(line, s, stroke));
                    let mut start = false;
                    for (i, p) in pts.iter().enumerate() {
                        if p[0].is_nan() {
                            out.push_str("Z M");
                            start = true;
                            continue;
                        }
                        let (x, y) = px(*p);
                        let _ = write!(out, "{}{x:.2} {y:.2}", if i == 0 || start { "" } else { "L" });
                        start = false;
                    }
                    match fill {
                        Some(o) => {
                            let _ = write!(out, r#"Z" fill="{c}" fill-opacity="{o}" fill-rule="evenodd" stroke="{c}"/>"#);
                        }
                        None => {
                            let _ = write!(out, r#"" stroke="{c}"/>"#);
                        }
                    }
                }
                Item::Image { corners, png } => image(&mut out, &mut pictures, crate::cad_image::matrix(corners.map(px)), png),
                Item::Text { at, height, angle, text, color, anchor } => {
                    let (x, y) = px(*at);
                    let size = height * s;
                    if size < 0.5 * stroke as f64 {
                        continue;
                    }
                    let a = match anchor.0 {
                        Anchor::Start => "start",
                        Anchor::Middle => "middle",
                        Anchor::End => "end",
                    };
                    let b = match anchor.1 {
                        Baseline::Alphabetic => "alphabetic",
                        Baseline::Middle => "central",
                        Baseline::Hanging => "hanging",
                    };
                    // CAD text height is that of the capitals: a font size ~1.4 times it.
                    let _ = write!(out, r#"<text x="{x:.2}" y="{y:.2}" font-size="{:.2}" fill="{}" stroke="none" text-anchor="{a}" dominant-baseline="{b}" transform="rotate({:.3} {x:.2} {y:.2})">"#, size * 1.4, rgb(*color), -angle.to_degrees());
                    for (i, line) in text.lines().enumerate() {
                        let dy = if i == 0 { 0.0 } else { size * 1.4 * 1.25 };
                        let _ = write!(out, r#"<tspan x="{x:.2}" dy="{dy:.2}">{}</tspan>"#, escape(line));
                    }
                    out.push_str("</text>");
                }
            }
        }
        out.push_str("</g></svg>");
        Ok(out)
    }
}

/// A picture at `matrix`: written once, the first time (`pictures`, by its shared PNG), and
/// placed with `<use>` (audit M.1: 500 places of a 1 MB picture made an SVG of 700 MB).
fn image(out: &mut String, pictures: &mut std::collections::HashMap<*const u8, usize>, [a, b, c, d, e, f]: [f64; 6], png: &str) {
    let next = pictures.len();
    let id = *pictures.entry(png.as_ptr()).or_insert_with(|| {
        let _ = write!(out, r#"<defs><image id="picture-{next}" width="1" height="1" preserveAspectRatio="none" href="data:image/png;base64,{png}"/></defs>"#);
        next
    });
    let _ = write!(out, r##"<use href="#picture-{id}" transform="matrix({a:.3} {b:.3} {c:.3} {d:.3} {e:.3} {f:.3})"/>"##);
}

/// As `decode::usvg_options`, for a drawing's SVG: a picture placed with `<use>` many times,
/// decoded from base64 by usvg for every place, is kept once in the tree (audit M.1). Its
/// resolver stays the one of `usvg_options` (`own_pictures`: no file opened), the copies shared.
pub(crate) fn options() -> resvg::usvg::Options<'static> {
    let mut options = crate::decode::usvg_options();
    let own = std::mem::take(&mut options.image_href_resolver);
    let (default, resolve_string) = (own.resolve_data, own.resolve_string);
    // By a hash of their bytes: a drawing of thousands of different pictures looked for each
    // among all of them, for every place (16/12 CQI: 64 000 took 17.7 s to draw).
    let kept = std::sync::Mutex::new(std::collections::HashMap::<u64, Vec<std::sync::Arc<Vec<u8>>>>::new());
    let resolve_data = Box::new(move |mime: &str, data: std::sync::Arc<Vec<u8>>, o: &resvg::usvg::Options| {
        let mut kept = kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let same = kept.entry(std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::collections::hash_map::DefaultHasher>::default(), &data[..])).or_default();
        let data = match same.iter().find(|k| {
            #[cfg(test)]
            COMPARED.with(|n| n.set(n.get() + 1));
            **k == data
        }) {
            Some(k) => {
                #[cfg(test)]
                SHARED.with(|n| n.set(n.get() + 1));
                k.clone()
            }
            None => {
                same.push(data.clone());
                data
            }
        };
        drop(kept);
        default(mime, data, o)
    });
    resvg::usvg::Options { image_href_resolver: resvg::usvg::ImageHrefResolver { resolve_data, resolve_string }, ..options }
}

/// Whether `item` may touch the part `[x, y, w, h]` of the picture: its box in the picture's
/// pixels (`px`), widened by its line, or for a text a square that holds it at any angle and with
/// letters as wide as the font size.
fn reaches(item: &Item, px: &impl Fn(P) -> (f64, f64), s: f64, stroke: f32, [x, y, w, h]: [f64; 4]) -> bool {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |(u, v): (f64, f64), pad: f64| b = [b[0].min(u - pad), b[1].min(v - pad), b[2].max(u + pad), b[3].max(v + pad)];
    match item {
        Item::Line { pts, stroke: line, .. } => {
            let pad = f64::from(stroke * (line.weight / THIN).max(1.0)) + 1.0;
            pts.iter().filter(|p| !p[0].is_nan()).for_each(|&p| add(px(p), pad));
        }
        Item::Text { at, height, text, .. } => {
            let chars = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
            let rows = text.lines().count() as f64;
            // A font size of 1.4 heights, lines 1.75 heights apart (as `svg` writes them).
            add(px(*at), (chars * 1.4 + rows * 1.75 + 1.4) * height * s + 1.0);
        }
        Item::Image { corners, .. } => corners.iter().for_each(|&p| add(px(p), 1.0)),
    }
    b[0] <= x + w && b[2] >= x && b[1] <= y + h && b[3] >= y
}

/// Width and dashes of a line in the picture: weights above the thinnest wider in proportion
/// (as AutoCAD shows them, in pixels at any zoom), dashes at the picture's scale `s`, a line
/// type too fine to see drawn continuous.
fn stroke_attributes(line: &Stroke, s: f64, thin: f32) -> String {
    let mut out = String::new();
    let width = thin * (line.weight / THIN).max(1.0);
    if width != thin {
        let _ = write!(out, r#" stroke-width="{width:.2}""#);
    }
    let px: Vec<f64> = line.dash.iter().map(|v| v * s).collect();
    if px.iter().map(|v| v.abs()).sum::<f64>() < 4.0 * f64::from(width) {
        return out;
    }
    // SVG alternates dash and gap from a dash: equal neighbours joined, a zero dash (a dot)
    // before a leading gap, a zero gap after a trailing dash.
    let mut parts: Vec<(bool, f64)> = Vec::new();
    for v in px {
        let dash = v >= 0.0;
        match parts.last_mut() {
            Some((d, len)) if *d == dash => *len += v.abs(),
            _ => parts.push((dash, v.abs())),
        }
    }
    if parts.first().is_some_and(|p| !p.0) {
        parts.insert(0, (true, 0.0));
    }
    if parts.len() % 2 == 1 {
        parts.push((false, 0.0));
    }
    let list: Vec<String> = parts.iter().map(|(_, v)| format!("{:.2}", v.max(0.01))).collect();
    let _ = write!(out, r#" stroke-dasharray="{}""#, list.join(" "));
    out
}

fn escape(s: &str) -> String {
    s.chars()
        // Neither is allowed in XML: with one the whole drawing was not drawn.
        .filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::WRITTEN;
    use resvg::{tiny_skia, usvg};
    use crate::cad::{Anchor, Baseline, Drawing, Item, Stroke};

    /// Audit 6.23: `Placement::uv` is `point` backwards; the picture's corners are the drawing's
    /// top left and bottom right.
    #[test]
    fn audit_6_23_placement_both_ways() {
        let p = super::Placement { origin: [10.0, 200.0], scale: 4.0, size: [800.0, 400.0] };
        assert_eq!(p.point([0.0, 0.0]), [10.0, 200.0]);
        assert_eq!(p.point([1.0, 1.0]), [210.0, 100.0]);
        for uv in [[0.25, 0.5], [0.75, 0.125], [-0.5, 1.5]] {
            assert_eq!(p.uv(p.point(uv)), uv);
        }
    }

    /// Audit 6.23: the width and the dashes of a line as written in the SVG.
    #[test]
    fn audit_6_23_stroke_attributes() {
        let s = |dash: &[f64], weight: f32, scale: f64| super::stroke_attributes(&Stroke { dash: dash.to_vec(), weight }, scale, 1.0);
        // The thinnest, continuous: nothing to write.
        assert_eq!(s(&[], 0.0, 1.0), "");
        // Twice the thinnest weight: twice as wide.
        assert_eq!(s(&[], 2.0 * crate::cad::THIN, 1.0), r#" stroke-width="2.00""#);
        // Dashes at the picture's scale.
        assert_eq!(s(&[5.0, -5.0], 0.0, 10.0), r#" stroke-dasharray="50.00 50.00""#);
        // Too fine to see: continuous.
        assert_eq!(s(&[5.0, -5.0], 0.0, 0.1), "");
        // A leading gap after a dot, a closing gap after a trailing dash.
        assert_eq!(s(&[-2.0, 3.0], 0.0, 10.0), r#" stroke-dasharray="0.01 20.00 30.00 0.01""#);
        // Equal neighbours joined.
        assert_eq!(s(&[2.0, 3.0, -1.0], 0.0, 10.0), r#" stroke-dasharray="50.00 10.00""#);
    }

    /// Audit M.1: a picture written once in the SVG and placed with `<use>` is drawn at every
    /// place, and kept once in the tree that draws it.
    #[test]
    fn a_shared_picture_is_drawn_at_every_place_and_kept_once() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let png: std::sync::Arc<str> = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png).into();
        let at = |x: f64| Item::Image { corners: [[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]], png: png.clone() };
        let d = Drawing { items: vec![at(0.0), at(40.0), at(90.0)].into(), ..Default::default() };
        let svg = d.svg(500, 1.0).unwrap();
        assert_eq!(svg.matches("base64,").count(), 1);
        let tree = usvg::Tree::from_data(svg.as_bytes(), &super::options()).unwrap();
        fn pictures(g: &usvg::Group, out: &mut Vec<std::sync::Arc<Vec<u8>>>) {
            for n in g.children() {
                match n {
                    usvg::Node::Group(g) => pictures(g, out),
                    usvg::Node::Image(i) => match i.kind() {
                        usvg::ImageKind::PNG(data) => out.push(data.clone()),
                        other => panic!("{other:?}"),
                    },
                    _ => {}
                }
            }
        }
        let mut kept = Vec::new();
        pictures(tree.root(), &mut kept);
        assert_eq!(kept.len(), 3);
        assert!(kept.iter().all(|k| std::sync::Arc::ptr_eq(k, &kept[0])), "copies of the picture in the tree");
        // Red in the middle of every place, the background between them.
        let place = d.placement(500).unwrap();
        super::SHARED.with(|n| n.set(0));
        let img = crate::decode::cad_render(&d, 500, None).unwrap();
        assert_eq!(super::SHARED.with(std::cell::Cell::get), 2, "places drawn with the picture kept once");
        let red = |x: f64| {
            let [u, v] = place.uv([x, 5.0]);
            let p = img.get_pixel((u * f64::from(img.width())) as u32, (v * f64::from(img.height())) as u32);
            p[0] > 200 && p[1] < 50
        };
        assert!(red(5.0) && red(45.0) && red(95.0), "a place without its picture");
        assert!(!red(25.0) && !red(70.0));
        // The part of the view drawn sharp keeps it once too.
        super::SHARED.with(|n| n.set(0));
        crate::decode::cad_render(&d, 500, Some(([0.0, 0.0, 500.0, 50.0], [1000, 100]))).unwrap();
        assert_eq!(super::SHARED.with(std::cell::Cell::get), 2, "places of the part drawn with the picture kept once");
    }

    /// Audit M.1: a picture placed with `<use>` is drawn as the `<image>` written at every place
    /// was: four colours, placed straight, turned, mirrored and stretched.
    #[test]
    fn a_picture_placed_with_use_is_drawn_as_an_image_was() {
        let mut png = Vec::new();
        let colours = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 255]];
        image::RgbaImage::from_fn(2, 2, |x, y| image::Rgba(colours[(y * 2 + x) as usize])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let png: std::sync::Arc<str> = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png).into();
        let image = |corners: [[f64; 2]; 4]| Item::Image { corners, png: png.clone() };
        let d = Drawing {
            items: vec![
                image([[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]),
                image([[30.0, 0.0], [30.0, 10.0], [20.0, 10.0], [20.0, 0.0]]),
                image([[50.0, 0.0], [40.0, 0.0], [40.0, 10.0], [50.0, 10.0]]),
                image([[60.0, 0.0], [80.0, 0.0], [80.0, 10.0], [60.0, 10.0]]),
            ]
            .into(),
            ..Default::default()
        };
        let svg = d.svg(400, 1.0).unwrap();
        // The same SVG with an `<image>` at every place, as it was written before.
        let (start, end) = (svg.find("<defs>").unwrap(), svg.find("</defs>").unwrap() + "</defs>".len());
        let href = &svg[svg.find("href=\"data:").unwrap() + 6..];
        let href = &href[..href.find('"').unwrap()];
        let mut before = svg.replace(&svg[start..end], "");
        while let Some(at) = before.find(r##"<use href="#picture-0" transform=""##) {
            let rest = &before[at + r##"<use href="#picture-0" transform=""##.len()..];
            let matrix = &rest[..rest.find('"').unwrap()];
            let image = format!(r#"<image width="1" height="1" preserveAspectRatio="none" transform="{matrix}" href="{href}"/>"#);
            let len = r##"<use href="#picture-0" transform=""##.len() + matrix.len() + 3;
            before.replace_range(at..at + len, &image);
        }
        assert!(!before.contains("<use") && before.matches("base64,").count() == 4);
        let draw = |svg: &str| {
            let tree = usvg::Tree::from_data(svg.as_bytes(), &super::options()).unwrap();
            let mut pixmap = tiny_skia::Pixmap::new(400, 100).unwrap();
            resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
            pixmap
        };
        let (now, then) = (draw(&svg), draw(&before));
        assert!(now.pixels().iter().any(|p| p.green() > 200 && p.red() < 50), "nothing drawn");
        assert!(now.data() == then.data(), "the pictures are drawn otherwise than before");
    }

    /// A grid of `n` × `n` short lines, 10 units apart.
    fn grid(n: usize) -> Drawing {
        let line = |x: f64, y: f64| Item::Line { pts: vec![[x, y], [x + 5.0, y + 5.0]], color: [200; 3], fill: None, stroke: Stroke::default() };
        let items: Vec<_> = (0..n * n).map(|i| line((i % n) as f64 * 10.0, (i / n) as f64 * 10.0)).collect();
        Drawing { items: items.into(), ..Default::default() }
    }

    /// Audit 6.13: to draw sharp the part of the drawing shown, at every stop of the view, the
    /// whole drawing was written as SVG and parsed: a tenth of its width and height, 1% of it,
    /// wrote all 10 000 lines.
    #[test]
    fn audit_6_13_part_written_alone() {
        let d = grid(100);
        let side = crate::decode::CAD_SIDE;
        let tenth = side as f32 / 10.0;
        WRITTEN.with(|n| n.set(0));
        crate::decode::cad_render(&d, side, Some(([tenth * 4.0, tenth * 4.0, tenth, tenth], [800, 800]))).unwrap();
        let written = WRITTEN.with(|n| n.replace(0));
        println!("{written} of {} items written", d.items.len());
        assert!(written < 500, "items written for 1% of the drawing: {written}");
    }

    /// The part drawn from the items that reach it is the part drawn from the whole drawing:
    /// a long line across it with both ends outside, a thick line and texts just outside its
    /// edges, turned and not.
    #[test]
    fn audit_6_13_part_drawn_as_before() {
        let mut d = grid(30);
        let thick = Stroke { dash: vec![3.0, -2.0], weight: 2.0 };
        std::sync::Arc::make_mut(&mut d.items).push(Item::Line { pts: vec![[-50.0, 140.0], [400.0, 160.0]], color: [255, 0, 0], fill: None, stroke: Stroke::default() });
        std::sync::Arc::make_mut(&mut d.items).push(Item::Line { pts: vec![[99.0, 90.0], [99.0, 200.0]], color: [0, 255, 0], fill: None, stroke: thick });
        std::sync::Arc::make_mut(&mut d.items).push(Item::Line { pts: vec![[120.0, 120.0], [130.0, 120.0], [125.0, 130.0], [f64::NAN, f64::NAN], [122.0, 122.0], [126.0, 122.0], [124.0, 126.0]], color: [0, 0, 255], fill: Some(0.5), stroke: Stroke::default() });
        let text = |at: [f64; 2], angle: f64, text: &str| Item::Text { at, height: 4.0, angle, text: text.into(), color: [255; 3], anchor: (Anchor::End, Baseline::Middle) };
        std::sync::Arc::make_mut(&mut d.items).push(text([98.0, 150.0], 0.0, "WWWW"));
        std::sync::Arc::make_mut(&mut d.items).push(text([150.0, 205.0], 1.0, "MMMM\nWW"));
        let side = 2048;
        let place = d.placement(side).unwrap();
        // The drawing's square from (100, 100) to (200, 200), in the picture's pixels.
        let (x, y) = ((100.0 - place.origin[0]) * place.scale, (place.origin[1] - 200.0) * place.scale);
        let part = [x, y, 100.0 * place.scale, 100.0 * place.scale];
        let k = 600.0 / part[2];
        let draw = |svg: String| {
            let tree = usvg::Tree::from_data(svg.as_bytes(), &crate::decode::usvg_options()).unwrap();
            let mut pixmap = tiny_skia::Pixmap::new(600, 600).unwrap();
            let t = tiny_skia::Transform::from_row(k as f32, 0.0, 0.0, k as f32, (-part[0] * k) as f32, (-part[1] * k) as f32);
            resvg::render(&tree, t, &mut pixmap.as_mut());
            pixmap
        };
        let stroke = (1.0 / k) as f32;
        let (whole, cut) = (draw(d.svg(side, stroke).unwrap()), draw(d.svg_part(side, stroke, Some(part)).unwrap()));
        WRITTEN.with(|n| n.set(0));
        d.svg_part(side, stroke, Some(part)).unwrap();
        assert!(WRITTEN.with(|n| n.get()) < d.items.len() / 2);
        assert!(whole.data() == cut.data(), "the part drawn differs");
    }
}
