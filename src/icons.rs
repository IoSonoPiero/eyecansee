//! Coloured icons (style "B") for folders, devices and badges, and line icons for every button
//! (`Line`, from Lucide), the same on Windows and Linux. Drawn from SVG with resvg, like SVG
//! images, and kept as textures, one per icon, size in pixels (and colour): sharp at every size.
//! The font glyphs used before had one colour only.

use std::collections::HashMap;
use std::sync::Mutex;

use eframe::egui::{self, ColorImage, Rect, TextureHandle, TextureOptions, vec2};
use resvg::{tiny_skia, usvg};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Folder,
    /// The ".." cell of the grid.
    Up,
    Phone,
    /// External disk, USB stick, SD card.
    Disk,
    /// Disk inside the computer.
    InternalDisk,
    Trash,
    Home,
    /// Badge of the items copied with Ctrl+C.
    Copied,
    /// Badge of the items cut with Ctrl+X.
    Cut,
    /// Badge of the videos in the grid.
    Video,
    /// Audio files in the grid: badge on a cover, or the whole cell without one.
    Audio,
    /// A saved server in the left panel.
    Server,
    /// A STEP, IGES or BREP file whose thumbnail waits for the CAD engine.
    Model,
    /// Badge of a thumbnail that waits for an engine to download (video, CAD): not an error.
    Download,
    /// A picture whose thumbnail is not made: too large for the computer's memory (#177).
    Picture,
    /// The video engine's row in the add-ons (#212).
    EngineVideo,
    /// FFmpeg's row in the add-ons (#212).
    Convert,
    /// The PDF engine's row in the add-ons, and a PDF whose thumbnail waits for it (Piero, 12/12).
    Pdf,
    /// The OCR engine's row in the add-ons (#507).
    Ocr,
    /// A PDF whose thumbnail is not made: it asks a password to be opened (#425).
    #[cfg_attr(not(feature = "pdf"), allow(dead_code, reason = "the PDFs are behind the pdf feature"))]
    Lock,
}

const VIDEO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="11" fill="#000000" fill-opacity="0.6"/><path d="M9.5 7.2v9.6l7.6-4.8z" fill="#ffffff"/></svg>"##;
const MODEL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 2.5l8.5 4.8v9.4L12 21.5l-8.5-4.8V7.3z" fill="#3d8bd9"/><path d="M12 2.5l8.5 4.8L12 12 3.5 7.3z" fill="#8fc0ef"/><path d="M12 12v9.5l8.5-4.8V7.3z" fill="#2a6db3"/></svg>"##;
const DOWNLOAD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="11" fill="#6b7280"/><path d="M12 5.5v9.5M7.8 11l4.2 4.2 4.2-4.2M7 18.5h10" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const PICTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="4" width="20" height="16" rx="2" fill="#3d8bd9"/><rect x="3.6" y="5.6" width="16.8" height="12.8" rx="1" fill="#e3edfb"/><circle cx="16.5" cy="9" r="1.8" fill="#f4b63f"/><path d="M3.6 18.4 9 11.5l3.8 4.6 2.6-2.8 5 5.1z" fill="#2a6db3"/></svg>"##;
/// A padlock, the colours of the folder: the body gold, the shackle the grey of the disks.
const LOCK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M7.8 10.5V7.6a4.2 4.2 0 0 1 8.4 0v2.9" fill="none" stroke="#8a97ad" stroke-width="2.4"/><rect x="3.5" y="10" width="17" height="12" rx="2.5" fill="#d99a1e"/><rect x="3.5" y="10" width="17" height="9.5" rx="2.5" fill="#f4b63f"/><circle cx="12" cy="14.6" r="1.9" fill="#7a5209"/><path d="M11.1 15.5h1.8l.5 3.4h-2.8z" fill="#7a5209"/></svg>"##;
const AUDIO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="11" fill="#7b5cc4"/><path d="M10 16.5V7.5l7-1.5v8.5" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linejoin="round"/><circle cx="8.3" cy="16.5" r="2.1" fill="#ffffff"/><circle cx="15.3" cy="14.5" r="2.1" fill="#ffffff"/></svg>"##;
const FOLDER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2.5 6A1.5 1.5 0 0 1 4 4.5h5.2l2 2H20A1.5 1.5 0 0 1 21.5 8v10A1.5 1.5 0 0 1 20 19.5H4A1.5 1.5 0 0 1 2.5 18z" fill="#d99a1e"/><path d="M2.5 9A1.5 1.5 0 0 1 4 7.5h16A1.5 1.5 0 0 1 21.5 9v9a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 18z" fill="#f4b63f"/></svg>"##;
const UP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#e3edfb"/><path d="M12 17V7.5M7.5 11.5l4.5-4.5 4.5 4.5" fill="none" stroke="#1a62c9" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const PHONE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="6" y="1.5" width="12" height="21" rx="2.5" fill="#1f9d55"/><rect x="8" y="4" width="8" height="14" rx="1" fill="#d7f5e3"/></svg>"##;
const DISK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="6" width="20" height="12" rx="3" fill="#5b6b86"/><circle cx="6.5" cy="12" r="1.5" fill="#7ee2a8"/></svg>"##;
const INTERNAL_DISK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="6" width="20" height="12" rx="3" fill="#1a62c9"/><circle cx="6.5" cy="12" r="1.5" fill="#cfe0fa"/></svg>"##;
const TRASH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="4" y="5" width="16" height="3" rx="1" fill="#c0392b"/><path d="M9 5V3.5h6V5" fill="none" stroke="#c0392b" stroke-width="1.8"/><path d="M6 9h12l-1 12H7z" fill="#e05a4b"/><path d="M10 12v6M14 12v6" stroke="#ffffff" stroke-width="1.6" stroke-linecap="round"/></svg>"##;
const SERVER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="3" y="3.5" width="18" height="7.5" rx="2" fill="#7b5cc4"/><rect x="3" y="13" width="18" height="7.5" rx="2" fill="#7b5cc4"/><circle cx="7" cy="7.25" r="1.3" fill="#7ee2a8"/><circle cx="7" cy="16.75" r="1.3" fill="#7ee2a8"/><path d="M11 7.25h6M11 16.75h6" stroke="#e4dcf7" stroke-width="1.6" stroke-linecap="round"/></svg>"##;
const HOME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M3 11 12 3.5 21 11v9.5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" fill="#1a62c9"/><rect x="9.5" y="14" width="5" height="7.5" rx="1" fill="#f4b63f"/></svg>"##;

