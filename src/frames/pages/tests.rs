use std::cell::Cell;
use std::io::Cursor;

use eframe::egui::Color32;
use tiff::encoder::{TiffEncoder, colortype};
use tiff::tags::Tag;

use super::*;
use crate::frames::picture;

/// A made-up TIFF: for each page its size and its grey.
pub(crate) fn tiff_pages(pages: &[(u32, u32, u8)]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut enc = TiffEncoder::new(&mut out).unwrap();
    for &(w, h, v) in pages {
        enc.write_image::<colortype::RGB8>(w, h, &vec![v; (w * h * 3) as usize]).unwrap();
    }
    out.into_inner()
}

fn pages(bytes: Vec<u8>) -> Pages {
    Pages::new("made-up/", "scan.tif", bytes).unwrap_or_else(|_| panic!("not pages"))
}

/// The pages near `n` read here, as the thread of the viewer does.
fn read(p: &Pages, n: usize) {
    p.show(n);
    if p.start() {
        p.read_near(|| true, || {});
    }
}

/// The grey of the page `n` held.
fn grey(p: &Pages, n: usize) -> Option<u8> {
    p.get(n).map(|r| r.unwrap().image.pixels()[0].r())
}

fn held(p: &Pages) -> Vec<usize> {
    let mut held: Vec<usize> = p.held.lock().unwrap().pages.keys().copied().collect();
    held.sort_unstable();
    held
}

/// Where the data of the page `n` start, for a file of `tiff_pages`: the tag StripOffsets, by the
/// decoder.
fn data(bytes: &[u8], n: usize) -> usize {
    let mut d = tiff::decoder::Decoder::new(Cursor::new(bytes)).unwrap();
    (0..n).for_each(|_| d.next_image().unwrap());
    d.get_tag_u64_vec(Tag::StripOffsets).unwrap()[0] as usize
}

#[test]
fn each_page_decoded_from_one_copy_of_the_file() {
    let p = pages(tiff_pages(&[(4, 3, 10), (5, 2, 200), (2, 2, 90)]));
    assert_eq!((p.len(), p.cut), (3, false));
    assert_eq!(p.decode(1, false).unwrap().resolution(), [5, 2]);
    read(&p, 2);
    assert_eq!(p.get(2).unwrap().unwrap().image.pixels()[0], Color32::from_gray(90));
    assert_eq!((grey(&p, 0), grey(&p, 1)), (Some(10), Some(200)));
    // One page, and a RAW photo, a TIFF inside: not pages, the bytes given back.
    assert!(Pages::new("made-up/", "one.tiff", tiff_pages(&[(4, 3, 10)])).is_err_and(|b| !b.is_empty()));
    assert!(Pages::new("made-up/", "raw.dng", tiff_pages(&[(4, 3, 10); 2])).is_err());
}

/// A small copy or a mask in a directory of its own is not a page, in the viewer as in the print
/// (#439): one picture with its small copy is no sequence.
#[test]
fn small_copies_and_masks_are_not_pages() {
    let bytes = |kinds: &[u32]| {
        let mut out = Cursor::new(Vec::new());
        let mut enc = TiffEncoder::new(&mut out).unwrap();
        for (n, kind) in kinds.iter().enumerate() {
            let mut image = enc.new_image::<colortype::Gray8>(4, 3).unwrap();
            image.encoder().write_tag(Tag::NewSubfileType, *kind).unwrap();
            image.write_data(&[50 * n as u8; 12]).unwrap();
        }
        out.into_inner()
    };
    assert!(Pages::new("made-up/", "a.tif", bytes(&[0, 1, 4])).is_err());
    let p = pages(bytes(&[0, 1, 2, 4, 0]));
    read(&p, 1);
    assert_eq!((0..3).map(|n| grey(&p, n)).collect::<Vec<_>>(), [Some(0), Some(100), Some(200)]);
    let two = bytes(&[0, 1, 0]);
    let (second, _) = picture(&two, "a.tif", 1, false).unwrap();
    assert_eq!(second.to_luma8().as_raw(), &[100; 12], "Save as… of page 2");
}

