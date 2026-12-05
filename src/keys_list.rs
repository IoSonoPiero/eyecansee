//! The Keys button of the status bars (#150, #331) and its list: the keys of what is being done,
//! over the bottom right corner above the status bar (TK).

use eframe::egui::{self, Align2, Color32, Rect, ScrollArea, Ui, pos2, vec2};

use crate::App;

impl App {
    /// The Keys button of a status bar (viewer, grid). Blue on white (`icons::bar_text`).
    pub(crate) fn keys_button(&self, ui: &mut Ui) -> egui::Response {
        ui.add(crate::icons::bar_text(ui, self.i18n.t("keys-button")))
    }

    /// The keys of the viewer, one a row, over its bottom right corner above the status bar
    /// (`bar_top`: where the bar begins; the error bar can lie under it, TK of 5/12): in place of
    /// a band whose letters got smaller to fit. `ids`: the Fluent ids of the lists, one after the
    /// other (a tool of the editor, then the keys of every tool). A list taller than the room
    /// scrolls (#331), so no key is cut.
    /// After the list of the screen, the keys of the windows open over it, while they are open
    /// (Piero, 29/11: the Keys list says what is being done). While typing in the address bar its
    /// Tab and Esc come first (#380): after the grid's long list they were out of sight.
    pub(crate) fn keys_window(&self, ctx: &egui::Context, ids: &[&str], bar_top: f32) {
        let typing = ctx.memory(|m| m.has_focus(crate::menu::address_id()));
        // The box of the copies left to a phone has a control too (Close), not a job's.
        let boxed = self.phone_left_box.is_some();
        let jobs = crate::box_keys::controls(ctx).len() > usize::from(boxed);
        let windows = window_keys(jobs, boxed, self.help.open, self.options, self.asking());
        let ids: Vec<&str> = typing.then_some("hint-address").into_iter().chain(ids.iter().copied()).chain(windows).collect();
        let ids = ids.as_slice();
        let rows = self.keys_rows(ids);
        // Only above the status bar, whatever lies under it. Placed from the bottom of the window,
        // with an error shown under the bar the list came down over the Keys button and took the
        // pointer from it: hidden, then shown again fading in, over and over (TK).
        let content = ctx.content_rect();
        let above = Rect::from_min_max(content.min, pos2(content.right(), bar_top.clamp(content.top(), content.bottom())));
        // The room for the rows: less the title, the frame and the margins.
        let room = (above.height() - 90.0).max(120.0);
        egui::Area::new(egui::Id::unique("viewer-keys")).order(egui::Order::Foreground).constrain_to(above).anchor(Align2::RIGHT_BOTTOM, vec2(-8.0, -8.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new(self.i18n.t("keys-button")).strong().size(16.0));
                ui.separator();
                // A row for each key, in alternating stripes, so a key stays with what it does. The
                // dark theme's stripe was the popup's own grey, the light one too faint.
                ui.visuals_mut().faint_bg_color = if ui.visuals().dark_mode { Color32::from_gray(60) } else { Color32::from_gray(228) };
                // Its own scroll for each list: another one opens at its top. As tall as the list
                // or the room: the area alone would keep the size of the list shown before (the
                // first time egui's 400 points), and a longer one scrolled in it.
                ScrollArea::vertical().id_salt(ids).max_height(room).min_scrolled_height(room).show(ui, |ui| {
                    egui::Grid::new("viewer-keys-grid").num_columns(2).spacing([18.0, 6.0]).striped(true).show(ui, |ui| {
                        for (keys, what) in &rows {
                            ui.label(egui::RichText::new(keys).strong());
                            ui.label(what);
                            ui.end_row();
                        }
                    });
                });
            });
        });
    }

    /// The rows of the keys window for the lists `ids`: the keys and what they do. The viewer's
    /// double click as chosen in the Options (#349).
    pub(crate) fn keys_rows(&self, ids: &[&str]) -> Vec<(String, String)> {
        let double = self.i18n.t(double_keys(self.settings.double_click_full));
        let text = ids.iter().map(|id| self.i18n.t_args(id, &[("double", &double)])).collect::<Vec<_>>().join(" | ");
        // Not while the file is still read (or could not be shown): nothing there to click (DC of 28/11).
        let clicks = self.viewing.is_none_or(|i| self.viewer_clickable(i));
        key_rows(&text).into_iter().filter(|(_, w)| clicks || *w != double).map(|(k, w)| (k.to_string(), w.to_string())).collect()
    }

    /// Whether the viewer shows something a double click reaches: a video, a motion photo playing,
    /// a 3D model or a picture (a drawing's too). "Loading…" and the cards of an error are not.
    pub(crate) fn viewer_clickable(&self, current: usize) -> bool {
        self.viewing_video() || self.playing_motion() || self.viewed_mesh().is_some() || matches!(self.full.get(&current), Some(Ok(_)))
    }

    /// The keys of the file shown (a 3D model, a CAD drawing, a video or sound, an image): the
    /// Fluent id of their list (`keys_window`). Images too (only the 3D and CAD
    /// viewers had the button).
    pub(crate) fn keys_hint(&self, current: usize) -> Option<&'static str> {
        // While measuring, the keys of Measure: the status bar says only what to click.
        if self.model.measure.on && self.measure_off().is_none() {
            return Some(if self.viewed_mesh().is_some() { "hint-measure-3d" } else { "hint-measure-cad" });
        }
        if self.viewed_mesh().is_some() {
            return Some("hint-model");
        }
        let path = &self.files().get(current)?.path;
        Some(file_keys(path, self.cad_has_sheets(current), self.sphere_shown(), self.playing_motion()))
    }
}

