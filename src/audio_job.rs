//! Taking the audio out of a video, or the audio out into files of its own, with the streams
//! copied as they are (`-c copy`): no re-encoding, no loss, the metadata kept. Without the
//! interface: the arguments of ffmpeg, the audio tracks of a file, the names of the new files and
//! one video's job for `batch::run`.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::batch::{Progress, SKIP_VIDEO, keep_thumbnail};
use crate::ffmpeg_files::{Input, Output, failed, send};
use crate::ffmpeg_tracks::{Track, Tracks};
use crate::mp4_data::DataTracks;
use crate::source::{self, Store};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioJob {
    /// The video and its other tracks, without the audio, in the original's format.
    Strip,
    /// Every audio track in a file of its own, in the format of its codec.
    Extract,
}

/// The video has no audio track: nothing to take out.
pub const NO_AUDIO: &str = "batch-no-audio";

const START: [&str; 6] = ["-hide_banner", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"];

fn ext_of(file: &str) -> String {
    file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// FFmpeg's muxer for the container of `file`, by its extension, as `ffmpeg_tracks` names those
/// that hold subtitles; empty for the others.
pub(crate) fn muxer_of(file: &str) -> &'static str {
    match ext_of(file).as_str() {
        "mp4" | "m4v" | "3gp" => "mp4",
        "mov" => "mov",
        "mkv" => "matroska",
        "webm" => "webm",
        _ => "",
    }
}

/// Whether FFmpeg writes only a few tags into `file` unless asked, as in `ffmpeg::args`: MP4, MOV and
/// their kin. `tags` then puts them in their places.
fn few_tags(file: &str) -> bool {
    matches!(ext_of(file).as_str(), "mp4" | "m4v" | "mov" | "3gp" | "m4a")
}

/// The metadata copied, then the file.
fn output(a: &mut Vec<String>, file: &str) {
    a.extend(["-map_metadata".into(), "0".into()]);
    if few_tags(file) {
        a.extend(["-movflags".into(), "+use_metadata_tags".into()]);
    }
    a.push(file.into());
}

/// The video without its audio, every other track copied. `data` false leaves out the data
/// tracks too: MP4 cannot always take them as they are (a timecode track: "Could not find tag
/// for codec none", 2026-10-30), and the muxer writes the timecode again from its tag.
pub fn strip_args(input: &str, file: &str, data: bool) -> Vec<String> {
    let mut a: Vec<String> = START.map(String::from).to_vec();
    a.extend(crate::ffmpeg::input(input));
    a.extend(["-map", "0", "-map", "-0:a"].map(String::from));
    if !data {
        a.extend(["-map".into(), "-0:d".into()]);
    }
    a.extend(crate::ffmpeg_tracks::marks_kept(muxer_of(file)).iter().map(|s| s.to_string()));
    a.extend(["-c".into(), "copy".into()]);
    output(&mut a, file);
    a
}

/// The PCM of Blu-rays and AVCHD cameras, and of DVDs, laid out in a way no file of sound alone holds,
/// Matroska included ("No wav codec tag found", FFmpeg 9.0).
fn disc_pcm(codec: &str) -> bool {
    matches!(codec, "pcm_bluray" | "pcm_dvd")
}

/// The codec of the same samples as a WAV and Matroska hold them, for a track of `disc_pcm`.
pub(crate) fn plain_pcm(track: &Track) -> Option<&'static str> {
    disc_pcm(&track.codec).then_some(if track.deep { "pcm_s24le" } else { "pcm_s16le" })
}

/// For a WAV: past 4 GB, its own form of size (RF64). Without it FFmpeg writes a size that is not true
/// ("output file will be broken"). Below 4 GB it stays a plain WAV, with 36 bytes kept free.
pub(crate) const LARGE_WAV: [&str; 2] = ["-rf64", "auto"];

/// Audio track `i` of the input, `audio[i]`, into `files[i]`, all in one run: copied, or the same
/// samples laid out as a WAV has them (`plain_pcm`).
pub fn extract_args(input: &str, files: &[String], audio: &[Track]) -> Vec<String> {
    let mut a: Vec<String> = START.map(String::from).to_vec();
    a.extend(crate::ffmpeg::input(input));
    for (i, file) in files.iter().enumerate() {
        a.extend(["-vn".into(), "-map".into(), format!("0:a:{i}"), "-c:a".into()]);
        a.push(audio.get(i).and_then(plain_pcm).unwrap_or("copy").into());
        if file.ends_with(".wav") {
            a.extend(LARGE_WAV.map(String::from));
        }
        output(&mut a, file);
    }
    a
}

/// The codecs of the audio tracks, in their order, from what `ffmpeg -i` writes
/// ("Stream #0:1(und): Audio: aac (LC) (mp4a / 0x6134706D), …").
pub fn audio_codecs(text: &str) -> Vec<String> {
    crate::video_copy::codecs(text, "Audio")
}

/// The extension of a file holding one track of `codec` as it is (`disc_pcm`: the same samples).
pub fn audio_ext(codec: &str) -> &'static str {
    match codec {
        c if disc_pcm(c) => "wav",
        "aac" | "alac" => "m4a",
        "opus" => "opus",
        "mp3" => "mp3",
        "flac" => "flac",
        "vorbis" => "ogg",
        "ac3" => "ac3",
        "eac3" => "eac3",
        "amr_nb" | "amr_wb" => "amr",
        // WAV takes little-endian PCM only.
        c if c == "pcm_u8" || (c.starts_with("pcm_") && c.ends_with("le")) => "wav",
        // Matroska takes almost any codec.
        _ => "mka",
    }
}

/// The names of the new files, free in `taken`: for `Strip` the original's own, for `Extract`
/// one per track, `stem.m4a`, `stem-2.m4a`…
pub fn new_names(job: AudioJob, name: &str, codecs: &[String], taken: &HashSet<String>) -> Vec<String> {
    if job == AudioJob::Strip {
        return vec![crate::trash::free_name(taken, name)];
    }
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let mut taken = taken.clone();
    codecs
        .iter()
        .enumerate()
        .map(|(i, codec)| {
            let number = if i == 0 { String::new() } else { format!("-{}", i + 1) };
            let free = crate::trash::free_name(&taken, &format!("{stem}{number}.{}", audio_ext(codec)));
            taken.insert(free.clone());
            free
        })
        .collect()
}

/// The codecs of the audio tracks of a local file, and all its tracks. `ffmpeg -i` without an
/// output ends with an error, after listing the streams; one it cannot open has none, and that error
/// is the one to say, not that it has no audio.
fn tracks(program: &Path, input: &Path) -> Result<(Vec<String>, Tracks), String> {
    let out = crate::ffmpeg::describe(program, input).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stderr);
    if crate::ffmpeg_tracks::stream_lines(&text).next().is_none() {
        let lines: Vec<&str> = text.lines().collect();
        return Err(lines[lines.len().saturating_sub(8)..].join("\n"));
    }
    Ok((audio_codecs(&text), Tracks::of(&text)))
}

