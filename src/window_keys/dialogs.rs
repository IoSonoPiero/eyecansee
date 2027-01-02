//! #311: the windows and questions over the grid, the viewer and the editor: Tab, the arrows,
//! Enter and Esc go through their fields, lists, choices and buttons.

use super::*;

/// #311: the windows with fields (Open location, Bookmarks > Configure, the master password,
/// Convert, the editor's Resize): with nothing focused Tab did nothing, its keys went to a row of
/// buttons these windows have not. Tab goes through their fields, lists and buttons, as in Server
/// manager.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_the_windows_with_fields() {
    if own_folder("window_keys::dialogs::tab_goes_through_the_windows_with_fields") {
        return;
    }
    let mut h = on_grid("keys-address");
    h.app.open_address = Some(crate::address::AddressForm::new());
    tab_goes_through(&mut h, modal("open-address"), |a| a.open_address.is_some(), 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.open_address.is_none(), "Esc did not close Open location");

    let mut h = on_grid("keys-bookmarks");
    let mark = |name: &str| crate::bookmarks::Bookmark { name: name.into(), address: "/".into() };
    h.app.settings.bookmarks = vec![mark("x"), mark("y")];
    h.app.bookmarks.configuring = true;
    tab_goes_through(&mut h, modal("bookmarks"), |a| a.bookmarks.configuring, 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!h.app.bookmarks.configuring, "Esc did not close Bookmarks");

    let mut h = on_grid("keys-unlock");
    // A master password there to ask for: without one the question goes at once (audit 8/12 T8.2).
    crate::servers::set_password("Made-up-master-password-for-the-tests").unwrap();
    h.app.ask_master(crate::vault_page::Then::Manager(None));
    tab_goes_through(&mut h, modal("unlock"), |a| a.unlock.is_some(), 2, false);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.unlock.is_none(), "Esc did not close the master password");

    let mut h = on_grid("keys-convert");
    let a = h.app.files()[0].path.clone();
    h.app.open_batch(Some(a));
    tab_goes_through(&mut h, modal("batch-ask"), |a| a.batch.is_some(), 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.batch.is_none(), "Esc did not close Convert");

    let mut h = in_editor("keys-resize");
    h.key_with(Key::I, Modifiers::COMMAND | Modifiers::ALT);
    let resizing = |a: &App| a.editor.as_ref().is_some_and(crate::edit_page::Window::resizing);
    assert!(resizing(&h.app), "Ctrl+Alt+I did not open Resize");
    tab_goes_through(&mut h, modal("edit-resize"), resizing, 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!resizing(&h.app) && h.app.editor.is_some(), "Esc did not close Resize only");
}

