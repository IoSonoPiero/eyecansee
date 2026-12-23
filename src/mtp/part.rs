//! The hidden name a file has on a phone while it is written there in windows (`paced`, MT62): an
//! upload in windows cut short (the cable unplugged, EyeCanSee closed by force) leaves on the phone
//! what it had taken [Inference: Android's sources, not seen on a phone], where one in one piece
//! leaves nothing. Under its own name it read as the whole file, and under the hidden name of a
//! replaced file (`trash::save_names`) as a whole new version (`Store::recover`). So a file takes
//! its name only once whole (`Phone::send_whole`), and what a write cut short left goes at a
//! later listing of its folder, only when it is surely nobody's any more (`left_behind`).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use crate::source::File;
use crate::trash::settled;

/// How the hidden names begin; then the moment, the process and a number, so that no two writes
/// share one. Not the file's own name, which with more characters could be too long for a phone.
const PART: &str = ".EyeCanSee-part-";

/// The longest name MTP takes, in UTF-16 units: mtp-rs refuses a longer one before anything is sent.
const NAME_UNITS: usize = 254;

/// The hidden names of this process, and whether each is still being written.
static OURS: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());

/// Those of others seen by the listings (`left_behind`): phone and path, size and date, and since when.
static SEEN: Mutex<BTreeMap<String, (u64, String, Instant)>> = Mutex::new(BTreeMap::new());

/// A hidden name being written while it lives.
pub(super) struct Part(String);

impl Part {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let name = format!("{PART}{at}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        OURS.lock().unwrap().insert(name.clone(), true);
        Part(name)
    }

    pub(super) fn name(&self) -> &str {
        &self.0
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        OURS.lock().unwrap().insert(self.0.clone(), false);
    }
}

/// Whether a file named `name` of `size` bytes keeps its own name while it is written: an empty
/// one never goes in windows; one with a name too long is refused at once, not after it is sent.
pub(super) fn keeps_name(name: &str, size: u64) -> bool {
    size == 0 || name.encode_utf16().count() > NAME_UNITS
}

/// Is `name` exactly one that `Part::new` makes?
pub(super) fn is_part(name: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    name.strip_prefix(PART).is_some_and(|rest| rest.split('-').count() == 3 && rest.split('-').all(number))
}

/// Whether the hidden file `file` (`is_part`) of the phone `serial`, seen `now` by a listing, is
/// surely the rest of a write cut short: one of this process that is over, at once; one of
/// another EyeCanSee or another computer, which may still be writing it, only once it has stayed as
/// it is for five minutes under our eyes (`trash::settled`); a window lasts about 2 s.
pub(super) fn left_behind(serial: &str, file: &File, now: Instant) -> bool {
    match OURS.lock().unwrap().get(crate::source::name(&file.path)) {
        Some(writing) => !writing,
        None => settled(&mut SEEN.lock().unwrap(), &format!("{serial} {}", file.path), file, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The rests of writes cut short go only when surely ours and surely over; made-up names.
    #[test]
    fn mt62_only_a_write_surely_over_is_tidied_up() {
        let file = |name: &str, size| File { path: format!("Internal storage/DCIM/{name}"), size, modified: "2026-01-01T00:00:00".into() };
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let part = Part::new();
        let name = part.name().to_string();
        assert!(is_part(&name));
        assert!(!left_behind("made-up", &file(&name, 5), at(9999)), "being written by this process");
        drop(part);
        assert!(left_behind("made-up", &file(&name, 5), at(0)), "of this process, over");
        // Of another EyeCanSee: growing, then still, then still for five minutes.
        let other = |size| file(".EyeCanSee-part-1-2-3", size);
        for (size, s, gone) in [(5, 0, false), (9, 400, false), (9, 600, false), (9, 701, true)] {
            assert_eq!(left_behind("made-up", &other(size), at(s)), gone, "{size} bytes at {s} s");
        }
        for not_ours in ["EyeCanSee-part-1-2-3", ".EyeCanSee-part-", ".EyeCanSee-part-1-2", ".EyeCanSee-part-1-2-3.jpg", ".EyeCanSee-part-a-2-3", ".EyeCanSee-part-1-2-3-4", ".mtp-rs-date-probe-1.tmp"] {
            assert!(!is_part(not_ours), "{not_ours}");
        }
        assert!(keeps_name("a.jpg", 0) && keeps_name(&"a".repeat(255), 1) && !keeps_name(&"a".repeat(254), 1));
    }
}