/// The video engine's row (#212): a film frame with the play sign.
const ENGINE_VIDEO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2.5" y="3.5" width="19" height="17" rx="3.5" fill="#d9541e"/><g fill="#f6c3ad"><circle cx="5.6" cy="7.8" r=".9"/><circle cx="5.6" cy="12" r=".9"/><circle cx="5.6" cy="16.2" r=".9"/><circle cx="18.4" cy="7.8" r=".9"/><circle cx="18.4" cy="12" r=".9"/><circle cx="18.4" cy="16.2" r=".9"/></g><path d="M10 8.3v7.4l6-3.7z" fill="#ffffff"/></svg>"##;
/// FFmpeg's row (#212): two arrows, one format into another. The same shape as the video
/// engine's, so that the rows of the add-ons start alike.
const CONVERT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2.5" y="3.5" width="19" height="17" rx="3.5" fill="#1f9d55"/><path d="M7 9.4h10M14.4 6.8 17 9.4 14.4 12M17 14.6H7M9.6 12 7 14.6l2.6 2.6" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// The PDF engine's row (Piero, 12/12): "PDF" on red. The letters are lines, not text: an SVG here
/// has no fonts, and the name is the same in every language.
const PDF: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="3.5" fill="#c62828"/><path d="M5.4 15.6V9.1h1.3a1.75 1.75 0 0 1 0 3.5H5.4M10.9 9.1v5.8h.7a2.4 2.9 0 0 0 0-5.8zM16.4 15.6V9.1h2.9M16.4 12.2h2.4" fill="none" stroke="#ffffff" stroke-width="1.4"/></svg>"##;
/// The OCR engine's row (#507): the lines of a text in the corners of a scan, as `Line::ScanText`.
const OCR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="3.5" fill="#0f7b83"/><path d="M5.5 8.5v-1.5a1.5 1.5 0 0 1 1.5-1.5h1.5M15.5 5.5h1.5a1.5 1.5 0 0 1 1.5 1.5v1.5M18.5 15.5v1.5a1.5 1.5 0 0 1-1.5 1.5h-1.5M8.5 18.5h-1.5a1.5 1.5 0 0 1-1.5-1.5v-1.5M8.5 9.5h7M8.5 12h7M8.5 14.5h4.5" fill="none" stroke="#ffffff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const COPIED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="11.5" fill="#1a62c9"/><rect x="6" y="5" width="8.5" height="10.5" rx="1.5" fill="none" stroke="#ffffff" stroke-width="1.8"/><rect x="9.5" y="8.5" width="8.5" height="10.5" rx="1.5" fill="#1a62c9" stroke="#ffffff" stroke-width="1.8"/></svg>"##;
const CUT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="11.5" fill="#d9541e"/><circle cx="8" cy="16.5" r="2.4" fill="none" stroke="#ffffff" stroke-width="1.8"/><circle cx="16" cy="16.5" r="2.4" fill="none" stroke="#ffffff" stroke-width="1.8"/><path d="M9.6 14.6 16.5 5M14.4 14.6 7.5 5" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round"/></svg>"##;


