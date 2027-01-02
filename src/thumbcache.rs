//! Thumbnails saved to disk in an SQLite database, so reopening a folder does not regenerate them.
//! Linux: `$XDG_CACHE_HOME/eyecansee/thumbs.db` (usually `~/.cache/...`),
//! Windows: `%LOCALAPPDATA%\eyecansee\thumbs.db`.
//! One row per (source, path) with the file's size and modification date: if the image
//! changes, the row no longer matches and the thumbnail is regenerated.
//! Database separate from the future edit catalogue: this one can be thrown away, that one cannot.
//!
//! Reads: one connection per thread (WAL, in parallel). Writes: a single thread, in batches.

mod here;
mod redone;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::cell::RefCell;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use image::{DynamicImage, ImageFormat};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};

use crate::source::File;
pub(crate) use here::{kept, other_versions};

/// The thumbnail folder inside the cache folder `base`.
pub(crate) fn dir_in(base: &std::path::Path) -> PathBuf {
    base.join(crate::test_copy::NAME)
}

/// Tests: on a copy of the test program, the folder whose cache it shares with its test, as two
/// windows do.
#[cfg(test)]
pub(crate) const TEST_CACHE: &str = "EYECANSEE_TEST_CACHE";

/// Tests: set on a copy of the test program that stands for the private test copy (`test_copy`), whose cache is another
/// folder beside the one of the published app.
#[cfg(test)]
pub(crate) const TEST_OTHER_COPY: &str = "EYECANSEE_TEST_OTHER_COPY";

/// The app's cache folder (`~/.cache/eyecansee`, `%LOCALAPPDATA%\eyecansee`, the test copy's own),
/// made if missing: the thumbnails, and the copies of the files opened from phones and servers
/// (`open_copy`).
pub(crate) fn cache_dir() -> Option<&'static PathBuf> {
    #[cfg(test)]
    crate::test_folders::tidy();
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        // Tests never open the user's cache: one of their own for each run of the test binary.
        // Opening the user's wrote its WAL at every `cargo test`, and a test saved a row there
        // (2026-11-21). ponytail: left in the temporary folder, which the system clears.
        let base = if cfg!(test) {
            // `TEST_CACHE`.
            std::env::var_os("EYECANSEE_TEST_CACHE").map(PathBuf::from).or_else(|| Some(std::env::temp_dir().join(format!("eyecansee-test-cache-{}", std::process::id()))))
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::home_dir().map(|h| h.join(".cache")))
        };
        #[cfg(test)]
        if std::env::var_os(TEST_OTHER_COPY).is_some() {
            return made(base?.join("the other copy"));
        }
        made(dir_in(&base?))
    })
    .as_ref()
}

/// `cache_dir` of the published app, for its test copy too, which may run beside it: what both must see (DUECOPIE).
pub(crate) fn common_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| made(cache_dir()?.with_file_name("eyecansee"))).as_ref()
}

/// `dir`, made if missing, for the user only (audit 30/12 N43.2): on Linux the folder that holds it may be
/// open to all.
fn made(dir: PathBuf) -> Option<PathBuf> {
    let mut new = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut new, 0o700);
    new.recursive(true).create(&dir).ok()?;
    // One made before.
    crate::open_copy::private(&dir);
    Some(dir)
}

/// The cache file `path`, and those SQLite makes beside it with its permissions, for the user only: before
/// anything is in it, or as an older version left them.
#[cfg(unix)]
fn for_its_user(path: &std::path::Path) {
    // There already, most times.
    let _ = crate::temp_file::new_private(path);
    for end in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_os_string();
        file.push(end);
        let _ = std::fs::set_permissions(file, std::os::unix::fs::PermissionsExt::from_mode(0o600));
    }
}

fn db_path() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| cache_dir().map(|d| d.join("thumbs.db"))).as_ref()
}

/// Size `thumbs.db-wal` is brought back to after a checkpoint: above the about 4 MB (1000 pages)
/// at which SQLite copies it into the file, so ordinary writes are not slowed. Without it the
/// WAL stays as big as the largest write ever made, across sessions, since the app never closes
/// the cache.
const WAL_LIMIT: i64 = 8 * 1024 * 1024;

fn open() -> rusqlite::Result<Connection> {
    open_at(db_path().ok_or(rusqlite::Error::InvalidQuery)?)
}

/// One opening of the cache at a time in the app: the first, on a new file, turns it to WAL and
/// makes its tables alone. Opened at the same moment by the loader's threads (the first folder
/// of a session), the step to WAL answered "database is locked" to some (MIN, 16/12).
static OPENING: Mutex<()> = Mutex::new(());

/// How long an opening tries a step answered busy again (another copy of the program opening the
/// same file): SQLite answers the step to WAL at once, without the wait of `busy_timeout`.
const BUSY_FOR: Duration = Duration::from_secs(5);

/// The cache file at `path`, as the app keeps it (WAL).
fn open_at(path: &std::path::Path) -> rusqlite::Result<Connection> {
    let _one = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    #[cfg(unix)]
    for_its_user(path);
    let conn = Connection::open(path)?;
    conn.busy_timeout(BUSY_FOR)?;
    let start = Instant::now();
    loop {
        match set_up(&conn) {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) && start.elapsed() < BUSY_FOR => std::thread::sleep(Duration::from_millis(20)),
            done => return done.map(|()| conn),
        }
    }
}

/// WAL, its limits and the tables: each step can be done again.
fn set_up(conn: &Connection) -> rusqlite::Result<()> {
    #[cfg(test)]
    Busy::now()?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "journal_size_limit", WAL_LIMIT)?;
    create(conn)
}

/// How long after a failed opening the cache is not tried again: one that cannot be opened (a
/// full disk, a folder without rights) is not tried, nor said in the log, at every thumbnail.
const OPEN_AGAIN_AFTER: Duration = Duration::from_secs(5);

/// The writer's channel, or a reader, opened at first use. An opening failed is said in the log
/// and tried again `OPEN_AGAIN_AFTER` later: kept failed, that thread (or, for the writer, the
/// whole session) stayed without the cache (MIN, 16/12).
struct Opened<T> {
    value: Option<T>,
    failed: Option<Instant>,
}

impl<T> Opened<T> {
    const fn new() -> Self {
        Opened { value: None, failed: None }
    }

    fn get<E: std::fmt::Display>(&mut self, what: &str, open: impl FnOnce() -> Result<T, E>) -> Option<&T> {
        if self.value.is_none() && self.failed.is_none_or(|at| at.elapsed() >= OPEN_AGAIN_AFTER) {
            match open() {
                Ok(value) => (self.value, self.failed) = (Some(value), None),
                Err(e) => {
                    log!("thumbnail cache: the {what} not opened, tried again in {OPEN_AGAIN_AFTER:?}: {e}");
                    self.failed = Some(Instant::now());
                }
            }
        }
        self.value.as_ref()
    }
}

fn create(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS thumbs (
            source TEXT NOT NULL,
            path TEXT NOT NULL,
            size INTEGER NOT NULL,
            modified TEXT NOT NULL,
            accessed INTEGER NOT NULL,
            data BLOB NOT NULL,
            PRIMARY KEY (source, path)
        );
        CREATE TABLE IF NOT EXISTS meta (
            source TEXT NOT NULL,
            path TEXT NOT NULL,
            size INTEGER NOT NULL,
            modified TEXT NOT NULL,
            data TEXT NOT NULL,
            PRIMARY KEY (source, path)
        );
        CREATE TABLE IF NOT EXISTS info (
            source TEXT NOT NULL,
            path TEXT NOT NULL,
            size INTEGER NOT NULL,
            modified TEXT NOT NULL,
            data TEXT NOT NULL,
            PRIMARY KEY (source, path)
        );
        CREATE TABLE IF NOT EXISTS trim_limit (
            id INTEGER PRIMARY KEY CHECK (id = 0),
            bytes INTEGER NOT NULL
        );",
    )?;
    redone::redone(conn)
}

/// Keeps the most recently used thumbnails as long as the total fits in `limit` bytes.
/// Over its limit, the cache is cut to this share of it: room for a while before the next cut,
/// so that it is not cut, a row or two each time, at every maintenance (audit 2.27).
const TRIM_TO_PERCENT: u64 = 90;

/// The share of the file free (in pages) past which a cut gives the space back to the disk
/// (VACUUM, which writes the whole file again); below it the free pages are reused. It still
/// covers the same limit at every start, and a limit lowered while none was kept (`lowered`).
const VACUUM_FREE_PERCENT: i64 = 25;

