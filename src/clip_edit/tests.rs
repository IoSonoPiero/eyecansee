use eframe::egui::{self, Event, Key, Modifiers};

use super::*;
use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::source::Store;

fn clip(paths: &[&str], cut: bool) -> Clip {
    let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
    let text = paths.iter().map(|p| format!("/home/a/{p}")).collect::<Vec<_>>().join("\n");
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
    Clip { op, base: "/".into(), paths, cut, text }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|p| p.to_string()).collect()
}

/// The items taken out leave the list and their lines leave the text written to the clipboard;
/// the cut stays a cut; nothing left, no copy.
#[test]
fn items_taken_out_of_a_copy() {
    let c = clip(&["a.jpg", "b.jpg", "c.jpg"], true);
    let left = without(&c, &s(&["b.jpg"]), |_| unreachable!("the lines pair with the paths")).unwrap();
    assert_eq!(left.paths, s(&["a.jpg", "c.jpg"]));
    assert_eq!(left.text, "/home/a/a.jpg\n/home/a/c.jpg");
    assert!(left.cut && left.base == "/");
    assert!(transfer::on_clipboard(&left.text, "/home/a/a.jpg\n/home/a/c.jpg\n"), "Ctrl+V pastes what is left");
    assert!(without(&c, &s(&["a.jpg", "b.jpg", "c.jpg"]), |_| String::new()).is_none());
    assert_eq!(without(&c, &s(&["x.jpg"]), |_| String::new()).unwrap().paths.len(), 3, "an item not in the copy changes nothing");
    // A name with a line break: the text is written again from the paths left.
    let mut odd = clip(&["a.jpg", "b\nc.jpg"], false);
    odd.text = "/home/a/a.jpg\n/home/a/b\nc.jpg".into();
    let left = without(&odd, &s(&["a.jpg"]), |p| format!("/home/a/{p}")).unwrap();
    assert_eq!(left.text, "/home/a/b\nc.jpg");
}

/// Audit 30/12 N26.5: the marks of a large copy come from a set made once, and follow what is taken
/// out and the next copy (made-up names beside the two files).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_marks_of_a_large_copy() {
    if own_folder("clip_edit::tests::the_marks_of_a_large_copy") {
        return;
    }
    let mut h = Harness::new(&folder("clip-large", &["a.png", "b.png"]));
    h.until(|a| a.files().len() == 2, "the folder");
    let ctx = h.ctx.clone();
    let files: Vec<String> = h.app.files().iter().map(|f| f.path.clone()).collect();
    h.app.clip(&ctx, Some(files[0].clone()), false);
    h.app.clip.as_mut().unwrap().paths.extend((0..200).map(|n| format!("made up {n}.png")));
    let marked = |h: &Harness| files.iter().map(|p| h.app.copied(h.app.clip.as_ref().unwrap(), p)).collect::<Vec<_>>();
    assert_eq!(marked(&h), [true, false]);
    assert_eq!(h.app.grid_shown.copied.borrow().as_ref().map(|c| c.len()), Some(201), "looked for in the whole list");
    h.app.take_out(&ctx, &files[..1]);
    assert_eq!(marked(&h), [false, false], "taken out");
    h.app.clip(&ctx, Some(files[1].clone()), false);
    h.app.clip.as_mut().unwrap().paths.extend((0..200).map(|n| format!("made up {n}.png")));
    assert_eq!(marked(&h), [false, true], "another copy");
}

/// "Take this file out" only on an item with the mark; "Take the N selected out" with more than
/// one of the selected in the copy, also when they are the whole copy (Piero, 9/12): the two items
/// always one under the other.
#[test]
fn right_click_items_by_the_marks() {
    let c = clip(&["a.jpg", "b.jpg", "c.jpg", "d.jpg"], false);
    let menu = |clicked: &str, chosen: &[&str]| menu_counts(Some(&c), "/", clicked, &s(chosen));
    assert_eq!(menu("b.jpg", &["a.jpg", "b.jpg", "c.jpg", "d.jpg"]), (true, Some(4)), "the whole copy selected");
    let two = clip(&["a.jpg", "b.jpg"], true);
    assert_eq!(menu_counts(Some(&two), "/", "a.jpg", &s(&["a.jpg", "b.jpg"])), (true, Some(2)), "two copied, the same two selected");
    assert_eq!(menu("b.jpg", &["b.jpg"]), (true, None));
    assert_eq!(menu("b.jpg", &["b.jpg", "c.jpg"]), (true, Some(2)));
    assert_eq!(menu("b.jpg", &["b.jpg", "c.jpg", "x.jpg"]), (true, Some(2)), "only those with the mark counted");
    assert_eq!(menu("x.jpg", &["x.jpg"]), (false, None), "no mark, no item");
    assert_eq!(menu("x.jpg", &["x.jpg", "b.jpg", "c.jpg"]), (false, None));
    assert_eq!(menu_counts(Some(&c), "mtp://phone/", "b.jpg", &s(&["b.jpg", "c.jpg"])), (false, None), "another place");
    assert_eq!(menu_counts(None, "/", "b.jpg", &s(&["b.jpg"])), (false, None));
}

