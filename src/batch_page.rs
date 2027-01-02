//! Convert and resize several images: the window with the choices, then how the work is going,
//! then what was done. The work itself is in `batch`.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use eframe::egui;

use crate::audio_job::AudioJob;
use crate::batch_summary::{Outcome, summary};
use crate::batch::{Dest, Drawn, Filter, Job, Progress, Size};
use crate::batch::pdf::file_name;
use crate::cad_convert::Target;
use crate::encode::{Format, Options};
use crate::audio_convert::Sound;
use crate::batch_video::{SoundForm, VideoForm, audio_rows, sound_rows, video_rows};
use crate::ffmpeg::{Codec, Quality, Video};
use crate::folder_pick::{Picker, pick_ui};
use crate::i18n::I18n;
use crate::transform::{Op, Turn};
use crate::save_dialogs::{md, notice_text};
use crate::selection::{CONVERTED, Kind, META_COPIED, PLAYED, left_out_id, split};
use crate::{App, source};

mod dest;
mod rows;
mod window_log;

use rows::form_ui;
pub(crate) use rows::size_fields;
pub(crate) use window_log::encoder_line;

/// Where the new files go.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Next,
    Sub,
    /// A folder written or chosen: on this computer or on another device.
    Other,
}

/// The choices, kept for the next time while the program is open; those of a window cancelled
/// are forgotten (`Form::cancelled`).
#[derive(Clone)]
pub struct Form {
    pub(crate) format: Option<Format>,
    options: Options,
    /// As PDF, all the pictures in one (#22), and the name typed for it, that of the folder at
    /// first; `several`: more than one picture is chosen, so there is something to join.
    one_pdf: bool,
    pdf_name: String,
    several: bool,
    /// One size of each kind with its measures (`Size::KINDS`), and which one is chosen.
    sizes: [Size; 9],
    size: usize,
    filter: Filter,
    enlarge: bool,
    flip_h: bool,
    flip_v: bool,
    /// Clockwise quarter turns, 0 to 3.
    quarter: u8,
    /// The turn and the flips are shown, not only told: closed whenever the window opens.
    turn_open: bool,
    place: Place,
    sub_name: String,
    /// Address of the other folder, as the address bar takes it.
    other: String,
    /// Browse… was pressed: the chooser opens after drawing.
    browse: bool,
    /// The folder chooser, open in place of the choices.
    picker: Option<Picker>,
    /// What the selection holds, set when the window opens.
    images: bool,
    /// JPEGs among them: in another format an Ultra HDR one loses its HDR (#65).
    jpegs: bool,
    videos: bool,
    video: VideoForm,
    /// Audio files among them, and what they become (#120).
    audios: bool,
    sound: SoundForm,
    /// CAD drawings exported (`Drawn`): the window shows just their format, size and destination.
    drawing: bool,
    /// Not a picture: SVG or the other AutoCAD format (`None`: a picture of `side` pixels).
    kept: Option<Drawn>,
    /// Long side of the pictures, in pixels.
    side: u32,
    /// Only the audio of the videos: the window shows just FFmpeg and the destination.
    audio: Option<AudioJob>,
    /// What the window was last opened for (`Form::open_on`); `scroll`: it scrolls to its part
    /// when it opens.
    part: Part,
    scroll: bool,
    /// The format and the destination of Convert…, given back after another use of the window
    /// changed them.
    convert: (Option<Format>, Place),
    /// The size (in `sizes`), the measures and the turn of the last Resize > Custom…: quarter
    /// turns, flips.
    resize: (usize, [Size; 9], (u8, bool, bool)),
}

/// What the window is opened for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    /// Convert… (and Export drawing): on the format.
    Convert,
    /// Resize > Custom…: on the size.
    Resize,
    CopyMeta,
    /// Copy without sound, Save the sound as a file.
    Audio,
}

/// The index in `Form::sizes` of Long side, the first size of Resize > Custom….
const LONG: usize = 3;

