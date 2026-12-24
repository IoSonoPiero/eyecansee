//! Saving a picture as HEIC (#388), without the interface. No HEVC encoder in the program: FFmpeg
//! encodes (the component downloaded once, or the system's with libx265 or libkvazaar), libheif,
//! already here to read HEIC, writes the file with the metadata (`heic_plugin`). Which FFmpeg can
//! (`probe`, in the background with `start_probe`), whether HEIC can be saved now (`state`), and the
//! file (`encode`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::settings::EngineChoice;

#[cfg(feature = "heif")]
pub use crate::heic_plugin::Encoder;

/// Without libheif (`--no-default-features`) there is no HEIC to write.
#[cfg(not(feature = "heif"))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoder {}

/// An FFmpeg that writes HEIC here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ready {
    pub program: PathBuf,
    pub encoder: Encoder,
    /// Also 10 bits (x265 built with them; kvazaar never through FFmpeg).
    pub ten_bit: bool,
}

/// Whether HEIC can be saved now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    /// The FFmpeg of this computer is being tried (`start_probe`).
    Checking,
    /// No FFmpeg that can: the downloaded one would.
    Download,
    /// No FFmpeg that can, and none to download: "the system's only" in the Options, or a
    /// downloaded one that cannot either, or a build without libheif.
    Unavailable,
}

/// The errors of `encode` (`fault::TOLD`): a picture larger than HEVC holds, no FFmpeg that writes HEIC.
pub(crate) const TOO_LARGE: &str = "error-heic-too-large";
pub(crate) const NO_FFMPEG: &str = "error-heic-no-ffmpeg";

/// The largest picture HEVC holds (Level 7.2, 16384 × 8704 samples): x265 refuses more, and up to
/// 3.5 broke on pictures of about 700 megapixels (libheif's `encoder_x265.cc`, GHSA-2c3g-p585-8rpq).
#[cfg(feature = "heif")]
pub const MAX_SAMPLES: u64 = 142_606_336;

/// Whether a `w` × `h` picture, padded as `encoder` takes it, is within `MAX_SAMPLES`.
#[cfg(feature = "heif")]
pub fn fits(encoder: Encoder, w: u32, h: u32) -> bool {
    let (pw, ph) = crate::heic_plugin::encoded_size(encoder, w, h);
    u64::from(pw) * u64::from(ph) <= MAX_SAMPLES
}

