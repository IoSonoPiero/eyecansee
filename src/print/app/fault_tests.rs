//! A fault (a panic) in the work of a print, while its sheets are counted or once the print
//! window is past: the print ends with an error in the error bar, and File > Print… and Ctrl + P
//! print again. They did nothing, said nothing, until the app was closed (audit 15/12, E.3).

use crate::audit_family_1::{Harness, folder, own_folder};

/// Made-up photos whose work panics, in the tests only: while counted, while printed (before
/// the system's print window, never opened by a test).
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
        h.until(|a| !a.print.running, &format!("{name}: the print ended"));
        assert!(h.app.error.is_some(), "{name}: nothing said");
        // Again, 25 photos: the question before many sheets, never the system's print window.
        choose(&mut h, &|p| crate::source::name(p).starts_with('p'));
        h.app.ask_print(&ctx);
        h.until(|a| a.print.asking.is_some(), &format!("{name}: Ctrl + P again"));
        h.app.print.asking = None;
    }
}
