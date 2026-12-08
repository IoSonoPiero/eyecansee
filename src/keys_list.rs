//! The Keys button of the status bars (#150, #331) and its list: the keys of what is being done,
//! over the bottom right corner above the status bar (TK).

use eframe::egui::{self, Align2, Color32, Rect, ScrollArea, Ui, pos2, vec2};

use crate::keys_layout::{self, Group};
use crate::{App, Focus};

impl App {
    /// The Keys button of a status bar (viewer, grid). Blue on white (`icons::bar_text`).
    pub(crate) fn keys_button(&self, ui: &mut Ui) -> egui::Response {
        ui.add(crate::icons::bar_text(ui, self.i18n.t("keys-button")))
    }

    /// The keys of the viewer, one a row, over its bottom right corner above the status bar
    /// (`bar_top`: where the bar begins; the error bar can lie under it, TK of 5/12): in place of
    /// a band whose letters got smaller to fit. `ids`: the Fluent ids of the lists, one after the
    /// other (a tool of the editor, then the keys of every tool). The grid's in groups with a
    /// title, in two columns (Piero, 5/12); a list taller than the room in more columns, as many
    /// as let every row be seen (`keys_layout`); only what fits in no way scrolls (#331).
    /// First, in the group "Now", the keys of what is open over the screen, while it is open
    /// (`now_keys`).
    pub(crate) fn keys_window(&self, ctx: &egui::Context, ids: &[&str], bar_top: f32) {
        let now = self.now_keys(ctx);
        let groups = self.shown_groups(&now, ids);
        let prefer = preferred_columns(ids);
        // Its own scroll for each list (below).
        let ids: Vec<&str> = now.iter().chain(ids).copied().collect();
        let ids = ids.as_slice();
        // Only above the status bar, whatever lies under it. Placed from the bottom of the window,
        // with an error shown under the bar the list came down over the Keys button and took the
        // pointer from it: hidden, then shown again fading in, over and over (TK).
        let content = ctx.content_rect();
        let above = Rect::from_min_max(content.min, pos2(content.right(), bar_top.clamp(content.top(), content.bottom())));
        // The room for the rows: less the title, the frame and the margins.
        let room = vec2((above.width() - 60.0).max(200.0), (above.height() - 90.0).max(120.0));
        egui::Area::new(egui::Id::unique("viewer-keys")).order(egui::Order::Foreground).constrain_to(above).anchor(Align2::RIGHT_BOTTOM, vec2(-8.0, -8.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let list = keys_layout::lay(ui, &groups, room, prefer);
                ui.label(egui::RichText::new(self.i18n.t("keys-button")).strong().size(16.0));
                // As long as the list: egui's separator takes all the width the area had, and the
                // area kept the width of a wider list shown before, past the window's left edge.
                let (line, _) = ui.allocate_exact_size(vec2(list.size().x, 6.0), egui::Sense::hover());
                ui.painter().hline(line.x_range(), line.center().y, ui.visuals().widgets.noninteractive.bg_stroke);
                // A row for each key, in alternating stripes, so a key stays with what it does. The
                // dark theme's stripe was the popup's own grey, the light one too faint.
                ui.visuals_mut().faint_bg_color = if ui.visuals().dark_mode { Color32::from_gray(60) } else { Color32::from_gray(228) };
                // Its own scroll for each list: another one opens at its top. As tall as the list
                // or the room: the area alone would keep the size of the list shown before (the
                // first time egui's 400 points), and a longer one scrolled in it.
                ScrollArea::vertical().id_salt(ids).max_height(room.y).min_scrolled_height(room.y).show(ui, |ui| keys_layout::draw(ui, &list));
            });
        });
    }

    /// The lists of the keys of what is open over the screen, while it is open (Piero, 29/11: the
    /// Keys list says what is being done): the address bar while typing in it (its Tab and Esc,
    /// #380), a job under way in a corner (F6), the guide, the Options, a window that asks.
    pub(crate) fn now_keys(&self, ctx: &egui::Context) -> Vec<&'static str> {
        let typing = ctx.memory(|m| m.has_focus(crate::menu::address_id()));
        // The box of the copies left to a phone has a control too (Close), not a job's.
        let boxed = self.phone_left_box.is_some();
        let jobs = crate::box_keys::controls(ctx).len() > usize::from(boxed);
        // Ctrl+F's box on a PDF (#425): its Enter and Esc.
        #[cfg(feature = "pdf")]
        let finding = self.pdf_find_open();
        #[cfg(not(feature = "pdf"))]
        let finding = false;
        let first = [typing.then_some("hint-address"), finding.then_some("hint-pdf-find")];
        first.into_iter().flatten().chain(window_keys(jobs, boxed, self.help.open, self.options, self.answering())).collect()
    }

    /// The groups of the keys window: first "Now" with the lists `now`, only when it has a key
    /// (Piero, 5/12 evening), then those of the screen, `ids` (`keys_groups`). Under "Now" a
    /// screen's list without groups takes a title, the name of what its keys are for
    /// (`screen_title`): without one its rows looked like more keys of "Now" (AD of 6/12).
    pub(crate) fn shown_groups(&self, now: &[&str], ids: &[&str]) -> Vec<Group> {
        let rows: Vec<(String, String)> = now.iter().flat_map(|id| self.list_rows(id)).collect();
        let mut own = self.keys_groups(ids);
        if rows.is_empty() {
            return own;
        }
        if let (Some(first), Some(title)) = (own.first_mut().filter(|g| g.title.is_none()), ids.first().and_then(|id| screen_title(id))) {
            first.title = Some(self.i18n.t(title));
        }
        own.insert(0, Group { title: Some(self.i18n.t("keys-group-now")), rows, whole: true });
        own
    }

    /// The grid's lists of keys (Piero, 5/12): in groups, with the keys of the box of the letters
    /// only while it is open and those of the panel on the left only while it has the keyboard.
    pub(crate) fn grid_key_lists(&self) -> Vec<&'static str> {
        let left = matches!(self.focus, Focus::Tree | Focus::Bookmarks(_) | Focus::Devices(_));
        grid_lists(left, self.names.jump.is_some())
    }

    /// The rows of the keys window for the lists `ids`, out of their groups: the keys and what
    /// they do (the tests).
    #[cfg(test)]
    pub(crate) fn keys_rows(&self, ids: &[&str]) -> Vec<(String, String)> {
        ids.iter().flat_map(|id| self.list_rows(id)).collect()
    }

    /// The rows of the lists `ids` in groups: a list with a title (`group_title`) starts a group,
    /// one without goes on with the group before (the first ones make a group without a title).
    pub(crate) fn keys_groups(&self, ids: &[&str]) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for id in ids {
            let rows = self.list_rows(id);
            match (group_title(id), groups.last_mut()) {
                (None, Some(last)) => last.rows.extend(rows),
                (title, _) => groups.push(Group { title: title.map(|t| self.i18n.t(t)), rows, whole: title.is_some() }),
            }
        }
        groups
    }

    /// The rows of the list `id`, the double click as chosen in the Options (#349).
    pub(crate) fn list_rows(&self, id: &str) -> Vec<(String, String)> {
        let double = self.i18n.t(double_keys(self.settings.double_click_full));
        let text = self.i18n.t_args(with_print(id), &[("double", &double)]);
        // Not while the file is still read (or could not be shown): nothing there to click (DC of 28/11).
        let clicks = self.viewing.is_none_or(|i| self.viewer_clickable(i));
        // F9 only on a PDF with a strip of thumbnails to show (PDF36): not on one of one page.
        // Ctrl + L only on a PDF with layers (PDF38).
        #[cfg(feature = "pdf")]
        let (strip, layered) = (self.pdf_strip_offered(), self.pdf_layers().is_some());
        #[cfg(not(feature = "pdf"))]
        let (strip, layered) = (false, false);
        let layers = |k: &str| id != "hint-pdf" || layered || k != "Ctrl + L";
        key_rows(&text).into_iter().filter(|(_, w)| clicks || *w != double).filter(|(k, _)| strip || *k != "F9").filter(|(k, _)| layers(k)).map(|(k, w)| (k.to_string(), w.to_string())).collect()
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
            return Some(measure_keys(self.viewed_mesh().is_some(), self.cad_has_sheets(current)));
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
        // Its pages, no turns, edits or saves yet (#396).
        _ if crate::decode::is_pdf(path) => "hint-pdf",
        _ if sphere => "hint-pano",
        _ => "hint-image",
    }
}

