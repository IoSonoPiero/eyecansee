//! User settings in a JSON file, readable and editable by hand.
//! Linux: `$XDG_CONFIG_HOME/eyecansee/settings.json` (usually `~/.config/...`),
//! Windows: `%APPDATA%\eyecansee\settings.json`.
//! Kept apart from the thumbnail cache, which can be deleted, and from the future edit catalogue.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Keys missing from the file take the default value: options can be added without breaking
/// files already written.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    /// When started without arguments, the last folder viewed is reopened.
    pub remember_location: bool,
    /// Location as shown in the bar (never the password).
    pub last_location: Option<String>,
    /// Every folder reopens at the scroll position it was left at; otherwise from the top.
    pub remember_scroll: bool,
    /// The warning about saved servers in plain text (no master password) was shown once.
    pub servers_plain_warned: bool,
    /// In the viewer, after the last image the first one follows (and the other way round).
    pub wrap_around: bool,
    /// In the viewer the window's ✕ goes back to the grid, as Esc; otherwise it closes the app.
    pub close_to_grid: bool,
    /// What goes under each thumbnail (#139): at first all of it.
    pub thumb_details: crate::thumb_details::Details,
    /// The mouse wheel zooms the viewer; otherwise it changes image (Ctrl and the wheel always zoom).
    pub wheel_zoom: bool,
    /// A double click in the viewer goes to full screen and back (#349); otherwise back to the grid.
    pub double_click_full: bool,
    /// The time of a double click, in milliseconds (`double_click`, #464), inside its limits.
    pub double_click_ms: u32,
    /// A PDF's strip of page thumbnails at the left of its pages is shown (PDF36, F9). Also without
    /// the `pdf` feature, so that a copy without it keeps the choice when it saves the settings.
    pub pdf_strip: bool,
    /// A PDF whose owner forbids printing is not printed (Options > PDF): on at first. Also without
    /// the `pdf` feature, as `pdf_strip`.
    pub pdf_print_rule: bool,
    /// The text of a PDF whose owner forbids copying it is not copied (Options > PDF): on at first.
    pub pdf_copy_rule: bool,
    /// The pages of a PDF whose owner forbids changing it are not changed (Options > PDF, `pdf_pages`):
    /// on at first.
    pub pdf_change_rule: bool,
    /// How a PDF's pages are scaled on the sheet when printed (the print window, as Papers; in
    /// Options > PDF up to 0.79.0): at their true size at first. Images have theirs, `print_scaling`.
    pub pdf_print_scaling: PrintScaling,
    /// The last choices of the print window (PS4, `print::options`), each a key of its own, so that
    /// one a version does not know leaves the others: the scaling of images (that of PDFs is
    /// `pdf_print_scaling`), where the picture goes, the margin in millimetres beyond the printer's.
    pub print_scaling: PrintScaling,
    pub print_position: crate::print_layout::Position,
    pub print_margin_mm: f32,
    /// The paper of the last print, which the print window's preview shows.
    pub print_paper: crate::print_layout::Paper,
    /// Largest zoom in the viewer, in percent of the image's pixels.
    pub max_zoom: u32,
    /// Pictures shown smaller than 100% are filtered (`mipmap`, `smooth_gpu`, #151); off: the
    /// graphics card's linear filter alone, as up to 0.76.2.
    pub smooth: bool,
    /// Which filter, and from where (`smooth_gpu`).
    pub smooth_filter: SmoothFilter,
    /// On Windows, what draws on the graphics card (`render_gpu::adapter_selector`, #171).
    pub graphics: Graphics,
    /// Metadata boxes closed with the X (`meta::Group::key`); empty = all open.
    pub meta_hidden: Vec<String>,
    /// Metadata panel collapsed: only its bar remains.
    pub meta_collapsed: bool,
    /// Height of the open metadata panel, as a part of the window's height (dragged by its top edge).
    pub meta_size: f32,
    pub sort_by: SortBy,
    pub sort_desc: bool,
    /// The grid as thumbnails or as rows with details.
    pub view: crate::grid_list::View,
    /// Which files the grid shows.
    pub show: Show,
    pub thumb_maintenance: bool,
    pub thumb_cache_mb: u32,
    /// Space for the copies of the files opened from phones and servers (`open_copy`, #357), in
    /// `copies_unit`.
    pub copies_space: u32,
    pub copies_unit: SpaceUnit,
    pub window_start: WindowStart,
    /// Size in logical points and state at closing, used with `WindowStart::Remember`.
    pub window_size: Option<[f32; 2]>,
    pub window_maximized: bool,
    pub theme: ThemeChoice,
    /// Code of the chosen language (`en`, `it`); `None` = the system's.
    pub language: Option<String>,
    /// Local files deleted for good instead of going to the system trash (dangerous, off by default).
    pub local_permanent: bool,
    /// Deleting on phones and servers, which have no trash EyeCanSee can reach.
    pub remote_delete: RemoteDelete,
    /// At startup, ask GitHub for a newer release and download it (`update`).
    pub check_updates: bool,
    /// Which libmpv and FFmpeg to use (`engine.rs`).
    pub video_engine: EngineChoice,
    /// Volume of the videos, 0-100, and sound off: as left in the viewer.
    pub video_volume: u32,
    pub video_mute: bool,
    /// The bar under a video writes the time left in place of the length (#374): the length at first.
    pub video_time_left: bool,
    /// Subtitles turned off by hand the last time, and the language of the subtitle track chosen
    /// last (#193): the next videos open so.
    pub subtitles_off: bool,
    pub subtitles_lang: Option<String>,
    /// The language of the audio track chosen last (#193), for a video with several.
    pub audio_lang: Option<String>,
    /// Slideshow: seconds each image stays, the passage between images, start again after the last.
    pub slideshow_secs: f32,
    pub slideshow_fade: crate::slideshow::Fade,
    pub slideshow_loop: bool,
    /// The editor's last style for each kind of object (`edit::geom::Kind`), the width (the size
    /// of a text) as a fraction of the long side of the image, so it looks the same on any photo.
    pub edit_styles: Vec<(crate::edit::geom::Kind, crate::edit::doc::Style)>,
    /// The highlighters remembered before it multiplied (at 40%, for a plain fill) are at full
    /// opacity: done once (2026-11-06). Off only in a file without the key, one of an older
    /// version; on in the defaults, so a first start is not taken for one (audit 1.16, ED).
    #[serde(default)]
    pub edit_multiply: bool,
    /// What the editor does after Save copy, Update copy or Overwrite (issue #95).
    pub edit_after_save: AfterSave,
    /// The editor's main button and Ctrl+S overwrite the original instead of saving a copy, where
    /// overwriting is possible (issue #96).
    pub edit_main_overwrite: bool,
    /// Where the editor's tools are (#423): the column on the left, or detached over the picture.
    pub edit_tools: ToolsPlace,
    /// Bookmarks > places to go back to (`bookmarks.rs`), in the menu's order.
    pub bookmarks: Vec<crate::bookmarks::Bookmark>,
    /// The shares of the network opened by their address (`\\nas\Media`), the latest first, for
    /// the Network block of the left panel (`network`, #429).
    pub network_recent: Vec<String>,
    /// The shares taken out of `network_recent` with "Remove from the list": put back only by an
    /// open from their own address (address bar, Open location, a bookmark, the panel), not at
    /// the start nor through a drive letter (R4 of 9/12, Piero's choice A).
    pub network_removed: Vec<String>,
    /// The sizes of Resize (`presets`); `None`: the first ones, named in the language shown.
    pub resize_presets: Option<Vec<crate::presets::Preset>>,
    /// A tip at the first start of the day (`tips`, issue #113); off from its box or Options.
    pub tips: bool,
    /// The tip the next start shows, and the day (since 1970, UTC) one was last shown.
    pub tip_next: usize,
    pub tips_day: Option<u64>,
    /// The first-start window was closed with its welcome page (#212): it is not shown again.
    pub welcome_seen: bool,
    /// The add-ons (`Component::kind`) the first-start window already offered: a later version
    /// brings it back only for a new one.
    pub addons_offered: Vec<String>,
    /// Whether this copy is counted among those in use (`copy_count`, #443): `None` not asked yet,
    /// then the answer. With `count_day` all that is kept about the count.
    pub count_copy: Option<bool>,
    /// The day (since 1970, UTC) the count was last read.
    pub count_day: Option<u64>,
    /// Options > Diagnostics: each start writes a log file in the data folder (`logging`, #189).
    /// Read from the next start, before the rest of the settings (`log_switch`).
    pub diagnostic_log: bool,
    /// The file is there but could not be read (no permission, held by another program), or is not
    /// settings and could not be set aside: this start leaves it alone and does not save over it,
    /// and the bar says so (`App::error_bar`). Never in the file.
    #[serde(skip)]
    pub(crate) not_read: bool,
}