pub(crate) fn svg(icon: Icon) -> &'static str {
    match icon {
        Icon::Folder => FOLDER,
        Icon::Up => UP,
        Icon::Phone => PHONE,
        Icon::Disk => DISK,
        Icon::InternalDisk => INTERNAL_DISK,
        Icon::Trash => TRASH,
        Icon::Home => HOME,
        Icon::Copied => COPIED,
        Icon::Cut => CUT,
        Icon::Video => VIDEO,
        Icon::Audio => AUDIO,
        Icon::Server => SERVER,
        Icon::Model => MODEL,
        Icon::Download => DOWNLOAD,
        Icon::Picture => PICTURE,
        Icon::EngineVideo => ENGINE_VIDEO,
        Icon::Convert => CONVERT,
        Icon::Pdf => PDF,
        Icon::Ocr => OCR,
        Icon::Lock => LOCK,
    }
}

static TEXTURES: Mutex<Option<HashMap<(Icon, u32), TextureHandle>>> = Mutex::new(None);

/// The icon `side` points wide, drawn for the screen's pixel density. Sizes are rounded to 4
/// pixels: the thumbnail slider would otherwise make a texture for every step.
pub(crate) fn texture(ctx: &egui::Context, icon: Icon, side: f32) -> TextureHandle {
    let px = ((side * ctx.pixels_per_point() / 4.0).ceil() as u32 * 4).clamp(8, 1024);
    let mut cache = TEXTURES.lock().unwrap();
    let cache = cache.get_or_insert_with(HashMap::new);
    cache
        .entry((icon, px))
        .or_insert_with(|| ctx.load_texture(format!("icon-{icon:?}-{px}"), render(svg(icon), px), TextureOptions::LINEAR))
        .clone()
}

pub(crate) fn render(svg: &str, px: u32) -> ColorImage {
    // The SVGs are ours or Lucide's, and valid: a failure would be a bug, shown as an empty square.
    let Ok(tree) = usvg::Tree::from_str(svg, &crate::decode::usvg_plain()) else {
        return ColorImage::new([px as usize; 2], vec![egui::Color32::TRANSPARENT; (px * px) as usize]);
    };
    let scale = px as f32 / tree.size().width().max(tree.size().height());
    let mut pixmap = tiny_skia::Pixmap::new(px, px).expect("icon size is not zero");
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    ColorImage::from_rgba_unmultiplied([px as usize; 2], crate::decode::pixmap_rgba(&pixmap).as_raw())
}

/// The icon as an image for buttons, labels and tree rows, `side` points wide.
pub fn image(ctx: &egui::Context, icon: Icon, side: f32) -> egui::Image<'static> {
    let tex = texture(ctx, icon, side);
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), vec2(side, side)))
}

/// Draws the icon in `rect` (square), e.g. in the middle of a grid cell.
pub fn paint(painter: &egui::Painter, icon: Icon, rect: Rect) {
    let tex = texture(painter.ctx(), icon, rect.width());
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
}