/// The list `id` with Ctrl + P where printing is built in (#385, feature `print`): the image's, the
/// 360° panorama's and the grid's images. Without it, the list as it is.
fn with_print(id: &str) -> &str {
    if !cfg!(feature = "print") {
        return id;
    }
    match id {
        "hint-image" => "hint-image-print",
        "hint-pano" => "hint-pano-print",
        "hint-grid-images" => "hint-grid-images-print",
        "hint-pdf" => "hint-pdf-print",
        _ => id,
    }
}

/// The Fluent id of the keys of Measure: on a 3D model (`model`), or on a drawing, with its
/// layouts (`sheets`) or without, where L and Shift + L do nothing (`App::cad_keys`, TK of 6/12).
fn measure_keys(model: bool, sheets: bool) -> &'static str {
    match (model, sheets) {
        (true, _) => "hint-measure-3d",
        (false, true) => "hint-measure-cad-layouts",
        (false, false) => "hint-measure-cad",
    }
}

/// The grid's lists of keys, in their groups (Piero, 5/12): `left`, the panel on the left has
/// the keyboard (its arrows, Enter on a bookmark or a device); `letters`, the box of the letters
/// is open (its arrows and Backspace). Dragging is in the guide only.
fn grid_lists(left: bool, letters: bool) -> Vec<&'static str> {
    let mut ids = vec!["hint-grid-move"];
    ids.extend(left.then_some("hint-grid-tree"));
    ids.push("hint-grid-select");
    ids.extend(letters.then_some("hint-grid-letters"));
    ids.extend(["hint-grid-files", "hint-grid-images", "hint-grid-other"]);
    ids
}

