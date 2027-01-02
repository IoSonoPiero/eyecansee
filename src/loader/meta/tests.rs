//! The details of TIFFs of several pages (#439), made by `batch::pages::tests::tiff`: the page of
//! grey `n` has the made-up camera "Camera `n`".

use eframe::egui::{Key, Shape};

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::batch::pages::tests::tiff;
use crate::meta::Meta;
use crate::source::Store;
use crate::thumb_details::{Info, Read};

fn camera(m: &Meta) -> &str {
    m.fields.iter().find(|f| f.1 == "meta-model").map_or("", |f| f.2.as_str())
}

/// Each page has its own data; a page no longer there gives the first; one page is counted too,
/// other pictures are not.
#[test]
fn the_details_of_each_page() {
    let bytes = tiff(&[(40, 10), (60, 20), (80, 30)]);
    let read = |page| read_page(&bytes, "a.tif", None, page).unwrap();
    for (page, name, at) in [(0, "Camera 10", 0), (2, "Camera 30", 2), (7, "Camera 10", 0)] {
        let m = read(page);
        assert_eq!((camera(&m), m.page()), (name, Some((at, 3))));
        assert_eq!(Meta::from_json(&m.to_json()).unwrap().page(), Some((at, 3)));
    }
    assert!(read(2).fields.iter().any(|f| f.1 == "meta-width" && f.2 == "80"));
    let one = read_page(&tiff(&[(40, 10)]), "a.tif", None, 0).unwrap();
    assert_eq!((camera(&one), one.page(), one.tiff_not_counted()), ("Camera 10", Some((0, 1)), false));
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(4, 4).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let png = read_page(&png, "a.png", None, 0).unwrap();
    assert!(png.page().is_none() && !png.tiff_not_counted());
}

/// Many pages, read in pieces: they are all counted, and the data are of the page asked.
#[test]
fn many_pages_are_all_counted() {
    let mut bytes = tiff(&(0..300).map(|n| (40, (n % 200) as u8)).collect::<Vec<_>>());
    // Large enough to be read in pieces.
    bytes.resize(3 << 20, 0);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let read = rt.block_on(async {
        let op = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        op.write("a.tif", bytes.clone()).await.unwrap();
        crate::meta_read::read(&Store::Dal(op), "a.tif", bytes.len() as u64).await.unwrap()
    });
    let m = read_page(&read, "a.tif", None, 290).unwrap();
    assert_eq!((camera(&m), m.page()), ("Camera 90", Some((290, 300))));
}

/// Audit N15.2: a TIFF of more pages than sub-directories are followed (256) is not read whole for
/// its details where a read costs little (a disk, a phone). R35.1: nor one whose pages have the tables of
/// their strips before their directory.
#[test]
fn many_pages_do_not_read_the_whole_file() {
    // Made by hand: each page its strips of zeros, the tables of their addresses and lengths when
    // there are more than one, then its directory.
    const STRIP: usize = 150_000;
    for strips in [1, 2] {
        let tables = if strips == 1 { 0 } else { 2 * 4 * strips };
        let mut bytes = b"II*\0".to_vec();
        bytes.extend((8 + (STRIP * strips + tables) as u32).to_le_bytes());
        for n in 0..300u32 {
            let strip = bytes.len() as u32;
            bytes.resize(bytes.len() + STRIP * strips, 0);
            let table = bytes.len() as u32;
            if strips > 1 {
                (0..strips as u32).for_each(|s| bytes.extend((strip + s * STRIP as u32).to_le_bytes()));
                (0..strips).for_each(|_| bytes.extend((STRIP as u32).to_le_bytes()));
            }
            let (at, lengths) = if strips == 1 { (strip, STRIP as u32) } else { (table, table + 4 * strips as u32) };
            bytes.extend(4u16.to_le_bytes());
            for (tag, count, value) in [(256u16, 1, 500), (257, 1, 300 * strips as u32), (273, strips as u32, at), (279, strips as u32, lengths)] {
                bytes.extend([&tag.to_le_bytes()[..], &4u16.to_le_bytes(), &count.to_le_bytes(), &value.to_le_bytes()].concat());
            }
            let next = if n == 299 { 0 } else { bytes.len() + 4 + STRIP * strips + tables };
            bytes.extend((next as u32).to_le_bytes());
        }
        read_in_pieces(&bytes, &format!("{strips} strips a page"));
    }
}

