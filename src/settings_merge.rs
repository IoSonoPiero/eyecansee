//! More than one window (#130): each window is a process of its own, with the settings it read at
//! its start. Written whole, the last window to save would undo what the others changed (a
//! bookmark added in one window gone when the other closes). So a save writes only the keys this
//! window changed since it read the file or last wrote it; the others keep what the file has now.
//! A list the user makes (the bookmarks, say) changed in both is merged element by element.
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

fn base_of(path: &Path) -> Option<Value> {
    let base = BASE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    base.iter().find(|(p, _)| p == path).map(|(_, v)| v.clone())
}

/// The text to write over `path` for the settings `mine`, read and merged with the file as it is
/// now (`merged`); the caller writes it, then calls `remember` with `mine`. The keys `written` are
/// taken as changed by this window, so they are written: at exit, the folder and the size of the
/// last window closed are the ones remembered (Piero, 7/12).
pub(crate) fn text_for(path: &Path, mine: &Value, written: &[&str]) -> Option<String> {
    let mut base = base_of(path);
    if let Some(Value::Object(values)) = &mut base {
        values.retain(|key, _| !written.contains(&key.as_str()));
    }
    serde_json::to_string_pretty(&merged(mine, base.as_ref(), read(path).as_ref())).ok()
}

/// `text` in place of `path`, whose `lock` the caller holds, with the permissions `path` had: whether it is there.
pub(crate) fn put(path: &Path, text: &str) -> bool {
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let old = path.exists().then_some(path);
    // On the disk before it replaces the old file: after a power cut the renamed file could
    // otherwise be empty on some file systems.
    let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
        let mut f = crate::replace::new_hidden(&tmp, old)?;
        std::io::Write::write_all(&mut f, text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        old.map_or(Ok(()), |old| crate::replace::like_old(&tmp, old))
    });
    match written {
        Ok(()) => std::fs::rename(&tmp, path).is_ok(),
        Err(_) => {
            let _ = std::fs::remove_file(&tmp);
            false
        }
    }
}

/// What `path` holds now, as JSON.
fn read(path: &Path) -> Option<Value> {
    std::fs::read(path).ok().and_then(|b| String::from_utf8(b).ok()).and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
}

/// The value of `key` in `path` now, maybe written by another window since this one read it.
pub(crate) fn now(path: &Path, key: &str) -> Option<Value> {
    read(path)?.get(key).cloned()
}

/// This window took `value` from the file for `key`: from here on that is what it read, so a later
/// save leaves the key to the other windows unless this one changes it.
pub(crate) fn taken(path: &Path, key: &str, value: Value) {
    let mut base = BASE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, Value::Object(values))) = base.iter_mut().find(|(p, _)| p == path) {
        values.insert(key.to_owned(), value);
    }
}

/// `value` written for `key` alone, the rest as the file has it now: for a thread that must not
/// save the window's settings, which may have changed since. What this window read stays as it
/// was, so its next save leaves the key as written here. False when it is not written: no file,
/// or one that is not settings.
pub(crate) fn write_key(path: &Path, key: &str, value: Value) -> bool {
    let _lock = lock(path);
    let Some(Value::Object(mut file)) = read(path) else { return false };
    file.insert(key.to_owned(), value);
    serde_json::to_string_pretty(&file).is_ok_and(|text| put(path, &text))
}

/// `mine`, but for each key this process has not changed since `base` (same value) the one the
/// file has now, written meanwhile by another window; a list the user makes changed in both
/// (`LISTS`) is merged element by element (`list_merged`). Keys the file has and `mine` does not
/// (a newer version's, or no longer used) are left out, as a whole write always did.
pub(crate) fn merged(mine: &Value, base: Option<&Value>, disk: Option<&Value>) -> Value {
    let (Value::Object(mine), Some(Value::Object(base)), Some(Value::Object(disk))) = (mine, base, disk) else { return mine.clone() };
    let keys = mine.iter().map(|(key, value)| {
        let value = match (base.get(key), disk.get(key)) {
            (was, Some(theirs)) if was == Some(value) => theirs.clone(),
            (was, Some(theirs)) if LISTS.contains(&key.as_str()) && was != Some(theirs) => lists_merged(key, was, value, theirs),
            _ => value.clone(),
        };
        (key.clone(), value)
    });
    Value::Object(keys.collect())
}

/// The settings that are lists the user makes, one key each (audit 8/12 A8.1): two windows that
/// each add, remove or move some elements keep both changes, not only the last window's list.
const LISTS: [&str; 8] = ["bookmarks", "meta_hidden", "edit_styles", "edit_colours", "resize_presets", "addons_offered", "network_recent", "network_removed"];

