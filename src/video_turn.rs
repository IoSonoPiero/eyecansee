//! Turning a video as a photo is turned (#125): only the rotation the player reads is changed,
//! nothing is encoded again. In an MP4 or a MOV it is written over at its place in a copy of the
//! file (`mp4::turn_file`), every other byte as it was; of a Matroska or a WebM FFmpeg copies the
//! streams as they are (`-c copy`). Without the interface: the rotation a video has, the new one
//! after quarter turns, which containers hold one, and the arguments of ffmpeg.

use std::path::{Path, PathBuf};

use crate::engine::Source;
use crate::settings::EngineChoice;

mod holes;

/// The containers that hold a rotation, by the file's extension: the display matrix of MP4 and
/// MOV, the projection of Matroska and WebM (written by FFmpeg 8.1, 2026-11-14; `write` checks it
/// on each file, an older FFmpeg may not write it).
pub fn holds_rotation(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "mp4" | "m4v" | "mov" | "3gp" | "mkv" | "webm")
}

/// The containers whose rotation FFmpeg writes, by `-display_rotation` alone: the "rotate" tag of
/// the FFmpegs before it is not read back from Matroska and WebM (FFmpeg 4.4 and 5.1, tried in
/// containers on 2026-12-07: the copy is made, its rotation is 0).
fn needs_display_rotation(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "mkv" | "webm")
}

/// The first FFmpeg tried with `-display_rotation`, which writes the rotation of every container
/// of `holds_rotation` (6.1 of Ubuntu 24.04, 2026-12-07; 4.4 and 5.1 do not know the option).
pub const DISPLAY_ROTATION: (u32, u32) = (6, 1);

/// Whether the video `name` is turned with an FFmpeg of `version` there: an MP4 or a MOV with any,
/// not being turned by it (one is asked for all the same, as before). `None`: a build without a
/// number, taken as recent (as `ffmpeg::MIN_VERSION` takes it).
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
/// -90.00 degrees", "Display Matrix: …" with FFmpeg 9), counter-clockwise in degrees; 0 without
/// one. Only on a line of its own: a title or the file's name may hold the same words (audit N43.3).
pub fn rotation_of(text: &str) -> f64 {
    let rotation = |l: &str| {
        let (what, r) = l.trim_start().split_once(": rotation of ")?;
        matches!(what, "displaymatrix" | "Display Matrix").then(|| r.split_whitespace().next()?.parse::<f64>().ok())?
    };
    text.lines().find_map(rotation).unwrap_or(0.0)
}

/// The rotation after `quarters` clockwise quarter turns, counter-clockwise in degrees as
/// `-display_rotation` takes it, from -90 to 180.
pub fn turned(rotation: f64, quarters: u8) -> i32 {
    let r = (rotation.round() as i32 - 90 * quarters as i32).rem_euclid(360);
    if r > 180 { r - 360 } else { r }
}

/// The DocType of a Matroska or a WebM, as far as `head` holds its EBML header: the element 0x4282, up to
/// its first zero byte. Not the word anywhere in the first bytes: a title may hold it. `None` without one,
/// or when `head` is cut before it: a Matroska then, which takes the tracks of a WebM too.
fn doc_type(head: &[u8]) -> Option<&[u8]> {
    // An EBML number at `at`, an id with its length mark or a size without, and where it ends.
    let number = |at: usize, id: bool| {
        let first = *head.get(at)?;
        let len = first.leading_zeros() as usize + 1;
        let rest = head.get(at + 1..at + len).filter(|_| len <= 8)?;
        let start = if id { first as u64 } else { first as u64 & (0xFF >> len) };
        Some((rest.iter().fold(start, |n, b| n << 8 | *b as u64), at + len))
    };
    let (size, mut at) = number(4, false)?;
    let end = at.saturating_add(usize::try_from(size).unwrap_or(usize::MAX));
    while at < end {
        let (id, size_at) = number(at, true)?;
        let (size, data) = number(size_at, false)?;
        let next = data.checked_add(usize::try_from(size).ok()?)?;
        if id == 0x4282 {
            return head.get(data..next.min(end))?.split(|b| *b == 0).next();
        }
        at = next;
    }
    None
}

/// The extension of the container a video is in, by its first bytes and not by its name (#440):
/// "mkv", "webm", or "mp4" for an MP4 or a MOV, which may start with any of its boxes (`mp4::
/// turn_file` writes nothing over what is not one). `None`: one that holds no rotation (AVI, WMV,
/// FLV, Ogg, MPEG).
fn container(head: &[u8]) -> Option<&'static str> {
    // The packets of an MPEG stream, each with its mark; those of an M2TS after four bytes.
    let packets = |at: usize| head.get(at) == Some(&0x47) && head.get(2 * at + 188) == Some(&0x47);
    match head {
        [0x1A, 0x45, 0xDF, 0xA3, ..] if doc_type(head) == Some(b"webm") => Some("webm"),
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Some("mkv"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', b' ', ..] => None,
        [0x30, 0x26, 0xB2, 0x75, ..] | [b'F', b'L', b'V', ..] | [b'O', b'g', b'g', b'S', ..] | [0, 0, 1, 0xBA | 0xB3, ..] => None,
        _ if packets(0) || packets(4) => None,
        _ => Some("mp4"),
    }
}

/// The arguments of ffmpeg: every stream copied with the new rotation, the metadata kept, each
/// track marked as default or not as it was (`ffmpeg_tracks::marks_kept`).
pub fn args(input: &str, output: &str, rotation: i32) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"].map(String::from).to_vec();
    a.extend(["-display_rotation:v:0".into(), rotation.to_string()]);
    a.extend(crate::ffmpeg::input(input));
    a.extend(["-map", "0"].map(String::from));
    a.extend(crate::ffmpeg_tracks::marks_kept(crate::audio_job::muxer_of(output)).iter().map(|s| s.to_string()));
    a.extend(["-c", "copy", "-map_metadata", "0", "-movflags", "+use_metadata_tags", output].map(String::from));
    a
}

/// The rotation of a local video, read by `ffmpeg -i` (which ends with an error after listing
/// the streams).
fn read_rotation(program: &Path, file: &Path) -> Result<f64, String> {
    let out = crate::ffmpeg::describe(program, file).output().map_err(|e| e.to_string())?;
    Ok(rotation_of(&String::from_utf8_lossy(&out.stderr)))
}

/// The local `input` written into `output` by FFmpeg turned by `quarters` clockwise quarter
/// turns: its rotation read first, then copied with the new one, which the new file must have. In
/// the container of the name `real`: that of `output` may say nothing of it (a hidden file). A damaged
/// Matroska or WebM with more video after the damage is an error: FFmpeg may write it shorter.
pub fn write(program: &Path, input: &Path, (output, real): (&Path, &str), quarters: u8, cancel: &std::sync::atomic::AtomicBool, progress: impl Fn(f32)) -> Result<(), String> {
    crate::ffmpeg::playlist::refused(input)?;
    let rotation = turned(read_rotation(program, input)?, quarters);
    let mut a = args(&input.to_string_lossy(), real, rotation);
    let muxer = crate::audio_job::muxer_of(real);
    a.pop();
    a.extend(["-f", muxer, &output.to_string_lossy()].map(String::from));
    if needs_display_rotation(real) {
        // Before FFmpeg, which finds then what was read in memory: together they took no longer (VIDPEZ).
        let hole = holes::video_after_one(input);
        if !matches!(hole, Ok(None)) {
            log!("{input:?} not turned, damaged and with video after it: {hole:?}");
            return Err(crate::fault::said(crate::fault::JOB_UNREADABLE, ""));
        }
    }
    log!("ffmpeg {a:?}");
    crate::ffmpeg::run_over(program, &a, &progress, cancel)?;
    let got = read_rotation(program, output)?;
    if turned(got, 0) == rotation { Ok(()) } else { Err(format!("rotation {got} written, {rotation} wanted")) }
}

