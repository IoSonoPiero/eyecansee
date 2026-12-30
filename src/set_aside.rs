//! A file of EyeCanSee's own that cannot be read as it should, put aside beside it as `.bad`, so
//! that the next save does not write over what the user wrote. Moved out of `settings.rs` on
//! 2026-12-30.

use std::path::Path;

/// The file of the settings put aside as `.bad`: moved, or with `copy` copied. The line for the
/// log, with `what` is wrong with it, and whether it failed; not when the file is gone (set aside
/// by another window starting now). Never called inside `log!`, which runs nothing with the log
/// off.
pub(crate) fn aside(path: &Path, what: &str, copy: bool) -> (String, bool) {
    let bad = path.with_extension("json.bad");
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
}