/// Why the entries are greyed out, said in both languages.
#[test]
fn greyed_with_why() {
    assert_eq!(take_out_id(true, true, false, None), Some("tb-off-viewer"));
    assert_eq!(take_out_id(false, false, false, None), Some("off-clip-empty"));
    assert_eq!(take_out_id(false, false, false, Some(0)), Some("off-clip-empty"));
    assert_eq!(take_out_id(false, true, true, None), Some("off-undo-busy"), "a paste under way, or asking about a name");
    assert_eq!(take_out_id(false, true, false, Some(0)), Some("off-clip-none-chosen"));
    assert_eq!(take_out_id(false, true, false, Some(2)), None);
    assert_eq!(take_out_id(false, true, false, None), None);
    for code in ["en", "it"] {
        let i18n = crate::i18n::I18n::new(code);
        for id in ["off-clip-empty", "off-clip-none-chosen"] {
            assert_ne!(i18n.t(id), id, "{code}: {id}");
        }
        for cut in ["yes", "no"] {
            for id in ["menu-take-out-file", "menu-take-out-folder", "menu-take-out-n", "menu-take-out-chosen", "menu-take-out-all", "status-taken-out", "status-clip-from"] {
                let text = i18n.t_args(id, &[("cut", cut), ("n", "5"), ("dir", "/Foto/Mare")]);
                assert!(text != id && !text.contains('{'), "{code} {cut}: {id} = {text}");
            }
        }
    }
}

/// The status bar after Copy and after Cut: one item and several ("1 copiati" for a single one,
/// D236 of 24/12).
#[test]
fn one_item_copied_or_several() {
    for (code, id, one, several) in [
        ("en", "status-copied", "1 item copied: Ctrl + V to paste", "3 items copied: Ctrl + V to paste"),
        ("en", "status-cut", "1 item cut: Ctrl + V to move", "3 items cut: Ctrl + V to move"),
        ("it", "status-copied", "1 elemento copiato: Ctrl + V per incollare", "3 elementi copiati: Ctrl + V per incollare"),
        ("it", "status-cut", "1 elemento tagliato: Ctrl + V per spostare", "3 elementi tagliati: Ctrl + V per spostare"),
    ] {
        let i18n = crate::i18n::I18n::new(code);
        assert_eq!([i18n.t_args(id, &[("n", "1")]), i18n.t_args(id, &[("n", "3")])], [one, several], "{code}: {id}");
    }
}

/// Point 6: the clipboard read for a paste holds something else, or an image: the copy is stale.
#[test]
fn clipboard_of_another_program() {
    let c = clip(&["a.jpg", "b.jpg"], false);
    assert!(!stale(&c.text, &[], None));
    assert!(!stale(&c.text, &[Event::Paste(c.text.clone())], None));
    assert!(!stale(&c.text, &[Event::Paste(format!("{}\n", c.text))], None));
    assert!(stale(&c.text, &[Event::Paste("some text copied elsewhere".into())], None));
    let img = egui::ColorImage::filled([2, 2], egui::Color32::RED);
    assert!(stale(&c.text, &[Event::PasteImage(std::sync::Arc::new(img.clone()))], None));
    // The image copied in the viewer (#430) is ours: the copy of files stays; another is not.
    let own = crate::copy_image::fingerprint_pasted(&img);
    assert!(!stale(&c.text, &[Event::PasteImage(std::sync::Arc::new(img.clone()))], Some(own)));
    assert!(stale(&c.text, &[Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([3, 1], egui::Color32::BLUE)))], Some(own)));
    assert!(!stale(&c.text, &[Event::Copy, Event::Text("x".into())], None));
}

/// The app with a.png… e.png, the cursor on a.png in the grid.
fn five(name: &str) -> Harness {
    let mut h = Harness::new(&folder(name, &["a.png", "b.png", "c.png", "d.png", "e.png"]));
    h.until(|a| a.files().len() == 5, "the five files listed");
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.frame(Vec::new());
    h
}

fn path(h: &Harness, i: usize) -> String {
    h.app.files()[i].path.clone()
}

fn copied(h: &Harness) -> Vec<String> {
    h.app.clip.as_ref().map(|c| c.paths.clone()).unwrap_or_default()
}

/// The acts of the right-click menu of item `i` of the grid.
fn menu_acts(h: &Harness, i: usize) -> Vec<(String, Act)> {
    let p = path(h, i);
    h.app.item_menu(Some(p), Some(Act::Open)).into_iter().flatten().map(|(l, _, a)| (l, a)).filter(|(_, a)| matches!(a, Act::TakeOut(_) | Act::TakeOutChosen(_))).collect()
}

fn run(h: &mut Harness, act: Act) {
    h.app.act = Some(act);
    h.frame(Vec::new());
}

