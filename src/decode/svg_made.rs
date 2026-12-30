//! What one element of an SVG makes usvg hold, and what its style sheets ask of it: the parts of
//! the count of `svg_work`.

use resvg::usvg::roxmltree::{Attribute, Document, Node, StringStorage};

/// The bytes counted for an element, for each of its attributes, for each vertex of its outline and
/// for each letter of its text (drawn by its outline).
const ELEMENT: u64 = 400;
const ATTRIBUTE: u64 = 64;
const VERTEX: u64 = 50;
const LETTER: u64 = 1200;
/// The bytes counted for a function in the value of a `filter`.
const FUNCTION: u64 = 400;
/// A value up to this long is within the bytes counted for its attribute.
const SHORT: usize = 256;
/// The attributes of a shape that become its outline, which its copies share.
const SHAPE: [&str; 11] = ["d", "points", "x", "y", "width", "height", "cx", "cy", "r", "rx", "ry"];
/// How many times usvg copies the paint of a piece of text, its lines (`text-decoration`) included.
const TEXT_PAINTS: u32 = 9;

/// The most values the rules of the style sheets may hold: a rule keeps one copy of its values for
/// each of its selectors.
const SHEET_VALUES: usize = 4_000_000;
/// The most comparisons of an element with a selector, the elements around it included.
const SHEET_WORK: f64 = 1e9;

/// The most curves an arc may be made of: one of more (a radius beyond 2e13) counts as without end.
const ARC_MOST: u32 = 256;

