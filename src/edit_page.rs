//! The image editor's page (issue #53, Image > Edit image…, also Rotate and crop…): a page of its
//! own, like "Save in another format". The image is drawn turned by the GPU from its preview, the
//! objects over it from textures of their own (`edit::render`), redrawn only when the document or
//! the view change, the pasted pieces each a picture of its own on the GPU (`layers`). Every
//! change goes into the document (`edit::doc`); once an operation is over (no button held, no
//! field being typed in) it becomes a step of the history (`edit::history`).
//! The bars (properties, status) are in `tools`, the tools' column in `column`, the style of the objects in the properties
//! bar in `style_bar`, Rotate and crop's controls in `crop`, the canvas in `canvas` (Rotate and crop's part in
//! `crop_canvas`), the questions
//! before saving or closing in `save`, the page opened in `open`, its keys in `keys`, the previews
//! of the filters in `previews`, Resize in `resize`.

use std::sync::Arc;

use eframe::egui::{self, Color32, Pos2, Vec2};

use crate::edit::doc::{Doc, Obj, Pt, Shape, Style};
use crate::edit::geom::Kind;
use crate::edit::history::History;
use crate::encode::{Format, Original};
use crate::rotate::{self, Crop};
use crate::transform::Turn;
use crate::{App, source};

pub(crate) mod bar_fit;
mod cancel;
mod canvas;
mod clip;
mod column;
mod crop;
mod crop_canvas;
#[cfg(test)]
mod defects;
mod dup;
mod field_font;
#[cfg(test)]
mod frame_work;
mod keys;
mod layers;
mod open;
#[cfg(test)]
mod options_open;
mod page;
mod pages;
mod patch;
mod pick;
mod previews;
mod props;
mod resize;
mod save;
mod style_bar;
mod tools;
mod typing;
mod work;
use canvas::canvas;

/// The smallest and the largest zoom, in points of the screen per pixel of the image.
const ZOOM_LEAST: f32 = 0.01;
const ZOOM_MOST: f32 = 64.0;
/// The zoom field of the status bar (`zoom_bar`).
const ZOOM_SALT: &str = "editor-zoom";
pub(crate) use save::{Prepared, Written};
pub(crate) use open::Animated;
pub(crate) use pages::page_too_large;
#[cfg(test)]
pub(crate) use tools::every_tool_keys;

type Loaded = Result<(Arc<Original>, crate::mipmap::Picture, u64), String>;

/// Where the image being edited is: the store and the address of the place open when the page
/// was opened. Every save of the page goes there, also once the grid under it shows another
/// place (until 0.77.0 a save went to the place open at that moment: a second launch with a local
/// file under the editor of a server's photo wrote the copy on the computer, or sent a local file
/// of the same path to the trash).
#[derive(Clone)]
pub(crate) struct Place {
    pub store: source::Store,
    pub base: String,
}

/// Distance in points at which a side or corner (of the crop or of an object) can be grabbed.
const GRAB: f32 = 12.0;
/// The error of `Loader::load_original` for an image the editor does not take.
pub(crate) const ANIMATED: &str = "edit-animated";
/// The Fluent id of the result (for Copy, Save as…) that could not be made: a fault while it
/// was made (audit 5.15).
pub(crate) const RESULT_FAILED: &str = "edit-result-failed";

/// The sentence of a result that could not be made, with the detail of the fault when there is
/// one: without it the sentence ends there, not with a colon and nothing after it (#334).
pub(crate) fn result_failed(i18n: &crate::i18n::I18n, detail: &str) -> String {
    if detail.trim().is_empty() { i18n.t("edit-result-failed-alone") } else { i18n.error(RESULT_FAILED, detail) }
}

/// What a panic said, for the error bar.
pub(crate) fn fault_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Aspect {
    Free,
    Original,
    Ratio(u8, u8),
    Custom,
}

const ASPECTS: [Aspect; 8] = [Aspect::Free, Aspect::Original, Aspect::Ratio(1, 1), Aspect::Ratio(5, 4), Aspect::Ratio(4, 3), Aspect::Ratio(3, 2), Aspect::Ratio(16, 9), Aspect::Custom];

