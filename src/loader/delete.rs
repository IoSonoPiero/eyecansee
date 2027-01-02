//! The loader's deletions: the check of folders about to be deleted for what the grid does not
//! show, and the items deleted one after the other, each its own way.

use std::collections::VecDeque;
use std::iter::{empty, once};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

use eframe::egui::Context;

use super::delete_together::Sent;
use super::delete_told::{Told, file};
use super::trash_folders::{self, drop_left_trash, trash_contents};
use super::{Loader, Msg, at};
use crate::sidecar_follow::Folders;
use crate::source::{self, Store};
use crate::trash::system;

impl Loader {
    /// Reads the first level of each folder of `dirs`, about to be deleted, for something the grid
    /// does not show (`Listing::unseen`), in the background; `stop` ends it. The answer comes as
    /// `Msg::Unseen`: the first such name and its folder, or `None`.
    pub fn check_unseen(&self, dirs: Vec<String>, stop: Arc<std::sync::atomic::AtomicBool>) {
        let (op, tx, ctx) = (self.op.clone(), self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let r = first_unseen(&op, &dirs, &stop).await;
            let _ = tx.send(Msg::Unseen(stop, r));
            ctx.request_repaint();
        });
    }

    /// `delete_each`, all the items one way (the tests).
    #[cfg(test)]
    pub fn delete(&self, paths: Vec<String>, how: source::Deletion) {
        self.delete_each(paths.into_iter().map(|p| (p, how)).collect(), Default::default());
    }

    /// Deletes in the background, one item after the other, each its own way (items on different
    /// disks, #432 c; on a phone they share the trash folder being created), files of a FAT stick many at a
    /// time (`delete_together`), stopping at the
    /// first error but a No in Windows' own question (`goes_on`); the thumbnails go too. After `stop` each
    /// item left is told as after that No, and stays.
    pub fn delete_each(&self, items: Vec<(String, source::Deletion)>, stop: Arc<std::sync::atomic::AtomicBool>) {
        let (op, base, tx, ctx, run) = (self.op.clone(), self.base.clone(), self.tx.clone(), self.ctx.clone(), self.restoring.clone());
        self.rt.spawn(system::stopped_by(stop, async move { source::fat_names::together(delete_items(&op, &base, items, &tx, &ctx, &run)).await }));
    }
}

/// The work of `Loader::delete`, item after item. A trash left empty goes; asked once when its
/// items end, not after each, which was a listing of the trash for each (audit 28/11, R9). On a disk that
/// is pulled out the items are told a little later (`delete_told`).
pub(super) async fn delete_items(op: &Store, base: &str, items: Vec<(String, source::Deletion)>, tx: &Sender<Msg>, ctx: &Context, run: &trash_folders::Run) {
    let mut told = Told::new(op, base, tx, items.len() > 1);
    let (mut folders, mut left, mut items, mut sent) = (Folders::new(), None, VecDeque::from(items), Sent::default());
    'all: loop {
        sent.next(op, &mut items, &mut folders, run).await;
        let Some((path, how)) = items.pop_front() else { break };
        let emptying = source::is_trash(&path);
        let (own, missing) = if emptying { emptied(op, base, path, tx, &mut folders).await } else { (vec![path], false) };
        let (n, mut last) = (own.len(), None);
        for (i, path) in own.into_iter().enumerate() {
            let trash = source::trash_of(&path);
            let rest = items.iter().map(|(p, _)| file(p));
            if left.as_ref().is_some_and(|t| *t != trash) {
                if !told.now(once(file(&path)).chain(rest.clone())).await {
                    break 'all;
                }
                drop_left_trash(op, base, &mut left, tx).await;
            }
            let (waits, r) = deleted(op, (&path, how, missing), &mut told, &mut sent, &mut folders, run).await;
            // The end of an emptying has its own words, as they were (D440).
            let r = match r {
                Ok(()) if emptying && waits && i + 1 == n => told.on_disk().await,
                r if emptying => r,
                r => crate::stick::undone(op, &path, r).await,
            };
            if r.is_ok() && !emptying && source::is_trash(&trash) {
                left = Some(trash);
            }
            if r.is_ok() && !emptying && waits {
                if told.later(path, how) && !told.now(rest).await {
                    break 'all;
                }
            } else if r.is_ok() && i + 1 < n && source::is_trash(&path) {
                let _ = tx.send(at(base, Msg::Emptied(path.clone())));
                last = Some(path);
            } else {
                let stop = !goes_on(&r);
                if r.is_err() {
                    // Before the error, as when it was asked after each item.
                    if !told.now(once(file(&path)).chain(rest.clone())).await {
                        break 'all;
                    }
                    drop_left_trash(op, base, &mut left, tx).await;
                }
                told.tell(path, how, r, rest);
                if stop {
                    break 'all;
                }
            }
            ctx.request_repaint();
        }
        if let Some(path) = last {
            told.tell(path, how, Ok(()), empty());
        }
    }
    told.now(empty()).await;
    drop_left_trash(op, base, &mut left, tx).await;
    ctx.request_repaint();
}