#[cfg(test)]
thread_local! {
    /// Tests only: the most curves an arc was made of on this thread.
    pub(super) static MOST_CURVES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// The bytes usvg holds for `n` alone, each time it makes it, without what the style sheets add.
/// `letters`: those of its text (`letters`, or what a `tref` takes).
pub(super) fn bytes(n: Node, vertices: u32, letters: u64) -> u64 {
    let attributes: u64 = n.attributes().map(|a| attribute(&a)).sum();
    ELEMENT + attributes + VERTEX * u64::from(vertices) + LETTER.saturating_mul(letters)
}

/// The bytes of one more copy of `n` as already made, for each shape a pattern with it inside paints:
/// its outline and its picture are shared (a square: 185 bytes held).
pub(super) fn copy(n: Node, letters: u64) -> u64 {
    let own = n.attributes().filter(|a| !SHAPE.contains(&a.name()) && !a.value().trim_start().starts_with("data:"));
    ELEMENT + own.map(|a| attribute(&a)).sum::<u64>() + LETTER.saturating_mul(letters)
}

/// The bytes of an attribute.
fn attribute(a: &Attribute) -> u64 {
    if a.name() != "style" {
        return value(a.name(), a.value());
    }
    // A `style` with an entity in it is copied by pieces.
    let copied = if matches!(a.value_storage(), StringStorage::Owned(_)) { a.value().len() as u64 } else { 0 };
    ATTRIBUTE + copied + simplecss::DeclarationTokenizer::from(a.value()).map(|d| value(d.name, d.value)).sum::<u64>()
}

/// The bytes of the property `name` said as `value`.
fn value(name: &str, value: &str) -> u64 {
    let functions = if name == "filter" { value.matches('(').count() as u64 } else { 0 };
    ATTRIBUTE + FUNCTION * functions + long(name, value)
}

/// The bytes of a list written in `value`, if it is a long one (audit 0.80.0, E.17): the numbers of
/// dashes and of the tables of a filter, 4 bytes from 2 letters; the families of a font, 26. A picture
/// is unpacked anew each time.
pub(super) fn long(name: &str, value: &str) -> u64 {
    let beyond = value.len().saturating_sub(SHORT) as u64;
    match name {
        "d" | "points" => 0,
        _ if value.trim_start().starts_with("data:") => value.len() as u64,
        _ if name.starts_with("font") => 24 * beyond,
        _ => 4 * beyond,
    }
}

/// Whether `n` holds a picture that may be an SVG: copied whole with what holds it.
pub(super) fn pictured(n: Node) -> bool {
    let raster = |v: &str| ["png", "jpeg", "jpg", "gif", "webp"].iter().any(|kind| v.strip_prefix("data:image/").is_some_and(|v| v.starts_with(kind)));
    n.attributes().map(|a| a.value().trim_start()).any(|v| v.starts_with("data:") && !raster(v))
}

/// How many times usvg copies the paint of `n`: once for a shape, more for a text, and again for each
/// piece of it that an `x` or a `y` places.
pub(super) fn paints(n: Node) -> u32 {
    if !matches!(n.tag_name().name(), "text" | "tspan" | "tref" | "textPath" | "a") {
        return 1;
    }
    let placed: usize = ["x", "y"].iter().filter_map(|a| n.attribute(*a)).map(|v| svgtypes::LengthListParser::from(v).map_while(Result::ok).count()).sum();
    TEXT_PAINTS.saturating_mul(placed as u32 + 1)
}

/// The letters usvg lays out for the text right inside `n`: none unless `n` is a `text` or inside
/// one (usvg reads no other text); the blanks around them too where `xml:space` keeps them.
pub(super) fn letters(n: Node) -> u64 {
    let texts = || n.children().filter(|c| c.is_text()).filter_map(|c| c.text());
    if texts().next().is_none() || !n.ancestors().any(|a| a.has_tag_name("text")) {
        return 0;
    }
    let kept = n.ancestors().any(|a| a.attributes().any(|x| x.name() == "space" && x.value() == "preserve"));
    texts().map(|t| if kept { t.len() } else { t.trim().len() } as u64).sum()
}

/// All the text inside `n`, which a `tref` that names it takes whole.
pub(super) fn said(n: Node) -> u64 {
    n.descendants().filter(|c| c.is_text()).filter_map(|c| c.text()).map(|t| t.len() as u64).sum()
}

/// What laying out a text of `letters` letters in `spans` pieces is worth, among the times usvg goes
/// through an element (audit 0.80.0, E.34): usvg lays the whole text out again for each piece, and
/// each letter takes longer the longer its text is. Measured: 200,000 letters in one text took 22 s,
/// 6,000 pieces of one letter 7 s, with no font looked for; a text of one letter as 10 elements.
pub(super) fn text_passes(letters: u64, spans: u64) -> u32 {
    u32::try_from(letters.saturating_mul(2 + letters / 2048 + spans / 4).saturating_add(10)).unwrap_or(u32::MAX)
}

/// The vertices of the outline of `n`, a shape, no fewer than usvg makes; 0 for another element.
/// `across`: `largest` of its SVG, `letter`: `letter_most`.
pub(super) fn vertices(n: Node, across: f64, letter: f64) -> u32 {
    match n.tag_name().name() {
        "path" => outline(n.attribute("d").unwrap_or_default()),
        "polyline" | "polygon" => n.attribute("points").map_or(0, |p| (p.len() / 2 + 2) as u32),
        "line" => 2,
        "rect" | "circle" | "ellipse" => {
            let radius = ["r", "rx", "ry"].iter().filter_map(|r| length(n.attribute(*r)?, across, letter)).fold(0.0, f64::max);
            10 + 4 * arc(radius.min(f32::MAX.into()), 0.25)
        }
        _ => 0,
    }
}

/// The vertices of the outline `d`. An arc is as many curves as its radius asks, without a limit in
/// usvg: one of 1e50, in a file of 100 bytes, was millions of billions, and the program never came
/// back from it. One of more than `ARC_MOST` curves counts as without end. kurbo stretches the
/// radii of an arc too small to reach its end, and the next segment starts where the last curve of
/// an arc ends, not where the arc says: after a radius of 1e22 that was 5e8 away, and the arc after
/// it 400,000 curves, not 1,000. So the curves are kurbo's own, followed as svgtypes follows them.
fn outline(d: &str) -> u32 {
    use svgtypes::PathSegment as S;
    let (mut made, mut at, mut start) = (0u32, (0.0, 0.0), (0.0, 0.0));
    for segment in svgtypes::PathParser::from(d).map_while(Result::ok) {
        let from = if segment.is_abs() { (0.0, 0.0) } else { at };
        let mut to = match segment {
            S::MoveTo { x, y, .. } | S::LineTo { x, y, .. } | S::CurveTo { x, y, .. } | S::SmoothCurveTo { x, y, .. } | S::Quadratic { x, y, .. } | S::SmoothQuadratic { x, y, .. } | S::EllipticalArc { x, y, .. } => (from.0 + x, from.1 + y),
            S::HorizontalLineTo { x, .. } => (from.0 + x, at.1),
            S::VerticalLineTo { y, .. } => (at.0, from.1 + y),
            S::ClosePath { .. } => start,
        };
        // A new move is added after a closed outline.
        let mut curves = if matches!(segment, S::ClosePath { .. }) { 2 } else { 1 };
        if let S::EllipticalArc { rx, ry, x_axis_rotation, large_arc, sweep, .. } = segment {
            let svg = kurbo::SvgArc { from: at.into(), to: to.into(), radii: (rx, ry).into(), x_rotation: x_axis_rotation.to_radians(), large_arc, sweep };
            // `None`: a straight line to its end.
            if let Some(a) = kurbo::Arc::from_svg_arc(&svg) {
                if arc(a.radii.x.max(a.radii.y), a.sweep_angle.abs() / std::f64::consts::TAU) > ARC_MOST {
                    return u32::MAX;
                }
                // No curve at all (radii that are no numbers): svgtypes stays where it was.
                (curves, to) = (0, at);
                a.to_cubic_beziers(0.1, |_, _, end| (curves, to) = (curves + 1, (end.x, end.y)));
                #[cfg(test)]
                MOST_CURVES.set(MOST_CURVES.get().max(curves));
            }
        }
        if matches!(segment, S::MoveTo { .. }) {
            start = to;
        }
        made = made.saturating_add(curves);
        at = to;
    }
    made
}

/// The curves usvg (kurbo, to a tenth of a pixel) makes of a `part` of an ellipse of this radius.
fn arc(radius: f64, part: f64) -> u32 {
    ((11.163 * radius).powf(1.0 / 6.0).max(4.0) * part).ceil() as u32
}

/// The length `value` in pixels, no less than it is; `across`: `largest` of its SVG, `letter`:
/// `letter_most`.
fn length(value: &str, across: f64, letter: f64) -> Option<f64> {
    use svgtypes::LengthUnit as U;
    let length: svgtypes::Length = value.parse().ok()?;
    Some(match length.unit {
        U::None | U::Px => length.number,
        U::Percent => length.number / 100.0 * across,
        U::Em | U::Ex => length.number * letter,
        _ => length.number * 100.0,
    })
}

/// No less than the size of the letters anywhere in an SVG, which a length in `em` goes by. usvg
/// starts from 12; a size said in pixels or in units of its own is that; one said by the size around
/// it (`em`, `%`, `larger`…) multiplies it, once for each element it is said for, down the elements
/// one in the other. `sizes`: every `font-size` said, with whether a style sheet says it (for many
/// elements).
pub(super) fn letter_most<'a>(sizes: impl Iterator<Item = (&'a str, bool)>) -> f64 {
    use svgtypes::LengthUnit as U;
    let (mut most, mut times, mut by) = (12f64, 1f64, Vec::new());
    for (value, sheet) in sizes {
        let factor = match value.trim().parse::<svgtypes::Length>() {
            Ok(l) => match l.unit {
                U::Em => l.number,
                U::Ex => l.number / 2.0,
                U::Percent => l.number / 100.0,
                _ => {
                    most = most.max(length(value.trim(), 0.0, 0.0).unwrap_or(0.0));
                    continue;
                }
            },
            // A name: `xx-large` is 1.728 times the size around it.
            Err(_) => 1.728,
        };
        match sheet {
            true => times *= factor.max(1.0).powi(super::svg_limit::SVG_MAX_DEPTH as i32),
            false => by.push(factor.max(1.0)),
        }
    }
    by.sort_by(|a, b| b.total_cmp(a));
    (most * times * by.iter().take(super::svg_limit::SVG_MAX_DEPTH).product::<f64>()).min(f32::MAX.into())
}

