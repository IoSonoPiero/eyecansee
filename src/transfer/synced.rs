//! The names of what a paste made, written to the disk (D16D, 24/12). The content of a file is
//! (`sync_all`, as it is closed), and with it went the name it was made with; the name it gets now
//! once whole (`replace::fresh`) is another change of its folder, which the disk may keep for later:
//! after a power cut, or a stick taken out, the file would be there under its hidden name only.
//! So the folders are written before a move deletes an original, and before a copy says it is done:
//! each once for all the files that came into it since. Written after each file of a move, the folder
//! took as long as a small file: the originals wait for each other a moment and go together
//! (`Leaving`).
//!
//! On Linux. Windows is asked at each rename to write it (`source::rename_free`); a server is not
//! asked for the content either, and a phone writes by itself.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::{Clip, Planned, Progress, failed, last_look, originals};
use crate::source::{Error, NOT_FOUND, Store, name};

/// The most originals that wait to go together, their bytes, and the longest they do: EyeCanSee
/// killed meanwhile leaves no more than these in both places.
const TOGETHER: usize = 50;
const TOGETHER_BYTES: u64 = 64 << 20;
const TOGETHER_FOR: Duration = Duration::from_secs(1);

/// The items of a move copied whole whose originals are still there.
pub(super) struct Leaving<'a> {
    /// Each with what of it was copied.
    items: Vec<(&'a Planned, Vec<String>)>,
    bytes: u64,
    /// Since when they wait.
    last: Instant,
    sides: originals::Sides<'a>,
}

impl<'a> Leaving<'a> {
    pub(super) fn new(sides: originals::Sides<'a>) -> Self {
        Leaving { items: Vec::new(), bytes: 0, last: Instant::now(), sides }
    }

    pub(super) fn add(&mut self, item: &'a Planned, copied: Vec<String>, size: u64) {
        self.items.push((item, copied));
        self.bytes += size;
    }

    /// Whether they go now. Only files wait: a folder is written once for all it holds, and Cancel
    /// stops between two of its files. Nor do they where nothing is written to the disk (`on_disk`).
    pub(super) fn due(&self, to: &Store) -> bool {
        let Some(((src, dest, ..), _)) = self.items.last() else { return false };
        let full = self.items.len() >= TOGETHER || self.bytes >= TOGETHER_BYTES || self.last.elapsed() >= TOGETHER_FOR;
        full || src.is_empty() || src.ends_with('/') || to.gvfs(dest) || to.local_file(dest).is_none()
    }

    /// The new names written to the disk, then each original deleted, its sidecars after it
    /// (`originals::Sides`). What stops one leaves those after it, told as kept.
    pub(super) async fn leave(&mut self, clip: &Clip, to: &Store, p: &Progress, gone: &mut Vec<String>) -> Result<(), Error> {
        let mut items = std::mem::take(&mut self.items).into_iter();
        let mut r = if items.len() == 0 { Ok(()) } else { p.on_disk(to).await };
        if r.is_ok() && items.len() > 0 {
            crate::job_log::on_disk().await;
        }
        if r.is_ok() {
            let copies = items.as_slice().iter().filter(|((src, ..), _)| !src.is_empty()).filter_map(|((_, dest, ..), _)| to.local_file(dest).filter(|_| !to.gvfs(dest)));
            r = still_there(copies.collect()).await;
        }
        p.last.going(items.as_slice().iter().flat_map(|((src, _, _, sides), _)| std::iter::once(src).chain(sides.iter().map(|(s, _, _)| s))).map(String::as_str));
        // On a stick their names are written off the disk once for all of them.
        let r = crate::source::fat_names::together(async {
            while r.is_ok() {
                let Some((item, copied)) = items.next() else { break };
                r = self.one((clip, to), item, &copied, p, gone).await;
            }
            r
        })
        .await;
        let stay = items.map(|((src, ..), copied)| if src.ends_with('/') { copied.iter().filter(|c| !c.ends_with('/')).count() } else { usize::from(!src.is_empty()) });
        p.kept.fetch_add(stay.sum(), Ordering::Relaxed);
        (self.bytes, self.last) = (0, Instant::now());
        r
    }

    async fn one(&mut self, (clip, to): (&Clip, &Store), (src, _, _, sides): &'a Planned, copied: &[String], p: &Progress, gone: &mut Vec<String>) -> Result<(), Error> {
        sides.iter().filter(|(s, _, _)| !failed(s, p)).for_each(|(s, _, _)| self.sides.copied(s));
        if !src.is_empty() {
            let again = self.sides.written_again(&clip.op, src, p).await;
            if !matches!(again, Ok(false)) {
                p.kept.fetch_add(1, Ordering::Relaxed);
                last_look::changed(to, p).await;
                return again.map(|_| ());
            }
            let went = originals::delete(&clip.op, src, copied, p).await;
            let taken_back = last_look::changed(to, p).await;
            if !went? {
                // Its sidecars stay with it: nor do their copies stay there alone.
                for (side, _, _) in sides.iter().filter(|(s, _, _)| taken_back && !src.ends_with('/') && self.sides.only(s)) {
                    last_look::take_back(to, side, p).await;
                }
                return Ok(());
            }
            gone.push(src.clone());
        }
        let r = self.sides.photo_went(&clip.op, src, p).await;
        last_look::changed(to, p).await;
        r
    }
}

