//! The count of the copies in use (#443), only of who says yes: at the start, at most once a day,
//! a copy reads a file of a few bytes from the project's releases on GitHub, one file for each
//! kind of copy, and GitHub counts the downloads. Nothing in the request tells one copy from
//! another. Only our own packages are counted (feature `count`): a copy built from the sources,
//! the test copy and the tests have no address, no question and no box. Without the interface.

use std::path::Path;
use std::sync::OnceLock;

use crate::settings::Settings;
use crate::update;

/// The kinds of copy, one file each. Chocolatey installs the installer and Scoop the zip: they
/// count there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Store,
    Installer,
    Zip,
    AppImage,
    Flatpak,
    Fedora,
}

/// What tells the kind of this copy, as read from the system (`update`).
#[derive(Clone, Copy, Default)]
struct Seen {
    windows: bool,
    /// Built by the Fedora package (`update::RPM`).
    rpm: bool,
    /// In a package of the system's store: MSIX on Windows, Flatpak on Linux (`update::packaged`).
    packaged: bool,
    /// Running from inside its AppImage (`update::appimage`).
    appimage: bool,
    /// Run from a folder `target`: built here, not installed.
    target: bool,
}

/// The kind of a copy; `None`: not recognised, so not counted. `updates`: how it would update
/// itself, which on Windows tells the installer from the zip.
fn kind_of(seen: Seen, updates: Option<&update::Kind>) -> Option<Kind> {
    if seen.target {
        return None;
    }
    // The Flatpak last: a copy started by a program in a Flatpak inherits what tells it.
    if seen.rpm {
        return Some(Kind::Fedora);
    }
    if seen.appimage {
        return Some(Kind::AppImage);
    }
    if seen.packaged {
        return Some(if seen.windows { Kind::Store } else { Kind::Flatpak });
    }
    match updates? {
        update::Kind::Installer { .. } => Some(Kind::Installer),
        update::Kind::Zip => Some(Kind::Zip),
        _ => None,
    }
}

/// The special copy Piero tries the count with (`--features test-copy,count`): it counts on this
/// computer alone, never on GitHub, and as no package made it, it takes the kind its folder looks like.
const TRIAL: bool = cfg!(feature = "count") && cfg!(feature = "test-copy");

/// The kind of this copy, looked for once: the Options ask at every frame.
fn this_copy() -> Option<Kind> {
    static KIND: OnceLock<Option<Kind>> = OnceLock::new();
    *KIND.get_or_init(|| {
        if TRIAL {
            return Some(if cfg!(windows) { Kind::Zip } else { Kind::AppImage });
        }
        let seen = Seen {
            windows: cfg!(windows),
            rpm: update::RPM,
            packaged: update::packaged(),
            appimage: update::appimage().is_some(),
            target: std::env::current_exe().is_ok_and(|exe| exe.components().any(|c| c.as_os_str() == "target")),
        };
        kind_of(seen, update::Kind::detect().as_ref())
    })
}

/// Whether this copy asks the question and shows the box in the Options: a package of ours, of a
/// kind that is counted; and the build that takes the pictures of the guide (`shots`), which
/// shows them and never counts.
#[allow(dead_code)] // for the first-start window and the Options
pub(crate) fn offered() -> bool {
    shown(cfg!(feature = "count"), cfg!(feature = "shots"), || this_copy().is_some())
}

fn shown(count: bool, shots: bool, recognised: impl FnOnce() -> bool) -> bool {
    shots || (count && recognised())
}

impl Settings {
    /// The answer given in another window since this one read the settings: the question, which
    /// here waited for the grid, is asked once (`App::first_start_later`).
    #[allow(dead_code)] // for the first-start window
    pub(crate) fn read_count(&mut self) {
        if let Some(path) = crate::settings::config_path("settings.json") {
            self.read_count_at(&path);
        }
    }

