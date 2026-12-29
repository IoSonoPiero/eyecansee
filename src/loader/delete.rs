//! The loader's deletions: the check of folders about to be deleted for what the grid does not
//! show, and the items deleted one after the other, each its own way.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

use eframe::egui::Context;

use super::trash_folders::{self, drop_left_trash, trash_contents};
use super::{Loader, Msg, at};
use crate::source::{self, Store};
use crate::thumbcache;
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
/// items end, not after each, which was a listing of the trash for each (audit 28/11, R9).
pub(super) async fn delete_items(op: &Store, base: &str, items: Vec<(String, source::Deletion)>, tx: &Sender<Msg>, ctx: &Context, run: &trash_folders::Run) {
    let mut folders = crate::sidecar_follow::Folders::new();
    let (mut left, mut items, mut sent) = (None, std::collections::VecDeque::from(items), super::delete_together::Sent::default());
    'all: loop {
        sent.next(op, &mut items, &mut folders, run).await;
        let Some((path, how)) = items.pop_front() else { break };
        // Emptying a trash: the folder, if it is there at all, before Android's trashed files of its
        // folder, as something put in the trash meanwhile would go with it. Told after them
        // (`last`): the window leaves the trash then and reads the folder, which between two
        // deletions blocked a phone on Windows for minutes (#437).
        let emptying = source::is_trash(&path);
        let mut missing = false;
        let mut items = vec![path];
        if emptying {
            let (exists, android) = trash_contents(op, &items[0]).await;
            // Counted before any is told: the folder is read again once all are told (AE).
            if !android.is_empty() {
                let _ = tx.send(at(base, Msg::Deleting(android.len())));
            }
            // The names `sidecar_follow` asks for, read now: not after the folder is deleted (#437).
            let parent = source::parent(&items[0]);
            if exists && android.iter().any(|p| !crate::sidecar::names(p).is_empty()) && let Ok(names) = op.names(&parent).await {
                folders.insert(parent, names);
            }
            missing = !exists;
            items.splice(if exists { 1..1 } else { 0..0 }, android);
        }
        let (n, mut last) = (items.len(), None);
        for (i, path) in items.into_iter().enumerate() {
            let trash = source::trash_of(&path);
            if left.as_ref().is_some_and(|t| *t != trash) {
                drop_left_trash(op, base, &mut left, tx).await;
            }
            // What a Restore all read is no longer true (`trash_folders::Run`).
            let mut restoring = run.lock().await;
            let r = if let Some(r) = sent.take(&path) {
                r
            } else if system::stop().load(Ordering::Relaxed) {
                Err(("error-detail", system::STOPPED.to_string()))
            } else if missing && source::is_trash(&path) {
                Ok(())
            } else {
                crate::sidecar_follow::delete(op, &path, how, &mut folders).await
            };
            restoring.clear();
            drop(restoring);
            // The end of an emptying has its own words, as they were (D440).
            let r = if emptying { r } else { crate::stick::undone(op, &path, r).await };
            let (failed, stop) = (r.is_err(), !goes_on(&r));
            if failed {
                // Before the error, as when it was asked after each item.
                drop_left_trash(op, base, &mut left, tx).await;
            } else {
                thumbcache::delete(base, &path);
            }
            let wait = !failed && i + 1 < n && source::is_trash(&path);
            if wait {
                let _ = tx.send(at(base, Msg::Emptied(path.clone())));
            }
            let m = at(base, Msg::Deleted(path, how, r));
            if wait {
                last = Some(m);
            } else {
                let _ = tx.send(m);
            }
            if !failed && !emptying && source::is_trash(&trash) {
                left = Some(trash);
            }
            ctx.request_repaint();
            if stop {
                break 'all;
            }
        }
        if let Some(m) = last {
            let _ = tx.send(m);
        }
    }
    drop_left_trash(op, base, &mut left, tx).await;
    ctx.request_repaint();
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
