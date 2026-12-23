//! Save, Save as and Extract of the pages of a PDF in the app, without a screen. The PDFs are made
//! up (`pdf::fake`), their names too; the trash is that of the folder of each run.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use eframe::egui::{Key, Modifiers};

use super::*;
use crate::audit_family_1::{Harness, folder, guard, own_folder_with};
use crate::i18n::I18n;
use crate::pdf::fake;
use crate::pdf_pages::{order::Order, pretend_on};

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

fn ended(h: &mut Harness) {
    h.until(|a| matches!(step(a), Step::Idle) && a.saving.is_empty() && a.ending.quit_jobs.saves.is_empty(), "the save ended");
}

/// Everything drawn, as one text.
fn drawn(h: &Harness) -> String {
    h.painted.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join("\n")
}

/// The bytes of the files in the trash of the run.
fn trashed() -> Vec<Vec<u8>> {
    let dir = PathBuf::from(std::env::var("XDG_DATA_HOME").unwrap()).join("Trash/files");
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| std::fs::read(e.path()).unwrap()).collect()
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
    let _on = pretend_on();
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
    assert_eq!(h.app.status.status_note.as_deref(), Some("doc.pdf saved. In the grid, Ctrl + Z undoes it."));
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
}

/// A save whose file was changed after it is not undone: it is said, and both files stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_changed_after_the_save_is_not_undone() {
    if own("a_file_changed_after_the_save_is_not_undone") {
        return;
    }
    let _on = pretend_on();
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
    let _on = pretend_on();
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

/// The engine stops, makes no PDF, or the folder takes no new file: the original as it was, the
/// error said, and the page still there with its changes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_that_fails_keeps_the_page() {
    if own("a_save_that_fails_keeps_the_page") {
        return;
    }
    let _on = pretend_on();
    for mark in ["+dies", "+garbage"] {
        let before = fake::with_mark(fake::file(4, None), mark);
        let (mut h, file) = opened(&format!("pages-fail-{}", &mark[1..]), &before);
        without_2(&mut h);
        for what in [Ask::Save, Ask::SaveAs] {
            h.app.pdf_pages_ask(what);
            h.until(|a| a.error.is_some(), "said");
            ended(&mut h);
            let said = h.app.error.take().unwrap();
            assert!(said.starts_with("Cannot save.") && !said.contains("pdf-e"), "{mark}: {said}");
            assert!(h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()), "{mark}: the changes lost");
            assert_eq!((std::fs::read(&file).unwrap(), names(file.parent().unwrap()).len()), (before.clone(), 2), "{mark}");
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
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
    let _on = pretend_on();
    let before = fake::with_mark(fake::file(3, None), "+signed");
    let (mut h, file) = opened("pages-signed", &before);
    let dir = file.parent().unwrap();
    std::fs::write(dir.join("doc (edited).pdf"), b"of the user").unwrap();
    without_2(&mut h);
    let off = h.app.pdf_pages_save_off(&Ask::Save).unwrap();
    assert!(off.contains("digital signature"), "{off}");
    h.app.pdf_pages_ask(Ask::Save);
    assert!(matches!(step(&h.app), Step::Idle));
    h.app.pdf_pages_ask(Ask::SaveAs);
    h.until(|a| !a.pdf_pages_shown(), "the page closed");
    ended(&mut h);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read(dir.join("doc (edited).pdf")).unwrap(), b"of the user");
    assert_eq!(plan(&dir.join("doc (edited) (2).pdf")).as_deref(), Some("0 2"));
    h.until(|a| a.files().get(a.selected).is_some_and(|f| f.path.ends_with("doc (edited) (2).pdf")), "the new file selected");
}

/// The owner's ban on changing it: with the box of the Options on nothing is written, with it off
/// everything is as for any PDF.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_ban_of_the_owner() {
    if own("the_ban_of_the_owner") {
        return;
    }
    let _on = pretend_on();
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
    let _on = pretend_on();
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

/// What is written in the form of the pages left out stays in the new file: said by Save when pages
/// are taken out, asked by Extract, and not when all of them stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_form_is_said_when_pages_are_left_out() {
    if own("a_form_is_said_when_pages_are_left_out") {
        return;
    }
    let _on = pretend_on();
    let (mut h, file) = opened("pages-form", &fake::with_mark(fake::file(3, None), "+/AcroForm"));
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

