//! EyeCanSee's side of the OCR engine: what it is given and what is made of its answers. On Linux
//! with a pretend engine (`fake`), a shell script of each test in the engine's place; on Windows with
//! another (`win_tests`). The real engine: `live_tests`. Every text here is made up.

use super::*;
use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};

fn grey(w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_fn(w, h, |x, y| Luma([(x * 7 + y * 13) as u8])))
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// What goes on the engine's standard input for `image`, elsewhere than on Windows.
fn sent(image: &DynamicImage) -> Vec<u8> {
    sent_as(image, false)
}

fn sent_as(image: &DynamicImage, bmp: bool) -> Vec<u8> {
    let mut sent = Vec::new();
    give(&mut sent, &pixels(Page { image, dpi: 300 }, &never()).unwrap(), bmp).unwrap();
    sent
}

/// On Windows, a BMP: the same pixels, as another reader of BMPs finds them, in rows of any length; of
/// greys as Leptonica takes them, 8 bits without a list of colours and not a byte more.
#[test]
fn the_pixels_given_on_windows() {
    for w in 1..=5 {
        let colour = DynamicImage::ImageRgb8(RgbImage::from_fn(w, 3, |x, y| Rgb([(x * 40) as u8, (y * 90) as u8, 7])));
        let read = image::load_from_memory_with_format(&sent_as(&colour, true), image::ImageFormat::Bmp).unwrap();
        assert_eq!(read, colour, "{w}");
    }
    let sent = sent_as(&DynamicImage::ImageLuma8(GrayImage::from_vec(3, 2, vec![1, 2, 3, 4, 5, 6]).unwrap()), true);
    let number = |at: usize| u32::from_le_bytes(sent[at..at + 4].try_into().unwrap());
    assert_eq!((&sent[..2], number(2), number(10), number(14)), (&b"BM"[..], 62, 54, 40));
    assert_eq!((number(18), number(22), number(26)), (3, 2, 1 | 8 << 16));
    assert!(sent[30..54].iter().all(|b| *b == 0));
    assert_eq!(sent[54..], [4, 5, 6, 0, 1, 2, 3, 0]);
}

/// Greys as greys, also those of a picture in colour that has none; the colours as they are, as a
/// text and its background may be the same grey; what is transparent white, not black.
#[test]
fn the_pixels_given() {
    let g = grey(5, 3);
    let whole = [b"P5\n5 3\n255\n", g.as_bytes()].concat();
    assert_eq!(sent(&g), whole);
    assert_eq!(sent(&DynamicImage::ImageRgb8(g.to_rgb8())), whole);
    assert_eq!(sent(&DynamicImage::ImageLuma16(g.to_luma16())), whole);
    let colour = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 1, Rgb([200, 0, 7])));
    assert_eq!(sent(&colour), b"P6\n2 1\n255\n\xC8\x00\x07\xC8\x00\x07");
    let clear = DynamicImage::ImageRgba8(RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 0])));
    assert_eq!(sent(&clear), b"P5\n1 1\n255\n\xFF");
}

/// Past the side Tesseract takes, past the pixels read, or without any: refused before anything
/// starts (the pixels of the largest are not asked for here: 250 MB).
#[test]
fn a_picture_that_cannot_be_read() {
    let refused = |w, h| fits(Page { image: &DynamicImage::new_luma8(w, h), dpi: 300 }).map_err(|e| e.0);
    assert_eq!(refused(MAX_SIDE, 1), Ok(()));
    assert_eq!(refused(MAX_SIDE + 1, 1), Err(TOO_LARGE));
    assert_eq!(refused(1, MAX_SIDE + 1), Err(TOO_LARGE));
    assert_eq!(refused(0, 5), Err(FAILED));
    assert!(u64::from(MAX_SIDE) * u64::from(MAX_SIDE) > MAX_PIXELS, "the pixels are never the limit");
}

/// A made-up page of `w` × `h`: lines of ink, a fifth of the page, on paper whose light (0 to 1) is
/// `light` at each place (0 to 1 too).
fn lit_page(w: u32, h: u32, (ink, paper): (u8, u8), light: impl Fn(f32, f32) -> f32) -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_fn(w, h, |x, y| {
        let grey = if y % 20 < 8 && x % 10 < 5 { ink } else { paper };
        Luma([(f32::from(grey) * light(x as f32 / w as f32, y as f32 / h as f32)) as u8])
    }))
}

