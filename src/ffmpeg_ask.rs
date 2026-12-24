//! FFmpeg offered where a turned video is saved and none can be used (issue #169): what is
//! missing, the download with its progress, then the save goes on. Before, the save failed with
//! "it is a video and FFmpeg is missing", and nothing said that EyeCanSee can download it: with
//! "Always the downloaded one" in the Options and FFmpeg not downloaded yet, the turn could not be
//! saved (Piero, 2026-11-18). The same window offers it where a photo is to be saved as HEIC
//! (#388), and HEIC is chosen once FFmpeg writes it, and where the FFmpeg there is too old to write
//! the rotation of an MKV or a WebM (VR2, Piero 2026-12-07).

use eframe::egui;

use crate::App;
use crate::encode::Format;
use crate::engine::Status;
use crate::heic_write::State;
use crate::ask_look::Sign;
use crate::save_dialogs::message_signed;

/// The modal of the window, whose Esc and Enter it takes (`confirm::answer`).
const MODAL: &str = "ffmpeg-ask";

/// The window open: what goes on once FFmpeg is there (the download: `App::downloads`).
pub struct Ask {
    then: Then,
    /// Asked before the system's FFmpeg was known: nothing is drawn until it is, then `then` goes
    /// on or the window opens (#398).
    waits: bool,
    /// There is an FFmpeg, too old to write the rotation of a video turned (`video_turn::program`).
    old: bool,
}

/// What was asked when FFmpeg was found missing.
pub enum Then {
    /// The viewer's Save, with its question.
    Save,
    /// The turn of these files in the grid, with its question.
    Turn(Vec<String>, crate::transform::Op),
    /// HEIC in Save as… or Convert: chosen once FFmpeg writes it.
    Heic,
}

/// HEIC chosen (from `before` to `after`) while no FFmpeg writes it: the choice waits for FFmpeg.
fn heic_waits(before: Option<Format>, after: Option<Format>, state: State) -> bool {
    after == Some(Format::Heic) && before != after && state != State::Ready
}

/// Whether the window opens for videos turned (`turners`: whether each has an FFmpeg that writes
/// its rotation, `video_turn::program`) where `copier` says there is an FFmpeg that copies: `None`
/// when it does not, else whether for an FFmpeg there but too old (VR2).
fn asked(copier: bool, mut turners: impl Iterator<Item = bool>) -> Option<bool> {
    if !copier {
        Some(false)
    } else if turners.all(|t| t) {
        None
    } else {
        Some(true)
    }
}

/// The text of the window and whether the download is offered, by what `ffmpeg::status` says:
/// with "the system's only" in the Options a downloaded FFmpeg would not be used.
fn text_of(status: &Status) -> (&'static str, bool) {
    match status {
        Status::SystemOnly => ("batch-video-system-only", false),
        _ => ("turn-video-need-ffmpeg", true),
    }
}

/// What the window says: `id` with the size of the download, where one is offered, as the
/// Options say it (`human::size`).
fn message(i18n: &crate::i18n::I18n, id: &str, component: Option<crate::component::Component>) -> String {
    let size = component.map_or(String::new(), |c| crate::human::size(i18n, c.size));
    i18n.t_args(id, &[("size", &size)])
}

impl App {
    /// No FFmpeg that can save a turned video: true, and the window that offers it opens. Also true
    /// while the system's FFmpeg is not known yet: `then` waits for it. `then` goes on once FFmpeg is there: left to the user to repeat, nothing seemed to have
    /// happened after the download (Piero, 2026-11-18).
    pub(crate) fn ffmpeg_missing(&mut self, then: Then) -> bool {
        // `copier` would wait here for `ffmpeg -decoders` on the thread of the window: the window
        // looks for the system's FFmpeg in the background first (`ffmpeg_waits`, #398).
        if !crate::ffmpeg::system_looked_up() {
            self.ffmpeg_ask = Some(Ask { then, waits: true, old: false });
            return true;
        }
        let Some(old) = self.ffmpeg_lacks(&then) else { return false };
        self.ffmpeg_open(then, old);
        true
    }

    /// Whether the window opens for `then` (`asked`): no FFmpeg that copies, or one that cannot
    /// write the rotation of a video turned (`old`, VR2: an MKV with FFmpeg 4.4 or 5.1).
    fn ffmpeg_lacks(&self, then: &Then) -> Option<bool> {
        let videos = match then {
            Then::Save => self.viewing.and_then(|i| self.files().get(i)).map(|f| vec![f.path.clone()]).unwrap_or_default(),
            Then::Turn(paths, _) => paths.clone(),
            Then::Heic => Vec::new(),
        };
        let turners = videos.iter().filter(|p| crate::decode::is_video(p)).map(|p| crate::video_turn::program(crate::source::name(p)).is_some());
        asked(crate::ffmpeg::copier().is_some(), turners)
    }