/// Where the editor's tools are (#423): in the column attached to the left edge of the page, or
/// detached, a small panel over the picture with its top left corner at a point, in points from
/// the top left corner of the picture's area. A point that is no number or outside the area when
/// the editor opens counts as attached (`edit_page::column::opened`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToolsPlace {
    #[default]
    Attached,
    Detached([f32; 2]),
}

/// After Save copy, Update copy or Overwrite in the editor (issue #95): the page stays open (as
/// in 0.76.0), or it closes once the file is written and goes back where it was opened from (the
/// grid selecting the saved file, the viewer showing it) or to the thumbnails in any case.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum AfterSave {
    #[default]
    Stay,
    Back,
    Thumbnails,
}

/// For phones, FTP, SFTP; local files go by `local_permanent`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum RemoteDelete {
    /// Moved into a hidden `.EyeCanSee-trash` folder next to the image.
    #[default]
    TrashFolder,
    Permanent,
}

/// The system's libmpv and FFmpeg, or the components EyeCanSee downloads (`engine.rs`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum EngineChoice {
    /// "Automatic": the system's when at least `mpv::MIN_API` / `ffmpeg::MIN_VERSION` and with
    /// the phones' decoders (`engine::PHONE_CODECS`, issue #67), else the downloaded one; for FFmpeg also the downloaded one when it does more on the card
    /// (`ffmpeg::start_probe`). The old name stays: it is what `settings.json` holds.
    #[default]
    SystemIfRecent,
    /// The system's whatever its version; nothing is downloaded.
    System,
    /// Always the downloaded one, even with a recent one on the system.
    Downloaded,
}

/// The filter of pictures shown below 100% (`smooth_gpu`): Lanczos from the halved copy just larger
/// than the screen, Lanczos from the whole picture, or Mitchell (softer) from the whole picture.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum SmoothFilter {
    Halves,
    // The fewest false patterns (`smooth_gpu`'s zone plate test).
    #[default]
    Whole,
    Mitchell,
}

/// On Windows, what EyeCanSee draws on the graphics card with. DirectX 12 stretches the last
/// picture drawn while the window changes size, which entering full screen counts on
/// (`viewer::enter_full`, #171); Vulkan is what every version up to 0.76.2 used, kept as a way
/// back for a card that draws badly with DirectX 12. Read at startup.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Graphics {
    #[default]
    Directx12,
    Vulkan,
}

/// Light colours, dark ones or like the system (changes by itself when the system's changes).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Sort order of the grid. Folders always come before the files: by date with `Date` (those
/// without a date after the others, among them by name), by name with the others (Piero, 7/12).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    Name,
    Date,
    Size,
    Type,
}

impl SortBy {
    pub const ALL: [SortBy; 4] = [SortBy::Name, SortBy::Date, SortBy::Size, SortBy::Type];

    /// Fluent id of the menu item.
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Name => "sort-name",
            SortBy::Date => "sort-date",
            SortBy::Size => "sort-size",
            SortBy::Type => "sort-type",
        }
    }
}

/// Images, videos and audio files, or one kind only.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    #[default]
    All,
    Images,
    Videos,
    Audio,
}

impl Show {
    pub const ALL: [Show; 4] = [Show::All, Show::Images, Show::Videos, Show::Audio];

    /// Fluent id of the menu item.
    pub fn label(self) -> &'static str {
        match self {
            Show::All => "show-all",
            Show::Images => "show-images",
            Show::Videos => "show-videos",
            Show::Audio => "show-audio",
        }
    }

    pub fn allows(self, path: &str) -> bool {
        match self {
            Show::All => true,
            Show::Images => !crate::decode::is_played(path) && !crate::decode::is_encrypted(path),
            Show::Videos => crate::decode::is_video(path),
            Show::Audio => crate::decode::is_audio(path),
        }
    }
}

/// The unit of a space chosen in Options.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpaceUnit {
    Mb,
    #[default]
    Gb,
}

impl SpaceUnit {
    pub fn bytes(self, n: u32) -> u64 {
        u64::from(n) << if self == SpaceUnit::Gb { 30 } else { 20 }
    }
}

/// How the window opens: one choice at a time.
/// How a PDF's pages and the images are scaled on the sheet when printed
/// (`Settings::pdf_print_scaling`, Piero, 11/12, after an A4 form came out at 94 %;
/// `Settings::print_scaling`, PS4): the three choices of Papers, and `Fill`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum PrintScaling {
    /// The page at its true size, on the paper rather than on the printable area: only a page
    /// larger than the paper is made smaller, to the paper.
    #[default]
    None,
    /// Only a page that goes past the printable area is made smaller, to fit it (as images are).
    Shrink,
    /// Every page made larger or smaller to the size of the printable area.
    Fit,
    /// The printable area covered whole: what goes past it is left out (PS4).
    Fill,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum WindowStart {
    Normal,
    Maximized,
    /// The default since 0.78.0 (#221): only a settings.json without the key gets it.
    #[default]
    Remember,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            remember_location: true,
            last_location: None,
            remember_scroll: false,
            servers_plain_warned: false,
            wrap_around: false,
            close_to_grid: true,
            thumb_details: Default::default(),
            wheel_zoom: true,
            double_click_full: false,
            double_click_ms: crate::double_click::AT_FIRST,
            // Shown, as in GNOME's Document Viewer; F9 hides it.
            pdf_strip: true,
            pdf_print_rule: true,
            pdf_copy_rule: true,
            pdf_change_rule: true,
            pdf_print_scaling: PrintScaling::None,
            print_scaling: PrintScaling::Shrink,
            print_position: Default::default(),
            print_margin_mm: 0.0,
            print_paper: Default::default(),
            // As GNOME's image viewer (Loupe).
            max_zoom: 2000,
            smooth: true,
            smooth_filter: SmoothFilter::default(),
            graphics: Graphics::default(),
            meta_hidden: Vec::new(),
            meta_collapsed: false,
            meta_size: 0.25,
            sort_by: SortBy::Name,
            sort_desc: false,
            view: Default::default(),
            show: Show::All,
            thumb_maintenance: false,
            thumb_cache_mb: 1024,
            copies_space: 2,
            copies_unit: SpaceUnit::Gb,
            window_start: WindowStart::Remember,
            window_size: None,
            window_maximized: false,
            theme: ThemeChoice::System,
            language: None,
            local_permanent: false,
            remote_delete: RemoteDelete::TrashFolder,
            check_updates: true,
            video_engine: EngineChoice::SystemIfRecent,
            video_volume: 100,
            video_mute: false,
            video_time_left: false,
            subtitles_off: false,
            subtitles_lang: None,
            audio_lang: None,
            slideshow_secs: 5.0,
            slideshow_fade: crate::slideshow::Fade::Cross,
            slideshow_loop: true,
            edit_styles: Vec::new(),
            edit_multiply: true,
            // Off: Save copy and Overwrite leave the page open, as up to 0.76.0; who updates
            // does not find the editor closing without choosing it.
            edit_after_save: AfterSave::Stay,
            // Overwriting an original is the risky choice: a copy unless asked.
            edit_main_overwrite: false,
            edit_tools: ToolsPlace::Attached,
            bookmarks: Vec::new(),
            network_recent: Vec::new(),
            network_removed: Vec::new(),
            resize_presets: None,
            // On at the very first start, and for who updates (the key missing): issue #113.
            tips: true,
            tip_next: 0,
            tips_day: None,
            // Also for who updates from a version without the window (the keys missing): #212.
            welcome_seen: false,
            addons_offered: Vec::new(),
            count_copy: None,
            count_day: None,
            diagnostic_log: false,
            not_read: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    config_path("settings.json")
}