/// No less than the widest drawing area of `doc`, which a length in `%` goes by. `letter`:
/// `letter_most`.
pub(super) fn largest(doc: &Document, letter: f64) -> f64 {
    let sizes = doc.descendants().flat_map(|n| n.attributes()).filter(|a| matches!(a.name(), "viewBox" | "width" | "height"));
    let (mut most, mut times) = (100f64, 1f64);
    for value in sizes.flat_map(|a| a.value().split([' ', ',', '\t', '\n', '\r'])) {
        match value.strip_suffix('%') {
            Some(p) => times *= (p.parse().unwrap_or(100.0) / 100f64).max(1.0),
            None => most = most.max(length(value, 0.0, letter).unwrap_or(0.0)),
        }
    }
    most * times
}

/// The texts of the style sheets of `doc`, those usvg takes; `None` if their rules would hold more
/// than `SHEET_VALUES`, counted from the text: the commas before each `{` by the colons after it.
pub(super) fn sheets(doc: &Document) -> Option<Vec<String>> {
    let css = |n: &Node| n.has_tag_name("style") && n.attribute("type").is_none_or(|t| t.is_empty() || t.eq_ignore_ascii_case("text/css"));
    let texts: Vec<String> = doc.descendants().filter(css).map(|n| n.children().filter(|c| c.is_text()).filter_map(|c| c.text()).collect()).collect();
    let many = |text: &str, c: char| text.matches(c).count();
    let values = |text: &String| {
        let pieces: Vec<&str> = text.split('{').collect();
        // A `{` in quotes or in a comment opens no rule: then as if every value were in every one.
        let plain = pieces.iter().all(|p| many(p, '"') % 2 == 0 && many(p, '\'') % 2 == 0 && p.matches("/*").count() == p.matches("*/").count());
        match plain {
            true => pieces.windows(2).map(|p| (many(p[0], ',') + 1).saturating_mul(many(p[1], ':'))).fold(0, usize::saturating_add),
            false => (many(text, ',') + many(text, '{')).saturating_mul(many(text, ':')),
        }
    };
    (texts.iter().map(values).fold(0, usize::saturating_add) <= SHEET_VALUES).then_some(texts)
}

