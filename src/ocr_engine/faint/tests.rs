//! The lines added to what is read of a page: where they go, which ones are taken, and the second picture.
//! Every text here is made up.

use super::*;

/// A line of made-up words in the box left, top, right, bottom.
fn line(at: [i64; 4], sure: f32, text: &str) -> Line {
    Line { at, sure, words: text.split(' ').map(str::to_string).collect() }
}

/// An answer of the engine for `lines`: its table, and `said` around its rows, as Tesseract 5.5.6 writes them.
#[cfg(target_os = "linux")]
fn answer(lines: &[Line], (before, after): (&[u8], &[u8])) -> Vec<u8> {
    let mut rows = "1\t1\t0\t0\t0\t0\t0\t0\t400\t200\t-1\t\n".to_string();
    for (n, Line { at: [left, top, right, bottom], sure, words }) in lines.iter().enumerate() {
        let wide = (right - left) / words.len() as i64;
        rows += &format!("4\t1\t1\t1\t{n}\t0\t{left}\t{top}\t{}\t{}\t-1\t\n", right - left, bottom - top);
        for (w, word) in (0..).zip(words) {
            rows += &format!("5\t1\t1\t1\t{n}\t{}\t{}\t{top}\t{wide}\t{}\t{sure}\t{word}\n", w + 1, left + w * wide, bottom - top);
        }
    }
    [b"level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n", before, rows.as_bytes(), after].concat()
}

/// A layer as the engine writes it, in the two parts that are before the rows of its table and after them.
fn layer(lines: &[Line]) -> (Vec<u8>, Vec<u8>) {
    layer_of([400, 200], lines)
}

/// The same for a page of `w` × `h` points.
fn layer_of([w, h]: [u32; 2], lines: &[Line]) -> (Vec<u8>, Vec<u8>) {
    let word = |w: &String| format!(" 1 0 Td 100 Tz [ <{}0020> ] TJ", w.encode_utf16().map(|c| format!("{c:04X}")).collect::<String>());
    let words: String = lines.iter().flat_map(|l| &l.words).map(word).collect();
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    write!(z, "q {w} 0 0 {h} 0 0 cm Q\nBT\n3 Tr 1 0 0 1 0 0 Tm /f-0-0 10 Tf{words} \nET\n").unwrap();
    let content = z.finish().unwrap();
    let head = b"%PDF-1.5\n1 0 obj\n<<\n  /Type /Catalog\n>>\nendobj\n".to_vec();
    let start = format!("10 0 obj\n<<\n  /Length {} /Filter /FlateDecode\n>>\nstream\n", content.len());
    (head, [start.as_bytes(), &content, b"endstream\nendobj\nxref\n0 1\n0000000000 65535 f \ntrailer\n<<\n  /Size 12\n  /Root 1 0 R\n  /Info 11 0 R\n>>\nstartxref\n77\n%%EOF\n"].concat())
}

/// Its place is after the nearest line above, in its own column, and after what is on its left.
#[test]
fn the_place_of_a_line() {
    let at = |left, top| line([left, top, left + 100, top + 20], 90.0, "made up");
    let rows = [at(0, 0), at(0, 50), at(0, 100)];
    for (here, place) in [(at(0, 25), 1), (at(0, 75), 2), (at(0, 130), 3), (at(200, 50), 2), (at(200, 105), 3), (at(-200, 52), 1)] {
        assert_eq!(here.place(&rows), place, "{here:?}");
    }
    assert_eq!(at(0, 0).place(&rows[1..]), 0);
    assert_eq!(at(0, 0).place(&[]), 0);
    // The first column, then the second: a line missing in the second.
    let columns = [at(0, 0), at(0, 25), at(0, 50), at(150, 0), at(150, 50)];
    assert_eq!(at(150, 25).place(&columns), 4);
}

