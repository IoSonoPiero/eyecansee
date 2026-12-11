//! Copies of an object in the editor: Ctrl + C (or Copy) on an object selected keeps it in the
//! app, never on the clipboard of the system; Ctrl + V pastes it a little further, also in another
//! image opened later; Ctrl + D duplicates the object selected. Where the copy goes and which
//! copy wins: `edit::dup`.

use eframe::egui;

use super::{Tool, Window};
use crate::App;
use crate::edit::doc::Obj;
use crate::edit::dup::{self, Held};

impl App {
    /// Ctrl + C: with an object selected (and no area chosen) the object, kept for Ctrl + V; else
    /// as the Copy button, the result or the area (`edit_copy`).
    pub(crate) fn edit_copy_key(&mut self, ctx: &egui::Context) {
        if !self.copy_object(ctx) {
            self.edit_copy(ctx);
        }
    }

    /// The object selected kept for Ctrl + V. The area copied on this page before goes, so
    /// Ctrl + V pastes the last thing copied. `false` without one, or with an area chosen.
    fn copy_object(&mut self, ctx: &egui::Context) -> bool {
        let Some(w) = self.editor.as_mut().filter(|w| w.marquee.is_none()) else { return false };
        let Some(o) = w.selected.and_then(|i| w.doc.objects.get(i)) else { return false };
        self.edit_held = Some(Held::new(o, w.asked));
        w.clip = None;
        w.note = Some((self.i18n.t("edit-object-copied"), ctx.input(|i| i.time) + 4.0));
        true
    }

    /// Ctrl + V with an object kept: a copy of it, selected; or, when the clipboard gave an image
    /// copied after it (`dup::clipboard_wins`), nothing here, the object let go, and the image is
    /// pasted as before. `false` when no object was pasted.
    pub(super) fn paste_object(&mut self, img: Option<&egui::ColorImage>) -> bool {
        let own = self.edit_held.is_some() && img.is_some_and(|i| self.copied_here(crate::copy_image::fingerprint_pasted(i)));
        let Some(held) = &mut self.edit_held else { return false };
        if dup::clipboard_wins(held, img.is_some(), own) {
            log!("edit: an image copied after the object: that is pasted");
            self.edit_held = None;
            return false;
        }
        let Some(w) = self.editor.as_mut().filter(|w| w.history.is_some()) else { return false };
        let o = held.paste(w.asked, &w.doc, w.copy_step());
        w.add_copy(o);
        true
    }

    /// The window lost the keyboard: another program may copy, newer than the object kept
    /// (`Held::left`).
    pub(crate) fn note_window_left(&mut self, events: &[egui::Event]) {
        if events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false)))
            && let Some(held) = &mut self.edit_held
        {
            held.left = true;
        }
    }
}

impl Window {
    /// Ctrl + D: a copy of the object selected, a little further, selected.
    pub(super) fn duplicate(&mut self) {
        let Some(o) = self.selected.and_then(|i| self.doc.objects.get(i)) else { return };
        let o = dup::numbered(dup::shifted(o, self.copy_step(), self.doc.angle, self.doc.crop), &self.doc);
        self.add_copy(o);
    }

    /// `dup::STEP` points of the screen in pixels of the image, at the zoom shown.
    fn copy_step(&self) -> f32 {
        dup::STEP / self.shown.1.max(f32::EPSILON)
    }

    /// A copy added on top, a step of Undo of its own, selected, with Select chosen to move it (a
    /// drawing tool would draw a new object where it is dragged).
    fn add_copy(&mut self, o: Obj) {
        let Some(h) = &mut self.history else { return };
        h.push_if_changed(&self.doc);
        self.doc.objects.push(o);
        h.push_if_changed(&self.doc);
        (self.editing, self.focus_text) = (None, false);
        self.choose(Tool::Select);
        self.selected = Some(self.doc.objects.len() - 1);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Key, Modifiers};

    use super::super::{Tool, defects};
    use crate::audit_family_1::{Harness, own_folder};
    use crate::edit::doc::{Area, Obj, Pt, Shape, Style};

    fn rect(x: f32) -> Obj {
        Obj { shape: Shape::Rect(Area { centre: Pt::new(x, 0.0), w: 40.0, h: 30.0, rot: 0.0 }), style: Style::default() }
    }