/// The line icons of the buttons: Lucide's (ISC, some from Feather, MIT; the notices in
/// `assets/icons/lucide/LICENSE-lucide.txt` and in THIRD-PARTY-LICENSES.txt), only those used, as
/// Lucide gives them (commit ee8e10d of 2026-11-05); the three kinds of line are ours, same style.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Line {
    Up,
    Refresh,
    Info,
    Grid,
    /// The details view: a row for each item.
    List,
    RotateCcw,
    RotateCw,
    NewFolder,
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    Save,
    SaveAs,
    Batch,
    Duplicates,
    More,
    Edit,
    Select,
    Arrow,
    Stroke,
    Pen,
    Rect,
    Ellipse,
    Highlight,
    Spotlight,
    Text,
    Bubble,
    Step,
    Lens,
    Circle,
    Stamp,
    /// The icon of a stamp.
    Mark(crate::edit::doc::Stamp),
    /// The shape of a bubble.
    Balloon(crate::edit::bubble::Balloon),
    /// A filter of the editor.
    Filter(crate::edit::filter::Filter),
    Cover,
    Crop,
    Undo,
    Redo,
    /// All as it was at the start (Lucide's rotate-ccw-clock): the pages of a PDF.
    #[cfg_attr(not(feature = "pdf"), allow(dead_code, reason = "the PDFs are behind the pdf feature"))]
    Restore,
    Close,
    Down,
    ZoomIn,
    ZoomOut,
    Swap,
    ChevronUp,
    SortAsc,
    SortDesc,
    Image,
    Play,
    Pause,
    Volume,
    Mute,
    Settings,
    Manual,
    Quit,
    Server,
    Address,
    Slideshow,
    FlipH,
    FlipV,
    Updates,
    Pipette,
    Marquee,
    Filters,
    NewImage,
    HeadFilled,
    HeadOpen,
    HeadDouble,
    HeadDot,
    Solid,
    Dashed,
    Dotted,
    Star,
    /// The star lit: the place is a bookmark, a click takes it away.
    StarFilled,
    Bookmark,
    /// The tabs Appearance and Add-ons of the Options window.
    Palette,
    /// The text recognition (OCR).
    ScanText,
    Puzzle,
    /// Back and forward in the guide's history (Lucide's arrow-left and arrow-right).
    Back,
    Forward,
    /// A pasted piece over all the others, or under them (ours, as Lucide's arrows).
    ToFront,
    ToBack,
    /// The video's jumps (#374): a turning arrow back and forward (Lucide's rotate-ccw and
    /// rotate-cw); the bar writes the seconds inside (`video_bar::jump_button`), as Jellyfin.
    JumpBack,
    JumpOn,
    /// Previous and next chapter of a video (#374), Lucide's skip-back and skip-forward.
    ChapterBack,
    ChapterOn,
    /// Full screen in and out from the video's bar (#374), Lucide's maximize and minimize.
    FullScreen,
    LeaveFull,
    /// The subtitles of a video, on and off (#193), Lucide's captions and captions-off.
    Subtitles,
    SubtitlesOff,
    /// The audio tracks of a video (#193), Lucide's audio-lines.
    AudioTrack,
    /// The editor's tools attached to the left edge again, and detached from it (#423): ours, a
    /// frame with its left strip filled, a frame with a small window out of its corner.
    Attach,
    Detach,
    /// The strip of a PDF's page thumbnails shown and hidden (PDF36): ours, a frame with a strip
    /// at its left holding two small pages.
    #[cfg_attr(not(feature = "pdf"), allow(dead_code, reason = "the PDFs are behind the pdf feature"))]
    Pages,
    /// The password typed shown or hidden, in the windows that ask one (`password_form`).
    Eye,
    /// A file to download, and one that is here, in a cell of a table (`ocr_options`): Lucide's arrow-down
    /// and check.
    ArrowDown,
    Check,
}

macro_rules! lucide {
    ($name:literal) => {
        include_str!(concat!("../assets/icons/lucide/", $name, ".svg"))
    };
}

const LINE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">"#;

