// In release on Windows, no console window next to the program's window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Diagnostic log: with `EYECANSEE_LOG=1` writes to stderr what happens, with the seconds since
/// startup; with `EYECANSEE_LOG=<file>` appends it to that file, so the instance started again
/// after an engine is downloaded (which inherits the variable) writes on in the same log; without
/// the variable, Options > Diagnostics writes a file for each start (`logging`, #189).
/// Defined before the modules so they can use it too.
macro_rules! log {
    ($($arg:tt)*) => {
        if $crate::logging::log_enabled() {
            $crate::logging::log_line(&format!($($arg)*));
        }
    };
}

mod actions;
mod addons_ui;
mod address;
mod audio_convert;
mod audio_job;
mod app_dialogs;
mod app_new;
mod argument;
mod batch;
mod batch_page;
mod batch_summary;
mod batch_video;
mod bar_rows;
mod bookmarks;
mod box_keys;
mod browser;
mod cad;
mod cad_engine;
mod cad_geom;
mod cad_compare;
mod cad_compare_view;
mod cad_convert;
mod cad_hpgl;
mod cad_image;
mod cad_layers;
mod cad_layers_panel;
mod cad_layout;
mod cad_meta;
mod cad_measure;
mod cad_shape;
mod cad_shx;
mod clip_open;
mod cad_svg;
mod cad_text;
mod cad_units;
mod cad_view;
mod component;
mod downloads;
mod confirm;
mod convert;
#[cfg(debug_assertions)]
mod debug_shot;
mod decode;
mod desktop_icon;
#[cfg(windows)]
mod desktop_icon_win;
mod devices;
mod dup_page;
mod duplicates;
mod edit;
mod encode;
mod eyedropper;
mod encoders;
mod engine;
mod fault;
mod first_start;
mod first_start_desktop;
mod first_start_ui;
mod ffmpeg;
mod ffmpeg_ask;
mod ffmpeg_files;
mod file_dialogs;
mod folder_pick;
mod fonts;
mod error_bar;
mod frame;
mod frames;
mod frames_view;
mod help_spot;
mod ftp;
mod gps_track;
mod gpu_start;
mod grid;
mod help;
mod help_search;
mod host_question;
mod human;
mod help_icons;
mod i18n;
mod input_log;
mod jobs_report;
mod kept;
mod licenses;
mod icons;
mod listing;
mod loader;
mod log_options;
mod logging;
mod menu;
mod messages;
mod notice_list;
mod meta;
mod meta_read;
mod meta_wait;
mod measure_model;
mod measure_view;
mod meta_panel;
mod meta_strip;
mod meta_write;
mod mwg;
mod pixel_limit;
mod reduce;
mod view_memory;
mod raw_meta;
mod model;
mod model_3mf;
mod model_3ds;
mod model_amf;
mod model_dae;
mod model_export;
mod model_export_job;
mod model_export_obj;
mod model_export_page;
mod model_fbx;
mod model_gltf;
mod model_gltf_unpack;
mod model_ifc;
mod model_limit;
mod model_cpu;
mod model_lines;
mod model_measure;
mod model_mtl;
mod model_off;
mod model_ply;
mod model_smooth;
mod model_text;
mod model_vrml;
mod model_x3d;
mod model_view;
mod mipmap;
mod exif_place;
mod smooth_gpu;
mod turn_undo;
mod motion;
mod motion_view;
mod mp4;
mod mpv;
mod mpv_load;
mod mpv_player;
mod mpv_stream;
mod mtp;
mod navigation;
mod occt;
mod open_copy;
mod options_tabs;
mod new_folder;
mod new_image;
mod off;
mod paint;
mod phone_copy_window;
mod pano;
mod pano_view;
mod presets;
mod psd;
mod quit_phone;
mod render3d;
mod render_gpu;
mod render_shine;
mod replace;
mod rotate;
mod edit_page;
mod save_back;
mod save_dialogs;
mod section_view;
mod selection;
mod server_manager;
mod servers;
mod settings;
mod sidecar;
mod sidecar_follow;
#[cfg(feature = "shots")]
mod shots;
mod sftp;
mod single;
mod slideshow;
mod source;
mod theme;
#[cfg(any(target_os = "linux", windows))]
mod system_theme;
mod thumb_details;
mod thumb_memory;
mod thumb_queue;
mod test_copy;
mod temp_file;
#[cfg(test)]
mod test_alloc;
#[cfg(test)]
mod read_live;
mod thumbcache;
mod ticked;
mod tips;
mod toolbar;
mod toolbar_end;
mod transfer;
mod transfer_end;
mod transform;
mod trash;
mod tree;
mod ultrahdr;
mod update;
mod vault_page;
mod video;
mod video_back;
mod video_copy;
mod video_turn;
mod video_full;
mod video_frame;
mod video_read;
mod viewer;
mod watch;
mod window_close;
#[cfg(any(windows, test))]
mod window_place;
mod xmp;
mod xmp_pano;
mod xmp_ext;
mod xmp_fields;
mod zoom;
mod zoom_bar;
#[cfg(test)]
mod help_check;
#[cfg(test)]
mod audit_family_1;
#[cfg(test)]
mod audit_servers;
#[cfg(test)]
mod window_keys;
#[cfg(test)]
mod viewer_keys_tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use eframe::egui::{self, Key, TextureHandle};
use actions::Act;
use address::AddressForm;
use fonts::BOLD;
use i18n::I18n;
use loader::{Loader, Msg};
use settings::{Settings, WindowStart};
use source::Listing;

