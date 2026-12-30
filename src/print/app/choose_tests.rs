//! EyeCanSee's print window in the whole app (PS4): opened from the viewer and the grid, its keys,
//! what it keeps and what it hands to the print. The session bus is made up: a print that goes on
//! ends with an error, never at the system's print window.

use std::path::Path;

use eframe::egui::{Event, Key, Modifiers};

use super::choose::Open;
use super::*;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::print::options::{Choices, Which};
use crate::print::window::Window;
use crate::print_layout::Position;
use crate::settings::{PrintScaling, Settings};

/// `true` in the test's outer run, as `own_folder`: with the made-up bus, and the stand-in for the
/// PDF engine.
fn outer(name: &str) -> bool {
    let bus = std::ffi::OsStr::new("unix:path=/nonexistent/made-up-bus-for-the-tests");
    let vars = [
        ("DBUS_SESSION_BUS_ADDRESS", bus),
        #[cfg(feature = "pdf")]
        (crate::pdf::fake::VAR, std::ffi::OsStr::new("1")),
    ];
    own_folder_with(&format!("print::app::choose_tests::{name}"), &vars)
}

fn scan(dir: &Path, pages: usize) {
    std::fs::write(dir.join("scan.tif"), super::tiff_tests::grey_pages(pages)).unwrap();
}

fn at(h: &Harness, name: &str) -> usize {
    h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap_or_else(|| panic!("{name} not listed"))
}

/// Ctrl + P, until the window is open and its first sheet made.
fn ctrl_p(h: &mut Harness) {
    h.key_with(Key::P, Modifiers::COMMAND);
    h.until(|a| a.print.asking.as_ref().is_some_and(|o| o.window.preview.is_some()), "the window with its sheet");
    assert!(!h.app.print.running, "a print started by itself");
}

fn window(h: &mut Harness) -> &mut Window {
    &mut h.app.print.asking.as_mut().expect("the window closed").window
}

/// After Print: the system's print window asked for, which the made-up bus cannot give.
fn went_on(h: &mut Harness, what: &str) {
    assert!(h.app.print.asking.is_none(), "{what}: the window still open");
    assert!(h.app.print.running, "{what}: nothing printed");
    h.until(|a| !a.print.running, "the print ended");
    assert!(h.app.error.take().is_some(), "{what}: the made-up bus answered");
}

/// Cancel, by Esc: nothing printed, nothing kept, nothing said.
fn cancelled(h: &mut Harness, what: &str) {
    h.key(Key::Escape);
    assert!(h.app.print.asking.is_none() && !h.app.print.running, "{what}: Esc");
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert!(h.app.print.asking.is_none() && !h.app.print.running && h.app.error.is_none(), "{what}: it came back");
}

/// Ctrl + P opens the window wherever something prints: a photo in the viewer at once, a TIFF
/// there on the page shown, that one alone chosen, a PDF on the page shown with all chosen, the
/// files of the grid with all. Esc closes it and leaves the viewer open.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn opens_from_the_viewer_and_the_grid() {
    if outer("opens_from_the_viewer_and_the_grid") {
        return;
    }
    let dir = folder("print-window-opens", &["a.png", "b.png"]);
    scan(&dir, 5);
    let pdf = cfg!(feature = "pdf");
    #[cfg(feature = "pdf")]
    std::fs::write(dir.join("doc.pdf"), crate::pdf::fake::file(30, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 3 + usize::from(pdf), "the files listed");

    let i = at(&h, "a.png");
    h.app.activate(i);
    h.until(|a| a.zoom_of == Some(i), "the photo shown");
    ctrl_p(&mut h);
    assert_eq!((window(&mut h).sheets, window(&mut h).which.clone()), (1, Which::All));
    cancelled(&mut h, "a photo");
    assert_eq!(h.app.viewing, Some(i), "Esc closed the viewer too");

    let i = at(&h, "scan.tif");
    h.app.activate(i);
    h.until(|a| a.frame_shown(&a.files()[i].path).is_some(), "the pages read");
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    ctrl_p(&mut h);
    let w = window(&mut h);
    assert_eq!((w.sheets, w.sheet, w.which.clone()), (5, 2, Which::Current));
    // A second Ctrl + P does nothing.
    h.key_with(Key::P, Modifiers::COMMAND);
    assert!(!h.app.print.running && h.app.print.asking.is_some());
    cancelled(&mut h, "a TIFF");

    #[cfg(feature = "pdf")]
    {
        let i = at(&h, "doc.pdf");
        h.app.activate(i);
        h.until(|a| a.pdf.docs.contains_key(&a.files()[i].path), "the PDF shown");
        let path = h.app.files()[i].path.clone();
        h.app.pdf.docs.get_mut(&path).unwrap().shown = 7;
        let job = h.app.print_job().unwrap().counted();
        assert_eq!(job.current(), Some(7), "the page shown");
        ctrl_p(&mut h);
        let w = window(&mut h);
        assert_eq!((w.sheets, w.which.clone()), (30, Which::All));
        cancelled(&mut h, "a PDF");
    }

    h.app.close_viewer();
    h.frame(Vec::new());
    h.app.select_all();
    ctrl_p(&mut h);
    let w = window(&mut h);
    assert_eq!((w.sheets, w.sheet, w.which.clone()), (7 + 30 * usize::from(pdf), 0, Which::All));
    cancelled(&mut h, "the grid");
    assert_eq!(h.app.marked.iter().count(), 3 + usize::from(pdf), "the files chosen");
}

