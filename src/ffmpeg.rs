//! Converting videos with the `ffmpeg` program, without the interface: the containers and codecs,
//! which encoders of this computer work (`probe`), the arguments of a job (`args`) and the run
//! with its progress (`run`). FFmpeg is the system's when there is one, otherwise the component
//! downloaded once (`component::FFMPEG`). mpv stays for playing and thumbnails.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::batch::Size;
use crate::ffmpeg_tracks::Tracks;
use crate::transform::Turn;

pub(crate) mod playlist;
mod system;
mod unread;

#[cfg(all(test, unix))]
pub(crate) use system::WAITED;
#[cfg(test)]
use system::{MIN_VERSION, parse_version, system, version_text};
pub(crate) use system::{downloaded, system_known, system_looked_up, system_path, system_version};
pub use system::{copier, program, status};
use unread::Cut;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
    Vp9,
    Vp8,
    Mpeg4,
    ProRes,
    Gif,
    /// The streams copied as they are (`-c copy`): no re-encoding, seconds, no loss; the turn and
    /// the size do not apply. The window names it from Fluent (`batch-video-copy`).
    Copy,
}

impl Codec {
    pub fn label(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::Hevc => "HEVC (H.265)",
            Codec::Av1 => "AV1",
            Codec::Vp9 => "VP9",
            Codec::Vp8 => "VP8",
            Codec::Mpeg4 => "MPEG-4",
            Codec::ProRes => "ProRes",
            Codec::Gif => "GIF",
            Codec::Copy => "copy",
        }
    }

    /// FFmpeg's encoders, the graphics card first (NVIDIA, Intel, AMD, Windows' own, VA-API on
    /// Linux), then the processor.
    pub fn encoders(self) -> &'static [&'static str] {
        match self {
            Codec::H264 => &["h264_nvenc", "h264_qsv", "h264_amf", "h264_mf", "h264_vaapi", "libx264", "libopenh264"],
            Codec::Hevc => &["hevc_nvenc", "hevc_qsv", "hevc_amf", "hevc_mf", "hevc_vaapi", "libx265"],
            Codec::Av1 => &["av1_nvenc", "av1_qsv", "av1_amf", "av1_mf", "av1_vaapi", "libsvtav1", "libaom-av1", "librav1e"],
            Codec::Vp9 => &["vp9_qsv", "vp9_vaapi", "libvpx-vp9"],
            Codec::Vp8 => &["libvpx"],
            Codec::Mpeg4 => &["mpeg4"],
            Codec::ProRes => &["prores_ks"],
            Codec::Gif => &["gif"],
            Codec::Copy => &["copy"],
        }
    }
}

pub struct Container {
    pub name: &'static str,
    /// FFmpeg's muxer.
    pub muxer: &'static str,
    pub ext: &'static str,
    pub codecs: &'static [Codec],
    /// Audio encoders, the first one present is used; none: no sound.
    pub audio: &'static [&'static str],
}

pub const CONTAINERS: &[Container] = &[
    Container { name: "MP4", muxer: "mp4", ext: "mp4", codecs: &[Codec::H264, Codec::Hevc, Codec::Av1, Codec::Vp9, Codec::Mpeg4, Codec::Copy], audio: &["aac"] },
    Container {
        name: "MKV",
        muxer: "matroska",
        ext: "mkv",
        codecs: &[Codec::H264, Codec::Hevc, Codec::Av1, Codec::Vp9, Codec::Vp8, Codec::Mpeg4, Codec::ProRes, Codec::Copy],
        audio: &["libopus", "aac"],
    },
    Container { name: "WebM", muxer: "webm", ext: "webm", codecs: &[Codec::Av1, Codec::Vp9, Codec::Vp8, Codec::Copy], audio: &["libopus", "libvorbis"] },
    Container { name: "MOV", muxer: "mov", ext: "mov", codecs: &[Codec::H264, Codec::Hevc, Codec::ProRes, Codec::Copy], audio: &["aac"] },
    Container { name: "AVI", muxer: "avi", ext: "avi", codecs: &[Codec::Mpeg4, Codec::H264, Codec::Copy], audio: &["libmp3lame", "ac3"] },
    Container { name: "GIF", muxer: "gif", ext: "gif", codecs: &[Codec::Gif], audio: &[] },
];

impl Codec {
    /// Fluent id of a line on what it is good for.
    pub fn hint(self) -> &'static str {
        match self {
            Codec::H264 => "video-codec-h264",
            Codec::Hevc => "video-codec-hevc",
            Codec::Av1 => "video-codec-av1",
            Codec::Vp9 => "video-codec-vp9",
            Codec::Vp8 => "video-codec-vp8",
            Codec::Mpeg4 => "video-codec-mpeg4",
            Codec::ProRes => "video-codec-prores",
            Codec::Gif => "video-codec-gif",
            Codec::Copy => "video-codec-copy",
        }
    }
}

/// Fluent id of a line on an encoder: what does the work, how fast, how good.
pub fn hint(encoder: &str) -> &'static str {
    match encoder {
        "libx264" => "video-enc-x264",
        "libx265" => "video-enc-x265",
        "libsvtav1" => "video-enc-svtav1",
        "libaom-av1" => "video-enc-aom",
        "librav1e" => "video-enc-rav1e",
        "libvpx-vp9" | "libvpx" => "video-enc-vpx",
        "libopenh264" => "video-enc-openh264",
        "mpeg4" | "prores_ks" | "gif" => "video-enc-plain",
        "copy" => "video-codec-copy",
        e => match maker(e) {
            "NVIDIA" => "video-enc-nvenc",
            "Intel Quick Sync" => "video-enc-qsv",
            "AMD" => "video-enc-amf",
            "Windows Media Foundation" => "video-enc-mf",
            _ => "video-enc-vaapi",
        },
    }
}

/// Whether the graphics card does the encoding (shown in green in the window). Windows Media
/// Foundation may or may not: not counted.
pub fn hardware(encoder: &str) -> bool {
    matches!(maker(encoder), "NVIDIA" | "Intel Quick Sync" | "AMD" | "VA-API")
}

/// Who makes an encoder, for the list in the window.
pub fn maker(encoder: &str) -> &'static str {
    match encoder.rsplit('_').next() {
        Some("nvenc") => "NVIDIA",
        Some("qsv") => "Intel Quick Sync",
        Some("amf") => "AMD",
        Some("mf") => "Windows Media Foundation",
        Some("vaapi") => "VA-API",
        _ => "CPU",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    High,
    Medium,
    Small,
}

/// What to do with every video; the size and the turn are those of the images (`batch::Job`).
#[derive(Clone, PartialEq, Debug)]
pub struct Video {
    /// Index in `CONTAINERS`.
    pub container: usize,
    pub encoder: &'static str,
    pub quality: Quality,
    pub audio: bool,
    /// Date, place, camera of the original written in the new file.
    pub meta: bool,
}

// ponytail: the first render node only; on a PC with two cards VA-API may sit on the second
const VAAPI_DEVICE: &str = "/dev/dri/renderD128";

/// A graphics card that encodes and can also read, turn and resize the video itself, so the
/// frames never go back to the processor (#33): with NVENC the processor did 16 times less work
/// for the same time (HEVC 1080p, 2026-11-08).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Card {
    Cuda,
    Vaapi,
    Qsv,
}

impl Card {
    fn of(encoder: &str) -> Option<Card> {
        match encoder.rsplit('_').next() {
            Some("nvenc") => Some(Card::Cuda),
            Some("vaapi") => Some(Card::Vaapi),
            Some("qsv") => Some(Card::Qsv),
            _ => None,
        }
    }

    /// The name FFmpeg gives it, in `-hwaccel` and in its filters (`scale_cuda`, `transpose_vaapi`).
    fn name(self) -> &'static str {
        match self {
            Card::Cuda => "cuda",
            Card::Vaapi => "vaapi",
            Card::Qsv => "qsv",
        }
    }
}

/// The turn as one transposition of the card's filter: the same picture as `Turn::video_filters`.
fn card_turn(turn: Turn) -> Option<&'static str> {
    match turn.parts() {
        (false, 0) => None,
        (false, 1) => Some("clock"),
        (false, 2) => Some("reversal"),
        (false, _) => Some("cclock"),
        (true, 0) => Some("hflip"),
        (true, 1) => Some("clock_flip"),
        (true, 2) => Some("vflip"),
        (true, _) => Some("cclock_flip"),
    }
}

/// The filters done by the card: turn, then size and, for H.264, 8 bits (a phone's 10-bit HDR
/// video as H.264 would be "High 10", which almost nothing plays).
fn card_filters(card: Card, encoder: &str, size: Size, enlarge: bool, turn: Turn) -> Vec<String> {
    let c = card.name();
    let mut f: Vec<String> = card_turn(turn)
        .map(|d| match (card, d) {
            // vpp_qsv names the two flipped quarter turns the other way round (frames compared on an Intel UHD, 2026-11-08).
            (Card::Qsv, "clock_flip") => "vpp_qsv=transpose=cclock_hflip".to_string(),
            (Card::Qsv, "cclock_flip") => "vpp_qsv=transpose=clock_hflip".to_string(),
            (Card::Qsv, d) => format!("vpp_qsv=transpose={d}"),
            _ => format!("transpose_{c}=dir={d}"),
        })
        .into_iter()
        .collect();
    let scaled = if card == Card::Qsv { qsv_scale(size, enlarge) } else { scale(size, enlarge).map(|s| s.trim_start_matches("scale=").to_string()) };
    let parts: Vec<String> = scaled.into_iter().chain(encoder.starts_with("h264_").then(|| "format=nv12".to_string())).collect();
    if !parts.is_empty() {
        f.push(format!("scale_{c}={}", parts.join(":")));
    }
    f
}