    fn ctrl(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }
    }

    /// The editor on `a.png` (400 × 300) of a folder of its own, a rectangle selected.
    fn with_rect(name: &str) -> Harness {
        let mut h = Harness::new(&defects::white(name));
        defects::editor(&mut h, "a.png", Tool::Select);
        let w = h.app.editor.as_mut().unwrap();
        w.doc.objects.push(rect(0.0));
        w.selected = Some(0);
        h.frame(Vec::new());
        h
    }

    fn objects(h: &Harness) -> usize {
        h.app.editor.as_ref().unwrap().doc.objects.len()
    }

    /// Ctrl + C on an object keeps it, never on the clipboard of the system; Ctrl + V pastes it a
    /// little lower and to the right, selected, once per paste; each paste is a step of Undo.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_c_and_ctrl_v_copy_the_object() {
        if own_folder("edit_page::dup::tests::ctrl_c_and_ctrl_v_copy_the_object") {
            return;
        }
        let mut h = with_rect("dup-copy");
        h.frame(vec![Event::Copy]);
        let out = h.ctx.output(|o| o.commands.clone());
        assert!(out.iter().all(|c| !matches!(c, egui::OutputCommand::CopyImage(_) | egui::OutputCommand::CopyText(_))), "{out:?}");
        assert!(h.app.edit_held.is_some() && !h.app.editor.as_ref().unwrap().copying, "the object kept, no copy of the result");
        // Two pastes: two copies, further each time, the last selected.
        for _ in 0..2 {
            h.frame(vec![Event::Paste(String::new())]);
            h.frame(Vec::new());
        }
        let w = h.app.editor.as_ref().unwrap();
        let xs: Vec<f32> = w.doc.objects.iter().map(|o| o.shape.area().unwrap().centre.x).collect();
        assert!(xs.len() == 3 && xs[1] > xs[0] && xs[2] > xs[1], "{xs:?}");
        assert_eq!((w.selected, w.tool()), (Some(2), Tool::Select));
        // Undo takes them back one at a time.
        h.frame(vec![ctrl(Key::Z)]);
        assert_eq!(objects(&h), 2);
        h.frame(vec![ctrl(Key::Z)]);
        assert_eq!(objects(&h), 1);
    }

    /// Ctrl + D duplicates the object selected (a step of Undo, the copy selected) and never
    /// reaches the grid under the editor (its Ctrl + D is Find duplicates); the object kept for
    /// Ctrl + V stays as it was. Ctrl + Shift + D does nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_d_duplicates_in_the_editor_only() {
        if own_folder("edit_page::dup::tests::ctrl_d_duplicates_in_the_editor_only") {
            return;
        }
        let mut h = with_rect("dup-ctrl-d");
        h.frame(vec![Event::Key { key: Key::D, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND | Modifiers::SHIFT }]);
        assert_eq!(objects(&h), 1, "Ctrl + Shift + D");
        h.frame(vec![ctrl(Key::D)]);
        h.frame(Vec::new());
        assert_eq!(objects(&h), 2);
        assert!(h.app.duplicates.is_none() && !h.app.dup_page_shown() && h.app.edit_held.is_none(), "reached the grid, or kept");
        let w = h.app.editor.as_ref().unwrap();
        assert_eq!(w.selected, Some(1));
        h.frame(vec![ctrl(Key::Z)]);
        assert_eq!(objects(&h), 1);
    }

    /// Ctrl + X with an object selected and no area: nothing changes (no cut of objects).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_x_on_an_object_changes_nothing() {
        if own_folder("edit_page::dup::tests::ctrl_x_on_an_object_changes_nothing") {
            return;
        }
        let mut h = with_rect("dup-ctrl-x");
        h.frame(vec![Event::Cut]);
        h.frame(Vec::new());
        assert_eq!((objects(&h), h.app.edit_held.is_none()), (1, true));
    }

    /// The object kept is pasted in another image opened later, at the same place when it is all
    /// in the result; a copy of the result (Ctrl + C without an object) lets it go, so Ctrl + V
    /// pastes the last thing copied.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_object_goes_to_another_image() {
        if own_folder("edit_page::dup::tests::the_object_goes_to_another_image") {
            return;
        }
        let mut h = with_rect("dup-other");
        h.frame(vec![Event::Copy]);
        h.app.editor = None;
        h.frame(Vec::new());
        defects::editor(&mut h, "a.png", Tool::Select);
        h.frame(vec![Event::Paste(String::new())]);
        h.frame(Vec::new());
        let w = h.app.editor.as_ref().unwrap();
        assert_eq!(w.doc.objects.len(), 1);
        assert_eq!(w.doc.objects[0].shape.area().unwrap().centre, Pt::new(0.0, 0.0), "where it was");
        // Nothing selected: Ctrl + C copies the result, and the object goes.
        h.app.editor.as_mut().unwrap().selected = None;
        h.frame(vec![Event::Copy]);
        assert!(h.app.edit_held.is_none());
    }

    /// With the window left since the object was copied (where no clipboard number says it), an
    /// image of another program on the clipboard wins and the object goes; one EyeCanSee copied is
    /// older, and the object wins.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_image_copied_elsewhere_later_wins() {
        if own_folder("edit_page::dup::tests::an_image_copied_elsewhere_later_wins") {
            return;
        }
        let mut h = with_rect("dup-later");
        let ours = std::sync::Arc::new(egui::ColorImage::filled([5, 4], egui::Color32::BLUE));
        h.app.copy_image.editor = Some(crate::copy_image::fingerprint_pasted(&ours));
        h.frame(vec![Event::Copy]);
        h.frame(vec![Event::WindowFocused(false)]);
        h.frame(vec![Event::WindowFocused(true)]);
        h.frame(vec![Event::PasteImage(ours)]);
        h.frame(Vec::new());
        assert!(objects(&h) == 2 && h.app.edit_held.is_some(), "EyeCanSee's own image won");
        let theirs = std::sync::Arc::new(egui::ColorImage::filled([6, 4], egui::Color32::RED));
        h.frame(vec![Event::PasteImage(theirs)]);
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.doc.objects.len() == 3), "the image pasted");
        let w = h.app.editor.as_ref().unwrap();
        assert!(matches!(w.doc.objects[2].shape, Shape::Patch { .. }) && h.app.edit_held.is_none());
    }

    /// The Copy button with an object selected copies the result, as before: the object kept
    /// (copied with Ctrl + C) goes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_copy_button_copies_the_result() {
        if own_folder("edit_page::dup::tests::the_copy_button_copies_the_result") {
            return;
        }
        let mut h = with_rect("dup-button");
        h.frame(vec![Event::Copy]);
        assert!(h.app.edit_held.is_some());
        h.app.act = Some(crate::actions::Act::EditCopy);
        h.frame(Vec::new());
        assert!(h.app.edit_held.is_none(), "the object kept still");
        assert!(h.app.editor.as_ref().unwrap().copying, "the result being copied");
        h.until(|app| app.editor.as_ref().is_some_and(|w| !w.copying), "the result copied");
    }

    /// A magnifier copied in an image and pasted at the same place in another: its preview made
    /// again from the other image, not the first one's pixels.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_preview_is_made_again_in_the_other_image() {
        if own_folder("edit_page::dup::tests::a_preview_is_made_again_in_the_other_image") {
            return;
        }
        let dir = defects::white("dup-preview");
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(400, 300, image::Rgb([0, 0, 0]))).save(dir.join("b.png")).unwrap();
        let mut h = Harness::new(&dir);
        defects::editor(&mut h, "a.png", Tool::Select);
        let area = Area { centre: Pt::new(0.0, 0.0), w: 60.0, h: 60.0, rot: 0.0 };
        let lens = Obj { shape: Shape::Lens { area, preview: Default::default() }, style: Style { zoom: 2, ..Style::default() } };
        let w = h.app.editor.as_mut().unwrap();
        (w.doc.objects, w.selected) = (vec![lens], Some(0));
        let middle = |app: &crate::App| {
            let w = app.editor.as_ref()?;
            let Shape::Lens { preview, .. } = &w.doc.objects.last()?.shape else { return None };
            let p = preview.0.as_ref()?.2.image();
            Some(p.get_pixel(p.width() / 2, p.height() / 2).0[0])
        };
        h.until(|app| middle(app).is_some(), "the preview of the first image");
        assert!(middle(&h.app).unwrap() > 200, "the white image");
        h.frame(vec![Event::Copy]);
        h.app.editor = None;
        h.frame(Vec::new());
        defects::editor(&mut h, "b.png", Tool::Select);
        h.frame(vec![Event::Paste(String::new())]);
        h.until(|app| middle(app).is_some(), "the preview in the other image");
        let w = h.app.editor.as_ref().unwrap();
        assert_eq!(w.doc.objects[0].shape.area().unwrap().centre, Pt::new(0.0, 0.0), "where it was");
        assert!(middle(&h.app).unwrap() < 50, "the first image's pixels");
    }

    /// While a text is being typed, Ctrl + C, Ctrl + V and Ctrl + D are the text's: no object kept,
    /// none added.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_keys_stay_with_a_text_being_typed() {
        if own_folder("edit_page::dup::tests::the_keys_stay_with_a_text_being_typed") {
            return;
        }
        let mut h = with_rect("dup-typing");
        let text = Obj { shape: Shape::Text { at: Pt::new(0.0, 0.0), text: "Ab".into(), size: 30.0, rot: 0.0, font: None, path: None }, style: Style::default() };
        let w = h.app.editor.as_mut().unwrap();
        w.doc.objects = vec![text];
        (w.selected, w.editing, w.focus_text) = (Some(0), Some(0), true);
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.ctx.egui_wants_keyboard_input(), "the text's field has the keys");
        h.frame(vec![Event::Copy, ctrl(Key::D)]);
        h.frame(vec![Event::Paste("x".into())]);
        h.frame(Vec::new());
        assert_eq!((objects(&h), h.app.edit_held.is_none()), (1, true));
    }
}
