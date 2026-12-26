//! The viewer's Ctrl + C, Edit > Copy image (Copy frame) and the right-click menu's (#430): what the
//! app asks for and says. Which image and how it goes on the clipboard: `copy_image`. The picture
//! comes as for Save as… (`Msg::Original` with its own number, `convert::ask`): the video's frame
//! paused, the 3D model or the CAD layout as shown, any other file read again from its source and
//! decoded whole, of a TIFF the page shown (#439); the frame shown of an animation is taken from the
//! viewer. Turned and put
//! on the clipboard on a thread of its own (`Msg::ImageCopied`), the window never waiting.

use std::sync::Arc;

use eframe::egui;
use image::DynamicImage;

use crate::App;
use crate::actions::Act;
use crate::copy_image::{self, Copied, Facts, Failure, Plan};
use crate::transform::Turn;

/// Seconds the status bar says the image is copied, as the editor's copy.
const NOTE_SECS: f64 = 4.0;

pub(crate) struct State {
    /// The number of the picture asked for the copy (`convert::ask`), until it comes.
    asked: Option<u64>,
    /// A copy under way: asked, prepared, or offered and waiting for the window's keyboard.
    busy: bool,
    /// The copy under way is a video's frame (its own message).
    frame: bool,
    /// The fingerprint of the image offered on Wayland, until the compositor has it.
    offered: Option<u64>,
    /// The fingerprint of the last image EyeCanSee put on the clipboard (`copy_image::put`): a
    /// paste that gives it back is ours, not another program's (`clip_edit::own_image`).
    pub(crate) own: Option<u64>,
    /// The fingerprint of the last image the editor put on the clipboard (the result or an area):
    /// older than an object copied there since (`edit::dup::clipboard_wins`).
    pub(crate) editor: Option<u64>,
    /// Whether that image is on the clipboard still, asked without reading it
    /// (`copy_image::still_ours`; the tests put their own answer).
    pub(crate) still: fn() -> bool,
    /// The clipboard is not to be read while an image goes on it (`App::clipboard_taken`): on
    /// Windows (the tests say so themselves).
    pub(crate) alone: bool,
    /// The clipboard read for Ctrl + V (`clip_keys`) and before a copy of the image
    /// (`App::forget_clip_before_image`); the tests put their own.
    pub(crate) clipboard: crate::clip_keys::Read,
    /// Whether a paste from a menu is read by `clipboard` too, eframe having nothing to read it
    /// with (`clip_keys::eframe_blind`; the tests put their own answer).
    pub(crate) blind: fn() -> bool,
    /// The editor's image on its way to the clipboard where eframe has none.
    pub(crate) own_source: crate::edit_page::OwnSource,
}

impl Default for State {
    fn default() -> Self {
        Self { asked: None, busy: false, frame: false, offered: None, own: None, editor: None, still: copy_image::still_ours, alone: cfg!(windows), clipboard: crate::clip_keys::no_clipboard(), blind: crate::clip_keys::eframe_blind, own_source: Default::default() }
    }
}

#[cfg(test)]
impl State {
    /// As while a copy is being prepared.
    pub(crate) fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    /// As while the picture `asked` is read from its source.
    pub(crate) fn set_asked(&mut self, asked: Option<u64>) {
        self.asked = asked;
    }
}

impl App {
    /// The file shown in the viewer and what is known of it for `copy_image::plan`.
    fn copy_image_facts(&self) -> Option<(String, Facts)> {
        let path = self.files().get(self.viewing?)?.path.clone();
        let played = crate::decode::is_played(&path);
        let facts = Facts {
            played,
            audio: crate::decode::is_audio(&path),
            pdf: cfg!(feature = "pdf") && crate::decode::is_pdf(&path),
            player: played && self.player_of(&path).is_some(),
            sound_only: self.video_without_picture(),
            // Not a page: from the file, as large as it is there and also while it is being read.
            frame_shown: !self.frames.has_pages(&path) && self.frame_shown(&path).is_some(),
            busy: self.copy_image.busy,
        };
        Some((path, facts))
    }

    /// Edit > Copy image: why it is off (in the grid, a sound, a PDF, a video not open yet, a copy
    /// under way).
    pub(crate) fn copy_image_off(&self) -> Option<String> {
        let Some((_, facts)) = self.copy_image_facts() else { return self.off(Some("off-not-viewer")) };
        match copy_image::plan(&facts) {
            Plan::Off(id) => self.off(Some(id)),
            _ => None,
        }
    }

    /// Whether Ctrl + C copies the image or the frame of the file shown, a copy under way aside: the
    /// Keys button's row stays while the frame is copied (#446).
    pub(crate) fn copies_image(&self) -> bool {
        self.copy_image_facts().is_some_and(|(_, f)| !matches!(copy_image::plan(&Facts { busy: false, ..f }), Plan::Off(_)))
    }

