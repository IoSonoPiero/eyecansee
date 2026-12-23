//! "Edit pages…" of a PDF: a page of the window of its own with all its pages, small, to turn, take
//! out, move and copy into a new file. Nothing here touches the file: what changes is a list in the
//! memory (`order`), drawn by `view`; Save, Save as and Extract (`save`) ask the PDF engine for the
//! new file with a plan of it (`Order::plan`). `open`: on which file, and the PDF read; `keys`: the
//! keyboard. On in the test copy only (`on`).

mod keys;
mod open;
mod order;
pub(crate) mod save;
mod view;

use std::collections::HashSet;
use std::sync::Arc;

use eframe::egui;

use crate::App;
use crate::i18n::I18n;
use crate::pages_jobs::Choice;
use crate::pdf::{Doc, Seen, Writable};
use crate::save_dialogs::After;

use order::Order;
use save::Ask;

/// The lists of the Keys button of the page.
pub(crate) const KEYS: &[&str] = &["hint-pages-choose", "hint-pages-edit", "hint-pages-file"];

/// The part of `App` about it.
#[derive(Default)]
pub(crate) struct State {
    /// The page open, over the viewer or the grid it was opened from.
    page: Option<Page>,
    /// The PDF being read for it.
    opening: Option<open::Opening>,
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
    /// `Err`: as the engine sent it from `read`, in words once the page is open (`pdf_pages_come`).
    can: Result<Option<Writable>, String>,
    order: Order,
    /// The pages chosen, by their place in `order`.
    choice: Choice,
    look: view::Look,
    /// Why the last key did nothing (a Fluent id), until the next one that does something.
    note: Option<&'static str>,
}

/// What the keys, the buttons and the pointer ask: done once the page is drawn, never while it is.
#[derive(Clone, Debug)]
enum Do {
    /// The pages chosen turned, by quarters clockwise.
    Turn(u8),
    Remove,
    /// The pages chosen one place on (`true`) or back.
    Shift(bool),
    /// The page `held` let go before the one at `before`: with the others chosen if it is, or alone.
    Drop { held: usize, before: usize },
    Undo,
    Redo,
    /// All the pages as they were when opened.
    Restore,
    /// All the pages chosen, or none.
    All(bool),
    /// The page `at` in or out of the choice; with `shift` all those up to it (`Choice::click`).
    Tick { at: usize, shift: bool },
    /// The keyboard on the page at this place.
    Go(usize),
    Ask(Ask),
    Close,
}

impl Page {
    /// Asks the engine: not on the interface's thread, and as the viewer's requests
    /// (`pdf_engine::for_viewer`).
    pub(crate) fn read(path: String, doc: Arc<Doc>) -> Self {
        let (seen, can) = (doc.file.seen(), doc.file.writable());
        let (order, choice) = (Order::new(doc.pages), Choice::new(doc.pages as usize, None));
        Page { path, doc, seen, can, order, choice, look: view::Look::default(), note: None }
    }

    /// The page `shown` in the viewer (from 0) chosen, with the keyboard on it.
    fn start_at(&mut self, shown: Option<usize>) {
        let shown = shown.filter(|n| *n < self.order.sheets().len());
        self.choice = Choice::new(self.order.sheets().len(), shown);
        self.look.go(shown.unwrap_or(0));
    }

    /// Why nothing can be changed, said at the top of the page with the tools off. `rule`: the
    /// owner's ban on changing it is respected (`App::pdf_change_rule`).
    fn barred(&self, i18n: &I18n, rule: bool) -> Option<String> {
        let id = match &self.can {
            Err(said) => return Some(said.clone()),
            Ok(None) => "pdfpages-old-engine",
            Ok(Some(can)) if !can.pdfium => "pdfpages-backup-engine",
            Ok(Some(can)) if !can.change && rule => "pdfpages-denied",
            Ok(Some(_)) => return None,
        };
        Some(i18n.t(id))
    }

    /// It has a digital signature, which a change breaks.
    fn signed(&self) -> bool {
        matches!(&self.can, Ok(Some(can)) if can.signatures > 0)
    }

