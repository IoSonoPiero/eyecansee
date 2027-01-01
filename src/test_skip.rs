//! Tests only: a test that cannot run here because a tool is missing (libmpv, FFmpeg, a sound
//! output) says so (audit P.2): "SKIPPED <test>: <why>" on the screen, in a plain `cargo test` too.
//! libtest has no skipped tests: the test still counts as "ok" in its line and in the total, so
//! only these lines tell it from one that was run. What is missing is found out before the test,
//! never from what the test sees fail: a defect would pass for a missing tool. Two variables:
//! - `EYECANSEE_SKIPPED=<file>`: each skip adds a line "<test>: <why>" to that file, which the CI
//!   prints at the end of the tests;
//! - `EYECANSEE_NO_SKIP=1`: a skip is a failure, where the tools are known to be there (the
//!   Linux CI, `tools/build-appimage.sh --check`, with Ubuntu's libmpv and FFmpeg).

use std::io::Write;

/// The test running on this thread is skipped because of `why` ("no libmpv"): a failure with
/// `EYECANSEE_NO_SKIP`, otherwise written down. The test returns after it, or goes on without the
/// part that `why` names.
#[track_caller]
pub(crate) fn skip(why: &str) {
    let test = std::thread::current().name().unwrap_or("a test").to_string();
    let line = format!("{test}: {why}");
    say(&format!("SKIPPED {line}"));
    if let Some(list) = std::env::var_os("EYECANSEE_SKIPPED") {
        // One line per write: the tests that skip at the same time do not mix their lines.
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&list);
        let _ = file.and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    }
    assert!(!no_skip(std::env::var_os("EYECANSEE_NO_SKIP").as_deref()), "{line}, and EYECANSEE_NO_SKIP is set");
}

/// What the variable `var` says, to a test run by hand (`#[ignore]`) that is nothing without it: a failure where it is not
/// set, or the test would pass with nothing done.
#[track_caller]
pub(crate) fn needed(var: &str) -> std::ffi::OsString {
    std::env::var_os(var).unwrap_or_else(|| panic!("{var} is not set, and this test needs it: tools/ignored-tests.md"))
}

/// From here on the permissions of files and folders hold for this thread and those it starts, also
/// as root (the CI's container), who reads and writes everything: without it "the folder cannot be
/// written" is not tried there. At the top of the test, before a runtime starts its threads.
/// Not for a program the test starts: root gets its powers back at `execve`, so what a shell script
/// or FFmpeg can write says nothing of this thread. `own_folder` runs the test again in such a
/// program: called after it, in the child.
#[cfg(unix)]
pub(crate) fn as_a_user() {
    #[cfg(target_os = "linux")]
    {
        /// CAP_DAC_OVERRIDE and CAP_DAC_READ_SEARCH, what root passes over the permissions with.
        const PASS_OVER: u32 = 1 << 1 | 1 << 2;
        // _LINUX_CAPABILITY_VERSION_3 and this thread; then what it can do now, what it may take back
        // and what it leaves to a program, in two halves.
        let head = [0x2008_0522u32, 0];
        let mut can = [[0u32; 3]; 2];
        // SAFETY: the two structs of the calls as arrays of their fields, alive for both.
        let r = unsafe {
            let got = libc::syscall(libc::SYS_capget, head.as_ptr(), can.as_mut_ptr());
            // The second too: `access` answers root by it.
            can[0][0] &= !PASS_OVER;
            can[0][1] &= !PASS_OVER;
            (got, libc::syscall(libc::SYS_capset, head.as_ptr(), can.as_ptr()))
        };
        assert_eq!(r, (0, 0), "{}", std::io::Error::last_os_error());
    }
}

/// The largest file this process may write.
#[cfg(target_os = "linux")]
pub(crate) fn limit(bytes: u64) {
    let mut now = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: a valid struct, alive for both calls; the signal is only ignored.
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        assert_eq!(libc::getrlimit(libc::RLIMIT_FSIZE, &mut now), 0);
        now.rlim_cur = bytes.min(now.rlim_max);
        assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &now), 0);
    }
}

