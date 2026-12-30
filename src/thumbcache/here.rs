//! What the cache keeps of the files of this computer, whatever the place they were seen from: the same
//! folder can be reached by several paths, its own, a link's, that of a share.

use std::collections::HashSet;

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

/// The files of this computer that the cache keeps something of, by their whole paths, as `erase` takes
/// them from the source "".
pub(crate) fn kept() -> Vec<File> {
    let rows = open().and_then(|conn| rows(&conn)).unwrap_or_default();
    rows.into_iter().map(|(source, f)| File { path: source + &f.path, ..f }).collect()
}
