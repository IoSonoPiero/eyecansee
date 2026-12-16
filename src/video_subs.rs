//! Subtitles and audio tracks in the viewer (#193): the choice a video opens with (the remembered
//! one, EyeCanSee's language, the subtitle files beside it), V, the bar's menus, the names of the
//! tracks in them.

use std::path::PathBuf;

use eframe::egui;

use crate::App;
use crate::i18n::I18n;
use crate::mpv_tracks::Choice;
use crate::subtitle_files::Beside;
use crate::video_tracks::{Kind, Label, Language, Remembered, Track, label, remember, toggled};

impl App {
    /// The subtitles remembered in the settings.
    fn remembered_subtitles(&self) -> Remembered {
        Remembered { off: self.settings.subtitles_off, lang: self.settings.subtitles_lang.clone() }
    }

    /// What the video `path` chooses its tracks from when it opens.
    pub(crate) fn track_choice(&self, path: &str) -> Choice {
        Choice { subtitles: self.remembered_subtitles(), audio: self.settings.audio_lang.clone(), app: self.i18n.code.to_string(), beside: self.subtitles_beside(path) }
    }

    /// The subtitle files beside the video `path` on this computer, where mpv opens them; not one
    /// that is not a file (a FIFO would hold mpv: `Store::local_to_read`).
    fn subtitles_beside(&self, path: &str) -> Vec<(PathBuf, Beside)> {
        let Some(loader) = &self.loader else { return Vec::new() };
        let store = loader.store();
        self.subtitle_files(path).into_iter().filter_map(|(p, b)| Some((store.local_to_read(&p)?, b))).collect()
    }

    /// The subtitle files beside the video `path`, from its folder's listing (the files the grid
    /// does not show): their paths in the source, with what their names say.
    fn subtitle_files(&self, path: &str) -> Vec<(String, Beside)> {
        let Some((dir, name)) = path.rsplit_once('/').map(|(d, n)| (&path[..=d.len()], n)) else { return Vec::new() };
        let Some(Ok(listing)) = self.listings.get(dir) else { return Vec::new() };
        let found = crate::subtitle_files::beside(name, listing.unseen.iter().map(String::as_str));
        found.into_iter().map(|b| (format!("{dir}{}", b.name), b)).collect()
    }

    /// The video `path` opened from a phone or a server: the subtitle files beside it copied to
    /// this computer in the background, for the player (`on_subtitles`).
    pub(crate) fn copy_subtitles(&self, path: &str) {
        let Some(loader) = &self.loader else { return };
        if loader.store().local_file(path).is_some() {
            return;
        }
        let files = self.subtitle_files(path);
        if !files.is_empty() {
            loader.copy_subtitles(path.to_string(), files);
        }
    }

    /// The subtitle files beside the video `path` copied (`copy_subtitles`): to its player, if it
    /// is still the one open; otherwise removed.
    pub(crate) fn on_subtitles(&mut self, path: String, copies: Vec<(PathBuf, Beside)>) {
        let choice = Choice { beside: Vec::new(), ..self.track_choice(&path) };
        match self.playing() {
            Some((open, p)) if open == path => p.add_subtitles(copies, &choice),
            _ => copies.into_iter().for_each(|(copy, _)| drop(std::fs::remove_file(copy))),
        }
    }

    /// V (#193): subtitles off, or on as when the video opens (the first track when none would
    /// be); said in the status bar, at full screen too, where the bar hides. Not for an audio file.
    pub(crate) fn video_subtitles_key(&mut self, ctx: &egui::Context) {
        let Some((path, p)) = self.playing() else { return };
        let tracks = p.tracks();
        if crate::decode::is_audio(path) || tracks.is_empty() {
            return;
        }
        let toggled = toggled(&tracks, p.subtitle(), &self.remembered_subtitles(), self.settings.audio_lang.as_deref(), self.i18n.code);
        let path = path.to_string();
        let now = ctx.input(|i| i.time);
        match toggled {
            Ok(id) => self.video_subtitle(id, Some(now)),
            Err(()) => self.say_of_video(&path, now, self.i18n.t("video-no-subtitles")),
        }
    }