/// #384, the case of the issue: five copied with Ctrl+A and Ctrl+C, all still selected. The right
/// click on one takes out only that one; the clipboard gets the four left and Ctrl+V still pastes
/// them. The second item with the number of the selected, also when they are the whole copy. Cut files back to full colour.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_file_out_with_the_others_still_selected() {
    if own_folder("clip_edit::tests::one_file_out_with_the_others_still_selected") {
        return;
    }
    let mut h = five("clip-one-out");
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    assert_eq!(copied(&h).len(), 5);
    let five = h.app.clip.as_ref().unwrap().text.clone();
    let menu = menu_acts(&h, 1);
    let want = h.app.i18n.t_args("menu-take-out-file", &[("cut", "no")]);
    let all = h.app.i18n.t_args("menu-take-out-n", &[("cut", "no"), ("n", "5")]);
    assert!(matches!(&menu[..], [(l, Act::TakeOut(p)), (m, Act::TakeOutChosen(_))] if *l == want && *p == path(&h, 1) && *m == all), "the whole copy selected: both items: {menu:?}");
    run(&mut h, menu[0].1.clone());
    let b = path(&h, 1);
    assert_eq!(copied(&h).len(), 4);
    assert!(!h.app.clip_holds(&b), "b.png still in the copy");
    assert_eq!(h.app.marked.len(), 5, "the selection stays as it was");
    // The clipboard read, still holding the copy: written again with the four left.
    h.frame(vec![Event::Paste(five)]);
    let text = h.copied.clone().expect("the clipboard written again");
    assert_eq!(text.lines().count(), 4);
    assert!(!text.contains("b.png"));
    // No mark, no item.
    assert!(menu_acts(&h, 1).is_empty(), "Take out on a file not in the copy");
    // Two of the selected: c.png and d.png.
    h.app.marked.clear();
    for i in [2, 3] {
        let p = path(&h, i);
        h.app.marked.insert(p);
    }
    let menu = menu_acts(&h, 2);
    let n = h.app.i18n.t_args("menu-take-out-n", &[("cut", "no"), ("n", "2")]);
    assert!(matches!(&menu[..], [(_, Act::TakeOut(_)), (l, Act::TakeOutChosen(_))] if *l == n), "{menu:?}");
    run(&mut h, menu[1].1.clone());
    assert_eq!(copied(&h), [path(&h, 0), path(&h, 4)]);
    // Two copied, the same two selected: a right click on one, still both items.
    let before = std::mem::take(&mut h.app.marked);
    for i in [0, 4] {
        let p = path(&h, i);
        h.app.marked.insert(p);
    }
    let menu = menu_acts(&h, 0);
    assert!(matches!(&menu[..], [(_, Act::TakeOut(p)), (l, Act::TakeOutChosen(_))] if *p == path(&h, 0) && *l == n), "the whole copy of two selected: {menu:?}");
    h.app.marked = before;
    h.frame(vec![Event::Paste(text)]);
    // Ctrl+V with what the clipboard now holds pastes.
    let text = h.copied.clone().unwrap();
    h.frame(vec![Event::Paste(text)]);
    assert!(h.app.paste_ask.is_some() || h.app.transfer.is_some(), "Ctrl+V after taking out did not paste");
    // While the paste asks or runs nothing is taken out.
    assert!(h.app.take_out_all_off().is_some());
    // The paste goes to its end: the loader's answer (no name taken) may already have come in the
    // frame of Ctrl+V, when egui runs it in two passes, and the copy started there (TSC). Then the
    // same state either way: a.png and e.png pasted beside themselves, seven files listed.
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 7, "the two pasted listed with the five");
    let a = h.app.files().iter().position(|f| f.path.ends_with("/a.png")).expect("a.png listed");
    // A cut: the item says so, and the file taken out loses the mark (back to full colour).
    h.app.marked.clear();
    h.app.selected = a;
    h.frame(vec![Event::Cut]);
    assert_eq!(copied(&h), [path(&h, a)], "Ctrl+X on a.png");
    let menu = menu_acts(&h, a);
    let want = h.app.i18n.t_args("menu-take-out-file", &[("cut", "yes")]);
    assert!(matches!(&menu[..], [(l, Act::TakeOut(_))] if *l == want), "{menu:?}");
    run(&mut h, menu[0].1.clone());
    assert!(h.app.clip.is_none(), "the last file out: no copy left");
    assert!(!h.app.clip_holds(&path(&h, a)));
}

