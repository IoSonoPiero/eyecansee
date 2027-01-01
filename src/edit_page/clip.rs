//! The editor's clipboard and eyedropper: Copy (the result, or the part chosen with Selection),
//! Cut, Paste (an object copied, `dup`; the part, or an image from another program, as a patch), the colour the screen's
//! eyedropper took. Moved from `edit_page.rs` on 2026-11-05, unchanged.

use eframe::egui::{self, ColorImage};

use super::Tool;
use crate::App;
use crate::actions::Act;
use crate::edit::doc::{Obj, Pt, Shape, Style};

/// The pixels a side a part is copied with at most (`edit-part-copied-reduced` says the number).
const MOST_SIDE: u32 = 8000;

impl App {
    /// Copy (and Ctrl+C without an object selected, `edit_copy_key`): the result at full size, made in the background (`Msg::EditCopy`); with
    /// Selection, the part chosen (kept for Paste, and in the clipboard for other programs).
    pub(crate) fn edit_copy(&mut self, ctx: &egui::Context) {
        if self.copy_part(ctx, false) {
            return;
        }
        let blind = (self.copy_image.blind)();
        let Some(w) = &mut self.editor else { return };
        let Some(original) = w.photo() else { return };
        if w.copying {
            return;
        }
        w.copying = true;
        // Ctrl+V pastes the last thing copied: the object kept goes (`edit::dup`).
        self.edit_held = None;
        let (doc, tx, ctx, asked) = (w.doc.clone(), self.tx.clone(), ctx.clone(), w.asked);
        let size = watch_size(w, blind);
        crate::logging::spawn_named("edit-copy", move || {
            // A fault while it is made is said, not a Copy greyed out for ever (audit 5.15).
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::edit::save::result(&doc, &original, &crate::decode::usvg_options())));
            let r = made.map_err(|p| super::fault_text(p.as_ref())).map(|img| {
                if let Some(size) = size {
                    let too_large = |i: &image::RgbaImage| crate::edit::clip_limit::too_large(i.as_raw(), i.width(), i.height());
                    if let Some(n) = img.as_rgba8().map_or_else(|| too_large(&img.to_rgba8()), too_large) {
                        let _ = size.send(n);
                    }
                }
                crate::decode::to_color_image(img)
            });
            if tx.send(crate::loader::Msg::EditCopy(asked, r)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// The screen's eyedropper answered the page `asked`: the colour goes to where it was asked for
    /// (`Window::take_colour`), to the colours taken alone when that page is closed; or why there is none.
    pub(crate) fn on_edit_picked(&mut self, ctx: &egui::Context, asked: u64, r: Result<[u8; 3], String>) {
        let aim = self.editor.as_mut().filter(|w| w.asked == asked).and_then(|w| w.screen_picking.take());
        match (r, &mut self.editor) {
            (Ok(c), Some(w)) => w.take_colour(ctx, c, aim),
            (Ok(c), None) => {
                super::picked::copy_hex(ctx, c);
                super::taken::push(&mut self.settings.edit_colours, c);
                self.settings.save();
            }
            (Err(e), Some(_)) if e != "cancelled" => {
                // In the error bar, to close and to copy, as every error: it was a note in the status
                // bar that went after six seconds.
                log!("eyedropper: ERROR {e}");
                self.error = Some(self.i18n.told_inside("edit-pick-failed", &e));
            }
            (Err(_), _) => {}
        }
    }

    /// The part chosen with Selection copied as it is seen: the photo with the filters, the
    /// highlighters, the objects drawn and the cover boxes (it was the photo alone: user,
    /// 2026-11-06), as a magnifier of 1× with its objects makes it. Made in a thread aside from
    /// the document as it is now (audit 5.14: up to 8000 × 8000, the window still meanwhile), the
    /// clipboard and Paste have it once it comes (`part_copied`). `false` when there is none.
    /// Of a `cut` by our own source, `Aside::cut` is the part until it is covered.
    fn copy_part(&mut self, ctx: &egui::Context, cut: bool) -> bool {
        let blind = (self.copy_image.blind)();
        let Some(w) = &mut self.editor else { return false };
        let (Some(area), Some(photo)) = (w.marquee, w.photo()) else { return false };
        // Being cut already: its image is on its way.
        if w.aside.cut == Some(area) {
            return true;
        }
        let cut = (cut && blind).then_some(area);
        let (area, doc) = (w.doc.on_pixels(area, w.upright()), w.doc.clone());
        let size = watch_size(w, blind);
        (w.aside.copying_part, w.aside.cut) = (true, cut);
        self.edit_held = None;
        w.aside(ctx, "edit-copy-part", super::work::Job::Part, move || {
            let pixels = part_pixels(&doc, &photo, &area);
            let img = pixels.image();
            if let Some(size) = size
                && let Some(n) = crate::edit::clip_limit::too_large(img.as_raw(), img.width(), img.height())
            {
                let _ = size.send(n);
            }
            let shown = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            super::work::Done::Part(area, pixels, shown, cut)
        });
        true
    }

    /// The part copied (`copy_part`) came: in the clipboard, kept for Paste, and pasted when a
    /// Paste waited for it.
    pub(super) fn part_copied(&mut self, ctx: &egui::Context, w: &mut super::Window, (area, pixels, shown): (crate::edit::doc::Area, crate::edit::doc::Pixels, ColorImage), cut: Option<crate::edit::doc::Area>) {
        let note = if area.w.max(area.h).round() > MOST_SIDE as f32 { "edit-part-copied-reduced" } else { "edit-part-copied" };
        let asked = w.asked;
        if self.copy_out(ctx, shown, Some(&mut *w), (asked, note, cut)) {
            w.note = Some((self.i18n.t(note), ctx.input(|i| i.time) + 4.0));
        }
        w.clip = Some((area, pixels));
        w.aside.copying_part = false;
        w.paste_waiting();
    }

    /// Ctrl+X or Cut: the part copied, then covered with the colour of the empty corners (white
    /// without one); a cover box, so nothing of it is left in the saved file. By our own source it
    /// is covered once the clipboard has it (`edit_copy_back`), and stays if it never does.
    pub(crate) fn edit_cut(&mut self, ctx: &egui::Context) {
        if !self.copy_part(ctx, true) {
            return;
        }
        let Some(w) = &mut self.editor else { return };
        if w.aside.cut.is_none()
            && let Some(area) = w.marquee
        {
            w.cover(area);
        }
    }

    /// The editor's copy, cut and paste among the window's events (Ctrl+C, X, V and the system's
    /// keys), taken out of them. A Ctrl+V that brought nothing is a paste too, so it says why: with
    /// an empty clipboard, or one that could not be read, egui sends no paste, only V let go,
    /// without Ctrl when it went up first; not after Win (Win + V, `clip_event`).
    pub(crate) fn edit_clip_events(&mut self, events: &mut Vec<egui::Event>) -> Option<Act> {
        let w = self.editor.as_mut()?;
        let mut act = None;
        events.retain(|e| {
            let (a, keep) = clip_event(e, &mut w.ctrl_v);
            act = a.or(act.take());
            keep
        });
        act
    }

    /// Ctrl+V or Paste: an object copied (`paste_object`); else the part copied, as a patch a
    /// little aside of where it was; without one,
    /// an image from the clipboard of another program, in the middle of the result, at most 80% of
    /// it. Selected, with Select chosen to move it. Nothing to paste: a note says so (it was
    /// silent, as when the clipboard holds text).
    pub(crate) fn edit_paste(&mut self, ctx: &egui::Context, img: Option<std::sync::Arc<ColorImage>>) {
        // Not before the image is read: the document starts with it.
        let Some(w) = self.editor.as_mut().filter(|w| w.history.is_some()) else { return };
        let img = img.filter(|i| !i.resolution().contains(&0));
        // The part being copied, or cut: the clipboard does not have it yet, the Paste waits for it.
        if w.aside.copying_part || w.aside.cut.is_some() {
            w.aside.paste_after = true;
            return;
        }
        if self.paste_object(img.as_deref()) {
            return;
        }
        let Some(w) = &mut self.editor else { return };
        let (area, pixels) = match (w.clip_patch(img.as_deref()), img) {
            (Some(patch), _) => patch,
            (None, Some(img)) => {
                let [iw, ih] = img.resolution();
                if !crate::edit::resize::fits(iw, ih) {
                    let (max, mp) = (crate::edit::resize::MAX_SIDE.to_string(), (crate::new_image::MAX_PIXELS / 1_000_000).to_string());
                    self.error = Some(self.i18n.t_args("edit-paste-too-big", &[("w", &iw.to_string()), ("h", &ih.to_string()), ("max", &max), ("mp", &mp)]));
                    return;
                }
                // Its pixels made aside (audit 5.14: up to 200 megapixels), and the PNG that draws
                // them, which the first frame drawing it made (audit 5.12); the patch once they come.
                w.aside(ctx, "edit-paste", super::work::Job::Paste, move || {
                    let pixels = patch_pixels(&img);
                    pixels.as_ref().map(crate::edit::doc::Pixels::png_base64);
                    super::work::Done::Pasted(pixels)
                });
                return;
            }
            (None, None) => {
                w.note = Some((self.i18n.t("edit-paste-none"), ctx.input(|i| i.time) + 4.0));
                return;
            }
        };
        w.put_patch(area, pixels);
    }

    /// The result copied for the page `asked` (`edit_copy`): on the clipboard also once that page is
    /// closed; the note, and what waited for it, only of that page.
    pub(crate) fn on_edit_copy(&mut self, ctx: &egui::Context, asked: u64, r: Result<ColorImage, String>) {
        let mut open = self.editor.take();
        let mut page = open.as_mut().filter(|w| w.asked == asked);
        if let Some(w) = &mut page {
            w.copying = false;
        }
        match r {
            Ok(img) => {
                // A part cut whose image this one takes the place of stays.
                if let Some(w) = &mut page {
                    w.aside.cut = None;
                }
                if self.copy_out(ctx, img, page.as_deref_mut(), (asked, "edit-copied", None))
                    && let Some(w) = page
                {
                    w.note = Some((self.i18n.t("edit-copied"), ctx.input(|i| i.time) + 4.0));
                }
            }
            Err(e) => {
                log!("edit: copy failed: {e}");
                self.error = Some(super::result_failed(&self.i18n, &e));
            }
        }
        self.editor = open;
    }
}

impl super::Window {
    /// The part copied as a patch a little aside of where it was; none when `img`, the image in
    /// the clipboard, is of another size: copied elsewhere after the part, it wins.
    fn clip_patch(&self, img: Option<&ColorImage>) -> Option<(crate::edit::doc::Area, crate::edit::doc::Pixels)> {
        let (a, p) = self.clip.as_ref().filter(|(_, p)| img.is_none_or(|i| i.resolution() == [p.image().width() as usize, p.image().height() as usize]))?;
        let step = self.long() / 40.0;
        Some((crate::edit::doc::Area { centre: Pt::new(a.centre.x + step, a.centre.y + step), ..*a }, p.clone()))
    }

    /// The part cut, `area`, covered.
    pub(super) fn cover(&mut self, area: crate::edit::doc::Area) {
        if self.marquee == Some(area) {
            self.marquee = None;
        }
        let color = self.doc.fill.unwrap_or([255, 255, 255]);
        self.doc.objects.push(Obj { shape: Shape::Cover(area), style: Style { color, ..Style::default() } });
    }

    /// The Paste that waited for the part (`edit_paste`), if one did; for a part cut once it is
    /// covered, or the patch would end under the cover.
    pub(super) fn paste_waiting(&mut self) {
        if !self.aside.copying_part
            && self.aside.cut.is_none()
            && std::mem::take(&mut self.aside.paste_after)
            && let Some((area, pixels)) = self.clip_patch(None)
        {
            self.put_patch(area, pixels);
        }
    }

    /// A patch pasted: selected, with Select chosen to move it.
    fn put_patch(&mut self, area: crate::edit::doc::Area, pixels: crate::edit::doc::Pixels) {
        self.doc.objects.push(Obj { shape: Shape::Patch { area, pixels, mirrored: false }, style: Style::default() });
        self.selected = Some(self.doc.objects.len() - 1);
        self.choose(Tool::Select);
        self.marquee = None;
    }
}

/// The part `area` of `doc` as it is seen, on `photo`.
fn part_pixels(doc: &crate::edit::doc::Doc, photo: &crate::encode::Original, area: &crate::edit::doc::Area) -> crate::edit::doc::Pixels {
    // The photo at the document's size, also while it is resampled (`follow_size`).
    let photo = crate::edit::resize::at_size(photo, doc.scale);
    let made = crate::edit::photo::filtered_under(doc, &photo.image, area);
    let filtered: Vec<crate::edit::photo::Filtered> = made.iter().map(|(a, at, p)| (*a, *at, p)).collect();
    let fonts = crate::decode::usvg_options();
    crate::edit::doc::Pixels::new(crate::edit::photo::lens(doc, &photo.image, area, (1.0, MOST_SIDE), &filtered, Some((&doc.objects, &fonts))))
}

/// The pixels of an image from the clipboard of another program, for a patch. `None` for one
/// larger than the editor takes (audit 5.10).
fn patch_pixels(img: &ColorImage) -> Option<crate::edit::doc::Pixels> {
    if !crate::edit::resize::fits(img.resolution()[0], img.resolution()[1]) {
        return None;
    }
    Some(crate::edit::doc::Pixels::new(crate::frames::unmultiplied(img)))
}

impl super::Window {
    /// The pixels of an image of another program came (`patch_pixels`): a patch in the middle of
    /// the result, at most 80% of it, upright on the screen.
    pub(super) fn pasted_in(&mut self, pixels: crate::edit::doc::Pixels) {
        let (pw, ph) = (pixels.image().width() as f32, pixels.image().height() as f32);
        let c = self.doc.crop;
        let k = (0.8 * c.w / pw).min(0.8 * c.h / ph).min(1.0);
        let centre = crate::edit::geom::turned(Pt::new(c.cx, c.cy), -self.doc.angle);
        self.put_patch(crate::edit::doc::Area { centre, w: pw * k, h: ph * k, rot: -self.doc.angle }, pixels);
    }
}

/// On X11, where other programs get at most about 16 MB of a copy (`clip_limit`), where to send its
/// size when it is over: the status bar says it. Our own source has no such limit (`blind`,
/// `own_source`).
fn watch_size(w: &mut super::Window, blind: bool) -> Option<std::sync::mpsc::Sender<usize>> {
    w.too_big = None;
    if blind || !crate::edit::clip_limit::through_x11() {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    w.too_big = Some(rx);
    Some(tx)
}

/// Where the V key is for the editor's Ctrl+V (`clip_event`).
#[derive(Default)]
pub(super) struct CtrlV {
    /// A press of V reached the editor and V is not let go yet. `clip_keys` leaves no press
    /// for Ctrl+V (it is a paste: `Paste`, `PasteImage` or nothing), so V let go without one
    /// was a Ctrl+V, also when Ctrl went up first (P101W, Piero: Ctrl and V pressed quickly).
    down: bool,
    /// The clipboard gave something since V was last let go.
    pasted: bool,
    /// Win went down after the last Ctrl: Windows keeps the press of V for Win + V (its history of
    /// the clipboard), and egui-winit puts no Win in the modifiers off the Mac, so that V let go is
    /// no Ctrl+V.
    win: bool,
}

/// What one event of the window does in the editor, and whether it stays for the others. A
/// Ctrl+V pastes once: at its `Paste` or `PasteImage`, else (nothing on the clipboard, or nothing
/// read) when V is let go, with Ctrl still down or without its press seen and with no Win pressed
/// after the last Ctrl.
fn clip_event(e: &egui::Event, v: &mut CtrlV) -> (Option<Act>, bool) {
    match e {
        egui::Event::Copy => (Some(Act::EditCopyKey), false),
        egui::Event::Cut => (Some(Act::EditCut), false),
        egui::Event::Paste(_) => {
            v.pasted = true;
            (Some(Act::EditPaste(None)), false)
        }
        egui::Event::PasteImage(img) => {
            v.pasted = true;
            (Some(Act::EditPaste(Some(img.clone()))), false)
        }
        egui::Event::Key { key: egui::Key::V, pressed: true, .. } => {
            v.down = true;
            (None, true)
        }
        egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. } => {
            let (seen, pasted) = (std::mem::take(&mut v.down), std::mem::take(&mut v.pasted));
            (((modifiers.command || (!seen && !v.win)) && !pasted).then_some(Act::EditPaste(None)), true)
        }
        egui::Event::Key { key: egui::Key::SuperLeft | egui::Key::SuperRight, pressed: true, .. } => {
            v.win = true;
            (None, true)
        }
        egui::Event::Key { key: egui::Key::ControlLeft | egui::Key::ControlRight, pressed: true, .. } => {
            v.win = false;
            (None, true)
        }
        egui::Event::ModifiersChanged(m) if m.command => {
            v.win = false;
            (None, true)
        }
        _ => (None, true),
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Key, Modifiers};

    use super::*;

    fn v_up(modifiers: Modifiers) -> Event {
        Event::Key { key: Key::V, physical_key: None, pressed: false, repeat: false, modifiers }
    }

    fn v_down(modifiers: Modifiers) -> Event {
        Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// Ctrl+V with an image pastes it once, the image with it; with nothing on the clipboard (no
    /// paste event, only V let go) it is a paste of nothing, which says so, with Ctrl let go
    /// before V or after; V alone is not. `clip_keys` leaves no press of V for Ctrl+V.
    #[test]
    fn paste_of_nothing_is_seen() {
        let img = std::sync::Arc::new(ColorImage::filled([2, 1], egui::Color32::RED));
        let mut v = CtrlV::default();
        let (a, keep) = clip_event(&Event::PasteImage(img), &mut v);
        assert!(matches!(&a, Some(Act::EditPaste(Some(i))) if i.resolution() == [2, 1]) && !keep, "the image with the paste");
        assert!(matches!(clip_event(&v_up(Modifiers::COMMAND), &mut v), (None, true)));
        // Nothing on the clipboard: Ctrl let go after V, then before it (P101W).
        assert!(matches!(clip_event(&v_up(Modifiers::COMMAND), &mut v), (Some(Act::EditPaste(None)), true)));
        assert!(matches!(clip_event(&v_up(Modifiers::NONE), &mut v), (Some(Act::EditPaste(None)), true)));
        // V alone.
        assert!(matches!(clip_event(&v_down(Modifiers::NONE), &mut v), (None, true)));
        assert!(matches!(clip_event(&v_up(Modifiers::NONE), &mut v), (None, true)));
        // Text, Ctrl let go before V and after: once.
        for up in [Modifiers::NONE, Modifiers::COMMAND] {
            assert!(matches!(clip_event(&Event::Paste("text".into()), &mut v), (Some(Act::EditPaste(None)), false)));
            assert!(matches!(clip_event(&v_up(up), &mut v), (None, true)), "pasted twice, {up:?}");
        }
    }

    /// V held down alone (the presses the keyboard repeats) and let go: no paste. Then two quick
    /// Ctrl+V with nothing on the clipboard: two pastes.
    #[test]
    fn v_held_alone_pastes_nothing() {
        let mut v = CtrlV::default();
        let held = Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE };
        for e in [v_down(Modifiers::NONE), held.clone(), held] {
            assert!(matches!(clip_event(&e, &mut v), (None, true)));
        }
        assert!(matches!(clip_event(&v_up(Modifiers::NONE), &mut v), (None, true)));
        let quick = (0..2).filter(|_| matches!(clip_event(&v_up(Modifiers::NONE), &mut v), (Some(Act::EditPaste(None)), true))).count();
        assert_eq!(quick, 2);
    }

    fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers }
    }

