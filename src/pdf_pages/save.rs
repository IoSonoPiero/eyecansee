//! Save, Save as and Extract of `pdf_pages`: what is asked before, the new file made by the PDF
//! engine from the plan of the page, written as Save does (`kept::replace`, `save_stop::write_free`).

use eframe::egui;

use super::Page;
use crate::App;

/// What the buttons and the keys of the page ask.
#[derive(Clone, Debug)]
pub(crate) enum Ask {
    Save,
    SaveAs,
    /// The pages chosen into a new file.
    Extract,
    /// The page is left for something else, asked about first when its changes are not saved.
    Leave(crate::save_dialogs::After),
}

/// What is asked, and what is being written.
#[derive(Default)]
pub(super) struct State {
    asking: Option<Ask>,
    /// The path being written, as its end gives it back.
    writing: Option<String>,
}

impl App {
    pub(crate) fn pdf_pages_ask(&mut self, what: Ask) {
        if self.pdf_pages_save_off(&what).is_none() {
            self.pdf_pages.save.asking = Some(what);
        }
    }

    /// Why `what` is off: a signature, a file not to be changed, nothing changed, the place.
    pub(crate) fn pdf_pages_save_off(&self, _what: &Ask) -> Option<String> {
        // Off until it is written.
        Some(String::new())
    }

    /// The new file is being made or written.
    pub(crate) fn pdf_pages_busy(&self) -> bool {
        self.pdf_pages.save.writing.is_some()
    }

    /// The questions and the wait.
    pub(crate) fn pdf_pages_windows(&mut self, _ctx: &egui::Context) {}
}

impl Page {
    /// Whether the file is still the one the page was opened on. `now`: its bytes just read, of a
    /// phone or a server, whose copy is what the engine has.
    fn still(&self, now: Option<&[u8]>) -> bool {
        let file = &self.doc.file;
        if file.is_copy() { now.is_some_and(|bytes| file.is(bytes)) } else { file.unchanged(&self.seen) }
    }

    /// The new file of `plan` (`Order::plan`, `plan_of`), whole in the memory; `None`: an engine before
    /// 1.5. Not on the interface's thread.
    fn made(&self, plan: &str) -> Result<Option<Vec<u8>>, String> {
        self.doc.file.rebuild(self.doc.pages, plan)
    }
}