pub(crate) fn line_svg(icon: Line) -> std::borrow::Cow<'static, str> {
    let own = |path: &str| format!("{LINE}<path d=\"{path}\"/></svg>").into();
    match icon {
        Line::Up => lucide!("arrow-up").into(),
        Line::Refresh => lucide!("refresh-cw").into(),
        Line::Info => lucide!("info").into(),
        Line::Grid => lucide!("layout-grid").into(),
        // With a square: the image turns; the bare arrows looked like Undo and Redo.
        Line::RotateCcw => lucide!("rotate-ccw-square").into(),
        Line::RotateCw => lucide!("rotate-cw-square").into(),
        Line::NewFolder => lucide!("folder-plus").into(),
        Line::Copy => lucide!("copy").into(),
        Line::Cut => lucide!("scissors").into(),
        Line::Paste => lucide!("clipboard-paste").into(),
        Line::Rename => lucide!("text-cursor-input").into(),
        Line::Delete => lucide!("trash").into(),
        Line::Save => lucide!("save").into(),
        Line::SaveAs => lucide!("file-output").into(),
        Line::Batch => lucide!("scaling").into(),
        Line::Duplicates => lucide!("scan-search").into(),
        Line::More => lucide!("ellipsis").into(),
        Line::Edit => lucide!("square-pen").into(),
        Line::Select => lucide!("mouse-pointer-2").into(),
        Line::Arrow => lucide!("move-up-right").into(),
        Line::Stroke => lucide!("slash").into(),
        Line::Pen => lucide!("pencil").into(),
        Line::Rect => lucide!("square").into(),
        Line::Ellipse => lucide!("ellipse").into(),
        Line::Highlight => lucide!("highlighter").into(),
        Line::Spotlight => lucide!("spotlight").into(),
        Line::Text => lucide!("type").into(),
        Line::Bubble => lucide!("message-circle").into(),
        Line::Step => lucide!("list-ordered").into(),
        Line::Lens => lucide!("search").into(),
        Line::Circle => lucide!("circle").into(),
        Line::Stamp => lucide!("stamp").into(),
        Line::Mark(stamp) => stamp.svg().into(),
        Line::Balloon(b) => balloon_svg(b),
        Line::Filter(f) => filter_svg(f),
        Line::Cover => lucide!("eye-off").into(),
        Line::Crop => lucide!("crop").into(),
        Line::Undo => lucide!("undo-2").into(),
        Line::Redo => lucide!("redo-2").into(),
        Line::Close => lucide!("x").into(),
        Line::Down => lucide!("chevron-down").into(),
        Line::ZoomIn => lucide!("zoom-in").into(),
        Line::ZoomOut => lucide!("zoom-out").into(),
        Line::Swap => lucide!("arrow-left-right").into(),
        Line::ChevronUp => lucide!("chevron-up").into(),
        Line::SortAsc => lucide!("arrow-up-narrow-wide").into(),
        Line::SortDesc => lucide!("arrow-down-wide-narrow").into(),
        Line::Image => lucide!("image").into(),
        Line::Settings => lucide!("settings").into(),
        Line::Manual => lucide!("book-open").into(),
        Line::Quit => lucide!("log-out").into(),
        Line::Server => lucide!("server").into(),
        Line::Address => lucide!("link").into(),
        Line::Slideshow => lucide!("presentation").into(),
        Line::FlipH => lucide!("square-split-horizontal").into(),
        Line::FlipV => lucide!("square-split-vertical").into(),
        Line::Updates => lucide!("download").into(),
        Line::Pipette => lucide!("pipette").into(),
        Line::Marquee => lucide!("square-dashed").into(),
        Line::Filters => lucide!("wand-sparkles").into(),
        Line::NewImage => lucide!("image-plus").into(),
        Line::Star => lucide!("star").into(),
        Line::StarFilled => lucide!("star").replacen("fill=\"none\"", "fill=\"currentColor\"", 1).into(),
        Line::Bookmark => lucide!("bookmark").into(),
        Line::List | Line::Palette | Line::ScanText | Line::Puzzle | Line::Eye | Line::Restore | Line::Check => few_svg(icon).into(),
        Line::Back | Line::Forward | Line::ArrowDown | Line::ToFront | Line::ToBack => own(arrow(icon)),
        Line::Play | Line::Pause | Line::Volume | Line::Mute | Line::JumpBack | Line::JumpOn | Line::ChapterBack | Line::ChapterOn | Line::FullScreen | Line::LeaveFull | Line::Subtitles | Line::SubtitlesOff | Line::AudioTrack => video_svg(icon),
        Line::HeadFilled => format!(r#"{LINE}<path d="M3 12h11"/><path d="M13 7l8 5-8 5z" fill="currentColor"/></svg>"#).into(),
        Line::HeadOpen => own("M3 12h17M15 7l5 5-5 5"),
        Line::HeadDouble => format!(r#"{LINE}<path d="M9 12h6"/><path d="M10 7l-7 5 7 5zM14 7l7 5-7 5z" fill="currentColor"/></svg>"#).into(),
        Line::HeadDot => format!(r#"{LINE}<path d="M3 12h13"/><circle cx="18" cy="12" r="3.5" fill="currentColor"/></svg>"#).into(),
        Line::Attach => format!(r#"{LINE}<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 5a2 2 0 0 1 2-2h4v18H5a2 2 0 0 1-2-2z" fill="currentColor"/></svg>"#).into(),
        Line::Detach => format!(r#"{LINE}<path d="M21 10V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h5"/><rect x="13" y="13" width="9" height="8" rx="1.5" fill="currentColor"/></svg>"#).into(),
        Line::Pages => format!(r#"{LINE}<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M10 3v18"/><rect x="5.5" y="6" width="2" height="4" rx="0.5" fill="currentColor" stroke-width="1"/><rect x="5.5" y="13" width="2" height="4" rx="0.5" fill="currentColor" stroke-width="1"/></svg>"#).into(),
        Line::Solid => own("M3 12h18"),
        Line::Dashed => own("M3 12h4M10 12h4M17 12h4"),
        // Dots wider than the line, or they look like specks.
        Line::Dotted => format!("{}<path d=\"M4.5 12h.01M9.5 12h.01M14.5 12h.01M19.5 12h.01\"/></svg>", LINE.replace("stroke-width=\"2\"", "stroke-width=\"3.5\"")).into(),
    }
}

/// Lucide's icons of one window each: the tabs of the Options window (Appearance, Add-ons), the
/// windows that ask a password (`password_form`), the pages of a PDF (`pdf_pages`), the languages of the
/// OCR (`ocr_options`).
fn few_svg(icon: Line) -> &'static str {
    match icon {
        Line::List => lucide!("list"),
        Line::Palette => lucide!("palette"),
        Line::ScanText => lucide!("scan-text"),
        Line::Puzzle => lucide!("puzzle"),
        Line::Restore => lucide!("rotate-ccw-clock"),
        Line::Check => lucide!("check"),
        _ => lucide!("eye"),
    }
}

/// The path of an arrow: back, forward and down (Lucide's arrow-left, arrow-right and arrow-down), to the
/// front and to the back (ours, an arrow to a line).
fn arrow(icon: Line) -> &'static str {
    match icon {
        Line::ArrowDown => "M12 5v14M19 12l-7 7-7-7",
        Line::Back => "m12 19-7-7 7-7M19 12H5",
        Line::Forward => "M5 12h14M12 5l7 7-7 7",
        Line::ToFront => "M5 3h14M12 21V8M7 13l5-5 5 5",
        _ => "M5 21h14M12 3v13M7 11l5 5 5-5",
    }
}

/// The icons of the bar under a video (#374).
fn video_svg(icon: Line) -> std::borrow::Cow<'static, str> {
    match icon {
        Line::JumpBack | Line::JumpOn => jump_svg(icon == Line::JumpOn).into(),
        Line::Pause => lucide!("pause").into(),
        Line::Volume => lucide!("volume-2").into(),
        Line::Mute => lucide!("volume-x").into(),
        Line::ChapterBack => lucide!("skip-back").into(),
        Line::ChapterOn => lucide!("skip-forward").into(),
        Line::FullScreen => lucide!("maximize").into(),
        Line::LeaveFull => lucide!("minimize").into(),
        Line::Subtitles => lucide!("captions").into(),
        Line::SubtitlesOff => lucide!("captions-off").into(),
        Line::AudioTrack => lucide!("audio-lines").into(),
        _ => lucide!("play").into(),
    }
}

/// The jumps of a video (#374): Lucide's rotate-ccw and rotate-cw, as paths.
fn jump_svg(on: bool) -> String {
    let arrow = if on { "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8M21 3v5h-5" } else { "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5" };
    format!(r#"{LINE}<path d="{arrow}" stroke-linejoin="round"/></svg>"#)
}

/// The filters of the editor, Lucide's icons.
fn filter_svg(f: crate::edit::filter::Filter) -> std::borrow::Cow<'static, str> {
    use crate::edit::filter::Filter;
    match f {
        Filter::Blur => lucide!("droplets"),
        Filter::Pixelate => lucide!("grid-3x3"),
        Filter::Sharpen => lucide!("focus"),
        Filter::Gray => lucide!("eclipse"),
        Filter::Sepia => lucide!("coffee"),
        Filter::Brightness => lucide!("sun"),
        Filter::Contrast => lucide!("contrast"),
    }
    .into()
}

/// The shapes of a bubble: Lucide's rounded and round ones, ours for the others, same style.
fn balloon_svg(b: crate::edit::bubble::Balloon) -> std::borrow::Cow<'static, str> {
    use crate::edit::bubble::Balloon;
    let own = |path: &str| format!("{LINE}<path d=\"{path}\"/></svg>").into();
    match b {
        Balloon::Rounded => lucide!("message-square").into(),
        Balloon::Oval => lucide!("message-circle").into(),
        Balloon::Square => own("M3 3h18v14H8l-5 4z"),
        Balloon::Cloud => format!(r#"{LINE}<path d="M7 17a4 4 0 0 1-1-7.9A5 5 0 0 1 15 6a4 4 0 0 1 4 7 3 3 0 0 1-3 4z"/><circle cx="6" cy="20.5" r="1.2"/><circle cx="3" cy="22" r=".6"/></svg>"#).into(),
        Balloon::Shout => own("M12 2l1.8 4.6 4.7-1.9-1.4 4.8 4.9 1.5-4.4 2.5 2.6 4.3-5-.6-.5 5-3.7-3.4-3.7 3.4-.5-5-5 .6 2.6-4.3L2.4 11l4.9-1.5-1.4-4.8 4.7 1.9z"),
    }
}

type LineKey = (Line, u32, [u8; 4]);
static LINES: Mutex<Option<HashMap<LineKey, TextureHandle>>> = Mutex::new(None);

/// A line icon `side` points wide in `color` (Lucide's `currentColor`).
pub fn line_in(ctx: &egui::Context, icon: Line, side: f32, color: egui::Color32) -> egui::Image<'static> {
    let px = ((side * ctx.pixels_per_point() / 4.0).ceil() as u32 * 4).clamp(8, 256);
    let key = (icon, px, color.to_array());
    let tex = LINES.lock().unwrap().get_or_insert_with(HashMap::new).entry(key).or_insert_with(|| {
        let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
        ctx.load_texture(format!("line-{icon:?}-{px}-{hex}"), render(&line_svg(icon).replace("currentColor", &hex), px), TextureOptions::LINEAR)
    }).clone();
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), vec2(side, side)))
}

