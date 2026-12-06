//! The objects of the editor split for the screen (R1, #369): each pasted piece a picture of its
//! own on the graphics card, moved, turned and resized there; the other objects drawn by the
//! processor (`render`) in layers under, between and over the pieces, in the order of the
//! document. The saved file and the copy are drawn as before, all by `render` (`save`). An object
//! brought to the front or sent to the back is moved in that order (moved from `edit::patch` on
//! 2026-12-06).

use super::doc::{Area, Doc, Obj, Pt, Shape};
use super::geom::turned;

/// One layer of the screen, from the bottom up.
#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    /// Objects drawn by the processor (their places in the document).
    Drawn(Vec<usize>),
    /// The pasted piece at this place, drawn by the graphics card.
    Piece(usize),
}

/// Most layers drawn by the processor: each is a texture as large as the screen, drawn again
/// with every change of the view. Beyond, the document is drawn as before, all of it by the
/// processor, its pieces with it.
pub const MOST_DRAWN: usize = 4;

/// The layers of `objects`. The filters, highlighters and spotlights go at the bottom, as
/// `render` draws them before the rest; the other objects in their order, a new layer after
/// each piece; no empty layer. One layer with all of them when there is no piece, or when
/// there would be more than `MOST_DRAWN` drawn.
pub fn split(objects: &[Obj]) -> Vec<Layer> {
    let mut out = Vec::new();
    let mut run: Vec<usize> = objects.iter().enumerate().filter(|(_, o)| o.shape.is_layer()).map(|(i, _)| i).collect();
    for (i, o) in objects.iter().enumerate().filter(|(_, o)| !o.shape.is_layer()) {
        if matches!(o.shape, Shape::Patch { .. }) {
            if !run.is_empty() {
                out.push(Layer::Drawn(std::mem::take(&mut run)));
            }
            out.push(Layer::Piece(i));
        } else {
            run.push(i);
        }
    }
    if !run.is_empty() {
        out.push(Layer::Drawn(run));
    }
    if out.iter().filter(|l| matches!(l, Layer::Drawn(_))).count() > MOST_DRAWN {
        return vec![Layer::Drawn((0..objects.len()).collect())];
    }
    out
}

/// The document with only the objects at `places`, for `render`.
pub fn part(doc: &Doc, places: &[usize]) -> Doc {
    Doc { turn: doc.turn, angle: doc.angle, crop: doc.crop, fill: doc.fill, objects: places.iter().map(|&i| doc.objects[i].clone()).collect(), scale: doc.scale }
}

/// Whether `drawn` (made by `part`) is still `doc` with only the objects at `places`: compared
/// without a copy (audit 5.13).
pub fn same(drawn: &Doc, doc: &Doc, places: &[usize]) -> bool {
    (drawn.turn, drawn.angle, drawn.crop, drawn.fill, drawn.scale) == (doc.turn, doc.angle, doc.crop, doc.fill, doc.scale)
        && drawn.objects.len() == places.len()
        && drawn.objects.iter().zip(places).all(|(o, &i)| doc.objects.get(i) == Some(o))
}

/// Object `i` drawn over all the others: its new place.
pub fn to_front(objects: &mut Vec<Obj>, i: usize) -> usize {
    let o = objects.remove(i);
    objects.push(o);
    objects.len() - 1
}

/// Object `i` drawn under all the others: its new place.
pub fn to_back(objects: &mut Vec<Obj>, i: usize) -> usize {
    let o = objects.remove(i);
    objects.insert(0, o);
    0
}

/// Whether `o` can be brought to the front or sent to the back (#421): every object but the
/// filters, the highlighters and the spotlights, drawn under the others wherever they are
/// (`render`), so that the buttons would seem to do nothing.
pub fn restackable(o: &Obj) -> bool {
    !o.shape.is_layer()
}

