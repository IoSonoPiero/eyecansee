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
/// of its picture opens in part, as in the viewer, is converted as it is, and is named (VISROV).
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
    assert_eq!(*p.left_out_meta.lock().unwrap(), [(END_MISSING, "d.jpg".to_string())]);
    let s = told(&p.failed.lock().unwrap(), "it");
    let lines: Vec<_> = s.copy.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(lines, ["a.jpg", "b.png", "c.tif"].map(|name| format!("- {name}: il file è rovinato o non si legge")));
}

/// JXLTRONCO, METMUTI: a JPEG XL without its end is converted with the part there is, and named in the
/// summary; so is a picture whose metadata cannot be read, where the new file goes without. Alone or in
/// one PDF; the whole ones are not named.
#[test]
fn saved_not_whole_and_named() {
    use crate::decode::cut::tests::{GRADIENT, opens_cut};
    let dir = std::env::temp_dir().join(format!("eyecansee-batch-not-whole-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A PNG with an EXIF that is not one.
    let mut png = std::io::Cursor::new(Vec::new());
    let mut e = image::codecs::png::PngEncoder::new(&mut png);
    image::ImageEncoder::set_exif_metadata(&mut e, b"made up, no EXIF at all".to_vec()).unwrap();
    image::DynamicImage::new_rgb8(8, 6).write_with_encoder(e).unwrap();
    for (name, bytes) in [("a.jxl", &GRADIENT[..opens_cut()]), ("b.jxl", &GRADIENT[..]), ("c.png", png.get_ref())] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let no_place = Options { meta: Keep::NoPlace, ..Options::default() };
    for one_pdf in [None, Some("all.pdf".to_string())] {
        let format = if one_pdf.is_some() { Format::Pdf } else { Format::Png };
        let job = Job { format: Some(format), options: no_place, one_pdf: one_pdf.clone(), ..Default::default() };
        let p = Arc::new(Progress::default());
        let dest = Dest { op: op.clone(), dir: "new/".into(), create: true, home: false };
        let paths = ["a.jxl", "b.jxl", "c.png"].map(String::from).to_vec();
        tokio::runtime::Runtime::new().unwrap().block_on(run(&op, paths, dest, job, p.clone()));
        assert!(p.failed.lock().unwrap().is_empty(), "{one_pdf:?}: {:?}", p.failed.lock().unwrap());
        let left = p.left_out_meta.lock().unwrap().clone();
        assert_eq!(left, [(END_MISSING, "a.jxl".to_string()), (META_UNREAD, "c.png".to_string())], "{one_pdf:?}");
        let s = summary(&I18n::new("it"), "batch-title", &crate::batch_summary::Outcome { left_out_meta: &left, ..outcome(&[], 3, 3, 3) }, String::new());
        let said: Vec<_> = s.groups.iter().map(|g| (g.heading.as_str(), g.copied.len())).collect();
        assert_eq!(said, [("1 file salvato con una parte dell'immagine: all'originale manca la fine", 1), ("1 file salvato senza una parte dei metadati, che non si legge", 1)]);
        assert!(s.warning && !s.text.contains("JPEG"), "{}", s.text);
    }
    std::fs::remove_dir_all(&dir).unwrap();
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
