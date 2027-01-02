//! The languages in the windows of the OCR: which are shown, which are ticked and what is to be
//! downloaded for them, and that download. Without drawing. What is on the disk is read in a thread, when
//! the window opens, when it comes back from the Options and when a download ends.
//!
//! Shown are those on this computer, in either quality, those being downloaded, and those that were ticked
//! while the window was open: English the first time, with the bytes it takes beside it. Nothing is ever
//! read with a language that is not written there.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;

use crate::i18n::I18n;
use crate::ocr_job::Choices;
use crate::ocr_langs::names;
use crate::ocr_langs::{Languages, Quality, State};
use crate::ocr_options::{Flight, Key};

/// What there is of a language in the two qualities, with the bytes to download for it.
type Files = [(State, u64); 2];

fn of(files: &Files, quality: Quality) -> (State, u64) {
    files[usize::from(quality == Quality::Best)]
}

pub(super) struct Row {
    pub(super) code: &'static str,
    /// "Greek", "Alphabet: Greek".
    pub(super) name: String,
    files: Files,
}

/// What is said beside the name of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Said {
    Here,
    /// The bytes to download for it, in the quality chosen.
    ToDownload(u64),
    Coming,
}

#[derive(Default)]
pub(super) struct List {
    languages: Option<Arc<Languages>>,
    /// Every language, then every alphabet, by name. Empty until the disk was read.
    rows: Vec<Row>,
    reading: Option<Receiver<Vec<(&'static str, Files)>>>,
    again: bool,
    /// Ticked at some time since the window opened: a row does not go while one looks at it.
    kept: Vec<&'static str>,
    /// The downloads under way when last looked at.
    coming: Vec<Key>,
    /// Those that were here when the Options were opened from the window: those new are ticked when it is
    /// back, as they were added for this.
    before: Option<Vec<&'static str>>,
}

impl List {
    /// The list for `choices`, without the codes that are not ours, as of settings written by another
    /// version.
    pub(super) fn new(choices: &mut Choices) -> List {
        choices.languages.retain(|code| known(code).is_some());
        List { languages: Languages::here().map(Arc::new), kept: choices.languages.iter().filter_map(|c| known(c)).collect(), ..Default::default() }
    }

    /// The disk was read.
    pub(super) fn ready(&self) -> bool {
        !self.rows.is_empty()
    }

    /// Those here or coming.
    fn present(&self) -> Vec<&'static str> {
        let here = self.rows.iter().filter(|r| r.files.iter().any(|(state, _)| *state != State::Missing)).map(|r| r.code);
        here.chain(self.coming.iter().map(|(_, code)| *code)).collect()
    }

    /// The Options open over the window.
    pub(super) fn options_open(&mut self) {
        self.before = Some(self.present());
    }

    /// The Options closed: the disk is read again.
    pub(super) fn back(&mut self) {
        self.again = true;
    }

