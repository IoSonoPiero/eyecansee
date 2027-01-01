//! A file of EyeCanSee's own that cannot be read as it should, put aside beside it as `.bad`, so
//! that the next save does not write over what the user wrote. Moved out of `settings.rs` on
//! 2026-12-30.

use std::path::{Path, PathBuf};

/// Where `path` is put aside: `.bad`, or `.bad.2` and on beside those put aside before, never in the
/// place of one with other bytes in it.
pub(crate) fn beside(path: &Path) -> PathBuf {
    let text = std::fs::read(path).ok();
    let mut n = 1;
    loop {
        let bad = path.with_extension(if n == 1 { "json.bad".to_string() } else { format!("json.bad.{n}") });
        if !bad.is_file() || (text.is_some() && std::fs::read(&bad).ok() == text) {
            return bad;
        }
        n += 1;
    }
}

/// The file of the settings put aside (`beside`): moved, or with `copy` copied. The line for the
/// log, with `what` is wrong with it, and whether it failed; not when the file is gone (set aside
/// by another window starting now). Never called inside `log!`, which runs nothing with the log
/// off.
pub(crate) fn aside(path: &Path, what: &str, copy: bool) -> (String, bool) {
    let bad = beside(path);
    let done = if copy { std::fs::copy(path, &bad).map(|_| ()) } else { std::fs::rename(path, &bad) };
    let how = if copy { "copied" } else { "set" };
    match done {
        Ok(()) => (format!("settings: {path:?} {what}, {how} aside"), false),
        Err(e) => (format!("settings: {path:?} {what}, not {how} aside: {e}"), e.kind() != std::io::ErrorKind::NotFound),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log says that the file was not put aside, with why: "set aside" was written before
    /// trying. A folder with the name of the copy is in the way, on any system.
    #[test]
    fn the_log_tells_a_file_not_set_aside() {
        let dir = std::env::temp_dir().join(format!("eyecansee-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let bad = path.with_extension("json.bad");
        let said = |copy: bool| {
            std::fs::write(&path, "{ not json").unwrap();
            aside(&path, "is not JSON", copy)
        };
        let done = [said(true), said(false)];
        // Set aside by another window meanwhile: nothing left to write over.
        let gone = aside(&path, "is not JSON", false).1;
        std::fs::remove_file(&bad).unwrap();
        std::fs::create_dir(&bad).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        let why = [std::fs::copy(&path, &bad).unwrap_err(), std::fs::rename(&path, &bad).unwrap_err()];
        let not_done = [said(true), said(false)];
        let left = path.exists();
        std::fs::remove_dir_all(&dir).unwrap();
        let start = format!("settings: {path:?} is not JSON,");
        assert_eq!(done, [(format!("{start} copied aside"), false), (format!("{start} set aside"), false)]);
        assert_eq!(not_done, [(format!("{start} not copied aside: {}", why[0]), true), (format!("{start} not set aside: {}", why[1]), true)]);
        assert!(left && !gone);
    }

    /// Audit 30/12 E.13: a second file put aside stays beside the first, which it replaced; the same one read again at
    /// each start (copied, the file left in use) has one copy.
    #[test]
    fn a_second_file_does_not_replace_the_first() {
        let dir = std::env::temp_dir().join(format!("eyecansee-aside-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        for (text, copy) in [("made up 1", true), ("made up 1", true), ("made up 2", false), ("made up 3", true), ("made up 3", false)] {
            std::fs::write(&path, text).unwrap();
            assert!(!aside(&path, "is not JSON", copy).1);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| (e.file_name().into_string().unwrap(), std::fs::read_to_string(e.path()).unwrap())).collect();
        kept.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        let kept: Vec<(&str, &str)> = kept.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        assert_eq!(kept, [("settings.json.bad", "made up 1"), ("settings.json.bad.2", "made up 2"), ("settings.json.bad.3", "made up 3")]);
    }
}
