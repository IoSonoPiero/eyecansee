//! The class of our window on X11 (`WM_CLASS`, two names): the desktop finds the program of a
//! window by it, the first name before the second. egui-winit leaves the first one empty (its
//! `with_name(app_id, "")`), and GNOME took for ours the program whose .desktop file says
//! `StartupWMClass=` and nothing else: Remmina's icon on EyeCanSee (23/12/2026, ICOX). So both
//! are written again, the app id twice, on the window just made: eframe shows it only after its
//! first frame, and the window manager reads them then. On Wayland there is only the app id.
//! ponytail: goes when egui-winit gives winit both names.

use x11rb::protocol::xproto::{AtomEnum, PropMode};
use x11rb::wrapper::ConnectionExt as _;

/// Once, when the window is made (`app_start`), after `window_parent::remember`.
pub(crate) fn set(app_id: &str) {
    let Some(window) = crate::window_parent::x11() else { return };
    match write(window, app_id) {
        Ok(()) => log!("window: X11 class {app_id:?}"),
        Err(e) => log!("window: X11 class {app_id:?} not set: {e}"),
    }
}

/// On a connection of our own; back when the server has done it, so before the window is shown.
fn write(window: u32, app_id: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, _) = x11rb::connect(None)?;
    conn.change_property8(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, &class(app_id))?.check()?;
    Ok(())
}

