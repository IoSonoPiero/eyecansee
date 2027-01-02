//! The tests of the Keys button and its lists (`keys_list`); with the keyboard in the panel on the
//! left, `keys_panel_tests`.

use crate::Focus;

/// #385: with printing built in, Ctrl + P after Save and Save as in the viewer's image and
/// panorama (their group of turning and editing, TKG), after Convert among the grid's images; the rest of each list as it is, in both
/// languages. Without it, no Ctrl + P at all.
#[test]
fn ctrl_p_only_with_printing() {
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        let print = if lang == "en" { "print" } else { "stampa" };
        for id in ["hint-image-edit", "hint-pano-edit", "hint-grid-images"] {
            let rows = |id: &str| super::key_rows(&i18n.t_args(id, &[("double", "x")])).into_iter().map(|(k, w)| (k.to_string(), w.to_string())).collect::<Vec<_>>();
            let mut want = rows(id);
            let at = want.iter().position(|(k, _)| k.starts_with(match id {
                "hint-grid-images" => "Ctrl + B",
                _ => "Ctrl + S",
            })).unwrap() + 1;
            want.insert(at, ("Ctrl + P".into(), print.into()));
            assert_eq!(rows(&format!("{id}-print")), want, "{lang} {id}");
            assert!(!rows(id).iter().any(|(k, _)| k == "Ctrl + P"), "{lang} {id}");
            let shown = super::with_print(id);
            assert_eq!(shown == id, !cfg!(feature = "print"), "{id}");
        }
    }
}

/// The grid's lists with the keyboard in each part of the window; the box of the letters too.
fn every_grid_lists() -> Vec<Vec<&'static str>> {
    let parts = [Focus::Tree, Focus::Bookmarks(0), Focus::Devices(0), Focus::Network(0)];
    std::iter::once(super::grid_lists(Focus::Grid, true)).chain(parts.map(|f| super::grid_lists(f, false))).collect()
}

/// The viewer's screens (`App::keys_hint`), each with its lists in groups (`viewer_lists`).
const SCREENS: [&str; 13] = ["hint-image", "hint-pano", "hint-video", "hint-video-card", "hint-audio", "hint-audio-card", "hint-pdf", "hint-model", "hint-cad", "hint-cad-layouts", "hint-measure-cad", "hint-measure-cad-layouts", "hint-measure-3d"];

/// The text of all the lists of the viewer's screen `screen`, one after the other, as `hint-*`
/// texts are written (the double click as `x`).
fn screen_text(i18n: &crate::i18n::I18n, screen: &str) -> String {
    super::viewer_lists(screen).iter().map(|id| i18n.t_args(super::with_print(id), &[("double", "x")])).collect::<Vec<_>>().join(" | ")
}

/// TKG (Piero, 8/12): every screen of the viewer has its keys in three to five groups (two on a
/// sound with a card in its place, #446), each list
/// a group with its title, in both languages; every list is in the messages and none is left
/// empty by the rows shown only at a moment (F9, Ctrl + L, the double click). Ctrl + P (#385) in
/// the image's and the panorama's with printing built in.
#[test]
fn viewer_keys_in_groups() {
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        for screen in SCREENS {
            let lists = super::viewer_lists(screen);
            // A sound with a card in its place has only its other files and the view (#446).
            let fewest = if screen.ends_with("-card") { 2 } else { 3 };
            assert!((fewest..=5).contains(&lists.len()), "{screen}: {} groups", lists.len());
            for id in lists {
                let title = super::group_title(id).unwrap_or_else(|| panic!("{screen}: {id} without a title"));
                assert_ne!(i18n.t(title), title, "{lang}: {title} not translated");
                let text = i18n.t_args(super::with_print(id), &[("double", "x")]);
                let rows = super::key_rows(&text);
                assert!(!rows.is_empty() && !text.starts_with("hint-"), "{lang} {screen}: {id} missing");
                let at_a_moment = |(k, w): &(&str, &str)| *k == "F9" || *k == "Ctrl + L" || *w == "x";
                assert!(rows.iter().any(|r| !at_a_moment(r)), "{lang} {screen}: {id} empty without F9, Ctrl + L and the double click");
            }
            assert_eq!(super::preferred_columns(lists), 2, "{screen}: not in two columns");
        }
        let printed = |screen: &str| super::key_rows(&screen_text(&i18n, screen)).iter().any(|(k, _)| *k == "Ctrl + P");
        assert_eq!((printed("hint-image"), printed("hint-pano")), (cfg!(feature = "print"), cfg!(feature = "print")), "{lang}");
        assert_eq!(printed("hint-pdf"), cfg!(feature = "print"), "{lang}: Ctrl + P on a PDF");
    }
    assert!(super::viewer_lists("hint-grid-move").is_empty());
}

/// #331 (Piero, 10/12): every list a Keys button shows (every tool of the editor, the page of
/// the duplicates, the viewer's screens, the grid) is in groups with a title and in two
/// columns, as the grid's and the viewer's (TKG): none falls in the single column without
/// titles. Every list of them is in both languages, every title translated.
#[test]
fn every_keys_button_in_groups() {
    let mut shown: Vec<(String, Vec<&str>)> = crate::edit_page::every_tool_keys().into_iter().map(|ids| (format!("editor {}", ids[0]), ids)).collect();
    shown.push(("duplicates".into(), super::DUP_LISTS.to_vec()));
    #[cfg(feature = "pdf")]
    shown.push(("pages of a PDF".into(), crate::pdf_pages::KEYS.to_vec()));
    shown.extend(SCREENS.iter().map(|s| (s.to_string(), super::viewer_lists(s).to_vec())));
    shown.extend(every_grid_lists().into_iter().map(|ids| (format!("grid {}", ids[0]), ids)));
    for lang in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(lang);
        for (what, ids) in &shown {
            assert!(ids.first().and_then(|id| super::group_title(id)).is_some(), "{what}: not in groups with a title, {ids:?}");
            assert_eq!(super::preferred_columns(ids), 2, "{what}: in one column, {ids:?}");
            for id in ids {
                let text = i18n.t_args(super::with_print(id), &[("double", "x")]);
                assert!(!super::key_rows(&text).is_empty() && !text.starts_with("hint-"), "{lang} {what}: {id} missing");
                if let Some(title) = super::group_title(id) {
                    assert_ne!(i18n.t(title), title, "{lang}: {title} not translated");
                }
            }
        }
    }
}