/// Version number: it lives only in the `VERSION` file (and, identical, in `Cargo.toml`; a test checks it).
fn version() -> &'static str {
    include_str!("../VERSION").trim()
}

/// Drag of the grid's scroll bar; `lost` when the pointer has left the window and egui has
/// stopped following it.
pub(crate) struct BarDrag {
    /// Distance of the mouse from the top edge of the handle.
    grab: f32,
    lost: bool,
}

/// Part of the window that receives arrows and Tab.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Focus {
    Grid,
    /// Device highlighted in the Devices block (Enter opens it).
    Devices(usize),
    Tree,
}

/// A paste waiting for answers about names already in the destination.
struct PasteAsk {
    dir: String,
    /// Still to ask; `None` until the loader has looked.
    conflicts: Option<Vec<String>>,
    choices: HashMap<String, transfer::Choice>,
    /// "Apply to all".
    all: bool,
}

/// Tabs of the Options window.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum OptTab {
    #[default]
    General,
    Look,
    Viewer,
    Slideshow,
    Video,
    Editor,
    Resize,
    Deleting,
    Thumbnails,
    /// The diagnostic log (#189).
    Diagnostics,
    /// The add-ons, to download or update (#212).
    Addons,
}

/// Images kept in memory around the one open in the viewer, on each side.
const AROUND: usize = 2;
/// Seconds between attempts on a phone that shows no storage (like the device check).
const RETRY_SECS: f64 = 2.0;

