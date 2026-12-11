use super::*;

use std::cell::RefCell;

thread_local! {
    /// The FFmpeg `encode` uses on this thread instead of the one `start_probe` found.
    pub(super) static GIVEN: RefCell<Option<Ready>> = const { RefCell::new(None) };
}

#[test]
fn candidates_by_the_choice() {
    let (s, d) = (PathBuf::from("/usr/bin/ffmpeg"), PathBuf::from("/data/ffmpeg"));
    assert_eq!(candidates(EngineChoice::SystemIfRecent, Some(s.clone()), Some(d.clone())), vec![s.clone(), d.clone()]);
    assert_eq!(candidates(EngineChoice::SystemIfRecent, None, Some(d.clone())), vec![d.clone()]);
    assert_eq!(candidates(EngineChoice::System, Some(s.clone()), Some(d.clone())), vec![s.clone()]);
    assert_eq!(candidates(EngineChoice::System, None, Some(d.clone())), Vec::<PathBuf>::new());
    assert_eq!(candidates(EngineChoice::Downloaded, Some(s.clone()), None), Vec::<PathBuf>::new());
    assert_eq!(candidates(EngineChoice::Downloaded, Some(s), Some(d.clone())), vec![d.clone()]);
    assert_eq!(candidates(EngineChoice::SystemIfRecent, Some(d.clone()), Some(d.clone())), vec![d]);
}