/// Piero, 8/12: on a PDF Ctrl + P is in the group of its pages, last, in both
/// languages, where printing is built in (PST); the rest of the group as it is.
#[test]
fn ctrl_p_of_a_pdf_among_its_pages() {
    assert!(super::viewer_lists("hint-pdf").contains(&"hint-pdf-pages"));
    for (lang, print) in [("en", "print"), ("it", "stampa")] {
        let i18n = crate::i18n::I18n::new(lang);
        let rows = |id: &str| super::key_rows(&i18n.t(id)).into_iter().map(|(k, w)| (k.to_string(), w.to_string())).collect::<Vec<_>>();
        let mut want = rows("hint-pdf-pages");
        assert!(!want.is_empty() && !want.iter().any(|(k, _)| k == "Ctrl + P"), "{lang}");
        want.push(("Ctrl + P".into(), print.into()));
        assert_eq!(rows("hint-pdf-pages-print"), want, "{lang}");
    }
    let shown = super::with_print("hint-pdf-pages");
    assert_eq!(shown == "hint-pdf-pages-print", cfg!(feature = "print"), "{shown}");
}

/// Piero, 8/12, with a PDF open in the viewer and printing built in: the Keys list has
/// Ctrl + P, print, in the group of the pages, after its last page, and nowhere else.
#[test]
#[cfg(all(feature = "pdf", feature = "print"))]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_p_listed_with_a_pdf_open() {
    use crate::audit_family_1::{Harness, folder, own_folder_with};
    use crate::pdf::fake;
    if own_folder_with("keys_list::tests::ctrl_p_listed_with_a_pdf_open", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("keys-pdf-print", &["a.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(3, Some(2))).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = crate::i18n::I18n::new("it");
    h.app.activate(1);
    h.until(|a| a.pdf.docs.contains_key(&a.files()[1].path), "the PDF shown");
    assert_eq!(h.app.print_off(), None, "Print… off on a PDF");
    let screen = h.app.keys_hint(1).unwrap();
    let groups = h.app.shown_groups(&[], super::viewer_lists(screen));
    let with: Vec<&str> = groups.iter().filter(|g| g.rows.iter().any(|(k, _)| k == "Ctrl + P")).filter_map(|g| g.title.as_deref()).collect();
    assert_eq!(with, ["Pagine"], "Ctrl + P not in Pagine alone");
    let pages = &groups[0].rows;
    assert_eq!(pages.last().map(|(k, w)| (k.as_str(), w.as_str())), Some(("Ctrl + P", "stampa")), "{pages:?}");
}

/// Every key list of the viewers splits into rows, in both languages.
#[test]
fn key_rows_of_the_hints() {
    assert_eq!(super::key_rows("Wheel, + and −: zoom | Drag: move"), [("Wheel, + and −", "zoom"), ("Drag", "move")]);
    for ftl in [include_str!("../locales/en.ftl"), include_str!("../locales/it.ftl")] {
        for line in ftl.lines().filter(|l| l.starts_with("hint-")) {
            let text = line.split_once(" = ").unwrap().1;
            assert_eq!(super::key_rows(text).len(), text.split('|').count(), "{line}");
        }
    }
}

/// Piero, 29/11: the viewer lists the keys of what is being done, not those of the files
/// (copy, rename, delete, read again, bookmarks: in the guide), and F6 only while a job is
/// under way; a window open adds its own keys while it is open.
#[test]
fn keys_of_what_is_being_done() {
    use crate::i18n::I18n;
    for (lang, bookmarks) in [("en", "Ctrl + Shift + D"), ("it", "Ctrl + Maiusc + D")] {
        let i18n = I18n::new(lang);
        for id in SCREENS {
            let text = screen_text(&i18n, id);
            for key in ["F2", "F5", "F6", "Tab", "Ctrl + X", bookmarks] {
                assert!(!text.contains(key), "{lang} {id}: {key} in {text}");
            }
        }
        for id in every_grid_lists().concat().into_iter().chain(super::DUP_LISTS.iter().copied()).chain(crate::edit_page::every_tool_keys().concat()) {
            assert!(!i18n.t(id).contains("F6"), "{lang} {id}");
        }
        for id in ["hint-cad", "hint-cad-layouts"] {
            assert!(super::key_rows(&screen_text(&i18n, id)).contains(&("1", "100%")), "{lang} {id}");
        }
    }
    assert!(super::window_keys(false, false, false, false, false).is_empty());
    assert_eq!(super::window_keys(true, false, false, true, true), ["hint-jobs", "hint-options-open", "hint-asking"]);
    assert_eq!(super::window_keys(false, false, true, false, false), ["hint-help-open"]);
    // The guide over the Options and a window that asks: only its own keys (TK of 6/12).
    assert_eq!(super::window_keys(true, false, true, true, true), ["hint-jobs", "hint-help-open"]);
    // C1V: the box of the copies left to a phone, alone or with a job's.
    assert_eq!(super::window_keys(false, true, false, false, false), ["hint-phone-left"]);
    assert_eq!(super::window_keys(true, true, false, false, false), ["hint-jobs", "hint-phone-left"]);
}

/// TK of 6/12: the keys of Measure on a drawing without layouts leave out L and Shift + L,
/// which do nothing there; with layouts they are listed, as without Measure.
#[test]
fn measure_keys_of_a_drawing_without_layouts() {
    use crate::i18n::I18n;
    assert_eq!(super::measure_keys(true, false), "hint-measure-3d");
    assert_eq!(super::measure_keys(false, true), "hint-measure-cad-layouts");
    assert_eq!(super::measure_keys(false, false), "hint-measure-cad");
    for (lang, layout) in [("en", "L, Shift + L"), ("it", "L, Maiusc + L")] {
        let i18n = I18n::new(lang);
        assert!(!screen_text(&i18n, "hint-measure-cad").contains(layout), "{lang}: L without layouts");
        assert!(screen_text(&i18n, "hint-measure-cad-layouts").contains(layout), "{lang}: L with layouts");
    }
}

/// The keys listed for a file (#331): a sound file has its own list, without the turns, the
/// frames and the saves of a video, which do nothing there.
#[test]
fn keys_of_a_sound_file() {
    assert_eq!(super::file_keys("music/song.mp3", false, false, false, false), "hint-audio");
    assert_eq!(super::file_keys("music/song.flac", false, false, false, false), "hint-audio");
    assert_eq!(super::file_keys("clips/trip.mp4", false, false, false, false), "hint-video");
    assert_eq!(super::file_keys("photos/a.jpg", false, false, false, false), "hint-image");
    assert_eq!(super::file_keys("photos/a.jpg", false, true, false, false), "hint-pano");
    assert_eq!(super::file_keys("plans/a.dxf", true, false, false, false), "hint-cad-layouts");
}

/// #446: a video or a sound with a card in its place (no engine, or it cannot be played) lists
/// only the keys that do something there (the chat, 21/12): no playback and no volume, whose
/// keys reach no player; Space among the keys of the other files ("→, Space, Page Down: next",
/// the drawing's); on a video the turns and their save, without the frame's rows (Save frame as…
/// and Copy frame: no frame), left out by their keys as the menus write them (`list_rows`), in
/// both languages. The rest as on a video or a sound that plays.
#[test]
fn keys_of_a_video_shown_by_a_card() {
    assert_eq!(super::file_keys("clips/trip.mp4", false, false, false, true), "hint-video-card");
    assert_eq!(super::file_keys("music/song.mp3", false, false, false, true), "hint-audio-card");
    assert_eq!(super::file_keys("DCIM/PXL_1.MP.jpg", false, false, true, false), "hint-video");
    let player = ["hint-video-play", "hint-audio-play", "hint-video-volume", "hint-audio-volume"];
    for (card, plays) in [("hint-video-card", "hint-video"), ("hint-audio-card", "hint-audio")] {
        let left: Vec<&str> = super::viewer_lists(plays).iter().filter(|id| !player.contains(id)).map(|id| if *id == "hint-media-files" { "hint-cad-files" } else { id }).collect();
        assert_eq!(super::viewer_lists(card), left, "{card}");
    }
    for (lang, space) in [("en", "Space"), ("it", "Spazio")] {
        let i18n = crate::i18n::I18n::new(lang);
        let files = i18n.t("hint-cad-files");
        let other = i18n.t("hint-media-files");
        let rows = super::key_rows(&files);
        assert!(rows[0].0.split(", ").any(|k| k == space), "{lang}: no Space to the next file");
        let without: Vec<(String, &str)> = rows.iter().map(|(k, w)| (k.split(", ").filter(|k| *k != space).collect::<Vec<_>>().join(", "), *w)).collect();
        let media: Vec<(String, &str)> = super::key_rows(&other).iter().map(|(k, w)| (k.to_string(), *w)).collect();
        assert_eq!(without, media, "{lang}: the drawing's other files are not the video's with Space");
        // The frame's two rows are found by the keys of the menus, and only they.
        let turn = i18n.t("hint-video-turn");
        let frame: Vec<String> = super::FRAME_KEYS.iter().map(|id| i18n.t(id)).collect();
        let found: Vec<&str> = super::key_rows(&turn).into_iter().filter(|(k, _)| frame.iter().any(|f| f == k)).map(|(_, w)| w).collect();
        assert_eq!(found.len(), 2, "{lang}: the frame's rows not found by {frame:?}: {turn}");
        assert!(super::key_rows(&turn).len() > 2, "{lang}: nothing left but the frame");
    }
}

/// A motion photo playing its video lists the keys of a video, which are those it takes then
/// (#331); before and after, those of a picture.
#[test]
fn keys_of_a_motion_photo_playing() {
    assert_eq!(super::file_keys("DCIM/PXL_1.MP.jpg", false, false, true, false), "hint-video");
    assert_eq!(super::file_keys("DCIM/PXL_1.MP.jpg", false, false, false, false), "hint-image");
}

/// Every list of keys (the slideshow's too) is in both languages, with as many rows in each
/// (#331): a row missing in a translation would leave a key out.
#[test]
fn hints_alike_in_both_languages() {
    let lists = |ftl: &'static str| -> std::collections::BTreeMap<&str, usize> {
        ftl.lines().filter(|l| l.starts_with("hint-") || l.starts_with("show-hint = ")).filter_map(|l| l.split_once(" = ")).map(|(id, text)| (id, text.split('|').count())).collect()
    };
    let (en, it) = (lists(include_str!("../locales/en.ftl")), lists(include_str!("../locales/it.ftl")));
    assert_eq!(en, it);
    for id in ["hint-audio-play", "hint-edit-changes", "show-hint"] {
        assert!(en.contains_key(id), "{id}");
    }
}

/// While a file is still read (the viewer shows "Loading…", nothing to click) the keys did
/// not leave out "Double click: back to the grid", which there does nothing (DC of 28/11).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_double_click_while_the_file_is_read() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("keys_list::tests::no_double_click_while_the_file_is_read") {
        return;
    }
    let mut h = Harness::new(&folder("keys-loading", &["a.png"]));
    h.app.activate(0);
    h.until(|a| a.viewing.is_some_and(|i| matches!(a.full.get(&i), Some(Ok(_)))), "the picture shown");
    let double = h.app.i18n.t("keys-double-grid");
    let id = h.app.keys_hint(h.app.viewing.unwrap()).unwrap();
    let has_double = |h: &Harness| h.app.keys_rows(super::viewer_lists(id)).iter().any(|(_, what)| *what == double);
    assert!(has_double(&h), "the picture shown: the double click listed");
    // As while it is read: not in memory yet.
    let i = h.app.viewing.unwrap();
    h.app.full.remove(&i);
    assert!(!has_double(&h), "the double click listed while the file is read, where it does nothing");
}

