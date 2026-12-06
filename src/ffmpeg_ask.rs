//! FFmpeg offered where a turned video is saved and none can be used (issue #169): what is
//! missing, the download with its progress, then the save goes on. Before, the save failed with
//! "it is a video and FFmpeg is missing", and nothing said that EyeCanSee can download it: with
//! "Always the downloaded one" in the Options and FFmpeg not downloaded yet, the turn could not be
//! saved (Piero, 2026-11-18). The same window offers it where a photo is to be saved as HEIC
//! (#388), and HEIC is chosen once FFmpeg writes it.

use eframe::egui;

use crate::App;
use crate::encode::Format;
use crate::engine::Status;
use crate::heic_write::State;
use crate::ask_look::Sign;
use crate::save_dialogs::message_signed;

/// The window open: what goes on once FFmpeg is there (the download: `App::downloads`).
pub struct Ask {
    then: Then,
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
    /// No FFmpeg that can save a turned video: true, and the window that offers it opens.
    /// `then` goes on once FFmpeg is there: left to the user to repeat, nothing seemed to have
    /// happened after the download (Piero, 2026-11-18).
    pub(crate) fn ffmpeg_missing(&mut self, then: Then) -> bool {
        if crate::ffmpeg::copier().is_some() {
            return false;
        }
        log!("ffmpeg asked for: {:?}", crate::ffmpeg::status());
        // One started from the Convert window and still under way is shown here, not started again.
        crate::downloads::forget_ended(&mut self.downloads.ffmpeg);
        self.ffmpeg_ask = Some(Ask { then });
        true
    }

    /// HEIC chosen in Save as… or Convert (from `before` to `after`) and no FFmpeg writes it:
    /// true, the caller keeps `before`, and the window offers FFmpeg (#388).
    pub(crate) fn heic_needs_ffmpeg(&mut self, before: Option<Format>, after: Option<Format>) -> bool {
        if !heic_waits(before, after, crate::heic_write::state()) {
            return false;
        }
        log!("ffmpeg asked for: HEIC, {:?}", crate::heic_write::state());
        crate::downloads::forget_ended(&mut self.downloads.ffmpeg);
        self.ffmpeg_ask = Some(Ask { then: Then::Heic });
        true
    }

    /// FFmpeg downloaded for HEIC: tried in the background; true while it is.
    fn heic_tried(&self, ctx: &egui::Context) -> bool {
        if !matches!(self.ffmpeg_ask, Some(Ask { then: Then::Heic })) {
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
        if self.ffmpeg_ask.is_none() {
            return;
        }
        let download = &self.downloads.ffmpeg;
        let heic = matches!(self.ffmpeg_ask, Some(Ask { then: Then::Heic }));
        let (id, offered) = if heic { ("heic-need-ffmpeg", true) } else { text_of(&crate::ffmpeg::status()) };
        let component = crate::component::FFMPEG.filter(|_| offered);
        let i18n = &self.i18n;
        // Esc arrives as `answer` (`raw_input_hook`); Enter and Space press the highlighted button.
        let modal = "ffmpeg-ask";
        let mut close = crate::confirm::answer(ctx, &mut self.key_answer, modal) == Some(false);
        let (mut done, mut start) = (false, false);
        // It offers FFmpeg: the question mark (FD), its buttons at the right, Close the last.
        let title = i18n.t("ffmpeg-ask-title");
        message_signed(ctx, modal, (Some(Sign::Question), &title), &message(i18n, id, component), None, &i18n.t("notice-copy"), |ui| {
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
            match self.ffmpeg_ask.take().map(|a| a.then) {
                Some(Then::Save) => self.ask_save(),
                Some(Then::Turn(paths, op)) => self.batch_turn = Some((paths, op)),
                Some(Then::Heic) => self.choose_heic(),
                None => {}
            }
        } else if close {
            log!("ffmpeg asked for: closed");
            self.ffmpeg_ask = None;
            // The Save asked on the way out of the video is dropped with it, as its No does.
            self.after_save = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Source;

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
    /// in the Options for the same download (winvm, 6/12/2026).
    #[test]
    fn size_said_as_in_the_options() {
        let c = crate::component::Component { kind: "ffmpeg", version: "1", file: "ffmpeg", url: "", archive: true, sha256: "", size: 67_319_701, shown: "1" };
        for (lang, size) in [("en", "(64.2 MB)"), ("it", "(64,2 MB)")] {
            let i18n = crate::i18n::I18n::new(lang);
            for id in ["heic-need-ffmpeg", "turn-video-need-ffmpeg"] {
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
        h.app.ffmpeg_ask = Some(Ask { then: Then::Heic });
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
            h.app.ffmpeg_ask = Some(Ask { then: Then::Save });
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
}
