//! The audio and subtitle tracks of a video converted, without the interface (#442, CST): every
//! audio track FFmpeg can read goes into the new file, and every subtitle track the container can hold: copied
//! when it holds it as it is, else turned into the container's own text subtitles. Subtitles made
//! of pictures (DVD, Blu-ray) go only where they fit as they are (MKV); AVI and GIF hold none.
//! The language of each track stays also without the metadata. What `ffmpeg -i` says of the file
//! decides (`Tracks::read`).

use std::path::Path;

/// A track of a video: its codec and its language, as `ffmpeg -i` names them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub codec: String,
    /// "ita", "eng"…; `None` when the file does not say ("und").
    pub language: Option<String>,
    /// Marked as default: a player shows such a subtitle by itself.
    pub default: bool,
    /// Sound of more than 16 bits a sample, as FFmpeg decodes it.
    pub deep: bool,
}

/// The tracks of a video, in their order; a cover picture ("attached pic") is not the video.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub video: Vec<Track>,
    pub audio: Vec<Track>,
    pub subtitles: Vec<Track>,
}

impl Tracks {
    /// The tracks in what `ffmpeg -i` writes ("Stream #0:1[0x2](ita): Audio: aac (LC) …").
    pub fn of(text: &str) -> Tracks {
        Tracks { video: tracks(text, "Video"), audio: tracks(text, "Audio"), subtitles: tracks(text, "Subtitle") }
    }

    /// Those of the local file `input`; none when FFmpeg cannot read it, and then the subtitles
    /// are left out as before.
    pub fn read(program: &Path, input: &Path) -> Tracks {
        let Ok(out) = crate::ffmpeg::describe(program, input).output() else { return Tracks::default() };
        Tracks::of(&String::from_utf8_lossy(&out.stderr))
    }

    /// The audio codecs, for `video_copy::holds`: those of the tracks that go (`audio_kept`).
    pub fn audio_codecs(&self) -> Vec<&str> {
        self.audio_kept().map(|(_, t)| t.codec.as_str()).collect()
    }

    /// The audio tracks that go into the new file, with their number among the original's: all
    /// but those FFmpeg cannot read ("Audio: none", a codec it does not know), which would make
    /// the whole video fail (the reviewer and Piero, 19/12).
    fn audio_kept(&self) -> impl Iterator<Item = (usize, &Track)> {
        self.audio.iter().enumerate().filter(|(_, t)| t.codec != UNREADABLE)
    }

    /// Whether some audio tracks are left out (`audio_kept`).
    fn unreadable_audio(&self) -> bool {
        self.audio.iter().any(|t| t.codec == UNREADABLE)
    }
}

/// The codec `ffmpeg -i` names for a track it cannot read.
const UNREADABLE: &str = "none";

/// `-map` of the audio tracks of `tracks` that go into the new file (`Tracks::audio_kept`): all
/// of them, also when the tracks could not be read, unless FFmpeg cannot read some.
pub fn audio_maps(tracks: &Tracks) -> Vec<String> {
    if !tracks.unreadable_audio() {
        return vec!["-map".into(), "0:a?".into()];
    }
    tracks.audio_kept().flat_map(|(i, _)| ["-map".to_string(), format!("0:a:{i}")]).collect()
}

/// The codecs of the audio tracks copied as they are, those of `audio_maps`. The PCM of a disc, which
/// Matroska refuses and only that container is asked for (`video_copy::holds`), goes as the same samples.
pub fn audio_copied(tracks: &Tracks) -> Vec<String> {
    let mut a = vec!["-c:a".to_string(), "copy".to_string()];
    for (i, (_, t)) in tracks.audio_kept().enumerate() {
        a.extend(crate::audio_job::plain_pcm(t).into_iter().flat_map(|pcm| [format!("-c:a:{i}"), pcm.to_string()]));
    }
    a
}

/// The lines of the tracks in what `ffmpeg -i` writes. Not those of the tags, whose names and values
/// are the file's and may read as a track (audit N06.d1): they are further in than the "Metadata:"
/// above them, or at the start of the line after an end of line of their own.
pub(crate) fn stream_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut tags = None;
    text.lines().filter(move |l| {
        let line = l.trim_start_matches(' ');
        let indent = l.len() - line.len();
        if indent < 2 || tags.is_some_and(|title| indent > title) {
            return false;
        }
        tags = (line == "Metadata:").then_some(indent);
        line.starts_with("Stream #0:")
    })
}

