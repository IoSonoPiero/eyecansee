//! The window of the OCR: "Recognize text", with the pages at the left and the choices at the right, and
//! the small one, with the languages and the quality only. That is "Copy the text"'s, while a language is
//! still to be chosen or something to be downloaded, that of "Copy the text in other languages…", and
//! "Recognize text"'s first step while an engine is missing: the pages cannot be shown without. Here what
//! it has and what its buttons do; drawn in `draw`.
//!
//! What is missing, engines and languages ticked, is downloaded all together with the first button, the
//! window in sight (`missing`): what failed is said in it, Cancel stops it, and nothing chosen is lost.

use eframe::egui;

use super::languages::List;
use super::missing::{self, Going, State};
use super::{Target, draw};
use crate::App;
use crate::component::Addon;
use crate::ocr_job::Choices;
use crate::ocr_langs::Quality;
#[cfg(feature = "pdf")]
use crate::{ocr_job::Save, source::Deletion};

/// The window's name for the keys (`confirm::answer`).
pub(super) const ID: &str = "ocr";
/// The question before the original is deleted for good.
#[cfg(feature = "pdf")]
pub(super) const GONE_ID: &str = "ocr-gone";

pub(super) struct Window {
    pub(super) target: Target,
    /// "Recognize text", not "Copy the text".
    pub(super) pdf: bool,
    /// The settings' ones, kept there once the first button is pressed.
    pub(super) choices: Choices,
    /// The quality it opened with; `None` once one is chosen by hand, which then stays.
    pub(super) opened_with: Option<Quality>,
    pub(super) list: List,
    /// The engines missing.
    pub(super) engines: Vec<Addon>,
    /// The document of "Recognize text", once no engine is missing.
    #[cfg(feature = "pdf")]
    pub(super) pages: Option<super::pages::Pages>,
    /// What is being downloaded.
    pub(super) going: Option<Going>,
    /// Why it was not.
    pub(super) failed: Option<String>,
    /// The first button was off in the pass before.
    pub(super) was_off: bool,
    /// The Options are over it.
    under: bool,
    /// The original goes to the trash when it is replaced: not for good, as the Options may say.
    #[cfg(feature = "pdf")]
    pub(super) to_trash: bool,
    /// The question before the original is deleted for good is in its place.
    #[cfg(feature = "pdf")]
    pub(super) asking: bool,
}

/// What was asked of the window in a pass.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Answer {
    /// "Recognize", "Copy the text", "Download".
    Start,
    /// "Add languages…".
    Add,
    Cancel,
}

/// Why the first button is off: with something to say, or while what it needs is being read.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Off {
    Waits,
    Why(&'static str),
}

impl Window {
    pub(super) fn new(target: Target, pdf: bool, mut choices: Choices) -> Window {
        Window {
            target,
            pdf,
            list: List::new(&mut choices),
            opened_with: Some(choices.quality),
            choices,
            engines: missing::engines(pdf),
            #[cfg(feature = "pdf")]
            pages: None,
            going: None,
            failed: None,
            was_off: false,
            under: false,
            #[cfg(feature = "pdf")]
            to_trash: true,
            #[cfg(feature = "pdf")]
            asking: false,
        }
    }

    /// On the only quality all the languages ticked are here in, or else on the one it opened with, until one is
    /// chosen by hand. Not while a download of the window or a reading of the disk goes on: what is known
    /// of the files is of before.
    fn quality_there_is(&mut self) {
        if let Some(quality) = self.opened_with
            && self.going.is_none()
            && !self.list.reads()
        {
            self.choices.quality = self.list.only_quality(&self.choices).unwrap_or(quality);
        }
    }

    /// Why the first button is off; `None`: it can be pressed.
    pub(super) fn off(&self) -> Option<Off> {
        if self.choices.languages.is_empty() {
            return Some(Off::Why("ocr-off-language"));
        }
        #[cfg(feature = "pdf")]
        if let Some(pages) = &self.pages {
            let Some(document) = &pages.document else { return Some(Off::Waits) };
            if let Some(why) = document.off(self.choices.save) {
                return Some(Off::Why(why));
            }
        }
        (!self.list.ready() || self.going.is_some()).then_some(Off::Waits)
    }

    /// The bytes still to be downloaded: of the engines, and of the languages ticked.
    pub(super) fn to_download(&self) -> u64 {
        let languages = self.list.missing(&self.choices).iter().map(|(_, bytes)| bytes).sum::<u64>();
        self.engines.iter().map(|a| a.component.size).sum::<u64>() + languages
    }
}

