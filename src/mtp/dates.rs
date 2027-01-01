//! The dates of a phone's files, as it gives them (`phone_modified`) and as they are sent to it
//! (`wire_date`). Moved out of `mtp.rs` on 2026-12-26, without changes.

/// A phone date as `File::modified`, part of the key of its thumbnails. Usually the phone does
/// not write the time zone (mtp-rs: `to_unix_seconds` = `None`): its clock time as it is,
/// "2026-11-24T10:30:05", read in the computer's time zone only to be shown and sorted
/// (`human::parse_modified`). Converted here, the key changed with the computer's zone, and every
/// thumbnail of the phone was made again (audit 2.13). With its zone: Unix seconds.
pub(super) fn phone_modified(m: mtp_rs::DateTime) -> String {
    if let Some(seconds) = m.to_unix_seconds() {
        return seconds.to_string();
    }
    let civil = jiff::civil::DateTime::new(m.year as i16, m.month as i8, m.day as i8, m.hour as i8, m.minute as i8, m.second as i8, 0);
    civil.map(|c| c.to_string()).unwrap_or_default()
}

/// `t` as the date of a file sent to a phone: in UTC ("Z"), which Android reads as such whatever
/// its zone (Redmi Note 9 Pro, internal storage and SD card, 6/12/2026), and which mtp-rs (0.39)
/// gives Windows (WPD) as that instant in the computer's zone. `None`, so the file goes without a
/// date (today's), for one that would fail the whole upload: before `FIRST_WIRE_DATE`, which WPD
/// refuses, or after 9999, which MTP cannot write.
pub(super) fn wire_date(t: std::time::SystemTime) -> Option<mtp_rs::DateTime> {
    let secs = jiff::Timestamp::try_from(t).ok()?.as_second();
    if secs < FIRST_WIRE_DATE {
        return None;
    }
    mtp_rs::DateTime::from_unix_seconds(secs, mtp_rs::UtcOffset::UTC)
}

/// 2/1/1900 0:00 UTC: WPD takes a date as an OLE date, which begins after 30/12/1899 in the
/// computer's zone (mtp-rs `datetime_to_ole_date`), and refuses one before.
const FIRST_WIRE_DATE: i64 = -2_208_902_400;