/// What the crop does when the angle or the proportions change.
#[derive(Clone, Copy, PartialEq)]
enum Follow {
    /// The largest crop with no empty corner.
    Inside,
    /// All the rotated image.
    Whole,
    /// Where the user put it.
    Manual,
}

/// Rotate and crop: what a drag started on: a side or corner of the crop (signs of x and y), its
/// inside, the view, or what turns the image.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Side(i8, i8),
    Move,
    Pan,
    /// A line along the horizon (or something upright), for Straighten.
    Line,
    /// The image turned: by the round handle above the crop (`None`), or from just outside a
    /// corner of it (its signs, as `Side`); `from`, the angle when the drag started (Esc puts it
    /// back).
    Turn { corner: Option<(i8, i8)>, from: f32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    Select,
    /// A part of the image chosen, to copy, cut or (later) filter.
    Marquee,
    Draw(Kind),
    Crop,
}

/// The other tools: an object being moved, resized or drawn, or the view moved.
enum Hold {
    Move { index: usize, start: Obj, from: Pt },
    Handle { index: usize, handle: usize, start: Obj },
    /// An object turned by the handle above it (`edit::turn`); `rot`, the angle of its turn box
    /// now (a stroke's box stays upright on the image: its handle is drawn from this).
    Turn { index: usize, start: Obj, rot: f32 },
    /// The object drawn is at `index` once the drag is long enough.
    Draw { kind: Kind, from: Pt, index: Option<usize> },
    Pan { at: Vec2, k: f32, from: Pos2 },
    /// The selection being drawn, from where the drag started; the one there was before, which
    /// Esc puts back (#332).
    Marquee { from: Pt, before: Option<crate::edit::doc::Area> },
}