/// A list of keys taller than the window scrolls (#331): on a screen 600 points high a long
/// list (the grid's, every group, with a job under way and the guide open) stays on it, title
/// included, above the status bar, and uses the room there; on a tall screen it is whole, in
/// its two columns, also after a short list.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keys_scroll_on_a_low_screen() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui;
    if own_folder("keys_list::tests::keys_scroll_on_a_low_screen") {
        return;
    }
    let h = Harness::new(&folder("keys-scroll", &["a.png"]));
    let shown = |high: f32, ids: &[&str]| {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, high));
        for _ in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            // No painter: the textures are dropped as handled.
            h.ctx.run_ui(raw, |ui| h.app.keys_window(ui.ctx(), ids, high - 30.0)).textures_delta.clear();
        }
        h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys"))).expect("the keys window drawn")
    };
    let long: Vec<&str> = super::grid_lists(Focus::Grid, true).into_iter().chain(["hint-jobs", "hint-help-open"]).collect();
    let low = shown(600.0, &long);
    assert!(low.top() >= 0.0 && low.left() >= 0.0 && low.bottom() <= 600.0 - 30.0 && low.height() > 450.0, "{low:?}");
    shown(1000.0, super::DUP_LISTS);
    // In two columns there (TK): their groups side by side, the area as large as they are.
    let tall = shown(1000.0, &long);
    assert!(tall.top() >= 0.0 && tall.left() >= 0.0 && tall.bottom() <= 1000.0 - 30.0 && tall.height() > 450.0 && tall.width() > 1000.0, "{tall:?}");
}

