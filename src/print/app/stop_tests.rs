//! Esc while the sheets of a print are counted ("Preparing to print…", #385), with the counting
//! held as by a slow phone or server. When Esc did not stop it, EyeCanSee's print window opens,
//! never the system's.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::audit_family_1::{Harness, folder};
use egui::Key;

/// The counting waits for it: held by a test, the files are not read yet.
pub(super) static HOLD: Mutex<()> = Mutex::new(());

/// The countings started (`count_pages`), and those whose answers the app has had, given up or not.
pub(super) static COUNTS: AtomicUsize = AtomicUsize::new(0);
pub(super) static COUNTED: AtomicUsize = AtomicUsize::new(0);

/// Frames until every counting started has given its answer, also one given up; and two more for
/// what comes of it.
pub(super) fn settle(h: &mut Harness) {
    h.until(|_| COUNTED.load(Ordering::SeqCst) == COUNTS.load(Ordering::SeqCst), "the countings ended");
    h.frame(Vec::new());
    h.frame(Vec::new());
}

/// A folder with 25 photos, a TIFF of 25 pages and, with `pdf`, a PDF of 25.
fn files(pdf: bool) -> Harness {
    let names: Vec<String> = (0..25).map(|i| format!("p{i:02}.png")).collect();
    let dir = folder("print-esc", &names.iter().map(String::as_str).collect::<Vec<_>>());
    std::fs::write(dir.join("scan.tif"), super::tiff_tests::grey_pages(25)).unwrap();
    #[cfg(feature = "pdf")]
    if pdf {
        std::fs::write(dir.join("z.pdf"), crate::pdf::fake::file(25, None)).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 26 + usize::from(pdf), "the files listed");
    h
}

fn choose(h: &mut Harness, end: &str) {
    h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(end)).collect();
}

