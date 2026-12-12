//! A turn or a flip of the images of the grid: what the files really are, before the question that
//! counts those changed and those left out. The grid knows only their names: a JPEG called ".heic"
//! was left out as a HEIC (Piero, 12/12/2026, #440). Only the names of formats Save does not write
//! are looked into, by the first bytes of the file, away from the window's thread. Those not read
//! in time, or not at all, count among those to change: `Loader::replace` looks into every file
//! before it writes, and the message at the end names those left out, with why.

use eframe::egui;
use futures_util::StreamExt;

use crate::source::Store;
use crate::transform::Op;
use crate::{App, encode, loader};

/// Files looked into at the same time. Measured on 12/12/2026, 100 files on an SFTP server: 1.3 s,
/// one at a time 9.9 s; 2000 on this computer: 56 ms.
const AT_ONCE: usize = 16;

/// The question waits no longer than this (Piero, 12/12/2026): hundreds of photos on a phone or a
/// server take longer.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// A turn asked whose files are being looked into: given up when another is asked, or dropped.
pub(crate) struct Look {
    number: u64,
    paths: Vec<String>,
    op: Op,
    /// What was open and chosen then: the question is not asked over anything else.
    over: Over,
    task: tokio::task::AbortHandle,
}

/// The place, the folder and the files chosen in the grid.
type Over = (String, String, Vec<String>);

impl Drop for Look {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl App {
    /// The question of a turn of `paths` (`batch_turn_window`), once it is known what those with
    /// the name of a format Save does not write are; at once when there are none.
    pub(crate) fn ask_batch_turn(&mut self, ctx: &egui::Context, paths: Vec<String>, op: Op) {
        self.turn_look = None;
        let unknown: Vec<String> = paths.iter().filter(|p| crate::decode::is_image(p) && !encode::saves_back(p)).cloned().collect();
        let Some(loader) = self.loader.as_ref().filter(|_| !unknown.is_empty()) else {
            self.batch_turn = Some((paths, op));
            return;
        };
        let (store, tx, ctx, number) = (loader.store(), self.tx.clone(), ctx.clone(), crate::convert::ask());
        let task = self.rt.spawn(async move {
            let _ = tx.send(loader::Msg::TurnLooked(number, real_names(&store, unknown, LIMIT).await));
            ctx.request_repaint();
        });
        self.turn_look = Some(Look { number, paths, op, over: self.turn_over(), task: task.abort_handle() });
    }

    /// Whether a turn of `path` may be saved over it, as far as is known: not the image found to
    /// be of a format Save does not write. One not looked into yet may.
    pub(crate) fn may_turn(&self, path: &str, op: Op) -> bool {
        let known = self.real_names.contains_key(path);
        encode::saves_back(self.real_name(path)) || crate::video_turn::turned_by(path, op) || (!known && crate::decode::is_image(path))
    }

    fn turn_over(&self) -> Over {
        (self.base.clone(), self.dir.clone(), self.grid_items(None))
    }

    /// The files of the turn `number` looked into. The question, unless something else was opened
    /// or chosen meanwhile, or another window asks something.
    pub(crate) fn on_turn_looked(&mut self, number: u64, names: Vec<(String, String)>) {
        let Some(look) = self.turn_look.take_if(|l| l.number == number) else { return };
        if self.viewing.is_some() || self.answering() || look.over != self.turn_over() {
            log!("turn of {} images dropped: something else chosen meanwhile", look.paths.len());
            return;
        }
        // What was known of them before is not read again: their names alone say nothing.
        for path in look.paths.iter().filter(|p| !encode::saves_back(p)) {
            self.real_names.remove(path);
        }
        self.real_names.extend(names);
        self.batch_turn = Some((look.paths.clone(), look.op));
    }
}

/// `inside::real_name` of those of `paths` read from `store` within `limit`.
async fn real_names(store: &Store, paths: Vec<String>, limit: std::time::Duration) -> Vec<(String, String)> {
    // Each in a task of its own: given up, what was asked to a phone or a server still ends.
    let name = |path: String| {
        let store = store.clone();
        let read = tokio::spawn(async move {
            let head = crate::inside::head(&store, &path).await.ok()?;
            let real = crate::inside::real_name(&head, &path).into_owned();
            Some((path, real))
        });
        async move { read.await.ok().flatten() }
    };
    let mut read = std::pin::pin!(futures_util::stream::iter(paths).map(name).buffer_unordered(AT_ONCE));
    let mut names = Vec::new();
    let _ = tokio::time::timeout(limit, async {
        while let Some(name) = read.next().await {
            names.extend(name);
        }
    })
    .await;
    names
}

#[cfg(test)]
mod tests;