/// TK (Piero, 5/12): the pointer on the grid's Keys button, a file selected, an error shown at
/// the bottom of the window under the status bar. The list stays above the status bar, never
/// over the button (it took the pointer from it: hidden, then shown again fading in, over and
/// over), and stays shown frame after frame; where the room lets it every row is seen at once,
/// in its groups in two columns (Piero, 5/12: Moving and Selecting on the left, Files, Images
/// and Other on the right), in a low window it stays inside it. The keys of the panel on the
/// left only while it has the keyboard.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keys_above_the_bar_with_an_error_under_it() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui;
    if own_folder("keys_list::tests::keys_above_the_bar_with_an_error_under_it") {
        return;
    }
    let mut h = Harness::new(&folder("keys-error", &["foto1.jpg", "foto2.jpg"]));
    h.app.i18n = crate::i18n::I18n::new("it");
    h.keep_painted = true;
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.app.error = Some("Impossibile aprire **l'indirizzo**".into());
    let keys = egui::Id::unique("viewer-keys");
    let layer = egui::LayerId::new(egui::Order::Foreground, keys);
    let rows = h.app.keys_rows(&h.app.grid_key_lists());
    assert!(!rows.iter().any(|(k, _)| k.contains("cartelle a sinistra")), "the keys of the panel on the left with the keyboard in the grid");
    // Where `text` is drawn in the list ("File" is a menu too).
    let at = |h: &Harness, text: &str| {
        let list = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys")))?;
        h.painted.iter().find(|(t, r)| t == text && list.contains_rect(*r)).map(|(_, r)| r.left_top())
    };
    // Piero's window, maximized on 2560 × 1440; smaller ones.
    let least = (crate::frame::LEAST_WINDOW[0], crate::frame::LEAST_WINDOW[1]);
    for (size, all_seen) in [((2560.0, 1337.0), true), ((1280.0, 800.0), true), ((900.0, 500.0), false), (least, false)] {
        h.size = egui::Vec2::from(size);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let button = h.painted.iter().find(|(t, _)| t == "Tasti").map(|(_, r)| *r).expect("the Keys button drawn");
        assert!(h.painted.iter().any(|(t, r)| t.starts_with("Impossibile") && r.top() > button.bottom()), "{size:?}: the error not under the status bar");
        for i in 0..12 {
            h.frame(vec![egui::Event::PointerMoved(button.center())]);
            if i < 2 {
                continue;
            }
            let area = h.ctx.memory(|m| m.area_rect(keys)).expect("the keys window drawn");
            assert!(h.ctx.memory(|m| m.areas().visible_last_frame(&layer)), "{size:?}, frame {i}: the list not shown");
            assert!(area.bottom() < button.top() && area.top() >= 0.0 && area.left() >= 0.0 && area.right() <= size.0, "{size:?}, frame {i}: the list {area:?} not above the button {button:?}, inside the window");
            assert!(h.visible("Frecce"), "{size:?}, frame {i}: the first row not seen");
            if all_seen {
                let hidden: Vec<&String> = rows.iter().map(|(k, _)| k).filter(|k| !h.visible(k)).collect();
                assert!(hidden.is_empty(), "{size:?}: rows out of sight {hidden:?} in {area:?}");
                let [moving, select, files, images, other] = ["Spostarsi", "Selezionare e cercare", "File", "Immagini", "Altro"].map(|t| at(&h, t).unwrap_or_else(|| panic!("{size:?}: the title {t} not drawn")));
                // The drawn letters, not their boxes: a pixel or two apart.
                let same = |a: egui::Pos2, b: egui::Pos2| (a.x - b.x).abs() < 3.0;
                // With printing built in (#385) Ctrl + P makes Images a row longer: Files goes
                // to the first column, under Selecting, for the two to be as tall.
                let columns = if cfg!(feature = "print") {
                    same(moving, select) && same(moving, files) && same(images, other) && moving.x + 100.0 < images.x
                } else {
                    same(moving, select) && same(files, images) && same(files, other) && moving.x + 100.0 < files.x
                };
                assert!(columns, "{size:?}: the groups not in their columns: {:?}", [moving, select, files, images, other]);
                assert!(moving.y < select.y && (cfg!(feature = "print") || files.y < images.y) && images.y < other.y, "{size:?}: the groups not in their order");
                assert!(!cfg!(feature = "print") || select.y < files.y, "{size:?}: the groups not in their order");
            }
        }
        // The pointer away: the list goes, and comes back whole the next time.
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(size.0 / 2.0, size.1 / 2.0))]);
    }
    // The pointer kept on the button, Tab takes the keyboard to the panel on the left: its keys
    // in moving, in place of the grid's (#384). Letters typed in the grid: the keys of their box, in selecting.
    h.size = egui::vec2(2560.0, 1337.0);
    h.app.error = None;
    h.frame(Vec::new());
    let button = h.painted.iter().find(|(t, _)| t == "Tasti").map(|(_, r)| *r).unwrap();
    h.frame(vec![egui::Event::PointerMoved(button.center())]);
    // From the last item, as in the list: next item, then the bookmarks, the devices, the folders.
    (h.app.cursor, h.app.selected, h.app.focus) = (true, h.app.items() - 1, crate::Focus::Grid);
    h.key(egui::Key::Tab);
    assert_ne!(h.app.focus, Focus::Grid, "Tab from the last item");
    // In whichever block this computer has first: then in the folders, always there.
    h.app.focus = Focus::Tree;
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let tree = at(&h, "↓ ↑ → ← nelle cartelle a sinistra").unwrap_or_else(|| panic!("the keys of the panel on the left, focus {:?}", h.app.focus));
    assert!((tree.x - at(&h, "Backspace").unwrap().x).abs() < 3.0 && at(&h, "Spostarsi").unwrap().y < tree.y && tree.y < at(&h, "Selezionare e cercare").unwrap().y, "the keys of the panel not in Moving");
    assert!(["Frecce", "Ctrl + A", "F2", "Canc", "Ctrl + E"].iter().all(|k| at(&h, k).is_none()), "the keys of the files selected, with the keyboard in the panel");
    assert!(at(&h, "↓ ↑ con la casella \"Vai a\" aperta").is_none(), "the keys of the box of the letters, closed");
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.frame(vec![egui::Event::Text("fo".into())]);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert!(h.app.names.jump.is_some(), "the box of the letters not open");
    let letters = at(&h, "↓ ↑ con la casella \"Vai a\" aperta").expect("the keys of the box of the letters");
    assert!(letters.y > at(&h, "Selezionare e cercare").unwrap().y && at(&h, "↓ ↑ → ← nelle cartelle a sinistra").is_none(), "the keys of the box not in Selecting, or those of the panel still there");
}

