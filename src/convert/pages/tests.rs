use super::*;
use crate::audit_family_1::{Harness, folder, guard, own_folder};
use crate::batch::pages::tests::{broken, tiff};
use crate::convert::pdf_tests::{numbers, pictures};
use crate::transform::Op;

/// The Save as… page on the TIFF `bytes`, alone in the folder `name`, opened from the viewer on
/// its page `at` (from 0), its picture made in `format`.
fn opened(name: &str, bytes: &[u8], at: usize, format: Format) -> Harness {
    let dir = folder(name, &[]);
    std::fs::write(dir.join("scan.tif"), bytes).unwrap();
    let mut h = Harness::new(&dir);
    let path = h.app.files()[0].path.clone();
    h.app.open_convert(Some(path.clone()));
    h.until(|a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture read");
    let w = h.app.convert.as_mut().unwrap();
    assert!(w.all_pages, "ticked at first");
    // As from the viewer, whose pages are the matter of its own tests.
    w.at = Some(at);
    w.choose(format);
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "the new file made");
    h.keep_painted = true;
    h.frame(Vec::new());
    h
}

/// Save pressed: the names of the folder, once written or refused.
fn save(h: &mut Harness, name: &str) -> Vec<String> {
    let mut w = h.app.convert.take().unwrap();
    let (dir, file) = h.app.convert_dest(&w);
    h.app.convert_save(&h.ctx.clone(), &mut w, &dir, &file);
    h.app.convert = Some(w);
    h.until(|a| a.convert.as_ref().is_none_or(|w| w.error_shown().is_some()), "saved, or not");
    let mut names: Vec<_> = std::fs::read_dir(guard().join(name)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn shows(h: &Harness, id: &str, args: &[(&str, &str)]) -> bool {
    let text = h.app.i18n.t_args(id, args);
    h.painted.iter().any(|(t, _)| t.trim() == text)
}

/// Under the new file its size is that of the page shown alone, so beside it that all the pages are
/// saved ("Only page 1: 200 KB on disk" read as if only that one were, 23/12): as TIFF and as PDF,
/// on one line in the narrowest window too, or the previews would move (SL2). Without the box, or
/// in another format, the size of the new file as always.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_size_is_of_the_page_shown() {
    if own_folder("convert::pages::tests::the_size_is_of_the_page_shown") {
        return;
    }
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let mut h = opened("save-pages-size", &bytes, 1, Format::Tiff);
    h.size.x = crate::frame::LEAST_WINDOW[0];
    for (lang, page, all, alone) in [("en", "Page 2 of 3: ", "on disk. All the pages are saved.", "on disk"), ("it", "Pagina 2 di 3: ", "su disco. Vengono salvate tutte.", "su disco")] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        for format in [Format::Tiff, Format::Pdf, Format::Png] {
            for whole in [true, false] {
                let w = h.app.convert.as_mut().unwrap();
                w.choose(format);
                w.all_pages = whole;
                h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "the new file made");
                h.frame(Vec::new());
                let said: Vec<_> = h.painted.iter().filter(|(t, _)| t.starts_with(page)).collect();
                if whole && many(format) {
                    // As made, and as others would be: 1023 bytes, 123.4 MB (zeros never touched,
                    // which take no memory).
                    for len in [None, Some(1023), Some(129_394_278)] {
                        if let Some(len) = len {
                            h.app.convert.as_mut().unwrap().result = Some(Ok((std::sync::Arc::new(vec![0; len]), None)));
                            h.frame(Vec::new());
                        }
                        let said: Vec<_> = h.painted.iter().filter(|(t, _)| t.starts_with(page)).collect();
                        let [(text, at)] = said[..] else { panic!("{lang} {format:?}: {:?}", h.painted) };
                        assert!(text.ends_with(all), "{text}");
                        let line = h.painted.iter().find(|(t, _)| t.starts_with(&format!("{} · ", format.label()))).unwrap().1.height();
                        assert!(at.height() < line * 1.5, "{text:?} on more lines: {at:?}");
                    }
                } else {
                    assert!(said.is_empty() && !h.painted.iter().any(|(t, _)| t.ends_with(all)), "{lang} {format:?} {whole}: {said:?}");
                    assert!(h.painted.iter().filter(|(t, _)| t.ends_with(alone)).count() >= 2, "{lang} {format:?} {whole}: {:?}", h.painted);
                }
            }
        }
    }
}

