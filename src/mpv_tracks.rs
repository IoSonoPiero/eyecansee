//! The tracks of the video playing (#193): mpv's `track-list` read as `video_tracks::Track`, the
//! subtitle files beside the video added as tracks, and the subtitle and audio tracks set as
//! `video_tracks` chooses, when the file opens and from the bar's menus and V.

use std::ffi::c_int;
use std::path::{Path, PathBuf};

use crate::mpv::{FORMAT_FLAG, FORMAT_INT64, Mpv};
use crate::mpv_player::Player;
use crate::subtitle_files::Beside;
use crate::video_tracks::{Kind, Remembered, Track};

/// What the player chooses its tracks from when the file opens (#193).
#[derive(Debug, Clone, Default)]
pub struct Choice {
    /// The subtitles remembered: off, or the language chosen last.
    pub subtitles: Remembered,
    /// The language of the audio chosen last.
    pub audio: Option<String>,
    /// EyeCanSee's language ("it", "en").
    pub app: String,
    /// The subtitle files beside the video, where mpv opens them (this computer), with what their
    /// names say.
    pub beside: Vec<(PathBuf, Beside)>,
}

/// The tracks of the file loaded, in mpv's order; those added from the files beside the video
/// carry their name (`sub-add`'s title) and what it says (`beside`).
pub(crate) fn read(mpv: &Mpv, beside: &[(PathBuf, Beside)]) -> Vec<Track> {
    let count = mpv.property::<i64>("track-list/count", FORMAT_INT64).unwrap_or(0);
    let flag = |p: String| mpv.property::<c_int>(&p, FORMAT_FLAG) == Some(1);
    (0..count)
        .filter_map(|i| {
            let kind = match mpv.string(&format!("track-list/{i}/type"))?.as_str() {
                "video" => Kind::Video,
                "audio" => Kind::Audio,
                "sub" => Kind::Sub,
                _ => return None,
            };
            let id = mpv.property::<i64>(&format!("track-list/{i}/id"), FORMAT_INT64)?;
            let text = |p: &str| mpv.string(&format!("track-list/{i}/{p}")).filter(|t| !t.trim().is_empty());
            let external = flag(format!("track-list/{i}/external"));
            let title = text("title");
            let file = if external { title.clone() } else { None };
            let named = file.as_ref().and_then(|f| beside.iter().find(|(_, b)| &b.name == f)).map(|(_, b)| b);
            Some(Track {
                id,
                kind: Some(kind),
                lang: text("lang"),
                title: if external { None } else { title },
                default: flag(format!("track-list/{i}/default")),
                forced: flag(format!("track-list/{i}/forced")) || named.is_some_and(|b| b.forced),
                file,
            })
        })
        .collect()
}

/// The subtitle files `beside` the video added to mpv as tracks, not chosen: those whose start is
/// a drone's telemetry left out (`subtitle_files::is_telemetry`).
pub(crate) fn add_beside(mpv: &Mpv, beside: &[(PathBuf, Beside)]) {
    for (path, b) in beside {
        if telemetry(path) {
            log!("video: {:?} is a drone's telemetry, not subtitles", b.name);
            continue;
        }
        let path = path.to_string_lossy();
        let mut args = vec!["sub-add", path.as_ref(), "auto", b.name.as_str()];
        if let Some(lang) = &b.lang {
            args.push(lang);
        }
        if let Err(e) = mpv.command(&args) {
            log!("video: subtitles {:?} not added: {e}", b.name);
        }
    }
}

/// The start of the file at `path` is a drone's telemetry; unreadable, it is not (mpv says).
fn telemetry(path: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(crate::subtitle_files::HEAD).read_to_end(&mut head));
    read.is_ok() && crate::subtitle_files::is_telemetry(&String::from_utf8_lossy(&head))
}

/// The tracks chosen when the file opens (`video_tracks`), set after mpv's own choice.
pub(crate) fn set_at_open(mpv: &Mpv, tracks: &[Track], choice: &Choice) {
    let sub = crate::video_tracks::subtitle_at_open(tracks, &choice.subtitles, choice.audio.as_deref(), &choice.app);
    set(mpv, "sid", sub);
    if let Some(audio) = crate::video_tracks::audio_at_open(tracks, choice.audio.as_deref()) {
        set(mpv, "aid", Some(audio));
    }
    log!("video: {} tracks, subtitles {sub:?}", tracks.len());
}