/// Piero, 5/12 evening: the keys of what is open (the guide, the address bar while typing)
/// in the group "Now", first in the list; no "Now" while nothing is open.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn now_only_with_something_open() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui;
    if own_folder("keys_list::tests::now_only_with_something_open") {
        return;
    }
    let mut h = Harness::new(&folder("keys-now", &["a.png"]));
    h.app.i18n = crate::i18n::I18n::new("it");
    h.size = egui::vec2(2560.0, 1337.0);
    (h.keep_painted, h.app.keys_open) = (true, true);
    let at = |h: &Harness, text: &str| {
        let list = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys")))?;
        h.painted.iter().find(|(t, r)| t == text && list.contains_rect(*r)).map(|(_, r)| r.left_top())
    };
    let frames = |h: &mut Harness| (0..3).for_each(|_| h.frame(Vec::new()));
    frames(&mut h);
    assert!(at(&h, "Spostarsi").is_some() && at(&h, "Adesso").is_none(), "nothing open: no Now");
    let first = |h: &Harness, what: &str| {
        let now = at(h, "Adesso").unwrap_or_else(|| panic!("{what}: no Now"));
        let titles = ["Spostarsi", "Selezionare e cercare", "File", "Immagini", "Altro"].map(|t| at(h, t).unwrap());
        assert!(titles.iter().all(|t| now.y < t.y || now.x < t.x - 100.0), "{what}: Now not first {now:?} {titles:?}");
    };
    h.app.help.open = true;
    frames(&mut h);
    first(&h, "the guide open");
    assert!(at(&h, "chiude la guida").is_some(), "the guide's keys");
    h.app.help.open = false;
    h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
    frames(&mut h);
    first(&h, "typing an address");
    assert!(at(&h, "chiude la guida").is_none(), "the guide's keys, closed");
    h.blur();
    frames(&mut h);
    assert!(at(&h, "Adesso").is_none(), "out of the field: no Now");
}

/// The grid with its Keys list fixed open, in Italian, and a function telling whether a text
/// is painted inside the list (`now_only_with_something_open`).
fn keys_in_grid(name: &str) -> crate::audit_family_1::Harness {
    let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder(name, &["a.png"]));
    h.app.i18n = crate::i18n::I18n::new("it");
    h.size = eframe::egui::vec2(2560.0, 1337.0);
    (h.keep_painted, h.app.keys_open) = (true, true);
    h
}

/// Whether `text` is painted inside the Keys list, after three frames.
fn in_keys(h: &mut crate::audit_family_1::Harness, text: &str) -> bool {
    use eframe::egui;
    (0..3).for_each(|_| h.frame(Vec::new()));
    let Some(list) = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys"))) else { return false };
    h.painted.iter().any(|(t, r)| t == text && list.contains_rect(*r))
}

/// TK of 6/12, the Options open: their Esc in "Now", not "Enter: answer the open window",
/// which Enter does not do there (it presses the control with the keyboard, or nothing); with
/// a question inside them (emptying the thumbnail cache), the keys of the question too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn options_open_without_an_answer() {
    if crate::audit_family_1::own_folder("keys_list::tests::options_open_without_an_answer") {
        return;
    }
    let mut h = keys_in_grid("keys-options");
    h.app.options = true;
    assert!(in_keys(&mut h, "chiude le Opzioni"), "the Options' Esc");
    assert!(!in_keys(&mut h, "risponde alla finestra aperta"), "Enter answers nothing in the Options");
    h.app.options_tab = crate::OptTab::Thumbnails;
    h.app.purge_confirm = Some((crate::app_dialogs::Emptying::Thumbnails, std::sync::Arc::new((0, 0).into())));
    assert!(in_keys(&mut h, "chiude le Opzioni") && in_keys(&mut h, "risponde alla finestra aperta"), "the question inside the Options");
}

