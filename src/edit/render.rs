//! Drawing the objects of the editor: each becomes SVG and resvg draws it into a pixmap, for a
//! part of the result and at a given scale. The same code makes the preview (at the scale of the
//! screen) and the saved file (at 1), so what is shown is what is saved. The pixmap holds only the
//! objects, over transparency: the photo is under it on the screen and when saving. The cover box
//! is drawn here for the screen, in its place among the others; when saving it is written into the
//! pixels instead (`edit::save::cover`), solid and on whole pixels.

use std::fmt::Write;

use resvg::{tiny_skia, usvg};

use super::doc::{Area, Dash, Doc, Head, Obj, Pixels, Pt, Shape, Style};

/// The part of the result drawn: `x`, `y` its top left corner in pixels of the result (after the
/// angle and the crop: 0, 0 is the top left corner of the crop), `w` × `h` the pixmap, `scale`
/// pixmap pixels per pixel of the result.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub w: u32,
    pub h: u32,
    pub scale: f32,
}

/// The objects of `doc` on an image of `size` (upright, before the turns), as `view` shows them.
/// `options` gives the fonts (`decode::usvg_options`: those of the system).
pub fn render(doc: &Doc, size: (u32, u32), view: &View, options: &usvg::Options) -> Option<tiny_skia::Pixmap> {
    #[cfg(test)]
    DRAWN.with(|n| n.set(n.get() + 1));
    let tree = tree(&svg(doc, size, view, options), options)?;
    let mut pixmap = tiny_skia::Pixmap::new(view.w, view.h)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Some(pixmap)
}

#[cfg(test)]
thread_local! {
    /// Objects drawn by the processor on this thread (`render`), and pasted pieces among them
    /// (audit 5.12, R1: what a frame of the editor draws).
    pub static DRAWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static PIECES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `objects` (but the layers and the lenses) drawn in the box `a`'s own axes, `w` × `h` pixels
/// over it: what a lens shows of them, sharp at any angle.
pub fn local(objects: &[Obj], a: &Area, (w, h): (u32, u32), options: &usvg::Options) -> Option<tiny_skia::Pixmap> {
    let (sx, sy) = (w as f32 / a.w, h as f32 / a.h);
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}"><g transform="scale({sx} {sy}) translate({} {}) rotate({}) translate({} {})">"#,
        a.w / 2.0,
        a.h / 2.0,
        -a.rot,
        -a.centre.x,
        -a.centre.y
    );
    for o in objects.iter().filter(|o| !o.shape.is_layer() && !matches!(o.shape, Shape::Lens { .. })) {
        object(&mut out, o, options);
    }
    out.push_str("</g></svg>");
    let tree = tree(&out, options)?;
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Some(pixmap)
}

/// Where the objects of `doc` are in the result, lines and letters included: left, top, right,
/// bottom in its pixels; `None` when nothing is drawn.
pub fn bounds(doc: &Doc, size: (u32, u32), options: &usvg::Options) -> Option<[f32; 4]> {
    let (w, h) = doc.crop.pixels();
    let tree = tree(&svg(doc, size, &View { x: 0.0, y: 0.0, w, h, scale: 1.0 }, options), options)?;
    let r = tree.root().abs_stroke_bounding_box()?;
    (r.width() > 0.0 && r.height() > 0.0).then(|| [r.left(), r.top(), r.right(), r.bottom()])
}

/// The SVG of the objects read back; when it cannot be (nothing of it would be drawn), the log
/// says why, once for each reason.
fn tree(svg: &str, options: &usvg::Options) -> Option<usvg::Tree> {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    usvg::Tree::from_str(svg, options)
        .map_err(|e| {
            let e = e.to_string();
            let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if *last != e {
                log!("edit: the objects cannot be drawn: {e}");
                *last = e;
            }
        })
        .ok()
}

/// The SVG of the objects. A point of an object (from the centre of the turned image) is turned
/// by the angle, then put in the result as `rotate::rotate_crop` puts the pixels, then in the view.
/// `options`: the fonts, to measure a text with a box behind it.
fn svg(doc: &Doc, (w, h): (u32, u32), view: &View, options: &usvg::Options) -> String {
    let (iw, ih) = if doc.turn.sideways() { (h, w) } else { (w, h) };
    let (left, top) = crate::rotate::corner(iw as f32, ih as f32, doc.crop);
    let (tx, ty) = (-(left + view.x), -(top + view.y));
    let group = format!(r#"<g transform="scale({}) translate({tx} {ty}) rotate({})">"#, view.scale, doc.angle);
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}" height="{}">"#, view.w, view.h);
    // The filters first, the highlighters, then the spotlights: they change the photo, the
    // objects drawn stay over them. No empty group: its origin counted in `bounds`.
    let mut layer = String::new();
    for o in doc.objects.iter().filter(|o| matches!(o.shape, Shape::Filter { .. })).chain(doc.objects.iter().filter(|o| matches!(o.shape, Shape::Highlight { .. }))) {
        object(&mut layer, o, options);
    }
    if !layer.is_empty() {
        let _ = write!(out, "{group}{layer}</g>");
    }
    spotlights(&mut out, &doc.objects, view, (&group, tx, ty, doc.angle));
    out.push_str(&group);
    for o in doc.objects.iter().filter(|o| !o.shape.is_layer()) {
        object(&mut out, o, options);
    }
    out.push_str("</g></svg>");
    out
}