/// An even page is read larger by the writing of all its languages.
#[test]
fn small_by_language() {
    let of = |names: &[&str]| small(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
    for name in ["ita", "ita_old", "grc", "rus", "heb", "jpn", "chi_tra", "hin", "script/Latin", "script/HanS"] {
        assert_eq!(of(&[name]), SMALL_EVEN, "{name}");
    }
    for name in ["ara", "urd", "kor", "tha", "ben", "script/Arabic", "script/Hangul"] {
        assert_eq!(of(&["ita", name]), SMALL_EVEN_FEW, "{name}");
    }
    for name in ["amh", "khm", "jpn_vert", "script/HanS_vert", "deu_latf", "script/Ethiopic"] {
        assert_eq!(of(&["ita", name, "ara"]), 0, "{name}");
    }
}

/// In shadow: a half, a corner, a side that fades, also in colour, in a small picture and in one line of
/// text. Not: an even page, white, grey or dark with a light text, one a little darker at the bottom, a
/// small stain, a few letters alone, the least picture.
#[test]
fn a_page_in_shadow() {
    let (dark_text, light_text) = ((20, 250), (250, 40));
    let even = |_: f32, _: f32| 1.0;
    let half = |_: f32, y: f32| if y > 0.5 { 0.4 } else { 1.0 };
    let corner = |x: f32, y: f32| if x > 0.7 && y > 0.7 { 0.5 } else { 1.0 };
    for (what, page) in [
        ("half", lit_page(700, 1000, dark_text, half)),
        ("a large half", lit_page(2480, 3508, dark_text, half)),
        ("half, light text", lit_page(700, 1000, (250, 120), half)),
        ("a corner", lit_page(1400, 2000, dark_text, corner)),
        ("fading", lit_page(1400, 2000, dark_text, |x, _| 1.0 - 0.5 * x)),
        ("one line", lit_page(900, 20, dark_text, |x, _| if x > 0.6 { 0.4 } else { 1.0 })),
    ] {
        assert!(in_shadow(&page), "{what}");
        assert!(in_shadow(&DynamicImage::ImageRgb8(page.to_rgb8())), "{what}, in colour");
    }
    for (what, page) in [
        ("white", lit_page(1400, 2000, dark_text, even)),
        ("grey", lit_page(1400, 2000, (20, 120), even)),
        ("light text", lit_page(1400, 2000, light_text, even)),
        ("a little darker", lit_page(1400, 2000, dark_text, |_, y| 1.0 - 0.15 * y)),
        ("a stain", lit_page(1400, 2000, dark_text, |x, y| if x < 0.1 && y < 0.1 { 0.2 } else { 1.0 })),
        ("a black edge", lit_page(1400, 2000, (0, 255), |x, y| if x < 0.12 || y > 0.9 { 0.0 } else { 1.0 })),
        ("a black picture", lit_page(1400, 2000, (0, 255), |x, y| if x > 0.5 && y > 0.5 { 0.0 } else { 1.0 })),
        ("a word", lit_page(90, 30, dark_text, even)),
        ("a pixel", grey(1, 1)),
        ("a thread", grey(3000, 1)),
    ] {
        assert!(!in_shadow(&page), "{what}");
    }
}

/// The time of a page grows with it, and has an end.
#[test]
fn time_by_the_pixels() {
    let a4 = wait(2480 * 3508).as_secs();
    assert!((300..360).contains(&a4), "{a4}");
    assert_eq!(wait(1).as_secs(), 60);
    assert_eq!(wait(MAX_PIXELS).as_secs(), 1800);
}

/// The layer of a page as Tesseract 5.5.6 writes it, its `content` compressed, after a stream that is
/// not its content.
pub(crate) fn layer(content: &str) -> Vec<u8> {
    let packed = |text: &[u8]| {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(text).unwrap();
        z.finish().unwrap()
    };
    let stream = |text: &[u8]| [&b"<< /Filter /FlateDecode >>\nstream\n"[..], &packed(text), b"endstream\n"].concat();
    [&b"%PDF-1.5\n"[..], &stream(b"begincmap <0000> <FFFF> endcmap"), &stream(content.as_bytes()), b"%%EOF\n"].concat()
}

/// A page with words, one without, one with nothing but spaces; what is not read is not "without".
#[test]
fn a_layer_with_words() {
    let words = "q 595.2 0 0 841.92 0 0 cm Q\nBT\n3 Tr 1 0 0 1 60 771 Tm /f-0-0 10 Tf 110.4 Tz [ <00740065006E0020> ] TJ ET\n";
    assert!(has_words(&layer(words)));
    assert!(!has_words(&layer("q 144 0 0 192 0 0 cm Q\n")));
    assert!(!has_words(&layer(&words.replace("00740065006E0020", "00200020"))));
    assert!(has_words(b"%PDF-1.5\nmade up\n%%EOF\n") && has_words(&layer("another content")));
}

/// The letters that tell which of two readings is better: not those of short words, which a page badly read is
/// full of, but in Chinese and Japanese; in a table only those of the sure words. The same in a layer.
#[test]
fn the_letters_of_a_reading() {
    assert_eq!(letters("ten è 1,5 |. 1860".split(' ')), 7);
    assert_eq!(letters("東京 都".split(' ')), 3);
    let row = |size: &str, sure: &str, word: &str| format!("5\t1\t1\t1\t1\t1\t60\t40\t{size}\t{sure}\t{word}");
    let (wide, tall) = ("90\t20", "20\t90");
    let table = ["level\tpage_num\ttext".into(), "4\t1\t1\t1\t1\t0\t60\t40\t20\t90\t-1\t".into(), row(wide, "96.1", "ten"), row(tall, "79.9", "unsure"), row(tall, "80", "1860"), row(tall, "99", "東京")];
    assert_eq!(sure_letters(table.join("\r\n").as_bytes()), (9, 4));
    assert_eq!(sure_letters(b"made up\n5\t\n"), (0, 0));
    let words = "q 595.2 0 0 841.92 0 0 cm Q\n[ <00740065006E0020> ] TJ [ <D840DC0B0020> ] TJ [ <zz> ] TJ\n";
    assert_eq!(layer_words(&layer(words)).unwrap(), ["ten ", "\u{2000B} ", "\u{FFFD}"]);
    assert_eq!(layer_words(b"made up"), None);
}

/// The JPEG of `image` by our own encoder, with the EXIF orientation `turned`.
pub(crate) fn jpeg(image: &DynamicImage, turned: Option<u16>) -> Vec<u8> {
    use image::ImageEncoder;
    let mut file = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut file);
    if let Some(o) = turned {
        // A TIFF of one entry: Orientation, SHORT, 1.
        let mut exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
        exif.extend(o.to_be_bytes());
        exif.extend([0; 6]);
        encoder.set_exif_metadata(exif).unwrap();
    }
    image.write_with_encoder(encoder).unwrap();
    file
}