    /// The text of the entry: Copy frame on a video, Copy image on anything else.
    pub(crate) fn copy_image_label(&self) -> String {
        let (played, audio) = self.copy_image_facts().map_or((false, false), |(_, f)| (f.played, f.audio));
        self.i18n.t(copy_image::label(played, audio))
    }

    /// What Ctrl + C does: in the viewer the image (on a PDF it copies the text selected, or
    /// nothing: `input_hook`), in the grid the files.
    pub(crate) fn copy_key_act(&self) -> Act {
        if self.viewing.is_some() { Act::CopyImage } else { Act::Copy(None) }
    }

    /// The entries of Edit and of the viewer's right-click menu after Cut (label, keys, why off,
    /// what they do): in the grid Copy, the files, with Ctrl + C; in the viewer Copy image (Copy
    /// frame on a video) with Ctrl + C, and Copy file without a key (Piero, 9/12).
    pub(crate) fn copy_entries(&self) -> Vec<(String, String, Option<String>, Act)> {
        let t = |id| self.i18n.t(id);
        if self.viewing.is_none() {
            return vec![(t("menu-copy"), self.copy_key(), self.clip_off(), Act::Copy(None))];
        }
        // No "Ctrl + C" on a PDF, where it copies the text (`copy_key`).
        let keys = self.copy_key();
        vec![(self.copy_image_label(), keys, self.copy_image_off(), Act::CopyImage), (t("menu-copy-file"), String::new(), self.clip_off(), Act::Copy(None))]
    }

    /// Ctrl + C in the viewer, Edit > Copy image: the picture asked for, as `copy_image::plan` says.
    pub(crate) fn copy_image(&mut self, ctx: &egui::Context) {
        let Some((path, facts)) = self.copy_image_facts() else { return };
        let plan = copy_image::plan(&facts);
        log!("copy image of {path:?}: {plan:?}");
        if !matches!(plan, Plan::Off(_)) {
            self.forget_clip_before_image();
        }
        let asked = crate::convert::ask();
        let started = match plan {
            Plan::Off(_) => false,
            Plan::Frame => {
                // With the subtitles shown, as Save frame as… last chose (#193).
                let subtitles = self.player_of(&path).and_then(|p| p.subtitle()).map(|_| !self.frame_without_subtitles);
                self.convert_frame(&path, asked, subtitles != Some(false)).is_some()
            }
            Plan::Shown => match self.frame_shown(&path) {
                Some(frame) => {
                    self.copy_in_background(ctx, DynamicImage::ImageRgba8(crate::frames::unmultiplied(&frame)), self.turn);
                    true
                }
                None => false,
            },
            Plan::Asked => self.convert_model(&path, asked) || self.convert_sheet(&path, asked) || self.copy_read(&path, asked),
        };
        if !started {
            return;
        }
        let state = &mut self.copy_image;
        (state.busy, state.frame) = (true, plan == Plan::Frame);
        if matches!(plan, Plan::Frame | Plan::Asked) {
            state.asked = Some(asked);
        }
        self.status.status_note = Some(self.i18n.t("status-image-copying"));
        self.status.note_until = None;
    }

    /// Any other file read again from its source and decoded whole, as Save as… reads it.
    fn copy_read(&self, path: &str, asked: u64) -> bool {
        let Some(loader) = &self.loader else { return false };
        loader.load_original(asked, path.to_string(), self.listed(path), false, self.frame_at(path), false);
        true
    }

    /// Whether `asked` is the number of the picture the copy waits for.
    pub(crate) fn copy_image_asked(&self, asked: u64) -> bool {
        self.copy_image.asked == Some(asked)
    }

    /// The picture asked for the copy came (`convert::on_original`): turned as the viewer shows it
    /// (a video's frame is already) and put on the clipboard in the background.
    pub(crate) fn on_copy_original(&mut self, ctx: &egui::Context, r: Result<(Arc<crate::encode::Original>, crate::mipmap::Halved, u64), String>) {
        self.copy_image.asked = None;
        match r {
            Ok((original, ..)) => {
                let image = Arc::try_unwrap(original).map_or_else(|o| o.image.clone(), |o| o.image);
                let turn = if self.copy_image.frame { Turn::default() } else { self.turn };
                self.copy_in_background(ctx, image, turn);
            }
            Err(e) => {
                let failure = crate::view_memory::need_of(&e).map_or(Failure::Failed(e), Failure::Memory);
                self.on_image_copied(ctx, Copied::Not(failure));
            }
        }
    }