/// The Fluent id of the keys of the file at `path` in the viewer (not a model, not measuring):
/// `sheets`, a drawing with layouts; `sphere`, a 360° panorama seen from inside (#188); `motion`,
/// a motion photo playing its video, which has the keys of a video (`viewer_keys`, #331).
fn file_keys(path: &str, sheets: bool, sphere: bool, motion: bool) -> &'static str {
    match () {
        _ if motion => "hint-video",
        _ if crate::cad::is_cad(path) => if sheets { "hint-cad-layouts" } else { "hint-cad" },
        // No turns, no frames and no saves on a sound (#331).
        _ if crate::decode::is_audio(path) => "hint-audio",
        _ if crate::decode::is_played(path) => "hint-video",
        _ if sphere => "hint-pano",
        _ => "hint-image",
    }
}

/// The Fluent ids of the keys of the windows open: a job under way in a corner (F6, `box_keys`),
/// the box of the copies left to a phone in the same corner (`phone_left`), the guide, the
/// Options, a window that asks (`App::asking`).
fn window_keys(jobs: bool, phone_left: bool, guide: bool, options: bool, asking: bool) -> Vec<&'static str> {
    [(jobs, "hint-jobs"), (phone_left, "hint-phone-left"), (guide, "hint-help-open"), (options, "hint-options-open"), (asking, "hint-asking")]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, id)| id)
        .collect()
}

/// What the keys of the viewer say of the double click (`$double` in the `hint-*` texts, #349):
/// `to_full`, "Goes to full screen" chosen in the Options.
fn double_keys(to_full: bool) -> &'static str {
    if to_full { "keys-double-full" } else { "keys-double-grid" }
}

/// "Wheel: zoom | Drag: move" → ("Wheel", "zoom"), ("Drag", "move"): the keys and what they do,
/// as the `hint-*` texts write them.
fn key_rows(text: &str) -> Vec<(&str, &str)> {
    text.split('|').filter_map(|part| part.split_once(':')).map(|(k, w)| (k.trim(), w.trim())).collect()
}

#[cfg(test)]
mod tests {
    /// Every key list of the viewers splits into rows, in both languages.
    #[test]
    fn key_rows_of_the_hints() {
        assert_eq!(super::key_rows("Wheel, + and −: zoom | Drag: move"), [("Wheel, + and −", "zoom"), ("Drag", "move")]);
        for ftl in [include_str!("../locales/en.ftl"), include_str!("../locales/it.ftl")] {
            for line in ftl.lines().filter(|l| l.starts_with("hint-")) {
                let text = line.split_once(" = ").unwrap().1;
                assert_eq!(super::key_rows(text).len(), text.split('|').count(), "{line}");
            }
        }
    }

