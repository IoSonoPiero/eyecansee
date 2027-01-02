//! "In a new file, next to it" with the PDF open in the viewer: the new file is shown in its place, or
//! nothing moves. Every PDF is made up (`pdf::fake`).

use super::*;
use crate::pdf_column::Place;

const NEW: &str = "scan (with text).pdf";

/// The name of the file the viewer shows.
fn shown(h: &Harness) -> Option<String> {
    h.app.viewing.map(|i| crate::source::name(&h.app.files()[i].path).to_string())
}

/// Where the viewer is in the PDF `name`.
fn place(a: &App, name: &str) -> Option<Place> {
    a.pdf.places.iter().find(|(path, _)| path.ends_with(&format!("/{name}"))).map(|(_, place)| *place)
}

/// The viewer on the third page of `scan.pdf`, zoomed in, and "Recognize" just pressed.
fn reading(h: &mut Harness) {
    let at = h.app.files().iter().position(|f| f.path.ends_with("/scan.pdf")).unwrap();
    h.app.activate(h.app.listings[&h.app.dir].as_ref().unwrap().dirs.len() + at);
    h.until(|a| a.zoom_of == a.viewing && place(a, "scan.pdf").is_some(), "the PDF shown");
    let path = h.app.files()[at].path.clone();
    h.app.pdf.places.get_mut(&path).unwrap().zoom = Some(5.0);
    h.key(Key::Home);
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    h.frame(Vec::new());
    assert_eq!(place(&h.app, "scan.pdf").map(|p| (p.seen, p.zoom)), Some((2, Some(5.0))));
    read(h, Save::Beside);
    assert!(h.app.ocr.job.is_some(), "already over");
}

/// The original still in the viewer: the new file opens by itself, on the same page and as large, and the
/// status bar says its name as before.
#[test]
fn it_opens_in_the_place_of_the_original() {
    if own("new_file::it_opens_in_the_place_of_the_original", false) {
        return;
    }
    let mut h = on(PDF, &fake::file(5, None));
    ready(&mut h);
    reading(&mut h);
    let before = place(&h.app, "scan.pdf").unwrap();
    ended(&mut h);
    assert_eq!(h.app.status.status_note.as_deref(), Some("Text recognized: saved in scan (with text).pdf"));
    h.until(|a| a.viewing.is_some_and(|i| a.files()[i].path.ends_with(NEW)) && a.zoom_of == a.viewing, "the new file shown");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let now = place(&h.app, NEW).unwrap();
    assert_eq!((now.page, now.seen, now.zoom), (before.page, before.seen, before.zoom));
    assert!((now.into - before.into).abs() < 0.5 && (now.x - before.x).abs() < 0.5, "{before:?} {now:?}");
}

/// Gone elsewhere while it read, nothing moves: not the viewer on another file, not the grid nor what is
/// selected in it, not another folder.
#[test]
fn elsewhere_nothing_moves() {
    if own("new_file::elsewhere_nothing_moves", false) {
        return;
    }
    let mut h = on(PDF, &fake::file(5, None));
    std::fs::create_dir(dir().join("elsewhere")).unwrap();
    h.app.refresh();
    h.until(|a| a.listing_pending.is_empty(), "the folder read again");
    ready(&mut h);
    let listed = |h: &mut Harness, n: usize| h.until(|a| a.listing_pending.is_empty() && a.files().len() == n, "the new file listed");

    reading(&mut h);
    h.app.viewing = h.app.files().iter().position(|f| f.path.ends_with("/photo.png"));
    ended(&mut h);
    listed(&mut h, 3);
    assert_eq!(shown(&h).as_deref(), Some("photo.png"));

    reading(&mut h);
    h.app.close_viewer();
    let selected = |h: &Harness| h.app.selected.checked_sub(1).map(|i| crate::source::name(&h.app.files()[i].path).to_string());
    let before = selected(&h);
    ended(&mut h);
    listed(&mut h, 4);
    assert_eq!((shown(&h), selected(&h)), (None, before));

    reading(&mut h);
    let elsewhere = format!("{}elsewhere/", h.app.dir);
    h.app.close_viewer();
    h.app.set_dir(elsewhere.clone());
    ended(&mut h);
    listed(&mut h, 0);
    assert_eq!((h.app.dir.as_str(), shown(&h)), (elsewhere.as_str(), None));
    assert_eq!(names().iter().filter(|n| n.contains("with text")).count(), 3, "{:?}", names());
}

/// The original left once the new file is written, before its folder is read again: nothing moves either.
#[test]
fn left_before_it_is_listed() {
    if own("new_file::left_before_it_is_listed", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    h.app.activate(PDF);
    h.until(|a| place(a, "scan.pdf").is_some(), "the PDF shown");
    let original = h.app.files()[PDF].path.clone();
    let new = original.replace("scan.pdf", NEW);
    std::fs::write(dir().join(NEW), scan()).unwrap();
    h.app.ocr_show_new(original, &new);
    assert_eq!(h.app.select_after.as_deref(), Some(new.as_str()));
    h.app.viewing = Some(PICTURE);
    h.app.relist(h.app.dir.clone());
    h.until(|a| a.listing_pending.is_empty() && a.files().len() == 3, "the new file listed");
    assert_eq!((shown(&h).as_deref(), h.app.select_after.as_deref()), (Some("photo.png"), None));
}

/// A picture that becomes a PDF stays in the viewer.
#[test]
fn a_picture_stays() {
    if own("new_file::a_picture_stays", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    h.app.activate(PICTURE);
    h.until(|a| a.zoom_of == Some(PICTURE), "the picture shown");
    act(&mut h, Act::Ocr(None));
    settled(&mut h);
    press(&mut h, "Recognize");
    ended(&mut h);
    h.until(|a| a.listing_pending.is_empty() && a.files().len() == 3, "the new file listed");
    assert_eq!(shown(&h).as_deref(), Some("photo.png"));
}
