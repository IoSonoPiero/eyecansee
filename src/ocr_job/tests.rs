//! The work of the OCR with pretend engines: a shell script in Tesseract's place
//! (`ocr_engine::tests::fake`) and `pdf::fake` in the PDF engine's. Every text here is made up. The
//! real engines: `live_tests`.

use super::*;

/// What a settings.json without the key gives: English, the fast files, every box ticked, a new file.
/// And what is written comes back.
#[test]
fn the_choices() {
    let first: Choices = serde_json::from_str("{}").unwrap();
    assert_eq!(first, Choices::default());
    assert_eq!(first, Choices { languages: vec!["eng".into()], quality: Quality::Fast, turn: true, skip: true, save: Save::Beside, seen: false });
    let other = Choices { languages: vec!["ita".into(), "script-Latin".into()], quality: Quality::Best, turn: false, skip: false, save: Save::Replace, seen: true };
    let text = serde_json::to_string(&other).unwrap();
    assert_eq!(text, r#"{"languages":["ita","script-Latin"],"quality":"best","turn":false,"skip":false,"save":"replace","seen":true}"#);
    assert_eq!(serde_json::from_str::<Choices>(&text).unwrap(), other);
}

/// The result comes from the channel, and a panic is an error, not a job that never ends.
#[test]
fn a_thread_of_its_own() {
    let ctx = eframe::egui::Context::default();
    let here = std::thread::current().id();
    let come = start(&ctx, move || Ok::<_, Error>(std::thread::current().id() != here));
    assert_eq!(come.recv().unwrap(), Ok(true));
    let come = start(&ctx, move || if here == std::thread::current().id() { Ok::<(), Error>(()) } else { panic!("made up") });
    assert_eq!(come.recv().unwrap().unwrap_err().0, ocr_engine::FAILED);
}

/// Without the engine, or with a language that is not on this computer, there is nothing to read with.
#[test]
fn a_reader_only_with_its_languages() {
    let choices = Choices { languages: vec!["made_up_language".into()], ..Choices::default() };
    let (id, _) = Reader::of(&choices).err().unwrap();
    assert!([ocr_engine::MISSING, ocr_engine::LANGUAGE].contains(&id), "{id}");
}

#[test]
fn which_errors_are_not_said() {
    let p = Progress::default();
    assert!(p.check().is_ok());
    p.cancel();
    assert!(p.stop.raised() && cancelled(&p.check().unwrap_err()));
    assert!(cancelled(&(crate::save_stop::STOPPED, String::new())) && !cancelled(&(NO_TEXT, String::new())));
}

#[cfg(target_os = "linux")]
pub(crate) mod fake {
    use image::{DynamicImage, Rgb, RgbImage};

    use super::*;
    use crate::ocr_engine::tests::fake::Fake;
    use crate::transform::Turn;

    /// Reads a page whose first pixel has the red `$R` (`pdf::fake::colour`: 40 for each page). Files
    /// in `$D` say what happens with it: `turn.40` what `--psm 0` says of it ("90 9.5"), `dies.40` the
    /// engine is killed, `blank.40` it has no text, `holds.40` it never answers, `appends.40` it adds
    /// to the file named in it, as another program would meanwhile, `sure.40` the sure words seen when it is
    /// in doubt how it is turned, `tall.40` they are on their side. In `read`, what was read: `40 60x80`.
    pub(crate) const SCRIPT: &str = r#"
export LC_ALL=C
cat > "$D/in.$$"
R=$(tail -n +4 "$D/in.$$" | od -An -tu1 -N1 | tr -d ' ')
SIZE=$(sed -n '2{p;q}' "$D/in.$$" | tr ' ' x)
rm "$D/in.$$"
case "$*" in *--psm*)
    [ -f "$D/turn.$R" ] || { echo 'Too few characters. Skipping this page' >&2; exit 1; }
    read DEGREES SURE < "$D/turn.$R"
    printf 'Rotate: %s\nOrientation confidence: %s\n' "$DEGREES" "$SURE"
    exit;;
esac
case "$*" in *"khm -c tessedit_create_tsv"*)
    WIDE='30\t10'; [ -f "$D/tall.$R" ] && WIDE='10\t30'
    [ -f "$D/sure.$R" ] && printf "5\t1\t1\t1\t1\t1\t0\t0\t$WIDE\t95.5\t%s\n" $(cat "$D/sure.$R")
    exit 0;;
