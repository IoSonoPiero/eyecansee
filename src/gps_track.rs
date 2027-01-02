//! GPS positions kept beside the videos rather than inside them (2026-10-27):
//! - a dashcam writes `gps.sqlite` at the root of its card (table `gps_track`: Unix
//!   seconds, latitude and longitude in millionths of a degree, altitude in decimetres, a point
//!   every 3 s);
//! - DJI drones write a `.SRT` with the same name as the video, a subtitle for every frame with
//!   `[latitude: 12.30] [longitude: 67.80]` among the camera settings.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, config::DbConfig};

/// (Unix seconds, latitude, longitude, altitude in metres).
pub type Point = (i64, f64, f64, f64);

/// Folders above the video looked at for `gps.sqlite` (the card's root is two up from
/// `cam_front/normal/`).
const UP: usize = 4;

/// Points read at most: eighty hours of a dashcam's.
const MOST: usize = 100_000;

/// The points recorded from `start` to `end` (Unix seconds) by the dashcam whose card holds
/// `video`; empty without a track.
pub fn points(video: &Path, start: i64, end: i64) -> Vec<Point> {
    let Some(db) = db_of(video) else {
        return Vec::new();
    };
    read(&db, start, end).unwrap_or_default()
}

/// `seconds` of a video after `start` (Unix seconds), whatever length the file says.
pub(crate) fn after(start: i64, seconds: f64) -> i64 {
    start.saturating_add(seconds as i64)
}

/// The dashcam's `gps.sqlite` for `video`, in its folder or up to `UP` folders above.
pub fn db_of(video: &Path) -> Option<std::path::PathBuf> {
    video.ancestors().skip(1).take(UP).map(|d| d.join("gps.sqlite")).find(|p| p.is_file())
}

/// `db` opened as a file nobody changes (`immutable`): in WAL mode, SQLite makes two files beside it on
/// the card even only to read it (audit 30/12 N26.d3).
/// ponytail: points still in a `-wal` of a card taken out while recording are not read.
fn open(db: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(address(db), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI)
}

/// The address of `db` for SQLite, which takes what follows "file:" decoded and as it is, also "C:\…"
/// and a share's.
fn address(db: &Path) -> String {
    let path = percent_encoding::percent_encode(db.as_os_str().as_encoded_bytes(), percent_encoding::NON_ALPHANUMERIC);
    format!("file:{path}?immutable=1")
}

fn read(db: &Path, start: i64, end: i64) -> rusqlite::Result<Vec<Point>> {
    let conn = open(db)?;
    // The file comes from a card, not from us: its views and generated columns may only use
    // what SQLite marks as harmless (the bundled SQLite trusts the schema by default).
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    // Only an ordinary table, as the dashcam writes it: a view can loop forever (a `WITH
    // RECURSIVE` without end) and a virtual table runs a module's code; anything else is an error,
    // as when the table is missing. The type comes from the parsed schema, not from its text.
    conn.query_row(
        "SELECT 1 FROM pragma_table_list WHERE schema = 'main' AND name = 'gps_track' COLLATE NOCASE AND type = 'table'",
        [],
        |_| Ok(()),
    )?;
    let mut q = conn.prepare(
        "SELECT timestamp_s, latitude_e6, longitude_e6, altitude_dm FROM gps_track \
         WHERE timestamp_s BETWEEN ?1 AND ?2 ORDER BY timestamp_s LIMIT ?3",
    )?;
    let rows = q.query_map([start, end, MOST as i64], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as f64 / 1e6, r.get::<_, i64>(2)? as f64 / 1e6, r.get::<_, i64>(3)? as f64 / 10.0))
    })?;
    rows.filter(|p| !matches!(p, Ok((_, lat, lon, _)) if !on_earth(*lat, *lon))).collect()
}

/// Whether the position is one on Earth (R35.2): a file can say any number, infinity and NaN included.
pub(crate) fn on_earth(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

/// Average and highest speed in km/h between consecutive points.
// ponytail: no smoothing; a GPS jump between two points shows up as the highest speed
pub fn speeds(points: &[Point]) -> Option<(f64, f64)> {
    let mut distance = 0.0;
    let mut top: f64 = 0.0;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = metres(a.1, a.2, b.1, b.2);
        distance += d;
        if b.0 > a.0 {
            top = top.max(d / b.0.saturating_sub(a.0) as f64 * 3.6);
        }
    }
    let secs = points.last()?.0.saturating_sub(points.first()?.0) as f64;
    (secs > 0.0).then_some((distance / secs * 3.6, top))
}

/// A position as the `location` tag of MP4 and MOV files (ISO 6709, as phones write it):
/// `+12.345678+067.890100+066.0/`.
pub fn location(lat: f64, lon: f64, alt: Option<f64>) -> String {
    let alt = alt.map(|a| format!("{a:+.1}")).unwrap_or_default();
    format!("{lat:+.6}{lon:+011.6}{alt}/")
}

/// Bytes read from the start of a drone's `.SRT`: its first frame (~350 bytes).
pub const SRT_HEAD: u64 = 2048;