impl App {
    pub(super) fn ocr_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ocr.window.take() else { return };
        if self.options {
            self.ocr.window = Some(w);
            return;
        }
        let back = std::mem::take(&mut w.under);
        if back {
            w.list.back();
        }
        w.list.follow(ctx, &self.downloads.languages, &mut w.choices, &self.i18n);
        w.quality_there_is();
        let came = self.ocr_window_downloads(&mut w);
        #[cfg(feature = "pdf")]
        if !self.ocr_window_document(ctx, &mut w, back) {
            return;
        }
        #[cfg(feature = "pdf")]
        if w.asking {
            return self.ocr_window_gone(ctx, w);
        }
        if came && w.ready() {
            return self.ocr_window_goes(ctx, w);
        }
        // With the keyboard on one of its controls Esc is left to egui (`asking_keys`): read there too, as
        // the print window does, unless a list or another window over it has the keys.
        let own = crate::confirm::on_top(ctx, ID) && !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let esc = crate::confirm::answer(ctx, &mut self.key_answer, ID) == Some(false) || own;
        let answer = draw::window(ctx, &mut w, &self.downloads, &self.i18n);
        match if esc { Some(Answer::Cancel) } else { answer } {
            Some(Answer::Start) => {
                let languages = w.list.missing(&w.choices);
                if languages.is_empty() && w.engines.is_empty() {
                    return self.ocr_window_goes(ctx, w);
                }
                w.going = Some(Going::start(ctx, &w.engines, &w.list, &languages, &mut self.downloads));
                w.failed = None;
            }
            Some(Answer::Add) => {
                w.under = true;
                w.list.options_open();
                self.options_tab = crate::OptTab::Ocr;
                self.open_options();
            }
            // The first one stops the download only.
            Some(Answer::Cancel) => match w.going.take() {
                Some(going) => going.cancel(&mut self.downloads),
                None => return,
            },
            None => {}
        }
        self.ocr.window = Some(w);
    }

    /// The download followed: `true` when all of it has come now.
    fn ocr_window_downloads(&self, w: &mut Window) -> bool {
        let state = w.going.as_ref().map(|g| g.state(&self.downloads));
        let came = match state {
            Some(State::Coming(..)) => return false,
            Some(State::Failed(e)) => {
                w.failed = Some(e);
                w.list.back();
                false
            }
            Some(State::Done) => true,
            None => false,
        };
        w.going = None;
        // Also those that came in the Options meanwhile.
        w.engines = missing::engines(w.pdf);
        came
    }

    /// The document of the window read, once the engines are there; `false`: it cannot be, which is said,
    /// and the window closes. `back`: from the Options.
    #[cfg(feature = "pdf")]
    fn ocr_window_document(&mut self, ctx: &egui::Context, w: &mut Window, back: bool) -> bool {
        if w.pages.is_none() && w.pdf && w.engines.is_empty() {
            w.pages = Some(self.ocr_pages(ctx, &w.target));
        }
        let Some(pages) = &mut w.pages else { return true };
        let before = pages.document.is_some();
        if let Err(e) = pages.follow(ctx) {
            log!("ocr: {:?} not read: ERROR {e}", w.target.path);
            let text = if crate::pdf_password::locked(&e) { self.i18n.t("pdfpages-password") } else { self.i18n.load_error(&e) };
            self.say_failed(&[crate::navigation::shown(&w.target.base, &w.target.path)], text);
            return false;
        }
        // Again after the Options, where it may have been changed.
        if (back || !before) && let Some(from) = w.original() {
            w.to_trash = from.how(&self.settings) != Deletion::Permanent;
        }
        true
    }

    /// The first button with nothing missing: on to the job, or first to the question when the original
    /// is to be deleted for good.
    fn ocr_window_goes(&mut self, ctx: &egui::Context, w: Window) {
        #[cfg(feature = "pdf")]
        if w.choices.save == Save::Replace && w.original().is_some_and(|from| from.how(&self.settings) == Deletion::Permanent) {
            self.ocr.window = Some(Window { asking: true, ..w });
            return ctx.request_repaint();
        }
        self.ocr_window_starts(ctx, w);
    }

    /// The question of "Delete permanently", on Cancel, in place of the window: No and Esc go back to it.
    #[cfg(feature = "pdf")]
    fn ocr_window_gone(&mut self, ctx: &egui::Context, mut w: Window) {
        let Some(from) = w.original() else { return };
        let i18n = &self.i18n;
        let (name, size) = (crate::save_dialogs::md(crate::source::name(from.path())), crate::human::size(i18n, from.seen.len()));
        let text = i18n.t_args("delete-confirm-permanent", &[("name", &name), ("size", &size)]) + "\n\n" + &i18n.t("ocr-gone-instead");
        let esc = crate::confirm::answer(ctx, &mut self.key_answer, GONE_ID).and_then(|yes| (!yes).then_some(false));
        let ask = crate::confirm::Ask::warning(i18n.t("delete-title-permanent"), text).red();
        match crate::confirm::yes_no(ctx, GONE_ID, ask, i18n.t("delete-yes"), true, i18n.t("delete-no"), esc, true) {
            Some(true) => return self.ocr_window_starts(ctx, w),
            Some(false) => w.asking = false,
            None => {}
        }
        self.ocr.window = Some(w);
    }

    /// The choices are remembered, and the job starts.
    fn ocr_window_starts(&mut self, ctx: &egui::Context, w: Window) {
        self.settings.ocr = Choices { seen: true, ..w.choices };
        self.settings.save();
        #[cfg(feature = "pdf")]
        if let Some(document) = w.pages.and_then(|p| p.document) {
            return self.ocr_make(ctx, w.target, document);
        }
        self.ocr_read(ctx, w.target);
    }
}

impl Window {
    /// The PDF of the window, once read.
    #[cfg(feature = "pdf")]
    fn original(&self) -> Option<&crate::pdf_pages::remade::Opened> {
        match &self.pages.as_ref()?.document.as_ref()?.open {
            super::pages::Open::Pdf(from, _) => Some(from),
            super::pages::Open::Picture(_) => None,
        }
    }

    /// Nothing is left to be seen or chosen: not "Recognize text" whose pages are only now to be shown.
    fn ready(&self) -> bool {
        #[cfg(feature = "pdf")]
        if self.pdf {
            return self.pages.as_ref().is_some_and(|p| p.document.is_some());
        }
        true
    }
}