/// The images and the PDFs each have their scaling in the window, only where there are some.
#[test]
fn which_scalings_the_window_has() {
    let kinds = |paths: &[&str], counted: &[Counted]| {
        let mut job = Job::new(paths.iter().map(|p| p.to_string()).collect(), Turn::default(), None, 0, 0);
        job.parts = crate::print::sheets::parts(counted);
        job.kinds()
    };
    let pdf = cfg!(feature = "pdf");
    assert_eq!(kinds(&["a.png", "s.tif"], &[Counted::Image, Counted::Pages(2)]), (true, false));
    assert_eq!(kinds(&["a.png", "b.pdf"], &[Counted::Image, Counted::Pages(2)]), (true, pdf));
    assert_eq!(kinds(&["b.pdf"], &[Counted::Pages(2)]), (!pdf, pdf));
    assert_eq!(kinds(&["b.pdf"], &[Counted::Unreadable]), (!pdf, pdf), "a PDF that cannot be read");
}

/// Print keeps the choices, in the file too, and hands over only the sheets chosen, laid out so;
/// Cancel keeps nothing. The next window opens with them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_keeps_the_choices_and_cancel_does_not() {
    if outer("print_keeps_the_choices_and_cancel_does_not") {
        return;
    }
    let dir = folder("print-window-keeps", &["a.png", "b.png", "c.png", "d.png"]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 4, "the files listed");
    h.app.select_all();
    let choices = Choices { images: PrintScaling::Fill, pdf: PrintScaling::Fit, position: Position::TopLeft, margin_mm: 12.5 };
    ctrl_p(&mut h);
    window(&mut h).choices = choices;
    cancelled(&mut h, "chosen, then Esc");
    assert_eq!((h.app.settings.print_choices(), Settings::load().print_choices()), (Choices::default(), Choices::default()), "kept by Cancel");

    ctrl_p(&mut h);
    let w = window(&mut h);
    assert_eq!(w.choices, Choices::default());
    (w.choices, w.which) = (choices, Which::Ranges("4, 2".into()));
    let Open { job, window: w, .. } = h.app.print.asking.as_ref().unwrap();
    let job = job.clone().chosen(w).unwrap();
    assert_eq!((job.parts.as_slice(), job.choices), ([Part::Image(1), Part::Image(3)].as_slice(), choices));
    h.key(Key::Enter);
    assert_eq!(Settings::load().print_choices(), choices, "not in the file once printed");
    went_on(&mut h, "Enter");
    // The system's window not had, or cancelled: it ends there, ours does not open again.
    assert!(h.app.print.asking.is_none());
    ctrl_p(&mut h);
    let w = window(&mut h);
    assert_eq!((w.choices, w.which.clone()), (choices, Which::All));
}