/// #439: beyond 1000 pages, or 256 MB decoded, only the first page was shown. Now all of them, and
/// only those near the one shown are held, each decoded as it comes near.
#[test]
fn thousands_of_pages_and_only_those_near_held() {
    let p = pages(tiff_pages(&(0..3000).map(|n| (1, 1, (n % 251) as u8)).collect::<Vec<_>>()));
    assert_eq!(p.len(), 3000);
    for (at, near) in [(0, vec![0, 1, 2]), (2500, vec![2498, 2499, 2500, 2501, 2502]), (2999, vec![2997, 2998, 2999])] {
        read(&p, at);
        assert_eq!(held(&p), near);
        assert_eq!(grey(&p, at), Some((at % 251) as u8));
    }
    p.rest();
    assert!(held(&p).is_empty() && !p.start(), "pages of a file not shown kept, or read");
}

/// The pages held stay within the ceiling, the one shown aside: here room for three of 64 × 64,
/// with their halved copies none (smaller than `mipmap::SMALLEST_PICTURE`).
#[test]
fn pages_held_within_the_ceiling() {
    const ONE: usize = 64 * 64 * 4;
    let mut p = pages(tiff_pages(&[(64, 64, 10); 9]));
    p.cap = 3 * ONE;
    let mut decoded = 0;
    for (at, near) in [(4, vec![3, 4, 5]), (5, vec![4, 5, 6]), (8, vec![6, 7, 8])] {
        p.show(at);
        assert!(p.start());
        let count = Cell::new(0);
        p.read_near(|| true, || count.set(count.get() + 1));
        decoded += count.get();
        assert_eq!(held(&p), near, "at {at}");
    }
    assert!(decoded <= 8, "{decoded} pages decoded: some over and over");
    // Less than one: the one shown all the same.
    p.cap = 1;
    read(&p, 1);
    assert_eq!(held(&p), [1]);
    // The pages near of another size: looked at once, not again at every frame.
    let mut p = pages(tiff_pages(&[(64, 64, 10), (200, 200, 20), (64, 64, 30)]));
    p.cap = 2 * ONE;
    read(&p, 0);
    assert_eq!(held(&p), [0]);
    assert!(!p.start(), "the large page asked for again");
}

/// The page asked for while others are read comes first, also when the viewer jumps far.
#[test]
fn the_page_shown_is_read_first() {
    let p = pages(tiff_pages(&(0..60).map(|n| (2, 2, n)).collect::<Vec<_>>()));
    p.show(0);
    assert!(p.start() && !p.start(), "two threads for the same pages");
    let came = Cell::new(0);
    p.read_near(
        || true,
        || {
            came.set(came.get() + 1);
            match came.get() {
                1 => {
                    assert_eq!(held(&p), [0]);
                    p.show(50);
                }
                2 => assert!(grey(&p, 50).is_some(), "not the page jumped to: {:?}", held(&p)),
                _ => {}
            }
        },
    );
    assert_eq!(held(&p), [48, 49, 50, 51, 52]);
    // The viewer gone: the thread stops.
    p.show(20);
    assert!(p.start());
    p.read_near(|| false, || panic!("read for nobody"));
    p.show(20);
    assert!(p.start(), "a thread ended is not counted as one at it");
}

/// #439: a page that cannot be read is an error in its place; the others are read. Here the second
/// of four asks for a compression that does not exist, and the first of another file.
#[test]
fn a_page_broken_leaves_the_others() {
    let whole = tiff_pages(&[(4, 3, 10), (4, 3, 20), (4, 3, 30), (4, 3, 40)]);
    for broken in [1, 0] {
        let mut bytes = whole.clone();
        spoil(&mut bytes, broken);
        let p = pages(bytes);
        read(&p, 2);
        assert_eq!((p.len(), p.cut), (4, false));
        let read: Vec<bool> = (0..4).map(|n| p.get(n).unwrap().is_ok()).collect();
        assert_eq!(read, (0..4).map(|n| n != broken).collect::<Vec<_>>());
    }
}