/// Whether the elements of `doc`, nested as `nested` says (0: not an element) and each made
/// `times` times, can be compared with the selectors of `sheet` within `SHEET_WORK`. One such as
/// `a b c` looks, for each element, at every way to pick those around it: 20 names and
/// 120 groups one in the other are more than there is time for.
pub(super) fn matched_in_time(sheet: &simplecss::StyleSheet, nested: &[u32], times: f64) -> bool {
    let mut at = [0f64; super::svg_limit::SVG_MAX_DEPTH + 1];
    nested.iter().filter(|d| **d > 0).for_each(|d| at[*d as usize] += 1.0);
    let ways = |around: usize, names: usize| (0..names).map(|i| (around as f64 - i as f64).max(0.0) / (i + 1) as f64).product::<f64>();
    let mut known = std::collections::HashMap::<usize, f64>::new();
    let mut all = 0.0;
    for rule in &sheet.rules {
        let names = rule.selector.to_string().split(' ').filter(|s| !matches!(*s, ">" | "+")).count() - 1;
        all += *known.entry(names).or_insert_with(|| at.iter().enumerate().map(|(d, n)| n * (0..=names.min(d)).map(|k| ways(d.saturating_sub(1), k)).sum::<f64>()).sum());
    }
    all * times <= SHEET_WORK
}

/// The bytes the values of a rule are copied in for each element it holds for.
pub(super) fn copied(rule: &simplecss::Rule) -> u64 {
    let one = |d: &simplecss::Declaration| (d.value.len() as u64 + value(d.name, d.value)) * if d.name == "marker" { 3 } else { 1 } + if d.name == "font" { 13 * ATTRIBUTE } else { 0 };
    rule.declarations.iter().map(one).sum()
}

#[cfg(test)]
mod tests {
    use super::outline;

    /// Audit 0.80.0, E.20: the vertices counted for an outline are no fewer than the segments
    /// svgtypes makes of it for usvg (outlines made up here): arcs that are lines, arcs whose radii
    /// kurbo stretches, arcs that start where the curves of the one before end, not where it says.
    #[test]
    fn e20_outline_no_fewer_than_svgtypes_makes() {
        let within = [
            "M0 0a1 1.1e-5 0 1 1 1 1",
            "M0 0a1e300 1 0 1 1 1 1",
            "M0 0zzzz",
            "M0 0A5 5 0 1 1 3 3A5 5 0 0 0 9 9",
            "M0 0A1e12 1e12 0 1 1 1e12 1e12",
            "M0 0A2e13 2e13 0 1 1 2e13 2e13",
            "M0 0A1e12 1e12 0 0 1 1e12 1e12A1e12 1e-4 0 0 1 2e12 1e12A1e12 1e-4 0 0 1 3e12 1e12",
            "M0 0A1e13 1e13 0 0 1 1e13 1e13A1e13 2e-5 0 0 1 2e13 1e13A1e13 2e-5 0 0 1 3e13 1e13",
        ];
        for d in within {
            let made = svgtypes::SimplifyingPathParser::from(d).map_while(Result::ok).count() as u32;
            assert!((made..u32::MAX).contains(&outline(d)), "{d}: {} counted, {made} made", outline(d));
        }
        // A radius of nothing is a line to kurbo, not an arc.
        assert_eq!(outline("M0 0a1 1e-30 0 1 1 1 1"), 2);
        // Without end: not asked of svgtypes, which would not come back.
        for d in ["M0 0a1 1e-4 0 1 1 0 1e60", "M0 0A1e60 1e60 0 1 1 1e60 1e60", "M0 0A1e22 1e22 0 0 1 1e22 1e22A1e22 1e-4 0 0 1 2e22 1e22"] {
            assert_eq!(outline(d), u32::MAX, "{d}");
        }
    }
}
