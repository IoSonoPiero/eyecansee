//! The TIFFs of several pages in a print from the grid (#385): counted, then each page read, with
//! no window and no app, so also on Windows. The files are made here; their sizes, densities and
//! colours are made up.

use std::io::Cursor;
use std::path::PathBuf;

use tiff::encoder::{Rational, TiffEncoder, colortype::RGB8};
use tiff::tags::{ResolutionUnit, Tag};

use super::super::sheets::Part;
use super::*;
use crate::print_layout::natural_dpi;

/// A page of a TIFF made here.
#[derive(Clone, Copy)]
struct Page {
    size: (u32, u32),
    grey: u8,
    dpi: u32,
    /// The Orientation tag: 1 upright, 6 to be turned a quarter to the right.
    orientation: u16,
    /// The NewSubfileType tag: 0 a page, 1 a reduced copy, 4 a mask.
    subfile: u32,
}

fn page(grey: u8) -> Page {
    Page { size: (40, 60), grey, dpi: 150, orientation: 1, subfile: 0 }
}

fn tiff(pages: &[Page]) -> Vec<u8> {
    with_first(pages, &[])
}

/// A RAW photo with `pages` in its directories: the version of a DNG in the first one.
fn dng(pages: &[Page]) -> Vec<u8> {
    with_first(pages, &[1, 4, 0, 0])
}

/// `version`: the DNGVersion tag of the first page, none when empty.
fn with_first(pages: &[Page], version: &[u8]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut enc = TiffEncoder::new(&mut out).unwrap();
    for (i, p) in pages.iter().enumerate() {
        let mut image = enc.new_image::<RGB8>(p.size.0, p.size.1).unwrap();
        image.resolution(ResolutionUnit::Inch, Rational { n: p.dpi, d: 1 });
        image.encoder().write_tag(Tag::Orientation, p.orientation).unwrap();
        image.encoder().write_tag(Tag::NewSubfileType, p.subfile).unwrap();
        if i == 0 && !version.is_empty() {
            image.encoder().write_tag(Tag::Unknown(50706), version).unwrap();
        }
        image.write_data(&vec![p.grey; (p.size.0 * p.size.1 * 3) as usize]).unwrap();
    }
    out.into_inner()
}

/// `n` pages of one grey each, for the other tests.
pub(super) fn grey_pages(n: usize) -> Vec<u8> {
    tiff(&vec![page(10); n])
}

/// Where the directories of the TIFF `bytes` are.
fn directories(bytes: &[u8]) -> Vec<usize> {
    let mut d = tiff::decoder::Decoder::new(Cursor::new(bytes)).unwrap();
    let mut out = vec![d.ifd_pointer().unwrap().0 as usize];
    while d.more_images() {
        d.next_image().unwrap();
        out.push(d.ifd_pointer().unwrap().0 as usize);
    }
    out
}

/// A folder with `files`, gone at the end; the store of the grid on it.
struct Folder {
    dir: PathBuf,
    store: Store,
    rt: tokio::runtime::Runtime,
    names: Vec<String>,
}

