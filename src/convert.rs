//! Save as…: the image decoded in full, encoded again with the chosen format and options
//! (`encode`), saved in the original's folder or another one (`folder`). The encoded bytes are
//! both what gets saved and, decoded back, the preview: what the window shows is what the file
//! will contain.

use std::sync::Arc;

use eframe::egui;

use crate::mipmap::{Halved, Picture};
use crate::batch::with_ext;
use crate::encode::{Format, Options, Original};
use crate::save_dialogs::saving::same_place;

pub(crate) mod folder;
mod format_ui;
mod measures;
pub(crate) mod name_row;
mod pages;
mod panel;
mod panes;
mod split;

use format_ui::Names;
pub(crate) use format_ui::{format_entries, format_entry, format_options, meta_choice};
use name_row::Press;

/// The original decoded, its texture and file size.
type Loaded = Result<(Arc<Original>, Picture, u64), String>;
/// The encoded file and, decoded back, its texture.
type Encoded = Result<(Arc<Vec<u8>>, Option<Picture>), String>;

/// The open Save as… page.
pub struct Window {
    /// The original, relative to the source.
    pub path: String,
    original: Option<Loaded>,
    pub(crate) options: Options,
    /// Options of the encoding under way or shown; a change starts a new one when it ends.
    encoded_with: Option<Options>,
    pub generation: u64,
    busy: bool,
    result: Option<Encoded>,
    /// What the file shown leaves out of the original's metadata, too large for a JPEG (#217).
    left_out: crate::encoders::LeftOut,
    name: String,
    /// Where the line between the two images is (`split`): 0 the left edge, 1 the right one.
    split: f32,
    /// 100%: one image pixel per screen pixel, moved by dragging (`pan` = centre, in image pixels).
    actual: bool,
    pan: egui::Vec2,
    /// The new file being written: its place and its path. The end of another one is not this page's.
    pub(crate) saving: Option<(String, String)>,
    error: Option<String>,
    /// A new image from the editor: no file yet, so no size on disk to show or compare with.
    unsaved: bool,
    /// Opened from the editor: where its image is, and so where this file goes, whatever the grid
    /// shows (`edit_page::Place`).
    pub(crate) place: Option<crate::edit_page::Place>,
    /// Another folder chosen for the new file (issue #127); `None`: the original's.
    folder: Option<folder::Folder>,
    /// Browse… was pressed: the folder chooser opens after drawing.
    browse: bool,
    /// The folder chooser, open over the page.
    picker: Option<crate::folder_pick::Picker>,
    /// The folder chosen, on a share that has not answered yet: Save waits for it.
    opening: Option<folder::Opening>,
    /// Opened from the viewer, or from the editor opened from it: once saved, the viewer shows
    /// the new file, or stays and says where it is (`viewer_after`).
    pub(crate) from_viewer: bool,
    /// The frame of a video (#16): its time in seconds. Like a new image, no file of its own to
    /// compare sizes with; the viewer stays on the video once it is saved.
    frame: Option<f64>,
    /// The frame or page the viewer showed of an image with more than one (#440): the one saved.
    pub(crate) at: Option<usize>,
    /// All the pages of a TIFF go in the new one (`pages`), not only the page shown.
    pub(crate) all_pages: bool,
    /// How many pages the file had when its place was left (`App::leave_source`), whose counts go with
    /// it; `None` of the picture of the editor, which is one page alone.
    pub(crate) pages: Option<usize>,
    /// The number of the picture this page asked for (`ask`): another is not its own (#200).
    pub(crate) asked: u64,
    /// The frame of a video with its subtitles on (#193): whether they are in it (the box With
    /// the subtitles); `None`: no subtitles shown, no box.
    subtitles: Option<bool>,
    /// The frame asked again (the box of the subtitles): until it comes both images stay, marked
    /// as being made, and Save waits (SL, Piero 5/12: no flash of an empty preview).
    grabbing: bool,
    /// Opened from the editor with a cover box on the image: the metadata row says when the photo
    /// still records where it was taken (#359).
    pub(crate) covered: bool,
    /// Whether a file of this format records that place: read from the metadata once, not at every
    /// frame.
    place_seen: std::cell::Cell<Option<(Format, bool)>>,
    /// HEIC was the last format, but FFmpeg was still being tried when the picture came: the
    /// format proposed instead, which becomes HEIC once it can be written (#415).
    heic_later: Option<Format>,
    /// Raised when the preview under way is no longer wanted: the page closed, or the options
    /// changed while it was made (#416).
    preview_stop: crate::heic_write::Stop,
    /// Open anyway chosen for a JPEG with a gain map too large for the memory (`Window::large`).
    large_anyway: bool,
    /// The options before the ones that ask it: Cancel goes back to them.
    large_from: Option<Options>,
}

/// A number for a picture asked for a page (the editor, Save as…), sent back with it in
/// `Msg::Original`: a picture asked for a page closed meanwhile goes to no other (#200; until
/// 0.77.0 the result of Save as… cancelled became the editor's photo).
pub(crate) fn ask() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Pictures dropped because no page open asked for them: the tests wait for one.
#[cfg(test)]
static DROPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
pub(crate) fn dropped() -> u64 {
    DROPPED.load(std::sync::atomic::Ordering::Relaxed)
}

impl Window {
    pub fn new(path: String) -> Self {
        Self::with(path, Options::default())
    }

    /// For a new image from the editor (File > New image…): PNG, as the editor names it
    /// (issue #104), not the JPEG proposed for a photo.
    pub fn for_new_image(path: String) -> Self {
        Window { unsaved: true, ..Self::with(path, Options { format: Format::Png, ..Options::default() }) }
    }

    fn with(path: String, options: Options) -> Self {
        let name = with_ext(crate::source::name(&path), options.format);
        Window {
            path,
            original: None,
            options,
            encoded_with: None,
            generation: 0,
            busy: false,
            result: None,
            left_out: Default::default(),
            name,
            split: 0.5,
            actual: false,
            pan: egui::Vec2::ZERO,
            saving: None,
            error: None,
            unsaved: false,
            place: None,
            folder: None,
            browse: false,
            picker: None,
            opening: None,
            from_viewer: false,
            frame: None,
            at: None,
            all_pages: true,
            pages: None,
            asked: ask(),
            subtitles: None,
            grabbing: false,
            covered: false,
            place_seen: Default::default(),
            heic_later: None,
            preview_stop: Default::default(),
            large_anyway: false,
            large_from: None,
        }
    }

    /// `f` chosen, the name with its extension.
    pub(crate) fn choose(&mut self, f: Format) {
        self.options.format = f;
        self.name = crate::batch::renamed(&self.name, f);
    }

    /// The new file shown is the one Save writes: made with the options shown, from the picture
    /// shown (not one being asked again).
    pub(crate) fn result_ready(&self) -> bool {
        matches!(self.result, Some(Ok(_))) && !self.busy && !self.grabbing && self.encoded_with == Some(self.options)
    }

    /// Tests: the new file made.
    #[cfg(test)]
    pub(crate) fn made(&self) -> Option<&[u8]> {
        self.result.as_ref()?.as_ref().ok().map(|(file, _)| &file[..])
    }

    /// The memory the new file needs with these options, its gain map decoded too, when it is to be asked
    /// about before it is made: only for a JPEG still Ultra HDR, the other formats do without.
    fn large(&self) -> Option<u64> {
        let Some(Ok((original, ..))) = &self.original else { return None };
        original.hdr.as_ref().filter(|_| keeps_hdr(&self.options) && !self.large_anyway)?.large
    }

    /// The new file being written is `path` of the place `base`.
    fn writes(&self, base: &str, path: &str) -> bool {
        self.saving.as_ref().is_some_and(|(b, p)| p == path && same_place(b, base))
    }

    /// The picture read, for the tests.
    #[cfg(test)]
    pub(crate) fn read(&self) -> Option<&Arc<Original>> {
        self.original.as_ref().and_then(|o| o.as_ref().ok()).map(|(o, ..)| o)
    }