/// A message or a question that comes by itself over a window with fields (the answer on the
/// updates, a phone that KDE holds: both made up here) has the keys from the first frame after it
/// is drawn: Esc closes it and leaves the window under it, whether the keyboard was on nothing
/// there, in its field or on one of its controls. With the keyboard on its own button, the message
/// left Esc to the window with fields: FFmpeg needed stayed, and Convert under it closed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn esc_over_a_window_with_fields_closes_what_is_on_top() {
    if own_folder("window_keys::dialogs::esc_over_a_window_with_fields_closes_what_is_on_top") {
        return;
    }
    let mut h = on_grid("keys-over-fields");
    let a = h.app.files()[0].path.clone();
    // A window: its name, what opens and closes it, whether it is open.
    type Shown = fn(&App) -> bool;
    type Form<'a> = (&'a str, &'a dyn Fn(&mut App, bool), Shown);
    type Question = (&'static str, fn(&mut App, bool), Shown);
    let convert = |app: &mut App, open: bool| if open { app.open_batch(Some(a.clone())) } else { app.batch = None };
    let rename = |app: &mut App, open: bool| if open { app.ask_rename(Some(a.clone())) } else { app.rename = None };
    let forms: [Form; 3] = [("Convert", &convert, |app| app.batch.is_some()), ("the Options", &|app, open| app.options = open, |app| app.options), ("Rename", &rename, |app| app.rename.is_some())];
    let questions: [Question; 2] =
        [("the answer on the updates", |app, open| app.update_note = open.then(|| "Made up: nothing new.".to_string().into()), |app| app.update_note.is_some()), ("the phone KDE holds", |app, open| app.kiod_ask = open, |app| app.kiod_ask)];
    let mut wrong = Vec::new();
    for (form, set_form, form_open) in forms {
        for (question, set_question, asked) in questions {
            for (tab, drawn) in [false, true].into_iter().flat_map(|tab| (1..=4).map(move |drawn| (tab, drawn))) {
                set_form(&mut h.app, true);
                (0..3).for_each(|_| h.frame(Vec::new()));
                assert!(form_open(&h.app), "{form} did not open");
                if tab {
                    h.key(Key::Tab);
                    h.frame(Vec::new());
                }
                set_question(&mut h.app, true);
                (0..drawn).for_each(|_| h.frame(Vec::new()));
                h.key(Key::Escape);
                h.frame(Vec::new());
                if asked(&h.app) || !form_open(&h.app) {
                    wrong.push(format!("{question} over {form}, Tab pressed there {tab}, Esc after {drawn} frames: {question} still there {}, {form} still open {}", asked(&h.app), form_open(&h.app)));
                }
                set_question(&mut h.app, false);
                set_form(&mut h.app, false);
                h.blur();
                (0..3).for_each(|_| h.frame(Vec::new()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Audit 30/12 A30b.d1: a password typed is a password for a screen reader too: its field says that it is one, and
/// what was typed is told by nothing in the window.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_password_typed_is_not_told_to_a_screen_reader() {
    if own_folder("window_keys::dialogs::a_password_typed_is_not_told_to_a_screen_reader") {
        return;
    }
    let mut h = on_grid("keys-password-reader");
    h.ctx.enable_accesskit();
    // Both made up.
    crate::servers::set_password("Made-up-master-password-for-the-tests").unwrap();
    let typed = "made-up-typed";
    h.app.ask_master(crate::vault_page::Then::Manager(None));
    let field = |h: &mut Harness| h.nodes().into_iter().find(|n| n.role() == egui::accesskit::Role::PasswordInput);
    h.until(|a| a.unlock.is_some(), "the master password asked");
    h.frame(Vec::new());
    h.frame(vec![egui::Event::Text(typed.into())]);
    let value = field(&mut h).expect("no field of a password").value().map(str::to_string).unwrap_or_default();
    assert_eq!(value.chars().count(), typed.len(), "nothing typed in the field: {value:?}");
    assert!(!value.chars().any(char::is_alphanumeric), "the password told: {value:?}");
    let told = h.nodes().iter().any(|n| [n.value(), n.label(), n.description()].into_iter().flatten().any(|t| t.contains(typed)));
    assert!(!told, "the password told by another control");
}

/// #311: the questions with a control besides their buttons: Tab and the arrows went round the
/// buttons only, and the control could not be reached from the keyboard ("Also in subfolders" of
/// Find duplicates, "Apply to all" of a name taken while pasting, the list of formats of Export
/// as a 3D model, the link of a phone that stalled). Tab goes through it with the buttons, Space
/// or Enter on it ticks the box, opens the list or the link, not the highlighted button. The
/// search under way of Find duplicates: its Cancel is highlighted, Enter presses it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_reaches_the_choices_of_the_questions() {
    if own_folder("window_keys::dialogs::tab_reaches_the_choices_of_the_questions") {
        return;
    }
    let mut h = on_grid("keys-dup-ask");
    h.app.open_duplicates(None);
    let asked = |a: &App| a.duplicates.as_ref().is_some_and(crate::dup_page::Window::asking);
    tab_goes_through(&mut h, modal("dup-ask"), asked, 3, true);
    // Search highlighted when it opens; the box is above it.
    h.app.duplicates = None;
    h.frame(Vec::new());
    h.app.open_duplicates(None);
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.frame(Vec::new());
    h.key(Key::Space);
    h.frame(Vec::new());
    let sub = |a: &App| a.duplicates.as_ref().is_some_and(crate::dup_page::Window::sub);
    assert!(asked(&h.app) && !sub(&h.app), "Space on \"Also in subfolders\" did not untick it, or searched");
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(asked(&h.app) && sub(&h.app), "Enter on \"Also in subfolders\" did not tick it, or searched");

    let mut h = on_grid("keys-dup-progress");
    h.app.open_duplicates(None);
    h.app.duplicates.as_mut().unwrap().search_forever();
    tab_goes_through(&mut h, modal("dup-progress"), |a| a.duplicates.is_some(), 1, false);
    h.blur();
    h.frame(Vec::new());
    h.key(Key::Tab);
    h.key(Key::Enter);
    assert!(h.app.duplicates.is_none(), "Enter on Cancel did not stop the search");

    let mut h = on_grid("keys-paste");
    let d = h.app.dir.clone();
    let conflicts = Some(vec![(format!("{d}a.png"), "a.png".to_string()), (format!("{d}b.png"), "b.png".to_string())]);
    h.app.paste_ask = Some(crate::PasteAsk { dir: d.clone(), conflicts: conflicts.clone(), files: Default::default(), choices: Default::default(), all: false, what: None, dropped: false });
    tab_goes_through(&mut h, modal("paste"), |a| a.paste_ask.is_some(), 5, true);
    // Keep both highlighted when it opens; "Apply to all" is above the buttons.
    h.app.paste_ask = None;
    h.frame(Vec::new());
    h.app.paste_ask = Some(crate::PasteAsk { dir: d, conflicts, files: Default::default(), choices: Default::default(), all: false, what: None, dropped: false });
    h.frame(Vec::new());
    h.frame(Vec::new());
    for _ in 0..3 {
        h.key_with(Key::Tab, Modifiers::SHIFT);
    }
    h.key(Key::Space);
    h.frame(Vec::new());
    let ask = h.app.paste_ask.as_ref().expect("Space on \"Apply to all\" answered the question");
    assert!(ask.all && ask.choices.is_empty(), "Space on \"Apply to all\" did not tick it");

    let mut h = Harness::new(&folder("keys-model", &["a.png"]));
    std::fs::write(crate::audit_family_1::guard().join("keys-model/m.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    h.app.refresh();
    h.until(|a| a.files().len() == 2, "m.obj listed");
    let m = h.app.files().iter().find(|f| f.path.ends_with("m.obj")).unwrap().path.clone();
    h.app.open_model_export(Some(m));
    assert!(h.app.model_export.is_some(), "Export as a 3D model did not open");
    tab_goes_through(&mut h, |l| l.order == egui::Order::Middle, |a| a.model_export.is_some(), 3, true);
    // Export highlighted when it opens; the list of formats is above it.
    h.app.model_export = None;
    h.frame(Vec::new());
    let m = h.app.files().iter().find(|f| f.path.ends_with("m.obj")).unwrap().path.clone();
    h.app.open_model_export(Some(m));
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.key(Key::Space);
    h.frame(Vec::new());
    assert!(h.app.model_export.is_some() && egui::Popup::is_any_open(&h.ctx), "Space on the list of formats did not open it, or exported");

    let mut h = on_grid("keys-stalled");
    let notice = crate::save_dialogs::Notice::new("t".into(), "x".into());
    h.app.stall_notice = Some(notice.text.clone());
    h.app.notice = Some(notice);
    tab_goes_through(&mut h, modal("notice"), |a| a.notice.is_some(), 2, true);
}

/// #311: the editor's question before saving a copy of a photo with metadata has a list of what
/// to keep: Tab went round Save and Cancel only. It reaches the list, Space opens it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_reaches_the_list_of_the_editor_save() {
    if own_folder("window_keys::dialogs::tab_reaches_the_list_of_the_editor_save") {
        return;
    }
    let dir = folder("keys-edit-save", &["a.png"]);
    let exif = crate::encode::tests::large_exif(10, 0);
    let photo = crate::encode::Original::with_exif(image::DynamicImage::new_rgb8(8, 6), Some(exif));
    std::fs::write(dir.join("p.jpg"), photo.encode(&crate::encode::Options::default()).unwrap()).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "p.jpg listed");
    let p = h.app.files().iter().find(|f| f.path.ends_with("p.jpg")).unwrap().path.clone();
    h.app.open_editor(Some(p), crate::edit_page::Tool::Select);
    h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
    h.key_with(Key::R, Modifiers::COMMAND);
    h.key_with(Key::S, Modifiers::COMMAND);
    let asked = |a: &App| a.editor.as_ref().is_some_and(crate::edit_page::Window::asking);
    h.until(asked, "the question before saving");
    tab_goes_through(&mut h, modal("edit-save"), asked, 3, true);
    // Save highlighted when it opens; the list is above it.
    h.blur();
    h.frame(Vec::new());
    for _ in 0..3 {
        h.key_with(Key::Tab, Modifiers::SHIFT);
        if !egui::Popup::is_any_open(&h.ctx) {
            h.key(Key::Space);
        }
        if egui::Popup::is_any_open(&h.ctx) {
            break;
        }
    }
    assert!(asked(&h.app) && egui::Popup::is_any_open(&h.ctx), "Space did not open the list of what to keep, or answered the question");
}

/// #311: the small Copy of the message windows (the end of a check for updates, a message, the
/// summary of Convert) could not be reached from the keyboard: Tab goes to it after the buttons
/// (Piero, 24/11), and Enter on it copies, the window stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_reaches_the_copy_of_the_messages() {
    if own_folder("window_keys::dialogs::tab_reaches_the_copy_of_the_messages") {
        return;
    }
    let mut h = on_grid("keys-update");
    h.app.update_note = Some("x".to_string().into());
    tab_goes_through(&mut h, modal("update"), |a| a.update_note.is_some(), 2, true);
    // Close highlighted when it opens, Copy after it.
    h.app.update_note = None;
    h.frame(Vec::new());
    h.app.update_note = Some("x".to_string().into());
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key(Key::Tab);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.update_note.is_some(), "Enter on Copy closed the window");

    let mut h = on_grid("keys-notice");
    h.app.notice = Some(crate::save_dialogs::Notice::new("t".into(), "x".into()));
    tab_goes_through(&mut h, modal("notice"), |a| a.notice.is_some(), 2, true);

    let mut h = on_grid("keys-summary");
    let dir = h.app.dir.clone();
    h.app.batch_summary = Some(crate::batch_summary::Summary { title: "t".into(), text: "x".into(), warning: false, groups: Vec::new(), open: Some(dir), copy: "x".into() });
    tab_goes_through(&mut h, modal("batch-summary"), |a| a.batch_summary.is_some(), 3, true);
}

/// Extract pages… (#439): Tab goes through its boxes, All, None and the buttons; Space ticks a page,
/// the keys of the grid and the viewer reach nothing under it, Esc closes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_the_pages() {
    if own_folder("window_keys::dialogs::tab_goes_through_the_pages") {
        return;
    }
    let mut h = Harness::new(&folder("keys-pages", &["a.png"]));
    std::fs::write(crate::audit_family_1::guard().join("keys-pages/scan.tif"), crate::frames::pages::tests::tiff_pages(&[(8, 6, 10), (8, 6, 90)])).unwrap();
    h.app.refresh();
    h.until(|a| a.files().len() == 2, "scan.tif listed");
    let scan = h.app.files().iter().find(|f| f.path.ends_with("scan.tif")).unwrap().path.clone();
    h.app.open_pages(crate::pages_jobs::Op::Extract, Some(scan));
    h.until(|a| a.page_choice.chosen() == Some(0), "the pages in the window");
    tab_goes_through(&mut h, modal("pages"), |a| a.page_choice.open(), 5, true);
    h.blur();
    h.frame(Vec::new());
    h.key(Key::Tab);
    h.key(Key::Space);
    h.frame(Vec::new());
    assert_eq!(h.app.page_choice.chosen(), Some(1), "Space on the first box did not tick it alone");
    let before = (h.app.selected, h.app.dir.clone());
    for (key, modifiers) in [(Key::End, Modifiers::NONE), (Key::Delete, Modifiers::NONE), (Key::F2, Modifiers::NONE), (Key::E, Modifiers::COMMAND)] {
        h.blur();
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        assert!(h.app.page_choice.open() && h.app.rename.is_none() && h.app.editor.is_none() && h.app.delete_restore.delete_confirm.is_none(), "{key:?} reached what is under the window");
    }
    assert_eq!((h.app.selected, h.app.dir.clone()), before);
    h.key(Key::Escape);
    assert!(!h.app.page_choice.open(), "Esc did not close Extract pages");
}

/// #311: Help > About had no control reachable from the keyboard: Tab goes through its links
/// (and the copy of the graphics card), Enter on a link opens it and the window stays; with
/// nothing focused Enter closes it, as before, and Esc too (Piero, 24/11).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_about() {
    if own_folder("window_keys::dialogs::tab_goes_through_about") {
        return;
    }
    let mut h = on_grid("keys-about");
    h.app.about = true;
    tab_goes_through(&mut h, |l| l.order == egui::Order::Middle, |a| a.about, 2, true);
    h.blur();
    h.frame(Vec::new());
    h.key(Key::Tab);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.about, "Enter on a link closed About");
    h.blur();
    h.frame(Vec::new());
    h.key(Key::Enter);
    assert!(!h.app.about, "Enter with nothing focused did not close About");
    h.app.about = true;
    h.frame(Vec::new());
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!h.app.about, "Esc did not close About");
}