pub struct Window {
    pub path: String,
    /// Where `path` is (`Place`); `None` only in the tests.
    place: Option<Place>,
    /// The photo at the document's size (`follow_size`), its texture, the file's size.
    original: Option<Loaded>,
    /// The photo as read: Resize resamples it.
    full: Option<Arc<Original>>,
    /// The size `original` was made for (`Doc::scale`).
    scaled: Option<crate::edit::resize::Scale>,
    /// The Resize window is open.
    resizing: Option<crate::edit::resize::Form>,
    /// The work done aside (`work`).
    aside: work::Aside,
    /// The document shown, changed by the controls and the mouse.
    doc: Doc,
    /// The operations done; `None` until the image is read.
    history: Option<History>,
    /// Flips and quarter turns of the viewer, the document's at the start.
    start_turn: Turn,
    tool: Tool,
    /// The tool before Rotate and crop: Apply goes back to it.
    before_crop: Tool,
    selected: Option<usize>,
    hold: Option<Hold>,
    /// The objects on the screen: the layers drawn by the processor, the pieces' pictures.
    objects: layers::Screen,
    /// The last style of each kind of object, the widths in pixels of this image.
    styles: Vec<(Kind, Style)>,
    styles_changed: bool,
    /// A pasted piece keeps its proportions, by its corners (Shift frees them) and by its sizes
    /// in the properties bar.
    keep_patch: bool,
    /// The text field takes the keys in the next frame (a text just placed).
    focus_text: bool,
    /// The font of the next text: the last one chosen.
    text_font: Option<String>,
    /// The list of fonts is open: the text shows the font pointed at; its own font, to put back
    /// if none is chosen.
    font_preview: Option<(usize, Option<String>)>,
    /// The eyedropper is on: a click on the image takes its colour.
    picking: bool,
    /// The screen's eyedropper is open (the desktop's picker).
    screen_picking: bool,
    /// A colour taken, for the style shown in the properties bar.
    picked: Option<[u8; 3]>,
    /// The colour just taken, for its codes in the status bar.
    just_picked: Option<[u8; 3]>,
    /// The eyedropper takes one pixel, or the average of 3 × 3 or 5 × 5.
    pick_size: u8,
    /// Where the eyedropper's box was last, inside the window.
    pick_box: Option<Pos2>,
    /// I or Shift+I pressed: the eyedropper as if its button were clicked; `Some(true)` for the
    /// desktop's picker on the whole screen (Shift+I, Linux).
    ask_pick: Option<bool>,
    /// The part of the image chosen with Selection (upright on the screen when drawn).
    marquee: Option<crate::edit::doc::Area>,
    /// A part copied or cut: Paste puts it back as a patch where it was (a little aside).
    clip: Option<(crate::edit::doc::Area, crate::edit::doc::Pixels)>,
    /// Where V is for Ctrl+V: pressed, and whether the clipboard gave something (`clip::clip_event`).
    ctrl_v: clip::CtrlV,
    /// On X11, the size of the copy just made when it is too large for other programs, worked
    /// out aside (`clip::watch_size`); the status bar says it.
    too_big: Option<std::sync::mpsc::Receiver<usize>>,
    /// The crop just stopped at its largest size (`resize::crop_most`): the status bar says it.
    crop_capped: bool,
    /// How many times the previews of the filters were made: the objects are drawn again then.
    filters_made: u64,
    /// What the lenses' previews were made with (`photo::hiders_key`).
    hiders: u64,
    /// The list of the keys stays open (the Keys button clicked).
    keys_open: bool,
    /// The text (or bubble) being typed on the image itself (`typing`).
    editing: Option<usize>,
    /// A control of the bars took the keys from it (a font, a size): it takes them back once done.
    typing_paused: bool,
    /// The object whose letters the text fields have their undo of (`typing::fresh_fields`).
    letters_of: Option<usize>,
    /// The original's bytes, read at the first save: every save starts from them. Of a TIFF changed
    /// since, its pages as they are now, with the page edited as it was (`pages::start`).
    bytes: Option<Arc<Vec<u8>>>,
    /// The copy written last and the one being sent: the next Save updates it while it is that file.
    copy: save::Marks,
    /// What Overwrite wrote last over the original: the next Overwrite replaces it without the
    /// trash while it is still that file.
    overwritten: save::Marks,
    /// A line under the buttons ("Copied…") and until when (seconds of `egui::InputState::time`).
    note: Option<(String, f64)>,
    copying: bool,
    follow: Follow,
    aspect: Aspect,
    custom: [f32; 2],
    /// Portrait instead of landscape.
    swapped: bool,
    transparent: bool,
    color: Color32,
    /// Centre of the view (image pixels, from the centre of the image) and points per pixel;
    /// `None`: everything in view.
    view: Option<(Vec2, f32)>,
    /// The view drawn last (that of `view`, or everything in view): for the zoom buttons.
    shown: (Vec2, f32),
    /// The properties bar: the window width it was measured at and its tallest height there
    /// (`props_floor`).
    props_tallest: (f32, f32),
    /// The tools' column: its drag under way (#423).
    column: column::Drag,
    /// Rotate and crop: the drag under way: what, the crop and the view when it started, where the pointer was.
    drag: Option<(Grab, Crop, (Vec2, f32), Pos2)>,
    /// Straighten is on: a drag draws a line, which becomes level when let go.
    straighten: bool,
    /// Where the line being drawn ends.
    line_end: Option<Pos2>,
    preparing: bool,
    /// What the saves of this page keep of the original's metadata, chosen in the confirmation
    /// (#55); all of it at first.
    pub(crate) keep: crate::meta_strip::Keep,
    /// The copy (or the image for an overwrite) made: its confirmation is open.
    pub ready: Option<save::Ready>,
    /// On a phone or a server: the image is edited in a copy on this computer (a line at the top).
    remote: Option<&'static str>,
    /// Closing with changes not saved: the question is open.
    pub leaving: bool,
    /// Save… chosen in that question: the page closes once the copy is written (`edit_saved`).
    closing: bool,
    /// Save as… chosen in the message saying Save cannot write over the original.
    pub save_as: bool,
    /// Save in another format is open over the page with its result: the page waits under it and
    /// closes once that file is written (`convert_saved`); cancelled, or after a save that failed,
    /// it comes back with its changes (until 0.76.0 it closed at once, the drawing lost).
    saving_as: bool,
    /// A new image (File > New image…): no file yet, its Save is Save as….
    new: bool,
    /// What Overwrite writes, `None` where it cannot: from its name until the picture is read,
    /// then from what the file is (`App::real_name`, #440).
    pub(crate) format: Option<Format>,
    /// The page of a TIFF of several it edits, from 0: the one the viewer showed; then where the
    /// last save found it: its place in `bytes`.
    at: usize,
    /// Its picture is still to be asked for (`App::editor_waits`).
    waits: bool,
    /// The number of the picture this page asked for (`convert::ask`): another is not its own
    /// (#200).
    pub(crate) asked: u64,
}

