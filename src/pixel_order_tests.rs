//! The order by resolution in the app without a screen (#449), on made-up folders and pictures.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::Key;

use crate::App;
use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::grid_list::tests::{click_title, details, names, row, titles};
use crate::settings::{Settings, SortBy};
use crate::thumb_details::{Info, version};

const TITLE: &str = "Risoluzione";

fn picture(dir: &Path, name: &str, w: u32, h: u32) {
    image::RgbImage::new(w, h).save(dir.join(name)).unwrap();
}

/// A folder of files that are no pictures, whatever their names.
fn without_a_size(name: &str, files: &[&str]) -> PathBuf {
    let dir = folder(name, &[]);
    for file in files {
        std::fs::write(dir.join(file), b"made up").unwrap();
    }
    dir
}

/// Two folders, pictures whose order by pixels is not that by name nor by either side, and two
/// files without a size (made-up contents).
fn mixed(name: &str) -> PathBuf {
    let dir = without_a_size(name, &["a-no-size.mp3", "z-no-size.jpg"]);
    for sub in ["Sea", "Lake"] {
        std::fs::create_dir(dir.join(sub)).unwrap();
    }
    for (name, w, h) in [("b.png", 300, 300), ("c.png", 1000, 10), ("d.png", 20, 500), ("e.png", 40, 30)] {
        picture(&dir, name, w, h);
    }
    dir
}

const UP: [&str; 8] = ["Lake", "Sea", "e.png", "c.png", "d.png", "b.png", "a-no-size.mp3", "z-no-size.jpg"];
const DOWN: [&str; 8] = ["Lake", "Sea", "b.png", "c.png", "d.png", "e.png", "a-no-size.mp3", "z-no-size.jpg"];
const BY_NAME: [&str; 8] = ["Lake", "Sea", "a-no-size.mp3", "b.png", "c.png", "d.png", "e.png", "z-no-size.jpg"];

/// Whether the order asked was made.
fn made(app: &App) -> bool {
    app.grid_shown.by_pixels.as_ref().is_some_and(|o| !o.waiting && !o.again) && app.listing_pending.is_empty()
}

fn click(h: &mut Harness) {
    click_title(h, TITLE);
    h.until(made, "the order by resolution");
    h.frame(Vec::new());
}

/// The first click ascending, the second the other way; without a size last both ways; the item
/// selected, the marks and the viewer stay on their files; the order chosen is not touched.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_title_sorts() {
    if own_folder("pixel_order::tests::the_title_sorts") {
        return;
    }
    let mut h = details(&mixed("pixels-title"));
    h.click(row(&h, 4, 100.0));
    let kept = h.app.item_path(h.app.selected);
    assert!(kept.as_ref().is_some_and(|p| p.ends_with("b.png")), "{kept:?}");
    h.app.marked = [3, 5].iter().filter_map(|i| h.app.item_path(*i)).collect();
    let marks = |h: &Harness| {
        let mut marked: Vec<String> = h.app.marked.iter().cloned().collect();
        marked.sort_unstable();
        marked
    };
    let marked = marks(&h);
    for (wanted, desc) in [(UP, false), (DOWN, true), (UP, false)] {
        click(&mut h);
        assert_eq!(names(&h.app), wanted, "descending {desc}");
        assert_eq!(h.app.item_path(h.app.selected), kept, "descending {desc}: another item selected");
        assert_eq!(marks(&h), marked, "descending {desc}: other files marked");
        assert_eq!((h.app.settings.sort_by, h.app.settings.sort_desc), (SortBy::Name, false), "the order chosen changed");
    }
    assert_eq!(Settings::load().sort_by, SortBy::Name);
    // The viewer goes through them in this order, and stays on its picture when they are sorted.
    h.app.activate(2);
    h.frame(Vec::new());
    h.key(Key::ArrowRight);
    let shown = |h: &Harness| h.app.viewing.map(|i| h.app.files()[i].path.rsplit('/').next().unwrap().to_string());
    assert_eq!(shown(&h).as_deref(), Some("c.png"), "after e.png in the viewer");
    h.app.act = Some(Act::SortPixels);
    h.frame(Vec::new());
    h.until(made, "the other way under the viewer");
    assert_eq!((names(&h.app), shown(&h).as_deref()), (DOWN.to_vec(), Some("c.png")));
}

