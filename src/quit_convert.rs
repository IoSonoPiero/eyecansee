//! The window's ✕ during a conversion of videos or audio files (CC, 5/12). It asked nothing: the
//! work was cut off with EyeCanSee, FFmpeg went on alone and its file stayed half written. It
//! asks first, in the window of the question of a copy (`quit_phone`): "Close EyeCanSee" cancels
//! the work as its Cancel does (FFmpeg stopped, the file under way removed, the files finished
//! kept: `ffmpeg::run`, `ffmpeg_files::send`), and EyeCanSee closes once the work has stopped;
//! "Keep waiting" changes nothing. A work on pictures alone, a Resize or an Export drawing (DWG to
//! DXF and back too) closed without a word, the files not yet done never made (LL, Piero, 16/12):
//! they ask the same; Cancel lets the picture under way end, so no file is left half written.

use std::sync::atomic::Ordering;

use eframe::egui;

use crate::App;
use crate::quit_phone::{Close, on_close};

/// The question of the ✕ during a conversion, and its answer.
#[derive(Default)]
pub(crate) struct Quit {
    /// The question is open.
    pub asking: bool,
    /// "Close EyeCanSee" answered (or the work cancelled already): EyeCanSee closes once the work
    /// has stopped, also from the viewer or the editor (`App::quit`).
    pub answered: bool,
}

/// FFmpeg still has work among `paths` once `done` of them are done: a video or an audio file
/// under way or still to come (`batch::run` takes them in order).
pub(crate) fn ffmpeg_ahead(paths: &[String], done: usize) -> bool {
    paths.iter().skip(done).any(|p| crate::decode::is_played(p))
}

/// The text and the button "Keep …" of the question for the work whose window is `title`
/// (`batch_page::titles`): a copy (without audio, with the metadata) or a conversion, into one PDF
/// of all the pictures (`one_pdf`, #22), of which nothing stays, or into files of their own.
fn texts(title: &str, one_pdf: bool) -> (&'static str, &'static str) {
    match title {
        "batch-title-strip" | "batch-title-copy-meta" => ("quit-convert-ask-copy", "quit-convert-no-copy"),
        _ if one_pdf => ("quit-convert-ask-pdf", "quit-convert-no"),
        _ => ("quit-convert-ask", "quit-convert-no"),
    }
}