/// #311: the questions with a row of buttons (`confirm::choose`): deleting, turning pictures of
/// the grid, leaving a turn of the viewer or the changes of the editor not saved, Rename, New
/// folder, saving a turn of the viewer, KDE holding a phone. Tab with nothing focused goes through their buttons, the arrows too, Esc cancels.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_the_rows_of_buttons() {
    if own_folder("window_keys::dialogs::tab_goes_through_the_rows_of_buttons") {
        return;
    }
    let mut h = on_grid("keys-delete");
    h.key(Key::Delete);
    assert!(h.app.delete_restore.delete_confirm.is_some(), "Del did not ask");
    tab_goes_through(&mut h, modal("delete"), |a| a.delete_restore.delete_confirm.is_some(), 2, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.delete_restore.delete_confirm.is_none(), "Esc did not cancel the deletion");

    let mut h = on_grid("keys-batch-turn");
    h.key_with(Key::R, Modifiers::COMMAND);
    assert!(h.app.batch_turn.is_some(), "Ctrl+R on the grid did not ask");
    tab_goes_through(&mut h, modal("batch-turn"), |a| a.batch_turn.is_some(), 2, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.batch_turn.is_none(), "Esc did not cancel the turn");

    let mut h = crate::audit_family_1::turned_middle("keys-turn-leave");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.after_turn.is_some(), "Esc on a turn not saved did not ask");
    tab_goes_through(&mut h, modal("turn-leave"), |a| a.after_turn.is_some(), 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.after_turn.is_none() && h.app.viewing.is_some(), "Esc did not stay in the viewer");

    let mut h = in_editor("keys-edit-leave");
    h.key_with(Key::R, Modifiers::COMMAND);
    h.key(Key::Escape);
    h.frame(Vec::new());
    let asked = |a: &App| a.editor.as_ref().is_some_and(crate::edit_page::Window::asking);
    assert!(asked(&h.app), "Esc on changes not saved did not ask");
    tab_goes_through(&mut h, modal("rotate-leave"), asked, 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!asked(&h.app) && h.app.editor.is_some(), "Esc did not go back to the editor");

    let mut h = on_grid("keys-rename");
    h.app.ask_rename(None);
    tab_goes_through(&mut h, modal("rename"), |a| a.rename.is_some(), 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.rename.is_none(), "Esc did not cancel Rename");

    let mut h = on_grid("keys-new-folder");
    h.app.ask_new_folder(None);
    tab_goes_through(&mut h, modal("new-folder"), |a| a.new_folder.is_some(), 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.new_folder.is_none(), "Esc did not cancel New folder");

    let mut h = crate::audit_family_1::turned_middle("keys-save");
    h.key_with(Key::S, Modifiers::COMMAND);
    h.until(|a| a.save_ready.is_some(), "the question before saving the turn");
    tab_goes_through(&mut h, modal("save"), |a| a.save_ready.is_some(), 2, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.save_ready.is_none() && h.app.turn_unsaved(), "Esc did not cancel the save");

    let mut h = on_grid("keys-kiod");
    h.app.kiod_ask = true;
    tab_goes_through(&mut h, modal("kiod"), |a| a.kiod_ask, 2, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!h.app.kiod_ask, "Esc did not cancel");
}

