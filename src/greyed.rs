//! Why an entry of the menu bar or a button of the toolbar cannot be used now: the same reason in
//! both places, shown on hover over the greyed-out entry (as in the right-click menus).
//! The choices are plain functions on what is in front (testable); `App` gives them its state.

use crate::{Act, App};
use crate::selection::{Kind, SAVED_AS, kind};

/// Why an entry that needs one item chosen is off (Fluent id): nothing chosen.
pub(crate) fn nothing_id(chosen: usize) -> Option<&'static str> {
    (chosen == 0).then_some("tb-off-nothing")
}

/// Why an entry for the grid is off in the viewer, or on an empty folder (Fluent id).
pub(crate) fn grid_id(viewing: bool, items: usize) -> Option<&'static str> {
    match () {
        _ if viewing => Some("tb-off-viewer"),
        _ if items == 0 => Some("off-empty"),
        _ => None,
    }
}

/// Why Paste is off (Fluent id): in the viewer, nothing copied, or not into this folder.
pub(crate) fn paste_id(viewing: bool, copied: bool, can_paste: bool) -> Option<&'static str> {
    match () {
        _ if viewing => Some("tb-off-viewer"),
        _ if !copied => Some("tb-off-paste"),
        _ if !can_paste => Some("tb-off-paste-here"),
        _ => None,
    }
}

/// The keys shown next to Copy (Fluent id): none on a PDF in the viewer, where Ctrl + C copies
/// only the text selected, never the file; the entry stays and copies the file (Piero, 9/12).
pub(crate) fn copy_key_id(viewing_pdf: bool) -> Option<&'static str> {
    (!viewing_pdf).then_some("key-copy")
}

/// Why Rename is off (Fluent id): one item at a time, and one that can be changed.
pub(crate) fn rename_id(chosen: usize, can_change: bool) -> Option<&'static str> {
    match () {
        _ if chosen > 1 => Some("rename-one-only"),
        _ if !can_change => Some("tb-off-nothing"),
        _ => None,
    }
}

/// Why Up is off (Fluent id): in the viewer, or at the top already.
pub(crate) fn parent_id(viewing: bool, top: bool) -> Option<&'static str> {
    match () {
        _ if viewing => Some("tb-off-viewer"),
        _ if top => Some("off-top"),
        _ => None,
    }
}

/// Why Save is off (Fluent id). `shown`: what the viewer shows (`None` in the grid); `changed`: a
/// picture turned there. Ctrl+S always means "over the original": where that cannot be, it says
/// what does the job instead.
pub(crate) fn save_id(shown: Option<Kind>, changed: bool) -> Option<&'static str> {
    match shown {
        Some(Kind::Model) => Some("off-save-model"),
        Some(Kind::Drawing) => Some("off-save-drawing"),
        // A video turned (#125): its new rotation is saved.
        Some(Kind::Video) if changed => None,
        Some(Kind::Video | Kind::Audio) => Some("off-save-played"),
        _ if changed => None,
        _ => Some("tb-off-save"),
    }
}

/// Why Save as… is off (Fluent id): in the viewer on an audio file, or on a video whose frame
/// cannot be taken (`frame`: it is open in the player, #16), in the grid unless one picture is
/// among the files chosen (`saved`: how many of `SAVED_AS`).
pub(crate) fn save_as_id(shown: Option<Kind>, saved: usize, frame: bool) -> Option<&'static str> {
    match shown {
        Some(Kind::Video) if frame => None,
        Some(Kind::Video) => Some("off-save-frame-wait"),
        Some(Kind::Audio) => Some("off-save-as-played"),
        // A PDF: not yet (#396), said as such (A15.2, audit 15/12: it spoke of files selected).
        Some(Kind::Document) => Some("off-save-as-pdf"),
        Some(_) => None,
        None if saved == 1 => None,
        None => Some("tb-off-one-picture"),
    }
}