/// The encoder's options for a quality, from the best to the smallest file.
fn quality_args(encoder: &str, q: Quality) -> Vec<String> {
    let i = q as usize;
    let pick = |v: [u32; 3]| v[i].to_string();
    let a: Vec<String> = match encoder {
        "libx264" | "libx265" => vec!["-crf".into(), pick([18, 23, 28]), "-preset".into(), "medium".into()],
        "libsvtav1" => vec!["-crf".into(), pick([24, 32, 40]), "-preset".into(), "8".into()],
        "libaom-av1" => vec!["-crf".into(), pick([24, 32, 40]), "-b:v".into(), "0".into(), "-cpu-used".into(), "6".into(), "-row-mt".into(), "1".into()],
        "librav1e" => vec!["-qp".into(), pick([60, 90, 120])],
        "libvpx-vp9" => vec!["-crf".into(), pick([24, 32, 40]), "-b:v".into(), "0".into(), "-row-mt".into(), "1".into(), "-cpu-used".into(), "4".into()],
        "libvpx" => vec!["-crf".into(), pick([8, 16, 30]), "-b:v".into(), "10M".into()],
        "libopenh264" => vec!["-b:v".into(), format!("{}M", pick([8, 4, 2]))],
        "mpeg4" => vec!["-q:v".into(), pick([3, 5, 8])],
        "prores_ks" => vec!["-profile:v".into(), pick([3, 2, 0])],
        e if e.ends_with("_nvenc") => vec!["-rc".into(), "vbr".into(), "-cq".into(), pick([19, 25, 31]), "-b:v".into(), "0".into(), "-preset".into(), "p5".into()],
        // `:v`: a bare `-global_quality` reaches the audio encoder too, and libopus refuses it
        // ("Quality-based encoding not supported"; seen on the POCO test from Windows).
        // ICQ (`-global_quality`) is not there for VP9 on QSV ("device failed", Intel iGPU on
        // Fedora, FFmpeg 8.1): a fixed quantizer instead.
        "vp9_qsv" => vec!["-q:v".into(), pick([20, 25, 30])],
        e if e.ends_with("_qsv") => vec!["-global_quality:v".into(), pick([20, 25, 30])],
        e if e.ends_with("_amf") => ["-rc", "cqp", "-qp_i", "", "-qp_p", "", "-qp_b", ""].iter().map(|s| if s.is_empty() { pick([20, 25, 30]) } else { s.to_string() }).collect(),
        // No `-hw_encoding 1`: "format negotiation failed" on a laptop with two cards (2026-10-29).
        e if e.ends_with("_mf") => vec!["-rate_control".into(), "quality".into(), "-quality".into(), pick([80, 65, 50])],
        e if e.ends_with("_vaapi") => vec!["-rc_mode".into(), "CQP".into(), "-global_quality:v".into(), pick([20, 25, 30])],
        _ => Vec::new(),
    };
    a
}

/// The filters for a size: sides even, as most codecs want them; smaller videos left as they are
/// unless `enlarge`.
fn scale(size: Size, enlarge: bool) -> Option<String> {
    match size {
        Size::Same => None,
        Size::Percent(p) => {
            let p = if enlarge { p } else { p.min(100) };
            (p != 100).then(|| format!("scale=w='trunc(iw*{p}/200)*2':h=-2"))
        }
        Size::Fit(w, h) if enlarge => Some(format!("scale=w={w}:h={h}:force_original_aspect_ratio=decrease:force_divisible_by=2")),
        Size::Fit(w, h) => Some(format!("scale=w='min({w},iw)':h='min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2")),
        // Pictures only (`Size::for_videos`): Convert and resize keeps them off with videos.
        _ => None,
    }
}

/// `scale`'s sizes for `scale_qsv`, which neither keeps the proportions nor evens the sides by itself.
fn qsv_scale(size: Size, enlarge: bool) -> Option<String> {
    let factor = match size {
        Size::Same => return None,
        Size::Percent(p) => {
            let p = if enlarge { p } else { p.min(100) };
            if p == 100 {
                return None;
            }
            format!("{p}/100")
        }
        Size::Fit(w, h) if enlarge => format!("min({w}/iw,{h}/ih)"),
        Size::Fit(w, h) => format!("min(1,min({w}/iw,{h}/ih))"),
        _ => return None,
    };
    // Rounded as `force_divisible_by` does: 405 px becomes 406, as on the processor.
    Some(format!("w='round(iw*{factor}/2)*2':h='round(ih*{factor}/2)*2'"))
}

/// The arguments of ffmpeg for one video. `audio_encoders`: those this FFmpeg has. FFmpeg turns
/// the picture as the phone recorded it by itself; `turn` comes after.
/// `(input, output)`: the files. `tags`: container tags added to the file (`-metadata`) when `v.meta`, such as a dashcam's position.
/// Every audio track FFmpeg can read goes, and every subtitle of `tracks` the container can hold (#442, `ffmpeg_tracks`).
/// `on_card`: the video read, turned and resized by the encoder's card (`Probe::card` says where it works).
#[allow(clippy::too_many_arguments)]
pub fn args(v: &Video, size: Size, enlarge: bool, turn: Turn, on_card: bool, (input, output): (&str, &str), audio_encoders: &[String], (tags, tracks): (&[(String, String)], &Tracks)) -> Vec<String> {
    let c = &CONTAINERS[v.container];
    let vaapi = v.encoder.ends_with("_vaapi");
    let copy = v.encoder == "copy";
    let card = Card::of(v.encoder).filter(|_| on_card && !copy);
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"].map(String::from).to_vec();
    if vaapi {
        a.extend(["-vaapi_device".into(), VAAPI_DEVICE.into()]);
    }
    if let Some(card) = card {
        a.extend(["-hwaccel".into(), card.name().into(), "-hwaccel_output_format".into(), card.name().into()]);
    }
    if copy {
        // An AVI's B-frames have no times: Matroska refused them ("unknown timestamp").
        a.extend(["-fflags".into(), "+genpts".into()]);
    }
    a.extend(self::input(input));
    a.extend(["-map".into(), "0:V:0".into()]);
    // Copied: the sound as it is, whatever encoders this FFmpeg has (`video_copy` checked that
    // the container holds it).
    let audio = if copy { Some(&"copy") } else { c.audio.iter().find(|e| audio_encoders.iter().any(|a| a == *e)) }.filter(|_| v.audio);
    if audio.is_some() {
        a.extend(crate::ffmpeg_tracks::audio_maps(tracks));
    }
    a.extend(crate::ffmpeg_tracks::subtitle_maps(c.muxer, tracks));
    a.extend(crate::ffmpeg_tracks::marks_kept(c.muxer).iter().map(|s| s.to_string()));
    let filters: Vec<String> = match card {
        _ if copy => Vec::new(),
        Some(card) => card_filters(card, v.encoder, size, enlarge, turn),
        None => {
            let mut f: Vec<String> = turn.video_filters().into_iter().map(String::from).collect();
            f.extend(scale(size, enlarge));
            if vaapi {
                f.push("format=nv12,hwupload".into());
            }
            f
        }
    };
    if !filters.is_empty() {
        a.extend(["-vf".into(), filters.join(",")]);
    }
    a.extend(["-c:v".into(), v.encoder.into()]);
    a.extend(quality_args(v.encoder, v.quality));
    // 8 bits: a phone's 10-bit HDR video as H.264 would be "High 10", which almost nothing plays.
    // On the card `card_filters` does it.
    if matches!(v.encoder, "libx264" | "libopenh264" | "mpeg4") {
        a.extend(["-pix_fmt".into(), "yuv420p".into()]);
    }
    match audio {
        Some(_) if copy => a.extend(crate::ffmpeg_tracks::audio_copied(tracks)),
        Some(e) => a.extend(["-c:a".into(), e.to_string(), "-b:a".into(), ["192k", "128k", "96k"][v.quality as usize].into()]),
        None => a.push("-an".into()),
    }
    a.extend(crate::ffmpeg_tracks::subtitle_codecs(c.muxer, tracks));
    a.extend(["-dn".into(), "-map_metadata".into(), if v.meta { "0" } else { "-1" }.into()]);
    if v.meta {
        for (k, value) in tags {
            a.extend(["-metadata".into(), format!("{k}={value}")]);
        }
    } else {
        a.extend(crate::ffmpeg_tracks::languages(c.muxer, tracks, audio.is_some()));
    }
    if matches!(c.muxer, "mp4" | "mov") {
        // MP4 writes only a few tags unless asked: the phone's place and model are among the others.
        // `mp4::tags` then puts the title and the like where File Explorer looks (#457).
        a.extend(["-movflags".into(), if v.meta { "+faststart+use_metadata_tags" } else { "+faststart" }.into()]);
    }
    a.extend(["-f".into(), c.muxer.into(), output.into()]);
    a
}