/// mpv's `sid` or `aid` to the track `id`, or off.
fn set(mpv: &Mpv, property: &str, id: Option<i64>) {
    let value = id.map_or_else(|| "no".to_string(), |i| i.to_string());
    let _ = mpv.command(&["set", property, &value]);
}

impl Player {
    /// The subtitle track on, if any.
    pub fn subtitle(&self) -> Option<i64> {
        self.mpv.property::<i64>("current-tracks/sub/id", FORMAT_INT64)
    }

    /// The audio track playing, if any.
    pub fn audio_track(&self) -> Option<i64> {
        self.mpv.property::<i64>("current-tracks/audio/id", FORMAT_INT64)
    }

    /// The subtitle track `id` on, or none.
    pub fn set_subtitle(&self, id: Option<i64>) {
        log!("video: subtitles {id:?}");
        set(&self.mpv, "sid", id);
    }

    pub fn set_audio_track(&self, id: i64) {
        log!("video: audio track {id}");
        set(&self.mpv, "aid", Some(id));
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::Choice;
    use crate::mpv::Input;
    use crate::mpv_player::Player;
    use crate::test_wait::Wait;
    use crate::subtitle_files::Beside;
    use crate::video_tracks::{Kind, Remembered};

    /// A subtitle file of `text` from 0 to 9 s, in `dir`.
    fn srt(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("1\n00:00:00,000 --> 00:00:09,000\n{text}\n")).unwrap();
        path
    }

    /// An MKV made with ffmpeg from the site's video (10 s, no sound): two audio tracks, Italian and
    /// English, and two subtitle tracks, Italian and English, none flagged.
    fn two_of_each(dir: &Path) -> PathBuf {
        let (it, en) = (srt(dir, "in-it.srt", "ITALIANO ITALIANO"), srt(dir, "in-en.srt", "ENGLISH ENGLISH"));
        let out = dir.join("tracks.mkv");
        let video = concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4");
        let done = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-i", video, "-f", "lavfi", "-t", "10", "-i", "sine=f=440", "-f", "lavfi", "-t", "10", "-i", "sine=f=880", "-i"])
            .arg(&it)
            .arg("-i")
            .arg(&en)
            .args(["-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3", "-map", "4", "-c:v", "copy", "-c:a", "aac", "-c:s", "srt"])
            .args(["-metadata:s:a:0", "language=ita", "-metadata:s:a:1", "language=eng", "-metadata:s:s:0", "language=ita", "-metadata:s:s:1", "language=eng"])
            .args(["-disposition:s:0", "0", "-disposition:s:1", "0"])
            .arg(&out)
            .status()
            .expect("ffmpeg");
        assert!(done.success(), "ffmpeg made no MKV");
        out
    }

