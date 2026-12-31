//! Tests only: the configuration and data folders of a test process, never the user's. Before,
//! the tests read and wrote `~/.config/eyecansee` and `~/.local/share/eyecansee`, and with
//! `--features test-copy` the folders of the test copy in use (`eyecansee-prova`): there two PDF
//! tests found the downloaded PDF engine and failed (11/12/2026). The cache has its own
//! (`thumbcache::cache_dir`).

use std::path::PathBuf;

thread_local! {
    /// How many bytes each one of a file stands for, on the thread of the test, where a size counts
    /// (`transfer::fat`, `file_undo::back_with`, `view_memory::read_within`): on Windows a file made as
    /// long as those, even empty, takes all its room on the disk.
    pub(crate) static EACH_BYTE: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

/// Set on a copy of the test program whose `XDG_CONFIG_HOME`/`XDG_DATA_HOME` (Windows `APPDATA`/
/// `LOCALAPPDATA`) are folders of its test: those are used, as with `AUDIT_ENV` (`own_folder`).
pub(crate) const FROM_ENV: &str = "EYECANSEE_TEST_FOLDERS_FROM_ENV";

/// The tests that ask for the downloaded FFmpeg or video engine (`ffmpeg_matrix_live`,
/// `video_live`, the HEIC tests with a real FFmpeg): these read the user's data folder, where it is.
const DOWNLOADED: [&str; 2] = ["EYECANSEE_FFMPEG_DOWNLOADED", "EYECANSEE_MPV_DOWNLOADED"];

/// The folder that takes the place of the user's `kind` ("config", "data") in this test process,
/// made by whoever writes there, as the user's. `None` only where the environment says which
/// folder to use: a run with folders of its own (`AUDIT_ENV`, `FROM_ENV`), or, for the data, a
/// test of the downloaded add-ons.
/// ponytail: left in the temporary folder, which the system clears, as the cache's.
pub(crate) fn own(kind: &str) -> Option<PathBuf> {
    tidy();
    let set = |v: &str| std::env::var_os(v).is_some();
    if set("AUDIT_ENV") || set(FROM_ENV) || (kind == "data" && DOWNLOADED.iter().any(|v| set(v))) {
        return None;
    }
    Some(std::env::temp_dir().join(format!("eyecansee-test-{kind}-{}", std::process::id())))
}

/// The folders of a test process in the temporary folder, `<prefix><process>`: its cache
/// (`thumbcache::cache_dir`), its configuration and its data (`own`), its `~/.ssh` (`test_live::ssh_dir`).
const LEFT: [&str; 4] = ["eyecansee-test-cache-", "eyecansee-test-config-", "eyecansee-test-data-", "eyecansee-test-ssh-"];

/// TD24B: once in a test process, at the first folder of its own asked, the folders of `LEFT`
/// of the test processes that are over are taken out of the temporary folder. They stayed at
/// every run, and after a run stopped by force (on Windows 11 on 7/12 there were eight caches). Those
/// of a process still running (other test runs at the same time) stay, and so does any process
/// not known to be over.
pub(crate) fn tidy() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let gone = tidy_in(&std::env::temp_dir(), std::process::id(), running);
        if !gone.is_empty() {
            eprintln!("left by test runs that are over, removed: {gone:?}");
        }
    });
}

/// In `temp`, the folders of `LEFT` of processes other than `me` that `running` says are over
/// taken out; their names. Only a name of `LEFT` followed by a process number, nothing else.
fn tidy_in(temp: &std::path::Path, me: u32, running: impl Fn(u32) -> bool) -> Vec<String> {
    let Ok(items) = std::fs::read_dir(temp) else { return Vec::new() };
    let mut gone = Vec::new();
    for item in items.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let Some(pid) = LEFT.iter().find_map(|p| name.strip_prefix(p)).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse::<u32>().ok()) else { continue };
        if pid == me || running(pid) || !item.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if std::fs::remove_dir_all(item.path()).is_ok() {
            gone.push(name);
        }
    }
    gone
}

