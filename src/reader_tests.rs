//! What a screen reader says of the grid and of the left panel (`App::reader_on`): the item the
//! arrows and Tab are on, after every move, with egui's own keyboard on nothing. Made-up folders,
//! devices and shares.

use eframe::egui::{self, Key, Modifiers};

use crate::audit_family_1::{Harness, folder, own_folder};
use crate::bookmarks::Bookmark;
use crate::devices::Device;
use crate::grid_list::View;
use crate::network::Share;
use crate::tree::Focus;

/// The app in English on the folder `name` of this run, a screen reader on: the folders "Lake" and
/// "Sea" (with d.png), then a.png, b.png and c.png.
fn on_folder(name: &str, view: View) -> Harness {
    folder(&format!("{name}/Lake"), &[]);
    folder(&format!("{name}/Sea"), &["d.png"]);
    opened(&folder(name, &["a.png", "b.png", "c.png"]), view)
}

fn opened(dir: &std::path::Path, view: View) -> Harness {
    let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.view = view);
    h.until(|a| a.items() > 0 && a.listing_pending.is_empty(), "the folder listed");
    h.app.i18n = crate::i18n::I18n::new("en");
    h.ctx.enable_accesskit();
    // What the threads of the start send (devices, shares) is taken in.
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.app.focus = Focus::Grid;
    h
}

/// The item heard is `want`, alone or with what the columns say after it.
fn is(heard: Option<&str>, want: &str) -> bool {
    heard.is_some_and(|n| n == want || n.starts_with(&format!("{want}, ")))
}

/// The next frame says `want`, and egui's keyboard is on nothing.
#[track_caller]
fn says(h: &mut Harness, want: &str, when: &str) {
    h.frame(Vec::new());
    let heard = h.heard();
    assert!(is(heard.as_deref(), want), "{when}: {heard:?}, not {want:?}");
    assert_eq!(h.ctx.memory(|m| m.focused()), None, "{when}: a control of egui has the keyboard");
}

/// The arrows, Tab, Shift with the arrows, all selected, another folder: in both views.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_item_of_the_grid() {
    if own_folder("tab_order::reader_tests::the_item_of_the_grid") {
        return;
    }
    for view in [View::Grid, View::Details] {
        let mut h = on_folder(&format!("reader-{view:?}"), view);
        let mut press = |key, modifiers, want: &str| {
            h.key_with(key, modifiers);
            says(&mut h, want, &format!("{view:?}, {modifiers:?} {key:?}"));
        };
        let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
        press(Key::ArrowRight, none, "Lake, Folder");
        press(Key::ArrowLeft, none, "Parent folder");
        press(Key::ArrowRight, none, "Lake, Folder");
        press(Key::Tab, none, "Sea, Folder");
        press(Key::Tab, shift, "Lake, Folder");
        press(Key::End, none, "c.png");
        press(Key::ArrowLeft, none, "b.png");
        // Several selected: the one the arrows move.
        press(Key::ArrowLeft, shift, "a.png");
        press(Key::A, Modifiers::COMMAND, "a.png");
        press(Key::ArrowLeft, none, "Sea, Folder");
        assert!(h.app.marked.is_empty());
        h.key(Key::Enter);
        h.until(|a| a.dir.ends_with("/Sea/") && !a.files().is_empty(), "Sea opened");
        h.key(Key::ArrowRight);
        says(&mut h, "d.png", "in another folder");
    }
}

