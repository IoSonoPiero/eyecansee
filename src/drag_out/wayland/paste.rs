//! What is on the clipboard, read from our own data device (FLACLI). mutter tells it only to the
//! last `wl_data_device` a program made: that of the drags (`super`), not egui's. egui then reads
//! it through X11; where there is no X11 (the Flatpak on Wayland) nothing was pasted. The last
//! offer of the clipboard is kept here, and read only when egui's reader and arboard have nothing
//! to read it with (`clip_keys::system_first`, `clip_open`).
//!
//! What comes is another program's: only the types of `TEXT` and the PNG are asked for, never more
//! than so many bytes, and never waiting for long; the PNG is decoded as arboard does, with the same
//! limits. The log says the type and the bytes, never what they are.

use std::fs::File;
use std::io::{Error, ErrorKind, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use eframe::egui::{ColorImage, Event};
use image::RgbaImage;
use wayland_client::Proxy;
use wayland_client::protocol::wl_data_offer::WlDataOffer;

use super::clip::PNG;
use super::{BOUND, Types};

/// The types of a text, the best first: those egui's reader takes (`smithay-clipboard`).
const TEXT: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
/// As egui pastes: the image only when there is no text.
const TEXT_OR_IMAGE: [&str; 4] = [TEXT[0], TEXT[1], TEXT[2], PNG];

/// How long a read waits: with nothing written (`idle`), and in all, however it is written
/// (`total`: a byte now and then would never be idle).
#[derive(Clone, Copy)]
struct Limits {
    idle: Duration,
    total: Duration,
}

/// On the window's thread, which stands still meanwhile.
const WINDOW: Limits = Limits { idle: Duration::from_secs(1), total: Duration::from_secs(3) };
/// On a thread of its own.
const BEHIND: Limits = Limits { idle: super::IDLE, total: Duration::from_secs(60) };

/// The most bytes of a PNG: the memory image-rs allows for its pixels (`image::Limits`), which a
/// PNG hardly exceeds; and of a text.
const MOST_PNG: usize = 512 << 20;
const MOST_TEXT: usize = 64 << 20;

/// What the clipboard offers now, until another copy takes its place.
static SELECTION: Mutex<Option<WlDataOffer>> = Mutex::new(None);

/// When what is on the clipboard was last given up on. Ctrl + V held down asks many times a second:
/// the window would stand still for each. Asked again after `PAUSE`, or for another copy.
static LATE: Mutex<Option<Instant>> = Mutex::new(None);
const PAUSE: Duration = Duration::from_secs(5);

fn paused(late: Option<Instant>, now: Instant) -> bool {
    late.is_some_and(|at| now.saturating_duration_since(at) < PAUSE)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The types of an offer among those read here; the others are not kept.
#[derive(Default)]
pub(super) struct Known(Mutex<Vec<&'static str>>);

impl Known {
    pub(super) fn note(&self, mime: &str) {
        let Some(known) = TEXT_OR_IMAGE.into_iter().find(|t| *t == mime) else { return };
        let mut all = lock(&self.0);
        if !all.contains(&known) {
            all.push(known);
        }
    }

    /// The first of `wanted` that is offered.
    fn first(&self, wanted: &[&'static str]) -> Option<&'static str> {
        let all = lock(&self.0);
        wanted.iter().copied().find(|w| all.contains(w))
    }
}

/// On the queue's thread: another copy, or none, is on the clipboard. The offer before goes.
pub(super) fn selection(new: Option<WlDataOffer>) {
    let old = std::mem::replace(&mut *lock(&SELECTION), new);
    *lock(&LATE) = None;
    if let Some(old) = old {
        old.destroy();
    }
}

/// For a paste, on the window's thread: the text, or, asked with `image`, the image when there is
/// no text.
pub(crate) fn event(image: bool) -> Option<Event> {
    if paused(*lock(&LATE), Instant::now()) {
        return None;
    }
    let (mime, bytes) = read(if image { &TEXT_OR_IMAGE } else { &TEXT }, WINDOW)?;
    pasted(mime, &bytes)
}

/// The image, on a thread of its own: it may wait for the program that copied it.
pub(crate) fn image() -> Option<RgbaImage> {
    let (_, bytes) = read(&[PNG], BEHIND)?;
    decoded(&bytes)
}

/// `bytes` of the type `mime` as egui gives them: an empty text is no paste.
pub(crate) fn pasted(mime: &str, bytes: &[u8]) -> Option<Event> {
    if mime == PNG {
        let img = decoded(bytes)?;
        let size = [img.width() as usize, img.height() as usize];
        return Some(Event::PasteImage(Arc::new(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))));
    }
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n");
    (!text.is_empty()).then_some(Event::Paste(text))
}

/// As arboard decodes the PNG of the clipboard, with the limits image-rs has by default.
fn decoded(png: &[u8]) -> Option<RgbaImage> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png);
    if img.is_err() {
        log!("clipboard: {PNG}, {} bytes, not an image", png.len());
    }
    img.ok().map(image::DynamicImage::into_rgba8)
}

/// The clipboard as the first of `wanted` it offers, and which; `None` with none of them, or not
/// read within `limits`.
fn read(wanted: &[&'static str], limits: Limits) -> Option<(&'static str, Vec<u8>)> {
    if !super::ready() {
        return None;
    }
    let (mime, pipe) = ask(wanted).inspect_err(|e| log!("clipboard: not asked for: {e}")).ok()??;
    let most = if mime == PNG { MOST_PNG } else { MOST_TEXT };
    match read_within(&pipe, limits, most) {
        Ok(bytes) => {
            log!("clipboard: {mime} read, {} bytes", bytes.len());
            Some((mime, bytes))
        }
        Err(e) => {
            log!("clipboard: {mime} not read: {e}");
            if e.kind() == ErrorKind::TimedOut {
                *lock(&LATE) = Some(Instant::now());
            }
            None
        }
    }
}

/// The program that copied asked to write into a pipe: the type, and our end of it. The offer is
/// held only for the request, never while the pipe is read: the queue's thread waits for it.
fn ask(wanted: &[&'static str]) -> std::io::Result<Option<(&'static str, File)>> {
    let Some(b) = BOUND.get() else { return Ok(None) };
    let held = lock(&SELECTION);
    let Some(offer) = held.as_ref() else { return Ok(None) };
    let Some(mime) = offer.data::<Types>().and_then(|t| t.known.first(wanted)) else { return Ok(None) };
    let (ours, theirs) = pipe()?;
    offer.receive(mime.to_string(), theirs.as_fd());
    b.conn.flush().map_err(Error::other)?;
    // `theirs` closes here: the end is seen once the other program closes its own.
    Ok(Some((mime, ours)))
}

/// A pipe: our end, to read, and the other program's. Neither goes to the programs started here
/// (std opens it with `O_CLOEXEC`): an ffmpeg would keep it open, and its end would never come.
fn pipe() -> std::io::Result<(File, File)> {
    let (ours, theirs) = std::io::pipe()?;
    Ok((OwnedFd::from(ours).into(), OwnedFd::from(theirs).into()))
}

/// All that is written to the other end of `pipe`, at most `most` bytes, within `limits`.
fn read_within(mut pipe: &File, limits: Limits, most: usize) -> std::io::Result<Vec<u8>> {
    super::never_waiting(pipe)?;
    let start = Instant::now();
    let (mut got, mut piece) = (Vec::new(), vec![0; 1 << 16]);
    loop {
        let left = limits.total.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Err(Error::new(ErrorKind::TimedOut, format!("not over in {:?}, {} bytes", limits.total, got.len())));
        }
        match pipe.read(&mut piece) {
            Ok(0) => return Ok(got),
            Ok(n) if got.len() + n > most => return Err(Error::new(ErrorKind::FileTooLarge, format!("over {most} bytes"))),
            Ok(n) => got.extend_from_slice(&piece[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if !super::ready_within(pipe, libc::POLLIN, limits.idle.min(left))? && limits.idle <= left {
                    return Err(Error::new(ErrorKind::TimedOut, format!("nothing written in {:?}", limits.idle)));
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// Longer than any wait of these tests: a read it alone would end fails the test.
    const NEVER: Duration = Duration::from_secs(3600);

    /// `read_within` on a thread: one that never ends fails the test instead of holding it.
    fn reading(ours: File, limits: Limits, most: usize) -> std::io::Result<Vec<u8>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(read_within(&ours, limits, most)));
        rx.recv_timeout(crate::test_wait::limit(60)).expect("still reading")
    }

    /// More than a pipe holds arrives whole, up to the most allowed; one byte over it is refused.
    #[test]
    fn all_is_read_up_to_the_most() {
        let sent: Vec<u8> = (0..1 << 20).map(|i: u32| (i % 251) as u8).collect();
        for (most, whole) in [(sent.len(), true), (sent.len() - 1, false)] {
            let (ours, mut theirs) = pipe().unwrap();
            let bytes = sent.clone();
            // Refused, our end closes and the writing fails: not looked at.
            let writer = std::thread::spawn(move || theirs.write_all(&bytes).is_ok());
            let got = reading(ours, Limits { idle: NEVER, total: NEVER }, most);
            if whole {
                assert!(got.unwrap() == sent, "not what was written");
                assert!(writer.join().unwrap());
            } else {
                // Its length, not a megabyte of bytes, in a failure.
                assert_eq!(got.map(|b| b.len()).unwrap_err().kind(), ErrorKind::FileTooLarge);
            }
        }
    }

    /// A program that writes nothing, its end open, is left after `idle`.
    #[test]
    fn a_program_that_does_not_write_is_left() {
        let (ours, _silent) = pipe().unwrap();
        let got = reading(ours, Limits { idle: Duration::from_millis(50), total: NEVER }, 1000);
        assert_eq!(got.unwrap_err().kind(), ErrorKind::TimedOut);
    }

    /// One that writes a byte now and then, never idle, is left after `total`.
    #[test]
    fn a_program_that_drips_is_left() {
        let (ours, mut theirs) = pipe().unwrap();
        // Until our end closes.
        std::thread::spawn(move || {
            while theirs.write_all(b"a").is_ok() {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let got = reading(ours, Limits { idle: NEVER, total: Duration::from_millis(200) }, usize::MAX);
        assert_eq!(got.unwrap_err().kind(), ErrorKind::TimedOut);
    }

    /// Neither end of the pipe goes to a program started meanwhile.
    #[test]
    fn the_pipe_closes_in_other_programs() {
        use std::os::fd::AsRawFd;
        let (ours, theirs) = pipe().unwrap();
        for end in [ours, theirs] {
            let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", end.as_raw_fd())).unwrap();
            let flags = info.lines().find_map(|l| l.strip_prefix("flags:")).unwrap();
            let flags = i32::from_str_radix(flags.trim(), 8).unwrap();
            assert!(flags & libc::O_CLOEXEC != 0, "{info}");
        }
    }

    /// Once given up on, the clipboard is not asked again for a while: Ctrl + V held down.
    #[test]
    fn not_asked_again_at_once() {
        let at = Instant::now();
        assert!(!paused(None, at));
        assert!(paused(Some(at), at) && paused(Some(at), at + PAUSE / 2));
        assert!(!paused(Some(at), at + PAUSE));
    }

    /// The type asked for: text before the image, the best text first whatever the order offered;
    /// the types not read here are not kept, nor one twice.
    #[test]
    fn the_type_among_those_offered() {
        let known = |offered: &[&str]| {
            let k = Known::default();
            offered.iter().for_each(|t| k.note(t));
            k
        };
        let all = known(&[PNG, "text/plain", "text/html", "UTF8_STRING", TEXT[0], TEXT[0]]);
        assert_eq!(lock(&all.0).len(), 4);
        assert_eq!(all.first(&TEXT_OR_IMAGE), Some(TEXT[0]));
        assert_eq!(all.first(&[PNG]), Some(PNG));
        assert_eq!(known(&["text/plain", "UTF8_STRING"]).first(&TEXT), Some("UTF8_STRING"));
        let image = known(&["image/jpeg", PNG]);
        assert_eq!((image.first(&TEXT), image.first(&TEXT_OR_IMAGE)), (None, Some(PNG)));
        // A file copied in another image viewer, without a text.
        assert_eq!(known(&["text/uri-list"]).first(&TEXT_OR_IMAGE), None);
    }

    /// The bytes as egui gives a paste: the ends of the lines, the image's size and pixels; nothing
    /// for an empty text or a broken PNG.
    #[test]
    fn bytes_as_a_paste() {
        assert_eq!(pasted(TEXT[0], b"one\r\ntwo\rthree\n"), Some(Event::Paste("one\ntwo\nthree\n".into())));
        assert_eq!(pasted(TEXT[0], b""), None);
        let mut png = Vec::new();
        RgbaImage::from_pixel(8, 6, image::Rgba([200, 100, 0, 128])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let Some(Event::PasteImage(img)) = pasted(PNG, &png) else { panic!("no image") };
        assert_eq!((img.resolution(), img.pixels()[47]), ([8, 6], eframe::egui::Color32::from_rgba_unmultiplied(200, 100, 0, 128)));
        assert_eq!(pasted(PNG, &png[..png.len() / 2]), None);
        assert_eq!(pasted(PNG, b"not an image"), None);
    }
}