    /// `image` turned by `turn` and put on the clipboard on a thread of its own, unless it would
    /// need more than half the memory (`copy_image::need`).
    pub(crate) fn copy_in_background(&self, ctx: &egui::Context, image: DynamicImage, turn: Turn) {
        let way = copy_image::way(wayland_ready(), crate::edit::clip_limit::through_x11());
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::logging::spawn_named("copy-image", move || {
            let need = copy_image::need(image.width(), image.height(), image.as_bytes().len() as u64, cfg!(windows));
            let copied = if crate::thumb_memory::over_half(need, crate::thumb_memory::ram()) {
                Copied::Not(Failure::Memory(need))
            } else {
                // A fault is said: a copy under way for ever would keep the clipboard from being
                // read (`clipboard_taken`).
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let image = copy_image::prepared(image, turn);
                    log!("copy image: {}×{} by {way:?}", image.width(), image.height());
                    copy_image::put(&image, way)
                }));
                made.unwrap_or_else(|p| Copied::Not(Failure::Failed(crate::edit_page::fault_text(p.as_ref()))))
            };
            if tx.send(crate::loader::Msg::ImageCopied(copied)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// The copy made, offered to the compositor, or not made (`Msg::ImageCopied`).
    pub(crate) fn on_image_copied(&mut self, ctx: &egui::Context, copied: Copied) {
        log!("copy image: {copied:?}");
        match copied {
            Copied::Done(print) => self.image_on_clipboard(ctx, print),
            Copied::Offered(print) => self.copy_image.offered = Some(print),
            Copied::Not(failure) => {
                self.copy_image.busy = false;
                self.status.status_note = None;
                self.error = Some(failure.text(&self.i18n, crate::thumb_memory::ram()));
            }
        }
    }

    /// Every frame: the image offered on Wayland is on the clipboard now, or never will be (the
    /// editor's took its place); then the editor's.
    pub(crate) fn copy_image_back(&mut self, ctx: &egui::Context) {
        if self.copy_image.offered.is_some()
            && let Some(set) = wayland_set(true)
        {
            let print = self.copy_image.offered.take().unwrap_or_default();
            if set {
                self.image_on_clipboard(ctx, print);
            } else {
                self.copy_image.busy = false;
                self.status.status_note = None;
            }
        }
        self.edit_copy_back(ctx);
    }

    /// The clipboard holds the image copied in the viewer still, or is getting it now
    /// (`clipboard_taken`), known without reading it (#430, C1-C3): it holds no copy of files as
    /// text then, and a paste of the files copied, or taking them out of the copy, need not read it
    /// (eframe would read and decode the whole image on the window's thread). Also a clipboard left
    /// empty by a copy of the image that failed, until another program copies something
    /// (`copy_image::still_ours`, D237). Not known (X11): `false`, and the clipboard is read as before.
    pub(crate) fn own_image_held(&self) -> bool {
        self.clipboard_taken() || (self.copy_image.still)()
    }

    /// The image is going on the clipboard now, on its thread, and nothing else here may read it
    /// (D237). On Windows arboard opens and empties the clipboard, and only then makes the PNG,
    /// seconds for a large photo; a read on the window's thread meanwhile is let in, as of the same
    /// program, and closes the clipboard when it is done, under that thread: the image was not
    /// copied, and the clipboard stayed empty. While the picture is still being read from its
    /// source (`asked`) the clipboard is as it was, and is read.
    pub(crate) fn clipboard_taken(&self) -> bool {
        let state = &self.copy_image;
        state.alone && state.busy && state.asked.is_none()
    }

    /// `print`, the fingerprint of an image pasted, is of one EyeCanSee put on the clipboard (the
    /// viewer's, or the editor's result or area).
    pub(crate) fn copied_here(&self, print: u64) -> bool {
        self.copy_image.own == Some(print) || self.copy_image.editor == Some(print)
    }

    /// The image `print` is on the clipboard: said for a few seconds.
    fn image_on_clipboard(&mut self, ctx: &egui::Context, print: u64) {
        let state = &mut self.copy_image;
        (state.busy, state.own) = (false, Some(print));
        // Ctrl+V in the editor pastes the last thing copied: not the object kept there (`edit::dup`).
        self.edit_held = None;
        let id = if state.frame { "status-frame-copied" } else { "status-image-copied" };
        self.status.status_note = Some(self.i18n.t(id));
        self.status.note_until = Some(ctx.input(|i| i.time) + NOTE_SECS);
    }
}

/// Our Wayland source is bound (`drag_out::wayland_clip`); never in the tests, where nothing may
/// reach the clipboard of the desktop.
fn wayland_ready() -> bool {
    #[cfg(target_os = "linux")]
    return !cfg!(test) && crate::drag_out::wayland_clip::ready();
    #[cfg(not(target_os = "linux"))]
    false
}

/// The compositor took the image offered, the `viewers` or the editor's, since the last frame;
/// `Some(false)`: it never will.
pub(crate) fn wayland_set(viewers: bool) -> Option<bool> {
    #[cfg(target_os = "linux")]
    return crate::drag_out::wayland_clip::take(viewers);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = viewers;
        None
    }
}

#[cfg(test)]
#[path = "copy_image_app_tests.rs"]
mod tests;