impl Form {
    /// The folder chooser is open, with no name typed over it (`App::asking_keys`).
    pub fn picking(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.naming().is_none())
    }

    fn new(sub_name: String) -> Form {
        Form {
            format: Some(Format::Jpeg),
            options: Options::default(),
            one_pdf: false,
            pdf_name: String::new(),
            several: false,
            sizes: Size::KINDS,
            size: 0,
            filter: Filter::Lanczos3,
            enlarge: false,
            flip_h: false,
            flip_v: false,
            quarter: 0,
            turn_open: false,
            place: Place::Sub,
            sub_name,
            other: String::new(),
            browse: false,
            picker: None,
            images: true,
            jpegs: false,
            videos: false,
            video: VideoForm { container: 0, codec: Codec::H264, encoder: None, quality: Quality::Medium, audio: true, meta: true, copy_into: Vec::new(), copy_own: 0 },
            audios: false,
            sound: SoundForm { format: 0, quality: Quality::Medium, ready: false },
            drawing: false,
            kept: None,
            side: 4096,
            audio: None,
            part: Part::Convert,
            scroll: false,
            convert: (Some(Format::Jpeg), Place::Sub),
            resize: (LONG, Size::KINDS, (0, false, false)),
        }
    }

    /// Opened for `to`, after `files`: the choices of the use before kept (Convert…'s format and
    /// destination, the size, measures and turn of Custom…), those of `to` set. Custom… on its
    /// last size, measures and turn, the others always on the size of the original (Unchanged),
    /// not turned nor flipped (#119). A size for pictures only is off with videos: only here,
    /// after the choices of Custom… are kept, so that a video never changes them.
    /// Convert… in its own format; Custom… and Copy with the metadata in the format of the
    /// originals; Custom… and the sound of the videos next to the originals.
    fn open_on(&mut self, to: Part) {
        match self.part {
            Part::Convert => self.convert = (self.format, self.place),
            Part::Resize => self.resize = (self.size, self.sizes, (self.quarter, self.flip_h, self.flip_v)),
            Part::CopyMeta | Part::Audio => {}
        }
        (self.part, self.scroll, self.turn_open) = (to, true, false);
        (self.format, self.place) = self.convert;
        if to == Part::Resize {
            (self.size, self.sizes, (self.quarter, self.flip_h, self.flip_v)) = self.resize;
        } else {
            (self.size, (self.quarter, self.flip_h, self.flip_v)) = (0, (0, false, false));
        }
        if self.videos && !self.sizes[self.size].for_videos() {
            self.size = 0;
        }
        match to {
            Part::Convert => {}
            Part::Resize => (self.format, self.place) = (None, Place::Next),
            Part::CopyMeta => self.format = None,
            Part::Audio => self.place = Place::Next,
        }
    }

    /// Copy with the metadata: the videos copied on the originals' container (a .webm as WebM),
    /// MKV for different ones (`video_copy`).
    fn open_copy(&mut self) {
        self.open_on(Part::CopyMeta);
        (self.video.codec, self.video.container) = (Codec::Copy, self.video.copy_own);
    }

    /// What the files chosen are (`paths`; CAD drawings exported with `drawings`), before
    /// `open_on`.
    fn files(&mut self, paths: &[String], drawings: bool) {
        self.audio = None;
        self.drawing = drawings;
        self.videos = paths.iter().any(|p| crate::decode::is_video(p));
        self.video.files(paths.iter().map(String::as_str).filter(|p| crate::decode::is_video(p)));
        self.audios = !drawings && paths.iter().any(|p| crate::decode::is_audio(p));
        self.images = !drawings && paths.iter().any(|p| !crate::decode::is_played(p));
        self.several = self.images && paths.iter().filter(|p| !crate::decode::is_played(p)).count() > 1;
        self.jpegs = paths.iter().any(|p| Format::of_file(p) == Some(Format::Jpeg));
    }

    /// Cancel pressed: the choices as they were `before` the window opened, as if it had never
    /// been touched; an FFmpeg download started in it goes on (it is not part of the form:
    /// `App::downloads`).
    fn cancelled(self, before: Form) -> Form {
        let mut form = before;
        form.picker = None;
        form
    }

    /// PDF chosen, all the pictures in one or not (tests).
    #[cfg(test)]
    pub(crate) fn as_pdf(&mut self, one: bool) {
        (self.format, self.one_pdf) = (Some(Format::Pdf), one);
    }

    /// The one PDF can be asked for: its box shows.
    fn joins(&self) -> bool {
        self.format == Some(Format::Pdf) && self.several
    }

    /// The format of what the window makes. A drawing exported is no PDF, which would have pixels
    /// and not its lines (Piero, 23/12): PNG, the PDF chosen for Convert… kept.
    fn format(&self) -> Option<Format> {
        if self.drawing { Some(self.format.filter(|f| *f != Format::Pdf).unwrap_or(Format::Png)) } else { self.format }
    }

    fn job(&self) -> Job {
        let size = self.sizes[self.size];
        let v = &self.video;
        let video = v.encoder.filter(|_| self.videos).map(|encoder| Video { container: v.container, encoder, quality: v.quality, audio: v.audio, meta: v.meta });
        let drawing = self.drawing.then_some(self.kept.unwrap_or(Drawn::Side(self.side)));
        let sound = (self.audios && self.sound.ready).then_some(Sound { format: self.sound.format, quality: self.sound.quality });
        let one_pdf = if self.joins() && self.one_pdf { file_name(&self.pdf_name) } else { None };
        Job { format: self.format(), options: self.options, size, filter: self.filter, turn: self.turn(), enlarge: self.enlarge, video, audio: self.audio, sound, base: String::new(), drawing, layers: Default::default(), shown: None, anyway: false, tag: String::new(), tag_turned: String::new(), page: String::new(), one_pdf }
    }

    /// The job with what the names of the copies of Custom… say (`Job::named`): the size of the
    /// pictures resized, as the presets ("photo (600 px).jpg"); for those only turned what was
    /// done, in the language of `i18n` ("photo (rotated).jpg", or "flipped" without a turn).
    /// Nothing for the other uses of the window.
    fn job_named(&self, i18n: &I18n) -> Job {
        let job = self.job();
        if self.part != Part::Resize {
            return job;
        }
        let done = if self.quarter != 0 { "batch-tag-rotated" } else { "batch-tag-flipped" };
        Job { tag: job.size.tag(), tag_turned: format!(" ({})", i18n.t(done)), ..job }
    }

    /// On videos or audio files only, or only the audio of videos: F1 opens the page on
    /// converting videos.
    pub(crate) fn videos_only(&self) -> bool {
        self.audio.is_some() || (self.videos || self.audios) && !self.images
    }

    /// On CAD drawings, exported.
    pub(crate) fn drawings(&self) -> bool {
        self.drawing
    }

    /// The flips first, then the turn.
    fn turn(&self) -> Turn {
        let mut turn = Turn::default();
        for (on, op) in [(self.flip_h, Op::FlipH), (self.flip_v, Op::FlipV)] {
            if on {
                turn = turn.then(op);
            }
        }
        (0..self.quarter).fold(turn, |t, _| t.then(Op::Cw))
    }

    /// The other folder, typed as in the address bar.
    fn other_address(&self) -> String {
        crate::navigation::typed_address(&self.other)
    }

    /// Why Convert cannot start yet (Fluent id), if it cannot; `windows`: the folder open, where a
    /// subfolder goes, is a folder of Windows (`source::windows_folder`); `folds`: it takes a name
    /// with other capitals for the same item (`name_case::Folds`), for the name of the trash.
    fn why_not(&self, (windows, folds): (bool, bool)) -> Option<&'static str> {
        let name = self.sub_name.trim();
        let media = match self.audio {
            // Not known yet (#398): looked for in the background, started by the rows above with
            // a repaint (`batch_video::audio_rows`), the button waits.
            Some(_) => (!crate::ffmpeg::system_looked_up() || crate::ffmpeg::copier().is_none()).then_some("batch-audio-not-ready"),
            None if self.images && self.job().does_nothing() => Some("batch-nothing"),
            None if self.videos && self.job().video.is_none() => Some("batch-video-not-ready"),
            None if self.audios && self.job().sound.is_none() => Some("batch-sound-not-ready"),
            None => None,
        };
        // Joined by `job`: a name for it, that the folder open takes when the PDF goes there.
        let pdf_name = || file_name(&self.pdf_name).is_some_and(|n| source::typed_name_fits(windows && self.place != Place::Other, &n));
        if media.is_some() {
            media
        } else if self.joins() && self.one_pdf && !pdf_name() {
            Some("rename-bad")
        } else if self.place == Place::Sub && (name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\'])) {
            Some("batch-bad-folder")
        } else if self.place == Place::Sub && crate::file_dialogs::name_problem_id(windows, folds, name, false).is_some() {
            // A name only Windows refuses, or the trash's (#435): the sentence above would say it
            // has a "/" or a "\".
            Some("rename-bad")
        } else if self.place == Place::Other && self.other_address().is_empty() {
            Some("batch-no-dest")
        } else {
            None
        }
    }
}

/// The name of the one PDF at first: that of the folder `dir`; of the root of a source, the end of
/// its `place` (a phone, a server) without what a name cannot have; `other` when nothing is left.
fn pdf_name(dir: &str, place: &str, other: &str) -> String {
    let name = source::name(dir);
    if !name.is_empty() {
        return name.to_string();
    }
    let end = place.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = end.chars().filter(|c| !"<>:\"|?*".contains(*c)).collect();
    if name.trim().is_empty() { other.to_string() } else { name.trim().to_string() }
}

/// The open window: the images, their folder, and the work once started.
pub struct Window {
    paths: Vec<String>,
    dir: String,
    progress: Option<Arc<Progress>>,
    /// Where the files go, as shown; the folder to read again at the end, if it is on this source.
    dest: (String, Option<String>),
    /// Files chosen that this window does not work on (not of `kinds`): their number said under
    /// the count, their names in the message at the end.
    left_out: Vec<String>,
    kinds: &'static [Kind],
    /// Resize with a preset, without the window.
    preset: bool,
    /// The choices before the window opened, given back by Cancel (`Form::cancelled`).
    before: Option<Form>,
    /// When the work started: the summary says how long it took.
    started: Option<std::time::Instant>,
    /// The work puts all the pictures in one PDF (`Job::one_pdf`).
    one_pdf: bool,
    /// Convert was pressed, and the other folder, on a share, has not answered yet (`batch_place`).
    opening: Option<crate::convert::folder::Opening>,
}

/// The Fluent ids of the title of the window (and of the message at the end), of its button that
/// starts the work, and of the box that shows how the work is going.
fn titles(audio: Option<AudioJob>, drawing: bool, part: Part) -> (&'static str, &'static str, &'static str) {
    match audio {
        Some(AudioJob::Strip) => ("batch-title-strip", "batch-start-copy", "batch-working-copy"),
        Some(AudioJob::Extract) => ("batch-title-extract", "save-yes", "batch-working"),
        None if drawing => ("drawing-title", "drawing-start", "batch-working"),
        None => match part {
            Part::Resize => ("batch-title-resize", "batch-start-resize", "batch-working-resize"),
            Part::CopyMeta => ("batch-title-copy-meta", "batch-start-copy", "batch-working-copy"),
            Part::Convert | Part::Audio => ("batch-title", "batch-start", "batch-working"),
        },
    }
}

impl Form {
    pub(crate) fn titles(&self) -> (&'static str, &'static str, &'static str) {
        titles(self.audio, self.drawing, self.part)
    }
}

impl Window {
    /// The work has started (the box in the corner), until its summary.
    pub(crate) fn running(&self) -> bool {
        self.progress.is_some()
    }

