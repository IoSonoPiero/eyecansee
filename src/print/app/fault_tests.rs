//! A fault (a panic) in the work of a print, while its sheets are counted or once the print
//! window is past: the print ends with an error in the error bar, and File > Print… and Ctrl + P
//! print again. They did nothing, said nothing, until the app was closed (audit 15/12, E.3).

use crate::audit_family_1::{Harness, folder, own_folder};

/// Made-up photos whose work panics, in the tests only: while counted, while printed (after
/// EyeCanSee's print window, before the system's, never opened by a test).
pub(super) const COUNTING: &str = "fault-while-counting.png";
pub(super) const PRINTING: &str = "fault-while-printing.png";

/// The work of a print with `name` among its files panics, as a decoder could.
pub(super) fn fault(paths: &[String], name: &str) {
    if paths.iter().any(|p| p.ends_with(name)) {
        panic!("a fault made up for the tests: {name}");
    }
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_fault_ends_the_print() {
    if own_folder("print::app::fault_tests::print_fault_ends_the_print") {
        return;
    }
    let mut names: Vec<String> = (0..25).map(|i| format!("p{i:02}.png")).collect();
    names.extend([COUNTING.to_string(), PRINTING.to_string()]);
    let dir = folder("print-fault", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 27, "the files listed");
    let ctx = h.ctx.clone();
    let choose = |h: &mut Harness, ours: &dyn Fn(&str) -> bool| h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| ours(p)).collect();
    for name in [COUNTING, PRINTING] {
        h.app.error = None;
        choose(&mut h, &|p| p.ends_with(name));
        h.app.ask_print(&ctx);
        assert!(h.app.print.running, "{name}: not started");
        if name == PRINTING {
            h.until(|a| a.print.asking.is_some(), "the print window");
            h.key(eframe::egui::Key::Enter);
            assert!(h.app.print.asking.is_none() && h.app.print.running, "Enter did not print");
        }
        h.until(|a| !a.print.running, &format!("{name}: the print ended"));
        // Our sentence, and under it in brackets the text of the fault (audit 15/12, E.2).
        let raw = format!("a fault in the print: a fault made up for the tests: {name}");
        assert_eq!(h.app.error.as_deref(), Some(format!("{}\n({raw})", h.app.i18n.t("print-failed-other")).as_str()), "{name}");
        // Again, 25 photos: EyeCanSee's print window, never the system's.
        choose(&mut h, &|p| crate::source::name(p).starts_with('p'));
        h.app.ask_print(&ctx);
        h.until(|a| a.print.asking.is_some(), &format!("{name}: Ctrl + P again"));
        h.app.print.asking = None;
    }
}

/// A print that failed, as the error bar says it (audit 15/12, E.2): an error the system gave
/// in our words inside "Cannot print: …"; anything else our sentence, and under it in brackets
/// the text as it came, small and fainter (`error_bar::bar_parts`), never English in the
/// sentence. Texts of the print on Linux, as `print::linux` makes them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn print_failed_said_plainly() {
    if own_folder("print::app::fault_tests::print_failed_said_plainly") {
        return;
    }
    let dir = folder("print-failed", &["a.png"]);
    let mut h = Harness::new(&dir);
    let ctx = h.ctx.clone();
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        let other = h.app.i18n.t("print-failed-other");
        assert!(!other.contains('*') && other.contains(": "), "{lang}: {other}");
        let raws = ["the print window gave no answer", "the print window ended (3)", "the print ended (2)", "org.freedesktop.DBus.Error.NoReply: Did not receive a reply (made up for the tests)"];
        for raw in raws {
            h.app.on_printed(&ctx, crate::print::Outcome::Failed(raw.to_string()));
            let said = h.app.error.take().unwrap_or_default();
            assert_eq!(said, format!("{other}\n({raw})"), "{lang}");
            let parts = crate::error_bar::bar_parts(&said);
            assert_eq!(parts.detail, vec![format!("({raw})").as_str()], "{lang}: {said}");
        }
        // A fault with lines of its own: on one line, so it is still the detail.
        h.app.on_printed(&ctx, crate::print::Outcome::Failed("a fault in the print: first\nsecond".into()));
        assert_eq!(h.app.error.take().unwrap_or_default(), format!("{other}\n(a fault in the print: first second)"), "{lang}");
        // Refused by the system: our words, the system's text only in the log.
        // As `print_win` says a step refused, with the system's own code of "access denied".
        let denied = format!("{} (StartDoc)", std::io::Error::from_raw_os_error(if cfg!(windows) { 5 } else { 13 }));
        h.app.on_printed(&ctx, crate::print::Outcome::Failed(denied));
        assert_eq!(h.app.error.take(), Some(h.app.i18n.t_args("print-failed", &[("detail", &h.app.i18n.t("fault-denied-brief"))])), "{lang}");
    }
}