/// Over `limit` bytes of thumbnails, the least recently used go down to `TRIM_TO_PERCENT` of it.
fn trim_rows(conn: &Connection, limit: u64) -> rusqlite::Result<usize> {
    let total: i64 = conn.query_row("SELECT coalesce(sum(length(data)), 0) FROM thumbs", [], |r| r.get(0))?;
    if total as u64 <= limit {
        return Ok(0);
    }
    conn.execute(
        "DELETE FROM thumbs WHERE rowid IN (
            SELECT rowid FROM (
                SELECT rowid, SUM(length(data)) OVER (ORDER BY accessed DESC, rowid) AS total
                FROM thumbs
            ) WHERE total > ?1
        )",
        [(limit.saturating_mul(TRIM_TO_PERCENT) / 100) as i64],
    )
}

/// Is so much of the file free that it is worth giving back (`VACUUM_FREE_PERCENT`)?
fn mostly_free(conn: &Connection) -> bool {
    let pragma = |name: &str| conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0)).unwrap_or(0);
    pragma("freelist_count") * 100 > pragma("page_count") * VACUUM_FREE_PERCENT
}

/// The limit of the last cut is kept in the file: is `limit` lower than it? Then the file goes
/// under the new limit at once, even when lowered a little (Q25), but not when it is the same
/// at every start (audit 2.27).
fn lowered(conn: &Connection, limit: u64) -> rusqlite::Result<bool> {
    let before: Option<i64> = conn.query_row("SELECT bytes FROM trim_limit", [], |r| r.get(0)).optional()?;
    conn.execute("INSERT OR REPLACE INTO trim_limit (id, bytes) VALUES (0, ?1)", [limit as i64])?;
    Ok(before.is_some_and(|b| (b as u64) > limit))
}

/// Is the file over `limit` with free pages that a VACUUM would give back?
fn over_with_free(conn: &Connection, limit: u64) -> bool {
    let pragma = |name: &str| conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0)).unwrap_or(0);
    pragma("freelist_count") > 0 && (pragma("page_count") * pragma("page_size")) as u64 > limit
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

enum Write {
    Save { source: String, file: File, data: Vec<u8> },
    /// The metadata panel of a file (`meta::Meta::to_json`), with the same key as its thumbnail.
    SaveMeta { source: String, file: File, json: String },
    /// What the file says of itself for the line under its thumbnail (`thumb_details::Info`),
    /// with the same key as its thumbnail. A cache made before has no such rows: they are read
    /// from the file when wanted.
    SaveInfo { source: String, file: File, json: String },
    Touch { source: String, path: String },
    /// A file's rows saved under the date key `from` now under `to` (#335).
    Rekey { source: String, path: String, from: String, to: String },
    Delete { source: String, path: String },
    Trim { limit: u64 },
    /// Everything deleted, then `done` is called with the line for the log.
    Purge { done: Purged },
    /// Deleted like `Delete`, then `done` is called once they are committed.
    Forget { source: String, paths: Vec<String>, done: Box<dyn FnOnce() + Send> },
    /// Deleted like `Delete`, and no bytes of them left in the cache file; then `done` is called,
    /// with whether it went so. `seen`: see `erase`.
    Erase { source: String, paths: Vec<String>, seen: Vec<File>, done: Erased },
}

/// What waits for an erase.
type Erased = Box<dyn FnOnce(bool) + Send>;

/// What waits for a purge: it gets the line for the log.
type Purged = Box<dyn FnOnce(String) + Send>;

/// Channel to the writer thread, started on first use; one only, as the lock is held until it is.
fn writer() -> Option<Sender<Write>> {
    static TX: Mutex<Opened<Sender<Write>>> = Mutex::new(Opened::new());
    let mut tx = TX.lock().unwrap_or_else(PoisonError::into_inner);
    tx.get("writer", || {
        let conn = open().map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        std::thread::Builder::new().name("thumbcache".into()).spawn(move || write_loop(conn, rx)).map_err(|e| e.to_string())?;
        Ok::<_, String>(tx)
    })
    .cloned()
}

#[cfg(test)]
thread_local! {
    /// VACUUMs of the writer (`write_loop`) on this thread: each writes the whole file again.
    static VACUUMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Everything that arrived in the meantime goes into a single transaction.
// ponytail: writes still queued when the app closes are lost; they are regenerated on the next opening
fn write_loop(mut conn: Connection, rx: Receiver<Write>) {
    while let Ok(first) = rx.recv() {
        let Ok(tx) = conn.transaction() else { continue };
        let (mut trimmed, mut emptied, mut shrink_to, mut forgot) = (0, false, None, false);
        let mut done = Vec::new();
        let mut purges: Vec<(Purged, rusqlite::Result<usize>)> = Vec::new();
        let mut erases: Vec<(Erased, bool)> = Vec::new();
        for w in std::iter::once(first).chain(rx.try_iter()) {
            let _ = match w {
                Write::Save { source, file, data } => tx.execute(
                    "INSERT OR REPLACE INTO thumbs (source, path, size, modified, accessed, data)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![source, file.path, file.size as i64, file.modified, now(), data],
                ),
                Write::SaveMeta { source, file, json } => tx.execute(
                    "INSERT OR REPLACE INTO meta (source, path, size, modified, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![source, file.path, file.size as i64, file.modified, json],
                ),
                Write::SaveInfo { source, file, json } => tx.execute(
                    "INSERT OR REPLACE INTO info (source, path, size, modified, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![source, file.path, file.size as i64, file.modified, json],
                ),
                // At most one write a day per thumbnail: enough to evict the oldest ones.
                Write::Touch { source, path } => tx.execute(
                    "UPDATE thumbs SET accessed = ?3 WHERE source = ?1 AND path = ?2 AND accessed < ?3 - 86400",
                    params![source, path, now()],
                ),
                Write::Rekey { source, path, from, to } => ["thumbs", "meta", "info"].iter().try_fold(0, |n, table| {
                    tx.execute(&format!("UPDATE {table} SET modified = ?4 WHERE source = ?1 AND path = ?2 AND modified = ?3"), params![source, path, from, to]).map(|m| n + m)
                }),
                Write::Delete { source, path } => forget_row(&tx, &source, &path),
                Write::Trim { limit } => lowered(&tx, limit)
                    .inspect(|&lower| if lower { shrink_to = Some(limit) })
                    .and_then(|_| trim_rows(&tx, limit))
                    .inspect(|n| trimmed += n),
                Write::Purge { done: d } => {
                    let gone = purge_rows(&tx);
                    if let Ok(n) = gone {
                        (trimmed, emptied) = (trimmed + n, true);
                    }
                    purges.push((d, gone));
                    Ok(0)
                }
                Write::Forget { source, paths, done: d } => {
                    done.push(d);
                    forgot |= !paths.is_empty();
                    paths.iter().try_fold(0, |n, path| forget_row(&tx, &source, path).map(|m| n + m))
                }
                Write::Erase { source, paths, seen, done: d } => {
                    // What is deleted from here on is written over with zeros.
                    let gone = tx.pragma_update(None, "secure_delete", true).and_then(|()| Ok(forget_everywhere(&tx, &source, &paths)? + here::forget_twins(&tx, &seen)?));
                    erases.push((d, gone.is_ok()));
                    gone
                }
            };
        }
        let ended = tx.commit();
        let committed = ended.is_ok();
        // Before `done`: see `unless_forgotten`.
        *FORGETS.lock().unwrap_or_else(PoisonError::into_inner) += u64::from(forgot);
        done.into_iter().for_each(|d| d());
        for (d, gone) in purges {
            d(purged_line(&conn, gone.map_err(|e| e.to_string()).and_then(|n| ended.as_ref().map(|()| n).map_err(|e| e.to_string()))));
        }
        // Without VACUUM the file does not shrink: the freed space would only be reusable. That
        // is enough after a cut at the limit; emptying the cache, a much lower limit, or a limit
        // lower than the last one, even a little, give it back to the disk.
        let shrink = shrink_to.is_some_and(|limit| over_with_free(&conn, limit));
        if committed && (shrink || emptied || (trimmed > 0 && mostly_free(&conn))) {
            #[cfg(test)]
            VACUUMS.with(|n| n.set(n.get() + 1));
            let _ = conn.execute_batch("VACUUM");
            // In WAL the new file is in `thumbs.db-wal`, which keeps its size until the last
            // connection closes (never, in the app): copy it back and empty the WAL now. Only
            // after a VACUUM, so ordinary writes do not wait for it. A reader in the middle of a
            // query can make it give up after the busy timeout; the next VACUUM tries again.
            let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        }
        if !erases.is_empty() {
            let clean = erased(&conn) && committed;
            erases.into_iter().for_each(|(d, gone)| d(gone && clean));
        }
    }
}

/// After rows deleted with `secure_delete` on: the zeros put in the file, then the file written
/// again without its free pages, which keep the rows replaced or deleted before; the WAL, which
/// has the old pages too, emptied each time. Whether it all went.
fn erased(conn: &Connection) -> bool {
    // The first column says that a reader was in the way.
    let emptied = || conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)).is_ok_and(|busy| busy == 0);
    let zeros = emptied();
    let clean = conn.execute_batch("VACUUM").is_ok() && emptied();
    let _ = conn.pragma_update(None, "secure_delete", false);
    zeros && clean
}