    /// The work under way: its files and its progress (the ✕ during a conversion, `quit_convert`).
    pub(crate) fn work(&self) -> Option<(&[String], &Arc<Progress>)> {
        self.progress.as_ref().map(|p| (self.paths.as_slice(), p))
    }

    /// The work under way puts all the pictures in one PDF, of which nothing stays if it stops.
    pub(crate) fn one_pdf(&self) -> bool {
        self.one_pdf
    }

    /// The work under way, and it never ends (tests).
    #[cfg(test)]
    pub(crate) fn work_forever(&mut self) {
        self.progress = Some(Arc::default());
    }

    /// The choices are open (keys answer them).
    pub fn asking(&self) -> bool {
        self.progress.is_none()
    }
}

impl App {
    /// Convert…, on the part of the format: the marked images of the grid, or `path`, or the
    /// selected one. Pictures, videos and audio files (#120); CAD drawings are exported
    /// (`open_drawings`), 3D models too.
    pub(crate) fn open_batch(&mut self, path: Option<String>) {
        if !self.open_batch_of(path, CONVERTED) {
            return;
        }
        if let Some(form) = self.batch_form.as_mut() {
            form.open_on(Part::Convert);
        }
    }

    /// "Export drawing": the CAD drawings among the marked files, drawn again, in the format and
    /// to the destination of Convert….
    pub(crate) fn open_drawings(&mut self, path: Option<String>) {
        if self.open_batch_of(path, &[Kind::Drawing])
            && let Some(form) = self.batch_form.as_mut()
        {
            form.open_on(Part::Convert);
        }
    }

    /// On the files of `kinds`. `false`: not opened (one already open, or no file of its kinds).
    fn open_batch_of(&mut self, path: Option<String>, kinds: &'static [Kind]) -> bool {
        if self.batch.is_some() {
            return false;
        }
        let drawings = kinds == [Kind::Drawing];
        // In the viewer the file shown (Export drawing…).
        let (paths, left_out) = split(self.files_chosen(path), kinds);
        if paths.is_empty() {
            return false;
        }
        let pdf_name = pdf_name(&self.dir, &self.place_name(), &self.i18n.t("batch-subfolder-name"));
        let form = self.batch_form.get_or_insert_with(|| Form::new(self.i18n.t("batch-subfolder-name")));
        let before = Some(form.clone());
        form.files(&paths, drawings);
        form.pdf_name = pdf_name;
        if form.other.is_empty() {
            form.other = crate::navigation::shown(&self.base, &self.dir);
        }
        self.batch = Some(Window { paths, dir: self.dir.clone(), progress: None, dest: Default::default(), left_out, kinds, preset: false, before, started: None, one_pdf: false, opening: None });
        true
    }

    /// "Copy with the metadata": the window on the videos chosen, on "Same as the original"
    /// (streams copied, metadata written), the destination left to choose. Never on pictures,
    /// which keep their metadata in their own file: they are left out as the other files.
    pub(crate) fn open_copy_meta(&mut self, path: Option<String>) {
        if !self.open_batch_of(path, META_COPIED) {
            return;
        }
        if let Some(form) = self.batch_form.as_mut() {
            form.open_copy();
        }
    }

    /// "Copy without sound" and "Save the sound as a file": the window on the videos chosen, with only the
    /// destination to choose, next to the originals at first.
    pub(crate) fn open_audio(&mut self, job: AudioJob, path: Option<String>) {
        if !self.open_batch_of(path, PLAYED) || !self.batch_only(&[Kind::Video]) {
            return;
        }
        if let Some(form) = self.batch_form.as_mut() {
            form.open_on(Part::Audio);
            form.audio = Some(job);
            form.images = false;
        }
    }

    /// Resize > Custom…: the window on the pictures chosen, on the part of the size, in their own
    /// format, next to the originals, on the size of the last Custom… (Long side at first).
    pub(crate) fn open_resize(&mut self, path: Option<String>) {
        if !self.open_batch_of(path, PLAYED) || !self.batch_only(&[Kind::Picture]) {
            return;
        }
        if let Some(form) = self.batch_form.as_mut() {
            (form.images, form.videos) = (true, false);
            form.open_on(Part::Resize);
        }
    }

    /// The window just opened kept on the files of `kinds`, the others left out.
    /// `false`: none left, the window closed.
    fn batch_only(&mut self, kinds: &'static [Kind]) -> bool {
        let Some(w) = self.batch.as_mut() else { return false };
        let (paths, out) = split(std::mem::take(&mut w.paths), kinds);
        (w.paths, w.kinds) = (paths, kinds);
        w.left_out.extend(out);
        if w.paths.is_empty() {
            self.batch = None;
        }
        self.batch.is_some()
    }

    /// Resize > a preset: the pictures chosen resized at once, without a window, next to the
    /// originals, in their format with their metadata, the size in their names ("photo (1920 px).jpg").
    pub(crate) fn resize_now(&mut self, ctx: &egui::Context, size: Size, path: Option<String>) {
        let Some(loader) = &self.loader else { return };
        if self.batch.is_some() {
            return;
        }
        let kinds: &'static [Kind] = &[Kind::Picture];
        let (paths, left_out) = split(self.grid_chosen(path), kinds);
        if paths.is_empty() {
            return;
        }
        let dir = self.dir.clone();
        let to = Dest { op: loader.store(), dir: dir.clone(), create: false, home: false };
        let mut w = Window { paths, dir: dir.clone(), progress: None, dest: (self.display(&dir), Some(dir)), left_out, kinds, preset: true, before: None, started: None, one_pdf: false, opening: None };
        let job = Job { format: None, size, tag: size.tag(), ..Job::default() };
        self.start_batch(&mut w, job, to, ctx);
        self.batch = Some(w);
    }

    /// The titles of the work of `w` (`titles`): of its window, or of Resize for a preset.
    pub(crate) fn batch_titles(&self, w: &Window) -> (&'static str, &'static str, &'static str) {
        match &self.batch_form {
            _ if w.preset => titles(None, false, Part::Resize),
            Some(form) => form.titles(),
            None => titles(None, false, Part::Convert),
        }
    }

