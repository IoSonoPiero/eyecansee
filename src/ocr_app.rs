//! The text recognition (OCR, #507) as it is seen: "Recognize text…", a window over a PDF or a picture
//! that makes a searchable PDF (`window`, its document in `pages`), and "Copy the text" of a picture, or
//! of an area of it drawn with the pointer (`area`), which asks nothing once the languages are chosen.
//! What is missing, engines and languages, is downloaded from that one window (`languages`, `missing`). The
//! reading goes on in a box in the corner (`job`), and its PDF is written in `written`. Without drawing:
//! `ocr_job`.

mod area;
mod draw;
mod job;
mod languages;
mod missing;
#[cfg(feature = "pdf")]
mod pages;
#[cfg(all(test, feature = "pdf", target_os = "linux"))]
mod tests;
mod window;
#[cfg(feature = "pdf")]
mod written;

use eframe::egui;

use crate::App;
use crate::actions::Act;
use crate::selection::{Kind, kind};
use crate::source::{File, Store};
use crate::transform::Turn;

#[derive(Default)]
pub(crate) struct State {
    window: Option<window::Window>,
    area: Option<area::Area>,
    job: Option<job::Job>,
    /// The picture whose text was last read to be copied, for "Copy the text in other languages…".
    last: Option<Target>,
    /// A PDF and the new one just made of it, which the viewer shows once listed (`written`).
    #[cfg(feature = "pdf")]
    opens: Option<[String; 2]>,
}

/// The file to read, as it was when asked: a phone unplugged meanwhile takes the window elsewhere.
#[derive(Clone)]
struct Target {
    base: String,
    path: String,
    store: Store,
    listed: Option<File>,
    /// It was asked from the viewer.
    #[cfg(feature = "pdf")]
    viewed: bool,
    /// How the viewer shows it turned, not saved.
    turn: Turn,
    /// The page of a TIFF the viewer shows, from 0.
    page: Option<usize>,
    /// The part of a picture whose text is copied (`Picture::text`).
    area: Option<[f32; 4]>,
}

impl Target {
    #[cfg(feature = "pdf")]
    fn place(&self) -> crate::pdf_pages::remade::Place {
        crate::pdf_pages::remade::Place { path: self.path.clone(), base: self.base.clone(), store: self.store.clone() }
    }

    /// The same picture as `other`, its file not written again, seen in the same way: an area of one is
    /// that of the other.
    fn as_seen(&self, other: &Target) -> bool {
        let file = |t: &Target| t.listed.as_ref().map(|f| (f.size, f.modified.clone()));
        self.path == other.path && self.turn == other.turn && self.page == other.page && file(self) == file(other)
    }
}

/// The OCR engine can be had on this system: without, nothing of this is shown.
fn offered() -> bool {
    crate::component::OCR.is_some()
}

/// An entry of a menu: its text, why it is off, what it does.
type Item = (String, Option<String>, Act);

fn in_menu((label, off, act): Item) -> crate::browser::MenuItem {
    Some((label, String::new(), off.map_or(act, Act::Off)))
}

impl App {
    /// The window of the OCR and its job.
    pub(crate) fn ocr_windows(&mut self, ctx: &egui::Context) {
        self.ocr_follow(ctx);
        self.ocr_window(ctx);
    }

    /// Its window is open, and not under the Options it opened.
    pub(crate) fn ocr_asking(&self) -> bool {
        self.ocr.window.is_some() && !self.options
    }

    /// The question before the original is deleted for good is in the window's place: its keys are a
    /// question's, Esc too with the keyboard on one of its buttons (`confirm::form_asks`).
    pub(crate) fn ocr_question(&self) -> bool {
        #[cfg(feature = "pdf")]
        return self.ocr_asking() && self.ocr.window.as_ref().is_some_and(|w| w.asking);
        #[cfg(not(feature = "pdf"))]
        false
    }

    /// The place open is left: the job goes on, what only asks goes.
    pub(crate) fn ocr_left(&mut self) {
        (self.ocr.window, self.ocr.area, self.ocr.last) = (None, None, None);
    }

    /// "Recognize text…" for the file chosen (`path`: the one under the pointer); `None`: not on this system.
    #[cfg(feature = "pdf")]
    pub(crate) fn ocr_item(&self, path: Option<String>) -> Option<Item> {
        offered().then(|| (self.i18n.t("menu-ocr"), self.off(self.ocr_off(&self.files_chosen(path.clone()))), Act::Ocr(path)))
    }

    /// The same in a right-click menu: only with a file it can be for.
    #[cfg(feature = "pdf")]
    pub(crate) fn ocr_entry(&self, path: Option<String>) -> Option<crate::browser::MenuItem> {
        let some = self.files_chosen(path.clone()).iter().any(|p| matches!(kind(p), Kind::Picture | Kind::Document));
        self.ocr_item(path).filter(|_| some).map(in_menu)
    }