/// `args` of an MP4 or a MOV without `+faststart`: FFmpeg writes `moov` last, where the camera's
/// own preview can be added (`mp4::copy_preview`, TD1). Every other argument as it was.
pub fn without_faststart(mut a: Vec<String>) -> Vec<String> {
    if let Some(at) = a.iter().position(|s| s == "-movflags") {
        let flags = a[at + 1].replace("+faststart", "");
        if flags.is_empty() {
            a.drain(at..at + 2);
        } else {
            a[at + 1] = flags;
        }
    }
    a
}

/// Before the `-i` of a file of the user: FFmpeg opens nothing from the network. Other files of this
/// computer it would: a file that names some never gets here (`playlist`). The program's own inputs
/// (`lavfi`, `-`) need nothing.
pub(crate) const ONLY_FILES: [&str; 2] = ["-protocol_whitelist", "file,pipe"];

/// `-i input`, a file of the user, with `ONLY_FILES` before it.
pub(crate) fn input(input: &str) -> [String; 4] {
    [ONLY_FILES[0], ONLY_FILES[1], "-i", input].map(String::from)
}

/// `ffmpeg -i file` without an output: it lists the streams and tags of a file of the user, then
/// ends with an error.
pub(crate) fn describe(program: &Path, file: &Path) -> Command {
    let mut c = command(program);
    c.arg("-hide_banner").args(ONLY_FILES).arg("-i").arg(file);
    c
}

pub(crate) fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    // No console window flashing up for every video.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// What FFmpeg can do on this computer.
#[derive(Debug, Default)]
pub struct Probe {
    pub program: PathBuf,
    /// Video encoders that made a file, in the order of `Codec::encoders`.
    pub video: Vec<&'static str>,
    /// Those of `video` whose card also turned and resized the frames itself (`args`' `on_card`).
    pub card: Vec<&'static str>,
    pub audio: Vec<String>,
}

impl Probe {
    /// A card encoder works here but the card cannot also read, turn and resize: the system's
    /// FFmpeg of Fedora 44 (8.1.3) has no `transpose_cuda` (2026-11-09).
    pub fn card_short(&self) -> bool {
        self.video.iter().any(|e| Card::of(e).is_some() && !self.card.contains(e))
    }

    /// Encoders of `codec` that work here (`copy` always: nothing is encoded).
    pub fn of(&self, codec: Codec) -> Vec<&'static str> {
        codec.encoders().iter().copied().filter(|e| *e == "copy" || self.video.contains(e)).collect()
    }
}

static PROBE: OnceLock<Probe> = OnceLock::new();
static PROBING: AtomicBool = AtomicBool::new(false);

/// The result of `start_probe`, once there.
pub fn probed() -> Option<&'static Probe> {
    PROBE.get()
}

static COPY_PROBE: OnceLock<Probe> = OnceLock::new();
static COPY_PROBING: AtomicBool = AtomicBool::new(false);

/// What copies the streams ("Same as the original"): the probe of `start_probe` when there is
/// one, else that of `start_copy_probe`.
pub fn copy_probed() -> Option<&'static Probe> {
    probed().or_else(|| COPY_PROBE.get())
}

/// With no `program` but a `copier`: its audio encoders read in the background (`args` keeps the
/// sound by them), no video encoder tried; `done` when ready.
pub fn start_copy_probe(done: impl Fn() + Send + 'static) {
    if COPY_PROBE.get().is_some() || COPY_PROBING.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(program) = copier() else {
        COPY_PROBING.store(false, Ordering::Relaxed);
        return;
    };
    crate::logging::spawn_named("ffmpeg-copy-probe", move || {
        let _ = COPY_PROBE.set(Probe { audio: audio_encoders(&program), program, ..Default::default() });
        done();
    });
}

/// Tries every encoder in the background (a second or two, once per session); `done` when ready.
/// Listed is not enough: NVENC is listed without an NVIDIA card. Nothing without an FFmpeg.
pub fn start_probe(done: impl Fn() + Send + 'static) {
    if PROBE.get().is_some() || PROBING.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(program) = program() else {
        PROBING.store(false, Ordering::Relaxed);
        return;
    };
    crate::logging::spawn_named("ffmpeg-probe", move || {
        let mut p = probe(program);
        // "Automatic": the downloaded one too, when the system's leaves work to the processor
        // that the card could do; the one that does more on the card is kept.
        let automatic = crate::engine::choice() == crate::settings::EngineChoice::SystemIfRecent;
        if automatic && p.card_short()
            && let Some(other) = downloaded().filter(|d| *d != p.program).map(probe)
            && other.card.len() > p.card.len()
        {
            p = other;
        }
        let _ = PROBE.set(p);
        done();
    });
}

/// Every encoder of `program` tried, then the card ones with the card doing it all.
fn probe(program: PathBuf) -> Probe {
    let all: Vec<&'static str> = CONTAINERS.iter().flat_map(|c| c.codecs).flat_map(|c| c.encoders()).copied().collect();
    let mut wanted: Vec<&'static str> = Vec::new();
    for e in all {
        if !wanted.contains(&e) {
            wanted.push(e);
        }
    }
    let works: Vec<bool> = std::thread::scope(|s| {
        let jobs: Vec<_> = wanted.iter().map(|e| s.spawn(|| try_encoder(&program, e))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or(false)).collect()
    });
    let video: Vec<&'static str> = wanted.iter().zip(works).filter(|(_, ok)| *ok).map(|(e, _)| *e).collect();
    let on_card: Vec<&'static str> = video.iter().copied().filter(|e| Card::of(e).is_some()).collect();
    let card_works: Vec<bool> = std::thread::scope(|s| {
        let jobs: Vec<_> = on_card.iter().map(|e| s.spawn(|| try_card(&program, e))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or(false)).collect()
    });
    let card = on_card.into_iter().zip(card_works).filter(|(_, ok)| *ok).map(|(e, _)| e).collect();
    let probe = Probe { audio: audio_encoders(&program), program, video, card };
    log!("ffmpeg {:?}: {:?}, on the card {:?}", probe.program, probe.video, probe.card);
    probe
}

/// "Automatic", the system's FFmpeg in use and leaving card work to the processor, nothing
/// downloaded (or `downloading` now): the conversion page offers the download, used from the next
/// start (the probe is done once).
pub fn download_better(downloading: bool) -> bool {
    let system = probed().is_some_and(|p| p.card_short() && Some(&p.program) != downloaded().as_ref());
    crate::engine::choice() == crate::settings::EngineChoice::SystemIfRecent && system && (downloading || downloaded().is_none())
}

/// The longest wait for the probe of one encoder: a driver that hangs would keep the list
/// "checking" (#274).
pub(crate) const PROBE_LIMIT: Duration = Duration::from_secs(10);

/// Ten black frames through `encoder`, written nowhere, within `PROBE_LIMIT`.
fn try_encoder(program: &Path, encoder: &str) -> bool {
    let mut c = command(program);
    c.args(["-hide_banner", "-loglevel", "error"]);
    let vaapi = encoder.ends_with("_vaapi");
    if vaapi {
        c.args(["-vaapi_device", VAAPI_DEVICE]);
    }
    c.args(["-f", "lavfi", "-i", "color=c=black:s=256x144:r=25:d=0.4"]);
    if vaapi {
        c.args(["-vf", "format=nv12,hwupload"]);
    }
    // With the options of a real conversion: vp9_qsv encoded the probe and refused them.
    c.args(["-c:v", encoder]).args(quality_args(encoder, Quality::Medium)).args(["-f", "null", "-"]);
    probe_ran(&mut c)
}

/// A probe run to its end within `PROBE_LIMIT`, successfully; killed when it takes longer.
fn probe_ran(c: &mut Command) -> bool {
    let Ok(mut child) = c.stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let start = Instant::now();
    wait_or_stop(&mut child, || start.elapsed() > PROBE_LIMIT).is_ok_and(|s| s.success())
}

/// Ten black frames put on `encoder`'s card, turned and halved there, then encoded: whether a
/// conversion can stay on the card. Reading a real video there is tried by the conversion, which
/// falls back on the processor (`batch::video`).
fn try_card(program: &Path, encoder: &str) -> bool {
    let Some(card) = Card::of(encoder) else { return false };
    // Each FFmpeg within `PROBE_LIMIT`, as the encoder's probe (audit V.6).
    let ok = probe_ran;
    let filters = card_filters(card, encoder, Size::Percent(50), false, Turn::default().then(crate::transform::Op::Cw)).join(",");
    // Not smaller: turned and halved it must stay 160 px wide or more, the least NVENC takes.
    let black = ["-f", "lavfi", "-i", "color=c=black:s=640x360:r=25:d=0.4"];
    let mut clip = None;
    let mut c = command(program);
    c.args(["-hide_banner", "-loglevel", "error"]);
    match card {
        Card::Cuda => c.args(["-init_hw_device", "cuda=gpu", "-filter_hw_device", "gpu"]).args(black).args(["-vf", &format!("format=nv12,hwupload,{filters}")]),
        Card::Vaapi => c.args(["-vaapi_device", VAAPI_DEVICE]).args(black).args(["-vf", &format!("format=nv12,hwupload,{filters}")]),
        // Frames uploaded to QSV fail on Windows ("Could not create the texture", Intel UHD,
        // 2026-11-08): a clip of this encoder read there instead, as a conversion does.
        Card::Qsv => {
            let Ok(file) = card_clip(encoder) else { return false };
            let mut make = command(program);
            make.args(["-hide_banner", "-loglevel", "error", "-y"]).args(black).args(["-c:v", encoder]).args(quality_args(encoder, Quality::Medium)).arg(&file);
            if !ok(&mut make) {
                let _ = std::fs::remove_file(&file);
                return false;
            }
            c.args(["-hwaccel", "qsv", "-hwaccel_output_format", "qsv", "-i"]).arg(clip.insert(file)).args(["-vf", &filters])
        }
    };
    c.args(["-c:v", encoder]).args(quality_args(encoder, Quality::Medium)).args(["-f", "null", "-"]);
    let works = ok(&mut c);
    if let Some(clip) = clip {
        let _ = std::fs::remove_file(clip);
    }
    works
}