    /// The window opens: no FFmpeg that can save a turned video, or one too old (`old`).
    fn ffmpeg_open(&mut self, then: Then, old: bool) {
        log!("ffmpeg asked for: {:?}, too old {old}", crate::ffmpeg::status());
        // One started from the Convert window and still under way is shown here, not started again.
        crate::downloads::forget_ended(&mut self.downloads.ffmpeg);
        self.ffmpeg_ask = Some(Ask { then, waits: false, old });
    }

    /// Asked before the system's FFmpeg was known (`ffmpeg_missing`): true while it is looked for,
    /// with nothing drawn; Esc drops the wait as Close drops the window. Once it is known, what was
    /// asked goes on if FFmpeg can save it, otherwise the window opens.
    fn ffmpeg_waits(&mut self, ctx: &egui::Context) -> bool {
        if !self.ffmpeg_ask.as_ref().is_some_and(|a| a.waits) {
            return false;
        }
        let repaint = ctx.clone();
        if !crate::ffmpeg::system_known(move || repaint.request_repaint()) {
            if crate::confirm::answer(ctx, &mut self.key_answer, MODAL) == Some(false) {
                self.ffmpeg_closed();
            }
            return true;
        }
        let Some(Ask { then, .. }) = self.ffmpeg_ask.take() else { return true };
        let Some(old) = self.ffmpeg_lacks(&then) else {
            self.ffmpeg_then(ctx, then);
            return true;
        };
        self.ffmpeg_open(then, old);
        false
    }

    /// What was asked goes on, FFmpeg there.
    fn ffmpeg_then(&mut self, ctx: &egui::Context, then: Then) {
        match then {
            Then::Save => self.prepare_save(),
            Then::Turn(paths, op) => self.ask_batch_turn(ctx, paths, op),
            Then::Heic => self.choose_heic(),
        }
    }

    /// Closed without FFmpeg: the turn stays unsaved.
    fn ffmpeg_closed(&mut self) {
        log!("ffmpeg asked for: closed");
        self.ffmpeg_ask = None;
        // The Save asked on the way out of the video is dropped with it, as its No does.
        self.after_save = None;
    }

    /// The turn of the video shown went (`turn_undo`): FFmpeg is not asked for to save it.
    pub(crate) fn ffmpeg_not_for_save(&mut self) {
        self.ffmpeg_ask.take_if(|a| matches!(a.then, Then::Save));
    }

    /// HEIC chosen in Save as… or Convert (from `before` to `after`) and no FFmpeg writes it:
    /// true, the caller keeps `before`, and the window offers FFmpeg (#388).
    pub(crate) fn heic_needs_ffmpeg(&mut self, before: Option<Format>, after: Option<Format>) -> bool {
        if !heic_waits(before, after, crate::heic_write::state()) {
            return false;
        }
        log!("ffmpeg asked for: HEIC, {:?}", crate::heic_write::state());
        crate::downloads::forget_ended(&mut self.downloads.ffmpeg);
        self.ffmpeg_ask = Some(Ask { then: Then::Heic, waits: false, old: false });
        true
    }

    /// FFmpeg downloaded for HEIC: tried in the background; true while it is.
    fn heic_tried(&self, ctx: &egui::Context) -> bool {
        if !matches!(self.ffmpeg_ask, Some(Ask { then: Then::Heic, .. })) {
            return false;
        }
        let repaint = ctx.clone();
        crate::heic_write::start_probe(move || repaint.request_repaint());
        crate::heic_write::state() == State::Checking
    }

    /// HEIC chosen where it was asked for, if FFmpeg now writes it.
    fn choose_heic(&mut self) {
        if crate::heic_write::state() != State::Ready {
            return;
        }
        if let Some(w) = &mut self.convert {
            w.choose(Format::Heic);
        }
        if let Some(f) = &mut self.batch_form {
            f.format = Some(Format::Heic);
        }
    }

