//! The image in the viewer copied to the system clipboard, to paste it into another program
//! (#430; `bozze/immagine-negli-appunti.md` in the notes, choices of Piero of 9/12): Ctrl + C, and
//! Edit > Copy image (Copy frame on a video) and the right-click menu. The whole image, at its own
//! size, upright and turned as the viewer shows it: the picture Save as… would save, read again
//! from its source through the same chain (`App::copy_image`, in `copy_image_app.rs`); of an
//! animation or a TIFF with pages, the frame or page shown. No egui here but its image type.
//!
//! Which way to the clipboard (`way`): on Wayland EyeCanSee offers the PNG itself
//! (`drag_out::wayland_clip`, no size limit); elsewhere arboard, which on X11 (and on GNOME when
//! the Wayland binding is missing, through Xwayland) cannot hand over a PNG larger than about
//! 16 MB (`edit::clip_limit`): the image is not copied then, and a message says why.

use std::hash::{Hash, Hasher};

use eframe::egui::{Color32, ColorImage};
use image::{DynamicImage, RgbaImage};

use crate::i18n::I18n;
use crate::transform::Turn;

/// What is known of the file shown in the viewer, to choose what Ctrl + C copies (`plan`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Facts {
    /// A video or a sound (`decode::is_played`), and of these a sound.
    pub played: bool,
    pub audio: bool,
    /// A PDF shown with its pages (feature `pdf`): its Ctrl + C is its text's (#425).
    pub pdf: bool,
    /// The video's player is there: its frame can be asked for.
    pub player: bool,
    /// The video has no picture, only sound (`App::video_without_picture`).
    pub sound_only: bool,
    /// An animation shows a frame of its own (`frame_shown`).
    pub frame_shown: bool,
    /// A copy is being prepared.
    pub busy: bool,
}

/// What Ctrl + C copies of the file shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Plan {
    /// The frame of the video, paused, as Save frame as… takes it (already turned).
    Frame,
    /// The frame shown of an animation.
    Shown,
    /// The picture Save as… reads: a 3D model or a CAD layout as shown, any other file decoded
    /// whole (of a TIFF the page shown, a 360° panorama flat, a motion photo's photo, a RAW
    /// developed).
    Asked,
    /// Nothing: why, a Fluent id.
    Off(&'static str),
}

pub(crate) fn plan(f: &Facts) -> Plan {
    match () {
        _ if f.busy => Plan::Off("off-copy-image-busy"),
        _ if f.pdf => Plan::Off("off-copy-image-pdf"),
        _ if f.audio => Plan::Off("off-copy-image-audio"),
        _ if f.sound_only => Plan::Off(crate::video::SOUND_ONLY),
        _ if f.played && !f.player => Plan::Off("off-copy-frame-wait"),
        _ if f.played => Plan::Frame,
        _ if f.frame_shown => Plan::Shown,
        _ => Plan::Asked,
    }
}

/// The text of the menu entry: Copy frame on a video, Copy image on anything else.
pub(crate) fn label(played: bool, audio: bool) -> &'static str {
    if played && !audio { "menu-copy-frame" } else { "menu-copy-image" }
}

/// `image` as it goes on the clipboard: 8 bits a channel with its alpha (what arboard and egui
/// take; a 16-bit or HDR picture is brought down as Save as… does for an 8-bit format), turned
/// as the viewer shows it.
pub(crate) fn prepared(mut image: DynamicImage, turn: Turn) -> RgbaImage {
    turn.apply(&mut image);
    match image {
        DynamicImage::ImageRgba8(rgba) => rgba,
        other => other.to_rgba8(),
    }
}

/// The memory a copy of a `width` × `height` image takes, besides the `decoded` picture: its RGBA
/// pixels, the PNG (at most about as large), and on Windows the bitmap arboard puts beside it
/// (`windows`).
pub(crate) fn need(width: u32, height: u32, decoded: u64, windows: bool) -> u64 {
    let rgba = (u64::from(width) * u64::from(height)).saturating_mul(4);
    let copies = if windows { 3 } else { 2 };
    decoded.saturating_add(rgba.saturating_mul(copies))
}

/// The way to the clipboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Way {
    /// EyeCanSee's own source on the Wayland connection, without a size limit.
    Wayland,
    /// arboard through X11: at most `clip_limit::LIMIT` bytes of PNG.
    X11,
    /// arboard otherwise: Windows, or Wayland's data-control protocol (KDE) when our own source
    /// is missing.
    System,
}