esac
echo "$R $SIZE" >> "$D/read"
[ -f "$D/holds.$R" ] && { touch "$D/held"; exec sleep 600; }
[ -f "$D/dies.$R" ] && kill -s KILL $$
[ -f "$D/appends.$R" ] && printf ' ' >> "$(cat "$D/appends.$R")"
case "$*" in *textonly_pdf*)
    [ -f "$D/blank.$R" ] && exec cat "$D/blank.pdf"
    printf '%%PDF-1.5\nred %s\n%%%%EOF\n' "$R"
    exit;;
esac
[ -f "$D/blank.$R" ] || echo "red $R of $SIZE"
"#;

    /// The pretend OCR engine, and what reads with it.
    pub(super) struct Ocr {
        fake: Fake,
        pub(super) reader: Reader,
    }

    impl Ocr {
        pub(super) fn new(name: &str) -> Ocr {
            let fake = Fake::new(&format!("job-{name}"), SCRIPT);
            std::fs::write(fake.dir.join("blank.pdf"), crate::ocr_engine::tests::layer("q 1 0 0 1 0 0 cm Q\n")).unwrap();
            // In a writing of which a page is never read larger (`ocr_engine::small`).
            let reader = Reader { engine: fake.engine.clone(), folder: fake.dir.to_path_buf(), names: vec!["khm".into()], turn: true, at_once: 2, free: || 8 << 30 };
            Ocr { fake, reader }
        }

        /// The file `name` of the script, with `text`.
        pub(super) fn says(&self, name: &str, text: &str) {
            std::fs::write(self.fake.dir.join(name), text).unwrap();
        }

        /// The pages read, in order of their red.
        pub(super) fn read(&self) -> Vec<String> {
            let mut lines: Vec<String> = std::fs::read_to_string(self.fake.dir.join("read")).unwrap_or_default().lines().map(str::to_string).collect();
            lines.sort_by_key(|l| l.split(' ').next().unwrap().parse::<u32>().unwrap());
            lines
        }

        pub(super) fn held(&self) -> bool {
            self.fake.dir.join("held").exists()
        }
    }

    /// A small picture is told to be of a low resolution, a part of a page whose file says 300 dpi half of it at
    /// the least; one as large as a scan (an A5 or a US Letter at 300 dpi) what its file says.
    #[test]
    fn the_resolution_told() {
        for (said, long, want) in [(None, 800, 70), (None, 300, 70), (None, 1600, 137), (None, 2000, 300), (None, 9000, 300), (Some(300), 800, 150), (Some(300), 1900, 163), (Some(300), 2480, 300), (Some(300), 3300, 300), (Some(600), 7016, 600), (Some(150), 800, 150)] {
            assert_eq!(reading::told(said, long), want, "{said:?} {long}");
        }
    }

    /// A picture of one colour, whose red is `red`.
    fn flat(red: u8, w: u32, h: u32) -> DynamicImage {
        RgbImage::from_pixel(w, h, Rgb([red, 100, 200])).into()
    }

    fn picture(name: &str, image: &DynamicImage, format: image::ImageFormat) -> Picture {
        let mut file = std::io::Cursor::new(Vec::new());
        image.write_to(&mut file, format).unwrap();
        Picture::made_up(file.into_inner(), name, Turn::default())
    }

    /// The text of a picture, of a part of it as it is seen, and turned upright first.
    #[test]
    fn the_text_of_a_picture() {
        let (ocr, p) = (Ocr::new("text"), Progress::default());
        let mut image = RgbImage::from_pixel(100, 50, Rgb([10, 0, 0]));
        (50..100).for_each(|x| (0..50).for_each(|y| image.put_pixel(x, y, Rgb([20, 0, 0]))));
        let mut photo = picture("made-up.png", &image.into(), image::ImageFormat::Png);
        let text = |photo: &Picture, area| photo.text(None, area, &ocr.reader, &p);
        assert_eq!(text(&photo, None).unwrap(), "red 10 of 100x50");
        assert_eq!(text(&photo, Some([0.5, 0.0, 1.0, 0.5])).unwrap(), "red 20 of 50x25");
        // As the viewer shows it, a quarter clockwise: its right half is below.
        photo.turn = Turn::default().then(crate::transform::Op::Cw);
        assert_eq!(text(&photo, Some([0.0, 0.5, 1.0, 1.0])).unwrap(), "red 20 of 50x50");
        ocr.says("turn.10", "90 12.5\n");
        assert_eq!(text(&photo, None).unwrap(), "red 20 of 100x50", "turned back by what the engine says");
        ocr.says("blank.20", "");
        assert_eq!(text(&photo, Some([0.0, 0.5, 1.0, 1.0])), Err((NO_TEXT, String::new())));
        for nothing in [[0.5, 0.5, 0.5, 0.9], [0.9, 0.0, 0.1, 1.0], [2.0, 0.0, 3.0, 1.0]] {
            assert_eq!(text(&photo, Some(nothing)), Err((NO_TEXT, String::new())), "{nothing:?}");
        }
    }

    /// The page asked for of a TIFF, and a file that is no picture.
    #[test]
    fn the_text_of_a_page_of_a_tiff() {
        let (ocr, p) = (Ocr::new("text-tiff"), Progress::default());
        let tiff = Picture::made_up(tiff(&[10, 20, 30]), "made-up.tif", Turn::default());
        assert_eq!(tiff.text(Some(1), None, &ocr.reader, &p).unwrap(), "red 20 of 40x30");
        assert_eq!(tiff.text(None, None, &ocr.reader, &p).unwrap(), "red 10 of 40x30");
        let (id, detail) = Picture::made_up(b"made up".to_vec(), "made-up.png", Turn::default()).text(None, None, &ocr.reader, &p).unwrap_err();
        assert!(id == crate::fault::NOT_OPENED && detail.starts_with("made-up.png\u{1}"), "{id} {detail}");
    }

    /// Too little free memory: said before anything is decoded or read.
    #[test]
    fn no_memory_for_a_picture() {
        let mut ocr = Ocr::new("text-memory");
        ocr.reader.free = || 1000;
        let photo = picture("made-up.png", &flat(10, 40, 30), image::ImageFormat::Png);
        assert_eq!(photo.text(None, None, &ocr.reader, &Progress::default()).unwrap_err().0, NO_MEMORY);
        assert!(ocr.read().is_empty());
    }

    /// In doubt how it is turned, a picture is upside down if so it has more than twice the letters, and
    /// enough, and on its side if most of them are in words taller than wide; as it is when not asked to turn
    /// it. Each corner has its red, which tells how it was turned: 10 30 above, 40 20 below.
    #[test]
    fn a_picture_in_doubt() {
        let (long, as_it_is, down, right, left) = ("twentyletterstogether", "red 10 of 40x30", "red 20 of 40x30", "red 30 of 30x40", "red 40 of 30x40");
        for (name, up, flipped, tall, asked, read) in [
            ("doubt-down", "", long, "", true, down),
            ("doubt-few", "", "nineteenletterstoge", "tall.20", true, as_it_is),
            ("doubt-same", long, long, "", true, as_it_is),
            ("doubt-right", long, "", "tall.10", true, right),
            ("doubt-left", "", long, "tall.20", true, left),
            ("doubt-nothing", "few", "few", "tall.10", true, as_it_is),
            ("doubt-not-asked", "", long, "", false, as_it_is),
        ] {
            let mut ocr = Ocr::new(name);
            ocr.reader.turn = asked;
            [("sure.10", up), ("sure.20", flipped), (tall, "")].iter().filter(|(n, _)| !n.is_empty()).for_each(|(n, text)| ocr.says(n, text));
            let mut image = RgbImage::from_pixel(40, 30, Rgb([10, 0, 0]));
            [(39, 29, 20), (39, 0, 30), (0, 29, 40)].iter().for_each(|(x, y, red)| image.put_pixel(*x, *y, Rgb([*red, 0, 0])));
            let photo = picture("made-up.png", &image.into(), image::ImageFormat::Png);
            assert_eq!(photo.text(None, None, &ocr.reader, &Progress::default()).as_deref(), Ok(read), "{name}");
        }
    }

    /// The memory counts the pixels the engine is given: a small picture is larger for it, a large one is
    /// not.
    #[test]
    fn the_memory_of_a_small_picture() {
        let ocr = Ocr::new("small-memory");
        assert_eq!(ocr.reader.need(1000, 2000), reading::need(4_500_000));
        assert_eq!(ocr.reader.need(2480, 3508), reading::need(2480 * 3508));
    }

    /// A TIFF of pages of 40 × 30, each of its red.
    fn tiff(reds: &[u8]) -> Vec<u8> {
        let pages: Vec<Vec<u8>> = reds
            .iter()
            .map(|red| {
                let mut file = std::io::Cursor::new(Vec::new());
                flat(*red, 40, 30).write_to(&mut file, image::ImageFormat::Tiff).unwrap();
                file.into_inner()
            })
            .collect();
        let pieces: Vec<_> = pages.iter().map(|file| crate::tiff_file::rewrite::Piece { file, page: 0, turn: Turn::default() }).collect();
        crate::tiff_file::rewrite::write(&pieces).unwrap()
    }

    #[cfg(feature = "pdf")]
    mod pdf;
}

#[cfg(all(feature = "pdf", any(target_os = "linux", windows)))]
mod live_tests;