    /// `read_count` with the settings in `path`.
    fn read_count_at(&mut self, path: &Path) {
        if let Some(answer @ serde_json::Value::Bool(yes)) = crate::settings_merge::now(path, "count_copy") {
            self.count_copy = Some(yes);
            crate::settings_merge::taken(path, "count_copy", answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of this test alone, empty.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-count-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Condition g: the six kinds, each from what its copy sees; anything else is not counted.
    #[test]
    fn the_kind_of_each_copy() {
        let (linux, windows) = (Seen::default(), Seen { windows: true, ..Seen::default() });
        let appimage = update::Kind::AppImage("/home/someone/EyeCanSee.AppImage".into());
        let installer = |all_users| update::Kind::Installer { all_users };
        // On Windows `detect` gives the Store's own kind: here `None`, as it is the package that tells.
        assert_eq!(kind_of(Seen { packaged: true, ..windows }, None), Some(Kind::Store));
        assert_eq!(kind_of(windows, Some(&installer(true))), Some(Kind::Installer));
        assert_eq!(kind_of(windows, Some(&installer(false))), Some(Kind::Installer));
        assert_eq!(kind_of(windows, Some(&update::Kind::Zip)), Some(Kind::Zip));
        assert_eq!(kind_of(Seen { appimage: true, ..linux }, Some(&appimage)), Some(Kind::AppImage));
        assert_eq!(kind_of(Seen { packaged: true, ..linux }, None), Some(Kind::Flatpak));
        assert_eq!(kind_of(Seen { rpm: true, ..linux }, None), Some(Kind::Fedora));
        // Started by a program in a Flatpak, whose variable it inherits: still what it is.
        assert_eq!(kind_of(Seen { rpm: true, packaged: true, ..linux }, None), Some(Kind::Fedora));
        assert_eq!(kind_of(Seen { appimage: true, packaged: true, ..linux }, None), Some(Kind::AppImage));
        // Not recognised, or built here.
        assert_eq!(kind_of(linux, None), None);
        assert_eq!(kind_of(windows, None), None);
        for seen in [Seen { rpm: true, ..linux }, Seen { packaged: true, ..linux }, Seen { appimage: true, ..linux }, windows] {
            assert_eq!(kind_of(Seen { target: true, ..seen }, Some(&update::Kind::Zip)), None);
        }
    }

    /// Condition e: the question and the box only in a recognised copy of our packages, and in the
    /// build of the guide's pictures, which looks for no kind. These tests run from no package.
    #[test]
    fn shown_only_in_our_packages() {
        assert!(shown(true, false, || true));
        assert!(!shown(true, false, || false), "not recognised");
        assert!(!shown(false, false, || panic!("no kind to look for")), "built from the sources, the test copy");
        assert!(shown(false, true, || panic!("no kind to look for")), "the pictures of the guide");
        assert_eq!(offered(), cfg!(feature = "shots") || TRIAL);
    }

    /// Neither asked nor read at first, also for who comes from 0.78.0 (the keys missing), and
    /// every answer is kept.
    #[test]
    fn not_asked_at_first_and_kept() {
        let old: Settings = serde_json::from_str(r#"{"check_updates": false, "welcome_seen": true}"#).unwrap();
        assert_eq!((old.count_copy, old.count_day), (None, None));
        assert_eq!((Settings::default().count_copy, Settings::default().count_day), (None, None));
        for answer in [None, Some(true), Some(false)] {
            let s = Settings { count_copy: answer, count_day: answer.map(|_| 20_000), ..Settings::default() };
            let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(back, s);
        }
    }

    /// The answer of another window is taken, and not written again by this one: changed there
    /// after it was read here ("no" while the page is open, then "yes"), the last stays.
    #[test]
    fn the_answer_of_another_window() {
        let dir = scratch("answer");
        let path = dir.join("settings.json");
        Settings::default().save_to(&path);
        let mut here = Settings::load_from(&path);
        here.read_count_at(&path);
        assert_eq!(here.count_copy, None, "not asked in any window");
        let write = |answer: bool| {
            let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            file["count_copy"] = answer.into();
            std::fs::write(&path, file.to_string()).unwrap();
        };
        write(false);
        here.read_count_at(&path);
        assert_eq!(here.count_copy, Some(false), "asked in the other window");
        write(true);
        here.wrap_around = true;
        here.save_at_exit_to(&path);
        let now: Settings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((now.count_copy, now.wrap_around), (Some(true), true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
