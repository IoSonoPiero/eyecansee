//! Thumbnails an older version saved of files now shown otherwise: thrown away once, to be made again.
//! Those of the other files stay.

use rusqlite::Connection;

/// How many of the changes below the cache has had (`user_version` of the database, 0 before any).
/// 1: OpenEXR, Radiance HDR and PFM, which were too dark and cut at white (LN-C5).
const DONE: i64 = 1;

/// By the name alone: one of these under another name keeps its old thumbnail until the file changes.
pub(super) fn redone(conn: &Connection) -> rusqlite::Result<()> {
    let done = || conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0));
    if done()? >= DONE {
        return Ok(());
    }
    // Together, or at the next opening again. Of two windows, the one that waited has nothing left to do.
    conn.execute_batch(&format!(
        "BEGIN IMMEDIATE;
        DELETE FROM thumbs WHERE path LIKE '%.exr' OR path LIKE '%.hdr' OR path LIKE '%.pfm';
        PRAGMA user_version = {DONE};
        COMMIT;"
    ))
    .inspect_err(|_| {
        // Fails when the transaction had not begun.
        let _ = conn.execute_batch("ROLLBACK");
    })
}