/// The keys in the whole app: they reach nothing under the window; Tab goes round its controls;
/// Enter in the field of the ranges prints only when they are written in full; what is typed in
/// it stays in it; a message over the window has Enter and Esc before it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_keys_are_the_windows() {
    if outer("the_keys_are_the_windows") {
        return;
    }
    let dir = folder("print-window-keys", &["a.png", "b.png", "c.png"]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 3, "the files listed");
    // F2 and Ctrl + E, for one file only: nothing under the window, their own once it is closed.
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    ctrl_p(&mut h);
    let under = |a: &App| (a.rename.is_some(), a.editor.is_some());
    for (key, modifiers) in [(Key::F2, Modifiers::NONE), (Key::E, Modifiers::COMMAND)] {
        h.blur();
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        assert!(h.app.print.asking.is_some() && under(&h.app) == (false, false), "{key:?} reached what is under the window");
    }
    cancelled(&mut h, "one file");
    h.key(Key::F2);
    h.until(|a| under(a) == (true, false), "F2 in the grid");
    h.app.rename = None;
    h.frame(Vec::new());
    h.key_with(Key::E, Modifiers::COMMAND);
    h.until(|a| under(a) == (false, true), "Ctrl + E in the grid");
    h.app.editor = None;
    h.frame(Vec::new());

    h.app.select_all();
    ctrl_p(&mut h);
    (h.app.cursor, h.app.selected) = (true, 0);
    for (key, modifiers) in [(Key::Delete, Modifiers::NONE), (Key::F2, Modifiers::NONE), (Key::ArrowDown, Modifiers::NONE), (Key::End, Modifiers::NONE), (Key::E, Modifiers::COMMAND), (Key::N, Modifiers::COMMAND), (Key::O, Modifiers::COMMAND)] {
        h.blur();
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        let a = &h.app;
        assert!(a.print.asking.is_some(), "{key:?}: the window closed");
        assert!(a.selected == 0 && a.marked.iter().count() == 3 && a.delete_restore.delete_confirm.is_none() && a.rename.is_none() && a.editor.is_none() && a.new_image.is_none() && a.open_address.is_none(), "{key:?} reached what is under the window");
    }
    assert_eq!(h.app.help_spot(&h.ctx), "help:print", "F1");
    assert!(h.app.now_keys(&h.ctx).contains(&"hint-asking"), "the Keys list");

    // Tab: every control of the window, none out of it.
    let mut seen = std::collections::HashSet::new();
    for _ in 0..60 {
        h.key(Key::Tab);
        h.frame(Vec::new());
        let id = h.ctx.memory(|m| m.focused()).expect("the keyboard is nowhere");
        let layer = h.ctx.read_response(id).expect("on nothing drawn").layer_id;
        assert_eq!(Some(layer), h.ctx.memory(|m| m.top_modal_layer()), "Tab left the window");
        seen.insert(id);
    }
    // The next sheet (no sheet before the first), a scaling, nine positions, the margin, All and
    // These, the field, two buttons.
    assert_eq!(seen.len(), 17);
    crate::window_keys::both_ways(&mut h, "Print", 17);

    // The field: "Delete" and letters are its own; Enter with "2-" does not print, with "2-3" does.
    let field = to_field(&mut h);
    h.frame(vec![Event::Text("2-".into())]);
    h.frame(Vec::new());
    assert_eq!(window(&mut h).which, Which::Ranges("2-".into()));
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.print.asking.is_some() && !h.app.print.running, "a range half written printed");
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(field), "Enter took the keyboard from the field");
    h.frame(vec![Event::Text("3".into())]);

    // A message comes over it: Enter and Esc are the message's.
    for key in [Key::Enter, Key::Escape] {
        h.app.notice = Some(crate::save_dialogs::Notice::new("Made up".into(), "A message made up for the tests".into()));
        // A new window is on top of the others for egui from its third frame.
        for _ in 0..4 {
            h.frame(Vec::new());
        }
        h.key(key);
        h.frame(Vec::new());
        assert!(h.app.notice.is_none(), "{key:?} did not close the message");
        assert!(h.app.print.asking.is_some() && !h.app.print.running, "{key:?} went to the window under the message");
    }
    to_field(&mut h);
    assert_eq!(window(&mut h).which, Which::Ranges("2-3".into()));
    h.key(Key::Enter);
    went_on(&mut h, "Enter in the field");
}

/// Tab until the keyboard is in the field of the ranges.
fn to_field(h: &mut Harness) -> egui::Id {
    for _ in 0..40 {
        h.key(Key::Tab);
        h.frame(Vec::new());
        if h.ctx.text_edit_focused() {
            // The margin is a field too while the keyboard is on it: the ranges' is the one where
            // what is typed is a range.
            h.frame(vec![Event::Text("1".into())]);
            h.frame(Vec::new());
            let ranges = matches!(&window(h).which, Which::Ranges(_));
            h.key(Key::Backspace);
            h.frame(Vec::new());
            if ranges {
                return h.ctx.memory(|m| m.focused()).unwrap();
            }
        }
    }
    panic!("no field of the ranges");
}