fn tracks(text: &str, kind: &str) -> Vec<Track> {
    let tag = format!(": {kind}: ");
    stream_lines(text)
        .filter(|l| !l.contains("(attached pic)"))
        .filter_map(|l| l.split_once(tag.as_str()))
        .map(|(head, rest)| Track { codec: rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or_default().to_string(), language: language(head), default: rest.contains("(default)"), deep: rest.contains(", s32") })
        .collect()
}

/// The language at the end of "Stream #0:1[0x2](ita)": letters, digits and dashes only, as it
/// goes back to FFmpeg in `-metadata`.
fn language(head: &str) -> Option<String> {
    let (_, l) = head.strip_suffix(')')?.rsplit_once('(')?;
    let fine = !l.is_empty() && l.len() <= 16 && l != "und" && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    fine.then(|| l.to_string())
}

/// Subtitles written as text: FFmpeg turns each of them into another text format.
const TEXT: &[&str] = &["subrip", "ass", "ssa", "webvtt", "mov_text", "text"];

/// How a subtitle track of `codec` goes into a file of `muxer`: copied ("copy"), turned into the
/// container's own text subtitles, or left out (`None`). Tried with FFmpeg 9.0 (19/12): a
/// `mov_text` copied into Matroska fails ("Subtitle codec mov_text is not supported"), an AVI
/// takes none ("Nothing was written into output file").
pub fn subtitle_codec(muxer: &str, codec: &str) -> Option<&'static str> {
    let (holds, text): (&[&str], Option<&'static str>) = match muxer {
        "mp4" | "mov" => (&["mov_text"], Some("mov_text")),
        "matroska" => (&["subrip", "ass", "ssa", "webvtt", "text", "hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle"], Some("srt")),
        "webm" => (&["webvtt"], Some("webvtt")),
        _ => (&[], None),
    };
    if holds.contains(&codec) { Some("copy") } else { text.filter(|_| TEXT.contains(&codec)) }
}

/// The subtitles of `tracks` that go into a file of `muxer`: their number among the original's
/// subtitles and how (`subtitle_codec`).
fn kept(muxer: &str, tracks: &Tracks) -> Vec<(usize, &'static str)> {
    tracks.subtitles.iter().enumerate().filter_map(|(i, t)| subtitle_codec(muxer, &t.codec).map(|k| (i, k))).collect()
}

/// `-map` of the subtitles of `tracks` that go into a file of `muxer`, after the audio's.
pub fn subtitle_maps(muxer: &str, tracks: &Tracks) -> Vec<String> {
    kept(muxer, tracks).into_iter().flat_map(|(i, _)| ["-map".to_string(), format!("0:s:{i}")]).collect()
}

/// Their codecs (`-c:s:N`), or `-sn` when none goes.
pub fn subtitle_codecs(muxer: &str, tracks: &Tracks) -> Vec<String> {
    let kept = kept(muxer, tracks);
    if kept.is_empty() {
        return vec!["-sn".into()];
    }
    kept.into_iter().enumerate().flat_map(|(j, (_, k))| [format!("-c:s:{j}"), k.to_string()]).collect()
}

/// The language of every track that goes into the new file, written again: without the
/// metadata (`-map_metadata -1`) FFmpeg leaves it out too, and two audio tracks could no longer
/// be told apart (Piero, 19/12). `audio`: whether the sound goes.
pub fn languages(muxer: &str, tracks: &Tracks, audio: bool) -> Vec<String> {
    let mut a = Vec::new();
    let mut tag = |what: String, l: &Option<String>| {
        if let Some(l) = l {
            a.extend([what, format!("language={l}")]);
        }
    };
    if audio {
        for (j, (_, t)) in tracks.audio_kept().enumerate() {
            tag(format!("-metadata:s:a:{j}"), &t.language);
        }
    }
    for (j, (i, _)) in kept(muxer, tracks).into_iter().enumerate() {
        tag(format!("-metadata:s:s:{j}"), &tracks.subtitles[i].language);
    }
    a
}

/// Each track marked as default or not as in the original (SUBDEF): with two tracks of a kind and
/// none marked, FFmpeg marks the first one, unless some `-disposition` is given; `+0` adds
/// nothing to the marks it copies. Before 5.0 the Matroska muxer did the same by itself
/// (`default_mode`). Nothing for MP4 and MOV, whose muxer turns on the first track of each kind
/// whatever it is told (`keep_off`), nor for AVI, which holds no marks.
pub fn marks_kept(muxer: &str) -> &'static [&'static str] {
    if matches!(muxer, "matroska" | "webm") { &["-disposition", "+0", "-default_mode", "passthrough"] } else { &[] }
}