/// #398: the first Save as… of a session asks nothing of the system's FFmpeg on the thread of
/// the window (it waited there for `ffmpeg -decoders`): a fake `ffmpeg` that sleeps first in
/// `PATH`, in a process of its own (the system's FFmpeg is looked for once per process).
#[test]
#[cfg(unix)]
fn save_as_waits_for_no_ffmpeg() {
    use crate::audit_family_1::{Harness, folder, own_folder_with_slow_ffmpeg};
    use std::time::{Duration, Instant};
    if own_folder_with_slow_ffmpeg("heic_write::tests::save_as_waits_for_no_ffmpeg") {
        return;
    }
    let dir = folder("slow-ffmpeg", &["a.png"]);
    let mut h = Harness::new(&dir);
    let a = h.app.files()[0].path.clone();
    crate::ffmpeg::WAITED.with(|w| w.set(0));
    let start = Instant::now();
    h.app.open_convert(Some(a));
    h.until(|app| app.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture read");
    h.frame(Vec::new());
    assert_eq!(crate::ffmpeg::WAITED.with(std::cell::Cell::get), 0, "the window asked for the system's FFmpeg");
    // Below the fake's 30 s also on the CI, where the limit is longer (audit 8/12 G.5).
    assert!(start.elapsed() < crate::test_wait::limit(15).min(Duration::from_secs(25)), "Save as… open in {:?}", start.elapsed());
}

/// HP1: closing EyeCanSee while the probe ran left it in libheif, which the end of the process
/// closes: a crash on the way out. `stop_probe` kills its FFmpeg (here a fake one that sleeps 30
/// seconds, beyond `ffmpeg::PROBE_LIMIT`) and the probe ends at once, keeping nothing.
#[test]
#[cfg(all(unix, feature = "heif"))]
fn the_probe_stops_at_once() {
    use crate::audit_family_1::own_folder_with_slow_ffmpeg;
    use std::time::{Duration, Instant};
    if own_folder_with_slow_ffmpeg("heic_write::tests::the_probe_stops_at_once") {
        return;
    }
    static DONE: AtomicBool = AtomicBool::new(false);
    start_probe(|| DONE.store(true, Ordering::Relaxed));
    assert!(PROBING.load(Ordering::Relaxed), "the probe started");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(state(), State::Checking, "the fake FFmpeg still sleeps");
    let start = Instant::now();
    assert!(stop_probe(Duration::from_secs(5)), "the probe still runs");
    assert!(start.elapsed() < crate::test_wait::limit(2), "stopped in {:?}", start.elapsed());
    assert_eq!(state(), State::Checking, "a stopped probe keeps nothing: it is tried again");
    assert!(!PROBE_STOP.load(Ordering::Relaxed), "a later probe is not stopped");
    assert!(!DONE.load(Ordering::Relaxed), "a stopped probe says nothing: the window may be gone");
}

#[test]
fn states() {
    use EngineChoice::*;
    let one = [PathBuf::from("/usr/bin/ffmpeg")];
    assert_eq!(decide(SystemIfRecent, &one, Some(true), false, true), State::Ready);
    assert_eq!(decide(SystemIfRecent, &one, None, false, true), State::Checking);
    // The system's cannot: the downloaded one is offered, unless it is there already.
    assert_eq!(decide(SystemIfRecent, &one, Some(false), false, true), State::Download);
    assert_eq!(decide(SystemIfRecent, &one, Some(false), true, true), State::Unavailable);
    // None at all.
    assert_eq!(decide(SystemIfRecent, &[], None, false, true), State::Download);
    assert_eq!(decide(Downloaded, &[], None, false, true), State::Download);
    // "The system's only": never the download.
    assert_eq!(decide(System, &[], None, false, true), State::Unavailable);
    assert_eq!(decide(System, &one, Some(false), false, true), State::Unavailable);
    // No component for this system.
    assert_eq!(decide(SystemIfRecent, &[], None, false, false), State::Unavailable);
}

/// The reason under the pointer only for "the system's only" with a system FFmpeg without HEVC:
/// not while it is tried, nor when the download is offered or the choice is another.
#[test]
fn why_off_only_for_the_system_choice() {
    assert_eq!(why_off(State::Unavailable, EngineChoice::System), Some("convert-heic-system-only"));
    for s in [State::Ready, State::Checking, State::Download] {
        assert_eq!(why_off(s, EngineChoice::System), None, "{s:?}");
    }
    for c in [EngineChoice::Downloaded, EngineChoice::SystemIfRecent] {
        assert_eq!(why_off(State::Unavailable, c), None, "{c:?}");
    }
}

/// No FFmpeg found that writes HEIC: an error said in the user's language, not in English.
#[test]
fn without_ffmpeg_said() {
    let img = image::DynamicImage::new_rgb8(4, 4);
    let e = encode(&img, &crate::encode::Options::default(), &crate::encode::Blocks::default()).unwrap_err();
    assert_eq!(e, crate::fault::said(NO_FFMPEG, ""));
    let it = crate::i18n::I18n::new("it");
    assert_eq!(it.told(&e), "Nessun FFmpeg su questo computer sa salvare in HEIC.");
}

#[cfg(feature = "heif")]
pub(crate) mod with_libheif {
    use super::*;
    use crate::encode::{Format, Options, Original};
    use image::DynamicImage;

    /// Our encoder, chosen by its name: also after every other `LibHeif` was dropped, which
    /// unregisters every encoder when libheif's count of users goes back to zero (a picture
    /// decoded, `decode::heif`).
    #[test]
    fn registered_and_kept() {
        let lib = library().expect("registered");
        for _ in 0..3 {
            drop(libheif_rs::LibHeif::new());
        }
        let hevc = lib.encoder_descriptors(64, Some(libheif_rs::CompressionFormat::Hevc), None);
        let ours: Vec<_> = hevc.iter().filter(|d| d.id() == crate::heic_plugin::ID).collect();
        assert_eq!(ours.len(), 1);
        assert_eq!(ours[0].name(), "FFmpeg HEVC (EyeCanSee)");
    }

    #[test]
    fn largest_picture() {
        assert!(fits(Encoder::X265, 16384, 8704));
        assert!(!fits(Encoder::X265, 16384, 8705));
        assert!(!fits(Encoder::X265, 16385, 8704));
        // kvazaar pads to 8: 16380 is 16384 for it.
        assert!(fits(Encoder::Kvazaar, 16380, 8700) && !fits(Encoder::Kvazaar, 16384, 8705));
        // 16380 × 8705 alone would fit, padded to 16384 × 8712 it does not.
        assert!(!fits(Encoder::Kvazaar, 16380, 8705));
    }

    /// EXIF with the date, the place and an orientation (the pixels are upright: it goes).
    pub(crate) fn exif() -> Vec<u8> {
        use exif::{Field, In, Rational, Tag, Value};
        let f = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
        let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
        let r = |n, d| Rational { num: n, denom: d };
        let fields = [
            f(Tag::Make, ascii("Test camera")),
            f(Tag::Orientation, Value::Short(vec![6])),
            f(Tag::DateTimeOriginal, ascii("2026:12:06 10:20:30")),
            f(Tag::GPSLatitudeRef, ascii("N")),
            f(Tag::GPSLatitude, Value::Rational(vec![r(45, 1), r(25, 1), r(2543, 100)])),
            f(Tag::GPSLongitudeRef, ascii("E")),
            f(Tag::GPSLongitude, Value::Rational(vec![r(9, 1), r(11, 1), r(30, 1)])),
        ];
        crate::meta::write_exif(&fields, true).unwrap()
    }

    pub(crate) fn field(heic: &[u8], tag: exif::Tag) -> Option<String> {
        let chunk = crate::meta::exif_chunk(heic)?;
        let e = exif::Reader::new().read_raw(chunk).ok()?;
        e.get_field(tag, exif::In::PRIMARY).map(|f| f.display_value().to_string())
    }

    /// The original of the tests: `img` with EXIF, a colour profile (bytes to carry, named RGB),
    /// XMP and IPTC.
    pub(crate) fn original(img: DynamicImage) -> Original {
        let iim = crate::xmp::tests::iim(&[(80, "Ann"), (90, "Québec")]);
        let irb = crate::meta_write::irb_of_iim(&iim);
        let icc = b"not a real one: RGB bytes to carry".to_vec();
        crate::encode::tests::original_with(img, Some(exif()), Some(icc), Some(crate::xmp::tests::SAMPLE.as_bytes().to_vec()), Some(irb))
    }

    /// Saved as HEIC by `r`, as Save as… does.
    pub(crate) fn saved(original: &Original, o: Options, r: &Ready) -> Result<Vec<u8>, String> {
        GIVEN.with(|g| *g.borrow_mut() = Some(r.clone()));
        let out = original.encode(&Options { format: Format::Heic, ..o });
        GIVEN.with(|g| *g.borrow_mut() = None);
        out
    }

    /// The metadata of a HEIC written from `original`'s: EXIF with the date and the place, no
    /// orientation; the colour profile; the XMP fitted to `w` × `h`, with the IPTC's city.
    pub(crate) fn kept_meta(heic: &[u8], w: u32, h: u32) {
        assert_eq!(field(heic, exif::Tag::DateTimeOriginal).as_deref(), Some("2026-12-06 10:20:30"));
        assert!(crate::meta_strip::exif_has_position(&crate::meta::exif_chunk(heic).unwrap()));
        assert!(field(heic, exif::Tag::Orientation).is_none_or(|o| o == "row 0 at top and column 0 at left"), "{:?}", field(heic, exif::Tag::Orientation));
        let x = crate::meta_write::read(heic, None);
        assert_eq!(x.icc.as_deref(), Some(&b"not a real one: RGB bytes to carry"[..]));
        let xmp = crate::encode::tests::kept_xmp_like(heic, w, h);
        assert!(xmp.contains("<photoshop:City>Québec</photoshop:City>"), "{xmp}");
    }

    /// A fake FFmpeg: a shell script.
    #[cfg(unix)]
    fn fake(dir: &std::path::Path, name: &str, script: &str) -> Ready {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\ncat >/dev/null\n{script}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        Ready { program: p, encoder: Encoder::X265, ten_bit: false }
    }

    #[cfg(unix)]
    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-heic-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An FFmpeg that fails, or writes something that is not a stream, gives an error with its
    /// words; nothing crosses libheif as a crash.
    #[test]
    #[cfg(unix)]
    fn failing_ffmpeg() {
        let dir = temp("fail");
        let img = DynamicImage::new_rgb8(20, 10);
        let b = crate::encode::Blocks::default();
        let none: Arc<AtomicBool> = Arc::default();
        let refused = fake(&dir, "refused", "echo \"Unknown encoder 'libx265'\" >&2; exit 1");
        let e = encode_with(&img, 50, false, &b, &refused, &none, None).unwrap_err();
        assert!(e.contains("Unknown encoder 'libx265'"), "{e}");
        for (name, script) in [("garbage", "echo garbage"), ("empty", "exit 0"), ("killed", "kill -9 $$")] {
            let r = fake(&dir, name, script);
            assert!(encode_with(&img, 50, false, &b, &r, &none, None).is_err(), "{name}");
        }
        let missing = Ready { program: dir.join("none"), encoder: Encoder::X265, ten_bit: false };
        assert!(encode_with(&img, 50, false, &b, &missing, &none, None).is_err());
        // Stopped: by the time limit, or by the caller.
        // `exec`: no process of its own left holding the pipes, as FFmpeg has none.
        let slow = fake(&dir, "slow", "exec sleep 30");
        let t = std::time::Instant::now();
        assert!(encode_with(&img, 50, false, &b, &slow, &none, Some(std::time::Duration::from_millis(300))).is_err());
        let stop = Arc::new(AtomicBool::new(true));
        assert_eq!(encode_with(&img, 50, false, &b, &slow, &stop, None).unwrap_err(), crate::heic_plugin::STOPPED);
        assert!(t.elapsed() < std::time::Duration::from_secs(10), "{:?}", t.elapsed());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #416: a HEIC being saved (Save as…, Convert…) stops when its caller says so: the page
    /// closed, other options, Cancel. Before, only the probe could stop FFmpeg.
    #[test]
    #[cfg(unix)]
    fn saving_stopped_by_the_caller() {
        let dir = temp("stopped");
        let slow = fake(&dir, "slow", "exec sleep 30");
        let original = original(DynamicImage::new_rgb8(20, 10));
        let t = std::time::Instant::now();
        let asked = move || t.elapsed() > std::time::Duration::from_millis(300);
        let e = stopping_when(asked, || saved(&original, Options::default(), &slow)).unwrap_err();
        assert!(e.contains(crate::heic_plugin::STOPPED), "{e}");
        assert!(t.elapsed() < std::time::Duration::from_secs(10), "{:?}", t.elapsed());
        // Only for what runs inside: after it, nothing stops.
        assert!(!stop_asked());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #416: the stop of a preview of Save as… is raised when the page drops it (closed, or
    /// replaced by the next preview's).
    #[test]
    fn preview_stop_raised_when_dropped() {
        let stop = Stop::default();
        let flag = stop.flag();
        assert!(!stop.raised());
        drop(stop);
        assert!(flag.load(Ordering::Relaxed));
    }

    /// A real stream (16 × 16, made by libx265 with `heic_plugin::args`), in the code: the files
    /// under `src/` are read as text by `i18n::tests::error_ids_exist`.
    #[cfg(unix)]
    const SAMPLE16: [u8; 208] = [
        0x00, 0x00, 0x00, 0x01, 0x40, 0x01, 0x0c, 0x01, 0xff, 0xff, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x90, 0x00, 0x00, 0x03,
        0x00, 0x00, 0x03, 0x00, 0x1e, 0x95, 0x98, 0x09, 0x00, 0x00, 0x00, 0x01, 0x42, 0x01, 0x01, 0x01, 0x60, 0x00, 0x00, 0x03,
        0x00, 0x90, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x1e, 0xa0, 0x88, 0x45, 0x96, 0x56, 0x6a, 0xbc, 0xae, 0x6e, 0x02,
        0x1a, 0x0c, 0x08, 0x00, 0x00, 0x03, 0x00, 0x08, 0x00, 0x00, 0x03, 0x00, 0xc8, 0x40, 0x00, 0x00, 0x00, 0x01, 0x44, 0x01,
        0xc1, 0x73, 0xd0, 0x89, 0x00, 0x00, 0x01, 0x28, 0x01, 0xaf, 0x11, 0x80, 0xb9, 0xa2, 0xfe, 0x18, 0x3a, 0x24, 0x5f, 0xbf,
        0xf9, 0xa9, 0x10, 0x62, 0xa6, 0x54, 0xff, 0x84, 0xd1, 0x22, 0x8e, 0x79, 0xc4, 0x2e, 0x39, 0xd3, 0x8c, 0x6d, 0x06, 0x7b,
        0xf8, 0x43, 0x54, 0x51, 0x1f, 0x8d, 0x57, 0x1b, 0x3c, 0x4d, 0x2e, 0x6e, 0x65, 0x7d, 0x0e, 0x7a, 0x4c, 0x16, 0xe2, 0x40,
        0xe8, 0x00, 0x7f, 0x0e, 0x8f, 0xfb, 0xb7, 0xb8, 0x84, 0x26, 0xa4, 0x48, 0x67, 0x89, 0x05, 0x23, 0xfc, 0xf8, 0xc0, 0xbd,
        0xbb, 0x0d, 0xa7, 0xdb, 0x39, 0x34, 0xf8, 0x1e, 0x75, 0x79, 0x7e, 0xf9, 0xd1, 0x69, 0x56, 0x01, 0x73, 0x86, 0xbe, 0x45,
        0x4f, 0x38, 0x66, 0xfe, 0xbd, 0x1b, 0xe9, 0x8c, 0xb2, 0xd8, 0xe7, 0x23, 0x6d, 0x29, 0xa5, 0x70, 0x18, 0x7b, 0x2f, 0x9f,
        0x92, 0xac, 0xe4, 0x85, 0x4a, 0x54, 0xc8, 0x40,
    ];

    /// The file libheif writes around a stream: with an FFmpeg that gives a real one (16 × 16, made
    /// by libx265 with `heic_plugin::args`), a picture with odd sides is cropped back to them, and
    /// every metadata of the original is in it. No FFmpeg needed.
    #[test]
    #[cfg(unix)]
    fn file_with_the_metadata() {
        let dir = temp("file");
        let stream = dir.join("sample16.hevc");
        std::fs::write(&stream, SAMPLE16).unwrap();
        let r = fake(&dir, "x265", &format!("cat '{}'", stream.display()));
        let original = original(DynamicImage::ImageRgb8(image::RgbImage::from_pixel(15, 9, image::Rgb([200, 30, 30]))));
        let heic = saved(&original, Options::default(), &r).unwrap();
        assert_eq!(&heic[4..12], b"ftypheic");
        let back = crate::decode::decode_full(&heic, "x.heic").unwrap();
        assert_eq!((back.width(), back.height()), (15, 9));
        kept_meta(&heic, 15, 9);
        // Encoded again after a picture was decoded (libheif's users back to zero in between).
        assert!(saved(&original, Options::default(), &r).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