/// Esc in the grid: the box of the letters first, then the filter, then everything out of the
/// copy. Not the Esc of a window over the grid, not a repeat of the key held down.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn esc_closes_the_box_then_the_filter_then_the_copy() {
    if own_folder("clip_edit::tests::esc_closes_the_box_then_the_filter_then_the_copy") {
        return;
    }
    let mut h = five("clip-esc");
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    // The filter, then the box of the letters over it.
    h.key_with(Key::I, Modifiers::COMMAND);
    h.frame(Vec::new());
    h.frame(vec![Event::Text("png".into())]);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.names.filter.is_some() && !h.ctx.egui_wants_keyboard_input());
    h.frame(vec![Event::Text("b".into())]);
    assert!(h.app.names.jump.is_some(), "the box of the letters");
    h.key(Key::Escape);
    assert!(h.app.names.jump.is_none() && h.app.names.filter.is_some() && copied(&h).len() == 5, "the first Esc: the box only");
    h.key(Key::Escape);
    assert!(h.app.names.filter.is_none() && copied(&h).len() == 5, "the second Esc: the filter only");
    // Esc held down from the viewer it closed: its repeats in the grid do nothing.
    let esc = |pressed| Event::Key { key: Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.app.activate(0);
    h.until(|a| a.viewing.is_some(), "the viewer open");
    h.frame(vec![esc(true)]);
    assert!(h.app.viewing.is_none(), "Esc went back to the grid");
    for _ in 0..3 {
        h.frame(vec![esc(true)]);
    }
    h.frame(vec![esc(false)]);
    assert_eq!(copied(&h).len(), 5, "a repeat of Esc took the copy out");
    // Under a window (Rename) Esc is the window's.
    h.app.marked.clear();
    h.key(Key::F2);
    h.frame(Vec::new());
    assert!(h.app.rename.is_some(), "F2 opened Rename");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.rename.is_none(), "Esc closed Rename");
    assert_eq!(copied(&h).len(), 5, "Esc under Rename took the copy out");
    // The third Esc in the grid.
    h.key(Key::Escape);
    assert!(h.app.clip.is_none(), "Esc in the grid did not take the copy out");
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t_args("status-taken-out", &[("cut", "no"), ("n", "5")])));
}

/// Esc in the viewer never touches the copy: also when it leaves full screen and is held down,
/// its repeats coming as new presses (GNOME), with Esc set to go back to the grid.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn esc_held_from_the_viewer() {
    if own_folder("clip_edit::tests::esc_held_from_the_viewer") {
        return;
    }
    let mut h = five("clip-esc-viewer");
    h.app.settings.close_to_grid = true;
    h.frame(vec![Event::Copy]);
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "a.png shown");
    h.full = true;
    h.frame(Vec::new());
    let esc = |pressed| Event::Key { key: Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.frame(vec![esc(true)]);
    assert_eq!(h.full_wanted, Some(false), "the first Esc leaves full screen");
    h.full = false;
    // Held: leaving full screen took the focus away and back, and egui forgot the key was down,
    // so each repeat comes as a new press; never a release.
    for _ in 0..4 {
        h.frame(vec![Event::WindowFocused(false), Event::WindowFocused(true), esc(true)]);
    }
    assert!(h.app.viewing.is_none(), "the held Esc went back to the grid, as before");
    assert_eq!(copied(&h).len(), 1, "the Esc held from the viewer took the copy out");
    // Let go, then pressed again in the grid.
    h.frame(vec![esc(false)]);
    h.key(Key::Escape);
    assert!(h.app.clip.is_none(), "Esc pressed again in the grid");
}

/// The Edit menu's two entries, greyed out with why; Take everything out says how many in the
/// status bar, and writes nothing on the clipboard before reading it (then it empties it, if it
/// still holds the copy).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn edit_menu_entries() {
    if own_folder("clip_edit::tests::edit_menu_entries") {
        return;
    }
    let mut h = five("clip-edit-menu");
    let t = |h: &Harness, id| Some(h.app.i18n.t(id));
    assert_eq!(h.app.take_out_all_off(), t(&h, "off-clip-empty"));
    assert_eq!(h.app.take_out_chosen_off(), t(&h, "off-clip-empty"));
    h.frame(vec![Event::Copy]);
    assert_eq!(copied(&h), [path(&h, 0)]);
    assert_eq!(h.app.take_out_chosen_off(), None, "a.png selected and copied");
    h.app.selected = 1;
    assert_eq!(h.app.take_out_chosen_off(), t(&h, "off-clip-none-chosen"));
    assert_eq!(h.app.take_out_all_off(), None);
    h.app.selected = 0;
    run(&mut h, Act::TakeOutChosen(None));
    assert!(h.app.clip.is_none());
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    h.frame(Vec::new());
    assert!(h.copied.is_none());
    run(&mut h, Act::TakeOutAll);
    assert!(h.app.clip.is_none());
    assert!(h.copied.is_none(), "taking everything out wrote the clipboard without reading it");
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t_args("status-taken-out", &[("cut", "no"), ("n", "5")])));
}

