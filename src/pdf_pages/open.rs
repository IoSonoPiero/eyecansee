//! "Edit pages…": on which PDF, why it is off, and the PDF read for the page, on a thread of its own.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;

use super::Page;
use crate::App;
use crate::pdf::Doc;
use crate::pdf_password::locked;
use crate::source::{File, Store};

/// A PDF being read for the page.
pub(super) struct Opening {
    pub(super) path: String,
    /// Its address: the place may be left for the home folder while it is read.
    pub(super) at: String,
    /// The page shown in the viewer (from 0): chosen when the page opens.
    pub(super) shown: Option<usize>,
    pub(super) come: Receiver<Result<Page, String>>,
}

/// Without the engine this EyeCanSee uses: none downloaded, or an older one, to update (a Fluent id).
fn no_engine() -> &'static str {
    crate::component::PDF.map_or("pdf-engine-missing", |c| crate::component::button_id(&c, "pdf-engine-missing", "pdfpages-old-engine"))
}

/// The PDF `path` of `store`, whose place is `base`, opened with the password given for it: on a thread
/// of its own, never the interface's. An error as `I18n::load_error` has it.
pub(crate) fn read_doc(rt: &tokio::runtime::Handle, store: &Store, (base, path): (&str, &str), listed: Option<&File>) -> Result<Arc<Doc>, String> {
    let file = crate::loader::pdf_on_disk(rt, store, path, listed, |_| {})?;
    crate::pdf_engine::for_viewer(|| {
        crate::pdf_password::open(&file, &(base.to_string(), path.to_string()))?;
        file.opened().map(|(_, doc)| Arc::new(doc))
    })
}

impl App {
    /// Whether Ctrl + E and the menus have "Edit pages…" for `files`, in place of "Edit image…":
    /// PDFs only.
    pub(crate) fn pdf_pages_offered(&self, files: &[String]) -> bool {
        !files.is_empty() && files.iter().all(|p| crate::decode::is_pdf(p))
    }

    /// The files "Edit pages…" weighs, the marked list made once inside `weighing` (audit 1.1).
    pub(crate) fn pdf_pages_chosen(&self, path: Option<String>) -> std::rc::Rc<Vec<String>> {
        match path {
            None => self.files_chosen_now(),
            path => std::rc::Rc::new(self.files_chosen(path)),
        }
    }

    /// Why "Edit pages…" is off for the file chosen (`path`: the one under the pointer).
    pub(crate) fn pdf_pages_off(&self, path: Option<String>) -> Option<String> {
        let files = self.pdf_pages_chosen(path);
        let id = match &files[..] {
            [path] if self.pdf_pages_offered(&files) => self.pdf_file_off(path),
            _ => Some("pdfpages-choose-one"),
        };
        self.off(id)
    }

    /// Why the pages of the PDF `path` cannot be opened (a Fluent id): also for the OCR.
    pub(crate) fn pdf_file_off(&self, path: &str) -> Option<&'static str> {
        let temp = || self.loader.as_ref().and_then(|l| l.no_overwrite(path)) == Some("save-temp-copy");
        match () {
            _ if crate::source::in_trash(path) => Some("off-trash-change"),
            _ if !crate::pdf::engine_there() => Some(no_engine()),
            _ if crate::pdf_engine::known_unsafe() => Some("pdf-engine-unsafe"),
            // A new file next to a temporary copy of Windows would be lost with it.
            _ if temp() => Some("pages-off-temp"),
            _ if self.pdf_password_wanted(path) => Some("pdfpages-password"),
            // Written over soon: what was changed in its pages meanwhile would be lost.
            _ if self.ocr_replaces(path) => Some("tb-off-busy"),
            _ => None,
        }
    }

    /// The PDF `path` was seen to ask a password that has not been given: in the viewer, or by its
    /// thumbnail in the grid.
    fn pdf_password_wanted(&self, path: &str) -> bool {
        if crate::pdf_password::is_given(&(self.base.clone(), path.to_string())) {
            return false;
        }
        // From the few that ask one to `path`: asked in every frame, in folders of many files.
        let files = self.files();
        let here = |i: &usize, e: Option<&String>| e.is_some_and(|e| locked(e)) && files.get(*i).is_some_and(|f| f.path == path);
        let full = || self.full.iter().any(|(i, r)| here(i, r.as_ref().err()));
        (self.viewing.is_some() && full()) || self.thumbs.iter().any(|(i, r)| here(i, r.as_ref().err()))
    }

    /// "Edit pages…", from the menus and Ctrl + E.
    pub(crate) fn open_pdf_pages(&mut self, ctx: &egui::Context, path: Option<String>) {
        if self.pdf_pages_off(path.clone()).is_some() || self.pdf_pages_shown() {
            return;
        }
        let Some(path) = self.files_chosen(path).pop() else { return };
        if self.told_held(&self.base.clone(), &path) {
            return;
        }
        let Some(loader) = &self.loader else { return };
        let open = self.pdf.docs.get(&path).filter(|_| self.viewing.is_some());
        let (doc, shown) = (open.map(|o| o.doc.clone()), open.map(|o| o.shown));
        log!("pdf pages: {path:?}, page shown {shown:?}, {}", if doc.is_some() { "the viewer's" } else { "to read" });
        let (tx, come) = std::sync::mpsc::channel();
        let (rt, store, base, listed) = (self.rt.handle().clone(), loader.store(), self.base.clone(), self.listed(&path));
        let (ctx, at) = (ctx.clone(), path.clone());
        crate::logging::spawn_named("pdf-pages-open", move || {
            let read = || {
                let doc = doc.map_or_else(|| read_doc(&rt, &store, (&base, &at), listed.as_ref()), Ok)?;
                Ok(crate::pdf_engine::for_viewer(|| Page::read(at, doc)))
            };
            let _ = tx.send(read());
            ctx.request_repaint();
        });
        self.pdf_pages.opening = Some(Opening { at: self.display(&path), path, shown, come });
    }

    /// The PDF read: the page opens on it, or its error is said over where it was asked from.
    pub(super) fn pdf_pages_come(&mut self) {
        let Some(opening) = &self.pdf_pages.opening else { return };
        let read = match opening.come.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("pdf-engine-failed\u{1}".to_string()),
            Ok(read) => read,
        };
        let Some(opening) = self.pdf_pages.opening.take() else { return };
        match read {
            Ok(mut page) => {
                log!("pdf pages: {} pages, {:?}", page.doc.pages, page.can);
                // Once, not at every frame: it may write in the log.
                page.can = page.can.map_err(|e| self.i18n.load_error(&e));
                page.start_at(opening.shown);
                self.pdf_pages.page = Some(page);
            }
            Err(e) => {
                log!("pdf pages: {:?}: ERROR {e}", opening.path);
                self.say_failed(&[opening.at], if locked(&e) { self.i18n.t("pdfpages-password") } else { self.i18n.load_error(&e) });
            }
        }
    }
}