/// TK of 6/12, the guide open over the Options or over a window that asks: only the guide's
/// keys in "Now". Esc goes to the guide first and Enter answers nothing under it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn guide_over_a_window_lists_its_own_keys() {
    if crate::audit_family_1::own_folder("keys_list::tests::guide_over_a_window_lists_its_own_keys") {
        return;
    }
    let mut h = keys_in_grid("keys-guide-over");
    h.app.about = true;
    assert!(in_keys(&mut h, "risponde alla finestra aperta"), "About's keys, without the guide");
    h.app.help.open = true;
    assert!(in_keys(&mut h, "chiude la guida"), "the guide's keys over About");
    assert!(!in_keys(&mut h, "risponde alla finestra aperta"), "Enter answers nothing under the guide");
    h.app.about = false;
    h.app.options = true;
    assert!(in_keys(&mut h, "chiude la guida"), "the guide's keys over the Options");
    assert!(!in_keys(&mut h, "chiude le Opzioni"), "Esc goes to the guide first");
    h.app.help.open = false;
    assert!(in_keys(&mut h, "chiude le Opzioni"), "the Options' keys, the guide closed");
}

/// The long lists of the viewer, every tool's of the editor (in groups, #331 of 10/12) and the
/// duplicates': the layout tests.
fn long_lists() -> Vec<Vec<&'static str>> {
    let viewer = ["hint-video", "hint-image", "hint-pano", "hint-pdf"].map(|s| super::viewer_lists(s).to_vec());
    viewer.into_iter().chain(crate::edit_page::every_tool_keys()).chain([super::DUP_LISTS.to_vec()]).collect()
}

/// The long lists of the viewer and of the editor (TK), in both languages: in a low window
/// they go on in more columns, every row seen; in the least window they stay inside it,
/// above the status bar.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn viewer_and_editor_keys_inside_the_window() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui;
    if own_folder("keys_list::tests::viewer_and_editor_keys_inside_the_window") {
        return;
    }
    let mut h = Harness::new(&folder("keys-viewer", &["a.png"]));
    let lists = long_lists();
    let [least_wide, least_high] = crate::frame::LEAST_WINDOW;
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        for ids in &lists {
            for (wide, high, whole) in [(2560.0, 520.0, true), (least_wide, least_high, false), (1280.0, 800.0, true)] {
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(wide, high));
                let mut columns = None;
                for _ in 0..3 {
                    let raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    h.ctx
                        .run_ui(raw, |ui| {
                            h.app.keys_window(ui.ctx(), ids, high - 30.0);
                            let room = egui::vec2(wide - 60.0, (high - 30.0 - 90.0).max(120.0));
                            let list = crate::keys_layout::lay(ui, &h.app.keys_groups(ids), room, super::preferred_columns(ids));
                            columns = Some((list.size(), room));
                        })
                        .textures_delta
                        .clear();
                }
                let area = h.ctx.memory(|m| m.area_rect(egui::Id::unique("viewer-keys"))).expect("the keys window drawn");
                assert!(area.left() >= 0.0 && area.top() >= 0.0 && area.right() <= wide && area.bottom() <= high - 30.0, "{lang} {ids:?} in {wide} × {high}: {area:?}");
                let (size, room) = columns.unwrap();
                assert!(!whole || (size.y <= room.y && size.x <= room.x), "{lang} {ids:?} in {wide} × {high}: not every row seen, {size:?} in {room:?}");
            }
        }
    }
}

/// TASZ: Ctrl+Z in the grid and in the panel on the left undoes the save of the pages of a PDF too, and their lists say so,
/// in the words of the guide.
#[test]
fn ctrl_z_of_the_grid_names_the_pdf() {
    for (lang, keys, guide) in [("en", "Ctrl + Z: ", include_str!("../docs/help/en/keyboard.md")), ("it", "Ctrl + Z: ", include_str!("../docs/help/it/keyboard.md"))] {
        for id in ["hint-grid-files", "hint-grid-panel-files"] {
            let text = crate::i18n::I18n::new(lang).t(id);
            let said = text.split(" | ").find_map(|row| row.strip_prefix(keys)).expect("no Ctrl + Z").to_lowercase();
            assert!(said.contains("pdf") && guide.replace("**", "").to_lowercase().contains(&said), "{lang}, {id}: {said:?}");
        }
    }
}

/// The grid's lists (Piero, 5/12): five groups, each with its title in both languages; the
/// keys of the box of the letters only while it is open, in the group of selecting; with the
/// keyboard in the panel on the left its own lists; dragging only in the guide.
#[test]
fn grid_keys_in_groups() {
    use crate::i18n::I18n;
    assert_eq!(super::grid_lists(Focus::Grid, false), ["hint-grid-move", "hint-grid-tab", "hint-grid-select", "hint-grid-files", "hint-grid-images", "hint-grid-other"]);
    assert_eq!(super::grid_lists(Focus::Grid, true), ["hint-grid-move", "hint-grid-tab", "hint-grid-select", "hint-grid-letters", "hint-grid-files", "hint-grid-images", "hint-grid-other"]);
    assert_eq!(super::grid_lists(Focus::Tree, true), super::grid_lists(Focus::Tree, false), "the box of the letters is the grid's");
    for (lang, drag) in [("en", "Drag"), ("it", "Trascin")] {
        let i18n = I18n::new(lang);
        for id in every_grid_lists().concat() {
            let text = i18n.t(id);
            assert!(!text.contains(drag) && !text.contains("hint-"), "{lang} {id}: {text}");
            if let Some(title) = super::group_title(id) {
                assert_ne!(i18n.t(title), title, "{lang}: {title} not translated");
            }
        }
    }
    assert_eq!(super::group_title("hint-grid-tab"), None);
    assert_eq!(super::group_title("hint-image"), None);
}

