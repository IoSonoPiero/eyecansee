//! Writing HEIC with FFmpeg's HEVC encoder (#388), without an HEVC encoder in the program: an
//! encoder of our own registered in libheif (`heif_register_encoder_plugin`) that hands the YCbCr
//! planes libheif made to `ffmpeg` (libx265, else libkvazaar) and gives libheif back the stream's
//! NAL units. libheif writes the rest: the container, `hvcC`, the size and its crop for odd sides,
//! the colour profile, EXIF and XMP (`heic_write.rs`). The same with the system's libheif and the
//! one built into the AppImage and the Flatpak, which loads no plugins: registering is not loading.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use libheif_sys as lh;

/// libheif's name of the encoder, to pick it rather than one of the system's libheif (Fedora's
/// libheif-freeworld has an x265 plugin, `encoder_for_format` would take that).
pub(crate) const ID: &str = "eyecansee-ffmpeg";

/// FFmpeg's HEVC encoders for pictures, the first one that works is used (`heic_write::probe`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoder {
    /// 8, 10 and 12 bits, greys (the transparency): all a picture needs.
    X265,
    /// 8 bits and 4:2:0 only through FFmpeg, sides a multiple of 8: the transparency goes as a
    /// picture in colour, of which readers take the grey.
    Kvazaar,
}

impl Encoder {
    pub const ALL: [Encoder; 2] = [Encoder::X265, Encoder::Kvazaar];

    /// FFmpeg's name.
    pub fn name(self) -> &'static str {
        match self {
            Encoder::X265 => "libx265",
            Encoder::Kvazaar => "libkvazaar",
        }
    }
}

/// What the encoder of the picture being written uses: set on the thread that writes it, for the
/// time of `with_job` (libheif calls the encoder on the caller's thread).
pub(crate) struct Job {
    pub program: PathBuf,
    pub encoder: Encoder,
    /// Stops FFmpeg, or `limit` (the probe); so does `heic_write::stopping_when` (Cancel, a
    /// preview no longer wanted).
    pub stop: Arc<AtomicBool>,
    pub limit: Option<Duration>,
    /// What went wrong, FFmpeg's last lines: libheif's error carries only a fixed text.
    pub error: Option<String>,
}

thread_local! {
    static JOB: RefCell<Option<Job>> = const { RefCell::new(None) };
}

/// Runs `f` with `job` set for the encoder; gives the job back with its error, if any.
pub(crate) fn with_job<R>(job: Job, f: impl FnOnce() -> R) -> (R, Job) {
    JOB.with(|j| *j.borrow_mut() = Some(job));
    let r = f();
    let job = JOB.with(|j| j.borrow_mut().take()).expect("job set above");
    (r, job)
}

fn job_encoder() -> Option<Encoder> {
    JOB.with(|j| j.borrow().as_ref().map(|j| j.encoder))
}

/// The encoded size of a picture: even sides, at least 16 (x265 refuses less), a multiple of 8 for
/// kvazaar. libheif pads the picture to it and crops it back in the file (`clap`).
pub(crate) fn encoded_size(encoder: Encoder, w: u32, h: u32) -> (u32, u32) {
    let side = |v: u32| match encoder {
        Encoder::X265 => v.next_multiple_of(2).max(16),
        Encoder::Kvazaar => v.next_multiple_of(8).max(8),
    };
    (side(w), side(h))
}

/// The colour the planes are in, as libheif converted them (its `nclx`): written into the stream so
/// that every reader turns them back the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Color {
    pub primaries: u32,
    pub transfer: u32,
    pub matrix: u32,
    pub full: bool,
}

/// libheif's default for RGB pictures without one: sRGB, BT.601 matrix, full range.
pub(crate) const SRGB: Color = Color { primaries: 1, transfer: 13, matrix: 6, full: true };

