//! A page opened by PDFium's own functions (engine 1.7, for `letters` and `ocr`): its turn and its
//! box, its characters, and how much of it its images cover. Places are in the page's own space, as
//! the file writes them: points (or what its /UserUnit says), y upwards, not turned.

use std::ffi::{c_int, c_ulong, c_void};

use crate::rewrite::Raw;
use crate::text::MAX_CHARS;

/// The deepest forms (pages drawn in pages) looked into for images, and the most things looked at.
const MAX_DEPTH: usize = 8;
const MAX_OBJECTS: usize = 100_000;
/// `FPDF_PAGEOBJ_IMAGE`, `FPDF_PAGEOBJ_FORM`, `FPDF_TEXTRENDERMODE_INVISIBLE`.
const IMAGE: c_int = 3;
const FORM: c_int = 5;
const INVISIBLE: i64 = 3;

/// Left, bottom, right, top.
pub type Bounds = [f64; 4];

/// A character that is in the file: no space, nor one PDFium puts.
pub struct Mark {
    /// U+FFFD when the file does not say which it is.
    pub char: char,
    /// Drawn invisible.
    pub hidden: bool,
    /// The box of its line's height and its own width; empty when PDFium has none.
    pub bounds: Bounds,
}

pub struct Sheet<'a> {
    raw: &'a Raw<'a>,
    /// PDFium's `FPDF_PAGE`, never null.
    page: *mut c_void,
}