/// The viewer goes past an encrypted file (#19) in this order too: which files it moves among is
/// kept by position (`Kinds::clear`), and the rows moved. Before the click the encrypted one is
/// the first by name, after it the last, as any file without a size.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_viewer_goes_past_the_encrypted() {
    if own_folder("pixel_order::tests::the_viewer_goes_past_the_encrypted") {
        return;
    }
    let dir = without_a_size("pixels-encrypted", &["a.png.age"]);
    for (name, side) in [("b.png", 30), ("c.png", 10), ("d.png", 20)] {
        picture(&dir, name, side, side);
    }
    let mut h = details(&dir);
    // The files the viewer moves among, in order.
    let among = |app: &App| {
        let set = app.viewer_set();
        (0..set.len()).map(|k| app.files()[set.get(k)].path.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(among(&h.app), ["b.png", "c.png", "d.png"], "by name");
    for (wanted, desc) in [(["c.png", "d.png", "b.png"], false), (["b.png", "d.png", "c.png"], true)] {
        click(&mut h);
        assert_eq!(names(&h.app)[3], "a.png.age", "descending {desc}");
        assert_eq!(among(&h.app), wanted, "descending {desc}");
    }
    // Under the viewer, with two marked: the same two, where they are now.
    h.app.marked = [0, 2].iter().filter_map(|i| h.app.item_path(*i)).collect();
    h.app.activate(0);
    h.frame(Vec::new());
    assert_eq!(among(&h.app), ["b.png", "c.png"], "the marked ones");
    h.app.act = Some(Act::SortPixels);
    h.frame(Vec::new());
    h.until(made, "the other way under the viewer");
    assert_eq!(among(&h.app), ["c.png", "b.png"], "the marked ones, the other way");
    h.app.set_sort(SortBy::Name, false);
    h.app.marked.clear();
    assert_eq!(among(&h.app), ["b.png", "c.png", "d.png"], "by name again");
}

/// Another title, or "Sort by" (the order it already shows too), leave the order by resolution;
/// so does another folder, whose return finds the order chosen; the reading stops.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn how_it_ends() {
    if own_folder("pixel_order::tests::how_it_ends") {
        return;
    }
    let mut h = details(&mixed("pixels-ends"));
    let find = |h: &Harness, text: &str, right: bool| {
        let mut all: Vec<_> = h.painted.iter().filter(|t| t.0 == text).map(|t| t.1.center()).collect();
        all.sort_by(|a, b| a.x.total_cmp(&b.x));
        if right { all.pop() } else { all.into_iter().next() }.unwrap_or_else(|| panic!("{text:?} not drawn"))
    };
    click(&mut h);
    click_title(&mut h, "Nome");
    assert!(h.app.grid_shown.by_pixels.is_none() && names(&h.app) == BY_NAME, "Name: ascending, as after any other column");
    click(&mut h);
    // The drop-down shows Name: Name chosen again in it.
    let (top, list) = (find(&h, "Nome", true), titles(&h)[0].1.bottom());
    assert!(top.y < list, "the drop-down is not where the test looks");
    h.click(top);
    (0..20).for_each(|_| h.frame(Vec::new()));
    let entry = h.painted.iter().filter(|t| t.0 == "Nome" && (t.1.center().x - top.x).abs() < 60.0 && t.1.top() > top.y).map(|t| t.1.center()).next().expect("no Name in the list open");
    h.click(entry);
    h.frame(Vec::new());
    assert!(h.app.grid_shown.by_pixels.is_none(), "Name chosen in the drop-down does nothing");
    assert_eq!((names(&h.app), h.app.settings.sort_desc), (BY_NAME.to_vec(), false));
    // Another folder and back.
    click(&mut h);
    let reading = Arc::downgrade(&h.app.grid_shown.by_pixels.as_ref().unwrap().asked);
    let (here, lake) = (h.app.dir.clone(), format!("{}Lake/", h.app.dir));
    h.app.set_dir(lake);
    assert_eq!(reading.strong_count(), 0, "the reading goes on in another folder");
    assert!(h.app.listings[&here].as_ref().unwrap().files[0].path.ends_with("a-no-size.mp3"), "the folder left still by resolution");
    h.app.set_dir(here);
    assert_eq!(names(&h.app), BY_NAME, "back in it");
}

