//! The App's constructor: the first value of every field, the watchers started and the first
//! folder opened (the address given, the last one viewed or the home folder).

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

use eframe::egui;

use crate::address::AddressForm;
use crate::fonts::fonts;
use crate::i18n::{self, I18n};
use crate::settings::Settings;
use crate::{App, Focus, OptTab, devices, help, help_icons, mtp, servers, theme, watch};

impl App {
    /// `arg`: address from the command line. Without it (e.g. started from the applications menu)
    /// the last folder viewed if the option is on, otherwise the home folder.
    #[allow(clippy::too_many_lines)] // constructor: one line per field
    pub(crate) fn new(ctx: &egui::Context, settings: Settings, arg: Option<String>) -> Self {
        ctx.set_fonts(fonts());
        help_icons::install(ctx);
        no_quit_key(ctx);
        let (tx, rx) = mpsc::channel();
        let share_watch = watch::ShareWatch::new(tx.clone(), ctx.clone());
        let mut app = Self {
            i18n: I18n::detect(settings.language.as_deref()),
            languages: i18n::languages(),
            rt: tokio::runtime::Runtime::new().expect("tokio runtime"),
            tx,
            rx,
            loader: None,
            base: String::new(),
            dir: String::new(),
            listings: HashMap::new(),
            before_error: None,
            listing_pending: HashSet::new(),
            generation: 0,
            selected: 0,
            cursor: false,
            up_selected: false,
            marked: Default::default(),
            band: None,
            anchor: 0,
            names: Default::default(),
            focus: Focus::Grid,
            tree_rows: Vec::new(),
            tree_split: 0,
            tree_scroll: Default::default(),
            scroll_top: false,
            meta: None,
            meta_asked: None,
            meta_wait: Default::default(),
            retry_at: None,
            phone_reread: None,
            scroll_to_device: false,
            bar_drag: None,
            drag: Default::default(),
            grid_rect: None,
            tab: None,
            scroll_to_selected: false,
            viewing: None,
            video: None,
            video_place: None,
            downloads: Default::default(),
            restart_error: None,
            keys_open: false,
            start: None,
            thumbs: HashMap::new(),
            thumb_state: Default::default(),
            full: HashMap::new(),
            own_sizes: HashMap::new(),
            model: Default::default(),
            zoom: None,
            zoom_of: None,
            turn: Default::default(),
            turn_of: None,
            turn_saved_as: None,
            turn_steps: Default::default(),
            files_undo: Default::default(),
            phone_left_box: None,
            save_ready: None,
            save_big: None,
            ffmpeg_ask: None,
            saving: Default::default(),
            preparing: None,
            grid_save: Default::default(),
            held: None,
            after_turn: None,
            after_save: None,
            left_saves: Vec::new(),
            notice: None,
            kiod_ask: false,
            host_ask: false,
            host_question: None,
            server_manager: None,
            bookmarks: Default::default(),
            unlock: None,
            saved_servers: servers::load(),
            servers_unreadable: servers::unreadable(),
            last_dirs: HashMap::new(),
            place_key: None,
            status: Default::default(),
            held_open: None,
            export_said: Default::default(),
            stall_notice: None,
            open_address: None,
            batch_turn: None,
            turn_look: None,
            batch_summary: None,
            jobs_report: None,
            jobs_quiet: Vec::new(),
            waiting: Default::default(),
            pan: egui::Vec2::ZERO,
            zoom_shown: 1.0,
            zoom_bar: Default::default(),
            wheel_notches: 0.0,
            pending: HashSet::new(),
            thumb_size: 160.0,
            grid_shown: Default::default(),
            address: String::new(),
            error: None,
            lasting_closed: None,
            settings_unread_closed: false,
            kept: Vec::new(),
            kept_start: crate::kept::start::State::at_start(),
            title: String::new(),
            help: help::Guide::default(),
            tip: None,
            first_start: None,
            first_start_after: Default::default(),
            about: false,
            clip: None,
            paste_to: None,
            paste_ask: None,
            transfer: None,
            touched_at: 0.0,
            ending: Default::default(),
            deleting: Default::default(),
            about_icon: None,
            settings,
            reveal: true,
            // Straight away, not only from the thread: the fallback already needs it if the first address is a busy mtp://.
            devices: devices::scan(),
            shares: Default::default(),
            options: false,
            options_tab: OptTab::General,
            addons_tab: Default::default(),
            ocr_tab: Default::default(),
            purge_confirm: None,
            update: None,
            update_note: None,
            convert: None,
            save_as_format: None,
            frame_without_subtitles: false,
            editor: None,
            edit_held: None,
            animated: Default::default(),
            real_names: Default::default(),
            frames: Default::default(),
            #[cfg(feature = "pdf")]
            pdf: Default::default(),
            #[cfg(feature = "print")]
            print: Default::default(),
            copy_image: Default::default(),
            motion: Default::default(),
            pano: Default::default(),
            duplicates: None,
            batch: None,
            batch_form: None,
            crypt: Default::default(),
            ocr: Default::default(),
            show: None,
            maintained: HashSet::new(),
            delete_restore: Default::default(),
            key_answer: None,
            rename: None,
            new_folder: None,
            new_image: None,
            model_export: None,
            page_choice: Default::default(),
            #[cfg(feature = "pdf")]
            pdf_pages: Default::default(),
            model_export_kind: crate::model_export::Kind::Stl,
            select_after: None,
            grid_only: None,
            watcher: None,
            watched: None,
            gone_waiting: Default::default(),
            network_reread: None,
            share_watch,
            opening: None,
            drive_moved: Default::default(),
            network_folders: Default::default(),
            changed_at: None,
            relisting: HashSet::new(),
            relist_again: HashSet::new(),
            act: None,
            single: Default::default(),
            start_maximized: Default::default(),
        };
        app.watcher = watch::folder_watcher(app.tx.clone(), ctx.clone());
        let wake = ctx.clone();
        mtp::on_change(move || wake.request_repaint());
        theme::apply(ctx, app.settings.theme);
        crate::save_left::follow(&app.settings);
        // Not waited for: a thread of its own.
        let (tx, wake) = (app.tx.clone(), ctx.clone());
        let _ = crate::job_log::at_start(move |names| {
            let _ = tx.send(crate::loader::Msg::CutShort(names));
            wake.request_repaint();
        });
        crate::open_copy::set_limit(app.settings.copies_unit.bytes(app.settings.copies_space));
        devices::watch(app.tx.clone(), ctx.clone());
        crate::network::watch(app.tx.clone(), ctx.clone());
        if app.settings.check_updates {
            app.check_updates(ctx, false);
        }
        crate::copy_count::read_now(&app.settings);
        let home = crate::navigation::home_or("/");
        let last = app.settings.last_location.clone().filter(|_| app.settings.remember_location);
        // The last start with Vulkan never drew, or the driver does not work (`gpu_start`): said
        // instead of the tip of the day.
        if let Some((title, text)) = crate::gpu_start::notice() {
            let (title, text) = (app.i18n.t(title), app.i18n.t(text));
            app.notice = Some(crate::save_dialogs::Notice { warning: true, ..crate::save_dialogs::Notice::new(title, text) });
        } else if !app.first_start_at_start(arg.is_some()) {
            // The first-start window (#212) and the tip are never shown one after the other.
            app.tip_at_start(arg.is_some());
        }
        app.crypt_left_at_start(ctx);
        match (arg, last) {
            (Some(arg), _) => {
                app.open_outside(ctx, &arg);
                // An address that does not open (a folder the user may not read, say): its error,
                // with home behind it; without a source the tree and the grid spun for ever (#105).
                app.or_home(ctx, &home, true);
            }
            // An FTP server with a user: the password is never saved, so instead of a login sure to
            // be refused File > Open location asks for it, with the rest filled in; home behind it.
            (None, Some(last)) if let Some(form) = AddressForm::asking_password(&last) => {
                app.open_address = Some(form);
                app.open_source(ctx, &home);
            }
            (None, Some(last)) => {
                // Folder gone, disk or phone unplugged: start from home, without an error.
                // An mtp:// would open anyway (the phone connects at the first listing, whose
                // error would arrive later, in the home tree): `devices` tells.
                // By serial: the address can be a subfolder, and on GNOME the same phone shows up
                // as a gvfs mount (then `mounted_twin` switches to it by itself).
                let phone_gone = devices::phone_missing(&last, &app.devices);
                if phone_gone {
                    app.open_source(ctx, &home);
                } else {
                    app.open_source(ctx, &last);
                    app.or_home(ctx, &home, false);
                }
            }
            (None, None) => app.open_source(ctx, &home),
        }
        app
    }
}

/// egui closes the application by itself on Ctrl+Q (Cmd+Q on a Mac), as its default
/// `quit_shortcuts`: EyeCanSee has no such key, and it was pressed by mistake next to Ctrl+A and
/// Ctrl+W (Piero, 21/11/2026). Out only from File > Exit, the window's ✕ or the system's Alt+F4.
pub(crate) fn no_quit_key(ctx: &egui::Context) {
    ctx.options_mut(|o| o.quit_shortcuts.clear());
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    /// Ctrl+Q asks egui to close the window by default; after `no_quit_key` it does not.
    #[test]
    fn ctrl_q_does_not_quit() {
        let closes = |ctx: &egui::Context| {
            let key = egui::Event::Key { key: egui::Key::Q, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
            let input = egui::RawInput { events: vec![key], ..Default::default() };
            let mut out = ctx.run_ui(input, |_| {});
            out.textures_delta.clear();
            out.viewport_output.values().any(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)))
        };
        assert!(closes(&egui::Context::default()), "egui's own Ctrl+Q, the reason for no_quit_key");
        let ctx = egui::Context::default();
        super::no_quit_key(&ctx);
        assert!(!closes(&ctx));
    }
}

