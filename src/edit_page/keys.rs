//! The editor's keys: undo and redo, Del, Ctrl+D, the tools' letters, the quarter turns, Resize,
//! zoom and the saves.

use eframe::egui;

use super::{Ask, Tool, Window, tools};
use crate::App;

impl App {
    /// Without a field taking the keys (text has its own undo there): undo and redo, Del, Ctrl+D
    /// (duplicate), the tools' letters, the quarter turns, Ctrl+Alt+I (Resize), zoom, Ctrl+S (the main save: Save
    /// copy, or Overwrite as chosen in the Options) and Ctrl+Shift+S (Save as…).
    pub(super) fn edit_keys(&self, ctx: &egui::Context, w: &mut Window) -> Option<Ask> {
        if ctx.egui_wants_keyboard_input() || w.hold.is_some() || w.drag.is_some() {
            return None;
        }
        use egui::{Key, Modifiers as M};
        let cmd_shift = M::COMMAND | M::SHIFT;
        let (redo, undo, delete) = ctx.input_mut(|i| {
            let redo = i.consume_key(cmd_shift, Key::Z) || i.consume_key(M::COMMAND, Key::Y);
            (redo, i.consume_key(M::COMMAND, Key::Z), i.consume_key(M::NONE, Key::Delete))
        });
        if redo {
            w.redo();
        } else if undo {
            w.undo();
        }
        // Only an object that is there (audit 5.6: an index left selected closed the program).
        if delete && let Some(i) = w.selected.take().filter(|&i| i < w.doc.objects.len()) {
            w.doc.objects.remove(i);
        }
        if w.tool == Tool::Crop && ctx.input_mut(|i| i.consume_key(M::NONE, Key::Enter)) {
            w.apply_crop();
        }
        // Ctrl+D, as in PowerPoint: the object selected duplicated (`dup`); exactly, not with Shift
        // or Alt. Taken here: the grid's Ctrl+D (Find duplicates) is not read under the editor.
        let (other, duplicate) = ctx.input_mut(|i| (i.consume_key(cmd_shift, Key::D) || i.consume_key(M::COMMAND | M::ALT, Key::D), i.consume_key(M::COMMAND, Key::D)));
        if duplicate && !other {
            w.duplicate();
        }
        // Ctrl+Alt+I, as Image Size in Photoshop: Resize.
        if ctx.input_mut(|i| i.consume_key(M::COMMAND | M::ALT, Key::I)) {
            w.ask_resize();
        }
        if w.tool != Tool::Crop {
            let (screen, here) = ctx.input_mut(|i| (i.consume_key(M::SHIFT, Key::I), i.consume_key(M::NONE, Key::I)));
            if screen || here {
                w.ask_pick = Some((screen, super::picked::Target::Line));
            }
        }
        let tool = ctx.input_mut(|i| tools::TOOLS.iter().find(|t| i.consume_key(M::NONE, t.3)).map(|t| t.0));
        if let Some(tool) = tool {
            w.choose(tool);
        }
        let (ccw, cw) = ctx.input_mut(|i| (i.consume_key(cmd_shift, Key::R), i.consume_key(M::COMMAND, Key::R)));
        if ccw {
            w.turn(crate::transform::Op::Ccw);
        } else if cw {
            w.turn(crate::transform::Op::Cw);
        }
        // Not with Ctrl: that is the size of the whole interface (egui), here as in the viewer.
        let (zoom_in, zoom_out, fit) = ctx.input_mut(|i| {
            let mut key = |k| i.consume_key(M::NONE, k);
            (key(Key::Plus) || key(Key::Equals), key(Key::Minus), key(Key::Num0))
        });
        if zoom_in {
            w.zoom(1.25);
        } else if zoom_out {
            w.zoom(0.8);
        } else if fit {
            w.view = None;
        }
        let (save_as, save) = ctx.input_mut(|i| (i.consume_key(cmd_shift, Key::S), i.consume_key(M::COMMAND, Key::S)));
        match () {
            _ if (save_as || save && w.new) && !w.preparing => Some(Ask::SaveAs),
            // Save copy, or Overwrite when chosen as the main save (issue #96).
            _ if save && !w.preparing && w.changed() => Some(if self.main_overwrites(w) { Ask::Overwrite } else { Ask::Save }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Modifiers as M};

    use super::super::{Tool, defects};
    use crate::audit_family_1::{Harness, own_folder};

    /// Ctrl with +, - and 0 makes the interface larger, smaller and as it was in the grid and in the
    /// editor, whose picture stays as it is; without Ctrl they are of the picture alone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_plus_is_of_the_interface() {
        if own_folder("edit_page::keys::tests::ctrl_plus_is_of_the_interface") {
            return;
        }
        let press = |h: &mut Harness, key, modifiers| {
            h.key_with(key, modifiers);
            (0..2).for_each(|_| h.frame(Vec::new()));
            h.ctx.zoom_factor()
        };
        let mut h = Harness::new(&defects::white("edit-zoom-keys"));
        assert_eq!([Key::Plus, Key::Plus, Key::Minus, Key::Num0].map(|k| press(&mut h, k, M::COMMAND)), [1.1, 1.2, 1.1, 1.0], "in the grid");
        defects::editor(&mut h, "a.png", Tool::Select);
        let view = |h: &Harness| h.app.editor.as_ref().unwrap().view.map(|(_, zoom)| zoom);
        for tool in [Tool::Select, Tool::Crop] {
            h.app.editor.as_mut().unwrap().choose(tool);
            (0..2).for_each(|_| h.frame(Vec::new()));
            press(&mut h, Key::Plus, M::NONE);
            let zoomed = view(&h);
            assert!(zoomed.is_some() && h.ctx.zoom_factor() == 1.0, "{tool:?}");
            let done = [Key::Plus, Key::Plus, Key::Minus, Key::Num0].map(|k| (press(&mut h, k, M::COMMAND), view(&h)));
            assert_eq!(done, [1.1, 1.2, 1.1, 1.0].map(|z| (z, zoomed)), "{tool:?}");
            press(&mut h, Key::Minus, M::NONE);
            assert!(view(&h) < zoomed, "{tool:?}");
            press(&mut h, Key::Num0, M::NONE);
            assert_eq!((view(&h), h.ctx.zoom_factor()), (None, 1.0), "{tool:?}");
        }
    }
}
