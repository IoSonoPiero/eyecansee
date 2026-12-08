//! File > New window (#130): another EyeCanSee process, with a window of its own on the folder of
//! the window it comes from. It does not hand its folder to the window open (`single::start`
//! reads `EYECANSEE_NEW_WINDOW`) and does not listen: files from outside keep going to the first
//! window. Each window has its own memory; settings are merged when saved (`settings_merge`).
//! How it is started, so that it outlives the window it comes from:
//! - AppImage: the AppImage file again (`$APPIMAGE`), with a mount of its own: the program inside
//!   the mount is gone once the first window closes and its runtime unmounts it.
//! - Flatpak: `flatpak-spawn`, through the Flatpak portal, in a sandbox of its own: a process
//!   started inside this sandbox is ended with it (the first process of its PID namespace).
//! - Otherwise (Windows, the RPM, a build): the executable itself.
//!
//! On Wayland the new window comes to the front with an activation token asked by this window
//! (`window_front::new_token`). On Windows it is told where this window is (`PARENT`), to start a
//! step below and to the right of it (`window_place::cascade`); elsewhere the desktop places it.
//! Without the interface but for `App::new_window`.

use std::ffi::OsString;
use std::path::PathBuf;

pub(crate) const VAR: &str = "EYECANSEE_NEW_WINDOW";
/// Where the window it comes from is (`window_place::parent_text`), on Windows.
pub(crate) const PARENT: &str = "EYECANSEE_NEW_WINDOW_FROM";

static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
#[cfg(windows)]
static FROM: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// First thing in `main`: whether this process was started by File > New window (or restarted,
/// `update::restart`), read once; then the variable is taken out of the environment, so the
/// programs this window starts do not inherit it. The same for where the window it comes from is.
pub(crate) fn from_env() {
    let _ = ASKED.set(std::env::var_os(VAR).is_some_and(|v| v == "1"));
    #[cfg(windows)]
    let _ = FROM.set(std::env::var(PARENT).ok());
    // SAFETY: the first line of `main`, before any other thread is started.
    unsafe {
        std::env::remove_var(VAR);
        std::env::remove_var(PARENT);
    }
}

/// Where the window this one comes from was, as `window_place::parent_text` wrote it.
#[cfg(windows)]
pub(crate) fn from() -> Option<&'static str> {
    FROM.get()?.as_deref()
}

/// Whether this process was started by File > New window.
pub(crate) fn asked() -> bool {
    ASKED.get().copied().unwrap_or(false)
}

/// How this copy runs: what starts another one.
#[derive(Debug, PartialEq)]
enum Way {
    AppImage(PathBuf),
    Flatpak(PathBuf),
    Exe(PathBuf),
}

fn way() -> std::io::Result<Way> {
    if let Some(appimage) = crate::update::appimage() {
        return Ok(Way::AppImage(appimage));
    }
    let exe = std::env::current_exe()?;
    Ok(if std::env::var_os("FLATPAK_ID").is_some() { Way::Flatpak(exe) } else { Way::Exe(exe) })
}

/// The program and its arguments for `way`, opening `address`, with the activation token `token`
/// (Wayland) and where this window is (`parent`, Windows). For Flatpak the variables go through
/// `flatpak-spawn`, which does not pass this process's on.
fn command_line(way: &Way, address: &str, token: Option<&str>, parent: Option<&str>) -> (PathBuf, Vec<OsString>, Vec<(&'static str, String)>) {
    let mut vars = vec![(VAR, "1".to_string())];
    if let Some(token) = token {
        vars.push(("XDG_ACTIVATION_TOKEN", token.to_string()));
    }
    if let Some(parent) = parent {
        vars.push((PARENT, parent.to_string()));
    }
    match way {
        // No folder open: none given, the new window opens as at a start.
        Way::AppImage(program) | Way::Exe(program) => (program.clone(), given(address).collect(), vars),
        Way::Flatpak(exe) => {
            let mut args: Vec<OsString> = vars.iter().map(|(k, v)| format!("--env={k}={v}").into()).collect();
            args.push(exe.clone().into_os_string());
            args.extend(given(address));
            ("flatpak-spawn".into(), args, Vec::new())
        }
    }
}

/// What the new window opens for `address`: a phone is used by one window at a time (the guide,
/// "Start"), so from a phone the new window opens `home` instead of an error saying the phone is
/// busy (audit 8/12 A8.3).
fn opened_in_new(address: String, home: impl FnOnce() -> String) -> String {
    if address.starts_with("mtp://") { home() } else { address }
}

fn given(address: &str) -> impl Iterator<Item = OsString> {
    (!address.is_empty()).then(|| address.into()).into_iter()
}

/// Another window on `address` (the folder as the address bar shows it, never a password), on a
/// thread of its own: on Wayland it asks the compositor for a token first. `parent`: where this
/// window is (Windows).
pub(crate) fn open(address: String, parent: Option<String>, token: impl FnOnce() -> Option<String> + Send + 'static, failed: impl FnOnce() + Send + 'static) {
    crate::logging::spawn_named("new-window", move || {
        let token = token();
        log!("new window: activation token {}, from {parent:?}", if token.is_some() { "given" } else { "not given" });
        match way().and_then(|way| spawn(&way, &address, token.as_deref(), parent.as_deref())) {
            Ok(pid) => log!("new window: process {pid} started"),
            Err(e) => {
                log!("new window: ERROR not started ({e})");
                failed();
            }
        }
    });
}

fn spawn(way: &Way, address: &str, token: Option<&str>, parent: Option<&str>) -> std::io::Result<u32> {
    let (program, args, vars) = command_line(way, address, token, parent);
    let mut cmd = std::process::Command::new(program);
    cmd.args(args).envs(vars).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    // The pictures of the guide: the new window does not play the scene again.
    #[cfg(feature = "shots")]
    cmd.env_remove("EYECANSEE_SHOTS_SCENE");
    // Not this window's token (it is spent), nor its start's.
    cmd.env_remove("DESKTOP_STARTUP_ID");
    if token.is_none() {
        cmd.env_remove("XDG_ACTIVATION_TOKEN");
    }
    if parent.is_none() {
        cmd.env_remove(PARENT);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // The AppImage runtime leaves its mount open here (fd 1023, not close-on-exec, see
        // `update::apply`): passed on, it would keep this mount alive in the new window.
        // SAFETY: only marks the new process's own descriptors close-on-exec, before its exec.
        unsafe {
            cmd.pre_exec(|| {
                libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32);
                Ok(())
            });
        }
    }
    let child = cmd.spawn()?;
    Ok(child.id())
}