impl Drop for Sheet<'_> {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, closed only here, before the document, which `'a` outlives.
        unsafe { self.raw.b.FPDF_ClosePage(self.page.cast()) };
    }
}

impl<'a> Sheet<'a> {
    pub fn open(raw: &'a Raw<'a>, page: u32) -> Option<Self> {
        let index = c_int::try_from(page).ok()?;
        // SAFETY: the document is open.
        let page = unsafe { raw.b.FPDF_LoadPage(raw.handle.cast(), index) };
        (!page.is_null()).then(|| Sheet { raw, page: page.cast() })
    }

    /// The quarters clockwise it is turned (its /Rotate), from 0 to 3.
    pub fn rotation(&self) -> u8 {
        // SAFETY: the page is open.
        unsafe { self.raw.b.FPDFPage_GetRotation(self.page.cast()) }.rem_euclid(4) as u8
    }

    /// What of the page PDFium draws: its /CropBox within its /MediaBox. `None` when it is empty.
    pub fn bounds(&self) -> Option<Bounds> {
        // PDFium's `FS_RECTF`: left, top, right, bottom.
        let mut r = [0f32; 4];
        // SAFETY: the page is open, `r` has the room of an `FS_RECTF` and lives until the call returns.
        let there = unsafe { self.raw.b.FPDF_GetPageBoundingBox(self.page.cast(), (&raw mut r).cast()) };
        let [left, top, right, bottom] = r.map(f64::from);
        (there != 0 && r.iter().all(|v| v.is_finite()) && left < right && bottom < top).then_some([left, bottom, right, top])
    }

    /// Gives `take` every `Mark` of the page, until it says `false`; at most `MAX_CHARS` characters
    /// are looked at.
    pub fn marks(&self, mut take: impl FnMut(Mark) -> bool) {
        let b = self.raw.b;
        // SAFETY: the page is open; a text not read (null) is not used; each character is one it has;
        // `r` has the room of an `FS_RECTF`; the text is closed before the page.
        unsafe {
            let text = b.FPDFText_LoadPage(self.page.cast());
            if text.is_null() {
                return;
            }
            for i in 0..b.FPDFText_CountChars(text).min(MAX_CHARS as c_int) {
                let char = char::from_u32(b.FPDFText_GetUnicode(text, i)).filter(|c| *c != '\0').unwrap_or('\u{fffd}');
                if char.is_whitespace() || b.FPDFText_IsGenerated(text, i) == 1 {
                    continue;
                }
                let object = b.FPDFText_GetTextObject(text, i);
                let hidden = !object.is_null() && i64::from(b.FPDFTextObj_GetTextRenderMode(object)) == INVISIBLE;
                let mut r = [0f32; 4];
                let boxed = b.FPDFText_GetLooseCharBox(text, i, (&raw mut r).cast()) != 0;
                let [left, top, right, bottom] = if boxed { r.map(f64::from) } else { [0.0; 4] };
                if !take(Mark { char, hidden, bounds: [left, bottom, right, top] }) {
                    break;
                }
            }
            b.FPDFText_ClosePage(text);
        }
    }

    /// How much of the page its images cover, from 0 to 100: their areas added together.
    pub fn images(&self) -> u8 {
        let Some(page) = self.bounds() else { return 0 };
        let whole = (page[2] - page[0]) * (page[3] - page[1]);
        // SAFETY: the page is open.
        let n = unsafe { self.raw.b.FPDFPage_CountObjects(self.page.cast()) };
        let mut left = MAX_OBJECTS;
        let mut covered = 0.0;
        for i in 0..n {
            // SAFETY: the page is open, the object one it has (null, not used).
            let object = unsafe { self.raw.b.FPDFPage_GetObject(self.page.cast(), i) };
            covered += self.covered(object.cast(), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &page, MAX_DEPTH, &mut left);
            if left == 0 || covered >= whole {
                break;
            }
        }
        (covered / whole * 100.0).clamp(0.0, 100.0) as u8
    }

    /// The area of `page` that `object`, drawn through `matrix`, covers with images; `left`: how many
    /// more things may be looked at.
    fn covered(&self, object: *mut c_void, matrix: [f64; 6], page: &Bounds, depth: usize, left: &mut usize) -> f64 {
        if object.is_null() || depth == 0 || *left == 0 {
            return 0.0;
        }
        *left -= 1;
        let b = self.raw.b;
        // SAFETY: the object is one of the open page, here and below.
        match unsafe { b.FPDFPageObj_GetType(object.cast()) } {
            IMAGE => {
                let [mut l, mut b0, mut r, mut t] = [0f32; 4];
                // SAFETY: the four numbers live until the call returns.
                if unsafe { b.FPDFPageObj_GetBounds(object.cast(), &raw mut l, &raw mut b0, &raw mut r, &raw mut t) } == 0 {
                    return 0.0;
                }
                common(&through(&matrix, &[l, b0, r, t].map(f64::from)), page)
            }
            FORM => {
                let mut own = [0f32; 6];
                // SAFETY: `own` has the room of an `FS_MATRIX` and lives until the call returns.
                if unsafe { b.FPDFPageObj_GetMatrix(object.cast(), (&raw mut own).cast()) } == 0 {
                    return 0.0;
                }
                let matrix = product(&own.map(f64::from), &matrix);
                // SAFETY: as above; each object is one the form has (null, not used).
                let inner = |i| unsafe { b.FPDFFormObj_GetObject(object.cast(), i) };
                // SAFETY: as above.
                let n = unsafe { b.FPDFFormObj_CountObjects(object.cast()) };
                (0..n.max(0) as c_ulong).map_while(|i| (*left > 0).then(|| self.covered(inner(i).cast(), matrix, page, depth - 1, left))).sum()
            }
            _ => 0.0,
        }
    }
}

/// What is drawn through `a` and then `b`, through one matrix (ISO 32000, 8.3.4).
pub fn product(a: &[f64; 6], b: &[f64; 6]) -> [f64; 6] {
    let at = |x: f64, y: f64| [x * b[0] + y * b[2], x * b[1] + y * b[3]];
    let ([x0, x1], [y0, y1], [o0, o1]) = (at(a[0], a[1]), at(a[2], a[3]), at(a[4], a[5]));
    [x0, x1, y0, y1, o0 + b[4], o1 + b[5]]
}

/// The box of `r` seen through `m`.
pub fn through(m: &[f64; 6], r: &Bounds) -> Bounds {
    let corner = |x: f64, y: f64| [x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]];
    let all = [corner(r[0], r[1]), corner(r[2], r[1]), corner(r[0], r[3]), corner(r[2], r[3])];
    let (least, most) = (|k: usize| all.iter().map(|c| c[k]).fold(f64::MAX, f64::min), |k: usize| all.iter().map(|c| c[k]).fold(f64::MIN, f64::max));
    [least(0), least(1), most(0), most(1)]
}

/// The area `a` and `b` have together.
pub fn common(a: &Bounds, b: &Bounds) -> f64 {
    (a[2].min(b[2]) - a[0].max(b[0])).max(0.0) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.0)
}
