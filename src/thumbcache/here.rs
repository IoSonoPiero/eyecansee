//! What the cache keeps of the files of this computer, whatever the place they were seen from: the same
//! folder can be reached by several paths, its own, a link's, that of a share.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::{File, forget_row, open};

/// `forget_row` of what is kept of the files `seen` (`path`: the name alone) in any folder of this computer:
/// a folder reached through a link, or a share by its letter, has another path for the same files.
pub(super) fn forget_twins(conn: &Connection, seen: &[File]) -> rusqlite::Result<usize> {
    if seen.is_empty() {
        return Ok(0);
    }
    let seen: HashSet<(&str, u64, &str)> = seen.iter().map(|f| (f.path.as_str(), f.size, f.modified.as_str())).collect();
    let twins = rows(conn)?.into_iter().filter(|(_, f)| seen.contains(&(crate::source::name(&f.path), f.size, f.modified.as_str())));
    twins.map(|(source, f)| forget_row(conn, &source, &f.path)).sum()
}

/// The source and the file of each row of a file of this computer.
fn rows(conn: &Connection) -> rusqlite::Result<Vec<(String, File)>> {
    let own = "path, size, modified FROM";
    let mut all = conn.prepare(&format!("SELECT source, {own} thumbs UNION SELECT source, {own} meta UNION SELECT source, {own} info"))?;
    let rows = all.query_map([], |r| Ok((r.get::<_, String>(0)?, File { path: r.get(1)?, size: r.get::<_, i64>(2)? as u64, modified: r.get(3)? })))?;
    rows.filter(|r| r.as_ref().map_or(true, |(source, _)| !source.is_empty() && !source.contains("://"))).collect()
}

/// The rows of the files `files` as they were when seen by another path of their folder, whatever their
/// size and date then (one changed since: R15.4), as `erase` takes them in `seen`: each with the file of
/// `files` it is of. To ask while they are still there. It asks the disk where the folder of each row of those
/// names leads, and of a share, whose folders lead nowhere else, whether the file there is the same: one that
/// does not answer keeps it waiting.
pub(crate) fn other_versions(files: &[PathBuf]) -> Vec<(PathBuf, File)> {
    let mut real: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
    let mut of = |dir: &Path| real.entry(dir.into()).or_insert_with(|| dir.canonicalize().ok()).clone();
    let mut names: HashMap<String, Vec<(PathBuf, &PathBuf)>> = HashMap::new();
    for file in files {
        if let (Some(name), Some(dir)) = (file.file_name(), file.parent().and_then(&mut of)) {
            names.entry(name.to_string_lossy().into_owned()).or_default().push((dir, file));
        }
    }
    let mut found = Vec::new();
    for f in kept() {
        let name = crate::source::name(&f.path);
        let Some(ours) = names.get(name) else { continue };
        let dir = Path::new(&f.path).parent().and_then(&mut of);
        found.extend(ours.iter().filter(|(theirs, file)| dir.as_ref() == Some(theirs) || same_file(Path::new(&f.path), file)).map(|(_, file)| (file.to_path_buf(), File { path: name.into(), ..f.clone() })));
    }
    found
}

/// Whether the file now at `seen` is `ours` seen by another path (CACRET): as long and of the same date, which
/// a share may give cut short (FAT to two seconds). A copy of it is taken for it too: its row is made again.
fn same_file(seen: &Path, ours: &Path) -> bool {
    let of = |path: &Path| path.metadata().ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    let (Some((len, date)), Some((our_len, our_date))) = (of(seen), of(ours)) else { return false };
    len == our_len && date.duration_since(our_date).unwrap_or_else(|e| e.duration()) <= std::time::Duration::from_secs(2)
}

/// The files of this computer that the cache keeps something of, by their whole paths, as `erase` takes
/// them from the source "".
pub(crate) fn kept() -> Vec<File> {
    let rows = open().and_then(|conn| rows(&conn)).unwrap_or_default();
    rows.into_iter().map(|(source, f)| File { path: source + &f.path, ..f }).collect()
}