/// Why a flip or a turn is off (Fluent id). `turns_videos`: a quarter turn, which videos take
/// too; `fits`: it works on what is in front (`turn_fits`); `shown`: in the viewer the kind of the
/// file shown (`None` in the grid); `video`: a video among the files (in the viewer the one shown),
/// `Some(true)` when one of them keeps a rotation (MP4, MOV, MKV, WebM).
pub(crate) fn turn_id(turns_videos: bool, fits: bool, shown: Option<Kind>, video: Option<bool>) -> Option<&'static str> {
    match video {
        _ if fits => None,
        // AVI, MPEG…: neither turned nor flipped here, both with Convert….
        Some(false) => Some("off-video-convert"),
        Some(true) if !turns_videos => Some("off-video-flip"),
        Some(true) => Some("off-video-no-rotation"),
        None if shown.is_some() => Some(if turns_videos { "off-turn-kind" } else { "off-flip-kind" }),
        None => Some(if turns_videos { "off-no-turned" } else { "tb-off-no-picture" }),
    }
}

/// Why Edit image… and Rotate and crop… are off (Fluent id): they open one picture. `files`: how
/// many items they would act on (in the viewer the file shown), `pictures` of them, `video`: a
/// video among them that turns here (`video_turn::holds_rotation`), `animated`: the one picture found animated or of several pages.
pub(crate) fn editor_id(files: usize, pictures: usize, video: bool, animated: bool) -> Option<&'static str> {
    match pictures {
        0 if files == 0 => Some("tb-off-one-picture"),
        0 if video => Some("off-edit-video"),
        0 => Some("off-edit-picture"),
        1 if animated => Some("edit-animated-off"),
        1 => None,
        _ => Some("rc-one-only"),
    }
}

/// Restore in the File and Edit menus, inside a trash only: label and why it is off (Fluent ids).
/// `target`: the item selected or in the viewer is a trash folder (`Some(true)`) or inside one
/// (`Some(false)`); `here`: the folder open is a trash.
pub(crate) fn restore_ids(target: Option<bool>, here: bool) -> Option<(&'static str, Option<&'static str>)> {
    match target {
        Some(true) => Some(("menu-restore-all", None)),
        Some(false) => Some(("menu-restore", None)),
        None => here.then_some(("menu-restore", Some("off-restore"))),
    }
}

impl App {
    pub(crate) fn off(&self, id: Option<&str>) -> Option<String> {
        id.map(|id| self.i18n.t(id))
    }

    pub(crate) fn new_folder_off(&self) -> Option<String> {
        let id = match () {
            _ if self.can_make_folder() => None,
            _ if self.viewing.is_some() => Some("tb-off-viewer"),
            _ => Some("tb-off-folder"),
        };
        self.off(id)
    }

    pub(crate) fn new_image_off(&self) -> Option<String> {
        let id = match () {
            _ if self.can_new_image() => None,
            _ if self.viewing.is_some() => Some("tb-off-viewer"),
            _ => Some("tb-off-no-folder"),
        };
        self.off(id)
    }

    /// What the viewer shows (`None` in the grid).
    fn shown(&self) -> Option<Kind> {
        let i = self.viewing?;
        self.files().get(i).map(|f| kind(&f.path))
    }

    /// Save: a picture turned in the viewer (also when it cannot be written over: `ask_save` then
    /// says why and offers Save as…).
    pub(crate) fn save_off(&self) -> Option<String> {
        let changed = self.viewing.is_some() && self.turn_changed() && self.save_ready.is_none();
        self.trash_off().or_else(|| self.sound_only_off()).or_else(|| self.off(save_id(self.shown(), changed)))
    }

