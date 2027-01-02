//! Save, Save as and Extract of the pages of a PDF in the app, without a screen. The PDFs are made
//! up (`pdf::fake`), their names too; the trash is that of the folder of each run.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use eframe::egui::{Key, Modifiers};

use super::*;
use crate::audit_family_1::{Harness, folder, guard, own_folder_with};
use crate::i18n::I18n;
use crate::loader::Msg;
use crate::pdf::{OnDisk, fake};
use crate::pdf_pages::order::Order;
use crate::pdf_pages::remade::still;

mod live;
mod phone;

/// The new PDFs the engine has made, or failed to, and handed over: also those given up meanwhile.
pub(super) static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn own(name: &str) -> bool {
    own_folder_with(&format!("pdf_pages::save::tests::{name}"), &[(fake::VAR, OsStr::new("1"))])
}

/// The app on a folder with `doc.pdf`, its pages open; what is deleted goes to the trash of the run.
fn opened(name: &str, pdf: &[u8]) -> (Harness, PathBuf) {
    let file = folder(name, &["a.png"]).join("doc.pdf");
    std::fs::write(&file, pdf).unwrap();
    let mut h = Harness::new(file.parent().unwrap());
    h.app.i18n = I18n::new("en");
    h.app.settings.local_permanent = false;
    h.until(|a| a.files().len() == 2, "the files listed");
    open(&mut h);
    (h, file)
}

fn open(h: &mut Harness) {
    let (ctx, path) = (h.ctx.clone(), h.app.files().iter().find(|f| f.path.ends_with("doc.pdf")).unwrap().path.clone());
    h.app.open_pdf_pages(&ctx, Some(path));
    h.until(|a| a.pdf_pages.page.is_some(), "the pages open");
    h.keep_painted = true;
    h.frame(Vec::new());
}

fn change(h: &mut Harness, change: impl FnOnce(&mut Order)) {
    change(&mut h.app.pdf_pages.page.as_mut().expect("the pages closed").order);
}

/// The page 2 of the file taken out.
fn without_2(h: &mut Harness) {
    change(h, |o| assert!(o.remove(&[1])));
}

fn choose(h: &mut Harness, pages: &[usize]) {
    let page = h.app.pdf_pages.page.as_mut().unwrap();
    page.choice.all(false);
    pages.iter().for_each(|&n| page.choice.click(n, false));
}

fn step(a: &App) -> &Step {
    &a.pdf_pages.save.step
}

/// `what` asked, until its question.
fn ask(h: &mut Harness, what: Ask) {
    h.app.pdf_pages_ask(what);
    h.until(|a| matches!(step(a), Step::Asking(..)), "the question");
    // Laid out, then drawn.
    (0..3).for_each(|_| h.frame(Vec::new()));
}

/// Save as asked, until its window has the keyboard in the name.
fn save_as(h: &mut Harness) {
    h.app.pdf_pages_ask(Ask::SaveAs);
    naming(h);
}

fn naming(h: &mut Harness) {
    h.until(|a| matches!(step(a), Step::Naming(_)), "the window of the name");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.ctx.text_edit_focused(), "the name without the keyboard");
}

/// The name typed over the one selected.
fn type_name(h: &mut Harness, name: &str) {
    h.key_with(Key::A, Modifiers::COMMAND);
    h.key(Key::Backspace);
    h.frame(vec![eframe::egui::Event::Text(name.into())]);
    h.frame(Vec::new());
}

fn ended(h: &mut Harness) {
    h.until(|a| matches!(step(a), Step::Idle) && a.saving.is_empty() && a.ending.quit_jobs.saves.is_empty(), "the save ended");
}

/// Everything drawn, as one text.
fn drawn(h: &Harness) -> String {
    h.painted.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join("\n")
}

/// Frames until `text` is drawn.
#[track_caller]
fn until_drawn(h: &mut Harness, text: &str) {
    let wait = crate::test_wait::Wait::within(60);
    while !drawn(h).contains(text) {
        wait.check(|| format!("{text:?} drawn: {}", drawn(h)));
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The bytes of the files in the trash of the run.
fn trashed() -> Vec<Vec<u8>> {
    let dir = PathBuf::from(std::env::var("XDG_DATA_HOME").unwrap()).join("Trash/files");
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| std::fs::read(e.path()).unwrap()).collect()
}

/// The same with a PDF of one page, turned: its pages are not named, it has not several.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_of_one_page_changed_meanwhile() {
    if own("a_file_of_one_page_changed_meanwhile") {
        return;
    }
    for (name, pages, id) in [("one-changed", 1, "save-changed-meanwhile"), ("two-changed", 2, "save-file-changed")] {
        for asked in [false, true] {
            let (mut h, file) = opened(&format!("pages-{name}-{asked}"), &fake::file(pages, None));
            change(&mut h, |o| o.turn(&[0], 1));
            let other = fake::file(3, None);
            if asked {
                ask(&mut h, Ask::Save);
                std::fs::write(&file, &other).unwrap();
                h.key(Key::Enter);
            } else {
                std::fs::write(&file, &other).unwrap();
                h.app.pdf_pages_ask(Ask::Save);
            }
            h.until(|a| a.error.is_some(), "said");
            ended(&mut h);
            assert_eq!(h.app.error.take(), Some(h.app.i18n.save_failed(&(id, "doc.pdf".into()))), "{asked}");
            assert!(!h.app.pdf_pages_shown(), "{name}, {asked}: the page of the old file stays");
            assert_eq!(std::fs::read(&file).unwrap(), other, "{name}, {asked}");
        }
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

fn plan(file: &Path) -> Option<String> {
    fake::plan_in(&std::fs::read(file).unwrap())
}

/// Save asks, and nothing is touched until the Yes; then the new file is in its place and the
/// original in the trash. In the grid Ctrl + Z swaps them back; not twice.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_then_undo() {
    if own("save_then_undo") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-save", &before);
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Save), Some(h.app.i18n.t("pdfpages-nothing")));
    without_2(&mut h);
    change(&mut h, |o| o.turn(&[1], 1));
    // No, first.
    ask(&mut h, Ask::Save);
    let said = drawn(&h);
    assert!(said.contains("to the trash") && said.contains("1 page is taken out.") && said.contains("3 pages stay in the file."), "{said}");
    assert!(!said.contains("form"), "{said}");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(matches!(step(&h.app), Step::Idle) && h.app.pdf_pages_shown() && std::fs::read(&file).unwrap() == before);
    // Then yes.
    ask(&mut h, Ask::Save);
    assert!(std::fs::read(&file).unwrap() == before && trashed().is_empty(), "touched before the Yes");
    h.key(Key::Enter);
    ended(&mut h);
    assert_eq!(plan(&file).as_deref(), Some("0 2r1 3"));
    assert_eq!(trashed(), std::slice::from_ref(&before));
    assert!(!h.app.pdf_pages_shown() && h.app.error.is_none(), "{:?}", h.app.error);
    assert_eq!(h.app.status.status_note.as_deref(), Some("doc.pdf saved. Ctrl + Z undoes it."));
    assert_eq!(names(file.parent().unwrap()), ["a.png", "doc.pdf"]);

    let saved = std::fs::read(&file).unwrap();
    assert_eq!(h.app.undo_files_item().0, "Undo save");
    h.frame(Vec::new());
    h.key_with(Key::Z, Modifiers::COMMAND);
    h.until(|a| !a.undoing_files(), "the save undone");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(trashed(), [saved]);
    assert_eq!(h.app.status.status_note.as_deref(), Some("doc.pdf is as it was before the save. The version saved is in the trash."));
    assert!(matches!(h.app.files_undo.last, Last::Nothing));
    // Again: nothing to undo, and nothing said of moves or copies, never made here.
    h.key_with(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.app.status.status_note.as_deref(), Some("Nothing to undo."));
}