    /// The error the page shows, if any.
    #[cfg(test)]
    pub(crate) fn error_shown(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl crate::App {
    pub(crate) fn open_convert(&mut self, path: Option<String>) {
        let Some(path) = path.or_else(|| self.target()).filter(|p| !p.ends_with('/')) else { return };
        // A video in the viewer: its frame, paused (already turned as shown).
        let mut w = Window::new(path.clone());
        let frame = if crate::decode::is_played(&path) {
            // With the subtitles on, with them or not as chosen last (#193).
            w.subtitles = self.player_of(&path).and_then(|p| p.subtitle()).map(|_| !self.frame_without_subtitles);
            let Some(at) = self.convert_frame(&path, w.asked, w.subtitles != Some(false)) else { return };
            Some(at)
        } else {
            None
        };
        // A 3D model in the viewer: its picture as shown.
        if frame.is_none() && !self.convert_model(&path, w.asked) && !self.convert_sheet(&path, w.asked) {
            let Some(loader) = &self.loader else { return };
            w.at = self.frame_at(&path);
            loader.load_original(w.asked, path.clone(), self.listed(&path), false, w.at, false);
        }
        if let Some(at) = frame {
            w.frame = Some(at);
            w.name = crate::video_frame::frame_name(crate::source::name(&w.path), at, w.options.format);
        } else if self.viewing.is_some() {
            // From the viewer: saved as it is shown there.
            w.options.turn = self.turn;
            w.from_viewer = true;
        }
        self.convert = Some(w);
    }

    pub(crate) fn convert_original(&mut self, ctx: &egui::Context, r: Result<(Arc<Original>, Halved, u64), String>) {
        let Some(w) = &mut self.convert else { return };
        if let Err(e) = &r {
            log!("{}", failed_line("save as: read", &w.path, "", e));
        }
        // A frame grabbed again (the box of the subtitles, #193): encoded again, the old images
        // shown until the new ones are there; the place shown at 100% kept for the same size.
        w.grabbing = false;
        let before = match &w.original {
            Some(Ok((o, ..))) => Some((o.image.width(), o.image.height())),
            _ => None,
        };
        if w.original.is_some() {
            w.encoded_with = None;
        }
        // A JPEG: its own quality and subsampling proposed, 90 and 4:2:0 when they cannot be read.
        if let Some((q, chroma)) = r.as_ref().ok().and_then(|(o, ..)| o.jpeg) {
            (w.options.jpeg_quality, w.options.chroma) = (q, chroma);
        }
        // The format of the last Save as…, once the image's size is known (nothing can be chosen
        // before it arrives); a new image keeps the PNG it is named with (issue #104).
        let heic = crate::heic_write::state();
        let last = self.save_as_format.filter(|&f| !w.unsaved && (f != Format::Heic || heic == crate::heic_write::State::Ready));
        if let (None, Ok((o, ..))) = (&w.original, &r) {
            w.options.format = proposed(last, w.options.format, o.image.width().max(o.image.height()));
            w.name = crate::batch::renamed(&w.name, w.options.format);
            let waits = !w.unsaved && self.save_as_format == Some(Format::Heic) && heic == crate::heic_write::State::Checking;
            w.heic_later = waits.then_some(w.options.format);
        }
        w.place_seen.set(None);
        w.original = Some(r.map(|(original, preview, size)| {
            if before != Some((original.image.width(), original.image.height())) {
                w.pan = egui::vec2(preview.image.resolution()[0] as f32, preview.image.resolution()[1] as f32) / 2.0;
            }
            // With its halves, made where it was read: shown fitted, smaller than its pixels (`mipmap`).
            (original, Picture::halved(ctx, "convert-original", preview), size)
        }));
    }

    /// A picture read for a page (`Msg::Original`): to the one that asked for it (`asked`), Save
    /// as…, the editor or the copy of the viewer's image (#430); one asked for a page closed since goes to none (#200).
    pub(crate) fn on_original(&mut self, ctx: &egui::Context, asked: u64, r: Result<(Arc<Original>, Halved, u64), String>) {
        if self.convert.as_ref().is_some_and(|w| w.asked == asked) {
            self.convert_original(ctx, r);
        } else if self.editor.as_ref().is_some_and(|w| w.asked == asked) {
            self.editor_original(ctx, r);
        } else if self.copy_image_asked(asked) {
            self.on_copy_original(ctx, r);
        } else {
            log!("picture {asked} dropped: its page is closed");
            #[cfg(test)]
            DROPPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub(crate) fn convert_encoded(&mut self, ctx: &egui::Context, generation: u64, r: Result<(Arc<Vec<u8>>, Option<Halved>), String>) {
        let Some(w) = &mut self.convert else { return };
        if generation != w.generation {
            return;
        }
        w.busy = false;
        // Stopped for other options: the old preview stays until theirs comes, made again even
        // if the options went back meanwhile (#416).
        if w.preview_stop.raised() {
            w.encoded_with = None;
            return;
        }
        if let Err(e) = &r {
            log!("{}", failed_line(&format!("save as: {} encoding", w.options.format.ext()), &w.path, "", e));
        }
        w.left_out = match (&w.original, w.encoded_with) {
            (Some(Ok((original, ..))), Some(o)) => left_out(original, &o),
            _ => Default::default(),
        };
        w.result = Some(r.map(|(bytes, preview)| (bytes, preview.map(|p| Picture::halved(ctx, "convert-result", p)))));
    }

    /// The new file `asked` for in the place `base` was written, or not.
    pub(crate) fn convert_saved(&mut self, base: &str, asked: &str, r: Result<String, crate::source::Error>) {
        let stopped = self.ending.quit_jobs.saved(base, asked);
        if !self.convert.as_ref().is_some_and(|w| w.writes(base, asked)) {
            return self.saved_without_page(base, asked, stopped, r);
        }
        match r {
            Ok(path) => {
                log!("saved as {path:?}");
                // From the editor, on a place the grid no longer shows, or into a folder of another
                // device: nothing there to select or list again.
                let here = self.place_open(base);
                // A file the grid never lists (a PDF, in a build without the feature `pdf`) is nothing
                // to select, or the viewer can go to: it says where the file is.
                let listed = here && crate::decode::is_media(&path);
                let w = self.convert.take();
                let from_viewer = w.as_ref().is_some_and(|w| w.from_viewer);
                let shown = crate::navigation::shown(base, &path);
                // The page's picture of the new file: the viewer draws it until the file is read.
                // Not of all the pages: the viewer opens them on the first, not on the one it was on.
                let whole = w.as_ref().is_some_and(|w| w.at != Some(0) && self.convert_whole(w));
                // Nor of a PDF, which the viewer shows as a page, with its margins.
                let preview = w.as_ref().filter(|w| !whole && w.options.format != Format::Pdf).and_then(|w| match &w.result {
                    Some(Ok((_, preview))) => preview.clone(),
                    _ => None,
                });
                // Not PDF: the next photo is proposed in the format used before it (Piero, 23/12).
                self.save_as_format = w.map(|w| w.options.format).filter(|f| *f != Format::Pdf).or(self.save_as_format);
                // Opened from the editor: the page under it closes now that the file is written,
                // before the viewer under it changes and says where the file went.
                if self.editor.as_mut().is_some_and(|w| w.save_as_ended(true)) {
                    self.editor = None;
                    log!("edit: page closed after Save as…, viewing {:?}", self.viewing);
                    // The file just saved is selected, or shown by the viewer, as after Save copy:
                    // only in the open folder, the only one listed for it.
                    // Saved elsewhere, a copy saved before it is not selected either (issue #98):
                    // the viewer stays on the image edited.
                    self.select_after = (listed && crate::source::parent(&path) == self.dir).then(|| path.clone());
                }
                if let Some(after) = viewer_after(from_viewer, Some(&path), listed, &self.dir) {
                    self.viewer_saved_as(after, &path, &shown, preview);
                }
                if here {
                    self.relist(crate::source::parent(&path));
                }
            }
            // Stopped by "Close EyeCanSee", which goes on: no error. The page goes, so that the
            // editor under it asks about its changes (Piero, 22/12).
            Err((crate::save_stop::STOPPED, _)) if stopped => {
                log!("save as {asked:?}: stopped by Close EyeCanSee");
                self.convert = None;
            }
            Err((id, detail)) => {
                log!("{}", failed_line("save as: write", asked, id, &detail));
                self.a_save_failed();
                if let Some(w) = &mut self.convert {
                    w.saving = None;
                    w.error = Some(self.i18n.error(id, &detail));
                }
            }
        }
    }

    /// The end of a new file whose page was closed meanwhile (Esc): the page open now, of another file
    /// and maybe of another place, stays as it is, with the editor and the viewer under it.
    fn saved_without_page(&mut self, base: &str, asked: &str, stopped: bool, r: Result<String, crate::source::Error>) {
        match r {
            Ok(path) => {
                log!("saved as {path:?}, its page closed");
                if self.place_open(base) {
                    self.relist(crate::source::parent(&path));
                }
            }
            // EyeCanSee is closing: a page that writes nothing goes, as its own would (`convert_saved`).
            Err((crate::save_stop::STOPPED, _)) if stopped => {
                log!("save as {asked:?}: stopped by Close EyeCanSee, its page closed");
                self.convert.take_if(|w| w.saving.is_none());
            }
            Err((id, detail)) => {
                log!("{}", failed_line("save as: write", asked, id, &detail));
                self.a_save_failed();
                self.say_failed(&[crate::navigation::shown(base, asked)], self.i18n.save_failed_of(Some(crate::source::name(asked)), &(id, detail)));
            }
        }
    }

    /// Save as… from the viewer went well: the original is as it was on disk, so its flips and
    /// turns are no longer changes (no "Changed, not saved", no question on closing). The new
    /// file, which has them in its pixels, is shown once listed (`select_saved` if it already
    /// is, `swap_listing` otherwise), drawn with `preview` until read; until then the original
    /// stays drawn as it was, turned (`saved_as_beside`: dropped at once, it showed for an
    /// instant as before its turn, RF). Saved elsewhere, they are dropped and a message says where.
    fn viewer_saved_as(&mut self, after: ViewerAfter, path: &str, shown: &str, preview: Option<Picture>) {
        log!("save as: viewer {after:?}");
        match after {
            ViewerAfter::Show => self.saved_as_beside(path, preview),
            ViewerAfter::Stay => {
                self.turn = Default::default();
                let shown = crate::address::without_password(shown);
                self.tell_saved_as("convert-saved-elsewhere-title", "convert-saved-elsewhere", &shown);
            }
        }
    }

    /// Drawn in place of the whole interface, as a page of its own: a window could not cover the
    /// menu, tool and status bars, and the image needs all the room there is.
    pub(crate) fn convert_page(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let Some(mut w) = self.convert.take() else { return };
        let repaint = ctx.clone();
        crate::heic_write::start_probe(move || repaint.request_repaint());
        if w.heic_later.is_some() {
            format_ui::heic_when_ready(&mut w, crate::heic_write::state());
        }
        // A picture that cannot be read: no page, the message in the bar, as in the viewer (a
        // whole page for one line, Piero 20/11). Nothing is lost: nothing was done on it.
        if let Some(Err(e)) = &w.original
            && crate::view_memory::need_of(e).is_none()
        {
            // The editor's result that could not be made (audit 5.15): said as such, not as a
            // file that does not open.
            let at = crate::navigation::shown(w.place.as_ref().map_or(&self.base, |p| &p.base), &w.path);
            let said = match e.split_once('\u{1}').filter(|(id, _)| *id == crate::edit_page::RESULT_FAILED) {
                Some((_, detail)) => crate::edit_page::result_failed(&self.i18n, detail),
                None => self.i18n.cannot_load(crate::source::name(&w.path), e),
            };
            self.say_failed(&[at], said);
            return;
        }
        self.start_encoding(&mut w, ctx);
        let dir = w.dest_dir();
        let mut open = page_header(ui, &self.i18n.t("convert-title"));
        let shown = crate::navigation::shown(w.dest_base(&self.base), &dir);
        let (subtitles, format, before) = (w.subtitles, w.options.format, (w.original.is_some() && w.large().is_none()).then_some(w.options));
        let press = self.convert_body(ui, &mut w, &shown);
        if self.heic_needs_ffmpeg(Some(format), Some(w.options.format)) {
            w.choose(format);
        }
        // The box of the subtitles changed: the frame grabbed again, the choice kept (#193).
        if w.subtitles != subtitles && let Some(with) = w.subtitles {
            self.frame_without_subtitles = !with;
            w.asked = ask();
            w.grabbing = self.convert_frame(&w.path.clone(), w.asked, with).is_some();
        }
        // Cancel does what Esc does: from the editor, back to the drawing (issue #106).
        if press == Some(Press::Cancel) {
            open = false;
        }
        if press == Some(Press::Save) {
            let final_name = self.convert_dest(&w).1;
            self.convert_save(ctx, &mut w, &dir, &final_name);
        }
        self.convert_pick(ctx, &mut w);
        open &= self.big_picture_page(ctx, &mut w.original, (&w.path, w.asked, w.at), false);
        if w.large().is_some() {
            w.large_from = before.or(w.large_from);
            open &= self.convert_large(ctx, &mut w);
        }
        // Taken out while drawn (it needs the rest of the app), put back unless closed.
        if open {
            self.convert = Some(w);
        }
    }

    /// The folder the new file goes into, and the name it gets there: the one typed, or the first
    /// free one beside it.
    pub(crate) fn convert_dest(&self, w: &Window) -> (String, String) {
        let dir = w.dest_dir();
        let typed = crate::batch::typed_name(&w.name, w.options.format);
        let name = self.convert_free(w, &dir, &typed).unwrap_or(typed);
        (dir, name)
    }

    /// Save pressed: the new file written as `final_name` in `dir`.
    pub(crate) fn convert_save(&mut self, ctx: &egui::Context, w: &mut Window, dir: &str, final_name: &str) {
        self.convert_save_to(ctx, w, dir, final_name, cfg!(windows));
    }

    /// `convert_save` on Windows (`windows`) or not: a test plays Windows on Linux.
    fn convert_save_to(&mut self, ctx: &egui::Context, w: &mut Window, dir: &str, final_name: &str, windows: bool) {
        let Some(Ok((bytes, _))) = &w.result else { return };
        // A name Windows cannot hold ("Beach 12:30" from a server) would go into a hidden stream
        // of another file: not written, said as Convert says it (DS6), the page left open.
        let to = pages::destination(w, self);
        if !crate::source::new_name_fits(to.as_ref().is_some_and(|s| crate::source::windows_folder(windows, s)), final_name) {
            log!("{}", failed_line("save as: name", &format!("{dir}{final_name}"), crate::fault::NAME_NOT_HERE, final_name));
            w.error = Some(self.i18n.error(crate::fault::NAME_NOT_HERE, final_name));
            return;
        }
        let (base, path, bytes) = (w.dest_base(&self.base).to_string(), format!("{dir}{final_name}"), bytes.clone());
        // A phone is given the whole file: never stopped (`quit_jobs`).
        let phone = matches!(to, Some(crate::source::Store::Mtp(_)));
        let stop = crate::save_stop::Stop::default();
        let sent = match (w.dest_store(), &self.loader) {
            _ if let Some(to) = to.as_ref().filter(|_| self.convert_whole(w)) => self.save_all_pages(ctx, w, (to.clone(), base.clone()), path.clone(), stop.clone()),
            (Some(store), _) => self.save_in_place(ctx, store, base.clone(), path.clone(), bytes, stop.clone()),
            (None, Some(loader)) if self.convert_free(w, dir, final_name).is_some() => {
                loader.save(path.clone(), bytes, stop.clone());
                true
            }
            // Without the folder's names (a listing gone or in error) the name shown may be taken,
            // the original's even: written under a name free there, read again (audit 27/11 F.3).
            (None, Some(loader)) => self.save_in_place(ctx, loader.store(), base.clone(), path.clone(), bytes, stop.clone()),
            (None, None) => false,
        };
        if sent {
            w.saving = Some((base.clone(), path.clone()));
            w.error = None;
            // Counted until written, the page closed or not: the ✕ asks meanwhile (LL3).
            self.ending.quit_jobs.saves.push(crate::quit_jobs::SaveAs { base, path, phone, stop });
        }
    }

    /// `name` if free in `dir`, where the file goes, otherwise the first free one beside it, from
    /// the names taken there: the grid's for its own place (`save_in_place` checks them again
    /// elsewhere), those read in a folder chosen (`folder`). `None`: not known, the grid has no
    /// good listing of that folder (gone, or in error). The names are looked through where they
    /// are, not gathered in a set: this runs at every frame (audit 3.10).
    fn convert_free(&self, w: &Window, dir: &str, name: &str) -> Option<String> {
        if let Some(f) = &w.folder {
            return Some(f.free(name));
        }
        self.listed_free(w.dest_base(&self.base), dir, name)
    }

    /// `name` if free in `dir` of the place `base`, otherwise the first free one beside it, from the
    /// names the grid has; `None`: it has no good listing of that folder.
    pub(crate) fn listed_free(&self, base: &str, dir: &str, name: &str) -> Option<String> {
        // What the grid does not show is taken too: a hidden "e (2).jpg" was overwritten, and a
        // file hidden by the filter of Ctrl+I (audit 6/12 F.1).
        let l = self.names_of(dir).filter(|_| base == self.base)?;
        let names = || l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).map(|p| crate::source::name(p).trim_end_matches('/')).chain(l.unseen.iter().map(String::as_str));
        let count = self.loader.as_ref().map_or(crate::trash::Count::HERE, |l| l.store().count());
        Some(crate::source::free_name_by(count, |n| names().any(|t| crate::source::same_name(t, n)), name))
    }

    /// Save as… from the editor, into a folder chosen, or with no good listing of its folder:
    /// written there (`place`, `folder`; `base`), under a name free there: the grid may show another place,
    /// whose names say nothing of that folder. `true`: sent.
    pub(crate) fn save_in_place(&self, ctx: &egui::Context, store: crate::source::Store, base: String, path: String, data: Arc<Vec<u8>>, stop: crate::save_stop::Stop) -> bool {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.rt.spawn(async move {
            let r = match crate::save_stop::write_free(&store, &path, data.to_vec(), &stop).await {
                Err(e) => Err(store.told(e).await),
                saved => saved,
            };
            let _ = tx.send(crate::loader::Msg::Saved(base, path, r));
            ctx.request_repaint();
        });
        true
    }

    /// Over the page, the question on a gain map too large for the memory, before the JPEG is made
    /// (`Window::large`). Open anyway makes it; Cancel goes back to the options before it, or closes the
    /// page (`false`) without any, as for a picture too large (`big_picture_page`).
    fn convert_large(&mut self, ctx: &egui::Context, w: &mut Window) -> bool {
        let Some(need) = w.large() else { return true };
        match self.big_picture_ask(ctx, need) {
            Some(true) => w.large_anyway = crate::view_memory::anyway(&self.base, &w.path, true),
            Some(false) => match w.large_from.take() {
                Some(before) => {
                    w.choose(before.format);
                    w.options = before;
                }
                None => return false,
            },
            None => {}
        }
        true
    }

    /// One encoding at a time (AVIF takes seconds): a change made meanwhile starts when it ends.
    fn start_encoding(&self, w: &mut Window, ctx: &egui::Context) {
        if w.busy && w.encoded_with != Some(w.options) {
            w.preview_stop.raise();
        }
        if !w.busy
            && w.encoded_with != Some(w.options)
            && w.large().is_none()
            && let Some(Ok((original, _, _))) = &w.original
        {
            // Never the number of another page's preview, which may still come (`ask`).
            w.generation = ask();
            w.busy = true;
            w.preview_stop = Default::default();
            // The old preview stays, under the sign of the work, until the new one is there: it
            // went grey and came back at every change (SL, Piero 5/12). Save waits for it.
            w.encoded_with = Some(w.options);
            let (original, options, generation, tx, ctx2, stop) = (original.clone(), w.options, w.generation, self.tx.clone(), ctx.clone(), w.preview_stop.flag());
            crate::logging::spawn_named("convert-preview", move || {
                let stopped = move || stop.load(std::sync::atomic::Ordering::Relaxed);
                let unwanted = stopped.clone();
                let r = crate::heic_write::stopping_when(stopped, || encoded(&original, &options)).map(|bytes| {
                    // Its halves made here too, not on the window's thread (audit 3.10).
                    let preview = if unwanted() { None } else { decoded_back(&original, &options, &bytes).map(Halved::of) };
                    (Arc::new(bytes), preview)
                });
                if tx.send(crate::loader::Msg::Encoded(generation, r)).is_ok() {
                    ctx2.request_repaint();
                }
            });
        }
    }

    /// Everything under the title (`panel`), and the button pressed.
    fn convert_body(&self, ui: &mut egui::Ui, w: &mut Window, folder: &str) -> Option<Press> {
        let i18n = &self.i18n;
        let original = match &w.original {
            None => {
                ui.centered_and_justified(|ui| ui.spinner());
                return None;
            }
            // Too large for the memory: the question is over the page (`convert_page`).
            Some(Err(e)) if crate::view_memory::need_of(e).is_some() => return None,
            Some(Err(e)) => {
                crate::error_bar::inline(ui, &i18n.cannot_load(crate::source::name(&w.path), e));
                return None;
            }
            Some(Ok(o)) => o.clone(),
        };
        // A new image has no file: no size on disk, no percentage of it (issue #99).
        let (image, tex, size) = (&original.0.image, &original.1, (!w.unsaved && w.frame.is_none()).then_some(original.2));
        let size_text = |(w, h): (u32, u32)| i18n.t_args("convert-pixels", &[("w", &w.to_string()), ("h", &h.to_string())]);
        // The other frames or pages are not in the new file shown: its size says nothing beside
        // that of the whole original.
        let one_of_more = self.convert_page_count(w).is_some() || w.place.is_none() && self.animated.contains(&w.path) && self.page_count(&w.path) != Some(1);
        let shown = panel::Shown {
            original: &original.0,
            // As the preview shows it: turned as in the viewer, the numbers of the new one.
            pixels: size_text(panes::shown_size((image.width(), image.height()), w.options.turn)),
            // The new file's own: swapped by a quarter turn made in the viewer, reduced for an ICO.
            saved: size_text(saved_size((image.width(), image.height()), &w.options)),
            size,
            compared: size.filter(|_| !one_of_more),
            folder,
        };
        self.save_page(ui, w, &shown, tex)
    }
}

/// What the viewer does after Save as… opened from it.
#[derive(Debug, PartialEq)]
enum ViewerAfter {
    /// The new file is in the open folder: the viewer goes to it.
    Show,
    /// It is in another folder or place: the viewer stays on the original, and says where.
    Stay,
}

/// The viewer after Save as…, opened from it or from the editor opened from it (`from_viewer`):
/// `None` when opened elsewhere (the grid, the editor opened from the grid) or nothing was saved
/// (`saved` none: cancelled or failed), which leaves it as it was.
fn viewer_after(from_viewer: bool, saved: Option<&str>, here: bool, open_dir: &str) -> Option<ViewerAfter> {
    let path = saved.filter(|_| from_viewer)?;
    Some(if here && crate::source::parent(path) == open_dir { ViewerAfter::Show } else { ViewerAfter::Stay })
}

/// The time of a frame with its thousandths: "1:02.345".
fn frame_clock(at: f64) -> String {
    let ms = (at.max(0.0) * 1000.0).round() as u64;
    format!("{}.{:03}", crate::mpv::clock((ms / 1000) as f64), ms % 1000)
}

/// The format Save as… opens on: that of the last one, unless this image is larger than it can
/// hold; then `default`, as before (JPEG, PNG for a new image from the editor).
fn proposed(last: Option<Format>, default: Format, side: u32) -> Format {
    last.filter(|&f| max_side(f).is_none_or(|max| side <= max)).unwrap_or(default)
}

/// The longest side the format's encoder writes: libwebp 16383, libjpeg-turbo 65500, GIF and TGA
/// 65535 (sizes in 16 bits), a PDF as the JPEG it starts with; the others have no limit an image reaches (ICO is reduced).
fn max_side(f: Format) -> Option<u32> {
    match f {
        Format::Webp => Some(16_383),
        Format::Jpeg | Format::Pdf => Some(crate::encode::pdf::JPEG_SIDE),
        Format::Gif | Format::Tga => Some(65_535),
        _ => None,
    }
}

/// Title of a page covering the window; `false` once closed (the window's ✕ or Esc, not Esc of a window over it).
pub(crate) fn page_header(ui: &mut egui::Ui, title: &str) -> bool {
    let mut open = !crate::theme::page_title(ui, title);
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.ctx().memory(|m| m.top_modal_layer()).is_none() {
        open = false;
    }
    ui.separator();
    open
}

/// The file Save writes: an Ultra HDR photo saved as JPEG with its metadata stays Ultra HDR, as
/// in Convert and resize (#66); otherwise the picture alone, with a Samsung photo's trailer.
fn encoded(original: &Original, o: &Options) -> Result<Vec<u8>, String> {
    match &original.hdr {
        Some(hdr) if keeps_hdr(o) => hdr.write(&original.image, o),
        _ => original.encode(o).map(|out| crate::save_back::with_tail_as(out, original.samsung_tail.as_deref(), o)),
    }
}

/// The file Save writes (`encoded`), as the page shows it: decoded back. Of a PDF the picture on
/// its page (Piero, 23/12: not the sheet with its margins), so that the PDF engine is not needed:
/// its JPEG, or without loss the very pixels, not compressed a second time only to be seen.
fn decoded_back(original: &Original, o: &Options, file: &[u8]) -> Option<egui::ColorImage> {
    match o.format {
        Format::Pdf if o.pdf_lossless => {
            let turned = o.turn.turned(&original.image);
            Some(crate::decode::preview(turned.as_ref().unwrap_or(&original.image)))
        }
        // A JPEG, or a PNG in black and white: `decode` knows which from its bytes.
        Format::Pdf => crate::decode::decode(&original.pdf_picture(o).ok()?, "x.png").ok(),
        f => crate::decode::decode(file, &format!("x.{}", f.ext())).ok(),
    }
}

/// Width and height of the file Save writes, from the original's: a quarter turn made in the
/// viewer swaps them, an ICO is reduced into 256 × 256 as `encode` does (with
/// `image::DynamicImage::resize`). Nothing else in Save as… changes them: the editor hands over
/// its result already cropped and resized.
fn saved_size((w, h): (u32, u32), o: &Options) -> (u32, u32) {
    let (w, h) = if o.turn.sideways() { (h, w) } else { (w, h) };
    let side = f64::from(crate::encode::ICO_SIDE);
    if o.format != Format::Ico || w.max(h) <= crate::encode::ICO_SIDE {
        return (w, h);
    }
    let ratio = f64::min(side / f64::from(w), side / f64::from(h));
    let fit = |s: u32| ((f64::from(s) * ratio).round() as u32).max(1);
    (fit(w), fit(h))
}

/// What the file Save writes leaves out of the original's metadata, too large for a JPEG (#217);
/// nothing for an Ultra HDR photo kept so, which gets back the original's own segments.
fn left_out(original: &Original, o: &Options) -> crate::encoders::LeftOut {
    match &original.hdr {
        Some(_) if keeps_hdr(o) => crate::encoders::LeftOut { unread: original.left_out(o).unread, ..Default::default() },
        _ => original.left_out(o),
    }
}

/// Only a JPEG with its metadata holds the gain map and the XMP that describes it.
fn keeps_hdr(o: &Options) -> bool {
    o.format == Format::Jpeg && o.meta != crate::meta_strip::Keep::Nothing
}

/// The log line of a step of Save as… that failed: what, on which file, and why (the text id,
/// when there is one, and the detail).
fn failed_line(what: &str, path: &str, id: &str, detail: &str) -> String {
    match id {
        "" => format!("{what} {path:?} failed: {detail}"),
        _ => format!("{what} {path:?} failed: {id} {detail}"),
    }
}

#[cfg(test)]
mod pdf_tests;
#[cfg(test)]
mod phone_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::I18n;
    use crate::transform::Turn;

    /// #415: HEIC remembered, proposed something else while FFmpeg was tried: chosen once it
    /// writes HEIC, unless the user changed the format; forgotten when it cannot be written.
    #[test]
    fn heic_chosen_when_ffmpeg_is_ready() {
        use crate::heic_write::State;
        let waiting = || {
            let mut w = Window::new("a.png".into());
            w.choose(Format::Jpeg);
            w.heic_later = Some(Format::Jpeg);
            w
        };
        let mut w = waiting();
        format_ui::heic_when_ready(&mut w, State::Checking);
        assert_eq!((w.options.format, w.heic_later), (Format::Jpeg, Some(Format::Jpeg)));
        format_ui::heic_when_ready(&mut w, State::Ready);
        assert_eq!((w.options.format, w.heic_later), (Format::Heic, None));
        assert!(w.name.ends_with(".heic"), "{}", w.name);
        // The user chose another format meanwhile: it stays.
        let mut w = waiting();
        w.choose(Format::Png);
        format_ui::heic_when_ready(&mut w, State::Ready);
        assert_eq!((w.options.format, w.heic_later), (Format::Png, None));
        // No FFmpeg that can: nothing more to wait for.
        for state in [State::Download, State::Unavailable] {
            let mut w = waiting();
            format_ui::heic_when_ready(&mut w, state);
            assert_eq!((w.options.format, w.heic_later), (Format::Jpeg, None));
        }
    }

    /// #416: the options changed and put back while a preview is made: the one made is thrown
    /// away (stopped for the change), and a new one is made for the options shown, not left
    /// waiting for ever on the old one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn preview_made_again_after_options_put_back() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::preview_made_again_after_options_put_back") {
            return;
        }
        let dir = folder("preview-back", &["a.png"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the first preview");
        // As if a preview of the options shown were being made.
        let w = h.app.convert.as_mut().unwrap();
        let (first, generation) = (w.options.format, w.generation + 1000);
        (w.busy, w.generation) = (true, generation);
        let other = if first == Format::Png { Format::Jpeg } else { Format::Png };
        w.choose(other);
        h.frame(Vec::new());
        h.app.convert.as_mut().unwrap().choose(first);
        h.frame(Vec::new());
        let ctx = h.ctx.clone();
        h.app.convert_encoded(&ctx, generation, Ok((Arc::new(Vec::new()), None)));
        h.until(|app| app.convert.as_ref().is_some_and(|w| w.generation != generation && w.result_ready()), "a new preview");
        assert_eq!(h.app.convert.as_ref().unwrap().options.format, first);
    }

    /// #415: the first Save as… of a session after one in HEIC, while FFmpeg is still tried (a fake
    /// one that sleeps): the format proposed is kept as waiting for HEIC, which comes once FFmpeg
    /// writes it.
    #[test]
    #[cfg(unix)]
    fn heic_remembered_waits_for_the_probe() {
        use crate::audit_family_1::{Harness, folder, own_folder_with_slow_ffmpeg};
        if own_folder_with_slow_ffmpeg("convert::tests::heic_remembered_waits_for_the_probe") {
            return;
        }
        let dir = folder("heic-later", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.app.save_as_format = Some(Format::Heic);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture read");
        assert_eq!(crate::heic_write::state(), crate::heic_write::State::Checking);
        let w = h.app.convert.as_mut().unwrap();
        assert_ne!(w.options.format, Format::Heic);
        assert_eq!(w.heic_later, Some(w.options.format));
        format_ui::heic_when_ready(w, crate::heic_write::State::Ready);
        assert_eq!(w.options.format, Format::Heic);
    }

    /// Save as… from the editor writes in the editor's place under a name free there, checked in
    /// that folder (the grid may list another place): a file already there is never replaced.
    #[test]
    fn saved_as_under_a_free_name_of_its_place() {
        let dir = std::env::temp_dir().join(format!("eyecansee-convert-free-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("p/a.png"), b"there before").unwrap();
        let store = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert_eq!(rt.block_on(crate::save_stop::write_free(&store, "p/b.png", b"b".to_vec(), &Default::default())).unwrap(), "p/b.png");
        assert_eq!(rt.block_on(crate::save_stop::write_free(&store, "p/a.png", b"new".to_vec(), &Default::default())).unwrap(), "p/a (2).png");
        assert_eq!(std::fs::read(dir.join("p/a.png")).unwrap(), b"there before");
        assert_eq!(std::fs::read(dir.join("p/a (2).png")).unwrap(), b"new");
        // A name that is only the case of the others is theirs (Windows, FAT, phones; audit 3.18).
        assert_eq!(rt.block_on(crate::save_stop::write_free(&store, "p/A.PNG", b"upper".to_vec(), &Default::default())).unwrap(), "p/A (3).PNG");
        assert_eq!(std::fs::read(dir.join("p/a.png")).unwrap(), b"there before");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A Save as… that cannot write leaves a line in the log naming the file and the reason.
    #[test]
    fn failed_save_said_in_the_log() {
        let dir = std::env::temp_dir().join(format!("eyecansee-convert-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A file where the folder should be: nothing can be written under it.
        std::fs::write(dir.join("p"), b"a file").unwrap();
        let store = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (id, detail) = rt.block_on(crate::save_stop::write_free(&store, "p/b.png", b"b".to_vec(), &Default::default())).unwrap_err();
        let line = failed_line("save as: write", "p/b.png", id, &detail);
        assert!(line.starts_with("save as: write \"p/b.png\" failed: "), "{line}");
        assert!(line.contains(id) && line.ends_with(&detail) && !detail.is_empty(), "{line}");
        assert_eq!(failed_line("save as: avif encoding", "a.jpg", "", "too big"), "save as: avif encoding \"a.jpg\" failed: too big");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Save in another format keeps an Ultra HDR photo Ultra HDR in JPEG with its metadata (#66);
    /// in another format, or without the metadata, the picture alone.
    #[test]
    fn ultra_hdr_only_in_jpeg_with_meta() {
        let file = crate::ultrahdr::tests::sample(64, 32);
        let mut original = Original::with_meta(crate::decode::decode_full(&file, "a.jpg").unwrap(), &file).alone();
        original.hdr = crate::ultrahdr::Source::of(Arc::new(file), Vec::new(), Vec::new()).map(Arc::new);
        let jpeg = Options { format: Format::Jpeg, ..Options::default() };
        assert!(crate::ultrahdr::is(&encoded(&original, &jpeg).unwrap()));
        let bare = encoded(&original, &Options { meta: crate::meta_strip::Keep::Nothing, ..jpeg }).unwrap();
        assert!(!crate::ultrahdr::is(&bare) && bare.starts_with(&[0xFF, 0xD8]));
        let png = encoded(&original, &Options { format: Format::Png, ..Options::default() }).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }

    /// HDRJPG: a photo whose gain map needs too much memory (here only said so): asked about before its
    /// JPEG is made, not for another format nor without the metadata. Cancel goes back to what was chosen
    /// before, or closes the page; Open anyway makes it, and is not asked again. Made up.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_large_gain_map_is_asked_about() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::a_large_gain_map_is_asked_about") {
            return;
        }
        let dir = folder("large-gain-map", &[]);
        let file = crate::ultrahdr::tests::sample(64, 32);
        std::fs::write(dir.join("a.jpg"), &file).unwrap();
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        let path = h.app.files()[0].path.clone();
        let page = |h: &mut Harness, format| {
            let image = crate::decode::decode_full(&file, "a.jpg").unwrap();
            let preview = Halved::of(crate::decode::preview(&image));
            let mut original = Original::with_meta(image, &file).alone();
            let source = crate::ultrahdr::Source::of(Arc::new(file.clone()), Vec::new(), Vec::new()).unwrap();
            original.hdr = Some(Arc::new(source.needing(Some(1 << 40))));
            h.app.save_as_format = Some(format);
            h.app.convert = Some(Window::new(path.clone()));
            h.app.convert_original(&h.ctx.clone(), Ok((Arc::new(original), preview, file.len() as u64)));
            for _ in 0..4 {
                h.frame(Vec::new());
            }
        };
        let asked = |h: &Harness| h.app.asking() && h.visible(&h.app.i18n.t("view-too-large-title"));
        let ready = |a: &crate::App| a.convert.as_ref().is_some_and(Window::result_ready);
        let made = |h: &Harness| h.app.convert.as_ref().and_then(|w| w.result.as_ref()?.as_ref().ok()).map(|(b, _)| (b.to_vec(), crate::ultrahdr::is(b)));
        page(&mut h, Format::Jpeg);
        assert!(asked(&h) && made(&h).is_none(), "made without asking: {:?}", h.painted);
        h.key(egui::Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.convert.is_none(), "Cancel of the first one leaves the page");
        page(&mut h, Format::Png);
        h.until(ready, "the PNG");
        assert!(!asked(&h), "asked for a PNG");
        let w = h.app.convert.as_mut().unwrap();
        w.options.meta = crate::meta_strip::Keep::Nothing;
        w.choose(Format::Jpeg);
        h.until(ready, "the JPEG without metadata");
        assert!(!asked(&h) && made(&h).is_some_and(|(_, hdr)| !hdr), "asked for a JPEG without the gain map");
        h.app.convert.as_mut().unwrap().options.meta = Options::default().meta;
        for _ in 0..4 {
            h.frame(Vec::new());
        }
        assert!(asked(&h), "not asked for the JPEG with it: {:?}", h.painted);
        let yes = h.app.i18n.t("view-open-anyway");
        let at = h.painted.iter().rev().find(|(t, _)| *t == yes).unwrap().1.center();
        h.click(at);
        h.until(ready, "the JPEG opened anyway");
        assert!(!asked(&h) && made(&h).is_some_and(|(_, hdr)| hdr), "no longer Ultra HDR");
    }

    /// Save as… of a plain Samsung photo as JPEG keeps its trailer (SEF: the time, the country)
    /// with all the metadata, as the viewer's Save does; without the place or without any
    /// metadata it goes with them; another format has no room for it (audit 6/12 E.1).
    #[test]
    fn samsung_trailer_kept_by_save_as() {
        use crate::meta_strip::Keep;
        let tail = crate::save_back::tests::SAMSUNG_TAIL;
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 * 6, y as u8 * 8, 9])));
        let file = [Original::with_meta(img, &[]).encode(&Options::default()).unwrap().as_slice(), tail].concat();
        // As the loader reads it for Save as… (`load_original`).
        let original = Original::with_meta_of(crate::decode::decode_full(&file, "a.jpg").unwrap(), &file, "a.jpg").alone();
        for keep in Keep::ALL {
            let out = encoded(&original, &Options { meta: keep, ..Options::default() }).unwrap();
            let end = crate::save_back::jpeg_end(&out).unwrap().0;
            assert_eq!(&out[end..], if keep == Keep::All { tail } else { &[][..] }, "{keep:?}");
        }
        let png = encoded(&original, &Options { format: Format::Png, ..Options::default() }).unwrap();
        assert!(png.starts_with(b"\x89PNG") && !png.ends_with(b"SEFT"));
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// The real Ultra HDR photos of the test files (`notes/test-files/online/telefono`, or
    /// `EYECANSEE_PHONE_SAMPLES`) saved as JPEG turned, as from the viewer: each stays Ultra HDR,
    /// photo and gain map turned, nothing after the gain map (#66).
    #[test]
    #[ignore = "phone photos of the private collection"]
    fn ultra_hdr_saved_live() {
        use image::GenericImageView;
        let dir = std::env::var_os("EYECANSEE_PHONE_SAMPLES").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files/online/telefono"), std::path::PathBuf::from);
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let bytes = std::fs::read(&path).unwrap();
            let Some(hdr) = crate::ultrahdr::Source::of(Arc::new(bytes.clone()), Vec::new(), Vec::new()) else { continue };
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let mut original = Original::with_meta_of(crate::decode::decode_full(&bytes, &name).unwrap(), &bytes, &name).alone();
            original.hdr = Some(Arc::new(hdr));
            let (w, h) = original.image.dimensions();
            let o = Options { format: Format::Jpeg, turn: Turn::default().then(crate::transform::Op::Cw), ..Options::default() };
            let d = encoded(&original, &o).unwrap();
            let (photo, gain) = crate::ultrahdr::split(&d).unwrap_or_else(|| panic!("{name}: no longer Ultra HDR"));
            assert_eq!(photo.len() + gain.len(), d.len(), "{name}: nothing after the gain map");
            let p = image::load_from_memory(photo).unwrap().dimensions();
            let g = image::load_from_memory(gain).unwrap().dimensions();
            assert_eq!(p, (h, w), "{name}");
            assert_eq!(g.0 > g.1, p.0 > p.1, "{name}: gain map {g:?} turned with the photo {p:?}");
            println!("{name}: {w}x{h} -> {p:?}, gain map {g:?}, {} bytes", d.len());
            seen += 1;
        }
        assert!(seen > 0, "no Ultra HDR photo in {}", dir.display());
    }

    /// A photo turned by a quarter in the viewer: Save as… says the size of the file it writes (a
    /// 1920 × 613 photo said 1920 × 613 under the new image), and the file has its pixels turned
    /// once, clockwise, with no EXIF orientation left to turn it again.
    #[test]
    fn turned_photo_saved_with_its_size() {
        use image::{GenericImageView, ImageDecoder};
        let cw = Turn::default().then(crate::transform::Op::Cw);
        let half = Turn::default().then(crate::transform::Op::Half);
        let jpeg = Options::default();
        assert_eq!(saved_size((1920, 613), &jpeg), (1920, 613));
        assert_eq!(saved_size((1920, 613), &Options { turn: cw, ..jpeg }), (613, 1920));
        assert_eq!(saved_size((1920, 613), &Options { turn: half, ..jpeg }), (1920, 613));
        // An ICO is reduced into 256 × 256, after the turn.
        let ico = Options { format: Format::Ico, ..jpeg };
        assert_eq!(saved_size((1920, 613), &ico), (256, 82));
        assert_eq!(saved_size((1920, 613), &Options { turn: cw, ..ico }), (82, 256));
        assert_eq!(saved_size((200, 100), &Options { turn: cw, ..ico }), (100, 200));
        // A JPEG whose EXIF says "turn by a quarter" (done when decoded), red at the top left, in
        // blocks of 16 pixels so that the JPEG keeps it red.
        let red = |p: image::Rgba<u8>| p[0] > 200 && p[1] < 80 && p[2] < 80;
        let img = image::RgbImage::from_fn(64, 32, |x, y| image::Rgb(if x < 16 && y < 16 { [255, 0, 0] } else { [255, 255, 255] }));
        let mut file = Vec::new();
        image::DynamicImage::ImageRgb8(img.clone()).write_to(&mut std::io::Cursor::new(&mut file), image::ImageFormat::Jpeg).unwrap();
        let exif = b"Exif\0\0II*\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00";
        let app1 = [&[0xFF, 0xE1][..], &(exif.len() as u16 + 2).to_be_bytes(), exif].concat();
        file.splice(2..2, app1);
        let original = Original::with_meta(image::DynamicImage::ImageRgb8(img), &file);
        for format in [Format::Jpeg, Format::Png, Format::Ico] {
            for turn in [Turn::default(), cw, half] {
                let o = Options { format, turn, ..Options::default() };
                let bytes = encoded(&original, &o).unwrap();
                let mut d = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().unwrap().into_decoder().unwrap();
                assert_eq!(d.orientation().unwrap(), image::metadata::Orientation::NoTransforms, "{format:?} {turn:?}");
                let back = image::DynamicImage::from_decoder(d).unwrap();
                assert_eq!(back.dimensions(), saved_size((64, 32), &o), "{format:?} {turn:?}");
                if turn == cw && format != Format::Ico {
                    // Turned clockwise: the top left corner is now at the top right.
                    assert!(red(back.get_pixel(24, 8)) && !red(back.get_pixel(8, 8)) && !red(back.get_pixel(8, 56)), "{format:?}");
                }
            }
        }
    }

    /// Issue #104: a new image is proposed as the PNG the editor names; a photo as a JPEG.
    #[test]
    fn new_image_proposed_as_png() {
        let w = Window::for_new_image("p/New image.png".into());
        assert_eq!((w.options.format, w.name.as_str()), (Format::Png, "New image.png"));
        let w = Window::new("p/beach.webp".into());
        assert_eq!((w.options.format, w.name.as_str()), (Format::Jpeg, "beach.jpg"));
    }

    /// Save as… opens on the format of the last one; an image larger than that format holds, on
    /// the format proposed before (JPEG, or PNG for a new image).
    #[test]
    fn save_as_proposes_the_last_format() {
        assert_eq!(proposed(None, Format::Jpeg, 4000), Format::Jpeg);
        assert_eq!(proposed(None, Format::Png, 800), Format::Png);
        assert_eq!(proposed(Some(Format::Avif), Format::Jpeg, 4000), Format::Avif);
        assert_eq!(proposed(Some(Format::Webp), Format::Png, 800), Format::Webp);
        assert_eq!(proposed(Some(Format::Webp), Format::Jpeg, 16_383), Format::Webp);
        assert_eq!(proposed(Some(Format::Webp), Format::Jpeg, 16_384), Format::Jpeg);
        assert_eq!(proposed(Some(Format::Gif), Format::Jpeg, 70_000), Format::Jpeg);
        assert_eq!(proposed(Some(Format::Png), Format::Jpeg, 70_000), Format::Png);
    }

    /// The limits of `max_side` are those of the encoders: one pixel more fails, the limit itself
    /// is written. The pixels are not black: a PDF has no such limit without a JPEG.
    #[test]
    fn max_side_is_the_encoders() {
        for f in Format::ALL {
            let Some(max) = max_side(f) else { continue };
            let o = Options { format: f, ..Options::default() };
            let at = |w| Original::with_meta(image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, 1, image::Rgb([200, 120, 40]))), &[]).alone().encode(&o);
            assert!(at(max).is_ok(), "{f:?} at {max}");
            assert!(at(max + 1).is_err(), "{f:?} at {}", max + 1);
        }
    }

    /// Save as… from the viewer, or from the editor opened from it: beside the original the viewer
    /// goes to the new file; in another folder or place it stays, and says where; cancelled or
    /// failed, or opened from the grid or the editor opened from the grid, nothing changes.
    #[test]
    fn viewer_after_save_as() {
        assert_eq!(viewer_after(true, Some("p/a.jpg"), true, "p/"), Some(ViewerAfter::Show));
        assert_eq!(viewer_after(true, Some("p/q/a.jpg"), true, "p/"), Some(ViewerAfter::Stay));
        assert_eq!(viewer_after(true, Some("a.jpg"), true, "p/"), Some(ViewerAfter::Stay));
        assert_eq!(viewer_after(true, Some("p/a.jpg"), false, "p/"), Some(ViewerAfter::Stay));
        assert_eq!(viewer_after(true, None, true, "p/"), None);
        assert_eq!(viewer_after(false, Some("p/a.jpg"), true, "p/"), None);
    }

    /// Issue #99: a new image has no file, so no size on disk and no percentage of it.
    #[test]
    fn no_ratio_without_a_file() {
        assert!(Window::for_new_image("p/New image.png".into()).unsaved);
        assert!(!Window::new("p/beach.jpg".into()).unsaved);
        assert_eq!(panes::ratio(42_159, None), None);
        assert_eq!(panes::ratio(42_159, Some(0)), None);
        assert_eq!(panes::ratio(50, Some(200)), Some(25));
    }

    /// Audit 27/11 F.3: with the folder's listing gone (an address from outside on the same source
    /// clears them) or in error, no name was taken: the name of the original stayed, and Save
    /// wrote over it, without a question and without the trash.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_without_the_listing_keeps_the_original() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::save_as_without_the_listing_keeps_the_original") {
            return;
        }
        let dir = folder("save-as-no-listing", &["a.jpg"]);
        let before = std::fs::read(dir.join("a.jpg")).unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        assert_eq!(h.app.convert.as_ref().map(|w| crate::batch::typed_name(&w.name, w.options.format)).as_deref(), Some("a.jpg"), "the name proposed is not the original's");
        h.app.listings.clear();
        let mut w = h.app.convert.take().unwrap();
        let (to, name) = h.app.convert_dest(&w);
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        h.app.convert = Some(w);
        h.until(|app| app.convert.is_none(), "saved");
        assert_eq!(std::fs::read(dir.join("a.jpg")).unwrap(), before, "the original written over");
        assert!(dir.join("a (2).jpg").is_file(), "the new file not beside it: {:?}", std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
    }

    /// Audit 6/12 F.1: with the filter of Ctrl+I on, Save as… looked for a free name among the
    /// names the filter lets through. "mare.jpg", hidden by "png", was free: no name beside it,
    /// and Save wrote over it, without a question and without the trash. The names hidden count
    /// as without the filter.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_keeps_a_file_the_filter_hides() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::save_as_keeps_a_file_the_filter_hides") {
            return;
        }
        let dir = folder("save-as-filter", &["mare.png", "mare.jpg"]);
        let before = std::fs::read(dir.join("mare.jpg")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        h.key_with(egui::Key::I, egui::Modifiers::COMMAND);
        h.frame(Vec::new());
        h.frame(vec![egui::Event::Text("png".into())]);
        let shown: Vec<String> = h.app.files().iter().map(|f| crate::source::name(&f.path).to_string()).collect();
        assert_eq!(shown, ["mare.png"], "the filter on");
        let png = h.app.files()[0].path.clone();
        h.app.open_convert(Some(png));
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded");
        h.app.convert.as_mut().unwrap().choose(Format::Jpeg);
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded as JPEG");
        let mut w = h.app.convert.take().unwrap();
        let (to, name) = h.app.convert_dest(&w);
        assert_eq!(name, "mare (2).jpg", "the name of a file hidden by the filter proposed as free");
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        h.app.convert = Some(w);
        h.until(|app| app.convert.is_none(), "saved");
        assert_eq!(std::fs::read(dir.join("mare.jpg")).unwrap(), before, "the file hidden by the filter written over");
        assert!(dir.join("mare (2).jpg").is_file(), "the new file not beside it: {:?}", std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
    }

    /// The same with View > Show: the files it leaves out count as taken. With Show videos, Save
    /// frame… of "clip.mp4" in JPEG proposed "clip.jpg", a photo the grid did not show, and wrote
    /// over it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_keeps_a_file_view_show_leaves_out() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::save_as_keeps_a_file_view_show_leaves_out") {
            return;
        }
        let dir = folder("save-as-show", &["clip.jpg"]);
        let before = std::fs::read(dir.join("clip.jpg")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 1 && app.listing_pending.is_empty(), "the folder listed");
        h.app.settings.show = crate::settings::Show::Videos;
        h.app.refresh();
        h.until(|app| app.files().is_empty() && app.listing_pending.is_empty(), "the folder read again with Show videos");
        // The page of Save frame… of a video of this folder, its frame encoded.
        let mut w = Window::new(format!("{}clip.mp4", h.app.dir));
        w.choose(Format::Jpeg);
        w.result = Some(Ok((Arc::new(b"the frame".to_vec()), None)));
        let (to, name) = h.app.convert_dest(&w);
        assert_eq!(name, "clip (2).jpg", "the name of a file left out by View > Show proposed as free");
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        let (jpg, beside) = (dir.join("clip.jpg"), dir.join("clip (2).jpg"));
        h.until(|_| beside.is_file() || std::fs::read(&jpg).ok() != Some(before.clone()), "the frame written");
        assert_eq!(std::fs::read(&jpg).unwrap(), before, "the file left out by View > Show written over");
    }

    /// D17 (16/12): Save as… took a name free in the folder's listing as free when writing too.
    /// A file of that name made after the listing (by another computer, on a server, where the
    /// grid is not read again by itself, or on a shared folder) was written over, without a
    /// question and without the trash. It stays; the new file gets the first name free then, as
    /// Save as… does without a listing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_keeps_a_file_made_after_the_listing() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::save_as_keeps_a_file_made_after_the_listing") {
            return;
        }
        let dir = folder("save-as-late", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 1 && app.listing_pending.is_empty(), "the folder listed");
        // The page of Save frame… of a video of this folder, its frame encoded.
        let mut w = Window::new(format!("{}clip.mp4", h.app.dir));
        w.choose(Format::Jpeg);
        w.result = Some(Ok((Arc::new(b"the frame".to_vec()), None)));
        let (to, name) = h.app.convert_dest(&w);
        assert_eq!(name, "clip.jpg", "the name free in the listing");
        // Made after the listing, no frame between: the grid does not know it.
        let (jpg, beside) = (dir.join("clip.jpg"), dir.join("clip (2).jpg"));
        std::fs::write(&jpg, b"made after the listing").unwrap();
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        h.until(|_| beside.is_file() || std::fs::read(&jpg).ok().as_deref() != Some(&b"made after the listing"[..]), "the frame written");
        assert_eq!(std::fs::read(&jpg).unwrap(), b"made after the listing", "the file made after the listing written over");
        h.until(|_| std::fs::read(&beside).ok().as_deref() == Some(&b"the frame"[..]), "the frame written beside it");
    }

    /// Save frame with the box of the subtitles changed (#193): the frame grabbed again replaces
    /// the one shown and is encoded again, in the format chosen.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_frame_grabbed_again_is_encoded_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::a_frame_grabbed_again_is_encoded_again") {
            return;
        }
        let dir = folder("save-as-again", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        let encoded = |app: &crate::App| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy && w.encoded_with == Some(w.options));
        h.until(encoded, "the picture encoded");
        h.app.convert.as_mut().unwrap().options.format = Format::Png;
        h.until(encoded, "encoded as PNG");
        let generation = h.app.convert.as_ref().unwrap().generation;
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(8, 6, image::Rgb([200, 10, 10])));
        let halved = Halved::of(crate::decode::preview(&image));
        h.app.convert_original(&h.ctx.clone(), Ok((Arc::new(Original::with_exif(image, None)), halved, 0)));
        h.until(|app: &crate::App| encoded(app) && app.convert.as_ref().unwrap().generation > generation, "the new frame encoded");
        let w = h.app.convert.as_ref().unwrap();
        assert_eq!(w.options.format, Format::Png, "the format chosen kept");
        assert_eq!(w.read().map(|o| o.image.width()), Some(8), "the new frame shown");
    }

    /// SL2 (Piero, 5/12 evening): while the new file was made again (the box With the subtitles,
    /// another format or quality), the size of the new file gave way to a taller line with a
    /// spinner, "Working out the size…", and the note of the metadata left out went: the part
    /// under the images changed height, so the previews shrank and grew back, the page jumped.
    /// The preview, the names over it (with the working sign or not) and the lines of the two images
    /// stay where they are, the note with them.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn previews_stay_in_place_while_made_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::previews_stay_in_place_while_made_again") {
            return;
        }
        let mut h = Harness::new(&folder("save-as-in-place", &["a.jpg"]));
        h.app.i18n = I18n::new("en");
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded");
        h.keep_painted = true;
        let note = "too large for a JPEG file";
        // The preview, the names over it (that of the new one says the work under way too) and what is
        // said of the two images.
        let places = |h: &mut Harness| {
            for _ in 0..4 {
                h.frame(Vec::new());
            }
            let name = |t: &str| t.split(" · Converting…").next().unwrap().to_string();
            let titles = |t: &str| matches!(name(t).as_str(), "Original" | "Converted");
            let lines = h.painted.iter().filter(|(t, _)| titles(t) || t.starts_with("JPEG · ") || t.starts_with("100% ") || t.contains(note)).map(|(t, r)| (name(t), r.min.y));
            (panel::tests::preview(h), lines.collect::<Vec<_>>())
        };
        fn w(h: &mut Harness) -> &mut Window {
            h.app.convert.as_mut().unwrap()
        }
        let ready = places(&mut h);
        // The frame of a video asked again: until it comes, the size is being worked out.
        w(&mut h).grabbing = true;
        let grabbing = places(&mut h);
        assert!(h.visible("Working out the size…") && h.visible("Converted · Converting…"), "the working signs not shown");
        assert_eq!(grabbing, ready, "the frame asked again moved the preview or the lines of the two images");
        w(&mut h).grabbing = false;
        assert_eq!(places(&mut h), ready, "back after the frame came");
        // A file encoded again (another quality), with the note of the metadata left out: it stays.
        w(&mut h).left_out = crate::encoders::LeftOut { exif: true, ..Default::default() };
        let with_note = places(&mut h);
        assert!(with_note.1.iter().any(|(t, _)| t.contains(note)), "the note of the metadata left out not shown");
        w(&mut h).busy = true;
        let encoding = places(&mut h);
        assert!(h.visible("Working out the size…"), "the working sign not shown");
        assert_eq!(encoding, with_note, "the new file encoded moved the preview, or the note went");
    }

    /// SL (Piero, 5/12): another format, or the frame of a video grabbed again (the box With the
    /// subtitles), left the preview of the new file grey until it was made again, a flash at every
    /// change. Both previews stay, frame after frame, until the new ones are there; meanwhile Save
    /// waits (it would write the file of before).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn previews_stay_until_the_new_ones() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::previews_stay_until_the_new_ones") {
            return;
        }
        let dir = folder("save-as-stays", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        let ready = |app: &crate::App| app.convert.as_ref().is_some_and(Window::result_ready);
        h.until(ready, "the picture encoded");
        let shown = |app: &crate::App| app.convert.as_ref().is_some_and(|w| matches!(w.original, Some(Ok(_))) && matches!(w.result, Some(Ok((_, Some(_))))));
        let kept_until_ready = |h: &mut Harness, what: &str| {
            let wait = crate::test_wait::Wait::new();
            loop {
                h.frame(Vec::new());
                assert!(shown(&h.app), "{what}: a preview went away while the new one was made");
                if ready(&h.app) {
                    break;
                }
                wait.check(|| format!("{what}: made again"));
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        h.app.convert.as_mut().unwrap().options.format = Format::Png;
        kept_until_ready(&mut h, "another format");
        // The box of the subtitles changed: the frame asked again, then it comes.
        h.app.convert.as_mut().unwrap().grabbing = true;
        h.frame(Vec::new());
        assert!(shown(&h.app) && !ready(&h.app), "Save on before the frame asked came");
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(16, 12, image::Rgb([200, 10, 10])));
        let halved = Halved::of(crate::decode::preview(&image));
        h.app.convert_original(&h.ctx.clone(), Ok((Arc::new(Original::with_exif(image, None)), halved, 0)));
        assert!(shown(&h.app) && !ready(&h.app), "the new frame came: the old preview of the new file went away, or Save on");
        kept_until_ready(&mut h, "the frame grabbed again");
        let w = h.app.convert.as_ref().unwrap();
        assert_eq!((w.read().map(|o| o.image.width()), w.options.format), (Some(16), Format::Png), "the new frame not shown, or the format chosen lost");
    }

    /// Q8 (DS6): Save as into a folder of Windows with a name Windows cannot hold ("Beach 12:30",
    /// the name of a file of a server) wrote into a hidden stream of an empty file "Beach 12".
    /// Not written: said in the page's bar, as Convert says it, and the page stays open to
    /// change the name; a name Windows holds is saved as before. Windows played on Linux.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_keeps_out_a_name_windows_cannot_hold() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::save_as_keeps_out_a_name_windows_cannot_hold") {
            return;
        }
        let dir = folder("save-as-windows-name", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        let names = || std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        let mut w = h.app.convert.take().unwrap();
        w.name = "Beach 12:30".into();
        let (to, name) = h.app.convert_dest(&w);
        assert_eq!(name, "Beach 12:30.jpg");
        h.app.convert_save_to(&h.ctx.clone(), &mut w, &to, &name, true);
        assert!(w.saving.is_none(), "sent to be written");
        assert_eq!(w.error, Some(h.app.i18n.error(crate::fault::NAME_NOT_HERE, &name)));
        h.app.convert = Some(w);
        // Time for a write sent all the same to land, and close the page.
        for _ in 0..10 {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(h.app.convert.is_some(), "the page closed");
        assert_eq!(names(), ["a.jpg"]);
        let mut w = h.app.convert.take().unwrap();
        w.name = "Beach 12h30".into();
        let (to, name) = h.app.convert_dest(&w);
        h.app.convert_save_to(&h.ctx.clone(), &mut w, &to, &name, true);
        h.app.convert = Some(w);
        h.until(|app| app.convert.is_none(), "saved");
        assert!(dir.join("Beach 12h30.jpg").is_file(), "{:?}", names());
    }

    /// Piero, 28/11: the yellow line that says the name is taken (`convert-exists`) wraps inside
    /// its column. In Italian in a window 700 points wide the row of the name, Save and Cancel
    /// is wider than the column, and the line wrapped as wide as that row: its end was cut off
    /// at the window's edge ("verrà salvato com").
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn name_taken_wraps_inside_a_narrow_window() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::name_taken_wraps_inside_a_narrow_window") {
            return;
        }
        let mut h = Harness::new(&folder("save-as-narrow", &["Twilight.jpg"]));
        h.size = eframe::egui::vec2(700.0, 760.0);
        h.app.i18n = I18n::new("it");
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        h.keep_painted = true;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let head = h.app.i18n.t_plain("convert-exists", &[("name", "")]);
        let head = head.split(':').next().unwrap();
        let line = h.painted.iter().find(|(t, _)| t.trim_start().starts_with(head)).unwrap_or_else(|| panic!("no yellow line: {:?}", h.painted));
        assert!(line.0.contains("Twilight (2).jpg"), "{}", line.0);
        assert!(line.1.right() <= 700.0, "the line goes to {} of a window 700 wide: {}", line.1.right(), line.0);
        // A name free, as long as that one: the room of the wrapped line stays (Piero, 14/12, #445).
        let row = |h: &Harness| h.painted.iter().find(|(t, _)| *t == format_ui::before(&h.app.i18n, &h.app.i18n.t("convert-name"))).expect("the name's row").1.top();
        let still = row(&h);
        for name in ["Twilighs", "Twilight", "Twilighu"] {
            h.app.convert.as_mut().unwrap().name = name.into();
            for _ in 0..3 {
                h.frame(Vec::new());
                assert_eq!(row(&h), still, "{name}: the images changed size");
            }
        }
    }

    /// SCL (Piero, 14/12, #445): the name the file will get was worked out before the name field
    /// was drawn, and compared after it with the name just typed: at every letter the yellow line
    /// came for one frame, with the name of before ("fffvv.jpg" beside a field that said
    /// "fffv.jpg", neither in the folder), and a name really taken was said one frame late. Typed
    /// with the events of the window, every frame looked at: the line is there only for a name
    /// taken, with the free name beside the one in the field, from the frame of the letter.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn name_taken_said_of_the_name_in_the_field_at_every_frame() {
        use crate::audit_family_1::own_folder;
        use eframe::egui::{Event, Key, Modifiers};
        if own_folder("convert::tests::name_taken_said_of_the_name_in_the_field_at_every_frame") {
            return;
        }
        // Made-up names, for the test.
        let mut h = save_as_typing("save-as-typing");
        let text = |s: &str| vec![Event::Text(s.into())];
        let back = || [true, false].map(|pressed| Event::Key { key: Key::Backspace, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }).to_vec();
        // What reaches the window, the name in the field after it, the name the line says (if any).
        let steps = [
            (text("m"), "m", None),
            (text("a"), "ma", None),
            (text("d"), "mad", None),
            (text("e"), "made", None),
            (text("-"), "made-", None),
            (text("u"), "made-u", None),
            (text("p"), "made-up", Some("made-up (2).jpg")),
            (text("s"), "made-ups", None),
            (back(), "made-up", Some("made-up (2).jpg")),
            // As in Piero's picture: a letter deleted, between two names that are not there.
            (back(), "made-u", None),
            (back(), "made-", None),
            (text("up.jpg"), "made-up.jpg", Some("made-up (2).jpg")),
            (text("x"), "made-up.jpgx", None),
        ];
        assert_eq!(line_of_the_name(&h).as_deref(), Some("Twilight (2).jpg"), "before typing");
        // Where the name's row is: under the images, it moves with their size (Piero, 14/12).
        let row = |h: &crate::audit_family_1::Harness| h.painted.iter().find(|(t, _)| *t == format_ui::before(&h.app.i18n, &h.app.i18n.t("convert-name"))).expect("the name's row").1.top();
        let still = row(&h);
        // Every frame that says something else, all listed: the frame of a letter was the wrong one.
        let mut wrong = Vec::new();
        for (n, (events, field, line)) in steps.into_iter().enumerate() {
            // The frame of the letter, and the ones after it (the page asks for one more itself).
            for frame in 0..4 {
                h.frame(if frame == 0 { events.clone() } else { Vec::new() });
                assert_eq!(h.app.convert.as_ref().unwrap().name, field, "step {n}, frame {frame}: the field");
                let said = line_of_the_name(&h);
                if said.as_deref() != line {
                    wrong.push(format!("step {n}, field {field:?}, frame {frame}: {said:?}, not {line:?}"));
                }
                if row(&h) != still {
                    wrong.push(format!("step {n}, field {field:?}, frame {frame}: the images changed size, the name's row at {}, not {still}", row(&h)));
                }
            }
        }
        assert!(wrong.is_empty(), "the yellow line:\n{}", wrong.join("\n"));
    }

    /// The same for another format chosen, which changes the name in the field: no line for one
    /// frame with the name of the format of before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn name_taken_not_said_for_a_frame_when_the_format_changes() {
        use crate::audit_family_1::{Harness, own_folder};
        use eframe::egui::Event;
        if own_folder("convert::tests::name_taken_not_said_for_a_frame_when_the_format_changes") {
            return;
        }
        let mut h = save_as_typing("save-as-format");
        h.frame(vec![Event::Text("made-up".into())]);
        h.frame(Vec::new());
        assert_eq!(line_of_the_name(&h).as_deref(), Some("made-up (2).jpg"));
        // A click on `text`, every frame of it looked at: the lines said, one per frame.
        let click = |h: &mut Harness, text: &str| {
            let at = h.painted.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} not painted: {:?}", h.painted)).1.center();
            let button = |pressed| Event::PointerButton { pos: at, button: eframe::egui::PointerButton::Primary, pressed, modifiers: eframe::egui::Modifiers::NONE };
            [vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], Vec::new(), Vec::new()].map(|events| {
                h.frame(events);
                (h.app.convert.as_ref().unwrap().name.clone(), line_of_the_name(h))
            })
        };
        let jpeg = (String::from("made-up"), Some(String::from("made-up (2).jpg")));
        assert!(click(&mut h, "JPEG").iter().all(|f| *f == jpeg), "the list of the formats opened");
        // "made-up.png" is not in the folder: from the frame the name changes, no line.
        let frames = click(&mut h, "PNG");
        assert_eq!(frames[4].0, "made-up.png", "PNG not chosen: {frames:?}");
        for (name, line) in &frames {
            assert_eq!(*line, (name == "made-up").then(|| "made-up (2).jpg".to_string()), "{frames:?}");
        }
    }

    /// Save as… open on "Twilight.jpg" in a folder that also has "made-up.jpg" (made-up names),
    /// the picture encoded, the whole name selected in its field: what is typed takes its place.
    fn save_as_typing(name: &str) -> crate::audit_family_1::Harness {
        use eframe::egui::{Key, Modifiers};
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder(name, &["Twilight.jpg", "made-up.jpg"]));
        let a = h.app.files().iter().find(|f| f.path.ends_with("Twilight.jpg")).unwrap().path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        h.keep_painted = true;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let field = h.painted.iter().find(|(t, _)| t == "Twilight.jpg").expect("the name field").1.center();
        h.click(field);
        h.key_with(Key::A, Modifiers::COMMAND);
        assert!(h.ctx.text_edit_focused(), "the name field has not the keys");
        h
    }

    /// The name in the yellow line of the last frame (`convert-exists`), if the line was painted.
    fn line_of_the_name(h: &crate::audit_family_1::Harness) -> Option<String> {
        let whole = h.app.i18n.t_plain("convert-exists", &[("name", "NAME-HERE")]);
        let (head, tail) = whole.split_once("NAME-HERE").unwrap();
        let mut lines = h.painted.iter().filter_map(|(t, _)| t.trim().strip_prefix(head)?.strip_suffix(tail));
        let line = lines.next().map(str::to_string);
        assert!(lines.next().is_none(), "two yellow lines: {:?}", h.painted);
        line
    }

    /// SCL (#445): Save writes the name the field shows, also when a letter and the click come
    /// together. A letter in the frame of the press is in the name, and a name taken gets the free
    /// one beside it; one in the frame of the release, or of the whole click, is not taken by the
    /// field (egui: the click takes the keys from it first) and is not in the name. Enter in the
    /// field saves nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_writes_the_name_the_field_shows() {
        use eframe::egui::{Event, Key, Modifiers, PointerButton};
        if crate::audit_family_1::own_folder("convert::tests::save_writes_the_name_the_field_shows") {
            return;
        }
        // The frames of each case, the letter "p" among them, and the file Save must write (none
        // for Enter): "made-up.jpg" is there from the start.
        type Frames = fn(Event, [Event; 3]) -> Vec<Vec<Event>>;
        let cases: [(&str, Frames, Option<&str>); 4] = [
            ("press", |p, [to, down, up]| vec![vec![to], vec![p, down], vec![up]], Some("made-up (2).jpg")),
            ("release", |p, [to, down, up]| vec![vec![to], vec![down], vec![p, up]], Some("made-u.jpg")),
            ("click", |p, [to, down, up]| vec![vec![p, to, down, up]], Some("made-u.jpg")),
            ("enter", |p, _| vec![vec![p, key(Key::Enter, true), key(Key::Enter, false)]], None),
        ];
        fn key(key: Key, pressed: bool) -> Event {
            Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }
        }
        for (case, frames, written) in cases {
            let name = format!("save-as-letter-{case}");
            let mut h = save_as_typing(&name);
            h.frame(vec![Event::Text("made-u".into())]);
            // The rows under the pictures move when the yellow line goes: found once they are still.
            for _ in 0..5 {
                h.frame(Vec::new());
            }
            let save = h.app.i18n.t("convert-save");
            let at = h.painted.iter().find(|(t, _)| *t == save).expect("Save").1.center();
            let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            for events in frames(Event::Text("p".into()), [Event::PointerMoved(at), button(true), button(false)]) {
                h.frame(events);
            }
            let saving = h.app.convert.as_ref().is_some_and(|w| w.saving.is_some());
            assert_eq!(saving, written.is_some(), "{case}: Save");
            h.until(|app| app.convert.as_ref().is_none_or(|w| w.saving.is_none()), "the file written");
            let mut names: Vec<String> = std::fs::read_dir(crate::audit_family_1::guard().join(&name)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            let mut wanted = vec!["Twilight.jpg", "made-up.jpg"];
            wanted.extend(written);
            wanted.sort_unstable();
            assert_eq!(names, wanted, "{case}");
        }
    }

    /// G2 (30/11): in Italian in a window 700 points wide or less, the row of the name went past
    /// the column and Cancel was cut at the window's edge; Browse… and the name of the metadata
    /// list went past it in narrower windows. In both languages, every 20 points from a 400 point
    /// window (the narrowest the toolbar is made for, #231), Save, Cancel and Browse… are whole
    /// inside the window, and from 460 points no control of the page goes past its right edge (at
    /// 400 some labels of the options do, by a few points); Save is under the name; where the rows fit,
    /// the metadata list is whole, with its name before it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn nothing_cut_in_a_narrow_window() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::nothing_cut_in_a_narrow_window") {
            return;
        }
        let mut h = Harness::new(&folder("save-as-cut", &["Twilight.jpg"]));
        h.keep_painted = true;
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        for lang in ["en", "it"] {
            h.app.i18n = I18n::new(lang);
            for width in (400..=1280).step_by(20).map(|w| w as f32) {
                let window = eframe::egui::vec2(width, 760.0);
                h.size = window;
                for _ in 0..3 {
                    h.frame(Vec::new());
                }
                let painted = |text: &str| h.painted.iter().find(|(t, _)| t == text).map(|(_, r)| *r).unwrap_or_else(|| panic!("{lang} {width}: {text:?} not painted"));
                // The text of a button 8 points inside the window's edge: the button whole.
                let button = |id: &str| {
                    let r = painted(&h.app.i18n.t(id));
                    assert!(r.right() <= width - 8.0 && r.bottom() <= window.y, "{lang} {width}: {id} cut, at {r:?}");
                    r.center().y
                };
                let (save, _, _) = (button("convert-save"), button("convert-cancel"), button("batch-browse"));
                if width >= 460.0 {
                    let right = h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter().map(|w| w.rect.right())).fold(f32::MIN, f32::max));
                    assert!(right <= width + 0.5, "{lang} {width}: a control up to {right}, past the window's right edge");
                }
                let field = painted("Twilight.jpg").center().y;
                assert!(save > field + 10.0, "{lang} {width}: Save not under the name ({save} against {field})");
                if width >= 1100.0 {
                    let kept = h.app.i18n.t(crate::meta_strip::Keep::All.label());
                    let (list, name) = (painted(&kept), painted(&format_ui::before(&h.app.i18n, &h.app.i18n.t("meta-keep"))));
                    let font = eframe::egui::TextStyle::Button.resolve(&h.ctx.global_style());
                    let whole = h.ctx.fonts_mut(|f| f.layout_no_wrap(kept.clone(), font, eframe::egui::Color32::WHITE).size().x);
                    assert!(list.width() >= whole - 1.5 && (list.center().y - name.center().y).abs() < 3.0 && name.right() < list.left(), "{lang} {width}: the metadata list: {list:?}, {whole}, {name:?}");
                }
            }
        }
    }

    /// Audit 3.10: the name the new file gets was worked out at every frame from a set of every
    /// name of the folder, made again each time, one string per file: with thousands of files,
    /// megabytes asked for at every movement of the mouse. Nothing as large as the folder now, and
    /// the name is the same (upper and lower case alike, as `free_name`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_name_shown_does_not_copy_the_folder() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::the_name_shown_does_not_copy_the_folder") {
            return;
        }
        let dir = folder("save-as-names", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        let parent = crate::source::parent(&a);
        h.app.open_convert(Some(a));
        let Some(Ok(l)) = h.app.listings.get_mut(&parent) else { panic!("no listing of {parent:?}") };
        let file = |name: String| crate::source::File { path: format!("{parent}{name}"), size: 1, modified: String::new() };
        l.files.extend((0..20_000).map(|i| file(format!("photo {i:05}.jpg"))));
        l.files.push(file("A (2).JPG".into()));
        let w = h.app.convert.take().unwrap();
        let ((_, name), most) = crate::test_alloc::peak(|| h.app.convert_dest(&w));
        println!("convert_dest with 20 002 names: {most} bytes at most");
        assert_eq!(name, "a (3).jpg");
        assert!(most < 64 << 10, "{most} bytes asked for to name the file in a folder of 20 002");
    }

    /// Whether a photo with something covered records its place is read from its metadata once for
    /// each format, not at every frame.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_place_is_looked_for_once() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::encode::PLACES_ASKED;
        if own_folder("convert::tests::the_place_is_looked_for_once") {
            return;
        }
        let dir = folder("save-as-place", &[]);
        let field = exif::Field { tag: exif::Tag::Model, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![b"Made Up".to_vec()]) };
        let photo = Original::with_exif(image::DynamicImage::new_rgb8(40, 30), crate::meta::write_exif(&[field], true));
        std::fs::write(dir.join("a.jpg"), photo.encode(&Options::default()).unwrap()).unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.app.convert.as_mut().unwrap().covered = true;
        for format in [Format::Jpeg, Format::Png] {
            PLACES_ASKED.set(0);
            h.until(|app| app.convert.as_ref().is_some_and(|w| w.original.is_some()), "the picture read");
            h.app.convert.as_mut().unwrap().choose(format);
            for _ in 0..5 {
                h.frame(Vec::new());
            }
            assert_eq!(PLACES_ASKED.get(), 1, "{format:?}");
        }
    }

    /// Audit 3.10: the halved copies of the original and of the file encoded (`picture_halves`)
    /// were made on the window's thread, when each arrived: at every change of quality. Now in
    /// the threads that read and encode, sent with the picture.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_halves_are_not_made_on_the_window_thread() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::the_halves_are_not_made_on_the_window_thread") {
            return;
        }
        let dir = folder("save-as-halves", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        let before = crate::mipmap::halves_made_here();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        let made = crate::mipmap::halves_made_here() - before;
        assert_eq!(made, 0, "halved copies made {made} times on the window's thread");
    }

    /// #366: a picture opened from outside (a double click in the file manager) while the Save as
    /// page is open was opened at once behind it: viewer and folder changed unseen, and the message
    /// after Save said the picture shown was the original. Held, as with the editor open, and
    /// opened when the page closes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_address_from_outside_waits_for_save_as() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::an_address_from_outside_waits_for_save_as") {
            return;
        }
        let dir = folder("save-as-held/a", &["a.jpg"]);
        let other = folder("save-as-held/b", &["b.jpg"]);
        let mut h = Harness::new(&dir);
        let (a, start) = (h.app.files()[0].path.clone(), h.app.dir.clone());
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Ok(_))) && !w.busy), "the picture encoded");
        h.app.tx.send(crate::loader::Msg::Open(other.join("b.jpg").display().to_string())).unwrap();
        for _ in 0..20 {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!((h.app.dir.as_str(), h.app.convert.is_some()), (start.as_str(), true), "the folder changed behind the Save as page");
        h.app.convert = None;
        h.until(|app| app.dir.ends_with("save-as-held/b/"), "the address held opened once the page closed");
    }

    /// The photo `file` of a folder of its own turned in the viewer by `op`, saved with Save as…
    /// beside it in `format` (RF): frame by frame until the new file is drawn, the original, while
    /// the viewer is still on it, is drawn as it was turned, never as it is on disk; it is not
    /// "Changed, not saved", Save is off, and closing asks nothing. Save as… opened with
    /// Ctrl+Shift+S, or, for a format Save cannot write back (HEIC), from the message of Ctrl+S,
    /// as Piero did. The folder read again reaches the app only once the original has been drawn
    /// in `ON_ORIGINAL` frames since the save (`pass_messages`): read at once (on one core, in the
    /// CI) it came in the same frame as the end of the save, and the viewer went to the new file
    /// with no frame on the original to check.
    fn save_as_keeps_the_turn(name: &str, file: &str, op: crate::transform::Op, format: Format) {
        let (mut h, before, turned) = crate::audit_family_1::turned_photo(name, file, op);
        let a = h.app.files()[0].path.clone();
        // Zoomed in: the new file is seen as closely, at the same place.
        h.key(egui::Key::Plus);
        h.frame(Vec::new());
        let zoom = (h.app.zoom, h.app.pan);
        assert!(zoom.0.is_some(), "not zoomed");
        if crate::encode::saves_back(file) {
            h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        } else {
            h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
            let offered = h.app.notice.as_ref().and_then(|n| n.save_as.clone());
            assert!(matches!(offered, Some(crate::actions::Act::Convert(None))), "{file}: Save as… not offered by Ctrl+S");
            // Its button, as `notice_window` does it.
            (h.app.act, h.app.notice) = (offered, None);
            h.frame(Vec::new());
        }
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded");
        h.app.convert.as_mut().unwrap().choose(format);
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded in the format chosen");
        let mut w = h.app.convert.take().unwrap();
        assert!(w.from_viewer);
        let (to, name) = h.app.convert_dest(&w);
        // From here the app's messages go through the test (`pass_messages`).
        let (relay, rx) = std::sync::mpsc::channel();
        let from_loader = std::mem::replace(&mut h.app.rx, rx);
        let (dir, mut listings) = (h.app.dir.clone(), Vec::new());
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        h.app.convert = Some(w);
        let saved = format!("{}{name}", h.app.dir);
        let viewed = |app: &crate::App| app.viewing.and_then(|i| app.files().get(i)).map(|f| f.path.clone());
        // Frame by frame until the new file is read and drawn, then ten more: never "Loading".
        let (mut on_original, mut held, mut read, wait) = (0, 0, None, crate::test_wait::Wait::new());
        while read.is_none_or(|n| n < 10) {
            pass_messages(&from_loader, &relay, &mut listings, &dir, on_original < ON_ORIGINAL);
            h.frame(Vec::new());
            let quads = h.large_pictures();
            assert!(!quads.contains(&before), "{op:?}, frame {on_original}: the photo drawn as before its turn: {quads:?}");
            if h.app.convert.is_none() {
                assert!(!h.app.turn_unsaved() && !h.visible(" Changed, not saved ") && h.app.save_off().is_some(), "{op:?}: the original is still changed, not saved");
                assert!(quads.len() == 1 && !h.visible("Loading the file…"), "{op:?}: \"Loading\" in place of the photo: {quads:?}");
                match viewed(&h.app) {
                    Some(p) if p == a => {
                        assert_eq!(quads, [turned], "{op:?}, frame {on_original}: the original not drawn as turned");
                        assert!(!h.app.can_save(), "{op:?}: Save would write the original over");
                        on_original += 1;
                    }
                    Some(p) if p == saved && h.app.viewing.is_some_and(|i| h.app.full.contains_key(&i)) => read = Some(read.map_or(0, |n| n + 1)),
                    Some(p) if p == saved => held += 1,
                    p => panic!("{op:?}: the viewer on {p:?}"),
                }
            }
            wait.check(|| format!("{op:?}: the new file shown"));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        println!("{op:?}: {on_original} frames on the original, {held} on the new file held, then {:?}", h.large_pictures());
        assert!(on_original >= ON_ORIGINAL, "{op:?}: the viewer left the original before the folder read again reached it");
        assert_eq!((h.app.zoom, h.app.pan), zoom, "{op:?}: the zoom or the place in the picture changed");
        // The ✕ goes back to the grid, without the question about changes.
        pass_messages(&from_loader, &relay, &mut listings, &dir, false);
        h.close();
        assert!(h.app.after_turn.is_none() && h.app.viewing.is_none(), "{op:?}: closing asked about the original");
    }

    /// The frames on the original that `save_as_keeps_the_turn` checks before the folder read
    /// again reaches the app.
    const ON_ORIGINAL: usize = 3;

    /// The messages of the loader (`from`) handed to the app (`to`, the other end of its `rx`),
    /// but the listings of the folder `dir`, kept in `listings` while `hold`, then handed in the
    /// order they came.
    fn pass_messages(from: &std::sync::mpsc::Receiver<crate::loader::Msg>, to: &std::sync::mpsc::Sender<crate::loader::Msg>, listings: &mut Vec<crate::loader::Msg>, dir: &str, hold: bool) {
        use crate::loader::Msg;
        if !hold {
            listings.drain(..).for_each(|msg| to.send(msg).unwrap());
        }
        for msg in from.try_iter() {
            match msg {
                Msg::Listed(_, ref d, _) if hold && d == dir => listings.push(msg),
                msg => to.send(msg).unwrap(),
            }
        }
    }

    /// RF (Piero, 6/12 morning): a photo turned in the viewer and saved with Save as… in its
    /// folder showed for an instant as it was before the turn, then turned again (the new file):
    /// the turn was dropped at once, while the viewer stayed on the original until the folder,
    /// read again, had the new file. Turned and flipped, in several formats.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_from_the_viewer_never_shows_the_turn_undone() {
        if crate::audit_family_1::own_folder("convert::tests::save_as_from_the_viewer_never_shows_the_turn_undone") {
            return;
        }
        use crate::transform::Op;
        // Piero's way: a format Save refuses, Ctrl+S, then Save as… from its message.
        save_as_keeps_the_turn("save-as-refused", "a.tga", Op::Cw, Format::Jpeg);
        // The way is the same for every format: a few of them.
        for (name, op, format) in [("save-as-turned-cw", Op::Cw, Format::Jpeg), ("save-as-turned-flip", Op::FlipH, Format::Png), ("save-as-turned-half", Op::Half, Format::Webp), ("save-as-turned-ccw", Op::Ccw, Format::Avif)] {
            save_as_keeps_the_turn(name, "a.png", op, format);
        }
    }

    /// A photo larger than a texture (16384 px, shown with one of 8192: two pixels of the file for
    /// each of the texture), zoomed in, then saved with Save as… beside it: the new file is seen
    /// as closely as the original was, while the page's picture is held for it and once it is
    /// read, and the status bar says the same zoom all along. Twice: at 1500%, under the 2000% of
    /// the Options, and at 2000%. The folder read again reaches the app after `ON_ORIGINAL` frames
    /// on the original, the new file's picture after `HELD` frames on the one held for it, as a
    /// large photo takes to be read (`hold`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_keeps_the_zoom_of_a_photo_larger_than_a_texture() {
        if crate::audit_family_1::own_folder("convert::tests::save_as_keeps_the_zoom_of_a_photo_larger_than_a_texture") {
            return;
        }
        let seen: Vec<String> = [("save-as-large-1500", 15.0), ("save-as-large-2000", 20.0)].into_iter().map(|(name, asked)| zoom_through_save_as(name, asked)).collect();
        println!("{}", seen.join("\n"));
        let wrong: Vec<&String> = seen.iter().filter(|s| s.contains("WRONG")).collect();
        assert!(wrong.is_empty(), "the zoom changed with Save as…:\n{}", seen.join("\n"));
    }

    /// The frames on the picture held for the new file that
    /// `save_as_keeps_the_zoom_of_a_photo_larger_than_a_texture` checks before the file's own
    /// picture reaches the app.
    const HELD: usize = 3;

    /// A photo of 16384 x 64 pixels in a folder `name` of its own, shown at `asked` of its file's
    /// pixels (15 = 1500%), saved with Save as… beside it as PNG: what the zoom was in each stage
    /// (on the original, on the picture held for the new file, on the new file read), as the
    /// scale of the texture and as the status bar says it; "WRONG" where it is not as before.
    fn zoom_through_save_as(name: &str, asked: f32) -> String {
        use crate::audit_family_1::{Harness, folder};
        use crate::loader::Msg;
        let dir = folder(name, &[]);
        image::DynamicImage::new_rgb8(16384, 64).save(dir.join("a.png")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.i18n = I18n::new("en");
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0) && app.full.contains_key(&0), "the photo shown");
        let a = h.app.files()[0].path.clone();
        assert_eq!(h.app.own_sizes.get(&a), Some(&[16384, 64]), "{name}: the photo is not reduced to a texture");
        // Typed in the status bar.
        h.app.zoom_bar.ask = Some(crate::zoom::Ask::To(asked));
        h.frame(Vec::new());
        h.frame(Vec::new());
        let before = (h.app.zoom, h.app.zoom_shown);
        assert_eq!(before, (Some(asked * 2.0), asked), "{name}: not zoomed to {asked}");
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded");
        h.app.convert.as_mut().unwrap().choose(Format::Png);
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded as PNG");
        let mut w = h.app.convert.take().unwrap();
        assert!(w.from_viewer);
        let (to, new) = h.app.convert_dest(&w);
        // From here the app's messages go through the test: the listings of the folder and the
        // pictures read are kept back (`hold`).
        let (relay, rx) = std::sync::mpsc::channel();
        let from_loader = std::mem::replace(&mut h.app.rx, rx);
        let (folder_open, mut listings, mut pictures) = (h.app.dir.clone(), Vec::new(), Vec::new());
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &new);
        h.app.convert = Some(w);
        let saved = format!("{}{new}", h.app.dir);
        let viewed = |app: &crate::App| app.viewing.and_then(|i| app.files().get(i)).map(|f| f.path.clone());
        let (mut on_original, mut held, mut read, wait) = (0, 0, None, crate::test_wait::Wait::new());
        let mut seen: Vec<(&str, Option<f32>, f32, usize)> = Vec::new();
        while read.is_none_or(|n| n < 10) {
            for msg in from_loader.try_iter() {
                match msg {
                    Msg::Listed(_, ref d, _) if *d == folder_open => listings.push(msg),
                    Msg::Loaded { thumb: false, .. } => pictures.push(msg),
                    msg => relay.send(msg).unwrap(),
                }
            }
            if on_original >= ON_ORIGINAL {
                listings.drain(..).for_each(|msg| relay.send(msg).unwrap());
            }
            if held >= HELD {
                pictures.drain(..).for_each(|msg| relay.send(msg).unwrap());
            }
            h.frame(Vec::new());
            if h.app.convert.is_none() {
                assert!(!h.visible("Loading the file…"), "{name}: \"Loading\" in place of the photo");
                let stage = match viewed(&h.app) {
                    Some(p) if p == a => {
                        on_original += 1;
                        "on the original"
                    }
                    Some(p) if p == saved && h.app.viewing.is_some_and(|i| h.app.full.contains_key(&i)) => {
                        read = Some(read.map_or(0, |n| n + 1));
                        "on the new file read"
                    }
                    Some(p) if p == saved => {
                        held += 1;
                        "on the picture held for the new file"
                    }
                    p => panic!("{name}: the viewer on {p:?}"),
                };
                match seen.last_mut() {
                    Some(last) if (last.0, last.1, last.2) == (stage, h.app.zoom, h.app.zoom_shown) => last.3 += 1,
                    _ => seen.push((stage, h.app.zoom, h.app.zoom_shown, 1)),
                }
            }
            wait.check(|| format!("{name}: the new file shown, after {seen:?}"));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(on_original >= ON_ORIGINAL && held >= HELD, "{name}: {on_original} frames on the original, {held} on the picture held");
        let width = image::image_dimensions(dir.join(&new)).map(|(w, _)| w);
        assert_eq!(width.ok(), Some(16384), "{name}: the new file {saved:?} is not as large as the original");
        stages_said(name, before, &seen)
    }

    /// The stages of `zoom_through_save_as` (stage, scale, what the status bar says, frames), one
    /// line each, "WRONG" where the zoom is not as `before`.
    fn stages_said(name: &str, before: (Option<f32>, f32), seen: &[(&str, Option<f32>, f32, usize)]) -> String {
        let line = |&(stage, zoom, shown, frames): &(&str, Option<f32>, f32, usize)| {
            let wrong = if zoom != before.0 {
                "  WRONG: the zoom changed"
            } else if (shown - before.1).abs() > 0.005 {
                "  WRONG: the status bar says another zoom"
            } else {
                ""
            };
            format!("  {stage}, {frames} frames: scale {zoom:?}, status bar {:.0}%{wrong}", shown * 100.0)
        };
        format!("{name}, at {:.0}% (scale {:?}) before Save as…:\n{}", before.1 * 100.0, before.0, seen.iter().map(line).collect::<Vec<_>>().join("\n"))
    }

    /// The same photo larger than a texture, at 1500% in the viewer, renamed there (F2): its
    /// picture is not read again and follows it under the new name, seen as closely, and the
    /// status bar says the same zoom.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn rename_keeps_the_zoom_of_a_photo_larger_than_a_texture() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("convert::tests::rename_keeps_the_zoom_of_a_photo_larger_than_a_texture") {
            return;
        }
        let dir = folder("rename-large", &[]);
        image::DynamicImage::new_rgb8(16384, 64).save(dir.join("a.png")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0) && app.full.contains_key(&0), "the photo shown");
        let a = h.app.files()[0].path.clone();
        h.app.zoom_bar.ask = Some(crate::zoom::Ask::To(15.0));
        h.frame(Vec::new());
        h.frame(Vec::new());
        let before = (h.app.zoom, h.app.zoom_shown);
        assert_eq!(before, (Some(30.0), 15.0), "not zoomed to 1500%");
        h.app.loader.as_ref().unwrap().rename(a, "z.png".into());
        h.until(|app| app.files().iter().any(|f| f.path.ends_with("z.png")) && app.listing_pending.is_empty(), "the folder read again");
        for _ in 0..10 {
            h.frame(Vec::new());
        }
        let shown = h.app.viewing.and_then(|i| h.app.files().get(i)).map(|f| f.path.clone());
        assert!(shown.as_deref().is_some_and(|p| p.ends_with("z.png")) && h.app.zoom_of == h.app.viewing, "the viewer did not follow the photo renamed: {shown:?}");
        assert_eq!((h.app.zoom, h.app.zoom_shown), before, "the zoom (scale, then what the status bar says) changed with the rename");
    }

    /// RF, saved in another folder (`ViewerAfter::Stay`): the viewer stays on the original, which
    /// is drawn turned until saved, then as it is on disk (its turn is in the other file), and
    /// never turned again after that: no flicker; not changed, closing asks nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_elsewhere_leaves_the_original_as_on_disk() {
        use crate::audit_family_1::{own_folder, turned_photo};
        if own_folder("convert::tests::save_as_elsewhere_leaves_the_original_as_on_disk") {
            return;
        }
        let (mut h, before, turned) = turned_photo("save-as-elsewhere", "a.png", crate::transform::Op::Cw);
        let a = h.app.files()[0].path.clone();
        // The paths of the app go from its base, "/".
        let other = format!("{}other/", h.app.dir);
        std::fs::create_dir_all(format!("{}{other}", h.app.base)).unwrap();
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        h.until(|app| app.convert.as_ref().is_some_and(Window::result_ready), "the picture encoded");
        let mut w = h.app.convert.take().unwrap();
        let (_, name) = h.app.convert_dest(&w);
        h.app.convert_save(&h.ctx.clone(), &mut w, &other, &name);
        h.app.convert = Some(w);
        h.until(|app| app.convert.is_none(), "saved");
        let mut seen: Vec<Vec<_>> = Vec::new();
        // Until it is drawn as on disk, then ten frames more.
        let (wait, mut after) = (crate::test_wait::Wait::within(60), 0);
        while after < 10 {
            wait.check(|| format!("the original drawn as on disk: {:?}", seen.last()));
            h.frame(Vec::new());
            // Shown again as on disk together with the message: not one frame without it, nor "Loading".
            if h.large_pictures().as_slice() == [before] && !seen.iter().any(|d| d.as_slice() == [before]) {
                assert!(h.visible("Image saved"), "the original as on disk before the message");
            }
            assert_eq!(h.app.viewing.and_then(|i| h.app.files().get(i)).map(|f| f.path.as_str()), Some(a.as_str()), "the viewer left the original");
            assert!(!h.app.turn_unsaved() && !h.visible(" Changed, not saved "), "the original is still changed");
            seen.push(h.large_pictures());
            after += usize::from(seen.iter().any(|d| d.as_slice() == [before]));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(seen.iter().all(|d| d.len() == 1), "a frame without the picture: {seen:?}");
        let first_undone = seen.iter().position(|d| d.as_slice() == [before]).expect("the original never drawn as on disk");
        assert!(seen[..first_undone].iter().all(|d| d.as_slice() == [turned]), "before it, not drawn turned: {seen:?}");
        assert!(seen[first_undone..].iter().all(|d| d.as_slice() == [before]), "drawn turned again: {seen:?}");
        let names = |d: &str| std::fs::read_dir(format!("{}{d}", h.app.base)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(names(&other), std::slice::from_ref(&name), "beside the original: {:?}", names(&h.app.dir));
        h.close();
        assert!(h.app.after_turn.is_none(), "closing asked about the original");
    }
}