    /// Why `files` cannot be made a searchable PDF (a Fluent id). Not for an engine that is missing, which
    /// is offered.
    #[cfg(feature = "pdf")]
    fn ocr_off(&self, files: &[String]) -> Option<&'static str> {
        let temp = |path: &str| self.loader.as_ref().and_then(|l| l.no_overwrite(path)) == Some("save-temp-copy");
        match files {
            [] => Some("tb-off-nothing"),
            [path] => match kind(path) {
                _ if self.ocr.job.is_some() => Some("tb-off-busy"),
                Kind::Picture | Kind::Document if crate::source::in_trash(path) => Some("off-trash-change"),
                Kind::Document if crate::pdf::engine_there() => self.pdf_file_off(path),
                // A new file next to a temporary copy of Windows would be lost with it.
                Kind::Picture | Kind::Document => temp(path).then_some("pages-off-temp"),
                _ => Some("ocr-off-kind"),
            },
            _ => Some("ocr-off-one"),
        }
    }

    /// "Copy the text", "Copy the text in other languages…" and, in the viewer, "Copy the text of an area",
    /// on one picture only: a PDF has its own text to select.
    pub(crate) fn copy_text_items(&self, path: Option<String>) -> Vec<Item> {
        let files = self.files_chosen(path.clone());
        let [file] = &files[..] else { return Vec::new() };
        if !offered() || kind(file) != Kind::Picture {
            return Vec::new();
        }
        let busy = self.off(self.ocr.job.is_some().then_some("tb-off-busy"));
        let mut items = vec![
            (self.i18n.t("menu-copy-text"), busy.clone(), Act::CopyText(path.clone(), false)),
            (self.i18n.t("menu-copy-text-other"), busy.clone(), Act::CopyTextOther(path.clone())),
        ];
        // Drawn on the flat picture.
        if self.viewing.is_some() && !self.sphere_shown() && !self.playing_motion() {
            items.push((self.i18n.t("menu-copy-text-area"), busy, Act::CopyText(path, true)));
        }
        items
    }

    /// The same as entries of a right-click menu.
    pub(crate) fn copy_text_entries(&self, path: Option<String>) -> impl Iterator<Item = crate::browser::MenuItem> {
        self.copy_text_items(path).into_iter().map(in_menu)
    }

    /// The file `path` of the place open, as the viewer shows it.
    fn ocr_target(&self, path: String) -> Option<Target> {
        let (store, viewed) = (self.loader.as_ref()?.store(), self.viewed(&path));
        let turn = if viewed { self.turn } else { Turn::default() };
        let page = (viewed && self.has_pages(&path)).then(|| self.page_on_screen(&path));
        Some(Target {
            base: self.base.clone(),
            listed: self.listed(&path),
            store,
            #[cfg(feature = "pdf")]
            viewed,
            turn,
            page,
            area: None,
            path,
        })
    }

    /// "Recognize text…", from the menus.
    #[cfg(feature = "pdf")]
    pub(crate) fn open_ocr(&mut self, path: Option<String>) {
        let mut files = self.files_chosen(path);
        if !offered() || self.ocr_off(&files).is_some() || self.ocr_asking() || self.pdf_pages_shown() {
            return;
        }
        if let Some(target) = files.pop().and_then(|path| self.ocr_target(path)) {
            self.ocr.window = Some(window::Window::new(target, true, self.settings.ocr.clone()));
        }
    }

    /// The picture the entry `at` of `copy_text_items` is for; `None` when it cannot be chosen now.
    fn copy_text_of(&self, path: Option<String>, at: usize) -> Option<String> {
        let can = self.copy_text_items(path.clone()).get(at).is_some_and(|(_, off, _)| off.is_none()) && !self.ocr_asking();
        self.files_chosen(path).pop().filter(|_| can)
    }

    /// "Copy the text", from the menus; `area`: of an area, which is drawn first.
    pub(crate) fn copy_text(&mut self, ctx: &egui::Context, path: Option<String>, area: bool) {
        let Some(path) = self.copy_text_of(path, if area { 2 } else { 0 }) else { return };
        if area {
            self.ocr.area = Some(area::Area::new(path));
        } else if let Some(target) = self.ocr_target(path) {
            self.ocr_text(ctx, target);
        }
    }

    /// "Copy the text in other languages…", from the menus: the small window, with the languages used last
    /// ticked. In the viewer, after the text of an area of the picture as it is there, that area again.
    pub(crate) fn copy_text_other(&mut self, path: Option<String>) {
        let Some(mut target) = self.copy_text_of(path, 1).and_then(|path| self.ocr_target(path)) else { return };
        target.area = self.ocr.last.as_ref().filter(|last| self.viewed(&target.path) && target.as_seen(last)).and_then(|last| last.area);
        self.ocr.window = Some(window::Window::new(target, false, self.settings.ocr.clone()));
    }

    /// The text of `target` read and copied; the window first when a language is still to be chosen, or
    /// something to be downloaded.
    fn ocr_text(&mut self, ctx: &egui::Context, target: Target) {
        if missing::engines(false).is_empty() && languages::all_here(&self.settings.ocr) {
            self.ocr_read(ctx, target);
        } else {
            self.ocr.window = Some(window::Window::new(target, false, self.settings.ocr.clone()));
        }
    }
}