/// ANNVIS (2/1): with the file just saved open in the viewer, Ctrl + Z undoes the save there too, and the
/// viewer shows the pages come back; with another file open it says to go back to the grid, and the save can
/// still be undone. Once more: there is nothing to undo, and it is said.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_undone_from_the_viewer() {
    if own("a_save_undone_from_the_viewer") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-undo-viewer", &before);
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    ended(&mut h);
    let saved = std::fs::read(&file).unwrap();
    let pages = |a: &App| a.pdf_open().and_then(|p| a.pdf.docs.get(&p)).map(|o| o.column.pages());
    h.until(|a| a.listing_pending.is_empty(), "the folder read");
    h.app.activate(0);
    h.until(|a| a.viewing == Some(0), "the picture shown");
    h.key_with(Key::Z, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(!h.app.undoing_files() && matches!(h.app.files_undo.last, Last::Local(_)), "undone over another file");
    assert_eq!(h.app.status.status_note.as_deref(), Some("Not in the viewer: go back to the grid."));
    h.app.close_viewer();
    h.app.activate(1);
    h.until(|a| pages(a) == Some(3), "the PDF saved shown");
    h.key_with(Key::Z, Modifiers::COMMAND);
    h.until(|a| !a.undoing_files() && matches!(a.files_undo.last, Last::Nothing), "the save undone");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(trashed(), [saved]);
    h.until(|a| pages(a) == Some(4), "the pages come back shown");
    assert_eq!(h.app.viewing, Some(1));
    h.key_with(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.app.status.status_note.as_deref(), Some("Nothing to undo."));
}

/// X11PER: the changes to the pages hold the session back, until they are saved.
#[cfg(target_os = "linux")]
#[test]
fn the_changes_hold_the_session() {
    if own("the_changes_hold_the_session") {
        return;
    }
    let (mut h, _) = opened("pages-log-out", &fake::file(3, None));
    let why = crate::window_close::log_out::why;
    h.frame(Vec::new());
    assert_eq!(why(), None);
    without_2(&mut h);
    h.frame(Vec::new());
    assert_eq!(why().as_deref(), Some("Unsaved changes"));
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    ended(&mut h);
    h.frame(Vec::new());
    assert_eq!(why(), None, "saved");
}

/// A save whose file was changed after it is not undone: it is said, and both files stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_changed_after_the_save_is_not_undone() {
    if own("a_file_changed_after_the_save_is_not_undone") {
        return;
    }
    let before = fake::file(3, None);
    let (mut h, file) = opened("pages-undo-changed", &before);
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    ended(&mut h);
    std::fs::write(&file, b"%PDF- of another program").unwrap();
    h.frame(Vec::new());
    h.key_with(Key::Z, Modifiers::COMMAND);
    h.until(|a| a.notice.is_some(), "why it was not undone");
    assert!(h.app.notice.as_ref().unwrap().text.contains("changed, renamed or removed after the save"));
    assert_eq!(std::fs::read(&file).unwrap(), b"%PDF- of another program");
    assert_eq!(trashed(), [before]);
}

/// Another program writes the file while the page is open: before Save, or while its question is up.
/// Nothing is written nor trashed, it is said, and the page closes: its pages are no longer those.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_changed_meanwhile_is_not_written_over() {
    if own("a_file_changed_meanwhile_is_not_written_over") {
        return;
    }
    let (mut h, file) = opened("pages-changed", &fake::file(4, None));
    for asked in [false, true] {
        if asked {
            std::fs::write(&file, fake::file(4, None)).unwrap();
            h.until(|a| a.listing_pending.is_empty(), "the folder read");
            open(&mut h);
        }
        without_2(&mut h);
        // Fewer pages than the plan has: the engine would say that a page is not there.
        let other = fake::file(2, None);
        if asked {
            ask(&mut h, Ask::Save);
            std::fs::write(&file, &other).unwrap();
            h.key(Key::Enter);
        } else {
            std::fs::write(&file, &other).unwrap();
            h.app.pdf_pages_ask(Ask::Save);
        }
        h.until(|a| a.error.is_some(), "said");
        ended(&mut h);
        let said = h.app.error.take().unwrap();
        assert!(said.contains("doc.pdf") && said.contains("changed in the meantime"), "{asked}: {said}");
        assert!(!h.app.pdf_pages_shown(), "{asked}: the page of the old file stays");
        assert_eq!(std::fs::read(&file).unwrap(), other, "{asked}");
        assert!(trashed().is_empty() && names(file.parent().unwrap()) == ["a.png", "doc.pdf"], "{asked}");
    }
}

/// The engine stops, refuses the new file it made, makes no PDF, or the folder takes no new file: the
/// original as it was and not in the trash, nothing beside it, the error said, and the page still
/// there with its changes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_that_fails_keeps_the_page() {
    if own("a_save_that_fails_keeps_the_page") {
        return;
    }
    for mark in ["+dies", "+refused", "+late", "+garbage"] {
        let before = fake::with_mark(fake::file(4, None), mark);
        let (mut h, file) = opened(&format!("pages-fail-{}", &mark[1..]), &before);
        without_2(&mut h);
        for what in [Ask::Save, Ask::SaveAs] {
            if matches!(what, Ask::SaveAs) {
                save_as(&mut h);
                h.key(Key::Enter);
            } else {
                h.app.pdf_pages_ask(what);
            }
            h.until(|a| a.error.is_some(), "said");
            ended(&mut h);
            let said = h.app.error.take().unwrap();
            assert!(said.starts_with("Cannot save.") && !said.contains("pdf-e"), "{mark}: {said}");
            assert_eq!(said.contains("The PDF took too long to answer."), mark == "+late", "{mark}: {said}");
            assert!(h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()), "{mark}: the changes lost");
            assert_eq!((std::fs::read(&file).unwrap(), trashed().len(), names(file.parent().unwrap()).len()), (before.clone(), 0, 2), "{mark}");
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let before = fake::file(4, None);
        let (mut h, file) = opened("pages-fail-folder", &before);
        without_2(&mut h);
        ask(&mut h, Ask::Save);
        let dir = file.parent().unwrap();
        let mode = |m| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        h.key(Key::Enter);
        ended(&mut h);
        mode(0o755);
        assert!(h.app.error.is_some() && h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()));
        assert_eq!((std::fs::read(&file).unwrap(), trashed().len(), names(dir).len()), (before, 0, 2));
    }
}

/// A signed PDF: Save is off and says why, Save as writes beside it under a free name.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_signed_pdf_only_into_a_new_file() {
    if own("a_signed_pdf_only_into_a_new_file") {
        return;
    }
    let before = fake::with_mark(fake::file(3, None), "+signed");
    let (mut h, file) = opened("pages-signed", &before);
    let dir = file.parent().unwrap();
    std::fs::write(dir.join("doc (edited).pdf"), b"of the user").unwrap();
    without_2(&mut h);
    let off = h.app.pdf_pages_save_off(&Ask::Save).unwrap();
    assert!(off.contains("digital signature"), "{off}");
    h.app.pdf_pages_ask(Ask::Save);
    assert!(matches!(step(&h.app), Step::Idle));
    save_as(&mut h);
    h.key(Key::Enter);
    h.until(|a| !a.pdf_pages_shown(), "the page closed");
    ended(&mut h);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read(dir.join("doc (edited).pdf")).unwrap(), b"of the user");
    assert_eq!(plan(&dir.join("doc (edited) (2).pdf")).as_deref(), Some("0 2"));
    h.until(|a| a.files().get(a.selected).is_some_and(|f| f.path.ends_with("doc (edited) (2).pdf")), "the new file selected");
}