impl Window {
    fn new(path: String, turn: Turn, tool: Tool) -> Window {
        // JPEG has no transparency: white there, transparent elsewhere.
        let format = Format::of_file(&path);
        let transparent = format != Some(Format::Jpeg);
        Window {
            format,
            at: 0,
            waits: false,
            asked: crate::convert::ask(),
            path,
            place: None,
            original: None,
            full: None,
            scaled: None,
            resizing: None,
            aside: Default::default(),
            doc: Doc::new(1, 1, None),
            history: None,
            start_turn: turn,
            tool,
            before_crop: Tool::Select,
            selected: None,
            hold: None,
            objects: Default::default(),
            styles: Vec::new(),
            styles_changed: false,
            keep_patch: true,
            focus_text: false,
            text_font: None,
            font_preview: None,
            picking: false,
            screen_picking: false,
            picked: None,
            just_picked: None,
            pick_size: 1,
            pick_box: None,
            ask_pick: None,
            marquee: None,
            clip: None,
            ctrl_v: clip::CtrlV::default(),
            too_big: None,
            crop_capped: false,
            filters_made: 0,
            hiders: 0,
            keys_open: false,
            editing: None,
            typing_paused: false,
            letters_of: None,
            bytes: None,
            copy: save::Marks::default(),
            overwritten: save::Marks::default(),
            note: None,
            copying: false,
            follow: Follow::Inside,
            aspect: Aspect::Free,
            custom: [4.0, 3.0],
            swapped: false,
            transparent,
            color: Color32::WHITE,
            view: None,
            shown: (Vec2::ZERO, 1.0),
            props_tallest: (0.0, 0.0),
            column: Default::default(),
            drag: None,
            straighten: false,
            line_end: None,
            preparing: false,
            keep: crate::meta_strip::Keep::All,
            ready: None,
            remote: None,
            leaving: false,
            closing: false,
            save_as: false,
            saving_as: false,
            new: false,
        }
    }

    /// Size of the image as read, upright, at the document's size: also while its photo is
    /// resampled (`follow_size`).
    fn upright(&self) -> (u32, u32) {
        let Some(Ok((o, ..))) = &self.original else { return (1, 1) };
        let at = |o: &crate::encode::Original| (o.image.width(), o.image.height());
        self.doc.scale.map_or_else(|| self.full.as_deref().map_or(at(o), at), |s| (s.w, s.h))
    }

    /// Size of the image once flipped and turned as in the document.
    fn size(&self) -> (f32, f32) {
        let (w, h) = self.upright();
        if self.doc.turn.sideways() { (h as f32, w as f32) } else { (w as f32, h as f32) }
    }

    /// The long side, for the widths that look the same on any photo.
    fn long(&self) -> f32 {
        let (w, h) = self.upright();
        w.max(h) as f32
    }

    /// Width / height the crop keeps, if any.
    fn ratio(&self) -> Option<f32> {
        let (iw, ih) = self.size();
        let r = match self.aspect {
            Aspect::Free => return None,
            Aspect::Original => iw / ih,
            Aspect::Ratio(a, b) => a as f32 / b as f32,
            Aspect::Custom => self.custom[0].max(1.0) / self.custom[1].max(1.0),
        };
        Some(if self.swapped { 1.0 / r } else { r })
    }

    /// The largest the crop may be (`resize::crop_most`).
    fn crop_most(&self) -> crate::edit::resize::Most {
        let (iw, ih) = self.size();
        crate::edit::resize::crop_most(iw, ih)
    }

