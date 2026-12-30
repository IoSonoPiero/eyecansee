//! The Keys list with the keyboard in the panel on the left (#384): in each of its blocks, the
//! list against what the keys really do there. Nothing here reaches the desktop, a device or the
//! system clipboard: the devices, shares and bookmarks are folders of the test, no message of the
//! real ones comes in while a key is pressed (`press`), and Ctrl + P is never pressed (`does`).

use std::path::Path;

use eframe::egui::{self, Event, Key, Modifiers, collapsing_header::CollapsingState};

use crate::grid_list::View;
use crate::Focus;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::devices::Device;
use crate::loader::Msg;

/// The keys of the row label `keys` one by one: "Ctrl + C, Ctrl + X" → two; the arrows of
/// "↓ ↑ → ← in the folders on the left" → four.
fn each(keys: &str) -> Vec<String> {
    if keys.starts_with(['↓', '→']) {
        return keys.chars().filter(|c| "↓↑→←".contains(*c)).map(String::from).collect();
    }
    keys.split(", ").map(String::from).collect()
}

/// The keys the Keys button lists with the keyboard on `focus`, one by one.
fn listed(h: &mut Harness, focus: Focus) -> Vec<String> {
    h.app.focus = focus;
    h.app.keys_rows(&h.app.grid_key_lists()).iter().flat_map(|(k, _)| each(k)).collect()
}

/// The folder of the test, open in the grid, and the place of the keyboard a key is tried from.
struct Case<'a> {
    root: &'a str,
    focus: Focus,
    /// The devices of the panel, made up: one is the folder open, or none is.
    devices: Vec<Device>,
}

/// As before any key: the folder of the test open, its first picture selected, nothing else open.
fn rest(h: &mut Harness, case: &Case) {
    let a = &mut h.app;
    if a.viewing.is_some() {
        a.close_viewer();
    }
    (a.rename, a.new_folder, a.new_image, a.editor, a.duplicates, a.batch, a.batch_turn) = (None, None, None, None, None, None, None);
    (a.delete_restore.delete_confirm, a.notice, a.help.open, a.convert) = (None, None, false, None);
    a.close_filter();
    a.names.jump = None;
    if a.dir != case.root {
        a.set_dir(case.root.to_string());
    }
    egui::Popup::close_all(&h.ctx);
    h.blur();
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && !a.undoing_files() && a.listing_pending.is_empty() && a.files().len() > 2, "the folder of the test at rest");
    // The clipboard asked for by a copy taken out (`ask_to_rewrite`) is given: something else.
    h.app.clip = None;
    h.frame(vec![Event::Paste("made up".into())]);
    h.app.marked.clear();
    h.app.status.status_note = None;
    h.full_wanted = None;
    let first = h.app.listing_dirs();
    (h.app.cursor, h.app.up_selected, h.app.selected, h.app.anchor, h.app.focus) = (true, false, first, first, case.focus);
}

/// `events` given with the keyboard as `case` says; `done` looks at what they did, given what
/// `before` saw. No message comes in meanwhile: the devices and the shares stay the made-up ones.
fn press<T>(h: &mut Harness, case: &Case, events: Vec<Event>, before: impl FnOnce(&Harness) -> T, done: impl FnOnce(&Harness, T) -> bool) -> bool {
    let (_quiet, none) = std::sync::mpsc::channel();
    let real = std::mem::replace(&mut h.app.rx, none);
    h.app.devices = case.devices.clone();
    h.app.focus = case.focus;
    h.frame(Vec::new());
    h.frame(Vec::new());
    let was = before(h);
    h.frame(events);
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    let did = done(h, was);
    h.app.rx = real;
    did
}