/// `ours`: our Wayland source is bound; `x11`: arboard goes through X11 (`clip_limit::through_x11`).
pub(crate) fn way(ours: bool, x11: bool) -> Way {
    match () {
        _ if ours => Way::Wayland,
        _ if x11 => Way::X11,
        _ => Way::System,
    }
}

/// Why an image was not copied.
#[derive(Debug, PartialEq)]
pub(crate) enum Failure {
    /// Its PNG, this many bytes, is over what X11 hands over in one request.
    TooLargeForX11(usize),
    /// It would need this much memory, more than half the computer's.
    Memory(u64),
    /// Read, decoded or put on the clipboard: the detail.
    Failed(String),
}

impl Failure {
    /// The message of the error bar; `ram`, the computer's memory.
    pub(crate) fn text(&self, i18n: &I18n, ram: u64) -> String {
        match self {
            Failure::TooLargeForX11(bytes) => i18n.t_args("image-copy-x11-too-large", &[("size", &crate::human::size(i18n, *bytes as u64))]),
            Failure::Memory(need) => {
                let gb = |b| crate::view_memory::gigabytes(i18n, b);
                i18n.t_args("image-copy-memory", &[("need", &gb(*need)), ("ram", &gb(ram))])
            }
            Failure::Failed(detail) => failed_text(i18n, detail),
        }
    }
}

/// An image not copied for `detail` (audit 15/12, E.2): an image that could not be read in the
/// viewer's words (`load_error`), a refusal of the system in ours, inside "Image not copied: …";
/// the text of a decoder or of the clipboard under our sentence, in brackets, never in it.
fn failed_text(i18n: &I18n, detail: &str) -> String {
    let read = i18n.load_error(detail);
    if read != detail {
        return i18n.t_args("image-copy-failed", &[("detail", &read)]);
    }
    i18n.told_plainly_under("image-copy-failed", detail, "image-copy-failed-other")
}

/// A copy prepared in the background: done (on the clipboard), offered to the compositor (on it
/// once the window has the keyboard: `wayland_clip::take`), or not made.
#[derive(Debug, PartialEq)]
pub(crate) enum Copied {
    Done(u64),
    Offered(u64),
    Not(Failure),
}

/// `image` (already `prepared`) on the clipboard by `way`; on a thread of its own. The number is
/// its `fingerprint`, by which the app tells it when a paste gives it back.
pub(crate) fn put(image: &RgbaImage, way: Way) -> Copied {
    let print = fingerprint_rgba(image);
    match way {
        Way::Wayland => match png(image).and_then(|png| offer(png.into(), true)) {
            Ok(()) => Copied::Offered(print),
            Err(e) => Copied::Not(Failure::Failed(e)),
        },
        Way::X11 => match crate::edit::clip_limit::too_large(image.as_raw(), image.width(), image.height()) {
            Some(bytes) => Copied::Not(Failure::TooLargeForX11(bytes)),
            None => through_arboard(image, print),
        },
        Way::System => through_arboard(image, print),
    }
}

#[cfg(target_os = "linux")]
fn offer(png: std::sync::Arc<[u8]>, viewers: bool) -> Result<(), String> {
    crate::drag_out::wayland_clip::offer(png, viewers)
}

#[cfg(not(target_os = "linux"))]
fn offer(_png: std::sync::Arc<[u8]>, _viewers: bool) -> Result<(), String> {
    Err("no Wayland here".into())
}

/// The editor's PNG on the clipboard by our own source (`edit_page::own_source`).
pub(crate) fn offer_editors(png: std::sync::Arc<[u8]>) -> Result<(), String> {
    offer(png, false)
}

/// The PNG of `image`, made fast (a large photo is copied in seconds, not in a minute).
pub(crate) fn png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder as _;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// arboard's clipboard, kept for the whole run: on X11 the program that copied serves the paste
/// while it lives (the doc of `arboard::Clipboard`). Used by one copy at a time.
#[cfg(any(not(test), windows))]
static ARBOARD: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);