/// Point 6: a paste that finds something else on the clipboard (copied in another program): the
/// copy goes, marks and all, in the grid and in the viewer. The copy's own text keeps it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn copy_in_another_program_drops_the_marks() {
    if own_folder("clip_edit::tests::copy_in_another_program_drops_the_marks") {
        return;
    }
    let mut h = five("clip-other-program");
    h.app.settings.close_to_grid = true;
    h.frame(vec![Event::Copy]);
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "a.png shown");
    let text = h.app.clip.as_ref().unwrap().text.clone();
    h.frame(vec![Event::Paste(text)]);
    assert!(h.app.clip.is_some(), "the copy's own text in the viewer");
    h.frame(vec![Event::Paste("from another program".into())]);
    assert!(h.app.clip.is_none(), "the viewer kept a stale copy");
    h.key(Key::Escape);
    h.until(|a| a.viewing.is_none(), "back to the grid");
    h.frame(vec![Event::Copy]);
    h.frame(vec![Event::Paste("from another program".into())]);
    assert!(h.app.clip.is_none() && h.app.paste_ask.is_none(), "the grid kept a stale copy, or pasted");
    h.frame(vec![Event::Copy]);
    let img = egui::ColorImage::filled([2, 2], egui::Color32::RED);
    h.frame(vec![Event::PasteImage(std::sync::Arc::new(img))]);
    assert!(h.app.clip.is_none(), "an image on the clipboard");
}

/// Piero, 5/12: once everything is out of the copy (the ✕, Esc, the menu, or the last file taken
/// out), the clipboard is emptied, so the file manager does not paste those files either; only if
/// it still holds the copy, read as Ctrl+V reads it. Something else there stays, and the reading
/// is no paste.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn clipboard_emptied_when_everything_is_out() {
    if own_folder("clip_edit::tests::clipboard_emptied_when_everything_is_out") {
        return;
    }
    let mut h = five("clip-emptied");
    let asked = |h: &Harness| h.commands.contains(&egui::ViewportCommand::RequestPaste);
    // Everything out: the clipboard asked for, and emptied since it still holds the copy.
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    let text = h.app.clip.as_ref().unwrap().text.clone();
    run(&mut h, Act::TakeOutAll);
    assert!(asked(&h), "the clipboard not read after taking everything out");
    h.frame(vec![Event::Paste(text.clone())]);
    assert_eq!(h.copied.as_deref(), Some(""), "the clipboard still holding the copy was not emptied");
    assert!(h.app.paste_ask.is_none() && h.app.transfer.is_none(), "reading the clipboard pasted");
    // Another program's copy there since: left as it is.
    h.frame(vec![Event::Copy]);
    run(&mut h, Act::TakeOutAll);
    assert!(asked(&h));
    h.frame(vec![Event::Paste("from another program".into())]);
    h.frame(Vec::new());
    assert_eq!(h.copied, None, "another program's copy was emptied");
    // The last file taken out on its own: the same.
    h.app.marked.clear();
    h.frame(vec![Event::Copy]);
    let text = h.app.clip.as_ref().unwrap().text.clone();
    let a = path(&h, 0);
    run(&mut h, Act::TakeOut(a));
    assert!(h.app.clip.is_none() && asked(&h), "the last file out: the clipboard not read");
    h.frame(vec![Event::Paste(text)]);
    assert_eq!(h.copied.as_deref(), Some(""), "the last file out: the clipboard not emptied");
}

/// Audit 6/12, F.3: "Take this file out of the copy" wrote the files left on the clipboard even
/// when it held something copied in another program since, which was lost. The clipboard is read
/// first, as for everything out: something else there stays, and the copy left goes with its
/// marks (Ctrl+V would not paste it, point 6). Two take-outs before the reading: the second
/// still finds the copy there.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn f3_taking_one_out_leaves_another_programs_copy() {
    if own_folder("clip_edit::tests::f3_taking_one_out_leaves_another_programs_copy") {
        return;
    }
    let mut h = five("clip-f3-other");
    let asked = |h: &Harness| h.commands.contains(&egui::ViewportCommand::RequestPaste);
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    let a = path(&h, 0);
    run(&mut h, Act::TakeOut(a));
    assert!(asked(&h) && h.copied.is_none(), "the clipboard written without reading it");
    assert_eq!(copied(&h).len(), 4, "the file out of the copy at once");
    h.frame(vec![Event::Paste("from another program".into())]);
    assert_eq!(h.copied, None, "another program's copy was written over");
    assert!(h.app.clip.is_none() && h.app.paste_ask.is_none(), "the copy left kept, or the reading pasted");
    // Two out before the reading: the clipboard still holds the copy of five.
    h.frame(vec![Event::Copy]);
    let five = h.app.clip.as_ref().unwrap().text.clone();
    let (b, c) = (path(&h, 1), path(&h, 2));
    run(&mut h, Act::TakeOut(b));
    // Asked for later than now: never a second old, however slow this computer is.
    let at = std::time::Instant::now() + Duration::from_secs(3600);
    let fresh = |h: &Harness| h.ctx.data_mut(|d| {
        let asked = d.get_temp::<Rewrite>(rewrite_id()).expect("the clipboard asked for");
        d.insert_temp(rewrite_id(), Rewrite { at, ..asked });
    });
    fresh(&h);
    run(&mut h, Act::TakeOut(c));
    fresh(&h);
    h.frame(vec![Event::Paste(five)]);
    let left = h.app.clip.as_ref().map(|c| c.text.clone());
    assert!(left.is_some() && h.copied == left, "the three left not written: {:?}", h.copied);
}