    fn refit(&mut self) {
        let (iw, ih) = self.size();
        // Free proportions: those of the image as it stands after the nearest quarter turn (at 90°
        // the image's own ones cut a strip off it).
        let angle = self.doc.angle;
        let upright = if (angle / 90.0).round() as i32 % 2 != 0 { ih / iw } else { iw / ih };
        let crop = match self.follow {
            Follow::Inside => rotate::inside(iw, ih, angle, self.ratio().unwrap_or(upright)),
            Follow::Whole => {
                let (bw, bh) = rotate::bounds(iw, ih, angle);
                let all = Crop::centred(bw, bh);
                self.ratio().map_or(all, |r| all.fit(r))
            }
            Follow::Manual => self.ratio().map_or(self.doc.crop, |r| self.doc.crop.fit(r)),
        };
        // The whole of a large image straightened can be larger than the editor takes.
        let (w, h, capped) = crate::edit::resize::capped((crop.w, crop.h), self.crop_most(), true);
        self.doc.crop = Crop { w, h, ..crop };
        self.crop_capped |= capped;
    }

    /// The height the properties bar keeps: the tallest it has been at this window width, so a
    /// tool whose controls wrap onto one more row does not move and shrink the picture, and the
    /// next tool does not move it back (#164). `height`: the bar as just drawn. A new width
    /// starts again from nothing.
    // ponytail: the bar grows once, the first time a taller tool is chosen at this width;
    // measuring every tool's controls beforehand would avoid that one move.
    fn props_floor(&mut self, width: f32, height: Option<f32>) -> f32 {
        if self.props_tallest.0 != width {
            self.props_tallest = (width, 0.0);
        }
        if let Some(h) = height {
            self.props_tallest.1 = self.props_tallest.1.max(h);
        }
        self.props_tallest.1
    }

    /// A question or a window over the page takes Enter and Esc (`confirm::asking`).
    pub(crate) fn asking(&self) -> bool {
        self.ready.is_some() || self.leaving || self.resizing.is_some() || crate::view_memory::asked(self.original.as_ref()).is_some()
    }

    /// Closing, or on the way to: the question on closing open, or the save chosen there (made,
    /// confirmed, written, or in Save in another format over the page).
    pub(crate) fn on_the_way_out(&self) -> bool {
        self.leaving || self.closing || self.preparing || self.ready.is_some() || self.saving_as
    }

    /// The Resize window is open: it has fields to type in.
    pub(crate) fn resizing(&self) -> bool {
        self.resizing.is_some()
    }

    /// Its picture is read and shown (tests).
    #[cfg(test)]
    pub(crate) fn read(&self) -> bool {
        matches!(self.original, Some(Ok(_)))
    }

    /// The tool in use (tests).
    #[cfg(test)]
    pub(crate) fn tool(&self) -> Tool {
        self.tool
    }

    /// Anything not saved yet.
    fn changed(&self) -> bool {
        self.history.as_ref().is_some_and(|h| h.changed() || self.doc != *h.doc())
    }

    /// The style a new object of `kind` starts with.
    fn style(&self, kind: Kind) -> Style {
        let first = default_style(kind, self.long());
        // Letters of no size: a style kept before they had one.
        self.styles.iter().find(|(k, _)| *k == kind).map_or(first, |(_, s)| Style { letters: if s.letters > 0.0 { s.letters } else { first.letters }, ..*s })
    }

    fn remember(&mut self, kind: Kind, style: Style) {
        if self.style(kind) != style {
            self.styles.retain(|(k, _)| *k != kind);
            self.styles.push((kind, style));
            self.styles_changed = true;
        }
    }

    /// After undo or redo, to `doc`: the controls that mirror the document follow it. The object
    /// selected stays so where the step puts it, as when Undo takes it back from the front (#421);
    /// else the same place, if there is still one.
    fn jumped(&mut self, doc: Doc) {
        self.hold = None;
        let was = self.selected.and_then(|i| self.doc.objects.get(i)).and_then(|o| doc.objects.iter().position(|d| d == o));
        self.doc = doc;
        self.selected = was.or(self.selected).filter(|&i| i < self.doc.objects.len());
        self.transparent = self.doc.fill.is_none();
        if let Some([r, g, b]) = self.doc.fill {
            self.color = Color32::from_rgb(r, g, b);
        }
        self.lenses_again();
    }

