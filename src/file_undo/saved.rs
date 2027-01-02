//! Undo of a save over a file of this computer (the pages of a PDF, `pdf_pages`): the original
//! comes back from the trash where the save sent it, and the version saved goes there in its
//! place. Not when the file changed since, nor when the original is no longer in the trash: then
//! nothing is touched.

use std::sync::Arc;

use super::{Entry, Last, Record, Why, on_disk, stamp, trash_failed, unchanged};
use crate::replaced::{Away, Trash, back_now, bring_back, put_away, there};
use crate::source::{Deletion, Store};

/// What Undo can do after a save of `path` whose original went `away`; `None`: for good. The file
/// saved is looked at now: anything written over it later is not undone.
pub(crate) fn last(op: &Store, base: &str, path: &str, away: Option<Away>) -> Last {
    let Some(to) = on_disk(op, path) else { return Last::Saved("off-undo-save-remote") };
    let (Some(away), Some(stamp)) = (away, stamp(&to)) else { return Last::Saved("off-undo-save-gone") };
    let entry = Entry { from: to.clone(), to, to_path: path.to_string(), from_path: path.to_string(), stamp: Some(stamp), replaced: Some(away), original: None };
    Last::Local(Record { cut: false, saved: true, to: op.clone(), to_base: base.to_string(), from_base: base.to_string(), entries: vec![entry] })
}

/// `how` the version saved goes (`None`: to the trash, as Delete does there).
pub(super) async fn undo(op: &Store, e: &Entry, trash: &Arc<Trash>, how: Option<Deletion>) -> Result<(), Why> {
    let _saving = crate::save_lock::saving(op, vec![e.to_path.clone()]);
    let how = how.unwrap_or_else(|| op.deletion(&e.to_path, false, crate::settings::RemoteDelete::default(), crate::recycle_bin::Check::Keep));
    let (e, trash) = (e.clone(), trash.clone());
    tokio::task::spawn_blocking(move || swap_back(&e, &trash, how)).await.unwrap_or_else(|e| Err(Why::Failed(e.to_string())))
}

/// `trash_failed`, of an error of `put_away`, whose detail is "name\u{1}error".
pub(super) fn refused((id, detail): crate::source::Error) -> Why {
    let why = detail.split_once('\u{1}').map_or(detail.as_str(), |d| d.1).to_string();
    trash_failed((id, why))
}