struct App {
    i18n: I18n,
    /// Available languages (code, name in the language itself), for the Options.
    languages: Vec<(&'static str, String)>,
    rt: tokio::runtime::Runtime,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    loader: Option<Loader>,
    /// Source prefix shown in the address bar.
    base: String,
    /// Current folder, relative to the source's root.
    dir: String,
    /// Listings already read, used by both the tree and the grid. F5 empties them.
    listings: HashMap<String, Result<Listing, String>>,
    listing_pending: HashSet<String>,
    generation: u64,
    /// Item selected in the grid: folders first, then images.
    selected: usize,
    /// Selection shown. On entering a folder there is none: it appears at the first click or key
    /// (arrows from the first item), otherwise it looked like another folder chosen next to the tree.
    cursor: bool,
    /// The ".." cell is selected (only while `cursor` is false: nothing else is, so Delete and
    /// Rename have no target).
    up_selected: bool,
    /// Items marked with Ctrl+click, Shift+click, Shift+arrows or Ctrl+A (paths): when there are
    /// any, they are the selection shown and Delete acts on all of them. `anchor`: where a Shift
    /// range starts.
    marked: selection::Marked,
    anchor: usize,
    /// Rectangle being dragged on the grid: corner where it started (grid coordinates, so it
    /// follows scrolling) and the marks there were already (kept with Ctrl).
    band: Option<(egui::Pos2, HashSet<String>)>,
    /// Part receiving arrows and Tab: the last click decides, then Tab moves from one to the other.
    focus: Focus,
    /// Tree nodes in the order they appear (block, folder), for the arrows; from `tree_split`
    /// onwards those of "This computer", before them those of the devices.
    tree_rows: Vec<(egui::Id, String)>,
    tree_split: usize,
    /// Folder just opened: the grid starts again from the first preview (unless `remember_scroll`).
    scroll_top: bool,
    /// Metadata of the selected image (index among the images), last request made, and since
    /// when the panel waits for its answer.
    meta: Option<(usize, Result<Option<meta::Meta>, String>)>,
    meta_asked: Option<(u64, usize)>,
    meta_wait: meta_wait::Wait,
    /// Phone without storage in the open folder: when to read it again (egui time).
    retry_at: Option<f64>,
    /// The framed device was changed from the keyboard: it must be scrolled into view.
    scroll_to_device: bool,
    /// Drag of the grid's scroll bar in progress.
    bar_drag: Option<BarDrag>,
    /// Area of the grid's cells in the previous frame (the bar is on its right).
    grid_rect: Option<egui::Rect>,
    /// Tab pressed (`Some(true)` with Shift: reverse direction), removed from the input before
    /// egui uses it to move between its controls.
    tab: Option<bool>,
    scroll_to_selected: bool,
    /// Index (among the images) of the one open in the viewer.
    viewing: Option<usize>,
    /// The video playing in the viewer.
    video: Option<video::Playing>,
    /// Where the video saved turned was, for it to open there again, once (#211).
    video_place: Option<(String, mpv::Place)>,
    /// The add-ons being downloaded (`downloads`).
    downloads: downloads::Downloads,
    /// Why EyeCanSee could not be started again after the engine download.
    restart_error: Option<String>,
    /// The list of the viewer's keys open (the Keys button of the status bar, 3D and CAD viewers).
    keys_open: bool,
    /// Image to open as soon as the folder's listing arrives.
    start: Option<String>,
    /// Thumbnails in memory: only those in the window around the visible rows (`thumb_keep`).
    thumbs: HashMap<usize, Result<mipmap::Picture, String>>,
    thumb_keep: std::ops::Range<usize>,
    /// Thumbnails already done (on disk), not to be queued again for background generation.
    generated: HashSet<usize>,
    /// The details under the thumbnails (#139) that came, by path, and those asked meanwhile.
    thumb_infos: HashMap<thumb_details::Version, thumb_details::Info>,
    info_asked: HashSet<thumb_details::Version>,
    /// Last queue sent to the loader: (visible images, selected, generation).
    thumb_queue_key: Option<(std::ops::Range<usize>, Option<usize>, u64)>,
    full: HashMap<usize, Result<mipmap::Picture, String>>,
    /// Own size of the pictures shown at another one (beyond 8192 px, SVGs), by path: the status bar's.
    own_sizes: HashMap<String, [u32; 2]>,
    model: model_view::State,
    /// Zoom of the viewer in screen pixels per image pixel (`None` = fitted to the window), for the
    /// image `zoom_of`; `pan` = centre of the view in image pixels. A new image starts fitted.
    zoom: Option<f32>,
    zoom_of: Option<usize>,
    /// Flips and quarter turns of the open image, not saved yet (Image > Transform); they go
    /// with the zoom when another image opens.
    turn: transform::Turn,
    /// Ctrl+Z and Ctrl+Y on `turn` (#157).
    turn_steps: turn_undo::Steps,
    /// "Save" asked and prepared: the image, its turn, the file to write and whether it lost
    /// quality, for the confirmation of the overwrite.
    save_ready: Option<(String, transform::Turn, Arc<Vec<u8>>, bool)>,
    /// "Save" asked on a picture too large for the memory once decoded: the image, its turn and
    /// the memory it needs, for the question (`view_memory::save_big_window`).
    save_big: Option<(String, transform::Turn, u64)>,
    /// FFmpeg offered to save a turned video (`ffmpeg_ask`).
    ffmpeg_ask: Option<ffmpeg_ask::Ask>,
    /// Images being prepared or saved after a turn: not saved again until done (status bar).
    saving: HashSet<String>,
    /// The image whose "Save" is being prepared, before the confirmation (status bar).
    preparing: Option<String>,
    /// Names left out of a "Save" on the grid (animated…), shown once every save is done.
    skipped: Vec<String>,
    /// Names left out of a "Save" on the grid as too large for the memory, shown with `skipped`.
    skipped_large: Vec<String>,
    /// Images and videos saved by a transform on the grid (how many, how many videos), for the summary once every save is done.
    batch_saved: Option<(transform::Op, usize, usize)>,
    /// An image just saved from Rotate and crop, as the viewer shows it: kept in the viewer when
    /// the file and the folder listing change, instead of the old one until it is read again.
    fresh: Option<(String, mipmap::Picture)>,
    /// Leaving an image with changes not saved: what was asked, while the question is open.
    after_turn: Option<save_dialogs::After>,
    /// The same, after Save was chosen: done once the save is confirmed.
    after_save: Option<save_dialogs::After>,
    /// A message in a window (a "Save" refused, how a grid save went), with its title.
    notice: Option<save_dialogs::Notice>,
    /// KDE holds the phone: asking whether to terminate kiod (`kiod_window`).
    kiod_ask: bool,
    /// An SFTP server never used from this computer, or an FTPS server whose certificate no
    /// authority vouches for: asking whether to trust it (`host_window`), about `host_question`.
    host_ask: bool,
    host_question: Option<host_question::Question>,
    /// In the status bar until the next source: the phone is open through the desktop's mount.
    status_note: Option<String>,
    /// An address from outside that arrived while the editor was open: opened once it closes
    /// (`navigation::hold`).
    held_open: Option<String>,
    /// When a passing `status_note` goes away by itself (`egui` time), such as a file removed.
    note_until: Option<f64>,
    /// The models of an export still to come, and those whose new files have something otherwise
    /// (#179): said in one message at its end (`model_view::ExportSaid`).
    export_said: model_view::ExportSaid,
    /// The message of a stalled phone, while it lasts (`App::phone_stall`).
    stall_notice: Option<String>,
    /// The star menu of the bookmarks, and their Configure window.
    bookmarks: bookmarks::State,
    /// File > Server manager: the window, with the server being changed.
    server_manager: Option<AddressForm>,
    /// The master password asked before a saved server is used.
    unlock: Option<vault_page::Unlock>,
    /// The saved servers, listed in the left panel.
    saved_servers: Vec<servers::Saved>,
    /// The folder last open in each source (by base; a phone or a server entered from its row in
    /// the left panel, by that row's address: `place_key`), to go back to it from the left panel.
    last_dirs: HashMap<String, String>,
    place_key: Option<String>,
    /// File > Open location: the window, with what is typed in it.
    open_address: Option<AddressForm>,
    /// A transform on images of the grid: the images and the operation, to confirm.
    batch_turn: Option<(Vec<String>, transform::Op)>,
    /// The window at the end of Convert… and the commands that share its work (`batch_summary`).
    batch_summary: Option<batch_summary::Summary>,
    /// The report of several jobs that ended (#328), the copies that ended quietly while another
    /// job ran, for the next report, and the windows waiting for the one open (#329).
    jobs_report: Option<jobs_report::Report>,
    jobs_quiet: Vec<jobs_report::Part>,
    waiting: std::collections::VecDeque<jobs_report::Waiting>,
    pan: egui::Vec2,
    /// Zoom shown, for the status bar.
    zoom_shown: f32,
    /// The zoom's limits for the status bar, and the zoom it asks for (`zoom_bar`).
    zoom_bar: zoom::Bar,
    /// Wheel turned towards the next image, in notches, when the wheel changes image.
    wheel_notches: f32,
    /// Viewer images already requested from the loader.
    pending: HashSet<usize>,
    thumb_size: f32,
    address: String,
    error: Option<String>,
    /// The folder's or the viewer's error closed with the bar's ✕ (`folder_error`,
    /// `viewer_error`): it stays closed while the same text comes back.
    lasting_closed: Option<String>,
    /// Images changed on a phone or server whose saving failed, kept on the computer (`kept.rs`).
    kept: Vec<kept::Kept>,
    /// New version downloaded at startup, waiting for "Install and restart".
    update: Option<update::Ready>,
    /// Help > Check for updates: what to show (`None` = window closed).
    update_note: Option<String>,
    /// "Save in another format" window.
    convert: Option<convert::Window>,
    /// The format of the last Save as…, proposed by the next one while the program is open.
    save_as_format: Option<encode::Format>,
    /// Rotate and crop, a page of its own.
    editor: Option<edit_page::Window>,
    /// Images found animated or with several pages, by the viewer or from their start (`edit_page::Animated`): the editor is off for them.
    animated: crate::edit_page::Animated,
    /// Frames of animated images and pages of TIFFs, played and turned in the viewer.
    frames: frames_view::State,
    /// Videos of Motion Photos, played in the viewer.
    motion: motion_view::State,
    /// 360° panoramas, shown as a sphere in the viewer (#188).
    pano: pano_view::State,
    /// Find duplicates: the search and its results page.
    duplicates: Option<dup_page::Window>,
    /// Convert and resize several images: the choices, then the work.
    batch: Option<batch_page::Window>,
    /// The choices of the last one, kept while the program is open.
    batch_form: Option<batch_page::Form>,
    /// The slideshow under way, at full screen.
    show: Option<slideshow::Show>,
    title: String,
    /// The guide (F1, Help > Guide).
    help: help::Guide,
    /// The tip at startup shown, by its place in `tips::TIPS` (issue #113).
    tip: Option<tips::Open>,
    /// The first-start window (#212), while open.
    first_start: Option<first_start_ui::Open>,
    about: bool,
    /// App icon for the About window, made the first time it opens.
    about_icon: Option<TextureHandle>,
    settings: Settings,
    devices: Vec<devices::Device>,
    /// The tree must open down to the current folder (after every folder change).
    reveal: bool,
    /// Options window open, and its tab.
    options: bool,
    options_tab: OptTab,
    /// Options > Add-ons, while shown.
    addons_tab: addons_ui::Tab,
    /// Confirmation of emptying the cache in progress: (thumbnails, bytes).
    purge_confirm: Option<(u64, u64)>,
    /// Sources already gone through cache maintenance in this session.
    maintained: HashSet<String>,
    /// Item waiting for the user to confirm its deletion: path, size (images only), what deleting
    /// it does, on an NTFS disk (warning: Nautilus does not restore from there).
    delete_confirm: Option<(Vec<String>, Option<u64>, source::Deletion, bool)>,
    /// Check of the folders about to be deleted for what the grid does not show (its button).
    delete_check: Option<file_dialogs::DeleteCheck>,
    /// Items to put back from the trash, one at a time; one is on its way (`restore_busy`), or its
    /// name is taken and the user is asked what to do (`restore_conflict`, its path in the trash).
    restore_queue: std::collections::VecDeque<String>,
    restore_busy: bool,
    restore_conflict: Option<String>,
    /// Ctrl+C / Ctrl+X.
    clip: Option<transfer::Clip>,
    /// Paste from a menu: the folder and when it was asked, until the clipboard read for it
    /// arrives (`App::ask_paste`).
    paste_to: Option<(String, std::time::Instant)>,
    paste_ask: Option<PasteAsk>,
    /// Copy running: progress, move, source (`base`) and folder where it goes.
    transfer: Option<(Arc<transfer::Progress>, bool, String, String)>,
    /// When the folders filled by the copy were last read again.
    touched_at: f64,
    /// Items whose deletion is under way, for the status bar.
    deleting: usize,
    /// Window closed during a copy: it closes when the copy has stopped.
    quit_after_transfer: bool,
    /// The ✕ while a phone copies by itself: its question, and its answer.
    quit_phone: quit_phone::Quit,
    /// "Don't save" before quitting: the turned picture stays as shown until the window goes,
    /// and the ✕ that follows does not ask again (a frame of the picture not turned showed first).
    quit_dropped_turn: bool,
    /// The window's ✕ over the editor with "goes back to the grid" off: EyeCanSee closes once the
    /// editor has (`window_close`); `Some(true)`: the editor asked about its changes.
    quit_after_editor: Option<bool>,
    /// Rename in progress: name being written, path, first frame (focus and selection to set).
    rename: Option<(String, String, bool)>,
    /// New folder: name, the folder it goes in, first frame (the name gets selected).
    new_folder: Option<(String, String, bool)>,
    /// File > New image…: its window is open.
    new_image: Option<new_image::Form>,
    /// Export as a 3D model…: its window is open.
    model_export: Option<model_export_page::Form>,
    /// The format of the last export of a 3D model, proposed again.
    model_export_kind: model_export::Kind,
    /// A folder just made, or the editor's copy just saved: selected (and shown in the viewer)
    /// once its folder is read again.
    select_after: Option<String>,
    /// Enter (true) or Esc (false) pressed while a confirmation is open (deletion, name taken):
    /// taken through `answer`, by the window on top only.
    key_answer: Option<bool>,
    /// The open local folder, watched for changes made outside EyeCanSee.
    watcher: Option<notify::RecommendedWatcher>,
    watched: Option<std::path::PathBuf>,
    /// Folder changed on disk: when to read it again (egui time), so a burst of events
    /// (a big file being copied) gives one listing every 0.3 s.
    changed_at: Option<f64>,
    /// Folders being read again after a change: their new listing replaces the old one in place.
    relisting: HashSet<String>,
    /// Asked to be read again while a listing was on its way: that one may be from before the
    /// change, so it is read once more when it arrives.
    relist_again: HashSet<String>,
    /// Item chosen from a right-click menu, run when the frame is drawn (never during the grid).
    act: Option<Act>,
    /// This copy listens for later starts (`single`), from the start of `main`.
    single: Option<single::Inbox>,
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Before the scenes add theirs: what the keyboard and the mouse gave, in the diagnostic log.
        input_log::write(ctx, raw_input);
        // winit does not read the desktop's theme on Linux (#100), and on Windows it follows a
        // change one step late: the portal's, or the registry's.
        #[cfg(any(target_os = "linux", windows))]
        system_theme::fill(ctx, raw_input);
        #[cfg(feature = "shots")]
        self.shots_input(raw_input);
        // Asked for in a frame before: it comes as a paste some frames later (on Windows not in the
        // next one: "Paste into this folder" went into the folder open, 2026-11-08), or never
        // (nothing on the clipboard): forgotten after a second, so a later Ctrl+V goes where it is.
        if self.paste_to.as_ref().is_some_and(|(_, at)| at.elapsed() > std::time::Duration::from_secs(1)) {
            self.paste_to = None;
        }
        let paste_to = if raw_input.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) { self.paste_to.take().map(|(dir, _)| dir) } else { None };
        browser::menu_clicks(ctx, raw_input);
        box_keys::f6(ctx, raw_input);
        if self.asking_keys(ctx, raw_input) || self.box_keys(ctx, raw_input) {
            return;
        }
        self.first_start_keys(ctx, raw_input);
        self.viewer_bar_keys(ctx, raw_input);
        // Save as, Find duplicates and the slideshow cover the grid: Tab, copy and paste are not its (#311).
        let page = self.convert.is_some() || self.dup_page_shown() || self.show.is_some();
        if page || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || self.rename.is_some() || self.new_folder.is_some() {
            return;
        }
        // Copy, cut and paste reach the app as events, not keys. On Windows Shift+Del is a cut
        // for egui: here it is the deletion for good, as everywhere else in EyeCanSee.
        let mods = ctx.input(|i| i.modifiers);
        let shift_del = cfg!(windows) && mods.shift && !mods.command;
        // In the editor Ctrl+C copies the result (with Selection, that part), Ctrl+X cuts the part,
        // Ctrl+V pastes it, or an image copied in another program; no files are cut or pasted there.
        // Not with Save in another format open over it: its name field takes them.
        if self.editor.is_some() && self.convert.is_none() {
            if let Some(a) = self.edit_clip_events(&mut raw_input.events) {
                self.act = Some(a);
            }
            return;
        }
        // Text selected with the mouse (a message in the error bar), or Measure's results: Ctrl+C
        // copies them, not the files. egui drops the selection at a click elsewhere.
        let selected = self.measure_copies() || ctx.plugin::<egui::text_selection::LabelSelectionState>().lock().has_selection();
        let act = &mut self.act;
        let copied = self.clip.as_ref().map(|c| c.text.as_str());
        let viewing = self.viewing.is_some();
        raw_input.events.retain(|e| {
            *act = match e {
                egui::Event::Copy if selected => return true,
                egui::Event::Copy => Some(Act::Copy(None)),
                egui::Event::Cut if shift_del => Some(Act::Delete(None, true)),
                egui::Event::Cut => Some(Act::Cut(None)),
                egui::Event::Paste(text) if transfer::pastes_items(viewing, copied, text) => Some(Act::PasteNow(paste_to.clone())),
                // In the viewer (Edit > Paste is greyed out there), or something copied in another
                // program since: not the old files.
                egui::Event::Paste(_) => return false,
                _ => return true,
            };
            false
        });
        // With the guide open Tab goes into it (`help_window`, #311).
        if self.viewing.is_some() || self.help.open {
            return;
        }
        raw_input.events.retain(|e| match e {
            egui::Event::Key { key: Key::Tab, pressed, modifiers, .. }
                if modifiers.is_none() || modifiers.matches_exact(egui::Modifiers::SHIFT) =>
            {
                if *pressed {
                    self.tab = Some(modifiers.shift);
                }
                false
            }
            _ => true,
        });
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Also with the window hidden: a later start waits for its address to be taken.
        self.answer_handed(ctx);
        gpu_start::frame_drawn(ctx);
        self.save_when_moved(ctx);
    }

    fn on_exit(&mut self) {
        // First: a start from now on must not hand its address to a copy closing (#192).
        self.single = None;
        // Always saved, so if "remember" is chosen later there is already a size.
        if self.loader.is_some() {
            self.settings.last_location = Some(self.display(&self.dir));
        }
        self.settings.save();
        mtp::Phone::let_go_all();
        // The player first, so that mpv lets its files go before the copies are removed.
        self.video = None;
        mpv::wait_closed(std::time::Duration::from_secs(2));
        video_read::forget_copies();
        open_copy::forget_all();
        transfer::remove_left(true);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.pace(frame);
        smooth_gpu::new_frame();
        // Options > Look: applied at once, wherever pictures are drawn.
        mipmap::set_smooth(self.settings.smooth);
        mipmap::set_filter(self.settings.smooth_filter);
        for id in actions::ABOUT {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(id), self.i18n.t(id)));
        }
        let ctx = ui.ctx().clone();
        #[cfg(feature = "shots")]
        self.shots_tick(&ctx);
        self.before_frame(&ctx);
        #[cfg(any(target_os = "linux", windows))]
        system_theme::sync_window(&ctx);
        self.panels(ui, &ctx);
        self.windows(&ctx);

        #[cfg(debug_assertions)]
        debug_shot::debug_screenshot(&ctx);
    }
}