/// Where the first frame of a drone's `.SRT` was taken; none without a GPS fix then (0, 0 or out
/// of range): the video then has no location, rather than a wrong one.
pub fn srt_start(text: &str) -> Option<(f64, f64)> {
    let number = |key: &str| -> Option<f64> {
        let rest = &text[text.find(key)? + key.len()..];
        rest[..rest.find(']')?].trim().parse().ok()
    };
    let (lat, lon) = (number("[latitude:")?, number("[longitude:")?);
    (on_earth(lat, lon) && (lat, lon) != (0.0, 0.0)).then_some((lat, lon))
}

/// Great-circle distance (haversine).
fn metres(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = ((lat2 - lat1).to_radians(), (lon2 - lon1).to_radians());
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_tag() {
        // Made-up positions, in the open sea.
        assert_eq!(location(12.345678, 67.8901, Some(66.0)), "+12.345678+067.890100+66.0/");
        assert_eq!(location(-33.9, -151.2, None), "-33.900000-151.200000/");
    }

    /// Audit N11.d1: a length no video has, or a time no clock has, stops at the last second there
    /// is; made-up values and points.
    #[test]
    fn a_length_past_any_clock() {
        let caught = |f: fn() -> i64| std::panic::catch_unwind(f).ok();
        assert_eq!([caught(|| after(1, 12.0)), caught(|| after(1, 1e27)), caught(|| after(i64::MIN, -1e27))], [Some(13), Some(i64::MAX), Some(i64::MIN)]);
        let far = [(-5, 12.0, 67.0, 0.0), (i64::MAX, 12.1, 67.0, 0.0)];
        assert!(std::panic::catch_unwind(|| speeds(&far)).is_ok_and(|s| s.is_some()), "two points far apart");
    }

    #[test]
    fn drone_srt() {
        // Made-up position (in the open sea), as a DJI Mini 4 Pro writes it.
        let srt = "1\n00:00:00,000 --> 00:00:00,033\n<font size=\"28\">FrameCnt: 1, DiffTime: 33ms\n2026-01-01 12:00:00.000\n\
                   [iso: 100] [shutter: 1/1000.0] [fnum: 1.7] [ev: 0] [focal_len: 24.00] [latitude: 12.345600] [longitude: 67.890100] [rel_alt: 14.300 abs_alt: 22.276] [ct: 5671] </font>";
        assert_eq!(srt_start(srt), Some((12.3456, 67.8901)));
        assert_eq!(srt_start(&srt.replace("12.345600", "0.000000").replace("67.890100", "0.000000")), None);
        assert_eq!(srt_start(&srt.replace("12.345600", "123.0")), None);
        assert_eq!(srt_start("1\n00:00:00,000 --> 00:00:00,033\nno position"), None);
    }

    #[test]
    fn track_beside_the_video() {
        let root = std::env::temp_dir().join(format!("eyecansee-gps-{}", std::process::id()));
        let dir = root.join("cam_front/normal");
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(root.join("gps.sqlite")).unwrap();
        conn.execute_batch(
            "CREATE TABLE gps_track (timestamp_s INTEGER PRIMARY KEY,latitude_e6 INTEGER NOT NULL,longitude_e6 INTEGER NOT NULL,altitude_dm INTEGER NOT NULL);
             INSERT INTO gps_track VALUES (100, 12345600, 67890100, 1220), (103, 12345780, 67890180, 1222), (106, 12345960, 67890300, 1225), (500, 1, 1, 1),
             (99, 95000000, 67890100, 1220), (108, 12345960, 200000000, 1225);",
        )
        .unwrap();
        drop(conn);
        let p = points(&dir.join("a.mp4"), 99, 110);
        assert_eq!(p.len(), 3, "with the places that are not on Earth (R35.2)");
        assert_eq!(p[0], (100, 12.3456, 67.8901, 122.0));
        let (avg, top) = speeds(&p).unwrap();
        // ~21 m in 3 s each, in the open sea (made-up points).
        assert!((20.0..35.0).contains(&avg) && top >= avg, "{avg} {top}");
        assert!(points(&std::env::temp_dir().join("x/y.mp4"), 0, 1).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Audit 30/12 N26.d3: a base left in WAL mode, as a dashcam may, is read without a file made
    /// beside it on the card; its folder's name has what an address would read otherwise.
    /// Made-up points, in the open sea.
    #[test]
    fn nothing_is_written_beside_the_track() {
        // Windows has no "?" in a name.
        let dir = crate::test_folders::Scratch::new(if cfg!(windows) { "eyecansee-gps wal %41#" } else { "eyecansee-gps wal %41#?" });
        let db = dir.join("gps.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE gps_track (timestamp_s INTEGER PRIMARY KEY,latitude_e6 INTEGER NOT NULL,longitude_e6 INTEGER NOT NULL,altitude_dm INTEGER NOT NULL);
             INSERT INTO gps_track VALUES (100, 12345600, 67890100, 1220);",
        )
        .unwrap();
        drop(conn);
        let beside = || std::fs::read_dir(&*dir).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
        assert_eq!(beside(), ["gps.sqlite"], "the test's own base");
        // Looked at while it is open too: SQLite takes its files away as it closes.
        let conn = open(&db).unwrap();
        let points: i64 = conn.query_row("SELECT count(*) FROM gps_track", [], |r| r.get(0)).unwrap();
        assert_eq!((points, beside()), (1, vec!["gps.sqlite".into()]));
        drop(conn);
        // Also by its full path, on Windows "\\?\C:\…".
        for db in [&db, &db.canonicalize().unwrap()] {
            assert_eq!((read(db, 0, 200).unwrap().len(), beside()), (1, vec!["gps.sqlite".into()]), "{db:?}");
        }
    }

    /// E.50: nothing of a path is left for SQLite to read as a part of the address: neither the "?" of a
    /// full Windows path, nor the "//" of a share, which would be a server. Made-up paths.
    #[test]
    fn the_address_of_any_path() {
        for (path, encoded) in [
            (r"\\?\C:\made up\gps.sqlite", "%5C%5C%3F%5CC%3A%5Cmade%20up%5Cgps%2Esqlite"),
            (r"\\server.invalid\share\gps.sqlite", "%5C%5Cserver%2Einvalid%5Cshare%5Cgps%2Esqlite"),
            (r"\\?\UNC\server.invalid\share\%41#", "%5C%5C%3F%5CUNC%5Cserver%2Einvalid%5Cshare%5C%2541%23"),
            ("//server.invalid/share/è?vfs=x&y", "%2F%2Fserver%2Einvalid%2Fshare%2F%C3%A8%3Fvfs%3Dx%26y"),
        ] {
            assert_eq!(address(Path::new(path)), format!("file:{encoded}?immutable=1"), "{path}");
        }
    }

    /// A `gps.sqlite` comes from the card, not from us: a view in it must not reach the virtual
    /// tables and functions SQLite keeps for direct queries (audit 27/11, DS3).
    #[test]
    fn untrusted_schema() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gps-schema-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A virtual table (it lists the open databases with their paths), then a function.
        let views = ["SELECT 100, seq, seq, seq FROM pragma_database_list", "SELECT 100, rtreedepth(x'0001'), 0, 0"];
        for (i, view) in views.iter().enumerate() {
            let db = dir.join(format!("{i}.sqlite"));
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(&format!("CREATE VIEW gps_track(timestamp_s, latitude_e6, longitude_e6, altitude_dm) AS {view};"))
                .unwrap();
            drop(conn);
            let got = read(&db, 0, 1000);
            // Since views are refused (`only_a_plain_table`) the error comes before "unsafe use".
            assert!(got.is_err(), "{view}: {got:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Runs `read` in its own thread and gives up after `secs` (a test of an endless query must
    /// not hold up `cargo test`; the thread is then left running).
    fn read_within(db: &Path, secs: u64) -> Option<rusqlite::Result<Vec<Point>>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let db = db.to_path_buf();
        std::thread::spawn(move || tx.send(read(&db, 0, 1000)));
        rx.recv_timeout(std::time::Duration::from_secs(secs)).ok()
    }

    /// `gps_track` is read only when it is an ordinary table: a view can loop forever (a
    /// `WITH RECURSIVE` without end) and keep the thread busy for good, and a virtual table runs
    /// a module's code on the card's data (audit 27/11, DS3).
    #[test]
    fn only_a_plain_table() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gps-plain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The endless view gives timestamps outside the range read, so it only spins (nothing
        // piles up in the sort); the virtual table has a point that a plain read would return.
        let schemas = [
            "CREATE VIEW gps_track(timestamp_s, latitude_e6, longitude_e6, altitude_dm) AS \
             WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c) SELECT -n, 0, 0, 0 FROM c;",
            "CREATE VIRTUAL TABLE GPS_Track USING rtree_i32(timestamp_s, latitude_e6, longitude_e6, altitude_dm, x);\
             INSERT INTO gps_track VALUES (100, 1, 2, 3, 4);",
        ];
        let mut read_anyway = Vec::new();
        for (i, schema) in schemas.iter().enumerate() {
            let db = dir.join(format!("{i}.sqlite"));
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(schema).unwrap();
            drop(conn);
            // None: still reading after 10 s.
            let got = read_within(&db, 10);
            if !matches!(got, Some(Err(_))) {
                read_anyway.push(format!("{schema}: {got:?}"));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
        assert!(read_anyway.is_empty(), "{read_anyway:#?}");
    }

    /// Audit N26.1: a `gps.sqlite` with any number of points at the same moment gives so many at
    /// most: a file made on purpose filled the memory.
    #[test]
    fn points_have_a_limit() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gps-many-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("gps.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE gps_track (timestamp_s, latitude_e6, longitude_e6, altitude_dm);
             WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 200000) INSERT INTO gps_track SELECT 100, 1, 1, 1 FROM c;",
        )
        .unwrap();
        drop(conn);
        let got = read(&db, 0, 1000).unwrap().len();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(got, MOST);
    }
}