fn swap_back(e: &Entry, trash: &Trash, how: Deletion) -> Result<(), Why> {
    let Some(original) = &e.replaced else { return Err(Why::Gone) };
    if !unchanged(e) {
        return Err(Why::Changed);
    }
    if !there(original, trash) {
        return Err(Why::Gone);
    }
    // The version saved is never deleted for good.
    if how == Deletion::Permanent {
        return Err(Why::Failed(String::new()));
    }
    let saved = put_away(&e.to, how).map_err(refused)?;
    bring_back(original, trash).map_err(|why| {
        let back = back_now(&saved);
        log!("undo of a save: {:?}: the original does not come back ({why:?}); the version saved: {back:?}", e.to);
        let Err(saved) = back else { return why };
        // The trash read again: `trash` is from before.
        match (there(original, &Trash::read(std::iter::once(original))), saved == Why::InTrash) {
            (true, true) => Why::BothInTrash,
            // The trash may have gone with its disk: then nothing is known of the two.
            (false, false) if crate::stick::lost(&e.to, None) => Why::Failed(crate::stick::GONE.to_string()),
            (false, false) => Why::NoneInTrash,
            _ => Why::OneInTrash,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_undo::{Undoing, undo as undo_all};
    use std::path::{Path, PathBuf};

    /// A folder with the made-up `a.pdf` saved over: the new version in place, the original in the
    /// `.EyeCanSee-trash` of the folder (never the user's trash), and what Undo has.
    fn saved(name: &str) -> (PathBuf, Record) {
        let dir = std::env::temp_dir().join(format!("eyecansee-undo-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), b"%PDF- the original").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let still: crate::replace::Still = Arc::new(|_| Ok(()));
        let away = rt().block_on(crate::replace::replace_pdf(&op, "a.pdf", b"%PDF- saved".to_vec().into(), Deletion::TrashFolder, still)).unwrap();
        assert!(matches!(&away, Some(Away::Folder { held, .. }) if std::fs::read(held).unwrap() == b"%PDF- the original"), "{away:?}");
        let Last::Local(rec) = last(&op, "/", "a.pdf", away) else { panic!("nothing to undo") };
        (dir, rec)
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    fn undo_of(rec: Record) -> (usize, Vec<Why>) {
        let report = rt().block_on(undo_all(rec, Some(Deletion::TrashFolder), Arc::new(Undoing::default())));
        (report.done, report.left.into_iter().map(|(_, why)| why).collect())
    }

    /// The files of the folder and of its trash, with what is in them.
    fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = [dir.to_path_buf(), dir.join(crate::source::TRASH_DIR)]
            .iter()
            .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
            .filter(|e| e.path().is_file())
            .map(|e| (e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(e.path()).unwrap()))
            .collect();
        all.sort();
        all
    }

    /// The original back in its place, the version saved in the trash: nothing is lost.
    #[test]
    fn a_save_undone_swaps_the_two() {
        let (dir, rec) = saved("swap");
        assert_eq!(undo_of(rec), (1, vec![]));
        let now = files(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(now.len(), 2, "{now:?}");
        assert!(now.contains(&("a.pdf".into(), b"%PDF- the original".to_vec())), "{now:?}");
        assert!(now.iter().any(|(n, b)| n.starts_with(".EyeCanSee-trash/a") && b == b"%PDF- saved"), "{now:?}");
    }

    /// Changed since by another program, or the original taken from the trash: nothing is touched.
    #[test]
    fn a_save_changed_since_is_not_undone() {
        for (what, why) in [("changed", Why::Changed), ("removed", Why::Changed), ("emptied", Why::Gone)] {
            let (dir, rec) = saved(what);
            match what {
                "changed" => std::fs::write(dir.join("a.pdf"), b"%PDF- of another program").unwrap(),
                "removed" => std::fs::remove_file(dir.join("a.pdf")).unwrap(),
                _ => std::fs::remove_dir_all(dir.join(crate::source::TRASH_DIR)).unwrap(),
            }
            let before = files(&dir);
            let r = undo_of(rec);
            let after = files(&dir);
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(r, (0, vec![why]), "{what}");
            assert_eq!(before, after, "{what}");
        }
    }

    /// The original does not come back once the version saved has gone (its place taken in that
    /// moment): both are still there.
    #[test]
    fn a_save_whose_original_does_not_come_back_stays() {
        let (dir, rec) = saved("stuck");
        let mut e = rec.entries[0].clone();
        // The original's place is a folder that is not there: the rename back fails.
        if let Some(Away::Folder { place, .. }) = &mut e.replaced {
            *place = dir.join("not-there/a.pdf");
        }
        let r = swap_back(&e, &Trash::default(), Deletion::TrashFolder);
        let now = files(&dir);
        // For good, never: refused with both still there.
        let for_good = swap_back(&e, &Trash::default(), Deletion::Permanent);
        let after = files(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(r, Err(Why::Failed(_))), "{r:?}");
        assert!(now.contains(&("a.pdf".into(), b"%PDF- saved".to_vec())) && now.iter().any(|f| f.1 == b"%PDF- the original"), "{now:?}");
        assert!(matches!(for_good, Err(Why::Failed(_))), "{for_good:?}");
        assert_eq!(now, after);
    }

    /// RIMSOS: a folder takes the place once the version saved has gone, and neither comes back: said
    /// with both in the trash, with only the original or only the version saved there, and with neither
    /// (RIMSOS2: it was said left as it is, or as it was saved).
    #[test]
    fn a_save_whose_versions_stay_in_the_trash_says_so() {
        let (original, version) = (b"%PDF- the original".to_vec(), b"%PDF- saved".to_vec());
        for (what, why, stay) in [("both", Why::BothInTrash, vec![&original, &version]), ("original", Why::OneInTrash, vec![&original]), ("version", Why::OneInTrash, vec![&version]), ("neither", Why::NoneInTrash, vec![])] {
            let (dir, rec) = saved(what);
            let e = rec.entries[0].clone();
            let (taken, Some(Away::Folder { held, .. })) = (e.to.clone(), e.replaced.clone()) else { panic!("not in the trash folder") };
            crate::source::arrived::LATE.lock().unwrap().push((e.to.join("away"), Box::new(move || {
                std::fs::create_dir(taken).unwrap();
                for f in std::fs::read_dir(held.parent().unwrap()).unwrap().map(|f| f.unwrap().path()) {
                    if what == "neither" || what != "both" && (f == held) == (what == "version") {
                        std::fs::remove_file(f).unwrap();
                    }
                }
            })));
            let r = swap_back(&e, &Trash::default(), Deletion::TrashFolder);
            let now = files(&dir);
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(r, Err(why), "{what}");
            assert!(now.len() == stay.len() && stay.iter().all(|v| now.iter().any(|f| f.1 == **v)), "{what}: {now:?}");
        }
    }

    /// A phone, a server, an original deleted for good: Undo is off, and says why, instead of
    /// undoing what was done before the save.
    #[test]
    fn a_save_that_cannot_be_undone_says_why() {
        let op = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        assert!(matches!(last(&op, "/", "a.pdf", None), Last::Saved("off-undo-save-remote")));
        let (dir, rec) = saved("gone");
        assert!(matches!(last(&rec.to, "/", "a.pdf", None), Last::Saved("off-undo-save-gone")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