/// Everything the cache keeps, and how many thumbnails there were. The thumbnails last: one
/// statement takes them all or none, so an error means that none went.
fn purge_rows(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute_batch("DELETE FROM meta; DELETE FROM info")?;
    conn.execute("DELETE FROM thumbs", [])
}

/// The line for the log once a purge has ended: how many thumbnails went, or how many are still
/// there and why.
fn purged_line(conn: &Connection, gone: Result<usize, String>) -> String {
    let stayed = || conn.query_row("SELECT count(*) FROM thumbs", [], |r| r.get::<_, i64>(0)).map_or("?".to_string(), |n| n.to_string());
    match gone {
        Ok(n) => format!("thumbnail cache: {n} removed, 0 not removed"),
        Err(why) => format!("thumbnail cache: 0 removed, {} not removed; {why}", stayed()),
    }
}

/// A file's thumbnail, metadata and details go together.
fn forget_row(conn: &Connection, source: &str, path: &str) -> rusqlite::Result<usize> {
    let n = conn.execute("DELETE FROM thumbs WHERE source = ?1 AND path = ?2", params![source, path])?;
    let m = conn.execute("DELETE FROM meta WHERE source = ?1 AND path = ?2", params![source, path])?;
    Ok(n + m + conn.execute("DELETE FROM info WHERE source = ?1 AND path = ?2", params![source, path])?)
}

/// `forget_row` of `paths`, files of this computer, under every source that has them: "/" and
/// "/media/stick/" both can.
fn forget_everywhere(conn: &Connection, source: &str, paths: &[String]) -> rusqlite::Result<usize> {
    let mut all = conn.prepare("SELECT source FROM thumbs UNION SELECT source FROM meta UNION SELECT source FROM info")?;
    let mut sources = all.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    sources.retain(|s| s != source && !s.is_empty() && !s.contains("://"));
    let mut n = 0;
    for path in paths {
        n += forget_row(conn, source, path)?;
        let whole = format!("{source}{path}");
        for other in &sources {
            if let Some(rest) = whole.strip_prefix(other.as_str()) {
                n += forget_row(conn, other, rest)?;
            }
        }
    }
    Ok(n)
}

fn send(w: Write) {
    if let Some(tx) = writer() {
        let _ = tx.send(w);
    }
}

/// Thumbnails saved for a source, with the file's size and date when they were created.
pub fn entries(source: &str) -> Vec<File> {
    let rows = || -> rusqlite::Result<Vec<File>> {
        let conn = open()?;
        let mut stmt = conn.prepare("SELECT path, size, modified FROM thumbs WHERE source = ?1")?;
        let rows = stmt.query_map([source], |r| {
            Ok(File { path: r.get(0)?, size: r.get::<_, i64>(1)? as u64, modified: r.get(2)? })
        })?;
        rows.collect()
    };
    rows().unwrap_or_default()
}

pub fn delete(source: &str, path: &str) {
    send(Write::Delete { source: source.to_string(), path: path.to_string() });
}

/// Removes the thumbnails through the writer, so the interface does not wait for it (a VACUUM can
/// take seconds); `done` is called once they are gone. Only then may the grid ask for them again,
/// or the old ones would come back from the cache. Without the cache `done` is called at once.
pub fn forget(source: &str, paths: Vec<String>, done: impl FnOnce() + Send + 'static) {
    match writer() {
        Some(tx) => {
            if let Err(e) = tx.send(Write::Forget { source: source.to_string(), paths, done: Box::new(done) })
                && let Write::Forget { done, .. } = e.0
            {
                done();
            }
        }
        None => done(),
    }
}

/// The times thumbnails were forgotten (`forget`): one more once they are gone, before `done`.
static FORGETS: Mutex<u64> = Mutex::new(0);

