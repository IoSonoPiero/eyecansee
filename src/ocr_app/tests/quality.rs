//! The quality the window is on by itself: the only one that has all the languages ticked, until one is
//! chosen by hand. The languages are made up, files of a few bytes.

use super::*;

/// To the Options from the window and back, after `there` did what is done in them.
fn through_options(h: &mut Harness, there: impl FnOnce(&mut Harness)) {
    press(h, "Add languages…");
    assert!(h.app.options);
    there(h);
    h.app.options = false;
    h.frame(Vec::new());
    settled(h);
}

fn quality(h: &Harness) -> Quality {
    window(h).choices.quality
}

/// From nothing, Italian is downloaded in Best only: once it is the only one ticked the window is on Best
/// and there is nothing more to download. With English, which is here in neither, it is on the one it
/// opened with.
#[test]
fn the_only_one_there_is() {
    if own("quality::the_only_one_there_is", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    engine();
    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    through_options(&mut h, |_| language("best", "ita"));
    assert_eq!(window(&h).choices.languages, ["eng", "ita"]);
    assert_eq!(quality(&h), Quality::Fast, "English is in neither");
    tick(&mut h, "English");
    settled(&mut h);
    assert_eq!((quality(&h), window(&h).to_download()), (Quality::Best, 0));
    tick(&mut h, "English");
    settled(&mut h);
    assert_eq!(quality(&h), Quality::Fast, "English again");
    tick(&mut h, "English");
    settled(&mut h);
    press(&mut h, "Copy the text");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));
    assert_eq!(h.app.settings.ocr.quality, Quality::Best, "asked again the next time");

    // Here in both: the one used last stays.
    language("fast", "ita");
    for last in [Quality::Fast, Quality::Best] {
        h.app.settings.ocr.quality = last;
        act(&mut h, Act::CopyTextOther(None));
        settled(&mut h);
        assert_eq!(quality(&h), last);
        h.key(Key::Escape);
    }
}

/// With more languages ticked it is the one that has them all, also when the other has some of them; when
/// neither has them all, the one it opened with.
#[test]
fn the_one_with_all_of_them() {
    if own("quality::the_one_with_all_of_them", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    engine();
    for (there, code) in [("fast", "ita"), ("best", "ita"), ("best", "fra"), ("fast", "deu")] {
        language(there, code);
    }
    for (ticked, last, want) in [
        (["ita", "fra"], Quality::Fast, Quality::Best),
        (["fra", "ita"], Quality::Fast, Quality::Best),
        (["deu", "ita"], Quality::Best, Quality::Fast),
        (["deu", "fra"], Quality::Fast, Quality::Fast),
        (["deu", "fra"], Quality::Best, Quality::Best),
    ] {
        (h.app.settings.ocr.languages, h.app.settings.ocr.quality) = (ticked.map(String::from).to_vec(), last);
        act(&mut h, Act::CopyTextOther(None));
        settled(&mut h);
        assert_eq!(quality(&h), want, "{ticked:?}, {last:?} the last time");
        h.key(Key::Escape);
    }
}

/// The one chosen by hand in the window stays, also pressed when it was on it already, and after the
/// Options; a window opened anew starts again.
#[test]
fn the_one_chosen_by_hand() {
    if own("quality::the_one_chosen_by_hand", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    engine();
    h.app.settings.ocr.languages.clear();
    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    press(&mut h, "Fast");
    through_options(&mut h, |_| language("best", "ita"));
    assert_eq!(window(&h).choices.languages, ["ita"]);
    assert_eq!(quality(&h), Quality::Fast, "changed after it was chosen");
    h.key(Key::Escape);

    h.app.settings.ocr.languages = vec!["ita".into()];
    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    assert_eq!(quality(&h), Quality::Best);
    press(&mut h, "Fast");
    settled(&mut h);
    assert_eq!(quality(&h), Quality::Fast, "changed back");
}

/// Italian still on its way from the Options, in Best, counts as here: the window is on Best from then on,
/// in every frame, also while the disk is read again at its end. Cancelled, it is on the one it opened with.
#[test]
fn the_one_on_its_way() {
    if own("quality::the_one_on_its_way", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    engine();
    h.app.settings.ocr.languages.clear();
    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    let coming = |h: &mut Harness| {
        let d = held(1);
        h.app.downloads.languages = vec![Flight::made_up((Quality::Best, "ita"), 1000, d.clone())];
        d
    };
    through_options(&mut h, |h| _ = coming(h));
    assert_eq!((window(&h).choices.languages.as_slice(), quality(&h)), (&["ita".to_string()][..], Quality::Best));
    h.app.downloads.languages.clear();
    h.frame(Vec::new());
    settled(&mut h);
    assert_eq!(quality(&h), Quality::Fast, "cancelled");

    let d = coming(&mut h);
    h.frame(Vec::new());
    assert_eq!(quality(&h), Quality::Best);
    language("best", "ita");
    came(&d);
    let wait = crate::test_wait::Wait::new();
    loop {
        h.frame(Vec::new());
        assert_eq!(quality(&h), Quality::Best, "changed while the disk is read");
        if !window(&h).list.reads() {
            break;
        }
        wait.check(|| "the disk read".into());
    }
    assert_eq!(window(&h).to_download(), 0);
}