/// One at the foot of a page, nearer to a wide line than to the short one after it, is after the last of them;
/// on a page of two columns, after the last of its own.
#[test]
fn the_place_of_a_line_at_the_foot() {
    let at = |at| line(at, 90.0, "made up");
    let column = |left| [at([left, 0, left + 100, 20]), at([left, 50, left + 100, 70]), at([left, 100, left + 30, 120])];
    assert_eq!(at([250, 300, 450, 320]).place(&[at([0, 0, 400, 20]), at([0, 50, 400, 70]), at([0, 100, 100, 120])]), 3);
    let columns: Vec<Line> = [0, 300].into_iter().flat_map(column).collect();
    assert_eq!(at([90, 130, 140, 150]).place(&columns), 3, "the first");
    assert_eq!(at([390, 130, 440, 150]).place(&columns), 6, "the second");
    // Not past what is under it.
    assert_eq!(at([90, 75, 140, 95]).place(&columns), 2);
}

/// Three letters in a word; in Chinese, Japanese and Korean two signs; in Thai, whose words are cut anywhere,
/// three letters in the line. Sure enough, and where nothing was read: a stain does not count.
#[test]
fn which_lines_are_added() {
    for (text, word) in [("ab c, 12", false), ("a1b", true), ("|| —", false), ("設", false), ("設 定", true), ("설정", true), ("ก า", false), ("ก า ร", true), ("ab 設", false)] {
        assert_eq!(line([0; 4], 90.0, text).has_word(), word, "{text}");
    }
    let here = |sure| line([10, 10, 50, 20], sure, "made up");
    assert!(here(60.0).to_add(&[]) && !here(59.9).to_add(&[]));
    let base = |at, sure, text| [line(at, sure, text)];
    assert!(!here(90.0).to_add(&base([49, 19, 90, 40], 30.0, "a")), "one already read");
    assert!(here(90.0).to_add(&base([50, 10, 90, 20], 90.0, "beside")) && here(90.0).to_add(&base([10, 20, 50, 30], 90.0, "below")));
    assert!(here(90.0).to_add(&base([0, 0, 90, 90], 29.9, "stain")) && here(90.0).to_add(&base([0, 0, 90, 90], 90.0, "~ |")));
}

/// A text whose lines are not as many as in its table, a layer with other words than it: nothing is made
/// of them. The ends of the lines of Windows stay.
#[test]
fn lines_and_words_in_step() {
    let reading = |answer: &[u8], lines| Reading { answer: answer.to_vec(), lines };
    let (a, b) = (|| line([0, 0, 100, 20], 90.0, "first made"), || line([0, 50, 100, 70], 90.0, "second up"));
    let (base, more) = (reading(b"first made\r\n\r\n\x0C", vec![a()]), reading(b"second up\r\n\x0C", vec![b()]));
    assert_eq!(into_text(&base, &more, &[true]).unwrap(), b"first made\r\nsecond up\r\n\r\n\x0C");
    assert_eq!(into_text(&reading(b"first\nmade\n", vec![a()]), &more, &[true]), None);
    assert_eq!(into_text(&base, &reading(b"", vec![b()]), &[true]), None);
    let pdf = |lines: &[Line]| { let (head, rest) = layer(lines); [head, rest].concat() };
    let (base, more) = (reading(&pdf(&[a()]), vec![a()]), pdf(&[b()]));
    assert!(into_layer(&base, &reading(&more, vec![b()]), &[true]).is_some());
    for lines in [vec![], vec![b(), b()]] {
        let new = vec![true; lines.len()];
        assert_eq!(into_layer(&base, &reading(&more, lines), &new), None);
    }
    assert_eq!(into_layer(&base, &reading(b"%PDF-1.5\ncut", vec![b()]), &[true]), None);
}

