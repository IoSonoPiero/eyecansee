//! More than one window (#130): each window is a process of its own, with the settings it read at
//! its start. Written whole, the last window to save would undo what the others changed (a
//! bookmark added in one window gone when the other closes). So a save writes only the keys this
//! window changed since it read the file or last wrote it; the others keep what the file has now.
//! The read, the merge and the write happen under a lock beside the file, one window at a time.
//! A setting changed in one window reaches the others when they start again; the folder and the
//! size of the window are those of the last window closed (Piero, 7/12).
//! Without the interface.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;

/// What each settings file held for this process: as read at the start, then as last written.
static BASE: Mutex<Vec<(PathBuf, Value)>> = Mutex::new(Vec::new());

/// `values` are what this process now takes `path` to hold.
pub(crate) fn remember(path: &Path, values: Value) {
    let mut base = BASE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match base.iter_mut().find(|(p, _)| p == path) {
        Some((_, v)) => *v = values,
        None => base.push((path.to_path_buf(), values)),
    }
}

/// `keys` taken as changed by this window, so its next save writes them: at exit, the folder and
/// the size of the last window closed are the ones remembered (Piero, 7/12).
pub(crate) fn as_changed(path: &Path, keys: &[&str]) {
    let mut base = BASE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, Value::Object(values))) = base.iter_mut().find(|(p, _)| p == path) {
        for key in keys {
            values.remove(*key);
        }
    }
}

fn base_of(path: &Path) -> Option<Value> {
    let base = BASE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    base.iter().find(|(p, _)| p == path).map(|(_, v)| v.clone())
}

/// The text to write over `path` for the settings `mine`, read and merged with the file as it is
/// now (`merged`); the caller writes it, then calls `remember` with `mine`.
pub(crate) fn text_for(path: &Path, mine: &Value) -> Option<String> {
    serde_json::to_string_pretty(&merged(mine, base_of(path).as_ref(), read(path).as_ref())).ok()
}

/// What `path` holds now, as JSON.
fn read(path: &Path) -> Option<Value> {
    std::fs::read(path).ok().and_then(|b| String::from_utf8(b).ok()).and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
}

/// The value of `key` in `path` now, maybe written by another window since this one read it.
pub(crate) fn now(path: &Path, key: &str) -> Option<Value> {
    read(path)?.get(key).cloned()
}

/// `mine`, but for each key this process has not changed since `base` (same value) the one the
/// file has now, written meanwhile by another window. Keys the file has and `mine` does not (a
/// newer version's, or no longer used) are left out, as a whole write always did.
pub(crate) fn merged(mine: &Value, base: Option<&Value>, disk: Option<&Value>) -> Value {
    let (Value::Object(mine), Some(Value::Object(base)), Some(Value::Object(disk))) = (mine, base, disk) else { return mine.clone() };
    let keys = mine.iter().map(|(key, value)| {
        let theirs = disk.get(key).filter(|_| base.get(key) == Some(value));
        (key.clone(), theirs.unwrap_or(value).clone())
    });
    Value::Object(keys.collect())
}

/// Held while a window reads, merges and writes `path`: `<name>.lock` beside it, locked for this
/// process alone. `None` when it cannot be made: the save goes on without it, as before #130.
pub(crate) fn lock(path: &Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_extension("lock")).ok()?;
    file.lock().ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::merged;

    /// The case of the issue: a bookmark added in one window stays when the other, which did not
    /// touch the bookmarks, saves its size on closing.
    #[test]
    fn only_the_keys_changed_here_are_written() {
        let base = json!({"bookmarks": [], "size": 1, "volume": 50});
        let disk = json!({"bookmarks": ["/a"], "size": 1, "volume": 50});
        let mine = json!({"bookmarks": [], "size": 2, "volume": 50});
        assert_eq!(merged(&mine, Some(&base), Some(&disk)), json!({"bookmarks": ["/a"], "size": 2, "volume": 50}));
    }

    /// The same setting changed in two windows: the last to save wins.
    #[test]
    fn the_same_key_changed_in_both_the_last_wins() {
        let base = json!({"volume": 50});
        let disk = json!({"volume": 10});
        let mine = json!({"volume": 90});
        assert_eq!(merged(&mine, Some(&base), Some(&disk)), json!({"volume": 90}));
    }

    /// No file now, no base, or a file that is not an object: the settings written whole.
    #[test]
    fn written_whole_without_a_file_or_a_base() {
        let mine = json!({"volume": 90, "size": 2});
        let base = json!({"volume": 90, "size": 1});
        assert_eq!(merged(&mine, Some(&base), None), mine);
        assert_eq!(merged(&mine, None, Some(&json!({"volume": 1}))), mine);
        assert_eq!(merged(&mine, Some(&base), Some(&json!([1, 2]))), mine);
    }

    /// A key the file lacks keeps this window's value; one this version does not know is dropped.
    #[test]
    fn missing_and_unknown_keys() {
        let base = json!({"volume": 50, "new": true});
        let disk = json!({"volume": 50, "from_a_newer_version": 1});
        let mine = json!({"volume": 50, "new": true});
        assert_eq!(merged(&mine, Some(&base), Some(&disk)), json!({"volume": 50, "new": true}));
    }
}