impl Folder {
    fn new(name: &str, files: &[(&str, Vec<u8>)]) -> Folder {
        let dir = std::env::temp_dir().join(format!("eyecansee-print-tiff-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes) in files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        Folder { dir, store, rt, names: files.iter().map(|f| f.0.to_string()).collect() }
    }

    /// The files chosen in the grid, in their order, counted.
    fn counted(&self) -> Job {
        let job = Job::new(self.names.clone(), Turn::default(), None, 0, 0);
        count(self.rt.handle(), &self.store, job, &vec![None; self.names.len()]).counted()
    }

    /// The sheets of `job`, one after the other, as `each` sees them.
    fn print<T>(&self, job: &Job, each: impl Fn(Option<Picture>) -> T) -> Vec<T> {
        let listed = vec![None; self.names.len()];
        let mut open = None;
        (0..job.parts.len()).map(|i| each(sheet(self.rt.handle(), &self.store, job, &listed, i, &mut open))).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The grey of a sheet, `None` for one not read.
fn grey(p: Option<Picture>) -> Option<u8> {
    p.map(|p| p.pixels.get_pixel(0, 0)[0])
}

fn jpeg() -> Vec<u8> {
    let mut v = Vec::new();
    image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(16, 16, image::Luma([200]))).to_rgb8().write_to(&mut Cursor::new(&mut v), image::ImageFormat::Jpeg).unwrap();
    v
}

/// Every page of a TIFF is a sheet, each with its own size, density and orientation.
#[test]
fn print_every_page_of_a_tiff_as_it_is() {
    let pages = [page(10), Page { orientation: 6, ..page(60) }, Page { dpi: 300, ..page(110) }, Page { size: (80, 30), ..page(160) }, page(210)];
    let f = Folder::new("pages", &[("scan.tif", tiff(&pages))]);
    let job = f.counted();
    assert_eq!(job.parts, (0..5).map(|p| Part::Page(0, p)).collect::<Vec<_>>());
    let got = f.print(&job, |p| p.map(|p| (p.pixels.get_pixel(0, 0)[0], p.pixels.dimensions(), natural_dpi(p.density.as_ref()).round() as u32, p.layout.scaling)));
    let want = [(10, (40, 60), 150), (60, (60, 40), 150), (110, (40, 60), 300), (160, (80, 30), 150), (210, (40, 60), 150)];
    assert_eq!(got, want.map(|(g, s, d)| Some((g, s, d, crate::settings::PrintScaling::Shrink))));
}

/// A fax has twice the dots across: its page turned on its side by its Orientation (as a page
/// turned here is, #439) prints with them the other way, not squashed.
#[test]
fn print_a_page_on_its_side_with_its_dots_turned() {
    let fax = |orientation: u16| {
        let mut out = Cursor::new(Vec::new());
        let mut enc = TiffEncoder::new(&mut out).unwrap();
        for _ in 0..2 {
            let mut image = enc.new_image::<RGB8>(40, 30).unwrap();
            image.resolution_unit(ResolutionUnit::Inch);
            image.x_resolution(Rational { n: 204, d: 1 });
            image.y_resolution(Rational { n: 98, d: 1 });
            image.encoder().write_tag(Tag::Orientation, orientation).unwrap();
            image.write_data(&[90; 40 * 30 * 3]).unwrap();
        }
        out.into_inner()
    };
    for (orientation, size, dots) in [(1, (40, 30), (204, 98)), (3, (40, 30), (204, 98)), (6, (30, 40), (98, 204)), (8, (30, 40), (98, 204))] {
        let f = Folder::new("fax", &[("fax.tif", fax(orientation))]);
        let got = f.print(&f.counted(), |p| p.map(|p| (p.pixels.dimensions(), p.density.map(|d| (d.x.0, d.y.0)))));
        assert_eq!(got, [Some((size, Some(dots))); 2], "orientation {orientation}");
    }
}

/// Photos and TIFFs chosen together print in the grid's order; a TIFF of one page is one sheet.
#[test]
fn print_photos_and_tiffs_in_the_order_of_the_grid() {
    let f = Folder::new("order", &[("a.jpg", jpeg()), ("b.tif", tiff(&[page(10), page(60)])), ("c.tiff", tiff(&[page(110)])), ("d.jpg", jpeg()), ("e.tif", tiff(&[page(160), page(210)]))]);
    let job = f.counted();
    assert_eq!(job.parts, [Part::Image(0), Part::Page(1, 0), Part::Page(1, 1), Part::Image(2), Part::Image(3), Part::Page(4, 0), Part::Page(4, 1)]);
    assert_eq!(f.print(&job, grey), [200, 10, 60, 110, 200, 160, 210].map(Some));
}

/// A TIFF of several pages under another name prints them all (#440).
#[test]
fn print_the_pages_of_a_tiff_called_otherwise() {
    let pages = tiff(&[page(10), page(60), page(110)]);
    let f = Folder::new("names", &[("a.jpg", pages.clone()), ("b.png", pages.clone()), ("c.bmp", pages)]);
    let job = f.counted();
    assert_eq!(job.parts.len(), 9);
    assert_eq!(f.print(&job, grey), [10, 60, 110, 10, 60, 110, 10, 60, 110].map(Some));
}

/// What a file is, not its name (#440): a RAW photo called as a picture, whose directories are its
/// own, is one sheet, from this computer and from a server; a video, a PDF or nothing under a
/// photo's name are one sheet each that is not read, and the photo after them prints.
#[test]
fn print_files_under_the_name_of_a_photo_as_what_they_are() {
    let raw = dng(&[page(10), page(60)]);
    let mut files = vec![("a.jpg", raw.clone()), ("b.tif", raw.clone()), ("c.png", raw), ("d.jpg", crate::mp4::tests::video(160, 90)), ("e.jpg", b"%PDF-1.7 made up".to_vec()), ("f.tif", Vec::new())];
    files.push(("g.jpg", jpeg()));
    files.push(("h.jpg", tiff(&[page(110)])));
    let f = Folder::new("otherwise", &files);
    let job = f.counted();
    assert_eq!(job.parts, (0..8).map(Part::Image).collect::<Vec<_>>());
    let got = f.print(&job, |p| p.map(|p| (p.pixels.get_pixel(0, 0)[0], natural_dpi(p.density.as_ref()).round() as u32)));
    assert_eq!(got[3..6], [None, None, None]);
    assert_eq!(got[6].map(|g| g.0), Some(200));
    assert_eq!(got[7], Some((110, 150)), "a TIFF of one page called .jpg, with its own density");

    let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
    for (name, bytes) in &files {
        f.rt.block_on(dal.write(name, bytes.clone())).unwrap();
    }
    let job = Job::new(f.names.clone(), Turn::default(), None, 0, 0);
    let job = count(f.rt.handle(), &Store::Dal(dal), job, &vec![None; f.names.len()]).counted();
    assert_eq!(job.parts, (0..8).map(Part::Image).collect::<Vec<_>>(), "of a server");
}

/// A page that cannot be read leaves the others: its sheet counts among those not read.
#[test]
fn print_the_other_pages_of_a_tiff_with_a_broken_one() {
    let mut bytes = tiff(&[page(10), page(60), page(110)]);
    // The second page with no width: the tag 256 of its directory under a number of no meaning.
    let at = directories(&bytes)[1];
    let entries = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let width = (0..entries).map(|n| at + 2 + n * 12).find(|e| bytes[*e..*e + 2] == 256u16.to_le_bytes()).unwrap();
    bytes[width..width + 2].copy_from_slice(&65000u16.to_le_bytes());
    let f = Folder::new("broken", &[("scan.tif", bytes)]);
    let job = f.counted();
    assert_eq!(job.parts.len(), 3);
    assert_eq!(f.print(&job, grey), [Some(10), None, Some(110)]);
}

/// A file cut short (a download stopped): the pages that are there print, and one sheet not read
/// says that something is missing.
#[test]
fn print_the_pages_there_of_a_tiff_cut_short() {
    let mut bytes = tiff(&[page(10), page(60), page(110), page(160)]);
    bytes.truncate(directories(&bytes)[2]);
    let f = Folder::new("cut", &[("scan.tif", bytes)]);
    let job = f.counted();
    assert_eq!(job.parts, [Part::Page(0, 0), Part::Page(0, 1), Part::Unreadable(0)]);
    assert_eq!(f.print(&job, grey), [Some(10), Some(60), None]);
}

/// The small copies and the masks some programs keep in directories of their own are not pages
/// (NewSubfileType); a RAW photo, a TIFF inside, is one sheet whatever it holds, an animation its
/// first frame.
#[test]
fn print_small_copies_masks_and_raw_photos_make_no_pages() {
    let reduced = Page { subfile: 1, ..page(60) };
    let mask = Page { subfile: 4, ..page(110) };
    let files = [("one.tif", tiff(&[page(10), reduced, mask])), ("two.tif", tiff(&[page(10), reduced, page(160), mask])), ("all.tif", tiff(&[reduced, reduced])), ("raw.dng", tiff(&[page(10), page(60)]))];
    let f = Folder::new("small", &files);
    assert_eq!(f.counted().parts, [Part::Image(0), Part::Page(1, 0), Part::Page(1, 1), Part::Image(2), Part::Image(3)]);
    let job = f.counted();
    assert_eq!(f.print(&job, grey)[..4], [10, 10, 160, 60].map(Some));
}

/// A scan larger, once decoded, than what the viewer holds of it at once (`frames::MAX_BYTES`)
/// prints whole: one page at a time.
#[test]
fn print_a_tiff_larger_than_the_viewer_holds() {
    let big = Page { size: (2480, 3508), dpi: 300, ..page(10) };
    let bytes = tiff(&[10, 40, 70, 100, 130, 160, 190, 220].map(|grey| Page { grey, ..big }));
    const { assert!(8 * 2480 * 3508 * 4 > crate::frames::MAX_BYTES) };
    let f = Folder::new("large", &[("scan.tif", bytes)]);
    let job = f.counted();
    assert_eq!(job.parts.len(), 8);
    assert_eq!(f.print(&job, grey), [10, 40, 70, 100, 130, 160, 190, 220].map(Some));
}

/// On a phone or a server a photo is told by its first bytes, not read; a TIFF is read once, also
/// under another name, and its pages print as from this computer.
#[test]
fn print_the_pages_of_a_tiff_of_a_server() {
    let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (photo, pages) = (jpeg(), tiff(&[page(10), page(60), page(110)]));
    let files = [("a.jpg", &photo), ("b.tif", &pages), ("c.jpg", &pages), ("d.jpg", &photo)];
    for (name, bytes) in files {
        rt.block_on(dal.write(name, bytes.clone())).unwrap();
    }
    let store = Store::Dal(dal);
    let listed: Vec<_> = files.iter().map(|(name, bytes)| Some(File { path: name.to_string(), size: bytes.len() as u64, modified: "1".into() })).collect();
    let job = Job::new(files.map(|f| f.0.to_string()).to_vec(), Turn::default(), None, 0, 0);
    let read = || crate::source::BYTES_READ.with(std::cell::Cell::get) as usize;
    let before = read();
    let job = count(rt.handle(), &store, job, &listed).counted();
    let counting = read() - before;
    let head = |b: &Vec<u8>| b.len().min(256);
    assert_eq!(counting, 2 * head(&photo) + 2 * head(&pages) + 2 * pages.len(), "more read than the first bytes and the TIFFs");
    assert_eq!(job.parts.len(), 8);
    let mut open = None;
    let got: Vec<_> = (0..8).map(|i| grey(sheet(rt.handle(), &store, &job, &listed, i, &mut open))).collect();
    assert_eq!(got, [200, 10, 60, 110, 10, 60, 110, 200].map(Some));
    // The TIFFs from their copies on this computer (`open_copy`).
    assert_eq!(read() - before - counting, 2 * photo.len(), "a TIFF read again");
}

/// TIFAN: the sheets of the preview, one after the other, read a TIFF once, not whole at each page; back on
/// it after another file, once more, as only one is in memory. The window closed, it goes.
#[test]
fn the_preview_reads_a_tiff_once() {
    use crate::print::preview::{Maker, preview};
    let pages: Vec<_> = (0..12).map(|n| page(10 * n + 5)).collect();
    let scan = tiff(&pages);
    let f = Folder::new("preview-once", &[("a.tif", scan.clone()), ("b.jpg", jpeg())]);
    let (job, listed) = (f.counted(), vec![None; 2]);
    let read = || crate::source::BYTES_READ.with(std::cell::Cell::get) as usize;
    let mut open = None;
    let mut sheet = |n: usize| preview(f.rt.handle(), &f.store, &job, &listed, n, &mut open).map(|p| p.thumb.pixels()[0].r());
    let before = read();
    let greys: Vec<_> = (0..12).map(&mut sheet).collect();
    let bytes = read() - before;
    println!("12 sheets of a TIFF of {} bytes: {bytes} bytes read", scan.len());
    assert_eq!(greys, (0..12).map(|n| Some(10 * n + 5)).collect::<Vec<Option<u8>>>());
    assert_eq!(bytes, scan.len(), "a TIFF read again at each sheet");
    assert_eq!((sheet(12), sheet(3)), (Some(200), Some(35)), "a photo, then back");
    assert_eq!(read() - before, 2 * scan.len() + jpeg().len());

    // The window's own: the second sheet comes from what the first one read, the file gone meanwhile.
    let (ready, is_ready) = std::sync::mpsc::channel();
    let maker = Maker::new(f.rt.handle(), f.store.clone(), job.clone(), listed.clone(), move || ready.send(()).unwrap());
    let shown = |n: usize| {
        maker.show(n);
        is_ready.recv_timeout(std::time::Duration::from_secs(60)).expect("no sheet made");
        maker.take().unwrap().1.is_some()
    };
    assert!(shown(0));
    std::fs::remove_file(f.dir.join("a.tif")).unwrap();
    assert!(shown(1), "the file read again");
}

/// From the viewer, a TIFF not known to have more pages: what is shown, nothing counted.
#[test]
fn print_from_the_viewer_the_page_shown_alone() {
    let f = Folder::new("viewer", &[("scan.tif", tiff(&[page(10), page(60)]))]);
    let shown = Arc::new(ColorImage::filled([40, 60], egui::Color32::from_gray(60)));
    for (frame, want) in [(Some(shown), 60), (None, 10)] {
        let job = Job::shown(f.names[0].clone(), Turn::default(), frame, None);
        assert!(!job.to_read());
        let job = job.counted();
        assert_eq!(job.parts, [Part::Image(0)]);
        assert_eq!(f.print(&job, grey), [Some(want)]);
    }
}

/// The page shown in the viewer prints with its own density and its own pixels, turned as shown,
/// not with the density of the first page (Piero, 12/12).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_the_page_shown_with_its_own_density() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("print::app::tiff_tests::print_the_page_shown_with_its_own_density") {
        return;
    }
    let dir = folder("print-tiff-shown", &[]);
    let pages = [page(10), Page { dpi: 300, orientation: 6, ..page(60) }];
    std::fs::write(dir.join("scan.tif"), tiff(&pages)).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.activate(0);
    h.until(|a| a.frame_shown(&a.files()[0].path).is_some(), "the pages read");
    let shown = |h: &Harness| {
        let (job, store, rt) = counted_in(h);
        assert_eq!(job.parts, [Part::Page(0, 0), Part::Page(0, 1)]);
        let p = sheet(&rt, &store, &job, &[None], job.current().unwrap(), &mut None).unwrap();
        (p.pixels.get_pixel(0, 0)[0], p.pixels.dimensions(), natural_dpi(p.density.as_ref()).round() as u32)
    };
    assert_eq!(shown(&h), (10, (40, 60), 150));
    h.key(egui::Key::PageDown);
    assert_eq!(shown(&h), (60, (60, 40), 300));
    h.app.turn = h.app.turn.then(crate::transform::Op::Cw);
    assert_eq!(shown(&h), (60, (40, 60), 300), "turned in the viewer");
    // The page not shown is not turned with it.
    let (job, store, rt) = counted_in(&h);
    assert_eq!(sheet(&rt, &store, &job, &[None], 0, &mut None).unwrap().pixels.dimensions(), (40, 60), "the first page");
}

/// The print of what `h` shows, counted, and what reads its sheets.
fn counted_in(h: &crate::audit_family_1::Harness) -> (Job, Store, tokio::runtime::Handle) {
    let job = h.app.print_job().unwrap();
    assert!(job.to_read(), "the pages not counted");
    let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
    let (s, r) = (store.clone(), rt.clone());
    (std::thread::spawn(move || count(&r, &s, job, &[None]).counted()).join().unwrap(), store, rt)
}

/// #439: a page far in a long scan, beyond those the viewer had (1000 pages): it prints, not the
/// first; so it does while the viewer is still reading it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_a_page_far_in_a_long_scan() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("print::app::tiff_tests::print_a_page_far_in_a_long_scan") {
        return;
    }
    let dir = folder("print-tiff-far", &[]);
    let mut pages = vec![page(10); 1200];
    pages[1100] = Page { dpi: 300, ..page(60) };
    std::fs::write(dir.join("scan.tif"), tiff(&pages)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(0);
    h.until(|a| a.frame_at(&a.files()[0].path).is_some(), "the pages");
    let ctx = h.ctx.clone();
    h.app.go_to_page(&ctx, 1100);
    let path = h.app.files()[0].path.clone();
    assert!(h.app.frame_shown(&path).is_none(), "the page read already");
    let (job, store, rt) = counted_in(&h);
    assert_eq!((job.parts.len(), job.current()), (1200, Some(1100)));
    let p = sheet(&rt, &store, &job, &[None], 1100, &mut None).unwrap();
    assert_eq!((p.pixels.get_pixel(0, 0)[0], natural_dpi(p.density.as_ref()).round() as u32), (60, 300));
}

/// The whole way in the app: TIFFs chosen in the grid are counted before the print window, and
/// the print window has their sheets, not the files.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_window_has_the_pages_of_a_tiff() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("print::app::tiff_tests::print_window_has_the_pages_of_a_tiff") {
        return;
    }
    let dir = folder("print-tiff-many", &[]);
    std::fs::write(dir.join("scan.tif"), tiff(&[page(10); 25])).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.select_all();
    // Never the system's print window in a test: only once the sheets are counted.
    assert!(h.app.print_job().unwrap().to_read(), "the pages not counted");
    let ctx = h.ctx.clone();
    h.app.ask_print(&ctx);
    h.until(|a| a.print.asking.is_some(), "the window");
    assert_eq!(h.app.print.asking.as_ref().map(|o| o.job.parts.len()), Some(25));
}