/// Save as asks the name, "(edited)" proposed with only it selected: Esc leaves the page with its
/// changes; a name already taken, the original's too, is not written over, and the window says under
/// which one it goes; a name that is not one cannot be saved. The page then closes, the new file
/// selected.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_as_asks_the_name() {
    if own("save_as_asks_the_name") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-name", &before);
    let dir = file.parent().unwrap().to_path_buf();
    without_2(&mut h);
    save_as(&mut h);
    assert!(h.visible("Save as") && h.visible("doc (edited).pdf") && !drawn(&h).contains("already exists"), "{}", drawn(&h));
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(matches!(step(&h.app), Step::Idle) && h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()));
    save_as(&mut h);
    // Over the selected name, the extension left.
    h.frame(vec![eframe::egui::Event::Text("doc".into())]);
    h.frame(Vec::new());
    assert!(h.visible("doc.pdf") && drawn(&h).contains("saved as doc (2).pdf"), "{}", drawn(&h));
    for bad in ["", "in/side"] {
        type_name(&mut h, bad);
        assert_eq!(drawn(&h).contains("Not a valid name"), !bad.is_empty(), "{bad:?}");
        h.key(Key::Enter);
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(matches!(step(&h.app), Step::Naming(_)) && h.ctx.text_edit_focused(), "{bad:?}: taken");
    }
    // With the keyboard on nothing Esc and Enter are the window's too.
    h.blur();
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(matches!(step(&h.app), Step::Idle) && h.app.pdf_pages_shown());
    assert_eq!(names(&dir), ["a.png", "doc.pdf"]);
    save_as(&mut h);
    type_name(&mut h, "doc.PDF");
    h.key(Key::Enter);
    h.until(|a| !a.pdf_pages_shown(), "the page closed");
    ended(&mut h);
    assert_eq!((std::fs::read(&file).unwrap(), names(&dir)), (before, vec!["a.png".to_string(), "doc (2).pdf".into(), "doc.pdf".into()]));
    assert_eq!(plan(&dir.join("doc (2).pdf")).as_deref(), Some("0 2-3"));
    assert_eq!(h.app.status.status_note.as_deref(), Some("Pages saved in doc (2).pdf"));
    h.until(|a| a.files().get(a.selected).is_some_and(|f| f.path.ends_with("doc (2).pdf")), "the new file selected");
}

/// Browse… chooses another folder: the file goes there, under a name free there, and the bar says
/// where. Esc on the chooser goes back to the name.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_as_into_another_folder() {
    if own("save_as_into_another_folder") {
        return;
    }
    let before = fake::file(3, None);
    let (mut h, file) = opened("pages-folder", &before);
    let other = folder("pages-folder-other", &[]);
    std::fs::write(other.join("doc (edited).pdf"), b"of the user").unwrap();
    without_2(&mut h);
    save_as(&mut h);
    let browse = h.painted.iter().find(|p| p.0 == "Browse…").expect("no Browse…").1.center();
    let picking = |a: &App| matches!(step(a), Step::Naming(n) if n.picker.as_ref().is_some_and(crate::folder_pick::Picker::dirs_listed));
    h.click(browse);
    h.until(picking, "the folder chooser");
    h.blur();
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(matches!(step(&h.app), Step::Naming(n) if n.picker.is_none()), "Esc on the chooser");
    let there = other.to_string_lossy().into_owned();
    let (rt, ctx) = (h.app.rt.handle().clone(), h.ctx.clone());
    let Step::Naming(n) = &mut h.app.pdf_pages.save.step else { unreachable!() };
    n.picker = Some(crate::folder_pick::Picker::open(&there, &rt, &ctx));
    h.until(picking, "the other folder read");
    h.frame(Vec::new());
    h.blur();
    h.key(Key::Enter);
    // The names of the folder are read in the background. A long path is cut at its start: the
    // folder chosen is seen.
    until_drawn(&mut h, "saved as doc (edited) (2).pdf");
    assert!(drawn(&h).contains("pages-folder-other/"), "{}", drawn(&h));
    h.blur();
    h.key(Key::Enter);
    h.until(|a| !a.pdf_pages_shown(), "the page closed");
    ended(&mut h);
    let made = other.join("doc (edited) (2).pdf");
    assert_eq!((plan(&made).as_deref(), names(&other).len(), names(file.parent().unwrap())), (Some("0 2"), 2, vec!["a.png".to_string(), "doc.pdf".into()]));
    assert_eq!(h.app.status.status_note, Some(format!("Pages saved in {}", made.display())));
}

