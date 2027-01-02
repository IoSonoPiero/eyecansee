// In release on Windows, no console window next to the program's window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The tests put their files with opendal itself (`source/dal.rs`).
#![cfg_attr(test, allow(clippy::disallowed_methods))]

// First: the modules after it use its `log!`.
#[macro_use]
mod logging;
mod actions;
mod addons_ui;
mod address;
mod address_complete;
mod address_log;
mod audio_convert;
mod audio_job;
mod app_dialogs;
mod app_new;
mod app_start;
mod argument;
mod balanced;
mod batch;
mod batch_files;
mod batch_page;
mod batch_summary;
mod batch_video;
mod binary;
mod bar_field;
mod bar_rows;
mod bookmark_panel;
mod bookmarks;
mod box_keys;
mod browser;
mod cad;
mod cad_engine;
mod cad_geom;
mod cad_compare;
mod cad_compare_view;
mod cad_convert;
mod cad_dwg;
mod cad_dxf;
mod cad_hpgl;
mod cad_image;
mod cad_layers;
mod cad_layers_panel;
mod cad_layout;
mod cad_meta;
mod cad_measure;
mod cad_shape;
mod cad_shx;
mod clip_edit;
mod clip_keys;
mod clip_open;
mod cad_svg;
mod cad_text;
mod cad_units;
mod cad_view;
mod columns;
mod component;
mod double_click;
mod download_fault;
mod downloads;
mod aside_back;
mod ask_look;
mod confirm;
mod convert;
mod copy_count;
mod copy_image;
mod copy_image_app;
mod crypt;
mod crypt_app;
mod crypt_job;
mod crypt_left;
mod crypt_page;
mod crypt_said;
mod crypt_wait;
mod decrypt_page;
#[cfg(debug_assertions)]
mod debug_shot;
mod decode;
mod default_app;
mod delete_plan;
mod deletion_box;
mod desktop_icon;
#[cfg(windows)]
mod desktop_icon_win;
mod devices;
mod drag;
mod drag_out;
mod dup_page;
mod duplicates;
mod edit;
mod emptying;
mod encode;
mod eyedropper;
mod encoders;
mod engine;
mod fault;
mod first_start;
mod first_start_count;
mod first_start_default;
mod first_start_desktop;
mod first_start_footer;
mod first_start_ui;
mod ffmpeg;
mod ffmpeg_ask;
mod ffmpeg_files;
mod ffmpeg_tags;
mod ffmpeg_tracks;
mod file_dialogs;
mod file_undo;
mod file_undo_app;
mod folder_gone;
mod folder_pick;
mod fonts;
mod error_bar;
mod frame;
mod frames;
mod frames_view;
mod full_screen;
mod help_spot;
mod ftp;
mod gps_track;
mod gpu_start;
mod grid;
mod grid_bar;
mod grid_cell;
mod grid_keys;
mod grid_list;
#[cfg(feature = "heif")]
mod heic_plugin;
mod heic_write;
mod help;
mod help_search;
mod host_question;
mod human;
mod help_icons;
mod i18n;
mod input_hook;
mod inside;
mod input_log;
mod jpeg_segments;
mod job_log;
mod jobs_report;
mod kept;
mod licenses;
mod icons;
#[cfg(test)]
mod ignored_list;
mod listing;
mod loader;
mod log_options;
mod magick_addon;
#[cfg(all(windows, feature = "magick"))]
mod magick_win;
mod old_magick;
mod menu;
mod messages;
mod notice_list;
mod meta;
mod meta_read;
mod meta_wait;
mod measure_model;
mod measure_view;
mod keys_layout;
mod keys_list;
mod meta_panel;
mod meta_strip;
mod meta_unread;
mod meta_write;
mod mwg;
mod pixel_limit;
mod pixel_order;
mod portal_request;
mod reduce;
mod view_memory;
mod raw_counts;
mod raw_meta;
mod raw_size;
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
mod exif_thumb;
mod smooth_gpu;
mod turn_undo;
mod motion;
mod motion_view;
mod mounts;
mod mp4;
mod mp4_data;
mod mpv;
mod mpv_load;
mod mpv_player;
mod mpv_start;
mod mpv_stream;
mod mpv_tracks;
mod mtp;
mod name_case;
mod name_find;
mod name_match;
mod navigation;
mod occt;
mod occt_engine;
mod ocr_langs;
mod ocr_app;
// Without `pdf` only the text of a picture is read.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
mod ocr_engine;
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
mod ocr_job;
mod ocr_options;
mod other_windows;
mod open_copy;
mod opening;
mod share_seen;
mod share_wait;
mod options_tabs;
mod new_folder;
mod new_image;
mod new_window;
mod network;
mod network_panel;
mod drive_moved;
mod greyed;
mod held;
mod page_bar;
mod pages_jobs;
mod pages_page;
mod paint;
mod phone_copy_window;
mod phone_left;
mod phone_session;
mod pano;
mod pano_view;
mod password_form;
mod paste_stop;
#[cfg(feature = "pdf")]
mod pdf;
#[cfg(feature = "pdf")]
mod pdf_column;
#[cfg(feature = "pdf")]
mod pdf_column_view;
mod pdf_default;
#[cfg(feature = "pdf")]
mod pdf_engine;
#[cfg(feature = "pdf")]
mod pdf_find;
#[cfg(feature = "pdf")]
mod pdf_find_list;
#[cfg(feature = "pdf")]
mod pdf_find_list_view;
#[cfg(feature = "pdf")]
mod pdf_find_view;
#[cfg(feature = "pdf")]
mod pdf_layers;
#[cfg(feature = "pdf")]
mod pdf_layers_view;
#[cfg(feature = "pdf")]
mod pdf_options;
#[cfg(feature = "pdf")]
mod pdf_page;
#[cfg(feature = "pdf")]
mod pdf_pages;
#[cfg(feature = "pdf")]
mod pdf_password;
#[cfg(feature = "pdf")]
mod pdf_password_view;
#[cfg(feature = "pdf")]
mod pdf_select;
#[cfg(feature = "pdf")]
mod pdf_select_view;
#[cfg(feature = "pdf")]
mod pdf_strip;
#[cfg(feature = "pdf")]
mod pdf_strip_view;
#[cfg(feature = "pdf")]
mod pdf_text;
#[cfg(feature = "pdf")]
mod pdf_view;
mod place_watch;
#[cfg(any(windows, test))]
mod pointer_back;
mod presets;
#[cfg(feature = "print")]
mod print;
mod print_layout;
#[cfg(all(feature = "print", windows))]
mod print_win;
#[cfg(all(feature = "print", any(windows, test)))]
mod print_win_page;
#[cfg(all(feature = "print", windows))]
mod print_win_queue;
mod proc_lock;
mod process_end;
mod psd;
mod quit_convert;
mod quit_jobs;
mod quit_phone;
mod render3d;
mod render_gpu;
mod render_shine;
mod replace;
mod recycle_bin;
mod restore_over;
mod replaced;
mod rotate;
mod edit_page;
mod save_back;
mod save_cut;
mod save_dialogs;
mod save_end;
mod save_left;
mod save_lock;
mod save_stop;
mod section_view;
mod selection;
mod server_manager;
mod servers;
mod set_aside;
mod settings;
mod settings_merge;
mod sidecar;
mod sidecar_follow;
#[cfg(feature = "shots")]
mod shots;
mod sftp;
mod single;
mod slideshow;
mod small_pages;
mod source;
mod subtitle_files;
mod theme;
#[cfg(any(target_os = "linux", windows))]
mod system_theme;
mod tab_order;
mod thumb_details;
mod thumb_memory;
mod thumb_queue;
mod test_copy;
mod temp_file;
#[cfg(test)]
mod test_alloc;
#[cfg(test)]
mod test_folders;
#[cfg(test)]
mod test_live;
#[cfg(test)]
mod test_skip;
#[cfg(test)]
mod test_wait;
#[cfg(test)]
mod killed;
#[cfg(test)]
mod read_live;
#[cfg(all(test, unix))]
mod still_reads;
mod stick;
mod thumbcache;
mod ticked;
mod tiff_file;
mod tips;
mod toolbar;
mod toolbar_end;
mod transfer;
mod transfer_end;
mod transform;
mod trash;
mod tree;
mod tree_keys;
mod turn_look;
mod ultrahdr;
mod update;
mod vault_page;
mod video;
mod video_back;
mod video_bar;
mod video_engine;
mod video_click;
mod video_copy;
mod video_times;
mod video_turn;
mod video_full;
mod video_frame;
mod video_read;
mod video_subs;
mod video_tracks;
mod viewer;
mod viewer_input;
mod watch;
mod window_close;
mod window_options;
#[cfg(target_os = "linux")]
mod window_front;
mod window_parent;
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
mod installer_check;
#[cfg(test)]
mod audit_family_1;
#[cfg(test)]
mod audit_servers;
#[cfg(test)]
mod window_keys;
#[cfg(windows)]
mod win_job;
mod win_root;
#[cfg(test)]
mod viewer_keys_tests;
#[cfg(test)]
mod viewer_card_tests;
#[cfg(all(test, not(windows)))]
mod deletion_by_place;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use eframe::egui::{self, TextureHandle};
use actions::Act;
use address::AddressForm;
use fonts::BOLD;
use i18n::I18n;
use loader::{Loader, Msg};
use settings::Settings;
use source::Listing;
// Moved to their modules (R18), still reached as `crate::…`.
pub(crate) use app_start::version;
pub(crate) use file_dialogs::PasteAsk;
pub(crate) use grid_bar::BarDrag;
pub(crate) use options_tabs::OptTab;
pub(crate) use tree::Focus;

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
    /// The listing of the open folder an error took the place of (a phone locked, a server not
    /// answering): read fine again, selection, viewer, zoom and turns follow their files from it (R12N).
    before_error: Option<(String, Listing)>,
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
    /// The jump to a name typed in the grid and the filter of Ctrl+I (#350).
    names: name_find::Names,
    /// Rectangle being dragged on the grid: corner where it started (grid coordinates, so it
    /// follows scrolling) and the marks there were already (kept with Ctrl).
    band: Option<(egui::Pos2, HashSet<String>)>,
    /// Part receiving arrows and Tab: the last click decides, then Tab moves from one to the other.
    focus: Focus,
    /// Tree nodes in the order they appear (block, folder), for the arrows; from `tree_split`
    /// onwards those of "This computer", before them those of the devices.
    tree_rows: Vec<(egui::Id, String)>,
    tree_split: usize,
    /// The "This computer" tree scrolling by itself to the folder open, on whole rows.
    tree_scroll: tree::TreeScroll,
    /// Folder just opened: the grid starts again from the first preview (unless `remember_scroll`).
    scroll_top: bool,
    /// Metadata of the selected image (index among the images), last request made, and since
    /// when the panel waits for its answer.
    meta: Option<(usize, Result<Option<meta::Meta>, String>)>,
    meta_asked: Option<(u64, usize)>,
    meta_wait: meta_wait::Wait,
    /// Phone without storage in the open folder: when to read it again (egui time).
    retry_at: Option<f64>,
    /// The folder read again by itself with a new session of the phone (`phone_session`, #40).
    phone_reread: Option<String>,
    /// The framed device was changed from the keyboard: it must be scrolled into view.
    scroll_to_device: bool,
    /// Drag of the grid's scroll bar in progress.
    bar_drag: Option<BarDrag>,
    /// Files dragged onto a folder (#362).
    drag: drag::Drags,
    /// The items in sight, for the other view to open on them (`grid_list`).
    grid_shown: grid_list::Shown,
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
    /// The thumbnails kept, done, asked and queued, and their details (`thumb_queue`).
    thumb_state: thumb_queue::ThumbState,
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
    /// The file `turn` and the question about it are of: the last one the viewer showed
    /// (`App::turn_keeps_to_its_file`).
    turn_of: Option<String>,
    /// Save as… wrote the original in the viewer into a new file of its folder: the original
    /// still drawn turned, not a change, until the viewer shows the new file (`held`).
    turn_saved_as: Option<held::SavedAs>,
    /// Ctrl+Z and Ctrl+Y on `turn` (#157).
    turn_steps: turn_undo::Steps,
    /// Undo of the last move or copy of files (#377).
    files_undo: file_undo_app::Files,
    /// What EyeCanSee did with the copies left to a phone, in a box in the corner (C1V, B).
    phone_left_box: Option<phone_left::LeftBox>,
    /// "Save" asked and prepared: the image, its turn and the file to write, for the confirmation
    /// of the overwrite.
    save_ready: Option<(String, transform::Turn, loader::Made)>,
    /// "Save" asked on a picture too large for the memory once decoded: the image, its turn and
    /// the memory it needs, for the question (`view_memory::save_big_window`).
    save_big: Option<(String, transform::Turn, u64)>,
    /// FFmpeg offered to save a turned video (`ffmpeg_ask`).
    ffmpeg_ask: Option<ffmpeg_ask::Ask>,
    /// Images being prepared or saved after a turn: not saved again until done (status bar).
    saving: save_dialogs::saving::Saving,
    /// The image whose "Save" is being prepared, before the confirmation (status bar).
    preparing: Option<String>,
    /// What a "Save" on the grid left out or saved, shown once every save is done (`save_dialogs`).
    grid_save: save_dialogs::GridSave,
    /// A picture drawn for a file just saved, until it is read: what the viewer showed, never
    /// "Loading" in its place (`held`).
    held: Option<held::Held>,
    /// Leaving an image with changes not saved: what was asked, while the question is open.
    after_turn: Option<save_dialogs::After>,
    /// The Save under way, also of Ctrl+S; what was asked is done once the file is written.
    after_save: Option<save_dialogs::Leaving>,
    /// The saves whose picture was left while they were prepared (`save_dialogs::left`).
    left_saves: Vec<save_dialogs::left::Left>,
    /// A message in a window (a "Save" refused, how a grid save went), with its title.
    notice: Option<save_dialogs::Notice>,
    /// KDE holds the phone: asking whether to terminate kiod (`kiod_window`).
    kiod_ask: bool,
    /// An SFTP server never used from this computer, or an FTPS server whose certificate no
    /// authority vouches for: asking whether to trust it (`host_window`), about `host_question`.
    host_ask: bool,
    host_question: Option<host_question::Question>,
    /// The note of the status bar, when it goes, and the video that said it (`meta_panel`).
    status: meta_panel::Status,
    /// An address from outside that arrived while the editor was open: opened once it closes
    /// (`navigation::hold`).
    held_open: Option<String>,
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
    /// Their plain file there and unreadable (SVL): the panel says it (`servers::load_said`).
    servers_unreadable: bool,
    /// The folder last open in each source (by base; a phone or a server entered from its row in
    /// the left panel, by that row's address: `place_key`), to go back to it from the left panel.
    last_dirs: HashMap<String, String>,
    place_key: Option<String>,
    /// File > Open location: the window, with what is typed in it.
    open_address: Option<AddressForm>,
    /// A transform on images of the grid: the images and the operation, to confirm.
    batch_turn: Option<(Vec<String>, transform::Op)>,
    /// A turn of the grid whose files are being looked into before its question.
    turn_look: Option<turn_look::Look>,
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
    /// The ✕ closed what the bar said of the settings not read (`settings_unread`).
    settings_unread_closed: bool,
    /// Images changed on a phone or server whose saving failed, and those an earlier start left (`kept.rs`).
    kept: Vec<kept::Kept>,
    kept_start: kept::start::State,
    /// New version downloaded at startup, waiting for "Install and restart".
    update: Option<update::Ready>,
    /// Help > Check for updates: what to show (`None` = window closed).
    update_note: Option<app_dialogs::UpdateNote>,
    /// "Save in another format" window.
    convert: Option<convert::Window>,
    /// The format of the last Save as…, proposed by the next one while the program is open.
    save_as_format: Option<encode::Format>,
    /// Save frame without the subtitles shown, as chosen last (#193): until EyeCanSee closes.
    frame_without_subtitles: bool,
    /// Rotate and crop, a page of its own.
    editor: Option<edit_page::Window>,
    /// An object copied in the editor: Ctrl + V pastes it, also in another image (`edit::dup`).
    edit_held: Option<edit::dup::Held>,
    /// Images found animated or with several pages, by the viewer or from their start (`edit_page::Animated`): the editor is off for them.
    animated: crate::edit_page::Animated,
    /// By path, the right name of the images read since (`inside::real_name`, `App::real_name`).
    real_names: std::collections::HashMap<String, String>,
    /// Frames of animated images and pages of TIFFs, played and turned in the viewer.
    frames: frames_view::State,
    /// PDFs read for the viewer, with the page shown of each (#396).
    #[cfg(feature = "pdf")]
    pdf: pdf_view::State,
    /// File > Print… (#385): the question before many images, the print under way.
    #[cfg(feature = "print")]
    print: print::State,
    /// The viewer's image copied to the clipboard (#430): the copy under way, the last one put.
    copy_image: copy_image_app::State,
    /// Videos of Motion Photos, played in the viewer.
    motion: motion_view::State,
    /// 360° panoramas, shown as a sphere in the viewer (#188).
    pano: pano_view::State,
    /// Find duplicates: the search and its results page.
    duplicates: Option<dup_page::Window>,
    /// Convert and resize several images: the choices, then the work.
    batch: Option<batch_page::Window>,
    /// Encrypting and decrypting with a password: the windows and the job (#19).
    crypt: crypt_app::State,
    /// The text recognition: its window, the area being drawn and the job (#507).
    ocr: ocr_app::State,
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
    /// What waits: that window for the grid, the PDFs for their engine (`pdf_default.rs`).
    first_start_after: first_start::Waits,
    about: bool,
    /// App icon for the About window, made the first time it opens.
    about_icon: Option<TextureHandle>,
    settings: Settings,
    devices: Vec<devices::Device>,
    /// The Network block of the left panel: its shares, the row framed, the one chosen (`network_panel`).
    shares: network_panel::Shares,
    /// The tree must open down to the current folder (after every folder change).
    reveal: bool,
    /// Options window open, and its tab.
    options: bool,
    options_tab: OptTab,
    /// Options > Add-ons, while shown.
    addons_tab: addons_ui::Tab,
    /// Options > OCR, while shown.
    ocr_tab: ocr_options::Tab,
    /// The question of an Empty button of Options > Thumbnails.
    purge_confirm: Option<app_dialogs::Asked>,
    /// Sources already gone through cache maintenance in this session.
    maintained: HashSet<String>,
    /// The questions of a deletion and the items put back from the trash (`file_dialogs`).
    delete_restore: file_dialogs::DeleteRestore,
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
    /// Items whose deletion is under way, and the folders to read again after (`Deleting`).
    deleting: messages::Deleting,
    /// The ✕ and the closes held back by a copy, a phone, a conversion or the editor (`window_close`).
    ending: window_close::Ending,
    /// Rename in progress: name being written, path, first frame (focus and selection to set).
    rename: Option<(String, String, bool)>,
    /// New folder: name, the folder it goes in, first frame (the name gets selected).
    new_folder: Option<(String, String, bool)>,
    /// File > New image…: its window is open.
    new_image: Option<new_image::Form>,
    /// Export as a 3D model…: its window is open.
    model_export: Option<model_export_page::Form>,
    /// Extract pages… and Remove pages… of a TIFF (#439).
    page_choice: pages_page::State,
    /// Edit pages… of a PDF.
    #[cfg(feature = "pdf")]
    pdf_pages: pdf_pages::State,
    /// The format of the last export of a 3D model, proposed again.
    model_export_kind: model_export::Kind,
    /// A folder just made, or the editor's copy just saved: selected (and shown in the viewer)
    /// once its folder is read again.
    select_after: Option<String>,
    /// The `select_after` of a paste or a rename: the viewer does not go to it.
    grid_only: Option<String>,
    /// Enter (true) or Esc (false) pressed while a confirmation is open: taken by the window on top (`answer`).
    key_answer: Option<bool>,
    /// The open local folder, watched for changes made outside EyeCanSee.
    watcher: Option<notify::RecommendedWatcher>,
    watched: Option<watch::Watched>,
    gone_waiting: folder_gone::Waiting,
    /// The open folder of a share of the network, watched on a thread of its own (`watch::ShareWatch`).
    share_watch: watch::ShareWatch,
    /// An address of this computer still opening (`opening`): a share that does not answer.
    opening: Option<opening::Pending>,
    /// The network drive of the place open, followed: mapped to another share, its folder opens again there (C9-17).
    drive_moved: drive_moved::Follow,
    /// The open folder on a share of the network: read again in its time (`watch::reread_network`).
    network_reread: Option<watch::NetworkReread>,
    /// The readings of folders of a share of the network asked with F5 (`watch::NetworkFolders`).
    network_folders: watch::NetworkFolders,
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
    single: single::Listening,
    /// The window maximized at the start on X11 (#447).
    start_maximized: window_options::StartMaximized,
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.raw_input(ctx, raw_input);
        double_click::before_frame(ctx, raw_input, self.settings.double_click_ms);
        input_hook::note_press(ctx, &raw_input.events);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Also with the window hidden: a later start waits for its address to be taken; a close.
        self.also_not_shown(ctx, frame);
        drag_out::bind(ctx, frame);
        gpu_start::frame_drawn(ctx);
        self.save_when_moved(ctx);
    }

    fn on_exit(&mut self) {
        self.closed();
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
        // Before anything is drawn: the keyboard an arrow took under a window, back to it.
        app_dialogs::ring_back(&ctx);
        #[cfg(feature = "shots")]
        self.shots_tick(&ctx);
        self.before_frame(&ctx);
        #[cfg(any(target_os = "linux", windows))]
        system_theme::sync_window(&ctx);
        self.panels(ui, &ctx);
        self.windows(&ctx);
        self.start_as_it_closes(&ctx);
        self.tell_reader(&ctx);

        #[cfg(debug_assertions)]
        self.debug_screenshot(&ctx);
    }
}

fn main() -> eframe::Result {
    app_start::run()
}
