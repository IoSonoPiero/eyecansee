//! Copies of an object in the editor (Ctrl + C and Ctrl + V on an object selected, Ctrl + D),
//! without the interface: the object kept for Ctrl + V, where a copy goes, its number, and
//! whether an image the clipboard gives is newer than the object kept. The object is never put on
//! the clipboard of the system: the app keeps it, also once the editor is closed.

use super::doc::{Doc, Obj, Pt, Shape};
use super::geom;
use crate::rotate::Crop;

/// How far a copy goes from the object, in points of the screen, lower and to the right.
pub const STEP: f32 = 16.0;

/// An object copied with Ctrl + C, for Ctrl + V, also in another image opened later.
#[derive(Clone, Debug)]
pub struct Held {
    /// The object as pasted last: the next copy goes a little further (in cascade).
    pub obj: Obj,
    /// The editor page (`edit_page::Window::asked`) it was copied or pasted in last.
    pub page: u64,
    /// EyeCanSee's window lost the keyboard since it was copied: another program may have copied.
    pub left: bool,
}

impl Held {
    pub fn new(o: &Obj, page: u64) -> Held {
        Held { obj: kept(o), page, left: false }
    }

    /// The copy Ctrl + V puts on a page of `doc`, the image turned by `angle`, `crop` the result,
    /// `step` pixels of the image for `STEP` points: on the page it was copied or pasted in last,
    /// a little further (`shifted`); on another, where it was (`placed`). It is kept as pasted,
    /// for the next one.
    pub fn paste(&mut self, page: u64, doc: &Doc, step: f32) -> Obj {
        let o = if page == self.page { shifted(&self.obj, step, doc.angle, doc.crop) } else { placed(&self.obj, doc.angle, doc.crop) };
        let o = numbered(o, doc);
        (self.obj, self.page) = (o.clone(), page);
        o
    }
}

/// `o` as kept for a copy: without the preview of its photo. A magnifier, filter or highlighter
/// pasted at the same place in another image showed the first photo's pixels (a preview is made
/// again only for another box).
pub fn kept(o: &Obj) -> Obj {
    let mut o = o.clone();
    if let Some(p) = o.shape.preview_mut() {
        *p = Default::default();
    }
    o
}

/// A copy of `o` on the same image: `step` pixels lower and to the right on the screen (the
/// image turned by `angle`); up and to the left where that leaves nothing of it in the result
/// (`crop`), in the middle of the result where that does too.
pub fn shifted(o: &Obj, step: f32, angle: f32, crop: Crop) -> Obj {
    let d = geom::turned(Pt::new(step, step), -angle);
    for k in [1.0, -1.0] {
        let c = geom::moved(o, Pt::new(d.x * k, d.y * k));
        if !geom::outside(&c, angle, crop) {
            return c;
        }
    }
    centred(o, angle, crop)
}

/// A copy of `o` on another image: at the same place, measured from the centre of the image,
/// when all of it is in the result; else in the middle of the result, at the same size (also when
/// it is larger than the result).
pub fn placed(o: &Obj, angle: f32, crop: Crop) -> Obj {
    if inside(o, angle, crop) { o.clone() } else { centred(o, angle, crop) }
}

/// All of `o` is in the result. A spotlight always is.
pub fn inside(o: &Obj, angle: f32, crop: Crop) -> bool {
    let Some((l, t, r, b)) = geom::reach(o, angle) else { return true };
    let (hw, hh) = (crop.w / 2.0, crop.h / 2.0);
    l >= crop.cx - hw && r <= crop.cx + hw && t >= crop.cy - hh && b <= crop.cy + hh
}

/// `o` moved so that the middle of what it reaches is the middle of the result.
fn centred(o: &Obj, angle: f32, crop: Crop) -> Obj {
    let Some((l, t, r, b)) = geom::reach(o, angle) else { return o.clone() };
    let on_screen = Pt::new(crop.cx - (l + r) / 2.0, crop.cy - (t + b) / 2.0);
    geom::moved(o, geom::turned(on_screen, -angle))
}

/// The copy `o` for `doc`: a step takes the number after the highest there.
pub fn numbered(mut o: Obj, doc: &Doc) -> Obj {
    if let Shape::Step { n, .. } = &mut o.shape {
        *n = doc.next_step();
    }
    o
}