/// A key in the second frame of the folder chooser is the chooser's, not of the window of the name
/// under it (egui takes a modal opened over another one as the one on top only from its third
/// frame): Esc in the frame after the click on Browse… closes the chooser only; Enter in the frame
/// after the chooser is first drawn, its folder read already, chooses the folder and saves nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_key_in_the_second_frame_of_the_chooser_is_its_own() {
    use crate::folder_pick::Picker;
    use eframe::egui::{Event, PointerButton};
    if own("a_key_in_the_second_frame_of_the_chooser_is_its_own") {
        return;
    }
    let (mut h, file) = opened("pages-chooser-key", &fake::file(3, None));
    let other = folder("pages-chooser-key-other", &[]);
    let there = other.to_string_lossy().into_owned();
    without_2(&mut h);
    save_as(&mut h);
    let picking = |a: &App| matches!(step(a), Step::Naming(n) if n.picker.is_some());
    let browse = h.painted.iter().find(|p| p.0 == "Browse…").expect("no Browse…").1.center();
    let button = |pressed| Event::PointerButton { pos: browse, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for events in [vec![Event::PointerMoved(browse)], vec![button(true)], vec![button(false)]] {
        h.frame(events);
    }
    assert!(picking(&h.app), "Browse… opened no chooser");
    h.key(Key::Escape);
    assert!(matches!(step(&h.app), Step::Naming(_)) && !picking(&h.app), "Esc not taken by the chooser");
    // The keyboard goes back to the name.
    naming(&mut h);
    let (rt, ctx) = (h.app.rt.handle().clone(), h.ctx.clone());
    let Step::Naming(n) = &mut h.app.pdf_pages.save.step else { unreachable!() };
    n.picker = Some(Picker::open(&there, &rt, &ctx));
    // No frame while the folder is read.
    let wait = crate::test_wait::Wait::new();
    while !matches!(step(&h.app), Step::Naming(n) if n.picker.as_ref().is_some_and(Picker::dirs_listed)) {
        wait.check(|| "the folder read".into());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.frame(Vec::new());
    h.blur();
    h.key(Key::Enter);
    assert!(matches!(step(&h.app), Step::Naming(_)) && !picking(&h.app), "Enter not taken by the chooser");
    naming(&mut h);
    assert!(drawn(&h).contains("pages-chooser-key-other/"), "{}", drawn(&h));
    assert_eq!((names(file.parent().unwrap()), names(&other).len()), (vec!["a.png".to_string(), "doc.pdf".into()], 0));
}

/// Save as of a file of a server (`ftp::tests::fake`): the new file goes there, or into the folder
/// of this computer chosen, and the original stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_as_of_a_file_of_a_server() {
    if own("save_as_of_a_file_of_a_server") {
        return;
    }
    let before = fake::file(3, None);
    for here in [false, true] {
        let (target, server) = crate::ftp::tests::fake::start();
        let store = Store::Ftp(crate::ftp::Server::shared(target));
        server.stored.lock().unwrap().insert("/loop/a.jpg".into(), before.clone());
        let (mut h, _) = opened(&format!("pages-as-server-{here}"), &before);
        without_2(&mut h);
        let page = h.app.pdf_pages.page.as_mut().unwrap();
        let doc = OnDisk::copy(&before).unwrap().opened().unwrap().1;
        (page.path, page.seen, page.doc) = ("loop/a.jpg".into(), doc.file.seen(), Arc::new(doc));
        h.app.pdf_pages.save.place = Some(Place { path: "loop/a.jpg".into(), base: "ftp://made-up/".into(), store });
        save_as(&mut h);
        let dir = folder(&format!("pages-as-server-here-{here}"), &[]);
        if here {
            let (rt, ctx) = (h.app.rt.handle().clone(), h.ctx.clone());
            let Step::Naming(n) = &mut h.app.pdf_pages.save.step else { unreachable!() };
            n.picker = Some(crate::folder_pick::Picker::open(&dir.to_string_lossy(), &rt, &ctx));
            h.until(|a| matches!(step(a), Step::Naming(n) if n.picker.as_ref().is_some_and(crate::folder_pick::Picker::dirs_listed)), "the folder read");
            h.frame(Vec::new());
            h.blur();
            h.key(Key::Enter);
            // The keyboard goes back to the name.
            naming(&mut h);
        }
        type_name(&mut h, "made up");
        h.key(Key::Enter);
        h.until(|a| !a.pdf_pages_shown() || a.error.is_some(), "the page closed");
        ended(&mut h);
        let there = server.stored.lock().unwrap().clone();
        let new = if here { std::fs::read(dir.join("made up.pdf")).ok() } else { there.get("/loop/made up.pdf").cloned() };
        assert_eq!(new.as_deref().and_then(fake::plan_in).as_deref(), Some("0 2"), "{here}: {:?} {:?}", h.app.error, there.keys());
        assert_eq!((there.len(), &there["/loop/a.jpg"]), (if here { 1 } else { 2 }, &before), "{here}");
    }
}

/// The ✕ over the window of the name asks about the changes, not yet in any file; Cancel there goes
/// back to the page, the changes still on it and no new file.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_over_save_as() {
    if own("the_x_over_save_as") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-x-as", &before);
    h.app.settings.close_to_grid = false;
    without_2(&mut h);
    // Asked by the ✕ first: Save as… of the question on the changes.
    assert!(!h.close());
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.key(Key::ArrowRight);
    h.key(Key::Enter);
    naming(&mut h);
    assert!(h.app.pdf_pages_quit_waits() && h.app.asking());
    assert!(!h.close(), "closed over the name");
    assert!(matches!(step(&h.app), Step::Leaving(After::Quit)));
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.pdf_pages_shown() && !h.app.pdf_pages_quit_waits() && h.app.pdf_pages.page.as_ref().unwrap().order.changed());
    assert_eq!((names(file.parent().unwrap()), std::fs::read(&file).unwrap() == before), (vec!["a.png".to_string(), "doc.pdf".into()], true));
}

/// The owner's ban on changing it: with the box of the Options on nothing is written, with it off
/// everything is as for any PDF.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_ban_of_the_owner() {
    if own("the_ban_of_the_owner") {
        return;
    }
    let (mut h, file) = opened("pages-ban", &fake::with_mark(fake::file(3, None), "+nochange"));
    without_2(&mut h);
    choose(&mut h, &[0]);
    let offs = |h: &Harness| [Ask::Save, Ask::SaveAs, Ask::Extract].map(|a| h.app.pdf_pages_save_off(&a).is_some());
    assert!(h.app.settings.pdf_change_rule);
    assert_eq!(offs(&h), [true; 3]);
    assert!(h.app.pdf_pages_barred());
    h.app.settings.pdf_change_rule = false;
    assert_eq!(offs(&h), [false; 3]);
    assert!(!h.app.pdf_pages_barred());
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    ended(&mut h);
    assert_eq!(plan(&file).as_deref(), Some("0 2"));
}

/// Extract puts the pages chosen, as they are turned and ordered here, into a new file named after
/// their numbers in the original, never over another; the page stays, with its changes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn extract_makes_a_new_file() {
    if own("extract_makes_a_new_file") {
        return;
    }
    let before = fake::file(5, None);
    let (mut h, file) = opened("pages-extract", &before);
    let dir = file.parent().unwrap();
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Extract), Some(h.app.i18n.t("pages-none-chosen")));
    // Page 5 first, turned: with page 2, its place is before it.
    change(&mut h, |o| {
        o.move_to(&[4], 0);
        o.turn(&[0], 3);
    });
    choose(&mut h, &[0, 2]);
    for name in ["doc (pages 2, 5).pdf", "doc (pages 2, 5) (2).pdf"] {
        h.app.pdf_pages_ask(Ask::Extract);
        h.until(|a| a.pdf_pages_busy(), "started");
        ended(&mut h);
        assert_eq!(plan(&dir.join(name)).as_deref(), Some("4r3 1"), "{name}");
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(drawn(&h).contains(&format!("Pages saved in {name}")), "not said on the page");
        assert!(h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()));
    }
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// The fields of the pages left out that the engine cannot take out of the new file: said by Save
/// and asked by Extract before anything is written, and not when all the pages stay; nothing is said
/// of a form whose fields went.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn fields_that_stay_are_said() {
    if own("fields_that_stay_are_said") {
        return;
    }
    let (mut h, file) = opened("pages-form", &fake::with_mark(fake::file(3, None), "+stuck"));
    const LINE: &str = "stays inside the new file";
    change(&mut h, |o| o.turn(&[0], 1));
    ask(&mut h, Ask::Save);
    assert!(!drawn(&h).contains(LINE), "all the pages stay");
    h.key(Key::Escape);
    choose(&mut h, &[1]);
    ask(&mut h, Ask::Extract);
    assert!(drawn(&h).contains(LINE) && drawn(&h).contains("doc (page 2).pdf"), "{}", drawn(&h));
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert_eq!(names(file.parent().unwrap()), ["a.png", "doc.pdf"], "written without the Yes");
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    assert!(drawn(&h).contains(LINE), "{}", drawn(&h));
}

/// The words for the pictures of the pages left out that may still be in the new file: said as the
/// fields are, after them when both stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn words_that_may_stay_are_said() {
    if own("words_that_may_stay_are_said") {
        return;
    }
    const LINE: &str = "may stay inside the new file";
    for (name, marks) in [("pages-words", "+words"), ("pages-words-form", "+words +stuck")] {
        let (mut h, file) = opened(name, &fake::with_mark(fake::file(3, None), marks));
        choose(&mut h, &[1]);
        ask(&mut h, Ask::Extract);
        assert!(drawn(&h).contains(LINE), "{marks}: {}", drawn(&h));
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert_eq!(names(file.parent().unwrap()), ["a.png", "doc.pdf"], "written without the Yes");
        without_2(&mut h);
        ask(&mut h, Ask::Save);
        let said = drawn(&h);
        let (fields, words) = (said.find(" stays inside the new file"), said.find(LINE));
        assert!(words.is_some() && fields.is_some() == marks.contains("+stuck") && fields < words, "{marks}: {said}");
    }
}