/// What `--psm 0` says, as Tesseract 5.5.6 writes it.
#[test]
fn how_a_page_is_turned_read() {
    let said = "Page number: 0\nOrientation in degrees: 90\nRotate: 270\nOrientation confidence: 25.34\nScript: Latin\nScript confidence: 48.00\n";
    assert_eq!(turned(said), Some(Turn { clockwise: 270, confidence: 25.34 }));
    assert_eq!(turned(&said.replace("270", "45")), None);
    assert_eq!(turned(&said.replace("Rotate", "Turn")), None);
    assert_eq!(turned(""), None);
}

#[test]
fn a_pdf_cut_short() {
    assert!(whole_pdf(b"%PDF-1.5\nmade up\n%%EOF\n".to_vec()).is_ok());
    for cut in [&b"%PDF-1.5\nmade up\n%%EO"[..], b"made up\n%%EOF\n", b""] {
        assert_eq!(whole_pdf(cut.to_vec()).unwrap_err().0, FAILED);
    }
}

/// Without the engine, which the tests never have: said as such.
#[test]
fn no_engine() {
    if crate::audit_family_1::own_folder("ocr_engine::tests::no_engine") {
        return;
    }
    assert!(!available());
    assert_eq!(Engine::here().map(drop), Err((MISSING, String::new())));
}