/// The events of the key named `name` ("Ctrl + Shift + N"), as the window gives them.
fn events(name: &str) -> Vec<Event> {
    let mut parts: Vec<&str> = name.split(" + ").collect();
    let key = match parts.pop().unwrap() {
        "→" => Key::ArrowRight,
        "←" => Key::ArrowLeft,
        "↓" => Key::ArrowDown,
        "↑" => Key::ArrowUp,
        "Esc" => Key::Escape,
        "Del" => Key::Delete,
        k => Key::from_name(k).unwrap_or_else(|| panic!("the key {k:?}")),
    };
    let modifiers = parts.iter().fold(Modifiers::NONE, |all, m| {
        all | match *m {
            "Ctrl" => Modifiers::COMMAND,
            "Shift" => Modifiers::SHIFT,
            m => panic!("the modifier {m:?}"),
        }
    });
    let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    vec![Event::ModifiersChanged(modifiers), ev(true), ev(false)]
}

/// Where the keyboard and the folder open are, and which rows of the panel are open.
fn place(h: &Harness) -> (String, Focus, Vec<(String, bool)>) {
    let open = |id| CollapsingState::load(&h.ctx, id).is_some_and(|s| s.is_open());
    (h.app.dir.clone(), h.app.focus, h.app.tree_rows.iter().map(|(id, d)| (d.clone(), open(*id))).collect())
}

/// The item of the grid with the selection.
fn at(h: &Harness) -> (usize, bool, usize) {
    (h.app.selected, h.app.up_selected, h.app.marked.len())
}

/// The copy of a.png, as Ctrl + C makes it.
fn copy(h: &mut Harness, case: &Case) -> String {
    let path = format!("{}a.png", case.root);
    let text = format!("/{path}");
    let op = h.app.loader.as_ref().unwrap().store();
    h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![path], cut: false, text: text.clone() });
    text
}