/// One video of `batch::run`: the new files written into the folder `dest` of `out` with free
/// names (added to `taken`), their paths returned. As `batch::video`, a video on a phone or a
/// server is copied into a temporary file first, and the new files go there at the end
/// (`ffmpeg_files`).
pub async fn run(op: &Store, (base, path): (&str, &str), out: &Store, dest: &str, job: AudioJob, taken: &mut HashSet<String>, p: &Arc<Progress>) -> Result<Vec<String>, source::Error> {
    let name = source::name(path).to_string();
    // Copied streams: an FFmpeg without the phones' decoders does it too (`ffmpeg::copier`).
    let Some(program) = crate::ffmpeg::copier() else { return Err((SKIP_VIDEO, name)) };
    // Asked before the download: the names of the tracks differ only in their extensions.
    p.fits(&new_names(job, &name, &[String::new()], taken)[0])?;
    let mut input = Input::fetch(op, path, (out, dest), p).await?;
    // The same pictures without the audio: the original's thumbnail, not a frame made again.
    let thumb = (job == AudioJob::Strip).then(|| crate::thumbcache::stored(base, path)).flatten();
    write(&program, &mut input, (out, dest), job, taken, thumb, PUT).await.map_err(|e| e.unwrap_or_else(|e| failed(&name, e)))
}

/// What writes the camera's preview of a video into its copy (`mp4::copy_preview`).
pub(crate) type PutPreview = fn(&Path, &Path) -> std::io::Result<bool>;

/// What writes the camera's data tracks of a video into its copy (`mp4_data::copy_data_tracks`),
/// stopped by Cancel.
pub(crate) type PutData = fn(&Path, &Path, &AtomicBool) -> std::io::Result<DataTracks>;

/// What writes into a copy what the camera stored beside the picture and the sound, which
/// FFmpeg leaves out; in the tests also on a disk that fills up.
#[derive(Clone, Copy)]
pub(crate) struct Put {
    pub(crate) preview: PutPreview,
    pub(crate) data: PutData,
}

pub(crate) const PUT: Put = Put { preview: crate::mp4::copy_preview, data: crate::mp4_data::copy_data_tracks };

/// The work of `run` once the video is a local file, the preview written by `put`. `Err(Ok)`: an
/// error with its Fluent id, `Err(Err)`: what ffmpeg or the copy said.
async fn write(program: &Path, input: &mut Input, (out, dest): (&Store, &str), job: AudioJob, taken: &mut HashSet<String>, thumb: Option<(u64, Vec<u8>)>, put: Put) -> Result<Vec<String>, Result<source::Error, String>> {
    // The original's name: a temporary copy has another one.
    let name = input.name.clone();
    let (p, file) = (program.to_path_buf(), input.file.clone());
    let (codecs, all) = tokio::task::spawn_blocking(move || tracks(&p, &file)).await.unwrap_or_else(|e| Err(e.to_string())).map_err(Err)?;
    if codecs.is_empty() {
        return Err(Ok((NO_AUDIO, name)));
    }
    let names = new_names(job, &name, &codecs, taken);
    let (mut outputs, (r, without)) = loop {
        let outputs = Output::free_all(out, dest, &names, input.aside).await.map_err(Ok)?;
        input.placed(&outputs);
        let done = made(program, input, &outputs, job, &all, thumb.clone(), put).await;
        if !input.again_on_stick(&done.0) {
            break (outputs, done);
        }
    };
    send(out, &mut outputs, &input.phases, r.map_err(Err), Err).await?;
    let p = &input.phases.p;
    for (left_out, names) in [(without.0, &p.no_preview), (without.1, &p.data_not_written)] {
        if left_out {
            names.lock().unwrap().push(outputs[0].name().to_string());
        }
    }
    taken.extend(outputs.iter().map(|o| o.name().to_string()));
    Ok(outputs.iter().map(|o| o.to.clone()).collect())
}

/// The work of `write` into `outputs`, up to their being sent, `all` the tracks of the video: how it
/// went, and what the video without its audio lacks (`with_camera`).
async fn made(program: &Path, input: &Input, outputs: &[Output], job: AudioJob, all: &Tracks, thumb: Option<(u64, Vec<u8>)>, put: Put) -> (Result<(), String>, (bool, bool)) {
    let paths: Vec<String> = outputs.iter().map(|o| o.file.to_string_lossy().into_owned()).collect();
    let source = input.file.to_string_lossy().into_owned();
    // The data tracks of a camera's MP4 or MOV are copied after FFmpeg (VTR), which loses those
    // it does not know; the others with FFmpeg, unless it could not copy them.
    let camera = job == AudioJob::Strip && {
        let file = input.file.clone();
        tokio::task::spawn_blocking(move || crate::mp4_data::has_data_tracks(&file)).await.unwrap_or(false)
    };
    let mut data = !camera;
    let mut r = match job {
        AudioJob::Strip => input.ffmpeg(program, strip_args(&source, &paths[0], data)).await,
        AudioJob::Extract => input.ffmpeg(program, extract_args(&source, &paths, &all.audio)).await,
    };
    if job == AudioJob::Strip && data && r.as_ref().is_err_and(|e| !input.filled(e)) && !input.cancelled() {
        log!("ffmpeg: again without the data tracks");
        data = false;
        r = input.ffmpeg(program, strip_args(&source, &paths[0], data)).await;
    }
    let mut without = (false, false);
    if r.is_ok() && job == AudioJob::Strip {
        (r, without) = with_camera(program, input, &outputs[0], (&source, data, camera), thumb, put).await;
        if r.is_ok() {
            subtitles_off(muxer_of(&input.name), all, &outputs[0]).await;
        }
    } else if r.is_ok() {
        for o in outputs {
            r = r.and(tags(program, input, o, &[], false).await);
        }
    }
    (r, without)
}

/// The video without its audio, made by FFmpeg from `source` into `output` (with the data tracks
/// when `data`): the camera's preview put in (`put.preview`), its data tracks too when `camera`
/// (`put.data`, VTR), and the thumbnail kept. A write that fails may leave the copy cut off half
/// way (a full disk): the copy is made again without them, and the two flags say what it lacks,
/// the preview (#216) and the data tracks. The result is that of FFmpeg's new run.
async fn with_camera(program: &Path, input: &Input, output: &Output, (source, data, camera): (&str, bool, bool), thumb: Option<(u64, Vec<u8>)>, put: Put) -> (Result<(), String>, (bool, bool)) {
    let again = || input.ffmpeg(program, strip_args(source, &output.file.to_string_lossy(), data));
    let (mut copied, mut without) = match preview(&input.file, output, put.preview).await {
        Ok(copied) => (copied, (false, false)),
        Err(e) if input.filled(&e) => return (Err(e), (false, false)),
        Err(e) => {
            log!("ffmpeg: the camera's preview not copied ({e}): the copy made again without it");
            (false, (true, false))
        }
    };
    let mut r = if without.0 { again().await } else { Ok(()) };
    if r.is_ok() && camera {
        match data_tracks(input, output, put.data).await {
            Ok(c) => without.1 = c == DataTracks::NotWritten,
            Err(e) if input.cancelled() || input.filled(&e) => r = Err(e),
            Err(e) => {
                log!("ffmpeg: the camera's data tracks not copied ({e}): the copy made again without them");
                (without, copied) = ((without.0 || copied, true), false);
                r = again().await;
            }
        }
    }
    // Before the thumbnail, kept with the size of the file.
    if r.is_ok() {
        r = tags(program, input, output, &[], false).await;
    }
    if r.is_ok() {
        keep_thumb(output, thumb, copied).await;
    }
    (r, without)
}

