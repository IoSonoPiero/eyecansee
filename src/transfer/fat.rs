//! A file too large for the disk of arrival (FATQGB, 25/12): FAT holds files up to 4 GiB less a
//! byte, and said no only once they were written, after ten minutes on a stick.

use super::left_out::Fail;
use super::{Progress, Store, name};
use crate::crypt::{FAT_MOST, file_system, holds};

/// Stops the copy of a file of `size` bytes to `dest` of `to` before anything is written, when the
/// disk there cannot hold it (`left_out::not_copied` says what the rest of the paste does then). A
/// place not of this computer, or not known, is tried.
// ponytail: one disk for the whole paste; another one mounted below the folder of arrival is not told apart
pub(super) fn fits(to: &Store, dest: &str, size: u64, p: &Progress) -> Result<(), Fail> {
    #[cfg(test)]
    let size = size * tests::EACH_BYTE.get();
    if size <= FAT_MOST {
        return Ok(());
    }
    let disk = p.disk.get_or_init(|| file_system(to.local_file(dest)?.parent()?));
    if holds(disk.as_deref(), size) {
        return Ok(());
    }
    log!("paste: {dest:?} of {size} bytes not copied: too large for a disk {disk:?}");
    Err(Fail::Stop((crate::fault::TOO_LARGE_HERE, name(dest).to_string())))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::crypt::pretend;
    use crate::fault::TOO_LARGE_HERE;
    use crate::file_undo::{Last, Undoing, seal, undo};
    use crate::source::Error;
    use crate::transfer::{Choice, Clip, run};

    thread_local! {
        /// How many bytes each one of a file pasted on this thread stands for (`folders`): on Windows
        /// files of 4 GiB, even empty, would take all their room on the disk.
        pub(super) static EACH_BYTE: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    }

    /// The length of a file that stands for one of 4 GiB, a byte more than FAT holds.
    const BIG: usize = 4 << 10;

    /// "from/" with two files that stand for 4 GiB and a small one, and "stick/", a FAT disk.
    fn folders(what: &str) -> (PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("eyecansee-fat-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["from", "stick"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        // As OpenDAL makes its root (`on_stick`).
        let dir = dir.canonicalize().unwrap();
        for big in ["big.mp4", "big2.mp4"] {
            std::fs::write(dir.join("from").join(big), [7; BIG]).unwrap();
        }
        EACH_BYTE.set(1 << 20);
        std::fs::write(dir.join("from/small.jpg"), b"small, made up").unwrap();
        pretend::mount(&dir.join("stick"), "vfat");
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        (dir, op)
    }

    /// `paths` pasted into "stick/" as if from another place, so that a move copies, and its undo.
    async fn paste(op: &Store, paths: &[&str], cut: bool, p: &Progress) -> Result<(), Error> {
        let clip = Clip { op: op.clone(), base: "made up".into(), paths: paths.iter().map(|s| s.to_string()).collect(), cut, text: String::new() };
        let choices: HashMap<String, Choice> = paths.iter().map(|s| (s.to_string(), Choice::Replace)).collect();
        let (_, r) = run(&clip, op, "another, made up", "stick/", &choices, p).await;
        seal(&clip, op, "another, made up", p).await;
        r
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// The true limit, of files that are not made: 4 GiB less a byte goes on a FAT disk, 4 GiB does
    /// not, and goes on another disk.
    #[test]
    fn four_gib_is_a_byte_too_many() {
        let (dir, op) = folders("limit");
        EACH_BYTE.set(1);
        let on_stick = |size| fits(&op, "stick/made up.mp4", size, &Progress::default());
        let (under, over) = (on_stick((4 << 30) - 1), on_stick(4 << 30));
        let elsewhere = fits(&op, "from/made up.mp4", 4 << 30, &Progress::default());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(under.is_ok() && elsewhere.is_ok());
        assert!(matches!(over, Err(Fail::Stop((TOO_LARGE_HERE, name))) if name == "made up.mp4"));
    }

    /// Alone, copied or moved, also over a file there: the copy stops with the disk's own error, not
    /// a byte written, nothing new on the stick, the file there and the original as they were.
    #[test]
    fn a_file_too_large_stops_before_a_byte() {
        let (dir, op) = folders("alone");
        let (stick, rt) = (dir.join("stick"), tokio::runtime::Runtime::new().unwrap());
        let mut seen = Vec::new();
        for (cut, there) in [(false, false), (true, false), (false, true), (true, true)] {
            if there {
                std::fs::write(stick.join("big.mp4"), b"there, made up").unwrap();
            }
            let p = Progress::default();
            let r = rt.block_on(paste(&op, &["from/big.mp4"], cut, &p));
            let kept = stick.join("big.mp4").metadata().map_or(0, |m| m.len());
            seen.push((r, p.done.load(Ordering::Relaxed), names(&stick).len(), kept, dir.join("from/big.mp4").exists()));
        }
        let _ = std::fs::remove_dir_all(&dir);
        let stopped = |there, kept| (Err((TOO_LARGE_HERE, "big.mp4".to_string())), 0, there, kept, true);
        assert_eq!(seen, [stopped(0, 0), stopped(0, 0), stopped(1, 14), stopped(1, 14)]);
    }

    /// Moved with another file: that one goes, those too large stay and are named at the end, the
    /// disk asked once. Undo puts back the one that went, and only that.
    #[test]
    fn the_other_files_are_moved_and_undone() {
        let (dir, op) = folders("others");
        let (from, stick, p) = (dir.join("from"), dir.join("stick"), Progress::default());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let r = rt.block_on(paste(&op, &["from/big.mp4", "from/big2.mp4", "from/small.jpg"], true, &p));
        let (moved, asked) = ((names(&from), names(&stick)), pretend::asked(&stick));
        let Some(Last::Local(rec)) = p.undo.get() else { panic!("no undo") };
        let report = rt.block_on(undo(rec.clone(), None, Arc::new(Undoing::default())));
        let back = (names(&from), names(&stick));
        let sizes = ["big.mp4", "big2.mp4", "small.jpg"].map(|n| from.join(n).metadata().map_or(0, |m| m.len()));
        let _ = std::fs::remove_dir_all(&dir);
        let large = |n: &str| (format!("from/{n}"), (TOO_LARGE_HERE, n.to_string()));
        let all = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(r, Ok(()));
        assert_eq!(*p.failed.lock().unwrap(), [large("big.mp4"), large("big2.mp4")]);
        assert_eq!((moved, asked), ((all(&["big.mp4", "big2.mp4"]), all(&["small.jpg"])), 1));
        assert_eq!((report.done, report.left.len()), (1, 0), "{report:?}");
        assert_eq!((back, sizes), ((all(&["big.mp4", "big2.mp4", "small.jpg"]), Vec::new()), [BIG as u64, BIG as u64, 14]));
    }

    /// Four in a row, more than the files not whole that stop a paste (`not_whole`, D346): the disk is
    /// well, so the small one after them is copied, and the end names the four.
    #[test]
    fn many_in_a_row_do_not_stop_the_paste() {
        let (dir, op) = folders("row");
        for big in ["big3.mp4", "big4.mp4"] {
            std::fs::write(dir.join("from").join(big), [7; BIG]).unwrap();
        }
        let p = Progress::default();
        let paths = ["from/big.mp4", "from/big2.mp4", "from/big3.mp4", "from/big4.mp4", "from/small.jpg"];
        let r = tokio::runtime::Runtime::new().unwrap().block_on(paste(&op, &paths, false, &p));
        let there = names(&dir.join("stick"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((r, there), (Ok(()), vec!["small.jpg".to_string()]));
        let i18n = crate::i18n::I18n::new("en");
        let told = crate::transfer_end::transfer_notice(&i18n, false, ["stick", "stick"], &Ok(()), &p).expect("a message");
        assert_eq!(told.title, "Partly copied");
        let all = told.copy.unwrap_or_default();
        assert!(paths[..4].iter().all(|n| all.contains(n)) && all.contains("4 items not copied") && all.contains("too large for this disk"), "{all}");
    }
}
