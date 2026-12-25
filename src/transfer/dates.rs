//! The dates of the originals of a phone, a server or a folder under gvfs, for their copies (DATTEL,
//! 25/12): a copy keeps its original's date, and theirs came with the time of the copy. They are
//! noted as the paste reads the sizes, in the same answers (`last_look::size`, `Store::walk`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::SystemTime;

/// The dates of files, by path.
#[derive(Default)]
pub struct Dates(Mutex<HashMap<String, SystemTime>>);

impl Dates {
    /// The file `path` has the date `modified`, as its listing writes it (`File::modified`).
    pub(crate) fn saw(&self, path: &str, modified: &str) {
        if let Some(date) = instant(modified, &jiff::tz::TimeZone::system()) {
            self.0.lock().unwrap().insert(path.to_string(), date);
        }
    }

    /// The date of `path`; `None` where it is not known, and its copy has the time of the copy.
    pub(super) fn of(&self, path: &str) -> Option<SystemTime> {
        self.0.lock().unwrap().get(path).copied()
    }
}

/// 1/1/1971 UTC: a date before is that of a device that has none (0, 1/1/1970 in any zone).
const FIRST: i64 = 365 * 86_400;

/// The instant `modified`, read as the grid does (a phone's clock in the zone `tz`), so that the copy
/// shows the same date; `None` for one missing or not to be believed.
fn instant(modified: &str, tz: &jiff::tz::TimeZone) -> Option<SystemTime> {
    let date = crate::human::parse_modified_in(modified, tz).filter(|date| date.as_second() >= FIRST)?;
    SystemTime::try_from(date).ok()
}

#[cfg(test)]
mod tests;