/// `line` on the screen, in one write: straight to the error output, which libtest does not capture
/// (it does `println!` and `eprintln!`, and shows them only if the test fails).
pub(crate) fn say(line: &str) {
    let _ = std::io::stderr().write_all(format!("{line}\n").as_bytes());
}

/// Why the `ffmpeg` in `PATH` cannot make the video of a test with `encoders`, if it cannot: the
/// one of Fedora runs, without libx264.
pub(crate) fn ffmpeg_lacks(encoders: &[&str]) -> Option<String> {
    let out = std::process::Command::new("ffmpeg").args(["-hide_banner", "-encoders"]).output();
    let Some(out) = out.ok().filter(|o| o.status.success()) else { return Some("no working ffmpeg".into()) };
    let list = String::from_utf8_lossy(&out.stdout);
    let has = |e: &str| list.lines().any(|l| l.split_whitespace().nth(1) == Some(e));
    let lacking: Vec<_> = encoders.iter().copied().filter(|e| !has(e)).collect();
    (!lacking.is_empty()).then(|| format!("no ffmpeg with {}", lacking.join(" and ")))
}

/// Whether the `ffmpeg` in `PATH` writes the rotation of the video `name`: not that of an MKV before
/// 6.1 (the CI's is the 4.4 of Ubuntu 22.04, where the program uses the downloaded one).
pub(crate) fn ffmpeg_turns(name: &str) -> bool {
    crate::video_turn::writes_rotation(name, crate::ffmpeg::system_version())
}

/// For a test that turns an MKV, where the `ffmpeg` in `PATH` is too old for it (`ffmpeg_turns`): the test
/// `name` runs again in a folder of its own with the one of the folder `EYECANSEE_RECENT_FFMPEG` first in
/// `PATH`, the FFmpeg the program downloads (the Linux CI, `tools/build-appimage.sh --check`). `true` in
/// the parent once it passed, and when it is skipped without that variable: the test returns (audit N11.2).
#[track_caller]
pub(crate) fn run_with_recent_ffmpeg(name: &str) -> bool {
    if ffmpeg_turns("a.mkv") {
        return false;
    }
    let Some(recent) = std::env::var_os("EYECANSEE_RECENT_FFMPEG") else {
        skip("ffmpeg older than 6.1, and EYECANSEE_RECENT_FFMPEG is not set");
        return true;
    };
    let old = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(recent.into()).chain(std::env::split_paths(&old))).unwrap();
    // `false` in the child, where that folder has no recent FFmpeg either: the test goes on and fails.
    crate::audit_family_1::own_folder_with(name, &[("PATH", path.as_os_str())])
}

/// Whether the variable's value asks for no skip: set and not empty or "0".
fn no_skip(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Fails as root without `as_a_user`: `unshare --user --map-root-user <test program> permissions_hold`.
#[cfg(unix)]
#[test]
fn permissions_hold_as_root_too() {
    use std::os::unix::fs::PermissionsExt;
    as_a_user();
    let dir = std::env::temp_dir().join(format!("eyecansee-as-a-user-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a"), b"made up").unwrap();
    let mode = |path: &std::path::Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(&dir.join("a"), 0o000);
    mode(&dir, 0o500);
    let here = (std::fs::read(dir.join("a")).is_err(), std::fs::write(dir.join("b"), b"").is_err());
    let there = std::thread::scope(|s| s.spawn(|| std::fs::write(dir.join("b"), b"").is_err()).join().unwrap());
    mode(&dir, 0o700);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((here, there), ((true, true), true), "(not read, not written), not written by another thread");
}

#[test]
fn no_skip_when_asked() {
    assert!(!no_skip(None));
    assert!(!no_skip(Some("".as_ref())) && !no_skip(Some("0".as_ref())));
    assert!(no_skip(Some("1".as_ref())));
}