    /// Piero, 29/11: the viewer lists the keys of what is being done, not those of the files
    /// (copy, rename, delete, read again, bookmarks: in the guide), and F6 only while a job is
    /// under way; a window open adds its own keys while it is open.
    #[test]
    fn keys_of_what_is_being_done() {
        use crate::i18n::I18n;
        let viewer = ["hint-image", "hint-pano", "hint-video", "hint-audio", "hint-model", "hint-cad", "hint-cad-layouts", "hint-measure-cad", "hint-measure-3d"];
        for (lang, bookmarks) in [("en", "Ctrl + Shift + D"), ("it", "Ctrl + Maiusc + D")] {
            let i18n = I18n::new(lang);
            for id in viewer {
                let text = i18n.t_args(id, &[("double", "x")]);
                for key in ["F2", "F5", "F6", "Tab", "Ctrl + X", bookmarks] {
                    assert!(!text.contains(key), "{lang} {id}: {key} in {text}");
                }
            }
            for id in ["hint-grid", "hint-dup", "hint-edit-common"] {
                assert!(!i18n.t(id).contains("F6"), "{lang} {id}");
            }
            for id in ["hint-cad", "hint-cad-layouts"] {
                assert!(i18n.t_args(id, &[("double", "x")]).contains("| 1: 100% |"), "{lang} {id}");
            }
        }
        assert!(super::window_keys(false, false, false, false, false).is_empty());
        assert_eq!(super::window_keys(true, false, false, true, true), ["hint-jobs", "hint-options-open", "hint-asking"]);
        assert_eq!(super::window_keys(false, false, true, false, false), ["hint-help-open"]);
        // C1V: the box of the copies left to a phone, alone or with a job's.
        assert_eq!(super::window_keys(false, true, false, false, false), ["hint-phone-left"]);
        assert_eq!(super::window_keys(true, true, false, false, false), ["hint-jobs", "hint-phone-left"]);
    }

    /// The keys listed for a file (#331): a sound file has its own list, without the turns, the
    /// frames and the saves of a video, which do nothing there.
    #[test]
    fn keys_of_a_sound_file() {
        assert_eq!(super::file_keys("music/song.mp3", false, false, false), "hint-audio");
        assert_eq!(super::file_keys("music/song.flac", false, false, false), "hint-audio");
        assert_eq!(super::file_keys("clips/trip.mp4", false, false, false), "hint-video");
        assert_eq!(super::file_keys("photos/a.jpg", false, false, false), "hint-image");
        assert_eq!(super::file_keys("photos/a.jpg", false, true, false), "hint-pano");
        assert_eq!(super::file_keys("plans/a.dxf", true, false, false), "hint-cad-layouts");
    }

    /// A motion photo playing its video lists the keys of a video, which are those it takes then
    /// (#331); before and after, those of a picture.
    #[test]
    fn keys_of_a_motion_photo_playing() {
        assert_eq!(super::file_keys("DCIM/PXL_1.MP.jpg", false, false, true), "hint-video");
        assert_eq!(super::file_keys("DCIM/PXL_1.MP.jpg", false, false, false), "hint-image");
    }