    pub(crate) fn batch_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.batch.take() else { return };
        let keep = match w.progress.clone() {
            None => self.batch_ask(ctx, &mut w),
            Some(p) => self.batch_progress(ctx, &w, &p),
        };
        if keep {
            self.batch = Some(w);
        }
    }

    /// The choices; Convert starts the work. `false` once cancelled.
    fn batch_ask(&mut self, ctx: &egui::Context, w: &mut Window) -> bool {
        let Some(mut form) = self.batch_form.take() else { return false };
        let repaint = ctx.clone();
        crate::heic_write::start_probe(move || repaint.request_repaint());
        let before = form.format;
        let n = w.paths.len().to_string();
        let title = self.i18n.t(form.titles().0);
        let mut intro = self.i18n.t_args("batch-images", &[("n", &n), ("folder", &md(&crate::navigation::as_text(&self.display(&w.dir))))]);
        if !w.left_out.is_empty() {
            intro = format!("{intro} {}", self.i18n.t_args("batch-left-out-kind", &[("n", &w.left_out.len().to_string())]));
        }
        let id = "batch-ask";
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, id);
        let (places, rt) = (self.pick_places(), self.rt.handle().clone());
        // A name a phone is never given is as one Windows refuses.
        let windows = self.loader.as_ref().map(|l| l.store()).is_some_and(|s| source::windows_folder(cfg!(windows), &s) || crate::mtp::typed_badly(&s, &w.dir, form.sub_name.trim()));
        // The subfolder goes into the images' folder: whether it tells capitals apart (#435).
        self.ask_folds(ctx, &w.dir, false);
        let names = (windows, self.names.folds.of(&self.base, &w.dir));
        let (mut answer, mut picked, mut measuring) = (None, None, false);
        let shown = egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
            ui.set_width(680.0);
            measuring = ui.is_sizing_pass();
            if let Some(p) = &mut form.picker {
                picked = pick_ui(ui, p, &places, &self.i18n, &rt, keys, &mut self.key_answer);
                return;
            }
            crate::theme::title(ui, title);
            ui.add_space(6.0);
            notice_text(ui, &intro);
            answer = form_ui(ui, &mut form, &mut self.downloads.ffmpeg, &self.i18n, names, w.opening.is_some());
        });
        if self.heic_needs_ffmpeg(before, form.format) {
            form.format = before;
        }
        window_log::log_size(ctx, shown.response.rect, measuring);
        if form.picker.is_some() {
            if let Some(choice) = picked {
                form.other = choice.unwrap_or(form.other);
                form.picker = None;
            }
            self.batch_form = Some(form);
            return true;
        }
        if std::mem::take(&mut form.browse) {
            // From the folder written, or the open one.
            let start = Some(form.other_address()).filter(|a| !a.is_empty()).unwrap_or_else(|| self.display(&w.dir));
            form.picker = Some(Picker::open(&start, &rt, ctx));
        }
        let ready = form.why_not(names).is_none();
        // With a control focused Esc reaches the window, not `keys` (#311).
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)).then_some(false);
        let answer = answer.or(keys).or(esc).filter(|&yes| !yes || ready && w.opening.is_none());
        if answer == Some(false) {
            self.batch_form = Some(match w.before.take() {
                Some(before) => form.cancelled(before),
                None => form,
            });
            return false;
        }
        match self.batch_place(ctx, w, &form, answer.is_some(), ready) {
            Some(Ok((to, dest))) => {
                w.dest = dest;
                self.start_batch(w, form.job_named(&self.i18n), to, ctx);
            }
            // The other folder cannot be opened: said in the error bar, the window stays open.
            Some(Err((id, detail))) => self.error = Some(self.i18n.error(id, &detail)),
            None => {}
        }
        self.batch_form = Some(form);
        true
    }

    fn start_batch(&self, w: &mut Window, mut job: Job, to: Dest, ctx: &egui::Context) {
        let Some(loader) = &self.loader else { return };
        job.base = self.base.clone();
        job.page = self.i18n.t("batch-page");
        job.layers = Arc::new(self.cad_layer_choices());
        let p = Arc::new(Progress::default());
        (w.progress, w.one_pdf) = (Some(p.clone()), job.one_pdf.is_some());
        w.started = Some(std::time::Instant::now());
        log!("batch: {} images to {:?}, {job:?}", w.paths.len(), w.dest.0);
        let (op, paths, ctx) = (loader.store(), w.paths.clone(), ctx.clone());
        self.rt.spawn(async move {
            crate::batch::run(&op, paths, to, job, p).await;
            ctx.request_repaint();
        });
    }

    /// How the work is going, in a corner (the program can be used meanwhile); at the end what was
    /// done, in a message. `false` once finished.
    fn batch_progress(&mut self, ctx: &egui::Context, w: &Window, p: &Progress) -> bool {
        if p.finished.load(Ordering::Relaxed) {
            self.batch_done(w, p);
            return false;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        // A file just finished: its folder read again, so its thumbnail (`batch::ready`) shows now.
        let saved = p.saved.lock().unwrap().len();
        if p.listed.swap(saved, Ordering::Relaxed) < saved
            && let Some(dest) = w.dest.1.clone()
        {
            self.relist(dest);
        }
        let (done, total) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed).max(1));
        // A video takes long: its own progress moves the bar between two files.
        let part = p.part.load(Ordering::Relaxed) as f32 / 1000.0;
        let counts = self.i18n.t_args("batch-counts", &[("n", &done.to_string()), ("total", &total.to_string())]);
        let current = p.current.lock().unwrap().clone();
        let stopping = p.cancel.load(Ordering::Relaxed);
        let shown = egui::Window::new(self.i18n.t(self.batch_titles(w).2))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, crate::box_keys::offset(ctx, "convert"))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(counts);
                ui.add(egui::ProgressBar::new(((done as f32 + part) / total as f32).min(1.0)).show_percentage());
                ui.label(egui::RichText::new(current).weak());
                if stopping {
                    ui.label(self.i18n.t("batch-stopping"));
                } else {
                    // Reached with Tab after the folders of the tree (`box_keys`, #311).
                    let cancel = ui.button(self.i18n.t("delete-no"));
                    crate::box_keys::mark(&cancel);
                    if cancel.clicked() {
                        log!("batch: Cancel pressed, {done} of {total} done");
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                }
            });
        if let Some(r) = shown {
            crate::box_keys::drawn(ctx, "convert", r.response.rect.height());
        }
        true
    }

    /// What was saved and where, what was left out and why, how long it took (`batch_summary`);
    /// the folders shown again.
    fn batch_done(&mut self, w: &Window, p: &Progress) {
        // The originals, not the file of each page of a TIFF (#439).
        let pages = p.page_files.load(Ordering::Relaxed);
        // The one PDF apart, with the pictures in it (#22).
        let (one_pdf, in_pdf, pdf_pages) = (p.one_pdf.lock().unwrap().take(), p.in_pdf.load(Ordering::Relaxed), p.pdf_pages.load(Ordering::Relaxed));
        let saved = p.saved.lock().unwrap().len() - pages + p.paged.load(Ordering::Relaxed) - usize::from(matches!(one_pdf, Some(Ok(_))));
        // The files of another kind first, then those the work left out.
        let other_kind = w.left_out.iter().map(|path| (left_out_id(w.kinds, path), source::name(path).to_string()));
        let failed: Vec<_> = other_kind.chain(std::mem::take(&mut *p.failed.lock().unwrap())).collect();
        let (done, total) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
        let took = w.started.map(|s| s.elapsed()).unwrap_or_default();
        log!("batch: {saved} saved, {pages} files of single pages, {} left out, {done} of {total} done in {took:?}, sizes {:?}", failed.len(), p.sizes());
        for (id, detail) in &failed {
            log!("batch: left out: {id} {detail}");
        }
        if let Some(r) = &one_pdf {
            log!("batch: one PDF of {in_pdf} pictures, {pdf_pages} pages: {r:?}");
        }
        let no_preview = std::mem::take(&mut *p.no_preview.lock().unwrap());
        for name in &no_preview {
            log!("batch: saved without the camera's preview: {name}");
        }
        let left_out_meta = std::mem::take(&mut *p.left_out_meta.lock().unwrap());
        for (id, detail) in &left_out_meta {
            log!("batch: saved, not whole: {id} {detail}");
        }
        let no_audio_tracks = std::mem::take(&mut *p.no_audio_tracks.lock().unwrap());
        for name in &no_audio_tracks {
            log!("batch: saved without the audio tracks FFmpeg cannot read: {name}");
        }
        let no_subtitles = std::mem::take(&mut *p.no_subtitles.lock().unwrap());
        for name in &no_subtitles {
            log!("batch: saved without the subtitles its container cannot hold: {name}");
        }
        let no_subtitles_not_mkv = std::mem::take(&mut *p.no_subtitles_not_mkv.lock().unwrap());
        for name in &no_subtitles_not_mkv {
            log!("batch: saved without the subtitles that not even MKV can hold: {name}");
        }
        let no_data_tracks = std::mem::take(&mut *p.no_data_tracks.lock().unwrap());
        let data_not_written = std::mem::take(&mut *p.data_not_written.lock().unwrap());
        for name in no_data_tracks.iter().chain(&data_not_written) {
            log!("batch: saved without the camera's data tracks: {name}");
        }
        let frames_only = std::mem::take(&mut *p.frames_only.lock().unwrap());
        for name in &frames_only {
            log!("batch: drawing saved with some pictures as their frame only: {name}");
        }
        let pages_left_out = std::mem::take(&mut *p.pages_left_out.lock().unwrap());
        for (id, detail) in &pages_left_out {
            log!("batch: page left out: {id} {detail}");
        }
        // Closing after "Close EyeCanSee" (`quit_convert`): no summary, as after a copy.
        if self.ending.quitting.is_some() {
            return;
        }
        let called = self.folder_called(&w.dest.0);
        let outcome = Outcome { saved, done, total, failed: &failed, no_preview: &no_preview, no_audio_tracks: &no_audio_tracks, no_subtitles: &no_subtitles, no_subtitles_not_mkv: &no_subtitles_not_mkv, no_data_tracks: &no_data_tracks, data_not_written: &data_not_written, left_out_meta: &left_out_meta, frames_only: &frames_only, pages, pages_left_out: &pages_left_out, one_pdf: one_pdf.as_ref(), in_pdf, pdf_pages, preset: w.preset, folder: [&called, &crate::navigation::as_text(&w.dest.0)], took, sizes: p.sizes() };
        let mut s = summary(&self.i18n, self.batch_titles(w).0, &outcome, w.dest.0.clone());
        // Saved in the folder on screen: Open the folder would open it again.
        if w.dest.1.as_ref() == Some(&self.dir) {
            s.open = None;
        }
        // With another job's report up, a part of it (#328).
        let part = crate::jobs_report::Part::of_summary(&s);
        self.job_ended(part, s.open.clone(), crate::jobs_report::Waiting::Summary(s));
        self.relist(w.dir.clone());
        // Not a subfolder gone again with nothing saved in it (`batch::run`), unless on screen.
        let any = !p.saved.lock().unwrap().is_empty();
        if let Some(dest) = w.dest.1.clone().filter(|d| *d != w.dir && (any || self.listings.contains_key(d))) {
            self.relist(dest);
        }
    }
}


