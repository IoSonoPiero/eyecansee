//! Windows: the copy that the installer put on the computer holds a named mutex for as long as it
//! runs, the way Inno Setup has a program tell that it is running (its `AppMutex`): the uninstaller
//! asks for it to be closed instead of leaving a program in use behind (`tools/eyecansee.iss`,
//! `CloseFirst`). Only that copy: the zip, Scoop's, the Store's and the test copy, which the
//! uninstaller does not remove, do not stop it.

use std::path::Path;

/// The mutex, the same name as in `tools/eyecansee.iss` (test in `installer_check.rs`). Of the
/// session: without `Global\`, a copy open in another user's session is not seen.
const NAME: &str = "EyeCanSee.Installed.Running";

/// The installer leaves its uninstaller next to the exe (as `Kind::in_folder`).
fn installed(dir: &Path) -> bool {
    dir.join("unins000.exe").is_file()
}

/// At start: the mutex made, or the one of another window opened. Never closed, as Inno Setup's
/// help asks: Windows does it once the process has ended, so the exe is free by then.
pub(crate) fn hold() {
    if std::env::current_exe().ok().is_some_and(|exe| exe.parent().is_some_and(installed)) && !make(NAME) {
        log!("the uninstaller will not see this window: {}", std::io::Error::last_os_error());
    }
}

fn make(name: &str) -> bool {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: no security attributes; `name` ends with a NUL and lives through the call.
    !unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) }.is_null()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the mutex `name` is there, asked as Inno Setup's `CheckForMutexes` does.
    fn there(name: &str) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: `name` ends with a NUL and lives through the call.
        let mutex = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
        // SAFETY: opened just above, closed once.
        !mutex.is_null() && unsafe { CloseHandle(mutex) } != 0
    }

    #[test]
    fn the_mutex_is_seen_while_the_program_runs() {
        let name = format!("EyeCanSee.Test.{}", std::process::id());
        assert!(!there(&name));
        assert!(make(&name) && make(&name), "a second window opens the first one's");
        assert!(there(&name));
    }

    #[test]
    fn only_the_copy_next_to_the_uninstaller() {
        let dir = std::env::temp_dir().join(format!("eyecansee-running-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!installed(&dir));
        std::fs::write(dir.join("unins000.exe"), "x").unwrap();
        assert!(installed(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
