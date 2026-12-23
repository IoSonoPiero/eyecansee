//! "Edit pages…" of a PDF: a page of the window of its own with all its pages, small, to turn, take
//! out, move and copy into a new file. Nothing here touches the file: what changes is a list in the
//! memory (`order`), drawn by `view`; Save, Save as and Extract (`save`) ask the PDF engine for the
//! new file with a plan of it (`Order::plan`). On in the test copy only (`on`).

// The pieces are written apart, on this skeleton: to be taken out once the menus and Ctrl + E open
// the page and Save writes.
#![allow(dead_code)]

mod order;
pub(crate) mod save;
mod view;

use std::sync::Arc;

use eframe::egui;

use crate::App;
use crate::pages_jobs::Choice;
use crate::pdf::{Doc, Seen, Writable};

use order::Order;

/// The part of `App` about it.
#[derive(Default)]
pub(crate) struct State {
    /// The page open, over the viewer or the grid it was opened from.
    page: Option<Page>,
    save: save::State,
}

/// A PDF open in the page.
pub(crate) struct Page {
    path: String,
    /// The one of the viewer, or read for this.
    doc: Arc<Doc>,
    /// What its file was like when the page was opened: another one is not written over.
    seen: Seen,
    /// What can be done with it, as the engine says; `None` inside: an engine before 1.5, to update.
    can: Result<Option<Writable>, String>,
    order: Order,
    /// The pages chosen, by their place in `order`.
    choice: Choice,
}

impl Page {
    /// Asks the engine: not on the interface's thread, and as the viewer's requests
    /// (`pdf_engine::for_viewer`).
    pub(crate) fn read(path: String, doc: Arc<Doc>) -> Self {
        let (seen, can) = (doc.file.seen(), doc.file.writable());
        let (order, choice) = (Order::new(doc.pages), Choice::new(doc.pages as usize, None));
        Page { path, doc, seen, can, order, choice }
    }
}

/// Whether EyeCanSee has it: the menus, the keys and their lists, the options ask this.
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if PRETEND.get() {
        return true;
    }
    cfg!(feature = "test-copy")
}

#[cfg(test)]
thread_local! {
    static PRETEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// On for the test's thread until the guard is dropped, whatever the build.
#[cfg(test)]
pub(crate) fn pretend_on() -> impl Drop {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            PRETEND.set(self.0);
        }
    }
    Back(PRETEND.replace(true))
}

impl App {
    /// Why "Edit pages…" is off for the file chosen (`path`: the one under the pointer).
    pub(crate) fn pdf_pages_off(&self, _path: Option<String>) -> Option<String> {
        // Off until it is written.
        Some(String::new())
    }

    /// "Edit pages…", from the menus and Ctrl + E.
    pub(crate) fn open_pdf_pages(&mut self, _ctx: &egui::Context, path: Option<String>) {
        if on() && self.pdf_pages_off(path).is_none() {
            // To write: the PDF read and `Page::read` on a thread of its own, then `pdf_pages.page`.
            log!("pdf pages: asked");
        }
    }

    pub(crate) fn pdf_pages_shown(&self) -> bool {
        self.pdf_pages.page.is_some()
    }

    pub(crate) fn pdf_pages_page(&mut self, ui: &mut egui::Ui) {
        if let Some(page) = &mut self.pdf_pages.page {
            view::page(ui, page, &self.i18n);
        }
    }

    /// Back to where it was opened from, without asking.
    pub(crate) fn close_pdf_pages(&mut self) {
        self.pdf_pages.page = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On in the test copy only; a test turns it on for its thread, until its guard goes.
    #[test]
    fn on_in_the_test_copy_only() {
        let built = cfg!(feature = "test-copy");
        assert_eq!(on(), built);
        let guard = pretend_on();
        assert!(on());
        assert_eq!(std::thread::spawn(on).join().unwrap(), built, "another thread");
        drop(guard);
        assert_eq!(on(), built);
    }

    /// The page over the grid: drawn in its place, the grid without its keys until it is closed.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_page_covers_the_grid() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("pdf_pages::tests::the_page_covers_the_grid") {
            return;
        }
        let _engine = crate::pdf::pretend_engine();
        let mut h = Harness::new(&folder("pdf-pages", &["a.png"]));
        h.keep_painted = true;
        h.until(|a| a.files().len() == 1, "the picture listed");
        h.frame(Vec::new());
        assert!(h.visible("a.png") && h.app.keys_free());
        // A made-up PDF of three pages.
        let (_, doc) = crate::pdf::OnDisk::copy(&crate::pdf::fake::file(3, None)).unwrap().opened().unwrap();
        let page = Page::read("made-up.pdf".into(), Arc::new(doc));
        assert!(matches!(&page.can, Ok(Some(w)) if w.pages == 3) && page.order.sheets().len() == 3);
        h.app.pdf_pages.page = Some(page);
        h.frame(Vec::new());
        assert!(h.app.pdf_pages_shown() && !h.visible("a.png") && !h.app.keys_free());
        h.app.close_pdf_pages();
        h.frame(Vec::new());
        assert!(h.visible("a.png") && h.app.keys_free());
    }
}