/// A line icon in the colour of the text.
pub fn line(ui: &egui::Ui, icon: Line, side: f32) -> egui::Image<'static> {
    line_in(ui.ctx(), icon, side, ui.visuals().text_color())
}

/// Size of the square icon buttons of the bars.
pub const BUTTON: egui::Vec2 = vec2(32.0, 28.0);

/// Side of the icon in those buttons.
pub const ICON: f32 = 18.0;

/// A square button of a bar with a line icon.
pub fn button(ui: &egui::Ui, icon: Line) -> egui::Button<'static> {
    egui::Button::image(line(ui, icon, ICON)).min_size(BUTTON)
}

/// The same, shown on or off (the tool chosen, a box shown); framed also when off, as the others.
pub fn toggle(ui: &egui::Ui, on: bool, icon: Line) -> egui::Button<'static> {
    egui::Button::image(line(ui, icon, ICON)).selected(on).min_size(BUTTON)
}

/// The icon of a menu item, or room as wide as one (the labels stay in line).
pub fn menu_icon(ui: &egui::Ui, icon: Option<Line>) -> egui::Image<'static> {
    match icon {
        Some(icon) => line(ui, icon, 16.0),
        // ponytail: an icon tinted fully transparent as the blank, one texture. Drawn in
        // TRANSPARENT it was a dark ✕: the SVG's colour has no alpha.
        None => line_in(ui.ctx(), Line::Close, 16.0, egui::Color32::WHITE).tint(egui::Color32::TRANSPARENT),
    }
}