/// What comes after the order moves no row, nor does the folder read again by itself; a click and
/// F5 make the order again with it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_moves_by_itself() {
    if own_folder("pixel_order::tests::nothing_moves_by_itself") {
        return;
    }
    let dir = mixed("pixels-late");
    let mut h = details(&dir);
    click(&mut h);
    // Its size comes late: the largest of all.
    let late = h.app.files().iter().find(|f| f.path.ends_with("z-no-size.jpg")).cloned().unwrap();
    let of = Arc::downgrade(&h.app.grid_shown.by_pixels.as_ref().unwrap().asked);
    h.app.on_pixels(&of, vec![(version(&late), Some(1_000_000))], true);
    assert_eq!(names(&h.app), UP, "a row moved by itself");
    h.app.relist(h.app.dir.clone());
    h.until(|a| a.listing_pending.is_empty(), "read again");
    assert_eq!(names(&h.app), UP, "a row moved with the folder read again");
    // A new file: last, by name, until the order is asked again; a renamed one keeps its place.
    picture(&dir, "a-new.png", 2, 2);
    h.until(|a| a.files().len() == 7, "the new file listed by itself");
    assert_eq!(names(&h.app)[2..], ["e.png", "c.png", "d.png", "b.png", "a-new.png", "a-no-size.mp3", "z-no-size.jpg"]);
    let old = h.app.files()[1].path.clone();
    std::fs::rename(format!("/{old}"), dir.join("y.png")).unwrap();
    h.app.renamed(&old, &old.replace("c.png", "y.png"));
    h.until(|a| a.listing_pending.is_empty() && a.files().iter().any(|f| f.path.ends_with("y.png")), "renamed");
    assert_eq!(names(&h.app)[2..6], ["e.png", "d.png", "y.png", "b.png"], "the renamed one lost its measure");
    // F5: the same way up, the new one and the late one in their places.
    h.key(Key::F5);
    h.until(|a| a.files().len() == 7 && made(a), "F5");
    let again = ["a-new.png", "e.png", "d.png", "y.png", "b.png", "z-no-size.jpg", "a-no-size.mp3"];
    assert_eq!(names(&h.app)[2..], again, "after F5");
    assert!(h.app.grid_shown.by_pixels.as_ref().is_some_and(|o| !o.desc));
    // An answer of an order asked before is not of this one.
    h.app.on_pixels(&of, vec![(version(&late), Some(1))], true);
    assert_eq!(names(&h.app)[2..], again);
    click(&mut h);
    assert_eq!(names(&h.app)[2..], ["z-no-size.jpg", "b.png", "d.png", "y.png", "e.png", "a-new.png", "a-no-size.mp3"], "the other way");
}

/// With the filter open, the files it hides are in order too when it closes; the folders go A-Z
/// also from the order by date.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn with_the_filter() {
    if own_folder("pixel_order::tests::with_the_filter") {
        return;
    }
    let dir = mixed("pixels-filter");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::open(dir.join("Sea")).unwrap().set_modified(old).unwrap();
    let mut h = details(&dir);
    h.app.set_sort(SortBy::Date, false);
    h.until(|a| a.listing_pending.is_empty(), "sorted by date");
    assert_eq!(names(&h.app)[..2], ["Sea", "Lake"]);
    h.key_with(Key::I, eframe::egui::Modifiers::COMMAND);
    h.frame(Vec::new());
    h.frame(vec![eframe::egui::Event::Text("png".into())]);
    h.frame(Vec::new());
    assert_eq!(h.app.files().len(), 4, "the filter");
    h.app.act = Some(Act::SortPixels);
    h.frame(Vec::new());
    h.until(made, "the order with the filter");
    let shown: Vec<&str> = names(&h.app).into_iter().filter(|n| n.ends_with("png")).collect();
    assert_eq!(shown, ["e.png", "c.png", "d.png", "b.png"]);
    h.app.close_filter();
    assert_eq!(names(&h.app), UP, "the filter closed");
}

/// 3000 files the cache knows, whose contents say nothing: in order at the first click, so none of
/// them was read for it; the window is not held.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn thousands_from_the_cache() {
    if own_folder("pixel_order::tests::thousands_from_the_cache") {
        return;
    }
    const N: usize = 3000;
    let made_up: Vec<String> = (0..N).map(|i| format!("n-{i:04}.png")).collect();
    let mut h = details(&without_a_size("pixels-many", &made_up.iter().map(String::as_str).collect::<Vec<_>>()));
    // 7 and N have no divisor in common: each file a measure of its own.
    let side = |i: usize| (i * 7 % N) as u32 + 1;
    let files = h.app.files().to_vec();
    for (i, f) in files.iter().enumerate() {
        crate::thumbcache::save_info(&h.app.base, f, &Info { pixels: Some([side(i), 1]), ..Default::default() });
    }
    assert!(crate::thumbcache::written(std::time::Duration::from_secs(20)));
    let start = std::time::Instant::now();
    let found = crate::thumbcache::load_infos(&h.app.base, &files);
    eprintln!("{N} read from the cache in {:?}", start.elapsed());
    assert!(found.iter().enumerate().all(|(i, info)| info.as_ref().is_some_and(|x| x.pixels == Some([side(i), 1]))));
    h.app.act = Some(Act::SortPixels);
    let start = std::time::Instant::now();
    h.frame(Vec::new());
    eprintln!("the frame of the click: {:?}", start.elapsed());
    h.until(made, "3000 in order");
    let wanted: Vec<String> = {
        let mut at: Vec<usize> = (0..N).collect();
        at.sort_by_key(|i| side(*i));
        at.into_iter().map(|i| files[i].path.clone()).collect()
    };
    assert_eq!(h.app.files().iter().map(|f| f.path.clone()).collect::<Vec<_>>(), wanted);
}