/// The details of the TIFF `bytes`, of 300 pages, read from a disk: less than half of it, all of it from a server.
fn read_in_pieces(bytes: &[u8], what: &str) {
    let dir = std::env::temp_dir().join(format!("eyecansee-many-pages-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.tif"), bytes).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let far = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
    rt.block_on(far.write("a.tif", bytes.to_vec())).unwrap();
    let far = Store::Dal(far);
    let asked = |store: &Store| {
        crate::source::BYTES_READ.with(|n| n.set(0));
        let read = rt.block_on(crate::meta_read::read(store, "a.tif", bytes.len() as u64)).unwrap();
        assert_eq!(crate::tiff_file::count(&read, "a.tif"), Some(300));
        crate::source::BYTES_READ.with(std::cell::Cell::get)
    };
    let (near, far) = (asked(&store), asked(&far));
    std::fs::remove_dir_all(&dir).unwrap();
    let len = bytes.len() as u64;
    println!("{what}: {near} bytes read of {len} on a disk, {far} on a server");
    assert!(near < len / 2, "{what}: {near} bytes read of {len}");
    // On a server so many reads, one after the other, take longer than the file whole.
    assert!(far >= len, "{what}: {far} bytes read of {len}");
}

/// The TIFF `bytes` with the directory of its second page moved further than the start read.
fn far(bytes: &[u8]) -> Vec<u8> {
    let second = crate::tiff_file::pages(&mut std::io::Cursor::new(bytes)).unwrap().list[1].at as u32;
    let link = bytes.windows(4).rposition(|w| w == second.to_le_bytes()).unwrap();
    let mut out = bytes.to_vec();
    out.resize(600_000, 0);
    out[link..link + 4].copy_from_slice(&600_000u32.to_le_bytes());
    out.extend_from_slice(&bytes[second as usize..]);
    assert_eq!(crate::tiff_file::count(&out, "a.tif"), Some(2));
    out
}

/// The number of pages costs no whole read: on this computer the directories, elsewhere the start
/// of the file, and only when the details kept have none; one page is not "not counted".
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn pages_counted_without_reading_the_file() {
    if own_folder("loader::meta::tests::pages_counted_without_reading_the_file") {
        return;
    }
    let small = tiff(&[(40, 10), (60, 20)]);
    // Its second page is after the start read.
    let far = far(&small);
    let one = tiff(&[(40, 10)]);
    assert_eq!(crate::thumb_details::pages_in(&small, "a.tif"), Some(2));
    assert_eq!(crate::thumb_details::pages_in(&one, "a.tif"), Some(1));
    assert_eq!(crate::thumb_details::pages_in(&far[..256 * 1024], "a.tif"), None, "not all there");
    assert_eq!(crate::thumb_details::pages_in(b"\x89PNG", "a.png"), None);
    let dir = folder("pages-counted", &[]);
    let base = format!("test-pages-counted-{}/", std::process::id());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let memory = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let disk = opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap();
        for (op, place, wanted) in [(memory, "a server", [Some(2), None, Some(1)]), (disk, "this computer", [Some(2), Some(2), Some(1)])] {
            for (name, bytes, wanted) in [("small.tif", &small, wanted[0]), ("far.tif", &far, wanted[1]), ("one.tif", &one, wanted[2])] {
                op.write(name, bytes.clone()).await.unwrap();
                let file = File { path: name.into(), size: bytes.len() as u64, modified: String::new() };
                let base = format!("{base}{place}/");
                // As a version before #439 kept them.
                let old = Info { pixels: Some([3, 2]), ..Info::default() };
                thumbcache::save_info(&base, &file, &old);
                assert!(thumbcache::written(crate::test_wait::limit(60)));
                crate::source::BYTES_READ.with(|n| n.set(0));
                let store = Store::Dal(op.clone());
                let info = crate::thumb_queue::file_info(&store, &base, &file, Read::No).await;
                assert_eq!(info, Some(Info { pages: wanted, ..old }), "{name}, {place}");
                assert!(crate::source::BYTES_READ.with(std::cell::Cell::get) <= 256 * 1024, "{name}, {place}: read whole");
                assert!(thumbcache::written(crate::test_wait::limit(60)));
                assert_eq!(thumbcache::load_info(&base, &file).unwrap().pages, wanted, "kept");
            }
        }
        // Nothing kept, and no line to write: nothing read.
        let file = File { path: "none.tif".into(), size: 1, modified: String::new() };
        let store = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        assert_eq!(crate::thumb_queue::file_info(&store, &base, &file, Read::No).await, None);
    });
}