/// While the engine works it is said, and Esc gives it up; so does the ✕, which then asks about the
/// changes. The file is never touched, and the page keeps its changes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_wait_can_be_given_up() {
    if own("the_wait_can_be_given_up") {
        return;
    }
    let slow = fake::SLOW.lock().unwrap();
    let before = fake::with_mark(fake::file(4, None), "+slow");
    let (mut h, file) = opened("pages-slow", &before);
    without_2(&mut h);
    let wait = |h: &mut Harness| {
        h.app.pdf_pages_ask(Ask::Save);
        until_drawn(h, "Making the new PDF");
    };
    wait(&mut h);
    assert!(h.app.asking() && h.app.pdf_pages_busy());
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(matches!(step(&h.app), Step::Idle) && h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()));
    wait(&mut h);
    assert!(!h.close(), "closed over the changes");
    assert!(matches!(step(&h.app), Step::Leaving(After::Close)));
    // What the engine made of the ones given up comes to nobody.
    drop(slow);
    h.until(|_| MADE.load(std::sync::atomic::Ordering::SeqCst) == 2, "the engine done with both");
    assert_eq!(*fake::SLOW.lock().unwrap(), 2, "both asked to the engine");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(matches!(step(&h.app), Step::Leaving(After::Close)));
    assert_eq!((std::fs::read(&file).unwrap(), names(file.parent().unwrap()).len()), (before, 2));
}

/// The seconds of the engine are seen whatever asked for them: Save, Save as, Extract, and the Save
/// of the question on leaving the page or on closing EyeCanSee.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_wait_is_seen_however_it_was_asked() {
    if own("the_wait_is_seen_however_it_was_asked") {
        return;
    }
    let slow = fake::SLOW.lock().unwrap();
    let before = fake::with_mark(fake::file(4, None), "+slow");
    let (mut h, file) = opened("pages-wait-seen", &before);
    without_2(&mut h);
    choose(&mut h, &[1]);
    for how in ["Save", "Save as", "Extract", "leave", "close"] {
        match how {
            "Save" => h.app.pdf_pages_ask(Ask::Save),
            "Save as" => {
                save_as(&mut h);
                h.key(Key::Enter);
            }
            "Extract" => h.app.pdf_pages_ask(Ask::Extract),
            _ => {
                h.app.settings.close_to_grid = how == "leave";
                assert!(!h.close());
                (0..3).for_each(|_| h.frame(Vec::new()));
                h.key(Key::Enter);
            }
        }
        h.until(|a| matches!(step(a), Step::Making(_)), how);
        until_drawn(&mut h, "Making the new PDF…");
        let said = drawn(&h);
        assert!(said.contains("A large PDF can take up to two minutes, and other PDFs wait in the meantime.") && said.contains("has not been touched."), "{how}: {said}");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(matches!(step(&h.app), Step::Idle), "{how}: not given up");
    }
    drop(slow);
    assert_eq!((std::fs::read(&file).unwrap(), names(file.parent().unwrap()).len()), (before, 2));
}

/// Leaving with changes not saved asks: Esc on the question stays, Don't save drops them, Save goes
/// through its question and closes the page. The window's ✕ asks too, and with "goes back to the
/// grid" off EyeCanSee closes after the answer, once the file is written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn leaving_with_changes_asks() {
    if own("leaving_with_changes_asks") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-leave", &before);
    // Nothing changed: the ✕ closes the page only.
    assert!(!h.close() && !h.app.pdf_pages_shown());
    let press = |h: &mut Harness, right: usize| {
        (0..3).for_each(|_| h.frame(Vec::new()));
        (0..right).for_each(|_| h.key(Key::ArrowRight));
        h.key(Key::Enter);
    };
    for by_x in [false, true] {
        open(&mut h);
        without_2(&mut h);
        let leave = |h: &mut Harness| if by_x { assert!(!h.close()) } else { h.app.pdf_pages_ask(Ask::Leave(After::Close)) };
        leave(&mut h);
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(drawn(&h).contains("Changes not saved") && h.app.asking(), "{by_x}: {}", drawn(&h));
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()), "{by_x}: Esc on the question");
        leave(&mut h);
        press(&mut h, 2);
        h.frame(Vec::new());
        assert!(!h.app.pdf_pages_shown(), "{by_x}: Don't save");
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
    // EyeCanSee closes from here: Don't save, then nothing more is asked.
    h.app.settings.close_to_grid = false;
    open(&mut h);
    without_2(&mut h);
    assert!(!h.close());
    press(&mut h, 2);
    assert!(h.commands.contains(&CLOSE), "EyeCanSee stays open");
    assert!(h.close(), "asked again");
    // Held back by something else: it asks again.
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(!h.close());
    press(&mut h, 0);
    h.until(|a| matches!(step(a), Step::Asking(..)), "the question of Save");
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key(Key::Enter);
    assert!(closes(&mut h), "EyeCanSee stays open after the save");
    assert_eq!(plan(&file).as_deref(), Some("0 2-3"));
}

/// Frames until EyeCanSee closes itself; `false`: it did not, within the tests' limit.
fn closes(h: &mut Harness) -> bool {
    let wait = crate::test_wait::Wait::within(60);
    while !wait.over() {
        h.frame(Vec::new());
        if h.commands.contains(&CLOSE) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false
}

const CLOSE: eframe::egui::ViewportCommand = eframe::egui::ViewportCommand::Close;

/// The ✕ while Save writes over the file asks, as during every save; "Close EyeCanSee": held until
/// the file is whole there, then EyeCanSee closes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_waits_for_the_file_being_written() {
    if own("the_x_waits_for_the_file_being_written") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-x-writing", &before);
    let write = crate::replace::seen::meanwhile::held(&h.app.pdf_pages.page.as_ref().unwrap().path);
    h.app.settings.close_to_grid = false;
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    assert!(matches!(step(&h.app), Step::Writing(..)));
    h.until(|_| write.begun(), "the file being written");
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "closed while the file was written, or not asked");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(drawn(&h).contains("closes once the file is saved"), "{}", drawn(&h));
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(!h.app.ending.quit_jobs.asking && !h.commands.contains(&CLOSE) && std::fs::read(&file).unwrap() == before, "closing before the file was written");
    write.go();
    assert!(closes(&mut h), "EyeCanSee stays open after the save");
    assert_eq!((plan(&file).as_deref(), trashed()), (Some("0 2-3"), vec![before]));
    assert!(h.close(), "the close held back");
}

/// The same with "goes back to the grid" on: nothing is asked, the page closes once the file is
/// written, and EyeCanSee stays open.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_back_to_the_grid_after_the_file_being_written() {
    if own("the_x_back_to_the_grid_after_the_file_being_written") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-x-to-grid", &before);
    let write = crate::replace::seen::meanwhile::held(&h.app.pdf_pages.page.as_ref().unwrap().path);
    assert!(h.app.settings.close_to_grid);
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    h.until(|_| write.begun(), "the file being written");
    assert!(!h.close() && !h.app.ending.quit_jobs.asking, "closed while the file was written, or asked");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.pdf_pages_shown() && !h.commands.contains(&CLOSE), "the page not there to the end");
    write.go();
    h.until(|a| !a.pdf_pages_shown(), "the page closed");
    assert!(h.app.saving.is_empty() && !h.commands.contains(&CLOSE) && h.app.ending.quitting.is_none() && h.app.error.is_none(), "{:?}", h.app.error);
    assert_eq!((plan(&file).as_deref(), trashed()), (Some("0 2-3"), vec![before]));
}

