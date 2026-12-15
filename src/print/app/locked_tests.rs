//! The PDFs that ask a password in a print from the grid (#385): left out and said apart from the
//! files that cannot be read, with the stand-in for the PDF engine. The password is made up.

use super::super::sheets::Part;
use super::*;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::{OnDisk, fake};
use crate::pdf_engine::Password;

const PASSWORD: &str = "Made-up-password-for-the-tests";

fn locked() -> Vec<u8> {
    fake::locked(fake::file(2, None), PASSWORD, false)
}

/// The files of `h` with one of these `names`, chosen in the grid and counted.
fn counted(h: &mut Harness, names: &[&str]) -> Job {
    h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| names.contains(&crate::source::name(p))).collect();
    let job = h.app.print_job().unwrap();
    assert_eq!(job.paths.len(), names.len());
    let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
    let listed: Vec<_> = job.paths.iter().map(|p| h.app.listed(p)).collect();
    std::thread::spawn(move || count(&rt, &store, job, &listed).counted()).join().unwrap()
}

/// What the error bar says after a print of `job` with `unreadable` sheets not read; the system's
/// print window is never opened here.
fn said(h: &mut Harness, job: &Job, unreadable: usize) -> Option<String> {
    h.app.error = None;
    h.app.keep_left_out(job);
    let ctx = h.ctx.clone();
    h.app.on_printed(&ctx, Outcome::Printed { pages: job.parts.len() - unreadable, unreadable });
    h.app.status.status_note = None;
    h.app.error.take()
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_leaves_out_the_pdfs_that_ask_a_password_and_says_why() {
    if own_folder_with("print::app::locked_tests::print_leaves_out_the_pdfs_that_ask_a_password_and_says_why", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("print-locked", &["a.png"]);
    for name in ["b.pdf", "c.pdf"] {
        std::fs::write(dir.join(name), locked()).unwrap();
    }
    std::fs::write(dir.join("d.pdf"), b"not a PDF").unwrap();
    std::fs::write(dir.join("e.pdf"), fake::no_print(fake::file(2, None))).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 5, "the files listed");
    let text = |h: &Harness, id: &str, n: &str| h.app.i18n.t_args(id, &[("n", n)]);
    let (one, two) = (text(&h, super::text::SKIPPED_LOCKED, "1"), text(&h, super::text::SKIPPED_LOCKED, "2"));
    assert_ne!(one, two);
    let unread = text(&h, super::text::UNREADABLE, "1");
    let mut wrong = Vec::new();
    let mut check = |what: &str, ok: bool| {
        if !ok {
            wrong.push(what.to_string());
        }
    };

    // One, and more than one, with an image: it prints, the PDFs are said.
    let job = counted(&mut h, &["a.png", "b.pdf"]);
    check("one with an image: its sheets", job.parts == [Part::Image(0)]);
    check("one with an image: said", said(&mut h, &job, 0) == Some(one.clone()));
    let job = counted(&mut h, &["a.png", "b.pdf", "c.pdf"]);
    check("two with an image: its sheets", job.parts == [Part::Image(0)]);
    check("two with an image: said", said(&mut h, &job, 0) == Some(two.clone()));

    // With a broken file: not taken for one that asks a password; both said, a line each.
    let job = counted(&mut h, &["a.png", "b.pdf", "d.pdf"]);
    check("with a broken file: its sheets", job.parts == [Part::Image(0), Part::Unreadable(2)]);
    check("with a broken file: both said", said(&mut h, &job, 1) == Some(format!("{unread}\n{one}")));
    let job = counted(&mut h, &["a.png", "d.pdf"]);
    check("only a broken file: as before", said(&mut h, &job, 1) == Some(unread));

    // All of them: no print window, only said.
    let job = counted(&mut h, &["b.pdf", "c.pdf"]);
    check("all: no sheet", job.parts.is_empty());
    if job.parts.is_empty() {
        let ctx = h.ctx.clone();
        h.app.print_counted(&ctx, job);
        check("all: no print window", !h.app.print.running && h.app.print.asking.is_none());
        check("all: said", h.app.error.take() == Some(two.clone()) && h.app.status.status_note.is_none());
        // With one whose owner forbids printing: each said in its place.
        let job = counted(&mut h, &["b.pdf", "e.pdf"]);
        h.app.print_counted(&ctx, job);
        check("with a forbidden one: said", h.app.error.take() == Some(one) && h.app.status.status_note == Some(text(&h, super::text::SKIPPED_DENIED, "1")));
    }

    // Opened with its password in the viewer: on this computer it prints, as before.
    OnDisk::local(dir.join("b.pdf")).unlock(&Password::new(PASSWORD)).unwrap();
    let job = counted(&mut h, &["b.pdf", "c.pdf"]);
    check("opened before: its pages", job.parts == [Part::Page(0, 0), Part::Page(0, 1)]);
    check("opened before: the other said", said(&mut h, &job, 0).is_some_and(|s| !s.contains('2')));
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// In the viewer, its password not given (Esc on the question): Print… is off and Ctrl + P opens
/// no print window, both with the viewer's own words (Piero, 12/12).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_of_a_locked_pdf_in_the_viewer_says_why() {
    if own_folder_with("print::app::locked_tests::print_of_a_locked_pdf_in_the_viewer_says_why", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("print-locked-viewer", &[]);
    std::fs::write(dir.join("b.pdf"), locked()).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.activate(0);
    let why = h.app.i18n.t("pdf-error-password");
    // Still being read: what the count finds says it.
    let job = Job::shown(h.app.files()[0].path.clone(), Turn::default(), None, None);
    let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
    let job = std::thread::spawn(move || count(&rt, &store, job, &[None]).counted()).join().unwrap();
    assert!(job.parts.is_empty(), "a sheet for a PDF that asks its password: {:?}", job.parts);
    let ctx = h.ctx.clone();
    h.app.print_counted(&ctx, job);
    assert_eq!((h.app.status.status_note.take(), h.app.error.take()), (Some(why.clone()), None));
    h.until(|a| a.pdf_password_asking(), "the password asked");
    h.key(egui::Key::Escape);
    h.until(|a| !a.pdf_password_asking(), "the question closed");
    assert_eq!(h.app.print_off(), Some(why.clone()), "Print… in the menu");
    h.app.ask_print(&ctx);
    assert_eq!(h.app.status.status_note, Some(why), "Ctrl + P");
    assert!(!h.app.print.running && h.app.print.asking.is_none());
}