/// The clipboard asked for and never read (empty, it sends nothing): waited for a second, then
/// forgotten.
#[test]
fn a_clipboard_never_read_is_forgotten() {
    let ctx = egui::Context::default();
    let at = std::time::Instant::now();
    ctx.data_mut(|d| d.insert_temp(rewrite_id(), Rewrite { old: "made-up".into(), new: String::new(), at }));
    let waits = |after: u64| {
        assert_eq!(rewrite_clipboard(&ctx, &mut egui::RawInput::default(), None, at + Duration::from_millis(after)), None);
        ctx.data(|d| d.get_temp::<Rewrite>(rewrite_id())).is_some()
    };
    assert_eq!([waits(500), waits(1500)], [true, false]);
}

/// XB2 (#384): the ✕ beside the copy in the status bar is seen, as the Keys button: its icon in
/// the bar's blue on a white frame, with the pointer on it too. It was white without a frame on
/// the blue bar (XB): nobody saw it (Piero, 5/12); before, white on a white frame (P3 of 5/12).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn close_of_the_copy_seen() {
    if own_folder("clip_edit::tests::close_of_the_copy_seen") {
        return;
    }
    let mut h = five("clip-close-seen");
    h.keep_painted = true;
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    h.frame(Vec::new());
    assert_eq!(copied(&h).len(), 5);
    let texture = |s: &egui::Shape| match s {
        egui::Shape::Rect(r) => r.brush.as_ref().map(|b| (b.fill_texture_id, r.rect)),
        egui::Shape::Mesh(m) => Some((m.texture_id, m.calc_bounds())),
        _ => None,
    };
    // Where the ✕ in the bar's blue is, and the colour painted last under it.
    let seen = |h: &Harness, close: egui::TextureId| {
        let (at, icon) = h.shapes.iter().enumerate().find_map(|(i, s)| texture(s).filter(|(t, _)| *t == close).map(|(_, r)| (i, r))).expect("the ✕ of the copy drawn in the bar's blue");
        let under = h.shapes[..at].iter().rev().find_map(|s| match s {
            egui::Shape::Rect(r) if r.brush.is_none() && r.fill.a() > 0 && r.rect.contains(icon.center()) => Some(r.fill),
            _ => None,
        });
        (icon, under)
    };
    for theme in [crate::settings::ThemeChoice::Light, crate::settings::ThemeChoice::Dark] {
        // As Options > Theme sets it.
        crate::theme::choose(&h.ctx, theme);
        h.frame(vec![Event::PointerGone]);
        h.frame(Vec::new());
        let blue = crate::theme::solid(&h.ctx.global_style().visuals);
        let close = crate::icons::line_in(&h.ctx, crate::icons::Line::Close, crate::icons::SMALL_ICON, blue);
        let Some(egui::ImageSource::Texture(close)) = Some(close.source(&h.ctx)) else { panic!("the ✕ is a texture") };
        let (icon, under) = seen(&h, close.id);
        assert_eq!(under, Some(egui::Color32::WHITE), "{theme:?}: the blue ✕ drawn on {under:?}");
        // The pointer on it: still seen.
        h.frame(vec![Event::PointerMoved(icon.center())]);
        h.frame(Vec::new());
        let (_, under) = seen(&h, close.id);
        assert_eq!(under, Some(egui::Color32::WHITE), "{theme:?}, pointed at: the blue ✕ drawn on {under:?}");
    }
}

/// TS (#384): Ctrl + Shift + C in the grid takes the selected items with the mark out of the copy,
/// as Edit > Take the selected out of the copy, and the clipboard gets the items left; with none
/// of them in the copy it does nothing. It is no copy itself, nor a letter for the box of the
/// letters; Ctrl + C alone still copies. In the viewer it leaves the copy as it is. The key shown
/// beside the items of the Edit menu and of the right click.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_shift_c_takes_the_selected_out() {
    if own_folder("clip_edit::tests::ctrl_shift_c_takes_the_selected_out") {
        return;
    }
    let mut h = five("clip-ctrl-shift-c");
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let keys = h.app.i18n.t("key-take-out-chosen");
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    assert_eq!(copied(&h).len(), 5);
    let five = h.app.clip.as_ref().unwrap().text.clone();
    // b.png and c.png selected, with the cursor on a.png.
    h.app.marked.clear();
    for i in [1, 2] {
        let p = path(&h, i);
        h.app.marked.insert(p);
    }
    let menu = h.app.item_menu(Some(path(&h, 1)), Some(Act::Open)).into_iter().flatten().find(|(_, _, a)| matches!(a, Act::TakeOutChosen(_)));
    assert!(menu.is_some_and(|(_, k, _)| k == keys), "the key beside Take the 2 selected out");
    h.key_with(Key::C, ctrl_shift);
    assert_eq!(copied(&h), [path(&h, 0), path(&h, 3), path(&h, 4)]);
    // The clipboard read, still holding the copy (F.3): written again with the three left.
    h.frame(vec![Event::Paste(five)]);
    let text = h.copied.clone().expect("the clipboard written again");
    assert_eq!(text.lines().count(), 3);
    assert!(!text.contains("b.png") && !text.contains("c.png"), "{text}");
    assert!(h.app.names.jump.is_none(), "the C taken as a letter");
    assert_eq!(h.app.marked.len(), 2, "the selection stays as it was");
    // None of the selected in the copy any more: nothing happens.
    assert_eq!(h.app.take_out_chosen_off(), Some(h.app.i18n.t("off-clip-none-chosen")));
    h.key_with(Key::C, ctrl_shift);
    assert_eq!(copied(&h).len(), 3);
    assert!(h.copied.is_none(), "the clipboard written with nothing taken out");
    // Ctrl + C alone comes as a copy: it copies the selected, and the C key with Ctrl alone
    // takes nothing out.
    h.frame(vec![Event::Copy]);
    assert_eq!(copied(&h), [path(&h, 1), path(&h, 2)]);
    h.key_with(Key::C, Modifiers::COMMAND);
    assert_eq!(copied(&h).len(), 2, "Ctrl + C without Shift took out");
    // A cut stays a cut.
    h.app.select_all();
    h.frame(vec![Event::Cut]);
    h.app.marked.clear();
    let e = path(&h, 4);
    h.app.marked.insert(e.clone());
    h.key_with(Key::C, ctrl_shift);
    assert!(h.app.clip.as_ref().is_some_and(|c| c.cut && c.paths.len() == 4 && !c.paths.contains(&e)), "the cut after Ctrl + Shift + C");
    // In the viewer: the copy as it was.
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "a.png shown");
    h.key_with(Key::C, ctrl_shift);
    assert_eq!(copied(&h).len(), 5, "Ctrl + Shift + C in the viewer");
}