    /// Win + V (Windows 11): Windows keeps the press of V, the editor sees only V let go, with no
    /// Ctrl (egui-winit puts no Win in the modifiers off the Mac): no paste, with Win let go after
    /// V or before. A quick Ctrl+V after it still pastes once.
    #[test]
    fn win_v_pastes_nothing() {
        let mut v = CtrlV::default();
        let pastes = |events: Vec<Event>, v: &mut CtrlV| events.iter().filter(|e| matches!(clip_event(e, v).0, Some(Act::EditPaste(None)))).count();
        let win = |down: bool| key(Key::SuperLeft, down, Modifiers::NONE);
        let after = pastes(vec![Event::ModifiersChanged(Modifiers::NONE), win(true), v_up(Modifiers::NONE), win(false)], &mut v);
        let before = pastes(vec![win(true), win(false), v_up(Modifiers::NONE)], &mut v);
        let ctrl = |down: bool| {
            let mods = if down { Modifiers::COMMAND } else { Modifiers::NONE };
            [Event::ModifiersChanged(mods), key(Key::ControlLeft, down, mods)]
        };
        let quick: Vec<Event> = ctrl(true).into_iter().chain(ctrl(false)).chain([v_up(Modifiers::NONE)]).collect();
        let quick = pastes(quick, &mut v);
        // Ctrl seen by the change of the modifiers alone, or by its key alone.
        let by_mods = pastes(vec![win(true), win(false), Event::ModifiersChanged(Modifiers::COMMAND), Event::ModifiersChanged(Modifiers::NONE), v_up(Modifiers::NONE)], &mut v);
        let by_key = pastes(vec![win(true), win(false), key(Key::ControlRight, true, Modifiers::NONE), v_up(Modifiers::NONE)], &mut v);
        assert_eq!((after, before, quick, by_mods, by_key), (0, 0, 1, 1, 1), "Win + V (Win up after V, before), then quick Ctrl + V");
    }

