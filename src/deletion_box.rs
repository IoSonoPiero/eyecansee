//! The box of a deletion that copies the files to the trash of a FAT or exFAT stick (`trash::system::by_copy`, D463),
//! which takes a while: the items done of all, and Cancel, as the box of an undo. What is in the trash stays there,
//! the rest in its place. Any other deletion is told by the status bar alone.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::App;
use crate::source::{self, Deletion, Store};

/// Part of `messages::Deleting`.
pub(crate) struct DeletionBox {
    /// In the order they go (`loader::delete`).
    items: Vec<String>,
    /// Cancel.
    pub(crate) stop: Arc<AtomicBool>,
    since: Instant,
}

impl DeletionBox {
    /// Of the deletion of `items` of `op`, which starts now.
    pub(crate) fn of(op: &Store, items: &[(String, Deletion)]) -> Option<Self> {
        let folders: BTreeSet<String> = items.iter().filter(|(_, how)| *how == Deletion::SystemTrash).map(|(p, _)| source::parent(p)).collect();
        let copied = folders.iter().filter_map(|d| op.local_file(d)).any(|d| crate::trash::system::by_copy(&d));
        copied.then(|| Self { items: items.iter().map(|(p, _)| p.clone()).collect(), stop: Arc::default(), since: Instant::now() })
    }
}

impl App {
    /// The box of the deletion under way, in the corner with the copy's.
    pub(crate) fn deletion_window(&mut self, ctx: &egui::Context) {
        if self.deleting.left == 0 {
            self.deleting.shown = None;
        }
        let Some(b) = &self.deleting.shown else { return };
        let wait = Duration::from_secs_f64(crate::file_undo_app::BOX_AFTER).saturating_sub(b.since.elapsed());
        if !wait.is_zero() {
            return ctx.request_repaint_after(wait);
        }
        let total = b.items.len();
        let done = total.saturating_sub(self.deleting.left);
        let current = b.items.get(done).map(|p| source::shown(p)).unwrap_or_default();
        let counts = self.i18n.t_args("undo-counts", &[("n", &done.to_string()), ("total", &total.to_string())]);
        if crate::box_keys::work_box(ctx, &self.i18n, ("delete", "delete-title-trash"), (current, &counts), done as f32 / total.max(1) as f32, b.stop.load(Ordering::Relaxed)) {
            log!("delete: Cancel, {done} of {total} done");
            b.stop.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    use super::*;
    use crate::audit_family_1::{Harness, folder, guard, own_folder};
    use crate::source::fat_names::steps;

    /// The whole app, 70 made-up images of a FAT stick deleted, 32 at a time: the box says how many are done; Cancel while
    /// the second 32 go: the 64 are in the trash, the others in their place and in the grid, nothing said. On an
    /// internal disk no box.
    #[test]
    fn cancel_in_the_box_leaves_the_others() {
        if own_folder("deletion_box::tests::cancel_in_the_box_leaves_the_others") {
            return;
        }
        let names: Vec<String> = (0..70).map(|n| format!("{n:02}.png")).collect();
        let dir = folder("delete-box", &names.iter().map(String::as_str).collect::<Vec<_>>());
        crate::crypt::pretend::mount(&guard(), "vfat");
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 70 && a.listing_pending.is_empty(), "the folder listed");
        let items: Vec<_> = names.iter().map(|n| (format!("{}{n}", h.app.dir), Deletion::SystemTrash)).collect();
        assert!(DeletionBox::of(&h.app.loader.as_ref().unwrap().store(), &items).is_none(), "an internal disk");
        crate::stick::pretend::plug(&guard());
        // The first of the second 32 waits, its copy whole, for the test.
        let files = guard().join("data/Trash/files");
        let (go, wait) = channel::<()>();
        let wait = Mutex::new(wait);
        steps::then(&files.join("32.png"), "named", move || _ = wait.lock().unwrap().recv());
        h.app.start_delete_each(items);
        h.until(|a| a.deleting.left == 38, "the first 32 deleted");
        h.app.deleting.shown.as_mut().unwrap().since -= Duration::from_secs(1);
        h.keep_painted = true;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let words = [h.app.i18n.t("delete-title-trash"), h.app.i18n.t_args("undo-counts", &[("n", "32"), ("total", "70")]), "32.png".into()];
        words.iter().for_each(|w| assert!(h.painted.iter().any(|(t, _)| t == w), "{w:?} not in {:?}", h.painted));
        let no = h.app.i18n.t("delete-no");
        let at = h.painted.iter().find(|(t, _)| *t == no).expect("no Cancel").1.center();
        h.click(at);
        assert!(h.app.deleting.shown.as_ref().unwrap().stop.load(Ordering::Relaxed), "Cancel not pressed");
        go.send(()).unwrap();
        h.until(|a| a.deleting.left == 0 && a.listing_pending.is_empty(), "the deletion over");
        h.frame(Vec::new());
        assert!(h.app.deleting.shown.is_none() && h.app.error.is_none() && h.app.notice.is_none(), "{:?}", h.app.error);
        for (i, n) in names.iter().enumerate() {
            assert_eq!((dir.join(n).exists(), files.join(n).exists()), (i >= 64, i < 64), "{n}");
        }
        assert_eq!(h.app.files().len(), 6);
    }
}