/// The clip `try_card` makes with `encoder` for QSV: a new private file under a random name
/// (`ffmpeg_files::temp`), FFmpeg writes into it with `-y`.
fn card_clip(encoder: &str) -> std::io::Result<PathBuf> {
    crate::ffmpeg_files::temp("card", &format!("{encoder}.mkv"))
}

/// Audio encoders of `ffmpeg -encoders` (lines " A..... name  description"). When it does not answer, all
/// those EyeCanSee uses: a file whose one is not there fails and is said, where a video came out
/// without its sound, unsaid (R20.1).
fn audio_encoders(program: &Path) -> Vec<String> {
    let Some((list, _)) = system::asked(program, &["-hide_banner", "-encoders"]) else {
        let sounds = crate::audio_convert::FORMATS.iter().map(|f| f.encoder);
        return CONTAINERS.iter().flat_map(|c| c.audio).copied().chain(sounds).map(String::from).collect();
    };
    parse_list(&String::from_utf8_lossy(&list), 'A')
}

/// The names of `kind` ('A' audio, 'V' video) in the list of `ffmpeg -encoders` or `-decoders`.
fn parse_list(list: &str, kind: char) -> Vec<String> {
    // The legend above the dashes has lines like " A..... = Audio".
    let codecs = list.lines().skip_while(|l| !l.trim_start().starts_with("---")).skip(1);
    codecs.filter(|l| l.trim_start().starts_with(kind)).filter_map(|l| l.split_whitespace().nth(1)).map(String::from).collect()
}

/// Runs ffmpeg with `args`; `progress` gets 0 to 1. `cancel` stops it: the caller removes what
/// was written. The error is ffmpeg's last lines; one too when the input can no longer be read to its
/// end, which FFmpeg takes for a success: in doubt it is read again (`unread`), and a damaged one is
/// converted as far as it goes.
pub fn run(program: &Path, args: &[String], progress: impl Fn(f32), cancel: &AtomicBool) -> Result<(), String> {
    run_and(program, args, progress, cancel, |cut| unread::keeps(program, args, cut, cancel))
}

/// `run` for a new file that takes the place of its input: one not read to its end is an error, damaged
/// too, and the original stays.
pub fn run_over(program: &Path, args: &[String], progress: impl Fn(f32), cancel: &AtomicBool) -> Result<(), String> {
    run_and(program, args, progress, cancel, |_| false)
}

/// `run`, with `keeps` telling whether a new file cut short is good.
fn run_and(program: &Path, args: &[String], progress: impl Fn(f32), cancel: &AtomicBool, keeps: impl FnOnce(&Cut) -> bool) -> Result<(), String> {
    let Some(cut) = ran(program, args, progress, cancel)? else { return Ok(()) };
    let kept = keeps(&cut);
    // Also while it was read again.
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    if kept { Ok(()) } else { Err(crate::fault::said(crate::fault::JOB_UNREADABLE, "")) }
}

/// FFmpeg run to its end (`run`): why it did not read its input to the end, if it says so.
fn ran(program: &Path, args: &[String], progress: impl Fn(f32), cancel: &AtomicBool) -> Result<Option<Cut>, String> {
    let mut child = command(program).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    // stderr: the length of the input ("Duration: 00:01:02.03"), and the last lines for an error.
    let length = Arc::new(Mutex::new(None::<f64>));
    let tail = Arc::new(Mutex::new(Vec::<String>::new()));
    let cut = Arc::new(Mutex::new(None::<Cut>));
    let input = args.iter().skip_while(|a| *a != "-i").nth(1).cloned().unwrap_or_default();
    let (l, t, c, err) = (length.clone(), tail.clone(), cut.clone(), child.stderr.take().expect("piped"));
    let reader = crate::logging::spawn_named("ffmpeg-stderr", move || {
        for line in lossy_lines(err) {
            if let Some(d) = line.trim().strip_prefix("Duration: ").and_then(|d| clock(d.split(',').next()?)) {
                l.lock().unwrap().get_or_insert(d);
            }
            let (why, mut c) = (unread::cut_short(&line, &input), c.lock().unwrap());
            if why > *c {
                // Here, not only with the last lines: an encoder may count its work after it. Not each of
                // the same kind: a damaged file may give thousands.
                log!("ffmpeg could not read its input to the end: {line}");
                *c = why;
            }
            let mut t = t.lock().unwrap();
            t.push(line);
            if t.len() > 8 {
                // A full disk, or one gone, is said before what an encoder counts at its end (libx264,
                // 18 lines).
                let at = t.iter().position(|l| !disk_full(l) && !l.contains("Input/output error")).unwrap_or(0);
                t.remove(at);
            }
        }
    });
    let out = child.stdout.take().expect("piped");
    // Cancel is checked apart from the output: FFmpeg may print nothing for long (#274).
    let status = std::thread::scope(|s| {
        let waiter = std::thread::Builder::new().name("ffmpeg-wait".into()).spawn_scoped(s, || wait_or_stop(&mut child, || cancel.load(Ordering::Relaxed))).expect("spawn");
        for line in lossy_lines(out) {
            // No progress from a length of zero ("Duration: 00:00:00.00"), it would be NaN (#275).
            if let (Some(us), Some(total)) = (line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()), length.lock().unwrap().filter(|t| *t > 0.0)) {
                progress((us / 1e6 / total).clamp(0.0, 1.0) as f32);
            }
        }
        waiter.join().expect("ffmpeg-wait").map_err(|e| e.to_string())
    })?;
    progress(1.0);
    let _ = reader.join();
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    let tail = tail.lock().unwrap();
    if status.success() {
        let cut = cut.lock().unwrap().take();
        if let Some(why) = &cut {
            log!("ffmpeg ended with 0, the new file is cut short ({why:?}): {}", tail.join("\n"));
        }
        return Ok(cut);
    }
    // Nothing written (a crash, a process killed): said in the user's words, with the exit code
    // ("none" when a signal stopped it) (Q40).
    if tail.iter().all(|l| l.trim().is_empty()) {
        return Err(crate::fault::said(SILENT, status.code().map_or_else(|| "none".to_string(), |c| c.to_string())));
    }
    Err(tail.join("\n"))
}

/// Whether a line of FFmpeg, or an error, says that the disk is full: the system's words, always in
/// English there.
pub(crate) fn disk_full(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("no space left on device") || line.contains("disk quota exceeded")
}

/// The error of an FFmpeg that stopped without writing why (`run`), with its exit code.
pub const SILENT: &str = "ffmpeg-stopped-silent";

/// The lines of `r`, also those that are not UTF-8 (a tag of the input in Latin-1): `lines()`
/// ends at the first of them, and with it the progress and the error text (#273).
fn lossy_lines(r: impl std::io::Read) -> impl Iterator<Item = String> {
    let mut r = BufReader::new(r);
    std::iter::from_fn(move || {
        let mut line = Vec::new();
        match r.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(String::from_utf8_lossy(&line).trim_end_matches(['\n', '\r']).to_string()),
        }
    })
}