/// The switch of the diagnostic log (#189), read at the start of `main`, before the log knows where
/// it goes: so without writing to it, and without setting a file aside (`Settings::load` does that
/// later). As `Settings::load` reads it: false where that reads the default.
pub(crate) fn log_switch() -> bool {
    path().is_some_and(|p| log_switch_in(&p))
}

fn log_switch_in(path: &Path) -> bool {
    let Some(text) = std::fs::read(path).ok().and_then(|b| String::from_utf8(b).ok()) else { return false };
    // A BOM, as `load_from` reads it: without this the log stayed off while the Options showed it on.
    serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok().and_then(|v| v.get("diagnostic_log")?.as_bool()).unwrap_or(false)
}

/// A file in EyeCanSee's configuration folder.
pub(crate) fn config_path(name: &str) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".config")))
    };
    // The tests: a folder of their own, never the user's settings (`test_folders`).
    #[cfg(test)]
    let base = crate::test_folders::own("config").or(base);
    Some(base?.join(crate::test_copy::NAME).join(name))
}

/// The file of the settings put aside as `.bad`: moved, or with `copy` copied. The line for the
/// log, with `what` is wrong with it, and whether it failed; not when the file is gone (set aside
/// by another window starting now). Never called inside `log!`, which runs nothing with the log
/// off.
fn aside(path: &Path, what: &str, copy: bool) -> (String, bool) {
    let bad = path.with_extension("json.bad");
    let done = if copy { std::fs::copy(path, &bad).map(|_| ()) } else { std::fs::rename(path, &bad) };
    let how = if copy { "copied" } else { "set" };
    match done {
        Ok(()) => (format!("settings: {path:?} {what}, {how} aside"), false),
        Err(e) => (format!("settings: {path:?} {what}, not {how} aside: {e}"), e.kind() != std::io::ErrorKind::NotFound),
    }
}

impl Settings {
    /// Missing file: default values. A file that is not UTF-8 (UTF-16 or ANSI as PowerShell and
    /// Notepad may save it) or is not JSON: set aside as `.bad`, so the save at exit does not
    /// overwrite what the user wrote. A file that cannot be read now (no permission, held open by
    /// another program, a folder in its place), or that cannot be set aside: default values, the
    /// file left alone and never saved over during this start (`not_read`; audit 27/11, doubt of
    /// area 6). A value this version does not know (a
    /// file written by a newer one, a wrong edit): only that key takes its default (`tolerant`).
    pub fn load() -> Self {
        path().map_or_else(Self::default, |p| Self::load_from(&p))
    }

    /// `load` from a given file. What was read, before any upgrade, is what later saves compare
    /// with: only what this window changes is written over the other windows' (#130).
    pub(crate) fn load_from(path: &Path) -> Self {
        let read = Self::read_from(path);
        if !read.not_read
            && let Ok(values) = serde_json::to_value(&read)
        {
            crate::settings_merge::remember(path, values);
        }
        read.upgraded()
    }

    /// The settings in `path`, not yet upgraded (`load_from`).
    fn read_from(path: &Path) -> Self {
        let text = match std::fs::read(path).map(String::from_utf8) {
            Ok(Ok(text)) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(e) => {
                log!("settings: {path:?} not read ({e}), left alone and not saved over");
                return Self { not_read: true, ..Self::default() };
            }
            Ok(Err(e)) => {
                let (line, not_read) = aside(path, &format!("not UTF-8 ({e})"), false);
                log!("{line}");
                return Self { not_read, ..Self::default() };
            }
        };
        // A BOM (written by PowerShell and some editors) is not JSON: without this the file was set aside.
        let text = text.trim_start_matches('\u{feff}');
        if let Ok(s) = serde_json::from_str::<Self>(text) {
            return s;
        }
        if let Some(s) = Self::tolerant(text) {
            // Copied, not moved: the file stays the settings until the next save.
            let (line, _) = aside(path, "read key by key", true);
            log!("{line}");
            return s;
        }
        let (line, not_read) = aside(path, "is not JSON", false);
        log!("{line}");
        Self { not_read, ..Self::default() }
    }

    /// The keys of a JSON object one at a time: a key whose value does not fit keeps its default,
    /// the others are taken. `None` when the text is not a JSON object.
    fn tolerant(text: &str) -> Option<Self> {
        let serde_json::Value::Object(keys) = serde_json::from_str(text).ok()? else { return None };
        let mut good = serde_json::Map::new();
        for (key, value) in keys {
            let one = serde_json::Value::Object(serde_json::Map::from_iter([(key.clone(), value.clone())]));
            match serde_json::from_value::<Self>(one) {
                Ok(_) => {
                    good.insert(key, value);
                }
                Err(e) => log!("settings: {key:?} not understood ({e}), default kept"),
            }
        }
        serde_json::from_value(serde_json::Value::Object(good)).ok()
    }

    /// Settings of an older EyeCanSee brought up to date: the highlighter remembered at 40%
    /// (a plain fill then) multiplies in full. And the time of a double click inside its limits.
    fn upgraded(mut self) -> Self {
        if !self.edit_multiply {
            for (kind, style) in &mut self.edit_styles {
                if *kind == crate::edit::geom::Kind::Highlight {
                    style.opacity = 1.0;
                }
            }
            self.edit_multiply = true;
        }
        // Until 0.79.0 a password typed in a bookmark stayed as "***", and was then tried as one (audit
        // 30/12 N50.2).
        for b in &mut self.bookmarks {
            b.address = crate::address::to_keep(&b.address);
        }
        self.double_click_ms = crate::double_click::within(self.double_click_ms);
        self
    }

    /// The window as it is now, for `WindowStart::Remember`: its size only when not maximised.
    /// At full screen nothing: what is remembered is the window it came from (the desktop may
    /// not call a full screen maximised).
    pub(crate) fn note_window(&mut self, size: egui::Vec2, viewport: &egui::ViewportInfo) {
        if viewport.fullscreen == Some(true) {
            return;
        }
        self.window_maximized = viewport.maximized.unwrap_or(false);
        if !self.window_maximized {
            self.window_size = Some([size.x, size.y]);
        }
    }

    /// "Servers saved in plain text" is said once, for all the windows (#130), and once again after
    /// a master password is set (`plain_warning_again`): true when it is to be said now, and then
    /// it is taken as said and saved. Another window may have said it, or set a master password,
    /// after this one read the settings: the file says so.
    pub(crate) fn plain_warning_due(&mut self) -> bool {
        self.plain_warning_due_at(path().as_deref())
    }

    /// `plain_warning_due` with the settings in `path` (`None`: not saved).
    pub(crate) fn plain_warning_due_at(&mut self, path: Option<&Path>) -> bool {
        // Said, or due again, in another window since this one read the settings (audit 8/12 SVA).
        if let Some(serde_json::Value::Bool(said)) = path.and_then(|p| crate::settings_merge::now(p, "servers_plain_warned"))
            && said != self.servers_plain_warned
        {
            log!("settings: servers in plain text said {said} in another window");
            self.servers_plain_warned = said;
        }
        if self.servers_plain_warned {
            return false;
        }
        self.plain_warned_at(path, true);
        true
    }

    /// The welcome seen and the add-ons offered in another window since this one read the settings:
    /// the first-start window, which here waited for the grid, comes once (`App::first_start_later`).
    pub(crate) fn read_first_start(&mut self) {
        let now = |key| path().and_then(|p| crate::settings_merge::now(&p, key));
        self.welcome_seen |= now("welcome_seen") == Some(serde_json::Value::Bool(true));
        let disk = now("addons_offered").and_then(|v| serde_json::from_value::<Vec<String>>(v).ok());
        for kind in disk.unwrap_or_default() {
            if !self.addons_offered.contains(&kind) {
                self.addons_offered.push(kind);
            }
        }
    }