/// What tells an element of the list `key` from the others: a bookmark's address, a size's name,
/// the kind of object of a style; the element itself for a list of names.
fn element_id<'a>(key: &str, element: &'a Value) -> &'a Value {
    let part = match key {
        "bookmarks" => element.get("address"),
        "resize_presets" => element.get("name"),
        "edit_styles" => element.get(0),
        _ => None,
    };
    part.unwrap_or(element)
}

fn find<'a>(key: &str, list: &'a [Value], element: &Value) -> Option<&'a Value> {
    list.iter().find(|e| element_id(key, e) == element_id(key, element))
}

/// `lists_merged` for values that are lists; `null` or none in `base` an empty list (the sizes of
/// Resize before any was changed). Anything else: `mine`, the last window's.
fn lists_merged(key: &str, base: Option<&Value>, mine: &Value, theirs: &Value) -> Value {
    let base = match base {
        Some(Value::Array(base)) => base.as_slice(),
        Some(Value::Null) | None => &[],
        Some(_) => return mine.clone(),
    };
    let (Value::Array(mine_list), Value::Array(theirs_list)) = (mine, theirs) else { return mine.clone() };
    Value::Array(list_merged(key, base, mine_list, theirs_list))
}

/// The list `key` that `mine` and `theirs` both changed from `base`. The order is this window's,
/// unless only the other window moved elements; on it go the other side's changes: its removals,
/// its changed elements (when this window did not change the same one) and its additions, at
/// the end. An element changed or added in both is this window's, the last to save. The colours
/// taken, the newest first and only so many kept: the other side's after the first side's new
/// ones, before the old ones.
fn list_merged(key: &str, base: &[Value], mine: &[Value], theirs: &[Value]) -> Vec<Value> {
    // The elements both have, in `side`'s order and in `base`'s: different if `side` moved some.
    let moved = |side: &[Value]| {
        let kept = |a: &[Value], b: &[Value]| a.iter().filter(|e| find(key, b, e).is_some()).map(|e| element_id(key, e).clone()).collect::<Vec<_>>();
        kept(side, base) != kept(base, side)
    };
    let mine_first = !moved(theirs) || moved(mine);
    let (first, second) = if mine_first { (mine, theirs) } else { (theirs, mine) };
    let mut out = Vec::new();
    for e in first {
        match (find(key, base, e), find(key, second, e)) {
            (Some(_), None) => {}
            (Some(was), Some(other)) if other != was && (!mine_first || e == was) => out.push(other.clone()),
            _ => out.push(e.clone()),
        }
    }
    for e in second.iter().filter(|e| find(key, base, e).is_none()) {
        match out.iter().position(|o| element_id(key, o) == element_id(key, e)) {
            Some(i) if !mine_first => out[i] = e.clone(),
            Some(_) => {}
            None if key == "edit_colours" => {
                let old = out.iter().position(|o| find(key, base, o).is_some()).unwrap_or(out.len());
                out.insert(old, e.clone());
            }
            None => out.push(e.clone()),
        }
    }
    out
}