/// Whether process `pid` may still be running: false only when the system says there is none.
/// Linux: no `/proc/<pid>` where `/proc` is there.
#[cfg(target_os = "linux")]
fn running(pid: u32) -> bool {
    let not_there = |p: &str| std::fs::metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    !std::path::Path::new("/proc/self").exists() || !not_there(&format!("/proc/{pid}"))
}

/// Windows: no process with that number (`OpenProcess` refuses it as a wrong parameter), or one
/// that has ended and is only held open by someone (an exit code other than `STILL_ACTIVE`). A
/// process of another user, which cannot be opened, is running.
#[cfg(windows)]
fn running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: no pointers; a null handle is the failure, read at once with `GetLastError`.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        // SAFETY: no arguments; the error of the call just made on this thread.
        return unsafe { GetLastError() } != ERROR_INVALID_PARAMETER;
    }
    let mut code = 0u32;
    // SAFETY: `process` is open for `PROCESS_QUERY_LIMITED_INFORMATION`; `code` is valid for writes.
    let read = unsafe { GetExitCodeProcess(process, &raw mut code) } != 0;
    // SAFETY: the handle was opened here, is valid and is closed once.
    unsafe { CloseHandle(process) };
    !read || code == STILL_ACTIVE as u32
}

/// Other systems: never known to be over, nothing removed.
#[cfg(not(any(target_os = "linux", windows)))]
fn running(_pid: u32) -> bool {
    true
}

/// A folder of a test's own in the temporary folder, `<name>-<process>`, made empty; removed when
/// it is dropped, at the end of the test, also when the test fails (TD24, 16/12: two folders of
/// the PDF engine's tests were left at every run, in a `/tmp` kept in memory).
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The folder with the rights `mode` until dropped, then 0755 again, also when the test fails
/// meanwhile: without them its folder could not be removed (audit 30/12 N28.d6, N29.3).
#[cfg(unix)]
pub(crate) struct Shut(PathBuf);