/// The subtitles not marked as default in the original turned off in `file` too, a new MP4 or MOV
/// (SUBDEF): their muxer turns on the first one when none is marked. Last of all, after what else
/// is written into it. The first audio track stays on: a file with none might be silent in some
/// players. A `file` not as expected stays as FFmpeg made it, said in the log.
pub fn keep_off(muxer: &str, tracks: &Tracks, file: &Path) {
    let off: Vec<bool> = kept(muxer, tracks).into_iter().map(|(i, _)| !tracks.subtitles[i].default).collect();
    if !matches!(muxer, "mp4" | "mov") || !off.contains(&true) {
        return;
    }
    let done = std::fs::OpenOptions::new().read(true).write(true).open(file).and_then(|mut f| crate::mp4::subtitles_off(&mut f, &off));
    if !matches!(done, Ok(true)) {
        log!("ffmpeg: the subtitles of {file:?} left as FFmpeg marked them ({done:?})");
    }
}

/// Whether some subtitles of the original cannot go into a file of `muxer`: the summary names
/// the video.
pub fn left_out(muxer: &str, tracks: &Tracks) -> bool {
    kept(muxer, tracks).len() < tracks.subtitles.len()
}

/// Whether MKV holds every subtitle of `tracks` left out of a file of `muxer`: only then the
/// summary says so. EIA-608 captions and teletext it does not hold either (FFmpeg 9.0, 19/12:
/// "Subtitle codec eia_608 is not supported").
fn mkv_holds(muxer: &str, tracks: &Tracks) -> bool {
    tracks.subtitles.iter().filter(|t| subtitle_codec(muxer, &t.codec).is_none()).all(|t| subtitle_codec("matroska", &t.codec).is_some())
}

/// The tracks of a video left out of the new file, which the summary at the end names.
#[derive(Debug, Default, PartialEq)]
pub struct LeftOut {
    /// Some subtitles, and whether MKV holds them all ("MKV can hold them").
    pub subtitles: Option<bool>,
    /// Audio tracks FFmpeg cannot read, with the sound going into the new file.
    pub audio: bool,
}

impl LeftOut {
    /// Those of a video of `tracks` converted with `v`.
    pub fn of(v: &crate::ffmpeg::Video, tracks: &Tracks) -> LeftOut {
        let c = &crate::ffmpeg::CONTAINERS[v.container];
        let sound = v.audio && (v.encoder == "copy" || !c.audio.is_empty());
        LeftOut { subtitles: left_out(c.muxer, tracks).then(|| mkv_holds(c.muxer, tracks)), audio: sound && tracks.unreadable_audio() }
    }

