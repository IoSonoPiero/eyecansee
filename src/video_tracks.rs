//! The tracks of a video, without egui (#193): which subtitle track is on when it opens, which
//! audio track, what V and a choice in the bar's menus leave remembered, and the parts of a
//! track's name in the menus. The player reads the tracks from mpv and sets the one chosen here:
//! mpv's own `slang` and `subs-fallback` differ across the libmpv versions accepted (0.34-0.42).

/// What a track holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Video,
    Audio,
    Sub,
}

/// A track of the file open, or a subtitle file beside it (`file`), as mpv lists it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Track {
    /// mpv's id, within its kind.
    pub id: i64,
    pub kind: Option<Kind>,
    /// The language the file gives, as written there ("ita", "en", "pt-BR").
    pub lang: Option<String>,
    pub title: Option<String>,
    /// Flagged as default by the file.
    pub default: bool,
    /// Flagged as forced by the file: only the lines in another language.
    pub forced: bool,
    /// The name of the subtitle file beside the video it comes from (`subtitle_files`).
    pub file: Option<String>,
}

impl Track {
    pub(crate) fn is(&self, kind: Kind) -> bool {
        self.kind == Some(kind)
    }
}

/// The subtitles remembered (settings): turned off the last time, and the language of the last
/// track chosen by hand.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Remembered {
    pub off: bool,
    pub lang: Option<String>,
}

/// The languages EyeCanSee names in its menus (`lang-<code>` in the locales), by their ISO 639-1
/// code, with their ISO 639-2 codes (terminology and bibliographic). Others show their code.
pub(crate) const NAMED: [(&str, &[&str]); 12] = [
    ("it", &["ita"]),
    ("en", &["eng"]),
    ("fr", &["fra", "fre"]),
    ("de", &["deu", "ger"]),
    ("es", &["spa"]),
    ("pt", &["por"]),
    ("nl", &["nld", "dut"]),
    ("ru", &["rus"]),
    ("pl", &["pol"]),
    ("ja", &["jpn"]),
    ("zh", &["zho", "chi"]),
    ("ko", &["kor"]),
];

/// The ISO 639-1 code of a language written `code` ("ita", "IT", "pt-BR"), for the languages
/// EyeCanSee names; `None` for the others.
pub(crate) fn named(code: &str) -> Option<&'static str> {
    let base = base(code);
    NAMED.iter().find(|(two, three)| *two == base || three.contains(&base.as_str())).map(|(two, _)| *two)
}

/// `code` without its region or script ("pt-BR", "zh_Hant"), in small letters.
fn base(code: &str) -> String {
    code.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase()
}

/// Two languages written `a` and `b` are the same ("it" and "ita", "pt-BR" and "por"); unknown
/// codes compare as written, without case and region.
pub(crate) fn same_language(a: &str, b: &str) -> bool {
    match (named(a), named(b)) {
        (Some(x), Some(y)) => x == y,
        (None, None) => !base(a).is_empty() && base(a) == base(b),
        _ => false,
    }
}

/// The subtitle tracks among `tracks`.
fn subtitles(tracks: &[Track]) -> impl Iterator<Item = &Track> + Clone {
    tracks.iter().filter(|t| t.is(Kind::Sub))
}

/// The first of `subs` in language `lang`, a whole one before a forced one.
fn in_language<'a>(subs: impl Iterator<Item = &'a Track> + Clone, lang: &str) -> Option<&'a Track> {
    let mut them = subs.filter(|t| t.lang.as_deref().is_some_and(|l| same_language(l, lang)));
    let first = them.clone().find(|t| !t.forced);
    first.or_else(|| them.next())
}

/// The subtitle track on when the file opens, among `tracks`, with `remembered`, the language of
/// the audio chosen last time `audio` and the language of EyeCanSee `app`: none when they were
/// turned off last time; else the language chosen last time; else the track the file flags as
/// forced in the language of the audio heard, else the one it flags as default (as mpv chose up
/// to 0.78.0, SUB1); else one in EyeCanSee's language; else a subtitle file beside the video (who
/// put it there wants it). In a language, a whole track before a forced one. `None`: off.
pub(crate) fn subtitle_at_open(tracks: &[Track], remembered: &Remembered, audio: Option<&str>, app: &str) -> Option<i64> {
    if remembered.off {
        return None;
    }
    chosen_on(tracks, remembered, audio, app)
}

