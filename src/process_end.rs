//! The end of the process once EyeCanSee has finished (settings saved, window gone, or the
//! pictures of a screenshot run written), without the exit handlers of the C and C++ libraries.

/// Ends the process with `code`. On Unix through `_exit`: `exit` runs the handlers and static
/// destructors of the libraries while other threads may still be inside them, and crashed there
/// (libmpv's with a video open; libheif's objects destroyed under a thumbnail, a picture or a
/// preview of Convert still being read). The output of Rust and C still waiting is written
/// first; the log is written line by line and needs nothing. On Windows `TerminateProcess`.
pub(crate) fn now(code: i32) -> ! {
    use std::io::Write;
    log!("process ends, code {code}");
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    #[cfg(unix)]
    // SAFETY: `fflush(NULL)` writes every C stream still open; `_exit` ends the process at once
    // and never returns.
    unsafe {
        libc::fflush(std::ptr::null_mut());
        libc::_exit(code)
    }
    // SAFETY: the pseudo handle of this process; it does not return. Not `exit`: that runs the
    // libraries' detach with the other threads cut off, one of them maybe inside WPD.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        TerminateProcess(GetCurrentProcess(), code as u32);
    }
    #[cfg(not(unix))]
    std::process::exit(code)
}

/// The process ends in `limit` even if its end is held up meanwhile (see `App::closed`).
pub(crate) fn within(limit: std::time::Duration) {
    crate::logging::spawn_named("process-end", move || {
        std::thread::sleep(limit);
        log!("still here {} s after the close", limit.as_secs());
        now(0);
    });
}

#[cfg(test)]
mod tests {
    const CHILD: &str = "EYECANSEE_PROCESS_END_CHILD";

    #[cfg(unix)]
    extern "C" fn handler() {
        let text = b"exit handler ran";
        // SAFETY: a valid buffer of that length, written to standard output.
        unsafe { libc::write(1, text.as_ptr().cast(), text.len()) };
    }

    /// The output waiting in Rust's and C's buffers arrives, the code is the one given, and the
    /// exit handlers of the libraries do not run (on Unix).
    #[test]
    fn output_written_code_kept_no_exit_handlers() {
        if std::env::var_os(CHILD).is_some() {
            #[cfg(unix)]
            // SAFETY: `handler` is a plain function with no arguments; `printf` gets a C string
            // without format specifiers.
            unsafe {
                libc::atexit(handler);
                libc::printf(c"c-half ".as_ptr());
            }
            // No newline: it stays in Rust's buffer until flushed.
            print!("rust-half");
            super::now(7);
        }
        let name = format!("{}::output_written_code_kept_no_exit_handlers", module_path!().split_once("::").unwrap().1);
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(7), "{stdout}");
        assert!(stdout.contains("rust-half"), "Rust's output lost:\n{stdout}");
        #[cfg(unix)]
        {
            assert!(stdout.contains("c-half"), "C's output lost:\n{stdout}");
            assert!(!stdout.contains("exit handler ran"), "the exit handlers ran:\n{stdout}");
        }
    }

    /// A phone Windows no longer answers for held the end of EyeCanSee: the window was gone, the
    /// process stayed for minutes (Piero, 13/12). Held up, it ends all the same.
    #[test]
    fn ends_while_held_up() {
        if std::env::var_os(CHILD).is_some() {
            super::within(std::time::Duration::from_millis(300));
            std::thread::sleep(std::time::Duration::from_secs(10));
            std::process::exit(3);
        }
        let name = format!("{}::ends_while_held_up", module_path!().split_once("::").unwrap().1);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name.as_str(), "--exact", "--test-threads=1"])
            .env(CHILD, "1")
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(0), "still there after 10 s, held up");
    }
}