/// Ctrl + P, Esc while the sheets are counted, the counting then let go: nothing comes of it.
fn given_up(h: &mut Harness, what: &str) {
    let (ctx, viewing) = (h.ctx.clone(), h.app.viewing);
    let held = HOLD.lock().unwrap();
    h.app.ask_print(&ctx);
    h.frame(Vec::new());
    assert!(h.app.print.running, "{what}: nothing counted");
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("status-print-counting")), "{what}");
    let esc = |repeat| egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers::NONE };
    h.frame(vec![esc(false)]);
    assert!(!h.app.print.running, "{what}: Esc did not stop it");
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("error-cancelled")), "{what}");
    // Held down: the same press still, nothing under it closes.
    h.frame(vec![esc(true)]);
    h.frame(vec![esc(true)]);
    h.frame(vec![egui::Event::Key { key: Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
    assert_eq!(h.app.viewing, viewing, "{what}: the same Esc closed the viewer");
    assert!(!h.commands.contains(&egui::ViewportCommand::Close), "{what}");
    drop(held);
    settle(h);
    assert!(h.app.print.asking.is_none() && !h.app.print.running, "{what}: printed after Esc");
    assert_eq!(h.app.error, None, "{what}");
}

/// A print asked again at once, with the counting given up still under way, goes on as any.
fn again(h: &mut Harness, what: &str) {
    let ctx = h.ctx.clone();
    let held = HOLD.lock().unwrap();
    h.app.ask_print(&ctx);
    h.key(Key::Escape);
    h.app.ask_print(&ctx);
    assert!(h.app.print.running, "{what}: not asked again");
    drop(held);
    h.until(|a| a.print.asking.is_some(), "the window of the print asked again");
    h.app.print.asking = None;
    settle(h);
    assert!(h.app.print.asking.is_none() && !h.app.print.running, "{what}: the one given up came too");
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_esc_gives_up_the_wait_in_the_grid() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::print_esc_gives_up_the_wait_in_the_grid") {
        return;
    }
    let mut h = files(false);
    // The files copied keep their marks: the Esc of the grid takes them out (#384).
    (h.app.cursor, h.app.focus) = (true, crate::Focus::Grid);
    choose(&mut h, ".png");
    h.frame(Vec::new());
    h.frame(vec![egui::Event::Copy]);
    assert!(h.app.clip.is_some(), "nothing copied");
    for (what, end) in [("photos", ".png"), ("a TIFF", ".tif"), ("photos and a TIFF", "")] {
        choose(&mut h, end);
        let chosen = h.app.marked.iter().count();
        given_up(&mut h, what);
        again(&mut h, what);
        assert_eq!(h.app.marked.iter().count(), chosen, "{what}: the files chosen");
        assert!(h.app.clip.is_some(), "{what}: the files copied");
    }
}

#[cfg(feature = "pdf")]
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_esc_gives_up_the_wait_for_a_pdf() {
    use crate::audit_family_1::own_folder_with;
    use crate::pdf::fake;
    if own_folder_with("print::app::stop_tests::print_esc_gives_up_the_wait_for_a_pdf", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let mut h = files(true);
    for (what, end) in [("a PDF", ".pdf"), ("photos, a TIFF and a PDF", "")] {
        choose(&mut h, end);
        given_up(&mut h, what);
        again(&mut h, what);
    }
    // In the viewer, with the ✕ and Esc that go back to the grid and with those that close
    // EyeCanSee; the next Esc is the viewer's.
    let pdf = h.app.files().iter().position(|f| f.path.ends_with(".pdf")).unwrap();
    for to_grid in [true, false] {
        h.app.settings.close_to_grid = to_grid;
        h.app.pdf.docs.clear();
        h.app.activate(pdf);
        // Before the viewer has its pages: they are counted.
        assert!(h.app.print_job().unwrap().to_read());
        given_up(&mut h, "a PDF in the viewer");
    }
    h.app.settings.close_to_grid = true;
    h.key(Key::Escape);
    assert_eq!(h.app.viewing, None, "the next Esc");
}

/// CTRLAL: Esc is Esc alone as it was at its press, not as Ctrl is when a slow frame ends.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_esc_in_a_slow_frame() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::print_esc_in_a_slow_frame") {
        return;
    }
    use egui::{Event, Modifiers};
    let mut h = files(false);
    choose(&mut h, ".png");
    let esc = |modifiers| [true, false].map(|pressed| Event::Key { key: Key::Escape, physical_key: None, pressed, repeat: false, modifiers });
    let changed = |m| vec![Event::ModifiersChanged(m)];
    let ctrl_first = [changed(Modifiers::COMMAND), esc(Modifiers::COMMAND).to_vec(), changed(Modifiers::NONE)].concat();
    let ctrl_after = [esc(Modifiers::NONE).to_vec(), changed(Modifiers::COMMAND)].concat();
    let ctx = h.ctx.clone();
    let mut wrong = Vec::new();
    for (what, events, runs) in [("Esc, then Ctrl down before the slow frame ends", ctrl_after, false), ("Ctrl + Esc, Ctrl up before the slow frame ends", ctrl_first, true)] {
        let held = HOLD.lock().unwrap();
        h.app.ask_print(&ctx);
        h.frame(Vec::new());
        assert!(h.app.print.running, "{what}: nothing counted");
        h.frame(events);
        if h.app.print.running != runs {
            wrong.push(format!("{what}: counting {}, not {runs}", h.app.print.running));
        }
        h.frame(changed(Modifiers::NONE));
        // Given up here where the key did not: the next one is asked from the start.
        if h.app.print.running {
            h.key(Key::Escape);
        }
        assert!(!h.app.print.running, "{what}: Esc alone did not stop it");
        drop(held);
        settle(&mut h);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Esc is the print's only while the sheets are counted: not with the system's print window open
/// or the pages being made, nor with a window of EyeCanSee over the grid, whose Esc it is.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_esc_with_the_print_window_open_is_as_before() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::print_esc_with_the_print_window_open_is_as_before") {
        return;
    }
    let mut h = files(false);
    h.app.activate(0);
    assert!(!h.app.print_job().unwrap().to_read(), "a photo in the viewer is not counted");
    h.app.print.running = true;
    h.key(Key::Escape);
    assert!(h.app.print.running, "Esc stopped a print handed over");
    assert_eq!((h.app.viewing, h.app.status.status_note.clone()), (None, None));
    h.app.print.running = false;

    h.app.select_all();
    let ctx = h.ctx.clone();
    let held = HOLD.lock().unwrap();
    h.app.ask_print(&ctx);
    h.app.options = true;
    h.frame(Vec::new());
    h.key(Key::Escape);
    assert!(!h.app.options && h.app.print.running, "Esc was not the window's");
    h.app.drag.now = Some(crate::drag::Drag::new(Vec::new(), String::new()));
    h.key(Key::Escape);
    assert!(h.app.drag.now.is_none() && h.app.print.running, "Esc was not the drag's");
    drop(held);
    h.until(|a| a.print.asking.is_some(), "the window");
}