/// The double click in the key lists follows the Options (#349): every list of a viewer says
/// what it does, in both languages, with no placeholder left. On a PDF only outside the text: on
/// a word it selects it (TK8, Keys check of 18/12, point 3; `pdf_takes_double_click`).
#[test]
fn double_click_in_the_key_lists() {
    use crate::i18n::I18n;
    assert_eq!((super::double_keys(false), super::double_keys(true)), ("keys-double-grid", "keys-double-full"));
    let said = [
        ("en", "Double click", " outside the text", ": back to the grid", ": enter and leave full screen"),
        ("it", "Doppio clic", " fuori dal testo", ": torna alla griglia", ": entra ed esce dallo schermo intero"),
    ];
    for (lang, key, pdf, grid, full) in said {
        let i18n = I18n::new(lang);
        for id in ["hint-image", "hint-pano", "hint-video", "hint-audio", "hint-pdf", "hint-model", "hint-cad", "hint-cad-layouts"] {
            for (to_full, what) in [(false, grid), (true, full)] {
                let double = i18n.t(super::double_keys(to_full));
                let text = super::viewer_lists(id).iter().map(|l| i18n.t_args(l, &[("double", &double)])).collect::<Vec<_>>().join(" | ");
                let want = format!("{key}{}{what}", if id == "hint-pdf" { pdf } else { "" });
                assert!(text.contains(&want), "{lang} {id} {to_full}: {text}");
                assert_eq!(text.contains(&format!("{key}{what}")), id != "hint-pdf", "{lang} {id} {to_full}: {text}");
                assert!(!text.contains("$double") && !text.contains('{'), "{lang} {id} {to_full}: {text}");
            }
        }
    }
}

/// The lists of a screen without groups of its own: every `hint-*` text but those in groups
/// (the grid's, the viewer's, the editor's and the duplicates', `group_title`) and those of
/// "Now". None since #331 of 10/12.
fn screen_lists() -> Vec<&'static str> {
    let now = ["hint-address", "hint-pdf-find", "hint-pdf-selected", "hint-print-wait", "hint-jobs", "hint-phone-left", "hint-help-open", "hint-options-open", "hint-asking"];
    let ids = include_str!("../locales/en.ftl").lines().filter_map(|l| l.split_once(" = ")).map(|(id, _)| id);
    // The lists with Ctrl + P (#385) are texts of the lists above, not lists of their own.
    let grouped = |id: &str| super::group_title(id).is_some() || id.starts_with("hint-grid-");
    ids.filter(|id| id.starts_with("hint-") && !grouped(id) && !id.ends_with("-print") && !now.contains(id)).collect()
}

/// AD of 6/12, the Options open over the viewer: under "Now" the viewer's keys came with no
/// title and read as more keys of "Now". Every screen's lists are in groups with a title (TKG;
/// the editor and the duplicates, #331 of 10/12): none left without. With a window open, "Now"
/// first and the screen's own groups after it, with the same rows; Measure's keys and those of
/// the editor's tool are under "Now" already, so one "Now", the window's keys first in it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn screen_keys_have_a_title_under_now() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("keys_list::tests::screen_keys_have_a_title_under_now") {
        return;
    }
    assert_eq!(screen_lists(), Vec::<&str>::new(), "lists without groups");
    let mut h = Harness::new(&folder("keys-screen-title", &["a.png"]));
    let titles = |h: &Harness, now: &[&str], ids: &[&str]| h.app.shown_groups(now, ids).into_iter().map(|g| g.title).collect::<Vec<_>>();
    let open = ["hint-options-open"];
    let mut screens: Vec<(String, Vec<&str>)> = SCREENS.iter().map(|s| (s.to_string(), super::viewer_lists(s).to_vec())).collect();
    screens.extend(crate::edit_page::every_tool_keys().into_iter().map(|ids| (ids[0].to_string(), ids)));
    screens.push(("duplicates".into(), super::DUP_LISTS.to_vec()));
    for (lang, now) in [("en", "Now"), ("it", "Adesso")] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        let grid = super::grid_lists(Focus::Grid, false);
        assert_eq!(titles(&h, &open, &grid).len(), 6, "{lang}: the grid's five groups under Now");
        assert!(titles(&h, &[], &grid).iter().all(Option::is_some), "{lang}: the grid's groups");
        for (screen, ids) in &screens {
            let (under, alone) = (titles(&h, &open, ids), titles(&h, &[], ids));
            assert!(alone.iter().all(Option::is_some), "{lang} {screen}: a group without a title");
            let own_now = screen.starts_with("hint-measure-") || screen.starts_with("hint-edit-");
            assert_eq!(alone[0].as_deref() == Some(now), own_now, "{lang} {screen}: {alone:?}");
            let more = usize::from(!own_now);
            assert!(under.len() == ids.len() + more && under[0].as_deref() == Some(now) && under[more..] == alone[..], "{lang} {screen}: {under:?}");
            let rows: Vec<_> = h.app.shown_groups(&open, ids).into_iter().flat_map(|g| g.rows).collect();
            assert_eq!(rows, [h.app.keys_rows(&open), h.app.keys_rows(ids)].concat(), "{lang} {screen}: the rows changed");
        }
    }
    assert_eq!(super::preferred_columns(super::viewer_lists("hint-image")), 2);
    assert_eq!(super::preferred_columns(&["hint-edit-crop"]), 1);
    assert_eq!(super::preferred_columns(&super::grid_lists(Focus::Grid, false)), 2);
}