/// The planes handed to FFmpeg.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Planes {
    pub width: u32,
    pub height: u32,
    pub bits: u8,
    /// Greys only (the transparency, with x265).
    pub mono: bool,
    /// The transparency, with no colour of its own.
    pub alpha: bool,
}

/// FFmpeg's arguments: raw planes on its input, the HEVC stream (Annex B) on its output. The
/// quality as libheif's own plugins take it: x265's CRF (100 − quality) / 2, kvazaar's QP.
pub(crate) fn args(encoder: Encoder, p: Planes, color: Color, quality: u8) -> Vec<String> {
    let pix = match (p.mono, p.bits > 8) {
        (true, false) => "gray",
        (true, true) => "gray10le",
        (false, false) => "yuv420p",
        (false, true) => "yuv420p10le",
    };
    let size = format!("{}x{}", p.width, p.height);
    let range = if color.full { "pc" } else { "tv" };
    let q = 100 - u32::from(quality.min(100));
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", pix, "-s", &size, "-color_range", range, "-i", "-", "-frames:v", "1", "-an", "-c:v", encoder.name(), "-pix_fmt", pix, "-color_range", range].map(String::from).to_vec();
    let x265_range = if color.full { "full" } else { "limited" };
    match encoder {
        Encoder::X265 => {
            let c = if p.alpha { String::new() } else { format!(":colorprim={}:transfer={}:colormatrix={}", color.primaries, color.transfer, color.matrix) };
            a.extend(["-preset".into(), "slow".into(), "-crf".into(), (q / 2).to_string(), "-x265-params".into(), format!("log-level=error:info=0:aud=0:range={x265_range}{c}")]);
        }
        Encoder::Kvazaar => {
            let mut params = format!("qp={},info=0,range={range}", (q * 51 + 50) / 100);
            if !p.alpha {
                for (key, value, names) in [("colorprim", color.primaries, KVZ_PRIMARIES), ("transfer", color.transfer, KVZ_TRANSFER), ("colormatrix", color.matrix, KVZ_MATRIX)] {
                    if let Some(name) = names.get(value as usize).filter(|n| !n.is_empty()) {
                        params.push_str(&format!(",{key}={name}"));
                    }
                }
            }
            a.extend(["-kvazaar-params".into(), params]);
        }
    }
    a.extend(["-f".into(), "hevc".into(), "-".into()]);
    a
}

// kvazaar takes the colour by name (numbers are refused), as its `cfg.c` lists them by code.
const KVZ_PRIMARIES: &[&str] = &["", "bt709", "undef", "", "bt470m", "bt470bg", "smpte170m", "smpte240m", "film", "bt2020"];
const KVZ_TRANSFER: &[&str] = &["", "bt709", "undef", "", "bt470m", "bt470bg", "smpte170m", "smpte240m", "linear", "log100", "log316", "iec61966-2-4", "bt1361e", "iec61966-2-1", "bt2020-10", "bt2020-12"];
const KVZ_MATRIX: &[&str] = &["GBR", "bt709", "undef", "", "fcc", "bt470bg", "smpte170m", "smpte240m", "YCgCo", "bt2020nc", "bt2020c"];

/// The NAL units of an Annex B stream, without their start codes (3 or 4 bytes) and the zeros
/// after them, as libheif takes them.
pub(crate) fn nal_units(b: &[u8]) -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= b.len() {
        if b[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (k, &s) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map_or(b.len(), |n| n - 3);
        while end > s && b[end - 1] == 0 {
            end -= 1;
        }
        if end > s {
            out.push(b[s..end].to_vec());
        }
    }
    out
}

/// The error of an FFmpeg stopped by `Job::stop`.
pub(crate) const STOPPED: &str = "stopped";

/// Whether `job` is no longer wanted: its own stop, or the caller's (#416).
fn stopped(job: &Job) -> bool {
    job.stop.load(Ordering::Relaxed) || crate::heic_write::stop_asked()
}

