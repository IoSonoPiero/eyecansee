//! A TIFF of several pages turned and written over itself (#439): the page shown or all of them, on
//! this computer and on a phone, whatever the file is called. The files are made here.

use super::in_pages;
use crate::replace::{replace, turned};
use crate::source::{Deletion, Error, Store};
use crate::tiff_file::tests::{blocks, decoded, document, one_with_thumbnail, plain, tags};
use crate::transform::{Op, Turn};

fn cw() -> Turn {
    Turn::default().then(Op::Cw)
}

/// Every page of `after` is the one of `before`, its data byte for byte and its tags but the
/// orientation; turned by `turn` the page `only`, or all of them.
pub(crate) fn assert_turned(before: &[u8], after: &[u8], turn: Turn, only: Option<usize>) {
    let count = crate::tiff_file::count(before, "a.tif").unwrap();
    assert_eq!(crate::tiff_file::count(after, "a.tif"), Some(count), "pages");
    for page in 0..count {
        assert!(blocks(after, page) == blocks(before, page), "the data of page {page}");
        let but = |bytes: &[u8]| tags(bytes, page).into_iter().filter(|t| ![273, 274].contains(&t.0)).collect::<Vec<_>>();
        assert_eq!(but(after), but(before), "the tags of page {page}");
        let mut shown = decoded(before, page);
        if only.is_none_or(|only| only == page) {
            turn.apply(&mut shown);
        }
        assert!(decoded(after, page) == shown, "page {page} turned {turn:?}");
    }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// What Save does with the file `path` of `op`.
fn saved(op: &Store, path: &str, turn: Turn, only: Option<usize>) -> Result<(), Error> {
    rt().block_on(async {
        let (data, lossy) = turned(op, path, (turn, only), false).await?;
        assert!(!lossy, "nothing is compressed again");
        replace(op, path, data, Deletion::Permanent).await
    })
}

/// A folder of its own with `bytes` in the file `name`.
fn on_disk(folder: &str, name: &str, bytes: &[u8]) -> (std::path::PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-turn-pages-{folder}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, op)
}

/// Turned by its pages: what is a TIFF of several pages, or of one with something beside it, under
/// any name. Not a plain one, not another format, not a RAW photo; and what asks whether the file
/// can be written again as one picture is still told no.
#[test]
fn which_files_are_turned_by_their_pages() {
    for bytes in [document(true), document(false), one_with_thumbnail(), crate::inside::tests::pages()] {
        assert!(["a.tif", "a.jpg", "a.heic"].iter().all(|name| in_pages(&bytes, name)));
        assert!(!crate::save_back::can_turn_in_place(&bytes, "a.tif"));
        assert!(!in_pages(&bytes, "a.nef"), "a TIFF called as a RAW is taken for one");
    }
    for bytes in [crate::inside::tests::still(image::ImageFormat::Tiff), crate::inside::tests::gif()] {
        assert!(!in_pages(&bytes, "a.tif"));
    }
}