fn main() -> eframe::Result {
    // Before the first line of the log: where it goes (Options > Diagnostics, #189).
    logging::start(settings::log_switch());
    mpv_load::search_safely();
    logging::install_panic_hook();
    // Each start marked, also in a log file shared with an earlier instance.
    log!("EyeCanSee {} started, process {}", version(), std::process::id());
    let arg = std::env::args_os().nth(1).map(|a| argument::argument(&a.to_string_lossy()));
    // Flatpak points XDG_DATA_HOME into the sandbox: files would go to a trash no file manager sees.
    let flatpak_id = std::env::var("FLATPAK_ID").ok();
    if let (Some(_), Some(home)) = (&flatpak_id, std::env::var_os("HOME")) {
        // SAFETY: no other thread is running yet (the listening of `single::start` comes next).
        unsafe { std::env::set_var("XDG_DATA_HOME", std::path::Path::new(&home).join(".local/share")) };
    }
    // The screenshot of a test run must not end up in the user's window.
    let start = if std::env::var_os("EYECANSEE_SCREENSHOT").is_some() { single::Start::Alone } else { single::start(arg.as_deref().unwrap_or("")) };
    // Not next to a copy that holds the name: that copy may be playing its video copies.
    if matches!(start, single::Start::Listening(_) | single::Start::Alone) {
        temp_file::remove_old_copies();
    }
    // The log of Options gets its file only now: a start that hands its address over makes none.
    if !matches!(start, single::Start::HandedOver) {
        logging::keep();
    }
    let inbox = match start {
        single::Start::HandedOver => return Ok(()),
        single::Start::Listening(inbox) => Some(inbox),
        single::Start::Alone | single::Start::NextTo => None,
    };
    // Read while the window is made, so the first frame already has the desktop's colours.
    #[cfg(any(target_os = "linux", windows))]
    system_theme::start();
    let mut settings = Settings::load();
    let backends = gpu_start::before_window(&mut settings);
    engine::set_choice(settings.video_engine);
    // The window is matched to its .desktop file by this id (in Flatpak, the id of the app).
    let app_id = flatpak_id.unwrap_or_else(|| crate::test_copy::NAME.into());
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1200.0, 800.0]).with_app_id(app_id);
    // Title bar and task bar (without it, eframe puts its own). On Windows the icon of the
    // .exe file is something else: `build.rs` embeds it.
    if let Some(icon) = decode::app_icon(256) {
        viewport = viewport.with_icon(egui::IconData { rgba: icon.into_raw(), width: 256, height: 256 });
    }
    // Not maximized: on Windows moved inside the screen's free area once made (#109).
    #[cfg(windows)]
    let fit_window = match settings.window_start {
        WindowStart::Normal => true,
        WindowStart::Maximized => false,
        WindowStart::Remember => !settings.window_maximized,
    };
    match settings.window_start {
        WindowStart::Normal => {}
        WindowStart::Maximized => viewport = viewport.with_maximized(true),
        WindowStart::Remember => {
            if let Some(size) = settings.window_size {
                viewport = viewport.with_inner_size(size);
            }
            viewport = viewport.with_maximized(settings.window_maximized);
        }
    }
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.native_adapter_selector = Some(render_gpu::adapter_selector(settings.graphics));
        setup.device_descriptor = render_gpu::frugal(setup.device_descriptor.clone());
        if let Some(backends) = backends {
            setup.instance_descriptor.backends = backends;
        }
    }
    let language = settings.language.clone();
    let result = eframe::run_native(
        "EyeCanSee",
        options,
        Box::new(move |cc| {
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
            Ok(Box::new(App::new(&cc.egui_ctx, settings, arg).with_gpu(cc).with_single(&cc.egui_ctx, inbox)))
        }),
    );
    if let Err(e) = &result {
        gpu_start::no_window(language.as_deref(), e);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_matches_cargo() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"), "VERSION and Cargo.toml must match");
    }
}