#[cfg(unix)]
impl Shut {
    pub(crate) fn new(dir: &std::path::Path, mode: u32) -> Shut {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
        Shut(dir.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for Shut {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

#[cfg(test)]
mod tests {
    /// Set on the copy of the test program `nothing_left_in_the_temporary_folder` starts: there
    /// `fails_on_purpose` fails.
    const FAIL: &str = "EYECANSEE_TEST_FAIL_ON_PURPOSE";

    /// Passes, except in that copy: a folder of its own, then a failure.
    #[test]
    fn fails_on_purpose() {
        if std::env::var_os(FAIL).is_some() {
            let dir = super::Scratch::new("eyecansee-fails-on-purpose");
            std::fs::write(dir.join("a file.txt"), "made up for the tests").unwrap();
            panic!("failing on purpose");
        }
    }

    /// TD24: tests that pass and a test that fails leave none of their folders in the temporary
    /// folder (the cache of the test process, `thumbcache::cache_dir`, is left on purpose). Run in
    /// a copy of the test program whose temporary folder is one of this test's own.
    #[cfg(feature = "pdf")]
    #[test]
    fn nothing_left_in_the_temporary_folder() {
        let temp = super::Scratch::new("eyecansee-nothing-left");
        let tests = ["test_folders::tests::fails_on_purpose", "pdf_engine::tests::a_wrong_program_is_refused", "pdf_engine::tests::the_password_of_a_pdf"];
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(tests)
            .args(["--exact", "--test-threads=1"])
            .env(FAIL, "1")
            .envs(["TMPDIR", "TMP", "TEMP"].map(|v| (v, &*temp)))
            .output()
            .unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(said.contains("2 passed; 1 failed") && said.contains("failing on purpose"), "{said}");
        let left: Vec<String> = std::fs::read_dir(&*temp)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with("eyecansee-test-cache-"))
            .collect();
        assert!(left.is_empty(), "left in the temporary folder: {left:?}\n{said}");
    }

    /// TD24B: only the folders of `LEFT` of processes over go; not those of a process running, nor
    /// this process's, nor names that only look like them, nor a file. The process numbers are
    /// made up for the test: 111 and 333 over, 222 running.
    #[test]
    fn only_the_folders_of_test_runs_over_go() {
        let temp = super::Scratch::new("eyecansee-tidy-names");
        let me = 999;
        let dirs = ["eyecansee-test-cache-111", "eyecansee-test-config-222", "eyecansee-test-data-333", "eyecansee-test-cache-999", "eyecansee-test-cache-111x", "eyecansee-test-cache-", "eyecansee-test-cachex-111", "eyecansee-pdf-engine-missing-111", "eyecansee-test-cache--111"];
        for d in dirs {
            std::fs::create_dir_all(temp.join(d).join("inside")).unwrap();
        }
        std::fs::write(temp.join("eyecansee-test-data-111"), "a file, made up for the tests").unwrap();
        let mut gone = super::tidy_in(&temp, me, |pid| pid == 222);
        gone.sort();
        assert_eq!(gone, ["eyecansee-test-cache-111", "eyecansee-test-data-333"]);
        let mut left: Vec<String> = std::fs::read_dir(&*temp).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let mut kept: Vec<&str> = dirs.iter().copied().filter(|d| !gone.iter().any(|g| g == d)).chain(["eyecansee-test-data-111"]).collect();
        kept.sort_unstable();
        assert_eq!(left, kept);
    }

    /// TD24B with a real test run: a copy of the test program, with a temporary folder of this
    /// test's own, takes out at its start the cache and the data left by a run that is over (a
    /// copy of the test program started and waited for), and leaves the configuration of this
    /// process, which is running, and a name that only looks like one of them.
    #[test]
    fn a_test_run_takes_out_what_runs_over_left() {
        let temp = super::Scratch::new("eyecansee-tidy-run");
        let run = |test: &str| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([test, "--exact", "--test-threads=1"])
                .envs(["TMPDIR", "TMP", "TEMP"].map(|v| (v, &*temp)))
                .env_remove("AUDIT_ENV")
                .env_remove(super::FROM_ENV)
                .spawn()
                .unwrap()
        };
        let mut over = run("test_folders::tests::fails_on_purpose");
        let (dead, me) = (over.id(), std::process::id());
        assert!(over.wait().unwrap().success());
        assert!(!super::running(dead), "a process over");
        assert!(super::running(me), "this process");
        let made = [format!("eyecansee-test-cache-{dead}"), format!("eyecansee-test-data-{dead}"), format!("eyecansee-test-config-{me}"), format!("eyecansee-test-data-{dead}-copy")];
        for d in &made {
            std::fs::create_dir_all(temp.join(d)).unwrap();
            std::fs::write(temp.join(d).join("thumbs.db"), "made up for the tests").unwrap();
        }
        assert!(run("test_folders::tests::the_tests_never_use_the_users_folders").wait().unwrap().success());
        let there = |d: &String| temp.join(d).exists();
        assert_eq!(made.each_ref().map(there), [false, false, true, true], "{made:?}");
    }

    /// The configuration and data of the tests: in this process's temporary folders, never the
    /// user's (`~/.config`, `~/.local/share`, `%APPDATA%`, `%LOCALAPPDATA%`).
    #[test]
    fn the_tests_never_use_the_users_folders() {
        if std::env::var_os("AUDIT_ENV").is_some() || std::env::var_os(super::FROM_ENV).is_some() {
            return;
        }
        let temp = std::env::temp_dir();
        let config = crate::settings::config_path("settings.json").unwrap();
        assert!(config.starts_with(&temp), "{config:?}");
        if !super::DOWNLOADED.iter().any(|v| std::env::var_os(v).is_some()) {
            let data = crate::component::dir().unwrap();
            assert!(data.starts_with(&temp), "{data:?}");
        }
    }
}