impl App {
    /// The page of the guide for the question: the one of videos when the work has some (or audio
    /// files), else the one of pictures, which Resize and Export drawing share.
    pub(crate) fn quit_convert_spot(&self) -> &'static str {
        let played = self.batch.as_ref().and_then(crate::batch_page::Window::work).is_some_and(|(paths, _)| ffmpeg_ahead(paths, 0));
        if played { "help:convert-video" } else { "help:convert" }
    }

    /// Every frame, before the pages look at the ✕ (`before_frame`): `true` when the ✕ of this
    /// frame is the conversion's, which asks first or waits for its end. The close comes once the
    /// work has stopped after "Close EyeCanSee". A copy or an undo under way asks its own question
    /// first; the conversion's comes when that one closes.
    pub(crate) fn close_during_convert(&mut self, ctx: &egui::Context) -> bool {
        let work = self.batch.as_ref().and_then(crate::batch_page::Window::work).filter(|(_, p)| !p.finished.load(Ordering::Relaxed));
        let Some((_, p)) = work else {
            self.ending.quit_convert.asking = false;
            if std::mem::take(&mut self.ending.quit_convert.answered) {
                log!("close during a conversion: the work has stopped, closing now");
                self.quit(ctx);
            }
            return false;
        };
        if !ctx.input(|i| i.viewport().close_requested()) || self.transfer.is_some() || self.undoing_files() {
            return false;
        }
        let cancelled = p.cancel.load(Ordering::Relaxed);
        match on_close(false, false, cancelled || self.ending.quit_convert.answered) {
            Close::AskCopy => {
                log!("close during a conversion: asking first");
                self.ending.quit_convert.asking = true;
            }
            _ => {
                log!("close during a conversion cancelled already: closing at its end");
                self.ending.quit_convert.answered = true;
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        true
    }

    /// The question of the ✕ during a conversion. "Close EyeCanSee": the work cancelled, as by its
    /// Cancel, and EyeCanSee closed once it has stopped (`close_during_convert`). "Keep waiting"
    /// (the one highlighted, and Esc): nothing changes.
    pub(crate) fn quit_convert_window(&mut self, ctx: &egui::Context) {
        if !self.ending.quit_convert.asking {
            return;
        }
        let Some(w) = &self.batch else { return };
        let Some((_, p)) = w.work() else { return };
        let (p, (ask, no)) = (p.clone(), texts(self.batch_titles(w).0, w.one_pdf()));
        let question = (self.i18n.t("quit-convert-title"), self.i18n.t(ask));
        match self.quit_question(ctx, question, (self.i18n.t("quit-copy-yes"), self.i18n.t(no))) {
            Some(true) => {
                log!("close during a conversion: cancelling it, closing at its end");
                p.cancel.store(true, Ordering::Relaxed);
                self.ending.quit_convert = Quit { answered: true, ..Quit::default() };
            }
            Some(false) => self.ending.quit_convert.asking = false,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eframe::egui::{Key, ViewportCommand};

    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::batch::Progress;

    /// A Convert under way in `h` on `names` of its folder (the box in the corner).
    fn converting(h: &mut Harness, names: &[&str]) -> Arc<Progress> {
        let paths = names.iter().map(|n| format!("{}{n}", h.app.dir)).collect();
        let (w, p) = crate::batch_page::running(&h.app.dir.clone(), paths);
        h.app.batch = Some(w);
        h.frame(Vec::new());
        p
    }

    fn state(h: &Harness, p: &Progress) -> (bool, bool) {
        (h.app.ending.quit_convert.asking, p.cancel.load(Ordering::Relaxed))
    }

    /// Close EyeCanSee, the button not highlighted, pressed: the commands of that frame and the
    /// next (`Harness::commands` holds a frame's only).
    fn close_eyecansee(h: &mut Harness) -> Vec<ViewportCommand> {
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        let mut sent = h.commands.clone();
        h.frame(Vec::new());
        sent.extend(h.commands.iter().cloned());
        sent
    }

    /// CC (5/12): the ✕ during a conversion of videos cut it off without a word: FFmpeg went on
    /// alone and its file stayed half written. It asks first, in the window and with the buttons
    /// of the question of a copy. "Keep waiting" (highlighted, and Esc): the work goes on, and at
    /// its end the program stays. "Close EyeCanSee": cancelled as by its Cancel, closed once the
    /// work has stopped, not before; from the viewer too, which took that close for itself.
    /// Pictures alone ask too (LL, below).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cc_the_x_asks_during_a_conversion() {
        if own_folder("quit_convert::tests::cc_the_x_asks_during_a_conversion") {
            return;
        }
        let closes = |h: &Harness| h.commands.contains(&ViewportCommand::Close);
        let mut h = Harness::new(&folder("quit-convert-wait", &["a.png"]));
        let p = converting(&mut h, &["Flowers.webm"]);
        assert!(!h.close(), "the window closed during the conversion");
        assert_eq!(state(&h, &p), (true, false), "the ✕ asks, and cancels nothing yet");
        h.frame(Vec::new());
        assert!(h.ctx.memory(|m| m.top_modal_layer()).is_some_and(crate::window_keys::modal(crate::quit_phone::ID)), "the question is not on top");
        assert!(h.app.asking(), "the question not counted as a window that asks");
        assert_eq!(h.app.help_spot(&h.ctx), "help:convert-video");
        // Drawn as words, the list as a list: no asterisks, no dashes left in the text.
        h.keep_painted = true;
        h.frame(Vec::new());
        let title = h.app.i18n.t("quit-convert-title");
        assert!(h.painted.iter().any(|(t, _)| *t == title), "the title not drawn");
        let raw: Vec<_> = h.painted.iter().filter(|(t, _)| t.contains("**") || t.starts_with("- ")).collect();
        assert!(raw.is_empty(), "drawn as written: {raw:?}");
        h.keep_painted = false;
        // Enter presses the button highlighted, Keep waiting; Esc the same. The ✕ again asks again.
        for key in [Key::Enter, Key::Escape] {
            h.key(key);
            h.frame(Vec::new());
            assert_eq!(state(&h, &p), (false, false), "{key:?}: keep waiting");
            assert!(!h.close() && h.app.ending.quit_convert.asking, "{key:?}: the ✕ again did not ask");
            h.frame(Vec::new());
        }
        h.key(Key::Escape);
        // The work ends: the program stays open, and the ✕ closes it as before.
        p.finished.store(true, Ordering::Relaxed);
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(!closes(&h) && h.app.batch.is_none() && !h.app.ending.quit_convert.answered, "closed at the end after Keep waiting");
        assert!(h.close(), "the ✕ after the end held");

        // In the viewer, the ✕ going back to the grid (the choice at first): Close EyeCanSee.
        let mut h = Harness::new(&folder("quit-convert-close", &["a.png"]));
        assert!(h.app.settings.close_to_grid);
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        let p = converting(&mut h, &["a.png", "Flowers.webm", "Drone.webm"]);
        p.done.store(1, Ordering::Relaxed);
        assert!(!h.close() && h.app.ending.quit_convert.asking && h.app.viewing.is_some(), "the ✕ in the viewer: no question, or the viewer closed");
        h.frame(Vec::new());
        let sent = close_eyecansee(&mut h);
        assert_eq!(state(&h, &p), (false, true), "Close EyeCanSee: the work cancelled");
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the work stopped: {sent:?}");
        // A ✕ while it stops: no question again, still not closed, the viewer still there.
        assert!(!h.close() && !h.app.ending.quit_convert.asking && h.app.viewing.is_some(), "asked again after the answer");
        p.finished.store(true, Ordering::Relaxed);
        h.frame(Vec::new());
        assert!(closes(&h), "not closed when the work stopped");
        assert!(h.app.jobs_report.is_none() && h.app.batch_summary.is_none(), "a summary while closing");
        assert!(h.close(), "the close went back to the grid, EyeCanSee stayed open");

        // Cancel pressed in the box, then the ✕: no question, closed once the work has stopped.
        let mut h = Harness::new(&folder("quit-convert-cancelled", &["a.png"]));
        let p = converting(&mut h, &["Flowers.webm"]);
        p.cancel.store(true, Ordering::Relaxed);
        assert!(!h.close() && !h.app.ending.quit_convert.asking, "cancelled already: asked, or closed with FFmpeg at work");
        p.finished.store(true, Ordering::Relaxed);
        h.frame(Vec::new());
        assert!(closes(&h), "not closed when the cancelled work stopped");

        // A copy under way too: its question first; once it is gone, the conversion's.
        let mut h = Harness::new(&folder("quit-convert-and-copy", &["a.png"]));
        let _p = converting(&mut h, &["Flowers.webm"]);
        let copy = Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((copy, false, h.app.base.clone(), format!("{}dest/", h.app.dir)));
        h.frame(Vec::new());
        assert!(!h.close(), "closed with a copy and a conversion under way");
        assert!(h.app.ending.quit_phone.asking == Some(crate::quit_phone::Asked::Copy) && !h.app.ending.quit_convert.asking, "not the copy's question first");
        h.key(Key::Escape);
        h.app.transfer = None;
        h.frame(Vec::new());
        assert!(!h.close() && h.app.ending.quit_convert.asking, "the copy gone: the conversion's question did not come");
        h.key(Key::Escape);

        // Only pictures left: asked too (LL, 16/12), F1 still on the page of videos.
        let mut h = Harness::new(&folder("quit-convert-pictures", &["a.png"]));
        let p = converting(&mut h, &["Flowers.webm", "a.png"]);
        p.done.store(1, Ordering::Relaxed);
        assert!(!h.close() && h.app.ending.quit_convert.asking, "only pictures left: the ✕ closed");
        h.frame(Vec::new());
        assert_eq!(h.app.help_spot(&h.ctx), "help:convert-video");
    }

    /// LL (Piero, 16/12): the ✕ during Convert or Resize of pictures alone, or Export drawing (DWG
    /// to DXF and back), closed EyeCanSee without a word: the files not yet done were never made,
    /// and no summary came. It asks as for videos; "Close EyeCanSee" cancels, as Cancel does (the
    /// picture under way is finished first), and closes once the work has stopped. F1 on the
    /// question gives the page of pictures, not the one of videos.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll_the_x_asks_during_a_work_on_pictures_or_drawings() {
        if own_folder("quit_convert::tests::ll_the_x_asks_during_a_work_on_pictures_or_drawings") {
            return;
        }
        for names in [&["a.png", "b.png"][..], &["plan.dwg"][..]] {
            let mut h = Harness::new(&folder("quit-convert-ll", &["a.png"]));
            let p = converting(&mut h, names);
            assert!(!h.close(), "{names:?}: the window closed during the work");
            assert_eq!(state(&h, &p), (true, false), "{names:?}: the ✕ asks, and cancels nothing yet");
            h.frame(Vec::new());
            assert_eq!(h.app.help_spot(&h.ctx), "help:convert", "{names:?}: F1 on the question");
            let sent = close_eyecansee(&mut h);
            assert_eq!(state(&h, &p), (false, true), "{names:?}: Close EyeCanSee: the work cancelled");
            assert!(!sent.contains(&ViewportCommand::Close), "{names:?}: closed before the work stopped: {sent:?}");
            p.finished.store(true, Ordering::Relaxed);
            h.frame(Vec::new());
            assert!(h.commands.contains(&ViewportCommand::Close), "{names:?}: not closed when the work stopped");
        }
    }

    /// The FFmpeg processes this process started, by their parent (never by name alone: Piero's
    /// own copy may convert too).
    #[cfg(target_os = "linux")]
    fn own_ffmpegs() -> Vec<u32> {
        let me = std::process::id();
        let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
        dir.flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| {
                let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
                let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { return false };
                let ppid = stat[close + 1..].split_whitespace().nth(1).and_then(|p| p.parse::<u32>().ok());
                ppid == Some(me) && stat[open + 1..close].contains("ffmpeg")
            })
            .collect()
    }

    /// CC with FFmpeg at work: two clips made by FFmpeg, converted into AV1 (slow); the ✕ while
    /// the second is converted, "Close EyeCanSee": the window closes once FFmpeg has stopped (its
    /// process gone, by its pid), the first file stays whole, nothing of the second stays.
    /// `cargo test cc_close_during_a_conversion_live -- --ignored --nocapture`
    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "needs FFmpeg with an AV1 or VP9 encoder"]
    fn cc_close_during_a_conversion_live() {
        use crate::ffmpeg::{Codec, Quality, Video};
        if own_folder("quit_convert::tests::cc_close_during_a_conversion_live") {
            return;
        }
        crate::ffmpeg::start_probe(|| {});
        while crate::ffmpeg::probed().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let probe = crate::ffmpeg::probed().unwrap();
        // The processor's, the slowest first: libaom takes seconds a frame.
        let all: Vec<&'static str> = [Codec::Av1, Codec::Vp9].into_iter().flat_map(|c| probe.of(c)).collect();
        let encoder = all.iter().find(|e| **e == "libaom-av1").or_else(|| all.iter().find(|e| e.starts_with("lib"))).copied().expect("no AV1 or VP9 encoder on the processor");
        let dir = folder("quit-convert-live", &["a.png"]);
        // Small, the first short: libaom takes seconds a frame.
        for (name, secs) in [("first.mkv", "0.2"), ("second.mkv", "60")] {
            let made = crate::ffmpeg::command(&probe.program)
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc2=size=320x240:rate=25:duration={secs}"), "-c:v", "mjpeg", "-q:v", "5"])
                .arg(dir.join(name))
                .status()
                .unwrap();
            assert!(made.success(), "{name} not made");
        }
        let mut h = Harness::new(&dir);
        let paths: Vec<String> = ["first.mkv", "second.mkv"].iter().map(|n| format!("{}{n}", h.app.dir)).collect();
        let (w, p) = crate::batch_page::running(&h.app.dir.clone(), paths.clone());
        h.app.batch = Some(w);
        let op = h.app.loader.as_ref().unwrap().store();
        let to = crate::batch::Dest { op: op.clone(), dir: format!("{}out/", h.app.dir), create: true, home: false };
        let video = Video { container: 2, encoder, quality: Quality::High, audio: false, meta: false };
        let job = crate::batch::Job { video: Some(video), ..Default::default() };
        let (task_p, task_op) = (p.clone(), op.clone());
        h.app.rt.spawn(async move { crate::batch::run(&task_op, paths, to, job, task_p).await });
        // Its file has a hidden name until it is whole.
        let hidden = || std::fs::read_dir(dir.join("out")).ok()?.flatten().find(|f| crate::trash::is_paste(&f.file_name().to_string_lossy())).map(|f| f.path());
        h.until_within(120, |_| {
            let failed = p.failed.lock().unwrap().clone();
            assert!(failed.is_empty(), "the conversion failed: {failed:?}");
            p.done.load(Ordering::Relaxed) == 1 && !own_ffmpegs().is_empty() && hidden().is_some()
        }, "FFmpeg at work on the second clip, its file there");
        let half = hidden().expect("the second file ended meanwhile");
        assert!(!dir.join("out").join("second.webm").exists(), "its name before it is whole");
        let pids = own_ffmpegs();
        println!("{encoder}: FFmpeg {pids:?}, {:?} bytes written", std::fs::metadata(&half).map(|m| m.len()));
        assert!(!h.close() && h.app.ending.quit_convert.asking, "the ✕ closed, or did not ask");
        h.frame(Vec::new());
        close_eyecansee(&mut h);
        h.until_within(20, |_| own_ffmpegs().is_empty(), "FFmpeg stopped");
        let wait = crate::test_wait::Wait::within(20);
        while !h.commands.contains(&ViewportCommand::Close) {
            wait.check(|| "the window closed after FFmpeg stopped".into());
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        for pid in pids {
            assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "FFmpeg {pid} still there");
        }
        assert!(!half.exists(), "the half-written file stayed");
        let first = std::fs::metadata(dir.join("out").join("first.webm")).map(|m| m.len()).unwrap_or(0);
        assert!(first > 0, "the first file, finished, is gone");
        let names: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["first.webm"], "files left");
        assert!(h.close(), "the window held the close");
    }

    #[test]
    fn ffmpeg_ahead_only_for_videos_and_audio_files() {
        let paths: Vec<String> = ["/a/1.jpg", "/a/2.webm", "/a/3.png", "/a/4.flac", "/a/5.jpg"].map(String::from).into();
        assert!(ffmpeg_ahead(&paths, 0) && ffmpeg_ahead(&paths, 1), "a video under way or to come");
        assert!(ffmpeg_ahead(&paths, 3), "an audio file under way");
        assert!(!ffmpeg_ahead(&paths, 4), "only pictures left");
        assert!(!ffmpeg_ahead(&paths, 9));
        assert!(!ffmpeg_ahead(&["/a/1.jpg".to_string()], 0), "pictures alone");
    }

    /// CC: the question names what the work does, in both languages, in the words of the new
    /// questions (FD, 5/12): title, first line in bold, what becomes of the files, button.
    #[test]
    fn cc_the_question_of_a_conversion() {
        let texts = |title| super::texts(title, false);
        assert_eq!(texts("batch-title-strip"), texts("batch-title-copy-meta"));
        assert_eq!(texts("batch-title"), texts("batch-title-extract"));
        assert_ne!(texts("batch-title"), texts("batch-title-strip"));
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let say = |en: &str, it: &str| if lang == "it" { it.to_string() } else { en.to_string() };
            assert_eq!(i18n.t("quit-convert-title"), say("Close EyeCanSee?", "Chiudere EyeCanSee?"));
            let (ask, no) = texts("batch-title");
            let (text, button) = (i18n.t(ask), i18n.t(no));
            assert!(text.starts_with(&say("**A conversion is still in progress.**", "**Una conversione è ancora in corso.**")), "{lang}: {text}");
            assert!(text.contains(&say("the files already converted **stay**", "i file già convertiti **restano**")), "{lang}: {text}");
            assert_eq!(button, say("Keep converting", "Continua la conversione"));
            let (ask, no) = texts("batch-title-strip");
            let (copy, button) = (i18n.t(ask), i18n.t(no));
            assert!(copy.starts_with(&say("**A copy is still in progress.**", "**Una copia è ancora in corso.**")), "{lang}: {copy}");
            assert_eq!(button, say("Keep copying", "Continua la copia"));
            // A conversion may be of pictures, whose one under way ends (LL, 16/12); a copy is of videos.
            assert!(text.contains(&say("- no file **is left half written**", "- nessun file **resta a metà**")), "{lang}: {text}");
            assert!(copy.contains(&say("- the file cut short **is removed**", "- il file a metà **viene tolto**")), "{lang}: {copy}");
            // One PDF (#22): nothing of it stays, and it promises nothing.
            let (ask, no) = super::texts("batch-title", true);
            let pdf = i18n.t(ask);
            assert!(pdf.lines().next() == text.lines().next() && pdf.ends_with(&say("the PDF **is not made**", "il PDF **non viene creato**")) && !pdf.contains("- "), "{lang}: {pdf}");
            assert_eq!(no, texts("batch-title").1);
        }
    }

    /// The pictures in one PDF (#22), started from the window: the ✕ says that the PDF is not made,
    /// not that the files already converted stay; "Close EyeCanSee" cancels as ever. With the box not
    /// ticked, a PDF for each, the usual question.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_question_of_one_pdf() {
        if own_folder("quit_convert::tests::the_question_of_one_pdf") {
            return;
        }
        for one in [true, false] {
            let mut h = Harness::new(&folder(&format!("quit-convert-pdf-{one}"), &["a.png", "b.png"]));
            h.keep_painted = true;
            h.app.select_all();
            h.app.open_batch(None);
            h.app.batch_form.as_mut().unwrap().as_pdf(one);
            h.frame(Vec::new());
            h.key(Key::Enter);
            // The work as if still under way: two small pictures end before the ✕.
            h.app.batch.as_mut().unwrap().work_forever();
            assert!(!h.close() && h.app.ending.quit_convert.asking, "did not ask");
            h.frame(Vec::new());
            h.frame(Vec::new());
            let said = |id: &str| {
                let text = h.app.i18n.t(id).replace("**", "");
                let last = text.lines().last().unwrap().trim().trim_start_matches("- ").to_string();
                h.painted.iter().any(|(t, _)| t.contains(&last))
            };
            assert_eq!((said("quit-convert-ask-pdf"), said("quit-convert-ask")), (one, !one), "{:?}", h.painted);
            let p = h.app.batch.as_ref().and_then(|w| w.work()).unwrap().1.clone();
            close_eyecansee(&mut h);
            assert!(p.cancel.load(Ordering::Relaxed));
        }
    }
}