/// Every flip and turn over the orientation each page has, of one page and of all: the others, and
/// the data of all, as they were; also under the name of a JPEG.
#[test]
fn pages_turned_and_the_others_kept() {
    let turns = [cw(), Turn::default().then(Op::Half), Turn::default().then(Op::Ccw), Turn::default().then(Op::FlipH), Turn::default().then(Op::FlipV)];
    for (little, name) in [(true, "scan.tif"), (false, "scan.jpg")] {
        let before = document(little);
        for turn in turns {
            for only in [None, Some(0), Some(1), Some(2), Some(3)] {
                let (dir, op) = on_disk("each", name, &before);
                saved(&op, name, turn, only).unwrap();
                assert_turned(&before, &std::fs::read(dir.join(name)).unwrap(), turn, only);
                assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left beside it");
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }
    }
}

/// A page with its thumbnail beside it, refused before (#439): both turned.
#[test]
fn one_page_with_its_thumbnail() {
    let before = one_with_thumbnail();
    let (dir, op) = on_disk("thumbnail", "photo.tif", &before);
    saved(&op, "photo.tif", cw(), Some(0)).unwrap();
    let after = std::fs::read(dir.join("photo.tif")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_turned(&before, &after, cw(), None);
    let beside = |bytes: &[u8]| crate::tiff_file::pages(&mut std::io::Cursor::new(bytes)).unwrap().list[0].beside.len();
    assert_eq!((beside(&before), beside(&after)), (1, 1), "the thumbnail");
}

/// TIFF1: a TIFF of one plain picture, turned over itself from the viewer and the grid, is not
/// compressed again either: a fax stays a fax, a CMYK picture CMYK, with every tag but the
/// orientation. Also copied turned by Convert and by the editor, in its own format.
#[test]
fn plain_ones_are_not_compressed_again() {
    let turns = [cw(), Turn::default().then(Op::Half), Turn::default().then(Op::FlipH)];
    // The XMP says the new orientation as the tag does: looked at apart.
    let but_xmp = |before: &[u8], after: &[u8], turn: Turn| {
        let flat = |bytes: &[u8]| {
            let at = crate::binary::find(bytes, b"tiff:Orientation=").unwrap() + 18;
            let mut b = bytes.to_vec();
            b[at] = b'0';
            b
        };
        assert_turned(&flat(before), &flat(after), turn, None);
        let xmp = crate::meta_write::read(after, None).xmp.unwrap();
        let own = Turn::from_orientation(image::metadata::Orientation::Rotate90);
        let says = format!(r#"tiff:Orientation="{}""#, turn.after(own).orientation());
        assert!(String::from_utf8(xmp).unwrap().contains(&says), "{says}");
    };
    for (little, (what, before)) in [true, false].into_iter().flat_map(|l| plain(l).into_iter().map(move |p| (l, p))) {
        assert!(!in_pages(&before, "a.tif") && crate::save_back::can_turn_in_place(&before, "a.tif"), "{what}");
        for turn in turns {
            println!("{what}, little {little}, {turn:?}");
            for only in [Some(0), None] {
                let (dir, op) = on_disk("plain", "a.tif", &before);
                saved(&op, "a.tif", turn, only).unwrap();
                but_xmp(&before, &std::fs::read(dir.join("a.tif")).unwrap(), turn);
                std::fs::remove_dir_all(&dir).unwrap();
            }
            let job = crate::batch::Job { format: None, turn, ..Default::default() };
            but_xmp(&before, &crate::batch::convert(&before, "a.tif", &job).unwrap().1, turn);
            let image = crate::decode::decode_full(&before, "a.tif").unwrap();
            let (w, h) = if turn.sideways() { (image.height(), image.width()) } else { (image.width(), image.height()) };
            let doc = crate::edit::doc::Doc { turn, ..crate::edit::doc::Doc::new(w, h, None) };
            let original = crate::encode::Original::with_meta_of(image, &before, "a.tif");
            let made = crate::edit::save::save_keeping(&doc, &original, &before, "a.tif", &crate::decode::usvg_options(), crate::meta_strip::Keep::All).unwrap();
            but_xmp(&before, &made, turn);
        }
    }
}

/// As before for the plain TIFFs that are not turned so: one that does not decode is refused and
/// stays as it is; one with the tags of a panorama loses them once upside down (#188), which a new
/// orientation would leave there; one whose data cannot be moved (tables of an old JPEG) is
/// encoded again; the .xmp of a copy goes into it.
#[test]
fn plain_ones_turned_as_before() {
    let half = Turn::default().then(Op::Half);
    let grey = plain(true).remove(5).1;
    let broken = crate::batch::pages::tests::broken(grey.clone(), 0);
    let (dir, op) = on_disk("plain-broken", "a.tif", &broken);
    assert!(rt().block_on(turned(&op, "a.tif", (half, None), false)).is_err());
    assert!(std::fs::read(dir.join("a.tif")).unwrap() == broken);
    std::fs::remove_dir_all(&dir).unwrap();

    let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(32, 16, |x, y| image::Rgb([x as u8 * 7, y as u8 * 9, 90])));
    let tiff = |xmp: &str| {
        let xmp = format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" {xmp} xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:CreatorTool="Made up"/></rdf:RDF></x:xmpmeta>"#);
        crate::encode::tests::original_with(image.clone(), None, None, Some(xmp.into_bytes()), None).encode(&crate::encode::Options { format: crate::encode::Format::Tiff, ..Default::default() }).unwrap()
    };
    let xmp_of = |bytes: &[u8]| String::from_utf8(crate::meta_write::read(bytes, None).xmp.unwrap()).unwrap();
    let pano = tiff(r#"xmlns:GPano="http://ns.google.com/photos/1.0/panorama/" GPano:ProjectionType="equirectangular""#);
    assert!(xmp_of(&pano).contains("GPano:ProjectionType"));
    let (made, _) = crate::save_back::turned_file(&pano, "a.tif", half).unwrap();
    assert!(!xmp_of(&made).contains("GPano:") && xmp_of(&made).contains("Made up"), "{}", xmp_of(&made));

    let side = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="4"/></rdf:RDF></x:xmpmeta>"#;
    let (made, _) = crate::save_back::turned_file_beside(&tiff(""), "a.tif", half, Some(side)).unwrap();
    assert!(xmp_of(&made).contains("Rating"), "{}", xmp_of(&made));

    let mut want = image.clone();
    half.apply(&mut want);
    let old = crate::batch::pages::tests::unmovable(tiff(""), 0);
    assert_eq!(super::turned(&old, half, None).unwrap_err(), crate::tiff_file::Error::Unsupported(519));
    assert_eq!(crate::decode::decode_full(&crate::save_back::turned_file(&old, "a.tif", half).unwrap().0, "a.tif").unwrap(), want);
}

/// Nothing is decoded: a file whose first page alone would fill the memory asks nothing, also when
/// only its start was read.
#[test]
fn no_memory_asked() {
    let huge = {
        let mut v = document(true);
        let read = crate::tiff_file::pages(&mut std::io::Cursor::new(&v)).unwrap();
        // Its sides and its strip as long, in a fax: that no rows are missing is not known.
        let at = read.list[0].at as usize + 2;
        for (tag, value) in [(256u16, 60_000u32), (257, 60_000), (278, 60_000), (259, 4)] {
            let e = (0..).map(|n| at + 12 * n).find(|e| v[*e..e + 2] == tag.to_le_bytes()).unwrap();
            v[e + 8..e + 12].copy_from_slice(&value.to_le_bytes());
        }
        v
    };
    let (dir, op) = on_disk("huge", "scan.tif", &huge);
    let made = rt().block_on(turned(&op, "scan.tif", (cw(), None), false));
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(made.is_ok(), "{:?}", made.err());
}

/// A file cut, whose pages are not all there, and a page that is not there: the error says so, the
/// file stays as it is.
#[test]
fn cut_files_left_as_they_are() {
    let whole = document(true);
    let read = crate::tiff_file::pages(&mut std::io::Cursor::new(&whole)).unwrap();
    let cut = whole[..read.list[3].at as usize].to_vec();
    for (bytes, only, error) in [(&cut, Some(0), "tiff-error-cut"), (&cut, None, "tiff-error-cut"), (&whole, Some(4), "tiff-error-no-such-page")] {
        let (dir, op) = on_disk("cut", "scan.tif", bytes);
        assert_eq!(saved(&op, "scan.tif", cw(), only).map_err(|e| e.0), Err(error));
        assert!(std::fs::read(dir.join("scan.tif")).unwrap() == *bytes);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The new file cannot be written (a folder without the permission): the original stays.
#[cfg(unix)]
#[test]
fn not_written_leaves_the_original() {
    use std::os::unix::fs::PermissionsExt;
    // Not as root, who writes anyway (the CI's container).
    // SAFETY: geteuid has no failure and no side effects.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let before = document(true);
    for (only, name) in [(Some(2), "scan.tif"), (None, "scan.jpg")] {
        let (dir, op) = on_disk("closed", name, &before);
        let allow = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
        allow(0o555);
        let r = saved(&op, name, cw(), only);
        allow(0o755);
        assert!(r.is_err_and(|e| e.0 != crate::loader::SKIPPED), "refused before writing");
        assert!(std::fs::read(dir.join(name)).unwrap() == before && std::fs::read_dir(&dir).unwrap().count() == 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The same on mtp-rs's virtual phone.
#[test]
fn turned_on_a_phone() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = document(false);
    let (root, _) = on_disk("phone", "scan.tif", &before);
    let serial = format!("eyecansee-test-turn-pages-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let r = saved(&phone, "Internal storage/scan.tif", cw(), Some(1));
    drop(phone);
    unregister_virtual_device(device.location_id);
    let after = std::fs::read(root.join("scan.tif"));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(r, Ok(()));
    assert_turned(&before, &after.unwrap(), cw(), Some(1));
}