/// Runs `job`'s FFmpeg with `args`, `input` on its standard input: the stream it writes, or its
/// last lines. Stopped by `job.stop`, `heic_write::stop_asked` or after `job.limit`.
pub(crate) fn run(job: &Job, args: &[String], input: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut child = crate::ffmpeg::command(&job.program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let (Some(mut stdin), Some(mut stdout), Some(mut stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else { return Err("ffmpeg without pipes".into()) };
    let start = Instant::now();
    let (out, err, status) = std::thread::scope(|s| {
        // A refused input ends FFmpeg early: the broken pipe is not the error, its lines are.
        s.spawn(move || stdin.write_all(&input));
        let out = s.spawn(move || {
            let mut v = Vec::new();
            stdout.read_to_end(&mut v).map(|_| v)
        });
        let err = s.spawn(move || {
            let mut v = Vec::new();
            let _ = stderr.read_to_end(&mut v);
            v
        });
        let status = crate::ffmpeg::wait_or_stop(&mut child, || stopped(job) || job.limit.is_some_and(|l| start.elapsed() > l));
        (out.join(), err.join(), status)
    });
    let lines = err.map(|e| String::from_utf8_lossy(&e).lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")).unwrap_or_default();
    let status = status.map_err(|e| e.to_string())?;
    let out = out.map_err(|_| "ffmpeg output".to_string())?.map_err(|e| e.to_string())?;
    // Stopped on purpose: whoever stopped it knows, and says nothing more.
    if stopped(job) {
        return Err(STOPPED.into());
    }
    if !status.success() || out.is_empty() {
        return Err(if lines.is_empty() { format!("ffmpeg: {status}") } else { lines });
    }
    Ok(out)
}

// --- The plugin: libheif's `heif_encoder_plugin`, API version 3 (heif_plugin.h). ---

#[repr(C)]
struct Plugin {
    plugin_api_version: c_int,
    compression_format: lh::heif_compression_format,
    id_name: *const c_char,
    priority: c_int,
    supports_lossy_compression: c_int,
    supports_lossless_compression: c_int,
    get_plugin_name: extern "C" fn() -> *const c_char,
    init_plugin: Option<extern "C" fn()>,
    cleanup_plugin: Option<extern "C" fn()>,
    new_encoder: extern "C" fn(*mut *mut c_void) -> lh::heif_error,
    free_encoder: extern "C" fn(*mut c_void),
    set_parameter_quality: extern "C" fn(*mut c_void, c_int) -> lh::heif_error,
    get_parameter_quality: extern "C" fn(*mut c_void, *mut c_int) -> lh::heif_error,
    set_parameter_lossless: extern "C" fn(*mut c_void, c_int) -> lh::heif_error,
    get_parameter_lossless: extern "C" fn(*mut c_void, *mut c_int) -> lh::heif_error,
    set_parameter_logging_level: extern "C" fn(*mut c_void, c_int) -> lh::heif_error,
    get_parameter_logging_level: extern "C" fn(*mut c_void, *mut c_int) -> lh::heif_error,
    list_parameters: extern "C" fn(*mut c_void) -> *const *const c_void,
    set_parameter_integer: extern "C" fn(*mut c_void, *const c_char, c_int) -> lh::heif_error,
    get_parameter_integer: extern "C" fn(*mut c_void, *const c_char, *mut c_int) -> lh::heif_error,
    set_parameter_boolean: extern "C" fn(*mut c_void, *const c_char, c_int) -> lh::heif_error,
    get_parameter_boolean: extern "C" fn(*mut c_void, *const c_char, *mut c_int) -> lh::heif_error,
    set_parameter_string: extern "C" fn(*mut c_void, *const c_char, *const c_char) -> lh::heif_error,
    get_parameter_string: extern "C" fn(*mut c_void, *const c_char, *mut c_char, c_int) -> lh::heif_error,
    query_input_colorspace: extern "C" fn(*mut lh::heif_colorspace, *mut lh::heif_chroma),
    encode_image: extern "C" fn(*mut c_void, *const lh::heif_image, c_int) -> lh::heif_error,
    get_compressed_data: extern "C" fn(*mut c_void, *mut *mut u8, *mut c_int, *mut c_int) -> lh::heif_error,
    query_input_colorspace2: extern "C" fn(*mut c_void, *mut lh::heif_colorspace, *mut lh::heif_chroma),
    query_encoded_size: extern "C" fn(*mut c_void, u32, u32, *mut u32, *mut u32),
}

// SAFETY: only constant pointers to static C strings; libheif reads it, never writes.
unsafe impl Sync for Plugin {}

static PLUGIN: Plugin = Plugin {
    plugin_api_version: 3,
    compression_format: lh::heif_compression_format_heif_compression_HEVC,
    id_name: c"eyecansee-ffmpeg".as_ptr(),
    // Below libheif's default (100): never the one `encoder_for_format` gives another caller.
    priority: 10,
    supports_lossy_compression: 1,
    supports_lossless_compression: 0,
    get_plugin_name: plugin_name,
    init_plugin: None,
    cleanup_plugin: None,
    new_encoder,
    free_encoder,
    set_parameter_quality: set_quality,
    get_parameter_quality: get_quality,
    set_parameter_lossless: set_lossless,
    get_parameter_lossless: get_zero,
    set_parameter_logging_level: set_nothing,
    get_parameter_logging_level: get_zero,
    list_parameters,
    set_parameter_integer: no_parameter_int,
    get_parameter_integer: no_parameter_get_int,
    set_parameter_boolean: no_parameter_int,
    get_parameter_boolean: no_parameter_get_int,
    set_parameter_string: no_parameter_str,
    get_parameter_string: no_parameter_get_str,
    query_input_colorspace,
    encode_image,
    get_compressed_data,
    query_input_colorspace2,
    query_encoded_size,
};

/// Registers the encoder in libheif, once; false when libheif refuses it (a libheif too old).
/// The caller keeps libheif initialised for good: `heif_deinit` to zero unregisters every encoder.
pub(crate) fn register() -> bool {
    // SAFETY: `PLUGIN` is a static with the layout of `heif_encoder_plugin` version 3, valid for the
    // whole program; libheif keeps the pointer and only reads it.
    let err = unsafe { lh::heif_register_encoder_plugin(std::ptr::from_ref(&PLUGIN).cast()) };
    err.code == lh::heif_error_code_heif_error_Ok
}

struct State {
    quality: c_int,
    /// The NAL units still to give libheif, and the one it is reading.
    out: VecDeque<Vec<u8>>,
    current: Vec<u8>,
}

fn ok() -> lh::heif_error {
    lh::heif_error { code: lh::heif_error_code_heif_error_Ok, subcode: lh::heif_suberror_code_heif_suberror_Unspecified, message: c"Success".as_ptr() }
}

fn failed(message: &'static std::ffi::CStr) -> lh::heif_error {
    lh::heif_error { code: lh::heif_error_code_heif_error_Encoding_error, subcode: lh::heif_suberror_code_heif_suberror_Encoder_encoding, message: message.as_ptr() }
}

extern "C" fn plugin_name() -> *const c_char {
    c"FFmpeg HEVC (EyeCanSee)".as_ptr()
}

extern "C" fn new_encoder(e: *mut *mut c_void) -> lh::heif_error {
    let state = Box::new(State { quality: 50, out: VecDeque::new(), current: Vec::new() });
    // SAFETY: libheif passes a valid place for the encoder's pointer.
    unsafe { *e = Box::into_raw(state).cast() };
    ok()
}

extern "C" fn free_encoder(e: *mut c_void) {
    // SAFETY: `e` is the box `new_encoder` made, freed once by libheif.
    drop(unsafe { Box::from_raw(e.cast::<State>()) });
}

/// The encoder's state behind libheif's pointer.
fn state<'a>(e: *mut c_void) -> &'a mut State {
    // SAFETY: `e` is the box of `new_encoder`, alive until `free_encoder`; libheif uses an encoder
    // from one thread at a time.
    unsafe { &mut *e.cast::<State>() }
}

extern "C" fn set_quality(e: *mut c_void, q: c_int) -> lh::heif_error {
    state(e).quality = q.clamp(0, 100);
    ok()
}

extern "C" fn get_quality(e: *mut c_void, q: *mut c_int) -> lh::heif_error {
    // SAFETY: libheif passes a valid place for the value.
    unsafe { *q = state(e).quality };
    ok()
}

extern "C" fn set_lossless(_: *mut c_void, on: c_int) -> lh::heif_error {
    if on == 0 { ok() } else { failed(c"lossless is not offered") }
}

extern "C" fn get_zero(_: *mut c_void, v: *mut c_int) -> lh::heif_error {
    // SAFETY: libheif passes a valid place for the value.
    unsafe { *v = 0 };
    ok()
}

extern "C" fn set_nothing(_: *mut c_void, _: c_int) -> lh::heif_error {
    ok()
}

/// No parameters: an empty list, ended by its null pointer.
struct NoParameters([*const c_void; 1]);
// SAFETY: a single null pointer, never written.
unsafe impl Sync for NoParameters {}
static NO_PARAMETERS: NoParameters = NoParameters([std::ptr::null()]);

extern "C" fn list_parameters(_: *mut c_void) -> *const *const c_void {
    NO_PARAMETERS.0.as_ptr()
}

extern "C" fn no_parameter_int(_: *mut c_void, _: *const c_char, _: c_int) -> lh::heif_error {
    failed(c"no such parameter")
}

extern "C" fn no_parameter_get_int(_: *mut c_void, _: *const c_char, _: *mut c_int) -> lh::heif_error {
    failed(c"no such parameter")
}

extern "C" fn no_parameter_str(_: *mut c_void, _: *const c_char, _: *const c_char) -> lh::heif_error {
    failed(c"no such parameter")
}

extern "C" fn no_parameter_get_str(_: *mut c_void, _: *const c_char, _: *mut c_char, _: c_int) -> lh::heif_error {
    failed(c"no such parameter")
}

/// YCbCr 4:2:0 for colour; greys as they are, but in colour for kvazaar (FFmpeg gives it 4:2:0 only).
fn input_colorspace(encoder: Option<Encoder>, cs: *mut lh::heif_colorspace, ch: *mut lh::heif_chroma) {
    // SAFETY: libheif passes valid places for both values.
    unsafe {
        if *cs == lh::heif_colorspace_heif_colorspace_monochrome && encoder != Some(Encoder::Kvazaar) {
            *ch = lh::heif_chroma_heif_chroma_planar;
        } else {
            *cs = lh::heif_colorspace_heif_colorspace_YCbCr;
            *ch = lh::heif_chroma_heif_chroma_420;
        }
    }
}

extern "C" fn query_input_colorspace(cs: *mut lh::heif_colorspace, ch: *mut lh::heif_chroma) {
    input_colorspace(None, cs, ch);
}

extern "C" fn query_input_colorspace2(_: *mut c_void, cs: *mut lh::heif_colorspace, ch: *mut lh::heif_chroma) {
    input_colorspace(job_encoder(), cs, ch);
}

extern "C" fn query_encoded_size(_: *mut c_void, w: u32, h: u32, ow: *mut u32, oh: *mut u32) {
    let (ew, eh) = encoded_size(job_encoder().unwrap_or(Encoder::X265), w, h);
    // SAFETY: libheif passes valid places for both values.
    unsafe {
        *ow = ew;
        *oh = eh;
    }
}

extern "C" fn encode_image(e: *mut c_void, image: *const lh::heif_image, class: c_int) -> lh::heif_error {
    // No panic may leave through libheif: caught, it is an error like the others.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| encode(state(e), image, class)));
    let r = r.unwrap_or_else(|_| Err("panic".into()));
    match r {
        Ok(()) => ok(),
        Err(m) => {
            JOB.with(|j| {
                if let Some(j) = j.borrow_mut().as_mut() {
                    j.error = Some(m);
                }
            });
            failed(c"FFmpeg could not encode the picture")
        }
    }
}

/// The planes of `image` padded to the encoded size, encoded by FFmpeg, kept as NAL units.
fn encode(s: &mut State, image: *const lh::heif_image, class: c_int) -> Result<(), String> {
    let (planes, raw, color) = read_planes(image, class)?;
    let encoder = job_encoder().ok_or("no job")?;
    // FFmpeg would bring them down to 8 without a word, in a file that says 10.
    if encoder == Encoder::Kvazaar && planes.bits > 8 {
        return Err("libkvazaar: 8 bits only".into());
    }
    let a = args(encoder, planes, color, s.quality as u8);
    let stream = JOB.with(|j| j.borrow().as_ref().map(|job| run(job, &a, raw))).ok_or("no job")??;
    s.out = nal_units(&stream).into();
    if s.out.is_empty() {
        return Err("ffmpeg wrote no picture".into());
    }
    Ok(())
}

/// The planes of `image`, one after the other without padding, as FFmpeg's raw formats have them.
fn read_planes(image: *const lh::heif_image, class: c_int) -> Result<(Planes, Vec<u8>, Color), String> {
    let encoder = job_encoder().ok_or("no job")?;
    // SAFETY: `image` is the picture libheif passed for the time of this call; the planes are read
    // within the sizes and strides libheif gives for them.
    unsafe {
        let mono = lh::heif_image_get_colorspace(image) == lh::heif_colorspace_heif_colorspace_monochrome;
        let y = lh::heif_channel_heif_channel_Y;
        let bits = lh::heif_image_get_bits_per_pixel_range(image, y);
        let (w, h) = (lh::heif_image_get_width(image, y), lh::heif_image_get_height(image, y));
        if bits <= 0 || w <= 0 || h <= 0 {
            return Err("no picture".into());
        }
        let (pw, ph) = encoded_size(encoder, w as u32, h as u32);
        if lh::heif_image_extend_padding_to_size(image.cast_mut(), pw as c_int, ph as c_int).code != lh::heif_error_code_heif_error_Ok {
            return Err("padding".into());
        }
        let bytes = if bits > 8 { 2 } else { 1 };
        let mut channels = vec![(y, pw, ph)];
        if !mono {
            channels.extend([(lh::heif_channel_heif_channel_Cb, pw / 2, ph / 2), (lh::heif_channel_heif_channel_Cr, pw / 2, ph / 2)]);
        }
        let mut raw = Vec::with_capacity((pw * ph) as usize * bytes * 3 / 2);
        for (ch, cw, chh) in channels {
            let mut stride = 0usize;
            let p = lh::heif_image_get_plane_readonly2(image, ch, &mut stride);
            if p.is_null() || stride < cw as usize * bytes {
                return Err("no plane".into());
            }
            for row in 0..chh as usize {
                raw.extend_from_slice(std::slice::from_raw_parts(p.add(row * stride), cw as usize * bytes));
            }
        }
        let color = nclx(image).unwrap_or(SRGB);
        // heif_image_input_class_alpha of heif_plugin.h, which the bindings leave out.
        let alpha = class == 2;
        Ok((Planes { width: pw, height: ph, bits: bits as u8, mono, alpha }, raw, color))
    }
}

/// The colour libheif converted `image` with, when it says.
fn nclx(image: *const lh::heif_image) -> Option<Color> {
    let mut p: *mut lh::heif_color_profile_nclx = std::ptr::null_mut();
    // SAFETY: `image` is valid for this call; a profile given is ours to free, once.
    unsafe {
        let _ = lh::heif_image_get_nclx_color_profile(image, &mut p);
        let n = p.as_ref()?;
        let c = Color { primaries: n.color_primaries as u32, transfer: n.transfer_characteristics as u32, matrix: n.matrix_coefficients as u32, full: n.full_range_flag != 0 };
        lh::heif_nclx_color_profile_free(p);
        Some(c)
    }
}

extern "C" fn get_compressed_data(e: *mut c_void, data: *mut *mut u8, size: *mut c_int, _kind: *mut c_int) -> lh::heif_error {
    let s = state(e);
    // SAFETY: libheif passes valid places; the data stays in `current` until the next call.
    unsafe {
        match s.out.pop_front() {
            Some(n) => {
                s.current = n;
                *data = s.current.as_mut_ptr();
                *size = s.current.len() as c_int;
            }
            None => {
                *data = std::ptr::null_mut();
                *size = 0;
            }
        }
    }
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nal_units_without_start_codes() {
        // A 4-byte start code, a 3-byte one, zeros at the end of a unit and of the stream.
        let stream = [0, 0, 0, 1, 0x40, 1, 2, 0, 0, 1, 0x42, 3, 0, 0, 0, 0, 1, 0x26, 9, 0, 0];
        assert_eq!(nal_units(&stream), vec![vec![0x40, 1, 2], vec![0x42, 3], vec![0x26, 9]]);
        assert!(nal_units(&[1, 2, 3]).is_empty());
        assert!(nal_units(&[0, 0, 1]).is_empty());
    }

    #[test]
    fn sizes_padded_for_each_encoder() {
        assert_eq!(encoded_size(Encoder::X265, 1441, 961), (1442, 962));
        assert_eq!(encoded_size(Encoder::X265, 1, 3), (16, 16));
        assert_eq!(encoded_size(Encoder::X265, 3000, 4000), (3000, 4000));
        assert_eq!(encoded_size(Encoder::Kvazaar, 1441, 961), (1448, 968));
        assert_eq!(encoded_size(Encoder::Kvazaar, 1, 1), (8, 8));
    }

    #[test]
    fn arguments() {
        let p = Planes { width: 1442, height: 962, bits: 8, mono: false, alpha: false };
        let a = args(Encoder::X265, p, SRGB, 50).join(" ");
        assert!(a.contains("-f rawvideo -pix_fmt yuv420p -s 1442x962 -color_range pc -i -"), "{a}");
        assert!(a.contains("-c:v libx265 -pix_fmt yuv420p -color_range pc -preset slow -crf 25"), "{a}");
        assert!(a.contains("range=full:colorprim=1:transfer=13:colormatrix=6"), "{a}");
        assert!(a.ends_with("-f hevc -"), "{a}");
        let ten = args(Encoder::X265, Planes { bits: 10, ..p }, SRGB, 100).join(" ");
        assert!(ten.contains("-pix_fmt yuv420p10le") && ten.contains("-crf 0"), "{ten}");
        // The transparency: greys, no colour of its own.
        let alpha = args(Encoder::X265, Planes { bits: 10, mono: true, alpha: true, ..p }, SRGB, 0).join(" ");
        assert!(alpha.contains("-pix_fmt gray10le") && alpha.contains("-crf 50") && !alpha.contains("colorprim"), "{alpha}");
        let k = args(Encoder::Kvazaar, p, SRGB, 50).join(" ");
        assert!(k.contains("-c:v libkvazaar") && k.contains("-kvazaar-params qp=26,info=0,range=pc,colorprim=bt709,transfer=iec61966-2-1,colormatrix=smpte170m"), "{k}");
        let limited = args(Encoder::X265, p, Color { full: false, ..SRGB }, 50).join(" ");
        assert!(limited.contains("-color_range tv") && limited.contains("range=limited"), "{limited}");
    }
}