    /// Esc, one thing at a time (Esc after placing a text closed the page): the
    /// eyedropper or a drag stops (`cancel_drag`), a text being typed or just placed is done (and goes if empty),
    /// the selection goes. `false` when there was nothing of it: Esc closes the page then.
    fn escape(&mut self) -> bool {
        if std::mem::take(&mut self.picking) {
            return true;
        }
        // Only what the drag did goes back (audit 5.6).
        if self.cancel_drag() {
            return true;
        }
        if self.marquee.take().is_some() {
            return true;
        }
        let Some(i) = self.selected.take() else { return false };
        self.focus_text = false;
        if let Some(Shape::Text { text, .. }) = self.doc.objects.get(i).map(|o| &o.shape)
            && text.trim().is_empty()
        {
            self.doc.objects.remove(i);
        }
        true
    }

    /// The texts left empty go (the selection follows the objects that stay).
    fn drop_empty_texts(&mut self) {
        while let Some(i) = self.doc.objects.iter().position(|o| matches!(&o.shape, Shape::Text { text, .. } if text.trim().is_empty())) {
            self.doc.objects.remove(i);
            self.selected = self.selected.filter(|&s| s != i).map(|s| if s > i { s - 1 } else { s });
        }
    }

    /// A tool of the toolbar (or its key): changing tool lets go of the selection (but for Select).
    fn choose(&mut self, tool: Tool) {
        if tool == self.tool {
            return;
        }
        // Rotate and crop shows all of the image, the others the result.
        if (tool == Tool::Crop) != (self.tool == Tool::Crop) {
            self.view = None;
        }
        if tool == Tool::Crop {
            self.before_crop = self.tool;
        }
        // The text being typed is done, as in the photo editors.
        self.editing = None;
        if tool != Tool::Marquee {
            self.marquee = None;
        }
        self.tool = tool;
        if tool != Tool::Select {
            self.selected = None;
        }
        self.hold = None;
    }

    /// Rotate and crop's Apply (or Enter): back to the tool before, which shows the result.
    fn apply_crop(&mut self) {
        let back = self.before_crop;
        self.choose(back);
    }

    /// A quarter turn: the document turns, objects and crop with it (`Doc::turned`).
    fn turn(&mut self, op: crate::transform::Op) {
        self.doc.turned(op);
        self.view = None;
        self.refit();
    }

    /// Zoom in or out around the middle of the view.
    fn zoom(&mut self, factor: f32) {
        let (at, k) = self.shown;
        self.view = Some((at, (k * factor).clamp(ZOOM_LEAST, ZOOM_MOST)));
    }

    /// The zoom typed or set with the slider of the status bar (#152), in pixels of the screen
    /// per pixel of the image at `ppp` pixels per point: around the middle of the view.
    fn zoom_to(&mut self, zoom: f32, ppp: f32) {
        let (at, _) = self.shown;
        self.view = Some((at, (zoom / ppp).clamp(ZOOM_LEAST, ZOOM_MOST)));
    }

    fn undo(&mut self) {
        let Some(h) = &mut self.history else { return };
        h.push_if_changed(&self.doc);
        h.undo();
        let doc = h.doc().clone();
        self.jumped(doc);
    }

    fn redo(&mut self) {
        let Some(h) = &mut self.history else { return };
        h.push_if_changed(&self.doc);
        h.redo();
        let doc = h.doc().clone();
        self.jumped(doc);
    }
}

/// Where each kind of object starts the first time: red lines a 250th of the long side (at least
/// 2 pixels), letters a 25th, the highlighter yellow multiplied in full (`Style::highlighter`),
/// the cover box black.
fn default_style(kind: Kind, long: f32) -> Style {
    let width = (long / 250.0).round().max(2.0);
    match kind {
        Kind::Highlight => Style::highlighter(),
        Kind::Cover => Style { color: [0, 0, 0], width, ..Style::default() },
        Kind::Text => Style { width: (long / 25.0).round().max(8.0), ..Style::default() },
        Kind::Step => Style { width: (long / 20.0).round().max(16.0), ..Style::default() },
        Kind::Stamp => Style { color: [46, 160, 67], width: (long / 12.0).round().max(24.0), ..Style::default() },
        Kind::Spotlight => Style { opacity: 0.6, ..Style::default() },
        Kind::Lens => Style { color: [255, 255, 255], width, round: true, zoom: 2, ..Style::default() },
        Kind::Bubble => Style { color: [0, 0, 0], width, fill: Some([255, 255, 255]), letters: (long / 30.0).round().max(8.0), ..Style::default() },
        _ => Style { width, ..Style::default() },
    }
}