/// Each matrix of a layer is made as large, turned text too, and nothing else of it changes.
#[test]
fn a_layer_resized() {
    let resized = |content: &str| resized(content.as_bytes(), [0.5, 0.25]).map(|c| String::from_utf8(c).unwrap());
    let all = "q 8 0 0 4 0 0 cm Q\nBT\n3 Tr 1 0 0 1 20.5 8 Tm /f-0-0 6 Tf [ <0041> ] TJ 2 0 Td [ <0042> ] TJ \nET\nBT\n3 Tr 0 -1 1 0 2 4 Tm [ <0043> ] TJ \nET\n";
    let half = all.replace("1 0 0 1 20.5 8 Tm", "0.500000 0.000000 0.000000 0.250000 10.250000 2.000000 Tm").replace("0 -1 1 0 2 4 Tm", "0.000000 -0.250000 0.500000 0.000000 1.000000 1.000000 Tm");
    assert_eq!(resized(all).unwrap(), half);
    assert_eq!(resized("BT\n3 Tr 2 0 Td [ <0042> ] TJ \nET\n"), None);
    assert_eq!(resized("BT\n1 0 x 1 0 0 Tm [ <0042> ] TJ \nET\n"), None);
}

/// A page of 400 × 200 on a background that goes from blue to violet, in `colour`, with letters as ink at the
/// heights `rows`, each so far from the background.
fn page(colour: bool, rows: &[(u32, u8)]) -> DynamicImage {
    let page = image::RgbImage::from_fn(400, 200, |x, y| {
        let ink = rows.iter().find(|(top, _)| (*top..top + 12).contains(&y) && x % 8 < 3).map_or(0, |(_, ink)| *ink);
        image::Rgb([40 + (x / 10) as u8, 60 + ink, 120])
    });
    if colour { page.into() } else { DynamicImage::ImageLuma8(DynamicImage::from(page).to_luma8()) }
}

/// A line far from the background and one near it are both dark on white, in colour and in grey; one already
/// read is white, with a margin; a page with nothing left, or a few pixels, is not read again.
#[test]
fn the_second_picture() {
    for colour in [true, false] {
        let page = page(colour, &[(40, 190), (100, 60)]);
        let seen = picture(&page, &[]).unwrap().to_luma8();
        let at = |x, y| seen.get_pixel(x, y).0[0];
        assert!(at(201, 45) < 10 && at(201, 105) < 128 && at(206, 45) > 200 && at(206, 105) > 200 && at(3, 3) > 200, "colour {colour}");
        let read = [line([0, 40, 400, 52], 90.0, "made up")];
        let seen = picture(&page, &read).unwrap().to_luma8();
        assert!((0..400).all(|x| (37..=55).all(|y| seen.get_pixel(x, y).0[0] == 255)) && seen.get_pixel(201, 105).0[0] < 128, "colour {colour}");
        let all = [line([0, 40, 400, 52], 90.0, "made up"), line([-9, 100, 999, 112], 90.0, "made up")];
        assert!(picture(&page, &all).is_none());
    }
    let mut few = page(true, &[]).to_rgb8();
    (0..29).for_each(|x| few.put_pixel(x * 9, 20, image::Rgb([255; 3])));
    assert!(picture(&few.clone().into(), &[]).is_none());
    few.put_pixel(300, 20, image::Rgb([255; 3]));
    assert!(picture(&few.into(), &[]).is_some());
    assert!(picture(&DynamicImage::new_luma8(1, 1), &[]).is_none());
}

/// Made larger a band at a time, a picture is as if made at once, also where two bands meet; of any size.
#[test]
fn larger_in_bands() {
    let marks = GrayImage::from_fn(31, 600, |x, y| image::Luma([((x * 37 + y * 91) % 251) as u8]));
    let (bands, whole) = (larger_by_half(&marks), imageops::resize(&marks, 46, 900, FilterType::Lanczos3));
    assert_eq!(bands.dimensions(), whole.dimensions());
    let apart = |(a, b): (&u8, &u8)| a.abs_diff(*b);
    assert!(bands.iter().zip(whole.iter()).map(apart).max() <= Some(1));
    for (w, h) in [(1, 1), (1, 257), (3, 259), (5, 511), (2, 513)] {
        assert_eq!(larger_by_half(&GrayImage::new(w, h)).dimensions(), (w * 3 / 2, h * 3 / 2), "{w} × {h}");
    }
}

