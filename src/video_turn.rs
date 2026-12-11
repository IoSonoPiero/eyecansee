//! Turning a video as a photo is turned (#125): only the rotation the player reads is changed,
//! the streams are copied as they are (`-c copy`), nothing is encoded again. Without the
//! interface: the rotation a video has, the new one after quarter turns, which containers hold
//! one, and the arguments of ffmpeg.

use std::path::{Path, PathBuf};

use crate::engine::Source;
use crate::settings::EngineChoice;

/// The containers whose rotation FFmpeg writes on a copy, by the file's extension: the display
/// matrix of MP4 and MOV, the projection of Matroska and WebM (FFmpeg 8.1, 2026-11-14; `write`
/// checks it on each file, an older FFmpeg may not write it).
pub fn holds_rotation(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "mp4" | "m4v" | "mov" | "3gp" | "mkv" | "webm")
}

/// The containers whose rotation only `-display_rotation` writes: the "rotate" tag of the FFmpegs
/// before it is not read back from Matroska and WebM (FFmpeg 4.4 and 5.1, tried in containers on
/// 2026-12-07: the copy is made, its rotation is 0, so `write` fails).
fn needs_display_rotation(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "mkv" | "webm")
}

/// The first FFmpeg tried with `-display_rotation`, which writes the rotation of every container
/// of `holds_rotation` (6.1 of Ubuntu 24.04, 2026-12-07; 4.4 and 5.1 do not know the option).
pub const DISPLAY_ROTATION: (u32, u32) = (6, 1);

/// Whether an FFmpeg of `version` writes the rotation of the video `name` on a copy. `None`: a
/// build without a number, taken as recent (as `ffmpeg::MIN_VERSION` takes it).
pub fn writes_rotation(name: &str, version: Option<(u32, u32)>) -> bool {
    !needs_display_rotation(name) || version.is_none_or(|v| v >= DISPLAY_ROTATION)
}

/// Which FFmpeg saves the video `name` turned, `copier` being the one of the jobs that copy the
/// streams (`ffmpeg::copier`) and `version` the system's: `copier`, unless it is the system's and
/// cannot write the rotation of `name` (`writes_rotation`); then the downloaded one, and none
/// before it is downloaded, which the window offers (VR2: after the download Save went on with
/// the system's, which "Automatic" keeps, and failed again). With "the system's only" in the
/// Options, the system's, as before: a downloaded one would not be used.
pub fn source(name: &str, copier: Source, version: Option<(u32, u32)>, choice: EngineChoice, downloaded: bool) -> Option<Source> {
    match copier {
        Source::System if choice != EngineChoice::System && !writes_rotation(name, version) => downloaded.then_some(Source::Downloaded),
        other => Some(other),
    }
}

/// The `ffmpeg` that saves the video `name` turned (`source`); `None` when none can.
pub fn program(name: &str) -> Option<PathBuf> {
    let copier = crate::ffmpeg::copier()?;
    let downloaded = crate::ffmpeg::downloaded();
    let from = if downloaded.as_ref() == Some(&copier) { Source::Downloaded } else { Source::System };
    match source(name, from, crate::ffmpeg::system_version(), crate::engine::choice(), downloaded.is_some())? {
        Source::System => Some(copier),
        Source::Downloaded => downloaded,
    }
}

/// Whether `op` turns a video too: the quarter turns, not the flips, which FFmpeg does not read
/// back from a file (a flipped matrix shows as a rotation of 180°).
pub fn turns_videos(op: crate::transform::Op) -> bool {
    !matches!(op, crate::transform::Op::FlipH | crate::transform::Op::FlipV)
}

/// A video turned by `op` and saved over itself (`replace`).
pub fn turned_by(path: &str, op: crate::transform::Op) -> bool {
    turns_videos(op) && crate::decode::is_video(path) && holds_rotation(path)
}

/// A video in a container without a rotation (AVI, MPEG…): turned only by Convert….
pub const NO_ROTATION: &str = "save-video-no-rotation";

/// The rotation of the video stream as `ffmpeg -i` prints it ("displaymatrix: rotation of
/// -90.00 degrees"), counter-clockwise in degrees; 0 without one.
pub fn rotation_of(text: &str) -> f64 {
    text.lines()
        .find_map(|l| l.split_once("rotation of ").and_then(|(_, r)| r.split_whitespace().next()?.parse::<f64>().ok()))
        .unwrap_or(0.0)
}

