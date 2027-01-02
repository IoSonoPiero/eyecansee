//! The program's start: the log, the one copy that listens for later starts, the settings and
//! the window, then egui's loop until the window closes (`main` only calls `run`).

use crate::settings::{self, Settings};
use crate::{App, argument, engine, gpu_start, logging, mpv_load, new_window, old_magick, other_windows, single, temp_file, window_options};
#[cfg(feature = "shots")]
use crate::shots;
#[cfg(any(target_os = "linux", windows))]
use crate::system_theme;
#[cfg(target_os = "linux")]
use crate::window_front;
#[cfg(windows)]
use crate::window_place;

/// Version number: it lives only in the `VERSION` file (and, identical, in `Cargo.toml`; a test checks it).
pub(crate) fn version() -> &'static str {
    include_str!("../VERSION").trim()
}

pub(crate) fn run() -> eframe::Result {
    new_window::from_env();
    // Before the first line of the log: where it goes (Options > Diagnostics, #189).
    logging::start(settings::log_switch());
    mpv_load::search_safely();
    logging::install_panic_hook();
    // Audit 6/12 C.8: a zip copy updated from 0.78.0 still has its ImageMagick beside the exe
    // (only the zip copy on Windows: elsewhere nothing).
    old_magick::at_start();
    // Each start marked, also in a log file shared with an earlier instance.
    log!("EyeCanSee {} started, process {}", version(), std::process::id());
    // For the uninstaller, which asks to close the program first.
    #[cfg(windows)]
    crate::update::running::hold();
    let arg = std::env::args_os().nth(1).map(|a| argument::argument(&a.to_string_lossy()));
    #[cfg(feature = "shots")]
    shots::virtual_phone();
    // Flatpak points XDG_DATA_HOME into the sandbox: files would go to a trash no file manager sees.
    let flatpak_id = std::env::var("FLATPAK_ID").ok();
    if let (Some(_), Some(home)) = (&flatpak_id, std::env::var_os("HOME")) {
        // SAFETY: no other thread is running yet (the listening of `single::start` comes next).
        unsafe { std::env::set_var("XDG_DATA_HOME", std::path::Path::new(&home).join(".local/share")) };
    }
    // The screenshot of a test run must not end up in the user's window.
    let start = if std::env::var_os("EYECANSEE_SCREENSHOT").is_some() { single::Start::Alone } else { single::start(arg.as_deref().unwrap_or("")) };
    // Not next to a copy that holds the name, nor with other windows open (#130): they may be
    // playing their video copies.
    if !matches!(start, single::Start::HandedOver) {
        other_windows::hold();
    }
    if matches!(start, single::Start::Listening(_) | single::Start::Alone) && other_windows::alone() {
        temp_file::remove_old_copies();
    }
    let inbox = match start {
        single::Start::HandedOver => return Ok(()),
        single::Start::Listening(inbox) => Some(inbox),
        single::Start::Alone | single::Start::NextTo => None,
    };
    // The log of Options gets its file only now: a start that hands its address over makes none.
    logging::keep();
    // Read while the window is made, so the first frame already has the desktop's colours.
    #[cfg(any(target_os = "linux", windows))]
    system_theme::start();
    let mut settings = Settings::load();
    let backends = gpu_start::before_window(&mut settings);
    engine::set_choice(settings.video_engine);
    let app_id = window_options::app_id(flatpak_id);
    let viewport = window_options::started(window_options::viewport(app_id.clone()), &settings);
    // Not maximized: on Windows moved inside the screen's free area once made (#109).
    #[cfg(windows)]
    let fit_window = window_options::fits(&settings);
    let mut options = eframe::NativeOptions {
        viewport,
        // Copy, cut and paste are read by EyeCanSee itself (`clip_keys`).
        clipboard_shortcuts: false,
        ..Default::default()
    };
    window_options::gpu(&mut options, settings.graphics, backends);
    let language = settings.language.clone();
    #[cfg(target_os = "linux")]
    crate::save_end::code::keep();
    let result = eframe::run_native(
        "EyeCanSee",
        options,
        Box::new(move |cc| {
            #[cfg(target_os = "linux")]
            {
                window_front::remember(cc);
                crate::window_parent::remember(cc);
                window_options::x11_class::set(&app_id);
            }
            #[cfg(windows)]
            system_theme::caption::remember(cc, match settings.theme {
                settings::ThemeChoice::Dark => Some(true),
                settings::ThemeChoice::Light => Some(false),
                settings::ThemeChoice::System => system_theme::read_dark(),
            });
            #[cfg(windows)]
            if fit_window {
                window_place::place(cc);
            }
            let mut app = App::new(&cc.egui_ctx, settings, arg).with_gpu(cc).with_clipboard(cc).with_single(&cc.egui_ctx, inbox).with_term();
            app.maximize_at_start();
            app.ending.running = true;
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &result {
        gpu_start::no_window(language.as_deref(), e);
    }
    // EyeCanSee has finished (`at_exit`, then `Drop for App`): threads left inside libheif must
    // not meet its objects destroyed by `exit`.
    #[cfg(unix)]
    if result.is_ok() {
        crate::process_end::now(0);
    }
    result
}

impl App {
    /// On Linux, the desktop's session does not end over changes not saved without a word, and SIGTERM
    /// (it ends) lets the phones go before it ends the process.
    fn with_term(self) -> Self {
        #[cfg(target_os = "linux")]
        {
            crate::window_close::log_out::start(&self.rt);
            crate::mtp::Phone::close_all_at_term(&self.rt);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_matches_cargo() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"), "VERSION and Cargo.toml must match");
    }
}