/// The ✕ again there, the file still not written: the page waits for an end that may never come, so
/// it asks about closing EyeCanSee, and the ✕ after "Close EyeCanSee" offers to close anyway.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_second_x_over_the_file_being_written_asks() {
    if own("the_second_x_over_the_file_being_written_asks") {
        return;
    }
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-x-twice", &before);
    let write = crate::replace::seen::meanwhile::held(&h.app.pdf_pages.page.as_ref().unwrap().path);
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    h.until(|_| write.begun(), "the file being written");
    assert!(!h.close() && !h.app.ending.quit_jobs.asking, "the first ✕ asked, or closed");
    for keep in [true, false] {
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the second ✕ did not ask");
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(drawn(&h).contains("closes once the file is saved"), "{}", drawn(&h));
        if !keep {
            h.key(Key::ArrowLeft);
        }
        h.key(if keep { Key::Escape } else { Key::Enter });
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(!h.app.ending.quit_jobs.asking && h.app.pdf_pages_shown() && !h.commands.contains(&CLOSE), "keep {keep}");
    }
    assert!(!h.close() && h.app.ending.quit_jobs.stuck, "the ✕ after Close EyeCanSee did not offer to close anyway");
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.key(Key::Escape);
    write.go();
    assert!(closes(&mut h), "EyeCanSee stays open after the save");
    assert_eq!((plan(&file).as_deref(), trashed()), (Some("0 2-3"), vec![before]));
}

/// The end of a new file kept from the app, as a slow place keeps it: for the app the file is still
/// being written, until the test hands an end over.
struct Held {
    /// Its place and the path asked for.
    asked: (String, String),
    /// Its true end: the file is written.
    end: Result<String, Error>,
    /// Whatever else was sent meanwhile is not lost.
    _rest: std::sync::mpsc::Receiver<Msg>,
}

/// `what` asked (Extract, Save as), as far as its file being written.
fn held(h: &mut Harness, what: Ask) -> Held {
    let (tx, rest) = std::sync::mpsc::channel();
    let app = std::mem::replace(&mut h.app.tx, tx);
    if matches!(what, Ask::SaveAs) {
        save_as(h);
        h.key(Key::Enter);
    } else {
        h.app.pdf_pages_ask(what);
    }
    h.until(|a| matches!(step(a), Step::Writing(..)), "the new file being written");
    h.app.tx = app;
    loop {
        match rest.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)).expect("the end of the new file") {
            Msg::Saved(base, asked, end) => return Held { asked: (base, asked), end, _rest: rest },
            other => h.app.tx.send(other).unwrap(),
        }
    }
}

/// How a new file ends after the ✕.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// "Keep saving": written.
    Written,
    /// "Close EyeCanSee": stopped.
    Stopped,
    /// "Close EyeCanSee", and no end (a server that no longer answers).
    Never,
    /// "Close EyeCanSee", and an error of its own (a phone unplugged).
    Failed,
}

/// The ✕ while Extract or Save as writes its new file is not the page's: it is asked about as for
/// every Save as… being written (`quit_jobs`), also when the ✕ goes back to the grid, and a second
/// ✕ changes nothing. "Keep saving": the file is written, and the next ✕ is the page's again (back
/// to the grid, EyeCanSee closed, or the question on its changes). "Close EyeCanSee": the file is
/// stopped and EyeCanSee closes, after the question on the changes of the page when it has some;
/// so it does when the file never ends, past the limit (the page held that close for good), and it
/// stays open when the file fails by itself, its error to be read (it closed).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_while_a_new_file_is_written() {
    if own("the_x_while_a_new_file_is_written") {
        return;
    }
    let before = fake::file(4, None);
    // Save as is off without changes.
    let pages = [("extract", false), ("extract-changed", true), ("save-as", true)];
    let ends = [End::Written, End::Stopped, End::Never, End::Failed];
    for ((name, changed), to_grid, end) in pages.into_iter().flat_map(|p| [false, true].map(|g| (p, g))).flat_map(|(p, g)| ends.map(|e| (p, g, e))) {
        let case = Case { tag: format!("{name}, ✕ to the grid {to_grid}, {end:?}"), changed, to_grid, save_as: name == "save-as", end };
        let tag = &case.tag;
        let (mut h, file) = opened(&format!("pages-x-new-{name}-{to_grid}-{end:?}"), &before);
        h.app.settings.close_to_grid = to_grid;
        if changed {
            without_2(&mut h);
        }
        choose(&mut h, &[0]);
        let new = held(&mut h, if case.save_as { Ask::SaveAs } else { Ask::Extract });
        h.clock = Some(1000.0);
        for x in ["the ✕", "a second ✕"] {
            assert!(!h.close(), "{tag}: {x} closed EyeCanSee while the file was written");
            assert!(h.app.ending.quit_jobs.asking && as_it_was(&h), "{tag}: {x} not asked about, or taken by the page");
            h.frame(Vec::new());
            assert!(drawn(&h).contains("Keep saving"), "{tag}: {x}: {}", drawn(&h));
        }
        if end == End::Written {
            h.key(Key::Escape);
            assert!(!h.app.ending.quit_jobs.asking && as_it_was(&h), "{tag}: Keep saving");
            // The same path of another place is another file.
            h.app.tx.send(Msg::Saved("sftp://elsewhere.invalid/".into(), new.asked.1.clone(), Ok(new.asked.1.clone()))).unwrap();
            h.frame(Vec::new());
            assert!(as_it_was(&h) && h.app.ending.quit_jobs.saves.len() == 1, "{tag}: ended by the file of another place");
            h.app.tx.send(Msg::Saved(new.asked.0, new.asked.1, new.end)).unwrap();
            (0..3).for_each(|_| h.frame(Vec::new()));
            assert_eq!(names(file.parent().unwrap()).len(), 3, "{tag}");
            the_x_after_the_file(&mut h, &case);
        } else {
            close_eyecansee(&mut h, &case, new.asked);
        }
        assert_eq!(std::fs::read(&file).unwrap(), before, "{tag}");
    }
}

/// One turn of `the_x_while_a_new_file_is_written`.
struct Case {
    tag: String,
    /// Changes not saved on the page.
    changed: bool,
    /// "The window's ✕ goes back to the grid".
    to_grid: bool,
    save_as: bool,
    end: End,
}

/// The page open, its new file being written, nothing kept for after.
fn as_it_was(h: &Harness) -> bool {
    h.app.pdf_pages.page.is_some() && matches!(step(&h.app), Step::Writing(job, _) if job.then.is_none())
}

/// The new file written after "Keep saving": EyeCanSee open, and the next ✕, nothing under way, is
/// the page's again, or the grid's after Save as.
fn the_x_after_the_file(h: &mut Harness, case: &Case) {
    let Case { tag, changed, to_grid, save_as, .. } = case;
    assert!(!h.commands.contains(&CLOSE) && h.app.ending.quitting.is_none() && h.app.error.is_none(), "{tag}: {:?}", h.app.error);
    assert_eq!(h.app.pdf_pages_shown(), !save_as, "{tag}");
    let through = h.close();
    let asks = matches!(step(&h.app), Step::Leaving(After::Close | After::Quit));
    let want = if *save_as || !(*changed || *to_grid) { (true, false, !save_as) } else { (false, *changed, *changed) };
    assert_eq!((through, asks, h.app.pdf_pages_shown()), want, "{tag}: the ✕ after the file");
}