/// Object `i` brought to the front (`front`) or sent to the back: its new place; `None` when
/// there is no object `i` or it cannot be (`restackable`).
pub fn restack(objects: &mut Vec<Obj>, i: usize, front: bool) -> Option<usize> {
    objects.get(i).filter(|o| restackable(o))?;
    Some(if front { to_front(objects, i) } else { to_back(objects, i) })
}

/// The four corners of a piece in its box `a` (points of the document, before the free angle)
/// with the place of its pixels there (0 to 1): top left, top right, bottom right, bottom left
/// of the picture, as `render` draws it (`patch_rect`), mirrored left to right when `mirrored`.
pub fn corners(a: &Area, mirrored: bool) -> [(Pt, [f32; 2]); 4] {
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| {
        let p = turned(Pt::new((u - 0.5) * a.w, (v - 0.5) * a.h), a.rot);
        (Pt::new(a.centre.x + p.x, a.centre.y + p.y), [if mirrored { 1.0 - u } else { u }, v])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::doc::{Pixels, Style};
    use crate::edit::render::{self, View};

    fn obj(shape: Shape) -> Obj {
        Obj { shape, style: Style::default() }
    }

    fn at(x: f32, y: f32, w: f32, h: f32, rot: f32) -> Area {
        Area { centre: Pt::new(x, y), w, h, rot }
    }

    fn piece(w: u32, h: u32) -> Shape {
        Shape::Patch { area: at(0.0, 0.0, w as f32, h as f32, 0.0), pixels: Pixels::new(image::RgbaImage::new(w, h)), mirrored: false }
    }

    /// A filter and a spotlight at the bottom wherever they are; a cover, a text and two pieces
    /// in their order; nothing empty between two pieces in a row.
    #[test]
    fn the_layers_keep_the_order_of_the_document() {
        let text = Shape::Text { at: Pt::new(0.0, 0.0), text: "a".into(), size: 10.0, rot: 0.0, font: None, path: None };
        let filter = Shape::Filter { area: at(0.0, 0.0, 9.0, 9.0, 0.0), filter: crate::edit::filter::Filter::Gray, amount: 1.0, preview: Default::default() };
        let objects = vec![obj(Shape::Cover(at(0.0, 0.0, 5.0, 5.0, 0.0))), obj(piece(4, 3)), obj(text), obj(filter), obj(piece(2, 2)), obj(piece(3, 3)), obj(Shape::Spotlight(at(1.0, 1.0, 4.0, 4.0, 0.0)))];
        assert_eq!(split(&objects), [Layer::Drawn(vec![3, 6, 0]), Layer::Piece(1), Layer::Drawn(vec![2]), Layer::Piece(4), Layer::Piece(5)]);
        assert_eq!(split(&[obj(piece(4, 3))]), [Layer::Piece(0)]);
        assert_eq!(split(&objects[..1]), [Layer::Drawn(vec![0])]);
        assert!(split(&[]).is_empty());
    }

    /// More layers drawn than `MOST_DRAWN`: all of the document drawn as one, as before.
    #[test]
    fn too_many_layers_are_drawn_as_one() {
        let cover = || obj(Shape::Cover(at(0.0, 0.0, 5.0, 5.0, 0.0)));
        let objects: Vec<Obj> = (0..=MOST_DRAWN).flat_map(|_| [cover(), obj(piece(2, 2))]).collect();
        assert_eq!(split(&objects), [Layer::Drawn((0..objects.len()).collect())]);
        let fewer = &objects[..2 * MOST_DRAWN];
        assert_eq!(split(fewer).len(), 2 * MOST_DRAWN);
    }

    /// A part is the document with only its objects, and stays the same until one of them, or
    /// the document's angle, changes.
    #[test]
    fn a_part_is_the_same_until_its_objects_change() {
        let mut doc = Doc { objects: vec![obj(Shape::Cover(at(0.0, 0.0, 5.0, 5.0, 0.0))), obj(piece(4, 3)), obj(Shape::Rect(at(2.0, 2.0, 3.0, 3.0, 0.0)))], ..Doc::new(40, 30, None) };
        let drawn = part(&doc, &[0, 2]);
        assert_eq!(drawn.objects, [doc.objects[0].clone(), doc.objects[2].clone()]);
        assert!(same(&drawn, &doc, &[0, 2]));
        // The piece moved: the part stays.
        if let Shape::Patch { area, .. } = &mut doc.objects[1].shape {
            area.centre.x += 5.0;
        }
        assert!(same(&drawn, &doc, &[0, 2]));
        assert!(!same(&drawn, &doc, &[0, 1]));
        doc.angle = 3.0;
        assert!(!same(&drawn, &doc, &[0, 2]));
    }

    /// Front and back: the order of the others is kept.
    #[test]
    fn order() {
        let o = |x: f32| obj(Shape::Rect(Area { centre: Pt::new(x, 0.0), w: 1.0, h: 1.0, rot: 0.0 }));
        let xs = |v: &[Obj]| v.iter().map(|o| o.shape.area().unwrap().centre.x).collect::<Vec<_>>();
        let mut v = vec![o(0.0), o(1.0), o(2.0), o(3.0)];
        assert_eq!(to_front(&mut v, 1), 3);
        assert_eq!(xs(&v), [0.0, 2.0, 3.0, 1.0]);
        assert_eq!(to_back(&mut v, 2), 0);
        assert_eq!(xs(&v), [3.0, 0.0, 2.0, 1.0]);
    }

    /// One object of every shape, `true` beside those that can be brought to the front or sent
    /// to the back: a shape added to the editor has to be decided here.
    fn every_shape() -> Vec<(Obj, bool)> {
        let a = at(10.0, 10.0, 4.0, 4.0, 0.0);
        let p = Pt::new(1.0, 2.0);
        let shapes = [
            Shape::Line(p, Pt::new(5.0, 5.0), None),
            Shape::Arrow(p, Pt::new(5.0, 5.0), None),
            Shape::Rect(a),
            Shape::Pen(vec![p, Pt::new(3.0, 3.0)]),
            Shape::Step { area: a, n: 1 },
            Shape::Bubble { area: a, tail: p, text: "a".into(), font: None },
            Shape::Lens { area: a, preview: Default::default() },
            Shape::Spotlight(a),
            Shape::Stamp(a),
            Shape::Ellipse(a),
            Shape::Highlight { area: a, preview: Default::default() },
            Shape::Text { at: p, text: "a".into(), size: 10.0, rot: 0.0, font: None, path: None },
            Shape::Cover(a),
            piece(2, 2),
            Shape::Filter { area: a, filter: crate::edit::filter::Filter::Gray, amount: 1.0, preview: Default::default() },
        ];
        shapes
            .into_iter()
            .map(|s| {
                let movable = match s {
                    Shape::Line(..) | Shape::Arrow(..) | Shape::Rect(_) | Shape::Pen(_) | Shape::Step { .. } | Shape::Bubble { .. } | Shape::Lens { .. } | Shape::Stamp(_) | Shape::Ellipse(_) | Shape::Text { .. } | Shape::Cover(_) | Shape::Patch { .. } => true,
                    Shape::Spotlight(_) | Shape::Highlight { .. } | Shape::Filter { .. } => false,
                };
                (obj(s), movable)
            })
            .collect()
    }

    /// Every object but the filters, highlighters and spotlights to the front and to the back,
    /// wherever it is (#421: only the pasted pieces could be); the others keep their order, and
    /// one already there is not moved.
    #[test]
    fn every_object_to_the_front_and_to_the_back() {
        let all = every_shape();
        let objects: Vec<Obj> = all.iter().map(|(o, _)| o.clone()).collect();
        for (i, (o, movable)) in all.iter().enumerate() {
            assert_eq!(restackable(o), *movable, "{:?}", o.shape);
            for front in [true, false] {
                let mut v = objects.clone();
                let got = restack(&mut v, i, front);
                if !movable {
                    assert_eq!((got, &v), (None, &objects), "{:?}", o.shape);
                    continue;
                }
                let place = if front { objects.len() - 1 } else { 0 };
                assert_eq!(got, Some(place), "{:?}", o.shape);
                assert_eq!(v[place], *o);
                let mut others = objects.clone();
                others.remove(i);
                v.remove(place);
                assert_eq!(v, others, "{:?}, front {front}", o.shape);
            }
        }
        let mut v = objects.clone();
        assert_eq!(restack(&mut v, objects.len(), true), None);
        assert_eq!(restack(&mut v, 0, false), Some(0));
        assert_eq!(v, objects);
    }

    /// Each move is one step of Undo, which puts the object back at its place; a move that
    /// changes nothing is no step.
    #[test]
    fn undo_puts_the_order_back() {
        use crate::edit::history::History;
        let all = every_shape();
        let doc = Doc { objects: all.iter().map(|(o, _)| o.clone()).collect(), ..Doc::new(40, 30, None) };
        for i in all.iter().enumerate().filter(|(_, (_, m))| *m).map(|(i, _)| i) {
            // The first one is at the back already (below).
            for front in [true, false].into_iter().filter(|&f| f || i > 0) {
                let mut h = History::new(doc.clone());
                h.apply(|d| assert!(restack(&mut d.objects, i, front).is_some(), "{i}"));
                assert_ne!(h.doc(), &doc, "{i}, front {front}");
                assert!(h.can_undo());
                h.undo();
                assert_eq!(h.doc(), &doc);
            }
        }
        // The first object sent to the back, and brought to the front once there: no step.
        let mut h = History::new(doc.clone());
        h.apply(|d| assert_eq!(restack(&mut d.objects, 0, false), Some(0)));
        assert!(!h.can_undo());
        let mut ahead = doc.clone();
        let last = restack(&mut ahead.objects, 0, true).unwrap();
        let mut h = History::new(ahead);
        h.apply(|d| assert_eq!(restack(&mut d.objects, last, true), Some(last)));
        assert!(!h.can_undo());
    }

    /// The corners given to the graphics card are those of the piece drawn by the processor:
    /// a piece of four colours, one in each quarter, turned, mirrored, on a turned photo; near
    /// each corner the processor drew the colour of the quarter of the picture that corner holds.
    #[test]
    fn the_corners_are_where_the_processor_draws_the_piece() {
        const COLOURS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
        let quarter = |u: f32, v: f32| COLOURS[usize::from(u >= 0.5) + 2 * usize::from(v >= 0.5)];
        let pixels = Pixels::new(image::RgbaImage::from_fn(40, 20, |x, y| {
            let [r, g, b] = quarter(x as f32 / 40.0, y as f32 / 20.0);
            image::Rgba([r, g, b, 255])
        }));
        for mirrored in [false, true] {
            let area = at(-10.0, 8.0, 80.0, 40.0, 30.0);
            let doc = Doc { angle: 20.0, objects: vec![obj(Shape::Patch { area, pixels: pixels.clone(), mirrored })], ..Doc::new(200, 160, None) };
            let drawn = render::render(&doc, (200, 160), &View { x: 0.0, y: 0.0, w: 200, h: 160, scale: 1.0 }, &render::tests::options()).unwrap();
            let (left, top) = crate::rotate::corner(200.0, 160.0, doc.crop);
            for (p, [u, v]) in corners(&area, mirrored) {
                // A fifth of the way to the middle, in the pixels of the result.
                let near = Pt::new(p.x + (area.centre.x - p.x) * 0.2, p.y + (area.centre.y - p.y) * 0.2);
                let q = turned(near, doc.angle);
                let px = drawn.pixel((q.x - left) as u32, (q.y - top) as u32).unwrap().demultiply();
                let want = quarter(u.min(0.99), v.min(0.99));
                assert_eq!([px.red(), px.green(), px.blue(), px.alpha()], [want[0], want[1], want[2], 255], "mirrored {mirrored}, the corner at {u}, {v}");
            }
        }
    }
}