/// The Fluent id of the title of the group the list `id` starts (`keys_groups`); none for a list
/// that goes on with the group before it.
fn group_title(id: &str) -> Option<&'static str> {
    match id {
        "hint-grid-move" => Some("keys-group-move"),
        "hint-grid-select" => Some("keys-group-select"),
        "hint-grid-files" => Some("keys-group-files"),
        "hint-grid-images" => Some("keys-group-images"),
        "hint-grid-other" => Some("keys-group-other"),
        _ => None,
    }
}

/// The Fluent id of the title the list `id` takes under "Now" when it has no groups of its own
/// (`App::shown_groups`, AD of 6/12): what its keys are for. The kind of file shown in the
/// viewer (a motion photo playing has the keys of a video), Measure while measuring, the editor
/// for each of its tools, the page of the duplicates. None for the grid's lists, which have
/// their titles (`group_title`), and for those of "Now".
fn screen_title(id: &str) -> Option<&'static str> {
    Some(match id {
        "hint-image" => "keys-screen-image",
        "hint-pano" => "keys-screen-pano",
        "hint-video" => "keys-screen-video",
        "hint-audio" => "keys-screen-audio",
        "hint-model" => "keys-screen-model",
        "hint-cad" | "hint-cad-layouts" => "keys-screen-cad",
        "hint-pdf" => "keys-screen-pdf",
        "hint-dup" => "keys-screen-dup",
        _ if id.starts_with("hint-measure-") => "keys-screen-measure",
        _ if id.starts_with("hint-edit-") => "keys-screen-editor",
        _ => return None,
    })
}

/// The columns the keys window asks for (`keys_layout::lay`): two for a screen whose lists are
/// in groups (the grid, Piero 5/12), one for the others, also when their list has a title under
/// "Now" (AD of 6/12).
fn preferred_columns(ids: &[&str]) -> usize {
    if ids.iter().filter(|id| group_title(id).is_some()).count() > 1 { 2 } else { 1 }
}