/// The details view (#449) never reads a file whole for its size in pixels: not one whose thumbnail
/// is there and its details are not, when its start does not say; under the thumbnails it is read.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn details_view_never_reads_a_file_whole() {
    if own_folder("loader::meta::tests::details_view_never_reads_a_file_whole") {
        return;
    }
    // Its first directory, with the size, after the start read.
    let mut far = tiff(&[(40, 10)]);
    let first = u32::from_le_bytes(far[4..8].try_into().unwrap()) as usize;
    let directory = far[first..].to_vec();
    far.resize(600_000, 0);
    far[4..8].copy_from_slice(&600_000u32.to_le_bytes());
    far.extend_from_slice(&directory);
    let near = tiff(&[(40, 10)]);
    let base = format!("test-details-view-{}/", std::process::id());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let op = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        for (name, bytes, start) in [("far.tif", &far, false), ("near.tif", &near, true)] {
            op.write(name, bytes.clone()).await.unwrap();
            let file = File { path: name.into(), size: bytes.len() as u64, modified: String::new() };
            thumbcache::save(&base, &file, &image::DynamicImage::new_rgb8(40, 20));
            assert!(thumbcache::written(crate::test_wait::limit(60)));
            let store = Store::Dal(op.clone());
            crate::source::BYTES_READ.with(|n| n.set(0));
            let info = crate::thumb_queue::file_info(&store, &base, &file, Read::Start).await;
            assert_eq!(info.and_then(|i| i.pixels).is_some(), start, "{name}");
            assert!(crate::source::BYTES_READ.with(std::cell::Cell::get) <= 256 * 1024, "{name}: read whole");
            let info = crate::thumb_queue::file_info(&store, &base, &file, Read::Whole).await;
            assert!(info.and_then(|i| i.pixels).is_some(), "{name}: not read under the thumbnails");
        }
    });
}

/// In the app: the number on the thumbnail of the TIFF of three pages, and not on the others,
/// also with nothing written under the thumbnails; the panel has the data of the page the viewer
/// showed last.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_grid_and_the_panel_say_the_pages() {
    if own_folder("loader::meta::tests::the_grid_and_the_panel_say_the_pages") {
        return;
    }
    let dir = folder("pages-in-the-grid", &[]);
    std::fs::write(dir.join("a.tif"), tiff(&[(400, 10), (600, 20), (800, 30)])).unwrap();
    std::fs::write(dir.join("b.tif"), tiff(&[(400, 10)])).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    let lines = &mut h.app.settings.thumb_details;
    (lines.pixels, lines.size, lines.date, lines.duration, lines.drawing) = (false, false, false, false, false);
    h.until(|a| a.files().len() == 2 && a.files().iter().all(|f| a.pages_known(f).is_some()), "the pages counted");
    h.frame(Vec::new());
    let (a, b) = (h.app.files()[0].clone(), h.app.files()[1].clone());
    assert_eq!((h.app.pages_known(&a), h.app.pages_known(&b)), (Some(3), Some(1)));
    let numbers = |h: &Harness| h.painted.iter().filter(|(t, _)| t.trim() == "3" || t.trim() == "1").map(|(t, r)| (t.clone(), *r)).collect::<Vec<_>>();
    let marks = numbers(&h);
    assert_eq!(marks.len(), 1, "{marks:?}");
    // At the bottom right of the picture.
    let id = h.app.thumbs[&0].as_ref().unwrap().id();
    let mut picture = h.shapes.iter().filter_map(|s| match s {
        Shape::Rect(r) if r.brush.as_ref().is_some_and(|b| b.fill_texture_id == id) => Some(r.rect),
        Shape::Mesh(m) if m.texture_id == id => Some(m.calc_bounds()),
        _ => None,
    });
    let picture = picture.next_back().expect("the thumbnail");
    let mark = marks[0].1;
    assert!(picture.contains_rect(mark) && picture.right() - mark.right() < 16.0 && picture.bottom() - mark.bottom() < 16.0, "{mark:?} in {picture:?}");

    // The panel: the first page, then the one shown in the viewer.
    let page = |a: &crate::App| match &a.meta {
        Some((0, Ok(Some(m)))) => m.page().map(|p| (p, camera(m).to_string())),
        _ => None,
    };
    (h.app.selected, h.app.cursor) = (0, true);
    h.until(|a| page(a) == Some(((0, 3), "Camera 10".into())), "the details of the first page");
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0) && a.frames.read.contains_key(&a.files()[0].path), "the pages read");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    h.key(Key::Escape);
    h.until(|a| page(a) == Some(((2, 3), "Camera 30".into())), "the details of the third page");
    h.frame(Vec::new());
    let said = h.app.i18n.t_args("meta-pages-of", &[("total", "3"), ("n", "3")]);
    assert!(h.visible(&said), "in the File box");
}