/// A menu item: icon, name, shortcut on the right.
/// In the menus of the bar, with its letter (#322: `menu::keys_ui`).
pub fn menu_item(ui: &egui::Ui, icon: Option<Line>, label: String, keys: String) -> impl egui::Widget + 'static {
    let (text, letter) = crate::menu::keys_ui::text(ui, label);
    let button = egui::Button::image_and_text(menu_icon(ui, icon), text).shortcut_text(keys);
    move |ui: &mut egui::Ui| {
        let r = ui.add(button);
        crate::menu::keys_ui::note(ui, &r, letter, false);
        r
    }
}

/// Side of the icon in a small button.
pub const SMALL_ICON: f32 = 13.0;

/// A button of a status bar, on its accent colour with the texts in white: the line icon in white
/// without a frame, as the zoom's − and +. `small` there drew it in the bar's white on the
/// button's white frame: an empty white box (the ✕ of the copy, XB of 5/12).
pub fn on_bar(ctx: &egui::Context, icon: Line, side: f32) -> egui::Button<'static> {
    egui::Button::image(line_in(ctx, icon, side, egui::Color32::WHITE)).frame(false)
}

/// A light button of a status bar (Keys, Layers, Copy): white, with `text` in the bar's blue. The
/// bar makes every text white, and the button was white on white.
pub fn bar_text(ui: &egui::Ui, text: String) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(crate::theme::solid(ui.visuals()))).fill(egui::Color32::WHITE)
}

/// A light button of a status bar with a line icon, as `bar_text`: white, the icon in the bar's
/// blue. The ✕ of the copy (XB2 of 5/12: white without a frame, nobody saw it).
pub fn bar_icon(ui: &egui::Ui, icon: Line, side: f32) -> egui::Button<'static> {
    egui::Button::image(line_in(ui.ctx(), icon, side, crate::theme::solid(ui.visuals()))).fill(egui::Color32::WHITE)
}

