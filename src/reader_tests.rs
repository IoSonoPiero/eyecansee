//! What a screen reader says of the grid and of the left panel (`App::reader_on`): the item the
//! arrows and Tab are on, after every move, with egui's own keyboard on nothing. Made-up folders,
//! devices and shares.

use eframe::egui::{self, Key, Modifiers};

use crate::audit_family_1::{Harness, Order, folder, modifier_events, own_folder};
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
    crate::devices::UNWATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.view = view);
    h.until(|a| a.items() > 0 && a.listing_pending.is_empty(), "the folder listed");
    h.app.i18n = crate::i18n::I18n::new("en");
    h.ctx.enable_accesskit();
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

/// A folder opened and left, twice: the item is said again on the way back, as one the reader has
/// not seen (Orca says nothing of one it saw go), the grid where it is without a reader; in the
/// same folder it stays the same one, read again too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn back_from_a_folder() {
    if own_folder("tab_order::reader_tests::back_from_a_folder") {
        return;
    }
    let subs: Vec<String> = (0..60).map(|i| format!("sub{i:02}")).collect();
    let mut wrong = Vec::new();
    for view in [View::Grid, View::Details] {
        let name = format!("reader-back-{view:?}");
        for sub in &subs {
            folder(&format!("{name}/{sub}"), &["d.png"]);
        }
        let dir = folder(&name, &["a.png"]);
        // Where the name of the folder is painted at each step, without a reader and with it.
        let places = [false, true].map(|reader| {
            let mut h = opened(&dir, view);
            if !reader {
                h.ctx.disable_accesskit();
            }
            h.keep_painted = true;
            let here = h.app.dir.clone();
            h.key(Key::End);
            h.key(Key::ArrowLeft);
            let mut seen = Vec::new();
            let mut places = Vec::new();
            let mut settled = |h: &mut Harness, when: &str| {
                // Longer than the grid scrolls.
                (0..60).for_each(|_| h.frame(Vec::new()));
                assert_eq!((h.app.cursor, h.app.selected), (true, 59), "{when}");
                // Not the row of the tree, at the left.
                places.push(h.painted.iter().filter(|(t, r)| t == "sub59" && r.left() > 245.0).map(|(_, r)| *r).collect::<Vec<_>>());
                if reader {
                    says(h, "sub59", when);
                    seen.push(h.heard_id());
                }
            };
            settled(&mut h, "before");
            for _ in 0..2 {
                h.app.relist(here.clone());
                h.until(|a| !a.relisting.contains(&here), "the folder read again");
                settled(&mut h, "read again");
                h.key(Key::Enter);
                h.until(|a| a.dir.ends_with("sub59/") && !a.files().is_empty(), "the folder opened");
                h.key(Key::Backspace);
                h.until(|a| a.dir == here && a.items() == 61, "back");
                settled(&mut h, "back");
            }
            h.key(Key::ArrowRight);
            assert_eq!(h.app.selected, 60, "the arrows do not go on from it");
            if reader && !(seen[0] == seen[1] && seen[2] == seen[3] && seen[1] != seen[2] && seen[3] != seen[4] && seen[0] != seen[4]) {
                wrong.push(format!("{view:?}: the same item back, or another in the same folder: {seen:?}"));
            }
            places
        });
        assert!(places[0].iter().all(|p| !p.is_empty()), "{view:?}: the folder not painted");
        if places[0] != places[1] {
            wrong.push(format!("{view:?}: the grid is not where it is without a reader: {places:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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

/// The frames after what was done until now: what they said by themselves is `want`, once each.
fn told(h: &mut Harness, want: &[&str], when: &str, wrong: &mut Vec<String>) {
    // Longer than any of it takes; what is said again at every frame shows.
    (0..10).for_each(|_| h.frame(Vec::new()));
    let said = std::mem::take(&mut h.announced);
    if said != want {
        wrong.push(format!("{when}: said {said:?}, not {want:?}"));
    }
}

/// The menus from the keyboard: F10, the arrows, a submenu, Esc, over the grid and from the field
/// of the address: the menu or the entry lit, the deepest.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_menus_from_the_keyboard() {
    use crate::menu::keys_ui::{nav, open_texts};
    if own_folder("tab_order::reader_tests::the_menus_from_the_keyboard") {
        return;
    }
    let mut wrong = Vec::new();
    for field in [false, true] {
        let mut h = on_folder(&format!("reader-menus-{field}"), View::Grid);
        h.key(Key::End);
        if field {
            h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
            (0..3).for_each(|_| h.frame(Vec::new()));
            assert!(h.ctx.memory(|m| m.focused()).is_some(), "the field of the address has not the keyboard");
        }
        let menus = ["menu-file", "menu-edit", "menu-image", "menu-view"].map(|id| h.app.i18n.t(id));
        let mut press = |h: &mut Harness, key: Key| {
            h.key(key);
            (0..3).for_each(|_| h.frame(Vec::new()));
            let at = nav(&h.ctx);
            let texts = open_texts(&h.ctx);
            // The entry lit in the menu, or in its submenu when one is there.
            let lit = at.sub.unwrap_or(at.lit).and_then(|i| texts.get(i).cloned());
            let want = lit.unwrap_or_else(|| menus[at.menu].clone());
            let heard = h.heard();
            if !heard.as_ref().is_some_and(|n| n.contains(&want)) {
                wrong.push(format!("from the field {field}, {key:?}, {at:?}: {heard:?}, not {want:?}"));
            }
            at
        };
        assert!(press(&mut h, Key::F10).on, "F10 did not light the bar");
        for _ in 0..3 {
            press(&mut h, Key::ArrowRight);
        }
        assert!(press(&mut h, Key::ArrowDown).open, "↓ did not open the menu");
        // Down to the first submenu, and in it.
        let into = (0..20).any(|_| {
            press(&mut h, Key::ArrowDown);
            press(&mut h, Key::ArrowRight).sub.is_some()
        });
        assert!(into, "no submenu reached, {:?}", nav(&h.ctx));
        press(&mut h, Key::ArrowDown);
        while nav(&h.ctx).on {
            h.key(Key::Escape);
        }
        if !field {
            says(&mut h, "c.png", "the menus closed");
        }
        assert_eq!(h.announced, Vec::<String>::new(), "the grid and the menus say nothing by themselves");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The viewer says the file it goes to and the zoom a key gives, each once: nothing with the
/// wheel, the pinch, in the slideshow, nor while nothing changes; the same file again, once more.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_file_and_the_zoom_of_the_viewer() {
    if own_folder("tab_order::reader_tests::the_file_and_the_zoom_of_the_viewer") {
        return;
    }
    let mut wrong = Vec::new();
    let mut h = opened(&folder("reader-viewer", &["a.png", "b.png", "c.png"]), View::Grid);
    let shown = |a: &crate::App| a.viewing.is_some() && a.zoom_of == a.viewing;
    let percent = |h: &Harness| crate::zoom::percent_text(h.app.zoom_shown, ".", "%");
    h.app.activate(0);
    h.until(shown, "the picture shown");
    told(&mut h, &["a.png"], "opened", &mut wrong);
    for (key, want) in [(Key::ArrowRight, "b.png"), (Key::ArrowRight, "c.png"), (Key::ArrowLeft, "b.png")] {
        h.key(key);
        h.until(shown, "the picture shown");
        told(&mut h, &[want], &format!("{key:?}"), &mut wrong);
    }
    let fitted = percent(&h);
    for key in [Key::Plus, Key::Plus, Key::Minus, Key::Num0] {
        let before = percent(&h);
        h.key(key);
        let now = percent(&h);
        assert_ne!(before, now, "{key:?} did not zoom");
        told(&mut h, &[&now], &format!("{key:?}"), &mut wrong);
    }
    assert_eq!(percent(&h), fitted);
    // The wheel and the pinch zoom without a word, then the wheel changes file.
    let over = egui::Event::PointerMoved(egui::pos2(640.0, 400.0));
    let wheel = |y| egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE };
    h.app.settings.wheel_zoom = true;
    h.frame(vec![over.clone()]);
    for (what, event) in [("the wheel", wheel(1.0)), ("the pinch", egui::Event::Zoom(1.4))] {
        let before = percent(&h);
        h.frame(vec![over.clone(), event]);
        assert_ne!(before, percent(&h), "{what} did not zoom");
        told(&mut h, &[], &format!("{what} zooms"), &mut wrong);
    }
    h.app.settings.wheel_zoom = false;
    let before = h.app.viewing;
    h.frame(vec![over, wheel(-1.0)]);
    assert_ne!(before, h.app.viewing, "the wheel did not change file");
    h.until(shown, "the picture shown");
    told(&mut h, &[], "the wheel changes file", &mut wrong);
    // The slideshow, moved with the arrows too.
    let ctx = h.ctx.clone();
    let path = h.app.files()[0].path.clone();
    h.app.start_show(&ctx, Some(path));
    h.frame(Vec::new());
    h.key(Key::ArrowRight);
    assert!(h.app.show.is_some(), "no slideshow");
    told(&mut h, &[], "the slideshow", &mut wrong);
    h.app.show = None;
    h.app.close_viewer();
    told(&mut h, &[], "the grid", &mut wrong);
    for _ in 0..2 {
        h.app.activate(1);
        h.until(shown, "the picture shown");
        told(&mut h, &["b.png"], "the same file again", &mut wrong);
        h.app.close_viewer();
        h.frame(Vec::new());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How many are selected, as the status bar writes it, once Shift or Ctrl is up: Ctrl + A, Shift
/// with an arrow held, a change from many to fewer; nothing while they are down, for one item
/// alone, nor when the selection ends.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn how_many_are_selected() {
    if own_folder("tab_order::reader_tests::how_many_are_selected") {
        return;
    }
    let mut wrong = Vec::new();
    for view in [View::Grid, View::Details] {
        let mut h = opened(&folder(&format!("reader-marked-{view:?}"), &["a.png", "b.png", "c.png", "d.png"]), view);
        let selected = |h: &Harness, n: u64| {
            let size = h.app.human_size(n * h.app.files()[0].size);
            h.app.i18n.t_args("status-marked", &[("n", &n.to_string()), ("size", &size)])
        };
        let held = |down| if down { Modifiers::SHIFT } else { Modifiers::NONE };
        h.key(Key::ArrowRight);
        told(&mut h, &[], "one item", &mut wrong);
        // Shift down, the arrow held, Shift up.
        h.shift(true, Order::Linux);
        let hold = |repeat| egui::Event::Key { key: Key::ArrowRight, physical_key: None, pressed: true, repeat, modifiers: held(true) };
        for repeat in [false, true] {
            h.frame(vec![hold(repeat)]);
            told(&mut h, &[], &format!("{view:?}, Shift down"), &mut wrong);
        }
        assert_eq!(h.app.marked.len(), 3, "Shift and the arrow do not select");
        assert!(is(h.heard().as_deref(), "c.png"), "{:?}", h.heard());
        h.shift(false, Order::Linux);
        let want = selected(&h, 3);
        told(&mut h, &[&want], &format!("{view:?}, Shift up"), &mut wrong);
        h.key(Key::ArrowLeft);
        assert!(h.app.marked.is_empty());
        told(&mut h, &[], "the selection ended", &mut wrong);
        h.frame(modifier_events(Key::ControlLeft, Modifiers::COMMAND | Modifiers::CTRL, true, Order::Linux));
        h.key_with(Key::A, Modifiers::COMMAND | Modifiers::CTRL);
        assert_eq!(h.app.marked.len(), 4, "Ctrl + A does not select");
        told(&mut h, &[], "Ctrl down", &mut wrong);
        h.frame(modifier_events(Key::ControlLeft, Modifiers::COMMAND | Modifiers::CTRL, false, Order::Linux));
        let want = selected(&h, 4);
        told(&mut h, &[&want], &format!("{view:?}, Ctrl + A"), &mut wrong);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The Options, Save as, Convert and Resize say their title when they open, over the grid and over
/// the viewer, which says its file again once they close; the editor has its picture in the name
/// of the window.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn what_opens_says_its_title() {
    use crate::App;
    if own_folder("tab_order::reader_tests::what_opens_says_its_title") {
        return;
    }
    let mut wrong = Vec::new();
    let mut h = opened(&folder("reader-opened", &["a.png", "b.png"]), View::Grid);
    h.key(Key::ArrowRight);
    let a = h.app.files()[0].path.clone();
    let open = |app: &mut App, title: &str, path: String| match title {
        "options-title" => app.options = true,
        "convert-title" => app.act = Some(crate::actions::Act::Convert(Some(path))),
        "batch-title" => app.open_batch(Some(path)),
        _ => app.open_resize(Some(path)),
    };
    for viewer in [false, true] {
        let back: &[&str] = if viewer { &["a.png"] } else { &[] };
        if viewer {
            h.app.activate(0);
            h.until(|a| a.zoom_of == Some(0), "the picture shown");
            told(&mut h, back, "the viewer", &mut wrong);
        }
        for title in ["options-title", "convert-title", "batch-title", "batch-title-resize"] {
            open(&mut h.app, title, a.clone());
            let want = h.app.i18n.t(title);
            told(&mut h, &[&want], &format!("{title}, viewer {viewer}"), &mut wrong);
            assert!(h.app.options || h.app.convert.is_some() || h.app.batch.is_some(), "{title} not open");
            (h.app.options, h.app.convert, h.app.batch) = (false, None, None);
            told(&mut h, back, &format!("{title} closed, viewer {viewer}"), &mut wrong);
        }
        h.app.open_editor(Some(a.clone()), crate::edit_page::Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        told(&mut h, &[], "the editor", &mut wrong);
        if cfg!(target_os = "linux") && h.window_named() != Some("a.png - EyeCanSee") {
            wrong.push(format!("the editor, viewer {viewer}: the window is {:?}", h.window_named()));
        }
        h.app.editor = None;
        told(&mut h, back, &format!("the editor closed, viewer {viewer}"), &mut wrong);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An error in the bar is said whole when it comes, once, and again when it comes back; not in a
/// slideshow. On Linux the window has its title as its name, in the viewer "EyeCanSee".
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_error_of_the_bar_and_the_name_of_the_window() {
    if own_folder("tab_order::reader_tests::an_error_of_the_bar_and_the_name_of_the_window") {
        return;
    }
    let mut wrong = Vec::new();
    let dir = folder("reader-error", &["a.png", "c.png"]);
    // Not a picture at all: made up, named as one.
    std::fs::write(dir.join("b.png"), b"not a picture, made up for the test").unwrap();
    let mut h = opened(&dir, View::Grid);
    let named = |h: &Harness, when: &str, wrong: &mut Vec<String>| {
        // The title in the grid; in the viewer, which says the file by itself, the program alone.
        let name = if h.app.viewing.is_some() || h.app.show.is_some() { "EyeCanSee" } else { h.app.title.as_str() };
        let want = cfg!(target_os = "linux").then_some(name);
        if h.window_named() != want {
            wrong.push(format!("{when}: the window is {:?}, not {want:?}", h.window_named()));
        }
    };
    named(&h, "the grid", &mut wrong);
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "the picture shown");
    told(&mut h, &["a.png"], "opened", &mut wrong);
    named(&h, "the viewer", &mut wrong);
    assert!(h.app.title.starts_with("a.png (1 of 3)"), "{}", h.app.title);
    for back in [Key::ArrowLeft, Key::ArrowRight] {
        // Read ahead: its error comes with it, and has its name.
        h.until(|a| a.full.contains_key(&1), "the damaged file read ahead");
        h.key(if back == Key::ArrowLeft { Key::ArrowRight } else { Key::ArrowLeft });
        h.until(|a| a.viewing == Some(1) && a.viewer_error().is_some(), "the damaged file read");
        let error = h.app.viewer_error().unwrap();
        assert!(error.contains("b.png"), "{error}");
        told(&mut h, &[&error], "a damaged file", &mut wrong);
        h.key(back);
        h.until(|a| a.zoom_of == a.viewing, "the picture shown");
        told(&mut h, &[if back == Key::ArrowLeft { "a.png" } else { "c.png" }], "past it", &mut wrong);
        if back == Key::ArrowLeft {
            h.app.viewing = Some(2);
            h.until(|a| a.zoom_of == a.viewing, "the picture shown");
            told(&mut h, &["c.png"], "the last", &mut wrong);
        }
    }
    h.app.close_viewer();
    told(&mut h, &[], "back to the grid", &mut wrong);
    named(&h, "back to the grid", &mut wrong);
    assert!(h.app.title.contains("reader-error"), "{}", h.app.title);
    let ctx = h.ctx.clone();
    let path = h.app.files()[0].path.clone();
    h.app.start_show(&ctx, Some(path));
    h.app.error = Some("Made-up error: of the slideshow.".into());
    told(&mut h, &[], "an error in the slideshow", &mut wrong);
    assert!(h.app.show.is_some() && h.app.error.is_some());
    named(&h, "the slideshow", &mut wrong);
    h.app.show = None;
    h.app.error = Some("Made-up error: after the slideshow.".into());
    told(&mut h, &["Made-up error: after the slideshow."], "an error in the grid", &mut wrong);
    h.app.error = None;
    told(&mut h, &[], "the bar closed", &mut wrong);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A Save that fails during a slideshow (ORCPRE, Piero, 25/12): nothing is said over the pictures,
/// and its error once as the slideshow ends, though the bar goes with it; the text stays there for a
/// reader that asks for it after. Nothing without an error, nor of one closed with its ✕ meanwhile
/// or said before the slideshow.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_error_of_the_slideshow_is_said_as_it_ends() {
    if own_folder("tab_order::reader_tests::an_error_of_the_slideshow_is_said_as_it_ends") {
        return;
    }
    let mut wrong = Vec::new();
    let mut h = opened(&folder("reader-show-error", &["a.png", "b.png"]), View::Grid);
    let ctx = h.ctx.clone();
    let [a, b] = [0, 1].map(|i| h.app.files()[i].path.clone());
    let failed = |h: &mut Harness| {
        h.app.on_replaced(&h.ctx.clone(), &h.app.base.clone(), b.clone(), Err(("error-detail", "made-up server: no answer".into())));
        h.app.error.clone().expect("no error of the Save")
    };
    for viewer in [false, true] {
        if viewer {
            h.app.activate(0);
            h.until(|a| a.zoom_of == Some(0), "the picture shown");
            told(&mut h, &["a.png"], "opened", &mut wrong);
        }
        // The same error the second time: said again.
        for end in ["Esc", "Esc", "by itself"] {
            let when = format!("{end}, viewer {viewer}");
            h.app.start_show(&ctx, Some(a.clone()));
            told(&mut h, &[], &format!("{when}: the slideshow"), &mut wrong);
            let error = failed(&mut h);
            told(&mut h, &[], &format!("{when}: the Save failed"), &mut wrong);
            assert!(h.app.show.is_some() && h.app.error.is_some(), "{when}");
            if end == "Esc" {
                h.key(Key::Escape);
            } else {
                h.app.show = None;
                h.app.viewing = viewer.then_some(0);
            }
            told(&mut h, &[&error], &format!("{when}: ended"), &mut wrong);
            assert!(h.app.show.is_none() && h.app.error.is_none(), "{when}: the bar stayed");
            if !h.nodes().iter().any(|n| n.role() == egui::accesskit::Role::Alert && n.label() == Some(&error)) {
                wrong.push(format!("{when}: the text is gone"));
            }
        }
        h.app.start_show(&ctx, Some(a.clone()));
        h.frame(Vec::new());
        h.key(Key::Escape);
        told(&mut h, &[], &format!("no error, viewer {viewer}"), &mut wrong);
        h.app.start_show(&ctx, Some(a.clone()));
        failed(&mut h);
        h.frame(Vec::new());
        h.app.error = None;
        h.frame(Vec::new());
        h.key(Key::Escape);
        told(&mut h, &[], &format!("closed with its ✕, viewer {viewer}"), &mut wrong);
        // Said where it came: the slideshow after it has none.
        let error = failed(&mut h);
        told(&mut h, &[&error], &format!("before the slideshow, viewer {viewer}"), &mut wrong);
        h.app.start_show(&ctx, Some(a.clone()));
        h.frame(Vec::new());
        h.key(Key::Escape);
        told(&mut h, &[], &format!("said before the slideshow, viewer {viewer}"), &mut wrong);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The drop-down lists say the entry chosen after their name, with a name of their own or a label
/// beside them (on Windows a reader has it from the value).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_choice_of_a_list() {
    use egui::accesskit::Role;
    if own_folder("tab_order::reader_tests::the_choice_of_a_list") {
        return;
    }
    let mut wrong = Vec::new();
    let mut h = opened(&folder("reader-lists", &["a.png", "b.png"]), View::Grid);
    // Without a `value`, any.
    let mut check = |h: &mut Harness, name: &str, value: Option<&str>| {
        (0..3).for_each(|_| h.frame(Vec::new()));
        let lists: Vec<_> = h.nodes().into_iter().filter(|n| n.role() == Role::ComboBox).map(|n| (n.label().map(str::to_string), n.value().map(str::to_string))).collect();
        let said = |l: &Option<String>, v: &str| l.as_deref() == Some(&format!("{name}, {v}")) || cfg!(windows);
        if !lists.iter().any(|(l, v)| v.as_deref().is_some_and(|v| !v.is_empty() && value.is_none_or(|w| w == v) && said(l, v))) {
            wrong.push(format!("no list {name:?} with {value:?}: {lists:?}"));
        }
    };
    let t = |h: &Harness, id: &str| h.app.i18n.t(id);
    let a = h.app.files()[0].path.clone();
    h.app.open_batch(Some(a.clone()));
    let (name, same) = (t(&h, "convert-format"), t(&h, "batch-same-format"));
    check(&mut h, &name, Some(crate::encode::Format::Jpeg.label()));
    h.app.batch_form.as_mut().unwrap().format = None;
    check(&mut h, &name, Some(&same));
    h.app.batch = None;
    // Its label drawn with it.
    h.app.open_resize(Some(a.clone()));
    let (filter, lanczos) = (t(&h, "batch-filter"), t(&h, "batch-filter-lanczos"));
    check(&mut h, &filter, Some(&lanczos));
    h.app.batch = None;
    // Labelled by "Format:".
    h.app.act = Some(crate::actions::Act::Convert(Some(a)));
    h.until(|a| a.convert.is_some(), "Save as open");
    check(&mut h, &name, None);
    h.app.convert = None;
    // Labelled by the text beside it.
    h.app.open_address = Some(crate::address::AddressForm::new());
    let name = t(&h, "addr-protocol");
    check(&mut h, &name, Some("FTP"));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