/// What goes with the emptying of `trash`, and whether that folder is not there. The folder, if it is there at
/// all, before Android's trashed files of its folder, as something put in the trash meanwhile would go with it. Told
/// after them (`last` of `delete_items`): the window leaves the trash then and reads the folder, which between two
/// deletions blocked a phone on Windows for minutes (#437).
async fn emptied(op: &Store, base: &str, trash: String, tx: &Sender<Msg>, folders: &mut Folders) -> (Vec<String>, bool) {
    let (exists, android) = trash_contents(op, &trash).await;
    // Counted before any is told: the folder is read again once all are told (AE).
    if !android.is_empty() {
        let _ = tx.send(at(base, Msg::Deleting(android.len())));
    }
    // The names `sidecar_follow` asks for, read now: not after the folder is deleted (#437).
    let parent = source::parent(&trash);
    if exists && android.iter().any(|p| !crate::sidecar::names(p).is_empty()) && let Ok(names) = op.names(&parent).await {
        folders.insert(parent, names);
    }
    let mut own = vec![trash];
    own.splice(if exists { 1..1 } else { 0..0 }, android);
    (own, !exists)
}

/// The item `path` deleted as `how` says, or with others before (`sent`); `missing`: the trash emptied is not there.
/// With it, whether it waits for its disk to be told (`Told::waits`).
async fn deleted(op: &Store, (path, how, missing): (&str, source::Deletion, bool), told: &mut Told<'_>, sent: &mut Sent, folders: &mut Folders, run: &trash_folders::Run) -> (bool, Result<(), source::Error>) {
    // What a Restore all read is no longer true (`trash_folders::Run`).
    let mut restoring = run.lock().await;
    let waits = told.waits(path, how).await;
    let r = if let Some(r) = sent.take(path) {
        r
    } else if system::stop().load(Ordering::Relaxed) {
        Err(("error-detail", system::STOPPED.to_string()))
    } else if missing && source::is_trash(path) {
        Ok(())
    } else {
        crate::sidecar_follow::delete(op, path, how, folders).await
    };
    restoring.clear();
    (waits, r)
}

/// Whether a deletion goes on after an item's result `r`: done, or cancelled in Windows' own
/// question (No on a file too big for the Recycle Bin, #432 b: that item stays, the others go).
pub(super) fn goes_on(r: &Result<(), source::Error>) -> bool {
    r.as_ref().map_or_else(|(_, detail)| crate::fault::cancelled(detail), |_| true)
}

/// The first item of the first level of `dirs` that the grid does not show, preferring a visible
/// name to a hidden one: (its name, its folder). One reading per folder.
pub(super) async fn first_unseen(op: &Store, dirs: &[String], stop: &std::sync::atomic::AtomicBool) -> Result<Option<(String, String)>, source::Error> {
    for d in dirs {
        if stop.load(Ordering::Relaxed) {
            return Err(("error-cancelled", String::new()));
        }
        let mut unseen = op.list(d).await?.unseen;
        unseen.sort_by(|a, b| a.starts_with('.').cmp(&b.starts_with('.')).then_with(|| source::natural(a, b)));
        if let Some(n) = unseen.into_iter().next() {
            return Ok(Some((n, d.clone())));
        }
    }
    Ok(None)
}