/// N16.1 (audit 30/12): no sheet in the pages written in the system's print window ("9" of three):
/// said, with what was left out; not when the sheets chosen could not be read, nor cancelled.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_sheet_in_the_range_is_said() {
    if outer("no_sheet_in_the_range_is_said") {
        return;
    }
    let mut h = Harness::new(&folder("print-no-sheet", &["a.png"]));
    let ctx = h.ctx.clone();
    for (lang, said) in [("en", "No sheets in that range."), ("it", "Nessun foglio in quell'intervallo.")] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        h.app.on_printed(&ctx, Outcome::Printed { pages: 0, unreadable: 0 });
        assert_eq!((h.app.status.status_note.take().as_deref(), h.app.error.take()), (Some(said), None));
        assert!(h.app.status.note_until.is_some());
        h.app.print.left_out = (1, 0, 0);
        h.app.on_printed(&ctx, Outcome::Printed { pages: 0, unreadable: 0 });
        let left_out = h.app.i18n.t_args(super::text::SKIPPED, &[("n", "1")]);
        assert_eq!(h.app.status.status_note.take(), Some(format!("{said} {left_out}")));
        h.app.on_printed(&ctx, Outcome::Cancelled);
        assert_eq!(h.app.status.status_note.take(), None);
        h.app.on_printed(&ctx, Outcome::Printed { pages: 0, unreadable: 2 });
        assert_eq!(h.app.status.status_note.take(), None);
        assert!(h.app.error.take().is_some(), "the sheets not read");
    }
}

/// Another file or folder handed over by another program, or a disk unplugged, closes the window:
/// nothing prints, now or when Enter is pressed after. The ✕ closes EyeCanSee without asking.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn it_closes_when_another_place_opens_and_with_the_app() {
    if outer("it_closes_when_another_place_opens_and_with_the_app") {
        return;
    }
    let dir = folder("print-window-leaves", &["a.png", "b.png"]);
    let other = folder("print-window-other", &["a.png"]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    h.app.select_all();
    ctrl_p(&mut h);
    h.app.tx.send(Msg::Open(format!("{}/", other.display()))).unwrap();
    h.until(|a| a.files().len() == 1, "the other folder");
    assert!(h.app.print.asking.is_none() && !h.app.print.running, "the window of the folder before");
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.print.asking.is_none() && !h.app.print.running, "Enter went to the window that is gone");
    if h.app.viewing.is_some() {
        h.app.close_viewer();
        h.frame(Vec::new());
    }

    h.app.select_all();
    ctrl_p(&mut h);
    assert!(h.close(), "the ✕ held back by the window");
    assert!(!h.app.print.running, "printed by the ✕");
}

/// The pages counted while another place is opened, with another file at the same path (#197): the
/// window has the file it was asked for, from where it was.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_files_are_those_asked_for() {
    if outer("the_files_are_those_asked_for") {
        return;
    }
    let dir = folder("print-window-asked", &[]);
    let photo = |at: &Path, w, h| image::RgbImage::from_pixel(w, h, image::Rgb([9, 9, 9])).save(at.join("a.png")).unwrap();
    photo(&dir, 30, 90);
    let mut h = Harness::new(&dir);
    h.app.select_all();
    let path = h.app.files()[0].path.clone();
    // Another place, whose root is a folder here.
    let root = folder("print-window-other-place", &[]);
    let there = root.join(Path::new(&path).parent().unwrap());
    std::fs::create_dir_all(&there).unwrap();
    photo(&there, 80, 20);
    let other = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.to_str().unwrap())).unwrap());
    let ctx = h.ctx.clone();
    let held = super::stop_tests::HOLD.lock().unwrap();
    h.app.ask_print(&ctx);
    h.app.loader = Some(h.app.loader.as_ref().unwrap().with_store(other));
    drop(held);
    h.until(|a| a.print.asking.as_ref().is_some_and(|o| o.window.preview.is_some()), "the window");
    let item = window(&mut h).preview.as_ref().unwrap().item;
    assert_eq!((item.width, item.height), (30, 90), "the other place's file");
}