/// Given up, the files left are not read.
#[test]
fn print_given_up_reads_no_more() {
    let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let names: Vec<String> = (0..30).map(|i| format!("{i}.tif")).collect();
    for n in &names {
        rt.block_on(dal.write(n, super::tiff_tests::grey_pages(2))).unwrap();
    }
    let read = || crate::source::BYTES_READ.with(std::cell::Cell::get);
    let before = read();
    let job = Job::new(names.clone(), Turn::default(), None, 0, 0);
    job.stop.give_up();
    count(rt.handle(), &Store::Dal(dal), job, &vec![None; 30]);
    assert_eq!(read(), before);
}

/// Esc after the print window, while the pages are made: given up too, and nothing under it
/// closes; once the print is the system's, Esc is the viewer's as ever.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_esc_gives_up_the_pages_being_made() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::print_esc_gives_up_the_pages_being_made") {
        return;
    }
    let mut h = files(false);
    h.app.activate(0);
    // As `start_print` leaves it, without the system's window.
    let made = |h: &mut Harness| {
        let stop = Stop::default();
        (h.app.print.running, h.app.print.stop) = (true, stop.clone());
        h.app.on_print_preparing(30);
        h.frame(Vec::new());
        assert_eq!(h.app.status.status_note, Some(h.app.i18n.t_args("status-preparing-print", &[("n", "30")])));
        stop
    };
    let stop = made(&mut h);
    h.key(Key::Escape);
    assert!(stop.stopped() && !stop.go(), "not given up");
    assert_eq!((h.app.viewing, h.app.print.running), (Some(0), false));
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("error-cancelled")));

    let stop = made(&mut h);
    assert!(stop.go());
    h.key(Key::Escape);
    assert!(!stop.stopped() && h.app.print.running, "a print handed over given up");
    assert_eq!(h.app.viewing, None, "Esc is the viewer's");
    let ctx = h.ctx.clone();
    h.app.on_printed(&ctx, Outcome::Printed { pages: 30, unreadable: 0 });
    assert!(h.app.print.waiting.is_none() && !h.app.print.running);
}

/// The Keys list has Esc under "Now" only while it gives the print up (Piero, 12/12).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_esc_in_the_keys_list_only_while_it_works() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::print_esc_in_the_keys_list_only_while_it_works") {
        return;
    }
    let mut h = files(false);
    h.keep_painted = true;
    h.app.i18n = crate::i18n::I18n::new("it");
    h.app.keys_open = true;
    let listed = |h: &mut Harness| {
        h.frame(Vec::new());
        h.frame(Vec::new());
        let group = h.app.shown_groups(&h.app.now_keys(&h.ctx), &[]).into_iter().next();
        let row = group.is_some_and(|g| g.title.as_deref() == Some("Adesso") && g.rows.contains(&("Esc".into(), "annulla la stampa".into())));
        assert_eq!(h.painted.iter().any(|(t, _)| t == "annulla la stampa"), row, "what the window shows");
        row
    };
    assert!(!listed(&mut h), "nothing printed");
    h.app.select_all();
    let ctx = h.ctx.clone();
    let held = HOLD.lock().unwrap();
    h.app.ask_print(&ctx);
    assert!(listed(&mut h), "the sheets counted");
    h.app.options = true;
    assert!(!listed(&mut h), "the Options open");
    h.app.options = false;
    h.app.drag.now = Some(crate::drag::Drag::new(Vec::new(), String::new()));
    assert!(!h.app.now_keys(&ctx).contains(&"hint-print-wait"), "during a drag");
    h.app.drag.now = None;
    h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
    assert!(!listed(&mut h), "while typing");
    h.ctx.memory_mut(|m| m.surrender_focus(crate::menu::address_id()));
    assert!(listed(&mut h), "typing no more");
    h.key(Key::Escape);
    assert!(!listed(&mut h), "given up");
    drop(held);
    settle(&mut h);

    // In the viewer: the system's print window, the pages made, the print handed over.
    h.app.activate(0);
    let stop = Stop::default();
    (h.app.print.running, h.app.print.stop) = (true, stop.clone());
    assert!(!listed(&mut h), "the system's window open");
    h.app.on_print_preparing(30);
    assert!(listed(&mut h), "the pages made");
    assert!(stop.go());
    assert!(!listed(&mut h), "handed over");
}