/// #430, C1: "Paste into this folder" asked, and the clipboard read late (a large image read back
/// by eframe on the window's thread, seconds): the paste goes into that folder all the same. With
/// nothing read, the folder is forgotten after a second, so a later Ctrl+V goes where it is.
#[test]
fn paste_into_a_folder_waits_for_a_late_read() {
    use std::time::{Duration, Instant};
    let t0 = Instant::now();
    let late = t0 + Duration::from_secs(3);
    // A made-up folder, never opened.
    let mut to = Some(("/mnt/nas-prova/foto/".to_string(), t0));
    assert_eq!(paste_target(&mut to, true, late).as_deref(), Some("/mnt/nas-prova/foto/"), "the late paste lost its folder");
    assert!(to.is_none(), "the folder kept after its paste");
    let mut to = Some(("/mnt/nas-prova/foto/".to_string(), t0));
    assert_eq!(paste_target(&mut to, false, t0 + Duration::from_millis(500)), None);
    assert!(to.is_some(), "forgotten before a second");
    assert_eq!(paste_target(&mut to, false, late), None);
    assert!(to.is_none(), "kept with nothing read");
    assert_eq!(paste_target(&mut to, true, late), None, "a Ctrl+V after: into the folder open");
}

/// The five files in the copy, still marked.
fn copy_all(h: &mut Harness) {
    h.app.select_all();
    run(h, Act::Copy(None));
    assert_eq!(copied(h).len(), 5);
}

/// The filter open with "png" typed, the keyboard then on `focus`.
fn filter_on(h: &mut Harness, focus: crate::Focus) {
    h.app.open_filter();
    h.frame(Vec::new());
    h.frame(vec![Event::Text("png".into())]);
    h.key(Key::Enter);
    h.app.focus = focus;
    h.frame(Vec::new());
    assert!(h.app.names.filter.is_some() && !h.ctx.egui_wants_keyboard_input());
}

fn esc(pressed: bool, repeat: bool) -> Event {
    Event::Key { key: Key::Escape, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }
}