    /// The subtitle track `id` on, or none (the bar's menu, V): remembered for the next videos,
    /// said in the status bar when `said_at` (egui's time) is given.
    pub(crate) fn video_subtitle(&mut self, id: Option<i64>, said_at: Option<f64>) {
        let Some((path, p)) = self.playing() else { return };
        let path = path.to_string();
        let tracks = p.tracks();
        p.set_subtitle(id);
        let chosen = id.and_then(|i| tracks.iter().find(|t| t.is(Kind::Sub) && t.id == i));
        let kept = remember(&self.remembered_subtitles(), chosen);
        (self.settings.subtitles_off, self.settings.subtitles_lang) = (kept.off, kept.lang);
        if let Some(now) = said_at {
            let names = track_names(&self.i18n, &tracks, Kind::Sub);
            let name = id.and_then(|i| names.into_iter().find(|(t, _)| *t == i)).map(|(_, n)| n);
            let note = match name {
                Some(name) => self.i18n.t_args("video-subtitles-said", &[("track", &name)]),
                None => self.i18n.t("video-subtitles-said-off"),
            };
            self.say_of_video(&path, now, note);
        }
    }

    /// `note` in the status bar about the video `path` (Piero, 5/12: "Subtitles: English" stayed
    /// in the grid's bar, over other videos and folders): for `NOTE_SECS` from `now`, as the other
    /// passing notes, and gone sooner once the viewer leaves the video (`video_note_left`).
    pub(crate) fn say_of_video(&mut self, path: &str, now: f64, note: String) {
        self.status.status_note = Some(note.clone());
        self.status.note_until = Some(now + crate::watch::NOTE_SECS);
        self.status.video_note = Some((path.to_string(), note));
    }

    /// Each frame: the note of a video (`say_of_video`, `frames_back`) goes once the viewer no
    /// longer shows that video (back to the grid, another file, another folder, the slideshow).
    /// A note said since by something else is not the video's: it stays, with its own time.
    pub(crate) fn video_note_left(&mut self) {
        let Some((path, note)) = &self.status.video_note else { return };
        let ours = self.status.status_note.as_ref() == Some(note);
        let shown = self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| f.path == *path);
        if ours && shown {
            return;
        }
        if ours {
            (self.status.status_note, self.status.note_until) = (None, None);
        }
        self.status.video_note = None;
    }

    /// The audio track `id` (the bar's menu), its language remembered for the next videos.
    pub(crate) fn video_audio_track(&mut self, id: i64) {
        let Some((_, p)) = self.playing() else { return };
        p.set_audio_track(id);
        let lang = p.tracks().iter().find(|t| t.is(Kind::Audio) && t.id == id).and_then(|t| t.lang.clone());
        if lang.is_some() {
            self.settings.audio_lang = lang;
        }
    }
}

/// The tracks of `kind` among `tracks`, with their names in the menus: "Italian · SDH",
/// "English (forced)", "hun", "Track 2", "film.it.srt".
pub(crate) fn track_names(i18n: &I18n, tracks: &[Track], kind: Kind) -> Vec<(i64, String)> {
    tracks.iter().filter(|t| t.is(kind)).enumerate().map(|(i, t)| (t.id, name(i18n, label(t, i + 1)))).collect()
}