/// The Fluent ids of the keys of the windows open: a job under way in a corner (F6, `box_keys`),
/// the box of the copies left to a phone in the same corner (`phone_left`), the guide, the
/// Options, a window that asks (`App::answering`). The guide goes over the Options and a window
/// that asks: Esc is the guide's first and Enter answers nothing under it (`App::help_esc`), so
/// their keys are not listed while it is open (TK of 6/12).
fn window_keys(jobs: bool, phone_left: bool, guide: bool, options: bool, asking: bool) -> Vec<&'static str> {
    [(jobs, "hint-jobs"), (phone_left, "hint-phone-left"), (guide, "hint-help-open"), (options && !guide, "hint-options-open"), (asking && !guide, "hint-asking")]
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
    /// #385: with printing built in, Ctrl + P after Save and Save as in the viewer's image and
    /// panorama, after Convert among the grid's images, after Search on a PDF (PST); the rest of each list as it is, in both
    /// languages. Without it, no Ctrl + P at all.
    #[test]
    fn ctrl_p_only_with_printing() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let print = if lang == "en" { "print" } else { "stampa" };
            for id in ["hint-image", "hint-pano", "hint-grid-images", "hint-pdf"] {
                let rows = |id: &str| super::key_rows(&i18n.t_args(id, &[("double", "x")])).into_iter().map(|(k, w)| (k.to_string(), w.to_string())).collect::<Vec<_>>();
                let mut want = rows(id);
                let at = want.iter().position(|(k, _)| k.starts_with(match id {
                    "hint-grid-images" => "Ctrl + B",
                    "hint-pdf" => "Ctrl + F",
                    _ => "Ctrl + S",
                })).unwrap() + 1;
                want.insert(at, ("Ctrl + P".into(), print.into()));
                assert_eq!(rows(&format!("{id}-print")), want, "{lang} {id}");
                assert!(!rows(id).iter().any(|(k, _)| k == "Ctrl + P"), "{lang} {id}");
                let shown = super::with_print(id);
                assert_eq!(shown == id, !cfg!(feature = "print"), "{id}");
            }
        }
    }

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
        let viewer = ["hint-image", "hint-pano", "hint-video", "hint-audio", "hint-model", "hint-cad", "hint-cad-layouts", "hint-measure-cad", "hint-measure-cad-layouts", "hint-measure-3d"];
        for (lang, bookmarks) in [("en", "Ctrl + Shift + D"), ("it", "Ctrl + Maiusc + D")] {
            let i18n = I18n::new(lang);
            for id in viewer {
                let text = i18n.t_args(id, &[("double", "x")]);
                for key in ["F2", "F5", "F6", "Tab", "Ctrl + X", bookmarks] {
                    assert!(!text.contains(key), "{lang} {id}: {key} in {text}");
                }
            }
            for id in super::grid_lists(true, true).into_iter().chain(["hint-dup", "hint-edit-common"]) {
                assert!(!i18n.t(id).contains("F6"), "{lang} {id}");
            }
            for id in ["hint-cad", "hint-cad-layouts"] {
                assert!(i18n.t_args(id, &[("double", "x")]).contains("| 1: 100% |"), "{lang} {id}");
            }
        }
        assert!(super::window_keys(false, false, false, false, false).is_empty());
        assert_eq!(super::window_keys(true, false, false, true, true), ["hint-jobs", "hint-options-open", "hint-asking"]);
        assert_eq!(super::window_keys(false, false, true, false, false), ["hint-help-open"]);
        // The guide over the Options and a window that asks: only its own keys (TK of 6/12).
        assert_eq!(super::window_keys(true, false, true, true, true), ["hint-jobs", "hint-help-open"]);
        // C1V: the box of the copies left to a phone, alone or with a job's.
        assert_eq!(super::window_keys(false, true, false, false, false), ["hint-phone-left"]);
        assert_eq!(super::window_keys(true, true, false, false, false), ["hint-jobs", "hint-phone-left"]);
    }

    /// TK of 6/12: the keys of Measure on a drawing without layouts leave out L and Shift + L,
    /// which do nothing there; with layouts they are listed, as without Measure.
    #[test]
    fn measure_keys_of_a_drawing_without_layouts() {
        use crate::i18n::I18n;
        assert_eq!(super::measure_keys(true, false), "hint-measure-3d");
        assert_eq!(super::measure_keys(false, true), "hint-measure-cad-layouts");
        assert_eq!(super::measure_keys(false, false), "hint-measure-cad");
        for (lang, layout) in [("en", "L, Shift + L"), ("it", "L, Maiusc + L")] {
            let i18n = I18n::new(lang);
            assert!(!i18n.t("hint-measure-cad").contains(layout), "{lang}: L without layouts");
            assert!(i18n.t("hint-measure-cad-layouts").contains(layout), "{lang}: L with layouts");
        }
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
    /// list (the grid's, every group, with a job under way and the guide open) stays on it, title
    /// included, above the status bar, and uses the room there; on a tall screen it is whole, in
    /// its two columns, also after a short list.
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
        let long: Vec<&str> = super::grid_lists(true, true).into_iter().chain(["hint-jobs", "hint-help-open"]).collect();
        let low = shown(600.0, &long);
        assert!(low.top() >= 0.0 && low.left() >= 0.0 && low.bottom() <= 600.0 - 30.0 && low.height() > 450.0, "{low:?}");
        shown(1000.0, &["hint-dup"]);
        // In two columns there (TK): their groups side by side, the area as large as they are.
        let tall = shown(1000.0, &long);
        assert!(tall.top() >= 0.0 && tall.left() >= 0.0 && tall.bottom() <= 1000.0 - 30.0 && tall.height() > 450.0 && tall.width() > 1000.0, "{tall:?}");
    }

    /// TK (Piero, 5/12): the pointer on the grid's Keys button, a file selected, an error shown at
    /// the bottom of the window under the status bar. The list stays above the status bar, never
    /// over the button (it took the pointer from it: hidden, then shown again fading in, over and
    /// over), and stays shown frame after frame; where the room lets it every row is seen at once,
    /// in its groups in two columns (Piero, 5/12: Moving and Selecting on the left, Files, Images
    /// and Other on the right), in a low window it stays inside it. The keys of the panel on the
    /// left only while it has the keyboard.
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
        let rows = h.app.keys_rows(&h.app.grid_key_lists());
        assert!(!rows.iter().any(|(k, _)| k.contains("cartelle a sinistra")), "the keys of the panel on the left with the keyboard in the grid");
        // Where `text` is drawn in the list ("File" is a menu too).
        let at = |h: &Harness, text: &str| {
            let list = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys")))?;
            h.painted.iter().find(|(t, r)| t == text && list.contains_rect(*r)).map(|(_, r)| r.left_top())
        };
        // Piero's window, maximized on 2560 × 1440; smaller ones.
        let least = (crate::frame::LEAST_WINDOW[0], crate::frame::LEAST_WINDOW[1]);
        for (size, all_seen) in [((2560.0, 1337.0), true), ((1280.0, 800.0), true), ((900.0, 500.0), false), (least, false)] {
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
                assert!(area.bottom() < button.top() && area.top() >= 0.0 && area.left() >= 0.0 && area.right() <= size.0, "{size:?}, frame {i}: the list {area:?} not above the button {button:?}, inside the window");
                assert!(h.visible("Frecce"), "{size:?}, frame {i}: the first row not seen");
                if all_seen {
                    let hidden: Vec<&String> = rows.iter().map(|(k, _)| k).filter(|k| !h.visible(k)).collect();
                    assert!(hidden.is_empty(), "{size:?}: rows out of sight {hidden:?} in {area:?}");
                    let [moving, select, files, images, other] = ["Spostarsi", "Selezionare e cercare", "File", "Immagini", "Altro"].map(|t| at(&h, t).unwrap_or_else(|| panic!("{size:?}: the title {t} not drawn")));
                    // The drawn letters, not their boxes: a pixel or two apart.
                    let same = |a: egui::Pos2, b: egui::Pos2| (a.x - b.x).abs() < 3.0;
                    // With printing built in (#385) Ctrl + P makes Images a row longer: Files goes
                    // to the first column, under Selecting, for the two to be as tall.
                    let columns = if cfg!(feature = "print") {
                        same(moving, select) && same(moving, files) && same(images, other) && moving.x + 100.0 < images.x
                    } else {
                        same(moving, select) && same(files, images) && same(files, other) && moving.x + 100.0 < files.x
                    };
                    assert!(columns, "{size:?}: the groups not in their columns: {:?}", [moving, select, files, images, other]);
                    assert!(moving.y < select.y && (cfg!(feature = "print") || files.y < images.y) && images.y < other.y, "{size:?}: the groups not in their order");
                    assert!(!cfg!(feature = "print") || select.y < files.y, "{size:?}: the groups not in their order");
                }
            }
            // The pointer away: the list goes, and comes back whole the next time.
            h.frame(vec![egui::Event::PointerMoved(egui::pos2(size.0 / 2.0, size.1 / 2.0))]);
        }
        // The pointer kept on the button, Tab takes the keyboard to the panel on the left: its keys
        // with those of moving. Letters typed in the grid: the keys of their box, in selecting.
        h.size = egui::vec2(2560.0, 1337.0);
        h.app.error = None;
        h.frame(Vec::new());
        let button = h.painted.iter().find(|(t, _)| t == "Tasti").map(|(_, r)| *r).unwrap();
        h.frame(vec![egui::Event::PointerMoved(button.center())]);
        // From the last item, as in the list: next item, then the bookmarks, the devices, the folders.
        (h.app.cursor, h.app.selected, h.app.focus) = (true, h.app.items() - 1, crate::Focus::Grid);
        h.key(egui::Key::Tab);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let tree = at(&h, "↓ ↑ → ← nelle cartelle a sinistra").unwrap_or_else(|| panic!("the keys of the panel on the left, focus {:?}", h.app.focus));
        assert!((tree.x - at(&h, "Frecce").unwrap().x).abs() < 3.0 && tree.y < at(&h, "Selezionare e cercare").unwrap().y, "the keys of the panel not in Moving");
        assert!(at(&h, "↓ ↑ con la casella \"Vai a\" aperta").is_none(), "the keys of the box of the letters, closed");
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.frame(vec![egui::Event::Text("fo".into())]);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.names.jump.is_some(), "the box of the letters not open");
        let letters = at(&h, "↓ ↑ con la casella \"Vai a\" aperta").expect("the keys of the box of the letters");
        assert!(letters.y > at(&h, "Selezionare e cercare").unwrap().y && at(&h, "↓ ↑ → ← nelle cartelle a sinistra").is_none(), "the keys of the box not in Selecting, or those of the panel still there");
    }

    /// Piero, 5/12 evening: the keys of what is open (the guide, the address bar while typing)
    /// in the group "Now", first in the list; no "Now" while nothing is open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn now_only_with_something_open() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui;
        if own_folder("keys_list::tests::now_only_with_something_open") {
            return;
        }
        let mut h = Harness::new(&folder("keys-now", &["a.png"]));
        h.app.i18n = crate::i18n::I18n::new("it");
        h.size = egui::vec2(2560.0, 1337.0);
        (h.keep_painted, h.app.keys_open) = (true, true);
        let at = |h: &Harness, text: &str| {
            let list = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys")))?;
            h.painted.iter().find(|(t, r)| t == text && list.contains_rect(*r)).map(|(_, r)| r.left_top())
        };
        let frames = |h: &mut Harness| (0..3).for_each(|_| h.frame(Vec::new()));
        frames(&mut h);
        assert!(at(&h, "Spostarsi").is_some() && at(&h, "Adesso").is_none(), "nothing open: no Now");
        let first = |h: &Harness, what: &str| {
            let now = at(h, "Adesso").unwrap_or_else(|| panic!("{what}: no Now"));
            let titles = ["Spostarsi", "Selezionare e cercare", "File", "Immagini", "Altro"].map(|t| at(h, t).unwrap());
            assert!(titles.iter().all(|t| now.y < t.y || now.x < t.x - 100.0), "{what}: Now not first {now:?} {titles:?}");
        };
        h.app.help.open = true;
        frames(&mut h);
        first(&h, "the guide open");
        assert!(at(&h, "chiude la guida").is_some(), "the guide's keys");
        h.app.help.open = false;
        h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
        frames(&mut h);
        first(&h, "typing an address");
        assert!(at(&h, "chiude la guida").is_none(), "the guide's keys, closed");
        h.blur();
        frames(&mut h);
        assert!(at(&h, "Adesso").is_none(), "out of the field: no Now");
    }

    /// The grid with its Keys list fixed open, in Italian, and a function telling whether a text
    /// is painted inside the list (`now_only_with_something_open`).
    fn keys_in_grid(name: &str) -> crate::audit_family_1::Harness {
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder(name, &["a.png"]));
        h.app.i18n = crate::i18n::I18n::new("it");
        h.size = eframe::egui::vec2(2560.0, 1337.0);
        (h.keep_painted, h.app.keys_open) = (true, true);
        h
    }

    /// Whether `text` is painted inside the Keys list, after three frames.
    fn in_keys(h: &mut crate::audit_family_1::Harness, text: &str) -> bool {
        use eframe::egui;
        (0..3).for_each(|_| h.frame(Vec::new()));
        let Some(list) = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys"))) else { return false };
        h.painted.iter().any(|(t, r)| t == text && list.contains_rect(*r))
    }

    /// TK of 6/12, the Options open: their Esc in "Now", not "Enter: answer the open window",
    /// which Enter does not do there (it presses the control with the keyboard, or nothing); with
    /// a question inside them (emptying the thumbnail cache), the keys of the question too.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn options_open_without_an_answer() {
        if crate::audit_family_1::own_folder("keys_list::tests::options_open_without_an_answer") {
            return;
        }
        let mut h = keys_in_grid("keys-options");
        h.app.options = true;
        assert!(in_keys(&mut h, "chiude le Opzioni"), "the Options' Esc");
        assert!(!in_keys(&mut h, "risponde alla finestra aperta"), "Enter answers nothing in the Options");
        h.app.options_tab = crate::OptTab::Thumbnails;
        h.app.purge_confirm = Some((crate::app_dialogs::Emptying::Thumbnails, (0, 0)));
        assert!(in_keys(&mut h, "chiude le Opzioni") && in_keys(&mut h, "risponde alla finestra aperta"), "the question inside the Options");
    }

    /// TK of 6/12, the guide open over the Options or over a window that asks: only the guide's
    /// keys in "Now". Esc goes to the guide first and Enter answers nothing under it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn guide_over_a_window_lists_its_own_keys() {
        if crate::audit_family_1::own_folder("keys_list::tests::guide_over_a_window_lists_its_own_keys") {
            return;
        }
        let mut h = keys_in_grid("keys-guide-over");
        h.app.about = true;
        assert!(in_keys(&mut h, "risponde alla finestra aperta"), "About's keys, without the guide");
        h.app.help.open = true;
        assert!(in_keys(&mut h, "chiude la guida"), "the guide's keys over About");
        assert!(!in_keys(&mut h, "risponde alla finestra aperta"), "Enter answers nothing under the guide");
        h.app.about = false;
        h.app.options = true;
        assert!(in_keys(&mut h, "chiude la guida"), "the guide's keys over the Options");
        assert!(!in_keys(&mut h, "chiude le Opzioni"), "Esc goes to the guide first");
        h.app.help.open = false;
        assert!(in_keys(&mut h, "chiude le Opzioni"), "the Options' keys, the guide closed");
    }

    /// The long lists of the viewer and of the editor (TK), in both languages: in a low window
    /// they go on in more columns, every row seen; in the least window they stay inside it,
    /// above the status bar.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn viewer_and_editor_keys_inside_the_window() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui;
        if own_folder("keys_list::tests::viewer_and_editor_keys_inside_the_window") {
            return;
        }
        let mut h = Harness::new(&folder("keys-viewer", &["a.png"]));
        let lists: [&[&str]; 4] = [&["hint-video"], &["hint-image"], &["hint-pano"], &["hint-edit-crop", "hint-edit-common"]];
        let [least_wide, least_high] = crate::frame::LEAST_WINDOW;
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            for ids in lists {
                for (wide, high, whole) in [(2560.0, 520.0, true), (least_wide, least_high, false), (1280.0, 800.0, true)] {
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(wide, high));
                    let mut columns = None;
                    for _ in 0..3 {
                        let raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                        h.ctx
                            .run_ui(raw, |ui| {
                                h.app.keys_window(ui.ctx(), ids, high - 30.0);
                                let room = egui::vec2(wide - 60.0, (high - 30.0 - 90.0).max(120.0));
                                let list = crate::keys_layout::lay(ui, &h.app.keys_groups(ids), room, 1);
                                columns = Some((list.size(), room));
                            })
                            .textures_delta
                            .clear();
                    }
                    let area = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys"))).expect("the keys window drawn");
                    assert!(area.left() >= 0.0 && area.top() >= 0.0 && area.right() <= wide && area.bottom() <= high - 30.0, "{lang} {ids:?} in {wide} × {high}: {area:?}");
                    let (size, room) = columns.unwrap();
                    assert!(!whole || (size.y <= room.y && size.x <= room.x), "{lang} {ids:?} in {wide} × {high}: not every row seen, {size:?} in {room:?}");
                }
            }
        }
    }

    /// The grid's lists (Piero, 5/12): five groups, each with its title in both languages; the
    /// keys of the box of the letters and of the panel on the left only while in use, in the
    /// groups of selecting and of moving; dragging only in the guide.
    #[test]
    fn grid_keys_in_groups() {
        use crate::i18n::I18n;
        assert_eq!(super::grid_lists(false, false), ["hint-grid-move", "hint-grid-select", "hint-grid-files", "hint-grid-images", "hint-grid-other"]);
        assert_eq!(super::grid_lists(true, true), ["hint-grid-move", "hint-grid-tree", "hint-grid-select", "hint-grid-letters", "hint-grid-files", "hint-grid-images", "hint-grid-other"]);
        for (lang, drag) in [("en", "Drag"), ("it", "Trascin")] {
            let i18n = I18n::new(lang);
            for id in super::grid_lists(true, true) {
                let text = i18n.t(id);
                assert!(!text.contains(drag) && !text.contains("hint-"), "{lang} {id}: {text}");
                if let Some(title) = super::group_title(id) {
                    assert_ne!(i18n.t(title), title, "{lang}: {title} not translated");
                }
            }
        }
        assert_eq!(super::group_title("hint-grid-tree"), None);
        assert_eq!(super::group_title("hint-image"), None);
    }

    /// The double click in the key lists follows the Options (#349): every list of a viewer says
    /// what it does, in both languages, with no placeholder left.
    #[test]
    fn double_click_in_the_key_lists() {
        use crate::i18n::I18n;
        assert_eq!((super::double_keys(false), super::double_keys(true)), ("keys-double-grid", "keys-double-full"));
        let said = [
            ("en", "Double click: back to the grid", "Double click: enter and leave full screen"),
            ("it", "Doppio clic: torna alla griglia", "Doppio clic: entra ed esce dallo schermo intero"),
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

    /// The lists of a screen without groups of its own: every `hint-*` text but the grid's, those
    /// of "Now" and the editor's common keys, which come after a tool's.
    fn screen_lists() -> Vec<&'static str> {
        let now = ["hint-address", "hint-pdf-find", "hint-jobs", "hint-phone-left", "hint-help-open", "hint-options-open", "hint-asking"];
        let ids = include_str!("../locales/en.ftl").lines().filter_map(|l| l.split_once(" = ")).map(|(id, _)| id);
        // The lists with Ctrl + P (#385) are texts of the lists above, not lists of their own.
        ids.filter(|id| id.starts_with("hint-") && !id.starts_with("hint-grid-") && !id.ends_with("-print") && !now.contains(id) && *id != "hint-edit-common").collect()
    }

    /// AD of 6/12, the Options open over the viewer: under "Now" the viewer's keys came with no
    /// title and read as more keys of "Now". The list of a screen without groups (a viewer,
    /// Measure, the editor, the duplicates) has a title there, what its keys are for, in both
    /// languages; none without "Now", and the grid keeps its own groups. One column still.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn screen_keys_have_a_title_under_now() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("keys_list::tests::screen_keys_have_a_title_under_now") {
            return;
        }
        let mut h = Harness::new(&folder("keys-screen-title", &["a.png"]));
        let titles = |h: &Harness, now: &[&str], ids: &[&str]| h.app.shown_groups(now, ids).into_iter().map(|g| g.title).collect::<Vec<_>>();
        let open = ["hint-options-open"];
        for (lang, now) in [("en", "Now"), ("it", "Adesso")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            for id in screen_lists() {
                let ids = if id.starts_with("hint-edit-") { vec![id, "hint-edit-common"] } else { vec![id] };
                let under = titles(&h, &open, &ids);
                assert!(matches!(under.as_slice(), [Some(first), Some(own)] if first == now && !own.is_empty() && !own.starts_with("keys-")), "{lang} {id}: {under:?}");
                assert_eq!(titles(&h, &[], &ids), [None], "{lang} {id}: a title without Now");
                let rows: Vec<_> = h.app.shown_groups(&open, &ids).into_iter().skip(1).flat_map(|g| g.rows).collect();
                assert_eq!(rows, h.app.keys_rows(&ids), "{lang} {id}: the rows changed");
            }
            let grid = super::grid_lists(false, false);
            assert_eq!(titles(&h, &open, &grid).len(), 6, "{lang}: the grid's five groups under Now");
            assert!(titles(&h, &[], &grid).iter().all(Option::is_some), "{lang}: the grid's groups");
        }
        let said = [("hint-image", "Immagine"), ("hint-pano", "Panorama a 360°"), ("hint-video", "Video"), ("hint-audio", "Audio"), ("hint-model", "Modello 3D")];
        let more = [("hint-cad", "Disegno CAD"), ("hint-cad-layouts", "Disegno CAD"), ("hint-measure-3d", "Misura"), ("hint-edit-crop", "Editor"), ("hint-dup", "Duplicati")];
        for (id, title) in said.into_iter().chain(more) {
            assert_eq!(titles(&h, &open, &[id])[1].as_deref(), Some(title), "{id}");
        }
        assert_eq!(super::preferred_columns(&["hint-image"]), 1);
        assert_eq!(super::preferred_columns(&["hint-edit-crop", "hint-edit-common"]), 1);
        assert_eq!(super::preferred_columns(&super::grid_lists(false, false)), 2);
    }

    /// AD of 6/12: a screen's list with its title under "Now" still goes on in more columns in a
    /// low window, every row seen (#331: a list shown by the pointer cannot be scrolled); a group
    /// with a title was one block, as the grid's.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn titled_screen_keys_in_columns_in_a_low_window() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui;
        if own_folder("keys_list::tests::titled_screen_keys_in_columns_in_a_low_window") {
            return;
        }
        let mut h = Harness::new(&folder("keys-screen-low", &["a.png"]));
        let lists: [&[&str]; 4] = [&["hint-video"], &["hint-image"], &["hint-pano"], &["hint-edit-crop", "hint-edit-common"]];
        let (wide, high) = (2560.0, 520.0);
        let room = egui::vec2(wide - 60.0, high - 30.0 - 90.0);
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            for ids in lists {
                let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(wide, high))), ..Default::default() };
                let mut size = egui::Vec2::ZERO;
                h.ctx
                    .run_ui(raw, |ui| {
                        let groups = h.app.shown_groups(&["hint-jobs", "hint-options-open"], ids);
                        size = crate::keys_layout::lay(ui, &groups, room, super::preferred_columns(ids)).size();
                    })
                    .textures_delta
                    .clear();
                assert!(size.y <= room.y && size.x <= room.x, "{lang} {ids:?}: not every row seen, {size:?} in {room:?}");
            }
        }
    }
}