pub(crate) fn forgets() -> u64 {
    *FORGETS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `f` (a thumbnail read from the cache sent to the grid) if nothing was forgotten since `before`
/// (`forgets`, asked before reading it): it ends before the `done` of any later `forget` is called.
pub(crate) fn unless_forgotten<T>(before: u64, f: impl FnOnce() -> T) -> Option<T> {
    let now = FORGETS.lock().unwrap_or_else(PoisonError::into_inner);
    (*now == before).then(f)
}

/// `forget`, for files encrypted (#19): their thumbnails, metadata (the place where a photo was
/// taken) and details leave no bytes in the cache file either. `done`: whether it went so; a busy
/// or missing cache says no. Once for a job, with all its files: it writes the whole cache file
/// again. What the disk keeps of the old pages is as for the files themselves.
/// Under every place of this computer the files were seen through: a stick from its own entry and
/// from the root of the disk are two sources. `seen`: the same files by their name, size and date, gone in
/// every other folder of this computer too, where a link can have shown them (audit 30/12 N43.1).
// ponytail: a copy with the same name, size and date loses its thumbnail too, and it is made again.
pub fn erase(source: &str, paths: Vec<String>, seen: Vec<File>, done: impl FnOnce(bool) + Send + 'static) {
    {
        let mut pending = PENDING.lock().unwrap();
        paths.iter().for_each(|path| drop(pending.remove(path)));
    }
    {
        let mut late = ERASED.lock().unwrap();
        late.retain(|_, at| at.elapsed() < LATE);
        late.extend(paths.iter().map(|path| (format!("{source}{path}"), Instant::now())));
    }
    match writer() {
        Some(tx) => {
            if let Err(e) = tx.send(Write::Erase { source: source.to_string(), paths, seen, done: Box::new(done) })
                && let Write::Erase { done, .. } = e.0
            {
                done(false);
            }
        }
        None => done(false),
    }
}

/// The files erased a moment ago, by their whole path, and when: a thumbnail begun before (a slow
/// video) would be saved after the erase.
static ERASED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
// ponytail: a minute, longer than a thumbnail takes; a file decrypted back sooner is kept in the
// cache only when its folder is opened again later.
const LATE: Duration = Duration::from_secs(60);

/// `w`, saved for `path` of `source`: sent, unless that file was just erased.
fn send_of(source: &str, path: &str, w: Write) {
    let late = ERASED.lock().unwrap();
    if !late.get(&format!("{source}{path}")).is_some_and(|at| at.elapsed() < LATE) {
        send(w);
    }
}

#[cfg(test)]
thread_local! {
    /// The calls of `written` on this thread.
    pub(crate) static WAITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Tests: the calls of `written` of the whole process, each with its question sent to the writer.
#[cfg(test)]
pub(crate) static WRITTEN_ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Waits, `within` at most, until the writer has committed everything sent to it before: what was
/// saved just before (a thumbnail just made and its details) can be read then. False if it was
/// still busy (a slow disk, a VACUUM). It blocks: never on the window's thread.
pub fn written(within: Duration) -> bool {
    #[cfg(test)]
    WAITS.set(WAITS.get() + 1);
    let (tx, rx) = channel();
    // A forget of nothing: its `done` is called after the commit of what came before it.
    forget("", Vec::new(), move || {
        let _ = tx.send(());
    });
    #[cfg(test)]
    WRITTEN_ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    rx.recv_timeout(within).is_ok()
}

pub fn trim(limit: u64) {
    send(Write::Trim { limit });
}

/// The line of a purge without the cache's writer.
const NOT_OPEN: &str = "thumbnail cache: not open, nothing removed";

/// Empties the cache (and then VACUUM). `done` is called once the writer has tried, with the
/// line for the log: how many thumbnails went, or how many stayed and why. Only then may the grid
/// read them again, or the old ones came back from the cache (#326).
pub fn purge(done: impl FnOnce(String) + Send + 'static) {
    match writer() {
        Some(tx) => {
            if let Err(e) = tx.send(Write::Purge { done: Box::new(done) })
                && let Write::Purge { done } = e.0
            {
                done(NOT_OPEN.into());
            }
        }
        None => done(NOT_OPEN.into()),
    }
}

/// Number of thumbnails and bytes used, for the confirmation before emptying.
pub fn stats() -> (u64, u64) {
    open().and_then(|c| counted(&c)).unwrap_or((0, 0))
}

/// `stats` of the cache `conn`.
fn counted(conn: &Connection) -> rusqlite::Result<(u64, u64)> {
    conn.query_row("SELECT count(*), coalesce(sum(length(data)), 0) FROM thumbs", [], |r| {
        Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
    })
}

thread_local! {
    /// Readers, one per thread (WAL: they do not wait for the writer).
    static READ: RefCell<Opened<Connection>> = const { RefCell::new(Opened::new()) };
}

/// `query` with this thread's reader; `None` without it.
fn read<T>(query: impl FnOnce(&Connection) -> Option<T>) -> Option<T> {
    READ.with(|r| query(r.borrow_mut().get("reader", open)?))
}

/// The key a phone's date without its zone had before #335: Unix seconds, the phone's clock time
/// read in `tz`. `None` for any other date (seconds, RFC 3339, none).
pub(crate) fn old_phone_key_in(modified: &str, tz: &jiff::tz::TimeZone) -> Option<String> {
    if modified.parse::<i64>().is_ok() || modified.parse::<jiff::Timestamp>().is_ok() {
        return None;
    }
    let civil = modified.parse::<jiff::civil::DateTime>().ok()?;
    Some(civil.to_zoned_datetime(tz.clone()).ok()?.timestamp().as_second().to_string())
}

/// `old_phone_key_in` the computer's time zone: the key the same file had before #335 if the zone
/// has not changed since. Its thumbnail is the same file's; after a change of zone it is not
/// found, and the thumbnail is made again (the dates of that phone really moved).
pub(crate) fn old_phone_key(modified: &str) -> Option<String> {
    old_phone_key_in(modified, &jiff::tz::TimeZone::system())
}

/// The rows of `path` saved under the date `from`, moved to `to` (#335): kept, not made again.
pub fn rekey(source: &str, path: &str, from: &str, to: &str) {
    send(Write::Rekey { source: source.to_string(), path: path.to_string(), from: from.to_string(), to: to.to_string() });
}

/// `query` for `file`; for a phone's date missing, under the key it had before #335 (then moved
/// to the new one). Not under the old key either: a move of these rows asked by another reading
/// (the thumbnail's, the details') may have been committed in between, so the new key once more;
/// without it the details were read again from the phone now and then.
fn found<T>(source: &str, file: &File, query: impl Fn(&File) -> Option<T>) -> Option<T> {
    if let Some(r) = query(file) {
        return Some(r);
    }
    let old = old_phone_key(&file.modified)?;
    match query(&File { modified: old.clone(), ..file.clone() }) {
        Some(r) => {
            rekey(source, &file.path, &old, &file.modified);
            Some(r)
        }
        None => query(file),
    }
}

/// The metadata saved for this version of the file (`meta::Meta::to_json`).
pub fn load_meta(source: &str, file: &File) -> Option<String> {
    found(source, file, |file| load_meta_exact(source, file))
}

fn load_meta_exact(source: &str, file: &File) -> Option<String> {
    read(|conn| {
        conn.query_row(
            "SELECT data FROM meta WHERE source = ?1 AND path = ?2 AND size = ?3 AND modified = ?4",
            params![source, file.path, file.size as i64, file.modified],
            |r| r.get(0),
        )
        .ok()
    })
}

/// The details saved for this version of the file (`thumb_details::Info`); `None` for a file
/// changed since, or never read (a cache made before them).
pub fn load_info(source: &str, file: &File) -> Option<crate::thumb_details::Info> {
    found(source, file, |file| load_info_exact(source, file))
}

fn load_info_exact(source: &str, file: &File) -> Option<crate::thumb_details::Info> {
    read(|conn| {
        conn.query_row(
            "SELECT data FROM info WHERE source = ?1 AND path = ?2 AND size = ?3 AND modified = ?4",
            params![source, file.path, file.size as i64, file.modified],
            |r| r.get::<_, String>(0),
        )
        .ok()
    })
    .as_deref()
    .and_then(crate::thumb_details::Info::from_json)
}

/// `load_info` of many files (a folder) at once: one reading of the cache, none of their files.
pub(crate) fn load_infos(source: &str, files: &[File]) -> Vec<Option<crate::thumb_details::Info>> {
    let found = read(|conn| {
        let one = conn.unchecked_transaction().ok()?;
        let mut query = one.prepare("SELECT data FROM info WHERE source = ?1 AND path = ?2 AND size = ?3 AND modified = ?4").ok()?;
        let info = |file: &File| query.query_row(params![source, file.path, file.size as i64, file.modified], |r| r.get::<_, String>(0)).ok();
        Some(files.iter().map(info).collect::<Vec<_>>())
    });
    let found = found.unwrap_or_else(|| vec![None; files.len()]);
    let kept = |(json, file): (Option<String>, &File)| match json {
        Some(json) => crate::thumb_details::Info::from_json(&json),
        // A phone's, under the key it had before #335 (`found`).
        None => old_phone_key(&file.modified).and_then(|_| load_info(source, file)),
    };
    found.into_iter().zip(files).map(kept).collect()
}

pub fn save_info(source: &str, file: &File, info: &crate::thumb_details::Info) {
    send_of(source, &file.path, Write::SaveInfo { source: source.to_string(), file: file.clone(), json: info.to_json() });
}

pub fn save_meta(source: &str, file: &File, json: String) {
    send_of(source, &file.path, Write::SaveMeta { source: source.to_string(), file: file.clone(), json });
}

/// Thumbnails waiting for the listing of a file just written (a converted video, a copied or
/// moved file): path in the destination, size, encoded image. `loader::cached` takes them when
/// the folder is read again and saves them under the listing's key, so nothing is read back from
/// the device (on the POCO that read competed with the next file's transfer and timed out).
// ponytail: keyed by path and size, not by source; two devices with the same path and size are unlikely
static PENDING: LazyLock<Mutex<Pending>> = LazyLock::new(Default::default);
type Pending = HashMap<String, (u64, Vec<u8>)>;

pub fn keep(path: &str, size: u64, data: Vec<u8>) {
    let mut pending = PENDING.lock().unwrap();
    // ponytail: never taken (the folder was never shown again): dropped in bulk
    if pending.len() >= 4096 {
        pending.clear();
    }
    pending.insert(path.to_string(), (size, data));
}

/// The thumbnail kept for `path`, if the file still has `size`; taken once.
pub fn take(path: &str, size: u64) -> Option<Vec<u8>> {
    let mut pending = PENDING.lock().unwrap();
    match pending.get(path) {
        Some((s, _)) if *s == size => pending.remove(path).map(|(_, data)| data),
        _ => None,
    }
}

/// The thumbnail saved for `path` of `source`, whichever version: the file's size and the
/// encoded image. For a copy or a move: the new file has the same content.
pub fn stored(source: &str, path: &str) -> Option<(u64, Vec<u8>)> {
    read(|conn| {
        conn.query_row("SELECT size, data FROM thumbs WHERE source = ?1 AND path = ?2", params![source, path], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?))).ok()
    })
}

pub fn load(source: &str, file: &File) -> Option<DynamicImage> {
    let data: Vec<u8> = found(source, file, |file| {
        read(|conn| {
            conn.query_row(
                "SELECT data FROM thumbs WHERE source = ?1 AND path = ?2 AND size = ?3 AND modified = ?4",
                params![source, file.path, file.size as i64, file.modified],
                |r| r.get(0),
            )
            .ok()
        })
    })?;
    send(Write::Touch { source: source.to_string(), path: file.path.clone() });
    image::load_from_memory(&data).ok()
}

/// JPEG for opaque images (small), PNG if there is transparency, always 8-bit: the PNG encoder
/// refuses float images (OpenEXR decodes as Rgba32F) and they were never cached (issue #2).
/// An error is only logged: without the cache the thumbnail is simply regenerated.
pub fn save(source: &str, file: &File, img: &DynamicImage) {
    match encode(img) {
        Ok(data) => save_data(source, file, data),
        Err(e) => log!("thumbnail of {}: not cached: {e}", file.path),
    }
}

/// A thumbnail as the cache stores it (`encode`, `stored`, `take`).
pub fn save_data(source: &str, file: &File, data: Vec<u8>) {
    send_of(source, &file.path, Write::Save { source: source.to_string(), file: file.clone(), data });
}