/// The app on a folder with a small 3D model, m.obj, and Export as a 3D model open on it.
fn exporting(name: &str) -> Harness {
    let mut h = Harness::new(&folder(name, &["a.png"]));
    std::fs::write(crate::audit_family_1::guard().join(name).join("m.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    h.app.refresh();
    h.until(|a| a.files().len() == 2, "m.obj listed");
    let m = h.app.files().iter().find(|f| f.path.ends_with("m.obj")).unwrap().path.clone();
    h.app.open_model_export(Some(m));
    h.frame(Vec::new());
    h.frame(Vec::new());
    h
}

/// #311: a list of a question opened from the keyboard (the formats of Export as a 3D model): its
/// keys are the list's. ↓ and Enter chose a button of the window and pressed it (Export), Esc
/// cancelled the window instead of closing the list.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_list_of_a_question_takes_its_keys() {
    if own_folder("window_keys::dialogs::a_list_of_a_question_takes_its_keys") {
        return;
    }
    let mut h = exporting("keys-model-list");
    let kind = |h: &Harness| h.app.model_export.as_ref().map(|f| f.kind);
    let before = kind(&h);
    // Export highlighted when it opens; the list of formats is above it.
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.key(Key::Space);
    h.frame(Vec::new());
    assert!(egui::Popup::is_any_open(&h.ctx), "Space did not open the list");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!egui::Popup::is_any_open(&h.ctx) && kind(&h) == before, "Esc did not close the list only");
    h.key(Key::Space);
    h.frame(Vec::new());
    // The first ↓ goes to the format chosen, the first of the list; the second to the next one.
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(kind(&h).is_some() && kind(&h) != before, "↓ and Enter in the list did not choose another format, or exported");
}