    /// Why `what` would do nothing now (a Fluent id).
    fn off(&self, what: &Do) -> Option<&'static str> {
        let chosen = || self.choice.pages(true).len();
        match what {
            Do::Turn(_) | Do::Shift(_) | Do::Remove | Do::Ask(Ask::Extract) if chosen() == 0 => Some("pages-none-chosen"),
            Do::Remove if chosen() == self.order.sheets().len() => Some("tiff-error-no-pages"),
            Do::Undo if !self.order.steps().0 => Some("edit-off-undo"),
            Do::Redo if !self.order.steps().1 => Some("edit-off-redo"),
            Do::Restore if !self.order.changed() => Some("pdfpages-nothing"),
            _ => None,
        }
    }

    /// What `what` changes here: the order, the choice, the place of the keyboard.
    fn make(&mut self, what: &Do) {
        match *what {
            Do::Turn(quarters) => self.change(|order, chosen| order.turn(chosen, quarters)),
            Do::Remove => self.change(|order, chosen| _ = order.remove(chosen)),
            Do::Shift(on) => self.change(|order, chosen| {
                if let (Some(first), Some(last)) = (chosen.first(), chosen.last()) {
                    order.move_to(chosen, if on { last + 2 } else { first.saturating_sub(1) });
                }
            }),
            Do::Drop { held, before } => {
                if !self.choice.has(held) {
                    self.choice = Choice::new(self.order.sheets().len(), Some(held));
                }
                self.look.cursor = held;
                self.change(|order, chosen| order.move_to(chosen, before));
            }
            Do::Undo | Do::Redo | Do::Restore => {
                self.change(|order, _| match what {
                    Do::Undo => _ = order.undo(),
                    Do::Redo => _ = order.redo(),
                    _ => order.restore(),
                });
                // On what the next key works on, wherever the keyboard was.
                if let Some(&first) = self.choice.pages(true).first() {
                    self.look.cursor = first;
                }
            }
            Do::All(on) => self.choice.all(on),
            Do::Tick { at, shift } if at < self.order.sheets().len() => {
                self.choice.click(at, shift);
                self.look.cursor = at;
            }
            Do::Go(at) => self.look.go(at.min(self.order.sheets().len().saturating_sub(1))),
            Do::Tick { .. } | Do::Ask(_) | Do::Close => {}
        }
    }

    /// The order changed by `change`, given the places chosen. The choice and the keyboard stay on
    /// their pages wherever they go; pages that come back (undone, restored) are chosen, to be seen.
    fn change(&mut self, change: impl FnOnce(&mut Order, &[usize])) {
        let chosen = self.choice.pages(true);
        let before = self.order.sheets().to_vec();
        change(&mut self.order, &chosen);
        let after = self.order.sheets();
        if before == after {
            return;
        }
        let on: HashSet<u32> = chosen.iter().map(|&n| before[n].from).collect();
        let there: HashSet<u32> = before.iter().map(|s| s.from).collect();
        let mut choice = Choice::new(after.len(), None);
        let mut back = None;
        for (n, sheet) in after.iter().enumerate() {
            let new = !there.contains(&sheet.from);
            back = back.or(new.then_some(n));
            if new || on.contains(&sheet.from) {
                choice.click(n, false);
            }
        }
        self.choice = choice;
        // On the first that came back; its page taken out: the one that came after it.
        let was = self.look.cursor;
        let place = back.or_else(|| before.get(was).and_then(|s| after.iter().position(|a| a.from == s.from)));
        let gone = chosen.iter().filter(|n| **n < was).count();
        self.look.cursor = place.unwrap_or(was.saturating_sub(gone)).min(after.len() - 1);
        self.look.held = None;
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
    pub(crate) fn pdf_pages_shown(&self) -> bool {
        self.pdf_pages.page.is_some() || self.pdf_pages.opening.is_some()
    }

    /// Whether the ban on changing it that a PDF's owner wrote in it is respected.
    pub(crate) fn pdf_change_rule(&self) -> bool {
        self.settings.pdf_change_rule
    }

    /// The PDF of the page open cannot be changed: the Keys list leaves out the keys that would.
    pub(crate) fn pdf_pages_barred(&self) -> bool {
        self.pdf_pages.page.as_ref().is_some_and(|p| p.barred(&self.i18n, self.pdf_change_rule()).is_some())
    }

    pub(crate) fn pdf_pages_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.pdf_pages_come();
        let keys = self.pdf_pages_keys(&ctx);
        let offs = self.pdf_pages_offs();
        let Some(page) = &mut self.pdf_pages.page else {
            egui::CentralPanel::default().show(ui, |ui| crate::theme::loading(ui, self.i18n.t("loading-file"), None));
            if keys.iter().any(|k| matches!(k, Do::Close)) {
                self.close_pdf_pages();
            }
            return;
        };
        let drawn = view::page(ui, page, &self.i18n, &offs);
        if drawn.keys.clicked() {
            self.keys_open = !self.keys_open;
        }
        if self.keys_open || drawn.keys.hovered() {
            self.keys_window(&ctx, KEYS, drawn.bar_top);
        }
        for what in keys {
            // Over the pages, or on nothing: the keyboard follows them.
            if let Some(page) = &mut self.pdf_pages.page {
                page.look.follow |= page.look.has_keys(&ctx, &page.order);
            }
            self.pdf_pages_do(&what, &offs, true);
        }
        for what in drawn.asked {
            self.pdf_pages_do(&what, &offs, false);
        }
        if self.pdf_pages.page.as_ref().is_some_and(|p| p.look.follow) {
            ctx.request_repaint();
        }
    }

    /// The keys of the page, unless a window over it, a menu or a field has them, or the new file
    /// is being written.
    fn pdf_pages_keys(&self, ctx: &egui::Context) -> Vec<Do> {
        let modal = ctx.memory(|m| m.top_modal_layer()).is_some();
        if self.asking() || self.pdf_pages_busy() || modal || ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return Vec::new();
        }
        keys::read(ctx, self.pdf_pages.page.as_ref())
    }

    /// Why the buttons are off, asked before the page is drawn.
    fn pdf_pages_offs(&self) -> view::Offs {
        let Some(page) = &self.pdf_pages.page else { return view::Offs::default() };
        let barred = page.barred(&self.i18n, self.pdf_change_rule());
        let save = [Ask::Save, Ask::SaveAs, Ask::Extract].map(|ask| {
            let why = page.off(&Do::Ask(ask.clone())).map(|id| self.i18n.t(id));
            barred.clone().or(why).or_else(|| self.pdf_pages_save_off(&ask))
        });
        view::Offs { barred, save, busy: self.pdf_pages_busy() }
    }

    /// `what` done, or, asked with a key (`key`) while it is off, why it is not.
    fn pdf_pages_do(&mut self, what: &Do, offs: &view::Offs, key: bool) {
        let Some(page) = &mut self.pdf_pages.page else { return };
        let changes = matches!(what, Do::Turn(_) | Do::Remove | Do::Shift(_) | Do::Drop { .. } | Do::Undo | Do::Redo | Do::Restore);
        // Said at the top already.
        if changes && (offs.barred.is_some() || offs.busy) {
            return;
        }
        let off = page.off(what);
        page.note = off.filter(|_| key);
        if off.is_some() {
            return;
        }
        log!("pdf pages: {what:?}");
        page.make(what);
        match what {
            Do::Ask(ask) if offs.barred.is_none() => self.pdf_pages_ask(ask.clone()),
            Do::Close => self.leave_pdf_pages(),
            _ => {}
        }
    }

    /// Esc and Close: back to where it was opened from; changes not saved are asked about first.
    fn leave_pdf_pages(&mut self) {
        if self.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()) {
            self.pdf_pages_ask(Ask::Leave(After::Close));
        } else {
            self.close_pdf_pages();
        }
    }

    /// Back to where it was opened from, without asking.
    pub(crate) fn close_pdf_pages(&mut self) {
        (self.pdf_pages.page, self.pdf_pages.opening) = (None, None);
    }
}

#[cfg(test)]
mod app_tests;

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