/// With the pretend engine, on Linux, where it is held in with `pre_exec`.
#[cfg(target_os = "linux")]
pub(crate) mod fake {
    use super::*;
    use crate::test_folders::Scratch;
    use crate::test_wait::Wait;

    /// A folder with the pretend engine, which runs `script`, and the languages `ita` and
    /// `script/Latin` (not real ones). In the script `$D` is that folder.
    pub(crate) struct Fake {
        pub(crate) dir: Scratch,
        pub(crate) engine: Engine,
    }

    /// `program` is now the pretend engine that runs `script`, whose `$D` is `dir`.
    pub(crate) fn put(program: &Path, dir: &Path, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(program, format!("#!/bin/sh\n[ \"$1\" = ready ] && exit\nD='{}'\n{script}", dir.display())).unwrap();
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o700)).unwrap();
        // A program just written can be "busy" (ETXTBSY) for a moment while another test's
        // thread starts a program: wait until it runs.
        let busy = Wait::new();
        while let Err(e) = Command::new(program).arg("ready").status() {
            assert_eq!(e.raw_os_error(), Some(libc::ETXTBSY), "{e}");
            busy.check(|| format!("{} not busy any more", program.display()));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    impl Fake {
        pub(crate) fn new(name: &str, script: &str) -> Fake {
            let dir = Scratch::new(&format!("eyecansee-ocr-engine-{name}"));
            let program = dir.join("tesseract");
            put(&program, &dir, script);
            std::fs::create_dir(dir.join("script")).unwrap();
            // The last in a writing of which a page is never read larger (`small`).
            for language in ["ita", "script/Latin", "khm"] {
                std::fs::write(dir.join(format!("{language}.traineddata")), b"not a real one").unwrap();
            }
            Fake { dir, engine: Engine { program, cap: MEMORY_CAP, wait, bmp: false } }
        }

        fn text_in(&self, names: &[&str], image: &DynamicImage, cancel: &AtomicBool) -> Result<String, Error> {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            self.engine.text(Page { image, dpi: 300 }, Languages { folder: &self.dir, names: &names }, cancel)
        }

        fn text(&self) -> Result<String, Error> {
            self.text_in(&["ita"], &grey(8, 8), &never())
        }

        fn turn(&self) -> Result<Option<Turn>, Error> {
            self.engine.turn(Page { image: &grey(8, 8), dpi: 300 }, &never())
        }

        fn said(&self, file: &str) -> String {
            std::fs::read_to_string(self.dir.join(file)).unwrap()
        }

        /// The engine whose number is in `pid` is gone, not even a zombie left.
        fn gone(&self) -> bool {
            !Path::new(&format!("/proc/{}", self.said("pid").trim())).exists()
        }
    }

    /// The engine reads the pixels on its standard input, in the languages asked, started in their
    /// folder; its text comes back without its last line end, and with one space for a wide gap.
    #[test]
    fn a_text_comes_back() {
        let f = Fake::new("text", "echo \"$@\" > \"$D/args\"\n[ -s khm.traineddata ] && cat > \"$D/in\"\nprintf 'Una riga   finta\\n\\nè finta\\n'\n");
        let image = grey(8, 8);
        assert_eq!(f.text_in(&["khm", "script/Latin"], &image, &never()), Ok("Una riga finta\n\nè finta".into()));
        assert_eq!(f.said("args"), "- - --tessdata-dir . --dpi 300 -l khm+script/Latin -c preserve_interword_spaces=1 -c tessedit_create_txt=1 -c tessedit_create_tsv=1\n");
        assert_eq!(std::fs::read(f.dir.join("in")).unwrap(), sent(&image));
    }

    /// Of pages with a half in shadow: a small picture goes in one and a half times as
    /// large with its resolution, so that its page is as large as it was; a large one goes as it is; both with
    /// a threshold in a window a 35th of their longest side. An even page goes without, and larger only when
    /// smaller yet (`small`). How it is turned is
    /// asked as before.
    #[test]
    fn photos_in_shadow() {
        let f = Fake::new("shadow", "echo \"$@\" > \"$D/args\"\nsed -n '2{p;q}' > \"$D/size\"\ncat > /dev/null\nprintf '%%PDF-1.5\\nmade up\\n%%%%EOF\\n'\n");
        let shown = |f: &Fake, image: &DynamicImage, dpi| {
            f.engine.text_layer(Page { image, dpi }, Languages { folder: &f.dir, names: &["ita".into()] }, &never()).unwrap();
            let args = f.said("args").split_once("--dpi ").unwrap().1.trim().to_string();
            (args, f.said("size").trim().to_string())
        };
        let args = |f: &Fake, (w, h), dpi| shown(f, &lit_page(w, h, (20, 250), |_, y| if y > 0.5 { 0.4 } else { 1.0 }), dpi);
        let even = |w, h| shown(&f, &lit_page(w, h, (20, 250), |_, _| 1.0), 300);
        let plain = |dpi: u32| format!("{dpi} -l ita -c tessedit_create_pdf=1 -c textonly_pdf=1 -c tessedit_create_tsv=1");
        assert_eq!(even(700, 1000), (plain(450), "1050 1500".into()));
        assert_eq!(even(700, 1700), (plain(300), "700 1700".into()));
        let expected = |dpi: &str, window: &str| format!("{dpi} -l ita -c tessedit_create_pdf=1 -c textonly_pdf=1 -c thresholding_method=2 -c thresholding_kfactor=0.2 -c thresholding_window_size={window}");
        // 1500 pixels / 35 / 450 dpi; 262 / 175 of 700 pixels; 2500 pixels / 35 / 300 dpi.
        assert_eq!(args(&f, (700, 1000), 300), (expected("450", "0.0952"), "1050 1500".into()));
        assert_eq!(args(&f, (700, 350), 175), (expected("262", "0.1143"), "1048 524".into()));
        assert_eq!(args(&f, (10, 2500), 300), (expected("300", "0.2381"), "10 2500".into()));
        let _ = f.turn();
        assert!(f.said("args").ends_with("--dpi 300 --psm 0\n") && f.said("size") == "8 8\n", "{}", f.said("args"));
    }

    /// A page in shadow is read both ways, and the reading with more letters kept, in a text as in a layer.
    #[test]
    fn the_better_of_two_readings() {
        for (name, plain, treated, kept) in [("better", "two words", "two whole words", "two whole words"), ("worse", "two words", "| . two", "two words")] {
            let f = Fake::new(name, "cat > /dev/null\ncase \"$*\" in\n*textonly*threshold*) cat \"$D/treated.pdf\";;\n*textonly*) cat \"$D/plain.pdf\";;\n*threshold*) cat \"$D/treated\";;\n*) cat \"$D/plain\";;\nesac\n");
            let pdf = |text: &str| {
                let word = |w: &str| format!("[ <{}0020> ] TJ ", w.encode_utf16().map(|c| format!("{c:04X}")).collect::<String>());
                layer(&format!("q 1 0 0 1 0 0 cm Q\n{}", text.split(' ').map(word).collect::<String>()))
            };
            for (file, text) in [("plain", plain), ("treated", treated)] {
                std::fs::write(f.dir.join(file), text).unwrap();
                std::fs::write(f.dir.join(format!("{file}.pdf")), pdf(text)).unwrap();
            }
            let image = lit_page(700, 1000, (20, 250), |_, y| if y > 0.5 { 0.4 } else { 1.0 });
            assert_eq!(f.text_in(&["ita"], &image, &never()), Ok(kept.into()), "{name}");
            let read = f.engine.text_layer(Page { image: &image, dpi: 300 }, Languages { folder: &f.dir, names: &["ita".into()] }, &never());
            assert!(read == Ok(pdf(kept)), "{name}: the layer");
        }
    }

    /// The lines of a text as the engine ends them on Windows.
    #[test]
    fn the_line_ends_of_windows() {
        assert_eq!(Fake::new("windows", "cat > /dev/null\nprintf 'Una riga\\r\\n\\r\\nfinta\\r\\n'\n").text(), Ok("Una riga\n\nfinta".into()));
    }

    /// A page without text is nothing at all, not an error; half a letter is.
    #[test]
    fn no_text_and_half_a_letter() {
        assert_eq!(Fake::new("blank", "cat > /dev/null\n").text(), Ok(String::new()));
        assert_eq!(Fake::new("cut", "cat > /dev/null\nprintf 'Una riga \\303'\n").text().unwrap_err().0, FAILED);
    }

    /// A language that is not there, or is empty, is said before the engine starts, and so is a name
    /// the engine or the disk would take for something else.
    #[test]
    fn a_language_not_there() {
        let f = Fake::new("languages", "touch \"$D/started\"\n");
        std::fs::write(f.dir.join("eng.traineddata"), b"").unwrap();
        std::fs::create_dir(f.dir.join("deu.traineddata")).unwrap();
        for name in ["fra", "eng", "deu", "", "~ita", "ita+ita", "script/", "/ita", "../ita", "script/../ita", "-l"] {
            assert_eq!(f.text_in(&["ita", name], &grey(8, 8), &never()), Err((LANGUAGE, name.to_string())), "{name:?}");
        }
        assert_eq!(f.text_in(&[], &grey(8, 8), &never()), Err((LANGUAGE, String::new())));
        assert!(!f.dir.join("started").exists());
    }

    /// The engine ends with 0 also when it goes on without one of the languages (a file damaged, or
    /// one that another loads by itself): an error all the same, with its name.
    #[test]
    fn ended_with_0_without_a_language() {
        let f = Fake::new("without", "cat > /dev/null\necho \"Failed loading language 'jpn_vert'\" >&2\nprintf 'Una riga finta\\n'\n");
        assert_eq!(f.text(), Err((LANGUAGE, "jpn_vert".into())));
    }

    #[test]
    fn ended_wrong() {
        let (id, detail) = Fake::new("wrong", "echo 'Error during processing.' >&2\nexit 1\n").text().unwrap_err();
        assert_eq!(id, FAILED);
        assert!(detail.contains("Error during processing."), "{detail}");
        assert_eq!(Fake::new("signal", "kill -s SEGV $$\n").text().unwrap_err().0, FAILED);
        let mut f = Fake::new("absent", "");
        f.engine.program = f.dir.join("nobody");
        assert_eq!(f.text().unwrap_err().0, FAILED);
    }

    /// Out of memory, in Tesseract's words and in Leptonica's, whatever it ends with.
    #[test]
    fn out_of_memory() {
        let new = |words: &str| format!("echo 'exception: {words}' >&2\nexit 1\n");
        for (name, script) in [("new", new("std::bad_alloc")), ("new-msvc", new("bad allocation")), ("malloc", "echo 'Error in pixCreateNoInit: pixdata_malloc fail for data' >&2\n".into())] {
            assert_eq!(Fake::new(name, &script).text(), Err((TOO_LARGE, String::new())), "{name}");
        }
    }

    /// An answer without an end stops at its limit, and the engine with it.
    #[test]
    fn an_answer_without_end() {
        let f = Fake::new("endless", "echo $$ > \"$D/pid\"\nexec cat /dev/zero\n");
        assert_eq!(f.text().unwrap_err().0, FAILED);
        assert!(f.gone());
    }

    /// Much said on both outputs before the picture is read, more than the pipes hold: nobody waits
    /// for the other.
    #[test]
    fn both_outputs_and_the_input_at_once() {
        let f = Fake::new("pipes", "head -c 3000000 /dev/zero | tr '\\0' w >&2\nhead -c 3000000 /dev/zero | tr '\\0' a\ncat | wc -c > \"$D/read\"\n");
        let image = grey(1000, 3000);
        assert_eq!(f.text_in(&["ita"], &image, &never()).unwrap().len(), 3_000_000);
        assert_eq!(f.said("read").trim(), sent(&image).len().to_string());
    }

    /// An engine that does not answer is stopped when asked, and none is left.
    #[test]
    fn cancelled() {
        let f = Fake::new("cancel", "echo $$ > \"$D/pid\"\nexec sleep 600\n");
        let (cancel, pid, wait) = (never(), f.dir.join("pid"), Wait::new());
        std::thread::scope(|s| {
            s.spawn(|| {
                wait.until("the pretend engine at work", || std::fs::read_to_string(&pid).is_ok_and(|p| p.ends_with('\n')));
                cancel.store(true, Ordering::Relaxed);
            });
            // More than a pipe holds, which nobody reads.
            assert_eq!(f.text_in(&["ita"], &grey(1000, 1000), &cancel), Err((CANCELLED, String::new())));
        });
        assert!(f.gone());
        assert!(!wait.over());
        let f = Fake::new("cancelled", "touch \"$D/started\"\n");
        assert_eq!(f.text_in(&["ita"], &grey(8, 8), &AtomicBool::new(true)), Err((CANCELLED, String::new())));
        assert!(!f.dir.join("started").exists(), "started though cancelled before");
    }

    /// One that never ends is stopped after its time, also when its answer has ended.
    #[test]
    fn stopped_after_its_time() {
        for (name, script) in [("slow", "exec sleep 600\n"), ("stays", "exec >&- 2>&-\nexec sleep 600\n")] {
            let mut f = Fake::new(name, script);
            f.engine.wait = |_| Duration::from_millis(1);
            assert_eq!(f.text(), Err((TIMEOUT, String::new())), "{name}");
        }
    }

    /// The system's Tesseract has its languages elsewhere, and a variable says where: not for ours.
    /// In a process of its own, started with it.
    #[test]
    fn not_the_systems_languages() {
        const CHILD: &str = "EYECANSEE_OCR_ENGINE_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let name = format!("{}::not_the_systems_languages", module_path!().split_once("::").unwrap().1);
            let run = Command::new(std::env::current_exe().unwrap()).args([&name, "--exact"]).env(CHILD, "1").env("TESSDATA_PREFIX", "/nowhere").output().unwrap();
            let out = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && out.contains("1 passed"), "{out}");
            return;
        }
        assert!(std::env::var_os("TESSDATA_PREFIX").is_some());
        let f = Fake::new("environment", "echo \"[$TESSDATA_PREFIX]\" > \"$D/seen\"\n");
        f.text().unwrap();
        assert_eq!(f.said("seen"), "[]\n");
    }

    /// The layer alone is asked for, and only a whole PDF is taken.
    #[test]
    fn a_layer_of_text() {
        let layer = |f: &Fake| f.engine.text_layer(Page { image: &grey(8, 8), dpi: 300 }, Languages { folder: &f.dir, names: &["ita".into()] }, &never());
        let f = Fake::new("layer", "echo \"$@\" > \"$D/args\"\ncat > /dev/null\nprintf '%%PDF-1.5\\nmade up\\n%%%%EOF\\n'\n");
        assert_eq!(layer(&f).unwrap(), b"%PDF-1.5\nmade up\n%%EOF\n");
        assert!(f.said("args").ends_with("-c tessedit_create_pdf=1 -c textonly_pdf=1 -c tessedit_create_tsv=1\n"), "{}", f.said("args"));
        let f = Fake::new("layer-cut", "cat > /dev/null\nprintf '%%PDF-1.5\\nmade up'\n");
        assert_eq!(layer(&f).unwrap_err().0, FAILED);
    }

    /// Turned, sure enough or not, and too little text to say; the file that tells it is next to
    /// the program.
    #[test]
    fn how_a_page_is_turned() {
        let says = |name: &str, rotate: u16, sure: &str| Fake::new(name, &format!("echo \"$@\" > \"$D/args\"\ncat > /dev/null\nprintf 'Rotate: {rotate}\\nOrientation confidence: {sure}\\n'\n"));
        let f = says("turned", 90, "12.5");
        assert_eq!(f.turn(), Ok(Some(Turn { clockwise: 90, confidence: 12.5 })));
        assert_eq!(f.said("args"), "- - --tessdata-dir . --dpi 300 --psm 0\n");
        for (name, rotate, sure, put_right) in
            [("unsure", 90, "4.9", false), ("side", 270, "5.0", true), ("down-unsure", 180, "11.9", false), ("down", 180, "12.0", true)]
        {
            assert_eq!(says(name, rotate, sure).turn().unwrap().is_some(), put_right, "{name}");
        }
        assert_eq!(Fake::new("few", "echo 'Too few characters. Skipping this page' >&2\nexit 1\n").turn(), Ok(None));
        assert_eq!(Fake::new("nonsense", "echo 'made up'\n").turn().unwrap_err().0, FAILED);
        assert_eq!(Fake::new("no-osd", "echo \"Failed loading language 'osd'\" >&2\nexit 1\n").turn().unwrap_err().0, FAILED);
    }
}
