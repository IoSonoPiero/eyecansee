//! A damaged picture in Convert…, Resize… and a PDF (D436): said as a video FFmpeg cannot read, "the
//! file is damaged or cannot be read", in the user's language, never with the library's English.
//! What is not read for another reason is said as before. The pictures are made up.

use image::ImageFormat;

use super::*;
use crate::batch_summary::{Summary, summary, tests::outcome};
use crate::decode::damaged::tests::{cut_header, made_up, twelve_bits, unknown_compression};
use crate::i18n::I18n;

/// The JPEG inside its header, the PNG and the TIFF in half.
fn cut() -> [(&'static str, Vec<u8>); 3] {
    let half = |f| {
        let mut file = made_up(f);
        file.truncate(file.len() / 2);
        file
    };
    [("a.jpg", cut_header(&made_up(ImageFormat::Jpeg))), ("b.png", half(ImageFormat::Png)), ("c.tif", half(ImageFormat::Tiff))]
}

fn to(format: Format) -> Job {
    Job { format: Some(format), ..Default::default() }
}

/// The summary of the files left out `failed`, in `lang`.
fn told(failed: &[(&'static str, String)], lang: &str) -> Summary {
    summary(&I18n::new(lang), "batch-title", &outcome(failed, 0, failed.len(), failed.len()), String::new())
}

/// Each line of the list and of what Copy takes, in both languages, for every work that decodes.
#[test]
fn said_in_the_users_language() {
    let halved = Job { size: Size::Percent(50), ..Default::default() };
    for job in [to(Format::Png), to(Format::Pdf), halved] {
        let failed = cut().map(|(name, bytes)| convert(&bytes, name, &job).unwrap_err());
        for (lang, words) in [("en", "the file is damaged or cannot be read"), ("it", "il file è rovinato o non si legge")] {
            let s = told(&failed, lang);
            let want = ["a.jpg", "b.png", "c.tif"].map(|name| format!("{name}: {words}"));
            let plain = |lines: &[String]| lines.iter().map(|l| crate::save_dialogs::plain(l)).collect::<Vec<_>>();
            assert_eq!(s.groups.len(), 1);
            assert_eq!((plain(&s.groups[0].items), plain(&s.groups[0].copied)), (want.to_vec(), want.to_vec()), "{lang}");
            assert!(!["Format error", "end of file", "fill whole buffer", "bytes"].iter().any(|raw| s.copy.contains(raw)), "{}", s.copy);
        }
    }
}

/// The whole work on a folder: the damaged ones left out, the others saved. A JPEG cut in the middle
/// of its picture opens in part, as in the viewer, and is converted as it is.
#[test]
fn left_out_of_a_folder() {
    let dir = std::env::temp_dir().join(format!("eyecansee-batch-damaged-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let jpeg = made_up(ImageFormat::Jpeg);
    let others = [("d.jpg", jpeg[..jpeg.len() / 2].to_vec()), ("e.png", made_up(ImageFormat::Png))];
    let files: Vec<_> = cut().into_iter().chain(others).collect();
    for (name, bytes) in &files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let p = Arc::new(Progress::default());
    let dest = Dest { op: op.clone(), dir: "new/".into(), create: true, home: false };
    let paths = files.iter().map(|(name, _)| name.to_string()).collect();
    tokio::runtime::Runtime::new().unwrap().block_on(run(&op, paths, dest, to(Format::Webp), p.clone()));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(*p.saved.lock().unwrap(), ["new/d.webp", "new/e.webp"]);
    let s = told(&p.failed.lock().unwrap(), "it");
    let lines: Vec<_> = s.copy.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(lines, ["a.jpg", "b.png", "c.tif"].map(|name| format!("- {name}: il file è rovinato o non si legge")));
}

/// A format not supported, ImageMagick missing, a file that is no picture: "Cannot open x", with the
/// reader's own text for Copy, as before.
#[test]
fn the_others_as_before() {
    let _missing = crate::decode::pretend_magick_missing();
    for (name, bytes) in [("a.jpg", twelve_bits()), ("b.tif", unknown_compression()), ("c.jpg", b"made up".to_vec()), ("d.miff", b"id=ImageMagick made up".to_vec())] {
        let raw = crate::decode::decode_full(&bytes, name).unwrap_err();
        let e = convert(&bytes, name, &to(Format::Png)).unwrap_err();
        assert_eq!(e, crate::fault::not_opened(name, &raw));
        #[cfg(feature = "magick")]
        assert_eq!(raw == crate::decode::MAGICK_MISSING, name == "d.miff", "{name}: {raw}");
        for (lang, cannot) in [("en", "Cannot open"), ("it", "Impossibile aprire")] {
            assert!(told(std::slice::from_ref(&e), lang).copy.contains(&format!("{cannot} {name}")), "{lang} {name}");
        }
    }
}