/// `subtitle_at_open` as if they were not turned off.
fn chosen_on(tracks: &[Track], remembered: &Remembered, audio: Option<&str>, app: &str) -> Option<i64> {
    let subs = subtitles(tracks);
    let last = remembered.lang.as_deref().and_then(|l| in_language(subs.clone(), l));
    let heard = heard_language(tracks, audio);
    let in_heard = |t: &&Track| heard.zip(t.lang.as_deref()).is_some_and(|(a, l)| same_language(a, l));
    let forced = || subs.clone().filter(|t| t.forced && t.file.is_none()).find(in_heard);
    let default = || subs.clone().find(|t| t.default && t.file.is_none());
    let beside = || subs.clone().find(|t| t.file.is_some());
    last.or_else(forced).or_else(default).or_else(|| in_language(subs.clone(), app)).or_else(beside).map(|t| t.id)
}

/// The language of the audio heard once the file opens: the track `audio_at_open` sets with the
/// language chosen last time `audio`, else the one the file flags as default, else the first.
fn heard_language<'a>(tracks: &'a [Track], audio: Option<&str>) -> Option<&'a str> {
    let all = || tracks.iter().filter(|t| t.is(Kind::Audio));
    let chosen = audio_at_open(tracks, audio).and_then(|id| all().find(|t| t.id == id));
    chosen.or_else(|| all().find(|t| t.default)).or_else(|| all().next())?.lang.as_deref()
}

/// The audio track to set when the file opens: one in the language chosen by hand last time
/// (`remembered`), the file's default among them first; `None` leaves mpv's own (the default).
pub(crate) fn audio_at_open(tracks: &[Track], remembered: Option<&str>) -> Option<i64> {
    let lang = remembered?;
    let them: Vec<&Track> = tracks.iter().filter(|t| t.is(Kind::Audio) && t.lang.as_deref().is_some_and(|l| same_language(l, lang))).collect();
    them.iter().find(|t| t.default).or(them.first()).map(|t| t.id)
}

/// V (#193): from `on` (the subtitle track on, if any), the track to turn on, or `None` to turn
/// them off. Off, they come back as when the file opens, as if not turned off; failing that, the
/// first whole track, else the first one. `Err(())` when the video has no subtitles.
pub(crate) fn toggled(tracks: &[Track], on: Option<i64>, remembered: &Remembered, audio: Option<&str>, app: &str) -> Result<Option<i64>, ()> {
    let subs = subtitles(tracks);
    let first = subs.clone().next().ok_or(())?;
    if on.is_some() {
        return Ok(None);
    }
    let whole = subs.clone().find(|t| !t.forced);
    Ok(Some(chosen_on(tracks, remembered, audio, app).unwrap_or(whole.unwrap_or(first).id)))
}

/// What is remembered once `chosen` (a subtitle track, or `None` for Off) is chosen in the menu or
/// with V: off, the language stays for the next time they are on; on, the track's language, if it
/// has one.
pub(crate) fn remember(before: &Remembered, chosen: Option<&Track>) -> Remembered {
    match chosen {
        None => Remembered { off: true, lang: before.lang.clone() },
        Some(t) => Remembered { off: false, lang: t.lang.clone().filter(|l| known(l)).or_else(|| before.lang.clone()) },
    }
}

/// A language written: not empty, not "und" (undetermined), "mul" (several), "zxx" (none).
fn known(lang: &str) -> bool {
    !matches!(base(lang).as_str(), "" | "und" | "mul" | "zxx" | "mis")
}

/// The language of a track, for its name in the menus.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Language {
    /// One EyeCanSee names: its ISO 639-1 code (`lang-<code>`).
    Named(&'static str),
    /// Another, as the file writes it.
    Code(String),
}

/// The parts of a track's name in the menus: "Italian · SDH (forced)", "hun", "Track 2", or the
/// name of a subtitle file beside the video.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Label {
    /// A file beside the video: its name.
    File(String),
    /// A track of the file: its language, its title, forced or not; its number among its kind
    /// (from 1) for one with neither language nor title.
    Track { language: Option<Language>, title: Option<String>, forced: bool, number: usize },
}