/// The temporary file `what` ("in" for the copy of a video of a phone or a server, "out" for the
/// new one) of the video `name`: new and private, with only its extension (`ffmpeg_files::temp`).
fn temp(what: &str, name: &str) -> std::io::Result<std::path::PathBuf> {
    crate::ffmpeg_files::temp(&format!("turn-{what}"), name)
}

/// The video `path` of `op` saved over itself turned by `quarters` clockwise quarter turns, the
/// original going as `how` says (as a photo's Save). It stays in the container it is in, whatever
/// its name says (`container`). The new one is written beside the original, once: the folder of the
/// temporary files may be in memory, or on a disk without room for it (audit N01.1). Of a phone, of
/// a server and on a USB stick (`through_this_computer`, CONVSYN) into a temporary file, then sent
/// into place. At any error nothing has been written over the original.
pub(crate) async fn replace(op: &crate::source::Store, path: &str, quarters: u8, how: crate::source::Deletion) -> Result<(), crate::source::Error> {
    let name = crate::source::name(path);
    if !holds_rotation(name) {
        return Err((NO_ROTATION, name.to_string()));
    }
    let seen = crate::replace::seen::Seen::of(op, path).await;
    let Some(real) = container(&crate::inside::head(op, path).await?) else { return Err((NO_ROTATION, name.to_string())) };
    // FFmpeg writes the container of this extension.
    let real = format!("video.{real}");
    let write = |to: PathBuf| {
        let real = &real;
        async move { if needs_display_rotation(real) { by_ffmpeg(op, path, real, &to, quarters).await } else { turned_copy(op, path, &to, quarters).await } }
    };
    let dir = crate::source::parent(path);
    if op.local_file(path).is_some() && !crate::ffmpeg_files::through_this_computer(op, path, (op, &dir)).await {
        return crate::replace::replace_written(op, path, write, how, &seen).await;
    }
    let output = temp("out", &real).map_err(|e| ("error-detail", e.to_string()))?;
    let r = match write(output.clone()).await {
        Ok(()) => crate::replace::replace_with_file(op, path, &output, how, &seen).await,
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&output);
    r
}

/// The MP4 or MOV `path` copied into `output`, and the rotation of the copy changed.
async fn turned_copy(op: &crate::source::Store, path: &str, output: &Path, quarters: u8) -> Result<(), crate::source::Error> {
    let (name, local) = (crate::source::name(path), op.local_to_read(path));
    if local.is_none() {
        crate::batch::download(op, path, output, || false, |_| {}).await.map_err(|e| ("error-detail", e.to_string()))?;
    }
    let (output, from) = (output.to_path_buf(), local.clone());
    let turn = move || {
        let mut copy = std::fs::File::options().read(true).write(true).open(&output)?;
        if let Some(file) = local {
            let mut file = std::fs::File::open(file)?;
            let size = file.metadata()?.len();
            copy_all(&mut file, size, &mut copy)?;
        }
        crate::mp4::turn_file(&mut copy, quarters)
    };
    match tokio::task::spawn_blocking(turn).await.unwrap_or_else(|e| Err(std::io::Error::other(e))) {
        Ok(true) => Ok(()),
        Ok(false) => Err(crate::ffmpeg_files::failed(name, crate::fault::JOB_UNREADABLE.to_string())),
        Err(e) => {
            let e = match &from {
                Some(from) => crate::stick::told_aside(from, e.to_string()).await,
                None => e.to_string(),
            };
            Err(crate::ffmpeg_files::failed(name, e))
        }
    }
}

/// The `size` bytes of `from` copied into `to`: fewer, without an error, is one (the disk gone).
fn copy_all(from: &mut impl std::io::Read, size: u64, to: &mut impl std::io::Write) -> std::io::Result<()> {
    if std::io::copy(from, to)? < size { Err(std::io::ErrorKind::UnexpectedEof.into()) } else { Ok(()) }
}

