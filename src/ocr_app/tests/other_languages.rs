//! "Copy the text in other languages…": the small window again, and the same text read again.

use super::*;

/// "Copy the text in other languages…" chosen in the Edit menu, its window drawn.
#[track_caller]
fn other(h: &mut Harness) {
    let items = h.app.copy_text_items(None);
    let (_, off, chosen) = items.into_iter().find(|(label, ..)| label == "Copy the text in other languages…").expect("not in the menu");
    assert_eq!(off, None);
    act(h, chosen);
    settled(h);
}

/// The window has the languages used ticked and reads nothing before its button; what is chosen is read
/// with, and is kept: the next copy asks nothing.
#[test]
fn the_same_picture_again() {
    if own("other_languages::the_same_picture_again", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    language("fast", "ita");
    act(&mut h, Act::CopyText(None, false));
    assert!(h.app.ocr.window.is_none(), "asked");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));

    other(&mut h);
    assert_eq!(rows(&h), [("eng", true, languages::Said::Here), ("ita", false, languages::Said::Here)]);
    assert!(h.app.ocr.job.is_none());
    h.key(Key::Escape);
    assert!(h.app.ocr.window.is_none() && h.app.ocr.job.is_none());

    other(&mut h);
    tick(&mut h, "Italian");
    tick(&mut h, "English");
    press(&mut h, "Copy the text");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));
    assert_eq!(h.app.status.status_note.as_deref(), Some("Text copied (Italian)"));

    act(&mut h, Act::CopyText(None, false));
    assert!(h.app.ocr.window.is_none(), "asked again");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));
    assert_eq!(h.app.status.status_note.as_deref(), Some("Text copied (Italian)"));
}

/// After the text of an area the same area is read, as long as the viewer shows the same picture in the
/// same way: turned, written again or left for the grid, the whole picture is.
#[test]
fn the_same_area_again() {
    if own("other_languages::the_same_area_again", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    let written = |h: &mut Harness, width| {
        image::DynamicImage::new_rgb8(width, 300).save(dir().join("photo.png")).unwrap();
        h.app.refresh();
        h.until(|a| a.listing_pending.is_empty(), "the folder read again");
    };
    written(&mut h, 400);
    h.app.activate(PICTURE);
    h.until(|a| a.zoom_of == Some(PICTURE) && a.full.contains_key(&PICTURE), "the picture shown");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let on = picture_drawn(&h);
    act(&mut h, Act::CopyText(None, true));
    drag(&mut h, on.lerp_inside(vec2(0.25, 0.5)), on.lerp_inside(vec2(0.75, 1.0)));
    let area = ended(&mut h).expect("nothing copied");

    other(&mut h);
    press(&mut h, "Copy the text");
    assert_eq!(ended(&mut h), Some(area), "another area");

    let whole = |h: &mut Harness| {
        other(h);
        let whole = window(h).target.area.is_none();
        h.key(Key::Escape);
        whole
    };
    assert!(!whole(&mut h));
    h.app.turn = Turn::default().then(crate::transform::Op::Cw);
    assert!(whole(&mut h), "turned");
    h.app.turn = Turn::default();
    assert!(!whole(&mut h));
    // With the cursor on it: a folder read again has nothing chosen.
    (h.app.viewing, h.app.cursor, h.app.selected) = (None, true, PICTURE);
    assert!(whole(&mut h), "in the grid");
    h.app.viewing = Some(PICTURE);
    written(&mut h, 500);
    assert!(whole(&mut h), "written again");
}