#[cfg(target_os = "linux")]
mod fake {
    use std::sync::atomic::Ordering;

    use super::super::super::tests::fake::Fake;
    use super::super::super::{FAILED, TIMEOUT, has_words, layer_words};
    use super::*;
    use crate::test_wait::Wait;

    /// Answers `base.txt` or `base.pdf` for a picture in colours, `more.txt` or `more.pdf` for one in greys,
    /// which is kept in `more.in`, after what `more.sh` does.
    const SCRIPT: &str = r#"
cat > "$D/in"
N=base; [ "$(head -c 2 "$D/in")" = P5 ] && N=more
mv "$D/in" "$D/$N.in"
echo "$*" >> "$D/args"
[ -f "$D/$N.sh" ] && . "$D/$N.sh"
case "$*" in *textonly*) exec cat "$D/$N.pdf";; esac
exec cat "$D/$N.txt"
"#;

    /// The engine finds `base` in the page, in two paragraphs, and `more` in the second picture.
    fn fake(name: &str, base: &[Line], more: &[Line]) -> Fake {
        let f = Fake::new(&format!("faint-{name}"), SCRIPT);
        for (name, lines, between) in [("base", base, "\n\n"), ("more", more, "\n")] {
            let text = lines.iter().map(|l| l.words.join(" ")).collect::<Vec<_>>().join(between) + "\n\x0C";
            let (head, rest) = layer(lines);
            std::fs::write(f.dir.join(format!("{name}.txt")), answer(lines, (b"", text.as_bytes()))).unwrap();
            std::fs::write(f.dir.join(format!("{name}.pdf")), answer(lines, (&head, &rest))).unwrap();
        }
        f
    }

    fn base() -> [Line; 2] {
        [line([0, 20, 400, 32], 95.0, "The first line"), line([0, 140, 400, 152], 95.0, "The last one")]
    }

    fn faint_page() -> DynamicImage {
        page(true, &[(20, 190), (80, 60), (140, 190)])
    }

    /// Read as large as it is (`small`).
    fn text(f: &Fake, image: &DynamicImage, cancel: &AtomicBool) -> Result<String, Error> {
        f.engine.text(Page { image, dpi: 96 }, Languages { folder: &f.dir, names: &["khm".into()] }, cancel)
    }

    fn whole_layer(f: &Fake) -> Vec<u8> {
        f.engine.text_layer(Page { image: &faint_page(), dpi: 96 }, Languages { folder: &f.dir, names: &["khm".into()] }, &AtomicBool::new(false)).unwrap()
    }

    static NEVER: AtomicBool = AtomicBool::new(false);
    const PLAIN: &str = "The first line\n\nThe last one";

    /// The layer as it is without anything added.
    fn plain_layer() -> Vec<u8> {
        let (head, rest) = layer(&base());
        [head, rest].concat()
    }

    /// The faint line goes between the two read first, and nothing else changes; the second picture is as large
    /// as the page, read in the same way. Those not sure, that touch a line already read, or without a word
    /// stay out.
    #[test]
    fn a_faint_line_in_its_place() {
        let faint = [
            line([0, 15, 400, 30], 90.0, "the first again"),
            line([0, 80, 400, 92], 80.0, "a faint line"),
            line([0, 100, 400, 112], 59.0, "not sure enough"),
            line([0, 120, 40, 130], 90.0, "— ||"),
        ];
        let f = fake("place", &base(), &faint);
        assert_eq!(text(&f, &faint_page(), &NEVER).unwrap(), "The first line\na faint line\n\nThe last one");
        let more = std::fs::read(f.dir.join("more.in")).unwrap();
        assert!(more.starts_with(b"P5\n400 200\n255\n") && more.len() == 15 + 400 * 200);
        let args = std::fs::read_to_string(f.dir.join("args")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert!(args.len() == 2 && args[0] == args[1], "{args:?}");
        let layer = whole_layer(&f);
        assert!(layer.starts_with(&plain_layer()) && has_words(&layer));
        assert_eq!(layer_words(&layer).unwrap().concat(), "The first line The last one a faint line ");
        // The others are not shown, and the place of each is from the one before it.
        let (_, content) = content(&layer).unwrap();
        assert_eq!(String::from_utf8(content).unwrap().matches(" 1 0 Td 100 Tz").count(), 6 + 3 + 3 + 3 + 2);
        let update = String::from_utf8_lossy(&layer[plain_layer().len()..]).into_owned();
        assert!(update.starts_with("10 0 obj\n") && update.ends_with(&format!("  /Info 11 0 R\n/Prev 77\n>>\nstartxref\n{}\n%%EOF\n", crate::binary::rfind(&layer, b"xref\n10 1\n").unwrap())), "{update}");
        assert!(update.contains(&format!("xref\n10 1\n{:010} 00000 n \ntrailer", plain_layer().len())));
    }

    /// Told to be at 300 dpi, the second picture is one and a half times as large, or a large one is told to
    /// be at 200: the line found there is where it is in the page, in the text and, by its matrix, in the
    /// layer, with no text in a `q … Q`, which the PDF engine refuses. Told 225 or less it is as the page.
    #[test]
    fn the_second_picture_larger() {
        let read = |f: &Fake, image: &DynamicImage, dpi| {
            let (page, languages) = (Page { image, dpi }, Languages { folder: &f.dir, names: &["khm".into()] });
            let text = f.engine.text(page, languages, &NEVER).unwrap();
            let (_, content) = content(&f.engine.text_layer(page, languages, &NEVER).unwrap()).unwrap();
            let args = std::fs::read_to_string(f.dir.join("args")).unwrap();
            let more = std::fs::read(f.dir.join("more.in")).unwrap();
            let size = String::from_utf8_lossy(&more[..more.iter().position(|b| *b == b'\n').unwrap() + 9]).into_owned();
            (text, String::from_utf8(content).unwrap(), args.lines().last().unwrap().split(" --dpi ").nth(1).unwrap()[..3].to_string(), size)
        };
        let wide = faint_page().resize_exact(3600, 200, image::imageops::FilterType::Nearest);
        // As it is found there, where it would touch the last line of the page; how large the layer of the
        // second is, and the matrix.
        for (name, image, dpi, found, size, matrix, told, given) in [
            ("larger", faint_page(), 300, [0, 150, 600, 168], [600, 300], "0.666667 0.000000 0.000000 0.666667", "300", "P5\n600 300"),
            ("large", wide, 300, [0, 100, 400, 112], [600, 300], "0.666667 0.000000 0.000000 0.666667", "200", "P5\n3600 200"),
            ("plain", faint_page(), 225, [0, 100, 400, 112], [400, 200], "1.000000 0.000000 0.000000 1.000000", "225", "P5\n400 200"),
        ] {
            let faint = [line(found, 90.0, "a faint line")];
            let f = fake(name, &base(), &faint);
            let (head, rest) = layer_of(size, &faint);
            std::fs::write(f.dir.join("more.pdf"), answer(&faint, (&head, &rest))).unwrap();
            let (text, content, dpi, picture) = read(&f, &image, dpi);
            assert_eq!(text, "The first line\na faint line\n\nThe last one", "{name}");
            assert_eq!((dpi.as_str(), &picture[..given.len()]), (told, given), "{name}");
            let (page, added) = content.split_once("\nET\n").unwrap();
            let start = format!("\nq {} 0 0 {} 0 0 cm Q\nBT\n3 Tr {matrix} 0.000000 0.000000 Tm /f-0-0 10 Tf ", size[0], size[1]);
            assert!(page.ends_with(" ] TJ ") && added.starts_with(&start) && added.ends_with("\nET\n") && content.matches('q').count() == 2, "{name}: {content}");
        }
    }

    /// With nothing to add the answer is that of the first reading, byte for byte; with nothing left to read
    /// there is no second one. A page where nothing was read at first has the faint line alone.
    #[test]
    fn nothing_to_add() {
        let f = fake("nothing", &base(), &[line([0, 80, 400, 92], 40.0, "a faint stain")]);
        assert_eq!(text(&f, &faint_page(), &NEVER).unwrap(), PLAIN);
        assert!(whole_layer(&f) == plain_layer() && f.dir.join("more.in").exists());
        std::fs::remove_file(f.dir.join("more.in")).unwrap();
        assert_eq!(text(&f, &page(true, &[(20, 190), (140, 190)]), &NEVER).unwrap(), PLAIN);
        assert!(!f.dir.join("more.in").exists());
        let f = fake("alone", &[], &[line([0, 80, 400, 92], 90.0, "a faint line")]);
        assert_eq!(text(&f, &faint_page(), &NEVER).unwrap(), "a faint line");
        assert!(has_words(&whole_layer(&f)));
    }

    /// The second reading ends wrong, takes too much memory, or answers something else: the first
    /// stays.
    #[test]
    fn the_second_reading_fails() {
        let mut f = fake("fails", &base(), &[line([0, 80, 400, 92], 90.0, "a faint line")]);
        for script in ["exit 1", "kill -s SEGV $$", "echo 'exception: std::bad_alloc' >&2; exit 1", "echo made up; exit"] {
            std::fs::write(f.dir.join("more.sh"), script).unwrap();
            assert_eq!(text(&f, &faint_page(), &NEVER).unwrap(), PLAIN, "{script}");
            assert!(whole_layer(&f) == plain_layer(), "{script}");
        }
        std::fs::write(f.dir.join("base.sh"), "exit 1").unwrap();
        assert_eq!(text(&f, &faint_page(), &NEVER).unwrap_err().0, FAILED, "the first");
        std::fs::write(f.dir.join("base.sh"), "exec sleep 600").unwrap();
        f.engine.wait = |_| std::time::Duration::from_millis(1);
        assert_eq!(text(&f, &faint_page(), &NEVER).unwrap_err().0, TIMEOUT, "the first");
    }

    /// Cancel while the second picture is read.
    #[test]
    fn cancelled_at_the_second_reading() {
        let f = fake("cancel", &base(), &[]);
        std::fs::write(f.dir.join("more.sh"), "touch \"$D/held\"; exec sleep 600").unwrap();
        let (cancel, held, wait) = (AtomicBool::new(false), f.dir.join("held"), Wait::new());
        std::thread::scope(|s| {
            s.spawn(|| {
                wait.until("the second reading", || held.exists());
                cancel.store(true, Ordering::Relaxed);
            });
            assert_eq!(text(&f, &faint_page(), &cancel), Err((CANCELLED, String::new())));
        });
        assert!(!wait.over());
    }

    /// A page in shadow is read as it was before: with and without its treatment, and nothing else.
    #[test]
    fn not_in_shadow() {
        let f = fake("shadow", &base(), &[line([0, 80, 400, 92], 90.0, "a faint line")]);
        let mut page = faint_page().to_rgb8();
        page.enumerate_pixels_mut().filter(|(x, ..)| *x > 200).for_each(|(.., p)| p.0 = p.0.map(|v| v / 3));
        let _ = text(&f, &page.into(), &NEVER);
        let args = std::fs::read_to_string(f.dir.join("args")).unwrap();
        assert!(args.lines().count() == 2 && !args.contains("tsv") && !f.dir.join("more.in").exists(), "{args}");
    }
}