#[cfg(any(not(test), windows))]
fn with_arboard(image: &RgbaImage, print: u64) -> Copied {
    let data = arboard::ImageData { width: image.width() as usize, height: image.height() as usize, bytes: std::borrow::Cow::Borrowed(image.as_raw()) };
    let r = ARBOARD.lock().map_err(|_| "clipboard in use".to_string()).and_then(|mut held| {
        if held.is_none() {
            *held = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        held.as_mut().map_or(Err("no clipboard".to_string()), |c| c.set_image(data).map_err(|e| e.to_string()))
    });
    match r {
        Ok(()) => {
            clipboard_number::remember();
            Copied::Done(print)
        }
        Err(e) => {
            clipboard_number::remember_empty();
            Copied::Not(Failure::Failed(e))
        }
    }
}

#[cfg(not(test))]
use with_arboard as through_arboard;

/// Asked by the tests by hand of the real clipboard of Windows (`clip_keys::live`).
#[cfg(all(test, windows))]
pub(crate) static REAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The tests never reach the clipboard of the desktop: the image counts as put, but with `REAL`.
#[cfg(test)]
fn through_arboard(image: &RgbaImage, print: u64) -> Copied {
    let _ = image;
    #[cfg(windows)]
    if REAL.load(std::sync::atomic::Ordering::SeqCst) {
        return with_arboard(image, print);
    }
    Copied::Done(print)
}

/// Whether the clipboard holds the image put last still, known without reading it (#430, C3: eframe
/// reads and decodes a whole PNG on the window's thread to paste it): on Wayland our own source not
/// replaced since (`wayland_clip::holds`); on Windows the clipboard's number unchanged since the
/// image went on it (`GetClipboardSequenceNumber`, one more for every change), or since an image
/// that did not go on it left it empty (D237). Through X11 it is not known: `false`, and the
/// clipboard is read as before.
#[cfg(target_os = "linux")]
pub(crate) fn still_ours() -> bool {
    crate::drag_out::wayland_clip::holds()
}

#[cfg(windows)]
pub(crate) fn still_ours() -> bool {
    clipboard_number::holds()
}

#[cfg(not(any(target_os = "linux", windows)))]
pub(crate) fn still_ours() -> bool {
    false
}

/// The clipboard's number on Windows when arboard put the image on it, or left it empty.
#[cfg(windows)]
mod clipboard_number {
    use std::sync::atomic::{AtomicU32, Ordering};

    use windows_sys::Win32::System::DataExchange::{CountClipboardFormats, GetClipboardSequenceNumber};

    /// 0: none (Windows gives 0 when it cannot say).
    static PUT: AtomicU32 = AtomicU32::new(0);

    pub(super) fn remember() {
        // SAFETY: no arguments; it only reads the number of the window station.
        PUT.store(unsafe { GetClipboardSequenceNumber() }, Ordering::SeqCst);
    }

    /// An image not put: arboard empties the clipboard first, and the files copied before it still
    /// paste (`App::own_image_held`) if it stayed empty. With anything on it (not emptied, another
    /// program using it, or something copied since) the number is not kept. Read before the count:
    /// what comes between the two changes it.
    pub(super) fn remember_empty() {
        // SAFETY: no arguments; they only read the number and the count, the clipboard not opened.
        let (number, formats) = unsafe { (GetClipboardSequenceNumber(), CountClipboardFormats()) };
        if formats == 0 {
            PUT.store(number, Ordering::SeqCst);
        }
    }

    pub(super) fn holds() -> bool {
        let put = PUT.load(Ordering::SeqCst);
        // SAFETY: as above.
        put != 0 && put == unsafe { GetClipboardSequenceNumber() }
    }
}

#[cfg(all(not(windows), not(test)))]
mod clipboard_number {
    pub(super) fn remember() {}
    pub(super) fn remember_empty() {}
}

/// Pixels compared by `fingerprint`, spread over the image: enough to tell two images apart, few
/// enough to be quick on a large photo pasted back.
const SAMPLES: usize = 4096;

/// A number for an image of `size` whose pixel `i` is `pixel(i)`, as egui keeps them (alpha
/// multiplied in): the image copied and the same image given back by a paste have the same one.
fn fingerprint(size: [usize; 2], pixel: impl Fn(usize) -> Color32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    size.hash(&mut h);
    let n = size[0] * size[1];
    let step = (n / SAMPLES).max(1);
    for i in (0..n).step_by(step) {
        pixel(i).to_array().hash(&mut h);
    }
    h.finish()
}

/// The fingerprint of an image put on the clipboard.
pub(crate) fn fingerprint_rgba(image: &RgbaImage) -> u64 {
    let raw = image.as_raw();
    fingerprint([image.width() as usize, image.height() as usize], |i| Color32::from_rgba_unmultiplied(raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]))
}

/// The fingerprint of an image a paste gave (`egui::Event::PasteImage`).
pub(crate) fn fingerprint_pasted(image: &ColorImage) -> u64 {
    fingerprint(image.resolution(), |i| image.pixels()[i])
}

#[cfg(test)]
#[path = "copy_image_tests.rs"]
mod tests;
