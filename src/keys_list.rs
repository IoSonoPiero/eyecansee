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
    /// other (a tool of the editor, then the keys of every tool). The grid's and the viewer's in
    /// groups with a title, in two columns (Piero, 5/12; TKG); a list taller than the room in more columns, as many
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
    /// #380), a print being prepared while Esc gives it up (#385), a job under way in a corner (F6),
    /// the guide, the Options, a window that asks.
    pub(crate) fn now_keys(&self, ctx: &egui::Context) -> Vec<&'static str> {
        let typing = ctx.memory(|m| m.has_focus(crate::menu::address_id()));
        // The box of the copies left to a phone has a control too (Close), not a job's.
        let boxed = self.phone_left_box.is_some();
        let jobs = crate::box_keys::controls(ctx).len() > usize::from(boxed);
        // Ctrl+F's box on a PDF (#425): its Enter and Esc; without it, text selected: its Esc
        // (G15.2, audit 15/12). Only while they are theirs (TK1, 18/12): not with the guide, the
        // Options or a window that asks open, whose Esc it is; a window that asks takes the keys
        // before the box (`asking_keys`), also with the keyboard in it.
        #[cfg(feature = "pdf")]
        let (finding, selected) = (self.pdf_find_open() && !self.asking() && self.pdf_find_has_keys(ctx), self.pdf_text_selected() && self.pdf_select_has_keys(ctx));
        #[cfg(not(feature = "pdf"))]
        let (finding, selected) = (false, false);
        // Not with the guide open, whose Esc it can be (`help_esc`).
        #[cfg(feature = "print")]
        let printing = !self.help.open && self.print_to_give_up(ctx).is_some();
        #[cfg(not(feature = "print"))]
        let printing = false;
        let first = [typing.then_some("hint-address"), printing.then_some("hint-print-wait"), finding.then_some("hint-pdf-find"), (selected && !finding).then_some("hint-pdf-selected")];
        first.into_iter().flatten().chain(window_keys(jobs, boxed, self.help.open, self.options, self.answering())).collect()
    }

    /// The groups of the keys window: first "Now" with the lists `now`, only when it has a key
    /// (Piero, 5/12 evening), then those of the screen, `ids` (`keys_groups`); while measuring
    /// and in the editor, one "Now" with the keys of the windows open and Measure's or the
    /// tool's (TKG; #331, 10/12). Every screen's lists are in groups with a title: without one
    /// a list's rows looked like more keys of "Now" (AD of 6/12).
    pub(crate) fn shown_groups(&self, now: &[&str], ids: &[&str]) -> Vec<Group> {
        let rows: Vec<(String, String)> = now.iter().flat_map(|id| self.list_rows(id)).collect();
        let mut own = self.keys_groups(ids);
        if rows.is_empty() {
            return own;
        }
        // Measure's and the editor's tool's keys are already under "Now" (TKG): those of the
        // windows open go first in it.
        if let Some(first) = own.first_mut().filter(|_| ids.first().and_then(|id| group_title(id)) == Some("keys-group-now")) {
            first.rows.splice(0..0, rows);
            return own;
        }
        own.insert(0, Group { title: Some(self.i18n.t("keys-group-now")), rows, whole: true });
        own
    }

    /// The grid's lists of keys (Piero, 5/12): in groups, with the keys of the box of the letters
    /// only while it is open; with the keyboard in the panel on the left, those that work there.
    pub(crate) fn grid_key_lists(&self) -> Vec<&'static str> {
        grid_lists(self.focus, self.names.jump.is_some())
    }

    /// The rows of the keys window for the lists `ids`, out of their groups: the keys and what
    /// they do (the tests).
    #[cfg(test)]
    pub(crate) fn keys_rows(&self, ids: &[&str]) -> Vec<(String, String)> {
        ids.iter().flat_map(|id| self.list_rows(id)).collect()
    }

    /// The rows of the lists `ids` in groups: a list with a title (`group_title`) starts a group,
    /// one without goes on with the group before (the first ones make a group without a title).
    /// A group left without keys is not shown (a video's turns and frame on the card of one that is
    /// not turned, #446).
    pub(crate) fn keys_groups(&self, ids: &[&str]) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for id in ids {
            let rows = self.list_rows(id);
            match (self.title_of(id), groups.last_mut()) {
                (None, Some(last)) => last.rows.extend(rows),
                (title, _) => groups.push(Group { title: title.map(|t| self.i18n.t(t)), rows, whole: title.is_some() }),
            }
        }
        groups.retain(|g| !g.rows.is_empty());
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
        let layers = |k: &str| id != "hint-pdf-view" || layered || k != "Ctrl + L";
        // Of a video's turns and frame, only the rows whose keys do something on it (#446).
        let works = |k: &str| id != "hint-video-turn" || self.video_turn_row(k);
        // → and ← only on the device in use, the one shown as a tree (`device_node`).
        let node = |k: &str| id != "hint-grid-devices" || k != "→ ←" || matches!(self.focus, Focus::Devices(i) if self.device_node(i).is_some());
        let rows: Vec<(String, String)> = key_rows(&text).into_iter().filter(|(_, w)| clicks || *w != double).filter(|(k, _)| strip || *k != "F9").filter(|(k, _)| layers(k)).filter(|(k, _)| works(k) && node(k)).map(|(k, w)| (k.to_string(), w.to_string())).collect();
        #[cfg(feature = "pdf")]
        let rows = self.pdf_pages_rows(id, rows);
        rows
    }

    /// Ctrl + E on a PDF, which has its pages in place of the editor (`pdf_pages`): in the grid
    /// with a PDF selected, and among the pages of the viewer. On the page itself, no key that
    /// changes a PDF that cannot be changed.
    #[cfg(feature = "pdf")]
    fn pdf_pages_rows(&self, id: &str, mut rows: Vec<(String, String)>) -> Vec<(String, String)> {
        let barred = || self.pdf_pages_barred();
        let edit = || (self.i18n.t("key-edit"), self.i18n.t("keys-edit-pages"));
        match id {
            "hint-pages-edit" if barred() => rows.clear(),
            "hint-pages-file" if barred() => rows.retain(|(k, _)| !k.starts_with(&self.i18n.t("key-save"))),
            "hint-pdf-pages" if self.pdf_pages_off(None).is_none() => {
                let at = rows.iter().position(|(k, _)| k == "Ctrl + P").unwrap_or(rows.len());
                rows.insert(at, edit());
            }
            "hint-grid-images" if self.pdf_pages_off(None).is_none() => {
                rows.iter_mut().filter(|(k, _)| *k == self.i18n.t("key-edit")).for_each(|r| *r = edit());
            }
            _ => {}
        }
        rows
    }

    /// Whether the keys `k` of `hint-video-turn` do something on the video shown (#446): the turns
    /// and their save as `turns_shown` says; Save frame as… and Copy frame where the menus have them
    /// on (`save_as_off`, `copies_image`: not while the video opens, not without a picture, the
    /// first not in a trash), and not with a card in place of the video. In the grid (the tests),
    /// every row.
    fn video_turn_row(&self, k: &str) -> bool {
        match FRAME_KEYS.iter().position(|id| self.i18n.t(id) == k) {
            _ if self.viewing.is_none() => true,
            None => self.turns_shown(),
            Some(_) if self.video_card_shown() => false,
            Some(at) if FRAME_KEYS[at] == "key-save-copy" => self.save_as_off().is_none(),
            Some(_) => self.copies_image(),
        }
    }

    /// Whether Ctrl + R turns the file shown (`turn_fits`: not an AVI, not an MP4 in a trash, not
    /// one with sound only).
    fn turns_shown(&self) -> bool {
        self.turn_fits(crate::transform::Op::Cw).is_some()
    }

    /// The title of the group the list `id` starts (`group_title`): not that of the turns over the
    /// rows of the frame alone, on a video that is not turned (#446).
    fn title_of(&self, id: &str) -> Option<&'static str> {
        match id {
            "hint-video-turn" if self.viewing.is_some() && !self.turns_shown() => Some("keys-group-frame"),
            _ => group_title(id),
        }
    }

    /// Whether the viewer shows something a double click reaches: a video, a motion photo playing,
    /// a 3D model or a picture (a drawing's too). "Loading…" and the cards of an error are not, nor
    /// a video's or a sound's in place of its player (#446).
    pub(crate) fn viewer_clickable(&self, current: usize) -> bool {
        (self.viewing_video() && !self.video_card_shown()) || self.playing_motion() || self.viewed_mesh().is_some() || matches!(self.full.get(&current), Some(Ok(_)))
    }

    /// The keys of the file shown (a 3D model, a CAD drawing, a video or sound, an image): the
    /// name of their screen, whose lists in groups `viewer_lists` gives (`keys_window`). Images
    /// too (only the 3D and CAD viewers had the button).
    pub(crate) fn keys_hint(&self, current: usize) -> Option<&'static str> {
        // While measuring, the keys of Measure: the status bar says only what to click.
        if self.model.measure.on && self.measure_off().is_none() {
            return Some(measure_keys(self.viewed_mesh().is_some(), self.cad_has_sheets(current)));
        }
        if self.viewed_mesh().is_some() {
            return Some("hint-model");
        }
        let path = &self.files().get(current)?.path;
        Some(file_keys(path, self.cad_has_sheets(current), self.sphere_shown(), self.playing_motion(), self.video_card_shown()))
    }
}