/// While the engine works it is said, and Esc gives it up; so does the ✕, which then asks about the
/// changes. The file is never touched, and the page keeps its changes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_wait_can_be_given_up() {
    if own("the_wait_can_be_given_up") {
        return;
    }
    let _on = pretend_on();
    let before = fake::with_mark(fake::file(4, None), "+slow");
    let (mut h, file) = opened("pages-slow", &before);
    without_2(&mut h);
    let wait = |h: &mut Harness| {
        h.app.pdf_pages_ask(Ask::Save);
        for _ in 0..200 {
            h.frame(Vec::new());
            if drawn(h).contains("Making the new PDF") {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the wait not shown: {}", drawn(h));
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
    std::thread::sleep(std::time::Duration::from_millis(1200));
    h.frame(Vec::new());
    assert!(matches!(step(&h.app), Step::Leaving(After::Close)));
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
    let _on = pretend_on();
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

/// Frames until EyeCanSee closes itself, 5 s at most.
fn closes(h: &mut Harness) -> bool {
    (0..500).any(|_| {
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.commands.contains(&CLOSE)
    })
}

const CLOSE: eframe::egui::ViewportCommand = eframe::egui::ViewportCommand::Close;

/// The ✕ while Save writes over the file is held until it is whole there; then EyeCanSee closes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_waits_for_the_file_being_written() {
    if own("the_x_waits_for_the_file_being_written") {
        return;
    }
    let _on = pretend_on();
    let before = fake::file(4, None);
    let (mut h, file) = opened("pages-x-writing", &before);
    h.app.settings.close_to_grid = false;
    without_2(&mut h);
    ask(&mut h, Ask::Save);
    h.key(Key::Enter);
    // Its end is read after the ✕ of the same frame.
    assert!(matches!(step(&h.app), Step::Writing(..)));
    assert!(!h.close(), "closed while the file was written");
    assert!(closes(&mut h) || h.app.ending.quitting.is_some(), "EyeCanSee stays open after the save");
    assert_eq!((plan(&file).as_deref(), trashed()), (Some("0 2-3"), vec![before]));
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
    let _on = pretend_on();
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
    let _on = pretend_on();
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

/// Old engines, a plan longer than the engine takes, a file too large, the trash: off, each with
/// its reason, before anything is asked.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn what_cannot_be_saved_says_why() {
    if own("what_cannot_be_saved_says_why") {
        return;
    }
    let _on = pretend_on();
    for mark in ["+old", "+hayro"] {
        let (h, _) = opened(&format!("pages-off{mark}"), &fake::with_mark(fake::file(3, None), mark));
        assert!(h.app.pdf_pages_save_off(&Ask::SaveAs).is_some(), "{mark}");
    }
    let (mut h, _) = opened("pages-off-many", &fake::file(26_000, None));
    without_2(&mut h);
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Save), None);
    // One page in two: every one is named.
    change(&mut h, |o| assert!(o.remove(&(1..25_999).step_by(2).collect::<Vec<_>>())));
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Save), Some(h.app.i18n.t("pdfpages-too-many")));
    assert_eq!(h.app.pdf_pages_save_off(&Ask::Leave(After::Close)), None);
    assert!(guard().exists());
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

/// `has_form` on what the real engine writes: as `pdfinfo` says of it, with every page and with one
/// left out, also of files whose own form is packed with other objects.
#[test]
#[ignore = "needs the PDF engine with PDFium beside it, pdfinfo and the collection: EYECANSEE_PDF_ENGINE, EYECANSEE_TEST_FILES"]
fn a_form_is_found_in_what_the_engine_writes_live() {
    let Some(files) = std::env::var_os("EYECANSEE_TEST_FILES").map(PathBuf::from).filter(|_| std::env::var_os("EYECANSEE_PDF_ENGINE").is_some()) else {
        crate::test_skip::skip("no EYECANSEE_TEST_FILES or EYECANSEE_PDF_ENGINE");
        return;
    };
    let new = std::env::temp_dir().join(format!("eyecansee-pages-form-{}.pdf", std::process::id()));
    let (mut with, mut without, mut wrong) = (0, 0, Vec::new());
    for dir in ["pdf", "online/pdf"] {
        for path in std::fs::read_dir(files.join(dir)).into_iter().flatten().flatten().map(|e| e.path()) {
            let file = OnDisk::local(path.clone());
            let can = file.writable();
            let Ok(Some(can)) = can else {
                eprintln!("{path:?}: {can:?}");
                continue;
            };
            let all = (can.pages > 1).then(|| format!("0-{}", can.pages - 1));
            for plan in std::iter::once("0".to_string()).chain(all) {
                let made = file.rebuild(can.pages, &plan);
                let Ok(Some(made)) = made else {
                    eprintln!("{path:?} {plan}: {:?}", made.map(|m| m.is_some()));
                    continue;
                };
                std::fs::write(&new, &made).unwrap();
                let info = std::process::Command::new("pdfinfo").arg(&new).output().unwrap();
                let info = String::from_utf8_lossy(&info.stdout).into_owned();
                let Some(form) = info.lines().find_map(|l| l.strip_prefix("Form:")).map(str::trim) else { continue };
                match (form != "none", has_form(&made)) {
                    (true, true) => with += 1,
                    (false, false) => without += 1,
                    (_, ours) => wrong.push(format!("{path:?} {plan}: pdfinfo {form}, ours {ours}")),
                }
            }
        }
    }
    let _ = std::fs::remove_file(&new);
    eprintln!("{with} with a form, {without} without; not alike: {wrong:#?}");
    assert!(with > 0 && !wrong.iter().any(|w| w.ends_with("ours false")));
}