/// LL4 (Piero, 16/12): the window's ✕ while a print is prepared closed EyeCanSee without a word.
/// It asks first (`quit_jobs`); "Keep preparing" (Esc) changes nothing; "Close EyeCanSee" gives
/// the print up, as Esc does, and closes at once: the counting let go afterwards prints nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ll4_the_x_asks_while_a_print_is_prepared() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::ll4_the_x_asks_while_a_print_is_prepared") {
        return;
    }
    let mut h = files(false);
    choose(&mut h, ".png");
    let ctx = h.ctx.clone();
    let held = HOLD.lock().unwrap();
    h.app.ask_print(&ctx);
    h.frame(Vec::new());
    assert!(h.app.print_being_prepared(), "nothing being prepared");
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ closed during the print");
    h.frame(Vec::new());
    assert_eq!(h.app.help_spot(&h.ctx), "help:print", "F1 on the question");
    h.key(Key::Escape);
    assert!(!h.app.ending.quit_jobs.asking && h.app.print_being_prepared(), "Keep preparing: the print given up");
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the second ✕ did not ask");
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    assert!(h.commands.contains(&egui::ViewportCommand::Close), "Close EyeCanSee did not close: {:?}", h.commands);
    assert!(!h.app.print.running && !h.app.print_being_prepared(), "the print not given up");
    drop(held);
    settle(&mut h);
    assert!(h.app.print.asking.is_none() && !h.app.print.running, "printed after Close EyeCanSee");
}

/// Third pass (Piero, 19/12 evening): on Windows, past the print window ("Preparing 30 pages…"),
/// each sheet goes to the printer as soon as it is made and Esc no longer gives the print up; the
/// ✕ closed EyeCanSee without a word. It asks first, with a text of its own (sheets already sent
/// may come out); "Close EyeCanSee" closes at once. The Windows way is chosen by hand here.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ll4_the_x_asks_while_the_sheets_go_to_the_printer() {
    if crate::audit_family_1::own_folder("print::app::stop_tests::ll4_the_x_asks_while_the_sheets_go_to_the_printer") {
        return;
    }
    let mut h = files(false);
    let stop = Stop::default();
    (h.app.print.running, h.app.print.stop) = (true, stop.clone());
    h.app.print_pages_made(30, true);
    h.frame(Vec::new());
    assert!(!h.app.print_being_prepared(), "Esc would give up a print already at the printer");
    assert_eq!(h.app.quit_jobs(), [crate::quit_jobs::Job::Sheets]);
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ closed while the sheets went to the printer");
    h.frame(Vec::new());
    assert_eq!(h.app.help_spot(&h.ctx), "help:print", "F1 on the question");
    h.key(Key::Escape);
    assert!(!h.app.ending.quit_jobs.asking && h.app.print.running, "Keep printing: the print changed");
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the second ✕ did not ask");
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    assert!(h.commands.contains(&egui::ViewportCommand::Close), "Close EyeCanSee did not close: {:?}", h.commands);

    // Once the print has ended, nothing to ask about.
    let mut h = files(false);
    h.app.print.running = true;
    h.app.print_pages_made(30, true);
    let ctx = h.ctx.clone();
    h.app.on_printed(&ctx, Outcome::Printed { pages: 30, unreadable: 0 });
    assert!(h.app.quit_jobs().is_empty(), "a print ended still asked about");
}