pub fn encode(img: &DynamicImage) -> Result<Vec<u8>, image::ImageError> {
    let mut data = Vec::new();
    let mut out = std::io::Cursor::new(&mut data);
    if img.color().has_alpha() {
        DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut out, ImageFormat::Png)?;
    } else {
        DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, ImageFormat::Jpeg)?;
    }
    Ok(data)
}

/// The cache's writer held, for the tests, as on a slow disk: it stops once what was sent to it
/// before is committed, and writes nothing more until this is dropped. One writer for the whole
/// test process: held only in a test run in its own process (`own_folder`), or very briefly.
#[cfg(test)]
pub(crate) struct Held {
    _release: Sender<()>,
}

#[cfg(test)]
impl Held {
    pub(crate) fn new() -> Held {
        let (release, wait) = channel::<()>();
        let (stopped, held) = channel();
        forget("", Vec::new(), move || {
            let _ = stopped.send(());
            let _ = wait.recv();
        });
        held.recv_timeout(crate::test_wait::limit(60)).expect("the cache's writer not held");
        Held { _release: release }
    }
}

/// The step to WAL of every opening of the cache answering SQLITE_BUSY, for the tests, for a
/// while from the first opening tried: as when other threads open a new cache file at the same
/// moment (16/12, MIN). For the whole test process: only in a test run in its own process.
#[cfg(test)]
pub(crate) struct Busy;

#[cfg(test)]
static BUSY: Mutex<Option<(Duration, Option<std::time::Instant>, std::ffi::c_int)>> = Mutex::new(None);

#[cfg(test)]
impl Busy {
    /// Openings answer busy for `long` from the first one.
    pub(crate) fn for_a_while(long: Duration) -> Busy {
        *BUSY.lock().unwrap() = Some((long, None, rusqlite::ffi::SQLITE_BUSY));
        Busy
    }

    /// Openings fail until this is dropped, with an error that is not "busy" (a folder without
    /// rights, say): not tried again at once.
    fn failing() -> Busy {
        *BUSY.lock().unwrap() = Some((Duration::MAX, None, rusqlite::ffi::SQLITE_CANTOPEN));
        Busy
    }

    fn now() -> rusqlite::Result<()> {
        let mut busy = BUSY.lock().unwrap();
        let Some((long, from, code)) = busy.as_mut() else { return Ok(()) };
        if from.get_or_insert_with(std::time::Instant::now).elapsed() >= *long {
            return Ok(());
        }
        Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(*code), Some("made up for the tests".into())))
    }
}