/// Whether the key `name` does what its row of the Keys list says, with the keyboard where `case`
/// says. A key not known here fails the test: a new row says here how to see what it does.
fn does(h: &mut Harness, case: &Case, name: &str) -> bool {
    rest(h, case);
    let key = || events(name);
    let did = |h: &mut Harness, events, done: fn(&Harness) -> bool| press(h, case, events, |_| (), |h, ()| done(h));
    match name {
        "→" | "←" | "↓" | "↑" => {
            // → on an open row goes into it, or does nothing on a device: closed first.
            if name == "→" && matches!(case.focus, Focus::Devices(_)) {
                press(h, case, events("←"), |_| (), |_, ()| true);
            }
            press(h, case, key(), place, |h, was| place(h) != was)
        }
        "Arrows" => ["→", "←", "↓", "↑"].iter().all(|k| {
            rest(h, case);
            press(h, case, events(k), at, |h, was| at(h) != was)
        }),
        "Home" | "End" => press(h, case, key(), at, |h, was| at(h) != was),
        "Tab" | "Shift + Tab" => press(h, case, key(), |h| (h.app.focus, at(h)), |h, was| (h.app.focus, at(h)) != was),
        "Enter" => press(h, case, key(), |h| h.app.dir.clone(), |h, was| h.app.viewing.is_some() || h.app.dir != was),
        "Backspace" => press(h, case, key(), |h| h.app.dir.clone(), |h, was| was.starts_with(&h.app.dir) && h.app.dir != was),
        // Any of the four: ↑ from the first row of the grid goes to the ".." cell.
        "Shift + arrows" => ["→", "←", "↓", "↑"].iter().any(|k| {
            rest(h, case);
            press(h, case, events(&format!("Shift + {k}")), |_| (), |h, ()| h.app.marked.len() > 1)
        }),
        "Shift + Home" | "Shift + End" | "Ctrl + A" => did(h, key(), |h| h.app.marked.len() > 1),
        "Letters" => did(h, vec![Event::Text("b".into())], |h| h.app.names.jump.is_some()),
        "Ctrl + I" => did(h, key(), |h| h.app.names.filter.is_some()),
        // The filter, then the copy.
        "Esc" => {
            copy(h, case);
            h.app.open_filter();
            h.frame(Vec::new());
            h.frame(vec![Event::Text("png".into())]);
            h.key(Key::Enter);
            did(h, key(), |h| h.app.names.filter.is_none() && h.app.clip.is_some()) && did(h, key(), |h| h.app.clip.is_none())
        }
        "Ctrl + C" => did(h, vec![Event::Copy], |h| h.app.clip.as_ref().is_some_and(|c| !c.cut)),
        "Ctrl + X" => did(h, vec![Event::Cut], |h| h.app.clip.as_ref().is_some_and(|c| c.cut)),
        "Ctrl + V" => {
            let text = copy(h, case);
            did(h, vec![Event::Paste(text)], |h| h.app.paste_ask.is_some() || h.app.transfer.is_some())
        }
        "Ctrl + Shift + C" => {
            copy(h, case);
            did(h, key(), |h| h.app.clip.is_none())
        }
        // Nothing to undo: said in the status bar.
        "Ctrl + Z" => {
            h.app.files_undo.last = Default::default();
            did(h, key(), |h| h.app.status.status_note.is_some() || h.app.undoing_files())
        }
        "Ctrl + 1" | "Ctrl + 2" => {
            let [from, to] = if name == "Ctrl + 1" { [View::Details, View::Grid] } else { [View::Grid, View::Details] };
            h.app.settings.view = from;
            press(h, case, key(), |_| (), |h, ()| h.app.settings.view == to)
        }
        "F2" => did(h, key(), |h| h.app.rename.is_some()),
        "Del" | "Shift + Del" => did(h, key(), |h| h.app.delete_restore.delete_confirm.is_some()),
        "Ctrl + Shift + N" => did(h, key(), |h| h.app.new_folder.is_some()),
        "Ctrl + N" => did(h, key(), |h| h.app.new_image.is_some()),
        "Ctrl + R" | "Ctrl + Shift + R" => did(h, key(), |h| h.app.batch_turn.is_some()),
        "Ctrl + E" => did(h, key(), |h| h.app.editor.is_some()),
        "Ctrl + Shift + S" => did(h, key(), |h| h.app.convert.is_some()),
        "Ctrl + B" => did(h, key(), |h| h.app.batch.is_some()),
        "Ctrl + D" => did(h, key(), |h| h.app.duplicates.is_some()),
        // Never pressed: it asks the desktop for its print window. Whether it would.
        #[cfg(feature = "print")]
        "Ctrl + P" => h.app.print_off().is_none(),
        "Ctrl + Shift + D" => did(h, key(), |h| egui::Popup::is_any_open(&h.ctx)),
        "F5" => did(h, key(), |h| h.app.listing_pending.contains(&h.app.dir)),
        "Shift + F5" => did(h, key(), |h| h.app.listing_pending.contains(&h.app.dir)) && forgotten(h),
        "F11" => did(h, key(), |h| h.full_wanted == Some(true)),
        "F1" => did(h, key(), |h| h.app.help.open),
        _ => panic!("{name:?} in the Keys list: say here how to see what it does"),
    }
}

/// The thumbnails were taken out of the cache (`redo_thumbs`): its message comes, and goes on with
/// those read before it, put back once the wait is over (each at once came round for ever).
fn forgotten(h: &mut Harness) -> bool {
    let (wait, mut read) = (crate::test_wait::Wait::new(), Vec::new());
    let last = |read: &[Msg]| matches!(read.last(), Some(Msg::Forgotten(_)));
    while !last(&read) && !wait.over() && let Ok(msg) = h.app.rx.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)) {
        read.push(msg);
    }
    let seen = last(&read);
    read.into_iter().for_each(|msg| h.app.tx.send(msg).unwrap());
    seen
}

