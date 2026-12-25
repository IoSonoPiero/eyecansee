//! Pictures converted into a folder of a USB stick: the bar moves while they are written, and Cancel
//! stops the one under way (CONFOT).

use std::path::PathBuf;
use std::sync::Mutex;

use super::*;
use crate::encode::{Options, Original, TiffCompression};

/// 17.6 MB, not compressed: Cancel at the first wait (8 MiB) comes long before the last piece.
const SIDES: (u32, u32) = (2800, 2100);

/// Not compressed, so that the files are as large as their pixels.
fn job(format: Format) -> Job {
    Job { format: Some(format), options: Options { format, tiff: TiffCompression::None, ..Options::default() }, ..Job::default() }
}

/// A made-up picture, all of one grey.
fn picture(format: Format, grey: u8) -> Vec<u8> {
    let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(SIDES.0, SIDES.1, image::Rgb([grey; 3])));
    Original::with_exif(image, None).encode(&job(format).options).unwrap()
}

/// What a work did: the bar and the names on the stick at each wait there, the names left, and `p`.
struct Done {
    seen: Vec<(u32, Vec<String>)>,
    left: Vec<String>,
    p: Arc<Progress>,
}

impl Done {
    /// Done, saved, and that nothing is said to have failed.
    fn counts(&self) -> (usize, usize) {
        assert_eq!(*self.p.failed.lock().unwrap(), []);
        assert_eq!(*self.p.pages_left_out.lock().unwrap(), []);
        (self.p.done.load(Ordering::Relaxed), self.p.saved.lock().unwrap().len())
    }
}

/// `job` on the file `name` of `bytes`, into a folder taken for a USB stick, cancelled at the wait
/// `cancel` (from 1; 0, never).
fn worked(name: &str, bytes: &[u8], job: &Job, cancel: usize) -> Done {
    static NTH: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!("eyecansee-confot-{}-{}", NTH.fetch_add(1, Ordering::Relaxed), std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("stick")).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
    // As OpenDAL makes its root: on Windows "\\\\?\\C:\\…", which does not start with "C:\\…".
    let stick = dir.canonicalize().unwrap().join("stick");
    crate::stick::pretend::plug(&stick);
    let names = {
        let stick = stick.clone();
        move || {
            let mut names: Vec<String> = std::fs::read_dir(&stick).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }
    };
    let (p, seen) = (Arc::new(Progress::default()), Arc::new(Mutex::new(Vec::new())));
    let (at, s, n) = (p.clone(), seen.clone(), names.clone());
    crate::stick::pretend::at_waits(&stick, move || {
        let mut seen = s.lock().unwrap();
        seen.push((at.part.load(Ordering::Relaxed), n()));
        if seen.len() == cancel {
            at.cancel.store(true, Ordering::Relaxed);
        }
    });
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let to = Dest { op: op.clone(), dir: "stick/".into(), create: false, home: false };
    tokio::runtime::Runtime::new().unwrap().block_on(run(&op, vec![name.into()], to, job.clone(), p.clone()));
    assert!(std::fs::read(dir.join(name)).unwrap() == bytes, "the original changed");
    let left = names();
    for name in left.iter().filter(|_| cancel == 0) {
        assert!(crate::decode::decode_full(&std::fs::read(stick.join(name)).unwrap(), name).is_ok(), "{name} not whole");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    Done { seen: std::mem::take(&mut *seen.lock().unwrap()), left, p }
}

/// CONFOT (25/12): a picture of 90 MB for a slow stick was written in one go, with one wait for all
/// of it: the bar stood at 0 for 19 s, and Cancel did nothing until its end. In pieces, at the first
/// wait the bar has moved, and Cancel leaves nothing of it there: neither saved nor failed.
#[test]
fn a_picture_reaches_the_stick_in_pieces_and_cancel_stops_it() {
    let bytes = picture(Format::Bmp, 90);
    let stopped = worked("p.bmp", &bytes, &job(Format::Tiff), 1);
    let [(part, there)] = &stopped.seen[..] else { panic!("written on after Cancel: {:?}", stopped.seen) };
    assert!((1..1000).contains(part), "the bar at the first wait: {part}");
    assert!(there.len() == 1 && crate::trash::is_paste(&there[0]), "there at the first wait: {there:?}");
    assert_eq!((stopped.counts(), &stopped.left[..]), ((0, 0), &[][..]));
    let whole = worked("p.bmp", &bytes, &job(Format::Tiff), 0);
    assert_eq!((whole.counts(), &whole.left[..]), ((1, 1), &["p.tif".to_string()][..]));
    assert_eq!(whole.seen.len(), 2, "a wait every 8 MiB");
    assert!(whole.seen[0].0 < whole.seen[1].0, "the bar: {:?}", whole.seen);
}

/// The pages of a TIFF: in one new TIFF, whose writing is the second half of the bar, and each in a
/// file of its own, where Cancel at the second page leaves the first, whole.
#[test]
fn the_pages_of_a_tiff_do_the_same() {
    let bytes = crate::tiff_file::rewrite::join(&[picture(Format::Tiff, 90), picture(Format::Tiff, 180)]).unwrap();
    let one = worked("p.tif", &bytes, &job(Format::Tiff), 1);
    assert_eq!((one.seen.len(), one.counts(), &one.left[..]), (1, (0, 0), &[][..]), "{:?}", one.seen);
    assert!((500..1000).contains(&one.seen[0].0), "the bar at the first wait: {}", one.seen[0].0);
    // Two waits for each page: the third is of the second page.
    let each = worked("p.tif", &bytes, &job(Format::Bmp), 3);
    assert_eq!((each.seen.len(), each.counts(), &each.left[..]), (3, (0, 1), &["p (page 1).bmp".to_string()][..]), "{:?}", each.seen);
    assert_eq!(each.p.page_files.load(Ordering::Relaxed), 1);
    let parts: Vec<u32> = each.seen.iter().map(|s| s.0).collect();
    assert!(parts.is_sorted() && parts[0] > 0 && parts[1] < 500 && parts[2] > 500, "the bar: {parts:?}");
}