/// A track's name from its parts (`video_tracks::label`).
fn name(i18n: &I18n, label: Label) -> String {
    let (language, title, forced, number) = match label {
        Label::File(file) => return file,
        Label::Track { language, title, forced, number } => (language, title, forced, number),
    };
    let language = language.map(|l| match l {
        Language::Named(code) => i18n.t(&format!("lang-{code}")),
        Language::Code(code) => code,
    });
    let base = match (language, title) {
        (Some(language), Some(title)) => i18n.t_args("video-track-titled", &[("language", &language), ("title", &title)]),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => i18n.t_args("video-track-number", &[("n", &number.to_string())]),
    };
    if forced { i18n.t_args("video-track-forced", &[("track", &base)]) } else { base }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, kind: Kind, lang: Option<&str>, title: Option<&str>) -> Track {
        Track { id, kind: Some(kind), lang: lang.map(str::to_string), title: title.map(str::to_string), ..Default::default() }
    }

    #[test]
    fn names_of_the_tracks_in_both_languages() {
        let mut forced = track(3, Kind::Sub, Some("eng"), None);
        forced.forced = true;
        let mut file = track(5, Kind::Sub, Some("it"), None);
        file.file = Some("film.it.srt".into());
        let tracks = [track(1, Kind::Audio, Some("ita"), None), track(1, Kind::Sub, Some("ita"), Some("SDH")), track(2, Kind::Sub, Some("hun"), None), forced, track(4, Kind::Sub, None, None), file];
        let expect = |lang: &str, names: [&str; 5]| {
            let got = track_names(&I18n::new(lang), &tracks, Kind::Sub);
            let ids: Vec<i64> = got.iter().map(|(i, _)| *i).collect();
            assert_eq!(ids, [1, 2, 3, 4, 5]);
            let got: Vec<String> = got.into_iter().map(|(_, n)| n).collect();
            assert_eq!(got, names, "{lang}");
        };
        expect("it", ["Italiano · SDH", "hun", "Inglese (forzati)", "Traccia 4", "film.it.srt"]);
        expect("en", ["Italian · SDH", "hun", "English (forced)", "Track 4", "film.it.srt"]);
        assert_eq!(track_names(&I18n::new("en"), &tracks, Kind::Audio), [(1, "Italian".to_string())]);
    }

    /// SV (Piero, 5/12): "Subtitles: English" stayed in the grid's bar after the viewer closed,
    /// over other videos and folders. The note of a video lasts a passing note's time and goes
    /// sooner with the video: back to the grid, another file. A note said since by something else
    /// is not the video's and stays. Without libmpv: the note is said as V says it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_note_of_a_video_goes_with_it() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("video_subs::tests::the_note_of_a_video_goes_with_it") {
            return;
        }
        let dir = folder("video-note", &["a.png", "b.png"]);
        let mut h = Harness::new(&dir);
        let a = h.app.files()[0].path.clone();
        let said = h.app.i18n.t_args("video-subtitles-said", &[("track", "English")]);
        let say = |h: &mut Harness| {
            h.app.viewing = Some(0);
            h.frame(Vec::new());
            let now = h.ctx.input(|i| i.time);
            h.app.say_of_video(&a, now, said.clone());
            now
        };
        let now = say(&mut h);
        h.frame(Vec::new());
        assert_eq!(h.app.status.status_note.as_deref(), Some(said.as_str()), "said while the video is shown");
        assert!(h.app.status.note_until.is_some_and(|until| until <= now + crate::watch::NOTE_SECS), "not a passing note: {:?}", h.app.status.note_until);
        h.app.close_viewer();
        h.frame(Vec::new());
        assert_eq!((h.app.status.status_note.as_deref(), h.app.status.note_until), (None, None), "the note stayed in the grid");
        say(&mut h);
        h.app.viewing = Some(1);
        h.frame(Vec::new());
        assert_eq!(h.app.status.status_note, None, "the note stayed on another file");
        say(&mut h);
        h.app.status.status_note = Some("another note".into());
        h.app.close_viewer();
        h.frame(Vec::new());
        assert_eq!(h.app.status.status_note.as_deref(), Some("another note"), "a note not the video's taken away");
    }

    /// SV with a real video (libmpv and ffmpeg, skipped without): V says the subtitles in the
    /// status bar for a passing note's time, and Enter back to the grid takes the note away.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn v_said_and_gone_with_the_viewer() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, enter, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264", "srt"]) {
            crate::test_skip::skip(&why);
            return;
        }
        if own_folder("video_subs::tests::v_said_and_gone_with_the_viewer") {
            return;
        }
        let dir = folder("v-said", &[]);
        let srt = dir.join("lines.srt");
        std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:04,000\nA line\n").unwrap();
        let made = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=4:s=160x120:r=10", "-i"])
            .arg(&srt)
            .args(["-map", "0", "-map", "1", "-c:v", "libx264", "-c:s", "srt", "-metadata:s:s:0", "language=eng"])
            .arg(dir.join("clip.mkv"))
            .status()
            .is_ok_and(|s| s.success());
        std::fs::remove_file(&srt).unwrap();
        assert!(made, "ffmpeg made no video");
        let mut h = Harness::new(&dir);
        h.app.viewing = Some(0);
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| !p.tracks().is_empty()), "the tracks of the video read");
        h.key(eframe::egui::Key::V);
        let said = [h.app.i18n.t_args("video-subtitles-said", &[("track", &h.app.i18n.t("lang-en"))]), h.app.i18n.t("video-subtitles-said-off")];
        assert!(h.app.status.status_note.as_ref().is_some_and(|n| said.contains(n)), "V not said: {:?}", h.app.status.status_note);
        let now = h.ctx.input(|i| i.time);
        assert!(h.app.status.note_until.is_some_and(|until| until <= now + crate::watch::NOTE_SECS), "not a passing note: {:?}", h.app.status.note_until);
        h.key(enter());
        h.frame(Vec::new());
        assert!(h.app.viewing.is_none(), "Enter did not go back to the grid");
        assert_eq!(h.app.status.status_note, None, "the note of the subtitles stayed in the grid");
    }

    #[test]
    fn every_language_named_has_its_name() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for code in ["it", "en", "fr", "de", "es", "pt", "nl", "ru", "pl", "ja", "zh", "ko"] {
                assert_eq!(crate::video_tracks::named(code), Some(code));
                let id = format!("lang-{code}");
                assert_ne!(i18n.t(&id), id, "{lang}: {id}");
            }
        }
    }
}