    /// A master password set (audit 8/12 SVA, Piero, 8/12): "Servers saved in plain text" is due
    /// again, for all the windows, the first time servers are written in plain text again.
    pub(crate) fn plain_warning_again(&mut self) {
        self.plain_warning_again_at(path().as_deref());
    }

    /// `plain_warning_again` with the settings in `path` (`None`: not saved).
    pub(crate) fn plain_warning_again_at(&mut self, path: Option<&Path>) {
        self.plain_warned_at(path, false);
    }

    /// `servers_plain_warned` set and saved, written also when this window's value is the one it
    /// read: another window may have changed it since.
    fn plain_warned_at(&mut self, path: Option<&Path>, said: bool) {
        self.servers_plain_warned = said;
        if let Some(path) = path {
            self.save_in_turn(path, next_turn(), &["servers_plain_warned"]);
        }
    }

    /// Written to a temporary file, flushed to the disk and renamed: never a half-written file.
    /// Errors are ignored.
    pub fn save(&self) {
        if let Some(path) = path() {
            self.save_to(&path);
        }
    }

    /// At exit: `save`, with this window's folder and size written also when it never changed
    /// them, so the last window closed is the one remembered (#130, Piero, 7/12).
    pub fn save_at_exit(&self) {
        if let Some(path) = path() {
            self.save_at_exit_to(&path);
        }
    }

    pub(crate) fn save_at_exit_to(&self, path: &Path) {
        self.save_in_turn(path, next_turn(), &["last_location", "window_size", "window_maximized"]);
    }

    /// `save` to a given file.
    pub(crate) fn save_to(&self, path: &Path) {
        self.save_in_turn(path, next_turn(), &[]);
    }

    /// `save_to` for the saves on their own (`save_when_moved`): it does not wait for the disk.
    pub(crate) fn save_soon_to(&self, path: &Path) -> std::thread::JoinHandle<()> {
        let (copy, path, turn) = (self.clone(), path.to_path_buf(), next_turn());
        crate::logging::spawn_named("settings-save", move || copy.save_in_turn(&path, turn, &[]))
    }

    /// `save_to` with the turn taken when the settings were copied: one at a time, and one taken
    /// before the last written to `path` is not written over it. `written`: keys written also
    /// when this window never changed them (`settings_merge::text_for`), decided in its turn: a
    /// save it waited for does not undo them (audit 8/12 A8.4).
    fn save_in_turn(&self, path: &Path, turn: u64, written: &[&str]) {
        if self.not_read {
            log!("settings: not saved, {path:?} could not be read, or set aside, at the start");
            return;
        }
        #[cfg(test)]
        tests::waiting_for_the_turn(path);
        let mut saving = SAVING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match saving.iter_mut().find(|(p, _)| p == path) {
            Some((_, last)) if *last > turn => {
                log!("settings: an older save left out");
                return;
            }
            Some((_, last)) => *last = turn,
            None => saving.push((path.to_path_buf(), turn)),
        }
        let Some(dir) = path.parent() else { return };
        let _ = std::fs::create_dir_all(dir);
        // One window at a time reads, merges and writes (#130).
        let _lock = crate::settings_merge::lock(path);
        let Ok(mine) = serde_json::to_value(self) else { return };
        let Some(text) = crate::settings_merge::text_for(path, &mine, written) else { return };
        if crate::settings_merge::put(path, &text) {
            crate::settings_merge::remember(path, mine);
        }
    }
}

/// The saves one at a time, with the turn of the last written to each file (`save_in_turn`).
static SAVING: std::sync::Mutex<Vec<(PathBuf, u64)>> = std::sync::Mutex::new(Vec::new());
static TURNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn next_turn() -> u64 {
    TURNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
}

/// What changes while EyeCanSee runs without passing from the Options: the folder open, the
/// size of the window, the volume. Saved also before the exit (audit 1.11 d): a program that ends
/// badly (a crash, the session closed, the computer switched off) starts again where it was.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Moving {
    pub(crate) location: Option<String>,
    pub(crate) size: Option<[f32; 2]>,
    pub(crate) maximized: bool,
    pub(crate) volume: u32,
}

/// How long the size and the volume stay the same before they are saved: dragging the window's
/// border or the volume is many changes, one save.
pub(crate) const QUIET: std::time::Duration = std::time::Duration::from_secs(3);

/// When `Moving` is saved. `saved`: what the file holds; `seen`: a change not saved yet, and
/// since when it has stayed the same.
pub(crate) struct Autosave {
    saved: Moving,
    seen: Option<(Moving, std::time::Instant)>,
}

impl Autosave {
    pub(crate) fn new(saved: Moving) -> Self {
        Autosave { saved, seen: None }
    }

    /// Whether `now` is the time to save `m`; then it counts as saved. A new folder at once, the
    /// rest once it has stayed the same for `QUIET`; a change taken back is nothing to save.
    pub(crate) fn due(&mut self, m: &Moving, now: std::time::Instant) -> bool {
        if *m == self.saved {
            self.seen = None;
            return false;
        }
        let quiet = match &self.seen {
            Some((seen, since)) if seen == m => now.duration_since(*since) >= QUIET,
            _ => {
                self.seen = Some((m.clone(), now));
                false
            }
        };
        if !quiet && m.location == self.saved.location {
            return false;
        }
        self.saved = m.clone();
        self.seen = None;
        true
    }

    /// A change waits for `QUIET`: the caller asks for a pass after it.
    pub(crate) fn waiting(&self) -> bool {
        self.seen.is_some()
    }
}