/// A small button with a line icon, inside a row of text (close a box, fold a panel).
pub fn small(ui: &egui::Ui, icon: Line) -> egui::Button<'static> {
    egui::Button::image(line(ui, icon, SMALL_ICON)).small()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line icon is a valid SVG with something drawn, in the colour asked.
    #[test]
    fn line_icons_draw() {
        use Line::*;
        for icon in [Up, Refresh, Info, Grid, List, RotateCcw, RotateCw, NewFolder, Copy, Cut, Paste, Rename, Delete, Save, SaveAs, Batch, Duplicates, More, Edit, Select, Arrow, Stroke, Pen, Rect, Ellipse, Highlight, Spotlight, Text, Bubble, Step, Lens, Circle, Stamp, Cover, Crop, Undo, Redo, Restore, Close, Down, ZoomIn, ZoomOut, Swap, ChevronUp, SortAsc, SortDesc, Image, Play, Pause, Volume, Mute, Settings, Manual, Quit, Server, Address, Slideshow, FlipH, FlipV, Updates, Pipette, Marquee, Filters, NewImage, HeadFilled, HeadOpen, HeadDouble, HeadDot, Solid, Dashed, Dotted, Star, StarFilled, Bookmark, ToFront, ToBack, Attach, Detach, Pages, Palette, ScanText, Puzzle, Back, Forward, JumpBack, JumpOn, ChapterBack, ChapterOn, FullScreen, LeaveFull, Subtitles, SubtitlesOff, AudioTrack, Eye, ArrowDown, Check] {
            let img = render(&line_svg(icon).replace("currentColor", "#ff0000"), 24);
            let red = img.pixels().iter().filter(|p| p.a() > 128 && p.r() > 200 && p.g() < 60).count();
            assert!(red > 10, "{icon:?}: {red} pixels");
        }
        for f in crate::edit::filter::Filter::ALL {
            let img = render(&line_svg(Filter(f)).replace("currentColor", "#ff0000"), 24);
            assert!(img.pixels().iter().filter(|p| p.a() > 128 && p.r() > 200).count() > 10, "{f:?}");
        }
        for b in crate::edit::bubble::Balloon::ALL {
            let img = render(&line_svg(Balloon(b)).replace("currentColor", "#ff0000"), 24);
            assert!(img.pixels().iter().filter(|p| p.a() > 128 && p.r() > 200).count() > 10, "{b:?}");
        }
        for &stamp in crate::edit::doc::Stamp::ALL {
            let img = render(&line_svg(Mark(stamp)).replace("currentColor", "#ff0000"), 24);
            assert!(img.pixels().iter().filter(|p| p.a() > 128 && p.r() > 200).count() > 10, "{stamp:?}");
        }
    }

    /// The padlock of a PDF that asks a password (#425) is drawn: gold body, grey shackle.
    #[test]
    fn lock_draws() {
        let img = render(svg(Icon::Lock), 48);
        let gold = img.pixels().iter().filter(|p| p.a() > 200 && p.r() > 200 && p.g() > 130 && p.b() < 100).count();
        let shackle = img.pixels().iter().filter(|p| p.a() > 200 && p.r() < 160 && p.b() > p.r()).count();
        assert!(gold > 500 && shackle > 50, "gold {gold}, shackle {shackle}");
    }

    /// The PDF engine's icon (Piero, 12/12): white letters on red, the three of them drawn.
    #[test]
    fn pdf_draws() {
        let img = render(svg(Icon::Pdf), 48);
        let white = |x: std::ops::Range<usize>| (0..48 * 48).filter(|i| x.contains(&(i % 48))).filter(|&i| img.pixels()[i].g() > 200).count();
        let red = img.pixels().iter().filter(|p| p.a() > 200 && p.r() > 180 && p.g() < 60).count();
        assert!(red > 1000, "red {red}");
        for letter in [9..19, 20..30, 31..41] {
            assert!(white(letter.clone()) > 20, "{letter:?}: {} pixels", white(letter.clone()));
        }
    }

    /// The lit star of a bookmark is the empty one filled: the same outline, far more ink.
    #[test]
    fn star_filled_is_filled() {
        let ink = |icon| render(&line_svg(icon).replace("currentColor", "#ff0000"), 24).pixels().iter().filter(|p| p.a() > 128).count();
        let (empty, filled) = (ink(Line::Star), ink(Line::StarFilled));
        assert!(filled > empty * 3 / 2, "empty {empty}, filled {filled}");
    }
}