/// The Matroska or WebM `path`, whose right name is `real`, written into `output` by FFmpeg
/// (`write`), copied here first from a phone or a server.
async fn by_ffmpeg(op: &crate::source::Store, path: &str, real: &str, output: &Path, quarters: u8) -> Result<(), crate::source::Error> {
    let name = crate::source::name(path);
    // Where none can write its rotation, the one that copies tries, as before (VR2).
    let Some(program) = program(real).or_else(crate::ffmpeg::copier) else { return Err((crate::batch::SKIP_VIDEO, name.to_string())) };
    let input = match op.local_to_read(path) {
        Some(file) => (file, false),
        None => {
            let file = temp("in", real).map_err(|e| ("error-detail", e.to_string()))?;
            if let Err(e) = crate::batch::download(op, path, &file, || false, |_| {}).await {
                let _ = std::fs::remove_file(&file);
                return Err(("error-detail", e.to_string()));
            }
            (file, true)
        }
    };
    let (from, to, real) = (input.0.clone(), output.to_path_buf(), real.to_string());
    let cancel = std::sync::atomic::AtomicBool::new(false);
    // The disk of the original unplugged as FFmpeg read it, which it may take for a success (VIDTRO).
    let work = move || write(&program, &from, (&to, &real), quarters, &cancel, |_| {}).map_err(|e| crate::stick::told(&from, e));
    let written = tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(e.to_string()));
    if input.1 {
        let _ = std::fs::remove_file(&input.0);
    }
    written.map_err(|e| crate::ffmpeg_files::failed(name, e))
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

    /// A video that ends before its size, its disk gone without an error, is not taken for whole: it
    /// would go in place of the original (audit V30.d1).
    #[test]
    fn copy_cut_short() {
        let mut to = Vec::new();
        assert!(copy_all(&mut &b"made-up video"[..], 13, &mut to).is_ok() && to == b"made-up video");
        assert_eq!(copy_all(&mut &b"made-up"[..], 13, &mut Vec::new()).map_err(|e| e.kind()), Err(std::io::ErrorKind::UnexpectedEof));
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

    /// Audit N43.3: the words of a file's name or title are not its rotation; made-up output of
    /// `ffmpeg -i`.
    #[test]
    fn rotation_not_read_from_a_title() {
        let titled = "Input #0, matroska,webm, from 'rotation of 90 made up.mkv':\n  Metadata:\n    title           : rotation of 90, a made-up title\n  Stream #0:0: Video: h264\n";
        assert_eq!(rotation_of(titled), 0.0);
        // As FFmpeg 9 writes it, and as the older ones.
        for named in ["Display Matrix", "displaymatrix"] {
            assert_eq!(rotation_of(&format!("{titled}    Side data:\n      {named}: rotation of -90.00 degrees\n")), -90.0, "{named}");
        }
    }

    /// Audit N01.1: a video of this computer saved turned is written once, beside itself: here the
    /// folder of the temporary files, in memory on Fedora, takes none. An MP4 made up, and an MKV
    /// with an FFmpeg made up, which gives back the file and says it turned.
    #[cfg(unix)]
    #[test]
    fn a_video_of_this_computer_is_written_once() {
        use crate::source::Deletion;
        const FAKE: &str = r#"prev=
for a; do [ "$prev" = -i ] && input=$a; prev=$a; last=$a; done
case "$*" in
-decoders) echo 'ffmpeg version 9.0 made-up' >&2; printf ' ------\n V..... h264 made-up\n V..... hevc made-up\n' ;;
*-display_rotation*) cat "$input" > "$last" ;;
*.eyecansee-new*) echo 'displaymatrix: rotation of -90.00 degrees' >&2; exit 1 ;;
*) echo 'no rotation' >&2; exit 1 ;;
esac"#;
        if crate::audit_family_1::own_folder_with_ffmpeg("video_turn::tests::a_video_of_this_computer_is_written_once", FAKE) {
            return;
        }
        let dir = crate::audit_family_1::folder("written-once", &[]);
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        // Of this run alone (`guard`, asked by `folder`). A file in its place: the cache of the tests
        // would make the folder again.
        let temp = std::env::temp_dir();
        std::fs::remove_dir_all(&temp).unwrap();
        std::fs::write(&temp, b"no folder").unwrap();
        assert!(super::temp("out", "a.mkv").is_err(), "a temporary file made all the same");
        let mkv = [&b"\x1A\x45\xDF\xA3\x9F\x42\x82\x88matroska"[..], &[7; 4000]].concat();
        for (name, was) in [("a.mp4", crate::mp4::tests::video(160, 90)), ("b.mkv", mkv)] {
            std::fs::write(dir.join(name), &was).unwrap();
            let saved = rt.block_on(replace(&op, name, 1, Deletion::TrashFolder));
            assert_eq!(saved, Ok(()), "{name}");
            assert!(std::fs::read(dir.join(crate::trash::TRASH_DIR).join(name)).unwrap() == was, "{name}: the original changed");
            assert_eq!(std::fs::read(dir.join(name)).unwrap() == was, name == "b.mkv", "{name}: turned or not");
            let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().contains(".eyecansee-")).collect();
            assert!(left.is_empty(), "{name}: left {left:?}");
        }
    }

    /// VR2: MP4 and MOV are turned whatever the FFmpeg; Matroska and WebM only by the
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
        let a = args("in.mkv", "out.mkv", -90).join(" ");
        assert!(a.contains("-display_rotation:v:0 -90 -protocol_whitelist file,pipe -i in.mkv -map 0 -disposition +0 -default_mode passthrough -c copy -map_metadata 0 -movflags +use_metadata_tags out.mkv"), "{a}");
        use crate::transform::Op;
        assert!(turned_by("a.mp4", Op::Cw) && turned_by("a.webm", Op::Half) && !turned_by("a.mp4", Op::FlipH));
        assert!(!turned_by("a.avi", Op::Cw) && !turned_by("a.jpg", Op::Cw) && !turned_by("a.mp3", Op::Cw));
        assert!(holds_rotation("a.MP4") && holds_rotation("b.mov") && holds_rotation("c.webm") && !holds_rotation("d.avi"));
    }

    /// The streams of a local file as `ffmpeg -i` lists them, without their figures: the kind, the
    /// codec and the label ("Data: none (mett"), and the container.
    fn streams(file: &Path) -> Vec<String> {
        let out = std::process::Command::new("ffmpeg").args(["-hide_banner", "-i"]).arg(file).output().unwrap();
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        let kinds = ["Video: ", "Audio: ", "Subtitle: ", "Data: ", "Attachment: "];
        let stream = |l: &str| kinds.iter().find_map(|k| l.find(k)).map(|at| l[at..].split([',', '/']).next().unwrap_or_default().trim().to_string());
        let input = text.lines().find(|l| l.starts_with("Input #0")).map(|l| l.split(", from").next().unwrap_or_default().to_string());
        input.into_iter().chain(text.lines().filter(|l| l.contains("Stream #")).filter_map(stream)).collect()
    }

    /// A folder of its own with the clip `name` of 64 × 32 that `ffmpeg` makes with `more` (its
    /// inputs and how it copies them), and the store on it. `None`: skipped, without FFmpeg.
    fn clip(name: &str, more: &[&str]) -> Option<(std::path::PathBuf, crate::source::Store)> {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264"]) {
            crate::test_skip::skip(&why);
            return None;
        }
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("eyecansee-video-tracks-{}-{}", std::process::id(), MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("words.srt"), "1\n00:00:00,000 --> 00:00:00,900\nhello\n").unwrap();
        std::fs::write(dir.join("made-up.ttf"), "not a font").unwrap();
        let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1"]).args(more).args(["-c:v", "libx264", name]).status();
        assert!(made.unwrap().success());
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        Some((dir, op))
    }

    /// `file` with the label of its timecode track changed into `label`, one FFmpeg does not know.
    fn relabelled(file: &Path, label: &[u8; 4]) {
        let mut b = std::fs::read(file).unwrap();
        let handler = b.windows(16).rposition(|w| w.starts_with(b"hdlr") && w.ends_with(b"tmcd")).unwrap() + 12;
        b[handler..handler + 4].copy_from_slice(b"meta");
        let entry = b.windows(4).rposition(|w| w == b"stsd").unwrap() + 16;
        assert_eq!(b[entry..entry + 4], *b"tmcd");
        b[entry..entry + 4].copy_from_slice(label);
        std::fs::write(file, b).unwrap();
    }

    /// Turned from the grid or the viewer, an MP4 lost in silence the data tracks FFmpeg does not
    /// know (it refuses them, and the second try left them out), and those of a MOV their label.
    /// Now nothing but the matrix changes, and the original goes whole where it should.
    #[test]
    fn data_tracks_kept() {
        for name in ["a.mp4", "a.mov"] {
            for label in [b"mett", b"camm", b"rtmd"] {
                let Some((dir, op)) = clip(name, &["-timecode", "01:00:00:00"]) else { return };
                let file = dir.join(name);
                relabelled(&file, label);
                let (before, was) = (streams(&file), std::fs::read(&file).unwrap());
                assert!(before.iter().any(|s| s.contains(std::str::from_utf8(label).unwrap())), "{before:?}");
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(replace(&op, name, 1, crate::source::Deletion::TrashFolder)).unwrap();
                assert_eq!(streams(&file), before, "{name}");
                assert_eq!(turned(read_rotation(Path::new("ffmpeg"), &file).unwrap(), 0), -90, "{name}");
                let now = std::fs::read(&file).unwrap();
                assert!(now.len() == was.len() && now.iter().zip(&was).filter(|(a, b)| a != b).count() <= 16, "{name}");
                assert!(std::fs::read(dir.join(crate::trash::TRASH_DIR).join(name)).unwrap() == was, "the original changed");
                for _ in 0..3 {
                    rt.block_on(replace(&op, name, 1, crate::source::Deletion::Permanent)).unwrap();
                }
                assert!(std::fs::read(&file).unwrap() == was, "{name}: four quarters");
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }
    }

    /// A cover in a track of its own, played or not, stays upright, as FFmpeg left it: one rotation
    /// alone in the file, the video's.
    #[test]
    fn covers_left_upright() {
        for name in ["a.mp4", "a.mov"] {
            for played in ["0", "default"] {
                let more = ["-f", "lavfi", "-i", "color=red:size=64x32", "-map", "0", "-map", "1", "-frames:v:1", "1", "-disposition:v:1", played];
                let Some((dir, op)) = clip(name, &more) else { return };
                let before = streams(&dir.join(name));
                assert_eq!(before.iter().filter(|s| s.starts_with("Video")).count(), 2, "{before:?}");
                tokio::runtime::Runtime::new().unwrap().block_on(replace(&op, name, 1, crate::source::Deletion::Permanent)).unwrap();
                let out = crate::ffmpeg::describe(Path::new("ffmpeg"), &dir.join(name)).output().unwrap();
                let text = String::from_utf8_lossy(&out.stderr).into_owned();
                assert_eq!((streams(&dir.join(name)), text.matches("rotation of -90").count(), text.matches("rotation of").count()), (before, 1, 1), "{name}, {played}: {text}");
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }
    }

    /// A Matroska with subtitles and an attachment keeps them, through FFmpeg; one too old to turn it
    /// says so.
    #[test]
    fn matroska_tracks_kept() {
        let more = ["-i", "words.srt", "-attach", "made-up.ttf", "-metadata:s:t", "mimetype=application/x-truetype-font", "-c:s", "srt"];
        let Some((dir, op)) = clip("a.mkv", &more) else { return };
        let file = dir.join("a.mkv");
        let before = streams(&file);
        assert!(["Subtitle", "Attachment"].iter().all(|k| before.iter().any(|s| s.starts_with(k))), "{before:?}");
        let written = write(Path::new("ffmpeg"), &file, (&dir.join("b.mkv"), "b.mkv"), 1, &std::sync::atomic::AtomicBool::new(false), |_| {});
        drop(op);
        if crate::test_skip::ffmpeg_turns("a.mkv") {
            assert_eq!((written, streams(&dir.join("b.mkv"))), (Ok(()), before));
        } else {
            assert!(written.is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// VIDPEZ: of an MKV or a WebM with a piece of 0xFF in the middle, as an erased sector of a stick gives,
    /// FFmpeg says nothing and writes a shorter one, which took the original's place. Now Save refuses it,
    /// the original as it was and nothing else left. The control: the sound one is saved.
    #[test]
    fn a_video_with_a_hole_is_not_saved_shorter() {
        if crate::test_skip::run_with_recent_ffmpeg("video_turn::tests::a_video_with_a_hole_is_not_saved_shorter") {
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libvpx"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let Some((dir, op)) = clip("plain.mkv", &[]) else { return };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let save = |name: &str| rt.block_on(replace(&op, name, 1, crate::source::Deletion::Permanent));
        for (name, how) in [("a.mkv", "-c copy -cluster_time_limit 200"), ("live.mkv", "-c copy -cluster_time_limit 200 -live 1"), ("a.webm", "-c:v libvpx -cluster_time_limit 200")] {
            let file = dir.join(name);
            let made = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(dir.join("plain.mkv")).args(how.split(' ')).arg(&file).status();
            assert!(made.unwrap().success(), "{name}");
            let sound = std::fs::read(&file).unwrap();
            let mut damaged = sound.clone();
            damaged[sound.len() / 2..sound.len() * 5 / 8].fill(0xFF);
            std::fs::write(&file, &damaged).unwrap();
            let files = || std::fs::read_dir(&dir).unwrap().count();
            let before = files();
            let saved = save(name);
            assert_eq!(saved, Err(("batch-failed", format!("{name}: batch-failed-unreadable\u{1}"))));
            assert!(std::fs::read(&file).unwrap() == damaged, "{name}: the original changed");
            assert_eq!(files(), before, "{name}: something else left");
            std::fs::write(&file, &sound).unwrap();
            assert_eq!(save(name), Ok(()), "{name}, sound");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// SUBDEF (#442): turned from the grid or the viewer, an MKV or a WebM with two audio or two
    /// subtitle tracks and none marked as default came out with the first one marked, in place of
    /// the original. Every track stays with its language, its title and its marks, also one marked
    /// that is not the first, and the attachment; the original goes whole where it should. One FFmpeg
    /// cannot read stays as it is.
    #[test]
    fn marks_kept_when_turned() {
        // One too old to turn an MKV writes nothing: `matroska_tracks_kept`.
        if crate::test_skip::run_with_recent_ffmpeg("video_turn::tests::marks_kept_when_turned") {
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["aac", "srt", "libvpx", "libopus", "webvtt"]) {
            crate::test_skip::skip(&why);
            return;
        }
        // The tracks as FFmpeg tells them: the kind, the codec, the language and the marks of each,
        // the made-up title and the attachment.
        let told = |file: &Path| -> Vec<String> {
            let out = crate::ffmpeg::describe(Path::new("ffmpeg"), file).output().unwrap();
            let text = String::from_utf8_lossy(&out.stderr).into_owned();
            let marks = |l: &str| ["(default)", "(forced)"].into_iter().filter(|m| l.contains(m)).collect::<String>();
            let track = |l: &str| l.trim().split([',', '/']).next().unwrap_or_default().replace("(default)", "").replace("(forced)", "").trim().to_string() + &marks(l);
            text.lines().filter(|l| l.contains("Stream #") || l.contains("ade-up")).filter(|l| !l.starts_with("Input")).map(track).collect()
        };
        let Some((dir, op)) = clip("plain.mkv", &[]) else { return };
        let ffmpeg = |args: &[&str]| assert!(std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y"]).args(args).status().unwrap().success(), "{args:?}");
        let sounds = ["-i", "plain.mkv", "-f", "lavfi", "-i", "sine=duration=1", "-f", "lavfi", "-i", "sine=880:duration=1", "-i", "words.srt", "-i", "words.srt", "-map", "0", "-map", "1", "-map", "2", "-map", "3", "-map", "4", "-default_mode", "passthrough"];
        let named = ["-metadata:s:a:0", "language=ita", "-metadata:s:a:1", "language=eng", "-metadata:s:s:0", "language=ita", "-metadata:s:s:1", "language=eng", "-metadata:s:a:1", "title=Made-up title"];
        let attached = ["-c:v", "copy", "-c:a", "aac", "-c:s", "srt", "-attach", "made-up.ttf", "-metadata:s:t", "mimetype=application/x-truetype-font"];
        let web = ["-c:v", "libvpx", "-c:a", "libopus", "-c:s", "webvtt"];
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut wrong = Vec::new();
        for (name, codecs, tracks) in [("a.mkv", &attached[..], 6), ("a.webm", &web[..], 5)] {
            for marks in [["0", "0", "0", "0"], ["0", "default", "0", "default+forced"]] {
                let marked: Vec<String> = ["a:0", "a:1", "s:0", "s:1"].into_iter().zip(marks).flat_map(|(t, m)| [format!("-disposition:{t}"), m.to_string()]).collect();
                ffmpeg(&[&sounds[..], &named, codecs, &marked.iter().map(String::as_str).collect::<Vec<_>>(), &[name]].concat());
                let file = dir.join(name);
                let (before, was) = (told(&file), std::fs::read(&file).unwrap());
                let on = marks.iter().filter(|m| m.contains("default")).count();
                assert_eq!((before.iter().filter(|l| l.contains("Stream #")).count(), before.iter().filter(|l| l.contains("(default)")).count()), (tracks, on), "{name}: {before:?}");
                assert!(before.iter().any(|l| l.contains("Made-up title")), "{name}: {before:?}");
                rt.block_on(replace(&op, name, 1, crate::source::Deletion::TrashFolder)).unwrap();
                assert_eq!(turned(read_rotation(Path::new("ffmpeg"), &file).unwrap(), 0), -90, "{name}");
                let trashed = dir.join(crate::trash::TRASH_DIR);
                assert!(std::fs::read(trashed.join(name)).unwrap() == was, "{name}: the original changed");
                std::fs::remove_dir_all(&trashed).unwrap();
                if told(&file) != before {
                    wrong.push(format!("{name}, {marks:?}:\n  {before:?}\n  {:?}", told(&file)));
                }
            }
        }
        std::fs::write(dir.join("b.mkv"), b"\x1A\x45\xDF\xA3 made-up, not a video").unwrap();
        let damaged = rt.block_on(replace(&op, "b.mkv", 1, crate::source::Deletion::Permanent));
        let left = std::fs::read(dir.join("b.mkv")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(damaged.is_err() && left == b"\x1A\x45\xDF\xA3 made-up, not a video", "{damaged:?}");
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// VIDTRO: an MKV or a WebM saved turned while it can no longer be read half way, its folder still
    /// there: FFmpeg ends with 0 and the new file, cut, has the rotation asked, and it took the place of
    /// the original. Now the original stays where it was, whole, however it would have gone, and
    /// nothing else is left. The control: the same FFmpeg that reads it all saves it. VIDMOT: also for a
    /// reason that may be of a damaged file, the original being there to be read. D453: and for a damaged
    /// one, whose new file, shorter, took its place.
    #[cfg(unix)]
    #[test]
    fn an_original_not_read_to_its_end_stays() {
        use crate::source::Deletion;
        // Stands for FFmpeg: its version and decoders, the rotation of a file (that asked for a new one),
        // and the copy, of half the file when its name says so.
        const FAKE: &str = r#"prev=
for a; do [ "$prev" = -i ] && input=$a; prev=$a; last=$a; done
case "$*" in
-decoders) echo 'ffmpeg version 9.0 made-up' >&2; printf ' ------\n V..... h264 made-up\n V..... hevc made-up\n' ;;
*-display_rotation*)
    case "$input" in
    */cut.*) head -c 1000 "$input" > "$last"; echo '[in#0/matroska,webm @ 0x5] Error during demuxing: Input/output error' >&2 ;;
    */damaged.*) head -c 1000 "$input" > "$last"; echo '[in#0/matroska,webm @ 0x5] Error during demuxing: Cannot allocate memory' >&2 ;;
    */unsure.*) head -c 1000 "$input" > "$last"; echo '[in#0/matroska,webm @ 0x5] Error during demuxing: Invalid argument' >&2 ;;
    *) cat "$input" > "$last" ;;
    esac ;;
*-turn-out-*|*.eyecansee-new*) echo 'displaymatrix: rotation of -90.00 degrees' >&2; exit 1 ;;
*) echo 'no rotation' >&2; exit 1 ;;
esac"#;
        if crate::audit_family_1::own_folder_with_ffmpeg("video_turn::tests::an_original_not_read_to_its_end_stays", FAKE) {
            return;
        }
        let dir = crate::audit_family_1::folder("not-read-to-its-end", &[]);
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = |dir: &Path| std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        let video = |mark: &[u8]| [&b"\x1A\x45\xDF\xA3\x9F\x42\x82"[..], mark, &[7; 4000]].concat();
        let (mkv, webm) = (&b"\x88matroska"[..], &b"\x84webm"[..]);
        for (name, mark) in [("cut.mkv", mkv), ("cut.webm", webm), ("unsure.mkv", mkv), ("damaged.mkv", mkv), ("damaged.webm", webm)] {
            for how in [Deletion::TrashFolder, Deletion::Permanent] {
                std::fs::write(dir.join(name), video(mark)).unwrap();
                let saved = rt.block_on(replace(&op, name, 1, how));
                assert_eq!(names(&dir), [name], "{name}: something else left, or the original gone");
                assert!(std::fs::read(dir.join(name)).unwrap() == video(mark), "{name}: the original is no longer whole");
                assert_eq!(saved, Err(("batch-failed", format!("{name}: batch-failed-unreadable\u{1}"))));
                std::fs::remove_file(dir.join(name)).unwrap();
            }
        }
        assert!(names(&std::env::temp_dir()).iter().all(|n| !n.contains("-turn-out-")), "the new file left");
        std::fs::write(dir.join("whole.mkv"), video(mkv)).unwrap();
        rt.block_on(replace(&op, "whole.mkv", 1, Deletion::TrashFolder)).unwrap();
        assert!(dir.join(crate::trash::TRASH_DIR).join("whole.mkv").is_file(), "the made-up FFmpeg saves nothing: the rest proves nothing");
        // Its disk pulled out, the folder still answering, as on Windows for a moment: said of the disk.
        std::fs::write(dir.join("cut.mkv"), video(mkv)).unwrap();
        crate::stick::pretend::pull(&dir);
        std::fs::remove_file(&dir).unwrap();
        std::fs::rename(dir.with_extension("away"), &dir).unwrap();
        let saved = rt.block_on(replace(&op, "cut.mkv", 1, Deletion::TrashFolder));
        assert_eq!(saved, Err(("batch-failed", "cut.mkv: fault-unplugged-brief\u{1}".to_string())));
        assert!(std::fs::read(dir.join("cut.mkv")).unwrap() == video(mkv), "the original is no longer whole");
    }

    /// Piero, 12/12 (#440): a video under the name of another format keeps its own container, its
    /// name and every track; FFmpeg wrote the container of the name. An AVI called ".mp4", which
    /// holds no rotation, is not written over.
    #[test]
    fn wrong_names_keep_their_container() {
        let subtitles = ["-i", "words.srt", "-attach", "made-up.ttf", "-metadata:s:t", "mimetype=application/x-truetype-font", "-c:s", "srt"];
        let rt = tokio::runtime::Runtime::new().unwrap();
        let cases: [(&str, &str, &[&str], usize); 4] = [("a.mkv", "a.mp4", &subtitles, 3), ("a.mp4", "a.mkv", &["-i", "words.srt", "-c:s", "mov_text"], 2), ("a.mp4", "b.mkv", &["-timecode", "01:00:00:00"], 2), ("a.mov", "c.mkv", &["-timecode", "01:00:00:00"], 2)];
        for (made, called, more, tracks) in cases {
            let Some((dir, op)) = clip(made, more) else { return };
            if more.contains(&"-timecode") {
                relabelled(&dir.join(made), b"mett");
            }
            let before = streams(&dir.join(made));
            assert_eq!(before.len(), tracks + 1, "{made}: {before:?}");
            let file = dir.join(called);
            std::fs::rename(dir.join(made), &file).unwrap();
            let bytes = std::fs::read(&file).unwrap();
            let saved = rt.block_on(replace(&op, called, 1, crate::source::Deletion::Permanent));
            // An FFmpeg too old for this container: an error, the original as it was.
            if !crate::test_skip::ffmpeg_turns(made) {
                assert!(saved.is_err() && std::fs::read(&file).unwrap() == bytes, "{made} called {called}");
                std::fs::remove_dir_all(&dir).unwrap();
                continue;
            }
            saved.unwrap();
            assert_eq!(streams(&file), before, "{made} called {called}");
            assert_eq!(turned(read_rotation(Path::new("ffmpeg"), &file).unwrap(), 0), -90, "{made} called {called}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let Some((dir, op)) = clip("a.avi", &[]) else { return };
        std::fs::rename(dir.join("a.avi"), dir.join("a.mp4")).unwrap();
        let was = std::fs::read(dir.join("a.mp4")).unwrap();
        assert_eq!(rt.block_on(replace(&op, "a.mp4", 1, crate::source::Deletion::Permanent)), Err((NO_ROTATION, "a.mp4".to_string())));
        assert!(std::fs::read(dir.join("a.mp4")).unwrap() == was);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The containers without a rotation, by their first bytes; anything else is an MP4 to look into.
    #[test]
    fn containers_told_by_content() {
        let stream = |at: usize| (0..256).map(|i| if i % (188 + at) == at { 0x47 } else { 0 }).collect::<Vec<u8>>();
        let without: [&[u8]; 7] = [b"RIFF\x10\0\0\0AVI LIST", &[0x30, 0x26, 0xB2, 0x75, 0x8E], b"FLV\x01", b"OggS\0", &[0, 0, 1, 0xBA, 0x44], &stream(0), &stream(4)];
        for head in without {
            assert_eq!(container(head), None, "{head:?}");
        }
        // One that starts with its media, its size beginning as the packets of a stream do.
        for head in [&b"\0\0\0\x18ftypmp42"[..], b"\x47\0\0\x10mdat", b"\0\0\0\x08wide", b""] {
            assert_eq!(container(head), Some("mp4"), "{head:?}");
        }
    }

    /// D456: a Matroska or a WebM by what its EBML header says it is, not by the word "webm" anywhere in the
    /// first bytes: a title may hold it.
    #[test]
    fn matroska_told_by_its_header() {
        let start = b"\x1A\x45\xDF\xA3";
        let rest = b"\x42\x87\x81\x04\x42\x85\x81\x02\x18\x53\x80\x67\x01\0\0\0\0\0\0\x20webm webm";
        let with = |size: &[u8], inside: &[u8]| [&start[..], size, inside, &rest[..]].concat();
        let webm: [(&str, Vec<u8>); 9] = [
            ("as the tests had it, cut after the word", b"\x1A\x45\xDF\xA3\x9F\x42\x82\x84webm".to_vec()),
            ("as FFmpeg writes it", with(b"\x9F", b"\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08\x42\x82\x84webm")),
            ("the size of the header in eight bytes", with(b"\x01\0\0\0\0\0\0\x1F", b"\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08\x42\x82\x84webm")),
            ("the size of the header unknown", with(b"\xFF", b"\x42\x86\x81\x01\x42\x82\x84webm")),
            ("zero bytes after the word", with(b"\xA3", b"\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08\x42\x82\x88webm\0\0\0\0")),
            ("the size of the word in two bytes", with(b"\xA0", b"\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08\x42\x82\x40\x04webm")),
            ("a long header: a Void of 150 bytes and a CRC before the word", with(b"\x40\xBE", &[&b"\xBF\x84\x01\x02\x03\x04\xEC\x40\x96"[..], &[0; 150], b"\x42\x86\x81\x01\x42\x82\x84webm"].concat())),
            ("the word first", with(b"\x9F", b"\x42\x82\x84webm\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08")),
            ("the header cut right after the word", b"\x1A\x45\xDF\xA3\xA3\x42\x86\x81\x01\x42\x82\x84webm".to_vec()),
        ];
        for (what, head) in &webm {
            assert_eq!(container(head), Some("webm"), "{what}");
        }
        let mkv: [(&str, Vec<u8>); 12] = [
            ("matroska, webm in what follows", with(b"\xA3", b"\x42\x86\x81\x01\x42\xF7\x81\x01\x42\xF2\x81\x04\x42\xF3\x81\x08\x42\x82\x88matroska")),
            ("matroska cut", b"\x1A\x45\xDF\xA3\x9F\x42\x82\x88matroska".to_vec()),
            ("no word in the header, webm after it", with(b"\x84", b"\x42\x86\x81\x01")),
            ("webm in another element of the header", with(b"\x8B", b"\x42\x86\x81\x01\x42\x99\x84webm")),
            ("the bytes of the id inside another element", with(b"\x8D", b"\x42\x99\x8Amatro\x42\x82\x84web")),
            ("another word that starts the same", with(b"\x88", b"\x42\x82\x85webmx")),
            ("capitals", with(b"\x87", b"\x42\x82\x84WEBM")),
            ("only the mark", start.to_vec()),
            ("not a video", b"\x1A\x45\xDF\xA3 made-up, not a video".to_vec()),
            ("the word past the first bytes", with(b"\x41\x10", &[&b"\xEC\x41\x00"[..], &[0; 256], b"\x42\x82\x84webm"].concat())[..256].to_vec()),
            ("a size past the file", with(b"\x9F", b"\x42\x86\x01\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x42\x82\x84webm")),
            ("the word cut half way", b"\x1A\x45\xDF\xA3\x9F\x42\x82\x84we".to_vec()),
        ];
        for (what, head) in &mkv {
            assert_eq!(container(head), Some("mkv"), "{what}");
        }
        // Every start of each, and bytes that are no header: never a panic.
        for (_, head) in webm.iter().chain(&mkv) {
            for end in 0..head.len() {
                let _ = container(&head[..end]);
            }
        }
        for b in 0..=255u8 {
            for n in 0..12 {
                let _ = container(&[&start[..], &vec![b; n]].concat());
            }
        }
    }

    /// D456: an MKV of H.264 with "webm" at the start of its title was taken for a WebM, which FFmpeg does
    /// not write with H.264: it was not saved turned. A WebM with "matroska" there stays a WebM.
    #[test]
    fn a_title_with_the_word_webm() {
        if crate::test_skip::run_with_recent_ffmpeg("video_turn::tests::a_title_with_the_word_webm") {
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libvpx"]) {
            crate::test_skip::skip(&why);
            return;
        }
        let Some((dir, op)) = clip("a.mkv", &["-metadata", "title=webm, a made-up title"]) else { return };
        let web = ["-v", "error", "-y", "-i", "a.mkv", "-c:v", "libvpx", "-metadata", "title=matroska, a made-up title", "a.webm"];
        assert!(std::process::Command::new("ffmpeg").current_dir(&dir).args(web).status().unwrap().success());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let first = |file: &Path| std::fs::read(file).unwrap()[..256].to_vec();
        for (name, word, real) in [("a.mkv", &b"webm"[..], "mkv"), ("a.webm", b"matroska", "webm")] {
            let file = dir.join(name);
            assert!(first(&file).windows(word.len()).any(|w| w == word), "{name}: the word is not in its first bytes, this proves nothing");
            let before = streams(&file);
            rt.block_on(replace(&op, name, 1, crate::source::Deletion::Permanent)).unwrap();
            assert_eq!((streams(&file), container(&first(&file))), (before, Some(real)), "{name}");
            assert_eq!(turned(read_rotation(Path::new("ffmpeg"), &file).unwrap(), 0), -90, "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A video only its owner can read, turned and saved: only its owner can read the new one, also under its
    /// hidden name, whole or half written (audit 0.80.0, N01.1). An MP4, and an MKV through FFmpeg.
    #[cfg(unix)]
    #[test]
    fn a_private_video_stays_private() {
        use std::os::unix::fs::PermissionsExt;
        if crate::test_skip::run_with_recent_ffmpeg("video_turn::tests::a_private_video_stays_private") {
            return;
        }
        let Some((dir, op)) = clip("private-turned.mkv", &[]) else { return };
        std::fs::write(dir.join("private-turned.mp4"), crate::mp4::tests::video(160, 90)).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mode = |file: &Path| format!("{:o}", std::fs::metadata(file).unwrap().permissions().mode() & 0o7777);
        let mut modes = Vec::new();
        for name in ["private-turned.mp4", "private-turned.mkv"] {
            let file = dir.join(name);
            assert_ne!(mode(&file), "600", "any new file is private here: this proves nothing");
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
            let was = std::fs::read(&file).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let new = file.with_file_name(crate::source::save_names(name).0);
            crate::replace::seen::meanwhile::once(name, move || tx.send(std::fs::metadata(new).unwrap().permissions().mode() & 0o7777).unwrap());
            rt.block_on(replace(&op, name, 1, crate::source::Deletion::TrashFolder)).unwrap();
            assert!(std::fs::read(&file).unwrap() != was, "{name}: not turned");
            modes.push((name, format!("{:o}", rx.recv().unwrap()), mode(&file)));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(modes, [("private-turned.mp4", "600".to_string(), "600".to_string()), ("private-turned.mkv", "600".to_string(), "600".to_string())]);
    }

    /// An MP4 that is not understood (cut, or no MP4 at all): an error that says so, nothing
    /// written, never through FFmpeg.
    #[test]
    fn not_understood_not_written() {
        let dir = std::env::temp_dir().join(format!("eyecansee-video-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let whole = crate::mp4::tests::video(160, 90);
        for bytes in [&whole[..60], &b"just words"[..]] {
            std::fs::write(dir.join("a.mp4"), bytes).unwrap();
            let e = rt.block_on(replace(&op, "a.mp4", 1, crate::source::Deletion::Permanent)).unwrap_err();
            let said = crate::i18n::I18n::new("en").error(e.0, &e.1);
            assert!(said.contains("a.mp4") && said.contains("the file is damaged or cannot be read"), "{said}");
            assert_eq!(std::fs::read(dir.join("a.mp4")).unwrap(), bytes);
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `EYECANSEE_VIDEOS=folder cargo test matrix_as_ffmpeg_live -- --ignored --nocapture`: every
    /// MP4 and MOV under the folder, in memory: turned by one, two and three quarters it has the
    /// rotation FFmpeg writes, only bytes of its matrices change, and four give the file back.
    #[test]
    #[ignore = "needs FFmpeg and videos: EYECANSEE_VIDEOS"]
    fn matrix_as_ffmpeg_live() {
        let dir = std::env::temp_dir().join(format!("eyecansee-video-matrix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut todo, mut files) = (vec![PathBuf::from(std::env::var("EYECANSEE_VIDEOS").unwrap())], Vec::new());
        while let Some(at) = todo.pop() {
            for e in std::fs::read_dir(at).unwrap().flatten().map(|e| e.path()) {
                match e.is_dir() {
                    true => todo.push(e),
                    false if holds_rotation(&e.to_string_lossy()) && !needs_display_rotation(&e.to_string_lossy()) => files.push(e),
                    false => {}
                }
            }
        }
        files.sort();
        let program = Path::new("ffmpeg");
        let mut bad = 0;
        for file in &files {
            let was = std::fs::read(file).unwrap();
            let ext = file.extension().unwrap().to_string_lossy();
            let (ours, theirs) = (dir.join(format!("ours.{ext}")), dir.join(format!("theirs.{ext}")));
            let before = read_rotation(program, file).unwrap();
            let mut line = format!("{}: rotation {before}", file.file_name().unwrap().to_string_lossy());
            let mut turning = std::io::Cursor::new(was.clone());
            for quarters in 1..=4u8 {
                let done = crate::mp4::turn_file(&mut turning, 1).unwrap();
                let changed = turning.get_ref().iter().zip(&was).filter(|(a, b)| a != b).count();
                std::fs::write(&ours, turning.get_ref()).unwrap();
                let got = turned(read_rotation(program, &ours).unwrap(), 0);
                let by_ffmpeg = write(program, file, (&theirs, &theirs.to_string_lossy()), quarters, &std::sync::atomic::AtomicBool::new(false), |_| {}).and_then(|()| read_rotation(program, &theirs)).map(|r| turned(r, 0));
                let good = done && got == turned(before, quarters) && by_ffmpeg.as_ref().map_or(true, |r| *r == got) && turning.get_ref().len() == was.len() && changed <= 64 && (quarters < 4 || changed == 0);
                bad += usize::from(!good);
                line += &format!("; {quarters}: {got}, FFmpeg {by_ffmpeg:?}, {changed} bytes{}", if good { "" } else { " BAD" });
            }
            println!("{line}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        println!("{} files", files.len());
        assert!(bad == 0 && !files.is_empty(), "{bad}");
    }

    /// The colours of the quarters of a picture, from the top left clockwise, and whether it is
    /// wider than tall.
    fn quarters_of(w: usize, h: usize, at: impl Fn(usize, usize) -> [u8; 3]) -> (bool, String) {
        let colour = |[r, g, b]: [u8; 3]| match (r > 128, g > 128, b > 128) {
            (true, false, false) => 'r',
            (false, true, false) => 'g',
            (false, false, true) => 'b',
            (true, true, true) => 'w',
            _ => '?',
        };
        (w > h, [(1, 1), (3, 1), (3, 3), (1, 3)].map(|(x, y)| colour(at(w * x / 4, h * y / 4))).iter().collect())
    }

    /// A picture of `image`, by `quarters_of`.
    fn quarters_in(image: &image::RgbImage) -> (bool, String) {
        quarters_of(image.width() as usize, image.height() as usize, |x, y| image.get_pixel(x as u32, y as u32).0)
    }

    /// The first picture of `file` as our player draws it. A frame asked for before mpv has the
    /// first picture comes all black (mpv 0.34 on the CI, 13/12/2026: 6 times out of 12): it is
    /// passed over, and a video that stays black fails as one without a frame.
    fn played(file: &Path) -> (bool, String) {
        let player = crate::mpv_player::Player::open_silent(crate::mpv::Input::File(file.to_path_buf())).unwrap();
        let wait = crate::test_wait::Wait::new();
        loop {
            if let Some(size) = player.video_size() {
                player.set_size(size);
            }
            if let Some(f) = player.frame().filter(|f| f.resolution()[0] > 32 && f.pixels().iter().any(|p| *p != egui::Color32::BLACK)) {
                return quarters_of(f.resolution()[0], f.resolution()[1], |x, y| std::array::from_fn(|i| f.pixels()[y * f.resolution()[0] + x].to_array()[i]));
            }
            assert!(!wait.over(), "no frame, or all black: {:?}", player.error());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Piero, 12/12 (#441): an MP4 and a MOV, upright and already turned, saved turned by one, two
    /// and three quarters: shown turned right by our player (the pixels of its first frame), in the
    /// thumbnail and by FFmpeg; of the file only bytes of the matrix differ from the original.
    #[test]
    fn turned_videos_shown_turned() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        for name in ["a.mp4", "a.mov"] {
            let Some((dir, op)) = clip(name, &[]) else { return };
            let mut four = image::RgbImage::new(160, 96);
            for (x, y, p) in four.enumerate_pixels_mut() {
                p.0 = [[255, 0, 0], [0, 255, 0], [255; 3], [0, 0, 255]][usize::from(x >= 80) + 2 * usize::from(y >= 48)];
            }
            four.save(dir.join("four.png")).unwrap();
            let ffmpeg = |args: &[&str]| assert!(std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y"]).args(args).status().unwrap().success(), "{args:?}");
            ffmpeg(&["-loop", "1", "-i", "four.png", "-t", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p", &format!("0-{name}")]);
            // The FFmpegs before 6.1 write the same matrix from the "rotate" tag, counter-clockwise too.
            let (upright, turned) = (format!("0-{name}"), format!("3-{name}"));
            if crate::test_skip::ffmpeg_turns("a.mkv") {
                ffmpeg(&["-display_rotation:v:0", "90", "-i", &upright, "-c", "copy", &turned]);
            } else {
                ffmpeg(&["-i", &upright, "-c", "copy", "-metadata:s:v:0", "rotate=90", &turned]);
            }
            let rt = tokio::runtime::Runtime::new().unwrap();
            for before in [0, 3usize] {
                let was = std::fs::read(dir.join(format!("{before}-{name}"))).unwrap();
                let file = dir.join(name);
                for quarters in 0..=3u8 {
                    std::fs::write(&file, &was).unwrap();
                    if quarters > 0 {
                        rt.block_on(replace(&op, name, quarters, crate::source::Deletion::Permanent)).unwrap();
                    }
                    // The colours of the original go round with each quarter.
                    let turns = (before + quarters as usize) % 4;
                    let want = (turns.is_multiple_of(2), (0..4).map(|i| ['r', 'g', 'b', 'w'][(i + 4 - turns) % 4]).collect::<String>());
                    let what = format!("{name}, turned by {before} before and {quarters} now");
                    assert_eq!(played(&file), want, "our player: {what}");
                    let still = crate::mpv::still(crate::mpv::Input::File(file.clone()), 160).unwrap();
                    assert_eq!(quarters_in(&image::DynamicImage::ImageRgba8(still).into_rgb8()), want, "the thumbnail: {what}");
                    ffmpeg(&["-i", name, "-frames:v", "1", "shown.png"]);
                    assert_eq!(quarters_in(&image::open(dir.join("shown.png")).unwrap().into_rgb8()), want, "FFmpeg: {what}");
                    let now = std::fs::read(&file).unwrap();
                    let matrix = was.windows(4).position(|w| w == b"tkhd").unwrap() + 4 + 40;
                    assert_eq!(now.len(), was.len(), "{what}");
                    assert!((0..was.len()).all(|i| now[i] == was[i] || (matrix..matrix + 36).contains(&i)), "other bytes changed: {what}");
                }
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// `cargo test video_turn_live -- --ignored --nocapture`: a clip of each container FFmpeg turns made,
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
        for (name, codec) in [("a.mkv", "libx264"), ("a.webm", "libvpx-vp9")] {
            let input = dir.join(name);
            let make = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", codec, "-shortest", "-metadata", "title=turn test"];
            let a: Vec<String> = make.iter().map(|s| s.to_string()).chain([input.to_string_lossy().into()]).collect();
            crate::ffmpeg::run(&program, &a, |_| {}, &cancel).unwrap();
            for quarters in 1..=3u8 {
                let output = dir.join(format!("turned-{name}"));
                let r = write(&program, &input, (&output, name), quarters, &cancel, |_| {});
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

    /// `cargo test damaged_matroska_turned_live -- --ignored --nocapture`: MKV and WebM made here as people
    /// have them, saved turned: every sound one is, a damaged one is refused, the original as it was and no
    /// file more in its folder (D454). With the `ffmpeg` of `PATH`, 6.1 or later.
    #[test]
    #[ignore = "needs FFmpeg"]
    fn damaged_matroska_turned_live() {
        let dir = std::env::temp_dir().join(format!("eyecansee-matroska-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        println!("{:?}, {:?}", program("a.mkv").expect("an FFmpeg that writes the rotation"), crate::ffmpeg::system_version());
        // The words of a damaged file, in a title: they do not count.
        let title = "title=[in#0 @ 0x5] File ended prematurely";
        let (x264, vp9) = ("-c:v libx264 -preset ultrafast -g 25", "-c:v libvpx-vp9 -deadline realtime -cpu-used 8 -g 25");
        let made = [
            ("plain.mkv", format!("{x264} -c:a aac")),
            ("live.mkv", format!("{x264} -c:a libopus -live 1")),
            ("index-first.mkv", format!("{x264} -c:a flac -cues_to_front 1")),
            ("tracks.mkv", format!("-map 0 -map 1 -map 1 {x264} -c:a:0 aac -c:a:1 libopus")),
            ("plain.webm", format!("{vp9} -c:a libopus")),
            ("live.webm", format!("{vp9} -c:a libopus -live 1")),
        ];
        let save = |name: &str| rt.block_on(replace(&op, name, 1, crate::source::Deletion::Permanent));
        let files = || std::fs::read_dir(&dir).unwrap().count();
        for (name, how) in &made {
            let file = dir.join(name);
            let mut make = std::process::Command::new("ffmpeg");
            make.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=8", "-f", "lavfi", "-i", "sine=duration=8", "-pix_fmt", "yuv420p"]);
            assert!(make.args(how.split(' ')).args(["-metadata", title]).arg(&file).status().unwrap().success(), "{name}");
            let sound = std::fs::read(&file).unwrap();
            assert_eq!(save(name), Ok(()), "{name}, sound");
            let (size, hole) = (sound.len(), sound.len() / 8);
            let holed = |with: u8| [&sound[..size / 2], &vec![with; hole], &sound[size / 2 + hole..]].concat();
            // Cut half way, and with a hole: of 0xFF FFmpeg says nothing (VIDPEZ).
            for damaged in [&sound[..size / 2], &holed(0), &holed(0xFF)] {
                std::fs::write(&file, damaged).unwrap();
                let r = save(name);
                assert!(r.as_ref().is_err_and(|e| format!("{e:?}").contains(crate::fault::JOB_UNREADABLE)), "{name}, {} bytes of {size}: {r:?}", damaged.len());
                assert!(std::fs::read(&file).unwrap() == damaged, "{name}: the original changed");
                assert_eq!(files(), 1, "{name}: a file more");
            }
            std::fs::remove_file(&file).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
