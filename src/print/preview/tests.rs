//! The preview is what comes out of the print: same size, same place on the sheet. The files are
//! made here; their sizes, densities and colours are made up.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::print_layout::Item;

const WAIT: Duration = Duration::from_secs(20);

/// A preview with nothing in it, of sheet `sheet`: as wide as its number, to tell them apart.
fn empty(sheet: usize) -> Preview {
    Preview { thumb: egui::ColorImage::default(), item: Item { width: sheet as u32, height: 1, density: None }, pdf: false }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().build().unwrap()
}

/// About `SHOWN` pixels, a long narrow picture more, never past `MOST_SHOWN`; a small one stays as it
/// is; what is transparent shows the white of the paper.
#[test]
fn the_small_picture() {
    assert_eq!((shown_side(4000, 3000), shown_side(3000, 4000), shown_side(2480, 3508)), (SHOWN, SHOWN, SHOWN));
    assert_eq!((shown_side(4000, 2000), shown_side(10_000, 1000), shown_side(9, 0)), (1400, MOST_SHOWN, MOST_SHOWN));
    assert_eq!(small(RgbaImage::new(4000, 3000)).resolution(), [1000, 750]);
    let mut px = RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
    px.put_pixel(1, 0, image::Rgba([0, 0, 0, 0]));
    let got = small(px);
    assert_eq!(got.resolution(), [3, 2]);
    assert_eq!((got.pixels()[0], got.pixels()[1]), (egui::Color32::from_rgb(10, 20, 30), egui::Color32::WHITE));
}