    /// C9-21: Ctrl + V from the keyboard with an image on the clipboard pastes it once, V let go after
    /// it included, and the clipboard is read once, also when it holds the image copied in the viewer.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_v_from_the_keyboard_pastes_an_image_once() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::ctrl_v_from_the_keyboard_pastes_an_image_once") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("ctrl-v-image"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        let reads = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = reads.clone();
        h.app.copy_image.clipboard = Box::new(move |image| {
            seen.set(seen.get() + 1);
            image.then(|| Event::PasteImage(std::sync::Arc::new(ColorImage::filled([8, 6], egui::Color32::RED))))
        });
        (h.app.copy_image.own, h.app.copy_image.still) = (Some(1), || true);
        h.frame(vec![v_down(Modifiers::COMMAND)]);
        h.frame(vec![v_up(Modifiers::COMMAND)]);
        let objects = |a: &crate::App| a.editor.as_ref().unwrap().doc.objects.len();
        h.until(|a| objects(a) > 0, "the image pasted");
        for _ in 0..5 {
            h.frame(Vec::new());
        }
        assert_eq!((objects(&h.app), reads.get()), (1, 1), "objects pasted, times read");
        // While that image is going on the clipboard it is not read (D237): nothing to paste, said.
        h.app.copy_image.alone = true;
        h.app.copy_image.set_busy(true);
        h.frame(vec![v_down(Modifiers::COMMAND)]);
        h.frame(vec![v_up(Modifiers::COMMAND)]);
        assert_eq!((objects(&h.app), reads.get()), (1, 1), "read while the image goes on the clipboard");
    }

    /// FLACLI: with no clipboard for egui's reader, the PNG another program offers on Wayland, read by
    /// our own device, is pasted in the editor by Ctrl + V, once and at its size.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_png_from_our_own_device_is_pasted() {
        use crate::audit_family_1::{Harness, own_folder};
        use crate::drag_out::{wayland_clip, wayland_paste};
        if own_folder("edit_page::clip::tests::a_png_from_our_own_device_is_pasted") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("ctrl-v-own-device"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(8, 6, image::Rgba([255, 0, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        h.app.copy_image.clipboard = Box::new(move |image| {
            let ours = |image: bool| image.then(|| wayland_paste::pasted(wayland_clip::PNG, &png)).flatten();
            crate::clip_keys::system_first(Some(String::new()), image, || None, ours)
        });
        h.frame(vec![v_down(Modifiers::COMMAND)]);
        h.frame(vec![v_up(Modifiers::COMMAND)]);
        let sizes = |a: &crate::App| -> Vec<(u32, u32)> {
            let objects = &a.editor.as_ref().unwrap().doc.objects;
            objects.iter().filter_map(|o| if let Shape::Patch { pixels, .. } = &o.shape { Some((pixels.image().width(), pixels.image().height())) } else { None }).collect()
        };
        h.until(|a| !sizes(a).is_empty(), "the image pasted");
        for _ in 0..5 {
            h.frame(Vec::new());
        }
        assert_eq!(sizes(&h.app), [(8, 6)]);
    }

    /// P101W (Piero, Windows): an object copied, then Ctrl and V pressed almost together with
    /// nothing on the clipboard of the system. The press of Ctrl + V is taken for a paste, which
    /// gives nothing then; Ctrl was up before V, so V came let go without Ctrl: it pasted nothing.
    /// It pastes once, as Ctrl let go after V. V alone (the Select tool) pastes nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_quick_ctrl_v_pastes_the_object() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::a_quick_ctrl_v_pastes_the_object") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("ctrl-v-quick"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        let w = h.app.editor.as_mut().unwrap();
        let area = crate::edit::doc::Area { centre: Pt::new(0.0, 0.0), w: 40.0, h: 30.0, rot: 0.0 };
        w.doc.objects.push(Obj { shape: Shape::Rect(area), style: Style::default() });
        w.selected = Some(0);
        h.frame(vec![Event::Copy]);
        let objects = |h: &Harness| h.app.editor.as_ref().unwrap().doc.objects.len();
        // V alone, pressed and let go: the Select tool, no paste.
        h.frame(vec![v_down(Modifiers::NONE)]);
        h.frame(vec![v_up(Modifiers::NONE)]);
        h.frame(Vec::new());
        assert_eq!(objects(&h), 1, "V alone pasted");
        // Quick: the press taken (`clip_keys`), V let go after Ctrl.
        h.frame(vec![v_up(Modifiers::NONE)]);
        h.frame(Vec::new());
        assert_eq!(objects(&h), 2, "the quick Ctrl + V pasted nothing");
        // Slow: V let go with Ctrl still down.
        h.frame(vec![v_up(Modifiers::COMMAND)]);
        h.frame(Vec::new());
        assert_eq!(objects(&h), 3, "the slow Ctrl + V");
        // Win + V: Windows keeps the press of V, and Win is no modifier for egui-winit.
        let win = |down: bool| Event::Key { key: Key::SuperLeft, physical_key: Some(Key::SuperLeft), pressed: down, repeat: false, modifiers: Modifiers::NONE };
        h.frame(vec![win(true)]);
        h.frame(vec![v_up(Modifiers::NONE)]);
        h.frame(vec![win(false)]);
        h.frame(Vec::new());
        assert_eq!(objects(&h), 3, "Win + V pasted");
        // The keys of the bar of the menus (#322) take the press of V: its release is no paste.
        let alt = |down: bool| {
            let mods = if down { Modifiers::ALT } else { Modifiers::NONE };
            vec![Event::ModifiersChanged(mods), Event::Key { key: Key::AltLeft, physical_key: Some(Key::AltLeft), pressed: down, repeat: false, modifiers: mods }]
        };
        h.frame(alt(true));
        h.frame(vec![v_down(Modifiers::ALT), Event::Text("v".into()), v_up(Modifiers::ALT)]);
        h.frame(alt(false));
        h.key(Key::Escape);
        h.frame(Vec::new());
        h.key(Key::F10);
        h.frame(vec![v_down(Modifiers::NONE)]);
        h.frame(vec![v_up(Modifiers::NONE)]);
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert_eq!(objects(&h), 3, "Alt + V, or V with the bar lit, pasted");
    }

    /// Audit 5.14 (#295): Copy of the part chosen with Selection made it at full size (up to
    /// 8000 × 8000, a pixel at a time, with the objects) inside the frame, the window still
    /// meanwhile. The frame asks; the part comes from a thread aside, for Paste too.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_5_14_the_part_is_copied_aside() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::audit_5_14_the_part_is_copied_aside") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("five-fourteen-part"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Marquee);
        h.app.editor.as_mut().unwrap().marquee = Some(crate::edit::doc::Area { centre: Pt::new(0.0, 0.0), w: 100.0, h: 80.0, rot: 0.0 });
        crate::edit::photo::LENSES.with(|n| n.set(0));
        h.frame(vec![Event::Copy]);
        let made = crate::edit::photo::LENSES.with(|n| n.get());
        eprintln!("parts made in the frame of Copy: {made}");
        assert_eq!(made, 0, "the part made in the frame");
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.clip.is_some()), "the part copied");
        let w = h.app.editor.as_ref().unwrap();
        assert_eq!((w.clip.as_ref().unwrap().1.image().width(), w.note.is_some()), (100, true));
    }

    /// A Paste while the part is being copied waits for it, and pastes it once it comes: the
    /// clipboard still has what it had before (here an image of another size, which would win).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_waits_for_the_part_being_copied() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::a_paste_waits_for_the_part_being_copied") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("five-fourteen-paste-waits"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Marquee);
        h.app.editor.as_mut().unwrap().aside.copying_part = true;
        let before = std::sync::Arc::new(ColorImage::filled([7, 7], egui::Color32::RED));
        h.app.edit_paste(&h.ctx.clone(), Some(before));
        let mut w = h.app.editor.take().unwrap();
        assert!(w.doc.objects.is_empty() && w.aside.paste_after, "pasted what the clipboard had before");
        let area = crate::edit::doc::Area { centre: Pt::new(0.0, 0.0), w: 30.0, h: 20.0, rot: 0.0 };
        let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::new(30, 20));
        h.app.part_copied(&h.ctx.clone(), &mut w, (area, pixels, ColorImage::filled([30, 20], egui::Color32::RED)), None);
        let patch = w.doc.objects.last().and_then(|o| if let Shape::Patch { pixels, .. } = &o.shape { Some(pixels.image().width()) } else { None });
        assert_eq!((patch, w.selected, w.aside.copying_part), (Some(30), Some(0), false));
    }

    fn area(w: f32, h: f32) -> crate::edit::doc::Area {
        crate::edit::doc::Area { centre: Pt::new(0.0, 0.0), w, h, rot: 0.0 }
    }

    /// The part copied has the filters under it as sharp as the saved file: over a filter larger
    /// than its preview on the screen (1200 pixels) it came out softer, up to seven times on a photo.
    #[test]
    fn a_part_under_large_filters_is_as_in_the_file() {
        use crate::edit::filter::Filter;
        let photo = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(2400, 400, |x, y| image::Rgb([(x * 37 + y * 101) % 251, (x ^ y) * 13 % 256, x * y % 253].map(|v| v as u8))));
        let original = crate::encode::Original::with_meta(photo, &[]);
        let mut doc = crate::edit::doc::Doc::new(2400, 400, None);
        // One over the other: the second is made from the first.
        for (filter, amount) in [(Filter::Gray, 0.0), (Filter::Brightness, 20.0)] {
            doc.objects.push(Obj { shape: Shape::Filter { area: area(2400.0, 400.0), filter, amount, preview: Default::default() }, style: Style::default() });
        }
        let part = part_pixels(&doc, &original, &area(300.0, 200.0));
        let file = crate::edit::save::result(&doc, &original, &crate::decode::usvg_options()).to_rgba8();
        assert_eq!(part.image().dimensions(), (300, 200));
        for (x, y, p) in part.image().enumerate_pixels() {
            let f = file.get_pixel(x + 1050, y + 100);
            assert!(p.0.iter().zip(f.0).all(|(p, f)| p.abs_diff(f) <= 2), "at {x},{y}: copied {p:?}, file {f:?}");
        }
    }

    /// Reading again after the audit 0.80.0, R32.3: also on a photo with a side over 8000 pixels, under
    /// filters that take the pixels around, one turned, near their edges and those of the photo.
    #[test]
    fn a_part_of_a_very_wide_photo_is_as_in_the_file() {
        use crate::edit::filter::Filter;
        let photo = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(9000, 120, |x, y| image::Rgb([(x * 37 + y * 101) % 251, (x ^ y) * 13 % 256, x * y % 253].map(|v| v as u8))));
        let original = crate::encode::Original::with_meta(photo, &[]);
        let mut doc = crate::edit::doc::Doc::new(9000, 120, None);
        let filter = |area, filter, amount| Obj { shape: Shape::Filter { area, filter, amount, preview: Default::default() }, style: Style::default() };
        let at = |x: f32, w: f32, h: f32, rot: f32| crate::edit::doc::Area { centre: Pt::new(x, 0.0), w, h, rot };
        doc.objects = vec![filter(at(0.0, 9000.0, 120.0, 0.0), Filter::Gray, 0.0), filter(at(0.0, 8800.0, 100.0, 0.0), Filter::Blur, 3.0), filter(at(3010.0, 60.0, 40.0, 30.0), Filter::Sharpen, 2.0), filter(at(0.0, 9000.0, 120.0, 0.0), Filter::Brightness, 20.0)];
        let file = crate::edit::save::result(&doc, &original, &crate::decode::usvg_options()).to_rgba8();
        // The middle, over the turned one, the edge of the blur, the corner of the photo.
        for (x, y) in [(4400, 30), (7480, 30), (8860, 0), (0, 60)] {
            let area = crate::edit::doc::Area { centre: Pt::new(x as f32 + 70.0 - 4500.0, y as f32 + 30.0 - 60.0), w: 140.0, h: 60.0, rot: 0.0 };
            let part = part_pixels(&doc, &original, &area);
            assert_eq!(part.image().dimensions(), (140, 60));
            for (u, v, p) in part.image().enumerate_pixels() {
                let f = file.get_pixel(x + u, y + v);
                assert!(p.0.iter().zip(f.0).all(|(p, f)| p.abs_diff(f) <= 2), "at {x},{y} + {u},{v}: copied {p:?}, file {f:?}");
            }
        }
    }

    /// A part with a side over 8000 pixels is copied at 8000, and the status bar says so.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_part_copied_smaller_is_said() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::a_part_copied_smaller_is_said") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("part-reduced"));
        h.app.copy_image.blind = || false;
        for (side, id) in [(8000.0, "edit-part-copied"), (8001.0, "edit-part-copied-reduced")] {
            let mut w = super::super::Window::new("p/a.png".into(), Default::default(), Tool::Marquee);
            let pixels = crate::edit::doc::Pixels::new(image::RgbaImage::new(8, 1));
            h.app.part_copied(&h.ctx.clone(), &mut w, (area(10.0, side), pixels, ColorImage::filled([8, 1], egui::Color32::RED)), None);
            assert_eq!(w.note.map(|n| n.0), Some(h.app.i18n.t(id)), "{side}");
        }
    }

    /// Paste during a drag of Rotate and crop (the button still held) goes to Select: the drag is
    /// over, or it went on from there when Rotate and crop was chosen again.
    #[test]
    fn a_paste_ends_the_drag_of_the_crop() {
        let mut w = super::super::Window::new("p/a.png".into(), Default::default(), Tool::Crop);
        let at = egui::Pos2::ZERO;
        (w.drag, w.line_end) = (Some((super::super::Grab::Line, w.doc.crop, (egui::Vec2::ZERO, 1.0), at)), Some(at));
        w.put_patch(area(10.0, 10.0), crate::edit::doc::Pixels::new(image::RgbaImage::new(10, 10)));
        assert!(w.tool == Tool::Select && w.drag.is_none() && w.line_end.is_none());
    }

    /// The result copied comes once the page is closed, or another one is open: it goes on the
    /// clipboard all the same, and the page open now is left as it is.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_copy_of_the_page_before_is_still_copied() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::a_copy_of_the_page_before_is_still_copied") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("copy-page-before"));
        h.app.copy_image.blind = || false;
        let ctx = h.ctx.clone();
        let page = || super::super::Window::new("p/a.png".into(), Default::default(), Tool::Select);
        let before = page().asked;
        h.app.on_edit_copy(&ctx, before, Ok(ColorImage::filled([8, 6], egui::Color32::RED)));
        assert!(h.app.copy_image.editor.take().is_some(), "lost with its page");
        let mut now = page();
        (now.copying, now.aside.cut) = (true, Some(area(5.0, 5.0)));
        h.app.editor = Some(now);
        h.app.on_edit_copy(&ctx, before, Ok(ColorImage::filled([8, 6], egui::Color32::RED)));
        assert!(h.app.copy_image.editor.is_some());
        let w = h.app.editor.as_ref().unwrap();
        assert!(w.copying && w.aside.cut.is_some() && w.note.is_none(), "given to the page open now");
        let (asked, ok) = (w.asked, ColorImage::filled([8, 6], egui::Color32::RED));
        h.app.on_edit_copy(&ctx, asked, Ok(ok));
        let w = h.app.editor.as_ref().unwrap();
        assert!(!w.copying && w.aside.cut.is_none() && w.note.is_some(), "its own");
    }

    /// Paste before the image is read does nothing: the patch was lost once it came, and an Undo of
    /// it had nothing to go back to. An image with no pixels is nothing to paste.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn nothing_is_pasted_too_early_or_without_pixels() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::clip::tests::nothing_is_pasted_too_early_or_without_pixels") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("paste-early"));
        let ctx = h.ctx.clone();
        let image = |w: usize, h: usize| Some(std::sync::Arc::new(ColorImage::filled([w, h], egui::Color32::RED)));
        h.app.editor = Some(super::super::Window::new("p/a.png".into(), Default::default(), Tool::Crop));
        h.app.edit_paste(&ctx, image(4, 4));
        let w = h.app.editor.take().unwrap();
        assert!(w.jobs_under_way() == 0 && w.doc.objects.is_empty() && w.selected.is_none() && w.tool == Tool::Crop, "pasted before the image is read");
        super::super::defects::editor(&mut h, "a.png", Tool::Select);
        for empty in [image(0, 4), image(4, 0)] {
            h.app.editor.as_mut().unwrap().note = None;
            h.app.edit_paste(&ctx, empty);
            let w = h.app.editor.as_ref().unwrap();
            assert_eq!(w.note.as_ref().map(|n| n.0.clone()), Some(h.app.i18n.t("edit-paste-none")));
            assert_eq!(w.jobs_under_way(), 0);
        }
    }

    /// An image pasted from another program larger than the editor takes (20 000 pixels a side)
    /// is refused: it had no limit (audit 5.10). One that fits becomes a patch.
    #[test]
    fn pasted_image_within_the_limit() {
        let max = crate::edit::resize::MAX_SIDE as usize;
        let patch = patch_pixels(&ColorImage::filled([30, 20], egui::Color32::RED)).unwrap();
        assert!(patch_pixels(&ColorImage::filled([max, 2], egui::Color32::RED)).is_some());
        assert!(patch_pixels(&ColorImage::filled([max + 1, 2], egui::Color32::RED)).is_none());
        assert!(patch_pixels(&ColorImage::filled([2, max + 1], egui::Color32::RED)).is_none());
        // In the middle of the result, at most 80% of it.
        let mut w = super::super::Window::new("p/a.png".into(), Default::default(), super::super::Tool::Select);
        w.doc = crate::edit::doc::Doc::new(20, 48, None);
        w.pasted_in(patch);
        let a = *w.doc.objects[0].shape.area().unwrap();
        assert!((a.w - 16.0).abs() < 1e-3 && (a.h - 16.0 * 20.0 / 30.0).abs() < 1e-3, "{a:?}");
    }
}
