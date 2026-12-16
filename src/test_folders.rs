//! Tests only: the configuration and data folders of a test process, never the user's. Before,
//! the tests read and wrote `~/.config/eyecansee` and `~/.local/share/eyecansee`, and with
//! `--features test-copy` the folders of the test copy in use (`eyecansee-prova`): there two PDF
//! tests found the downloaded PDF engine and failed (11/12/2026). The cache has its own
//! (`thumbcache::cache_dir`).

use std::path::PathBuf;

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
    let set = |v: &str| std::env::var_os(v).is_some();
    if set("AUDIT_ENV") || set(FROM_ENV) || (kind == "data" && DOWNLOADED.iter().any(|v| set(v))) {
        return None;
    }
    Some(std::env::temp_dir().join(format!("eyecansee-test-{kind}-{}", std::process::id())))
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
