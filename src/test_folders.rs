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

#[cfg(test)]
mod tests {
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