/// The two names as the server keeps them, each closed by a zero.
fn class(app_id: &str) -> Vec<u8> {
    format!("{app_id}\0{app_id}\0").into_bytes()
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState};

    use super::super::app_id;

    const PUBLIC: &str = include_str!("../../assets/eyecansee.desktop");
    const TEST_COPY: &str = include_str!("../../tools/test-copy/install-linux.sh");
    const FLATPAK: &str = include_str!("../../flatpak/io.github.IoSonoPiero.EyeCanSee.yml");
    const FLATPAK_ID: &str = "io.github.IoSonoPiero.EyeCanSee";

    /// What the first line that starts with `key` says after it.
    fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
        text.lines().find_map(|l| l.trim().strip_prefix(key)).map(str::trim)
    }

    /// Never empty: an empty one is the class of another program (Remmina's `StartupWMClass=`).
    #[test]
    fn both_names() {
        assert_eq!(super::class("made-up"), b"made-up\0made-up\0");
    }

    /// The window's id is the one the .desktop file of its package is found by: `StartupWMClass`,
    /// so also under another file name (an AppImage put in the menu by another program). The
    /// published copy and the test copy never share it.
    #[test]
    fn the_id_of_each_desktop_file() {
        // AppImage, RPM, install-linux.sh: `eyecansee.desktop`.
        assert_eq!((value(PUBLIC, "StartupWMClass="), value(PUBLIC, "Icon=")), (Some("eyecansee"), Some("eyecansee")));
        for (file, text) in [("eyecansee.spec", include_str!("../../eyecansee.spec")), ("install-linux.sh", include_str!("../../install-linux.sh"))] {
            assert!(text.contains("/applications/eyecansee.desktop"), "{file}");
        }
        // Flatpak: flatpak-builder gives the file and the icon the id of the app, not the class:
        // the recipe does, or the file would name a window that is not there.
        let class = value(FLATPAK, "- sed -i 's/^StartupWMClass=.*/StartupWMClass=").expect("the class left as it is");
        assert_eq!(class.split_once('/'), Some((FLATPAK_ID, "' /app/share/applications/eyecansee.desktop")));
        assert_eq!(value(FLATPAK, "app-id:"), Some(FLATPAK_ID));
        assert_eq!((value(FLATPAK, "rename-desktop-file:"), value(FLATPAK, "rename-icon:")), (Some("eyecansee.desktop"), Some("eyecansee")));
        assert_eq!(app_id(Some(FLATPAK_ID.into())), FLATPAK_ID);
        // The test copy: its own file, class and icon.
        assert!(TEST_COPY.contains("/applications/eyecansee-prova.desktop"));
        assert_eq!(value(TEST_COPY, "StartupWMClass="), Some("eyecansee-prova"));
        assert_eq!(value(TEST_COPY, "Icon="), Some("$DIR/eyecansee-prova.png"));
        // This build is one of the two.
        assert_eq!(Some(app_id(None).as_str()), value(if cfg!(feature = "test-copy") { TEST_COPY } else { PUBLIC }, "StartupWMClass="));
    }

    /// Where the copy of this test inside the server without a screen writes what it saw.
    const SEEN: &str = "EYECANSEE_TEST_X11_CLASS";

    /// The program itself, on an X server of its own that no screen shows (mutter `--headless`,
    /// with Xwayland): the class its window has when it is shown, and the name of the window.
    #[test]
    #[ignore = "needs mutter, Xwayland, dbus-run-session and the program built (cargo build)"]
    fn the_class_of_the_window_shown() {
        if let Some(seen) = std::env::var_os(SEEN) {
            return std::fs::write(seen, [None, Some(FLATPAK_ID)].map(seen_with).join("\n")).unwrap();
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-x11-class-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut session = Command::new("dbus-run-session");
        for (var, folder) in [("HOME", "home"), ("XDG_RUNTIME_DIR", "run"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data")] {
            let folder = dir.join(folder);
            std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700).create(&folder).unwrap();
            session.env(var, folder);
        }
        let seen = dir.join("seen");
        let status = session
            .args(["--", "mutter", "--headless", "--wayland", "--virtual-monitor", "1280x800", "--"])
            .arg(std::env::current_exe().unwrap())
            .args(["window_options::x11_class::tests::the_class_of_the_window_shown", "--exact", "--ignored", "--nocapture"])
            .envs([("GIO_USE_VFS", "local"), ("GSETTINGS_BACKEND", "memory")])
            .env(SEEN, &seen)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .status()
            .unwrap();
        let text = std::fs::read_to_string(&seen);
        // Left mounted by the services of that bus: the folder could not be removed.
        for mounted in ["gvfs", "doc"] {
            let _ = Command::new("fusermount3").arg("-uz").arg(dir.join("run").join(mounted)).stderr(Stdio::null()).status();
        }
        let _ = std::fs::remove_dir_all(&dir);
        let own = app_id(None);
        assert_eq!(text.unwrap_or_else(|e| panic!("{status}: {e}")), format!("{own}|{own}|EyeCanSee\n{FLATPAK_ID}|{FLATPAK_ID}|EyeCanSee"));
    }

    /// Stopped also when the test fails.
    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// The program started on X11, as in a Flatpak with this id: "first|second|title" (of the
    /// title the end, after the folder).
    fn seen_with(flatpak: Option<&str>) -> String {
        let tests = std::env::current_exe().unwrap();
        // Beside the tests or some folders above, as the version of cargo has it.
        let program = tests.ancestors().skip(1).map(|d| d.join("eyecansee")).find(|p| p.is_file()).expect("the program: cargo build");
        let mut command = Command::new(&program);
        command.env("EYECANSEE_MULTI", "1").env_remove("WAYLAND_DISPLAY").env_remove("FLATPAK_ID").stdin(Stdio::null());
        if let Some(id) = flatpak {
            command.env("FLATPAK_ID", id);
        }
        let running = Running(command.spawn().unwrap_or_else(|e| panic!("{program:?}: {e}")));
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let pid = conn.intern_atom(false, b"_NET_WM_PID").unwrap().reply().unwrap().atom;
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if let Some(window) = shown(&conn, root, pid, running.0.id()) {
                let text = |of: AtomEnum| String::from_utf8(conn.get_property(false, window, of, AtomEnum::ANY, 0, 1000).unwrap().reply().unwrap().value).unwrap();
                let title = text(AtomEnum::WM_NAME);
                return format!("{}{}", text(AtomEnum::WM_CLASS).replace('\0', "|"), title.rsplit(" - ").next().unwrap());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no window of {program:?} in a minute");
    }

    /// The window of this process that can be seen, `window` or one inside it (a window manager
    /// puts ours in a frame). A window gone meanwhile is passed over.
    fn shown(conn: &impl Connection, window: u32, pid: u32, process: u32) -> Option<u32> {
        let of = conn.get_property(false, window, pid, AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok()?.value32().and_then(|mut v| v.next());
        if of == Some(process) && conn.get_window_attributes(window).ok()?.reply().ok()?.map_state == MapState::VIEWABLE {
            return Some(window);
        }
        conn.query_tree(window).ok()?.reply().ok()?.children.into_iter().find_map(|w| shown(conn, w, pid, process))
    }
}