/// The name of `track`, the `number`th of its kind (from 1).
pub(crate) fn label(track: &Track, number: usize) -> Label {
    if let Some(file) = &track.file {
        return Label::File(file.clone());
    }
    let language = track.lang.as_deref().filter(|l| known(l)).map(|l| named(l).map_or_else(|| Language::Code(l.trim().to_string()), Language::Named));
    let title = track.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    Label::Track { language, title, forced: track.forced, number }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(id: i64, lang: Option<&str>) -> Track {
        Track { id, kind: Some(Kind::Sub), lang: lang.map(str::to_string), ..Default::default() }
    }

    fn audio(id: i64, lang: &str) -> Track {
        Track { id, kind: Some(Kind::Audio), lang: Some(lang.into()), ..Default::default() }
    }

    fn on() -> Remembered {
        Remembered::default()
    }

    #[test]
    fn languages_are_the_same_in_their_two_and_three_letters() {
        assert!(same_language("it", "ita"));
        assert!(same_language("ITA", "it"));
        assert!(same_language("ger", "de") && same_language("deu", "ger"));
        assert!(same_language("pt-BR", "por") && same_language("en_US", "eng"));
        assert!(same_language("hun", "HUN"), "a code not named compares as written");
        assert!(!same_language("it", "en") && !same_language("hun", "fin"));
        assert_eq!(named("fre"), Some("fr"));
        assert_eq!(named("zh-Hant"), Some("zh"));
        assert_eq!(named("hun"), None);
        assert_eq!(named(""), None);
    }

    #[test]
    fn without_a_default_nor_a_known_language_subtitles_stay_off() {
        let tracks = [sub(1, Some("hun")), sub(2, None)];
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), None);
        assert_eq!(subtitle_at_open(&[], &on(), None, "it"), None);
    }

    #[test]
    fn the_track_the_file_flags_opens_on() {
        let mut tracks = [sub(1, Some("eng")), sub(2, Some("fra"))];
        tracks[1].default = true;
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "de"), Some(2));
        // Forced: only in the language of the audio heard.
        let mut forced = [sub(1, Some("eng")), sub(2, Some("fra")), audio(3, "eng")];
        forced[0].forced = true;
        assert_eq!(subtitle_at_open(&forced, &on(), None, "de"), Some(1));
        forced[2].lang = Some("fra".into());
        assert_eq!(subtitle_at_open(&forced, &on(), None, "de"), None, "forced in another language than the audio");
        assert_eq!(subtitle_at_open(&forced[..2], &on(), None, "de"), None, "forced without audio");
    }

    #[test]
    fn the_forced_track_in_the_language_of_the_audio_before_the_default_one() {
        // SUB1 (Piero, 7/12): Italian audio, English subtitles flagged default, Italian ones
        // forced: the forced ones open on, as up to 0.78.0, when mpv chose by itself.
        let mut tracks = [audio(1, "ita"), sub(2, Some("eng")), sub(3, Some("ita"))];
        tracks[0].default = true;
        tracks[1].default = true;
        tracks[2].forced = true;
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), Some(3));
        assert_eq!(subtitle_at_open(&tracks, &on(), None, ""), Some(3), "the player opened without a language (track_choice_as_before_live)");
        // As mpv chose by itself: a forced track in another language than the audio is not on,
        // the default one is; of two forced tracks, the one in the language of the audio; the
        // audio heard is the one of the language chosen last time, else the default, else the first.
        let mut other = [audio(1, "ita"), sub(2, Some("eng")), sub(3, Some("fra"))];
        other[0].default = true;
        other[1].default = true;
        other[2].forced = true;
        assert_eq!(subtitle_at_open(&other, &on(), None, ""), Some(2));
        other[1].default = false;
        assert_eq!(subtitle_at_open(&other, &on(), None, ""), None);
        let mut two = [audio(1, "eng"), audio(2, "ita"), sub(3, Some("eng")), sub(4, Some("ita"))];
        two[1].default = true;
        two[2].forced = true;
        two[3].forced = true;
        assert_eq!(subtitle_at_open(&two, &on(), None, ""), Some(4));
        assert_eq!(subtitle_at_open(&two, &on(), Some("en"), ""), Some(3), "the audio chosen last time");
        two[1].default = false;
        assert_eq!(subtitle_at_open(&two, &on(), None, ""), Some(3), "no default audio: the first");
    }

    #[test]
    fn else_the_track_in_the_language_of_eyecansee() {
        let tracks = [sub(1, Some("eng")), sub(2, Some("ita"))];
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), Some(2));
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "en"), Some(1));
    }

    #[test]
    fn the_language_chosen_last_time_comes_first() {
        let mut tracks = [sub(1, Some("eng")), sub(2, Some("ita")), sub(3, Some("fra"))];
        tracks[0].default = true;
        let chose = Remembered { off: false, lang: Some("fr".into()) };
        assert_eq!(subtitle_at_open(&tracks, &chose, None, "it"), Some(3));
        // Not in this file: as if none was chosen.
        let chose = Remembered { off: false, lang: Some("de".into()) };
        assert_eq!(subtitle_at_open(&tracks, &chose, None, "it"), Some(1));
    }

    #[test]
    fn turned_off_last_time_they_stay_off_even_forced() {
        let mut tracks = [sub(1, Some("ita")), sub(2, Some("eng"))];
        tracks[1].forced = true;
        let off = Remembered { off: true, lang: Some("it".into()) };
        assert_eq!(subtitle_at_open(&tracks, &off, None, "it"), None);
    }

    #[test]
    fn in_a_language_a_whole_track_before_a_forced_one() {
        let mut tracks = [sub(1, Some("ita")), sub(2, Some("ita")), audio(3, "ita")];
        tracks[0].forced = true;
        // Not chosen by hand: the forced track the file flags, only the lines in another language.
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), Some(1));
        let chose = Remembered { off: false, lang: Some("it".into()) };
        assert_eq!(subtitle_at_open(&tracks, &chose, None, "en"), Some(2));
    }

    #[test]
    fn a_file_beside_the_video_opens_on_when_nothing_else_does() {
        let mut file = sub(3, None);
        file.file = Some("film.srt".into());
        let tracks = [sub(1, Some("hun")), sub(2, Some("fin")), file.clone()];
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), Some(3));
        // A track in EyeCanSee's language comes before it.
        let tracks = [sub(1, Some("ita")), file.clone()];
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), Some(1));
        // A file in the language of EyeCanSee, like a track.
        let mut italian = file.clone();
        italian.lang = Some("it".into());
        let tracks = [sub(1, Some("eng")), italian];
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), Some(3));
        // Off is off.
        assert_eq!(subtitle_at_open(&[file], &Remembered { off: true, lang: None }, None, "it"), None);
    }

    #[test]
    fn audio_and_video_tracks_are_never_subtitles() {
        let mut tracks = [audio(1, "ita"), sub(2, Some("eng"))];
        tracks[0].default = true;
        assert_eq!(subtitle_at_open(&tracks, &on(), None, "it"), None);
    }

    #[test]
    fn the_audio_follows_the_language_chosen_last_time() {
        let mut tracks = [audio(1, "eng"), audio(2, "ita"), audio(3, "ita"), sub(4, Some("ita"))];
        tracks[2].default = true;
        assert_eq!(audio_at_open(&tracks, Some("it")), Some(3), "the default among those in the language");
        assert_eq!(audio_at_open(&tracks, Some("en")), Some(1));
        assert_eq!(audio_at_open(&tracks, Some("fr")), None, "not in the file: mpv's own");
        assert_eq!(audio_at_open(&tracks, None), None);
    }

    #[test]
    fn v_turns_off_and_on_again() {
        let tracks = [sub(1, Some("eng")), sub(2, Some("ita"))];
        assert_eq!(toggled(&tracks, Some(2), &on(), None, "it"), Ok(None));
        assert_eq!(toggled(&tracks, None, &Remembered { off: true, lang: Some("en".into()) }, None, "it"), Ok(Some(1)));
        // Nothing would open on: the first track.
        let tracks = [sub(1, Some("hun")), sub(2, Some("fin"))];
        assert_eq!(toggled(&tracks, None, &on(), None, "it"), Ok(Some(1)));
        let only_forced = [Track { forced: true, ..sub(5, Some("hun")) }];
        assert_eq!(toggled(&only_forced, None, &on(), None, "it"), Ok(Some(5)));
        assert_eq!(toggled(&[audio(1, "ita")], None, &on(), None, "it"), Err(()));
    }

    #[test]
    fn a_choice_remembers_off_or_the_language() {
        let before = Remembered { off: false, lang: Some("en".into()) };
        assert_eq!(remember(&before, None), Remembered { off: true, lang: Some("en".into()) });
        assert_eq!(remember(&before, Some(&sub(2, Some("ita")))), Remembered { off: false, lang: Some("ita".into()) });
        // A track without a language: on, the language kept.
        let off = Remembered { off: true, lang: Some("en".into()) };
        assert_eq!(remember(&off, Some(&sub(3, None))), Remembered { off: false, lang: Some("en".into()) });
    }

    #[test]
    fn names_of_the_tracks() {
        let mut t = sub(1, Some("ita"));
        t.title = Some("SDH".into());
        assert_eq!(label(&t, 1), Label::Track { language: Some(Language::Named("it")), title: Some("SDH".into()), forced: false, number: 1 });
        let mut t = sub(2, Some("hun"));
        t.forced = true;
        assert_eq!(label(&t, 2), Label::Track { language: Some(Language::Code("hun".into())), title: None, forced: true, number: 2 });
        // An empty language or title is none; "und" (undetermined) too.
        let mut t = sub(3, Some("und"));
        t.title = Some("  ".into());
        assert_eq!(label(&t, 3), Label::Track { language: None, title: None, forced: false, number: 3 });
        let mut file = sub(4, Some("it"));
        file.file = Some("film.it.srt".into());
        assert_eq!(label(&file, 4), Label::File("film.it.srt".into()));
    }
}