/// The camera's data tracks copied by `put` from the original into the new video (VTR). `Err`:
/// the copy may be cut off, to be made again, or Cancel (`Input::cancelled`).
pub(crate) async fn data_tracks(input: &Input, output: &Output, put: PutData) -> Result<DataTracks, String> {
    let (original, to, p) = (input.file.clone(), output.file.clone(), input.phases.p.clone());
    let copied = tokio::task::spawn_blocking(move || put(&original, &to, &p.cancel)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    log!("ffmpeg: the camera's data tracks of {}: {copied:?}", output.to);
    Ok(copied)
}

/// The tags of the new MP4, MOV or M4A, with those of `extra`, put by `mp4::tags` where File Explorer
/// looks and where phones do (#457), without the pictures among them when the video was `converted`;
/// nothing for a file of another kind. When they cannot be, the new file stays as FFmpeg (`program`)
/// made it, with every tag, and the log says so. `Err`: Cancel, or no room on this computer for a file
/// on its way to a USB stick (`Input::filled`).
pub(crate) async fn tags(program: &Path, input: &Input, output: &Output, extra: &[(String, String)], converted: bool) -> Result<(), String> {
    // By the name asked: a temporary file may have the ending of the original.
    if !few_tags(output.name()) {
        return Ok(());
    }
    let (program, original, to) = (program.to_path_buf(), input.file.clone(), output.file.clone());
    let (extra, p) = (extra.to_vec(), input.phases.p.clone());
    let kept = tokio::task::spawn_blocking(move || crate::mp4::tags::keep(&program, &original, &to, &extra, converted, &p.cancel)).await;
    if input.cancelled() {
        return Err("cancelled".into());
    }
    match kept.unwrap_or_else(|e| Err(std::io::Error::other(e))) {
        Ok(written) => log!("ffmpeg: the classic tags of {}: {}", output.to, if written { "written" } else { "none to write" }),
        Err(e) if input.filled(&e.to_string()) => return Err(e.to_string()),
        Err(e) => log!("ffmpeg: the classic tags of {} not written ({e}): the file as FFmpeg made it", output.to),
    }
    Ok(())
}

/// The subtitles off in the original, whose `tracks` these are, turned off in the new file of
/// `muxer` too, after all else is written into it (`ffmpeg_tracks::keep_off`, SUBDEF).
pub(crate) async fn subtitles_off(muxer: &'static str, tracks: &Tracks, output: &Output) {
    let (tracks, file) = (tracks.clone(), output.file.clone());
    let _ = tokio::task::spawn_blocking(move || crate::ffmpeg_tracks::keep_off(muxer, &tracks, &file)).await;
}

/// The camera's preview, which FFmpeg leaves out, copied by `put` from the original into the
/// video without its audio; `false` when there was none to copy.
pub(crate) async fn preview(original: &Path, output: &Output, put: PutPreview) -> Result<bool, String> {
    let (original, to) = (original.to_path_buf(), output.file.clone());
    let copied = tokio::task::spawn_blocking(move || put(&original, &to)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    if copied {
        log!("ffmpeg: the camera's preview copied into {}", output.to);
    }
    Ok(copied)
}

/// The thumbnail of the video without its audio: the original's, the same pictures; without it,
/// the camera's preview read from the file when `copied`, otherwise a frame of the video.
async fn keep_thumb(output: &Output, thumb: Option<(u64, Vec<u8>)>, copied: bool) {
    let size = std::fs::metadata(&output.file).map(|m| m.len());
    match (thumb, size) {
        (Some((_, data)), Ok(size)) => crate::thumbcache::keep(&output.to, size, data),
        _ if !copied => keep_thumbnail(&output.to, &output.file).await,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs_of_the_streams() {
        let text = "Input #0, matroska,webm, from 'm.mkv':\n  Duration: 00:00:02.00, start: 0.000000, bitrate: 77 kb/s\n  Stream #0:0: Video: h264 (High), yuv444p(progressive), 320x240\n  Stream #0:1(eng): Audio: aac (LC), 44100 Hz, mono, fltp (default)\n  Stream #0:2: Audio: opus, 48000 Hz, mono, fltp\n  Stream #0:3: Subtitle: subrip (srt)\n  Stream #0:4: Audio: pcm_s16le ([1][0][0][0] / 0x0001), 8000 Hz\nAt least one output file must be specified\n";
        assert_eq!(audio_codecs(text), ["aac", "opus", "pcm_s16le"]);
        assert!(audio_codecs("  Stream #0:0: Video: hevc (Main)\n").is_empty());
    }

    #[test]
    fn audio_extensions() {
        let ext = |c: &str| audio_ext(c);
        assert_eq!([ext("aac"), ext("opus"), ext("mp3"), ext("flac"), ext("vorbis"), ext("amr_nb")], ["m4a", "opus", "mp3", "flac", "ogg", "amr"]);
        assert_eq!([ext("pcm_s16le"), ext("pcm_u8"), ext("pcm_s16be"), ext("truehd")], ["wav", "wav", "mka", "mka"]);
        assert_eq!([ext("pcm_bluray"), ext("pcm_dvd")], ["wav", "wav"]);
    }

    #[test]
    fn names_of_the_new_files() {
        let taken: HashSet<String> = ["v.mp4", "v.m4a"].map(String::from).into();
        let codecs = ["aac", "aac", "opus"].map(String::from);
        assert_eq!(new_names(AudioJob::Strip, "v.mp4", &codecs, &taken), ["v (2).mp4"]);
        assert_eq!(new_names(AudioJob::Extract, "v.mp4", &codecs, &taken), ["v (2).m4a", "v-2.m4a", "v-3.opus"]);
        assert_eq!(new_names(AudioJob::Extract, "w.mkv", &codecs[..1], &taken), ["w.m4a"]);
        // A name that is only the case of another is taken (Windows, FAT, phones; audit 3.18).
        assert_eq!(new_names(AudioJob::Extract, "V.MP4", &codecs[..1], &taken), ["V (2).m4a"]);
    }

    #[test]
    fn arguments() {
        let a = strip_args("in.mp4", "out.mp4", true).join(" ");
        assert!(a.ends_with("-i in.mp4 -map 0 -map -0:a -c copy -map_metadata 0 -movflags +use_metadata_tags out.mp4"), "{a}");
        let a = strip_args("in.mkv", "out.mkv", false).join(" ");
        assert!(a.ends_with("-map 0 -map -0:a -map -0:d -disposition +0 -default_mode passthrough -c copy -map_metadata 0 out.mkv"), "{a}");
        let disc = |deep| Track { codec: "pcm_bluray".into(), deep, ..Default::default() };
        let a = extract_args("in.m2ts", &["a.wav".into(), "a-2.wav".into()], &[disc(false), disc(true)]).join(" ");
        assert!(a.ends_with("-i in.m2ts -vn -map 0:a:0 -c:a pcm_s16le -rf64 auto -map_metadata 0 a.wav -vn -map 0:a:1 -c:a pcm_s24le -rf64 auto -map_metadata 0 a-2.wav"), "{a}");
        // E.45: past 4 GB any WAV needs its own form of size.
        let a = extract_args("in.mov", &["a.wav".into(), "a-2.mka".into()], &[]).join(" ");
        assert!(a.ends_with("-c:a copy -rf64 auto -map_metadata 0 a.wav -vn -map 0:a:1 -c:a copy -map_metadata 0 a-2.mka"), "{a}");
        let a = extract_args("in.mkv", &["a.m4a".into(), "b.opus".into()], &[]).join(" ");
        assert!(a.ends_with("-i in.mkv -vn -map 0:a:0 -c:a copy -map_metadata 0 -movflags +use_metadata_tags a.m4a -vn -map 0:a:1 -c:a copy -map_metadata 0 b.opus"), "{a}");
    }

    /// Audit 4.16: the files `output` asks for every tag, and `tags` then goes through, for every name
    /// it is given. Copy without sound writes the original's own name, and only videos
    /// reach it (`decode::is_video`, through `selection::kind`); Save the sound as a file writes
    /// the names of `audio_ext`. "3g2" is neither: `output` never sees it.
    #[test]
    fn metadata_tags_for_every_name_written() {
        let videos: [(&str, bool); 16] = [
            ("mp4", true),
            ("m4v", true),
            ("mov", true),
            ("mkv", false),
            ("webm", false),
            ("avi", false),
            ("wmv", false),
            ("mpg", false),
            ("mpeg", false),
            ("mts", false),
            ("m2ts", false),
            ("3gp", true),
            ("flv", false),
            ("ogv", false),
            ("insv", false),
            ("lrv", false),
        ];
        for (e, with_tags) in videos {
            let name = format!("a.{e}");
            assert!(crate::decode::is_video(&name), "{name} is a video");
            assert_eq!(few_tags(&new_names(AudioJob::Strip, &name, &[], &HashSet::new())[0]), with_tags, "{name}");
        }
        let codecs = ["aac", "alac", "opus", "mp3", "flac", "vorbis", "ac3", "eac3", "amr_nb", "amr_wb", "pcm_s16le", "pcm_u8", "truehd"];
        for codec in codecs {
            let name = &new_names(AudioJob::Extract, "a.mp4", &[codec.to_string()], &HashSet::new())[0];
            assert_eq!(few_tags(name), name.ends_with(".m4a"), "{codec}: {name}");
        }
        assert!(!crate::decode::is_video("a.3g2"), "3g2 became a video: `output` reaches it");
    }

    /// A video of a phone or a server: the new files named after it, not after its temporary
    /// copy ("eyecansee-in-<process>-v.m4a" before). A script stands for FFmpeg: it lists one
    /// audio track, and copies the input into the last file it is given.
    #[cfg(unix)]
    #[test]
    fn named_after_a_remote_original() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("ffmpeg");
        let text = "#!/bin/sh\nprev=\nfor a; do [ \"$prev\" = -i ] && input=$a; prev=$a; last=$a; done\n[ \"$last\" = - ] && exit 1\nif [ $# -le 5 ]; then echo '  Stream #0:1: Audio: aac (LC)' >&2; exit 1; fi\ncp \"$input\" \"$last\"\n";
        std::fs::write(&script, text).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let Store::Dal(o) = &op else { unreachable!() };
            o.write("trip/v-name.mp4", b"the video".to_vec()).await.unwrap();
            let mut input = Input::fetch(&op, "trip/v-name.mp4", (&op, "out/"), &Arc::new(Progress::default())).await.unwrap();
            let mut taken = HashSet::new();
            let saved = write(&script, &mut input, (&op, "out/"), AudioJob::Extract, &mut taken, None, PUT).await.unwrap();
            assert_eq!(saved, ["out/v-name.m4a"]);
            assert_eq!(op.read("out/v-name.m4a").await.unwrap(), b"the video");
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A video FFmpeg cannot open has its own error, not "no audio", which is for one it opens
    /// and that has none. A script stands for FFmpeg.
    #[cfg(unix)]
    #[test]
    fn a_video_that_cannot_be_opened_is_not_one_without_audio() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-damaged-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("v.mp4"), b"made up").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let said = |name: &str, line: &str| {
            let script = dir.join(name);
            std::fs::write(&script, format!("#!/bin/sh\necho '{line}' >&2\nexit 1\n")).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            rt.block_on(async {
                let mut input = Input::fetch(&op, "v.mp4", (&op, "out/"), &Arc::new(Progress::default())).await.unwrap();
                write(&script, &mut input, (&op, "out/"), AudioJob::Extract, &mut HashSet::new(), None, PUT).await.unwrap_err()
            })
        };
        let damaged = said("damaged", "Error opening input: Invalid data found when processing input");
        let silent = said("silent", "  Stream #0:0: Video: h264 (High), yuv420p, 320x240");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(damaged.as_ref().is_err_and(|e| e.contains("Invalid data found")), "{damaged:?}");
        assert_eq!(silent, Ok((NO_AUDIO, "v.mp4".to_string())));
    }

    /// A folder with the made-up `name` and `stick/`, taken for a USB stick, and a script that stands for
    /// FFmpeg: it lists one audio track, writes in `runs` the file it is given to write, and copies the
    /// input there; with `full` it writes a little and says that the disk is full.
    #[cfg(target_os = "linux")]
    fn to_a_stick(what: &str, name: &str, full: bool) -> (std::path::PathBuf, Store) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("stick")).unwrap();
        std::fs::write(dir.join(name), vec![7; 1 << 20]).unwrap();
        crate::stick::pretend::plug(&dir.canonicalize().unwrap().join("stick"));
        let end = if full { "echo cut > \"$last\"\necho 'Error writing trailer: No space left on device' >&2\nexit 1" } else { "LC_ALL=C cp \"$input\" \"$last\"" };
        let text = format!("#!/bin/sh\nprev=\nfor a; do [ \"$prev\" = -i ] && input=$a; prev=$a; last=$a; done\n[ \"$last\" = - ] && exit 1\nif [ $# -le 5 ]; then echo '  Stream #0:1: Audio: aac (LC)' >&2; exit 1; fi\necho \"$last\" >> '{}'\n{end}\n", dir.join("runs").display());
        std::fs::write(dir.join("ffmpeg"), text).unwrap();
        std::fs::set_permissions(dir.join("ffmpeg"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.canonicalize().unwrap().to_string_lossy())).unwrap());
        (dir, op)
    }

    /// `job` of `name` into the stick of `to_a_stick`: its answer, what FFmpeg was given to write (on the
    /// stick or not, and whether it is still there), the files on the stick with their sizes, and the bar.
    #[cfg(target_os = "linux")]
    #[allow(clippy::type_complexity)]
    fn onto_the_stick(what: &str, name: &str, full: bool, job: AudioJob, put: Put) -> (Result<Vec<String>, Result<source::Error, String>>, Vec<(bool, bool)>, Vec<(String, u64)>, Arc<Progress>) {
        let (dir, op) = to_a_stick(what, name, full);
        let p = Arc::new(Progress::default());
        let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut input = Input::fetch(&op, name, (&op, "stick/"), &p).await.unwrap();
            assert!(input.aside, "not through this computer from the start");
            if what.starts_with("no-hidden") {
                crate::replace::takes_none(&op, &format!("stick/{name}"));
            }
            write(&dir.join("ffmpeg"), &mut input, (&op, "stick/"), job, &mut HashSet::new(), None, put).await
        });
        let stick = dir.canonicalize().unwrap().join("stick");
        let runs = std::fs::read_to_string(dir.join("runs")).unwrap();
        let runs = runs.lines().map(|f| (Path::new(f).starts_with(&stick), Path::new(f).symlink_metadata().is_ok())).collect();
        let left = std::fs::read_dir(&stick).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), f.metadata().unwrap().len())).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        (r, runs, left, p)
    }

    /// SPAZIO, 25/12: a new file for a USB stick is made on this computer first, and its disk filled up
    /// half way: "no space", though the stick had room. Made again on the stick itself, once, with
    /// nothing left here.
    #[cfg(target_os = "linux")]
    #[test]
    fn this_computer_full_half_way_and_the_stick_has_room() {
        let (r, runs, left, p) = onto_the_stick("pc-full", "fills-up.mp4", false, AudioJob::Extract, PUT);
        assert_eq!(r, Ok(vec!["stick/fills-up.m4a".to_string()]));
        assert_eq!(runs, [(false, false), (true, false)], "on the stick or not, and still there");
        assert_eq!(left, [("fills-up.m4a".to_string(), 1 << 20)]);
        assert_eq!(p.part.load(std::sync::atomic::Ordering::Relaxed), 1000, "the bar at the end");
    }

    /// The stick full too: tried there once, and that is the error; nothing left on either.
    #[cfg(target_os = "linux")]
    #[test]
    fn this_computer_and_the_stick_both_full() {
        let (r, runs, left, _) = onto_the_stick("both-full", "v.mp4", true, AudioJob::Extract, PUT);
        assert!(matches!(&r, Err(Err(e)) if e.contains("No space left on device")), "{r:?}");
        assert_eq!((runs, left), (vec![(false, false), (true, false)], Vec::new()));
    }

    /// 25/12: a folder of the stick that takes no hidden file, so the new one is written there under its
    /// own name from the start, and the stick fills up. This computer's disk was taken for the full one:
    /// made again as "v (2)", with the first left half written under its name. Tried once, nothing left.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stick_that_takes_no_hidden_file_full() {
        for job in [AudioJob::Extract, AudioJob::Strip] {
            let (r, runs, left, _) = onto_the_stick(&format!("no-hidden-full-{job:?}"), "v.mp4", true, job, PUT);
            assert!(matches!(&r, Err(Err(e)) if e.contains("No space left on device")), "{r:?}");
            assert!(runs.iter().all(|r| *r == (true, false)) && left.is_empty(), "{runs:?}, left {left:?}");
        }
        // Room there: made at once, the bar to its end.
        let (r, runs, left, p) = onto_the_stick("no-hidden", "v.mp4", false, AudioJob::Extract, PUT);
        assert_eq!((r, runs), (Ok(vec!["stick/v.m4a".to_string()]), vec![(true, true)]));
        assert_eq!((left, p.part.load(std::sync::atomic::Ordering::Relaxed)), (vec![("v.m4a".to_string(), 1 << 20)], 1000));
    }

    /// This computer full once FFmpeg has ended, as the camera's preview is written into the new video:
    /// made on the stick, with the preview, not here without it.
    #[cfg(target_os = "linux")]
    #[test]
    fn this_computer_full_at_the_preview() {
        fn only_on_the_stick(_: &Path, copy: &Path) -> std::io::Result<bool> {
            if crate::stick::on_stick(copy) { Ok(true) } else { Err(std::io::Error::from_raw_os_error(libc::ENOSPC)) }
        }
        let (r, runs, left, p) = onto_the_stick("preview-full", "v.mp4", false, AudioJob::Strip, Put { preview: only_on_the_stick, ..PUT });
        assert_eq!(r, Ok(vec!["stick/v.mp4".to_string()]));
        assert_eq!((runs, left), (vec![(false, false), (true, false)], vec![("v.mp4".to_string(), 1 << 20)]));
        assert!(p.no_preview.lock().unwrap().is_empty(), "said without its preview");
    }

    /// What the test of a full disk writes into: only where it runs (Unix, it needs a script).
    #[cfg(unix)]
    mod full {
        use std::path::Path;

        /// A file whose writes stop after `left` more bytes, as on a disk that fills up.
        struct Filling {
            f: std::fs::File,
            left: usize,
        }

        impl std::io::Read for Filling {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                self.f.read(b)
            }
        }

        impl std::io::Seek for Filling {
            fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
                self.f.seek(to)
            }
        }

        impl std::io::Write for Filling {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                if self.left == 0 {
                    return Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "no space left on device"));
                }
                let n = self.f.write(&b[..b.len().min(self.left)])?;
                self.left -= n;
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.f.flush()
            }
        }

        impl crate::mp4::Rewritten for Filling {
            fn set_len(&mut self, len: u64) -> std::io::Result<()> {
                self.f.set_len(len)
            }
        }

        /// `mp4::copy_preview` on a disk that is full after 20 more bytes.
        pub(super) fn full_disk(original: &Path, copy: &Path) -> std::io::Result<bool> {
            crate::mp4::copy_preview_with(original, copy, |path| Ok(Filling { f: std::fs::OpenOptions::new().read(true).write(true).open(path)?, left: 20 }))
        }
    }

    /// Copy without audio of a camera's video with its own preview, when the disk fills up while
    /// the preview is written into the copy: the job delivered the copy with its `moov` cut off
    /// half way, a video that does not play, as saved (audit 3.8, #216). A script stands for
    /// FFmpeg: it lists one audio track, and writes the copy as FFmpeg does, `moov` last and
    /// without the preview.
    #[cfg(unix)]
    #[test]
    fn preview_not_written_leaves_a_whole_video() {
        use crate::mp4::tests::mp4_box;
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-preview-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let (ftyp, mdat, trak) = (mp4_box(b"ftyp", b"isomisom"), mp4_box(b"mdat", &[7; 100]), mp4_box(b"trak", &[1; 20]));
        let thmb = mp4_box(b"udta", &mp4_box(b"thmb", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4]));
        let camera = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 12]), trak.clone(), thmb].concat());
        std::fs::write(dir.join("cam.mp4"), [ftyp.clone(), camera, mdat.clone()].concat()).unwrap();
        let made = [ftyp, mdat, mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 12]), trak].concat())].concat();
        let moov_at = made.len() - 8 - 12 - 8 - 28;
        std::fs::write(dir.join("made.mp4"), &made).unwrap();
        let script = dir.join("ffmpeg");
        let text = format!("#!/bin/sh\nfor a; do last=$a; done\n[ \"$last\" = - ] && exit 1\nif [ $# -le 5 ]; then echo '  Stream #0:1: Audio: aac (LC)' >&2; exit 1; fi\ncp '{}' \"$last\"\n", dir.join("made.mp4").display());
        std::fs::write(&script, text).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let p = Arc::new(Progress::default());
        let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut input = Input::fetch(&op, "cam.mp4", (&op, "out/"), &p).await.unwrap();
            write(&script, &mut input, (&op, "out/"), AudioJob::Strip, &mut HashSet::new(), None, Put { preview: full::full_disk, ..PUT }).await
        });
        let delivered = std::fs::read(dir.join("out").join("cam.mp4")).ok();
        std::fs::remove_dir_all(&dir).unwrap();
        // Saved: the copy is whole, as FFmpeg made it, without the preview. Or not saved at all.
        match r {
            Ok(saved) => {
                assert_eq!(saved, ["out/cam.mp4"]);
                assert_eq!(*p.no_preview.lock().unwrap(), ["cam.mp4"], "the summary names it");
                let delivered = delivered.unwrap();
                let moov = crate::mp4::box_header(&delivered[moov_at..]);
                assert!(delivered == made, "a broken copy delivered as saved: its moov {moov:?} in {} bytes left", delivered.len() - moov_at);
            }
            Err(e) => assert!(delivered.is_none(), "{e:?}: the broken copy left in the folder"),
        }
    }

    /// VTR (Piero, 19/12): Copy without audio of a camera's video with a data track (a GoPro's
    /// GPS, made up here) lost it, or wrote it where it could no longer be read. Now the copy has
    /// the same samples, without the audio, and FFmpeg reads all of it; Copy without audio has no
    /// Keep the metadata, they always go. When they cannot be written (a disk that fills up, or a
    /// copy cut off), the copy is whole without them and the summary names it.
    #[cfg(unix)]
    #[test]
    fn camera_data_tracks_kept_without_audio() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac"]) {
            return crate::test_skip::skip(&why);
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "mpeg4", "-c:a", "aac", "gps.mp4"]).status();
        assert!(made.unwrap().success());
        let samples: [&[u8]; 2] = [b"made-up GPS 1", b"made-up GPS 2"];
        crate::mp4_data::tests::put_data_track(&dir.join("gps.mp4"), &samples);
        /// Writes a few bytes over the copy, then stops: a made-up full disk.
        fn cut_off(_: &Path, copy: &Path, _: &AtomicBool) -> std::io::Result<DataTracks> {
            std::fs::write(copy, b"cut off")?;
            Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "no space left on device"))
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let cases = [("kept/", PUT, false), ("full/", Put { data: crate::mp4_data::tests::full_disk, ..PUT }, true), ("cut/", Put { data: cut_off, ..PUT }, true)];
        for (sub, put, lost) in cases {
            std::fs::create_dir(dir.join(sub)).unwrap();
            let p = Arc::new(Progress::default());
            let saved = rt.block_on(async {
                let mut input = Input::fetch(&op, "gps.mp4", (&op, sub), &p).await.unwrap();
                write(Path::new("ffmpeg"), &mut input, (&op, sub), AudioJob::Strip, &mut HashSet::new(), None, put).await.unwrap()
            });
            let file = dir.join(sub).join("gps.mp4");
            let about = std::process::Command::new("ffmpeg").args(["-hide_banner", "-i"]).arg(&file).output().unwrap();
            let about = String::from_utf8_lossy(&about.stderr);
            let whole = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&file).args(["-f", "null", "-"]).output().unwrap();
            assert_eq!(saved, [format!("{sub}gps.mp4")]);
            assert!(whole.status.success() && whole.stderr.is_empty(), "{sub}: {}", String::from_utf8_lossy(&whole.stderr));
            assert!(audio_codecs(&about).is_empty() && about.contains("Video: mpeg4"), "{sub}: {about}");
            let data = crate::mp4_data::tests::data_of(&file);
            if lost {
                assert!(data.is_empty() && !about.contains("Data: "), "{sub}: {about}");
                assert_eq!(*p.data_not_written.lock().unwrap(), ["gps.mp4"], "{sub}: the summary names it");
            } else {
                assert_eq!(data, [[samples.concat()]], "{sub}");
                assert!(about.contains("Data: ") && p.data_not_written.lock().unwrap().is_empty(), "{sub}: {about}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit V.1 of the 0.80.0: Cancel while the data tracks are copied: no new file is left, the
    /// original is as it was, and the summary does not name the video as saved without them.
    #[cfg(unix)]
    #[test]
    fn cancel_while_the_data_tracks_are_copied() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac"]) {
            return crate::test_skip::skip(&why);
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "mpeg4", "-c:a", "aac", "gps.mp4"]).status();
        assert!(made.unwrap().success());
        crate::mp4_data::tests::put_data_track(&dir.join("gps.mp4"), &[b"made-up GPS"]);
        let before = std::fs::read(dir.join("gps.mp4")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let p = Arc::new(Progress::default());
        let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut input = Input::fetch(&op, "gps.mp4", (&op, "out/"), &p).await.unwrap();
            let put = Put { data: crate::mp4_data::tests::cancelled, ..PUT };
            write(Path::new("ffmpeg"), &mut input, (&op, "out/"), AudioJob::Strip, &mut HashSet::new(), None, put).await
        });
        let left: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().map(|e| e.unwrap().file_name()).collect();
        let after = std::fs::read(dir.join("gps.mp4")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(r, Err(Err(_))), "{r:?}");
        assert!(left.is_empty(), "{left:?} left in the folder");
        assert!(after == before, "the original touched");
        assert!(p.data_not_written.lock().unwrap().is_empty());
    }

    /// SUBDEF (#442): Copy without audio of a video with its subtitles off turned the first one on,
    /// in an MP4 or a MOV (also with chapters, a camera's preview and its data tracks, all made
    /// up) and, when there are two, in an MKV; a player showed it by itself. Each stays as it is
    /// in the original, one that is on too.
    #[cfg(unix)]
    #[test]
    fn subtitles_stay_as_they_are_without_audio() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac", "srt", "mov_text"]) {
            return crate::test_skip::skip(&why);
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-subtitles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("fake.srt"), "1\n00:00:00,000 --> 00:00:00,800\nMade-up line\n").unwrap();
        std::fs::write(dir.join("chapters.txt"), ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=500\ntitle=Made-up chapter\n").unwrap();
        let ffmpeg = |args: &[&str]| assert!(std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y"]).args(args).status().unwrap().success(), "{args:?}");
        let mkv = |name: &str, first: &str, second: &str| ffmpeg(&["-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-i", "fake.srt", "-i", "fake.srt", "-map", "0", "-map", "1", "-map", "2", "-map", "3", "-c:v", "mpeg4", "-c:a", "aac", "-c:s", "srt", "-default_mode", "passthrough", "-disposition:s:0", first, "-disposition:s:1", second, name]);
        mkv("off.mkv", "0", "0");
        mkv("second.mkv", "0", "default");
        // FFmpeg cannot write an MP4 or a MOV with every subtitle off: turned off here.
        let off = Tracks::read(Path::new("ffmpeg"), &dir.join("off.mkv"));
        for (name, muxer) in [("off.mp4", "mp4"), ("cam.mp4", "mp4"), ("off.mov", "mov")] {
            let chapters = if name == "cam.mp4" { "0" } else { "1" };
            ffmpeg(&["-i", "off.mkv", "-i", "chapters.txt", "-map", "0", "-map_chapters", chapters, "-c", "copy", "-c:s", "mov_text", name]);
            crate::ffmpeg_tracks::keep_off(muxer, &off, &dir.join(name));
        }
        ffmpeg(&["-i", "second.mkv", "-map", "0", "-c", "copy", "-c:s", "mov_text", "second.mp4"]);
        crate::mp4::tests::put_camera_preview(&dir.join("cam.mp4"), &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4]);
        crate::mp4_data::tests::put_data_track(&dir.join("cam.mp4"), &[b"made-up gps"]);
        let on = |file: &Path| -> Vec<bool> { Tracks::read(Path::new("ffmpeg"), file).subtitles.iter().map(|t| t.default).collect() };
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut wrong = Vec::new();
        for (name, want) in [("off.mp4", [false, false]), ("cam.mp4", [false, false]), ("off.mov", [false, false]), ("off.mkv", [false, false]), ("second.mp4", [false, true]), ("second.mkv", [false, true])] {
            assert_eq!(on(&dir.join(name)), want, "{name}: the original");
            rt.block_on(async {
                let mut input = Input::fetch(&op, name, (&op, "out/"), &Arc::new(Progress::default())).await.unwrap();
                write(Path::new("ffmpeg"), &mut input, (&op, "out/"), AudioJob::Strip, &mut HashSet::new(), None, PUT).await.unwrap();
            });
            let file = dir.join("out").join(name);
            let whole = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&file).args(["-f", "null", "-"]).output().unwrap();
            if on(&file) != want || !whole.status.success() || !whole.stderr.is_empty() {
                wrong.push(format!("{name}: on {:?}, not {want:?}; {}", on(&file), String::from_utf8_lossy(&whole.stderr)));
            }
        }
        let cam = dir.join("out/cam.mp4");
        let (preview, data) = (crate::mp4::tests::camera_preview_of(&cam).is_some(), crate::mp4_data::tests::data_of(&cam).len());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert_eq!((preview, data), (true, 1), "the camera's preview and data track");
    }

    /// #457: the video without its audio, and the audio alone in an M4A, have the title where
    /// Windows' File Explorer looks and the phone's own keys; the thumbnail kept for the video is
    /// found with the size the file has in the end. All made up.
    #[cfg(unix)]
    #[test]
    fn classic_tags_and_the_phones() {
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4", "aac"]) {
            return crate::test_skip::skip(&why);
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-job-tags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let made = std::process::Command::new("ffmpeg").current_dir(&dir).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x32:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "mpeg4", "-c:a", "aac", "-metadata", "title=Made-up title", "-metadata", "com.android.version=99", "-movflags", "+use_metadata_tags", "tagged-phone.mp4"]).status();
        assert!(made.unwrap().success());
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut got = Vec::new();
        for (job, new) in [(AudioJob::Strip, "tagged-phone.mp4"), (AudioJob::Extract, "tagged-phone.m4a")] {
            let thumb = (job == AudioJob::Strip).then(|| (0, b"made-up thumbnail".to_vec()));
            let saved = rt.block_on(async {
                let mut input = Input::fetch(&op, "tagged-phone.mp4", (&op, "out/"), &Arc::new(Progress::default())).await.unwrap();
                write(Path::new("ffmpeg"), &mut input, (&op, "out/"), job, &mut HashSet::new(), thumb, PUT).await.unwrap()
            });
            let bytes = std::fs::read(dir.join("out").join(new)).unwrap();
            let classic = bytes.windows(8).enumerate().any(|(i, w)| w[..4] == *b"\xA9nam" && bytes[i + 8..].starts_with(b"data"));
            let keys = bytes.windows(19).any(|w| w == b"com.android.version");
            let thumb = crate::thumbcache::take(&saved[0], bytes.len() as u64).is_some();
            got.push((new, classic, keys, thumb));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, [("tagged-phone.mp4", true, true, true), ("tagged-phone.m4a", true, true, false)]);
    }

    /// The jobs that copy the streams (both audio jobs and "Same as the original") on
    /// `EYECANSEE_VIDEO`, a phone's H.264 or HEVC video with sound, with the FFmpeg of `copier`
    /// and no probe of the encoders. Where the system's FFmpeg has no H.264 and HEVC decoders
    /// (Fedora's ffmpeg-free, issue #67) they work without the download:
    /// `EYECANSEE_VIDEO=… cargo test copy_jobs_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs FFmpeg and a video: EYECANSEE_VIDEO"]
    fn copy_jobs_live() {
        let video = std::env::var("EYECANSEE_VIDEO").expect("EYECANSEE_VIDEO: a phone's video");
        println!("program {:?}, copier {:?}", crate::ffmpeg::program(), crate::ffmpeg::copier());
        crate::ffmpeg::copier().expect("no FFmpeg that copies");
        crate::ffmpeg::start_copy_probe(|| {});
        crate::test_wait::probed(crate::ffmpeg::copy_probed);
        let dir = std::env::temp_dir().join(format!("eyecansee-copy-jobs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&video, dir.join("v.mp4")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let same = crate::ffmpeg::Video { container: 0, encoder: "copy", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        let jobs = [
            ("strip/", crate::batch::Job { audio: Some(AudioJob::Strip), ..Default::default() }),
            ("extract/", crate::batch::Job { audio: Some(AudioJob::Extract), ..Default::default() }),
            ("same/", crate::batch::Job { video: Some(same), ..Default::default() }),
        ];
        for (sub, job) in jobs {
            let p = Arc::new(Progress::default());
            let dest = crate::batch::Dest { op: op.clone(), dir: sub.into(), create: true, home: false };
            rt.block_on(crate::batch::run(&op, vec!["v.mp4".into()], dest, job, p.clone()));
            println!("{sub}: saved {:?}, failed {:?}", p.saved.lock().unwrap(), p.failed.lock().unwrap());
            assert!(p.failed.lock().unwrap().is_empty() && !p.saved.lock().unwrap().is_empty(), "{sub}");
        }
        let strip = about(&dir.join("strip").join("v.mp4"));
        assert!(audio_codecs(&strip).is_empty() && strip.contains("Video:"), "{strip}");
        let same = about(&dir.join("same").join("v.mp4"));
        assert!(!audio_codecs(&same).is_empty() && same.contains("Video:"), "{same}");
        let extracted = std::fs::read_dir(dir.join("extract")).unwrap().count();
        assert!(extracted > 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What `ffmpeg -i` says of a file: its streams and tags.
    fn about(file: &Path) -> String {
        let program = crate::ffmpeg::copier().unwrap();
        let out = crate::ffmpeg::command(&program).args(["-hide_banner", "-i"]).arg(file).output().unwrap();
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    /// The PCM of a Blu-ray or an AVCHD camera, and of a DVD, of videos that `clip` makes in `dir`, the
    /// folder of `op`: taken out into a WAV (audit 30/12 N42.d1), and in the video copied as it is into
    /// an MKV (E.44), with the same samples.
    fn disc_pcm_kept(program: &Path, dir: &Path, op: &Store, clip: impl Fn(&str, &[&str])) {
        let about = |file: &Path| about(&dir.join(file));
        let pcm = [("e.m2ts", "pcm_bluray", "s16", "pcm_s16le"), ("f.m2ts", "pcm_bluray", "s32", "pcm_s24le"), ("g.mpg", "pcm_dvd", "s16", "pcm_s16le")];
        for (name, codec, depth, _) in pcm {
            let muxer = if codec == "pcm_dvd" { "vob" } else { "mpegts" };
            clip(name, &["-map", "0", "-map", "1", "-c:v", "mpeg2video", "-c:a", codec, "-ar", "48000", "-ac", "2", "-sample_fmt", depth, "-f", muxer]);
            assert_eq!(audio_codecs(&about(Path::new(name))), [codec], "{name}: the clip");
        }
        let samples = |file: &Path| crate::ffmpeg::command(program).args(["-v", "error", "-i"]).arg(file).args(["-map", "0:a:0", "-f", "s32le", "-"]).output().unwrap().stdout;
        let same = crate::ffmpeg::Video { container: crate::video_copy::mkv(), encoder: "copy", quality: crate::ffmpeg::Quality::Medium, audio: true, meta: true };
        let extract = crate::batch::Job { audio: Some(AudioJob::Extract), ..Default::default() };
        for (kind, job) in [("wav", extract), ("mkv", crate::batch::Job { video: Some(same), ..Default::default() })] {
            let p = Arc::new(Progress::default());
            let dest = crate::batch::Dest { op: op.clone(), dir: format!("pcm-{kind}/"), create: true, home: false };
            let names = pcm.map(|(name, ..)| name.to_string()).to_vec();
            tokio::runtime::Runtime::new().unwrap().block_on(crate::batch::run(op, names, dest, job, p.clone()));
            println!("PCM into {kind}: saved {:?}, failed {:?}", p.saved.lock().unwrap(), p.failed.lock().unwrap());
            assert!(p.failed.lock().unwrap().is_empty(), "{:?}", p.failed.lock().unwrap());
            for (name, _, _, codec) in pcm {
                let new = Path::new(&format!("pcm-{kind}")).join(name).with_extension(kind);
                let text = about(&new);
                assert_eq!((audio_codecs(&text), text.contains("Video: mpeg2video")), (vec![codec.to_string()], kind == "mkv"), "{name}: {text}");
                let (before, after) = (samples(&dir.join(name)), samples(&dir.join(&new)));
                assert!(!before.is_empty() && before == after, "{name}: {} bytes of samples, {} in the {kind}", before.len(), after.len());
            }
        }
    }

    /// Both jobs through `batch::run` on clips made by FFmpeg with its own encoders, in MP4 (with
    /// subtitles and a timecode track), MKV (two audio tracks and subtitles), MOV and AVI: the
    /// stripped videos keep every other track and the tags, each audio track comes out in the
    /// format of its codec. Run on every system after a change to the arguments:
    /// `cargo test --release audio_jobs_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs FFmpeg"]
    fn audio_jobs_live() {
        // The clips are made by the FFmpeg that encodes, the jobs run with `copier`.
        crate::ffmpeg::start_probe(|| {});
        let program = crate::test_wait::probed(crate::ffmpeg::probed).program.clone();
        println!("{program:?}, copies with {:?}", crate::ffmpeg::copier());
        let dir = std::env::temp_dir().join(format!("eyecansee-audio-jobs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("s.srt"), "1\n00:00:00,000 --> 00:00:00,800\nMade-up line\n").unwrap();
        let clip = |name: &str, extra: &[&str]| {
            let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-f", "lavfi", "-i", "sine=frequency=880:duration=1"].map(String::from).to_vec();
            a.extend(extra.iter().map(|s| s.replace("{dir}", &dir.to_string_lossy())));
            a.extend(["-metadata", "title=Made-up title", "-metadata", "location=+45.0+009.0/"].map(String::from));
            a.push(dir.join(name).to_string_lossy().into());
            let r = crate::ffmpeg::command(&program).args(&a).output().unwrap();
            assert!(r.status.success(), "{name}: {}", String::from_utf8_lossy(&r.stderr));
        };
        let mp4 = ["-movflags", "+use_metadata_tags"];
        clip("a.mp4", &[&["-i", "{dir}/s.srt", "-map", "0", "-map", "1", "-map", "3", "-c:v", "mpeg4", "-c:a", "aac", "-c:s", "mov_text", "-timecode", "00:00:00:00"], &mp4[..]].concat());
        clip("b.mkv", &["-i", "{dir}/s.srt", "-map", "0", "-map", "1", "-map", "2", "-map", "3", "-c:v", "mpeg4", "-c:a:0", "aac", "-c:a:1", "flac", "-c:s", "srt"]);
        clip("c.mov", &[&["-map", "0", "-map", "1", "-c:v", "mpeg4", "-c:a", "aac", "-timecode", "00:00:00:00"], &mp4[..]].concat());
        clip("d.avi", &["-map", "0", "-map", "1", "-c:v", "mpeg4", "-c:a", "pcm_s16le"]);
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let paths: Vec<String> = ["a.mp4", "b.mkv", "c.mov", "d.avi"].map(String::from).into();
        for (job, sub) in [(AudioJob::Strip, "strip/"), (AudioJob::Extract, "extract/")] {
            let p = Arc::new(Progress::default());
            let dest = crate::batch::Dest { op: op.clone(), dir: sub.into(), create: true, home: false };
            rt.block_on(crate::batch::run(&op, paths.clone(), dest, crate::batch::Job { audio: Some(job), ..Default::default() }, p.clone()));
            println!("{job:?}: saved {:?}, failed {:?}", p.saved.lock().unwrap(), p.failed.lock().unwrap());
            assert!(p.failed.lock().unwrap().is_empty());
        }
        for name in ["a.mp4", "b.mkv", "c.mov", "d.avi"] {
            let text = about(&dir.join("strip").join(name));
            assert!(audio_codecs(&text).is_empty() && text.contains("Video: mpeg4"), "{name}: {text}");
            assert!(text.contains("Made-up title"), "{name}: the title is lost\n{text}");
            if name != "d.avi" {
                assert!(text.contains("+45.0"), "{name}: the place is lost\n{text}");
            }
            if name != "c.mov" && name != "d.avi" {
                assert!(text.contains("Subtitle:"), "{name}: the subtitles are lost\n{text}");
            }
        }
        for (name, codec) in [("a.m4a", "aac"), ("b.m4a", "aac"), ("b-2.flac", "flac"), ("c.m4a", "aac"), ("d.wav", "pcm_s16le")] {
            let text = about(&dir.join("extract").join(name));
            assert_eq!(audio_codecs(&text), [codec], "{name}: {text}");
            assert!(!text.contains("Video:"), "{name}: {text}");
            if name != "d.wav" {
                assert!(text.contains("Made-up title"), "{name}: the title is lost\n{text}");
            }
        }
        disc_pcm_kept(&program, &dir, &op, clip);
        // A camera's video with its own preview (`EYECANSEE_PREVIEW_VIDEO`, a dashcam's):
        // the copy without audio has the same preview.
        if let Ok(video) = std::env::var("EYECANSEE_PREVIEW_VIDEO") {
            let original = std::fs::read(&video).unwrap();
            std::fs::write(dir.join("cam.mp4"), &original).unwrap();
            let p = Arc::new(Progress::default());
            let dest = crate::batch::Dest { op: op.clone(), dir: "cam/".into(), create: true, home: false };
            rt.block_on(crate::batch::run(&op, vec!["cam.mp4".into()], dest, crate::batch::Job { audio: Some(AudioJob::Strip), ..Default::default() }, p.clone()));
            let copy = std::fs::read(dir.join("cam").join("cam.mp4")).unwrap();
            let preview = crate::mp4::thumbnail(&original[..original.len().min(crate::mp4::HEAD as usize)]).expect("the original has a preview");
            assert!(copy.windows(preview.len()).any(|w| w == preview), "the preview is not in the copy");
            println!("preview of {} bytes copied", preview.len());
            // Still a whole video: its start and its end decode without errors.
            for at in [["-ss", "0"], ["-sseof", "-1"]] {
                let r = crate::ffmpeg::command(&program).args(["-v", "error"]).args(at).arg("-i").arg(dir.join("cam").join("cam.mp4")).args(["-t", "1", "-f", "null", "-"]).output().unwrap();
                assert!(r.status.success() && r.stderr.is_empty(), "{at:?}: {}", String::from_utf8_lossy(&r.stderr));
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