/// In a TIFF all the pages, the box ticked at first; without it, or in another format, only the
/// page shown, said by its number.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn all_the_pages_or_the_one_shown() {
    if own_folder("convert::pages::tests::all_the_pages_or_the_one_shown") {
        return;
    }
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let read = |name: &str, file: &str| std::fs::read(guard().join(name).join(file)).unwrap();
    let mut h = opened("save-pages-all", &bytes, 1, Format::Tiff);
    assert!(shows(&h, "convert-all-pages", &[("total", "3")]) && !shows(&h, "convert-one-page", &[("n", "2"), ("total", "3")]));
    assert_eq!(save(&mut h, "save-pages-all"), ["scan (2).tif", "scan.tif"]);
    assert_eq!(rewrite::whole(&read("save-pages-all", "scan (2).tif")), Ok(3));

    let mut h = opened("save-pages-one", &bytes, 1, Format::Tiff);
    h.app.convert.as_mut().unwrap().all_pages = false;
    h.frame(Vec::new());
    assert!(shows(&h, "convert-one-page", &[("n", "2"), ("total", "3")]));
    save(&mut h, "save-pages-one");
    assert_eq!(rewrite::whole(&read("save-pages-one", "scan (2).tif")), Ok(1));

    let mut h = opened("save-pages-png", &bytes, 1, Format::Png);
    assert!(shows(&h, "convert-one-page", &[("n", "2"), ("total", "3")]) && !shows(&h, "convert-all-pages", &[("total", "3")]));
    assert_eq!(save(&mut h, "save-pages-png"), ["scan.png", "scan.tif"]);

    // A page that cannot be read: nothing written, the page of Save as… stays and says which.
    let mut h = opened("save-pages-broken", &broken(bytes, 2), 0, Format::Tiff);
    assert_eq!(save(&mut h, "save-pages-broken"), ["scan.tif"]);
    assert_eq!(h.app.convert.as_ref().unwrap().error_shown(), Some(h.app.i18n.t_args(PAGE_FAILED, &[("detail", "3")]).as_str()));
    // A file of one page asks nothing.
    let h = opened("save-pages-single", &tiff(&[(40, 10)]), 0, Format::Tiff);
    assert!(!shows(&h, "convert-all-pages", &[("total", "1")]) && !shows(&h, "convert-one-page", &[("n", "1"), ("total", "1")]));
}

/// In a PDF (#22) too all the pages, the box ticked at first, each on a page of its own; without
/// it the one shown. A page that cannot be read: nothing written, the page says which.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn all_the_pages_in_a_pdf() {
    if own_folder("convert::pages::tests::all_the_pages_in_a_pdf") {
        return;
    }
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let read = |name: &str| std::fs::read(guard().join(name).join("scan.pdf")).unwrap();
    let mut h = opened("save-pdf-all", &bytes, 1, Format::Pdf);
    assert!(shows(&h, "convert-all-pages", &[("total", "3")]) && !shows(&h, "convert-one-page", &[("n", "2"), ("total", "3")]));
    assert_eq!(save(&mut h, "save-pdf-all"), ["scan.pdf", "scan.tif"]);
    assert_eq!(pictures(&read("save-pdf-all")), [(40.0, 20.0), (60.0, 30.0), (80.0, 40.0)]);

    let mut h = opened("save-pdf-one", &bytes, 0, Format::Pdf);
    h.app.convert.as_mut().unwrap().all_pages = false;
    h.frame(Vec::new());
    assert!(shows(&h, "convert-one-page", &[("n", "1"), ("total", "3")]));
    save(&mut h, "save-pdf-one");
    assert_eq!(pictures(&read("save-pdf-one")), [(40.0, 20.0)]);

    let mut h = opened("save-pdf-broken", &broken(bytes, 2), 0, Format::Pdf);
    assert_eq!(save(&mut h, "save-pdf-broken"), ["scan.tif"]);
    assert_eq!(h.app.convert.as_ref().unwrap().error_shown(), Some(h.app.i18n.t_args(PAGE_FAILED, &[("detail", "3")]).as_str()));
}