/// Held while a window reads, merges and writes `path`: `<name>.lock` beside it, locked for this
/// process alone. `None` when it cannot be made: the save goes on without it, as before #130.
pub(crate) fn lock(path: &Path) -> Option<crate::proc_lock::Held> {
    crate::proc_lock::hold(&path.with_extension("lock"))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::merged;

    /// E.52: a settings file its owner had closed to others was open again after the next save.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_file_keeps_its_permissions() {
        use crate::replace::private_tests::linux::{attribute, mode, private};
        let dir = std::env::temp_dir().join(format!("eyecansee-settings-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("settings.json");
        assert!(super::put(&file, "{}"), "the first one, with its folder");
        let own = private(&file);
        assert!(super::put(&file, r#"{"made": "up"}"#));
        let now = (std::fs::read_to_string(&file).unwrap(), (mode(&file), attribute(&file)), std::fs::read_dir(&dir).unwrap().count());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(now, (r#"{"made": "up"}"#.into(), own, 1));
    }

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

    /// Audit 8/12 A8.1: the lists the user makes (bookmarks, closed metadata boxes, the editor's
    /// styles, the sizes of Resize, the add-ons offered), changed in two windows. Each case:
    /// the list as both read it, as this window has it, as the other wrote it, and as written.
    /// `a` to `e` are elements told apart by what each list tells them by; `a2` is `a` changed.
    #[test]
    fn lists_changed_in_two_windows_keep_both_changes() {
        // What the case is, then the list as both read it, here, there, and as written.
        type Case = (&'static str, &'static [&'static str], &'static [&'static str], &'static [&'static str], &'static [&'static str]);
        let cases: [Case; 12] = [
            ("both add", &["a", "b"], &["a", "b", "c"], &["a", "b", "d"], &["a", "b", "c", "d"]),
            ("removed there, added here", &["a", "b", "c"], &["a", "b", "c", "d"], &["a", "c"], &["a", "c", "d"]),
            ("removed here, added there", &["a", "b", "c"], &["a", "c"], &["a", "b", "c", "d"], &["a", "c", "d"]),
            ("both remove", &["a", "b", "c"], &["a", "c"], &["b", "c"], &["c"]),
            ("moved there, added here", &["a", "b", "c"], &["a", "b", "c", "d"], &["c", "a", "b"], &["c", "a", "b", "d"]),
            ("moved here, removed there", &["a", "b", "c"], &["c", "b", "a"], &["a", "b"], &["b", "a"]),
            ("moved in both: this window's order", &["a", "b", "c"], &["c", "b", "a"], &["b", "a", "c", "d"], &["c", "b", "a", "d"]),
            ("the same change in both", &["a"], &["a", "b"], &["a", "b"], &["a", "b"]),
            ("the same element added in both, changed here", &["a"], &["a", "b2"], &["a", "b"], &["a", "b2"]),
            ("changed there, added here", &["a", "b"], &["a", "b", "c"], &["a2", "b"], &["a2", "b", "c"]),
            ("changed in both: this window's", &["a", "b"], &["a2", "b", "c"], &["a3", "b"], &["a2", "b", "c"]),
            ("changed there, removed here", &["a", "b"], &["b", "c"], &["a2", "b"], &["b", "c"]),
        ];
        // How each list writes an element: `id` tells it apart, `v` is what can change.
        type Element = fn(&str, &str) -> Value;
        let lists: [(&str, Element); 5] = [
            ("bookmarks", |id, v| json!({"name": format!("name {v}"), "address": format!("/{id}/")})),
            ("meta_hidden", |id, _| json!(id)),
            ("edit_styles", |id, v| json!([id, {"color": [255, 0, 0], "opacity": version(v) as f32 / 10.0}])),
            ("resize_presets", |id, v| json!({"name": id, "size": {"Long": 1000 + version(v)}})),
            ("addons_offered", |id, _| json!(id)),
        ];
        fn version(v: &str) -> u32 {
            v[1..].parse().unwrap_or(1)
        }
        for (key, element) in lists {
            let list = |names: &[&str]| -> Value {
                names.iter().map(|n| element(&n[..1], n)).collect::<Vec<_>>().into()
            };
            for (case, base, mine, theirs, expected) in cases {
                let other = json!({"volume": 50});
                let with = |l: &[&str]| {
                    let mut v = other.clone();
                    v[key] = list(l);
                    v
                };
                let got = merged(&with(mine), Some(&with(base)), Some(&with(theirs)));
                assert_eq!(got, with(expected), "{key}: {case}");
            }
        }
    }

    /// The colours taken in two windows: the new ones of both before the old ones, which are the
    /// ones to go past the most kept; a list emptied here keeps those taken there.
    #[test]
    fn colours_taken_in_two_windows() {
        let list = |greys: &[u8]| json!({"edit_colours": greys.iter().map(|g| [*g; 3]).collect::<Vec<_>>()});
        let base = list(&[1, 2, 3]);
        // The second: 3 taken again there.
        let cases: [[&[u8]; 3]; 3] = [[&[10, 1, 2], &[21, 20, 1, 2], &[10, 21, 20, 1, 2]], [&[10, 1, 2, 3], &[10, 3, 1, 2], &[10, 3, 1, 2]], [&[], &[20, 1, 2, 3], &[20]]];
        for [mine, theirs, expected] in cases {
            assert_eq!(merged(&list(mine), Some(&base), Some(&list(theirs))), list(expected), "{mine:?} and {theirs:?}");
        }
    }

    /// Unchanged here, or unchanged there: as before, the list changed is the one written whole.
    #[test]
    fn a_list_changed_in_one_window_only() {
        let base = json!({"bookmarks": [{"name": "", "address": "/a/"}]});
        let changed = json!({"bookmarks": [{"name": "", "address": "/b/"}, {"name": "A", "address": "/a/"}]});
        assert_eq!(merged(&base, Some(&base), Some(&changed)), changed);
        assert_eq!(merged(&changed, Some(&base), Some(&base)), changed);
    }

    /// The sizes of Resize start as none (`null`, the first ones): sizes added in two windows
    /// from there are all kept; a window going back to the first ones (`null`) is the last word.
    #[test]
    fn resize_presets_from_the_first_ones() {
        let p = |name: &str| json!({"name": name, "size": {"Long": 1280}});
        let base = json!({"resize_presets": null});
        let mine = json!({"resize_presets": [p("a"), p("b")]});
        let theirs = json!({"resize_presets": [p("a"), p("c")]});
        assert_eq!(merged(&mine, Some(&base), Some(&theirs)), json!({"resize_presets": [p("a"), p("b"), p("c")]}));
        let back = json!({"resize_presets": null});
        assert_eq!(merged(&back, Some(&mine), Some(&theirs)), back);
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