/// The FFmpegs to try for HEIC, in order, by the choice in the Options: the system's first (any:
/// HEIC needs an encoder, not the phones' decoders), then the downloaded one; "the system's only"
/// never takes the downloaded one, "the downloaded one" never the system's.
pub fn candidates(choice: EngineChoice, system: Option<PathBuf>, downloaded: Option<PathBuf>) -> Vec<PathBuf> {
    let list = match choice {
        EngineChoice::System => vec![system],
        EngineChoice::Downloaded => vec![downloaded],
        EngineChoice::SystemIfRecent => vec![system, downloaded],
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for p in list.into_iter().flatten() {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

fn current_candidates() -> Vec<PathBuf> {
    candidates(crate::engine::choice(), crate::ffmpeg::system_path(), crate::ffmpeg::downloaded())
}

/// What `probe` found, and for which FFmpegs: after a download they are others, tried again.
struct Probed {
    candidates: Vec<PathBuf>,
    ready: Option<Arc<Ready>>,
}

static PROBED: Mutex<Option<Probed>> = Mutex::new(None);
static PROBING: AtomicBool = AtomicBool::new(false);
/// Raised by `stop_probe`: the probe kills its FFmpeg and leaves libheif.
static PROBE_STOP: AtomicBool = AtomicBool::new(false);

/// The FFmpeg that writes HEIC, when `start_probe` found one for the FFmpegs there are now.
pub fn ready() -> Option<Arc<Ready>> {
    let now = current_candidates();
    PROBED.lock().ok()?.as_ref().filter(|p| p.candidates == now)?.ready.clone()
}

/// Whether HEIC can be saved now. `Checking` until `start_probe` has tried the FFmpegs there are.
pub fn state() -> State {
    if !cfg!(feature = "heif") {
        return State::Unavailable;
    }
    let now = current_candidates();
    let probed = PROBED.lock().ok().and_then(|p| p.as_ref().filter(|p| p.candidates == now).map(|p| p.ready.is_some()));
    decide(crate::engine::choice(), &now, probed, crate::ffmpeg::downloaded().is_some(), crate::component::FFMPEG.is_some())
}

/// `state` from what is known: the FFmpegs to try, what the probe found for them (`None`: not
/// tried yet), whether the component is downloaded and whether this system has one to download.
fn decide(choice: EngineChoice, candidates: &[PathBuf], probed: Option<bool>, downloaded: bool, offered: bool) -> State {
    let can_download = choice != EngineChoice::System && !downloaded && offered;
    match probed {
        Some(true) => State::Ready,
        _ if candidates.is_empty() || probed == Some(false) => {
            if can_download {
                State::Download
            } else {
                State::Unavailable
            }
        }
        _ => State::Checking,
    }
}

/// Why HEIC cannot be chosen, said when the pointer is on it: only when the user chose the
/// system's FFmpeg and it cannot write HEVC, so the one EyeCanSee downloads is the way out.
pub(crate) fn why_off(state: State, choice: EngineChoice) -> Option<&'static str> {
    (state == State::Unavailable && choice == EngineChoice::System).then_some("convert-heic-system-only")
}

/// Tries the FFmpegs there are now in the background, unless they were tried already or are
/// being tried; `done` when ready. Called again after FFmpeg is downloaded.
pub fn start_probe(done: impl Fn() + Send + 'static) {
    let now = current_candidates();
    let tried = PROBED.lock().is_ok_and(|p| p.as_ref().is_some_and(|p| p.candidates == now));
    if tried || !cfg!(feature = "heif") || PROBING.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::logging::spawn_named("heic-probe", move || {
        let ready = stopping_when(|| PROBE_STOP.load(Ordering::Relaxed), || probe(&now)).map(Arc::new);
        // Stopped: nothing found, nothing to keep; tried again by the next `start_probe`.
        let stopped = PROBE_STOP.load(Ordering::Relaxed);
        log!("heic: {now:?} → {ready:?}{}", if stopped { " (stopped)" } else { "" });
        if !stopped && let Ok(mut p) = PROBED.lock() {
            *p = Some(Probed { candidates: now, ready });
        }
        PROBING.store(false, Ordering::Relaxed);
        if !stopped {
            done();
        }
    });
}

/// Stops the probe of `start_probe` and waits for it, at most `limit`: it uses libheif, which the
/// end of the process closes, and a probe still in it then crashed EyeCanSee on the way out.
/// `true` when no probe runs any more (then a later `start_probe` tries again).
pub(crate) fn stop_probe(limit: std::time::Duration) -> bool {
    PROBE_STOP.store(true, Ordering::Relaxed);
    let start = std::time::Instant::now();
    while PROBING.load(Ordering::Relaxed) {
        if start.elapsed() > limit {
            log!("heic: the probe still runs after {limit:?}");
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    PROBE_STOP.store(false, Ordering::Relaxed);
    true
}

/// The first of `candidates` that writes a HEIC, with its first encoder that does: a small
/// picture with odd sides written as a real one is (the same options), within
/// `ffmpeg::PROBE_LIMIT`; then 10 bits. Nothing more once `stop_asked` (`stopping_when`).
#[cfg(feature = "heif")]
pub fn probe(candidates: &[PathBuf]) -> Option<Ready> {
    let small = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(17, 9, |x, y| image::Rgb([(x * 15) as u8, (y * 28) as u8, 128])));
    let blocks = crate::encode::Blocks::default();
    let limit = Some(crate::ffmpeg::PROBE_LIMIT);
    #[cfg(test)]
    let limit = limit.filter(|_| !tests::NO_LIMIT.load(Ordering::Relaxed));
    for program in candidates {
        for encoder in Encoder::ALL {
            if stop_asked() {
                return None;
            }
            let mut r = Ready { program: program.clone(), encoder, ten_bit: false };
            if encode_with(&small, 50, false, &blocks, &r, &Arc::default(), limit).is_err() {
                continue;
            }
            r.ten_bit = encoder == Encoder::X265 && !stop_asked() && encode_with(&small, 50, true, &blocks, &r, &Arc::default(), limit).is_ok_and(|h| !stop_asked() && luma_bits(&h) == Some(10));
            return Some(r);
        }
    }
    None
}

#[cfg(not(feature = "heif"))]
pub fn probe(_: &[PathBuf]) -> Option<Ready> {
    None
}

/// The bits of the picture of a HEIC file. FFmpeg turns 10 bits into 8 without a word when its
/// encoder has only 8: the file says what came out.
#[cfg(feature = "heif")]
pub(crate) fn luma_bits(heic: &[u8]) -> Option<u8> {
    Some(libheif_rs::HeifContext::read_from_bytes(heic).ok()?.primary_image_handle().ok()?.luma_bits_per_pixel())
}

thread_local! {
    /// What says the HEIC encoded on this thread is no longer wanted (`stopping_when`).
    static STOP: std::cell::RefCell<Option<Box<dyn Fn() -> bool>>> = const { std::cell::RefCell::new(None) };
}

/// `f` run with `stop` asked while FFmpeg encodes a HEIC on this thread, which it stops: Cancel of
/// Convert…, a preview of Save as… closed or no longer wanted (#416). Nothing else changes.
pub(crate) fn stopping_when<T>(stop: impl Fn() -> bool + 'static, f: impl FnOnce() -> T) -> T {
    let before = STOP.replace(Some(Box::new(stop)));
    let r = f();
    STOP.set(before);
    r
}

/// Whether the HEIC encoded on this thread is no longer wanted (`stopping_when`).
#[cfg(feature = "heif")]
pub(crate) fn stop_asked() -> bool {
    STOP.with_borrow(|s| s.as_ref().is_some_and(|f| f()))
}

/// A flag raised when this is dropped: the preview of a Save as… page closed or replaced (#416).
#[derive(Default)]
pub(crate) struct Stop(Arc<AtomicBool>);

impl Stop {
    pub(crate) fn flag(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }

    pub(crate) fn raise(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(crate) fn raised(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for Stop {
    fn drop(&mut self) {
        self.raise();
    }
}

/// The HEIC file of `img` with the metadata `b`, by the FFmpeg `start_probe` found.
pub(crate) fn encode(img: &image::DynamicImage, o: &crate::encode::Options, b: &crate::encode::Blocks) -> Result<Vec<u8>, String> {
    #[cfg(test)]
    let r = tests::GIVEN.with(|g| g.borrow().clone()).map(Arc::new).or_else(ready);
    #[cfg(not(test))]
    let r = ready();
    let r = r.ok_or_else(|| crate::fault::said(NO_FFMPEG, ""))?;
    encode_with(img, o.heic_quality, o.heic_ten_bit && r.ten_bit, b, &r, &Arc::default(), None)
}

/// The HEIC file of `img` (quality 0-100, 8 or 10 bits) with the metadata `b`, encoded by `r`;
/// `stop` stops FFmpeg, and so does `limit`. Transparency only when a pixel has some.
#[cfg(feature = "heif")]
pub(crate) fn encode_with(img: &image::DynamicImage, quality: u8, ten_bit: bool, b: &crate::encode::Blocks, r: &Ready, stop: &Arc<AtomicBool>, limit: Option<std::time::Duration>) -> Result<Vec<u8>, String> {
    use libheif_rs::{ColorProfileRaw, EncoderQuality, HeifContext};
    if !fits(r.encoder, img.width(), img.height()) {
        log!("heic: {} × {} > {MAX_SAMPLES}", img.width(), img.height());
        return Err(crate::fault::said(TOO_LARGE, ""));
    }
    let lib = library().ok_or("libheif: the encoder was refused")?;
    let mut picture = picture(img, ten_bit)?;
    if let Some(icc) = &b.icc {
        picture.set_color_profile_raw(&ColorProfileRaw::new(libheif_rs::color_profile_types::PROF, icc.clone())).map_err(|e| e.to_string())?;
    }
    let descriptor = ours(lib).ok_or("libheif: no encoder")?;
    let mut encoder = lib.encoder(descriptor).map_err(|e| e.to_string())?;
    encoder.set_quality(EncoderQuality::Lossy(quality.min(100))).map_err(|e| e.to_string())?;
    let mut ctx = HeifContext::new().map_err(|e| e.to_string())?;
    let job = crate::heic_plugin::Job { program: r.program.clone(), encoder: r.encoder, stop: stop.clone(), limit, error: None };
    let (handle, job) = crate::heic_plugin::with_job(job, || ctx.encode_image(&picture, &mut encoder, None));
    let handle = handle.map_err(|e| job.error.unwrap_or(e.message))?;
    if let Some(exif) = &b.exif {
        ctx.add_exif_metadata(&handle, exif).map_err(|e| e.to_string())?;
    }
    if let Some(xmp) = &b.xmp {
        ctx.add_xmp_metadata(&handle, xmp).map_err(|e| e.to_string())?;
    }
    ctx.write_to_bytes().map_err(|e| e.to_string())
}

#[cfg(not(feature = "heif"))]
pub(crate) fn encode_with(_: &image::DynamicImage, _: u8, _: bool, _: &crate::encode::Blocks, r: &Ready, _: &Arc<AtomicBool>, _: Option<std::time::Duration>) -> Result<Vec<u8>, String> {
    match r.encoder {}
}

/// libheif kept initialised for good, with our encoder registered: every `LibHeif` dropped
/// elsewhere (`decode::heif`) would otherwise take it to zero, which unregisters every encoder.
/// `None` when libheif refuses the encoder.
#[cfg(feature = "heif")]
pub(crate) fn library() -> Option<&'static libheif_rs::LibHeif> {
    static LIB: std::sync::OnceLock<Option<libheif_rs::LibHeif>> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        let lib = libheif_rs::LibHeif::new();
        (crate::heic_plugin::register() && ours(&lib).is_some()).then_some(lib)
    })
    .as_ref()
}

/// Our encoder among libheif's, by its name. Not with libheif-rs's own name filter: 3.0.0
/// passes libheif a pointer to a name already freed.
#[cfg(feature = "heif")]
pub(crate) fn ours(lib: &libheif_rs::LibHeif) -> Option<libheif_rs::EncoderDescriptor<'_>> {
    lib.encoder_descriptors(64, Some(libheif_rs::CompressionFormat::Hevc), None).into_iter().find(|d| d.id() == crate::heic_plugin::ID)
}

/// `img` as libheif's RGB picture: 8 bits, or 10 from the top bits of 16 (an 8-bit picture
/// stretched to them); with transparency only when a pixel has some.
#[cfg(feature = "heif")]
fn picture(img: &image::DynamicImage, ten_bit: bool) -> Result<libheif_rs::Image, String> {
    use libheif_rs::{Channel, ColorSpace, Image, RgbChroma};
    let alpha = see_through(img);
    let (w, h) = (img.width(), img.height());
    let chroma = match (ten_bit, alpha) {
        (false, false) => RgbChroma::Rgb,
        (false, true) => RgbChroma::Rgba,
        (true, false) => RgbChroma::HdrRgbLe,
        (true, true) => RgbChroma::HdrRgbaLe,
    };
    let mut picture = Image::new(w, h, ColorSpace::Rgb(chroma)).map_err(|e| e.to_string())?;
    picture.create_plane(Channel::Interleaved, w, h, if ten_bit { 10 } else { 8 }).map_err(|e| e.to_string())?;
    let plane = picture.planes_mut().interleaved.ok_or("libheif: no plane")?;
    let (stride, data) = (plane.stride, plane.data);
    let rows = data.chunks_mut(stride);
    match (ten_bit, alpha) {
        (false, false) => copy_rows(rows, img.as_rgb8().map_or_else(|| std::borrow::Cow::Owned(img.to_rgb8()), std::borrow::Cow::Borrowed).as_raw(), w as usize * 3),
        (false, true) => copy_rows(rows, img.as_rgba8().map_or_else(|| std::borrow::Cow::Owned(img.to_rgba8()), std::borrow::Cow::Borrowed).as_raw(), w as usize * 4),
        (true, false) => ten_rows(rows, img.as_rgb16().map_or_else(|| std::borrow::Cow::Owned(img.to_rgb16()), std::borrow::Cow::Borrowed).as_raw(), w as usize * 3),
        (true, true) => ten_rows(rows, img.as_rgba16().map_or_else(|| std::borrow::Cow::Owned(img.to_rgba16()), std::borrow::Cow::Borrowed).as_raw(), w as usize * 4),
    }
    Ok(picture)
}

#[cfg(feature = "heif")]
/// Whether a pixel of `img` lets something through: a picture opened from a HEIC is RGBA, all opaque.
fn see_through(img: &image::DynamicImage) -> bool {
    use image::DynamicImage::*;
    match img {
        ImageRgba8(p) => p.pixels().any(|p| p[3] < u8::MAX),
        ImageLumaA8(p) => p.pixels().any(|p| p[1] < u8::MAX),
        ImageRgba16(p) => p.pixels().any(|p| p[3] < u16::MAX),
        ImageLumaA16(p) => p.pixels().any(|p| p[1] < u16::MAX),
        ImageRgba32F(p) => p.pixels().any(|p| p[3] < 1.0),
        _ => false,
    }
}

#[cfg(feature = "heif")]
fn copy_rows<'a>(rows: impl Iterator<Item = &'a mut [u8]>, src: &[u8], row: usize) {
    for (dst, src) in rows.zip(src.chunks(row)) {
        dst[..row].copy_from_slice(src);
    }
}

/// 16-bit samples as 10-bit ones, little-endian as libheif's `HdrRgbLe`.
#[cfg(feature = "heif")]
fn ten_rows<'a>(rows: impl Iterator<Item = &'a mut [u8]>, src: &[u16], row: usize) {
    for (dst, src) in rows.zip(src.chunks(row)) {
        for (d, s) in dst.as_chunks_mut::<2>().0.iter_mut().zip(src) {
            *d = (s >> 6).to_le_bytes();
        }
    }
}

#[cfg(test)]
#[path = "heic_write/tests.rs"]
pub(crate) mod tests;

/// With a real FFmpeg: `cargo test heic_live -- --ignored --nocapture`.
#[cfg(all(test, feature = "heif"))]
#[path = "heic_write/live.rs"]
pub(crate) mod live;