/// "Close EyeCanSee" to the question, then the end of the file `asked` for, as `case.end` has it.
fn close_eyecansee(h: &mut Harness, case: &Case, (base, asked): (String, String)) {
    let Case { tag, changed, to_grid, end, .. } = case;
    // The button not highlighted.
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(!h.commands.contains(&CLOSE) && h.app.ending.quit_jobs.saves[0].stop.raised() && as_it_was(h), "{tag}: closed before the file stopped, or not stopped");
    assert!(!h.close() && !h.app.ending.quit_jobs.asking, "{tag}: a ✕ while the file stops: closed, or asked again");
    let stopped = || Err((crate::save_stop::STOPPED, String::new()));
    match end {
        End::Stopped => h.app.tx.send(Msg::Saved(base.clone(), asked.clone(), stopped())).unwrap(),
        // Made up: an error of the write's own.
        End::Failed => h.app.tx.send(Msg::Saved(base.clone(), asked.clone(), Err((crate::fault::NAME_NOT_HERE, "made up".into())))).unwrap(),
        // Past `quit_jobs::CLOSE_AT_MOST`.
        _ => h.clock = Some(1041.0),
    }
    if *end == End::Failed {
        for _ in 0..3 {
            h.frame(Vec::new());
            assert!(!h.commands.contains(&CLOSE), "{tag}: closed after a file that failed");
        }
        assert!(h.app.error.is_some() && h.app.pdf_pages_shown() && h.app.ending.quitting.is_none(), "{tag}: {:?}", h.app.error);
        return;
    }
    let closing = (0..2).any(|_| {
        h.frame(Vec::new());
        h.commands.contains(&CLOSE)
    });
    assert!(closing && h.app.error.is_none(), "{tag}: not closing: {:?}", h.app.error);
    // The close egui gives back: held only by the question on the changes of the page.
    let through = h.close();
    assert_eq!((through, matches!(step(&h.app), Step::Leaving(After::Quit))), (!changed, *changed), "{tag}: the close of Close EyeCanSee");
    if !changed {
        return;
    }
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(drawn(h).contains("Changes not saved"), "{tag}: {}", drawn(h));
    if *end == End::Never && *to_grid {
        // Cancel: EyeCanSee stays. The file let go stops later: not the end of a Save as… of a
        // picture open by then, whose page it closed.
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.ending.quitting.is_none() && h.app.pdf_pages_shown(), "{tag}: Cancel");
        h.app.close_pdf_pages();
        h.app.open_convert(h.app.files().iter().find(|f| f.path.ends_with("a.png")).map(|f| f.path.clone()));
        h.frame(Vec::new());
        // The same path of another place is another file.
        h.app.tx.send(Msg::Saved("sftp://elsewhere.invalid/".into(), asked.clone(), Ok(asked.clone()))).unwrap();
        h.frame(Vec::new());
        assert!(h.app.convert.is_some() && h.app.ending.quit_jobs.saves.len() == 1, "{tag}: the file let go ended by the file of another place");
        h.app.tx.send(Msg::Saved(base, asked, stopped())).unwrap();
        (0..2).for_each(|_| h.frame(Vec::new()));
        assert!(h.app.convert.is_some() && h.app.ending.quit_jobs.saves.is_empty(), "{tag}: the end of the file let go");
        return;
    }
    // Don't save.
    (0..2).for_each(|_| h.key(Key::ArrowRight));
    h.key(Key::Enter);
    assert!(h.commands.contains(&CLOSE), "{tag}: Don't save: EyeCanSee stays open");
    assert!(h.close(), "{tag}: asked again");
}

/// The page of a file of a server (`ftp::tests::fake`): refused by the server, the original there is
/// as it was, the new PDF is kept on the computer, and the page stays with its changes; taken, the
/// new one is there, nothing is kept, and Undo says why it cannot.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_of_a_server() {
    if own("a_file_of_a_server") {
        return;
    }
    let before = fake::file(4, None);
    for (dir, taken) in [("in-refused", false), ("loop", true)] {
        let (target, server) = crate::ftp::tests::fake::start();
        let store = Store::Ftp(crate::ftp::Server::shared(target));
        // A name its listing has; its bytes are those of the made-up PDF.
        let path = format!("{dir}/a.jpg");
        let on_server = format!("/{path}");
        server.stored.lock().unwrap().insert(on_server.clone(), before.clone());
        let (mut h, _) = opened(&format!("pages-server-{dir}"), &before);
        without_2(&mut h);
        // The page as it is when opened there: on a copy of the file.
        let page = h.app.pdf_pages.page.as_mut().unwrap();
        let doc = OnDisk::copy(&before).unwrap().opened().unwrap().1;
        (page.path, page.seen, page.doc) = (path.clone(), doc.file.seen(), Arc::new(doc));
        h.app.settings.remote_delete = crate::settings::RemoteDelete::Permanent;
        h.app.pdf_pages.save.place = Some(Place { path: path.clone(), base: "ftp://made-up/".into(), store });
        ask(&mut h, Ask::Save);
        assert!(drawn(&h).contains("server") || drawn(&h).contains("for good"), "{}", drawn(&h));
        h.app.key_answer = Some(true);
        h.frame(Vec::new());
        ended(&mut h);
        let why = format!("{dir}: {:?} {:?}", h.app.error, h.app.kept.iter().map(|k| &k.error).collect::<Vec<_>>());
        let there = server.stored.lock().unwrap().clone();
        assert_eq!(there.keys().collect::<Vec<_>>(), [&on_server], "left on the server");
        assert_eq!(there[&on_server] == before, !taken, "{why}");
        assert_eq!((h.app.kept.len(), h.app.pdf_pages_shown()), if taken { (0, false) } else { (1, true) }, "{dir}");
        if taken {
            assert_eq!(fake::plan_in(&there[&on_server]).as_deref(), Some("0 2-3"));
            assert!(matches!(h.app.files_undo.last, Last::Saved(_)));
            assert!(h.app.undo_files_off().is_some_and(|why| why.contains("a phone or a server")));
        } else {
            assert_eq!(fake::plan_in(&std::fs::read(&h.app.kept[0].file).unwrap()).as_deref(), Some("0 2-3"));
            assert!(h.app.pdf_pages.page.as_ref().unwrap().order.changed());
        }
    }
}

/// From the viewer, on the last page: after Save it reads the new file, which has fewer.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_viewer_reads_the_file_saved() {
    if own("the_viewer_reads_the_file_saved") {
        return;
    }
    let (mut h, _) = opened("pages-viewer", &fake::file(4, None));
    h.app.close_pdf_pages();
    let at = h.app.files().iter().position(|f| f.path.ends_with("doc.pdf")).unwrap();
    let path = h.app.files()[at].path.clone();
    h.app.activate(at);
    h.until(|a| a.pdf.docs.get(&path).is_some_and(|o| o.doc.pages == 4), "the PDF shown");
    h.app.pdf.docs.get_mut(&path).unwrap().shown = 3;
    open(&mut h);
    change(&mut h, |o| assert!(o.remove(&[0, 3])));
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    ended(&mut h);
    h.until(|a| a.pdf.docs.get(&path).is_some_and(|o| o.doc.pages == 2), "the new file in the viewer");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.viewing.is_some() && !h.app.pdf_pages_shown() && h.app.error.is_none());
    assert!(h.app.pdf.docs[&path].shown < 2);
}