/// Waits for `child`, asking `stop` every 100 ms; when it says so the child is killed.
pub(crate) fn wait_or_stop(child: &mut Child, stop: impl Fn() -> bool) -> std::io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if stop() {
            let _ = child.kill();
            return child.wait();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Seconds of "01:02:03.45".
fn clock(s: &str) -> Option<f64> {
    let mut parts = s.trim().split(':');
    let (h, m, sec) = (parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?);
    Some(h * 3600.0 + m * 60.0 + sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #398: the first Convert… of a session, with a video, an audio file or an audio job, asks
    /// nothing of the system's FFmpeg on the thread of the window: it is looked for in the
    /// background (a fake `ffmpeg` that sleeps first in `PATH`) and the window says it is checking.
    #[test]
    #[cfg(unix)]
    fn convert_waits_for_no_ffmpeg() {
        use crate::audit_family_1::{Harness, folder, own_folder_with_slow_ffmpeg};
        if own_folder_with_slow_ffmpeg("ffmpeg::tests::convert_waits_for_no_ffmpeg") {
            return;
        }
        let dir = folder("slow-ffmpeg", &["a.mp4", "b.mp3"]);
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        WAITED.with(|w| w.set(0));
        let paths: Vec<String> = h.app.files().iter().map(|f| f.path.clone()).collect();
        let mut checking = false;
        for open in [
            |app: &mut crate::App, p: &str| app.open_batch(Some(p.to_string())),
            |app: &mut crate::App, p: &str| app.open_audio(crate::audio_job::AudioJob::Strip, Some(p.to_string())),
        ] {
            for p in &paths {
                h.app.batch = None;
                open(&mut h.app, p);
                for _ in 0..3 {
                    h.frame(Vec::new());
                    checking |= h.visible(&h.app.i18n.t("batch-video-checking"));
                }
            }
        }
        assert_eq!(WAITED.with(std::cell::Cell::get), 0, "the window asked for the system's FFmpeg");
        assert!(checking, "the window did not say it was checking");
    }
    use crate::transform::Op;

    /// #190: the clip of the card's probe (QSV) was named by the process number and the encoder,
    /// worked out beforehand by anyone on the computer, with the app's name even in the test copy,
    /// and FFmpeg made it with the permissions of any new file. A new file only its owner can
    /// read, under the test copy's own name, another one each time.
    #[test]
    #[cfg(unix)]
    fn card_clip_is_private_and_not_guessed() {
        use std::os::unix::fs::PermissionsExt;
        let (a, b) = (card_clip("h264_qsv").unwrap(), card_clip("h264_qsv").unwrap());
        let mode = std::fs::metadata(&a).map(|m| m.permissions().mode() & 0o777);
        println!("{} {}: {mode:?}", a.display(), b.display());
        let _ = (std::fs::remove_file(&a), std::fs::remove_file(&b));
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(&format!("{}-card-", crate::test_copy::NAME)) && name.ends_with(".mkv"), "{name}");
        assert_ne!(a, b, "the same name each time");
        assert!(mode.as_ref().is_ok_and(|m| m & 0o077 == 0), "{mode:?}");
    }

    #[test]
    fn versions() {
        assert_eq!(version_text("ffmpeg version 8.1.3 Copyright (c) 2000-2026 the FFmpeg developers\nbuilt with gcc"), "8.1.3");
        assert_eq!(parse_version("8.1.3"), Some((8, 1)));
        assert_eq!(parse_version("n9.0-20261026"), Some((9, 0)));
        assert_eq!(parse_version("n9.1-7-gb19b76de55-20261129"), Some((9, 1)));
        assert_eq!(parse_version("7.1"), Some((7, 1)));
        assert_eq!(parse_version("4"), Some((4, 0)));
        assert_eq!(parse_version("N-121000-g1234567"), None, "a git build: taken as recent");
        assert_eq!(parse_version(""), None);
        assert!(Some((4, 4)) >= Some(MIN_VERSION) && (4, 2) < MIN_VERSION);
    }

    /// Audit 8/12 S8.3: every `-i` of a file of the user (conversion, audio taken off or out,
    /// rotation, audio conversion, the streams listed) comes after `-protocol_whitelist file,pipe`.
    #[test]
    fn s8_3_files_of_the_user_read_as_files_only() {
        let v = Video { container: 0, encoder: "libx264", quality: Quality::Medium, audio: true, meta: true };
        let sound = crate::audio_convert::Sound { format: 0, quality: Quality::Medium };
        let mut all: Vec<(&str, Vec<String>)> = vec![
            ("convert", args(&v, Size::Same, false, Turn::default(), false, ("in.mov", "out.mp4"), &["aac".into()], (&[], &Tracks::default()))),
            ("strip", crate::audio_job::strip_args("in.mp4", "out.mp4", true)),
            ("extract", crate::audio_job::extract_args("in.mp4", &["a.m4a".to_string()], &[])),
            ("turn", crate::video_turn::args("in.mkv", "out.mkv", 90)),
            ("audio", crate::audio_convert::args(sound, ("in.mp3", "out.mp3"), true)),
        ];
        let described: Vec<String> = describe(Path::new("ffmpeg"), Path::new("in.mp4")).get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        all.push(("describe", described));
        for (name, a) in all {
            let inputs: Vec<usize> = a.iter().enumerate().filter(|(_, x)| *x == "-i").map(|(i, _)| i).collect();
            assert!(!inputs.is_empty(), "{name}: no input");
            for i in inputs {
                assert!(i >= 2 && a[i - 2..i] == ONLY_FILES, "{name}: {}", a.join(" "));
            }
        }
    }

    /// TD1: without `+faststart` only that flag goes; the other ones and every other argument stay.
    #[test]
    fn arguments_without_faststart() {
        let v = Video { container: 0, encoder: "libx264", quality: Quality::Medium, audio: true, meta: true };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("in.mp4", "out.mp4"), &["aac".into()], (&[], &Tracks::default()));
        let b = without_faststart(a.clone());
        assert_eq!(b.join(" "), a.join(" ").replace("+faststart+use_metadata_tags", "+use_metadata_tags"));
        let v = Video { container: 3, meta: false, ..v };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("in.mp4", "out.mov"), &["aac".into()], (&[], &Tracks::default()));
        assert_eq!(without_faststart(a.clone()).join(" "), a.join(" ").replace(" -movflags +faststart", ""));
        // No flags to take away (MKV): the same arguments.
        let v = Video { container: 1, ..v };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("in.mp4", "out.mkv"), &["aac".into()], (&[], &Tracks::default()));
        assert_eq!(without_faststart(a.clone()), a);
    }

    #[test]
    fn arguments() {
        let v = Video { container: 0, encoder: "libx264", quality: Quality::Medium, audio: true, meta: true };
        let turn = Turn::default().then(Op::FlipH).then(Op::Cw);
        let a = args(&v, Size::Fit(1920, 1080), false, turn, false, ("in.mov", "out.mp4"), &["aac".into()], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-i in.mov -map 0:V:0 -map 0:a? -vf"), "{a}");
        assert!(a.contains("-vf hflip,transpose=clock,scale=w='min(1920,iw)':h='min(1080,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"), "{a}");
        assert!(a.contains("-c:v libx264 -crf 23 -preset medium -pix_fmt yuv420p -c:a aac -b:a 128k"), "{a}");
        assert!(a.ends_with("-map_metadata 0 -movflags +faststart+use_metadata_tags -f mp4 out.mp4"), "{a}");
        // No audio encoder for WebM here: no sound. No metadata, no filters.
        let v = Video { container: 2, encoder: "libsvtav1", quality: Quality::High, audio: true, meta: false };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &["aac".into()], (&[("location".to_string(), "+12.5+067.8/".to_string())], &Tracks::default())).join(" ");
        assert!(a.contains("-c:v libsvtav1 -crf 24 -preset 8 -an -sn -dn -map_metadata -1 -f webm b"), "{a}");
        assert!(!a.contains("-vf") && !a.contains("-metadata"), "{a}"); // no tags without meta
        let v = Video { meta: true, ..v };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &[], (&[("location".to_string(), "+12.5+067.8/".to_string())], &Tracks::default())).join(" ");
        assert!(a.contains("-map_metadata 0 -metadata location=+12.5+067.8/ -f webm b"), "{a}");
        // Copy: no filters, no quality, the sound copied too.
        let v = Video { container: 0, encoder: "copy", quality: Quality::Small, audio: true, meta: true };
        let a = args(&v, Size::Percent(50), false, Turn::default().then(Op::Cw), false, ("a", "b"), &["aac".into()], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-fflags +genpts -protocol_whitelist file,pipe -i a -map 0:V:0 -map 0:a? -c:v copy -c:a copy -sn -dn -map_metadata 0"), "{a}");
        assert!(!a.contains("-vf"), "{a}");
        // Copied into WebM: the sound kept without an Opus or Vorbis encoder here.
        let v = Video { container: 2, ..v };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &[], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-c:v copy -c:a copy -sn -dn -map_metadata 0 -f webm b"), "{a}");
        // VA-API: the device, and frames uploaded to the card.
        let v = Video { container: 1, encoder: "hevc_vaapi", quality: Quality::Small, audio: false, meta: true };
        let a = args(&v, Size::Percent(50), false, Turn::default(), false, ("a", "b"), &[], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-vaapi_device /dev/dri/renderD128 -protocol_whitelist file,pipe -i a"), "{a}");
        assert!(a.contains("-vf scale=w='trunc(iw*50/200)*2':h=-2,format=nv12,hwupload -c:v hevc_vaapi -rc_mode CQP -global_quality:v 30 -an"), "{a}");
        // On the card: read there, turned and resized there; H.264 brought to 8 bits there.
        let v = Video { container: 0, encoder: "h264_nvenc", quality: Quality::Medium, audio: false, meta: false };
        let a = args(&v, Size::Fit(1920, 1080), false, Turn::default().then(Op::Cw), true, ("a", "b"), &[], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-hwaccel cuda -hwaccel_output_format cuda -protocol_whitelist file,pipe -i a"), "{a}");
        assert!(a.contains("-vf transpose_cuda=dir=clock,scale_cuda=w='min(1920,iw)':h='min(1080,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2:format=nv12 -c:v h264_nvenc"), "{a}");
        let v = Video { container: 1, encoder: "hevc_vaapi", quality: Quality::Small, audio: false, meta: true };
        let a = args(&v, Size::Same, false, Turn::default().then(Op::FlipH), true, ("a", "b"), &[], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-vaapi_device /dev/dri/renderD128 -hwaccel vaapi -hwaccel_output_format vaapi -protocol_whitelist file,pipe -i a"), "{a}");
        assert!(a.contains("-vf transpose_vaapi=dir=hflip -c:v hevc_vaapi"), "{a}");
        // Quick Sync: its own turn filter and flip names, sizes worked out by hand.
        let v = Video { container: 0, encoder: "h264_qsv", quality: Quality::Medium, audio: false, meta: false };
        let a = args(&v, Size::Fit(1920, 1080), false, Turn::default().then(Op::FlipH).then(Op::Cw), true, ("a", "b"), &[], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-hwaccel qsv -hwaccel_output_format qsv -protocol_whitelist file,pipe -i a"), "{a}");
        assert!(a.contains("-vf vpp_qsv=transpose=cclock_hflip,scale_qsv=w='round(iw*min(1,min(1920/iw,1080/ih))/2)*2':h='round(ih*min(1,min(1920/iw,1080/ih))/2)*2':format=nv12 -c:v h264_qsv"), "{a}");
        let v = Video { encoder: "hevc_qsv", ..v };
        let a = args(&v, Size::Percent(50), false, Turn::default(), true, ("a", "b"), &[], (&[], &Tracks::default())).join(" ");
        assert!(a.contains("-vf scale_qsv=w='round(iw*50/100/2)*2':h='round(ih*50/100/2)*2' -c:v hevc_qsv"), "{a}");
        // #442: every audio track, and the subtitles the container holds, each with its language
        // also without the metadata; a subtitle made of pictures does not go into MP4.
        let track = |codec: &str, language: Option<&str>| crate::ffmpeg_tracks::Track { codec: codec.into(), language: language.map(String::from), ..Default::default() };
        let tracks = Tracks { video: vec![track("h264", None)], audio: vec![track("aac", Some("ita")), track("ac3", Some("eng"))], subtitles: vec![track("hdmv_pgs_subtitle", None), track("subrip", Some("eng"))] };
        let v = Video { container: 0, encoder: "libx264", quality: Quality::Medium, audio: true, meta: false };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &["aac".into()], (&[], &tracks)).join(" ");
        assert!(a.contains("-i a -map 0:V:0 -map 0:a? -map 0:s:1 -c:v libx264"), "{a}");
        assert!(a.contains("-c:a aac -b:a 128k -c:s:0 mov_text -dn -map_metadata -1 -metadata:s:a:0 language=ita -metadata:s:a:1 language=eng -metadata:s:s:0 language=eng -movflags"), "{a}");
        let v = Video { container: 1, encoder: "copy", meta: true, ..v };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &[], (&[], &tracks)).join(" ");
        assert!(a.contains("-map 0:V:0 -map 0:a? -map 0:s:0 -map 0:s:1 -disposition +0 -default_mode passthrough -c:v copy -c:a copy -c:s:0 copy -c:s:1 copy -dn -map_metadata 0 -f matroska b"), "{a}");
        // E.44: the PCM of a disc, which Matroska refuses, as the same samples in plain PCM; numbered
        // among the tracks that go.
        let disc = |codec: &str, deep| crate::ffmpeg_tracks::Track { deep, ..track(codec, None) };
        let discs = Tracks { audio: vec![track("none", None), track("ac3", None), disc("pcm_bluray", true), disc("pcm_dvd", false)], ..Default::default() };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &[], (&[], &discs)).join(" ");
        assert!(a.contains("-map 0:a:1 -map 0:a:2 -map 0:a:3 ") && a.contains("-c:v copy -c:a copy -c:a:1 pcm_s24le -c:a:2 pcm_s16le -sn -dn"), "{a}");
        // AVI: no subtitles; the sound without a language when it does not go.
        let v = Video { container: 4, encoder: "mpeg4", audio: false, meta: false, ..v };
        let a = args(&v, Size::Same, false, Turn::default(), false, ("a", "b"), &[], (&[], &tracks)).join(" ");
        assert!(a.contains("-an -sn -dn -map_metadata -1 -f avi b"), "{a}");
        // A processor's encoder stays on the processor even if asked.
        let v = Video { container: 0, encoder: "libx264", quality: Quality::Medium, audio: false, meta: false };
        assert!(!args(&v, Size::Same, false, Turn::default(), true, ("a", "b"), &[], (&[], &Tracks::default())).join(" ").contains("-hwaccel"));
    }

    /// Every flip and turn done by the card's one transposition gives the same picture as the
    /// processor's filters, on a 2×3 picture whose pixels are all different.
    #[test]
    fn card_turns_match() {
        type Pic = Vec<Vec<u8>>;
        let cw = |p: &Pic| -> Pic { (0..p[0].len()).map(|x| (0..p.len()).rev().map(|y| p[y][x]).collect()).collect() };
        let ccw = |p: &Pic| -> Pic { (0..p[0].len()).rev().map(|x| (0..p.len()).map(|y| p[y][x]).collect()).collect() };
        let hflip = |p: &Pic| -> Pic { p.iter().map(|r| r.iter().rev().copied().collect()).collect() };
        let vflip = |p: &Pic| -> Pic { p.iter().rev().cloned().collect() };
        let cpu = |f: &str, p: &Pic| match f {
            "hflip" => hflip(p),
            "vflip" => vflip(p),
            "transpose=clock" => cw(p),
            "transpose=cclock" => ccw(p),
            _ => panic!("{f}"),
        };
        // FFmpeg's `transpose` directions: the `_flip` ones flip vertically after the turn.
        let card = |d: Option<&str>, p: &Pic| match d {
            None => p.clone(),
            Some("clock") => cw(p),
            Some("cclock") => ccw(p),
            Some("reversal") => vflip(&hflip(p)),
            Some("hflip") => hflip(p),
            Some("vflip") => vflip(p),
            Some("clock_flip") => vflip(&cw(p)),
            Some("cclock_flip") => vflip(&ccw(p)),
            Some(d) => panic!("{d}"),
        };
        let pic: Pic = vec![vec![1, 2, 3], vec![4, 5, 6]];
        for flip in [false, true] {
            for q in 0..4 {
                let mut turn = if flip { Turn::default().then(Op::FlipH) } else { Turn::default() };
                for _ in 0..q {
                    turn = turn.then(Op::Cw);
                }
                let by_cpu = turn.video_filters().iter().fold(pic.clone(), |p, f| cpu(f, &p));
                assert_eq!(card(card_turn(turn), &pic), by_cpu, "{turn:?}");
            }
        }
    }

    /// R20.1: with an FFmpeg whose list of encoders was not read (here none at all), a video keeps its
    /// sound in every container that has one, or fails; it is not made without a word about it.
    #[test]
    fn r20_1_no_video_without_sound_for_a_list_not_read() {
        let audio = audio_encoders(Path::new("no-such-program"));
        for (container, c) in CONTAINERS.iter().enumerate().filter(|(_, c)| !c.audio.is_empty()) {
            let v = Video { container, encoder: "mpeg4", quality: Quality::Medium, audio: true, meta: true };
            let a = args(&v, Size::Same, false, Turn::default(), false, ("a.mp4", "b"), &audio, (&[], &Default::default()));
            assert!(a.iter().any(|a| a == "-c:a") && !a.iter().any(|a| a == "-an"), "{}: {a:?}", c.name);
        }
        assert_eq!(crate::audio_convert::available(&audio).len(), crate::audio_convert::FORMATS.len());
    }

    #[test]
    fn sizes_and_lists() {
        assert_eq!(scale(Size::Percent(150), false), None);
        assert_eq!(scale(Size::Fit(640, 480), true).unwrap(), "scale=w=640:h=480:force_original_aspect_ratio=decrease:force_divisible_by=2");
        assert_eq!(clock("00:01:02.50"), Some(62.5));
        let list = "Encoders:\n A..... = Audio\n ------\n V....D libx264  libx264 H.264\n A....D aac   AAC (Advanced Audio Coding)\n A....D libopus  Opus\n";
        assert_eq!(parse_list(list, 'A'), ["aac", "libopus"]);
        // `ffmpeg -decoders` of Fedora's ffmpeg-free (shortened): H.264 only through openh264.
        let decoders = "Decoders:\n V..... = Video\n ------\n VFS..D vp9   Google VP9\n V....D libopenh264  OpenH264 H.264\n A....D aac  AAC\n";
        let fedora = parse_list(decoders, 'V');
        assert_eq!(fedora, ["vp9", "libopenh264"]);
        assert_eq!(crate::engine::lacking(&fedora), ["H.264", "HEVC"]);
        assert_eq!(maker("h264_nvenc"), "NVIDIA");
        assert_eq!(maker("libx264"), "CPU");
        assert_eq!(hint("hevc_qsv"), "video-enc-qsv");
        assert_eq!(hint("av1_vaapi"), "video-enc-vaapi");
        assert_eq!(quality_args("h264_amf", Quality::High).join(" "), "-rc cqp -qp_i 20 -qp_p 20 -qp_b 20");
        // Every codec of a container has an encoder.
        assert!(CONTAINERS.iter().all(|c| c.codecs.iter().all(|k| !k.encoders().is_empty())));
    }

    /// Short when a card encoder works but not with the card doing it all.
    #[test]
    fn card_short() {
        let p = |video: Vec<&'static str>, card: Vec<&'static str>| Probe { video, card, ..Default::default() };
        assert!(p(vec!["h264_nvenc", "h264_qsv", "libx264"], vec!["h264_qsv"]).card_short());
        assert!(!p(vec!["h264_nvenc", "h264_qsv", "libx264"], vec!["h264_nvenc", "h264_qsv"]).card_short());
        assert!(!p(vec!["libx264", "mpeg4"], vec![]).card_short());
    }

    /// `cargo test ffmpeg_matrix_live -- --ignored --nocapture`: every container, every encoder
    /// that works here, every quality, with and without sound, on a one-second clip made by FFmpeg
    /// itself: each run must make a file. Run on every system (Linux and Windows, system and
    /// downloaded FFmpeg) after a change to `args` or `quality_args`: a bare `-global_quality`
    /// passed the probe and broke libopus in MKV on Windows (QSV, 2026-10-29).
    #[test]
    #[ignore = "needs FFmpeg"]
    fn ffmpeg_matrix_live() {
        // The downloaded FFmpeg instead of the system's (`XDG_DATA_HOME`/`LOCALAPPDATA` where it is).
        if std::env::var_os("EYECANSEE_FFMPEG_DOWNLOADED").is_some() {
            crate::engine::set_choice(crate::settings::EngineChoice::Downloaded);
        }
        start_probe(|| {});
        let p = crate::test_wait::probed(probed);
        println!("{:?}\nvideo: {:?}\non the card: {:?}\naudio: {:?}", p.program, p.video, p.card, p.audio);
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-matrix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.mp4");
        // H.264 as a phone's, which the cards read (MPEG-4 Part 2 they mostly do not).
        let h264 = ["libx264", "libopenh264"].into_iter().find(|e| p.video.contains(e)).unwrap_or("mpeg4");
        let clip = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=size=640x480:rate=30:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:v", h264, "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"].map(String::from);
        run(&p.program, &[clip.to_vec(), vec![input.to_string_lossy().into()]].concat(), |_| {}, &AtomicBool::new(false)).unwrap();
        let (mut runs, mut failed) = (0, Vec::new());
        for (container, c) in CONTAINERS.iter().enumerate() {
            // The copy: by `copy_matrix`, from sources it can hold.
            for encoder in c.codecs.iter().flat_map(|&codec| p.of(codec)).filter(|e| *e != "copy") {
                for quality in [Quality::High, Quality::Medium, Quality::Small] {
                    // Both ways where the card can do it all (`Probe::card`).
                    for (audio, on_card) in [(true, false), (false, false), (true, true), (false, true)] {
                        if on_card && !p.card.contains(&encoder) {
                            continue;
                        }
                        let out = dir.join(format!("out.{}", c.ext));
                        let v = Video { container, encoder, quality, audio, meta: true };
                        // Not smaller: NVENC refuses frames under 160 px wide (RTX 4070).
                        let a = args(&v, Size::Fit(480, 360), false, Turn::default().then(Op::Cw), on_card, (&input.to_string_lossy(), &out.to_string_lossy()), &p.audio, (&[("location".into(), "+45.0+009.0/".into()), title()], &Tracks::default()));
                        for (a, how) in both_ways(a, c.muxer) {
                            runs += 1;
                            let r = run(&p.program, &a, |_| {}, &AtomicBool::new(false)).and_then(|()| tagged(&p.program, (&input, &out), c.muxer));
                            let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
                            let _ = std::fs::remove_file(&out);
                            match r {
                                Ok(()) if size > 0 => {}
                                Ok(()) => failed.push(format!("{} {encoder} {quality:?} audio={audio} card={on_card}{how}: empty file", c.name)),
                                Err(e) => failed.push(format!("{} {encoder} {quality:?} audio={audio} card={on_card}{how}: {}", c.name, e.lines().rev().find(|l| !l.starts_with("frame=") && !l.starts_with("Conversion failed")).unwrap_or_default())),
                            }
                        }
                    }
                }
            }
        }
        copy_matrix(p, &dir, &mut runs, &mut failed);
        // Two audio tracks and two subtitles (#442).
        crate::ffmpeg_tracks::tests::matrix(p, &dir, &mut runs, &mut failed);
        // Saving photos as HEIC: their own options (`heic_plugin::args`), same rule.
        #[cfg(feature = "heif")]
        crate::heic_write::live::heic_matrix(&p.program, &mut runs, &mut failed);
        std::fs::remove_dir_all(&dir).unwrap();
        println!("{runs} runs, {} failed", failed.len());
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// A made-up title, for `tagged` to have a tag to move.
    fn title() -> (String, String) {
        ("title".to_string(), "Made-up title".to_string())
    }

    /// The step after FFmpeg of a new MP4 or MOV (`mp4::tags`, #457) on `out`, made from `input`
    /// with `title`: it must be done, and every packet still be at its place.
    fn tagged(program: &Path, (input, out): (&Path, &Path), muxer: &str) -> Result<(), String> {
        if !matches!(muxer, "mp4" | "mov") {
            return Ok(());
        }
        let packets = || command(program).args(["-v", "error", "-i"]).arg(out).args(["-map", "0", "-c", "copy", "-f", "streamhash", "-"]).output().map(|o| o.stdout);
        let before = packets().map_err(|e| e.to_string())?;
        let added = crate::mp4::tags::keep(program, input, out, &[title()], true, &AtomicBool::new(false));
        match (added, packets()) {
            (Ok(true), Ok(after)) if !before.is_empty() && before == after => Ok(()),
            (added, _) => Err(format!("the tags in their places: {added:?}, or the packets not as before")),
        }
    }

    /// `a` as the matrices run it, and for MP4 and MOV also without `+faststart`, as a video with
    /// the camera's own preview is written (`without_faststart`, TD1).
    fn both_ways(a: Vec<String>, muxer: &str) -> Vec<(Vec<String>, &'static str)> {
        let mut ways = vec![(a.clone(), "")];
        if matches!(muxer, "mp4" | "mov") {
            ways.push((without_faststart(a), " moov last"));
        }
        ways
    }

    /// The copy ("Same as the original"): clips of the usual codecs of every container, each
    /// copied into every container that takes a copy, with and without sound, through the
    /// container `video_copy` picks for it (the one chosen, or MKV): each run must make a file.
    fn copy_matrix(p: &Probe, dir: &Path, runs: &mut usize, failed: &mut Vec<String>) {
        let has = |e: &str| p.video.contains(&e) || p.audio.iter().any(|a| a == e);
        // Name, video encoder and its options, audio encoder. MPEG-4 with B-frames: an AVI has no times for them.
        let clips: [(&str, &[&str], &str); 6] = [
            ("h264.mp4", &["libx264", "-pix_fmt", "yuv420p"], "aac"),
            ("hevc.mov", &["libx265", "-pix_fmt", "yuv420p", "-tag:v", "hvc1"], "aac"),
            ("vp8.webm", &["libvpx"], "libvorbis"),
            ("vp9.webm", &["libvpx-vp9"], "libopus"),
            ("mpeg4.avi", &["mpeg4", "-bf", "2"], "libmp3lame"),
            ("prores.mov", &["prores_ks"], "pcm_s16le"),
        ];
        for (name, video, audio) in clips {
            if !has(video[0]) || !(has(audio) || audio.starts_with("pcm")) {
                println!("copy from {name}: skipped, no {} or {audio} here", video[0]);
                continue;
            }
            let input = dir.join(format!("copy-{name}"));
            let make = ["-hide_banner", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=size=640x480:rate=30:duration=1", "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:v"];
            let a: Vec<String> = make.iter().chain(video).chain(&["-c:a", audio, "-shortest"]).map(|s| s.to_string()).chain([input.to_string_lossy().into()]).collect();
            run(&p.program, &a, |_| {}, &AtomicBool::new(false)).unwrap();
            let tracks = Tracks::read(&p.program, &input);
            for (chosen, c) in CONTAINERS.iter().enumerate().filter(|(_, c)| c.codecs.contains(&Codec::Copy)) {
                let container = crate::video_copy::for_file(chosen, name, &tracks);
                for audio in [true, false] {
                    let out = dir.join(format!("copy-out.{}", CONTAINERS[container].ext));
                    let v = Video { container, encoder: "copy", quality: Quality::Medium, audio, meta: true };
                    let a = args(&v, Size::Same, false, Turn::default(), false, (&input.to_string_lossy(), &out.to_string_lossy()), &p.audio, (&[title()], &tracks));
                    for (a, how) in both_ways(a, CONTAINERS[container].muxer) {
                        *runs += 1;
                        let r = run(&p.program, &a, |_| {}, &AtomicBool::new(false)).and_then(|()| tagged(&p.program, (&input, &out), CONTAINERS[container].muxer));
                        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
                        let _ = std::fs::remove_file(&out);
                        let what = format!("copy {name} into {} (as {}) audio={audio}{how}", c.name, CONTAINERS[container].name);
                        match r {
                            Ok(()) if size > 0 => println!("{what}: ok"),
                            Ok(()) => failed.push(format!("{what}: empty file")),
                            Err(e) => failed.push(format!("{what}: {}", e.lines().rev().find(|l| !l.starts_with("Conversion failed")).unwrap_or_default())),
                        }
                    }
                }
            }
        }
    }

    /// The system's FFmpeg and what "Automatic" makes of it, on this computer:
    /// `cargo test system_ffmpeg_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the system's FFmpeg"]
    fn system_ffmpeg_live() {
        let s = system().expect("no ffmpeg in PATH");
        println!("{:?} {} decoders {:?}: {:?}", s.path, s.text, s.decoders.as_ref().map(Vec::len), s.fit());
        assert!(s.decoders.is_some());
    }

    /// `cargo test ffmpeg_live -- --ignored --nocapture`: every encoder of the system's FFmpeg,
    /// then a real conversion of `EYECANSEE_VIDEO` with the first H.264 encoder that works.
    #[test]
    #[ignore = "needs FFmpeg and a video: EYECANSEE_VIDEO"]
    fn ffmpeg_live() {
        start_probe(|| {});
        let p = crate::test_wait::probed(probed);
        println!("{:?}\nvideo: {:?}\naudio: {:?}", p.program, p.video, p.audio);
        let input = crate::test_skip::needed("EYECANSEE_VIDEO").into_string().unwrap();
        let encoder = p.of(Codec::H264)[0];
        let out = std::env::temp_dir().join(format!("eyecansee-ffmpeg-live-{}.mp4", std::process::id()));
        let v = Video { container: 0, encoder, quality: Quality::Medium, audio: true, meta: true };
        let a = args(&v, Size::Fit(1280, 720), false, Turn::default().then(Op::Cw), false, (&input, &out.to_string_lossy()), &p.audio, (&[], &Tracks::default()));
        let t = std::time::Instant::now();
        let last = Mutex::new(0.0);
        run(&p.program, &a, |f| *last.lock().unwrap() = f, &AtomicBool::new(false)).unwrap();
        println!("{encoder}: {} bytes in {:?}, last progress {}", std::fs::metadata(&out).unwrap().len(), t.elapsed(), last.lock().unwrap());
        std::fs::remove_file(out).unwrap();
    }

    /// `run` on `sh -c script`, a fake FFmpeg: the result, every progress given, the time taken.
    #[cfg(unix)]
    fn fake_run(script: &str, cancel: &AtomicBool) -> (Result<(), String>, Vec<f32>, std::time::Duration) {
        let seen = Mutex::new(Vec::new());
        let t = std::time::Instant::now();
        let r = run(Path::new("sh"), &["-c".into(), script.into()], |f| seen.lock().unwrap().push(f), cancel);
        (r, seen.into_inner().unwrap(), t.elapsed())
    }

    /// #273: a line that is not UTF-8 (a Latin-1 tag) on either output does not stop the reading.
    /// The progress line is printed again until the test has seen it (`seen_file`), 30 s at
    /// most: the progress counts only once the reader of stderr has the length, and a fixed 0.3 s
    /// before the line was not always enough for it under load (`progress [1.0]`).
    #[cfg(unix)]
    #[test]
    fn output_not_utf8() {
        let seen_file = std::env::temp_dir().join(format!("eyecansee-not-utf8-{}", std::process::id()));
        let _ = std::fs::remove_file(&seen_file);
        let script = format!(
            r"printf '  title : caf\351\n  Duration: 00:00:10.00, start: 0.000000\n' >&2
            i=0
            while [ ! -e '{}' ] && [ $i -lt 600 ]; do
                printf 'bad=\351\nout_time_us=5000000\n'
                sleep 0.05
                i=$((i + 1))
            done
            printf 'Conversion failed!\n' >&2
            exit 1",
            seen_file.display()
        );
        let seen = Mutex::new(Vec::new());
        let progress = |f: f32| {
            if f == 0.5 {
                let _ = std::fs::write(&seen_file, "");
            }
            seen.lock().unwrap().push(f);
        };
        let r = run(Path::new("sh"), &["-c".into(), script], progress, &AtomicBool::new(false));
        let _ = std::fs::remove_file(&seen_file);
        let seen = seen.into_inner().unwrap();
        assert!(seen.contains(&0.5), "progress {seen:?}");
        let err = r.unwrap_err();
        assert!(err.contains("caf\u{FFFD}") && err.ends_with("Conversion failed!"), "{err:?}");
    }

    /// A full disk is in the error also when the encoder counts its work after it, as libx264 does
    /// (seen with FFmpeg 9 on a disk of 300 KB): of the last 8 lines none said it.
    #[cfg(unix)]
    #[test]
    fn a_full_disk_is_said_before_the_counts_of_the_encoder() {
        let script = "echo 'Error writing trailer: No space left on device' >&2; for n in 1 2 3 4 5 6 7 8 9; do echo \"count $n\" >&2; done; exit 1";
        let e = super::run(Path::new("sh"), &["-c".to_string(), script.to_string()], |_| {}, &AtomicBool::new(false)).unwrap_err();
        assert!(e.contains("No space left on device") && e.ends_with("count 9") && e.lines().count() == 8, "{e}");
    }

    /// VIDTRO: FFmpeg ends with 0 when its input can no longer be read, the new file cut there: an
    /// error, also with the counts of the encoder after the line. A damaged file goes as before.
    #[cfg(unix)]
    #[test]
    fn an_input_not_read_to_its_end_is_an_error() {
        // The input is the "-i" of the arguments: here one of the script's own.
        let ran = |line: &str| {
            let script = "echo \"$3\" >&2; for n in 1 2 3 4 5 6 7 8 9; do echo \"count $n\" >&2; done";
            let args = ["-c", script, "sh", "-i", "/made-up/clip.mkv", line].map(String::from);
            run(Path::new("sh"), &args, |_| {}, &AtomicBool::new(false))
        };
        for line in ["[in#0/avi @ 0x5] Error during demuxing: Input/output error", "/made-up/clip.mkv: Input/output error"] {
            assert_eq!(ran(line), Err(crate::fault::said(crate::fault::JOB_UNREADABLE, "")), "{line}");
        }
        for line in ["nothing wrong", "[in#0/avi @ 0x5] Error during demuxing: Cannot allocate memory"] {
            assert_eq!(ran(line), Ok(()), "{line}");
        }
    }

    /// Q40: an FFmpeg that fails without writing why (a crash, a process killed) gives our error,
    /// with its exit code, or "none" when a signal stopped it; one that says why keeps its words.
    #[cfg(unix)]
    #[test]
    fn stopped_without_saying_why() {
        let stopped = |script: &str| run(Path::new("sh"), &["-c".into(), script.into()], |_| {}, &AtomicBool::new(false)).unwrap_err();
        assert_eq!(stopped("printf '\\n  \\n' >&2; exit 3"), crate::fault::said(SILENT, 3));
        assert_eq!(stopped("kill -9 $$"), crate::fault::said(SILENT, "none"));
        assert_eq!(stopped("echo 'Conversion failed!' >&2; exit 1"), "Conversion failed!");
    }

    /// #274: Cancel stops an FFmpeg that prints nothing, at once.
    #[cfg(unix)]
    #[test]
    fn cancel_while_silent() {
        let cancel = AtomicBool::new(false);
        let (r, _, took) = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(200));
                cancel.store(true, Ordering::Relaxed);
            });
            fake_run("exec sleep 40", &cancel)
        });
        assert_eq!(r, Err("cancelled".into()));
        // Wide (audit P.3): without Cancel it would take the 40 s of the fake.
        assert!(took < std::time::Duration::from_secs(10), "stopped after {took:?}");
    }

    /// #274: the probe of an encoder that does not answer ends after its limit. The fake FFmpeg
    /// would end well, after 40 s: without the limit the encoder would work. The upper bound is
    /// wide (audit P.3: a busy machine), the fake far past it.
    #[cfg(unix)]
    #[test]
    fn probe_limit() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-probe-limit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("ffmpeg");
        std::fs::write(&fake, "#!/bin/sh\n[ \"$1\" = ready ] && exit 0\nexec sleep 40\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A program just written may be "busy" a moment, while other tests start processes.
        for _ in 0..100 {
            if Command::new(&fake).arg("ready").status().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let t = std::time::Instant::now();
        let works = try_encoder(&fake, "libx264");
        let took = t.elapsed();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!works && took >= std::time::Duration::from_secs(10) && took < std::time::Duration::from_secs(25), "{works} after {took:?}");
    }

    /// Audit V.6 (#274): the probe of the card has the same limit. The fake FFmpeg would end well,
    /// after 40 s: without the limit the card would work.
    #[cfg(unix)]
    #[test]
    fn card_probe_limit() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ecs-card-limit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("ffmpeg");
        std::fs::write(&fake, "#!/bin/sh\n[ \"$1\" = ready ] && exit 0\nexec sleep 40\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..100 {
            if Command::new(&fake).arg("ready").status().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let t = std::time::Instant::now();
        let works = try_card(&fake, "h264_vaapi");
        let took = t.elapsed();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!works && took >= std::time::Duration::from_secs(10) && took < std::time::Duration::from_secs(25), "{works} after {took:?}");
    }

    /// #275: a length of zero ("Duration: 00:00:00.00") gives no progress that is not a number.
    /// Each output is read by a thread of its own: more than a pipe holds (64 KB) is written after the
    /// length, so that it has been read once the progress is written.
    #[cfg(unix)]
    #[test]
    fn length_zero() {
        let run = |length: &str| {
            let script = format!(
                r"line=$(printf '%0200d' 0)
                {{ printf '  Duration: {length}, start: 0.000000\n'; i=0; while [ $i -lt 1000 ]; do echo $line; i=$((i + 1)); done; }} >&2
                printf 'out_time_us=0\nout_time_us=5000000\n'"
            );
            let (r, seen, _) = fake_run(&script, &AtomicBool::new(false));
            assert_eq!(r, Ok(()));
            seen
        };
        assert_eq!(run("00:00:10.00"), [0.0, 0.5, 1.0]);
        assert_eq!(run("00:00:00.00"), [1.0]);
    }
}