impl crate::App {
    /// Every pass, also with the window hidden (`App::logic`): the folder, the size of the window
    /// and the volume saved when `Autosave` says so.
    pub(crate) fn save_when_moved(&mut self, ctx: &eframe::egui::Context) {
        static AUTOSAVE: std::sync::Mutex<Option<Autosave>> = std::sync::Mutex::new(None);
        let s = &self.settings;
        let location = if self.loader.is_some() { Some(self.display(&self.dir)) } else { s.last_location.clone() };
        let now = Moving { location, size: s.window_size, maximized: s.window_maximized, volume: s.video_volume };
        let mut autosave = AUTOSAVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let autosave = autosave.get_or_insert_with(|| Autosave::new(Moving { location: s.last_location.clone(), ..now.clone() }));
        if autosave.due(&now, std::time::Instant::now()) {
            self.settings.last_location = now.location;
            // Not in this thread: the disk may be busy (audit 6/12 A.2).
            if let Some(path) = path() {
                self.settings.save_soon_to(&path);
            }
        } else if autosave.waiting() {
            ctx.request_repaint_after(QUIET);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A highlighter remembered before the multiply goes to full opacity, once: one chosen after
    /// it is kept.
    #[test]
    fn highlighter_brought_up_to_date() {
        let old = r#"{"edit_styles": [["Highlight", {"color": [255, 230, 0], "width": 0.004, "opacity": 0.4, "dash": "Solid"}], ["Rect", {"color": [255, 0, 0], "width": 0.004, "opacity": 0.4, "dash": "Solid"}]]}"#;
        let s = serde_json::from_str::<Settings>(old).unwrap().upgraded();
        assert_eq!((s.edit_styles[0].1.opacity, s.edit_styles[1].1.opacity, s.edit_multiply), (1.0, 0.4, true));
        let mut again = s.clone();
        again.edit_styles[0].1.opacity = 0.4;
        assert_eq!(again.upgraded().edit_styles[0].1.opacity, 0.4);
    }

    /// #357: the space of the copies of files from phones and servers, 2 GB unless chosen, in MB
    /// or GB as written.
    #[test]
    fn space_of_the_copies() {
        let s = Settings::default();
        assert_eq!(s.copies_unit.bytes(s.copies_space), 2 << 30);
        let s: Settings = serde_json::from_str(r#"{"copies_space": 500, "copies_unit": "mb"}"#).unwrap();
        assert_eq!(s.copies_unit.bytes(s.copies_space), 500 << 20);
    }

    /// A settings.json written by 0.76.0 (no editor keys): the editor behaves as in 0.76.0, the
    /// page open after saving and Save copy as the main save (issues #95, #96).
    #[test]
    fn settings_of_0_76_0_keep_the_editor_as_it_was() {
        // Every key 0.76.0 wrote, none of those added after it.
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        let keys = old.as_object_mut().unwrap();
        keys.retain(|k, _| !["edit_after_save", "edit_main_overwrite", "resize_presets", "thumb_details", "tips", "tip_next", "tips_day", "smooth", "smooth_filter", "meta_size", "graphics", "welcome_seen", "addons_offered", "count_copy", "count_day", "diagnostic_log", "double_click_full", "double_click_ms", "copies_space", "copies_unit", "video_time_left", "subtitles_off", "subtitles_lang", "audio_lang", "edit_tools", "pdf_strip", "pdf_print_rule", "pdf_copy_rule", "pdf_change_rule", "pdf_print_scaling", "view", "print_scaling", "print_position", "print_margin_mm", "print_paper", "network_recent", "network_removed"].contains(&k.as_str()));
        assert_eq!(keys.len(), 32, "the keys of 0.76.0's settings.json");
        let s: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(s.edit_after_save, AfterSave::Stay, "the page stays open unless chosen");
        assert!(!s.edit_main_overwrite, "the main save: Save copy unless chosen");
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    /// The rules of PDFs' owners (Options > PDF): kept at first, also in a settings.json written
    /// before them; turned off, saved off.
    #[test]
    fn the_pdf_rules_kept_at_first() {
        let old: Settings = serde_json::from_str(r#"{"pdf_strip": false}"#).unwrap();
        assert!(old.pdf_print_rule && old.pdf_copy_rule && old.pdf_change_rule);
        let off = Settings { pdf_print_rule: false, pdf_copy_rule: false, pdf_change_rule: false, ..Settings::default() };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!back.pdf_print_rule && !back.pdf_copy_rule && !back.pdf_change_rule);
    }

    /// The print scaling of PDFs: true size at first, also in a settings.json
    /// written before the choice; a choice saved is kept.
    #[test]
    fn pdf_print_scaling_true_size_at_first() {
        assert_eq!(Settings::default().pdf_print_scaling, PrintScaling::None);
        let old: Settings = serde_json::from_str(r#"{"pdf_strip": false}"#).unwrap();
        assert_eq!(old.pdf_print_scaling, PrintScaling::None);
        for choice in [PrintScaling::Shrink, PrintScaling::Fit, PrintScaling::None] {
            let s = Settings { pdf_print_scaling: choice, ..Settings::default() };
            let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(back.pdf_print_scaling, choice);
        }
        let fit: Settings = serde_json::from_str(r#"{"pdf_print_scaling": "fit"}"#).unwrap();
        assert_eq!(fit.pdf_print_scaling, PrintScaling::Fit);
    }

    /// PS4: a settings.json of 0.79.0 or 0.80.0, without the keys of the print window, prints as
    /// before, with the PDF scaling chosen in Options; a value not known (as "fill" is to 0.79.0) or
    /// wrong takes that key alone back to its default, the others stay.
    #[test]
    fn print_window_keys_of_other_versions() {
        use crate::print_layout::{Paper, Position};
        let read = |text: &str| serde_json::from_str::<Settings>(text).ok().or_else(|| Settings::tolerant(text)).unwrap().upgraded();
        let old = read(r#"{"pdf_print_scaling": "shrink", "max_zoom": 700}"#);
        let want = Settings { pdf_print_scaling: PrintScaling::Shrink, max_zoom: 700, ..Settings::default() };
        assert_eq!(old, want);
        assert_eq!((old.print_scaling, old.print_position, old.print_margin_mm, old.print_paper), (PrintScaling::Shrink, Position::Centre, 0.0, Paper::default()));
        let good = r#""print_scaling": "fill", "pdf_print_scaling": "fit", "print_position": "bottom_right", "print_margin_mm": 7.5, "print_paper": {"width": 100.0, "height": 150.0, "margins": [1.0, 2.0, 3.0, 4.0]}, "max_zoom": 700"#;
        let s = read(&format!("{{{good}}}"));
        let paper = Paper { width: 100.0, height: 150.0, margins: [1.0, 2.0, 3.0, 4.0] };
        let want = Settings { print_scaling: PrintScaling::Fill, pdf_print_scaling: PrintScaling::Fit, print_position: Position::BottomRight, print_margin_mm: 7.5, print_paper: paper, max_zoom: 700, ..Settings::default() };
        assert_eq!(s, want);
        let first = Settings::default;
        for (from, to, only) in [
            (r#""fill""#, r#""of_a_newer_version""#, Settings { print_scaling: first().print_scaling, ..want.clone() }),
            (r#""fit""#, r#""of_a_newer_version""#, Settings { pdf_print_scaling: first().pdf_print_scaling, ..want.clone() }),
            (r#""bottom_right""#, r#""of_a_newer_version""#, Settings { print_position: first().print_position, ..want.clone() }),
            ("7.5", "null", Settings { print_margin_mm: first().print_margin_mm, ..want.clone() }),
            ("[1.0, 2.0, 3.0, 4.0]", "[1.0]", Settings { print_paper: first().print_paper, ..want.clone() }),
        ] {
            assert_eq!(read(&format!("{{{}}}", good.replace(from, to))), only, "{from} as {to}");
        }
    }

    /// "Size it had when closed" is the default (#221), but a settings.json that holds a choice
    /// keeps it: every file written by a published version has the key.
    #[test]
    fn window_start_remember_by_default_saved_choice_kept() {
        assert_eq!(Settings::default().window_start, WindowStart::Remember);
        let old: Settings = serde_json::from_str(r#"{"window_start": "normal"}"#).unwrap();
        assert_eq!(old.window_start, WindowStart::Normal);
        let without: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50}"#).unwrap();
        assert_eq!(without.window_start, WindowStart::Remember);
    }

    #[test]
    fn missing_keys_get_defaults() {
        let s: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50}"#).unwrap();
        // Without its key a file is one of an older version, until `upgraded` (audit 1.16, ED).
        assert_eq!(s, Settings { thumb_cache_mb: 50, edit_multiply: false, ..Settings::default() });
        assert!(s.close_to_grid, "the ✕ goes back to the grid unless turned off");
        assert!(s.edit_after_save == AfterSave::Stay && !s.edit_main_overwrite, "the editor: the page stays open, Save copy first");
        let s: Settings = serde_json::from_str(r#"{"edit_after_save": "thumbnails"}"#).unwrap();
        assert_eq!(s.edit_after_save, AfterSave::Thumbnails);
        let s: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50, "window_start": "maximized"}"#).unwrap();
        assert_eq!(s.window_start, WindowStart::Maximized);
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    /// The place of the editor's tools (#423): attached in a file without the key; detached at its
    /// point written and read back; a value of the wrong kind (a word that is no place, a point
    /// that is not two numbers) attached again, the other keys of the file kept.
    #[test]
    fn place_of_the_editor_tools() {
        let s: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50}"#).unwrap();
        assert_eq!(s.edit_tools, ToolsPlace::Attached);
        let s = Settings { edit_tools: ToolsPlace::Detached([120.5, 48.0]), ..Settings::default() };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains(r#""edit_tools":{"detached":[120.5,48.0]}"#), "{text}");
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
        let dir = test_dir("tools-place");
        let path = dir.join("settings.json");
        for wrong in [r#""sideways""#, r#"{"detached": [1]}"#, r#"{"detached": "here"}"#, r#"{"detached": [null, 3]}"#] {
            std::fs::write(&path, format!(r#"{{"thumb_cache_mb": 50, "edit_tools": {wrong}}}"#)).unwrap();
            let s = Settings::load_from(&path);
            assert_eq!((s.edit_tools, s.thumb_cache_mb), (ToolsPlace::Attached, 50), "{wrong}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder of its own for a test's settings.json, empty.
    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The log says that the file was not put aside, with why: "set aside" was written before
    /// trying. A folder with the name of the copy is in the way, on any system.
    #[test]
    fn the_log_tells_a_file_not_set_aside() {
        let dir = test_dir("aside");
        let path = dir.join("settings.json");
        let bad = path.with_extension("json.bad");
        let said = |copy: bool| {
            std::fs::write(&path, "{ not json").unwrap();
            aside(&path, "is not JSON", copy)
        };
        let done = [said(true), said(false)];
        // Set aside by another window meanwhile: nothing left to write over.
        let gone = aside(&path, "is not JSON", false).1;
        std::fs::remove_file(&bad).unwrap();
        std::fs::create_dir(&bad).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        let why = [std::fs::copy(&path, &bad).unwrap_err(), std::fs::rename(&path, &bad).unwrap_err()];
        let not_done = [said(true), said(false)];
        let left = path.exists();
        std::fs::remove_dir_all(&dir).unwrap();
        let start = format!("settings: {path:?} is not JSON,");
        assert_eq!(done, [(format!("{start} copied aside"), false), (format!("{start} set aside"), false)]);
        assert_eq!(not_done, [(format!("{start} not copied aside: {}", why[0]), true), (format!("{start} not set aside: {}", why[1]), true)]);
        assert!(left && !gone);
    }

    /// A file that is not settings and cannot be set aside (a folder with the name of the copy in
    /// the way) is left alone, as one that cannot be opened: no save of this start writes over it.
    #[test]
    fn a_file_not_set_aside_is_not_saved_over() {
        let dir = test_dir("not-aside");
        let path = dir.join("settings.json");
        std::fs::create_dir(path.with_extension("json.bad")).unwrap();
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("{}".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let seen = [b"{ not json".to_vec(), utf16].map(|bytes| {
            std::fs::write(&path, &bytes).unwrap();
            let s = Settings::load_from(&path);
            s.save_to(&path);
            s.save_soon_to(&path).join().unwrap();
            s.save_at_exit_to(&path);
            (s.not_read, std::fs::read(&path).unwrap() == bytes)
        });
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(seen, [(true, true); 2], "(left alone, the file as it was), not JSON and not UTF-8");
    }

    /// A settings.json that cannot be read as text (UTF-16, as PowerShell and Notepad may save it)
    /// is set aside as `.bad`: the save at exit does not overwrite what the user wrote (audit 1.11).
    #[test]
    fn unreadable_file_set_aside_not_overwritten() {
        let dir = test_dir("utf16");
        let path = dir.join("settings.json");
        let text = r#"{"bookmarks": [], "thumb_cache_mb": 50}"#;
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        std::fs::write(&path, &utf16).unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        Settings::default().save_to(&path);
        assert_eq!(std::fs::read(path.with_extension("json.bad")).ok(), Some(utf16), "the file is set aside as it was");
        // An error other than "not found" (here a folder where the file should be): left alone
        // (audit 27/11), and not saved over.
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(path.with_extension("json.bad")).unwrap();
        std::fs::create_dir(&path).unwrap();
        let s = Settings::load_from(&path);
        assert_eq!(s, Settings { not_read: true, ..Settings::default() });
        s.save_to(&path);
        assert!(path.is_dir() && !path.with_extension("json.bad").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 27/11 (doubt of area 6, #285): a file that cannot be read for a moment (here without
    /// read permission; on Windows one held open by another program) is left alone: not set
    /// aside, and the settings of this start are not saved over it.
    #[cfg(unix)]
    #[test]
    fn file_not_read_for_a_moment_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let dir = test_dir("no-read");
        let path = dir.join("settings.json");
        let text = r#"{"thumb_cache_mb": 50}"#;
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o200)).unwrap();
        let s = Settings::load_from(&path);
        s.save_to(&path);
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        let left = (std::fs::read_to_string(&path).ok(), path.with_extension("json.bad").exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, (Some(text.to_string()), false));
    }

    /// Audit 6/12 A.2: the folder, the window and the volume saved on their own waited for the
    /// disk (`sync_all`) in the thread that draws the window: with the disk busy, the grid stopped
    /// at every change of folder. Here a save still going (the lock held) must not hold it.
    #[test]
    fn a_save_on_its_own_does_not_wait_for_the_disk() {
        let dir = test_dir("soon");
        let path = dir.join("settings.json");
        let s = Settings { video_volume: 7, ..Settings::default() };
        let busy = SAVING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.clone();
        std::thread::spawn(move || tx.send(s.save_soon_to(&p)));
        // Let go of only after: the save came back while the other one was going.
        let saving = rx.recv_timeout(crate::test_wait::limit(60));
        drop(busy);
        let saving = saving.expect("the save waited for the one going");
        saving.join().unwrap();
        let saved = Settings::load_from(&path).video_volume;
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(saved, 7);
    }

    /// A.2: a save on its own that ends after a later one (the Options, the exit) does not write
    /// the settings of before over it.
    #[test]
    fn an_older_save_does_not_write_over_a_newer_one() {
        let dir = test_dir("turns");
        let path = dir.join("settings.json");
        let (older, newer) = (next_turn(), next_turn());
        Settings { video_volume: 2, ..Settings::default() }.save_in_turn(&path, newer, &[]);
        Settings { video_volume: 1, ..Settings::default() }.save_in_turn(&path, older, &[]);
        let saved = Settings::load_from(&path).video_volume;
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(saved, 2);
    }

    /// Audit 1.11 (d): a new folder is saved at once; the size of the window and the volume once
    /// they have stayed the same for `QUIET`, one save for a whole drag; nothing when nothing
    /// changed.
    #[test]
    fn moving_settings_saved_before_the_exit() {
        use std::time::{Duration, Instant};
        let m = |location: &str, width: f32, volume: u32| Moving { location: Some(location.into()), size: Some([width, 600.0]), maximized: false, volume };
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        let mut a = Autosave::new(m("/a", 900.0, 100));
        assert!(!a.due(&m("/a", 900.0, 100), at(0)), "nothing changed");
        assert!(a.due(&m("/b", 900.0, 100), at(10)), "a new folder at once");
        assert!(!a.due(&m("/b", 900.0, 100), at(20)), "saved already");
        // The border dragged for a second, then left.
        for (i, width) in [910.0, 950.0, 1000.0].into_iter().enumerate() {
            assert!(!a.due(&m("/b", width, 100), at(100 + 500 * i as u64)), "while it moves");
        }
        assert!(a.waiting());
        assert!(!a.due(&m("/b", 1000.0, 100), at(1100 + 2900)), "not quiet long enough");
        assert!(a.due(&m("/b", 1000.0, 100), at(1100 + 3000)), "quiet for QUIET");
        assert!(!a.waiting() && !a.due(&m("/b", 1000.0, 100), at(5000)));
        assert!(!a.due(&m("/b", 1000.0, 40), at(6000)));
        assert!(a.due(&m("/b", 1000.0, 40), at(9000)), "the volume too");
        // A change taken back before it is saved: nothing to save.
        assert!(!a.due(&m("/b", 1000.0, 60), at(10_000)));
        assert!(!a.due(&m("/b", 1000.0, 40), at(14_000)) && !a.waiting());
    }

    /// A value this version does not know (a file written by a newer one) loses only its key: the
    /// others are kept, and the file is copied aside as `.bad` (audit 1.11).
    #[test]
    fn unknown_value_loses_only_its_key() {
        let dir = test_dir("unknown");
        let path = dir.join("settings.json");
        let text = r#"{"theme": "sepia", "thumb_cache_mb": 50, "sort_by": "date", "max_zoom": "much"}"#;
        std::fs::write(&path, text).unwrap();
        let s = Settings::load_from(&path);
        assert_eq!(s, Settings { thumb_cache_mb: 50, sort_by: SortBy::Date, edit_multiply: true, ..Settings::default() });
        assert_eq!(std::fs::read_to_string(path.with_extension("json.bad")).ok().as_deref(), Some(text));
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(text), "the file stays until the next save");
        // Not JSON at all: set aside, the defaults.
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 1.16: a settings.json that starts with a BOM (PowerShell, some editors) is read as
    /// the same file without it, left where it is; and the switch of the log, read before the
    /// rest, reads it as `load_from` does.
    #[test]
    fn a_bom_is_read_as_without_it() {
        let dir = test_dir("bom");
        let path = dir.join("settings.json");
        let text = "\u{feff}{\"thumb_cache_mb\": 50, \"diagnostic_log\": true}";
        std::fs::write(&path, text).unwrap();
        let s = Settings::load_from(&path);
        assert_eq!((s.thumb_cache_mb, s.diagnostic_log), (50, true));
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(text), "the file left as it is");
        assert!(!path.with_extension("json.bad").exists(), "nothing set aside");
        assert!(log_switch_in(&path), "the log on, as the Options say");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 1.16: settings saved come back as they were, the folder made if missing, no
    /// temporary file left beside them.
    #[test]
    fn saved_and_read_again_as_they_were() {
        let dir = test_dir("round-trip");
        let path = dir.join("eyecansee").join("settings.json");
        let first = Settings::load_from(&path);
        assert_eq!(first, Settings::default(), "no file yet");
        let s = Settings {
            thumb_cache_mb: 77,
            last_location: Some("/home/someone/Pictures/".into()),
            sort_by: SortBy::Date,
            sort_desc: true,
            window_size: Some([1000.0, 700.0]),
            window_start: WindowStart::Maximized,
            diagnostic_log: true,
            ..first
        };
        s.save_to(&path);
        assert_eq!(Settings::load_from(&path), s);
        let mut left: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        left.sort();
        // The lock of the saves of more than one window (#130) stays beside it.
        assert_eq!(left, ["settings.json", "settings.lock"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #130: the window closed last is the one remembered, also when it never moved: window 2
    /// is resized and closed, then window 1, untouched, closes; its size is the one kept.
    #[test]
    fn the_last_window_closed_is_remembered() {
        let dir = test_dir("last-closed");
        let path = dir.join("eyecansee").join("settings.json");
        Settings { window_size: Some([800.0, 600.0]), last_location: Some("/one/".into()), ..Settings::default() }.save_to(&path);
        let one = Settings::load_from(&path);
        let mut other: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        other["window_size"] = serde_json::json!([1000.0, 700.0]);
        other["last_location"] = serde_json::json!("/two/");
        std::fs::write(&path, serde_json::to_vec(&other).unwrap()).unwrap();
        one.save_at_exit_to(&path);
        let now = Settings::load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((now.window_size, now.last_location.as_deref()), (Some([800.0, 600.0]), Some("/one/")));
    }

    /// #130: another window adds a bookmark and saves while this one runs; this one then saves its
    /// own change (the volume). The bookmark stays, and so does the volume.
    #[test]
    fn a_save_keeps_what_another_window_saved() {
        let dir = test_dir("two-windows");
        let path = dir.join("eyecansee").join("settings.json");
        Settings::default().save_to(&path);
        let mut this = Settings::load_from(&path);
        let mut other: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        other["last_location"] = serde_json::json!("/elsewhere/");
        std::fs::write(&path, serde_json::to_vec(&other).unwrap()).unwrap();
        this.video_volume = this.video_volume / 2 + 1;
        this.save_to(&path);
        let now = Settings::load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(now.last_location.as_deref(), Some("/elsewhere/"), "the other window's change undone");
        assert_eq!(now.video_volume, this.video_volume, "this window's change not written");
    }

    /// Audit 8/12 A8.1: window 1 adds a bookmark and saves, then window 2, which read the
    /// settings before, adds another: both stay. Then window 2 removes one of its own: the other
    /// window's stays.
    #[test]
    fn bookmarks_added_in_two_windows_both_stay() {
        use crate::bookmarks::Bookmark;
        let dir = test_dir("two-windows-bookmarks");
        let path = dir.join("eyecansee").join("settings.json");
        let first = Bookmark { name: String::new(), address: "/first/".into() };
        Settings { bookmarks: vec![first.clone()], ..Settings::default() }.save_to(&path);
        let mut two = Settings::load_from(&path);
        // Window 1, another process, adds a bookmark and writes the file.
        let mut one: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        one["bookmarks"].as_array_mut().unwrap().push(serde_json::json!({"name": "", "address": "/one/"}));
        std::fs::write(&path, serde_json::to_vec(&one).unwrap()).unwrap();
        let of_two = Bookmark { name: String::new(), address: "/two/".into() };
        two.bookmarks.push(of_two.clone());
        two.save_to(&path);
        // Read without `load_from`, which would take this process for a window that just started.
        let after_add = serde_json::from_slice::<Settings>(&std::fs::read(&path).unwrap()).unwrap().bookmarks;
        two.bookmarks.retain(|b| *b != first);
        two.save_to(&path);
        let after_remove = Settings::load_from(&path).bookmarks;
        std::fs::remove_dir_all(&dir).unwrap();
        let of_one = Bookmark { name: String::new(), address: "/one/".into() };
        assert_eq!(after_add, [first, of_two.clone(), of_one.clone()], "window 1's bookmark lost");
        assert_eq!(after_remove, [of_two, of_one], "window 1's bookmark lost at a removal");
    }

    /// The saves of the tests waiting for their turn (`save_in_turn`), for each file: told when
    /// they are about to wait.
    static WAITING: std::sync::Mutex<Vec<(PathBuf, std::sync::mpsc::Sender<()>)>> = std::sync::Mutex::new(Vec::new());

    pub(super) fn waiting_for_the_turn(path: &Path) {
        let waiting = WAITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (_, tx) in waiting.iter().filter(|(p, _)| p == path) {
            let _ = tx.send(());
        }
    }

    /// Audit 8/12 A8.4: the window closes while a save on its own (a folder just opened) is still
    /// writing. The closing save waits for it; that save, ending, takes the file to hold what it
    /// wrote. The folder and the size of the window closing are written all the same, not the
    /// other window's.
    #[test]
    fn the_last_window_closed_is_remembered_after_a_save_on_its_own() {
        let dir = test_dir("last-closed-busy");
        let path = dir.join("eyecansee").join("settings.json");
        Settings { window_size: Some([800.0, 600.0]), last_location: Some("/one/".into()), ..Settings::default() }.save_to(&path);
        let one = Settings::load_from(&path);
        let mut other: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        other["window_size"] = serde_json::json!([1000.0, 700.0]);
        other["last_location"] = serde_json::json!("/two/");
        std::fs::write(&path, serde_json::to_vec(&other).unwrap()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        WAITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((path.clone(), tx));
        // The save on its own, still writing.
        let busy = SAVING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let closing = {
            let (one, path) = (one.clone(), path.clone());
            std::thread::spawn(move || one.save_at_exit_to(&path))
        };
        rx.recv().unwrap();
        // It ends: the file holds what it wrote, this window's folder and size.
        crate::settings_merge::remember(&path, serde_json::to_value(&one).unwrap());
        drop(busy);
        closing.join().unwrap();
        let now = Settings::load_from(&path);
        WAITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(p, _)| *p != path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((now.window_size, now.last_location.as_deref()), (Some([800.0, 600.0]), Some("/one/")));
    }

    /// "Servers saved in plain text" is said the first time only, and remembered at the next start.
    #[test]
    fn plain_servers_warned_once() {
        let dir = test_dir("plain-once");
        let path = dir.join("eyecansee").join("settings.json");
        let mut s = Settings::load_from(&path);
        assert!(s.plain_warning_due_at(Some(&path)), "not said the first time");
        assert!(!s.plain_warning_due_at(Some(&path)), "said twice");
        let again = Settings::load_from(&path).plain_warning_due_at(Some(&path));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!again, "said again after a new start");
    }

    /// #130, N2 (Windows 11, 7/12): two windows open, the other one says "Servers saved in plain text"
    /// and writes so; this one, which read the settings before, said it again.
    #[test]
    fn plain_servers_warned_once_for_all_the_windows() {
        let dir = test_dir("plain-two");
        let path = dir.join("eyecansee").join("settings.json");
        Settings::default().save_to(&path);
        let mut this = Settings::load_from(&path);
        let mut other = Settings::load_from(&path);
        assert!(other.plain_warning_due_at(Some(&path)), "not said in the other window");
        let said_again = this.plain_warning_due_at(Some(&path));
        let now = Settings::load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!said_again, "said again in this window");
        assert!(this.servers_plain_warned && now.servers_plain_warned);
    }

    /// Two windows in one test process share what each took the file to hold: this window's
    /// back in place after the other one read or wrote.
    fn this_window_again(this: &Settings, path: &Path) {
        crate::settings_merge::remember(path, serde_json::to_value(this).unwrap());
    }

    /// Audit 8/12 SVA (Piero, 8/12): a master password set in another window makes "Servers saved
    /// in plain text" due again in this one, which had already said it; a save of this window's
    /// other settings does not undo that; said here, it is not due again at the next start.
    #[test]
    fn plain_servers_warned_again_after_a_master_password_set_elsewhere() {
        let dir = test_dir("plain-again-other");
        let path = dir.join("eyecansee").join("settings.json");
        Settings::default().save_to(&path);
        let mut this = Settings::load_from(&path);
        assert!(this.plain_warning_due_at(Some(&path)), "not said the first time");
        Settings::load_from(&path).plain_warning_again_at(Some(&path));
        this_window_again(&this, &path);
        this.wrap_around = true;
        this.save_to(&path);
        let due_here = this.plain_warning_due_at(Some(&path));
        let due_at_restart = Settings::load_from(&path).plain_warning_due_at(Some(&path));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(due_here, "not said again after a master password set in another window");
        assert!(!due_at_restart, "said again at the next start");
    }

    /// Audit 8/12 SVA: the master password set in a window that never said "Servers saved in plain
    /// text", after another window said it: due again, in every window.
    #[test]
    fn plain_servers_warned_again_after_a_master_password_set_here() {
        let dir = test_dir("plain-again-here");
        let path = dir.join("eyecansee").join("settings.json");
        Settings::default().save_to(&path);
        let mut this = Settings::load_from(&path);
        assert!(Settings::load_from(&path).plain_warning_due_at(Some(&path)), "not said in the other window");
        this_window_again(&this, &path);
        this.plain_warning_again_at(Some(&path));
        let due = Settings::load_from(&path).plain_warning_due_at(Some(&path));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(due, "not said again after a master password set here");
    }

    /// Audit 1.16 (ED): a highlighter chosen at 40% on a first start (no settings.json), or after
    /// a file set aside (not JSON, not UTF-8), came back at full opacity at the next start:
    /// `upgraded` took the defaults for the settings of an older version. Those of an older
    /// version are still brought up to date.
    #[test]
    fn ed_highlighter_chosen_on_a_first_start_kept() {
        use crate::edit::{doc::Style, geom::Kind};
        let dir = test_dir("ed");
        let path = dir.join("settings.json");
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("{}".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for (case, before) in [("no file", None), ("not JSON", Some(b"{ not json".to_vec())), ("not UTF-8", Some(utf16))] {
            if let Some(bytes) = before {
                std::fs::write(&path, bytes).unwrap();
            }
            let mut s = Settings::load_from(&path);
            s.edit_styles = vec![(Kind::Highlight, Style { opacity: 0.4, ..Style::default() })];
            s.save_to(&path);
            assert_eq!(Settings::load_from(&path).edit_styles[0].1.opacity, 0.4, "{case}");
            std::fs::remove_file(&path).unwrap();
            let _ = std::fs::remove_file(path.with_extension("json.bad"));
        }
        // A file that cannot be read is never saved over during that start: what it starts with
        // is the same as a first start (and `load` without a folder for the settings).
        std::fs::create_dir(&path).unwrap();
        assert!(Settings::load_from(&path).edit_multiply, "not read");
        assert!(Settings::default().edit_multiply, "no folder for the settings");
        std::fs::remove_dir(&path).unwrap();
        let old = r#"{"edit_styles": [["Highlight", {"color": [255, 230, 0], "width": 0.004, "opacity": 0.4, "dash": "Solid"}]]}"#;
        std::fs::write(&path, old).unwrap();
        let s = Settings::load_from(&path);
        assert_eq!((s.edit_styles[0].1.opacity, s.edit_multiply), (1.0, true), "settings of an older version");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #189: the switch of the log, read before the rest without a log, is what `load_from` reads:
    /// on with an unknown value in another key, off where its own value is not understood, the
    /// file is not JSON or is missing; and the peek sets nothing aside.
    #[test]
    fn the_log_switch_read_before_the_rest_as_the_rest() {
        let dir = test_dir("log-switch");
        let path = dir.join("settings.json");
        for text in [
            r#"{"diagnostic_log": true}"#,
            r#"{"theme": "sepia", "diagnostic_log": true}"#,
            r#"{"diagnostic_log": "yes", "theme": "dark"}"#,
            r#"{"diagnostic_log": false}"#,
            "{ not json, \"diagnostic_log\": true",
            "{}",
        ] {
            std::fs::write(&path, text).unwrap();
            let peek = log_switch_in(&path);
            assert!(path.exists() && !path.with_extension("json.bad").exists(), "{text}");
            assert_eq!(peek, Settings::load_from(&path).diagnostic_log, "{text}");
            let _ = std::fs::remove_file(path.with_extension("json.bad"));
        }
        assert!(!log_switch_in(&dir.join("missing.json")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// At full screen (F11, the slideshow) the window's size and state stay as they were: closed
    /// from there, with "remember" the window reopened as large as the screen (audit 1.11).
    #[test]
    fn full_screen_not_remembered() {
        let mut s = Settings::default();
        let normal = egui::ViewportInfo { maximized: Some(false), fullscreen: Some(false), ..Default::default() };
        s.note_window(egui::vec2(900.0, 600.0), &normal);
        assert_eq!((s.window_size, s.window_maximized), (Some([900.0, 600.0]), false));
        let full = egui::ViewportInfo { maximized: Some(false), fullscreen: Some(true), ..Default::default() };
        s.note_window(egui::vec2(1920.0, 1080.0), &full);
        assert_eq!((s.window_size, s.window_maximized), (Some([900.0, 600.0]), false));
        // Full screen from a maximised window: still maximised, whatever the desktop says then.
        s.note_window(egui::vec2(1920.0, 1040.0), &egui::ViewportInfo { maximized: Some(true), ..Default::default() });
        s.note_window(egui::vec2(1920.0, 1080.0), &full);
        assert_eq!((s.window_size, s.window_maximized), (Some([900.0, 600.0]), true));
    }

    /// A settings file from before #151 has no `smooth`: the pictures are smoothed.
    #[test]
    fn smooth_is_on_in_an_old_file() {
        let s: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50, "wheel_zoom": false}"#).unwrap();
        assert!(s.smooth);
        assert!(Settings::default().smooth);
        let off: Settings = serde_json::from_str(r#"{"smooth": false}"#).unwrap();
        assert!(!off.smooth);
    }

    /// A settings file from before #349 has no `double_click_full`: a double click goes back to
    /// the grid; "Goes to full screen" chosen is read and written back as it is.
    #[test]
    fn double_click_goes_back_to_the_grid_in_an_old_file() {
        let s: Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50, "wheel_zoom": false}"#).unwrap();
        assert!(!s.double_click_full);
        assert!(!Settings::default().double_click_full);
        let full: Settings = serde_json::from_str(r#"{"double_click_full": true}"#).unwrap();
        assert!(full.double_click_full);
        let written = serde_json::to_value(&full).unwrap();
        assert_eq!(written["double_click_full"], serde_json::Value::Bool(true));
        let again: Settings = serde_json::from_value(written).unwrap();
        assert!(again.double_click_full);
    }
}
