//! A PDF without pages in a print (D5, 16/12; `/Kids []`, broken or made on purpose), with the
//! stand-in for the PDF engine: no print window and nothing to print, said; among other files it
//! is left out and said, the others print. Before, the print window opened on Linux and nothing
//! happened, with nothing said; on Windows nothing at all.

use super::super::sheets::Part;
use super::*;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::fake;

/// The files of `h` with one of these `names`, chosen in the grid and counted.
fn counted(h: &mut Harness, names: &[&str]) -> Job {
    h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| names.contains(&crate::source::name(p))).collect();
    let job = h.app.print_job().unwrap();
    assert_eq!(job.paths.len(), names.len());
    let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
    let listed: Vec<_> = job.paths.iter().map(|p| h.app.listed(p)).collect();
    std::thread::spawn(move || count(&rt, &store, job, &listed).counted()).join().unwrap()
}

/// Ctrl + P on the files of `h` with these `names`, until its pages are counted: what the status
/// bar and the error bar say, and whether the question before many sheets is open.
fn ctrl_p(h: &mut Harness, names: &[&str]) -> (Option<String>, Option<String>, bool) {
    h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| names.contains(&crate::source::name(p))).collect();
    (h.app.status.status_note, h.app.error) = (None, None);
    let ctx = h.ctx.clone();
    h.app.ask_print(&ctx);
    h.until(|a| !a.print.running, "the pages counted");
    // A print that went on ends with an error: the session bus is made up.
    (h.app.status.status_note.take(), h.app.error.take(), h.app.print.asking.is_some())
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_without_pages_is_not_printed_and_said() {
    // A made-up session bus: a print that went on would never reach the system's print window.
    let bus = std::ffi::OsStr::new("unix:path=/nonexistent/made-up-bus-for-the-tests");
    if own_folder_with("print::app::empty_tests::a_pdf_without_pages_is_not_printed_and_said", &[(fake::VAR, std::ffi::OsStr::new("1")), ("DBUS_SESSION_BUS_ADDRESS", bus)]) {
        return;
    }
    let dir = folder("print-empty", &["a.png"]);
    for name in ["b.pdf", "c.pdf"] {
        std::fs::write(dir.join(name), fake::file(0, None)).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.app.i18n = crate::i18n::I18n::new("en");
    h.until(|a| a.files().len() == 3, "the files listed");
    let one = h.app.i18n.t("print-off-empty");
    let left_out = |h: &Harness, n: &str| h.app.i18n.t_args("print-skipped-empty", &[("n", n)]);
    assert_eq!(one, "This PDF document has no pages: there is nothing to print.");
    assert_eq!(left_out(&h, "1"), "One PDF document has no pages and was left out.");

    // Alone: no print, said in the status bar.
    assert_eq!(ctrl_p(&mut h, &["b.pdf"]), (Some(one), None, false), "one PDF without pages");
    // Two: the same, with how many.
    assert_eq!(ctrl_p(&mut h, &["b.pdf", "c.pdf"]), (Some(left_out(&h, "2")), None, false), "two PDFs without pages");

    // With an image: the image prints, the PDF is said with it at the end.
    let job = counted(&mut h, &["a.png", "b.pdf"]);
    assert_eq!(job.parts, [Part::Image(0)]);
    h.app.keep_left_out(&job);
    let ctx = h.ctx.clone();
    h.app.on_printed(&ctx, Outcome::Printed { pages: 1, unreadable: 0 });
    let printed = h.app.i18n.t_args("status-printed", &[("n", "1")]);
    assert_eq!(h.app.status.status_note.take(), Some(format!("{printed} {}", left_out(&h, "1"))));
    assert_eq!(h.app.error.take(), None);
}
