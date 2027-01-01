//! A new PDF made by the PDF engine from one that is open, and written: what "Edit pages…" (`save`)
//! and the OCR of a PDF (`ocr_job::pdf`) have in common. The new file is made in the memory (`make`);
//! over the original it goes only once it is whole under another name, read again, and the original
//! still the file it was made from (`kept::replace_pdf`); else under a free name
//! (`save_stop::write_free`).

use std::sync::Arc;

use bytes::Bytes;

use crate::file_undo::Last;
use crate::pdf::{Doc, NewPdf, OnDisk, Seen, Writable};
use crate::save_back::pages::changed;
use crate::save_stop::Stop;
use crate::source::{self, Error, Store};

/// The place of a file. Taken when it is opened: a phone unplugged meanwhile takes the window
/// elsewhere, and a save must not follow it there.
#[derive(Clone)]
pub(crate) struct Place {
    pub(crate) path: String,
    pub(crate) base: String,
    pub(crate) store: Store,
}

/// A PDF open, where it is, and what its file was like: another one is not written over.
#[derive(Clone)]
pub(crate) struct Opened {
    pub(crate) place: Place,
    pub(crate) doc: Arc<Doc>,
    pub(crate) seen: Seen,
}

impl Opened {
    pub(crate) fn path(&self) -> &str {
        &self.place.path
    }

    /// What is said when the file is no longer the one that was opened.
    pub(crate) fn changed(&self) -> &'static str {
        changed(self.doc.pages > 1)
    }

    /// How the original goes.
    pub(crate) fn how(&self, settings: &crate::settings::Settings) -> source::Deletion {
        self.place.store.deletion(&self.place.path, settings.local_permanent, settings.remote_delete, crate::recycle_bin::Check::Keep)
    }

    /// The file on this computer is still the one that was opened; an error as text, as `make`'s. A
    /// copy is always.
    pub(crate) fn same(&self) -> Result<(), String> {
        match self.doc.file.is_copy() || self.doc.file.unchanged(&self.seen) {
            true => Ok(()),
            false => Err(format!("{}\u{1}{}", self.changed(), source::name(self.path()))),
        }
    }

    /// The new PDF that `ask` has the engine make of this one; an error as text (`I18n::told`). Not
    /// on the interface's thread: the engine may take two minutes.
    pub(crate) fn make(&self, ask: impl FnOnce(&OnDisk) -> Result<Option<NewPdf>, String>) -> Result<NewPdf, String> {
        self.same()?;
        let made = crate::pdf_engine::for_viewer(|| ask(&self.doc.file));
        // First: a file changed while it was read is why the engine did not find its pages.
        self.same()?;
        let made = made?.ok_or("pdf-error-write\u{1}")?;
        if !made.bytes.starts_with(b"%PDF-") {
            return Err("pdf-error-write\u{1}".into());
        }
        Ok(made)
    }

    /// `bytes` written over the original, which goes as `how`: what Undo has then, or the error with
    /// the new file kept. To be run `save_end::under_way`, to its end.
    pub(crate) async fn replace(self, bytes: Bytes, how: source::Deletion) -> Result<Last, (Error, Option<Box<crate::kept::Kept>>)> {
        let Place { path, base, store } = self.place.clone();
        // A phone may have been unplugged and plugged in again since it was opened.
        let store = store.in_use();
        let same: crate::replace::Still = Arc::new(move |now| still(&self.doc.file, &self.seen, now).then_some(()).ok_or(self.changed()));
        let away = store.told_kept(crate::kept::replace_pdf(&store, &base, &path, bytes, how, same).await).await?;
        Ok(crate::file_undo::saved::last(&store, &base, &path, away))
    }
}

/// `bytes` written as a new file at `to`, or under the first name free beside it: the path it has.
pub(crate) async fn write_new(to: Place, bytes: Vec<u8>, stop: &Stop) -> Result<String, Error> {
    let store = to.store.in_use();
    match crate::save_stop::write_free(&store, &to.path, bytes, stop).await {
        Err(e) => Err(store.told(e).await),
        saved => saved,
    }
}

/// Whether the file is still `seen`, the one that was opened. `now`: its bytes just read, of a phone
/// or a server, whose copy is what the engine has.
pub(crate) fn still(file: &OnDisk, seen: &Seen, now: Option<&[u8]>) -> bool {
    match now {
        Some(bytes) => file.is_copy() && file.is(bytes),
        None => !file.is_copy() && file.unchanged(seen),
    }
}

/// Why a PDF of `len` bytes cannot be saved with `ram` bytes of memory (a Fluent id). In the memory
/// at once: the new file, the same read again, and the original of a phone or a server read before
/// it is replaced.
pub(crate) fn memory_off(len: u64, ram: u64) -> Option<&'static str> {
    crate::thumb_memory::over_half(len.saturating_mul(3), ram).then_some("pdfpages-too-large")
}

/// Why nothing can be changed in a PDF of which the engine said `can` (`OnDisk::writable`; a Fluent
/// id). `rule`: the owner's ban on changing it is respected (`App::pdf_change_rule`).
pub(crate) fn barred(can: &Option<Writable>, rule: bool) -> Option<&'static str> {
    match can {
        None => Some("pdfpages-old-engine"),
        Some(can) if !can.pdfium => Some("pdfpages-backup-engine"),
        Some(can) if !can.change && rule => Some("pdfpages-denied"),
        Some(_) => None,
    }
}