/// The Fluent id of the keys of the file at `path` in the viewer (not a model, not measuring):
/// `sheets`, a drawing with layouts; `sphere`, a 360° panorama seen from inside (#188); `motion`,
/// a motion photo playing its video, which has the keys of a video (`viewer_keys`, #331); `card`,
/// a video or a sound with a card in its place (no engine, or it cannot be played), where Space
/// goes to the next file (#446).
fn file_keys(path: &str, sheets: bool, sphere: bool, motion: bool, card: bool) -> &'static str {
    match () {
        _ if motion => "hint-video",
        _ if crate::cad::is_cad(path) => if sheets { "hint-cad-layouts" } else { "hint-cad" },
        // No turns, no frames and no saves on a sound (#331).
        _ if crate::decode::is_audio(path) => if card { "hint-audio-card" } else { "hint-audio" },
        _ if crate::decode::is_played(path) => if card { "hint-video-card" } else { "hint-video" },
        // Its pages, no turns, edits or saves yet (#396).
        _ if crate::decode::is_pdf(path) => "hint-pdf",
        _ if sphere => "hint-pano",
        _ => "hint-image",
    }
}

/// The Fluent ids of the lists of the viewer's screen `screen` (`App::keys_hint`), one for each
/// group, with its title (`group_title`; TKG, Piero 8/12, the titles his): as the grid's. Measure
/// has its own keys under "Now" and the groups of its kind of file. The rows shared by more
/// screens are one list (leaving, a video's and a sound's other files, measuring and saving, the
/// zoom of a drawing, turning a model).
pub(crate) fn viewer_lists(screen: &str) -> &'static [&'static str] {
    match screen {
        "hint-image" => &["hint-image-files", "hint-image-zoom", "hint-image-edit", "hint-image-view"],
        "hint-pano" => &["hint-pano-files", "hint-pano-zoom", "hint-pano-edit", "hint-pano-view"],
        "hint-video" => &["hint-video-play", "hint-video-volume", "hint-video-turn", "hint-media-files", "hint-viewer-leave"],
        // With a card in place of the video or the sound (#446), only the keys that do something
        // there (the chat, 21/12): no playback and no volume, which reach no player; Space to the
        // next file, as on a drawing, the keys of the other files with Space; a video's turns and
        // their save without the frame's rows (`video_turn_row`).
        "hint-video-card" => &["hint-video-turn", "hint-cad-files", "hint-viewer-leave"],
        "hint-audio" => &["hint-audio-play", "hint-audio-volume", "hint-media-files", "hint-viewer-leave"],
        "hint-audio-card" => &["hint-cad-files", "hint-viewer-leave"],
        "hint-pdf" => &["hint-pdf-pages", "hint-pdf-zoom", "hint-pdf-text", "hint-pdf-view", "hint-pdf-files"],
        "hint-model" => &["hint-model-turn", "hint-model-section", "hint-viewer-measure", "hint-model-files", "hint-viewer-leave"],
        "hint-cad" => &["hint-cad-zoom", "hint-cad-layers", "hint-viewer-measure", "hint-cad-files", "hint-viewer-leave"],
        "hint-cad-layouts" => &["hint-cad-zoom", "hint-cad-layouts-layers", "hint-viewer-measure", "hint-cad-layouts-files", "hint-viewer-leave"],
        "hint-measure-cad" => &["hint-measure-cad-points", "hint-cad-zoom", "hint-measure-cad-files", "hint-measure-cad-view"],
        "hint-measure-cad-layouts" => &["hint-measure-cad-points", "hint-cad-zoom", "hint-measure-cad-layouts", "hint-measure-cad-files", "hint-measure-cad-view"],
        "hint-measure-3d" => &["hint-measure-3d-points", "hint-model-turn", "hint-measure-3d-section", "hint-measure-3d-files", "hint-measure-3d-view"],
        _ => &[],
    }
}