/// A file that never answers (a server that stands still) does not hold the order: made within
/// `SORT_WITHIN` with what is known, that one last.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_that_does_not_answer() {
    if own_folder("pixel_order::tests::a_file_that_does_not_answer") {
        return;
    }
    let dir = mixed("pixels-stands-still");
    let still = format!("{}/d.png", dir.display()).trim_start_matches('/').to_string();
    crate::source::store_tests::NEVER_READ.lock().unwrap().push(still);
    // Without a picture in it, or its thumbnail, read by another way, would say its size.
    std::fs::write(dir.join("d.png"), b"made up").unwrap();
    let mut h = details(&dir);
    click(&mut h);
    let files = names(&h.app);
    let at = |name: &str| files.iter().position(|n| *n == name).unwrap();
    assert!(at("c.png") < at("d.png") && at("b.png") < at("d.png"), "{files:?}");
}

/// A file that comes while the order is being made (one that never answers holds it): last, by
/// name, the others in order; it goes to its place at the next click.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_that_comes_meanwhile() {
    if own_folder("pixel_order::tests::a_file_that_comes_meanwhile") {
        return;
    }
    let dir = mixed("pixels-meanwhile");
    let still = format!("{}/z-no-size.jpg", dir.display()).trim_start_matches('/').to_string();
    crate::source::store_tests::NEVER_READ.lock().unwrap().push(still);
    let mut h = details(&dir);
    h.app.act = Some(Act::SortPixels);
    h.frame(Vec::new());
    assert!(!made(&h.app), "nothing held the order");
    picture(&dir, "a-new.png", 2, 2);
    h.app.relist(h.app.dir.clone());
    h.until(|a| a.files().len() == 7 && made(a), "the new file and the order");
    assert_eq!(names(&h.app)[2..], ["e.png", "c.png", "d.png", "b.png", "a-new.png", "a-no-size.mp3", "z-no-size.jpg"]);
    click(&mut h);
    assert_eq!(names(&h.app)[2..], ["b.png", "c.png", "d.png", "e.png", "a-new.png", "a-no-size.mp3", "z-no-size.jpg"], "the other way");
}

/// F5 while the folder does not answer (a phone locked, a server away): the order is made once it
/// does, not left by name under the arrow of the resolution.
#[cfg(unix)]
#[test]
fn a_folder_that_does_not_answer() {
    use std::os::unix::fs::PermissionsExt;
    if own_folder("pixel_order::tests::a_folder_that_does_not_answer") {
        return;
    }
    crate::test_skip::as_a_user();
    let dir = mixed("pixels-no-answer");
    let mut h = details(&dir);
    click(&mut h);
    let rights = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    rights(0o000);
    h.key(Key::F5);
    h.until(|a| a.listing_pending.is_empty(), "read again");
    let failed = h.app.listings.get(&h.app.dir).is_some_and(|l| l.is_err());
    rights(0o755);
    assert!(failed, "the folder answered");
    h.app.relist(h.app.dir.clone());
    h.until(|a| a.files().len() == 6 && made(a), "the folder back");
    assert_eq!(names(&h.app), UP);
}

/// A TIFF whose start does not say its size: with those without one at the end, never read whole
/// for it; in its place at the click after its thumbnail, which tells it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_tiff_after_its_thumbnail() {
    if own_folder("pixel_order::tests::a_tiff_after_its_thumbnail") {
        return;
    }
    let dir = mixed("pixels-tiff");
    picture(&dir, "a-large.tif", 1000, 1000);
    let mut h = details(&dir);
    click(&mut h);
    // Every row is in sight: their thumbnails come, and with them what they say.
    h.until(|a| a.files().iter().any(|f| f.path.ends_with("a-large.tif") && a.thumb_state.thumb_infos.get(&version(f)).is_some_and(|i| i.pixels.is_some())), "the TIFF's thumbnail");
    click(&mut h);
    assert_eq!(names(&h.app)[2..4], ["a-large.tif", "b.png"], "descending, after its thumbnail");
}