    /// The name of Save as…: on a video in the viewer it saves its frame (#16).
    pub(crate) fn save_as_label(&self) -> &'static str {
        if self.viewing_video() { "menu-save-frame" } else { "menu-save-copy" }
    }

    /// Save as…: in the grid one picture, in the viewer what is shown (of a video, its frame).
    pub(crate) fn save_as_off(&self) -> Option<String> {
        let files = self.files_chosen_now();
        let saved = files.iter().filter(|p| SAVED_AS.contains(&kind(p))).count();
        let frame = self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| self.player_of(&f.path).is_some());
        self.trash_off().or_else(|| self.sound_only_off()).or_else(|| self.off(save_as_id(self.shown(), saved, frame)))
    }

    /// Export drawing…, on how the CAD drawings fit the files chosen (`selection::fits`): one
    /// conversion at a time.
    pub(crate) fn drawings_off(&self, fit: Option<bool>) -> Option<String> {
        let id = match () {
            _ if fit.is_none() => Some(crate::selection::none_of(&[Kind::Drawing])),
            _ if self.batch.is_some() => Some("tb-off-busy"),
            _ => None,
        };
        self.off(id)
    }

    pub(crate) fn rename_off(&self) -> Option<String> {
        let trash = self.chosen_in_trash().then_some("off-trash-rename");
        self.off(trash.or_else(|| rename_id(self.chosen_now().len(), self.target().is_some())))
    }

    /// Something chosen (or the file in the viewer) is inside a trash: it can be looked at, put
    /// back or deleted for good, nothing else.
    pub(crate) fn chosen_in_trash(&self) -> bool {
        self.chosen_now().iter().any(|p| crate::source::in_trash(p))
    }

    /// Why what changes the file chosen (turns, the editor, Save, Save as…) is off in a trash.
    fn trash_off(&self) -> Option<String> {
        self.off(self.chosen_in_trash().then_some("off-trash-change"))
    }

    /// Why what works on the picture of a video (turns, the editor, Save, Save frame as…) is off on
    /// one with sound only: what the viewer says in its place (#446), not that the frame comes once
    /// it has opened, nor that this kind of video keeps no rotation.
    pub(crate) fn sound_only_off(&self) -> Option<String> {
        self.off(self.video_without_picture().then_some(crate::video::SOUND_ONLY))
    }

    /// Restore of the File and Edit menus, inside a trash: its label, and why it is off.
    pub(crate) fn restore_entry(&self) -> Option<(String, Option<String>)> {
        use crate::source::{in_trash, is_trash};
        let target = self.target().filter(|p| is_trash(p) || in_trash(p)).map(|p| is_trash(&p));
        let (label, off) = restore_ids(target, is_trash(&self.dir))?;
        Some((self.i18n.t(label), self.off(off)))
    }

    pub(crate) fn delete_off(&self) -> Option<String> {
        self.off(nothing_id(usize::from(self.target().is_some())))
    }

    /// Cut and Copy.
    pub(crate) fn clip_off(&self) -> Option<String> {
        let trash = self.chosen_in_trash().then_some("off-trash-clip");
        self.off(trash.or_else(|| nothing_id(self.chosen_now().len())))
    }

    /// A PDF is open in the viewer (false without the `pdf` feature: `decode::is_pdf`).
    pub(crate) fn viewing_pdf(&self) -> bool {
        self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| crate::decode::is_pdf(&f.path))
    }

    /// The keys next to Copy in the Edit menu and the right-click menus (`copy_key_id`).
    pub(crate) fn copy_key(&self) -> String {
        copy_key_id(self.viewing_pdf()).map(|id| self.i18n.t(id)).unwrap_or_default()
    }

    pub(crate) fn paste_off(&self) -> Option<String> {
        let waits = self.clip.as_ref().and_then(|_| self.waits(&Act::Paste(None)));
        waits.or_else(|| self.off(paste_id(self.viewing.is_some(), self.clip.is_some(), self.can_paste(&self.dir))))
    }

    /// Select all, Redo all thumbnails: the grid, with something in it.
    pub(crate) fn grid_off(&self) -> Option<String> {
        self.off(grid_id(self.viewing.is_some(), self.items()))
    }

    /// Open: the item with the cursor, in the grid.
    pub(crate) fn open_off(&self) -> Option<String> {
        self.grid_off().or_else(|| self.off(nothing_id(usize::from(self.cursor))))
    }

    /// Next, Previous, First, Last: something to move among.
    pub(crate) fn go_off(&self) -> Option<String> {
        self.off((self.items() == 0).then_some("off-empty"))
    }

    pub(crate) fn parent_off(&self) -> Option<String> {
        self.off(parent_id(self.viewing.is_some(), self.dir.is_empty()))
    }

    pub(crate) fn back_off(&self) -> Option<String> {
        self.off(self.viewing.is_none().then_some("off-not-viewer"))
    }

    /// The slideshow shows the pictures and videos of the folder.
    pub(crate) fn slideshow_off(&self) -> Option<String> {
        let show = self.files().iter().any(|f| crate::slideshow::in_show(&f.path));
        self.off((!show).then_some("off-no-show"))
    }

    /// Redo thumbnails: the files chosen (not the folders).
    pub(crate) fn redo_thumbs_off(&self) -> Option<String> {
        let files = self.chosen_now().iter().filter(|p| !p.ends_with('/')).count();
        self.off((files == 0).then_some("off-no-file"))
    }

    /// A flip or a turn (`turn_fits`): where it is off, why, by the kind of the files.
    pub(crate) fn turn_op_off(&self, op: crate::transform::Op) -> Option<String> {
        let files = self.files_chosen_now();
        let videos: Vec<&String> = files.iter().filter(|p| crate::decode::is_video(p)).collect();
        let video = (!videos.is_empty()).then(|| videos.iter().any(|p| crate::video_turn::holds_rotation(p)));
        let id = turn_id(crate::video_turn::turns_videos(op), self.turn_fits(op).is_some(), self.shown(), video);
        self.trash_off().or_else(|| self.sound_only_off()).or_else(|| self.off(id))
    }

    /// Edit image… and Rotate and crop…: one picture, not animated, not in a trash.
    pub(crate) fn editor_off(&self) -> Option<String> {
        self.trash_off().or_else(|| self.edit_off(None))
    }

    /// Ctrl + E and its entry of the menus on the files chosen (`path`: the one under the pointer):
    /// "Edit image…", or "Edit pages…" on a PDF. The label, what it does, and why it is off.
    pub(crate) fn edit_entry(&self, path: Option<String>) -> (&'static str, Act, Option<String>) {
        #[cfg(feature = "pdf")]
        if self.pdf_pages_offered(&self.pdf_pages_chosen(path.clone())) {
            return ("menu-edit-pages", Act::PdfPages(path.clone()), self.pdf_pages_off(path));
        }
        let off = if path.is_none() { self.editor_off() } else { self.edit_off(path.clone()) };
        ("menu-edit-image", Act::Edit(path), off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Piero, 9/12: no "Ctrl + C" next to Copy on a PDF in the viewer, where it copies no file.
    #[test]
    fn copy_shows_its_key_but_on_a_pdf() {
        assert_eq!(copy_key_id(false), Some("key-copy"));
        assert_eq!(copy_key_id(true), None);
    }

    #[test]
    fn every_greyed_entry_says_why() {
        assert_eq!(nothing_id(0), Some("tb-off-nothing"));
        assert_eq!(nothing_id(2), None);
        assert_eq!(grid_id(true, 5), Some("tb-off-viewer"));
        assert_eq!(grid_id(false, 0), Some("off-empty"));
        assert_eq!(grid_id(false, 1), None);
        assert_eq!(paste_id(false, false, false), Some("tb-off-paste"));
        assert_eq!(paste_id(false, true, false), Some("tb-off-paste-here"));
        assert_eq!(paste_id(false, true, true), None);
        assert_eq!(rename_id(2, true), Some("rename-one-only"));
        assert_eq!(rename_id(1, false), Some("tb-off-nothing"));
        assert_eq!(rename_id(1, true), None);
        assert_eq!(parent_id(false, true), Some("off-top"));
        assert_eq!(parent_id(false, false), None);
        // Restore in the menus: only inside a trash, greyed out there with nothing chosen.
        assert_eq!(restore_ids(Some(true), false), Some(("menu-restore-all", None)));
        assert_eq!(restore_ids(Some(false), true), Some(("menu-restore", None)));
        assert_eq!(restore_ids(None, true), Some(("menu-restore", Some("off-restore"))));
        assert_eq!(restore_ids(None, false), None);
        // Save over the original: a turned picture only, and why not on the other kinds.
        assert_eq!(save_id(Some(Kind::Picture), true), None);
        assert_eq!(save_id(Some(Kind::Picture), false), Some("tb-off-save"));
        assert_eq!(save_id(Some(Kind::Model), false), Some("off-save-model"));
        assert_eq!(save_id(Some(Kind::Drawing), false), Some("off-save-drawing"));
        assert_eq!(save_id(Some(Kind::Video), false), Some("off-save-played"));
        assert_eq!(save_id(Some(Kind::Audio), false), Some("off-save-played"));
        assert_eq!(save_id(Some(Kind::Video), true), None);
        assert_eq!(save_id(Some(Kind::Audio), true), Some("off-save-played"));
        assert_eq!(save_id(None, false), Some("tb-off-save"));
        // Save as…: what the viewer shows, of a video its frame once it plays, not an audio file;
        // one picture in the grid.
        assert_eq!(save_as_id(Some(Kind::Model), 0, false), None);
        assert_eq!(save_as_id(Some(Kind::Audio), 0, true), Some("off-save-as-played"));
        assert_eq!(save_as_id(Some(Kind::Video), 0, true), None);
        assert_eq!(save_as_id(Some(Kind::Video), 0, false), Some("off-save-frame-wait"));
        assert_eq!(save_as_id(None, 1, false), None);
        assert_eq!(save_as_id(None, 0, false), Some("tb-off-one-picture"));
        assert_eq!(save_as_id(None, 2, false), Some("tb-off-one-picture"));
        // A PDF in the viewer: its own reason, not one about the files selected (A15.2, audit 15/12).
        assert_eq!(save_as_id(Some(Kind::Document), 0, false), Some("off-save-as-pdf"));
        // The turns and flips by the kind of the files (#125): a video turns, if its container keeps a rotation.
        assert_eq!(turn_id(true, true, Some(Kind::Video), Some(true)), None);
        assert_eq!(turn_id(false, false, Some(Kind::Video), Some(true)), Some("off-video-flip"));
        assert_eq!(turn_id(true, false, Some(Kind::Video), Some(true)), Some("off-video-no-rotation"));
        // An AVI: flipped and turned with Convert…, in the viewer and in the grid.
        assert_eq!(turn_id(true, false, Some(Kind::Video), Some(false)), Some("off-video-convert"));
        assert_eq!(turn_id(false, false, None, Some(false)), Some("off-video-convert"));
        assert_eq!(turn_id(true, false, Some(Kind::Model), None), Some("off-turn-kind"));
        assert_eq!(turn_id(false, false, Some(Kind::Audio), None), Some("off-flip-kind"));
        assert_eq!(turn_id(true, false, None, None), Some("off-no-turned"));
        assert_eq!(turn_id(false, false, None, None), Some("tb-off-no-picture"));
        // The editor: one picture, never a video, an audio file, a 3D model or a CAD drawing.
        assert_eq!(editor_id(1, 1, false, false), None);
        assert_eq!(editor_id(2, 1, true, false), None);
        assert_eq!(editor_id(1, 0, true, false), Some("off-edit-video"));
        assert_eq!(editor_id(1, 0, false, false), Some("off-edit-picture"));
        assert_eq!(editor_id(0, 0, false, false), Some("tb-off-one-picture"));
        assert_eq!(editor_id(2, 2, false, false), Some("rc-one-only"));
        assert_eq!(editor_id(1, 1, false, true), Some("edit-animated-off"));
        // Each reason said in both languages.
        let ids = ["off-clip-empty", "off-clip-none-chosen", "off-trash-clip", "off-trash-rename", "off-trash-change", "off-restore", "off-save-model", "off-save-drawing", "off-save-played", "off-save-as-played", "off-save-frame-wait", "tb-off-nothing", "tb-off-viewer", "off-empty", "tb-off-paste", "tb-off-paste-here", "rename-one-only", "off-top", "off-not-viewer", "off-no-show", "off-no-file", "tb-off-save", "tb-off-folder", "tb-off-no-folder", "tb-off-no-picture", "tb-off-one-picture", "off-video-no-rotation", "off-video-convert", "off-video-flip", "off-turn-kind", "off-flip-kind", "off-no-turned", "off-edit-video", "off-edit-picture", "rc-one-only", "edit-animated-off"];
        for code in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(code);
            for id in ids {
                assert_ne!(i18n.t(id), id, "{code}: {id}");
            }
        }
    }
}