/// AD of 6/12: a screen's list with its title under "Now" still goes on in more columns in a
/// low window, every row seen (#331: a list shown by the pointer cannot be scrolled); a group
/// with a title was one block, as the grid's.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn titled_screen_keys_in_columns_in_a_low_window() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui;
    if own_folder("keys_list::tests::titled_screen_keys_in_columns_in_a_low_window") {
        return;
    }
    let mut h = Harness::new(&folder("keys-screen-low", &["a.png"]));
    let lists = long_lists();
    let (wide, high) = (2560.0, 520.0);
    let room = egui::vec2(wide - 60.0, high - 30.0 - 90.0);
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        for ids in &lists {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(wide, high))), ..Default::default() };
            let mut size = egui::Vec2::ZERO;
            h.ctx
                .run_ui(raw, |ui| {
                    let groups = h.app.shown_groups(&["hint-jobs", "hint-options-open"], ids);
                    size = crate::keys_layout::lay(ui, &groups, room, super::preferred_columns(ids)).size();
                })
                .textures_delta
                .clear();
            assert!(size.y <= room.y && size.x <= room.x, "{lang} {ids:?}: not every row seen, {size:?} in {room:?}");
        }
    }
}

/// TK8 (Keys check of 18/12, point 2): the grid's Tab row names the parts Tab goes through in
/// their order (`tab_order::step`: bookmarks, devices, network folders, then the folder tree),
/// in both languages. The network block came on 9/12, after the text.
#[test]
fn grid_tab_row_names_every_part_in_order() {
    let parts = [("en", ["bookmarks", "devices", "network folders", "the folders on the left"]), ("it", ["segnalibri", "dispositivi", "cartelle di rete", "le cartelle a sinistra"])];
    for (lang, names) in parts {
        let text = crate::i18n::I18n::new(lang).t("hint-grid-tab");
        let rows = super::key_rows(&text);
        let (_, tab) = rows.iter().find(|(k, _)| k.starts_with("Tab")).unwrap_or_else(|| panic!("{lang}: no Tab row in {text}"));
        let at: Vec<Option<usize>> = names.iter().map(|n| tab.rfind(n)).collect();
        assert!(at.iter().all(Option::is_some) && at.windows(2).all(|w| w[0] < w[1]), "{lang}: {tab}");
    }
}

/// TK8 (Keys check of 18/12, point 4): with the guide open, its row says every case where two
/// Esc close it (`App::help_esc`): the pointer over it, the keyboard in it (after Tab, or typing
/// in its search), and the guide over a window, wherever the pointer is (`under_guide`).
#[test]
fn guide_open_row_says_when_esc_closes_it() {
    for (lang, cases) in [("en", ["pointer", "keyboard", "over a window"]), ("it", ["puntatore", "tastiera", "sopra una finestra"])] {
        let text = crate::i18n::I18n::new(lang).t("hint-help-open");
        let rows = super::key_rows(&text);
        let (_, esc) = rows.iter().find(|(k, _)| k.starts_with("Esc")).unwrap_or_else(|| panic!("{lang}: no Esc row in {text}"));
        assert!(cases.iter().all(|c| esc.contains(c)), "{lang}: {esc}");
    }
}

/// The section of the keys page `md` under the heading starting with `heading`, to the next.
fn guide_section<'a>(md: &'a str, heading: &str) -> &'a str {
    let start = md.find(&format!("\n## {heading}")).unwrap_or_else(|| panic!("no section {heading}"));
    let rest = &md[start + 1..];
    rest[3..].find("\n## ").map_or(rest, |end| &rest[..end + 3])
}

const KEYS_PAGE: [(&str, &str); 2] = [("en", include_str!("../docs/help/en/keyboard.md")), ("it", include_str!("../docs/help/it/keyboard.md"))];

/// TK8 (Keys check of 18/12, point 7): the keys page ("this page has them all") has the Esc that
/// cancels a print being prepared, which the Keys button lists under "Now" (`hint-print-wait`).
#[test]
fn keys_page_has_the_esc_of_a_print() {
    for ((lang, md), heading) in KEYS_PAGE.into_iter().zip(["In the grid and the viewer", "Nella griglia e nel visore"]) {
        assert!(crate::i18n::I18n::new(lang).t("hint-print-wait").starts_with("Esc:"), "{lang}");
        let esc = guide_section(md, heading).lines().any(|l| l.starts_with("| Esc (") && l.contains("(print.md)"));
        assert!(esc, "{lang}: no row of Esc for a print in {heading}");
    }
}

/// CSG (24/12): Save as… has its key in the grid's Keys list and in the grid's table of the keys
/// page, in both languages.
#[test]
fn save_as_in_the_keys_of_the_grid() {
    for ((lang, md), heading) in KEYS_PAGE.into_iter().zip(["In the grid\n", "Nella griglia\n"]) {
        let i18n = crate::i18n::I18n::new(lang);
        let key = i18n.t("key-save-copy");
        let text = i18n.t(super::with_print("hint-grid-images"));
        assert!(super::key_rows(&text).iter().any(|(k, _)| *k == key), "{lang}: {text}");
        assert!(guide_section(md, heading).contains(&format!("| **{key}** |")), "{lang}: no {key} in {heading}");
    }
}

/// TK8 (Keys check of 18/12, point 8): every screen of the viewer whose Keys list has Ctrl + C
/// has it in its table of the keys page too.
#[test]
fn keys_page_has_ctrl_c_where_the_list_has_it() {
    let tables = [
        ("hint-image", "In the viewer: images", "Nel visore: immagini"),
        ("hint-pdf", "In the viewer: PDF", "Nel visore: documenti PDF"),
        ("hint-model", "In the viewer: 3D models", "Nel visore: modelli 3D"),
        ("hint-cad", "In the viewer: CAD drawings", "Nel visore: disegni CAD"),
    ];
    for (lang, md) in KEYS_PAGE {
        let i18n = crate::i18n::I18n::new(lang);
        for (screen, en, it) in tables {
            let listed = super::viewer_lists(screen).iter().any(|id| super::key_rows(&i18n.t_args(id, &[("double", "x")])).iter().any(|(k, _)| *k == "Ctrl + C"));
            assert!(listed, "{lang} {screen}: no Ctrl + C in the list");
            let heading = if lang == "en" { en } else { it };
            assert!(guide_section(md, heading).contains("| **Ctrl + C** |"), "{lang}: no Ctrl + C in {heading}");
        }
    }
}