/// A Convert under way on `paths` (the box in the corner), for the tests of other modules.
#[cfg(test)]
pub(crate) fn running(dir: &str, paths: Vec<String>) -> (Window, Arc<Progress>) {
    let p = Arc::new(Progress::default());
    p.total.store(paths.len(), Ordering::Relaxed);
    let w = Window { paths, dir: dir.to_string(), progress: Some(p.clone()), dest: Default::default(), left_out: Vec::new(), kinds: &[], preset: false, before: None, started: Some(std::time::Instant::now()), one_pdf: false, opening: None };
    (w, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Piero 11/12 (#435): the subfolder typed may not be `.EyeCanSee-trash`, the name of
    /// EyeCanSee's trash folder: the files converted went into the folder's trash, and emptying it
    /// lost them. Not a valid name, Convert off and Enter does nothing; with other capitals where
    /// the folder takes them for the same name, not where it tells them apart.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_trash_name_is_not_a_subfolder() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::trash::TRASH_DIR;
        if own_folder("batch_page::tests::the_trash_name_is_not_a_subfolder") {
            return;
        }
        let dir = folder("batch-trash-name", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        let (base, here, a) = (h.app.base.clone(), h.app.dir.clone(), h.app.files()[0].path.clone());
        // The answer of the place given before the window asks it.
        h.app.names.folds.set(&base, &here, true);
        h.app.open_batch(Some(a));
        h.frame(Vec::new());
        let bad = h.app.i18n.t("rename-bad");
        let said = |h: &mut Harness, name: &str| {
            h.app.batch_form.as_mut().unwrap().sub_name = name.into();
            h.frame(Vec::new());
            h.visible(&bad)
        };
        for name in [TRASH_DIR, ".eyecansee-trash", ".EYECANSEE-TRASH"] {
            assert!(said(&mut h, name), "{name:?}, capitals for one name");
        }
        h.app.names.folds.set(&base, &here, false);
        assert!(said(&mut h, TRASH_DIR), "the very name, capitals told apart");
        assert!(!said(&mut h, ".eyecansee-trash"), "other capitals, told apart");
        assert!(!said(&mut h, "converted"), "a name that goes");
        said(&mut h, TRASH_DIR);
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.batch.as_ref().is_some_and(|w| w.progress.is_none()) && h.app.batch_form.is_some(), "Enter started Convert");
        assert!(!dir.join(TRASH_DIR).exists(), "the trash folder made");
    }

    /// Q9 (audit 27/11, DS6): the subfolder typed, in a folder of Windows, is also a name Windows
    /// can write, refused with the sentence of a name that is not valid; elsewhere as before.
    #[test]
    fn subfolder_names_in_a_folder_of_windows() {
        let mut f = Form::new("converted".into());
        for bad in ["a:b", "NUL", "name.", "x|y"] {
            f.sub_name = bad.into();
            assert_eq!(f.why_not((true, true)), Some("rename-bad"), "{bad:?}");
            assert_eq!(f.why_not((false, true)), None, "{bad:?}");
        }
        f.sub_name = "a/b".into();
        assert_eq!(f.why_not((true, true)), Some("batch-bad-folder"));
        f.sub_name = "Beach 12.30".into();
        assert_eq!(f.why_not((true, true)), None);
        // #435: the trash's name, with other capitals only where they count for one name.
        for windows in [true, false] {
            f.sub_name = crate::trash::TRASH_DIR.into();
            assert_eq!((f.why_not((windows, true)), f.why_not((windows, false))), (Some("rename-bad"), Some("rename-bad")));
            f.sub_name = ".eyecansee-trash".into();
            assert_eq!((f.why_not((windows, true)), f.why_not((windows, false))), (Some("rename-bad"), None));
        }
        // Only the subfolder is a name typed here.
        (f.sub_name, f.place) = ("a:b".into(), Place::Next);
        assert_eq!(f.why_not((true, true)), None);
    }

    /// The one PDF (#22): only as PDF and with more than one picture, not ticked at first, its name
    /// refused when it is not one.
    #[test]
    fn one_pdf_of_the_pictures() {
        let of = |f: &Form| f.job().one_pdf;
        let mut f = Form::new("converted".into());
        f.files(&["p/a.jpg".into(), "p/b.tif".into(), "p/c.mp4".into()], false);
        f.pdf_name = "Flowers 12.30".into();
        f.format = Some(Format::Pdf);
        assert!(f.joins() && !f.one_pdf && of(&f).is_none());
        f.one_pdf = true;
        assert_eq!(of(&f).as_deref(), Some("Flowers 12.30.pdf"));
        f.format = Some(Format::Png);
        assert!(!f.joins() && of(&f).is_none(), "in another format");
        f.format = Some(Format::Pdf);
        f.files(&["p/a.jpg".into(), "p/c.mp4".into(), "p/d.mp3".into()], false);
        assert!(!f.joins() && of(&f).is_none(), "one picture alone");
        f.files(&["p/a.jpg".into(), "p/b.tif".into()], false);
        for (name, refused) in [("", [true; 3]), (" .pdf", [true; 3]), ("a/b", [true; 3]), ("a\\b", [true; 3]), ("12:30", [false, true, false]), ("Flowers", [false; 3])] {
            f.pdf_name = name.into();
            for ((windows, place), refused) in [(false, Place::Next), (true, Place::Next), (true, Place::Other)].into_iter().zip(refused) {
                (f.place, f.other) = (place, "/tmp".into());
                assert_eq!(f.why_not((windows, true)), refused.then_some("rename-bad"), "{name:?}, windows {windows}, {place:?}");
            }
        }
        // Not ticked, its name does not matter.
        (f.one_pdf, f.pdf_name) = (false, String::new());
        assert_eq!(f.why_not((true, true)), None);
    }

    /// Export drawing after a Convert… to PDF: PNG (Piero, 23/12), and Convert… keeps its PDF.
    #[test]
    fn a_drawing_is_not_exported_as_pdf() {
        let mut f = Form::new("converted".into());
        f.files(&["p/a.jpg".into(), "p/b.jpg".into()], false);
        f.open_on(Part::Convert);
        (f.format, f.one_pdf, f.pdf_name) = (Some(Format::Pdf), true, "Flowers".into());
        f.files(&["p/a.dxf".into(), "p/b.dwg".into()], true);
        f.open_on(Part::Convert);
        let job = f.job();
        assert_eq!((job.format, job.one_pdf), (Some(Format::Png), None));
        f.files(&["p/a.jpg".into(), "p/b.jpg".into()], false);
        f.open_on(Part::Convert);
        assert_eq!((f.job().format, f.job().one_pdf.as_deref()), (Some(Format::Pdf), Some("Flowers.pdf")));
    }

    /// The name of the PDF at first: the folder's, or what a root can give.
    #[test]
    fn the_pdf_is_named_as_its_folder() {
        let cases = [
            ("home/someone/Flowers/", "/home/someone/Flowers/", "Flowers"),
            ("DCIM/Sea 12:30/", "Phone", "Sea 12:30"),
            ("", "Made-up phone", "Made-up phone"),
            ("", "sftp://made-up.example/", "made-up.example"),
            ("", "D:\\", "D"),
            ("", "/", "converted"),
        ];
        for (dir, place, name) in cases {
            assert_eq!(pdf_name(dir, place, "converted"), name, "{dir:?} {place:?}");
        }
    }

    /// The window itself: the box with two pictures and PDF, not ticked, then the name of the folder
    /// in its field; with one picture no box. Convert writes the PDF there, and the summary says it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn one_pdf_from_the_window() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("batch_page::tests::one_pdf_from_the_window") {
            return;
        }
        let dir = folder("Flowers", &["a.png", "b.png"]);
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        let paths: Vec<_> = h.app.files().iter().map(|f| f.path.clone()).collect();
        let all = h.app.i18n.t("batch-one-pdf");
        h.app.open_batch(Some(paths[0].clone()));
        h.app.batch_form.as_mut().unwrap().format = Some(Format::Pdf);
        h.frame(Vec::new());
        assert!(!h.visible(&all), "the box with one picture");
        h.key(egui::Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.batch.is_none());
        h.app.select_all();
        h.app.open_batch(None);
        h.app.batch_form.as_mut().unwrap().format = Some(Format::Pdf);
        h.frame(Vec::new());
        let form = h.app.batch_form.as_mut().unwrap();
        assert!(!form.one_pdf && form.pdf_name == "Flowers", "{:?}", form.pdf_name);
        form.one_pdf = true;
        form.place = Place::Next;
        assert!(h.visible(&all));
        h.frame(Vec::new());
        assert!(h.visible(&h.app.i18n.t("batch-one-pdf-name")) && h.visible("Flowers"));
        h.key(egui::Key::Enter);
        h.until(|a| a.batch.is_none(), "the end of the work");
        assert!(dir.join("Flowers.pdf").is_file());
        let s = h.app.batch_summary.as_ref().unwrap();
        assert!(s.copy.starts_with("2 ") && s.copy.contains("Flowers.pdf") && s.groups.is_empty(), "{}", s.copy);
    }

    /// The other folder is read as in the address bar, as its hint says: `~`, quotes around it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_other_folder_typed_as_in_the_bar() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        let home = std::env::temp_dir().join(format!("ecs-batch-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Made up")).unwrap();
        if own_folder_with("batch_page::tests::the_other_folder_typed_as_in_the_bar", &[("HOME", home.as_os_str())]) {
            let _ = std::fs::remove_dir_all(&home);
            return;
        }
        let there = std::env::home_dir().unwrap().join("Made up");
        let mut h = Harness::new(&folder("batch-home", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        h.app.open_batch(Some(a));
        for typed in ["~/Made up", r#" "~/Made up/" "#] {
            let f = h.app.batch_form.as_mut().unwrap();
            (f.place, f.other) = (Place::Other, typed.into());
            let f = f.clone();
            let (_, (shown, _)) = h.app.batch_dest(&f, &h.app.dir, found(&f)).unwrap_or_else(|e| panic!("{typed}: {e:?}"));
            assert_eq!(std::path::Path::new(&shown), there, "{typed}");
            // Browse… opens there.
            h.app.batch_form.as_mut().unwrap().browse = true;
            h.frame(Vec::new());
            let picker = h.app.batch_form.as_mut().unwrap().picker.take().expect("the chooser");
            assert_eq!(std::path::Path::new(&picker.address()), there, "{typed}");
        }
        let f = h.app.batch_form.as_mut().unwrap();
        f.other = r#""""#.into();
        assert_eq!(f.why_not((false, true)), Some("batch-no-dest"));
    }

    fn found(f: &Form) -> Option<crate::convert::folder::Found> {
        let address = f.other_address();
        let opened = crate::stick::opened(&address);
        Some((address, opened))
    }

    /// The other folder on a stick pulled out before Convert: said of the disk, not as an address to
    /// check; a folder that is not there, its disk there, as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_other_folder_on_a_stick_pulled_out() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("batch_page::tests::the_other_folder_on_a_stick_pulled_out") {
            return;
        }
        let dir = folder("batch-stick-out", &["a.png"]);
        std::fs::create_dir_all(dir.join("stick/out")).unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        h.app.open_batch(Some(a));
        let mut f = h.app.batch_form.clone().unwrap();
        let mut said = |to: &str| {
            (f.place, f.other) = (Place::Other, dir.join(to).to_string_lossy().into_owned());
            h.app.batch_dest(&f, &h.app.dir, found(&f)).err()
        };
        assert_eq!(said("stick/out"), None);
        crate::stick::pretend::pull(&dir.join("stick"));
        assert_eq!(said("stick/out"), Some(("error-detail", crate::stick::GONE.to_string())));
        assert_eq!(said("gone").map(|e| e.0), Some(source::ADDRESS_MISSING));
    }

    /// The other folder on a share that does not answer: the window goes on, Convert starts once the
    /// folder has answered, and Cancel meanwhile starts nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_other_folder_that_does_not_answer() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("batch_page::tests::the_other_folder_that_does_not_answer") {
            return;
        }
        let there = folder("batch-share-there", &[]);
        let mut h = Harness::new(&folder("batch-share", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        let made = || std::fs::read_dir(&there).unwrap().count();
        for cancel in [true, false] {
            h.app.open_batch(Some(a.clone()));
            let f = h.app.batch_form.as_mut().unwrap();
            (f.format, f.place, f.other) = (Some(Format::Jpeg), Place::Other, there.to_string_lossy().into_owned());
            h.frame(Vec::new());
            let held = crate::opening::hold_openings();
            h.blur();
            h.key(egui::Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.batch.as_ref().is_some_and(|w| w.progress.is_none()), "the window waited for the share");
            assert_eq!(h.app.error, None);
            if cancel {
                h.key(egui::Key::Escape);
                h.frame(Vec::new());
                assert!(h.app.batch.is_none(), "not cancelled");
            }
            drop(held);
            if cancel {
                for _ in 0..3 {
                    h.frame(Vec::new());
                }
                assert!(h.app.batch.is_none() && made() == 0, "Convert started after Cancel");
            } else {
                h.until(|_| made() == 1, "the picture converted there");
                h.until(|app| app.batch.is_none(), "the work ended");
            }
        }
    }

    #[test]
    fn form_checks() {
        let mut f = Form::new("converted".into());
        assert_eq!(f.why_not((false, true)), None);
        f.format = None;
        assert_eq!(f.why_not((false, true)), Some("batch-nothing"));
        f.size = 1;
        assert_eq!(f.why_not((false, true)), None);
        assert_eq!(f.job().size, Size::Percent(50));
        f.size = 7;
        assert_eq!(f.job().size, Size::Crop(1920, 1080));
        for bad in ["", "  ", "a/b", "..", "a\\b"] {
            f.sub_name = bad.into();
            assert_eq!(f.why_not((false, true)), Some("batch-bad-folder"), "{bad:?}");
        }
        f.place = Place::Next;
        assert_eq!(f.why_not((false, true)), None);
        f.place = Place::Other;
        assert_eq!(f.why_not((false, true)), Some("batch-no-dest"));
        f.other = "/tmp".into();
        assert_eq!(f.why_not((false, true)), None);
        // Only turned: something to do. Flips first, then the turn.
        f.size = 0;
        f.quarter = 1;
        f.flip_h = true;
        assert_eq!(f.why_not((false, true)), None);
        assert_eq!(f.job().turn, Turn::default().then(Op::FlipH).then(Op::Cw));
    }

    /// Copied as it is, on the originals' container: a .webm as WebM (it failed in MP4), MKV for
    /// different ones; the copy chosen in Convert… from a container that cannot hold them moves
    /// there.
    #[test]
    fn copy_on_the_originals_container() {
        let named = |c: &str| crate::ffmpeg::CONTAINERS.iter().position(|x| x.name == c).unwrap();
        let mut f = Form::new("x".into());
        f.files(&["/v/Bees on flowers.webm".into(), "/v/a.jpg".into()], false);
        f.open_copy();
        assert_eq!((f.video.codec, f.video.container), (Codec::Copy, named("WebM")));
        f.files(&["/v/a.mp4".into()], false);
        f.open_copy();
        assert_eq!(f.video.container, named("MP4"));
        f.files(&["/v/a.mp4".into(), "/v/b.webm".into()], false);
        f.open_copy();
        assert_eq!((f.video.container, &f.video.copy_into), (named("MKV"), &vec![named("MKV")]));
        f.files(&["/v/b.webm".into()], false);
        f.open_on(Part::Convert);
        (f.video.codec, f.video.container) = (Codec::Copy, named("MP4"));
        f.video.copy_container();
        assert_eq!(f.video.container, named("WebM"));
        f.video.container = named("MKV");
        f.video.copy_container();
        assert_eq!(f.video.container, named("MKV"));
        // Converted: any container.
        (f.video.codec, f.video.container) = (Codec::H264, named("MP4"));
        f.video.copy_container();
        assert_eq!(f.video.container, named("MP4"));
    }

    /// Each window is called as the menu entry that opens it, in every language: "Convert", not
    /// "Convert and resize"; Resize > Custom… opens "Resize".
    #[test]
    fn titles_follow_the_menu() {
        let pairs = [
            ("batch-title", "menu-batch"),
            ("batch-title-resize", "menu-resize"),
            ("batch-title-copy-meta", "menu-copy-meta"),
            ("batch-title-strip", "menu-strip-audio"),
            ("batch-title-extract", "menu-extract-audio"),
            ("drawing-title", "menu-export-drawings"),
        ];
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for (title, menu) in pairs {
                assert_eq!(i18n.t(title), i18n.t(menu).trim_end_matches('…'), "{lang}: {title}");
            }
        }
    }

    /// Audio files chosen (#120): their part of the window, ready once FFmpeg is; alone, F1
    /// opens the page on videos and there is no picture to turn or resize.
    #[test]
    fn audio_files_converted() {
        let mut f = Form::new("converted".into());
        f.files(&["/a/song.flac".into(), "/a/p.jpg".into()], false);
        assert!(f.audios && f.images && !f.videos);
        f.open_on(Part::Convert);
        assert_eq!((f.job().sound, f.why_not((false, true))), (None, Some("batch-sound-not-ready")));
        f.sound.ready = true;
        assert_eq!((f.job().sound, f.why_not((false, true))), (Some(Sound { format: 0, quality: Quality::Medium }), None));
        f.files(&["/a/song.flac".into()], false);
        assert!(!f.images && !f.videos && f.videos_only());
        // Exported drawings are never audio files.
        f.files(&["/a/song.flac".into(), "/a/d.dxf".into()], true);
        assert!(!f.audios);
    }

    /// In English always "audio", never "sound": the strings and the guide.
    #[test]
    fn english_says_audio() {
        // The text only: the ids may say "sound" (`batch-sound`).
        let shown = |l: &str| l.split_once(" = ").map_or(l, |(_, text)| text).to_lowercase();
        let sound = |text: &str| text.lines().filter(|l| !l.starts_with('#')).any(|l| shown(l).split(|c: char| !c.is_alphabetic()).any(|w| w == "sound"));
        assert!(!sound(include_str!("../locales/en.ftl")));
        for (lang, id, text) in crate::help::PAGES {
            assert!(*lang != "en" || !sound(text), "docs/help/en/{id}.md");
        }
    }

    /// One window for Convert…, Resize > Custom…, Copy with the metadata and the sound of the
    /// videos (#119): each opens with its own choices, and gives Convert…'s back.
    #[test]
    fn each_use_its_choices() {
        let mut f = Form::new("converted".into());
        assert!(matches!(f.sizes[LONG], Size::Long(_)));
        f.open_on(Part::Convert);
        (f.format, f.place) = (Some(Format::Png), Place::Sub);
        // Custom…: in the format of the originals, next to them, Long side at first.
        f.open_on(Part::Resize);
        assert_eq!((f.format, f.place == Place::Next, f.job().size), (None, true, Size::Long(1920)));
        assert_eq!(f.titles(), ("batch-title-resize", "batch-start-resize", "batch-working-resize"));
        f.size = 4;
        f.sizes[4] = Size::Short(600);
        // Convert…: its format and destination back, always on the size of the original.
        f.open_on(Part::Convert);
        assert_eq!((f.format, f.place == Place::Sub, f.job().size), (Some(Format::Png), true, Size::Same));
        assert_eq!(f.titles(), ("batch-title", "batch-start", "batch-working"));
        // Custom… again: the size of the last one.
        f.open_on(Part::Resize);
        assert_eq!((f.job().size, f.place == Place::Next), (Size::Short(600), true));
        // Copy with the metadata: the streams as they are, on videos only (`open_copy_meta`).
        f.open_on(Part::CopyMeta);
        assert!(f.job().does_nothing());
        assert_eq!(f.titles(), ("batch-title-copy-meta", "batch-start-copy", "batch-working-copy"));
        f.files(&["/a/clip.mp4".into()], false);
        assert!(!f.images && f.videos_only() && f.place == Place::Sub);
        f.files(&["/a/Sunset.jpg".into()], false);
        f.open_on(Part::Convert);
        assert_eq!((f.format, f.job().size, f.why_not((false, true))), (Some(Format::Png), Size::Same, None));
        f.format = None;
        assert_eq!(f.why_not((false, true)), Some("batch-nothing"));
        f.format = Some(Format::Webp);
        // The sound of the videos: next to them; Convert… still in its own place after.
        f.open_on(Part::Audio);
        f.audio = Some(AudioJob::Strip);
        assert_eq!((f.place == Place::Next, f.titles()), (true, ("batch-title-strip", "batch-start-copy", "batch-working-copy")));
        // Its buttons say what they do (#119): Copy, Save.
        f.audio = Some(AudioJob::Extract);
        assert_eq!(f.titles(), ("batch-title-extract", "save-yes", "batch-working"));
        f.audio = None;
        f.open_on(Part::Convert);
        assert_eq!((f.format, f.place == Place::Sub), (Some(Format::Webp), true));
        // Export drawing, and the presets of Resize (no window).
        f.drawing = true;
        assert_eq!(f.titles(), ("drawing-title", "drawing-start", "batch-working"));
        assert_eq!(titles(None, false, Part::Resize), ("batch-title-resize", "batch-start-resize", "batch-working-resize"));
    }

    /// Resize > Custom… names its copies as the presets do, one name for each kind of size
    /// (#119), or with Unchanged what was done; a name taken gets " (2)" after it; the other uses
    /// of the window add nothing.
    #[test]
    fn custom_names_its_copies() {
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        let mut f = Form::new("converted".into());
        f.open_on(Part::Resize);
        let kinds = [
            (Size::Long(1920), "Sunset (1920 px).jpg"),
            (Size::Short(600), "Sunset (600 px).jpg"),
            (Size::Width(800), "Sunset (800 px).jpg"),
            (Size::Height(600), "Sunset (600 px).jpg"),
            (Size::Fit(800, 600), "Sunset (800x600).jpg"),
            (Size::Percent(50), "Sunset (50%).jpg"),
            (Size::Crop(800, 600), "Sunset (800x600).jpg"),
            (Size::Stretch(800, 600), "Sunset (800x600).jpg"),
            (Size::Same, "Sunset.jpg"),
        ];
        // As a picture larger than the size asked is named (`batch::convert`); with Unchanged it is
        // only turned.
        let named = |f: &Form, i18n: &I18n, name: &str| f.job_named(i18n).named(name.to_string(), f.sizes[f.size] != Size::Same);
        for (size, name) in kinds {
            let i = Size::KINDS.iter().position(|k| k.same_kind(size)).unwrap();
            (f.size, f.sizes[i]) = (i, size);
            assert_eq!(named(&f, &en, "Sunset.jpg"), name, "{size:?}");
            // In the format chosen: the extension changes, the size stays in the name.
            f.format = Some(Format::Png);
            assert_eq!(named(&f, &en, &crate::batch::with_ext("Sunset.jpg", Format::Png)), name.replace(".jpg", ".png"));
            f.format = None;
            // Turned with a size: only the size.
            f.quarter = 1;
            if size != Size::Same {
                assert_eq!(named(&f, &it, "Sunset.jpg"), name, "{size:?}");
            }
            f.quarter = 0;
        }
        // Unchanged: what was done, in the language of the interface; a turn says it before a flip.
        f.size = 0;
        f.quarter = 1;
        assert_eq!((named(&f, &en, "Sunset.jpg"), named(&f, &it, "Sunset.jpg")), ("Sunset (rotated).jpg".into(), "Sunset (ruotata).jpg".into()));
        f.flip_v = true;
        assert_eq!(named(&f, &it, "Sunset.jpg"), "Sunset (ruotata).jpg");
        f.quarter = 0;
        assert_eq!((named(&f, &en, "Sunset.jpg"), named(&f, &it, "Sunset.jpg")), ("Sunset (flipped).jpg".into(), "Sunset (riflessa).jpg".into()));
        (f.flip_v, f.flip_h) = (false, true);
        assert_eq!(named(&f, &it, "Sunset.jpg"), "Sunset (riflessa).jpg");
        // The rule of the names taken, as for the presets.
        let taken: std::collections::HashSet<String> = ["Sunset (riflessa).jpg".to_string(), "Sunset (600 px).jpg".to_string()].into();
        assert_eq!(source::free_name(&taken, &named(&f, &it, "Sunset.jpg")), "Sunset (riflessa) (2).jpg");
        (f.size, f.sizes[4]) = (4, Size::Short(600));
        assert_eq!(source::free_name(&taken, &named(&f, &it, "Sunset.jpg")), "Sunset (600 px) (2).jpg");
        // Convert… and Copy with the metadata: nothing in the names, even resized or turned.
        for part in [Part::Convert, Part::CopyMeta] {
            f.open_on(part);
            (f.size, f.quarter) = (4, 1);
            let job = f.job_named(&en);
            assert_eq!((job.tag.as_str(), job.tag_turned.as_str()), ("", ""), "{part:?}");
        }
    }

    /// What a window shows and does, to compare two forms.
    fn seen(f: &Form) -> String {
        format!("{:?}", (f.job(), f.place, &f.sub_name, &f.other, f.sizes, f.size, f.enlarge, f.part, f.convert, f.resize, f.video.codec, f.video.container))
    }

    /// Convert… and Copy with the metadata never start turned or flipped, whatever the last
    /// Custom… did (#119, seen on Windows 11: photos copied mirrored); Custom… keeps its own.
    #[test]
    fn convert_and_copy_start_not_turned() {
        let mut f = Form::new("converted".into());
        f.open_on(Part::Resize);
        (f.quarter, f.flip_h, f.size) = (1, true, 4);
        for part in [Part::Convert, Part::CopyMeta, Part::Audio] {
            f.open_on(part);
            assert_eq!((f.quarter, f.flip_h, f.flip_v, f.job().size), (0, false, false, Size::Same), "{part:?}");
            assert!(f.job().turn.is_none(), "{part:?}");
        }
        f.open_on(Part::CopyMeta);
        assert!(f.job().does_nothing());
        f.open_on(Part::Resize);
        assert_eq!((f.quarter, f.flip_h, f.size), (1, true, 4));
    }

    /// Custom… opens again on its own size, with its measure, and its turn after Copy with the
    /// metadata of a video and a Convert… that changed the measures (#119, seen on Linux:
    /// Unchanged with the turn kept). Convert… and Copy with the metadata still start unturned.
    #[test]
    fn custom_keeps_its_size_after_a_video() {
        let mut f = Form::new("converted".into());
        let (photo, clip) = (vec!["a.jpg".to_string()], vec!["clip.mp4".to_string()]);
        // As `open_resize`: the pictures only.
        let resize = |f: &mut Form| {
            f.files(&photo, false);
            (f.images, f.videos) = (true, false);
            f.open_on(Part::Resize);
        };
        resize(&mut f);
        (f.size, f.sizes[LONG], f.quarter) = (LONG, Size::Long(1920), 1);
        f.files(&clip, false);
        f.open_on(Part::CopyMeta);
        assert_eq!((f.job().size, f.quarter), (Size::Same, 0));
        resize(&mut f);
        assert_eq!((f.job().size, f.quarter), (Size::Long(1920), 1));
        // Convert… of a picture and a video, on Long side changed to 800.
        f.files(&[photo[0].clone(), clip[0].clone()], false);
        f.open_on(Part::Convert);
        assert_eq!((f.job().size, f.quarter), (Size::Same, 0));
        (f.size, f.sizes[LONG]) = (LONG, Size::Long(800));
        resize(&mut f);
        assert_eq!((f.job().size, f.quarter), (Size::Long(1920), 1));
    }

    /// Cancel forgets what was chosen in the window, whichever use opened it: opened again, it
    /// is as if never touched (#119). What was confirmed stays.
    #[test]
    fn cancel_forgets_the_choices() {
        let mut f = Form::new("converted".into());
        // Confirmed before: Convert… to PNG in the subfolder, a Custom… of 600 px turned.
        f.open_on(Part::Convert);
        f.format = Some(Format::Png);
        f.open_on(Part::Resize);
        (f.size, f.sizes[4], f.quarter) = (4, Size::Short(600), 1);
        for part in [Part::Convert, Part::Resize, Part::CopyMeta, Part::Audio] {
            let before = f.clone();
            let mut untouched = f.clone();
            untouched.open_on(part);
            f.open_on(part);
            (f.format, f.place, f.size, f.sizes[2], f.quarter, f.flip_h, f.flip_v, f.enlarge) = (Some(Format::Webp), Place::Other, 2, Size::Fit(10, 10), 3, true, true, true);
            (f.sub_name, f.other, f.video.codec, f.video.container) = ("x".into(), "/tmp".into(), Codec::Vp9, 1);
            f = f.cancelled(before.clone());
            assert_eq!(seen(&f), seen(&before), "{part:?}");
            f.open_on(part);
            assert_eq!(seen(&f), seen(&untouched), "{part:?}");
        }
        // Confirmed (no Cancel): kept for the next time.
        f.open_on(Part::Resize);
        (f.size, f.flip_v) = (1, true);
        f.open_on(Part::Convert);
        f.open_on(Part::Resize);
        assert_eq!((f.size, f.flip_v, f.quarter), (1, true, 1));
    }
}
