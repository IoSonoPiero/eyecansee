//! The document of the editor: what "Rotate and crop" does (`rotate::Edit`: flips and quarter
//! turns, free angle, crop, fill) plus the objects drawn on the image. The objects are in pixels
//! of the image after the flips and quarter turns and before the free angle, measured from the
//! centre of the image (x to the right, y down, as `rotate::Crop`): a change of crop leaves them
//! over the same part of the image, and a flip or quarter turn only changes signs, so it is exact.

use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::rotate::{Crop, Edit};
use crate::transform::{Op, Turn};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub fn new(x: f32, y: f32) -> Pt {
        Pt { x, y }
    }

    /// Where the point goes when the image is flipped or turned by `op` around its centre.
    fn turned(self, op: Op) -> Pt {
        let Pt { x, y } = self;
        match op {
            Op::Cw => Pt::new(-y, x),
            Op::Ccw => Pt::new(y, -x),
            Op::Half => Pt::new(-x, -y),
            Op::FlipH => Pt::new(-x, y),
            Op::FlipV => Pt::new(x, -y),
        }
    }
}

/// A rectangle by its centre and size, turned by `rot` degrees clockwise around its centre.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub centre: Pt,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
}

impl Area {
    /// The box over the same part of the image once it is flipped or turned: a quarter turn swaps
    /// its sides (it kept them, and a box moved off what it covered: a cover box left private
    /// data in view, found on 2026-11-05), a flip mirrors its angle.
    fn turned(self, op: Op) -> Area {
        let (w, h) = if matches!(op, Op::Cw | Op::Ccw) { (self.h, self.w) } else { (self.w, self.h) };
        Area { centre: self.centre.turned(op), w, h, rot: if is_flip(op) { -self.rot } else { self.rot } }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Shape {
    /// From the first point to the second; the third, if any, bends it (the control point of a
    /// quadratic Bézier curve).
    Line(Pt, Pt, Option<Pt>),
    /// From the first point to the second, where the head is; bent as a line.
    Arrow(Pt, Pt, Option<Pt>),
    Rect(Area),
    /// A stroke drawn by hand: the points the pointer went through, drawn smoothed.
    Pen(Vec<Pt>),
    /// A step: a disc of the colour of the style with the number `n` in it, in black or white,
    /// whichever reads better on it; its box is square.
    Step { area: Area, n: u32 },
    /// A speech bubble: of the shape of `Style::balloon` in its box, a tail to `tail`, its text
    /// in the middle in `font` (as `Text`), broken into lines to fit, the letters as the style
    /// says (`ink`, `letters`); `edit::bubble`.
    Bubble { area: Area, tail: Pt, text: String, font: Option<String> },
    /// A lens: the photo under the box magnified `Style::zoom` times, round (`Style::round`) or
    /// as the box, with a border; `preview` as a filter's, made from the photo.
    Lens { area: Area, preview: Preview },
    /// A spotlight: the box (an ellipse in it with `Style::round`) stays as it is and the rest of
    /// the photo is darkened by `Style::opacity`; with several, all their boxes stay bright and
    /// the darkest of them darkens the rest. Under the objects drawn, as the filters.
    Spotlight(Area),
    /// A stamp: the icon of `Style::stamp` in the colour of the style, as large as its square box.
    Stamp(Area),
    /// The ellipse inside the box, with a border and a fill as the rectangle.
    Ellipse(Area),
    /// The highlighter: the photo under the box multiplied by the colour (at the style's opacity),
    /// so dark letters stay dark; under the objects drawn, as the filters. `preview` as a
    /// filter's, made from the photo with the same multiply.
    Highlight { area: Area, preview: Preview },
    /// `at` is the centre of the text, `size` the height of its letters in pixels, `font` the
    /// family of an installed font (`None`: the sans-serif one of the system). A flip moves and
    /// tilts the text but never mirrors the letters.
    /// `path`, if any: the line the letters follow instead (two ends and a control point that
    /// bends it, as `Line`), the text in the middle of it on one line.
    Text { at: Pt, text: String, size: f32, rot: f32, font: Option<String>, path: Option<(Pt, Pt, Option<Pt>)> },
    /// Solid box over private data: nothing under it is left in the saved file.
    Cover(Area),
    /// A piece of image (copied or cut with Selection, or pasted from another program) stretched
    /// over `area`, its pixels mirrored left to right in the box's own axes when `mirrored`. The
    /// pixels stay those pasted: turns, flips and sizes change only the box (`edit::patch`).
    Patch { area: Area, pixels: Pixels, mirrored: bool },
    /// A filter on the part of the photo under `area` (all of it for the whole image), under the
    /// objects drawn; `amount` as `Filter::amount` says.
    Filter { area: Area, filter: crate::edit::filter::Filter, amount: f32, preview: Preview },
}

/// The preview of a filter: its pixels, at a smaller size, and the box and the key they were made
/// for (its amount or colour and what was under it: `photo::refresh_layers`; a lens's zoom). Not
/// part of what the document is: two documents that differ only here are the same, for the
/// history and for saving (which filters the photo at full size).
#[derive(Clone, Debug, Default)]
pub struct Preview(pub Option<(Area, u64, Pixels)>);

impl PartialEq for Preview {
    fn eq(&self, _: &Preview) -> bool {
        true
    }
}

/// The pixels of a patch, RGBA 8 bits. Shared by the states of the history and compared by
/// identity, never pixel by pixel; the PNG the drawing needs is made once.
#[derive(Clone)]
pub struct Pixels(Arc<(image::RgbaImage, OnceLock<String>)>);

impl Pixels {
    pub fn new(image: image::RgbaImage) -> Pixels {
        Pixels(Arc::new((image, OnceLock::new())))
    }

    pub fn image(&self) -> &image::RgbaImage {
        &self.0.0
    }

    /// The pixels as a PNG in base64, for an SVG `<image>`; made the first time.
    pub fn png_base64(&self) -> &str {
        self.0.1.get_or_init(|| {
            #[cfg(test)]
            PNGS.with(|n| n.set(n.get() + 1));
            use base64::Engine;
            let mut png = Vec::new();
            let encoder = image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Sub);
            let img = self.image();
            let _ = image::ImageEncoder::write_image(encoder, img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8);
            base64::engine::general_purpose::STANDARD.encode(png)
        })
    }

    /// Which buffer it is: the same for the copies of it.
    pub fn id(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    /// The memory it takes: the pixels, and their PNG once made.
    pub fn bytes(&self) -> usize {
        self.image().as_raw().len() + self.0.1.get().map_or(0, String::len)
    }

    /// The same pixels turned or flipped as `op` does to the image.
    fn turned(&self, op: Op) -> Pixels {
        use image::imageops;
        let img = self.image();
        Pixels::new(match op {
            Op::Cw => imageops::rotate90(img),
            Op::Ccw => imageops::rotate270(img),
            Op::Half => imageops::rotate180(img),
            Op::FlipH => imageops::flip_horizontal(img),
            Op::FlipV => imageops::flip_vertical(img),
        })
    }
}

impl PartialEq for Pixels {
    fn eq(&self, other: &Pixels) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Pixels({}×{})", self.image().width(), self.image().height())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// The end of an arrow: a filled head, an open one, a head at both ends, a dot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Head {
    #[default]
    Filled,
    Open,
    Double,
    Dot,
}

/// The stamps, by name, with Lucide's icon (file in `assets/icons/lucide`) and the end of their
/// Fluent id (`edit-stamp-…`); the first `Stamp::SHOWN` are on the bar, the others in its "…".
macro_rules! stamps {
    ($($name:ident $file:literal $id:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
        pub enum Stamp {
            $($name),*
        }

        impl Stamp {
            pub const ALL: &[Stamp] = &[$(Stamp::$name),*];

            /// Lucide's SVG of the icon (24 × 24, lines of 2, `currentColor`).
            pub fn svg(self) -> &'static str {
                match self {
                    $(Stamp::$name => include_str!(concat!("../../assets/icons/lucide/", $file, ".svg"))),*
                }
            }

            /// Fluent id of its name.
            pub fn label(self) -> &'static str {
                match self {
                    $(Stamp::$name => concat!("edit-stamp-", $id)),*
                }
            }
        }
    };
}

stamps! {
    Check "check" "check",
    Cross "x" "cross",
    Warning "triangle-exclamation-point" "warning",
    Info "info" "info",
    Question "circle-question-mark" "question",
    Star "star" "star",
    ThumbsUp "thumbs-up" "thumbs-up",
    ThumbsDown "thumbs-down" "thumbs-down",
    Heart "heart" "heart",
    Smile "face-slightly-smiling" "smile",
    Grin "face-grinning" "grin",
    Frown "face-slightly-frowning" "frown",
    CircleCheck "circle-check" "circle-check",
    CircleX "circle-x" "circle-x",
    Exclamation "circle-exclamation-point" "exclamation",
    Ban "ban" "ban",
    Plus "circle-plus" "plus",
    Minus "circle-minus" "minus",
    Up "arrow-big-up" "up",
    Down "arrow-big-down" "down",
    Left "arrow-big-left" "left",
    Right "arrow-big-right" "right",
    Flag "flag" "flag",
    Pin "map-pin" "pin",
    Target "target" "target",
    Idea "lightbulb" "idea",
    Bell "bell" "bell",
    Lock "lock" "lock",
    Unlock "lock-open" "unlock",
    Eye "eye" "eye",
    Clock "clock" "clock",
    Calendar "calendar" "calendar",
    Mail "mail" "mail",
    Phone "phone" "phone",
    Home "house" "home",
    Camera "camera" "camera",
    Person "user" "person",
    People "users" "people",
    Award "award" "award",
    Trophy "trophy" "trophy",
    Crown "crown" "crown",
    Verified "badge-check" "verified",
    Shield "shield-check" "shield",
    Bookmark "bookmark" "bookmark",
    Gift "gift" "gift",
    Party "party-popper" "party",
    Rocket "rocket" "rocket",
    Fire "flame" "fire",
    Bolt "zap" "bolt",
    Sparkles "sparkles" "sparkles",
    Sun "sun" "sun",
    Moon "moon" "moon",
    Cloud "cloud" "cloud",
    Coffee "coffee" "coffee",
    Car "car" "car",
    Plane "plane" "plane",
    Hand "hand" "hand",
}

impl Stamp {
    /// How many are on the bar (the seven of the start stay in view, the
    /// others are a click away).
    pub const SHOWN: usize = 7;
}

// The first of a list made by `stamps!`, where `#[default]` cannot go on one alone.
#[allow(clippy::derivable_impls)]
impl Default for Stamp {
    fn default() -> Stamp {
        Stamp::Check
    }
}

/// The box behind the letters of a text: its colour and opacity, how far it goes past them and
/// how round its corners are (both as a fraction of the height of the letters).
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Back {
    pub color: [u8; 3],
    pub opacity: f32,
    pub margin: f32,
    pub radius: f32,
}

impl Default for Back {
    fn default() -> Back {
        Back { color: [255, 255, 255], opacity: 0.8, margin: 0.3, radius: 0.25 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Style {
    /// RGB: the only transparency is `opacity`.
    pub color: [u8; 3],
    /// Of the lines, in pixels of the image.
    pub width: f32,
    /// 0 (invisible) to 1 (solid).
    pub opacity: f32,
    pub dash: Dash,
    /// Arrows only. Styles remembered before it had none: the filled head.
    #[serde(default)]
    pub head: Head,
    /// Rectangles, ellipses and bubbles only: the inside, at the same opacity as the border;
    /// `None`: empty.
    #[serde(default)]
    pub fill: Option<[u8; 3]>,
    /// Bubbles: the colour of the letters.
    #[serde(default)]
    pub ink: [u8; 3],
    /// Bubbles: the height of the letters, in pixels of the image (0 in styles kept before it).
    #[serde(default)]
    pub letters: f32,
    /// Bubbles: their shape.
    #[serde(default)]
    pub balloon: super::bubble::Balloon,
    /// Lenses and spotlights round instead of square.
    #[serde(default)]
    pub round: bool,
    /// Lenses: how many times they magnify.
    #[serde(default = "Style::two")]
    pub zoom: u8,
    /// Lenses: they show the objects drawn before them too, not only the photo.
    #[serde(default)]
    pub with_objects: bool,
    /// Stamps: the icon.
    #[serde(default)]
    pub stamp: Stamp,
    /// Texts: a line round the letters, its colour and width (a fraction of their height).
    #[serde(default)]
    pub outline: Option<([u8; 3], f32)>,
    /// Texts: a box behind the letters.
    #[serde(default)]
    pub back: Option<Back>,
}

impl Default for Style {
    fn default() -> Style {
        Style { color: [255, 0, 0], width: 4.0, opacity: 1.0, dash: Dash::Solid, head: Head::Filled, fill: None, ink: [0, 0, 0], letters: 0.0, balloon: super::bubble::Balloon::Rounded, round: false, zoom: 2, with_objects: false, stamp: Stamp::Check, outline: None, back: None }
    }
}

impl Style {
    fn two() -> u8 {
        2
    }

    /// Where the highlighter starts: yellow, multiplied in full (white becomes yellow, black
    /// stays black).
    pub fn highlighter() -> Style {
        Style { color: [255, 230, 0], ..Style::default() }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Obj {
    pub shape: Shape,
    pub style: Style,
}

impl Shape {
    /// The box of the objects drawn in one: rectangles, cover boxes, patches, filters…
    pub fn area(&self) -> Option<&Area> {
        match self {
            Shape::Rect(a) | Shape::Ellipse(a) | Shape::Highlight { area: a, .. } | Shape::Cover(a) | Shape::Patch { area: a, .. } | Shape::Filter { area: a, .. } | Shape::Step { area: a, .. } | Shape::Bubble { area: a, .. } | Shape::Lens { area: a, .. } | Shape::Spotlight(a) | Shape::Stamp(a) => Some(a),
            Shape::Line(..) | Shape::Arrow(..) | Shape::Pen(_) | Shape::Text { .. } => None,
        }
    }

    pub fn area_mut(&mut self) -> Option<&mut Area> {
        match self {
            Shape::Rect(a) | Shape::Ellipse(a) | Shape::Highlight { area: a, .. } | Shape::Cover(a) | Shape::Patch { area: a, .. } | Shape::Filter { area: a, .. } | Shape::Step { area: a, .. } | Shape::Bubble { area: a, .. } | Shape::Lens { area: a, .. } | Shape::Spotlight(a) | Shape::Stamp(a) => Some(a),
            Shape::Line(..) | Shape::Arrow(..) | Shape::Pen(_) | Shape::Text { .. } => None,
        }
    }

    /// The points of the object that are not in its box: the ends and bend of a line, where a
    /// text is and the line it follows.
    pub fn points_mut(&mut self) -> Vec<&mut Pt> {
        fn line<'a>(a: &'a mut Pt, b: &'a mut Pt, c: &'a mut Option<Pt>) -> Vec<&'a mut Pt> {
            let mut v = vec![a, b];
            v.extend(c.as_mut());
            v
        }
        match self {
            Shape::Line(a, b, c) | Shape::Arrow(a, b, c) => line(a, b, c),
            Shape::Pen(points) => points.iter_mut().collect(),
            Shape::Bubble { tail, .. } => vec![tail],
            Shape::Text { at, path, .. } => {
                let mut v = vec![at];
                if let Some((a, b, c)) = path {
                    v.extend(line(a, b, c));
                }
                v
            }
            _ => Vec::new(),
        }
    }
}

impl Shape {
    /// Drawn on the photo, under all the objects (whatever their order), as a layer: the filters,
    /// the highlighters and the spotlights.
    pub fn is_layer(&self) -> bool {
        matches!(self, Shape::Filter { .. } | Shape::Highlight { .. } | Shape::Spotlight(_))
    }

    /// The pixels it holds: a pasted piece's, a preview's (`history` counts them).
    pub fn held(&self) -> Option<&Pixels> {
        match self {
            Shape::Patch { pixels, .. } => Some(pixels),
            Shape::Filter { preview, .. } | Shape::Highlight { preview, .. } | Shape::Lens { preview, .. } => preview.0.as_ref().map(|(.., p)| p),
            _ => None,
        }
    }

    /// The preview of a filter, highlighter or magnifier.
    pub fn preview_mut(&mut self) -> Option<&mut Preview> {
        match self {
            Shape::Filter { preview, .. } | Shape::Highlight { preview, .. } | Shape::Lens { preview, .. } => Some(preview),
            _ => None,
        }
    }

    /// The letters of a text or a bubble.
    pub fn text_mut(&mut self) -> Option<&mut String> {
        match self {
            Shape::Text { text, .. } | Shape::Bubble { text, .. } => Some(text),
            _ => None,
        }
    }

    /// The font of a text or a bubble.
    pub fn font_mut(&mut self) -> Option<&mut Option<String>> {
        match self {
            Shape::Text { font, .. } | Shape::Bubble { font, .. } => Some(font),
            _ => None,
        }
    }
}

impl Obj {
    fn turned(&self, op: Op) -> Obj {
        let mut shape = self.shape.clone();
        for p in shape.points_mut() {
            *p = p.turned(op);
        }
        if let Some(a) = shape.area_mut() {
            *a = a.turned(op);
        }
        match &mut shape {
            // The picture in the box turns (or flips) as the image did; seen through its mirror a
            // quarter turn goes the other way.
            Shape::Patch { pixels, mirrored, .. } => *pixels = pixels.turned(if *mirrored { through_mirror(op) } else { op }),
            // Made again for the photo under it.
            Shape::Filter { preview, .. } | Shape::Lens { preview, .. } | Shape::Highlight { preview, .. } => *preview = Preview::default(),
            Shape::Text { rot, .. } => *rot = text_turned(*rot, op),
            // As a text, its icon never mirrored (an arrow pointed elsewhere after a turn).
            Shape::Stamp(a) => a.rot = stamp_turned(self.shape.area().map_or(0.0, |a| a.rot), op, self.style.stamp),
            _ => {}
        }
        Obj { shape, style: self.style }
    }
}

/// What `op` does to pixels seen through a mirror (left to right): quarter turns the other way.
fn through_mirror(op: Op) -> Op {
    match op {
        Op::Cw => Op::Ccw,
        Op::Ccw => Op::Cw,
        op => op,
    }
}

#[cfg(test)]
thread_local! {
    /// Copies of a document made on this thread: a frame where nothing changed makes none (audit 5.13).
    pub static COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// PNGs of pieces made on this thread (`Pixels::png_base64`): one pasted has it made aside (audit 5.12).
    pub static PNGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(PartialEq, Debug)]
pub struct Doc {
    pub turn: Turn,
    /// Clockwise, in degrees, as `rotate::Edit`.
    pub angle: f32,
    pub crop: Crop,
    pub fill: Option<[u8; 3]>,
    pub objects: Vec<Obj>,
    /// Resize (#114): the photo resampled to this size; `None`: the original's pixels. Everything
    /// above is in pixels of that photo.
    pub scale: Option<super::resize::Scale>,
}

impl Clone for Doc {
    fn clone(&self) -> Doc {
        #[cfg(test)]
        COPIES.with(|n| n.set(n.get() + 1));
        Doc { turn: self.turn, angle: self.angle, crop: self.crop, fill: self.fill, objects: self.objects.clone(), scale: self.scale }
    }
}

impl Doc {
    /// Nothing changed yet on an upright image of `w` × `h` pixels: the crop is all of it.
    pub fn new(w: u32, h: u32, fill: Option<[u8; 3]>) -> Doc {
        Doc { turn: Turn::default(), angle: 0.0, crop: Crop::centred(w as f32, h as f32), fill, objects: Vec::new(), scale: None }
    }

    /// Has a cover box (Cover, or a part cut with Ctrl + X): it hides pixels, not the photo's
    /// metadata (#359).
    pub fn has_cover(&self) -> bool {
        self.objects.iter().any(|o| matches!(o.shape, Shape::Cover(_)))
    }

    /// The flips, quarter turns, angle and crop, as "Rotate and crop" applies them to the pixels.
    pub fn edit(&self) -> Edit {
        Edit { turn: self.turn, angle: self.angle, crop: self.crop, fill: self.fill }
    }

    /// The image flipped or turned by `op` as it stands now: the turn, the crop and the objects go
    /// with it. Turning commutes with the free angle; a flip turns it the other way.
    pub fn turned(&mut self, op: Op) {
        self.turn = self.turn.then(op);
        let c = Pt::new(self.crop.cx, self.crop.cy).turned(op);
        let sideways = matches!(op, Op::Cw | Op::Ccw);
        let (w, h) = if sideways { (self.crop.h, self.crop.w) } else { (self.crop.w, self.crop.h) };
        self.crop = Crop { cx: c.x, cy: c.y, w, h };
        if is_flip(op) {
            self.angle = -self.angle;
        }
        self.objects = self.objects.iter().map(|o| o.turned(op)).collect();
    }

    /// The pixels of the photo `img` (upright, as read) under the box `a`, one per pixel of the
    /// box, along its own sides; transparent where the box goes past the photo. The objects
    /// drawn are not in them. At most 8000 pixels a side. At `scale` pixels per pixel of the box
    /// (smaller for a filter's preview).
    pub fn pixels_under_at(&self, img: &image::DynamicImage, a: &Area, scale: f32) -> image::RgbaImage {
        use image::GenericImageView;
        let (w, h) = ((a.w * scale).round().clamp(1.0, 8000.0) as u32, (a.h * scale).round().clamp(1.0, 8000.0) as u32);
        let (s, c) = a.rot.to_radians().sin_cos();
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        image::RgbaImage::from_fn(w, h, |u, v| {
            let (x, y) = ((u as f32 + 0.5) * a.w / w as f32 - a.w / 2.0, (v as f32 + 0.5) * a.h / h as f32 - a.h / 2.0);
            let q = self.source(Pt::new(a.centre.x + x * c - y * s, a.centre.y + x * s + y * c));
            let (px, py) = (q.x + iw / 2.0, q.y + ih / 2.0);
            // Blended from the four pixels around (bilinear): taken one by one, the letters of a
            // text under a highlighter came out jagged.
            if px >= 0.0 && py >= 0.0 && px < iw && py < ih {
                image::imageops::interpolate_bilinear(img, (px - 0.5).clamp(0.0, iw - 1.0), (py - 0.5).clamp(0.0, ih - 1.0)).unwrap_or_else(|| img.get_pixel(px as u32, py as u32))
            } else {
                image::Rgba([0; 4])
            }
        })
    }

    /// The box `a` on whole pixels of a photo of `w` × `h`: its sides on the pixels' edges, so the
    /// part a Selection copies is the photo's pixels as they are (a drag ends between pixels, and
    /// the part came out resampled, a little soft). An upright box only: a tilted one has no
    /// whole pixels to keep.
    pub fn on_pixels(&self, a: Area, (w, h): (u32, u32)) -> Area {
        if a.rot != 0.0 {
            return a;
        }
        // The box is on the image after the quarter turns: one of them swaps its sides.
        let (fw, fh) = if self.turn.parts().1 % 2 == 1 { (h as f32, w as f32) } else { (w as f32, h as f32) };
        let (aw, ah) = (a.w.round().max(1.0), a.h.round().max(1.0));
        let left = (a.centre.x - a.w / 2.0 + fw / 2.0).round();
        let top = (a.centre.y - a.h / 2.0 + fh / 2.0).round();
        Area { centre: Pt::new(left + aw / 2.0 - fw / 2.0, top + ah / 2.0 - fh / 2.0), w: aw, h: ah, rot: 0.0 }
    }

    /// The number of the next step: one more than the highest there is.
    pub fn next_step(&self) -> u32 {
        self.objects.iter().filter_map(|o| if let Shape::Step { n, .. } = o.shape { Some(n) } else { None }).max().unwrap_or(0) + 1
    }

    /// The point of the upright image, from its centre, that `p` (from the centre of the image
    /// after the flips and quarter turns) is over: what the turn did, undone.
    pub fn source(&self, p: Pt) -> Pt {
        let (flip, quarter) = self.turn.parts();
        let mut p = p;
        for _ in 0..quarter {
            p = p.turned(Op::Ccw);
        }
        if flip { p.turned(Op::FlipH) } else { p }
    }
}

/// The angle of a text once the image is turned or flipped: it turns with the image (it stayed
/// upright, user 2026-11-05); a flip tilts it without mirroring the letters, a vertical one as a
/// horizontal one and half a turn, so any two operations that give the same image give the same
/// text.
fn text_turned(rot: f32, op: Op) -> f32 {
    let r = match op {
        Op::Cw => rot + 90.0,
        Op::Ccw => rot - 90.0,
        Op::Half => rot + 180.0,
        Op::FlipH => -rot,
        Op::FlipV => 180.0 - rot,
    };
    (r + 180.0).rem_euclid(360.0) - 180.0
}

/// `text_turned` for the stamp `icon`. The arrows to the left and to the right are the same upside down,
/// not left to right: half a turn more makes of them what a flip does, and they point at the same part
/// of the image, as those up and down do without it (R32.2).
fn stamp_turned(rot: f32, op: Op, icon: Stamp) -> f32 {
    let turned = text_turned(rot, op);
    if is_flip(op) && matches!(icon, Stamp::Left | Stamp::Right) { text_turned(turned, Op::Half) } else { turned }
}

fn is_flip(op: Op) -> bool {
    matches!(op, Op::FlipH | Op::FlipV)
}

#[cfg(test)]
pub(crate) mod tests {
    use image::{DynamicImage, GenericImageView, RgbImage};

    use super::*;

    const OPS: [Op; 5] = [Op::Cw, Op::Ccw, Op::Half, Op::FlipH, Op::FlipV];

    pub(crate) fn sample() -> Doc {
        let mut d = Doc::new(40, 30, None);
        d.angle = 3.5;
        d.crop = Crop { cx: 2.0, cy: -1.5, w: 20.0, h: 10.0 };
        let area = Area { centre: Pt::new(-7.25, 4.5), w: 6.0, h: 3.0, rot: -3.5 };
        let style = Style::default();
        d.objects = vec![
            Obj { shape: Shape::Line(Pt::new(-10.0, -5.0), Pt::new(3.0, 8.0), Some(Pt::new(4.5, -2.25))), style },
            Obj { shape: Shape::Arrow(Pt::new(0.1, 0.2), Pt::new(-12.3, 7.7), None), style: Style { dash: Dash::Dashed, ..style } },
            Obj { shape: Shape::Rect(area), style },
            Obj { shape: Shape::Ellipse(Area { rot: 12.0, ..area }), style },
            Obj { shape: Shape::Step { area: Area { w: 5.0, h: 5.0, ..area }, n: 3 }, style },
            Obj { shape: Shape::Bubble { area: Area { rot: 30.0, ..area }, tail: Pt::new(-2.0, 9.5), text: "Ciao".into(), font: None }, style },
            Obj { shape: Shape::Lens { area, preview: Preview::default() }, style },
            Obj { shape: Shape::Spotlight(Area { rot: 7.0, ..area }), style },
            Obj { shape: Shape::Stamp(Area { w: 6.0, h: 6.0, ..area }), style },
            Obj { shape: Shape::Pen(vec![Pt::new(1.0, 2.0), Pt::new(3.5, -4.0), Pt::new(8.0, 0.5)]), style },
            Obj { shape: Shape::Highlight { area, preview: Preview::default() }, style: Style { opacity: 0.4, ..style } },
            Obj { shape: Shape::Text { at: Pt::new(5.0, -6.0), text: "à €".into(), size: 12.0, rot: -3.5, font: None, path: None }, style },
            Obj { shape: Shape::Cover(Area { rot: 0.0, ..area }), style },
        ];
        d
    }

    /// #359: a document with a cover box (the sample has one) has a cover; the same without it,
    /// or a new one, has none.
    #[test]
    fn cover_box_found() {
        let mut d = sample();
        assert!(d.has_cover());
        d.objects.retain(|o| !matches!(o.shape, Shape::Cover(_)));
        assert!(!d.has_cover() && !d.objects.is_empty());
        assert!(!Doc::new(10, 10, None).has_cover());
    }

    /// Every point of every object, in order.
    fn points(d: &Doc) -> Vec<Pt> {
        d.objects
            .iter()
            .flat_map(|o| match &o.shape {
                Shape::Line(a, b, c) | Shape::Arrow(a, b, c) => [*a, *b].into_iter().chain(*c).collect(),
                Shape::Text { at, .. } => vec![*at],
                Shape::Pen(points) => points.clone(),
                shape => vec![shape.area().unwrap().centre],
            })
            .collect()
    }

    /// The next step is one more than the highest, whatever the order; 1 with none.
    #[test]
    fn next_step() {
        let mut d = sample();
        assert_eq!(d.next_step(), 4);
        d.objects.retain(|o| !matches!(o.shape, Shape::Step { .. }));
        assert_eq!(d.next_step(), 1);
    }

    /// Four quarter turns, two halves, two flips of either kind, a turn and its opposite: the
    /// document as it was, exactly.
    #[test]
    fn turns_come_back() {
        let start = sample();
        let back = |ops: &[Op]| {
            let mut d = start.clone();
            ops.iter().for_each(|&op| d.turned(op));
            assert_eq!(d, start, "{ops:?}");
        };
        back(&[Op::Cw; 4]);
        back(&[Op::Ccw; 4]);
        back(&[Op::Half; 2]);
        back(&[Op::FlipH; 2]);
        back(&[Op::FlipV; 2]);
        back(&[Op::Cw, Op::Ccw]);
        back(&[Op::FlipH, Op::FlipV, Op::Half]);
    }

    /// A step turns with its handle since 2026-12-10, and keeps its own angle when the image turns
    /// by quarters (its number stays as it read on the screen, as before); a flip mirrors its
    /// tilt, never the digits (they are drawn as letters, turned by that angle).
    #[test]
    fn steps_stay_as_they_read() {
        let area = Area { centre: Pt::new(3.0, -2.0), w: 6.0, h: 6.0, rot: 20.0 };
        let mut start = Doc::new(40, 30, None);
        start.objects = vec![Obj { shape: Shape::Step { area, n: 2 }, style: Style::default() }];
        for (op, rot) in [(Op::Cw, 20.0), (Op::Ccw, 20.0), (Op::Half, 20.0), (Op::FlipH, -20.0), (Op::FlipV, -20.0)] {
            let mut d = start.clone();
            d.turned(op);
            assert_eq!(d.objects[0].shape.area().map(|a| a.rot), Some(rot), "{op:?}");
        }
    }

    /// A stamp turns with the image, as a text (an arrow pointed elsewhere after a turn); a flip
    /// tilts it, its icon never mirrored.
    #[test]
    fn stamps_turn_with_the_image() {
        let area = Area { centre: Pt::new(3.0, -2.0), w: 6.0, h: 6.0, rot: 20.0 };
        let mut start = Doc::new(40, 30, None);
        start.objects = vec![Obj { shape: Shape::Stamp(area), style: Style::default() }];
        for (op, rot) in [(Op::Cw, 110.0), (Op::Ccw, -70.0), (Op::Half, -160.0), (Op::FlipH, -20.0), (Op::FlipV, 160.0)] {
            let mut d = start.clone();
            d.turned(op);
            assert_eq!(d.objects[0].shape.area().map(|a| a.rot), Some(rot), "{op:?}");
        }
    }

    /// Reading again after the audit 0.80.0, R32.2: an arrow points at the same part of the image after
    /// any flip or turn (to the left and to the right it did not after a flip).
    #[test]
    fn arrows_point_at_the_same_part() {
        for (stamp, x, y) in [(Stamp::Up, 0.0, -1.0), (Stamp::Down, 0.0, 1.0), (Stamp::Left, -1.0, 0.0), (Stamp::Right, 1.0, 0.0)] {
            // Where the icon points once turned by `rot`.
            let points = |rot: f32| crate::edit::geom::turned(Pt::new(x, y), rot);
            for op in OPS {
                let mut d = Doc::new(40, 30, None);
                let area = Area { centre: Pt::new(3.0, -2.0), w: 6.0, h: 6.0, rot: 20.0 };
                d.objects = vec![Obj { shape: Shape::Stamp(area), style: Style { stamp, ..Style::default() } }];
                d.turned(op);
                let (now, want) = (points(d.objects[0].shape.area().unwrap().rot), points(20.0).turned(op));
                assert!((now.x - want.x).hypot(now.y - want.y) < 1e-3, "{stamp:?} {op:?}: {now:?}, not {want:?}");
            }
        }
    }

    /// After any flip or turn every object is over the same point of the upright image.
    #[test]
    fn objects_stay_on_the_image() {
        let start = sample();
        let before: Vec<Pt> = points(&start).into_iter().map(|p| start.source(p)).collect();
        for op in OPS {
            for again in OPS {
                let mut d = start.clone();
                d.turned(op);
                d.turned(again);
                let after: Vec<Pt> = points(&d).into_iter().map(|p| d.source(p)).collect();
                assert_eq!(after, before, "{op:?} {again:?}");
            }
        }
    }

    /// A box stays over the same part of the image after any flip or turn: its four corners are
    /// over the same points of the upright image (a quarter turn once kept its sides).
    #[test]
    fn boxes_follow_turns() {
        let key = |p: Pt| ((p.x * 100.0).round() as i32, (p.y * 100.0).round() as i32);
        let corners = |d: &Doc| {
            let Shape::Rect(a) = d.objects[0].shape else { unreachable!() };
            let mut v: Vec<(i32, i32)> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .iter()
                .map(|(sx, sy)| {
                    let (s, c) = a.rot.to_radians().sin_cos();
                    let (x, y) = (sx * a.w / 2.0, sy * a.h / 2.0);
                    key(d.source(Pt::new(a.centre.x + x * c - y * s, a.centre.y + x * s + y * c)))
                })
                .collect();
            v.sort();
            v
        };
        for rot in [0.0, 25.0] {
            let mut start = Doc::new(100, 80, None);
            start.objects.push(Obj { shape: Shape::Rect(Area { centre: Pt::new(10.0, 3.0), w: 40.0, h: 20.0, rot }), style: Style::default() });
            for op in OPS {
                let mut d = start.clone();
                d.turned(op);
                assert_eq!(corners(&d), corners(&start), "{op:?} at {rot}°");
            }
        }
    }

    /// `source` agrees with the pixels: the pixel of the turned image at a point is the pixel of
    /// the original at its source, for each of the 8 orientations.
    #[test]
    fn source_matches_the_pixels() {
        let (w, h) = (7u32, 4u32);
        let original = DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| image::Rgb([x as u8, y as u8, 0])));
        let mut d = Doc::new(w, h, None);
        for op in [Op::Cw, Op::Cw, Op::Cw, Op::FlipH, Op::Cw, Op::Cw, Op::Cw] {
            d.turned(op);
            let mut img = original.clone();
            d.turn.apply(&mut img);
            let (tw, th) = img.dimensions();
            for (x, y) in (0..tw).flat_map(|x| (0..th).map(move |y| (x, y))) {
                // Centre of the pixel, from the centre of the image.
                let p = Pt::new(x as f32 + 0.5 - tw as f32 / 2.0, y as f32 + 0.5 - th as f32 / 2.0);
                let s = d.source(p);
                let (sx, sy) = ((s.x + w as f32 / 2.0 - 0.5).round() as u32, (s.y + h as f32 / 2.0 - 0.5).round() as u32);
                assert_eq!(img.get_pixel(x, y), original.get_pixel(sx, sy), "{:?} at {x},{y}", d.turn);
            }
        }
    }

    /// The crop goes with the image: turned by a quarter its sides swap, after a flip and the
    /// angle the other way the same part of the picture is in it.
    #[test]
    fn crop_and_angle_follow() {
        let mut d = sample();
        d.turned(Op::Cw);
        assert_eq!(d.crop, Crop { cx: 1.5, cy: 2.0, w: 10.0, h: 20.0 });
        assert_eq!(d.angle, 3.5);
        d.turned(Op::FlipH);
        assert_eq!(d.crop, Crop { cx: -1.5, cy: 2.0, w: 10.0, h: 20.0 });
        assert_eq!(d.angle, -3.5);
        assert_eq!(d.edit(), Edit { turn: d.turn, angle: -3.5, crop: d.crop, fill: None });
    }

    /// The pixels agree: the edit of the document turned by `op` gives the edited image turned by
    /// `op`. Exact with no angle (crop edges on whole pixels); with an angle, the same but for the
    /// resampling.
    #[test]
    fn turned_edit_is_turned_image() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(40, 30, |x, y| image::Rgb([(x * 6) as u8, (y * 8) as u8, ((x * y) % 256) as u8])));
        for angle in [0.0, 30.0] {
            for op in OPS {
                let mut d = Doc::new(40, 30, Some([0, 0, 0]));
                d.turned(Op::Cw);
                d.angle = angle;
                d.crop = Crop { cx: 1.0, cy: -2.0, w: 16.0, h: 10.0 };
                let mut expected = img.clone();
                d.edit().apply(&mut expected);
                Turn::default().then(op).apply(&mut expected);
                d.turned(op);
                let mut got = img.clone();
                d.edit().apply(&mut got);
                assert_eq!(got.dimensions(), expected.dimensions(), "{op:?} {angle}");
                let diff = got.to_rgb8().as_raw().iter().zip(expected.to_rgb8().as_raw()).map(|(a, b)| a.abs_diff(*b) as u64).max().unwrap();
                assert!(diff <= if angle == 0.0 { 0 } else { 2 }, "{op:?} {angle}: {diff}");
            }
        }
    }