    /// Once a frame: what the thread read is taken, and read again after a download that ended.
    pub(super) fn follow(&mut self, ctx: &egui::Context, flights: &[Flight], choices: &mut Choices, i18n: &I18n) {
        let coming: Vec<Key> = flights.iter().filter(|f| f.running()).map(Flight::key).collect();
        self.again |= self.coming.iter().any(|key| !coming.contains(key));
        self.coming = coming;
        match self.reading.as_ref().map(Receiver::try_recv) {
            Some(Ok(read)) => {
                self.reading = None;
                self.take(read, i18n);
                if !self.again {
                    self.tick_new(choices);
                }
            }
            Some(Err(TryRecvError::Disconnected)) => self.reading = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if self.reading.is_none() && (self.again || !self.ready()) {
            self.again = false;
            self.reading = self.languages.clone().map(|languages| read(ctx, languages));
        }
    }

    fn take(&mut self, read: Vec<(&'static str, Files)>, i18n: &I18n) {
        self.rows = read.into_iter().map(|(code, files)| Row { code, name: names::name_anywhere(i18n, code), files }).collect();
        // The alphabets after the languages, as in the Options.
        self.rows.sort_by_cached_key(|r| (r.code.starts_with("script-"), crate::name_match::fold(&r.name)));
    }

    fn tick_new(&mut self, choices: &mut Choices) {
        let Some(before) = self.before.take() else { return };
        for code in self.present().into_iter().filter(|c| !before.contains(c)) {
            self.tick(choices, code, true);
        }
    }

    /// The rows shown, each with whether it is ticked and what is said beside it.
    pub(super) fn shown(&self, choices: &Choices) -> Vec<(&Row, bool, Said)> {
        let present = self.present();
        let shown = self.rows.iter().filter(|r| present.contains(&r.code) || self.kept.contains(&r.code));
        shown.map(|r| (r, ticked(choices, r.code), self.said(r, choices.quality))).collect()
    }

    fn said(&self, row: &Row, quality: Quality) -> Said {
        match of(&row.files, quality) {
            _ if self.coming.contains(&(quality, row.code)) => Said::Coming,
            (State::Missing, bytes) => Said::ToDownload(bytes),
            _ => Said::Here,
        }
    }

    /// The first one ticked is the main language of the document, until another is chosen (`draw::main_language`).
    pub(super) fn tick(&mut self, choices: &mut Choices, code: &'static str, on: bool) {
        choices.languages.retain(|c| c != code);
        if on {
            choices.languages.push(code.to_string());
            if !self.kept.contains(&code) {
                self.kept.push(code);
            }
        }
    }

    /// The files to download before `choices` can be read with, with their bytes, those coming too.
    pub(super) fn missing(&self, choices: &Choices) -> Vec<(Key, u64)> {
        let ticked = self.rows.iter().filter(|r| ticked(choices, r.code));
        ticked.filter_map(|r| matches!(of(&r.files, choices.quality), (State::Missing, _)).then_some(((choices.quality, r.code), of(&r.files, choices.quality).1))).collect()
    }

    /// The only quality all the languages ticked are here in, or coming; `None`: both, or neither.
    pub(super) fn only_quality(&self, choices: &Choices) -> Option<Quality> {
        let there = |r: &Row, quality| of(&r.files, quality).0 != State::Missing || self.coming.contains(&(quality, r.code));
        let all = |quality| self.rows.iter().filter(|r| ticked(choices, r.code)).all(|r| there(r, quality));
        match (all(Quality::Fast), all(Quality::Best)) {
            (true, false) => Some(Quality::Fast),
            (false, true) => Some(Quality::Best),
            _ => None,
        }
    }

    /// The disk is being read, or is to be: what is known of it is of before.
    pub(super) fn reads(&self) -> bool {
        self.again || self.reading.is_some()
    }

    /// The download of `missing` started, but of those already coming. One that failed before starts again.
    pub(super) fn download(&self, ctx: &egui::Context, missing: &[(Key, u64)], flights: &mut Vec<Flight>) {
        let Some(languages) = &self.languages else { return };
        for &(key, bytes) in missing {
            if !flights.iter().any(|f| f.key() == key && f.running()) {
                flights.retain(|f| f.key() != key);
                flights.push(Flight::start(ctx, languages, key, bytes));
            }
        }
    }
}

fn known(code: &str) -> Option<&'static str> {
    names::codes().find(|c| *c == code)
}

fn ticked(choices: &Choices, code: &str) -> bool {
    choices.languages.iter().any(|c| c == code)
}

/// What is on the disk of every language, read in a thread.
fn read(ctx: &egui::Context, languages: Arc<Languages>) -> Receiver<Vec<(&'static str, Files)>> {
    let ((tx, come), ctx) = (channel(), ctx.clone());
    crate::logging::spawn_named("ocr-window-languages", move || {
        let list = languages.known();
        let file = |quality, code| (languages.state(list.as_ref(), quality, code), list.as_ref().map_or(0, |l| languages.to_download(l, quality, code)));
        let _ = tx.send(names::codes().map(|code| (code, [file(Quality::Fast, code), file(Quality::Best, code)])).collect());
        ctx.request_repaint();
    });
    come
}

/// The languages of `choices` are all on this computer and were seen in a window: the text can be read
/// with them at once. Looks for a file or two: at a press, not in every frame.
pub(super) fn all_here(choices: &Choices) -> bool {
    let Some(languages) = Languages::here() else { return false };
    choices.seen && !choices.languages.is_empty() && choices.languages.iter().all(|code| languages.state(None, choices.quality, code) != State::Missing)
}

/// The languages of `choices` by name, for what is said at the end.
pub(super) fn named(choices: &Choices, i18n: &I18n) -> String {
    choices.languages.iter().map(|code| names::name_anywhere(i18n, code)).collect::<Vec<_>>().join(", ")
}

/// The user's Cancel on the downloads of `keys`: forgotten, as if never started.
pub(super) fn cancel(keys: &[Key], flights: &mut Vec<Flight>) {
    flights.retain(|f| !keys.contains(&f.key()) || !f.cancel());
}