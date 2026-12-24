//! The names of what a paste made, written to the disk (D16D, 24/12). The content of a file is
//! (`sync_all`, as it is closed), and with it went the name it was made with; the name it gets now
//! once whole (`replace::fresh`) is another change of its folder, which the disk may keep for later:
//! after a power cut, or a stick taken out, the file would be there under its hidden name only.
//! So the folders are written before a move deletes an original, and before a copy says it is done:
//! each once for all the files that came into it since.
//!
//! On Linux. Windows is asked at each rename to write it (`source::rename_free`); a server is not
//! asked for the content either, and a phone writes by itself.

use super::Progress;
use crate::source::{Error, Store, name};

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
                crate::source::folder_on_disk(dir).map_err(|e| {
                    let own = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    log!("paste: the names in {dir:?} not written to the disk: {e}");
                    ("error-detail", format!("sync, context: {{ path: {} }} => {e}", name(&own)))
                })
            })
        });
        written.await.map_err(|e| ("error-detail", e.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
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
        let clip = Clip { op: from.clone(), base: "test-synced-a://".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
        tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, to, "test-synced-b://", "", &HashMap::new(), &Progress::default()))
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
}
