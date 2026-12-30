//! Texts of 3D models (VRML and X3D `Text`): the letters' outlines, laid out by usvg with the
//! system's fonts, flattened and filled with triangles (earcutr), flat in the XY plane with the
//! baseline of the first line on y = 0, as VRML places them.

use resvg::tiny_skia::{PathSegment, Point, Transform};
use resvg::usvg;
use std::collections::HashSet;

/// Size the text is laid out at, then scaled to the model's size: enough for smooth curves.
const LAYOUT: f32 = 100.0;
/// How many outlines before and after one are looked at for the letter it is a hole of.
const NEAR: usize = 256;
/// What laying out a letter and filling it is worth among the bytes a model may have gone over
/// (`Builder::work`): some 300,000 letters for an X3D, seconds of work.
const LETTER_WORK: usize = 1 << 16;
/// In a line longer than this each letter takes longer to lay out, the more the longer it is.
const LONG_LINE: usize = 4096;
/// What looking for a letter in every font installed is worth: 2 ms with 300 fonts, each opened,
/// where a letter "a" takes 5 µs to lay out (audit 30/12, E.24).
const SCRIPT_WORK: usize = 64 * LETTER_WORK;
/// Points along each curve of a letter.
const CURVE_STEPS: usize = 6;

/// What `mesh` of `lines` is worth, for `Builder::work` (audit 30/12, C30.2).
pub(crate) fn work(lines: &[String]) -> usize {
    // A line costs as a letter even when empty: its own element for the layout.
    let line = |n: usize| (n + 1).saturating_mul(LETTER_WORK).saturating_mul(1 + n / LONG_LINE);
    let looked_for = |l: &String| l.chars().filter_map(script).collect::<HashSet<u32>>().len() * SCRIPT_WORK;
    lines.iter().map(|l| line(l.chars().count()).saturating_add(looked_for(l))).fold(0, usize::saturating_add)
}

/// Roughly the script of a letter that the font of the text may not have, as a number: the letters
/// of one are found in the same font. `None` for those of Latin 1, which every font has.
fn script(c: char) -> Option<u32> {
    match c {
        '\0'..='\x7f' | '\u{a0}'..='\u{ff}' => None,
        // Ideograms, kana and Hangul come together in one line.
        '\u{2e80}'..='\u{d7ff}' | '\u{20000}'..='\u{3ffff}' => Some(0),
        _ => Some(c as u32 >> 7),
    }
}