/// An error if one of `copies` is not there any more: a disk taken out while their originals waited,
/// its folder made again, empty, on the disk below by a file after them.
async fn still_there(copies: Vec<PathBuf>) -> Result<(), Error> {
    let look = move || match copies.iter().find(|c| c.symlink_metadata().is_err()) {
        Some(gone) => Err((NOT_FOUND, gone.file_name().unwrap_or_default().to_string_lossy().into_owned())),
        None => Ok(()),
    };
    tokio::task::spawn_blocking(look).await.map_err(|e| ("error-detail", e.to_string()))?
}

impl Progress {
    /// Something of the paste is new in `dir`.
    pub(super) fn came_into(&self, dir: String) {
        self.unsynced.lock().unwrap().insert(dir);
    }

    /// Every folder of `to` with something new since the last time, written to the disk.
    pub(super) async fn on_disk(&self, to: &Store) -> Result<(), Error> {
        let dirs = std::mem::take(&mut *self.unsynced.lock().unwrap());
        let dirs: Vec<_> = dirs.into_iter().filter(|d| !to.gvfs(d)).filter_map(|d| to.local_file(&d)).collect();
        if dirs.is_empty() {
            return Ok(());
        }
        let written = tokio::task::spawn_blocking(move || {
            dirs.iter().try_for_each(|dir| {
                #[cfg(test)]
                tests::asked(dir)?;
                crate::source::folder_on_disk(dir).map(drop).map_err(|e| {
                    let own = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    log!("paste: the names in {dir:?} not written to the disk: {e}");
                    ("error-detail", crate::stick::told(dir, format!("sync, context: {{ path: {} }} => {e}", name(&own))))
                })
            })
        });
        written.await.map_err(|e| ("error-detail", e.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Mutex;

    use super::*;
    use crate::transfer::{Clip, run};

    /// The folders written, and those the disk refuses to write.
    static ASKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    static REFUSED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub(super) fn asked(dir: &Path) -> Result<(), Error> {
        ASKED.lock().unwrap().push(dir.to_path_buf());
        match REFUSED.lock().unwrap().iter().any(|r| r == dir) {
            true => Err(("error-detail", "not written, made up".into())),
            false => Ok(()),
        }
    }

    /// Two folders of this computer opened as two places, `a` with three files and `a/f` with two.
    fn folders(what: &str) -> (PathBuf, Store, Store) {
        let dir = std::env::temp_dir().join(format!("eyecansee-synced-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/f")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let dir = dir.canonicalize().unwrap();
        for f in ["a/1.jpg", "a/2.jpg", "a/3.jpg", "a/f/4.jpg", "a/f/5.jpg"] {
            std::fs::write(dir.join(f), f).unwrap();
        }
        let store = |d: &str| Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.join(d).to_str().unwrap())).unwrap());
        (dir.clone(), store("a"), store("b"))
    }

    fn paste(from: &Store, to: &Store, paths: &[&str], cut: bool) -> (Vec<String>, Result<(), Error>) {
        let (gone, r, _) = paste_until(from, to, paths, cut, usize::MAX, |_| {});
        (gone, r)
    }

    /// `paste`, `then` done once `files` files are copied; with its progress.
    fn paste_until(from: &Store, to: &Store, paths: &[&str], cut: bool, files: usize, then: impl FnOnce(&Progress)) -> (Vec<String>, Result<(), Error>, Progress) {
        let clip = Clip { op: from.clone(), base: "test-synced-a://".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
        let p = Progress::default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (gone, r) = rt.block_on(async {
            let choices = HashMap::new();
            let mut pasting = std::pin::pin!(run(&clip, to, "test-synced-b://", "", &choices, &p));
            tokio::select! {
                biased;
                () = async { while p.files.load(Ordering::Relaxed) < files { tokio::task::yield_now().await } } => then(&p),
                r = &mut pasting => return r,
            }
            pasting.await
        });
        (gone, r, p)
    }

    /// The folder `from` renamed to `to` under a paste, as a disk taken out. Windows refuses to rename
    /// a folder ("access denied") while a file below it is open: the one the paste is making right
    /// then, off the thread of the runtime (`replace::fresh`), or one just written that the antivirus
    /// reads. Asked again there, for five seconds at most: the paste does not go on meanwhile, its
    /// thread is here, so a file it left open would still be refused at the end of them.
    fn taken_away(from: &Path, to: &Path) {
        let start = Instant::now();
        loop {
            match std::fs::rename(from, to) {
                Ok(()) => break,
                Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied && start.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => panic!("{from:?} not renamed, asked for {:?}: {e}", start.elapsed()),
            }
        }
    }

    /// `n` more files in `a` of `dir`, their paths there; each holds its name many times over.
    fn more(dir: &Path, n: usize) -> Vec<String> {
        let names: Vec<String> = (0..n).map(|i| format!("m{i:03}.jpg")).collect();
        names.iter().for_each(|f| std::fs::write(dir.join("a").join(f), f.repeat(9000)).unwrap());
        names
    }

    /// Every file of `names` whole in `a` or in `b` of `dir` (`b` may have another name by now), in
    /// both only if told as kept, and gone from `a` only if told so.
    fn nothing_lost(dir: &Path, b: &str, names: &[String], gone: &[String], p: &Progress) {
        let mut both = 0;
        for f in names {
            let [old, new] = ["a", b].map(|d| std::fs::read_to_string(dir.join(d).join(f)).is_ok_and(|t| t == f.repeat(9000)));
            assert!(old || new, "{f} is nowhere");
            assert_eq!(gone.contains(f), !old, "{f}, told as gone or not");
            both += usize::from(old && new);
        }
        assert_eq!(p.kept.load(Ordering::Relaxed), both, "the files told as kept");
    }

    /// A move whose new names cannot be written to the disk stops, and no original goes: a file,
    /// and a folder with all it holds.
    #[test]
    fn d16d_an_original_goes_only_with_the_new_name_on_the_disk() {
        let (dir, from, to) = folders("move");
        for (refused, item, whole) in [("b", "1.jpg", "a/1.jpg"), ("b/f", "f/", "a/f/4.jpg")] {
            REFUSED.lock().unwrap().push(dir.join(refused));
            let (gone, r) = paste(&from, &to, &[item], true);
            REFUSED.lock().unwrap().retain(|r| !r.starts_with(&dir));
            assert!(r.is_err() && gone.is_empty(), "{item}: {r:?} {gone:?}");
            assert_eq!(std::fs::read_to_string(dir.join(whole)).unwrap(), whole, "the original went");
        }
        // The disk writes them: the original goes.
        assert_eq!(paste(&from, &to, &["2.jpg"], true), (vec!["2.jpg".into()], Ok(())));
        assert!(dir.join("b/2.jpg").exists() && !dir.join("a/2.jpg").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A copy writes each folder once, at its end, with the folder a new one was made in.
    #[test]
    fn d16d_a_copy_writes_each_folder_once() {
        let (dir, from, to) = folders("copy");
        assert_eq!(paste(&from, &to, &["1.jpg", "2.jpg", "3.jpg", "f/"], false).1, Ok(()));
        let mut asked: Vec<PathBuf> = ASKED.lock().unwrap().iter().filter(|d| d.starts_with(&dir)).cloned().collect();
        asked.sort();
        assert_eq!(asked, [dir.join("b"), dir.join("b/f")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The originals go in groups, the folder written once for each group.
    #[test]
    fn d16d_the_originals_of_a_move_go_in_groups() {
        let (dir, from, to) = folders("groups");
        let names = more(&dir, 120);
        let (gone, r, p) = paste_until(&from, &to, &names.iter().map(String::as_str).collect::<Vec<_>>(), true, usize::MAX, |_| {});
        assert_eq!((gone.len(), r), (120, Ok(())));
        nothing_lost(&dir, "b", &names, &gone, &p);
        let written = ASKED.lock().unwrap().iter().filter(|d| d.starts_with(&dir)).count();
        assert!((3..60).contains(&written), "the folder written {written} times");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Cancel with originals waiting: those copied whole go, the others stay, none is in two places.
    #[test]
    fn d16d_cancel_halfway_a_group_leaves_no_copy_twice() {
        let (dir, from, to) = folders("cancel");
        let names = more(&dir, 40);
        let (gone, r, p) = paste_until(&from, &to, &names.iter().map(String::as_str).collect::<Vec<_>>(), true, 7, |p| p.cancel.store(true, Ordering::Relaxed));
        assert!(r.is_err() && (7..40).contains(&gone.len()), "{r:?}, {} gone", gone.len());
        assert_eq!(p.kept.load(Ordering::Relaxed), 0);
        nothing_lost(&dir, "b", &names, &gone, &p);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that cannot be read among those of a group: it alone stays.
    #[cfg(unix)]
    #[test]
    fn d16d_an_error_on_a_file_of_a_group_keeps_that_one() {
        crate::test_skip::as_a_user();
        use std::os::unix::fs::PermissionsExt;
        let (dir, from, to) = folders("error");
        let names = more(&dir, 9);
        let mode = |m| std::fs::set_permissions(dir.join("a").join(&names[4]), std::fs::Permissions::from_mode(m)).unwrap();
        mode(0);
        let (gone, r, p) = paste_until(&from, &to, &names.iter().map(String::as_str).collect::<Vec<_>>(), true, usize::MAX, |_| {});
        mode(0o600);
        assert_eq!((gone.len(), r), (8, Ok(())));
        assert_eq!(p.failed.lock().unwrap().len(), 1);
        nothing_lost(&dir, "b", &names, &gone, &p);
        // Nothing of it, under a hidden name either.
        let mut there: Vec<String> = std::fs::read_dir(dir.join("b")).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
        there.sort();
        let others: Vec<&String> = names.iter().filter(|n| **n != names[4]).collect();
        assert_eq!(there.iter().collect::<Vec<_>>(), others);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The disk of the copies taken out with originals waiting (its folder with another name, here):
    /// none goes whose copy is not there, also when a file after them makes the folder again.
    #[test]
    fn d16d_the_disk_gone_halfway_a_group_keeps_the_originals() {
        let (dir, from, to) = folders("gone");
        let names = more(&dir, 40);
        let (b, away) = (dir.join("b"), dir.join("away"));
        let (gone, r, _) = paste_until(&from, &to, &names.iter().map(String::as_str).collect::<Vec<_>>(), true, 7, |_| taken_away(&b, &away));
        assert!(r.is_err() && gone.len() < 40, "{r:?}, {} gone", gone.len());
        for f in &names {
            let whole = |d: &str| std::fs::read_to_string(dir.join(d).join(f)).is_ok_and(|t| t == f.repeat(9000));
            assert!(whole("a") || whole("away"), "{f} is nowhere");
            assert_eq!(gone.contains(f), !whole("a"), "{f}, told as gone or not");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The place of the originals taken out while they wait (its folder with another name, here): all
    /// of it, or the folder of all but the first. None still there is told as gone.
    #[test]
    fn d16d_the_originals_taken_out_halfway_a_group_are_not_told_as_gone() {
        for (folder, first) in [("a", 0), ("a/f", 1)] {
            let (dir, from, to) = folders("from-gone");
            let names = more(&dir, 40);
            let path = |i: usize| if folder == "a" || i < first { names[i].clone() } else { format!("f/{}", names[i]) };
            let paths: Vec<String> = (0..names.len()).map(path).collect();
            for (f, path) in names.iter().zip(&paths) {
                std::fs::rename(dir.join("a").join(f), dir.join("a").join(path)).unwrap();
            }
            let (place, away) = (dir.join(folder), dir.join("away"));
            let (gone, r, p) = paste_until(&from, &to, &paths.iter().map(String::as_str).collect::<Vec<_>>(), true, 7, |_| taken_away(&place, &away));
            assert!(r.is_err() && gone.len() < 40, "{folder}: {r:?}, {} gone", gone.len());
            let mut both = 0;
            for (f, path) in names.iter().zip(&paths) {
                let whole = |file: PathBuf| std::fs::read_to_string(file).is_ok_and(|t| t == f.repeat(9000));
                let old = whole(dir.join("a").join(path)) || whole(away.join(f));
                let new = whole(dir.join("b").join(f));
                assert!(old || new, "{folder}: {f} is nowhere");
                assert_eq!(gone.contains(path), !old, "{folder}: {f}, told as gone or not");
                both += usize::from(old && new);
            }
            assert_eq!(p.kept.load(Ordering::Relaxed), both, "{folder}: the files told as kept");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Files and a folder with one more inside, all waiting for the disk to write three folders: one
    /// refused, none of the originals goes, and all are told as kept.
    #[test]
    fn d16d_one_folder_of_a_group_not_written_keeps_them_all() {
        let (dir, from, to) = folders("folders");
        let names = more(&dir, 3);
        std::fs::create_dir(dir.join("a/f/g")).unwrap();
        std::fs::write(dir.join("a/f/g/6.jpg"), "a/f/g/6.jpg").unwrap();
        let paths: Vec<&str> = names.iter().map(String::as_str).chain(["f/"]).collect();
        REFUSED.lock().unwrap().push(dir.join("b/f/g"));
        let (gone, r, p) = paste_until(&from, &to, &paths, true, usize::MAX, |_| {});
        REFUSED.lock().unwrap().retain(|r| !r.starts_with(&dir));
        assert!(r.is_err() && gone.is_empty(), "{r:?} {gone:?}");
        for f in ["f/4.jpg", "f/5.jpg", "f/g/6.jpg"] {
            assert_eq!(std::fs::read_to_string(dir.join("a").join(f)).unwrap(), format!("a/{f}"));
        }
        assert_eq!(p.kept.load(Ordering::Relaxed), 6);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