/// The test's folder open, with bookmarks and shares on three of its subfolders; its address.
fn panel(dir: &Path) -> (Harness, String) {
    for d in ["one/in", "two", "zed"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    // The devices and shares of this computer are not looked for: their list would come into the panel at any time.
    crate::devices::UNWATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut h = Harness::new(dir);
    h.app.i18n = crate::i18n::I18n::new("en");
    let root = h.app.dir.clone();
    h.until(|a| a.listing_dirs() == 3 && a.files().len() == 3 && a.tree_rows.iter().any(|(_, d)| d.ends_with("/two/")), "the folder listed, also in the panel");
    let on = |d: &str| format!("/{root}{d}/");
    h.app.settings.bookmarks = ["one", "two", "zed"].map(|d| crate::bookmarks::Bookmark { name: format!("Made up {d}"), address: on(d) }).to_vec();
    h.app.settings.network_recent.clear();
    (h, root)
}

/// The chat's choice of 22/12 (#384): with the keyboard in the panel on the left the Keys list has
/// only the keys that do something there, in each of its blocks what works in it. Every key of the
/// grid's list and every arrow is pressed: listed if and only if it does what its row says. In the
/// grid every key of its list works, or the test would not see it work in the panel either.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn panel_keys_are_those_that_work() {
    if own_folder("keys_list::panel_tests::panel_keys_are_those_that_work") {
        return;
    }
    let (mut h, root) = panel(&folder("keys-panel", &["a.png", "b.png", "c.png"]));
    let device = |d: &str| Device { name: format!("Made up {d}"), path: format!("/{root}{d}"), phone: false, serial: None, block: None, internal: false };
    let (closed, used) = (["one/", "two/", "zed/"].map(device).to_vec(), ["one/", "", "zed/"].map(device).to_vec());
    let share = |d: &str| crate::network::Share { name: format!("Made up {d}"), path: format!("/{root}{d}/"), unc: None };
    let mut wrong = Vec::new();
    let mut keys = listed(&mut h, Focus::Grid);
    for name in &keys {
        if !does(&mut h, &Case { root: &root, focus: Focus::Grid, devices: Vec::new() }, name) {
            wrong.push(format!("the grid: {name} seen doing nothing"));
        }
    }
    keys.extend(["↓", "↑", "→", "←"].map(String::from));
    let blocks = [("folders", Focus::Tree, Vec::new()), ("bookmarks", Focus::Bookmarks(1), Vec::new()), ("a device", Focus::Devices(1), closed), ("the device in use", Focus::Devices(1), used), ("network", Focus::Network(1), Vec::new())];
    for (block, focus, devices) in blocks {
        let case = Case { root: &root, focus, devices };
        h.app.shares.network = if block == "network" { ["one", "two", "zed"].map(share).to_vec() } else { Vec::new() };
        rest(&mut h, &case);
        // The rows of the panel as the list finds them (→ and ← of a device).
        press(&mut h, &case, Vec::new(), |_| (), |_, ()| true);
        let shown = listed(&mut h, focus);
        assert!(shown.iter().all(|k| keys.contains(k)), "{block}: a key not of the grid's, {shown:?}");
        for name in &keys {
            let works = does(&mut h, &case, name);
            // On the folder open already Enter has nowhere to go.
            if works != shown.contains(name) && !(block == "the device in use" && name == "Enter") {
                wrong.push(format!("{block}: {name} {}", if works { "works, not listed" } else { "listed, does nothing" }));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The lists of the panel have the same keys, row by row, in both languages.
#[test]
fn panel_keys_the_same_in_both_languages() {
    let [en, it] = ["en", "it"].map(crate::i18n::I18n::new);
    for focus in [Focus::Tree, Focus::Bookmarks(0), Focus::Devices(0), Focus::Network(0)] {
        for id in super::grid_lists(focus, false) {
            let keys = |i18n: &crate::i18n::I18n| super::key_rows(&i18n.t(id)).iter().map(|(k, _)| each(&k.replace("Maiusc", "Shift").replace("Invio", "Enter"))).collect::<Vec<_>>();
            assert_eq!(keys(&en), keys(&it), "{id}");
        }
    }
}
