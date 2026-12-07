//! Tests only: a test that cannot run here because a tool is missing (libmpv, FFmpeg) says so
//! (audit P.2). Without `--nocapture` its "skipped" line is hidden and the test counts as passed,
//! so a green CI said nothing about the video player. Two variables:
//! - `EYECANSEE_SKIPPED=<file>`: each skip adds a line "<test>: <why>" to that file, which the CI
//!   prints at the end of the tests;
//! - `EYECANSEE_NO_SKIP=1`: a skip is a failure, where the tools are known to be there (the
//!   Linux CI, `tools/build-appimage.sh --check`, with Ubuntu's libmpv and FFmpeg).

use std::io::Write;

/// The test running on this thread is skipped because of `why` ("no libmpv"): a failure with
/// `EYECANSEE_NO_SKIP`, otherwise written down. The test returns after it.
#[track_caller]
pub(crate) fn skip(why: &str) {
    let test = std::thread::current().name().unwrap_or("a test").to_string();
    let line = format!("{test}: {why}");
    println!("skipped: {why}");
    if let Some(list) = std::env::var_os("EYECANSEE_SKIPPED") {
        // One line per write: the tests that skip at the same time do not mix their lines.
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&list);
        let _ = file.and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    }
    assert!(!no_skip(std::env::var_os("EYECANSEE_NO_SKIP").as_deref()), "{line}, and EYECANSEE_NO_SKIP is set");
}

/// Whether the variable's value asks for no skip: set and not empty or "0".
fn no_skip(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

#[test]
fn no_skip_when_asked() {
    assert!(!no_skip(None));
    assert!(!no_skip(Some("".as_ref())) && !no_skip(Some("0".as_ref())));
    assert!(no_skip(Some("1".as_ref())));
}
