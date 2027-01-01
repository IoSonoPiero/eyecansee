//! EyeCanSee's side of the OCR engine: what it is given and what is made of its answers. On Linux
//! with a pretend engine (`fake`), a shell script of each test in the engine's place. The real
//! engine: `live_tests`. Every text here is made up.

use super::*;
use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};

fn grey(w: u32, h: u32) -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_fn(w, h, |x, y| Luma([(x * 7 + y * 13) as u8])))
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// What goes on the engine's standard input for `image`.
fn sent(image: &DynamicImage) -> Vec<u8> {
    let given = pixels(Page { image, dpi: 300 }, &never()).unwrap();
    let Input::Pixels(header, pixels) = pnm(&given) else { unreachable!() };
    [header.as_bytes(), pixels].concat()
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

/// A JPEG goes into the PDF as it is only when a PDF shows it as it is seen: not one turned by its
/// EXIF (also by half a turn, which leaves the size), of another size, CMYK, or not a JPEG.
#[test]
fn which_jpeg_goes_as_it_is() {
    for image in [grey(40, 24), DynamicImage::ImageRgb8(grey(40, 24).to_rgb8())] {
        assert!(goes_as_it_is(&jpeg(&image, None), &image));
        assert!(goes_as_it_is(&jpeg(&image, Some(1)), &image));
        for turned in [2, 3, 6, 8] {
            assert!(!goes_as_it_is(&jpeg(&image, Some(turned)), &image), "turned {turned}");
        }
        assert!(!goes_as_it_is(&jpeg(&image, None), &grey(24, 40)));
    }
    let image = DynamicImage::ImageRgb8(grey(40, 24).to_rgb8());
    let mut four = jpeg(&image, None);
    let (_, at, _) = crate::jpeg_segments::segments(&four).into_iter().find(|s| s.0 == 0xC0).unwrap();
    four[at + 9] = 4;
    assert!(!goes_as_it_is(&four, &image), "four colours");
    assert!(!goes_as_it_is(b"/home/somebody/list.txt\n", &image));
    assert!(!goes_as_it_is(&[], &image));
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

/// What a copy of the app closed by force left goes at the next start.
#[test]
fn the_pictures_have_their_names() {
    let picture = Picture::new("png", b"made up").unwrap();
    let path = picture.path.clone();
    assert!(path.file_name().unwrap().to_string_lossy().starts_with(&temp_prefix()));
    assert_eq!(std::fs::read(&path).unwrap(), b"made up");
    drop(picture);
    assert!(!path.exists());
}

/// Without the engine, which the tests never have: said as such.
#[test]
fn no_engine() {
    if crate::audit_family_1::own_folder("ocr_engine::tests::no_engine") {
        return;
    }
    assert!(!available());
    let image = grey(8, 8);
    assert_eq!(turn(Page { image: &image, dpi: 300 }, &never()), Err((MISSING, String::new())));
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

    impl Fake {
        pub(crate) fn new(name: &str, script: &str) -> Fake {
            use std::os::unix::fs::PermissionsExt;
            let dir = Scratch::new(&format!("eyecansee-ocr-engine-{name}"));
            let program = dir.join("tesseract");
            std::fs::write(&program, format!("#!/bin/sh\n[ \"$1\" = ready ] && exit\nD='{}'\n{script}", dir.display())).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::create_dir(dir.join("script")).unwrap();
            for language in ["ita", "script/Latin"] {
                std::fs::write(dir.join(format!("{language}.traineddata")), b"not a real one").unwrap();
            }
            // A program just written can be "busy" (ETXTBSY) for a moment while another test's
            // thread starts a program: wait until it runs.
            let busy = Wait::new();
            while let Err(e) = Command::new(&program).arg("ready").status() {
                assert_eq!(e.raw_os_error(), Some(libc::ETXTBSY), "{e}");
                busy.check(|| format!("{} not busy any more", program.display()));
                std::thread::sleep(Duration::from_millis(10));
            }
            Fake { dir, engine: Engine { program, cap: MEMORY_CAP, wait } }
        }

        fn text_in(&self, names: &[&str], image: &DynamicImage, cancel: &AtomicBool) -> Result<String, Error> {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            self.engine.text(Page { image, dpi: 300 }, Languages { folder: &self.dir, names: &names }, cancel)
        }

        fn text(&self) -> Result<String, Error> {
            self.text_in(&["ita"], &grey(8, 8), &never())
        }

        fn searchable(&self, image: &DynamicImage, jpeg: Option<&[u8]>) -> Result<Vec<u8>, Error> {
            self.engine.searchable(Page { image, dpi: 150 }, jpeg, Languages { folder: &self.dir, names: &["ita".into()] }, &never())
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

    /// The engine reads the pixels on its standard input, in the languages asked, the folder of
    /// those given; its text comes back without its last line end, and with one space for a wide gap.
    #[test]
    fn a_text_comes_back() {
        let f = Fake::new("text", "echo \"$@\" > \"$D/args\"\ncat > \"$D/in\"\nprintf 'Una riga   finta\\n\\nè finta\\n'\n");
        let image = grey(8, 8);
        assert_eq!(f.text_in(&["ita", "script/Latin"], &image, &never()), Ok("Una riga finta\n\nè finta".into()));
        assert_eq!(f.said("args"), format!("- - --tessdata-dir {} --dpi 300 -l ita+script/Latin -c preserve_interword_spaces=1\n", f.dir.display()));
        assert_eq!(std::fs::read(f.dir.join("in")).unwrap(), sent(&image));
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
        for (name, script) in [("new", "echo 'exception: std::bad_alloc' >&2\nexit 1\n"), ("malloc", "echo 'Error in pixCreateNoInit: pixdata_malloc fail for data' >&2\n")] {
            assert_eq!(Fake::new(name, script).text(), Err((TOO_LARGE, String::new())), "{name}");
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
        assert!(f.said("args").ends_with("-c tessedit_create_pdf=1 -c textonly_pdf=1\n"), "{}", f.said("args"));
        let f = Fake::new("layer-cut", "cat > /dev/null\nprintf '%%PDF-1.5\\nmade up'\n");
        assert_eq!(layer(&f).unwrap_err().0, FAILED);
    }

    /// The picture goes to the engine in a file of ours, gone afterwards: the JPEG as it is, or the
    /// pixels in a PNG, when there is none or it is turned.
    #[test]
    fn a_searchable_pdf() {
        let f = Fake::new("searchable", "echo \"$1\" > \"$D/path\"\ncp \"$1\" \"$D/picture\"\nprintf '%%PDF-1.5\\n%%%%EOF\\n'\n");
        let image = grey(40, 24);
        let given = |with: Option<&[u8]>| {
            f.searchable(&image, with).unwrap();
            assert!(!Path::new(f.said("path").trim()).exists(), "left: {}", f.said("path"));
            std::fs::read(f.dir.join("picture")).unwrap()
        };
        let as_it_is = jpeg(&image, None);
        assert_eq!(given(Some(&as_it_is)), as_it_is);
        for with in [None, Some(&jpeg(&image, Some(3))[..])] {
            let png = given(with);
            assert_eq!(image::guess_format(&png).unwrap(), image::ImageFormat::Png);
            assert_eq!(image::load_from_memory(&png).unwrap(), image);
        }
    }

    /// Turned, sure enough or not, and too little text to say; the file that tells it is next to
    /// the program.
    #[test]
    fn how_a_page_is_turned() {
        let says = |name: &str, sure: &str| Fake::new(name, &format!("echo \"$@\" > \"$D/args\"\ncat > /dev/null\nprintf 'Rotate: 90\\nOrientation confidence: {sure}\\n'\n"));
        let f = says("turned", "12.5");
        assert_eq!(f.turn(), Ok(Some(Turn { clockwise: 90, confidence: 12.5 })));
        assert_eq!(f.said("args"), format!("- - --tessdata-dir {} --dpi 300 --psm 0\n", f.dir.display()));
        assert_eq!(says("unsure", "0.8").turn(), Ok(None));
        assert_eq!(Fake::new("few", "echo 'Too few characters. Skipping this page' >&2\nexit 1\n").turn(), Ok(None));
        assert_eq!(Fake::new("nonsense", "echo 'made up'\n").turn().unwrap_err().0, FAILED);
        assert_eq!(Fake::new("no-osd", "echo \"Failed loading language 'osd'\" >&2\nexit 1\n").turn().unwrap_err().0, FAILED);
    }
}