/// Old engines, a plan longer than the engine takes, the trash: off, each with its reason, before
/// anything is asked. A file too large: `a_pdf_too_large_for_the_memory_says_so_of_a_pdf`.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn what_cannot_be_saved_says_why() {
    if own("what_cannot_be_saved_says_why") {
        return;
    }
    for (mark, why) in [("+old", "pdfpages-old-engine"), ("+hayro", "pdfpages-backup-engine")] {
        let (h, _) = opened(&format!("pages-off{mark}"), &fake::with_mark(fake::file(3, None), mark));
        assert_eq!(h.app.pdf_pages_save_off(&Ask::SaveAs), Some(h.app.i18n.t(why)), "{mark}");
    }
    let (mut h, _) = opened("pages-off-many", &fake::file(26_000, None));
    without_2(&mut h);
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Save), None);
    // One page in two: every one is named.
    change(&mut h, |o| assert!(o.remove(&(1..25_999).step_by(2).collect::<Vec<_>>())));
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Save), Some(h.app.i18n.t("pdfpages-too-many")));
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Leave(After::Close)), None);
    // The same page, were its PDF in the trash.
    h.app.pdf_pages.page.as_mut().unwrap().path = format!("made-up/{}/doc.pdf", crate::trash::TRASH_DIR);
    for ask in [Ask::Save, Ask::SaveAs, Ask::Extract] {
        assert_eq!(h.app.pdf_pages_save_off(&ask), Some(h.app.i18n.t("off-trash-change")), "{ask:?}");
    }
}

/// Whether it is the same file goes by its size and time on this computer, by its bytes for the
/// copy of one of a phone or a server; never one for the other.
#[test]
fn still_the_same_file() {
    let bytes = fake::file(2, None);
    let copy = OnDisk::copy(&bytes).unwrap();
    let seen = copy.seen();
    assert!(still(&copy, &seen, Some(&bytes)));
    assert!(!still(&copy, &seen, Some(b"%PDF- another")) && !still(&copy, &seen, None));
    let path = std::env::temp_dir().join(format!("eyecansee-pages-still-{}.pdf", std::process::id()));
    std::fs::write(&path, &bytes).unwrap();
    let here = OnDisk::local(path.clone());
    let seen = here.seen();
    let same = [still(&here, &seen, None), still(&here, &seen, Some(&bytes))];
    std::fs::write(&path, b"%PDF- another").unwrap();
    let after = still(&here, &seen, None);
    std::fs::remove_file(&path).unwrap();
    assert_eq!((same, after, still(&here, &seen, None)), ([true, false], false, false));
}

/// A PDF too large for the memory says so in words of its own, not in those of the TIFF window
/// ("extracted or removed"): it is the save that cannot be done, whatever was changed.
#[test]
fn a_pdf_too_large_for_the_memory_says_so_of_a_pdf() {
    const GIB: u64 = 1 << 30;
    assert_eq!(memory_off(GIB, 6 * GIB), None);
    let id = memory_off(GIB, 6 * GIB - 2).unwrap();
    for lang in ["en", "it"] {
        let i18n = I18n::new(lang);
        let said = i18n.t(id);
        assert!(said.contains("PDF") && said != i18n.t("pages-too-large"), "{lang}: {said}");
    }
}

/// The PDF is being saved already, by "Try again" of a version kept: its pages do not open, and Save,
/// pressed, chosen on leaving, or answered yes to just then, writes nothing and says why. The changes
/// stay, to save once the other save ended.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_save_of_a_file_at_a_time() {
    if own("one_save_of_a_file_at_a_time") {
        return;
    }
    let before = fake::file(3, None);
    let (mut h, file) = opened("pages-held", &before);
    let (base, path) = (h.app.base.clone(), h.app.pdf_pages.page.as_ref().unwrap().path.clone());
    let text = h.app.i18n.t_args("batch-busy", &[("n", "1"), ("name", "doc\\.pdf")]);
    let told = |h: &mut Harness, what: &str| {
        assert_eq!(h.app.notice.take().map(|n| n.text).as_ref(), Some(&text), "{what}: not told");
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(matches!(step(&h.app), Step::Idle) && h.app.saving.len() == 1 && std::fs::read(&file).unwrap() == before, "{what}: saved twice at once");
    };
    h.app.saving.begin(&base, path.clone());
    let changed = |h: &Harness| h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed());
    without_2(&mut h);
    h.app.pdf_pages_ask(Ask::Save);
    h.frame(Vec::new());
    told(&mut h, "Save");
    let ctx = h.ctx.clone();
    h.app.pdf_pages_start(&ctx, What::Save, Some(After::Close));
    told(&mut h, "Save on leaving");
    assert!(changed(&h), "the changes gone");
    h.app.saving.end(&base, &path);
    ask(&mut h, Ask::Save);
    h.app.saving.begin(&base, path.clone());
    h.key(Key::Enter);
    told(&mut h, "the yes");
    assert!(changed(&h), "the changes gone");
    // Save as writes another file: not held.
    save_as(&mut h);
    h.key(Key::Escape);
    h.frame(Vec::new());
    h.app.close_pdf_pages();
    h.app.open_pdf_pages(&ctx, Some(path.clone()));
    assert!(h.app.pdf_pages.opening.is_none(), "opened under its save");
    told(&mut h, "Edit pages");
    h.app.saving.end(&base, &path);
    open(&mut h);
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    ended(&mut h);
    assert_eq!(plan(&file).as_deref(), Some("0 2"));
}

/// A PDF of the same path saved in another place ("Try again" of one kept): the pages open here stay,
/// with their changes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_of_another_place_leaves_the_pages() {
    if own("a_save_of_another_place_leaves_the_pages") {
        return;
    }
    let (mut h, _) = opened("pages-elsewhere", &fake::file(3, None));
    without_2(&mut h);
    let (base, path) = (h.app.base.clone(), h.app.pdf_pages.page.as_ref().unwrap().path.clone());
    for (at, open) in [("sftp://elsewhere.invalid/".to_string(), true), (base, false)] {
        h.app.tx.send(Msg::Replaced(at, path.clone(), Ok(()))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.pdf_pages.page.is_some(), open);
    }
}

/// "Close anyway" while Save writes over the file: the original is there when opened again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_the_original_is_there() {
    use crate::audit_family_1::{own_folder_phases, phase};
    use crate::save_dialogs::closing_tests::{left_half_written, opened_again};
    if own_folder_phases("pdf_pages::save::tests::closed_anyway_the_original_is_there", &[(fake::VAR, OsStr::new("1"))], &["close", "open"]) {
        return;
    }
    let before = fake::file(4, None);
    if phase() == "open" {
        assert!(opened_again(&guard().join("pages-anyway").join("doc.pdf")) == before, "not the file of before");
        return;
    }
    let (mut h, file) = opened("pages-anyway", &before);
    h.app.settings.close_to_grid = false;
    let write = crate::replace::seen::meanwhile::held(&h.app.pdf_pages.page.as_ref().unwrap().path);
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    h.until(|_| write.begun(), "the file being written");
    left_half_written(h, write, &file);
}