/// Bookmarks, devices, shares and the tree, with Tab and with the arrows.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_row_of_the_panel() {
    if own_folder("tab_order::reader_tests::the_row_of_the_panel") {
        return;
    }
    let mut h = on_folder("reader-panel", View::Grid);
    let here = h.app.dir.clone();
    let mark = |name: &str, address: String| Bookmark { name: name.into(), address };
    h.app.settings.bookmarks = vec![mark("Made up", format!("/{here}")), mark("Faraway", format!("/{here}Sea/"))];
    let stick = |name: &str| Device { name: name.into(), path: format!("/media/made-up/{name}/"), phone: false, serial: None, block: None, internal: false };
    h.app.devices = vec![stick("STICK ONE"), stick("STICK TWO")];
    let share = |name: &str| Share { name: format!("{name} (nas)"), path: format!("/made-up/{name}/"), unc: None };
    h.app.shares.network = vec![share("media"), share("photos")];
    h.app.settings.network_recent.clear();
    h.until(|a| a.tree_rows.iter().any(|(_, d)| *d == here), "the open folder in the tree");
    h.key(Key::End);
    says(&mut h, "c.png", "the last item");
    let rows = ["Made up, Folder", "Faraway, Folder", "STICK ONE", "STICK TWO", "media (nas)", "photos (nas)", "reader-panel"];
    for want in rows {
        h.key(Key::Tab);
        says(&mut h, want, "Tab");
    }
    for want in rows.iter().rev().skip(1) {
        h.key_with(Key::Tab, Modifiers::SHIFT);
        says(&mut h, want, "Shift+Tab");
    }
    for (from, second, first) in [(Focus::Bookmarks(0), rows[1], rows[0]), (Focus::Devices(0), rows[3], rows[2]), (Focus::Network(0), rows[5], rows[4])] {
        h.app.focus = from;
        h.key(Key::ArrowDown);
        says(&mut h, second, "↓");
        h.key(Key::ArrowUp);
        says(&mut h, first, "↑");
    }
    // The tree: open, its first folder, the one after, back, up.
    h.app.focus = Focus::Tree;
    says(&mut h, "reader-panel", "in the tree");
    let open = |a: &crate::App| a.tree_rows.iter().any(|(_, d)| *d == format!("{here}Sea/"));
    if !open(&h.app) {
        h.key(Key::ArrowRight);
        h.until(open, "the folder open in the tree");
    }
    for (key, want) in [(Key::ArrowRight, "Lake, closed folder"), (Key::ArrowDown, "Sea, closed folder"), (Key::ArrowUp, "Lake, closed folder"), (Key::ArrowUp, "reader-panel, open folder")] {
        h.key(key);
        says(&mut h, want, &format!("{key:?} in the tree"));
    }
}