impl crate::App {
    /// File > New window: another window on the folder open here, as the address bar shows it.
    pub(crate) fn new_window(&self, ctx: &eframe::egui::Context) {
        let address = if self.loader.is_some() { self.display(&self.dir) } else { String::new() };
        let address = opened_in_new(address, || crate::navigation::home_or("/"));
        log!("new window on {:?}", crate::address::without_password(&address));
        #[cfg(windows)]
        let parent = crate::window_place::here(ctx);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let failed = move || {
            let _ = tx.send(crate::loader::Msg::NoNewWindow);
            ctx.request_repaint();
        };
        #[cfg(target_os = "linux")]
        open(address, None, crate::window_front::new_token(), failed);
        #[cfg(windows)]
        open(address, parent, || None, failed);
        #[cfg(not(any(target_os = "linux", windows)))]
        open(address, None, || None, failed);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use super::{Way, command_line, opened_in_new};

    /// The AppImage file, not the program inside its mount; Flatpak through the portal, with the
    /// variables given to it; the token only when there is one.
    #[test]
    fn the_new_window_started_as_this_copy_runs() {
        let (program, args, vars) = command_line(&Way::AppImage("/home/u/EyeCanSee.AppImage".into()), "/home/u/Pictures/", Some("t1"), None);
        assert_eq!(program, PathBuf::from("/home/u/EyeCanSee.AppImage"));
        assert_eq!(args, [OsString::from("/home/u/Pictures/")]);
        assert_eq!(vars, [("EYECANSEE_NEW_WINDOW", "1".to_string()), ("XDG_ACTIVATION_TOKEN", "t1".to_string())]);
        let (program, args, vars) = command_line(&Way::Flatpak("/app/bin/eyecansee".into()), "sftp://me@nas/photos/", None, None);
        assert_eq!(program, PathBuf::from("flatpak-spawn"));
        assert_eq!(args, ["--env=EYECANSEE_NEW_WINDOW=1", "/app/bin/eyecansee", "sftp://me@nas/photos/"].map(OsString::from));
        assert!(vars.is_empty());
        let (program, args, vars) = command_line(&Way::Exe(r"C:\EyeCanSee\eyecansee.exe".into()), r"D:\Photos", None, None);
        assert_eq!((program, args), (PathBuf::from(r"C:\EyeCanSee\eyecansee.exe"), vec![OsString::from(r"D:\Photos")]));
        assert_eq!(vars, [("EYECANSEE_NEW_WINDOW", "1".to_string())]);
        // Windows (N1): where the window it comes from is.
        let (_, _, vars) = command_line(&Way::Exe(r"C:\EyeCanSee\eyecansee.exe".into()), r"D:\Photos", None, Some("352,96,1568,935,32"));
        assert_eq!(vars, [("EYECANSEE_NEW_WINDOW", "1".to_string()), ("EYECANSEE_NEW_WINDOW_FROM", "352,96,1568,935,32".to_string())]);
        let (_, args, _) = command_line(&Way::Flatpak("/app/bin/eyecansee".into()), "", None, None);
        assert_eq!(args, ["--env=EYECANSEE_NEW_WINDOW=1", "/app/bin/eyecansee"].map(OsString::from));
        assert!(command_line(&Way::Exe("eyecansee".into()), "", None, None).1.is_empty());
    }

    /// Audit 8/12 A8.3: from a phone the new window opens the home folder; from anywhere else the
    /// same folder.
    #[test]
    fn from_a_phone_the_new_window_opens_home() {
        let home = || "/home/u".to_string();
        assert_eq!(opened_in_new("mtp://ABCD1234EFGH/Internal storage/DCIM/".into(), home), "/home/u");
        assert_eq!(opened_in_new("mtp://ABCD1234EFGH/".into(), home), "/home/u");
        for address in ["/home/u/Pictures/", "sftp://me@nas/photos/", r"D:\Photos", ""] {
            assert_eq!(opened_in_new(address.into(), home), address);
        }
    }
}