/// Ctrl + V pastes the image the clipboard gave (`image`) rather than the object kept: one copied
/// after the object. The clipboard is read only by Ctrl + V, so when it was copied is not known:
/// it counts as newer once EyeCanSee's window lost the keyboard since the object was copied
/// (another program can copy only then). One EyeCanSee copied (`own`) is older: every copy of an
/// image in EyeCanSee lets go of the object kept. Text or nothing on the clipboard: the object.
pub fn clipboard_wins(held: &Held, image: bool, own: bool) -> bool {
    image && !own && held.left
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::doc::{Area, Preview, Style};

    fn rect(x: f32, y: f32, w: f32) -> Obj {
        Obj { shape: Shape::Rect(Area { centre: Pt::new(x, y), w, h: w, rot: 0.0 }), style: Style { width: 0.0, ..Style::default() } }
    }

    fn centre(o: &Obj) -> Pt {
        o.shape.area().unwrap().centre
    }

    /// 100 × 100, the result all of it.
    fn crop() -> Crop {
        Crop { cx: 0.0, cy: 0.0, w: 100.0, h: 100.0 }
    }

    /// A copy goes lower and to the right on the screen, also with the image turned: the object
    /// is under the free angle, so the step is turned back by it.
    #[test]
    fn a_copy_goes_lower_right_on_the_screen() {
        assert_eq!(centre(&shifted(&rect(0.0, 0.0, 10.0), 16.0, 0.0, crop())), Pt::new(16.0, 16.0));
        let c = centre(&shifted(&rect(0.0, 0.0, 10.0), 16.0, 90.0, crop()));
        // On the screen (turned by 90°) it is 16 lower and 16 to the right.
        let s = geom::turned(c, 90.0);
        assert!((s.x - 16.0).abs() < 1e-3 && (s.y - 16.0).abs() < 1e-3, "{s:?}");
    }

    /// Never all out of the result: at the bottom right corner it goes up and to the left; when
    /// both leave nothing of it, in the middle.
    #[test]
    fn a_copy_stays_in_the_result() {
        assert_eq!(centre(&shifted(&rect(50.0, 50.0, 10.0), 16.0, 0.0, crop())), Pt::new(34.0, 34.0));
        // A line 1 pixel long on a result of 4 × 4: 16 either way is out.
        let small = Crop { cx: 0.0, cy: 0.0, w: 4.0, h: 4.0 };
        let c = shifted(&rect(1.0, 1.0, 1.0), 16.0, 0.0, small);
        assert!(!geom::outside(&c, 0.0, small) && centre(&c) == Pt::new(0.0, 0.0), "{c:?}");
    }

    /// In another image: where it was when all of it is in the result; else in the middle, also
    /// when it is larger than the result (the same size).
    #[test]
    fn in_another_image_where_it_was_or_in_the_middle() {
        assert_eq!(centre(&placed(&rect(20.0, -10.0, 10.0), 0.0, crop())), Pt::new(20.0, -10.0));
        assert_eq!(centre(&placed(&rect(48.0, 0.0, 10.0), 0.0, crop())), Pt::new(0.0, 0.0));
        let big = placed(&rect(70.0, 70.0, 300.0), 0.0, crop());
        assert_eq!((centre(&big), big.shape.area().unwrap().w), (Pt::new(0.0, 0.0), 300.0));
        // The middle of the result, which a crop can move away from the centre of the image.
        let off = Crop { cx: 30.0, cy: 0.0, w: 20.0, h: 20.0 };
        assert_eq!(centre(&placed(&rect(0.0, 0.0, 10.0), 0.0, off)), Pt::new(30.0, 0.0));
    }

    /// A step copied takes the number after the highest of the image it goes in.
    #[test]
    fn a_step_takes_the_next_number() {
        let mut doc = Doc::new(100, 100, None);
        let step = geom::step(Pt::new(0.0, 0.0), 1, 0.0, Style { width: 10.0, ..Style::default() });
        doc.objects = vec![step.clone(), geom::step(Pt::new(5.0, 5.0), 4, 0.0, step.style)];
        assert!(matches!(numbered(step.clone(), &doc).shape, Shape::Step { n: 5, .. }));
        assert!(matches!(numbered(step, &Doc::new(9, 9, None)).shape, Shape::Step { n: 1, .. }));
    }

    /// Pasted again and again on the same page, in cascade; on another page first where it was,
    /// then in cascade there.
    #[test]
    fn pasted_in_cascade() {
        let doc = Doc::new(100, 100, None);
        let mut held = Held::new(&rect(0.0, 0.0, 10.0), 1);
        let xs: Vec<f32> = (0..3).map(|_| centre(&held.paste(1, &doc, 8.0)).x).collect();
        assert_eq!(xs, [8.0, 16.0, 24.0]);
        assert_eq!(centre(&held.paste(2, &doc, 8.0)).x, 24.0);
        assert_eq!(centre(&held.paste(2, &doc, 8.0)).x, 32.0);
    }

    /// The object kept has no preview of its photo: in another image at the same place it would
    /// show the first photo's pixels.
    #[test]
    fn kept_without_the_preview() {
        let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::new(2, 2));
        let area = Area { centre: Pt::new(0.0, 0.0), w: 2.0, h: 2.0, rot: 0.0 };
        let lens = Obj { shape: Shape::Lens { area, preview: Preview(Some((area, 2, pixels))) }, style: Style::default() };
        assert!(matches!(Held::new(&lens, 1).obj.shape, Shape::Lens { preview: Preview(None), .. }));
    }

    /// The image of the clipboard wins only once the window lost the keyboard since the object
    /// was copied; never one EyeCanSee copied, never text or nothing.
    #[test]
    fn the_newer_copy_wins() {
        let mut held = Held::new(&rect(0.0, 0.0, 10.0), 1);
        assert!(!clipboard_wins(&held, true, false), "the window never left");
        held.left = true;
        assert!(clipboard_wins(&held, true, false));
        assert!(!clipboard_wins(&held, false, false), "text or nothing");
        assert!(!clipboard_wins(&held, true, true), "EyeCanSee's own, older");
    }
}