#[cfg(test)]
impl Drop for Busy {
    fn drop(&mut self) {
        *BUSY.lock().unwrap() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The writer, a thread of its own, has committed all that was sent to it before.
    fn all_written() {
        assert!(written(crate::test_wait::limit(60)), "the cache's writer still busy");
    }

    /// MIN (16/12): the cache file, not there yet, opened by many threads at the same moment, as
    /// the loader's threads do at the first folder of a session (`READ` of each thread, the
    /// writer). The step to WAL answered "database is locked" to some, in less than 1 ms, and
    /// that thread stayed without the cache.
    #[test]
    fn a_new_cache_opened_by_many_threads_at_once() {
        let dir = std::env::temp_dir().join(format!("eyecansee-min-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        const THREADS: usize = 8;
        let mut failed = Vec::new();
        for round in 0..50 {
            let path = dir.join(format!("{round}.db"));
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(THREADS));
            let threads: Vec<_> = (0..THREADS)
                .map(|_| {
                    let (path, barrier) = (path.clone(), barrier.clone());
                    std::thread::spawn(move || {
                        barrier.wait();
                        open_at(&path)
                    })
                })
                .collect();
            // Kept open until all have tried, as the app keeps them.
            let opened: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
            failed.extend(opened.iter().filter_map(|r| r.as_ref().err().map(|e| format!("round {round}: {e}"))));
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(failed.is_empty(), "{} of {} openings failed:\n{}", failed.len(), 50 * THREADS, failed.join("\n"));
    }

    /// MIN (16/12): an opening of the cache that failed (here a made-up error, for a moment) stayed
    /// failed for the session: the reader of that thread, and the writer, for every file after.
    /// Tried again later, they read and write.
    #[test]
    fn an_opening_failed_is_tried_again_later() {
        if crate::audit_family_1::own_folder("thumbcache::tests::an_opening_failed_is_tried_again_later") {
            return;
        }
        use crate::thumb_details::Info;
        // Made-up file and details, of no real picture.
        let (source, file) = ("test-again://", File { path: "again.jpg".into(), size: 30, modified: "made up".into() });
        let info = Info { pixels: Some([30, 20]), ..Default::default() };
        let failing = Busy::failing();
        assert_eq!(load_info(source, &file), None);
        save_info(source, &file, &info);
        drop(failing);
        // Neither is tried again before `OPEN_AGAIN_AFTER`: sent and read until then.
        let wait = crate::test_wait::Wait::new();
        while load_info(source, &file).is_none() && !wait.over() {
            save_info(source, &file, &info);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(load_info(source, &file), Some(info), "not written, or not read, once the cache opens");
    }

    /// Audit 30/12 N43.2 (Linux): nobody else on the computer reads the cache, which has the thumbnails and the
    /// places of the photos seen: neither a new one nor one that is there already, open to all; the folder
    /// that holds ours is not touched.
    #[cfg(unix)]
    #[test]
    fn the_cache_is_for_its_user_alone() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("eyecansee-private-{}", std::process::id()));
        let mode = |path: &std::path::Path| path.metadata().unwrap().permissions().mode() & 0o777;
        let set = |path: &std::path::Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        let files = ["thumbs.db", "thumbs.db-wal", "thumbs.db-shm"];
        for before in [false, true] {
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(&base).unwrap();
            set(&base, 0o755);
            // Open until the end, as another window has it: its two other files stay.
            let mut open = None;
            if before {
                std::fs::create_dir(dir_in(&base)).unwrap();
                open = Some(open_at(&dir_in(&base).join("thumbs.db")).unwrap());
                files.iter().for_each(|f| set(&dir_in(&base).join(f), 0o644));
                set(&dir_in(&base), 0o755);
            }
            let dir = made(dir_in(&base)).unwrap();
            let conn = open_at(&dir.join("thumbs.db")).unwrap();
            let modes = files.map(|f| mode(&dir.join(f)));
            assert_eq!((mode(&base), mode(&dir), modes), (0o755, 0o700, [0o600; 3]), "there before: {before}");
            drop((conn, open));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// A cache made before #139 (thumbnails and metadata only) opens as it is: its rows stay, the
    /// table of details is added empty, and they are read from the files when wanted.
    #[test]
    fn cache_from_before_the_details() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE thumbs (source TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL, modified TEXT NOT NULL,
                accessed INTEGER NOT NULL, data BLOB NOT NULL, PRIMARY KEY (source, path));
             CREATE TABLE meta (source TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL, modified TEXT NOT NULL,
                data TEXT NOT NULL, PRIMARY KEY (source, path));
             INSERT INTO thumbs VALUES ('s', 'a.jpg', 10, 'm', 0, x'00');",
        )
        .unwrap();
        create(&conn).unwrap();
        let count = |table: &str| conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((count("thumbs"), count("info")), (1, 0));
        // And again: nothing changes.
        create(&conn).unwrap();
        assert_eq!((count("thumbs"), count("info")), (1, 0));
    }

    /// LN-C5: the thumbnails of OpenEXR, Radiance HDR and PFM pictures an older version made, too dark, go
    /// at the first opening, and no other; those made since stay.
    #[test]
    fn thumbnails_of_formats_now_shown_otherwise_are_made_again() {
        let conn = Connection::open_in_memory().unwrap();
        create(&conn).unwrap();
        // As an older version left it.
        conn.pragma_update(None, "user_version", 0).unwrap();
        let add = |path: &str| conn.execute("INSERT OR REPLACE INTO thumbs VALUES ('made up://', ?1, 10, 'm', 0, x'00')", [path]).unwrap();
        let paths = || conn.prepare("SELECT path FROM thumbs ORDER BY path").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<Result<Vec<String>, _>>().unwrap();
        ["a.exr", "b/C.EXR", "d.hdr", "e.PFM", "f.jpg", "g.exr.png", "hdr", "i.xexr"].into_iter().for_each(|p| assert_eq!(add(p), 1));
        create(&conn).unwrap();
        assert_eq!(paths(), ["f.jpg", "g.exr.png", "hdr", "i.xexr"]);
        add("a.exr");
        create(&conn).unwrap();
        assert!(paths().contains(&"a.exr".to_string()), "gone again at each opening");
    }

    /// The details of a file kept with its thumbnail: read back for that version of the file only,
    /// and gone with it.
    #[test]
    fn details_roundtrip() {
        use crate::thumb_details::Info;
        let source = format!("test-info-{}://", std::process::id());
        let file = File { path: "b.jpg".into(), size: 20, modified: "yesterday".into() };
        let info = Info { pixels: Some([3000, 4000]), taken: Some("2026-11-14 21:00:00".into()), ..Default::default() };
        save_info(&source, &file, &info);
        all_written();
        let back = load_info(&source, &file);
        assert_eq!(back, Some(info));
        assert!(load_info(&source, &File { size: 21, ..file.clone() }).is_none(), "changed file: read again");
        let (tx, rx) = channel();
        // On the thread that writes, one for all the tests: never a panic there.
        forget(&source, vec!["b.jpg".into()], move || _ = tx.send(()));
        rx.recv_timeout(crate::test_wait::limit(60)).unwrap();
        assert!(load_info(&source, &file).is_none(), "forgotten with its thumbnail");
    }

    #[test]
    fn roundtrip() {
        let source = format!("test-{}://", std::process::id());
        let file = File { path: "a.jpg".into(), size: 10, modified: "yesterday".into() };
        save(&source, &file, &DynamicImage::new_rgb8(4, 3));
        all_written();
        let back = load(&source, &file);
        let back = back.expect("thumbnail saved");
        assert_eq!((back.width(), back.height()), (4, 3));
        // File changed: the old thumbnail is no longer valid.
        assert!(load(&source, &File { modified: "today".into(), ..file.clone() }).is_none());
        // Copied elsewhere: the same thumbnail waits for the new file, whatever its date; once.
        let (size, data) = stored(&source, "a.jpg").expect("stored");
        assert_eq!(size, 10);
        keep("new/a.jpg", size, data.clone());
        assert!(take("new/a.jpg", 11).is_none(), "another size: another file");
        assert_eq!(take("new/a.jpg", 10), Some(data));
        assert!(take("new/a.jpg", 10).is_none(), "taken");
        assert!(stored(&source, "none.jpg").is_none());
        assert_eq!(entries(&source).iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["a.jpg"]);
        delete(&source, "a.jpg");
        all_written();
        assert!(entries(&source).is_empty(), "thumbnail not deleted");
        // Forgotten: gone as soon as `done` is called.
        save(&source, &file, &DynamicImage::new_rgb8(4, 3));
        all_written();
        assert!(load(&source, &file).is_some(), "saved again");
        let (tx, rx) = std::sync::mpsc::channel();
        forget(&source, vec!["a.jpg".into()], move || _ = tx.send(()));
        rx.recv_timeout(crate::test_wait::limit(60)).unwrap();
        assert!(load(&source, &file).is_none());
    }

    /// #335: before it, a phone's date without its zone was kept as Unix seconds, read in the
    /// computer's time zone; now it is the phone's clock time as it is. With the computer still in
    /// the same zone, the thumbnail, details and metadata saved under the old key are the same
    /// file's: found under the new one, nothing read again from the phone.
    #[test]
    fn phone_thumbnails_kept_with_the_new_date_key() {
        let source = format!("mtp://TEST335-{}/", std::process::id());
        let clock = "2026-11-24T10:30:05";
        let seconds = crate::human::parse_modified(clock).unwrap().as_second().to_string();
        let before = File { path: "Internal storage/DCIM/a.jpg".into(), size: 10, modified: seconds };
        save(&source, &before, &DynamicImage::new_rgb8(4, 3));
        save_info(&source, &before, &crate::thumb_details::Info { pixels: Some([4, 3]), ..Default::default() });
        save_meta(&source, &before, "{}".into());
        all_written();
        assert!(load(&source, &before).is_some(), "saved under the old key");
        let now = File { modified: clock.into(), ..before.clone() };
        assert!(load(&source, &now).is_some(), "the thumbnail is made again from the phone");
        assert!(load_info(&source, &now).is_some(), "the details are read again from the phone");
        assert!(load_meta(&source, &now).is_some(), "the metadata are read again from the phone");
        // Kept under the new key from now on.
        all_written();
        assert_eq!(entries(&source).iter().map(|f| f.modified.as_str()).collect::<Vec<_>>(), [clock]);
    }

    /// #335: the old key of a phone's date is the same only in the same time zone; any other
    /// date has none.
    #[test]
    fn old_phone_key_only_in_the_same_zone() {
        use jiff::tz::{Offset, TimeZone};
        let rome = TimeZone::fixed(Offset::constant(1));
        let old = (jiff::civil::date(2026, 11, 24).at(10, 30, 5, 0).to_zoned_datetime(rome.clone()).unwrap().timestamp().as_second()).to_string();
        assert_eq!(old_phone_key_in("2026-11-24T10:30:05", &rome), Some(old.clone()));
        assert_ne!(old_phone_key_in("2026-11-24T10:30:05", &TimeZone::fixed(Offset::constant(-5))), Some(old));
        for other in ["1795516205", "2026-04-16T10:00:00Z", "2026-04-16T10:00:00+02:00", ""] {
            assert_eq!(old_phone_key_in(other, &rome), None, "{other}");
        }
    }

    /// A float image with alpha (what OpenEXR decodes to) must be cached too (issue #2).
    #[test]
    fn float_image() {
        let source = format!("test-exr-{}://", std::process::id());
        let file = File { path: "x.exr".into(), size: 10, modified: "yesterday".into() };
        save(&source, &file, &DynamicImage::new_rgba32f(4, 3));
        all_written();
        let back = load(&source, &file);
        let back = back.expect("float thumbnail saved");
        assert_eq!((back.width(), back.height()), (4, 3));
        delete(&source, "x.exr");
    }

    #[test]
    fn trim() {
        let conn = Connection::open_in_memory().unwrap();
        create(&conn).unwrap();
        // Three 10-byte thumbnails, accessed at times 1, 3, 2.
        for (path, accessed) in [("a", 1), ("b", 3), ("c", 2)] {
            conn.execute(
                "INSERT INTO thumbs VALUES ('s', ?1, 0, '', ?2, zeroblob(10))",
                params![path, accessed],
            )
            .unwrap();
        }
        assert_eq!(trim_rows(&conn, 25).unwrap(), 1);
        let left: Vec<String> =
            conn.prepare("SELECT path FROM thumbs ORDER BY path").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(left, ["b", "c"]); // the least recent goes
        assert_eq!(trim_rows(&conn, 25).unwrap(), 0);
        // Zero limit = complete emptying (`purge`).
        assert_eq!(trim_rows(&conn, 0).unwrap(), 2);
    }

    /// Audit 2.27: with the cache at its limit, every maintenance (each start, each new source)
    /// cut a row or two and ran VACUUM, which writes the whole file again (about 1 GB). Thirty
    /// sessions that each add a thumbnail to a cache at its limit write it again never, and the
    /// file does not grow: the space freed is reused. A much lower limit and emptying it
    /// (`purge`) still give the space back.
    #[test]
    fn audit_2_27_full_cache_not_rewritten_at_each_maintenance() {
        let dir = std::env::temp_dir().join(format!("eyecansee-2-27-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        let (row, rows) = (1000, 200);
        let limit = (row * rows) as u64;
        let session = |writes: Vec<Write>| {
            let conn = Connection::open(&db).unwrap();
            create(&conn).unwrap();
            let (tx, rx) = channel();
            writes.into_iter().for_each(|w| tx.send(w).unwrap());
            drop(tx);
            write_loop(conn, rx);
        };
        let save = |i: usize| Write::Save { source: "s".into(), file: File { path: format!("{i}.jpg"), size: 1, modified: String::new() }, data: vec![1; row] };
        session((0..rows).map(save).collect());
        let full = std::fs::metadata(&db).unwrap().len();
        VACUUMS.with(|n| n.set(0));
        for s in 0..30 {
            session(vec![save(rows + s), Write::Trim { limit }]);
        }
        let at_limit = VACUUMS.with(|n| n.get());
        let grown = std::fs::metadata(&db).unwrap().len() as f64 / full as f64;
        // A limit four times lower frees most of the file: it goes back to the disk.
        session(vec![Write::Trim { limit: limit / 4 }]);
        let lowered = VACUUMS.with(|n| n.get()) - at_limit;
        session(vec![Write::Purge { done: Box::new(|_| ()) }]);
        let emptied = VACUUMS.with(|n| n.get()) - at_limit - lowered;
        assert_eq!((at_limit, lowered, emptied), (0, 1, 1), "VACUUMs at the limit, with a lower limit, emptied");
        assert!(grown <= 1.1, "the file grew {grown:.2} times");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit N43.d1: emptying a cache without thumbnails, but with what was read of the files (their
    /// place too), writes the file again as well: the rows went and their text stayed in it.
    #[test]
    fn emptying_the_details_alone_leaves_no_text() {
        let dir = std::env::temp_dir().join(format!("eyecansee-n43-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        let text = "made-up details, told from anything else";
        let session = |write: Write| {
            let conn = open_at(&db).unwrap();
            let (tx, rx) = channel();
            tx.send(write).unwrap();
            drop(tx);
            write_loop(conn, rx);
        };
        let held = || ["thumbs.db", "thumbs.db-wal"].iter().any(|f| std::fs::read(dir.join(f)).is_ok_and(|b| crate::binary::find(&b, text.as_bytes()).is_some()));
        session(Write::SaveMeta { source: "s".into(), file: File { path: "a.jpg".into(), size: 1, modified: String::new() }, json: text.into() });
        assert!(held());
        VACUUMS.with(|n| n.set(0));
        session(Write::Purge { done: Box::new(|_| ()) });
        let (times, left) = (VACUUMS.with(|n| n.get()), held());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((times, left), (1, false), "VACUUMs, the text still in the file");
    }

    /// Audit 2.27, Q25: a cache limit lowered a little in Options (less than a sixth) cut the
    /// thumbnails but left the file as big as before, until the cache was emptied: the free pages
    /// stayed under `VACUUM_FREE_PERCENT`. At the next cut with the lower limit the file goes
    /// under it, also when no thumbnail is over it any more; the same limit again, or a higher
    /// one, does not write the file again.
    #[test]
    fn q25_limit_lowered_a_little_shrinks_the_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-q25-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        // Thumbnails of tens of KB, as in the app; each fills four overflow pages of the file.
        let (row, rows) = (16_800, 100);
        let limit = (row * rows) as u64;
        let session = |writes: Vec<Write>| {
            let conn = Connection::open(&db).unwrap();
            create(&conn).unwrap();
            let (tx, rx) = channel();
            writes.into_iter().for_each(|w| tx.send(w).unwrap());
            drop(tx);
            write_loop(conn, rx);
        };
        let save = |i: usize| Write::Save { source: "s".into(), file: File { path: format!("{i}.jpg"), size: 1, modified: String::new() }, data: vec![1; row] };
        // `n` thumbnails from number `from`, then the cut at `cut` (the maintenance of a start).
        let saves = |from: usize, n: usize, cut: Option<u64>| (from..from + n).map(save).chain(cut.map(|limit| Write::Trim { limit })).collect::<Vec<_>>();
        let file = || std::fs::metadata(&db).unwrap().len();
        // A cache at its limit: cut there at one start, full again at the next.
        session(saves(0, rows, None));
        session(saves(rows, 1, Some(limit)));
        session(saves(rows + 1, rows / 10, Some(limit)));
        let full = file();
        assert!(full > limit, "the file at the limit: {full} bytes");
        // Lowered by a tenth: thumbnails cut, and the file under the new limit.
        let lower = limit - limit / 10;
        session(vec![Write::Trim { limit: lower }]);
        assert!(file() <= lower, "limit {lower}, file {} bytes (before {full})", file());
        // Full and cut again at that limit, then lowered by a twentieth, under which the
        // thumbnails already are: only free pages to give back.
        session(saves(2 * rows, rows / 10, Some(lower)));
        let before = file();
        let lowest = lower - lower / 20;
        assert!(before > lowest, "the file over the new limit before the cut: {before} bytes, limit {lowest}");
        session(vec![Write::Trim { limit: lowest }]);
        assert!(file() <= lowest, "limit {lowest}, file {} bytes (before {before})", file());
        // The same limit, then a higher one: the file is not written again.
        VACUUMS.with(|n| n.set(0));
        session(saves(3 * rows, 1, Some(lowest)));
        session(vec![Write::Trim { limit }]);
        assert_eq!(VACUUMS.with(|n| n.get()), 0, "VACUUMs with the same limit and a higher one");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The log says how many thumbnails went, and when the cache cannot be emptied how many
    /// stayed and why: "emptied" was written whatever the database had answered.
    #[test]
    fn the_log_tells_a_cache_not_emptied() {
        let dir = std::env::temp_dir().join(format!("eyecansee-purge-said-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        let save = |i: usize| Write::Save { source: "s".into(), file: File { path: format!("{i}.jpg"), size: 1, modified: String::new() }, data: vec![1; 10] };
        // Two thumbnails saved, then the cache emptied.
        let purge = || {
            let (tx, rx) = channel();
            let (said, line) = channel();
            let done = Box::new(move |l| said.send(l).unwrap());
            [save(1), save(2), Write::Purge { done }].into_iter().for_each(|w| tx.send(w).unwrap());
            drop(tx);
            write_loop(open_at(&db).unwrap(), rx);
            line.recv().unwrap()
        };
        let emptied = purge();
        open_at(&db).unwrap().execute_batch("CREATE TRIGGER kept BEFORE DELETE ON thumbs BEGIN SELECT RAISE(ABORT, 'kept by the test'); END").unwrap();
        let refused = purge();
        // Refused only at the end, when everything is written to the disk.
        open_at(&db).unwrap().execute_batch(
            "DROP TRIGGER kept;
             CREATE TABLE one (id INTEGER PRIMARY KEY);
             CREATE TABLE two (id INTEGER REFERENCES one (id) DEFERRABLE INITIALLY DEFERRED);
             CREATE TRIGGER late AFTER DELETE ON thumbs BEGIN INSERT INTO two VALUES (7); END",
        ).unwrap();
        let late = purge();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(emptied, "thumbnail cache: 2 removed, 0 not removed");
        assert_eq!(refused, "thumbnail cache: 0 removed, 2 not removed; kept by the test");
        assert_eq!(late, "thumbnail cache: 0 removed, 2 not removed; FOREIGN KEY constraint failed");
    }

    /// #19: a photo encrypted leaves nothing in the cache, not in its free pages nor in the WAL,
    /// not even of a thumbnail replaced or deleted before; the others stay.
    #[test]
    fn erased_rows_leave_no_bytes() {
        let dir = std::env::temp_dir().join(format!("eyecansee-erase-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        let _reader = open_at(&db).unwrap();
        let session = |writes: Vec<Write>| {
            let conn = open_at(&db).unwrap();
            let (tx, rx) = channel();
            writes.into_iter().for_each(|w| tx.send(w).unwrap());
            drop(tx);
            write_loop(conn, rx);
        };
        let file = |path: &str| File { path: path.into(), size: 1, modified: String::new() };
        // Made-up contents, long enough for pages of their own.
        let save = |path: &str, mark: &str| Write::Save { source: "s".into(), file: file(path), data: mark.repeat(3000).into_bytes() };
        let on_disk = |mark: &str| {
            ["thumbs.db", "thumbs.db-wal"].iter().any(|f| std::fs::read(dir.join(f)).is_ok_and(|all| all.windows(mark.len()).any(|w| w == mark.as_bytes())))
        };
        session(vec![save("mine.jpg", "FIRSTTHUMB"), save("other.jpg", "OTHERTHUMB")]);
        session(vec![
            save("mine.jpg", "SECONDTHUMB"),
            Write::SaveMeta { source: "s".into(), file: file("mine.jpg"), json: "PLACEOFTHEPHOTO".into() },
            Write::SaveInfo { source: "s".into(), file: file("mine.jpg"), json: "DETAILSOFTHEPHOTO".into() },
        ]);
        let mine = ["FIRSTTHUMB", "SECONDTHUMB", "PLACEOFTHEPHOTO", "DETAILSOFTHEPHOTO", "mine.jpg"];
        assert!(mine[1..].iter().all(|m| on_disk(m)));
        let (tx, rx) = channel();
        session(vec![Write::Erase { source: "s".into(), paths: vec!["mine.jpg".into()], seen: Vec::new(), done: Box::new(move |ok| tx.send(ok).unwrap()) }]);
        assert!(rx.recv().unwrap());
        assert_eq!(mine.iter().filter(|m| on_disk(m)).collect::<Vec<_>>(), Vec::<&&str>::new());
        assert!(on_disk("OTHERTHUMB"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same through the app's own writer; what waits in memory goes too.
    #[test]
    fn erase_through_the_writer() {
        let file = File { path: "erase-me.jpg".into(), size: 7, modified: "m".into() };
        save_data("erase", &file, vec![1, 2, 3]);
        keep(&file.path, 7, vec![1]);
        let (tx, rx) = channel();
        erase("erase", vec![file.path.clone()], Vec::new(), move |ok| _ = tx.send(ok));
        // Whether no other test was reading at that moment is not looked at.
        rx.recv_timeout(Duration::from_secs(60)).unwrap();
        assert!(stored("erase", &file.path).is_none() && take(&file.path, 7).is_none());
    }

    /// #19: a file seen from the root of the disk and from its stick's own entry leaves nothing
    /// under either; a thumbnail begun before the erase and saved after it is dropped.
    #[test]
    fn erase_every_place_and_what_comes_late() {
        let file = |path: &str| File { path: path.into(), size: 7, modified: "m".into() };
        let (whole, own, beside) = (file("made-up/stick/a.jpg"), file("a.jpg"), file("b.jpg"));
        save_data("/", &whole, vec![1]);
        save_data("/made-up/stick/", &own, vec![2]);
        save_data("/made-up/stick/", &beside, vec![3]);
        let (tx, rx) = channel();
        erase("/", vec![whole.path.clone()], Vec::new(), move |ok| _ = tx.send(ok));
        rx.recv_timeout(Duration::from_secs(60)).unwrap();
        assert!(stored("/", &whole.path).is_none(), "left under the disk");
        assert!(stored("/made-up/stick/", &own.path).is_none(), "left under the stick");
        assert!(stored("/made-up/stick/", &beside.path).is_some(), "another file's gone");
        save_data("/made-up/stick/", &own, vec![4]);
        save_meta("/", &whole, "{}".into());
        assert!(written(Duration::from_secs(60)));
        assert!(stored("/made-up/stick/", &own.path).is_none() && load_meta("/", &whole).is_none(), "saved after the erase");
    }

    /// WL: the app keeps the cache in WAL (`open`), where a VACUUM writes the new file into
    /// `thumbs.db-wal`. The space came back to the disk only when the last connection closed,
    /// which the app never does (the writer's connection lives as long as the program): a small
    /// result left `thumbs.db` as big as before, a big one shrank it but left `thumbs.db-wal` as
    /// big as the database. A cut that writes the file again, or emptying the cache, leaves the
    /// two files under the limit at once, with a reader open as in the app (`READ`).
    #[test]
    fn wl_space_given_back_with_the_cache_in_wal() {
        let dir = std::env::temp_dir().join(format!("eyecansee-wl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        let wal = dir.join("thumbs.db-wal");
        let reader = open_at(&db).unwrap();
        // About 10 MB of thumbnails: half of them is more than the 4 MB (1000 pages) that the
        // WAL holds before SQLite copies it into the file.
        let (row, rows) = (16_800, 600);
        let limit = (row * rows) as u64;
        let session = |writes: Vec<Write>| {
            let conn = open_at(&db).unwrap();
            let (tx, rx) = channel();
            writes.into_iter().for_each(|w| tx.send(w).unwrap());
            drop(tx);
            write_loop(conn, rx);
        };
        let save = |i: usize| Write::Save { source: "s".into(), file: File { path: format!("{i}.jpg"), size: 1, modified: String::new() }, data: vec![1; row] };
        let sizes = || (std::fs::metadata(&db).map_or(0, |m| m.len()), std::fs::metadata(&wal).map_or(0, |m| m.len()));
        session((0..rows).map(save).collect());
        let n: i64 = reader.query_row("SELECT count(*) FROM thumbs", [], |r| r.get(0)).unwrap();
        assert_eq!(n, rows as i64);
        // Lowered to a half: the thumbnails cut and the file written again.
        let half = limit / 2;
        let (main, log) = sizes();
        assert!(main > half, "thumbs.db over the new limit before the cut: {main} + {log} bytes, limit {half}");
        VACUUMS.with(|n| n.set(0));
        session(vec![Write::Trim { limit: half }]);
        assert_eq!(VACUUMS.with(|n| n.get()), 1, "VACUUMs with the limit halved");
        let (main, log) = sizes();
        assert!(main + log <= half, "limit {half}: thumbs.db {main} + thumbs.db-wal {log} bytes");
        // Emptied (Options, Empty the thumbnail cache): a few pages left.
        session(vec![Write::Purge { done: Box::new(|_| ()) }]);
        let (main, log) = sizes();
        assert!(main + log <= 64 * 1024, "emptied: thumbs.db {main} + thumbs.db-wal {log} bytes");
        drop(reader);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Doubt N43.d4: how long the count of "Empty the thumbnail cache" takes on a cache at its usual
    /// limit, 1 GB of made-up thumbnails of 20 KB, each with its line of details, as the writer leaves
    /// them: opened after the system has let go of the file, then again.
    /// `TMPDIR=<a folder on a disk> cargo test --release count_of_a_full_cache -- --ignored --nocapture`
    #[test]
    #[ignore = "a measure: writes 1 GB in TMPDIR"]
    fn count_of_a_full_cache_measured() {
        const EACH: usize = 20 << 10;
        let rows = (1 << 30) / EACH;
        let dir = crate::test_folders::Scratch::new("eyecansee-full-cache");
        let db = dir.join("thumbs.db");
        let mut conn = open_at(&db).unwrap();
        // Bytes no disk can pack.
        let mut seed = 1u64;
        let mut data = vec![0u8; EACH];
        for batch in (0..rows).collect::<Vec<_>>().chunks(500) {
            let tx = conn.transaction().unwrap();
            for i in batch {
                for b in data.chunks_mut(8) {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    b.copy_from_slice(&(seed ^ (seed >> 29)).to_le_bytes()[..b.len()]);
                }
                let path = format!("made-up/folder-{:03}/picture-{i:06}.jpg", i / 300);
                tx.execute("INSERT INTO thumbs VALUES ('file:///', ?1, 1, '0', ?2, ?3)", params![path, *i as i64, data]).unwrap();
                tx.execute("INSERT INTO info VALUES ('file:///', ?1, 1, '0', '{\"made\":\"up\"}')", params![path]).unwrap();
            }
            tx.commit().unwrap();
        }
        assert_eq!(conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)), Ok(0));
        drop(conn);
        println!("{rows} thumbnails, a file of {} MB", std::fs::metadata(&db).unwrap().len() >> 20);
        for what in ["let go by the system", "let go by the system", "still in memory", "still in memory"] {
            if what == "let go by the system" {
                crate::crypt::forget_cached(&db);
            }
            let start = Instant::now();
            let n = counted(&open_at(&db).unwrap()).unwrap();
            println!("{what}: counted in {:?}", start.elapsed());
            assert_eq!(n, (rows as u64, (rows * EACH) as u64));
        }
    }

    /// WL: a version before kept no limit on `thumbs.db-wal`, which stayed as big as the largest
    /// write (or VACUUM) ever made, across sessions, since the app never closes the cache. With
    /// the cache opened as the app does now (`open`), the first write after a checkpoint brings
    /// it down to `WAL_LIMIT`.
    #[test]
    fn wl_wal_left_big_by_a_version_before_shrinks() {
        let dir = std::env::temp_dir().join(format!("eyecansee-wl-before-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        let wal = || std::fs::metadata(dir.join("thumbs.db-wal")).map_or(0, |m| m.len());
        // The cache as a version before opened it: WAL without a size limit.
        let before = || {
            let conn = Connection::open(&db).unwrap();
            conn.pragma_update(None, "journal_mode", "WAL").unwrap();
            create(&conn).unwrap();
            conn
        };
        // A reader stays open, as in the app: closing the writer does not remove the WAL.
        let reader = before();
        let (row, rows) = (16_800, 1200);
        let save = |i: usize| Write::Save { source: "s".into(), file: File { path: format!("{i}.jpg"), size: 1, modified: String::new() }, data: vec![1; row] };
        let session = |conn: Connection, writes: Vec<Write>| {
            let (tx, rx) = channel();
            writes.into_iter().for_each(|w| tx.send(w).unwrap());
            drop(tx);
            write_loop(conn, rx);
        };
        // About 20 MB written at once by the version before.
        session(before(), (0..rows).map(save).collect());
        let left = wal();
        assert!(left > 2 * WAL_LIMIT as u64, "thumbs.db-wal left by the version before: {left} bytes");
        // The next session writes a thumbnail.
        session(open_at(&db).unwrap(), vec![save(rows)]);
        let n: i64 = reader.query_row("SELECT count(*) FROM thumbs", [], |r| r.get(0)).unwrap();
        assert_eq!(n, rows as i64 + 1);
        assert!(wal() <= WAL_LIMIT as u64, "thumbs.db-wal {} bytes (left {left}), limit {WAL_LIMIT}", wal());
        drop(reader);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