/// The triangles of `lines` (positions, triangles), `size` high, lines `spacing` × `size` apart,
/// aligned by `justify` (BEGIN, MIDDLE, END).
pub(crate) fn mesh(lines: &[String], size: f32, spacing: f32, justify: &str) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let anchor = match justify {
        "MIDDLE" => "middle",
        "END" => "end",
        _ => "start",
    };
    let mut svg = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">"#);
    for (i, line) in lines.iter().enumerate() {
        let text = line.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        svg.push_str(&format!(r#"<text x="0" y="{}" font-size="{LAYOUT}" font-family="sans-serif" text-anchor="{anchor}">{text}</text>"#, i as f32 * spacing * LAYOUT));
    }
    svg.push_str("</svg>");
    let Ok(tree) = usvg::Tree::from_str(&svg, &crate::decode::usvg_options()) else { return Default::default() };
    let mut rings: Vec<Vec<[f32; 2]>> = Vec::new();
    outlines(tree.root(), &mut rings);
    // SVG has y down: turned up, and brought to `size`.
    let k = size / LAYOUT;
    let rings: Vec<Vec<[f32; 2]>> = rings.into_iter().map(|r| r.into_iter().map(|[x, y]| [x * k, -y * k]).collect()).collect();
    fill(&rings)
}

fn outlines(g: &usvg::Group, rings: &mut Vec<Vec<[f32; 2]>>) {
    for node in g.children() {
        match node {
            usvg::Node::Group(g) => outlines(g, rings),
            usvg::Node::Text(t) => outlines(t.flattened(), rings),
            usvg::Node::Path(p) => path_rings(p.data(), p.abs_transform(), rings),
            usvg::Node::Image(_) => {}
        }
    }
}

/// The closed outlines of a path, its curves as short lines.
fn path_rings(path: &resvg::tiny_skia::Path, t: Transform, rings: &mut Vec<Vec<[f32; 2]>>) {
    let mut ring: Vec<[f32; 2]> = Vec::new();
    let mut at = Point::zero();
    let push = |ring: &mut Vec<[f32; 2]>, mut p: Point| {
        t.map_point(&mut p);
        ring.push([p.x, p.y]);
    };
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                if ring.len() >= 3 {
                    rings.push(std::mem::take(&mut ring));
                }
                ring.clear();
                push(&mut ring, p);
                at = p;
            }
            PathSegment::LineTo(p) => {
                push(&mut ring, p);
                at = p;
            }
            PathSegment::QuadTo(c, p) => {
                for i in 1..=CURVE_STEPS {
                    let s = i as f32 / CURVE_STEPS as f32;
                    let q = |a: f32, b: f32, e: f32| (1.0 - s) * (1.0 - s) * a + 2.0 * (1.0 - s) * s * b + s * s * e;
                    push(&mut ring, Point::from_xy(q(at.x, c.x, p.x), q(at.y, c.y, p.y)));
                }
                at = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                for i in 1..=CURVE_STEPS {
                    let s = i as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - s;
                    let q = |a: f32, b: f32, c: f32, e: f32| u * u * u * a + 3.0 * u * u * s * b + 3.0 * u * s * s * c + s * s * s * e;
                    push(&mut ring, Point::from_xy(q(at.x, c1.x, c2.x, p.x), q(at.y, c1.y, c2.y, p.y)));
                }
                at = p;
            }
            PathSegment::Close => {
                if ring.len() >= 3 {
                    rings.push(std::mem::take(&mut ring));
                }
            }
        }
    }
    if ring.len() >= 3 {
        rings.push(ring);
    }
}

fn area(r: &[[f32; 2]]) -> f32 {
    (0..r.len()).map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1]).sum::<f32>() / 2.0
}

fn inside(p: [f32; 2], r: &[[f32; 2]]) -> bool {
    #[cfg(test)]
    tests::COMPARED.set(tests::COMPARED.get() + 1);
    let mut odd = false;
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            odd = !odd;
        }
    }
    odd
}

