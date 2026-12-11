//! Sizes, dates and times as the user reads them.

use crate::App;
use crate::i18n::I18n;

impl App {
    /// Modification date in the language's format (`date`).
    pub(crate) fn file_date(&self, modified: &str) -> Option<String> {
        date(&self.i18n, modified)
    }

    /// 850 KB, 3.9 MB, 6.1 GB (`size`).
    pub(crate) fn human_size(&self, bytes: u64) -> String {
        size(&self.i18n, bytes)
    }
}

/// Modification date in the computer's time zone, in the language's format. `modified` stays
/// as it arrived (the thumbnail cache needs it): see `parse_modified`.
pub(crate) fn date(i18n: &I18n, modified: &str) -> Option<String> {
    let local = parse_modified(modified)?.to_zoned(jiff::tz::TimeZone::system());
    Some(local.strftime(&i18n.t("date-format")).to_string())
}

/// 850 KB, 3.9 MB, 6.1 GB (1024-based, the language's decimal separator): GB from where MB would
/// be "1024.0 MB" (G1: a 2 GB video was "2048.0 MB"). The one function that writes the size of
/// a file or of a download (MB2: FFmpeg was "67 MB" where it was offered, in megabytes of a
/// million bytes, and "64.2 MB" in the Options); the limits in the texts are in the same unit.
/// Number and unit are kept on one line by a no-break space (`NBSP`, CAC: "10,7" at the end of a
/// line and "MB" alone under it).
pub(crate) fn size(i18n: &I18n, bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb / 1024.0 >= 1023.95 {
        return crate::view_memory::gigabytes(i18n, bytes);
    }
    let (n, unit) = if kb < 1024.0 { (format!("{kb:.0}"), "unit-kb") } else { (format!("{:.1}", kb / 1024.0), "unit-mb") };
    format!("{}{NBSP}{}", n.replace('.', &i18n.t("decimal-separator")), i18n.t(unit))
}

/// The space between a number and its unit in a size: lines are not broken there.
pub(crate) const NBSP: char = '\u{a0}';

/// `File::modified` as an instant: Unix seconds (servers, a phone that writes its time zone),
/// RFC 3339 (OpenDAL) or a date without a zone (a phone's clock, `mtp::phone_modified`), read
/// in the computer's time zone; "" = no date.
pub(crate) fn parse_modified(modified: &str) -> Option<jiff::Timestamp> {
    parse_modified_in(modified, &jiff::tz::TimeZone::system())
}

#[cfg(test)]
thread_local! {
    /// Dates read by `parse_modified_in` on this thread (audit 2.28: two for each comparison of a
    /// sort by date).
    pub(crate) static PARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `parse_modified`, a date without a zone read in `tz`.
pub(crate) fn parse_modified_in(modified: &str, tz: &jiff::tz::TimeZone) -> Option<jiff::Timestamp> {
    #[cfg(test)]
    PARSED.with(|n| n.set(n.get() + 1));
    if let Ok(secs) = modified.parse::<i64>() {
        return jiff::Timestamp::from_second(secs).ok();
    }
    let civil = || modified.parse::<jiff::civil::DateTime>().ok()?.to_zoned(tz.clone()).ok().map(|z| z.timestamp());
    modified.parse().ok().or_else(civil)
}

/// " px", " %": a unit after the number of a field or a slider, with its space (`unit-*`).
pub(crate) fn suffix(i18n: &I18n, unit: &str) -> String {
    format!(" {}", i18n.t(unit))
}

/// "40 s", "1 min 15 s", "2 h 5 min": the time left of a copy.
pub(crate) fn human_time(i18n: &I18n, secs: u64) -> String {
    let (h, min, s) = (i18n.t("unit-hours"), i18n.t("unit-minutes"), i18n.t("unit-seconds"));
    match secs {
        0..60 => format!("{secs} {s}"),
        60..3600 => format!("{} {min} {} {s}", secs / 60, secs % 60),
        _ => format!("{} {h} {} {min}", secs / 3600, secs % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn human_times() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            assert_eq!(super::human_time(&i18n, 40), "40 s");
            assert_eq!(super::human_time(&i18n, 75), "1 min 15 s");
            assert_eq!(super::human_time(&i18n, 7500), "2 h 5 min");
        }
    }

    /// The units after the editor's fields and sliders, as the code wrote them before (audit 1.18).
    #[test]
    fn field_units() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            assert_eq!(super::suffix(&i18n, "unit-px"), " px");
            assert_eq!(super::suffix(&i18n, "unit-percent"), " %");
            assert_eq!(i18n.t("unit-degrees"), "°");
        }
    }

    /// KB below 1 MB, MB below 1 GB, GB from there (G1: "2048.0 MB" before), with the decimal
    /// separator of each language.
    #[test]
    fn sizes() {
        const MB: u64 = 1 << 20;
        const GB: u64 = 1 << 30;
        let cases = [(1023 << 10, "1023 KB", "1023 KB"), (MB, "1.0 MB", "1,0 MB"), (1023 * MB + MB * 9 / 10, "1023.9 MB", "1023,9 MB"), (GB, "1.0 GB", "1,0 GB"), (6 * GB, "6.0 GB", "6,0 GB")];
        let (en, it) = (crate::i18n::I18n::new("en"), crate::i18n::I18n::new("it"));
        // Number and unit joined by a no-break space (CAC), written here as a plain one.
        let size = |i18n: &crate::i18n::I18n, bytes| {
            let said = super::size(i18n, bytes);
            assert!(!said.contains(' ') && said.contains(super::NBSP), "{said:?}");
            said.replace(super::NBSP, " ")
        };
        for (bytes, in_en, in_it) in cases {
            assert_eq!(size(&en, bytes), in_en, "{bytes}");
            assert_eq!(size(&it, bytes), in_it, "{bytes}");
        }
        assert_eq!(size(&en, GB + GB / 2), "1.5 GB");
        assert_eq!(size(&en, 850 << 10), "850 KB");
        assert_eq!(size(&it, 500 * MB), "500,0 MB");
        assert_eq!(size(&en, 1023 * MB), "1023.0 MB");
        // Never "1024.0 MB" just under 1 GB.
        assert_eq!(size(&en, GB - 1), "1.0 GB");
    }

    #[test]
    fn modified_formats() {
        let unix = super::parse_modified("1776333600").unwrap();
        let rfc = super::parse_modified("2026-04-16T10:00:00Z").unwrap();
        assert_eq!(unix, rfc);
        assert!(super::parse_modified("2026-04-16T10:00:00.123456789Z").is_some());
        // A phone's clock, without its zone (`mtp::phone_modified`).
        assert!(super::parse_modified("2026-11-24T10:30:05").is_some());
        assert!(super::parse_modified("").is_none());
    }
}