    /// Every list of keys (the slideshow's too) is in both languages, with as many rows in each
    /// (#331): a row missing in a translation would leave a key out.
    #[test]
    fn hints_alike_in_both_languages() {
        let lists = |ftl: &'static str| -> std::collections::BTreeMap<&str, usize> {
            ftl.lines().filter(|l| l.starts_with("hint-") || l.starts_with("show-hint = ")).filter_map(|l| l.split_once(" = ")).map(|(id, text)| (id, text.split('|').count())).collect()
        };
        let (en, it) = (lists(include_str!("../locales/en.ftl")), lists(include_str!("../locales/it.ftl")));
        assert_eq!(en, it);
        for id in ["hint-audio", "hint-edit-common", "show-hint"] {
            assert!(en.contains_key(id), "{id}");
        }
    }

    /// While a file is still read (the viewer shows "Loading…", nothing to click) the keys did
    /// not leave out "Double click: back to the grid", which there does nothing (DC of 28/11).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn no_double_click_while_the_file_is_read() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("keys_list::tests::no_double_click_while_the_file_is_read") {
            return;
        }
        let mut h = Harness::new(&folder("keys-loading", &["a.png"]));
        h.app.activate(0);
        h.until(|a| a.viewing.is_some_and(|i| matches!(a.full.get(&i), Some(Ok(_)))), "the picture shown");
        let double = h.app.i18n.t("keys-double-grid");
        let id = h.app.keys_hint(h.app.viewing.unwrap()).unwrap();
        let has_double = |h: &Harness| h.app.keys_rows(&[id]).iter().any(|(_, what)| *what == double);
        assert!(has_double(&h), "the picture shown: the double click listed");
        // As while it is read: not in memory yet.
        let i = h.app.viewing.unwrap();
        h.app.full.remove(&i);
        assert!(!has_double(&h), "the double click listed while the file is read, where it does nothing");
    }

    /// A list of keys taller than the window scrolls (#331): on a screen 600 points high a long
    /// list (the grid's, with a job under way and the guide open: the viewer's are shorter since
    /// 29/11) stays on it, title included, above the status bar, and uses the room there; on a
    /// tall screen it is whole, also after a short list.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn keys_scroll_on_a_low_screen() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui;
        if own_folder("keys_list::tests::keys_scroll_on_a_low_screen") {
            return;
        }
        let h = Harness::new(&folder("keys-scroll", &["a.png"]));
        let shown = |high: f32, ids: &[&str]| {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, high));
            for _ in 0..3 {
                let raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                // No painter: the textures are dropped as handled.
                h.ctx.run_ui(raw, |ui| h.app.keys_window(ui.ctx(), ids, high - 30.0)).textures_delta.clear();
            }
            h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys"))).expect("the keys window drawn")
        };
        let long = ["hint-grid", "hint-jobs", "hint-help-open"];
        let low = shown(600.0, &long);
        assert!(low.top() >= 0.0 && low.bottom() <= 600.0 - 30.0 && low.height() > 450.0, "{low:?}");
        shown(1000.0, &["hint-dup"]);
        let tall = shown(1000.0, &long);
        assert!(tall.top() >= 0.0 && tall.height() > 600.0, "{tall:?}");
    }

    /// TK (Piero, 5/12): the pointer on the grid's Keys button, a file selected, an error shown at
    /// the bottom of the window under the status bar. The list stays above the status bar, never
    /// over the button (it took the pointer from it: hidden, then shown again fading in, over and
    /// over), and stays shown frame after frame; in a tall window every row is seen at once, in a
    /// low one it stays inside the window.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn keys_above_the_bar_with_an_error_under_it() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui;
        if own_folder("keys_list::tests::keys_above_the_bar_with_an_error_under_it") {
            return;
        }
        let mut h = Harness::new(&folder("keys-error", &["foto1.jpg", "foto2.jpg"]));
        h.app.i18n = crate::i18n::I18n::new("it");
        h.keep_painted = true;
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.app.error = Some("Impossibile aprire **l'indirizzo**".into());
        let keys = egui::Id::unique("viewer-keys");
        let layer = egui::LayerId::new(egui::Order::Foreground, keys);
        let rows = h.app.keys_rows(&["hint-grid"]);
        // Piero's window, maximized on 2560 × 1440; smaller ones.
        for (size, all_seen) in [((2560.0, 1337.0), true), ((1280.0, 800.0), false), ((900.0, 500.0), false)] {
            h.size = egui::Vec2::from(size);
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            let button = h.painted.iter().find(|(t, _)| t == "Tasti").map(|(_, r)| *r).expect("the Keys button drawn");
            assert!(h.painted.iter().any(|(t, r)| t.starts_with("Impossibile") && r.top() > button.bottom()), "{size:?}: the error not under the status bar");
            for i in 0..12 {
                h.frame(vec![egui::Event::PointerMoved(button.center())]);
                if i < 2 {
                    continue;
                }
                let area = h.ctx.memory(|m| m.area_rect(keys)).expect("the keys window drawn");
                assert!(h.ctx.memory(|m| m.areas().visible_last_frame(&layer)), "{size:?}, frame {i}: the list not shown");
                assert!(area.bottom() < button.top() && area.top() >= 0.0 && area.right() <= size.0, "{size:?}, frame {i}: the list {area:?} not above the button {button:?}, inside the window");
                assert!(h.visible("Frecce"), "{size:?}, frame {i}: the first row not seen");
                if all_seen {
                    let hidden: Vec<&String> = rows.iter().map(|(k, _)| k).filter(|k| !h.visible(k)).collect();
                    assert!(hidden.is_empty(), "{size:?}: rows out of sight {hidden:?} in {area:?}");
                }
            }
            // The pointer away: the list goes, and comes back whole the next time.
            h.frame(vec![egui::Event::PointerMoved(egui::pos2(size.0 / 2.0, size.1 / 2.0))]);
        }
    }

    /// The double click in the key lists follows the Options (#349): every list of a viewer says
    /// what it does, in both languages, with no placeholder left.
    #[test]
    fn double_click_in_the_key_lists() {
        use crate::i18n::I18n;
        assert_eq!((super::double_keys(false), super::double_keys(true)), ("keys-double-grid", "keys-double-full"));
        let said = [
            ("en", "Double click: back to the grid", "Double click: full screen, and back to the window"),
            ("it", "Doppio clic: torna alla griglia", "Doppio clic: schermo intero, e di nuovo la finestra"),
        ];
        for (lang, grid, full) in said {
            let i18n = I18n::new(lang);
            for id in ["hint-image", "hint-pano", "hint-video", "hint-audio", "hint-model", "hint-cad", "hint-cad-layouts"] {
                for (to_full, want) in [(false, grid), (true, full)] {
                    let text = i18n.t_args(id, &[("double", &i18n.t(super::double_keys(to_full)))]);
                    assert!(text.contains(want), "{lang} {id} {to_full}: {text}");
                    assert!(!text.contains("$double") && !text.contains('{'), "{lang} {id} {to_full}: {text}");
                }
            }
        }
    }
}