/// In a PDF every page has its sheet, turned as its picture; the turn of the viewer is of the page
/// shown. Stopped: no file.
#[test]
fn a_sheet_for_every_page_the_turn_on_one() {
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let options = Options { format: Format::Pdf, turn: Turn::default().then(Op::Cw), ..Options::default() };
    let work = |options| Work { options, shown: 1, mark: None, sidecar: None, anyway: false, stop: Stop::default(), file: "scan.pdf".into(), limit: pdf::LIMIT, ram: u64::MAX };
    for pdf_lossless in [false, true] {
        let made = all_pages(&bytes, "scan.tif", &work(Options { pdf_lossless, ..options })).unwrap();
        assert_eq!(pictures(&made), [(40.0, 20.0), (30.0, 60.0), (80.0, 40.0)]);
        let wide: Vec<bool> = numbers(&made, "/MediaBox").iter().map(|b| b[2] > b[3]).collect();
        assert_eq!(wide, [true, false, true]);
    }
    let stopped = work(options);
    stopped.stop.raise();
    assert_eq!(all_pages(&bytes, "scan.tif", &stopped), Err((STOPPED, String::new())));
}

/// A PDF past the limit is not made, and it is said as in Convert…, not as a page that cannot be
/// read: at the page that goes past it, those after it not even read, or at the end of the file.
#[test]
fn past_the_limit_no_file() {
    let bytes = tiff(&[(40, 10), (6000, 20), (80, 30)]);
    let options = Options { format: Format::Pdf, ..Options::default() };
    let of = |bytes: &[u8], limit| all_pages(bytes, "scan.tif", &Work { options, shown: 0, mark: None, sidecar: None, anyway: false, stop: Stop::default(), file: "scan.pdf".into(), limit, ram: u64::MAX });
    let whole = of(&bytes, pdf::LIMIT).unwrap().len();
    let refused = Err((crate::batch::pdf::TOO_LARGE, "scan.pdf".to_string()));
    assert_eq!(of(&bytes, whole).map(|pdf| pdf.len()), Ok(whole));
    assert_eq!(of(&bytes, whole - 1), refused);
    // Room for a PDF of the first page alone.
    let one = of(&tiff(&[(40, 10)]), pdf::LIMIT).unwrap().len();
    let last_broken = broken(bytes, 2);
    assert_eq!(of(&last_broken, one), refused, "the third page was read");
    assert_eq!(of(&last_broken, whole), Err((PAGE_FAILED, "3".to_string())));
    for (lang, words) in [("en", "larger than 1 GB"), ("it", "più grande di 1 GB")] {
        let said = crate::i18n::I18n::new(lang).error(crate::batch::pdf::TOO_LARGE, "scan.pdf");
        assert!(said.contains(words) && said.contains("PDF scan.pdf ") && !said.contains('*'), "{said}");
    }
}