    /// The new file `name` added to the groups of the summary that name it.
    pub fn tell(&self, p: &crate::batch::Progress, name: &str) {
        let subtitles = match self.subtitles {
            Some(true) => Some(&p.no_subtitles),
            Some(false) => Some(&p.no_subtitles_not_mkv),
            None => None,
        };
        for list in [self.audio.then_some(&p.no_audio_tracks), subtitles].into_iter().flatten() {
            list.lock().unwrap().push(name.to_string());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ffmpeg::{CONTAINERS, Quality, Video, run};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    fn t(codec: &str) -> Track {
        Track { codec: codec.into(), ..Default::default() }
    }

    #[test]
    fn tracks_read() {
        let text = "Input #0, matroska,webm, from 'two.mkv':\n  Stream #0:0: Video: h264 (High), yuv420p\n  Stream #0:1(ita): Audio: aac (LC), 44100 Hz (default)\n  Stream #0:2[0x3](eng): Audio: opus, 48000 Hz\n  Stream #0:3: Subtitle: subrip (srt) (default)\n  Stream #0:4(und): Subtitle: ass (ssa)\n  Stream #0:5[0x6](fr-CA): Subtitle: mov_text (tx3g / 0x67337874)\n  Stream #0:6: Video: mjpeg, yuvj420p (attached pic)\n";
        let tr = Tracks::of(text);
        let tl = |codec: &str, l: &str| Track { language: Some(l.to_string()), ..t(codec) };
        assert_eq!(tr.video, [t("h264")]);
        assert_eq!(tr.audio, [Track { default: true, ..tl("aac", "ita") }, tl("opus", "eng")]);
        assert_eq!(tr.subtitles, [Track { default: true, ..t("subrip") }, t("ass"), tl("mov_text", "fr-CA")]);
        // As FFmpeg 9.0 says the sound of a Blu-ray.
        let disc = |bits| Tracks::of(&format!("  Stream #0:1[0x1100]: Audio: pcm_bluray (HDMV / 0x564D4448), 48000 Hz, stereo, {bits}, 2304 kb/s\n")).audio;
        assert_eq!([disc("s16"), disc("s32 (24 bit)")], [[t("pcm_bluray")], [Track { deep: true, ..t("pcm_bluray") }]]);
        // Only letters, digits and dashes go back to FFmpeg.
        assert_eq!(language("Stream #0:1(a=b)"), None);
        assert_eq!(language("Stream #0:1"), None);
    }

    /// Audit N06.d1: a tag of the file named as a track, also with an end of line in its name, is no
    /// track: a made-up one would leave out the real sound, or make the conversion fail. The tracks
    /// after a tag still count, those of a group too, which begin further in.
    #[test]
    fn a_tag_is_no_track() {
        let forged = "    Stream #0:9: Subtitle: subrip : made up\n    Stream #0:8: Audio: none  : made up\n    made up\nStream #0:7: Video: h264 : made up\n    Stream #0:6: Audio: none : made up\n";
        let text = format!("Input #0, matroska,webm, from 'a.mkv':\n  Metadata:\n{forged}  Duration: 00:00:01.00\n  Stream #0:0: Video: vp9\n    Metadata:\n  {}  Stream #0:1(ita): Audio: opus\n    Stream #0:2: Audio: aac\n      Metadata:\n        Stream #0:5: Audio: none : made up\n", forged.replace("\n    ", "\n      "));
        let tr = Tracks::of(&text);
        assert_eq!((tr.video, tr.audio, tr.subtitles), (vec![t("vp9")], vec![Track { language: Some("ita".into()), ..t("opus") }, t("aac")], Vec::new()));
        assert_eq!(crate::audio_job::audio_codecs(&text), ["opus", "aac"]);
    }

    #[test]
    fn subtitles_by_container() {
        assert_eq!(subtitle_codec("mp4", "subrip"), Some("mov_text"));
        assert_eq!(subtitle_codec("mov", "mov_text"), Some("copy"));
        assert_eq!(subtitle_codec("mp4", "hdmv_pgs_subtitle"), None);
        assert_eq!(subtitle_codec("matroska", "mov_text"), Some("srt"));
        assert_eq!(subtitle_codec("matroska", "ass"), Some("copy"));
        assert_eq!(subtitle_codec("matroska", "dvd_subtitle"), Some("copy"));
        assert_eq!(subtitle_codec("webm", "ass"), Some("webvtt"));
        assert_eq!(subtitle_codec("webm", "dvd_subtitle"), None);
        assert_eq!(subtitle_codec("avi", "subrip"), None);
        assert_eq!(subtitle_codec("gif", "subrip"), None);
        let tr = Tracks { subtitles: vec![t("hdmv_pgs_subtitle"), t("subrip")], ..Default::default() };
        assert_eq!(subtitle_maps("mp4", &tr), ["-map", "0:s:1"]);
        assert_eq!(subtitle_codecs("mp4", &tr), ["-c:s:0", "mov_text"]);
        assert!(left_out("mp4", &tr) && !left_out("matroska", &tr));
        assert_eq!(subtitle_codecs("matroska", &tr), ["-c:s:0", "copy", "-c:s:1", "copy"]);
        let tr = Tracks { subtitles: vec![t("mov_text"), t("ass")], ..Default::default() };
        assert_eq!(subtitle_codecs("matroska", &tr), ["-c:s:0", "srt", "-c:s:1", "copy"]);
        assert_eq!((subtitle_maps("avi", &tr), subtitle_codecs("avi", &tr)), (vec![], vec!["-sn".to_string()]));
        assert!(!left_out("avi", &Tracks::default()));
    }

    #[test]
    fn languages_kept() {
        let it = Some("ita".to_string());
        let tr = Tracks { audio: vec![t("aac"), Track { language: it.clone(), ..t("aac") }], subtitles: vec![Track { language: Some("eng".into()), ..t("hdmv_pgs_subtitle") }, Track { language: it, ..t("subrip") }], ..Default::default() };
        // The picture subtitles do not go into MP4: the text ones are the first there.
        assert_eq!(languages("mp4", &tr, true).join(" "), "-metadata:s:a:1 language=ita -metadata:s:s:0 language=ita");
        assert_eq!(languages("matroska", &tr, false).join(" "), "-metadata:s:s:0 language=eng -metadata:s:s:1 language=ita");
        // An audio track FFmpeg cannot read stays out: the next one is the first in the new file.
        let tr = Tracks { audio: vec![t("none"), Track { language: Some("ita".into()), ..t("aac") }], ..Default::default() };
        assert_eq!((audio_maps(&tr), languages("mp4", &tr, true).join(" ")), (vec!["-map".to_string(), "0:a:1".into()], "-metadata:s:a:0 language=ita".to_string()));
        assert_eq!(audio_maps(&Tracks { audio: vec![t("aac"), t("opus")], ..Default::default() }), audio_maps(&Tracks::default()));
    }

    /// The reviewer, 19/12 (CST): subtitles that MKV cannot hold either (EIA-608 captions,
    /// teletext) were said "MKV can hold them", also when converting into MKV. Now those videos
    /// have a group of their own, without the brackets. Tried with this FFmpeg: a MOV with
    /// EIA-608 captions (from a made-up SCC file) converted into MKV is saved without them.
    #[test]
    fn subtitles_not_even_mkv_holds() {
        let (eia, pgs) = (t("eia_608"), t("hdmv_pgs_subtitle"));
        let p = crate::batch::Progress::default();
        let into = |muxer: &str| Video { container: CONTAINERS.iter().position(|c| c.muxer == muxer).unwrap(), encoder: "mpeg4", quality: Quality::Small, audio: true, meta: true };
        let cases = [("matroska", vec![eia.clone()], "a.mkv"), ("mp4", vec![eia.clone(), pgs.clone()], "b.mp4"), ("mp4", vec![pgs.clone()], "c.mp4"), ("matroska", vec![pgs], "d.mkv"), ("mov", vec![], "e.mov")];
        for (muxer, subtitles, name) in cases {
            LeftOut::of(&into(muxer), &Tracks { subtitles, ..Default::default() }).tell(&p, name);
        }
        assert_eq!(*p.no_subtitles.lock().unwrap(), ["c.mp4"], "MKV can hold them");
        assert_eq!(*p.no_subtitles_not_mkv.lock().unwrap(), ["a.mkv", "b.mp4"], "not even MKV");
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-eia608-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A made-up caption, "Hello", as an SCC file writes it.
        std::fs::write(dir.join("fake.scc"), "Scenarist_SCC V1.0\n\n00:00:00:00\t9420 9420 94ae 94ae 9452 9452 97a1 97a1 c8e5 ecec ef80 942c 942c 942f 942f\n\n").unwrap();
        let (ffmpeg, input, out) = (PathBuf::from("ffmpeg"), dir.join("cc.mov"), dir.join("cc.mkv"));
        let made: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-i", &dir.join("fake.scc").to_string_lossy(), "-map", "0", "-map", "1", "-c:v", "mpeg4", "-c:s", "copy", &input.to_string_lossy()].map(String::from).to_vec();
        run(&ffmpeg, &made, |_| {}, &AtomicBool::new(false)).unwrap();
        let tracks = Tracks::read(&ffmpeg, &input);
        let v = into("matroska");
        let a = crate::ffmpeg::args(&v, crate::batch::Size::Same, false, crate::transform::Turn::default(), false, (&input.to_string_lossy(), &out.to_string_lossy()), &[], (&[], &tracks));
        let r = run(&ffmpeg, &a, |_| {}, &AtomicBool::new(false));
        let got = Tracks::read(&ffmpeg, &out);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(tracks.subtitles, [Track { default: true, ..eia }]);
        assert!(r.is_ok() && got.video.len() == 1 && got.subtitles.is_empty(), "{r:?} {got:?}");
        assert_eq!(LeftOut::of(&v, &tracks), LeftOut { subtitles: Some(false), audio: false });
    }

    /// The reviewer and Piero, 19/12 (CST): an audio track FFmpeg cannot read ("Audio: none", as
    /// the spatial audio of recent iPhones may be) made the whole video fail, converted ("no
    /// decoder found") or copied, which went into MKV ("No wav codec tag found"). Now that track
    /// stays out, the others go, a copy stays in MP4 or MOV, and the summary names the video. The
    /// track is made up here: the second audio of a clip, its sample entry renamed to a type no
    /// one knows ("zzzz").
    #[test]
    fn an_audio_track_ffmpeg_cannot_read() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac", "ac3"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (ffmpeg, input) = (PathBuf::from("ffmpeg"), dir.join("none.mp4"));
        let made: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-f", "lavfi", "-i", "sine=frequency=880:duration=1", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "mpeg4", "-c:a:0", "aac", "-c:a:1", "ac3", &input.to_string_lossy()].map(String::from).to_vec();
        run(&ffmpeg, &made, |_| {}, &AtomicBool::new(false)).unwrap();
        let b = std::fs::read(&input).unwrap();
        assert_eq!(b.windows(4).filter(|w| w == b"ac-3").count(), 1);
        std::fs::write(&input, b.windows(4).position(|w| w == b"ac-3").map(|at| [&b[..at], b"zzzz", &b[at + 4..]].concat()).unwrap()).unwrap();
        let tracks = Tracks::read(&ffmpeg, &input);
        assert_eq!(tracks.audio_codecs(), ["aac"], "{tracks:?}");
        let named = |n: &str| CONTAINERS.iter().position(|c| c.name == n).unwrap();
        let p = crate::batch::Progress::default();
        let mut failed = Vec::new();
        for (container, encoder) in [("MP4", "mpeg4"), ("MKV", "mpeg4"), ("MP4", "copy"), ("MOV", "copy")] {
            let chosen = named(container);
            let into = if encoder == "copy" { crate::video_copy::for_file(chosen, "none.mp4", &tracks) } else { chosen };
            let v = Video { container: into, encoder, quality: Quality::Small, audio: true, meta: true };
            let out = dir.join(format!("{encoder}.{}", CONTAINERS[into].ext));
            let a = crate::ffmpeg::args(&v, crate::batch::Size::Same, false, crate::transform::Turn::default(), false, (&input.to_string_lossy(), &out.to_string_lossy()), &["aac".to_string()], (&[], &tracks));
            let r = run(&ffmpeg, &a, |_| {}, &AtomicBool::new(false));
            let got = Tracks::read(&ffmpeg, &out);
            if into != chosen || r.is_err() || got.video.len() != 1 || got.audio_codecs() != ["aac"] {
                failed.push(format!("{container} {encoder} (into {}): {r:?} {got:?}", CONTAINERS[into].name));
            }
            LeftOut::of(&v, &tracks).tell(&p, &format!("{container} {encoder}"));
            LeftOut::of(&Video { audio: false, ..v }, &tracks).tell(&p, "without the sound");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
        assert_eq!(*p.no_audio_tracks.lock().unwrap(), ["MP4 mpeg4", "MKV mpeg4", "MP4 copy", "MOV copy"]);
    }

    /// A one-second clip made by FFmpeg as `dir/name` (`.mkv` or `.mp4`): the `video` encoder, two
    /// audio tracks in `audio`, the second one in English, and two subtitle tracks, SubRip and ASS
    /// (both as `mov_text` in MP4), with made-up lines. No `-shortest`: with subtitles FFmpeg 9.0
    /// waited for ever (19/12).
    pub(crate) fn clip(program: &Path, dir: &Path, name: &str, (video, audio): (&str, &str)) -> PathBuf {
        let ass = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Sans,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:00.80,Default,,0,0,0,,Made-up line two\n";
        std::fs::write(dir.join("fake.srt"), "1\n00:00:00,000 --> 00:00:00,800\nMade-up line one\n").unwrap();
        std::fs::write(dir.join("fake.ass"), ass).unwrap();
        let file = dir.join(name);
        // The subtitles of the MKV are off, the second one forced; in the MP4 the first one is on.
        let subtitles: &[&str] = if name.ends_with(".mp4") { &["-c:s", "mov_text"] } else { &["-c:s:0", "srt", "-c:s:1", "ass", "-default_mode", "passthrough", "-disposition:a:1", "default", "-disposition:s:0", "0", "-disposition:s:1", "forced"] };
        let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=30:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-f", "lavfi", "-i", "sine=frequency=880:duration=1"].map(String::from).to_vec();
        for f in ["fake.srt", "fake.ass"] {
            a.extend(["-i".into(), dir.join(f).to_string_lossy().into()]);
        }
        a.extend(["-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:s", "-map", "4:s", "-c:v", video, "-pix_fmt", "yuv420p", "-c:a", audio].map(String::from));
        a.extend(subtitles.iter().map(|s| s.to_string()));
        a.extend(["-metadata:s:a:1".into(), "language=eng".into(), file.to_string_lossy().into()]);
        run(program, &a, |_| {}, &AtomicBool::new(false)).unwrap();
        file
    }

    /// `input` (a `clip`) made by `args` with `v` into `out`: every audio track and, where the
    /// container holds them, the two subtitles, the second audio track still in English, each
    /// marked as in the original (`marks_expected`); what went wrong otherwise. `audio_encoders`: those of this FFmpeg.
    pub(crate) fn converted(program: &Path, (input, out): (&Path, &Path), v: &Video, on_card: bool, audio_encoders: &[String]) -> Result<(), String> {
        let tracks = Tracks::read(program, input);
        let c = &CONTAINERS[v.container];
        let a = crate::ffmpeg::args(v, crate::batch::Size::Same, false, crate::transform::Turn::default(), on_card, (&input.to_string_lossy(), &out.to_string_lossy()), audio_encoders, (&[], &tracks));
        let r = run(program, &a, |_| {}, &AtomicBool::new(false));
        keep_off(c.muxer, &tracks, out);
        let (got, marked) = (Tracks::read(program, out), marks(program, out));
        let _ = std::fs::remove_file(out);
        r.map_err(|e| e.lines().rev().find(|l| !l.starts_with("frame=") && !l.starts_with("Conversion failed")).unwrap_or_default().to_string())?;
        let sound = v.audio && (v.encoder == "copy" || c.audio.iter().any(|e| audio_encoders.iter().any(|a| a == e)));
        let want = (if sound { 2 } else { 0 }, if matches!(c.muxer, "avi" | "gif") { 0 } else { 2 });
        // AVI keeps no language.
        let english = got.audio.get(1).and_then(|t| t.language.as_deref()).filter(|_| c.muxer != "avi");
        if (got.audio.len(), got.subtitles.len()) != want || (sound && c.muxer != "avi" && english != Some("eng")) {
            return Err(format!("audio and subtitle tracks {:?} (second audio in {english:?}), not {want:?}", (got.audio.len(), got.subtitles.len())));
        }
        let expected = marks_expected(c.muxer, &marks(program, input), sound);
        let bare = |m: &String| if matches!(c.muxer, "mp4" | "mov") { m.replace("+forced", "").replace("forced", "") } else { m.clone() };
        if !matches!(c.muxer, "avi" | "gif") && marked.iter().map(bare).ne(expected.iter().map(bare)) {
            return Err(format!("tracks marked {marked:?}, not {expected:?}"));
        }
        Ok(())
    }

    /// #442: Convert kept only the first audio track and no subtitle, also with "Same as the
    /// original". Each case with and without the metadata: the language stays either way.
    #[test]
    fn every_track_goes() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac", "ac3", "mov_text", "srt", "ass"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-every-track-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ffmpeg = PathBuf::from("ffmpeg");
        let (mkv, mp4) = (clip(&ffmpeg, &dir, "tracks.mkv", ("mpeg4", "aac")), clip(&ffmpeg, &dir, "tracks.mp4", ("mpeg4", "aac")));
        let named = |n: &str| CONTAINERS.iter().position(|c| c.name == n).unwrap();
        let encoders = ["aac".to_string(), "ac3".to_string()];
        let mut failed = Vec::new();
        for (input, container, encoder) in [(&mkv, "MP4", "mpeg4"), (&mkv, "MKV", "mpeg4"), (&mkv, "AVI", "mpeg4"), (&mp4, "MKV", "copy"), (&mp4, "MOV", "copy"), (&mkv, "MKV", "copy")] {
            for meta in [true, false] {
                let v = Video { container: named(container), encoder, quality: Quality::Small, audio: true, meta };
                let out = dir.join(format!("out.{}", CONTAINERS[v.container].ext));
                if let Err(e) = converted(&ffmpeg, (input, &out), &v, false, &encoders) {
                    failed.push(format!("{} into {container} ({encoder}, meta {meta}): {e}", input.display()));
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// What `ffmpeg -i` says of each audio and subtitle track of `file`: "default", "forced",
    /// both or nothing.
    fn marks(program: &Path, file: &Path) -> Vec<String> {
        let out = crate::ffmpeg::describe(program, file).output().unwrap();
        let text = String::from_utf8_lossy(&out.stderr).to_string();
        let tracks = text.lines().filter(|l| l.trim_start().starts_with("Stream #0:") && (l.contains(": Audio: ") || l.contains(": Subtitle: ")));
        tracks.map(|l| ["default", "forced"].into_iter().filter(|m| l.contains(&format!("({m})"))).collect::<Vec<_>>().join("+")).collect()
    }

    /// The marks a file of `muxer` has to have from those of the original, a `clip`, whose first
    /// two are the audio's: MP4 and MOV turn on the first audio track when none is.
    fn marks_expected(muxer: &str, original: &[String], sound: bool) -> Vec<String> {
        let mut m = original.to_vec();
        if matches!(muxer, "mp4" | "mov") && !m[..2].iter().any(|m| m.contains("default")) {
            m[0] = "default".into();
        }
        if sound { m } else { m.split_off(2) }
    }

    /// A `clip` of `dir` copied into an MKV whose two audio tracks and two subtitles are marked
    /// as `want` says, also by an FFmpeg before 5.0 (`default_mode`).
    fn marked(program: &Path, dir: &Path, want: [&str; 4]) -> PathBuf {
        let (plain, input) = (clip(program, dir, "plain.mkv", ("mpeg4", "aac")), dir.join("marked.mkv"));
        let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-i", &plain.to_string_lossy(), "-map", "0", "-c", "copy", "-default_mode", "passthrough"].map(String::from).to_vec();
        for (track, mark) in ["a:0", "a:1", "s:0", "s:1"].into_iter().zip(want) {
            a.extend([format!("-disposition:{track}"), if mark.is_empty() { "0" } else { mark }.to_string()]);
        }
        a.push(input.to_string_lossy().into());
        run(program, &a, |_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(marks(program, &input), want);
        input
    }

    /// SUBDEF (#442): with two tracks of a kind and none marked as default, FFmpeg marked the
    /// first one in the new file, and a player could show subtitles that were off. Each track
    /// keeps the marks of the original in MKV and WebM; in MP4 and MOV the subtitles do
    /// (`keep_off`), "forced" apart, which MOV does not hold nor MP4 before FFmpeg 5.0, and the
    /// first audio track is on when none is. AVI holds no marks.
    #[test]
    fn marks_as_in_the_original() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac", "srt", "ass", "mov_text", "libvpx", "libopus", "webvtt"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-track-marks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ffmpeg = PathBuf::from("ffmpeg");
        let encoders = ["aac".to_string(), "libopus".to_string()];
        let mut failed = Vec::new();
        for want in [["", "", "", "forced"], ["", "default", "", "default+forced"], ["default", "default", "forced", ""]] {
            let input = marked(&ffmpeg, &dir, want);
            for (container, encoder) in [("MKV", "mpeg4"), ("MKV", "copy"), ("WebM", "libvpx"), ("MP4", "mpeg4"), ("MP4", "copy"), ("MOV", "mpeg4")] {
                let container = CONTAINERS.iter().position(|c| c.name == container).unwrap();
                let out = dir.join(format!("marks-out.{}", CONTAINERS[container].ext));
                for meta in [true, false] {
                    let v = Video { container, encoder, quality: Quality::Small, audio: true, meta };
                    if let Err(e) = converted(&ffmpeg, (&input, &out), &v, false, &encoders) {
                        failed.push(format!("{want:?} into {} ({encoder}, meta {meta}): {e}", CONTAINERS[container].name));
                    }
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// For `ffmpeg_matrix_live`: the clips with two audio tracks and two subtitles converted into
    /// every container, with every encoder that works here, at one quality, without the
    /// metadata; then copied ("Same as the original") into every container that takes a copy,
    /// through the one `video_copy::for_file` picks.
    pub(crate) fn matrix(p: &crate::ffmpeg::Probe, dir: &Path, runs: &mut usize, failed: &mut Vec<String>) {
        let h264 = ["libx264", "libopenh264"].into_iter().find(|e| p.video.contains(e)).unwrap_or("mpeg4");
        let inputs = [clip(&p.program, dir, "tracks.mkv", (h264, "aac")), clip(&p.program, dir, "tracks.mp4", (h264, "aac"))];
        let input = &inputs[0];
        for (container, c) in CONTAINERS.iter().enumerate() {
            for encoder in c.codecs.iter().flat_map(|&codec| p.of(codec)).filter(|e| *e != "copy") {
                for on_card in [false, true].into_iter().filter(|&card| !card || p.card.contains(&encoder)) {
                    let v = Video { container, encoder, quality: Quality::Medium, audio: true, meta: false };
                    *runs += 1;
                    if let Err(e) = converted(&p.program, (input, &dir.join(format!("tracks-out.{}", c.ext))), &v, on_card, &p.audio) {
                        failed.push(format!("tracks into {} {encoder} card={on_card}: {e}", c.name));
                    }
                }
            }
        }
        for input in &inputs {
            let name = input.file_name().unwrap().to_string_lossy().to_string();
            let tracks = Tracks::read(&p.program, input);
            for (chosen, c) in CONTAINERS.iter().enumerate().filter(|(_, c)| c.codecs.contains(&crate::ffmpeg::Codec::Copy)) {
                let container = crate::video_copy::for_file(chosen, &name, &tracks);
                let v = Video { container, encoder: "copy", quality: Quality::Medium, audio: true, meta: false };
                *runs += 1;
                match converted(&p.program, (input, &dir.join(format!("tracks-copy.{}", CONTAINERS[container].ext))), &v, false, &p.audio) {
                    Ok(()) => println!("copy {name} into {} (as {}) with every track: ok", c.name, CONTAINERS[container].name),
                    Err(e) => failed.push(format!("copy {name} into {} (as {}) with every track: {e}", c.name, CONTAINERS[container].name)),
                }
            }
        }
    }
}