    /// Between two pixels the colour is blended, not one or the other: a box shifted by half a
    /// pixel over black and white columns gives grey.
    #[test]
    fn pixels_blended() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(8, 2, |x, _| image::Rgb([if x % 2 == 0 { 0 } else { 255 }; 3])));
        let d = Doc::new(8, 2, None);
        let out = d.pixels_under_at(&img, &Area { centre: Pt::new(0.5, 0.0), w: 2.0, h: 2.0, rot: 0.0 }, 1.0);
        let v = out.get_pixel(0, 0)[0];
        assert!((100..=155).contains(&v), "{v}");
    }

    /// The pixels under a box are those of the photo there, also with the image turned: a box
    /// over the top left quarter gives the top left quarter, wherever the turn put it.
    #[test]
    fn pixels_under_a_box() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(8, 6, |x, y| image::Rgb([x as u8 * 30, y as u8 * 40, 7])));
        let quarter = img.crop_imm(0, 0, 4, 3).to_rgba8();
        let mut d = Doc::new(8, 6, None);
        let a = Area { centre: Pt::new(-2.0, -1.5), w: 4.0, h: 3.0, rot: 0.0 };
        assert_eq!(d.pixels_under_at(&img, &a, 1.0), quarter);
        d.turned(Op::Cw);
        let turned = Area { centre: Pt::new(-2.0, -1.5), w: 4.0, h: 3.0, rot: 0.0 }.turned(Op::Cw);
        assert_eq!(d.pixels_under_at(&img, &turned, 1.0), image::imageops::rotate90(&quarter));
        // Past the photo: transparent.
        let out = d.pixels_under_at(&img, &Area { centre: Pt::new(20.0, 0.0), w: 2.0, h: 2.0, rot: 0.0 }, 1.0);
        assert!(out.pixels().all(|p| p[3] == 0));
    }
}
