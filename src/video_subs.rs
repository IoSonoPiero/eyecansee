//! Subtitles and audio tracks in the viewer (#193): the choice a video opens with (the remembered
//! one, EyeCanSee's language, the subtitle files beside it), V, the bar's menus, the names of the
//! tracks in them.

use std::path::PathBuf;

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

    /// The subtitle files beside the video `path` on this computer, where mpv opens them.
    fn subtitles_beside(&self, path: &str) -> Vec<(PathBuf, Beside)> {
        let Some(loader) = &self.loader else { return Vec::new() };
        let store = loader.store();
        self.subtitle_files(path).into_iter().filter_map(|(p, b)| Some((store.local_file(&p)?, b))).collect()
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
    pub(crate) fn video_subtitles_key(&mut self) {
        let Some((path, p)) = self.playing() else { return };
        let tracks = p.tracks();
        if crate::decode::is_audio(path) || tracks.is_empty() {
            return;
        }
        let toggled = toggled(&tracks, p.subtitle(), &self.remembered_subtitles(), self.i18n.code);
        match toggled {
            Ok(id) => self.video_subtitle(id, true),
            Err(()) => self.status_note = Some(self.i18n.t("video-no-subtitles")),
        }
    }

    /// The subtitle track `id` on, or none (the bar's menu, V): remembered for the next videos,
    /// said in the status bar when `say`.
    pub(crate) fn video_subtitle(&mut self, id: Option<i64>, say: bool) {
        let Some((_, p)) = self.playing() else { return };
        let tracks = p.tracks();
        p.set_subtitle(id);
        let chosen = id.and_then(|i| tracks.iter().find(|t| t.is(Kind::Sub) && t.id == i));
        let kept = remember(&self.remembered_subtitles(), chosen);
        (self.settings.subtitles_off, self.settings.subtitles_lang) = (kept.off, kept.lang);
        if say {
            let names = track_names(&self.i18n, &tracks, Kind::Sub);
            let name = id.and_then(|i| names.into_iter().find(|(t, _)| *t == i)).map(|(_, n)| n);
            self.status_note = Some(match name {
                Some(name) => self.i18n.t_args("video-subtitles-said", &[("track", &name)]),
                None => self.i18n.t("video-subtitles-said-off"),
            });
        }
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