/// TPAN: with the keyboard in the panel on the left (whichever of its blocks) Esc does what the
/// Keys button says: it closes the filter, then takes everything out of the copy, one thing for
/// each press, its repeats none. Ctrl + Shift + C is not listed there: nothing counts as selected
/// with the keyboard in the panel (`chosen`), and the Edit menu's entry is greyed out.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tpan_esc_with_the_keyboard_in_the_panel() {
    use crate::Focus;
    if own_folder("clip_edit::tests::tpan_esc_with_the_keyboard_in_the_panel") {
        return;
    }
    // A device made up below, in this process of the test's own: those of this computer are not looked for again.
    crate::devices::UNWATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut h = five("clip-panel");
    let take_out = h.app.i18n.t("key-take-out-chosen");
    let listed = |h: &Harness| h.app.keys_rows(&h.app.grid_key_lists()).iter().any(|(k, _)| *k == take_out);
    assert!(listed(&h), "Ctrl + Shift + C not listed with the keyboard in the grid");
    // A real click on the title of a block: the keyboard goes to the panel.
    h.keep_painted = true;
    h.app.settings.bookmarks = vec![crate::bookmarks::Bookmark { name: "Made up".into(), address: format!("/{}", h.app.dir) }];
    // A row for the Network block: a recent share, made up.
    h.app.settings.network_recent = vec!["smb://nas-prova/foto".into()];
    // And one for the Devices block, where a computer may have none (a container): with no row the keyboard leaves it.
    h.app.devices = vec![crate::devices::Device { name: "Made-up stick".into(), path: "/media/made-up/STICK/".into(), phone: false, serial: None, block: None, internal: false }];
    h.frame(Vec::new());
    let title = h.app.i18n.t("bm-title").to_uppercase();
    let at = h.painted.iter().find(|p| p.0 == title && p.1.max.x < 260.0).expect("the title of the bookmarks").1.center();
    h.keep_painted = false;
    h.click(at);
    assert_eq!(h.app.focus, Focus::Tree);
    assert!(h.app.grid_key_lists().contains(&"hint-grid-tree"), "the Keys list is not the panel's");
    for focus in [Focus::Tree, Focus::Bookmarks(0), Focus::Devices(0), Focus::Network(0)] {
        h.app.focus = Focus::Grid;
        copy_all(&mut h);
        h.app.focus = focus;
        // The five still marked in the grid, but none selected for a command.
        assert!(h.app.marked.len() == 5 && h.app.take_out_chosen_off().is_some() && !listed(&h), "Ctrl + Shift + C listed on {focus:?}");
        // Esc: the filter only, then the copy; its repeats nothing.
        filter_on(&mut h, focus);
        h.frame(vec![esc(true, false)]);
        assert!(h.app.names.filter.is_none(), "Esc left the filter, {focus:?}");
        h.frame(vec![esc(true, true)]);
        h.frame(vec![esc(false, false)]);
        assert_eq!(copied(&h).len(), 5, "the Esc of the filter took the copy out too, {focus:?}");
        h.key(Key::Escape);
        assert!(h.app.clip.is_none(), "Esc left the copy, {focus:?}");
        assert_eq!(h.app.status.status_note, Some(h.app.i18n.t_args("status-taken-out", &[("cut", "no"), ("n", "5")])));
        assert_eq!(h.app.focus, focus);
    }
}

/// TPAN: the Esc of others with the keyboard in the panel on the left: the copy and the filter stay
/// as they are.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tpan_the_esc_of_others_with_the_keyboard_in_the_panel() {
    use crate::Focus;
    if own_folder("clip_edit::tests::tpan_the_esc_of_others_with_the_keyboard_in_the_panel") {
        return;
    }
    let mut h = five("clip-panel-others");
    copy_all(&mut h);
    filter_on(&mut h, Focus::Tree);
    let still = |h: &mut Harness, why: &str| {
        h.key(Key::Escape);
        assert!(copied(h).len() == 5 && h.app.names.filter.is_some(), "Esc {why}");
    };
    h.app.notice = Some(crate::save_dialogs::Notice::new("t".into(), "x".into()));
    still(&mut h, "behind a message");
    h.app.notice = None;
    h.frame(Vec::new());
    h.app.help.open = true;
    still(&mut h, "under the guide");
    h.app.help.open = false;
    h.frame(Vec::new());
    // egui takes the keyboard from a field at its Esc, before the frame.
    h.focus_somewhere();
    still(&mut h, "from a field");
    h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
    h.frame(Vec::new());
    still(&mut h, "from the address bar");
    h.blur();
    egui::Popup::open_id(&h.ctx, egui::Id::unique("a menu"));
    assert!(egui::Popup::is_any_open(&h.ctx));
    still(&mut h, "under a menu");
    h.app.focus = Focus::Tree;
    h.app.activate(0);
    h.until(|a| a.viewing.is_some(), "the viewer open");
    h.frame(vec![esc(true, false)]);
    assert!(h.app.viewing.is_none(), "Esc went back to the grid");
    h.frame(vec![esc(true, true)]);
    h.frame(vec![esc(false, false)]);
    assert!(copied(&h).len() == 5 && h.app.names.filter.is_some(), "the Esc of the viewer");
}

/// TPAN: the Esc that leaves a field does only that. egui takes the keyboard from the field before
/// the frame, so the grid read the same Esc: leaving the address bar closed the filter, and leaving
/// either took everything out of the copy.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tpan_esc_in_a_field_leaves_the_copy() {
    use crate::Focus;
    if own_folder("clip_edit::tests::tpan_esc_in_a_field_leaves_the_copy") {
        return;
    }
    let mut h = five("clip-field-esc");
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    for from in [Focus::Grid, Focus::Tree] {
        h.app.focus = from;
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
        h.frame(Vec::new());
        h.key(Key::Escape);
        assert!(!h.ctx.egui_wants_keyboard_input() && h.app.names.filter.is_some() && copied(&h).len() == 5, "Esc in the address bar, {from:?}");
        // Back in the filter's field.
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        h.key(Key::Escape);
        assert!(h.app.names.filter.is_none() && copied(&h).len() == 5, "Esc in the filter's field, {from:?}");
    }
    h.key(Key::Escape);
    assert!(h.app.clip.is_none(), "the Esc after it, in the grid");
}
