//! What is downloaded from the window of the OCR before it goes on: the engines that are not there, and the
//! languages ticked. All with one button, all in one bar, and one Cancel. Without drawing.

use std::sync::atomic::Ordering;

use eframe::egui;

use super::languages::{self, List};
use crate::component::{self, Addon, Component};
use crate::downloads::{self, Downloads};
use crate::ocr_options::Key;

/// The engines missing: the OCR's, and the PDF's for a searchable PDF (`pdf`). One of another version is
/// missing too (`component::on_disk`).
pub(super) fn engines(pdf: bool) -> Vec<Addon> {
    #[cfg(feature = "pdf")]
    let pdf = component::PDF.filter(|_| pdf && !crate::pdf::engine_there());
    #[cfg(not(feature = "pdf"))]
    let pdf = None.filter(|_: &Component| pdf);
    let ocr = component::OCR.filter(|_| !crate::ocr_engine::available());
    component::addons().into_iter().filter(|a| [ocr, pdf].iter().flatten().any(|c| c.kind == a.component.kind)).collect()
}

/// A download begun from the window: what it is of.
pub(super) struct Going {
    engines: Vec<Component>,
    languages: Vec<Key>,
}

/// How it goes.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum State {
    /// The bytes that came, and all of them.
    Coming(u64, u64),
    /// Why a part of it failed (`addons_ui::failed_text`), all ended.
    Failed(String),
    Done,
}

impl Going {
    /// `engines` and the `languages` missing (`List::missing`), started, but for what is coming already.
    pub(super) fn start(ctx: &egui::Context, engines: &[Addon], list: &List, languages: &[(Key, u64)], downloads: &mut Downloads) -> Going {
        let engines: Vec<Component> = engines.iter().map(|a| a.component).collect();
        log!("ocr: downloading {:?} and {languages:?}", engines.iter().map(|c| c.kind).collect::<Vec<_>>());
        for c in &engines {
            downloads.start(*c, ctx);
        }
        list.download(ctx, languages, &mut downloads.languages);
        Going { engines, languages: languages.iter().map(|(key, _)| *key).collect() }
    }

    pub(super) fn state(&self, downloads: &Downloads) -> State {
        let slots = || self.engines.iter().map(|c| (c, downloads.get(c.kind)));
        let ours = || downloads.languages.iter().filter(|f| self.languages.contains(&f.key()));
        if slots().any(|(_, slot)| downloads::running(slot)) || ours().any(|f| f.running()) {
            let engines = slots().map(|(c, slot)| (slot.as_ref().map_or(0, |d| d.done.load(Ordering::Relaxed)).min(c.size), c.size));
            let (done, total) = engines.chain(ours().map(|f| f.bytes())).fold((0, 0), |sum, n| (sum.0 + n.0, sum.1 + n.1));
            return State::Coming(done, total);
        }
        let engine = slots().find_map(|(_, slot)| slot.as_ref()?.result.lock().unwrap().clone()?.err());
        engine.or_else(|| ours().find_map(|f| f.error())).map_or(State::Done, State::Failed)
    }

    /// The user's Cancel: forgotten, as if never started; what came already stays.
    pub(super) fn cancel(&self, downloads: &mut Downloads) {
        self.engines.iter().for_each(|c| downloads.cancel(c.kind));
        languages::cancel(&self.languages, &mut downloads.languages);
    }
}