/// Outlines inside an even number of others are letters, the others their holes (the inside of
/// an "o"): each hole goes with the smallest letter around it, then each letter is triangulated.
/// Each is looked for among the `NEAR` ones before and after it, as the outlines of a letter come
/// together: among all of them, a long text took minutes (audit 30/12, C30.2).
fn fill(rings: &[Vec<[f32; 2]>]) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let bounds = |r: &Vec<[f32; 2]>| r.iter().fold([[f32::MAX; 2], [f32::MIN; 2]], |[lo, hi], p| [[lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]]);
    let boxes: Vec<[[f32; 2]; 2]> = rings.iter().map(bounds).collect();
    let within = |p: [f32; 2], [lo, hi]: [[f32; 2]; 2]| (0..2).all(|k| lo[k] <= p[k] && p[k] <= hi[k]);
    let near = |i: usize| i.saturating_sub(NEAR)..(i + NEAR + 1).min(rings.len());
    let around = |i: usize| near(i).filter(|&j| j != i && within(rings[i][0], boxes[j]) && inside(rings[i][0], &rings[j])).collect::<Vec<_>>();
    let depth: Vec<Vec<usize>> = (0..rings.len()).map(around).collect();
    let areas: Vec<f32> = rings.iter().map(|r| area(r).abs()).collect();
    let mut holes = vec![Vec::new(); rings.len()];
    for h in (0..rings.len()).filter(|&h| depth[h].len() % 2 == 1) {
        if let Some(&letter) = depth[h].iter().filter(|&&o| depth[o].len().is_multiple_of(2)).min_by(|&&a, &&b| areas[a].total_cmp(&areas[b])) {
            holes[letter].push(h);
        }
    }
    let (mut pos, mut tris) = (Vec::new(), Vec::new());
    for outer in (0..rings.len()).filter(|&i| depth[i].len().is_multiple_of(2)) {
        let mut flat: Vec<f32> = rings[outer].iter().flatten().copied().collect();
        let mut starts = Vec::new();
        for &h in &holes[outer] {
            starts.push(flat.len() / 2);
            flat.extend(rings[h].iter().flatten());
        }
        let Ok(idx) = earcutr::earcut(&flat, &starts, 2) else { continue };
        let base = pos.len() as u32;
        pos.extend(flat.as_chunks::<2>().0.iter().map(|p| [p[0], p[1], 0.0]));
        tris.extend(idx.as_chunks::<3>().0.iter().map(|t| t.map(|v| base + v as u32)));
    }
    (pos, tris)
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// The outlines gone over by `inside` on this thread.
        pub(super) static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Audit 30/12, C30.2: each letter was compared with every other of its text, and one of 100,000
    /// letters kept a processor busy for some twenty minutes. 3000 made-up letters, squares with a
    /// square hole: the work grows as the letters do, and each keeps its hole.
    #[test]
    fn a_long_text_is_not_compared_letter_by_letter() {
        let square = |x: f32, a: f32, b: f32| vec![[x + a, a], [x + b, a], [x + b, b], [x + a, b]];
        let rings: Vec<_> = (0..3000).flat_map(|i| [square(i as f32 * 5.0, 0.0, 4.0), square(i as f32 * 5.0, 1.0, 3.0)]).collect();
        COMPARED.set(0);
        let (_, tris) = fill(&rings);
        assert_eq!(tris.len(), 3000 * 8);
        assert!(COMPARED.get() <= rings.len() * 2 * NEAR, "{} outlines compared", COMPARED.get());
    }

    /// The outlines of a letter need not come one after the other: its hole is found also when
    /// others (the accents, the parts of an ideogram) come between them.
    #[test]
    fn a_hole_after_other_outlines() {
        let square = |x: f32, a: f32, b: f32| vec![[x + a, a], [x + b, a], [x + b, b], [x + a, b]];
        let mut rings = vec![square(0.0, 0.0, 4.0)];
        rings.extend((1..=20).map(|i| square(i as f32 * 5.0, 0.0, 4.0)));
        rings.push(square(0.0, 1.0, 3.0));
        assert_eq!(fill(&rings).1.len(), 8 + 20 * 2);
    }

    /// Audit 30/12, E.24: a letter that the font of the text does not have is looked for in all those
    /// installed, once for each line and each script: 2 ms, as hundreds of letters. A long line of
    /// ideograms asks once, and the letters every font has never do.
    #[test]
    fn letters_looked_for_in_every_font_cost_more() {
        let w = |s: &str| work(&[s.to_string()]);
        assert!(w("\u{378}") >= 30 * w("a"), "a letter no font has: {} and {}", w("\u{378}"), w("a"));
        assert!(w("\u{905}\u{e01}\u{10d0}") > 2 * w("\u{905}"), "three scripts as one");
        assert!(w(&"\u{4e2d}\u{6587}".repeat(50)) < 2 * w(&"a".repeat(100)), "ideograms looked for one by one");
        assert_eq!(w("\u{e9}"), w("a"));
    }

    #[test]
    fn letters_with_their_holes() {
        // A square with a square hole: 8 triangles, none inside the hole.
        let outer = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        let hole = vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]];
        let (pos, tris) = fill(&[outer, hole]);
        assert_eq!(tris.len(), 8);
        let covered: f32 = tris.iter().map(|t| area(&t.map(|v| [pos[v as usize][0], pos[v as usize][1]])).abs()).sum();
        assert!((covered - 12.0).abs() < 1e-4);
    }

    #[test]
    #[ignore = "needs the system's fonts"]
    fn text_live() {
        // With the system's fonts: "Hello" one unit high, on the baseline.
        let (pos, tris) = mesh(&["Hello".into()], 1.0, 1.0, "BEGIN");
        println!("{} triangles", tris.len());
        assert!(tris.len() > 50 && pos.iter().all(|p| p[1] > -0.4 && p[1] < 1.2));
    }
}