/// The keys of the rows of a video's frame (Save frame as…, Copy frame), as the menus write them:
/// left out of its turns and saves with a card in place of the video, where there is no frame
/// (#446).
const FRAME_KEYS: [&str; 2] = ["key-save-copy", "key-copy"];

/// The Fluent ids of the lists of the page of the duplicates (#150), in groups with a title as
/// the grid's (#331).
pub(crate) const DUP_LISTS: &[&str] = &["hint-dup-copies", "hint-dup-other"];

/// The list `id` with Ctrl + P where printing is built in (#385, feature `print`): the image's and
/// the 360° panorama's group of turning and editing, the grid's images, and a PDF's group of its
/// pages (PST; Piero, 8/12: «Pagine»). Without it, the list as it is.
fn with_print(id: &str) -> &str {
    if !cfg!(feature = "print") {
        return id;
    }
    match id {
        "hint-image-edit" => "hint-image-edit-print",
        "hint-pano-edit" => "hint-pano-edit-print",
        "hint-grid-images" => "hint-grid-images-print",
        "hint-pdf-pages" => "hint-pdf-pages-print",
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

/// The grid's lists of keys, in their groups (Piero, 5/12): `focus`, the part with the keyboard;
/// `letters`, the box of the letters is open (its arrows and Backspace; the grid's only). In the
/// panel on the left nothing counts as selected (`App::chosen`): there only the keys of its block
/// and those of the grid that do something (#384). Dragging is in the guide only.
fn grid_lists(focus: Focus, letters: bool) -> Vec<&'static str> {
    let block = match focus {
        Focus::Grid => {
            let mut ids = vec!["hint-grid-move", "hint-grid-tab", "hint-grid-select"];
            ids.extend(letters.then_some("hint-grid-letters"));
            ids.extend(["hint-grid-files", "hint-grid-images", "hint-grid-other"]);
            return ids;
        }
        Focus::Tree => "hint-grid-tree",
        Focus::Bookmarks(_) => "hint-grid-bookmarks",
        Focus::Devices(_) => "hint-grid-devices",
        Focus::Network(_) => "hint-grid-network",
    };
    vec![block, "hint-grid-tab", "hint-grid-panel-find", "hint-grid-panel-files", "hint-grid-panel-images", "hint-grid-other"]
}

/// The Fluent id of the title of the group the list `id` starts (`keys_groups`): the grid's and
/// the viewer's (`viewer_lists`, Piero's titles of 8/12), the editor's and the duplicates'
/// (#331, 10/12); none for a list that goes on with the group before it. Measure's own keys and
/// those of the editor's tool in use (`hint-edit-<tool>`) are those of "Now"
/// (`App::shown_groups`).
fn group_title(id: &str) -> Option<&'static str> {
    Some(match id {
        "hint-grid-move" | "hint-grid-tree" | "hint-grid-bookmarks" | "hint-grid-devices" | "hint-grid-network" => "keys-group-move",
        "hint-grid-select" | "hint-grid-panel-find" => "keys-group-select",
        "hint-grid-files" | "hint-grid-panel-files" => "keys-group-files",
        "hint-grid-images" | "hint-grid-panel-images" => "keys-group-images",
        "hint-grid-other" => "keys-group-other",
        "hint-measure-cad-points" | "hint-measure-3d-points" => "keys-group-now",
        "hint-image-files" | "hint-pano-files" => "keys-group-other-images",
        "hint-image-zoom" | "hint-pano-zoom" | "hint-pdf-zoom" | "hint-cad-zoom" => "keys-group-zoom-move",
        "hint-image-edit" | "hint-pano-edit" => "keys-group-edit",
        "hint-image-view" | "hint-pano-view" | "hint-pdf-view" | "hint-viewer-leave" | "hint-measure-cad-view" | "hint-measure-3d-view" => "keys-group-leave",
        "hint-pdf-pages" | "hint-pages-choose" => "keys-group-pages",
        "hint-pdf-text" => "keys-group-text",
        "hint-pdf-files" | "hint-media-files" | "hint-model-files" | "hint-cad-files" | "hint-cad-layouts-files" | "hint-measure-cad-files" | "hint-measure-3d-files" => "keys-group-other-files",
        "hint-video-play" | "hint-audio-play" => "keys-group-playback",
        "hint-video-volume" | "hint-audio-volume" => "keys-group-volume",
        "hint-video-turn" => "keys-group-turn-save",
        "hint-model-turn" => "keys-group-turn-zoom",
        "hint-model-section" | "hint-measure-3d-section" => "keys-group-section",
        "hint-viewer-measure" => "keys-group-measure-save",
        "hint-cad-layers" | "hint-cad-layouts-layers" | "hint-measure-cad-layouts" => "keys-group-layers",
        "hint-edit-tools" => "keys-group-tools",
        "hint-edit-view" => "keys-group-view",
        "hint-edit-changes" | "hint-pages-edit" => "keys-group-changes",
        "hint-edit-file" | "hint-pages-file" => "keys-group-file",
        "hint-dup-copies" => "keys-group-copies",
        "hint-dup-other" => "keys-group-other",
        _ if id.starts_with("hint-edit-") => "keys-group-now",
        _ => return None,
    })
}

/// The columns the keys window asks for (`keys_layout::lay`): two for a screen whose lists are
/// in groups (the grid, Piero 5/12; the viewer, TKG; the editor and the duplicates, #331 of
/// 10/12), one for a list alone.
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
pub(crate) fn key_rows(text: &str) -> Vec<(&str, &str)> {
    text.split('|').filter_map(|part| part.split_once(':')).map(|(k, w)| (k.trim(), w.trim())).collect()
}

#[cfg(test)]
#[path = "keys_list_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "keys_panel_tests.rs"]
mod panel_tests;