/// The rotation after `quarters` clockwise quarter turns, counter-clockwise in degrees as
/// `-display_rotation` takes it, from -90 to 180.
pub fn turned(rotation: f64, quarters: u8) -> i32 {
    let r = (rotation.round() as i32 - 90 * quarters as i32).rem_euclid(360);
    if r > 180 { r - 360 } else { r }
}

/// The arguments of ffmpeg: every stream copied with the new rotation, the metadata kept.
/// `data` false leaves out the data tracks, which MP4 cannot always take as they are (as in
/// `audio_job::strip_args`). FFmpeg 6.1 and later take `-display_rotation`; `old` uses the
/// "rotate" tag of the FFmpegs before it (4.4 and 5.1), which takes the same counter-clockwise
/// degrees from 0 to 359 (FFmpeg 4.4: "rotate=270" is read back as -90).
pub fn args(input: &str, output: &str, rotation: i32, data: bool, old: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"].map(String::from).to_vec();
    if !old {
        a.extend(["-display_rotation:v:0".into(), rotation.to_string()]);
    }
    a.extend(crate::ffmpeg::input(input));
    a.extend(["-map", "0"].map(String::from));
    if !data {
        a.extend(["-map".into(), "-0:d".into()]);
    }
    a.extend(["-c".into(), "copy".into()]);
    if old {
        a.extend(["-metadata:s:v:0".into(), format!("rotate={}", rotation.rem_euclid(360))]);
    }
    a.extend(["-map_metadata", "0", "-movflags", "+use_metadata_tags", output].map(String::from));
    a
}

/// The rotation of a local video, read by `ffmpeg -i` (which ends with an error after listing
/// the streams).
fn read_rotation(program: &Path, file: &Path) -> Result<f64, String> {
    let out = crate::ffmpeg::describe(program, file).output().map_err(|e| e.to_string())?;
    Ok(rotation_of(&String::from_utf8_lossy(&out.stderr)))
}

/// The tries of `write`, as `(data, old)` of `args`: the new option first, then the old tag
/// (FFmpeg 4.4 and 5.1), each with the data tracks and then without them (FFmpeg 4.4 refuses
/// to copy the timecode track of an MP4 into an MP4).
const TRIES: [(bool, bool); 4] = [(true, false), (false, false), (true, true), (false, true)];

/// The local `input` written into `output` turned by `quarters` clockwise quarter turns: its
/// rotation read first, then copied with the new one; again without the data tracks, then with
/// the old tag, with and without the data tracks, when FFmpeg refuses or the new file does not
/// have it.
pub fn write(program: &Path, input: &Path, output: &Path, quarters: u8, cancel: &std::sync::atomic::AtomicBool, progress: impl Fn(f32)) -> Result<(), String> {
    let rotation = turned(read_rotation(program, input)?, quarters);
    let (from, to) = (input.to_string_lossy(), output.to_string_lossy());
    let mut r = Err(String::new());
    for (data, old) in TRIES {
        let a = args(&from, &to, rotation, data, old);
        log!("ffmpeg {a:?}");
        r = crate::ffmpeg::run(program, &a, &progress, cancel).and_then(|()| match read_rotation(program, output) {
            Ok(got) if turned(got, 0) == rotation => Ok(()),
            Ok(got) => Err(format!("rotation {got} written, {rotation} wanted")),
            Err(e) => Err(e),
        });
        if r.is_ok() || cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
    }
    r
}

/// The temporary file `what` ("in" for the copy of a video of a phone or a server, "out" for the
/// new one) of the video `name`: new and private, with only its extension (`ffmpeg_files::temp`).
fn temp(what: &str, name: &str) -> std::io::Result<std::path::PathBuf> {
    crate::ffmpeg_files::temp(&format!("turn-{what}"), name)
}