/// Sheets asked for faster than they are made: one at a time, the one under way thrown away, those
/// in between never made, the last one given, once.
#[test]
fn only_the_last_sheet_asked_for() {
    let rt = runtime();
    let (started, start) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let (ready, is_ready) = mpsc::channel();
    let wait = Mutex::new(wait);
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let counts = (now.clone(), most.clone());
    let maker = Maker::with(
        rt.handle(),
        move |sheet| {
            counts.1.fetch_max(counts.0.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            started.send(sheet).unwrap();
            wait.lock().unwrap().recv_timeout(WAIT).unwrap();
            counts.0.fetch_sub(1, Ordering::SeqCst);
            Some(empty(sheet))
        },
        move || ready.send(()).unwrap(),
    );
    maker.show(0);
    assert_eq!(start.recv_timeout(WAIT), Ok(0));
    for sheet in 1..1000 {
        maker.show(sheet);
    }
    assert!(maker.take().is_none());
    go.send(()).unwrap();
    assert_eq!(start.recv_timeout(WAIT), Ok(999), "those in between made");
    assert!(maker.take().is_none(), "the sheet no longer wanted given");
    go.send(()).unwrap();
    is_ready.recv_timeout(WAIT).unwrap();
    let (sheet, preview) = maker.take().unwrap();
    assert_eq!((sheet, preview.unwrap().item.width), (999, 999));
    assert!(maker.take().is_none(), "given twice");
    assert_eq!((most.load(Ordering::SeqCst), start.try_recv().is_err()), (1, true), "two at a time, or one more");
    // Back and forth while one is made: the one under way is good.
    maker.show(5);
    assert_eq!(start.recv_timeout(WAIT), Ok(5));
    maker.show(6);
    maker.show(5);
    go.send(()).unwrap();
    is_ready.recv_timeout(WAIT).unwrap();
    assert_eq!(maker.take().unwrap().0, 5);
    // The window closed: the one asked for next is not made.
    maker.show(7);
    assert_eq!(start.recv_timeout(WAIT), Ok(7));
    maker.show(8);
    drop(maker);
    go.send(()).unwrap();
    assert_eq!(start.recv_timeout(WAIT), Err(mpsc::RecvTimeoutError::Disconnected), "made with the window closed");
    assert!(is_ready.try_recv().is_err());
}

/// A sheet that cannot be read is said so, also when its decoder faults, and the next one is made.
#[test]
fn a_sheet_that_cannot_be_read() {
    let rt = runtime();
    let (ready, is_ready) = mpsc::channel();
    let made = |sheet| match sheet {
        0 => panic!("made up"),
        1 => None,
        _ => Some(empty(sheet)),
    };
    let maker = Maker::with(rt.handle(), made, move || ready.send(()).unwrap());
    for (sheet, read) in [(0, false), (1, false), (2, true)] {
        maker.show(sheet);
        is_ready.recv_timeout(WAIT).unwrap();
        let (got, preview) = maker.take().unwrap();
        assert_eq!((got, preview.is_some()), (sheet, read));
    }
}

/// In the whole app: a photo, the pages of a TIFF and of a PDF. What the preview is laid out with is
/// what the print is, in the same place on the sheet with every scaling, position and margin; the
/// broken page and the file that is no PDF give none.
#[cfg(feature = "pdf")]
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn laid_out_as_the_print() {
    use tiff::encoder::{Rational, TiffEncoder, colortype::RGB8};
    use crate::audit_family_1::{Harness, folder, own_folder_with};
    use crate::pdf::fake;
    use crate::print_layout::{Paper, Position, Rect, page_at};
    use crate::print::sheets::Part;
    use crate::settings::PrintScaling;
    if own_folder_with("print::preview::tests::laid_out_as_the_print", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("print-preview", &[]);
    let tiff = |name: &str, pages: &[(u32, u32, u32)]| {
        let mut enc = TiffEncoder::new(std::fs::File::create(dir.join(name)).unwrap()).unwrap();
        for (w, h, dpi) in pages {
            let mut image = enc.new_image::<RGB8>(*w, *h).unwrap();
            image.resolution(tiff::tags::ResolutionUnit::Inch, Rational { n: *dpi, d: 1 });
            image.write_data(&vec![90; (w * h * 3) as usize]).unwrap();
        }
    };
    tiff("a.tif", &[(3000, 1500, 200)]);
    tiff("b.tif", &[(300, 400, 150), (2000, 1200, 300)]);
    // The stand-in draws 80 pixels at most: pages of 6 × 12 points are 50 of them at 300 dpi, with
    // `Fit` 80, a shape with no rounding.
    std::fs::write(dir.join("c.pdf"), fake::file_sized(3, Some(2), "6x12,12x6")).unwrap();
    std::fs::write(dir.join("d.pdf"), b"not a PDF").unwrap();
    let mut h = Harness::new(&dir);
    h.app.select_all();
    let ctx = h.ctx.clone();
    // Counted on its thread; its message taken here, so nothing is printed.
    h.app.ask_print(&ctx);
    let mut job = loop {
        if let crate::loader::Msg::PrintCounted(job) = h.app.rx.recv_timeout(WAIT).unwrap() {
            break *job;
        }
    };
    job.parts = vec![Part::Image(0), Part::Page(1, 0), Part::Page(1, 1), Part::Page(2, 0), Part::Page(2, 1), Part::Page(2, 2), Part::Unreadable(3)];
    let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
    let listed = vec![None; 4];
    let mut open = None;
    let made: Vec<Option<Preview>> = (0..job.parts.len()).map(|i| preview(&rt, &store, &job, &listed, i, &mut open)).collect();
    assert_eq!(made.iter().map(|p| p.as_ref().map(|p| p.pdf)).collect::<Vec<_>>(), [Some(false), Some(false), Some(false), Some(true), Some(true), None, None]);
    assert!(preview(&rt, &store, &job, &listed, 7, &mut None).is_none(), "past the last");
    let shown = made[0].as_ref().unwrap();
    assert_eq!((shown.thumb.resolution(), shown.item.width), ([1400, 700], 3000), "the small picture, and the size of the file");
    assert_eq!(made[4].as_ref().unwrap().thumb.pixels()[0], egui::Color32::from_rgb(fake::colour(1)[0], fake::colour(1)[1], fake::colour(1)[2]));

    let paper = Paper { margins: [3.0, 4.0, 17.0, 10.0], ..Paper::default() }.sheet();
    let near = |a: Rect, b: Rect| [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height].iter().all(|d| d.abs() < 1e-6);
    for scaling in [PrintScaling::None, PrintScaling::Shrink, PrintScaling::Fit, PrintScaling::Fill] {
        for position in Position::ALL {
            (job.choices.images, job.choices.pdf, job.choices.position, job.choices.margin_mm) = (scaling, scaling, position, 7.0);
            for (n, p) in made.iter().enumerate().filter_map(|(n, p)| Some((n, p.as_ref()?))) {
                let printed = super::super::app::sheet(&rt, &store, &job, &listed, n, &mut None).unwrap();
                let (sheet, want) = super::super::page_for(&printed, &paper).unwrap();
                let (turned, got) = page_at(&p.item, &paper, &job.choices.layout(p.pdf)).unwrap();
                assert!(turned == sheet && near(got.image, want.image) && near(got.keep, want.keep), "sheet {n}, {scaling:?}, {position:?}: {got:?}, printed {want:?}");
                if !p.pdf || matches!(scaling, PrintScaling::None | PrintScaling::Shrink) {
                    assert_eq!(((p.item.width, p.item.height), p.item.density), (printed.pixels.dimensions(), printed.density), "sheet {n}, {scaling:?}");
                }
            }
        }
    }
}