    /// The window: Esc and Close leave the turn unsaved. Download and Close are one row of
    /// buttons (#311): it opens on Download when there is one to start, on Close otherwise.
    pub(crate) fn ffmpeg_window(&mut self, ctx: &egui::Context) {
        if self.ffmpeg_ask.is_none() || self.ffmpeg_waits(ctx) {
            return;
        }
        let download = &self.downloads.ffmpeg;
        let heic = matches!(self.ffmpeg_ask, Some(Ask { then: Then::Heic, .. }));
        let old = self.ffmpeg_ask.as_ref().is_some_and(|a| a.old);
        let (id, offered) = if heic {
            ("heic-need-ffmpeg", true)
        } else if old {
            ("turn-video-old-ffmpeg", true)
        } else {
            text_of(&crate::ffmpeg::status())
        };
        let component = crate::component::FFMPEG.filter(|_| offered);
        let i18n = &self.i18n;
        // Esc arrives as `answer` (`raw_input_hook`); Enter and Space press the highlighted button.
        let modal = MODAL;
        let mut close = crate::confirm::answer(ctx, &mut self.key_answer, modal) == Some(false);
        let (mut done, mut start) = (false, false);
        // It offers FFmpeg: the question mark (FD), its buttons at the right, Close the last.
        let title = i18n.t("ffmpeg-ask-title");
        message_signed(ctx, modal, (Some(Sign::Question), &title, false), &message(i18n, id, component), None, &i18n.t("notice-copy"), |ui| {
            let rows = crate::ask_look::right(ui, |ui| {
                let close = ui.add(crate::ask_look::plain_button(i18n.t("notice-close")));
                let mut rows = Vec::new();
                if let Some(c) = component {
                    let (ended, button) = crate::batch_video::download_button(ui, download, i18n, c);
                    done = ended;
                    rows.extend(button);
                }
                rows.push(close);
                rows
            });
            let pressed = crate::confirm::keys(ui, modal, &rows, 0);
            crate::ask_look::ring(ui, &rows);
            match pressed {
                Some(i) if i + 1 == rows.len() => close = true,
                Some(_) => start = true,
                None => {}
            }
        });
        if let (true, Some(c)) = (start, component) {
            self.downloads.start(c, ctx);
        }
        if done && !close && self.heic_tried(ctx) {
            // The window stays, with Close, until the new FFmpeg is tried.
        } else if done {
            log!("ffmpeg asked for: downloaded");
            if let Some(a) = self.ffmpeg_ask.take() {
                self.ffmpeg_then(ctx, a.then);
            }
        } else if close {
            self.ffmpeg_closed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Source;

    /// VR2: an MKV turned with an FFmpeg too old to write its rotation (4.4 of Ubuntu 22.04)
    /// failed at Save: the window opens, saying the FFmpeg there is too old; without an FFmpeg as
    /// before, and with one that writes every rotation not at all.
    #[test]
    fn asked_for_an_ffmpeg_too_old() {
        assert_eq!(asked(true, [true, false].into_iter()), Some(true));
        assert_eq!(asked(true, [false].into_iter()), Some(true));
        assert_eq!(asked(true, [true, true].into_iter()), None);
        assert_eq!(asked(true, std::iter::empty()), None);
        assert_eq!(asked(false, [true].into_iter()), Some(false));
        assert_eq!(asked(false, std::iter::empty()), Some(false));
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let text = message(&i18n, "turn-video-old-ffmpeg", None);
            assert!(text.contains("**MKV**") && text.contains("**WebM**") && !text.contains("turn-video-old-ffmpeg"), "{lang}: {text}");
        }
    }

    /// The download is offered unless the Options say "the system's only", where it would not be
    /// used: there the window says to install FFmpeg or to change the choice.
    #[test]
    fn download_offered_unless_system_only() {
        assert_eq!(text_of(&Status::SystemOnly), ("batch-video-system-only", false));
        let old = Status::TooOld { found: "4.4".into(), required: "6.1" };
        let lacks = Status::Lacks { found: "8.1".into(), missing: "HEVC".into() };
        for status in [Status::Missing, old, lacks, Status::Ready(Source::System, "8.1".into())] {
            assert_eq!(text_of(&status), ("turn-video-need-ffmpeg", true), "{status:?}");
        }
    }

    /// Audit 6/12 C.3 (#388): after the download HEIC is chosen but nothing is saved yet
    /// (`choose_heic`): the question says to press Save or Convert again, with the names of the
    /// buttons of Save as and of Convert, where it said that saving goes on by itself.
    #[test]
    fn heic_question_says_to_press_save_again() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let again = message(&i18n, "heic-need-ffmpeg", None).lines().nth(1).unwrap_or_default().to_string();
            for button in ["convert-save", "batch-start"] {
                assert!(again.contains(&format!("**{}**", i18n.t(button))), "{lang} {button}: {again}");
            }
        }
    }

    /// MB2: the question says the size of FFmpeg as the Options and the first-start window do
    /// (`human::size`). Before, whole megabytes of a million bytes: "67 MB" here and "64.2 MB"
    /// in the Options for the same download (Windows 11, 6/12/2026).
    #[test]
    fn size_said_as_in_the_options() {
        let c = crate::component::Component { kind: "ffmpeg", version: "1", file: "ffmpeg", url: "", archive: true, sha256: "", size: 67_319_701, shown: "1" };
        for (lang, size) in [("en", "(64.2\u{a0}MB)"), ("it", "(64,2\u{a0}MB)")] {
            let i18n = crate::i18n::I18n::new(lang);
            for id in ["heic-need-ffmpeg", "turn-video-need-ffmpeg", "turn-video-old-ffmpeg"] {
                let text = message(&i18n, id, Some(c));
                assert!(text.contains(size), "{lang} {id}: {text}");
                assert!(text.contains(&crate::human::size(&i18n, c.size)), "{lang} {id}: {text}");
            }
        }
    }

    /// #388: HEIC chosen while no FFmpeg writes it waits for FFmpeg; chosen again, or another
    /// format, or HEIC with FFmpeg ready, goes as chosen.
    #[test]
    fn heic_waits_for_ffmpeg() {
        let (heic, jpeg) = (Some(Format::Heic), Some(Format::Jpeg));
        for state in [State::Download, State::Checking, State::Unavailable] {
            assert!(heic_waits(jpeg, heic, state), "{state:?}");
            assert!(heic_waits(None, heic, state), "{state:?}");
            assert!(!heic_waits(heic, heic, state) && !heic_waits(heic, jpeg, state), "{state:?}");
        }
        assert!(!heic_waits(jpeg, heic, State::Ready));
    }

    /// #388: "FFmpeg needed" opened for HEIC over Convert takes the keys: Esc closes it, not
    /// Convert under it, which keeps its format.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn heic_window_over_convert_keeps_it() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("ffmpeg_ask::tests::heic_window_over_convert_keeps_it") {
            return;
        }
        let mut h = Harness::new(&folder("ffmpeg-ask-heic", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        h.app.open_batch(Some(a));
        h.frame(Vec::new());
        let format = h.app.batch_form.as_ref().map(|f| f.format);
        h.app.ffmpeg_ask = Some(Ask { then: Then::Heic, waits: false, old: false });
        h.frame(Vec::new());
        h.frame(Vec::new());
        h.key(egui::Key::Escape);
        assert!(h.app.ffmpeg_ask.is_none(), "Esc did not close FFmpeg needed");
        assert!(h.app.batch.is_some(), "Esc closed Convert under it");
        assert_eq!(h.app.batch_form.as_ref().map(|f| f.format), format);
        h.key(egui::Key::Escape);
        assert!(h.app.batch.is_none(), "the next Esc did not close Convert");
    }

    /// #311: Download and Close are one row of buttons. The window opens on Download, which Enter
    /// presses; Tab goes to Close, and Enter there closes the window without downloading (before,
    /// Enter always started the download, whatever was highlighted).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn enter_presses_the_highlighted_button() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("ffmpeg_ask::tests::enter_presses_the_highlighted_button") {
            return;
        }
        let mut h = Harness::new(&folder("ffmpeg-ask", &["a.png"]));
        if crate::component::FFMPEG.is_none() || !text_of(&crate::ffmpeg::status()).1 {
            return;
        }
        // A frame without the window first: it opens anew, not on the button of the last time.
        let open = |h: &mut Harness| {
            h.frame(Vec::new());
            h.app.downloads.ffmpeg = None;
            h.app.ffmpeg_ask = Some(Ask { then: Then::Save, waits: false, old: false });
            h.frame(Vec::new());
            h.frame(Vec::new());
        };
        open(&mut h);
        h.key(egui::Key::Tab);
        h.key(egui::Key::Enter);
        assert!(h.app.ffmpeg_ask.is_none(), "Enter on Close leaves the window open");
        assert!(h.app.downloads.ffmpeg.is_none(), "Enter on Close started the download");
        open(&mut h);
        h.key(egui::Key::Enter);
        assert!(h.app.downloads.ffmpeg.is_some(), "Enter on Download, highlighted at first, did not start it");
        assert!(h.app.ffmpeg_ask.is_some(), "the window stays while it downloads");
        h.key(egui::Key::Escape);
        assert!(h.app.ffmpeg_ask.is_none(), "Esc closes it");
    }

    /// FQ1 (#398): a video turned in the grid, or Save in the viewer, with the system's FFmpeg not
    /// known yet: `copier` ran `ffmpeg -decoders` on the thread of the window. It is looked for in
    /// the background (a fake `ffmpeg` that sleeps), nothing is drawn meanwhile, Esc drops the wait.
    #[test]
    #[cfg(unix)]
    fn turn_and_save_wait_for_no_ffmpeg() {
        use crate::audit_family_1::{Harness, folder, own_folder_with_slow_ffmpeg};
        if own_folder_with_slow_ffmpeg("ffmpeg_ask::tests::turn_and_save_wait_for_no_ffmpeg") {
            return;
        }
        let mut h = Harness::new(&folder("fq1-wait", &["a.mp4"]));
        h.keep_painted = true;
        crate::ffmpeg::WAITED.with(|w| w.set(0));
        let start = std::time::Instant::now();
        let a = h.app.files()[0].path.clone();
        let title = h.app.i18n.t("ffmpeg-ask-title");
        h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, Some(a)));
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.ffmpeg_ask.as_ref().is_some_and(|a| a.waits), "the turn did not wait for FFmpeg");
        assert!(!h.visible(&title), "the window opened before FFmpeg was known");
        h.key(egui::Key::Escape);
        assert!(h.app.ffmpeg_ask.is_none() && h.app.batch_turn.is_none(), "Esc did not drop the wait of the turn");
        assert!(h.app.ffmpeg_missing(Then::Save), "Save went on without FFmpeg known");
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.ffmpeg_ask.as_ref().is_some_and(|a| a.waits) && !h.visible(&title), "Save did not wait for FFmpeg");
        h.key(egui::Key::Escape);
        assert!(h.app.ffmpeg_ask.is_none(), "Esc did not drop the wait of Save");
        assert_eq!(crate::ffmpeg::WAITED.with(std::cell::Cell::get), 0, "the window asked for the system's FFmpeg");
        assert!(start.elapsed() < crate::test_wait::limit(4), "the turn waited {:?}", start.elapsed());
    }

    /// FQ1: once the system's FFmpeg is known (a fake one, taken as recent and complete, that
    /// answers after a second), the turn of the grid goes on by itself, without the window.
    #[test]
    #[cfg(unix)]
    fn turn_goes_on_once_ffmpeg_is_known() {
        use crate::audit_family_1::{Harness, folder, own_folder_with_ffmpeg};
        if own_folder_with_ffmpeg("ffmpeg_ask::tests::turn_goes_on_once_ffmpeg_is_known", "sleep 1") {
            return;
        }
        let mut h = Harness::new(&folder("fq1-goes-on", &["a.mp4"]));
        crate::ffmpeg::WAITED.with(|w| w.set(0));
        let a = h.app.files()[0].path.clone();
        h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, Some(a.clone())));
        h.frame(Vec::new());
        assert!(h.app.ffmpeg_ask.as_ref().is_some_and(|a| a.waits), "the turn did not wait for FFmpeg");
        assert_eq!(crate::ffmpeg::WAITED.with(std::cell::Cell::get), 0, "the window asked for the system's FFmpeg");
        h.until(|app| app.ffmpeg_ask.is_none(), "the wait ended");
        assert_eq!(h.app.batch_turn.as_ref().map(|(p, _)| p.clone()), Some(vec![a]), "the turn did not go on");
    }

    /// FQ1: once the system's FFmpeg is known and cannot save (a fake 2.0, too old), the window
    /// that offers FFmpeg opens, as it did before.
    #[test]
    #[cfg(unix)]
    fn window_opens_once_ffmpeg_is_known() {
        use crate::audit_family_1::{Harness, folder, own_folder_with_ffmpeg};
        if own_folder_with_ffmpeg("ffmpeg_ask::tests::window_opens_once_ffmpeg_is_known", "sleep 1; echo 'ffmpeg version 2.0 Copyright' >&2") {
            return;
        }
        let mut h = Harness::new(&folder("fq1-window", &["a.mp4"]));
        h.keep_painted = true;
        assert!(h.app.ffmpeg_missing(Then::Save));
        h.until(|app| app.ffmpeg_ask.as_ref().is_some_and(|a| !a.waits), "the window opened");
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.visible(&h.app.i18n.t("ffmpeg-ask-title")), "the window is not shown");
        h.key(egui::Key::Escape);
        assert!(h.app.ffmpeg_ask.is_none(), "Esc did not close it");
    }
}