/// What the buttons of the bars (or their keys) asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    Save,
    SaveAs,
    Overwrite,
    Close,
    /// The Options, from the menu of Save copy's arrow: no menu bar over the editor (TD23).
    Options,
}

impl App {
    /// Drawn in place of the whole interface, as "Save in another format": the tools at the top,
    /// the properties under them, the status at the bottom, the image in the middle.
    pub(crate) fn edit_page(&mut self, ui: &mut egui::Ui) {
        let Some(mut w) = self.editor.take() else { return };
        // Drawn again under Save in another format: it was closed without saving.
        if std::mem::take(&mut w.saving_as) {
            log!("edit: back from Save as…, the changes kept");
        }
        let busy = ui.ctx().egui_wants_keyboard_input() || w.hold.is_some() || w.picking;
        let mut open = !crate::theme::close_asked(ui);
        // The window's ✕ during a drag or while typing: it stops only that.
        if !open && busy {
            open = true;
            w.escape();
        } else if !open {
            // With "goes back to the grid" off EyeCanSee closes too, once the page has
            // (`quit_after_editor`), after the question below if something is not saved.
            use crate::window_close::{Page, Step, on_close};
            let close = on_close(self.step_back(), Page::Editor, w.changed());
            if close.step == Step::Quit {
                self.ending.quit_after_editor = Some(close.ask);
            }
        }
        // With a question open (save, leave, Resize) Esc is its Cancel, not the page's.
        // While the zoom is typed in the status bar, Esc is the field's.
        if !w.asking() && !crate::zoom_bar::typing(ui.ctx(), ZOOM_SALT) && ui.input(|i| i.key_pressed(egui::Key::Escape)) && !w.escape() {
            open = false;
        }
        self.editor_waits(&mut w);
        self.edit_work(ui.ctx(), &mut w);
        w.follow_size(ui.ctx());
        let tex = match &w.original {
            Some(Ok((_, tex, _))) => Some(tex.clone()),
            _ => None,
        };
        if let Some(tex) = tex {
            open &= !self.edit_page_shown(ui, &mut w, tex);
        } else if let Some(e) = self.edit_unreadable(&w) {
            // As Close at once, the message in the bar (a whole page for one line, Piero 20/11).
            self.error = Some(e);
            open = false;
        } else {
            open &= self.edit_not_ready(ui, &w);
            open &= self.big_picture_page(ui.ctx(), &mut w.original, (&w.path, w.asked, Some(w.at)), true);
        }
        // Closing (Esc, ✕, Close) with changes not saved: asked first.
        if !open && w.changed() && w.ready.is_none() {
            w.leaving = true;
            open = true;
        }
        open &= self.edit_leave(ui.ctx(), &mut w);
        self.edit_confirm(ui.ctx(), &mut w);
        if open {
            self.editor = Some(w);
        } else {
            log!("edit: page closed, viewing {:?}", self.viewing);
            self.select_saved();
        }
    }

    /// Why the picture cannot be edited, when it could not be read and nothing was changed: the
    /// page closes and says it in the bar. Not when it is too large (`big_picture_page` asks).
    fn edit_unreadable(&self, w: &Window) -> Option<String> {
        let Some(Err(e)) = &w.original else { return None };
        if w.changed() || crate::view_memory::need_of(e).is_some() {
            return None;
        }
        // Without the Markdown of the message windows: the bar showed its asterisks.
        let animated = || crate::save_dialogs::plain(&self.i18n.t_args("edit-animated", &[("name", source::name(&w.path))]));
        Some(if e == ANIMATED { animated() } else { self.i18n.cannot_load(source::name(&w.path), e) })
    }