/// The page `n` of a file of `tiff_pages` written with a compression no reader knows.
pub(crate) fn spoil(bytes: &mut [u8], n: usize) {
    let at = crate::tiff_file::pages(&mut Cursor::new(&*bytes)).unwrap().list[n].at as usize;
    let entries = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let e = (0..entries).map(|e| at + 2 + 12 * e).find(|&e| bytes[e..e + 2] == 259u16.to_le_bytes()).expect("Compression");
    bytes[e + 8..e + 10].copy_from_slice(&64999u16.to_le_bytes());
}

/// A file cut short: the pages that are there, and it says so. Cut before the second page there is
/// one page left: a picture as any other.
#[test]
fn a_file_cut_short_gives_its_pages() {
    let whole = tiff_pages(&[(4, 3, 10), (4, 3, 20), (4, 3, 30), (4, 3, 40)]);
    let at = |n: usize| crate::tiff_file::pages(&mut Cursor::new(&whole)).unwrap().list[n].at as usize;
    let p = pages(whole[..at(3) + 4].to_vec());
    assert_eq!((p.len(), p.cut), (3, true));
    read(&p, 1);
    assert_eq!((0..3).map(|n| grey(&p, n)).collect::<Vec<_>>(), [Some(10), Some(20), Some(30)]);
    assert!(data(&whole, 3) < whole.len());
    assert!(Pages::new("made-up/", "a.tif", whole[..at(1) + 4].to_vec()).is_err());
}

/// The memory of every page is looked at, not only the first's: a small first page, then one that
/// says it is of 60000 × 60000 (its data are not there). Opened anyway it is tried.
#[test]
fn every_page_has_its_memory_looked_at() {
    let mut bytes = tiff_pages(&[(4, 3, 10), (4, 3, 20), (4, 3, 30)]);
    let at = crate::tiff_file::pages(&mut Cursor::new(&bytes)).unwrap().list[1].at as usize;
    let entries = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    for e in (0..entries).map(|e| at + 2 + 12 * e) {
        // ImageWidth, ImageLength and RowsPerStrip, as LONG.
        if [256u16, 257, 278].iter().any(|t| bytes[e..e + 2] == t.to_le_bytes()) {
            bytes[e + 2..e + 4].copy_from_slice(&4u16.to_le_bytes());
            bytes[e + 8..e + 12].copy_from_slice(&60000u32.to_le_bytes());
        }
    }
    let p = pages(bytes.clone());
    // 60000 × 60000 is past the ceiling of the pixels on any computer, or past half its memory.
    read(&p, 0);
    assert!(p.get(1).is_some_and(|r| r.is_err()) && grey(&p, 0) == Some(10) && grey(&p, 2) == Some(30));
    let need = |at| {
        let mut page = bytes.clone();
        crate::tiff_file::point_at(&mut page, p.offsets[at]).unwrap();
        crate::view_memory::estimate(&page, page.len() as u64, "scan.tif", Use::View).need
    };
    assert!(need(1) > 500 * need(0), "the estimate is the first page's: {} and {}", need(0), need(1));
    if crate::thumb_memory::over_half(need(1), crate::thumb_memory::ram()) {
        let e = p.get(1).unwrap().err().unwrap();
        assert!(crate::view_memory::need_of(&e).is_some(), "the page was decoded: {e}");
    }
}

/// The size of the file is asked by the window's thread while a page is decoded, which holds the
/// file: it is told at once (it waited for the page, the window still).
#[test]
fn the_size_does_not_wait_for_a_page() {
    let bytes = tiff_pages(&[(4, 3, 10), (4, 3, 20)]);
    let (size, p) = (bytes.len(), pages(bytes));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        let decoding = p.file.lock().unwrap();
        s.spawn(|| tx.send(p.file_size()));
        let told = rx.recv_timeout(std::time::Duration::from_secs(5));
        drop(decoding);
        assert_eq!(told, Ok(size));
    });
}