fn object(out: &mut String, o: &Obj, options: &usvg::Options) {
    let Style { color: [r, g, b], width, opacity, dash, head, fill: inside, .. } = o.style;
    let stroke = format!(r#"stroke="rgb({r},{g},{b})" stroke-width="{width}" fill="none"{}"#, dashes(dash, width));
    let fill = format!(r#"fill="rgb({r},{g},{b})""#);
    // The opacity on a group: where the line of an arrow meets its head it is not doubled.
    let _ = write!(out, r#"<g opacity="{opacity}">"#);
    let _ = match &o.shape {
        Shape::Line(a, b, c) => line(out, *a, *b, *c, &stroke),
        Shape::Arrow(a, b, c) => arrow(out, (*a, *b, *c), head, width, &stroke, &fill),
        Shape::Step { area, n } => step(out, area, *n, o.style.color),
        Shape::Stamp(area) => stamp(out, area, o.style.stamp, o.style.color),
        // All together, in `spotlights`.
        Shape::Spotlight(_) => Ok(()),
        Shape::Lens { area, preview } => lens(out, area, preview, &o.style, &stroke),
        Shape::Bubble { area, tail, text, font } => super::bubble::svg(out, (area, *tail), (text, font.as_deref()), &o.style, options),
        Shape::Pen(points) => write!(out, r#"<path d="{}" {stroke} stroke-linejoin="round"/>"#, smooth(points)),
        // The inside first, the border over it.
        Shape::Rect(area) | Shape::Ellipse(area) => {
            let (tag, at) = if matches!(o.shape, Shape::Rect(_)) { ("rect", rect(area)) } else { ("ellipse", ellipse(area)) };
            if let Some([fr, fg, fb]) = inside {
                let _ = write!(out, r#"<{tag} {at} fill="rgb({fr},{fg},{fb})"/>"#);
            }
            write!(out, r#"<{tag} {at} {stroke}/>"#)
        }
        // The photo multiplied (`photo::highlighted`), made by the page: over a layer of its own an
        // SVG multiply would have no photo to blend with (tried: plain yellow).
        Shape::Highlight { area, preview } => layer(out, area, preview),
        Shape::Text { text, size, font, path: Some(path), .. } => {
            let _ = band(out, *path, *size, o.style.back);
            text_on(out, *path, (text, *size), font.as_deref(), &(fill.clone() + &outline(&o.style, *size)))
        }
        Shape::Text { at, text, size, rot, font, .. } => {
            if let Some(back) = o.style.back {
                let _ = text_box(out, (*at, *size, *rot), (text, font.as_deref()), back, options);
            }
            self::text(out, (*at, *size, *rot), text, font.as_deref(), &(fill.clone() + &outline(&o.style, *size)))
        }
        // Solid, no soft edge; when saving written into the pixels instead.
        Shape::Cover(area) => write!(out, r#"<rect {} {fill} shape-rendering="crispEdges"/>"#, rect(area)),
        // The picture stretched over its box, turned with it.
        Shape::Patch { area, pixels, mirrored } => {
            #[cfg(test)]
            PIECES.with(|n| n.set(n.get() + 1));
            image(out, &patch_rect(area, *mirrored), pixels)
        }
        // Its preview (made by the page from the photo), over the box as it is now.
        Shape::Filter { area, preview, .. } => layer(out, area, preview),
    };
    out.push_str("</g>");
}

/// The spotlights: black over the whole view but their boxes, as dark as the darkest of them.
/// Boxes apart from one another are holes of one path (fast); boxes that overlap need a mask
/// (an overlap of two holes would be filled again), in the view's own pixels: a mask as large as
/// the whole image cost seconds (2026-11-06, 2.7 s for one spotlight on a 3336 × 2393 photo,
/// 0.2 s as large as the view). `group` and `tx`, `ty`, `angle` place the boxes.
fn spotlights(out: &mut String, objects: &[Obj], view: &View, (group, tx, ty, angle): (&str, f32, f32, f32)) {
    let spots: Vec<(&Area, bool)> = objects.iter().filter_map(|o| if let Shape::Spotlight(a) = &o.shape { Some((a, o.style.round)) } else { None }).collect();
    let Some(dark) = objects.iter().filter(|o| matches!(o.shape, Shape::Spotlight(_))).map(|o| o.style.opacity).reduce(f32::max) else { return };
    let reach = |a: &Area| {
        let (s, c) = a.rot.to_radians().sin_cos();
        (c.abs() * a.w / 2.0 + s.abs() * a.h / 2.0, s.abs() * a.w / 2.0 + c.abs() * a.h / 2.0)
    };
    let apart = spots.iter().enumerate().all(|(i, (a, _))| {
        spots[i + 1..].iter().all(|(b, _)| {
            let ((ax, ay), (bx, by)) = (reach(a), reach(b));
            (a.centre.x - b.centre.x).abs() > ax + bx || (a.centre.y - b.centre.y).abs() > ay + by
        })
    });
    if apart {
        // The view's corners where the boxes are: the transform of `group` undone.
        let corner = |x: f32, y: f32| super::geom::turned(Pt::new(x / view.scale - tx, y / view.scale - ty), -angle);
        let (w, h) = (view.w as f32, view.h as f32);
        let mut d = String::new();
        for p in [corner(0.0, 0.0), corner(w, 0.0), corner(w, h), corner(0.0, h)] {
            let _ = write!(d, "{}{} {} ", if d.is_empty() { "M" } else { "L" }, p.x, p.y);
        }
        d.push('Z');
        for (a, round) in &spots {
            hole(&mut d, a, *round);
        }
        let _ = write!(out, r#"{group}<path d="{d}" fill="black" fill-opacity="{dark}" fill-rule="evenodd"/></g>"#);
        return;
    }
    let all = format!(r#"x="0" y="0" width="{}" height="{}""#, view.w, view.h);
    let _ = write!(out, r#"<defs><mask id="spots" maskUnits="userSpaceOnUse" {all}><rect {all} fill="white"/>{group}"#);
    for (a, round) in spots {
        let _ = if round { write!(out, r#"<ellipse {} fill="black"/>"#, ellipse(a)) } else { write!(out, r#"<rect {} fill="black"/>"#, rect(a)) };
    }
    let _ = write!(out, r#"</g></mask></defs><rect {all} fill="black" opacity="{dark}" mask="url(#spots)"/>"#);
}

/// A box, or the ellipse in it, as a closed part of a path.
fn hole(d: &mut String, a: &Area, round: bool) {
    let at = |x: f32, y: f32| {
        let p = super::geom::turned(Pt::new(x, y), a.rot);
        Pt::new(a.centre.x + p.x, a.centre.y + p.y)
    };
    let (hw, hh) = (a.w / 2.0, a.h / 2.0);
    if round {
        let (p, q) = (at(hw, 0.0), at(-hw, 0.0));
        let _ = write!(d, " M{} {} A{hw} {hh} {} 1 0 {} {} A{hw} {hh} {} 1 0 {} {} Z", p.x, p.y, a.rot, q.x, q.y, a.rot, p.x, p.y);
    } else {
        let c = [at(-hw, -hh), at(hw, -hh), at(hw, hh), at(-hw, hh)];
        let _ = write!(d, " M{} {} L{} {} L{} {} L{} {} Z", c[0].x, c[0].y, c[1].x, c[1].y, c[2].x, c[2].y, c[3].x, c[3].y);
    }
}

/// Ends of the lines and dashes: round when solid; square ends on dashes, round ones would
/// close the gaps; round dots of the width of the line, a width apart.
fn dashes(dash: Dash, width: f32) -> String {
    match dash {
        Dash::Solid => r#" stroke-linecap="round""#.into(),
        Dash::Dashed => format!(r#" stroke-linecap="butt" stroke-dasharray="{} {}""#, 3.0 * width, 2.0 * width),
        Dash::Dotted => format!(r#" stroke-linecap="round" stroke-dasharray="0 {}""#, 2.0 * width),
    }
}

/// Position, size and own angle of a rectangle.
/// `rect`, the picture mirrored left to right around the middle of the box when `mirrored`.
fn patch_rect(a: &Area, mirrored: bool) -> String {
    if !mirrored {
        return rect(a);
    }
    let Area { centre: c, w, h, rot } = *a;
    format!(r#"x="{}" y="{}" width="{w}" height="{h}" transform="rotate({rot} {} {}) translate({} 0) scale(-1 1) translate({} 0)""#, c.x - w / 2.0, c.y - h / 2.0, c.x, c.y, c.x, -c.x)
}

fn rect(a: &Area) -> String {
    let Area { centre: c, w, h, rot } = *a;
    format!(r#"x="{}" y="{}" width="{w}" height="{h}" transform="rotate({rot} {} {})""#, c.x - w / 2.0, c.y - h / 2.0, c.x, c.y)
}

/// The path of a stroke drawn by hand, smoothed: a quadratic curve from the middle of each segment
/// to the next, each point of the pointer its control point.
fn smooth(points: &[Pt]) -> String {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return String::new() };
    let mut d = format!("M{} {}", first.x, first.y);
    for s in points.windows(2).skip(1) {
        let _ = write!(d, " Q{} {} {} {}", s[0].x, s[0].y, (s[0].x + s[1].x) / 2.0, (s[0].y + s[1].y) / 2.0);
    }
    let _ = write!(d, " L{} {}", last.x, last.y);
    d
}

/// Black or white, whichever reads better on `c` (by its luminance).
pub fn ink_on([r, g, b]: [u8; 3]) -> [u8; 3] {
    if 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 140.0 { [0, 0, 0] } else { [255, 255, 255] }
}

/// A step: the disc, and its number in bold, smaller as it has more digits.
fn step(out: &mut String, a: &Area, n: u32, colour: [u8; 3]) -> std::fmt::Result {
    let ([r, g, b], [ir, ig, ib]) = (colour, ink_on(colour));
    let Area { centre: c, w, rot, .. } = *a;
    let size = w * match n {
        0..=9 => 0.62,
        10..=99 => 0.5,
        _ => 0.38,
    };
    write!(
        out,
        r#"<g transform="rotate({rot} {} {})"><circle cx="{}" cy="{}" r="{}" fill="rgb({r},{g},{b})"/><text x="{}" y="{}" font-family="sans-serif" font-weight="bold" font-size="{size}" text-anchor="middle" dominant-baseline="central" fill="rgb({ir},{ig},{ib})">{n}</text></g>"#,
        c.x, c.y, c.x, c.y, w / 2.0, c.x, c.y
    )
}

/// `pixels` stretched over the box `at` (`rect`, `patch_rect`), turned with it.
fn image(out: &mut String, at: &str, pixels: &Pixels) -> std::fmt::Result {
    write!(out, r#"<image {at} preserveAspectRatio="none" xlink:href="data:image/png;base64,{}"/>"#, pixels.png_base64())
}

/// A filter's or highlighter's preview: over its box as it is now, or, made on an upright box
/// around a turned one (`photo::layer_box`), on that box cut to its own.
fn layer(out: &mut String, a: &Area, preview: &super::doc::Preview) -> std::fmt::Result {
    let Some((at, _, pixels)) = &preview.0 else { return Ok(()) };
    if at.rot == a.rot {
        return image(out, &rect(a), pixels);
    }
    let id = format!("f{:x}", a as *const Area as usize);
    write!(out, r#"<defs><clipPath id="{id}"><rect {}/></clipPath></defs><g clip-path="url(#{id})">"#, rect(a))?;
    image(out, &rect(at), pixels)?;
    out.push_str("</g>");
    Ok(())
}

/// A lens: its picture (the preview, or the full size one when saving) cut to a circle or to its
/// box, and its border.
fn lens(out: &mut String, a: &Area, preview: &super::doc::Preview, style: &Style, stroke: &str) -> std::fmt::Result {
    let shape = if style.round { format!("<ellipse {}", ellipse(a)) } else { format!("<rect {}", rect(a)) };
    if let Some((.., pixels)) = &preview.0 {
        let id = format!("l{:x}", a as *const Area as usize);
        // The cut on a group without a transform: on the image it would be turned twice.
        write!(out, r#"<defs><clipPath id="{id}">{shape}/></clipPath></defs><g clip-path="url(#{id})">"#)?;
        image(out, &rect(a), pixels)?;
        out.push_str("</g>");
    }
    if style.width > 0.0 { write!(out, "{shape} {stroke}/>") } else { Ok(()) }
}

/// A stamp: the lines of its icon, scaled from 24 to the side of its box, turned with it.
fn stamp(out: &mut String, a: &Area, icon: super::doc::Stamp, [r, g, b]: [u8; 3]) -> std::fmt::Result {
    let svg = icon.svg();
    // What is inside the outer <svg …>: Lucide's attributes go on the group instead.
    let inner = svg.find('>').zip(svg.rfind("</svg>")).map_or("", |(start, end)| &svg[start + 1..end]);
    let Area { centre: c, w, rot, .. } = *a;
    write!(
        out,
        r#"<g transform="rotate({rot} {} {}) translate({} {}) scale({})" fill="none" stroke="rgb({r},{g},{b})" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{inner}</g>"#,
        c.x,
        c.y,
        c.x - w / 2.0,
        c.y - w / 2.0,
        w / 24.0
    )
}

/// Centre, radii and own angle of the ellipse in a box.
fn ellipse(a: &Area) -> String {
    let Area { centre: c, w, h, rot } = *a;
    format!(r#"cx="{}" cy="{}" rx="{}" ry="{}" transform="rotate({rot} {} {})""#, c.x, c.y, w / 2.0, h / 2.0, c.x, c.y)
}

/// A line from `a` to `b`, straight or bent by `c`.
fn line(out: &mut String, a: Pt, b: Pt, c: Option<Pt>, stroke: &str) -> std::fmt::Result {
    match c {
        None => write!(out, r#"<line x1="{}" y1="{}" x2="{}" y2="{}" {stroke}/>"#, a.x, a.y, b.x, b.y),
        Some(c) => write!(out, r#"<path d="M{} {} Q{} {} {} {}" {stroke}/>"#, a.x, a.y, c.x, c.y, b.x, b.y),
    }
}

/// The way an arrow leaves `at`, away from `towards` (the control point of a bent one): a unit
/// vector, `None` when the two are the same point.
fn direction(at: Pt, towards: Pt) -> Option<(f32, f32)> {
    let (dx, dy) = (at.x - towards.x, at.y - towards.y);
    let len = dx.hypot(dy);
    (len > 0.0).then_some((dx / len, dy / len))
}

/// An arrow from `a` to `b` (bent by `c`) with its head: filled, open, at both ends, or a dot.
/// The line stops a little inside a filled head, so no gap shows; only the head when the line is
/// shorter than it.
fn arrow(out: &mut String, (a, b, c): (Pt, Pt, Option<Pt>), head: Head, width: f32, stroke: &str, fill: &str) -> std::fmt::Result {
    let len = (b.x - a.x).hypot(b.y - a.y);
    let (Some(end), Some(start)) = (direction(b, c.unwrap_or(a)), direction(a, c.unwrap_or(b))) else { return Ok(()) };
    let size = 4.0 * width + 4.0;
    // Where the line stops at either end.
    let short = |p: Pt, (ux, uy): (f32, f32)| Pt::new(p.x - ux * size * 0.8, p.y - uy * size * 0.8);
    let (from, to) = match head {
        Head::Filled => (a, short(b, end)),
        Head::Double => (short(a, start), short(b, end)),
        Head::Open | Head::Dot => (a, b),
    };
    if len > size * if head == Head::Double { 2.0 } else { 1.0 } || head == Head::Open || head == Head::Dot {
        // The control point moves with the ends, so the curve keeps its bend.
        let c = c.map(|c| Pt::new(c.x + (from.x - a.x + to.x - b.x) / 2.0, c.y + (from.y - a.y + to.y - b.y) / 2.0));
        line(out, from, to, c, stroke)?;
    }
    let filled = |out: &mut String, tip: Pt, (ux, uy): (f32, f32)| {
        let (bx, by) = (tip.x - ux * size, tip.y - uy * size);
        let (px, py) = (-uy * size / 2.0, ux * size / 2.0);
        write!(out, r#"<polygon points="{},{} {},{} {},{}" {fill}/>"#, tip.x, tip.y, bx + px, by + py, bx - px, by - py)
    };
    match head {
        Head::Filled => filled(out, b, end),
        Head::Double => {
            filled(out, b, end)?;
            filled(out, a, start)
        }
        Head::Open => {
            let (ux, uy) = end;
            let (bx, by) = (b.x - ux * size, b.y - uy * size);
            let (px, py) = (-uy * size / 2.0, ux * size / 2.0);
            // Solid even on a dashed arrow: a dashed head would not read as one.
            let solid = stroke.split(" stroke-dasharray").next().unwrap_or(stroke).replace("stroke-linecap=\"butt\"", "stroke-linecap=\"round\"");
            write!(out, r#"<polyline points="{},{} {},{} {},{}" {solid} stroke-linejoin="round"/>"#, bx + px, by + py, b.x, b.y, bx - px, by - py)
        }
        Head::Dot => write!(out, r#"<circle cx="{}" cy="{}" r="{}" {fill}/>"#, b.x, b.y, size * 0.4),
    }
}

/// Centred on `at`, one line under the other, in `font` (falling back on the system's
/// sans-serif one, also for a font no longer installed).
pub(super) fn text(out: &mut String, (at, size, rot): (Pt, f32, f32), text: &str, font: Option<&str>, fill: &str) -> std::fmt::Result {
    let lines: Vec<&str> = text.lines().collect();
    let first = at.y - (lines.len().max(1) - 1) as f32 * 0.6 * size;
    let family = family(font);
    write!(out, r#"<text font-family="{family}sans-serif" font-size="{size}" text-anchor="middle" dominant-baseline="central" transform="rotate({rot} {} {})" {fill}>"#, at.x, at.y)?;
    for (i, line) in lines.iter().enumerate() {
        write!(out, r#"<tspan x="{}" y="{}">{}</tspan>"#, at.x, first + i as f32 * 1.2 * size, escaped(line))?;
    }
    out.push_str("</text>");
    Ok(())
}

/// The line round the letters of a text, as attributes of its `<text>`: drawn under the letters
/// (`paint-order`), so they keep all their shape.
fn outline(style: &Style, size: f32) -> String {
    style.outline.map_or_else(String::new, |([r, g, b], w)| format!(r#" stroke="rgb({r},{g},{b})" stroke-width="{}" stroke-linejoin="round" paint-order="stroke""#, w * size))
}

/// The box behind a text: as wide as its letters (measured with its font: `text` alone in an
/// SVG of its own), as high as its lines, plus the margin, with round corners; turned with it.
fn text_box(out: &mut String, (at, size, rot): (Pt, f32, f32), (text, font): (&str, Option<&str>), back: super::doc::Back, options: &usvg::Options) -> std::fmt::Result {
    if text.trim().is_empty() {
        return Ok(());
    }
    let mut alone = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">"#);
    self::text(&mut alone, (Pt::new(0.0, 0.0), size, 0.0), text, font, "")?;
    alone.push_str("</svg>");
    let Some((left, right)) = usvg::Tree::from_str(&alone, options).ok().map(|t| t.root().abs_bounding_box().map_or((0.0, 0.0), |r| (r.left(), r.right()))) else { return Ok(()) };
    let lines = text.lines().count().max(1) as f32;
    let m = back.margin * size;
    let (x, y) = (at.x + left - m, at.y - 0.6 * size * lines - m);
    let ([r, g, b], o, rx) = (back.color, back.opacity, back.radius * size);
    write!(out, r#"<rect x="{x}" y="{y}" width="{}" height="{}" rx="{rx}" fill="rgb({r},{g},{b})" fill-opacity="{o}" transform="rotate({rot} {} {})"/>"#, right - left + 2.0 * m, 1.2 * size * lines + 2.0 * m, at.x, at.y)
}

/// The box behind a text on a line: a band along all the line, as high as the letters plus the
/// margin, round at its ends when the corners are.
fn band(out: &mut String, (a, b, c): (Pt, Pt, Option<Pt>), size: f32, back: Option<super::doc::Back>) -> std::fmt::Result {
    let Some(back) = back else { return Ok(()) };
    let ([r, g, bl], o) = (back.color, back.opacity);
    let cap = if back.radius > 0.0 { "round" } else { "butt" };
    let stroke = format!(r#"stroke="rgb({r},{g},{bl})" stroke-opacity="{o}" stroke-width="{}" stroke-linecap="{cap}" fill="none""#, 1.2 * size + 2.0 * back.margin * size);
    line(out, a, b, c, &stroke)
}

/// The family of a font for `font-family`, before the sans-serif fallback; quotes and markup out
/// of the name: it goes inside an attribute.
fn family(font: Option<&str>) -> String {
    font.map(|f| format!("'{}', ", f.replace(['\'', '"', '<', '>', '&'], ""))).unwrap_or_default()
}

/// A text along its line (straight or bent), centred on it, its lines one after the other.
fn text_on(out: &mut String, (a, b, c): (Pt, Pt, Option<Pt>), (text, size): (&str, f32), font: Option<&str>, fill: &str) -> std::fmt::Result {
    // An id of its own in this SVG: the address of the text, unique while it is drawn.
    let id = format!("t{:x}", text.as_ptr() as usize);
    let d = match c {
        Some(c) => format!("M{} {} Q{} {} {} {}", a.x, a.y, c.x, c.y, b.x, b.y),
        None => format!("M{} {} L{} {}", a.x, a.y, b.x, b.y),
    };
    let family = family(font);
    let words = escaped(&text.lines().collect::<Vec<_>>().join(" "));
    write!(out, r##"<defs><path id="{id}" d="{d}"/></defs><text font-family="{family}sans-serif" font-size="{size}" dominant-baseline="central" {fill}><textPath xlink:href="#{id}" startOffset="50%" text-anchor="middle">{words}</textPath></text>"##)
}

/// `s` for the text of an SVG: without the characters XML does not allow (`xml_char`).
fn escaped(s: &str) -> String {
    s.chars().filter(|&c| xml_char(c)).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A character XML allows: not the control characters but tab, line feed and carriage return
/// (pasted from Word, a PDF or a terminal), nor U+FFFE and U+FFFF. With one, the whole SVG of the
/// objects was refused and nothing drawn (audit 5.3).
pub(crate) fn xml_char(c: char) -> bool {
    !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
}

/// The letters typed or pasted in a text field, without the characters XML does not allow; true
/// if some were dropped.
pub fn xml_text(text: &mut String) -> bool {
    let before = text.len();
    text.retain(xml_char);
    text.len() != before
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use image::{DynamicImage, RgbImage};

    use super::*;
    use crate::edit::doc::Area;
    use crate::rotate::Crop;
    use crate::transform::Op;

    /// A piece of `w` × `h` pixels like a photo's: smooth, with some noise (a PNG of it is not
    /// small).
    pub(crate) fn photo_like(w: u32, h: u32) -> super::super::doc::Pixels {
        let mut seed = 0x9E37_79B9u32;
        super::super::doc::Pixels::new(image::RgbaImage::from_fn(w, h, |x, y| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let n = (seed & 31) as u8;
            image::Rgba([(x * 200 / w) as u8 + n, (y * 200 / h) as u8 + n, 100 + n, 255])
        }))
    }

    /// Audit 5.12, a measure: at every step of a pan the texture of the objects is drawn again
    /// from nothing, a pasted piece of some megapixels with it: the SVG built (the piece's PNG
    /// in base64 in it), read back by usvg (the PNG decoded), drawn by resvg. Run by name, with
    /// `--release -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure: by name, in --release"]
    fn audit_5_12_measure_the_objects_drawn_again_at_every_pan() {
        use std::time::{Duration, Instant};
        let o = crate::decode::usvg_options();
        const STEPS: u32 = 20;
        for (pw, ph) in [(2000u32, 1500u32), (4000, 3000)] {
            let pixels = photo_like(pw, ph);
            let t = Instant::now();
            let png = pixels.png_base64().len();
            let first = t.elapsed();
            let area = Area { centre: Pt::new(0.0, 0.0), w: pw as f32, h: ph as f32, rot: 0.0 };
            let arrow = Obj { shape: Shape::Arrow(Pt::new(-500.0, 0.0), Pt::new(500.0, 300.0), None), style: Style { width: 8.0, ..Style::default() } };
            let doc = Doc { objects: vec![Obj { shape: Shape::Patch { area, pixels, mirrored: false }, style: Style::default() }, arrow], ..Doc::new(6000, 4000, None) };
            let (mut build, mut parse, mut draw) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
            for i in 0..STEPS {
                // The screen, 1280 × 720, moved by 20 pixels of the result at each step.
                let view = View { x: 2000.0 + i as f32 * 20.0, y: 1500.0, w: 1280, h: 720, scale: 0.4 };
                let t = Instant::now();
                let svg = svg(&doc, (6000, 4000), &view, &o);
                build += t.elapsed();
                let t = Instant::now();
                let tree = tree(&svg, &o).unwrap();
                parse += t.elapsed();
                let t = Instant::now();
                let mut pixmap = tiny_skia::Pixmap::new(view.w, view.h).unwrap();
                resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
                draw += t.elapsed();
            }
            let ms = |d: Duration| d.as_secs_f64() * 1000.0 / STEPS as f64;
            eprintln!(
                "piece {pw} x {ph} ({:.1} MP), PNG {:.1} MB made once in {:.0} ms; every step: SVG built {:.1} ms, read by usvg {:.1} ms, drawn {:.1} ms, together {:.1} ms",
                (pw * ph) as f64 / 1e6,
                png as f64 / 1e6,
                first.as_secs_f64() * 1000.0,
                ms(build),
                ms(parse),
                ms(draw),
                ms(build + parse + draw)
            );
        }
    }

    /// R1 (#369): the pasted pieces drawn on the screen by the graphics card leave the saved file
    /// and the copy as they were, byte for byte: two pieces (one turned and mirrored, one half
    /// transparent) between an arrow, a box, a cover, a text, a spotlight and a lens, the PNG
    /// saved and the result copied, each checked against the sum (FNV-1a) of their bytes made
    /// before the change. Only on Linux: the sums were made there, the letters drawn by another system may differ. A
    /// new resvg, tiny-skia or PNG encoder may change them rightly: then made again, the screen
    /// left aside.
    #[test]
    #[cfg_attr(not(target_os = "linux"), ignore = "the sums were made on Linux")]
    fn r1_the_saved_file_and_the_copy_stay_byte_for_byte() {
        use crate::edit::save;
        let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3));
        let photo = image::DynamicImage::ImageRgb8(RgbImage::from_fn(160, 120, |x, y| image::Rgb([(x * 3 / 2) as u8, (y * 2) as u8, ((x + y) % 256) as u8])));
        let mut bytes = Vec::new();
        photo.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        let piece = |w: u32, h: u32| super::super::doc::Pixels::new(image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 255 / w) as u8, 40, (y * 255 / h) as u8, if x < 3 { 120 } else { 255 }])));
        let at = |x: f32, y: f32, w: f32, h: f32, rot: f32| Area { centre: Pt::new(x, y), w, h, rot };
        let objects = vec![
            Obj { shape: Shape::Arrow(Pt::new(-70.0, -50.0), Pt::new(60.0, 40.0), None), style: Style { width: 3.0, ..Style::default() } },
            Obj { shape: Shape::Patch { area: at(-20.0, -10.0, 70.0, 40.0, 30.0), pixels: piece(35, 20), mirrored: true }, style: Style::default() },
            Obj { shape: Shape::Rect(at(10.0, 10.0, 50.0, 30.0, -15.0)), style: Style { color: [0, 200, 0], width: 2.0, ..Style::default() } },
            Obj { shape: Shape::Cover(at(50.0, -35.0, 20.0, 20.0, 0.0)), style: Style { color: [0, 0, 255], ..Style::default() } },
            Obj { shape: Shape::Patch { area: at(25.0, 20.0, 64.0, 48.0, 0.0), pixels: piece(64, 48), mirrored: false }, style: Style { opacity: 0.6, ..Style::default() } },
            Obj { shape: Shape::Text { at: Pt::new(-30.0, 40.0), text: "R1".into(), size: 18.0, rot: 10.0, font: None, path: None }, style: Style { color: [255, 255, 0], ..Style::default() } },
            Obj { shape: Shape::Spotlight(at(-40.0, 0.0, 60.0, 50.0, 0.0)), style: Style { opacity: 0.5, ..Style::default() } },
            Obj { shape: Shape::Lens { area: at(40.0, -20.0, 30.0, 30.0, 0.0), preview: Default::default() }, style: Style { round: true, with_objects: true, width: 2.0, ..Style::default() } },
        ];
        let doc = Doc { angle: 7.0, objects, ..Doc::new(160, 120, None) };
        let original = crate::encode::Original::with_meta_of(crate::decode::decode_full(&bytes, "a.png").unwrap(), &bytes, "a.png");
        let saved = save::save(&doc, &original, &bytes, "a.png", "edited", &["a.png".to_string()], &options()).unwrap();
        let copied = save::result(&doc, &original, &options());
        let sums = (fnv(&saved.data), fnv(copied.as_bytes()));
        eprintln!("R1 sums of the saved file and of the copy: {sums:#x?}");
        assert_eq!(sums, (0xe03b_31be_b793_c452, 0xa462_df1f_5cce_842e), "the saved file or the copy changed");
    }

    /// The fonts of the tests: only the one egui carries in the program (Ubuntu Light), the same
    /// on every system and in the CI, as the sans-serif font.
    pub(crate) fn options() -> usvg::Options<'static> {
        let mut db = usvg::fontdb::Database::new();
        let font = &eframe::egui::FontDefinitions::default().font_data["Ubuntu-Light"];
        db.load_font_data((*font.font).as_ref().to_vec());
        let family = db.faces().next().expect("the font of egui").families[0].0.clone();
        db.set_sans_serif_family(family);
        usvg::Options { fontdb: Arc::new(db), ..crate::decode::usvg_plain() }
    }

    const W: u32 = 100;
    const H: u32 = 80;

    fn doc(objects: Vec<Obj>) -> Doc {
        Doc { objects, ..Doc::new(W, H, None) }
    }

    /// All of the result at 1 pixel per pixel.
    fn whole(d: &Doc) -> View {
        let (w, h) = d.crop.pixels();
        View { x: 0.0, y: 0.0, w, h, scale: 1.0 }
    }

    fn draw(d: &Doc, view: &View) -> tiny_skia::Pixmap {
        render(d, (W, H), view, &options()).expect("drawn")
    }

    fn alpha(p: &tiny_skia::Pixmap, x: u32, y: u32) -> u8 {
        p.pixel(x, y).unwrap().alpha()
    }

    /// Centre of the drawn pixels, weighted by their alpha.
    fn centroid(p: &tiny_skia::Pixmap) -> (f32, f32) {
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for (i, px) in p.pixels().iter().enumerate() {
            let a = px.alpha() as f32;
            sx += a * ((i as u32 % p.width()) as f32 + 0.5);
            sy += a * ((i as u32 / p.width()) as f32 + 0.5);
            n += a;
        }
        (sx / n, sy / n)
    }

    /// Top row with ink, and the columns from the first to the last with ink.
    fn ink(p: &tiny_skia::Pixmap) -> (u32, u32, u32) {
        let (mut top, mut x0, mut x1) = (u32::MAX, u32::MAX, 0);
        for (i, px) in p.pixels().iter().enumerate() {
            if px.alpha() > 64 {
                let (x, y) = (i as u32 % p.width(), i as u32 / p.width());
                (top, x0, x1) = (top.min(y), x0.min(x), x1.max(x));
            }
        }
        (top, x0, x1)
    }

    fn style() -> Style {
        Style::default()
    }

    fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area { centre: Pt::new(x, y), w, h, rot: 0.0 }
    }

    /// Each kind of object where it was put, in pixels of the result (the centre of the image is
    /// at 50, 40), and nothing far from it.
    #[test]
    fn each_object_in_its_place() {
        let line = draw(&doc(vec![Obj { shape: Shape::Line(Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), None), style: style() }]), &whole(&doc(vec![])));
        assert_eq!((alpha(&line, 50, 40), alpha(&line, 25, 40), alpha(&line, 50, 30), alpha(&line, 10, 40)), (255, 255, 0, 0));

        let arrow = draw(&doc(vec![Obj { shape: Shape::Arrow(Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), None), style: style() }]), &whole(&doc(vec![])));
        // The head (20 px long, 20 wide at its base at x 60, the tip at 80), the line 4 wide.
        assert_eq!((alpha(&arrow, 64, 34), alpha(&arrow, 64, 46), alpha(&arrow, 25, 40)), (255, 255, 255));
        assert_eq!((alpha(&arrow, 25, 34), alpha(&arrow, 82, 40)), (0, 0));

        let rect = draw(&doc(vec![Obj { shape: Shape::Rect(area(0.0, 0.0, 40.0, 20.0)), style: style() }]), &whole(&doc(vec![])));
        // Outline only: the sides at x 30 and 70, y 30 and 50.
        assert_eq!((alpha(&rect, 30, 40), alpha(&rect, 69, 40), alpha(&rect, 50, 30), alpha(&rect, 50, 49)), (255, 255, 255, 255));
        assert_eq!((alpha(&rect, 50, 40), alpha(&rect, 20, 40)), (0, 0));

        let text = draw(&doc(vec![Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: "Ab".into(), size: 30.0, rot: 0.0, font: None, path: None }, style: style() }]), &whole(&doc(vec![])));
        let (cx, cy) = centroid(&text);
        assert!((cx - 50.0).abs() < 4.0 && (cy - 40.0).abs() < 6.0, "text centred: {cx}, {cy}");
        assert_eq!((alpha(&text, 5, 5), alpha(&text, 95, 75)), (0, 0));

        // The cover box solid, for the screen (when saving it goes into the pixels).
        let cover = draw(&doc(vec![Obj { shape: Shape::Cover(area(0.0, 0.0, 40.0, 20.0)), style: style() }]), &whole(&doc(vec![])));
        assert_eq!((alpha(&cover, 50, 40), alpha(&cover, 31, 31), alpha(&cover, 20, 40)), (255, 255, 0));
    }

    /// With an angle and after flips and turns of the document the object stays over the same
    /// part of the photo: the centre of a white square in the edited photo and of a red square
    /// drawn over it are the same point of the result.
    #[test]
    fn objects_follow_angle_and_turns() {
        let photo = DynamicImage::ImageRgb8(RgbImage::from_fn(W, H, |x, y| if (68..73).contains(&x) && (18..23).contains(&y) { image::Rgb([255; 3]) } else { image::Rgb([0; 3]) }));
        // The square of the photo, from the centre of the image.
        let start = doc(vec![Obj { shape: Shape::Rect(area(20.5, -19.5, 2.5, 2.5)), style: Style { width: 2.5, ..style() } }]);
        let cases: [&[Op]; 6] = [&[], &[Op::Cw], &[Op::Ccw], &[Op::Half], &[Op::FlipH], &[Op::Cw, Op::FlipV]];
        for ops in cases {
            for angle in [0.0, 30.0, -12.5] {
                let mut d = start.clone();
                ops.iter().for_each(|&op| d.turned(op));
                d.angle = angle;
                let (w, h) = if d.turn.sideways() { (H, W) } else { (W, H) };
                d.crop = Crop { cx: 3.0, cy: -4.0, w: w as f32 * 0.9, h: h as f32 * 0.9 };
                let mut edited = photo.clone();
                d.edit().apply(&mut edited);
                let shown = tiny_skia::Pixmap::from_vec(edited.to_rgba8().into_raw(), tiny_skia::IntSize::from_wh(edited.width(), edited.height()).unwrap()).unwrap();
                // White is where the photo is not black: as alpha, the red channel of the photo.
                let mut white = shown.clone();
                white.pixels_mut().iter_mut().for_each(|p| *p = tiny_skia::PremultipliedColorU8::from_rgba(p.red(), p.red(), p.red(), p.red()).unwrap());
                let (ex, ey) = centroid(&white);
                let (gx, gy) = centroid(&draw(&d, &whole(&d)));
                assert!((gx - ex).abs() < 0.5 && (gy - ey).abs() < 0.5, "{ops:?} {angle}: object at {gx},{gy}, photo at {ex},{ey}");
            }
        }
    }

    /// Drawn at a quarter of the size, or at full size and then reduced (each 4 × 4 block
    /// averaged): the same picture but for the antialiasing.
    #[test]
    fn same_at_any_scale() {
        let d = doc(vec![
            Obj { shape: Shape::Line(Pt::new(-40.0, -30.0), Pt::new(35.0, 25.0), None), style: style() },
            Obj { shape: Shape::Arrow(Pt::new(-40.0, 30.0), Pt::new(30.0, -10.0), None), style: Style { dash: Dash::Dashed, width: 3.0, ..style() } },
            Obj { shape: Shape::Rect(Area { rot: 20.0, ..area(10.0, 5.0, 50.0, 30.0) }), style: Style { opacity: 0.5, ..style() } },
            Obj { shape: Shape::Text { at: Pt::new(-10.0, 0.0), text: "àèìòù".into(), size: 24.0, rot: -10.0, font: None, path: None }, style: style() },
        ]);
        let full = draw(&d, &View { x: 0.0, y: 0.0, w: W * 4, h: H * 4, scale: 4.0 });
        let small = draw(&d, &View { x: 0.0, y: 0.0, w: W, h: H, scale: 1.0 });
        let (mut worst, mut total) = (0u32, 0u64);
        for (y, x) in (0..H).flat_map(|y| (0..W).map(move |x| (y, x))) {
            let mut sum = [0u32; 4];
            for (dx, dy) in (0..4).flat_map(|dx| (0..4).map(move |dy| (dx, dy))) {
                let p = full.pixel(x * 4 + dx, y * 4 + dy).unwrap();
                for (s, v) in sum.iter_mut().zip([p.red(), p.green(), p.blue(), p.alpha()]) {
                    *s += v as u32;
                }
            }
            let p = small.pixel(x, y).unwrap();
            for (s, v) in sum.iter().zip([p.red(), p.green(), p.blue(), p.alpha()]) {
                let diff = (s / 16).abs_diff(v as u32);
                worst = worst.max(diff);
                total += diff as u64;
            }
        }
        let mean = total as f64 / (W * H * 4) as f64;
        assert!(worst <= 48 && mean <= 1.0, "worst {worst}, mean {mean:.3}");
    }

    /// Opacity in the alpha of the pixels, dashes as gaps along the line.
    #[test]
    fn opacity_and_dashes() {
        let line = |style| draw(&doc(vec![Obj { shape: Shape::Line(Pt::new(-45.0, 0.0), Pt::new(45.0, 0.0), None), style }]), &whole(&doc(vec![])));
        assert_eq!(alpha(&line(Style { opacity: 0.5, ..style() }), 50, 40), 128);
        let gaps = |p: &tiny_skia::Pixmap| (10..90).filter(|&x| alpha(p, x, 40) == 0).count();
        let switches = |p: &tiny_skia::Pixmap| (10..90).filter(|&x| (alpha(p, x, 40) > 128) != (alpha(p, x + 1, 40) > 128)).count();
        assert_eq!(gaps(&line(style())), 0);
        // Dashes of 12 and gaps of 8, round dots of 4 every 8.
        let dashed = line(Style { dash: Dash::Dashed, ..style() });
        assert!(gaps(&dashed) > 20 && switches(&dashed) >= 7, "{} {}", gaps(&dashed), switches(&dashed));
        let dotted = line(Style { dash: Dash::Dotted, ..style() });
        assert!(gaps(&dotted) > 30 && switches(&dotted) >= 18, "{} {}", gaps(&dotted), switches(&dotted));
    }

    /// A text pasted with a control character (a manual line break from Word, U+000B; a page
    /// break, U+000C; an escape) is drawn as without it, and so are the other objects: XML has no
    /// such characters, so nothing was drawn at all (audit 5.3). The same for a bubble and a text
    /// on a line; and the field is cleaned of them.
    #[test]
    fn control_characters_dropped() {
        let path = Some((Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), None));
        let rect = Obj { shape: Shape::Rect(Area { centre: Pt::new(0.0, 20.0), w: 40.0, h: 10.0, rot: 0.0 }), style: style() };
        let text = |s: &str, path| Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: s.into(), size: 20.0, rot: 0.0, font: None, path }, style: style() };
        let bubble = |s: &str| Obj { shape: Shape::Bubble { area: Area { centre: Pt::new(0.0, -10.0), w: 60.0, h: 30.0, rot: 0.0 }, tail: Pt::new(-20.0, 30.0), text: s.into(), font: None }, style: style() };
        // A bubble breaks its words at U+000B as at a space: the escape there.
        for (bad, good) in [(text("a\u{b}b", None), text("ab", None)), (text("a\u{c}\u{1b}b", path), text("ab", path)), (bubble("a\u{1b}b"), bubble("ab"))] {
            let drawn = |o: &Obj| render(&doc(vec![o.clone(), rect.clone()]), (W, H), &whole(&doc(vec![])), &options()).map(|p| p.data().to_vec());
            let got = drawn(&bad);
            assert!(got.is_some(), "{:?} drawn", bad.shape);
            assert_eq!(got, drawn(&good), "{:?} as without the character", bad.shape);
            assert!(bounds(&doc(vec![bad]), (W, H), &options()).is_some());
        }
        let mut typed = String::from("a\u{b}b\tc\nd\u{1b}\u{7}");
        assert!(xml_text(&mut typed));
        assert_eq!(typed, "ab\tc\nd");
        assert!(!xml_text(&mut typed), "nothing more to drop");
    }

    /// Accented letters keep their accents, and none is lost: each accented vowel has the ink of
    /// the plain one and more where it has none (the accent), and the words are as wide.
    #[test]
    fn accents_kept() {
        let text = |s: &str| draw(&doc(vec![Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: s.into(), size: 30.0, rot: 0.0, font: None, path: None }, style: style() }]), &whole(&doc(vec![])));
        let inked = |p: &tiny_skia::Pixmap| p.pixels().iter().map(|px| px.alpha() > 128).collect::<Vec<_>>();
        for (accented, plain) in "àèìòù".chars().zip("aeiou".chars()) {
            let (a, p) = (inked(&text(&accented.to_string())), inked(&text(&plain.to_string())));
            let base = p.iter().filter(|&&x| x).count();
            let kept = a.iter().zip(&p).filter(|(a, p)| **a && **p).count();
            let accent = a.iter().zip(&p).filter(|(a, p)| **a && !**p).count();
            assert!(kept * 10 >= base * 9 && accent >= 8, "{accented}: {kept} of {base} kept, {accent} more");
        }
        let (a, p) = (ink(&text("àèìòù")), ink(&text("aeiou")));
        let (wa, wp) = (a.2 - a.1, p.2 - p.1);
        assert!(wp > 40 && wa.abs_diff(wp) <= 3, "widths {wa} and {wp}");
        // Two lines, one under the other.
        let (two, one) = (ink(&text("à\nà")), ink(&text("à")));
        assert!(two.0 + 10 < one.0);
    }

    /// The highlighter: its preview (the photo multiplied, made by the page) over its box, turned
    /// by its own angle, at its opacity; nothing before the preview is made.
    #[test]
    fn highlighter() {
        let a = Area { rot: 90.0, ..area(0.0, 0.0, 40.0, 10.0) };
        let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::from_pixel(4, 1, image::Rgba([255, 230, 0, 255])));
        let d = doc(vec![Obj { shape: Shape::Highlight { area: a, preview: crate::edit::doc::Preview(Some((a, 0, pixels))) }, style: Style { opacity: 0.5, ..Style::highlighter() } }]);
        let p = draw(&d, &whole(&d));
        // Turned upright: 10 wide (x 45 to 55), 40 high (y 20 to 60).
        let c = p.pixel(50, 40).unwrap().demultiply();
        // 230 at half alpha, premultiplied and back: 229.
        assert_eq!((c.red(), c.green().abs_diff(230) <= 1, c.blue(), c.alpha()), (255, true, 0, 128));
        assert_eq!((alpha(&p, 46, 21), alpha(&p, 53, 58), alpha(&p, 50, 18), alpha(&p, 60, 40)), (128, 128, 0, 0));
        let none = doc(vec![Obj { shape: Shape::Highlight { area: a, preview: Default::default() }, style: Style::highlighter() }]);
        assert!(draw(&none, &whole(&none)).pixels().iter().all(|p| p.alpha() == 0));
    }

    /// The box of an object holds all of it, line width and arrow head included; nothing drawn,
    /// no box.
    #[test]
    fn bounds_hold_the_object() {
        let d = doc(vec![Obj { shape: Shape::Arrow(Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), None), style: style() }]);
        let [l, t, r, b] = bounds(&d, (W, H), &options()).unwrap();
        // From the round end of the line (x 20, less half its width) to the tip (80), the head
        // 20 wide around y 40.
        assert!((l - 18.0).abs() < 0.01 && (r - 80.0).abs() < 0.01 && (t - 30.0).abs() < 0.01 && (b - 50.0).abs() < 0.01, "{l} {t} {r} {b}");
        let p = draw(&d, &whole(&d));
        for (i, px) in p.pixels().iter().enumerate() {
            let (x, y) = ((i as u32 % W) as f32 + 0.5, (i as u32 / W) as f32 + 0.5);
            assert!(px.alpha() == 0 || (x > l - 1.0 && x < r + 1.0 && y > t - 1.0 && y < b + 1.0), "{x},{y} outside");
        }
        assert_eq!(bounds(&doc(vec![]), (W, H), &options()), None);
    }

    /// The heads: open (no fill between its two strokes), at both ends, a dot at the tip; a bent
    /// line passes through the middle of its curve, not the straight middle.
    #[test]
    fn heads_and_curves() {
        let arrow = |head| draw(&doc(vec![Obj { shape: Shape::Arrow(Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), None), style: Style { head, ..style() } }]), &whole(&doc(vec![])));
        // Tip at 80, 40; heads 20 long and 20 wide.
        let on = |p: &tiny_skia::Pixmap, x, y| alpha(p, x, y) > 128;
        let open = arrow(Head::Open);
        assert!(on(&open, 79, 40) && on(&open, 63, 33) && !on(&open, 66, 37), "open head");
        let double = arrow(Head::Double);
        assert!(on(&double, 36, 34) && on(&double, 76, 40) && on(&double, 50, 40), "double head");
        let dot = arrow(Head::Dot);
        assert!(on(&dot, 80, 46) && !on(&dot, 64, 34), "dot");
        let bent = draw(&doc(vec![Obj { shape: Shape::Line(Pt::new(-30.0, 0.0), Pt::new(30.0, 0.0), Some(Pt::new(0.0, 40.0))), style: style() }]), &whole(&doc(vec![])));
        // The middle of the curve 20 below the straight one: at 50, 60.
        assert!(on(&bent, 50, 60) && !on(&bent, 50, 40), "bent");
    }

    /// A text in a font that is not installed, or whose name has quotes and markup in it, is
    /// still drawn, in the sans-serif one.
    #[test]
    fn missing_font_falls_back() {
        for font in [None, Some("No Such Font"), Some("Bad\" <font>&'name")] {
            let t = draw(&doc(vec![Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: "Ab".into(), size: 30.0, rot: 0.0, font: font.map(String::from), path: None }, style: style() }]), &whole(&doc(vec![])));
            assert!(t.pixels().iter().filter(|p| p.alpha() > 128).count() > 100, "{font:?}");
        }
    }

    /// A rectangle filled: the inside in its colour, the border in the other.
    #[test]
    fn filled_rectangle() {
        let d = doc(vec![Obj { shape: Shape::Rect(area(0.0, 0.0, 40.0, 20.0)), style: Style { fill: Some([0, 0, 255]), ..style() } }]);
        let p = draw(&d, &whole(&d));
        let c = |x, y| { let c = p.pixel(x, y).unwrap().demultiply(); (c.red(), c.green(), c.blue(), c.alpha()) };
        assert_eq!((c(50, 40), c(30, 40)), ((0, 0, 255, 255), (255, 0, 0, 255)));
    }

    /// An ellipse filled: the inside in its colour, the border on the ellipse, the corners of its
    /// box empty; turned by its own angle.
    #[test]
    fn filled_ellipse() {
        let d = doc(vec![Obj { shape: Shape::Ellipse(area(0.0, 0.0, 40.0, 20.0)), style: Style { fill: Some([0, 0, 255]), ..style() } }]);
        let p = draw(&d, &whole(&d));
        let c = |p: &tiny_skia::Pixmap, x, y| { let c = p.pixel(x, y).unwrap().demultiply(); (c.red(), c.green(), c.blue(), c.alpha()) };
        // Centre 50, 40; radii 20 and 10: the border at x 30 and y 30.
        assert_eq!((c(&p, 50, 40), c(&p, 30, 40), c(&p, 50, 30)), ((0, 0, 255, 255), (255, 0, 0, 255), (255, 0, 0, 255)));
        assert_eq!((c(&p, 31, 31).3, c(&p, 69, 49).3), (0, 0));
        // Turned upright: 20 wide, 40 high.
        let d = doc(vec![Obj { shape: Shape::Ellipse(Area { rot: 90.0, ..area(0.0, 0.0, 40.0, 20.0) }), style: Style { fill: Some([0, 0, 255]), ..style() } }]);
        let p = draw(&d, &whole(&d));
        assert_eq!((c(&p, 50, 25).2, c(&p, 35, 40).3), (255, 0));
    }

    /// A stroke by hand: smooth through the corner of its points (the corner rounded off, inside
    /// it), from the first to the last.
    #[test]
    fn by_hand_smoothed() {
        let d = doc(vec![Obj { shape: Shape::Pen(vec![Pt::new(-30.0, 0.0), Pt::new(0.0, 0.0), Pt::new(0.0, 30.0)]), style: style() }]);
        let p = draw(&d, &whole(&d));
        // Both ends drawn; the sharp corner at 50, 40 cut off: the curve passes inside it.
        assert!(alpha(&p, 21, 40) > 128 && alpha(&p, 50, 69) > 128);
        assert!(alpha(&p, 52, 38) == 0 && alpha(&p, 46, 44) > 128, "{} {}", alpha(&p, 52, 38), alpha(&p, 46, 44));
    }

    /// A step: the disc in its colour, the number in white on red, in black on yellow, in the
    /// middle; nothing outside the disc.
    #[test]
    fn step_numbered() {
        for (colour, ink) in [([255, 0, 0], [255, 255, 255]), ([255, 230, 0], [0, 0, 0])] {
            let d = doc(vec![Obj { shape: Shape::Step { area: area(0.0, 0.0, 40.0, 40.0), n: 7 }, style: Style { color: colour, ..style() } }]);
            let p = draw(&d, &whole(&d));
            let c = |x, y| { let c = p.pixel(x, y).unwrap().demultiply(); [c.red(), c.green(), c.blue()] };
            assert_eq!((c(50, 22), c(32, 40)), (colour, colour), "the disc");
            // Pixels nearer to the ink than to the disc: the strokes of the 7.
            let near = |x, y| c(x, y).iter().zip(&ink).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>() < 120;
            let inked = (35..65).flat_map(|x| (25..55).map(move |y| (x, y))).filter(|&(x, y)| near(x, y)).count();
            assert!(inked > 20, "{inked} pixels of the number");
            assert_eq!((alpha(&p, 33, 23), alpha(&p, 75, 40)), (0, 0));
        }
    }

    /// A bubble: its border outside the shape and the tail, none where they join, the fill inside,
    /// the letters in the middle in their colour; oval too.
    #[test]
    fn bubble_with_tail() {
        for round in [crate::edit::bubble::Balloon::Rounded, crate::edit::bubble::Balloon::Oval] {
            let s = Style { color: [255, 0, 0], width: 2.0, fill: Some([255, 255, 255]), ink: [0, 0, 255], letters: 16.0, balloon: round, ..style() };
            let d = doc(vec![Obj { shape: Shape::Bubble { area: area(0.0, -10.0, 60.0, 30.0), tail: Pt::new(-20.0, 30.0), text: "Hi".into(), font: None }, style: s }]);
            let p = draw(&d, &whole(&d));
            let c = |x, y| { let c = p.pixel(x, y).unwrap().demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] };
            // The box 20..80 × 15..45: the border just outside its top side, white inside.
            assert_eq!((c(50, 14), c(60, 20)), ([255, 0, 0, 255], [255, 255, 255, 255]), "{round:?}");
            // The tail from the middle (50, 30) to 30, 70: white along it under the box, no red
            // line where it joins the bubble (y 45).
            assert_eq!((c(38, 54), c(42, 45)), ([255, 255, 255, 255], [255, 255, 255, 255]), "{round:?}");
            let blue = (40..60).flat_map(|x| (24..36).map(move |y| (x, y))).filter(|&(x, y)| c(x, y)[2] > 150 && c(x, y)[0] < 100).count();
            assert!(blue > 10, "letters: {blue}");
        }
    }

    /// A round lens: its picture inside the circle, the border on it, nothing in the corners of its
    /// box.
    #[test]
    fn lens_cut_round() {
        let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255])));
        let a = area(0.0, 0.0, 40.0, 40.0);
        let preview = crate::edit::doc::Preview(Some((a, 2, pixels)));
        let d = doc(vec![Obj { shape: Shape::Lens { area: a, preview }, style: Style { width: 2.0, round: true, ..style() } }]);
        let p = draw(&d, &whole(&d));
        let c = |x, y| { let c = p.pixel(x, y).unwrap().demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] };
        assert_eq!((c(50, 40), c(50, 20), c(32, 22)[3]), ([0, 0, 255, 255], [255, 0, 0, 255], 0));
    }

    /// Two spotlights: their boxes untouched (one a circle), the rest black at the darker one's
    /// opacity, drawn under a line drawn before them.
    #[test]
    fn spotlights_together() {
        let d = doc(vec![
            Obj { shape: Shape::Line(Pt::new(-45.0, 30.0), Pt::new(45.0, 30.0), None), style: style() },
            Obj { shape: Shape::Spotlight(area(-25.0, 0.0, 20.0, 20.0)), style: Style { opacity: 0.4, ..style() } },
            Obj { shape: Shape::Spotlight(area(25.0, 0.0, 20.0, 20.0)), style: Style { opacity: 0.6, round: true, ..style() } },
        ]);
        let p = draw(&d, &whole(&d));
        let c = |x, y| { let c = p.pixel(x, y).unwrap(); [c.red(), c.green(), c.blue(), c.alpha()] };
        assert_eq!((c(25, 40)[3], c(75, 40)[3], c(66, 31)[3]), (0, 0, 153), "inside both, outside the circle's corner");
        assert_eq!((c(50, 40), c(50, 10)), ([0, 0, 0, 153], [0, 0, 0, 153]));
        assert_eq!(c(50, 70), [255, 0, 0, 255], "the line over the darkening");
        // Overlapping (a mask instead of holes): both parts bright, the overlap too, turned by 30°.
        let d = doc(vec![
            Obj { shape: Shape::Spotlight(Area { rot: 30.0, ..area(-5.0, 0.0, 20.0, 20.0) }), style: Style { opacity: 0.6, ..style() } },
            Obj { shape: Shape::Spotlight(area(5.0, 0.0, 20.0, 20.0)), style: Style { opacity: 0.6, round: true, ..style() } },
        ]);
        let p = draw(&d, &whole(&d));
        assert_eq!((p.pixel(45, 40).unwrap().alpha(), p.pixel(50, 40).unwrap().alpha(), p.pixel(62, 40).unwrap().alpha(), p.pixel(80, 40).unwrap().alpha()), (0, 0, 0, 153));
        // Apart and turned: the hole turned with its box (a corner of the upright box is dark).
        let d = doc(vec![Obj { shape: Shape::Spotlight(Area { rot: 45.0, ..area(0.0, 0.0, 20.0, 20.0) }), style: Style { opacity: 0.6, ..style() } }]);
        let p = draw(&d, &whole(&d));
        assert_eq!((p.pixel(50, 40).unwrap().alpha(), p.pixel(50, 27).unwrap().alpha(), p.pixel(41, 31).unwrap().alpha()), (0, 0, 153));
    }

    /// Each stamp drawn in its box and colour, nothing outside it; the check as large as Lucide
    /// draws it in 24.
    #[test]
    fn stamps_drawn() {
        for &icon in crate::edit::doc::Stamp::ALL {
            let d = doc(vec![Obj { shape: Shape::Stamp(area(0.0, 0.0, 48.0, 48.0)), style: Style { stamp: icon, color: [0, 0, 255], ..style() } }]);
            let p = draw(&d, &whole(&d));
            let blue = p.pixels().iter().filter(|c| c.alpha() > 200 && c.blue() > 200 && c.red() < 50).count();
            assert!(blue > 100, "{icon:?}: {blue}");
            assert!(p.pixels().iter().enumerate().all(|(i, c)| c.alpha() == 0 || (24..=76).contains(&(i as u32 % W)) && (14..=66).contains(&(i as u32 / W))), "{icon:?} outside its box");
        }
        let d = doc(vec![Obj { shape: Shape::Stamp(area(0.0, 0.0, 48.0, 48.0)), style: style() }]);
        let (_, x0, x1) = ink(&draw(&d, &whole(&d)));
        // The box from 26 to 74, two pixels for one of Lucide's: the check from 4 to 20 of 24,
        // the lines 2 wide, from 32 to 68.
        assert!(x0.abs_diff(32) <= 1 && x1.abs_diff(67) <= 1, "{x0} {x1}");
    }

    /// A text with an outline: the line round the letters in its colour, the letters inside it;
    /// with a box: the box behind them in its colour, as wide as the letters plus the margin, the
    /// photo outside it.
    #[test]
    fn text_outline_and_box() {
        use crate::edit::doc::Back;
        let text = |style| draw(&doc(vec![Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: "HH".into(), size: 30.0, rot: 0.0, font: None, path: None }, style }]), &whole(&doc(vec![])));
        let c = |p: &tiny_skia::Pixmap, x, y| { let c = p.pixel(x, y).unwrap().demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] };
        let plain = text(style());
        let lined = text(Style { outline: Some(([0, 0, 255], 0.1)), ..style() });
        let blue = |p: &tiny_skia::Pixmap| p.pixels().iter().filter(|c| c.alpha() > 200 && c.blue() > 200 && c.red() < 60).count();
        let red = |p: &tiny_skia::Pixmap| p.pixels().iter().filter(|c| c.alpha() > 200 && c.red() > 200 && c.blue() < 60).count();
        assert!(blue(&lined) > 100 && red(&lined) * 10 > red(&plain) * 6, "outline {} round letters {} of {}", blue(&lined), red(&lined), red(&plain));
        let back = Back { color: [0, 255, 0], opacity: 1.0, margin: 0.2, radius: 0.0 };
        let boxed = text(Style { back: Some(back), ..style() });
        let (_, x0, x1) = ink(&plain);
        // Green just past the letters (6 of margin, plus the room the font leaves at their sides),
        // nothing well past it; the top at 40 - 18 - 6.
        assert_eq!((c(&boxed, x0 - 4, 40), c(&boxed, x1 + 4, 40), c(&boxed, 50, 17)), ([0, 255, 0, 255], [0, 255, 0, 255], [0, 255, 0, 255]));
        assert_eq!((c(&boxed, x0 - 14, 40)[3], c(&boxed, x1 + 14, 40)[3], c(&boxed, 50, 14)[3]), (0, 0, 0));
        assert!(red(&boxed) * 10 > red(&plain) * 9);
        // On a line: the box a band along all of it, past the letters to its ends.
        let path = Some((Pt::new(-40.0, 0.0), Pt::new(40.0, 0.0), None));
        let on = draw(&doc(vec![Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: "H".into(), size: 10.0, rot: 0.0, font: None, path }, style: Style { back: Some(back), outline: Some(([0, 0, 255], 0.1)), ..style() } }]), &whole(&doc(vec![])));
        assert_eq!((c(&on, 12, 40), c(&on, 12, 31)[3]), ([0, 255, 0, 255], 0));
    }

    /// A patch: its pixels where its box is, stretched to it.
    #[test]
    fn patch_drawn_in_its_box() {
        let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::from_fn(4, 2, |x, _| if x < 2 { image::Rgba([0, 0, 255, 255]) } else { image::Rgba([0, 255, 0, 255]) }));
        let d = doc(vec![Obj { shape: Shape::Patch { area: area(0.0, 0.0, 40.0, 20.0), pixels, mirrored: false }, style: style() }]);
        let p = draw(&d, &whole(&d));
        let c = |x, y| { let c = p.pixel(x, y).unwrap().demultiply(); (c.red(), c.green(), c.blue(), c.alpha()) };
        // The box from 30 to 70: its left half blue, its right half green, nothing outside.
        assert_eq!((c(35, 40), c(65, 40), c(20, 40).3), ((0, 0, 255, 255), (0, 255, 0, 255), 0));
    }

    /// A text on a bent line: its letters along the curve, well below the straight line.
    #[test]
    fn text_on_a_curve() {
        let path = Some((Pt::new(-40.0, 0.0), Pt::new(40.0, 0.0), Some(Pt::new(0.0, 60.0))));
        let d = doc(vec![Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: "Abcdefg".into(), size: 10.0, rot: 0.0, font: None, path }, style: style() }]);
        let p = draw(&d, &whole(&d));
        let (_, cy) = centroid(&p);
        // The middle of the curve 30 below the centre (40 in the result): the letters around 70.
        assert!(cy > 60.0, "letters at {cy}");
    }
}