/// A row of the tree says whether it is open, after → and ← too, and so does a stick in use, as a
/// state and in words (`tab_order::OPEN_IN_WORDS`), in English and in Italian; an
/// item of the grid and a stick not in use, which do not open there, say nothing of it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_folder_opened_and_closed() {
    if own_folder("tab_order::reader_tests::a_folder_opened_and_closed") {
        return;
    }
    let mut wrong = Vec::new();
    for (lang, open_said, closed_said) in [("en", "open folder", "closed folder"), ("it", "cartella aperta", "cartella chiusa")] {
        let folder = format!("reader-open-{lang}");
        let mut h = on_folder(&folder, View::Grid);
        h.app.i18n = crate::i18n::I18n::new(lang);
        let here = h.app.dir.clone();
        let stick = |name: &str, path: String| Device { name: name.into(), path, phone: false, serial: None, block: None, internal: false };
        h.until(|a| a.tree_rows.iter().any(|(_, d)| *d == here), "the open folder in the tree");
        h.key(Key::ArrowRight);
        says(&mut h, "Lake", "in the grid");
        assert_eq!(h.heard_open(), None, "an item of the grid");
        for (from, name) in [(Focus::Tree, folder.as_str()), (Focus::Devices(1), "STICK")] {
            if from != Focus::Tree {
                h.app.devices = vec![stick("OTHER", "/media/made-up/OTHER/".into()), stick("STICK", format!("/{here}"))];
                h.app.focus = Focus::Devices(0);
                says(&mut h, "OTHER", "a stick not in use");
                assert_eq!((h.heard_open(), h.heard().as_deref()), (None, Some("OTHER")), "a stick not in use");
            }
            h.app.focus = from;
            says(&mut h, name, "before the arrows");
            // ← on a folder closed goes to the one above: only when it is open.
            let is_open = |h: &Harness| {
                let (id, _) = h.app.tree_rows.iter().find(|(_, d)| *d == here).unwrap();
                egui::collapsing_header::CollapsingState::load(&h.ctx, *id).is_some_and(|s| s.is_open())
            };
            if is_open(&h) {
                h.key(Key::ArrowLeft);
            }
            for key in [Key::ArrowRight, Key::ArrowLeft, Key::ArrowRight] {
                h.key(key);
                says(&mut h, name, &format!("{key:?}"));
                let open = key == Key::ArrowRight;
                assert_eq!(is_open(&h), open, "{name}, {key:?}");
                let want = format!("{name}, {}", if open { open_said } else { closed_said });
                if h.heard_open() != Some(open) || h.heard().as_ref() != Some(&want) {
                    wrong.push(format!("{want}, {key:?}: said {:?}, open {:?}", h.heard(), h.heard_open()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A stick in use is a tree in the Devices block: its name, then its folders.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_stick_in_use() {
    if own_folder("tab_order::reader_tests::the_stick_in_use") {
        return;
    }
    let mut h = on_folder("reader-stick", View::Grid);
    let here = h.app.dir.clone();
    h.app.devices = vec![Device { name: "STICK".into(), path: format!("/{here}"), phone: false, serial: None, block: None, internal: false }];
    h.until(|a| a.tree_rows.iter().any(|(_, d)| *d == format!("{here}Lake/")), "the folders of the stick");
    h.app.focus = Focus::Devices(0);
    says(&mut h, "STICK", "the stick");
    h.key(Key::ArrowDown);
    says(&mut h, "Lake, closed folder", "its first folder");
}

/// Under a window, the guide or a menu the item is not said; closed, it is again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_under_a_window() {
    if own_folder("tab_order::reader_tests::nothing_under_a_window") {
        return;
    }
    let mut h = on_folder("reader-window", View::Details);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowRight);
    says(&mut h, "Sea, Folder", "before any window");
    let quiet = |h: &mut Harness, what: &str| {
        for _ in 0..3 {
            h.blur();
            h.frame(Vec::new());
            assert!(!is(h.heard().as_deref(), "Sea"), "{what}: the item under it is said");
        }
    };
    h.app.options = true;
    quiet(&mut h, "Options");
    h.app.options = false;
    h.blur();
    says(&mut h, "Sea, Folder", "Options closed");
    h.app.help.open = true;
    quiet(&mut h, "the guide");
    h.app.help.open = false;
    h.blur();
    says(&mut h, "Sea, Folder", "the guide closed");
    h.app.act = Some(crate::actions::Act::Rename(None));
    h.frame(Vec::new());
    assert!(h.app.rename.is_some(), "Rename not open");
    quiet(&mut h, "Rename");
    h.app.rename = None;
    h.blur();
    says(&mut h, "Sea, Folder", "Rename closed");
    let sea = crate::grid_list::tests::row(&h, 2, 100.0);
    h.click_with(sea, egui::PointerButton::Secondary);
    assert!(egui::Popup::is_any_open(&h.ctx), "no menu on the right click");
    quiet(&mut h, "the menu");
    h.key(Key::Escape);
    says(&mut h, "Sea, Folder", "the menu closed");
}

/// While the grid scrolls to the item the arrows went to, out of sight before, that item is
/// already said, and never the window alone: a reader would say its title at every row.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_item_the_grid_scrolls_to() {
    if own_folder("tab_order::reader_tests::the_item_the_grid_scrolls_to") {
        return;
    }
    let names: Vec<String> = (0..300).map(|i| format!("n{i:03}.png")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut wrong = Vec::new();
    for view in [View::Grid, View::Details] {
        let mut h = opened(&folder(&format!("reader-scroll-{view:?}"), &names), view);
        for key in [Key::End, Key::ArrowUp, Key::Home, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown] {
            h.key(key);
            let want = if h.app.cursor { names[h.app.selected] } else { "Parent folder" };
            // Longer than the scroll lasts.
            let missed: Vec<_> = (0..60).filter_map(|i| {
                h.frame(Vec::new());
                let heard = h.heard();
                (!is(heard.as_deref(), want)).then_some((i, heard))
            }).collect();
            if !missed.is_empty() {
                wrong.push(format!("{view:?}, {key:?} to {want}: {} frames, first {:?}", missed.len(), missed[0]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