/// #311: Esc with a control focused (reached with Tab) closes as with nothing focused: the results
/// of Find duplicates and Convert kept it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn esc_closes_with_a_control_focused() {
    if own_folder("window_keys::dialogs::esc_closes_with_a_control_focused") {
        return;
    }
    let mut h = on_grid("keys-esc-duplicates");
    h.app.open_duplicates(None);
    h.frame(Vec::new());
    h.key(Key::Enter);
    h.until(App::dup_page_shown, "the results of Find duplicates");
    h.key(Key::Tab);
    assert!(focused(&h).is_some(), "Tab reached nothing");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.duplicates.is_none(), "Esc with a control focused did not close Find duplicates");

    let mut h = on_grid("keys-esc-convert");
    let a = h.app.files()[0].path.clone();
    h.app.open_batch(Some(a));
    h.frame(Vec::new());
    h.key(Key::Tab);
    assert!(focused(&h).is_some(), "Tab reached nothing");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.batch.is_none(), "Esc with a control focused did not close Convert");
}

/// #311: in the windows with fields, Enter on Cancel (the last control, reached with Shift+Tab)
/// cancels: the window does not also read it as Open, Unlock or Resize.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn enter_on_cancel_cancels() {
    if own_folder("window_keys::dialogs::enter_on_cancel_cancels") {
        return;
    }
    let mut h = on_grid("keys-cancel-address");
    let dir = h.app.dir.clone();
    h.app.open_address = Some(crate::address::AddressForm { url: "/".into(), ..crate::address::AddressForm::new() });
    h.frame(Vec::new());
    h.blur();
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.open_address.is_none() && h.app.dir == dir, "Enter on Cancel did not cancel Open location, or opened the address");

    let mut h = in_editor("keys-cancel-resize");
    h.key_with(Key::I, Modifiers::COMMAND | Modifiers::ALT);
    h.frame(Vec::new());
    h.blur();
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.key(Key::Enter);
    h.frame(Vec::new());
    let w = h.app.editor.as_ref().expect("the editor closed");
    assert!(!w.resizing() && !crate::edit_page::Window::asking(w), "Enter on Cancel did not close Resize");
}