/// The video `path` of `op` saved over itself turned by `quarters` clockwise quarter turns, the
/// original going as `how` says (as a photo's Save). A video on a phone or a server is copied
/// here first; the new one is written into a temporary file, then sent into place.
pub(crate) async fn replace(op: &crate::source::Store, path: &str, quarters: u8, how: crate::source::Deletion) -> Result<(), crate::source::Error> {
    let name = crate::source::name(path).to_string();
    if !holds_rotation(&name) {
        return Err((NO_ROTATION, name));
    }
    // Where none can write its rotation, the one that copies tries, as before (VR2).
    let Some(program) = program(&name).or_else(crate::ffmpeg::copier) else { return Err((crate::batch::SKIP_VIDEO, name)) };
    let temp = |what: &str| temp(what, &name).map_err(|e| ("error-detail", e.to_string()));
    let input = match op.local_file(path) {
        Some(file) => (file, false),
        None => {
            let file = temp("in")?;
            crate::batch::download(op, path, &file, || false, |_| {}).await.map_err(|e| ("error-detail", e.to_string()))?;
            (file, true)
        }
    };
    let output = match temp("out") {
        Ok(output) => output,
        Err(e) => {
            if input.1 {
                let _ = std::fs::remove_file(&input.0);
            }
            return Err(e);
        }
    };
    let (from, to) = (input.0.clone(), output.clone());
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let written = tokio::task::spawn_blocking(move || write(&program, &from, &to, quarters, &cancel, |_| {})).await.unwrap_or_else(|e| Err(e.to_string()));
    if input.1 {
        let _ = std::fs::remove_file(&input.0);
    }
    let r = match written {
        Ok(()) => crate::replace::replace_with_file(op, path, &output, how).await,
        Err(e) => Err(crate::ffmpeg_files::failed(&name, e)),
    };
    let _ = std::fs::remove_file(&output);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #190 (audit 4.15 b): the temporary files of a turned video carried its name, which may not
    /// be made on Windows (`:` or `?` from a Linux server). Only its extension.
    #[test]
    fn temporary_names_hold_only_the_extension() {
        for what in ["in", "out"] {
            let file = temp(what, "a:b?c.mov").unwrap();
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            println!("{name}");
            let _ = std::fs::remove_file(&file);
            assert!(name.starts_with(&format!("{}-turn-{what}-", crate::test_copy::NAME)) && name.ends_with(".mov") && !name.contains("a:b?c"), "{name}");
        }
    }

    /// Audit 4.16 (a): the containers a video turns in (`holds_rotation`) and the one it is copied
    /// as (`video_copy::of_name`), for every extension the app plays as a video; "qt" and "3g2"
    /// are not videos here (`decode::is_video`), so neither function ever sees them.
    #[test]
    fn containers_of_every_video_extension() {
        let muxer = |e: &str| crate::video_copy::of_name(&format!("a.{e}")).map(|c| crate::ffmpeg::CONTAINERS[c].muxer);
        let table: [(&str, bool, Option<&str>); 16] = [
            ("mp4", true, Some("mp4")),
            ("m4v", true, Some("mp4")),
            ("mov", true, Some("mov")),
            ("mkv", true, Some("matroska")),
            ("webm", true, Some("webm")),
            ("avi", false, Some("avi")),
            ("wmv", false, None),
            ("mpg", false, None),
            ("mpeg", false, None),
            ("mts", false, None),
            ("m2ts", false, None),
            ("3gp", true, None),
            ("flv", false, None),
            ("ogv", false, None),
            ("insv", false, None),
            ("lrv", false, None),
        ];
        for (e, turns, copied) in table {
            let name = format!("a.{e}");
            assert!(crate::decode::is_video(&name), "{name} is a video");
            assert_eq!(holds_rotation(&name), turns, "{name}: holds a rotation");
            assert_eq!(muxer(e), copied, "{name}: copied as");
        }
        for e in ["qt", "3g2"] {
            assert!(!crate::decode::is_video(&format!("a.{e}")), "{e} became a video: `holds_rotation` and `of_name` reach it");
        }
    }

    #[test]
    fn rotations() {
        assert_eq!(rotation_of("    Side data:\n      displaymatrix: rotation of -90.00 degrees\n"), -90.0);
        assert_eq!(rotation_of("  Stream #0:0: Video: h264\n"), 0.0);
        // A phone's portrait video (-90) turned once more clockwise: upside down.
        assert_eq!(turned(-90.0, 1), 180);
        assert_eq!(turned(0.0, 1), -90);
        assert_eq!(turned(0.0, 3), 90);
        assert_eq!(turned(90.0, 1), 0);
        assert_eq!(turned(180.0, 2), 0);
        assert_eq!(turned(-90.0, 0), -90);
    }

    /// VR2: MP4 and MOV hold the "rotate" tag of every FFmpeg; Matroska and WebM only the
    /// `-display_rotation` of FFmpeg 6.1 and later (4.4 and 5.1 tried in containers).
    #[test]
    fn which_ffmpeg_writes_the_rotation() {
        for name in ["a.mkv", "b.WEBM", "c.MKV"] {
            for old in [(4, 3), (4, 4), (5, 1), (6, 0)] {
                assert!(!writes_rotation(name, Some(old)), "{name} with {old:?}");
            }
            for new in [(6, 1), (7, 1), (9, 0)] {
                assert!(writes_rotation(name, Some(new)), "{name} with {new:?}");
            }
            assert!(writes_rotation(name, None), "{name} with a build without a number");
        }
        for name in ["a.mp4", "b.MOV", "c.m4v", "d.3gp"] {
            assert!(writes_rotation(name, Some((4, 3))), "{name}");
        }
    }

    /// VR2: an MKV turned with the system's FFmpeg 4.4 and the download on the disk went on with
    /// the system's, which "Automatic" keeps, and failed again: the downloaded one saves it;
    /// before the download, none (the window offers it). Every other case as before.
    #[test]
    fn the_download_turns_what_the_system_cannot() {
        use EngineChoice::{Downloaded as OnlyDownloaded, System as OnlySystem, SystemIfRecent};
        let old = Some((4, 4));
        assert_eq!(source("a.mkv", Source::System, old, SystemIfRecent, true), Some(Source::Downloaded));
        assert_eq!(source("a.webm", Source::System, Some((5, 1)), SystemIfRecent, true), Some(Source::Downloaded));
        assert_eq!(source("a.mkv", Source::System, old, SystemIfRecent, false), None);
        // The system's only: the download would not be used, the system's tries as before.
        assert_eq!(source("a.mkv", Source::System, old, OnlySystem, true), Some(Source::System));
        assert_eq!(source("a.mkv", Source::System, old, OnlySystem, false), Some(Source::System));
        for choice in [SystemIfRecent, OnlyDownloaded, OnlySystem] {
            assert_eq!(source("a.mkv", Source::Downloaded, old, choice, true), Some(Source::Downloaded), "{choice:?}");
            assert_eq!(source("a.mp4", Source::System, old, choice, true), Some(Source::System), "{choice:?}");
            assert_eq!(source("a.mkv", Source::System, Some((6, 1)), choice, true), Some(Source::System), "{choice:?}");
            assert_eq!(source("a.mkv", Source::System, None, choice, false), Some(Source::System), "{choice:?}");
        }
    }

    #[test]
    fn arguments() {
        let a = args("in.mp4", "out.mp4", -90, true, false).join(" ");
        assert!(a.contains("-display_rotation:v:0 -90 -protocol_whitelist file,pipe -i in.mp4 -map 0 -c copy -map_metadata 0 -movflags +use_metadata_tags out.mp4"), "{a}");
        let a = args("in.mp4", "out.mp4", -90, false, true).join(" ");
        assert!(a.contains("-i in.mp4 -map 0 -map -0:d -c copy -metadata:s:v:0 rotate=270 -map_metadata 0"), "{a}");
        // The "rotate" tag takes the same counter-clockwise degrees (FFmpeg 4.4).
        for (rotation, tag) in [(90, "rotate=90 "), (180, "rotate=180 "), (0, "rotate=0 ")] {
            let a = args("in.mp4", "out.mp4", rotation, true, true).join(" ");
            assert!(a.contains(tag), "{rotation}: {a}");
        }
        assert!(!a.contains("display_rotation"), "{a}");
        use crate::transform::Op;
        assert!(turned_by("a.mp4", Op::Cw) && turned_by("a.webm", Op::Half) && !turned_by("a.mp4", Op::FlipH));
        assert!(!turned_by("a.avi", Op::Cw) && !turned_by("a.jpg", Op::Cw) && !turned_by("a.mp3", Op::Cw));
        assert!(holds_rotation("a.MP4") && holds_rotation("b.mov") && holds_rotation("c.webm") && !holds_rotation("d.avi"));
    }

    /// VR1: with an old FFmpeg (no `-display_rotation`) and an MP4 with a data track it refuses,
    /// the old tag was tried only with the data tracks, so Save failed. Every way is tried, the
    /// new option before the old tag, with the data tracks before without.
    #[test]
    fn every_way_is_tried() {
        for data in [true, false] {
            for old in [false, true] {
                assert!(TRIES.contains(&(data, old)), "({data}, {old}) is not tried");
            }
        }
        assert_eq!(TRIES.len(), 4);
        let at = |t: (bool, bool)| TRIES.iter().position(|&x| x == t).unwrap();
        assert!(at((false, false)) < at((true, true)), "the new option first");
        assert!(at((true, true)) < at((false, true)) && at((true, false)) < at((false, false)), "with the data tracks first");
    }

    /// `cargo test video_turn_live -- --ignored --nocapture`: a clip of every container made,
    /// turned by one, two and three quarters, and its rotation read back; those of
    /// `holds_rotation` must keep it, unless `writes_rotation` says this FFmpeg cannot write it
    /// (VR2: MKV and WebM with FFmpeg 4.4 and 5.1), the others are listed.
    #[test]
    #[ignore = "needs FFmpeg"]
    fn video_turn_live() {
        let program = crate::ffmpeg::copier().expect("an FFmpeg");
        let dir = std::env::temp_dir().join(format!("eyecansee-video-turn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let version = if Some(&program) == crate::ffmpeg::downloaded().as_ref() { None } else { crate::ffmpeg::system_version() };
        println!("{program:?}, version {version:?}");
        let mut failed = Vec::new();
        for (name, codec) in [("a.mp4", "libx264"), ("a.mov", "libx264"), ("a.mkv", "libx264"), ("a.webm", "libvpx-vp9")] {
            let input = dir.join(name);
            let make = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", codec, "-shortest", "-metadata", "title=turn test"];
            let a: Vec<String> = make.iter().map(|s| s.to_string()).chain([input.to_string_lossy().into()]).collect();
            crate::ffmpeg::run(&program, &a, |_| {}, &cancel).unwrap();
            for quarters in 1..=3u8 {
                let output = dir.join(format!("turned-{name}"));
                let r = write(&program, &input, &output, quarters, &cancel, |_| {});
                let out = crate::ffmpeg::command(&program).args(["-hide_banner", "-i"]).arg(&output).output().unwrap();
                let text = String::from_utf8_lossy(&out.stderr);
                let got = turned(rotation_of(&text), 0);
                let want = turned(0.0, quarters);
                let ok = r.is_ok() && got == want && text.contains("turn test");
                println!("{name} {quarters}: {r:?}, rotation {got} (wanted {want}), title {}", text.contains("turn test"));
                if ok != (holds_rotation(name) && writes_rotation(name, version)) {
                    failed.push(format!("{name} {quarters}: rotation {got}, wanted {want}"));
                }
                let _ = std::fs::remove_file(&output);
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// `cargo test video_saved_turned_live -- --ignored`: an MP4 and an MKV saved over themselves
    /// turned once, then once more; the original goes into the trash folder, the new one has the
    /// rotation. The MKV with the FFmpeg that writes its rotation (`program`, VR2): with a
    /// system's 4.4 or 5.1, the downloaded one.
    #[test]
    #[ignore = "needs FFmpeg"]
    fn video_saved_turned_live() {
        let copier = crate::ffmpeg::copier().expect("an FFmpeg");
        let dir = std::env::temp_dir().join(format!("eyecansee-video-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        for name in ["v.mp4", "v.mkv"] {
            let program = program(name).expect("an FFmpeg that writes the rotation");
            println!("{name}: {program:?}");
            let clip = dir.join(name);
            let make = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=1", "-c:v", "libx264"];
            let a: Vec<String> = make.iter().map(|s| s.to_string()).chain([clip.to_string_lossy().into()]).collect();
            crate::ffmpeg::run(&copier, &a, |_| {}, &std::sync::atomic::AtomicBool::new(false)).unwrap();
            rt.block_on(replace(&op, name, 1, crate::source::Deletion::TrashFolder)).unwrap();
            assert_eq!(turned(read_rotation(&program, &clip).unwrap(), 0), -90, "{name}");
            assert!(dir.join(crate::trash::TRASH_DIR).join(name).is_file(), "{name}");
            // Once more: from the rotation it has now, upside down.
            rt.block_on(replace(&op, name, 1, crate::source::Deletion::Permanent)).unwrap();
            assert_eq!(turned(read_rotation(&program, &clip).unwrap(), 0), 180, "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