    /// The image being read, or why it cannot be edited, with Close; `false` once Close is clicked.
    fn edit_not_ready(&self, ui: &mut egui::Ui, w: &Window) -> bool {
        egui::Frame::central_panel(ui.style()).show(ui, |ui| self.not_ready_inside(ui, w)).inner
    }

    fn not_ready_inside(&self, ui: &mut egui::Ui, w: &Window) -> bool {
        // The whole page: the frame was only as tall as its lines, the rest of it left bare
        // (half the window white, half black, while loading).
        ui.set_min_size(ui.available_size());
        let mut open = true;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                open = !ui.add(crate::icons::button(ui, crate::icons::Line::Close)).on_hover_text(format!("{} (Esc)", self.i18n.t("rc-close"))).clicked();
            });
        });
        match &w.original {
            // Too large for the memory: the question is over the page (`edit_page`).
            Some(Err(e)) if crate::view_memory::need_of(e).is_some() => {}
            Some(Err(e)) if e == ANIMATED => {
                crate::error_bar::inline(ui, &crate::save_dialogs::plain(&self.i18n.t_args("edit-animated", &[("name", source::name(&w.path))])));
            }
            Some(Err(e)) => {
                crate::error_bar::inline(ui, &self.i18n.cannot_load(source::name(&w.path), e));
            }
            _ => {
                crate::theme::loading(ui, self.i18n.t("loading-file"), None);
            }
        }
        open
    }

    /// End of the frame: an operation over (no button held, no field typed in, no drag) becomes a
    /// step of the history; a text left empty goes; the styles changed are kept in the settings.
    fn settle(&mut self, ctx: &egui::Context, w: &mut Window) {
        // The fonts tried while the list is open are not steps of the history.
        let busy = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input() || w.focus_text || w.hold.is_some() || w.drag.is_some() || w.font_preview.is_some();
        if busy {
            return;
        }
        w.drop_empty_texts();
        if let Some(h) = &mut w.history {
            h.push_if_changed(&w.doc);
        }
        if std::mem::take(&mut w.styles_changed) {
            let long = w.long();
            self.settings.edit_styles = w.styles.iter().map(|(k, s)| (*k, Style { width: s.width / long, letters: s.letters / long, ..*s })).collect();
            self.settings.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The properties bar keeps its tallest height while the window keeps its width (#164): a
    /// tool with fewer rows after a taller one does not move the picture back up; a new width
    /// measures again.
    #[test]
    fn props_bar_keeps_its_height() {
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Select);
        assert_eq!(w.props_floor(1280.0, Some(60.0)), 60.0);
        assert_eq!(w.props_floor(1280.0, Some(90.0)), 90.0);
        assert_eq!(w.props_floor(1280.0, Some(60.0)), 90.0);
        assert_eq!(w.props_floor(1280.0, None), 90.0);
        assert_eq!(w.props_floor(1600.0, None), 0.0);
        assert_eq!(w.props_floor(1600.0, Some(60.0)), 60.0);
    }

    /// An object brought to the front and the step undone: the same object is selected, at its
    /// place again, not the one now last (#421); redone, it is followed to the front.
    #[test]
    fn undo_keeps_the_object_selected() {
        let mut w = Window::new("p/a.png".into(), Default::default(), Tool::Select);
        w.doc = Doc::new(64, 48, None);
        w.doc.objects = (0..3).map(|x| Obj { shape: Shape::Line(Pt::new(x as f32, 0.0), Pt::new(9.0, 9.0), None), style: Style::default() }).collect();
        w.history = Some(History::new(w.doc.clone()));
        let first = w.doc.objects[0].clone();
        w.selected = crate::edit::layers::restack(&mut w.doc.objects, 0, true);
        assert_eq!(w.selected, Some(2));
        w.undo();
        assert_eq!((w.selected, &w.doc.objects[0]), (Some(0), &first));
        w.redo();
        assert_eq!((w.selected, &w.doc.objects[2]), (Some(2), &first));
        // An object changed by the step: its place stays selected.
        w.doc.objects[1].style.width += 1.0;
        w.selected = Some(1);
        w.undo();
        assert_eq!(w.selected, Some(1));
    }
}