/// The turn of the viewer is of the page shown; the options of the page, the metadata too, are
/// of all of them. Stopped, or with a page too large for the memory: no file.
#[test]
fn options_on_every_page_the_turn_on_one() {
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let options = Options { format: Format::Tiff, turn: Turn::default().then(Op::Cw), ..Options::default() };
    let work = |options| Work { options, shown: 1, mark: None, sidecar: None, anyway: false, stop: Stop::default(), file: "scan.pdf".into(), limit: pdf::LIMIT, ram: u64::MAX };
    let size = |file: &[u8], n| crate::decode::decode_full(&rewrite::alone(file, n), "a.tif").map(|i| (i.width(), i.height())).unwrap();
    let camera = |file: &[u8], n| crate::meta::read_file(&rewrite::alone(file, n), "a.tif").unwrap().fields.iter().find(|f| f.1 == "meta-model").map(|f| f.2.clone());
    let made = all_pages(&bytes, "scan.tif", &work(options)).unwrap();
    assert_eq!([size(&made, 0), size(&made, 1), size(&made, 2)], [(40, 20), (30, 60), (80, 40)]);
    assert_eq!([camera(&made, 0), camera(&made, 1), camera(&made, 2)], ["Camera 10", "Camera 20", "Camera 30"].map(|c| Some(c.to_string())));
    // The file changed since the page was read: the turn is of that page still, or nothing is made.
    let marked = Work { mark: Mark::of(&bytes, 1), ..work(options) };
    let made = all_pages(&rewrite::keep(&bytes, &[1, 2]).unwrap(), "scan.tif", &marked).unwrap();
    assert_eq!([size(&made, 0), size(&made, 1)], [(30, 60), (80, 40)]);
    assert_eq!(all_pages(&rewrite::keep(&bytes, &[0, 2]).unwrap(), "scan.tif", &marked), Err(("save-file-changed", "scan.tif".to_string())));
    let bare = all_pages(&bytes, "scan.tif", &work(Options { meta: crate::meta_strip::Keep::Nothing, ..options })).unwrap();
    assert_eq!([camera(&bare, 0), camera(&bare, 1), camera(&bare, 2)], [None, None, None]);
    let stopped = work(options);
    stopped.stop.raise();
    assert_eq!(all_pages(&bytes, "scan.tif", &stopped), Err((STOPPED, String::new())));
    let one = rewrite::alone(&bytes, 2);
    assert!(page(&one, "scan.tif", false, &work(options), 1000).err().unwrap().starts_with("too large"));
    assert!(page(&one, "scan.tif", false, &Work { anyway: true, ..work(options) }, 1000).is_ok());
}

/// The pages made wait in the memory for the last one: the save ends as soon as they, with the
/// file they make, take more than half of it (`batch::pages`, the same).
#[test]
fn the_pages_made_within_the_memory() {
    // Sixty pages of 500 kB each once written without compression.
    let pages: Vec<_> = (0..60).map(|n| (1000, 10 + n)).collect();
    let options = Options { format: Format::Tiff, tiff: crate::encode::TiffCompression::None, ..Options::default() };
    // The last page cannot be read: an error of it would say that all were made.
    let bytes = broken(tiff(&pages), 59);
    let work = |ram, anyway| Work { options, shown: 0, mark: None, sidecar: None, anyway, stop: Stop::default(), file: "scan.tif".into(), limit: pdf::LIMIT, ram };
    let of = |ram, anyway| all_pages(&bytes, "scan.tif", &work(ram, anyway)).map(|b| b.len());
    // R14.1: the memory is said, not the page it ended at, which has nothing wrong; so for a page
    // too large alone.
    let (memory, last) = (Err((PAGES_TOO_LARGE, String::new())), Err((PAGE_FAILED, "60".to_string())));
    assert_eq!([of(96 << 20, false), of(1000, false)], [memory.clone(), memory]);
    assert_eq!([of(1 << 30, false), of(96 << 20, true)], [last.clone(), last]);
    for (lang, words) in [("en", "Saving all the pages would need more than half of the memory of this computer, so nothing was saved."), ("it", "Salvare tutte le pagine chiederebbe più di metà della memoria di questo computer, quindi non è stato salvato niente.")] {
        let said = crate::i18n::I18n::new(lang).error(PAGES_TOO_LARGE, "");
        assert!(said.starts_with(words) && !said.contains('('), "{said}");
    }
}
