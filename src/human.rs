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
    let local = parse_modified(modified)?.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(local.strftime(&i18n.t("date-format")).to_string())
}

/// 43 bytes, 850 KB, 3.9 MB, 6.1 GB (1024-based, the language's decimal separator): the bytes under
/// 1 KB (D497: a file of 43 bytes was "0 KB"), GB from where MB would
/// be "1024.0 MB" (G1: a 2 GB video was "2048.0 MB"). The one function that writes the size of
/// a file or of a download (MB2: FFmpeg was "67 MB" where it was offered, in megabytes of a
/// million bytes, and "64.2 MB" in the Options); the limits in the texts are in the same unit.
/// Number and unit are kept on one line by a no-break space (`NBSP`, CAC: "10,7" at the end of a
/// line and "MB" alone under it).
pub(crate) fn size(i18n: &I18n, bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes}{NBSP}{}", bytes_word(i18n, bytes));
    }
    let kb = bytes as f64 / 1024.0;
    if kb / 1024.0 >= 1023.95 {
        return crate::view_memory::gigabytes(i18n, bytes);
    }
    let (n, unit) = if kb < 1024.0 { (format!("{kb:.0}"), "unit-kb") } else { (format!("{:.1}", kb / 1024.0), "unit-mb") };
    format!("{}{NBSP}{}", n.replace('.', &i18n.t("decimal-separator")), i18n.t(unit))
}

/// "bytes" after the number `n`, "byte" after one.
pub(crate) fn bytes_word(i18n: &I18n, n: u64) -> String {
    i18n.t_args("meta-bytes", &[("n", &n.to_string())])
}

/// A number as it is saved, with a dot ("44.1", "f/1.8"), in the language's decimal separator (MBN).
pub(crate) fn decimal(i18n: &I18n, n: &str) -> String {
    n.replace('.', &i18n.t("decimal-separator"))
}

/// A number field with the language's decimal separator, shown and typed; a dot typed is a
/// decimal point too (MBN: "21.0" in Italian, and "12,5" typed was not taken). Otherwise as
/// egui's own: the same decimals (`format_with_decimals_in_range`), spaces ignored.
pub(crate) fn decimals<'a>(field: eframe::egui::DragValue<'a>, i18n: &I18n) -> eframe::egui::DragValue<'a> {
    let sep = i18n.t("decimal-separator");
    let typed = sep.clone();
    field.custom_formatter(move |v, decimals| eframe::egui::emath::format_with_decimals_in_range(v, decimals).replace('.', &sep)).custom_parser(move |s| parse_decimal(s, &typed))
}

/// A number typed, with `sep` or a dot before the decimals; spaces ignored and the minus sign
/// (U+2212) a minus, as in egui's own parser.
pub(crate) fn parse_decimal(s: &str, sep: &str) -> Option<f64> {
    s.replace(sep, ".").chars().filter(|c| !c.is_whitespace()).map(|c| if c == '\u{2212}' { '-' } else { c }).collect::<String>().parse().ok()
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
    let civil = || modified.parse::<jiff::civil::DateTime>().ok()?.to_zoned_datetime(tz.clone()).ok().map(|z| z.timestamp());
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

/// For the tests of the number fields: the texts `draw` shows in a bare context, before `typed`
/// is written in the first number field that Tab reaches and Enter is pressed (MBN).
#[cfg(test)]
pub(crate) fn type_in_first_field(draw: impl FnMut(&mut eframe::egui::Ui), typed: &str) -> Vec<String> {
    type_in_field(draw, 0, typed)
}

/// As `type_in_first_field`, in the number field after `skip` others reached with Tab.
#[cfg(test)]
pub(crate) fn type_in_field(mut draw: impl FnMut(&mut eframe::egui::Ui), skip: usize, typed: &str) -> Vec<String> {
    use eframe::egui;
    fn texts(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| draw(ui));
        out.textures_delta.clear();
        let mut said = Vec::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut said));
        said
    };
    let key = |key| [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }).to_vec();
    frame(Vec::new());
    let shown = frame(Vec::new());
    let mut fields = Vec::new();
    for _ in 0..30 {
        let focused = ctx.memory(|m| m.focused());
        if ctx.text_edit_focused() && !fields.contains(&focused) {
            fields.push(focused);
            if fields.len() > skip {
                break;
            }
        }
        frame(key(egui::Key::Tab));
    }
    assert!(fields.len() > skip && ctx.text_edit_focused(), "number field {skip} not reached with Tab");
    frame(vec![egui::Event::Text(typed.to_string())]);
    frame(key(egui::Key::Enter));
    frame(Vec::new());
    shown
}

#[cfg(test)]
mod tests {
    /// MBN: what a number field writes is read back in each language; in Italian a dot is a
    /// decimal point too; in English a comma is not taken, as before.
    #[test]
    fn decimals_typed() {
        assert_eq!(super::parse_decimal(" 12,5 ", ","), Some(12.5));
        assert_eq!(super::parse_decimal("12.5", ","), Some(12.5));
        assert_eq!(super::parse_decimal("\u{2212}3,25", ","), Some(-3.25));
        assert_eq!(super::parse_decimal("12.5", "."), Some(12.5));
        assert_eq!(super::parse_decimal("12,5", "."), None);
        for (lang, n) in [("en", "44.1"), ("it", "44,1")] {
            assert_eq!(super::decimal(&crate::i18n::I18n::new(lang), "44.1"), n);
        }
    }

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
        // Audit 30/12 N51.6 (D497): the bytes under 1 KB, never "0 KB".
        for (bytes, in_en, in_it) in [(0, "0 bytes", "0 byte"), (1, "1 byte", "1 byte"), (43, "43 bytes", "43 byte"), (1023, "1023 bytes", "1023 byte"), (1024, "1 KB", "1 KB")] {
            assert_eq!((size(&en, bytes), size(&it, bytes)), (in_en.into(), in_it.into()));
        }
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
