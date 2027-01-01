//! The text recognition (OCR, #507) from the file to its result, without windows: a scanned PDF made
//! searchable (`scan`), a picture or the pages of a TIFF as a new searchable PDF, and the text of a
//! picture or of a part of it (`picture`). `reading` has the pages read by the OCR engine, several at
//! once as the memory and the processors allow.
//!
//! Everything here blocks: it goes on a thread of its own (`start`), with a `Progress` that says how
//! far it is and cancels it. Nothing is written by it: the new PDF comes back in the memory (`Made`),
//! and is written with what "Edit pages…" uses: `pdf_pages::remade::write_new` for a new file,
//! `Opened::replace` over the original. Errors are `(Fluent id, detail)`; `cancelled` tells the one
//! that is not to be said.

mod picture;
mod reading;
#[cfg(feature = "pdf")]
mod scan;
#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use crate::ocr_engine::{self, Engine};
use crate::ocr_langs::{self, Quality};
use crate::save_stop::Stop;
use crate::source::Error;

pub(crate) use picture::Picture;
#[cfg(feature = "pdf")]
pub(crate) use scan::{ALL_HAVE_TEXT, Made, NotMade, Scan, Unread, beside, off};

/// The free memory is not enough, and nothing was touched.
pub(crate) const NO_MEMORY: &str = "ocr-no-memory";
/// Every page to read was read, and none has a text.
pub(crate) const NO_TEXT: &str = "ocr-no-text";

/// Where the searchable PDF of a PDF goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Save {
    /// In a new file beside it.
    #[default]
    Beside,
    /// In its place; the original goes to the trash.
    Replace,
}

/// The choices of the OCR's window, kept in the settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    /// The languages by their codes (`ocr_langs`), the main one first.
    pub(crate) languages: Vec<String>,
    pub(crate) quality: Quality,
    /// Pages lying on a side or upside down are put upright.
    pub(crate) turn: bool,
    /// Pages of a PDF that have their text already are left out.
    pub(crate) skip: bool,
    /// Photos and pages in shadow are read better (`Engine::improve`).
    pub(crate) improve: bool,
    pub(crate) save: Save,
    /// The user saw them in a window and went on: before that nothing is read with them, in a language
    /// never shown.
    pub(crate) seen: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Choices { languages: vec!["eng".to_string()], quality: Quality::Fast, turn: true, skip: true, improve: true, save: Save::Beside, seen: false }
    }
}

/// What reads the pages, made of the `Choices`.
pub(crate) struct Reader {
    engine: Engine,
    /// The folder of the languages, and their names as the engine has them.
    folder: PathBuf,
    names: Vec<String>,
    turn: bool,
    /// The most pages read at once: the engine takes a processor for each.
    at_once: usize,
    /// The free memory (`thumb_memory::free`); the tests have their own.
    free: fn() -> u64,
}

impl Reader {
    /// An error without the engine, or without one of the languages.
    pub(crate) fn of(choices: &Choices) -> Result<Reader, Error> {
        let mut engine = Engine::here()?;
        engine.improve = choices.improve;
        let folder = ocr_langs::Languages::here().ok_or((ocr_engine::LANGUAGE, String::new()))?.folder(choices.quality);
        // The engine, started by the Microsoft Store copy, does not see that copy's folders.
        let folder = crate::win_root::for_a_child(folder);
        let names = choices.languages.iter().map(|code| ocr_langs::tesseract_name(code)).collect();
        // Half of them: the computer is still to be used meanwhile.
        let at_once = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1);
        let reader = Reader { engine, folder, names, turn: choices.turn, at_once, free: crate::thumb_memory::free };
        ocr_engine::checked(reader.languages())?;
        Ok(reader)
    }

    fn languages(&self) -> ocr_engine::Languages<'_> {
        ocr_engine::Languages { folder: &self.folder, names: &self.names }
    }

    /// The memory that reading a picture of `w` × `h` takes.
    fn need(&self, w: u64, h: u64) -> u64 {
        reading::need(if self.engine.improve { ocr_engine::improved(w, h) } else { w.saturating_mul(h) })
    }

    /// There are `need` bytes of free memory.
    fn enough(&self, need: u64) -> Result<(), Error> {
        let free = (self.free)();
        if need > free { Err((NO_MEMORY, format!("{need} of {free} bytes"))) } else { Ok(()) }
    }
}

/// How far a job is, and its Cancel.
#[derive(Default)]
pub(crate) struct Progress {
    /// The pages to read, 0 until they are known, and those read. With all of them read the new PDF is
    /// being made.
    total: AtomicU32,
    done: AtomicU32,
    cancel: AtomicBool,
    /// For the writing of a new file (`remade::write_new`).
    pub(crate) stop: Stop,
}

impl Progress {
    /// The pages read, and how many there are to read.
    pub(crate) fn pages(&self) -> (u32, u32) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }

    /// Stops the job, and the writing of its new file. Not the writing over the original
    /// (`Opened::replace`), which goes to its end.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.stop.raise();
    }

    fn check(&self) -> Result<(), Error> {
        if self.cancel.load(Ordering::Relaxed) { Err((ocr_engine::CANCELLED, String::new())) } else { Ok(()) }
    }
}

/// Whether `error` is the user's Cancel, while reading or while writing.
pub(crate) fn cancelled(error: &Error) -> bool {
    [ocr_engine::CANCELLED, crate::save_stop::STOPPED].contains(&error.0)
}

/// `work` on a thread of its own; what it gives comes from the channel, then `ctx` draws again. One
/// that panics is the OCR engine's error.
pub(crate) fn start<T: Send + 'static, E: From<Error> + Send + 'static>(ctx: &eframe::egui::Context, work: impl FnOnce() -> Result<T, E> + Send + 'static) -> std::sync::mpsc::Receiver<Result<T, E>> {
    let (tx, come) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    crate::logging::spawn_named("ocr-job", move || {
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        let _ = tx.send(made.unwrap_or_else(|_| Err(E::from((ocr_engine::FAILED, "panic".to_string())))));
        ctx.request_repaint();
    });
    come
}