    /// SB (#193), live: another subtitle track chosen 30 s into a line begun at 0.5 s, then V off
    /// and on again at 45 s: the line under way shows at once, not only the next one at 50 s (at
    /// 8 s it did all the same: mpv reads the file again from 10 s before). Needs libmpv and
    /// FFmpeg: `cargo test line_under_way_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs libmpv and FFmpeg"]
    fn line_under_way_live() {
        let dir = std::env::temp_dir().join(format!("eyecansee-sb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lines = |name: &str, first: &str, second: &str| {
            let path = dir.join(name);
            std::fs::write(&path, format!("1\n00:00:00,500 --> 00:00:50,000\n{first}\n\n2\n00:00:50,000 --> 00:01:10,000\n{second}\n")).unwrap();
            path
        };
        let (it, en) = (lines("it.srt", "PRIMA RIGA", "SECONDA RIGA"), lines("en.srt", "FIRST LINE", "SECOND LINE"));
        let file = dir.join("long.mkv");
        let done = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=70:s=160x120:r=10", "-i"])
            .arg(&it)
            .arg("-i")
            .arg(&en)
            .args(["-map", "0", "-map", "1", "-map", "2", "-c:v", "libx264", "-g", "10", "-c:s", "srt", "-metadata:s:s:0", "language=ita", "-metadata:s:s:1", "language=eng"])
            .args(["-disposition:s:0", "0", "-disposition:s:1", "0"])
            .arg(&file)
            .status()
            .expect("ffmpeg");
        assert!(done.success(), "ffmpeg made no MKV");
        // A key frame every second, as a camera's: with few of them mpv's read from 10 s before
        // started at 0 s, and the line came all the same.
        let p = opened(&file, Choice { app: "it".into(), ..Default::default() });
        let at = |p: &Player, time: f64| {
            p.seek(time, true);
            let wait = Wait::new();
            while (p.seeking() || (p.position() - time).abs() > 0.2) && !wait.over() {
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        // The text shown within a second, as Piero sees it after a choice.
        let shown = |p: &Player, text: &str| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(1) {
                if p.mpv.string("sub-text").is_some_and(|s| s.contains(text)) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            println!("sub-text after a second: {:?}", p.mpv.string("sub-text"));
            false
        };
        at(&p, 30.0);
        let english = id(&p, Kind::Sub, "eng");
        p.set_subtitle(Some(english));
        assert!(shown(&p, "FIRST LINE"), "English chosen at 30 s: the line under way not shown");
        at(&p, 45.0);
        p.set_subtitle(None);
        line_read(&p);
        p.set_subtitle(Some(english));
        assert!(shown(&p, "FIRST LINE"), "V off and on at 45 s: the line under way not shown");
        drop(p);
        crate::mpv::wait_closed(Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn opened(file: &Path, choice: Choice) -> Player {
        settled(Player::open_with(Input::File(file.to_path_buf()), 0, true, None, choice, || {}).unwrap())
    }

    /// `p` once its file is loaded, the tracks asked set (`tracks_ready`: after `set_at_open`, whose
    /// commands are waited for) and its first frame shown, paused.
    fn settled(p: Player) -> Player {
        Wait::new().until("the tracks set and a frame", || p.tracks_ready() && !p.tracks().is_empty() && p.video_size().is_some());
        p.pause();
        p
    }

    /// mpv has a line of subtitles to draw where `p` is if a track is on, none if it is off: it
    /// reads the line a moment after the track is set. The files here have one from their start.
    fn line_read(p: &Player) {
        let line = || p.mpv.string("sub-text").is_some_and(|t| !t.is_empty());
        Wait::new().until("the line of the subtitles, or none", || p.subtitle().is_some() == line());
    }

    /// The id of the track of `kind` in language `lang`.
    fn id(p: &Player, kind: Kind, lang: &str) -> i64 {
        p.tracks().iter().find(|t| t.is(kind) && t.lang.as_deref() == Some(lang)).map(|t| t.id).expect(lang)
    }

    /// The frame shown at the video's own size.
    fn grabbed(p: &Player) -> image::RgbaImage {
        line_read(p);
        let (tx, rx) = std::sync::mpsc::channel();
        p.grab(move |i| _ = tx.send(i));
        rx.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)).expect("a frame")
    }

    /// #193, live: the tracks read, the subtitle track chosen at opening as `video_tracks` says, off
    /// remembered, the audio of the language chosen last, a file beside the video added and a
    /// drone's telemetry not, and the subtitles drawn into the frames (Save frame with them).
    /// Needs libmpv and FFmpeg: `cargo test tracks_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs libmpv and FFmpeg"]
    fn tracks_live() {
        let dir = std::env::temp_dir().join(format!("eyecansee-193-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = two_of_each(&dir);
        let choice = |app: &str| Choice { app: app.into(), ..Default::default() };

        let p = opened(&file, choice("it"));
        let tracks = p.tracks();
        println!("{tracks:?}");
        assert_eq!(tracks.iter().filter(|t| t.is(Kind::Audio)).count(), 2);
        assert_eq!(tracks.iter().filter(|t| t.is(Kind::Sub)).count(), 2);
        assert_eq!(p.subtitle(), Some(id(&p, Kind::Sub, "ita")), "EyeCanSee's language");
        let with = grabbed(&p);
        // Save frame without the subtitles (#193 S11): the frame as if they were off, and they stay on.
        let (tx, rx) = std::sync::mpsc::channel();
        p.grab_without_subtitles(move |i| _ = tx.send(i));
        let hidden = rx.recv_timeout(Duration::from_secs(10)).expect("a frame");
        assert_eq!(p.subtitle(), Some(id(&p, Kind::Sub, "ita")), "still on");
        let again = grabbed(&p);
        assert!(with == again, "the subtitles shown again after the frame without them");
        p.set_subtitle(None);
        let without = grabbed(&p);
        assert!(hidden == without, "the frame without the subtitles is the frame with them off");
        assert_eq!(p.subtitle(), None);
        let differ = with.pixels().zip(without.pixels()).filter(|(a, b)| a != b).count();
        println!("{differ} pixels differ with the subtitles");
        assert!(differ > 100, "the subtitles are in the frame grabbed");
        drop(p);

        let p = opened(&file, choice("en"));
        assert_eq!(p.subtitle(), Some(id(&p, Kind::Sub, "eng")));
        drop(p);
        let p = opened(&file, Choice { subtitles: Remembered { off: true, lang: Some("it".into()) }, ..choice("it") });
        assert_eq!(p.subtitle(), None, "off remembered");
        drop(p);
        let p = opened(&file, Choice { audio: Some("en".into()), ..choice("de") });
        assert_eq!(p.audio_track(), Some(id(&p, Kind::Audio, "eng")), "the audio chosen last");
        assert_eq!(p.subtitle(), None, "no track in German, none flagged");
        drop(p);

        // Beside a video without subtitles: a file of subtitles is on, a drone's telemetry is not there.
        let video = dir.join("film.mp4");
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), &video).unwrap();
        let sub = srt(&dir, "film.srt", "BESIDE BESIDE");
        let drone = srt(&dir, "film.it.srt", "FrameCnt: 1, DiffTime: 33ms\n[latitude: 12.3] [longitude: 67.8]");
        let beside = vec![
            (sub, Beside { name: "film.srt".into(), lang: None, forced: false }),
            (drone, Beside { name: "film.it.srt".into(), lang: Some("it".into()), forced: false }),
        ];
        let p = opened(&video, Choice { beside, ..choice("it") });
        let subs: Vec<_> = p.tracks().iter().filter(|t| t.is(Kind::Sub)).cloned().collect();
        println!("{subs:?}");
        assert_eq!(subs.len(), 1, "the telemetry left out");
        assert_eq!(subs[0].file.as_deref(), Some("film.srt"));
        assert_eq!(p.subtitle(), Some(subs[0].id), "on by itself");
        drop(p);
        // Copied from a phone or a server after the video opened, before it is loaded and after:
        // on by itself, and the copies gone when the player closes.
        for late in [false, true] {
            let copy = srt(&dir, &format!("copy-{late}.tmp"), "COPIED COPIED");
            let file = vec![(copy.clone(), Beside { name: "film.srt".into(), lang: None, forced: false })];
            let p = if late { opened(&video, choice("it")) } else { Player::open_with(Input::File(video.clone()), 0, true, None, choice("it"), || {}).unwrap() };
            p.add_subtitles(file, &choice("it"));
            let p = if late { p } else { settled(p) };
            let subs: Vec<_> = p.tracks().iter().filter(|t| t.is(Kind::Sub)).cloned().collect();
            assert_eq!(subs.len(), 1, "late {late}: {subs:?}");
            assert_eq!(subs[0].file.as_deref(), Some("film.srt"));
            assert_eq!(p.subtitle(), Some(subs[0].id), "late {late}: on by itself");
            let with = grabbed(&p);
            p.set_subtitle(None);
            assert!(with.pixels().zip(grabbed(&p).pixels()).any(|(a, b)| a != b), "late {late}: the copy's subtitles drawn");
            drop(p);
            assert!(crate::mpv_player::wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "a player still closing");
            assert!(!copy.exists(), "late {late}: the copy removed");
        }
        // The players closed before the test ends, as at exit (`wait_closed`): mpv's threads cut
        // off by the end of the process crashed it now and then.
        assert!(crate::mpv_player::wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "a player still closing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