/// FINOP: the windows that tell how a work ended, with more to say than a small window holds (675
/// x 300 points, the smallest): the title and the buttons stay on screen, the text scrolls with the
/// wheel and starts from its top in a window opened again; the keys are those of a short one: Tab
/// and the arrows go through the buttons and Copy, Enter on Copy takes the whole text and leaves
/// the window, Enter on Close and Esc close it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_long_end_scrolls_and_keeps_its_buttons() {
    if own_folder("window_keys::dialogs::a_long_end_scrolls_and_keeps_its_buttons") {
        return;
    }
    let names: String = (1..=30).map(|i| format!("\n- name{i}")).collect();
    let text = format!("Done\n\n**Not done**{names}");
    type Open = fn(&mut App, &str);
    type Up = fn(&App) -> bool;
    let windows: [(&str, Open, Up); 3] = [
        ("notice", |a, text| a.notice = Some(crate::save_dialogs::Notice { warning: true, open: Some("/".into()), ..crate::save_dialogs::Notice::new("Title".into(), text.into()) }), |a| a.notice.is_some()),
        ("batch-summary", |a, text| a.batch_summary = Some(crate::batch_summary::Summary { title: "Title".into(), text: text.into(), warning: true, groups: Vec::new(), open: Some("/".into()), copy: crate::save_dialogs::plain(text) }), |a| a.batch_summary.is_some()),
        ("jobs-report", |a, text| {
            let part = crate::jobs_report::Part::of_notice(&crate::save_dialogs::Notice::new("Job".into(), text.into()));
            a.jobs_report = Some(crate::jobs_report::Report { parts: vec![part.clone(), part], open: Some("/".into()) });
        }, |a| a.jobs_report.is_some()),
    ];
    for (id, open, up) in windows {
        let mut h = on_grid(&format!("long-{id}"));
        (h.size, h.keep_painted) = (egui::vec2(675.0, 300.0), true);
        let title = if id == "jobs-report" { h.app.i18n.t("jobs-report-title") } else { "Title".to_string() };
        let fixed = [title, h.app.i18n.t("notice-close"), h.app.i18n.t("summary-open-folder")];
        let shown = |h: &mut Harness| {
            open(&mut h.app, &text);
            (0..30).for_each(|_| h.frame(Vec::new()));
        };
        let whole = |h: &Harness| {
            let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).expect("no window");
            assert!(h.ctx.content_rect().contains_rect(window), "{id}: out of the screen: {window:?}");
            fixed.iter().for_each(|t| assert!(h.visible(t), "{id}: {t:?} not seen"));
        };
        shown(&mut h);
        whole(&h);
        assert!(h.visible("name1") && !h.visible("name30"), "{id}: not from its top, or all of it seen");
        tab_goes_through(&mut h, modal(id), up, 3, true);
        // The wheel, over the text.
        let at = h.painted.iter().find(|(t, _)| t == "name1").unwrap().1.center();
        h.frame(vec![egui::Event::PointerMoved(at)]);
        for _ in 0..60 {
            h.frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -100.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE }]);
        }
        (0..30).for_each(|_| h.frame(Vec::new()));
        whole(&h);
        assert!(h.visible("name30") && !h.visible("name1"), "{id}: the wheel does not scroll it");
        for key in [Key::Escape, Key::Enter] {
            h.key(key);
            h.frame(Vec::new());
            assert!(!up(&h.app), "{id}: {key:?} did not close it");
            h.frame(Vec::new());
            shown(&mut h);
            assert!(h.visible("name1"), "{id}: opened again, not from its top");
        }
        // Close, Open the folder, Copy: Enter there copies all of it.
        h.key(Key::Tab);
        h.key(Key::Tab);
        h.key(Key::Enter);
        assert!(h.copied.as_ref().is_some_and(|c| c.contains("- name30") && !c.contains("**")), "{id}: Copy took {:?}", h.copied);
        h.frame(Vec::new());
        assert!(up(&h.app), "{id}: Enter on Copy closed the window");
    }
}

/// #19: the windows of Encrypt and Decrypt with a password.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_encrypt_and_decrypt() {
    if own_folder("window_keys::dialogs::tab_goes_through_encrypt_and_decrypt") {
        return;
    }
    let mut h = on_grid("keys-encrypt");
    h.app.open_encrypt(None);
    h.until(|a| a.crypt.encrypt.as_ref().is_some_and(|w| w.settled), "the sidecars");
    tab_goes_through(&mut h, modal("encrypt"), |a| a.crypt.encrypt.is_some(), 5, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!h.app.crypt.asking(), "Esc did not close Encrypt");

    let dir = crate::audit_family_1::folder("keys-decrypt", &[]);
    std::fs::write(dir.join("a.png.age"), b"made up").unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the folder");
    let sealed = h.app.files()[0].path.clone();
    h.app.open_decrypt(Some(sealed));
    tab_goes_through(&mut h, modal("decrypt"), |a| a.crypt.decrypt.is_some(), 2, false);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!h.app.crypt.asking(), "Esc did not close Decrypt");
}
