//! Interface colours, light and dark (chosen in the Options). egui's defaults on Windows were
//! flat: buttons, background and bars almost the same grey, light blue selection, pure red
//! errors. Contrasts checked with the WCAG formula (2026-10-21): text at least 4.5:1 on the
//! background, borders and frames at least 3:1 (tile border against the tile).

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme, ThemePreference, Visuals};

use crate::settings::ThemeChoice;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// EyeCanSee's own colours, in addition to egui's. Style "B" (2026-10-22): white grid, blue
/// accent also as a solid fill (tree selection, status bar), ochre trash strip.
struct Palette {
    /// Borders of the active part and of the selected tile in the grid.
    accent: Color32,
    /// Solid fill with white text on it: selected folder in the tree, status bar.
    solid: Color32,
    /// Grid background, slightly different from the surrounding panels.
    canvas: Color32,
    /// Tile of each image in the grid, and its fill when selected.
    tile: Color32,
    tile_stroke: Color32,
    tile_selected: Color32,
    /// Trash strip: fill, border, text, border of its buttons.
    strip: [Color32; 4],
    /// Text that marks the better choice: encoders on the graphics card.
    good: Color32,
}

const LIGHT: Palette = Palette {
    accent: rgb(26, 98, 201),
    solid: rgb(26, 98, 201),
    canvas: rgb(255, 255, 255),
    tile: rgb(244, 246, 250),
    tile_stroke: rgb(128, 135, 145),
    tile_selected: rgb(227, 237, 251),
    strip: [rgb(255, 246, 223), rgb(232, 194, 106), rgb(92, 65, 0), rgb(184, 134, 11)],
    good: rgb(22, 120, 52),
};
const DARK: Palette = Palette {
    accent: rgb(91, 155, 255),
    solid: rgb(31, 90, 184),
    canvas: rgb(24, 25, 27),
    tile: rgb(42, 44, 48),
    tile_stroke: rgb(118, 124, 133),
    tile_selected: rgb(35, 55, 90),
    strip: [rgb(56, 45, 18), rgb(150, 115, 40), rgb(240, 214, 150), rgb(190, 150, 60)],
    good: rgb(96, 200, 120),
};

fn palette(v: &Visuals) -> &'static Palette {
    if v.dark_mode { &DARK } else { &LIGHT }
}

pub fn accent(v: &Visuals) -> Color32 {
    palette(v).accent
}

/// Green of the better choice (an encoder on the graphics card).
pub fn good(v: &Visuals) -> Color32 {
    palette(v).good
}

/// Solid accent fill; the text on it is white.
pub fn solid(v: &Visuals) -> Color32 {
    palette(v).solid
}

/// The title of a window drawn in its content, centered (every window's title
/// in the middle, as egui's title bars have it).
pub fn title(ui: &mut egui::Ui, text: impl Into<egui::RichText>) {
    ui.vertical_centered(|ui| ui.heading(text));
}

/// The title of a page covering the window, centered, cut with "…" when too long. `true` when
/// the window's ✕ is clicked: it closes the page, not the app. The page had a ✕ of its own,
/// unseen and then a double ✕ under the window's. Not when EyeCanSee closes itself (CQ2): the
/// window closes with the page.
pub fn page_title(ui: &mut egui::Ui, text: &str) -> bool {
    let close = !quitting(ui.ctx()) && close_asked(ui);
    ui.vertical_centered(|ui| ui.add(egui::Label::new(egui::RichText::new(text).heading()).truncate()));
    close
}

/// Where `set_quitting` keeps it for the frame.
const QUITTING: &str = "eyecansee-quitting";

/// EyeCanSee closes itself in this frame (`App::quit`), for the pages that take the ✕.
pub fn set_quitting(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(QUITTING), on));
}

fn quitting(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::unique(QUITTING))).unwrap_or(false)
}

/// The window's ✕ was clicked while a page covers it: `true`, and the window stays open (the page
/// closes instead).
pub fn close_asked(ui: &egui::Ui) -> bool {
    let close = ui.input(|i| i.viewport().close_requested());
    if close {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }
    close
}

/// Around the image in the editor: neutral, so as not to change how its colours look.
pub fn stage(v: &Visuals) -> Color32 {
    if v.dark_mode { rgb(24, 25, 27) } else { rgb(222, 225, 230) }
}

/// The main button of a window: solid accent with white bold text (the default dark text was
/// hard to read on it in the light theme).
pub fn main_button(ui: &egui::Ui, text: String) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(solid(ui.visuals()))
}

/// A card inside a window (a group of choices on the first-start window, the row of an add-on):
/// the panels' fill on the window's white, a thin edge, rounded as the windows.
pub fn card(v: &Visuals) -> egui::Frame {
    egui::Frame::new().fill(v.panel_fill).stroke(v.widgets.noninteractive.bg_stroke).corner_radius(v.window_corner_radius).inner_margin(12)
}

/// A `card` as wide as `width`, edges included, with what `body` shows in it.
pub fn plain_card<R>(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let frame = card(ui.visuals());
    let shown = frame.show(ui, |ui| {
        ui.set_width(width - frame.total_margin().sum().x);
        ui.vertical(body).inner
    });
    shown.inner
}

/// A `plain_card` with its name in bold over what `body` shows.
pub fn titled_card<R>(ui: &mut egui::Ui, width: f32, name: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    plain_card(ui, width, |ui| {
        ui.label(egui::RichText::new(name).family(egui::FontFamily::Name(crate::BOLD.into())));
        ui.add_space(8.0 - ui.spacing().item_spacing.y);
        body(ui)
    })
}

/// The space between two cards, one under the other.
pub fn card_gap(ui: &mut egui::Ui) {
    ui.add_space(8.0 - ui.spacing().item_spacing.y);
}

/// A `titled_card` of choices seldom made: closed (`open`) it is its title alone, with what is
/// chosen in it beside (`said`, faint when that is nothing: `false`); a click on the row, Space or
/// Enter opens and closes it.
pub fn fold_card(ui: &mut egui::Ui, width: f32, name: &str, said: (&str, bool), open: &mut bool, body: impl FnOnce(&mut egui::Ui)) {
    plain_card(ui, width, |ui| {
        fold_row(ui, name, said, open);
        if *open {
            body(ui);
        }
    });
}

/// The row of a `fold_card`, all of it to click, with the triangle of egui's `CollapsingHeader`.
fn fold_row(ui: &mut egui::Ui, name: &str, (said, chosen): (&str, bool), open: &mut bool) {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ui.spacing().interact_size.y), egui::Sense::click());
    if r.clicked() {
        *open = !*open;
    }
    let told = if *open { name.to_string() } else { format!("{name}: {said}") };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, ui.is_enabled(), &told));
    ui.ctx().accesskit_node_builder(r.id, |node| node.set_expanded(*open));
    let look = *ui.style().interact(&r);
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand2(egui::vec2(4.0, 2.0)), look.corner_radius, look.bg_stroke, egui::StrokeKind::Inside);
    }
    let indent = ui.spacing().indent;
    let (mut icon, _) = ui.spacing().icon_rectangles(rect);
    icon.set_center(egui::pos2(rect.left() + indent / 2.0, rect.center().y));
    egui::collapsing_header::paint_default_icon(ui, if *open { 1.0 } else { 0.0 }, &r.clone().with_new_rect(icon));
    let mut left = rect.left() + indent;
    let mut write = |text: egui::RichText, colour: Color32| {
        let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.right() - left, egui::TextStyle::Body);
        let (at, wide) = (egui::pos2(left, rect.center().y - galley.size().y / 2.0), galley.size().x);
        ui.painter().galley(at, galley, colour);
        left += wide + 14.0;
    };
    write(egui::RichText::new(name).family(egui::FontFamily::Name(crate::BOLD.into())), look.text_color());
    if !*open {
        let v = ui.visuals();
        write(egui::RichText::new(said), if chosen { v.strong_text_color() } else { v.weak_text_color() });
    }
}

/// A card that is chosen (an add-on ticked): the fill of the selected tile, the accent at its edge.
pub fn card_chosen(v: &Visuals) -> egui::Frame {
    card(v).fill(tile_selected(v)).stroke(Stroke::new(1.0, accent(v)))
}

/// A theme's colours for its small picture (the first-start window): the grid, the panels, the
/// status bar, the edge.
pub fn sample(dark: bool) -> [Color32; 4] {
    let (p, v) = if dark { (&DARK, self::dark()) } else { (&LIGHT, light()) };
    [p.canvas, v.panel_fill, p.solid, p.tile_stroke]
}

/// Dark red behind `alert_button`'s white text: 7.5:1. The red before (#C62828) was 5.6:1 on
/// paper, but its thin letters, blended into the red at their edges, read pink.
const ALERT_RED: Color32 = Color32::from_rgb(0xA5, 0x1C, 0x1C);

/// Something to do now, in the menu bar (an update, the video engine): white bold on dark red.
pub fn alert_button(text: String) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(ALERT_RED)
}

/// Something under way or not saved, in the status bars: a yellow label with dark bold text
/// (contrast about 13:1). White on the blue bar went unnoticed.
pub fn alert(text: String) -> egui::RichText {
    egui::RichText::new(format!(" {text} ")).strong().color(ALERT_TEXT).background_color(ALERT_YELLOW)
}

/// `alert` in pieces (#383): those marked in the bold font (`strong` only changes the colour), the
/// others in the regular one, all on the same yellow. `style` and `valign` as the label's.
pub fn alert_parts(parts: &[(String, bool)], style: &egui::Style, valign: egui::Align) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let last = parts.len().saturating_sub(1);
    for (i, (text, bold)) in parts.iter().enumerate() {
        // The room before and after, as `alert` has it.
        let text = format!("{}{text}{}", if i == 0 { " " } else { "" }, if i == last { " " } else { "" });
        let rich = egui::RichText::new(text).color(ALERT_TEXT).background_color(ALERT_YELLOW);
        let rich = if *bold { rich.family(egui::FontFamily::Name(crate::BOLD.into())) } else { rich };
        rich.append_to(&mut job, style, egui::FontSelection::Default, valign);
    }
    job
}

/// The text of `alert`, dark on its yellow.
const ALERT_TEXT: Color32 = Color32::from_gray(26);

const ALERT_YELLOW: Color32 = Color32::from_rgb(0xFF, 0xD5, 0x4F);
/// The edge and the "!" of the warning triangle: dark on its yellow in both themes.
const ALERT_INK: Color32 = Color32::from_rgb(0x4A, 0x32, 0x00);

/// A warning boxed inside a page: the one about servers saved in plain text (`vault_page`). Dark
/// theme: dark amber with pale text (12:1) and an amber edge. Light theme: white with black text
/// (18:1) and a dark amber edge (4.5:1). The error bar at the bottom of the window has its own
/// colours (`error_bar`).
pub fn warning_frame(v: &Visuals) -> egui::Frame {
    let (fill, edge, width) =
        if v.dark_mode { (rgb(60, 44, 8), rgb(230, 170, 40), 1.5) } else { (rgb(255, 255, 255), rgb(176, 112, 0), 2.0) };
    egui::Frame::new().fill(fill).stroke(Stroke::new(width, edge)).corner_radius(4).inner_margin(egui::Margin::symmetric(10, 8))
}

/// The text in `warning_frame`.
pub fn warning_text(v: &Visuals) -> Color32 {
    if v.dark_mode { rgb(255, 232, 170) } else { rgb(17, 17, 17) }
}

/// The colours of the error bar at the bottom of the window (`error_bar.rs`).
pub struct BarColours {
    /// The bar's background: that of the windows, as the message windows.
    pub fill: Color32,
    /// The start of the first sentence, in bold.
    pub lead: Color32,
    /// The rest of the text: the theme's text colour.
    pub text: Color32,
    /// The technical detail in brackets, fainter.
    pub detail: Color32,
    /// The amber band at the left edge, that says it is a warning with the triangle.
    pub band: Color32,
    /// The line along the top edge, between the bar and what is above it.
    pub line: Color32,
}

/// The error bar speaks as the message windows: neutral background, the theme's text, the start in
/// bold, the detail fainter; the triangle and an amber band at the left say it is a warning. A
/// coloured fill with a border around was hard to read (Piero, 20/11: "brutto da leggere").
/// Not `weak_text_color` for the detail: 4.65:1 in the dark theme.
pub fn error_bar(v: &Visuals) -> BarColours {
    let (lead, band) = if v.dark_mode { (rgb(255, 255, 255), rgb(245, 180, 50)) } else { (rgb(17, 20, 24), rgb(204, 122, 0)) };
    BarColours { fill: v.window_fill, lead, text: v.text_color(), detail: faint(v), band, line: tile(v).1 }
}

/// Text that comes second on a window's background: the detail of an error, an explanation under
/// what matters. Fainter than the text and still easy to read (well above 4.5:1 in both themes);
/// `weak_text_color` is 4.65:1 in the dark theme.
pub fn faint(v: &Visuals) -> Color32 {
    if v.dark_mode { rgb(170, 176, 184) } else { rgb(75, 83, 93) }
}

/// The button that deletes for good, in a window that asks (FD): its text and its edge, on the
/// window's background (about 6:1 in both themes).
pub fn danger(v: &Visuals) -> Color32 {
    if v.dark_mode { rgb(255, 107, 107) } else { rgb(198, 40, 40) }
}

/// The warning triangle: yellow with a dark edge and "!", the same in both themes, as road signs.
pub fn warning_icon(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_warning(ui.painter(), rect);
    response
}

/// The warning triangle in `rect` (square), with a painter: over the slideshow's pictures.
pub fn paint_warning(p: &egui::Painter, rect: egui::Rect) {
    let s = rect.width();
    let at = |x: f32, y: f32| rect.min + egui::vec2(x * s, y * s);
    let edge = Stroke::new((s * 0.06).max(1.0), ALERT_INK);
    p.add(egui::Shape::convex_polygon(vec![at(0.5, 0.06), at(0.97, 0.9), at(0.03, 0.9)], ALERT_YELLOW, edge));
    p.line_segment([at(0.5, 0.35), at(0.5, 0.62)], Stroke::new(s * 0.1, ALERT_INK));
    p.circle_filled(at(0.5, 0.75), s * 0.055, ALERT_INK);
}

pub fn canvas(v: &Visuals) -> Color32 {
    palette(v).canvas
}

/// Background and border of an image tile.
pub fn tile(v: &Visuals) -> (Color32, Color32) {
    let p = palette(v);
    (p.tile, p.tile_stroke)
}

pub fn tile_selected(v: &Visuals) -> Color32 {
    palette(v).tile_selected
}

/// Trash strip: fill, border, text, border of its buttons.
pub fn strip(v: &Visuals) -> [Color32; 4] {
    palette(v).strip
}

pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_visuals_of(Theme::Light, light());
    ctx.set_visuals_of(Theme::Dark, dark());
    // Rows 3 points apart, as up to egui 0.37 (0.38 made it 4: every list and window grew).
    ctx.all_styles_mut(|s| s.spacing.item_spacing.y = 3.0);
    choose(ctx, choice);
}

/// Theme chosen in the Options; with `System` egui follows system changes while the app is open
/// (read by `system_theme`: on Linux from the desktop portal, on Windows from the registry).
pub fn choose(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_theme(match choice {
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    });
}

/// The controls over the viewer, which is dark in both themes: drawn with the dark theme's colours.
/// With the light theme's, the play and mute buttons under a video were white boxes with a light
/// grey icon, and the transparent buttons of animations turned almost white on hover (#166).
pub fn on_dark(ui: &mut egui::Ui) {
    *ui.visuals_mut() = dark();
}

/// The scroll bars over the viewer, which is dark in both themes (a PDF's pages): the track, its
/// edge, the thumb, the thumb under the pointer and while dragged. Track and edge as the dark
/// theme's buttons, the thumb as its weak text, lighter as its text and white: the grey thumb of a
/// few pixels on an almost black track was not seen (Piero, 7/12).
#[cfg(feature = "pdf")]
pub fn viewer_bar() -> [Color32; 5] {
    let v = dark();
    let w = &v.widgets;
    [w.inactive.bg_fill, w.inactive.bg_stroke.color, v.weak_text_color(), v.text_color(), w.hovered.fg_stroke.color]
}

/// Inline code (`code` in the guide) as egui 0.37 drew it: square corners, no room beside the
/// letters, the background one pixel above and below them; egui 0.38 rounds it and pads it.
fn code(bg_color: Color32) -> egui::style::CodeVisuals {
    egui::style::CodeVisuals { bg_color, corner_radius: CornerRadius::ZERO, margin: egui::Margin { left: 0, right: 0, top: 1, bottom: 1 }, ..Default::default() }
}

/// Buttons with the same rounding as windows and tiles.
fn rounded(v: &mut Visuals) {
    let r = CornerRadius::same(5);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
}

fn light() -> Visuals {
    let mut v = Visuals::light();
    let text = rgb(36, 41, 47);
    v.panel_fill = rgb(244, 246, 250);
    v.window_fill = rgb(255, 255, 255);
    v.extreme_bg_color = rgb(255, 255, 255);
    v.faint_bg_color = rgb(238, 240, 242);
    v.code = code(rgb(236, 238, 241));
    v.window_stroke = Stroke::new(1.0, rgb(208, 212, 218));
    v.weak_text_color = Some(rgb(87, 96, 106));
    v.hyperlink_color = rgb(31, 95, 214);
    v.error_fg_color = rgb(198, 40, 40);
    v.warn_fg_color = rgb(178, 106, 0);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = v.panel_fill;
    w.noninteractive.weak_bg_fill = v.panel_fill;
    w.noninteractive.bg_stroke = Stroke::new(1.0, rgb(216, 219, 224));
    w.noninteractive.fg_stroke = Stroke::new(1.0, text);
    // White buttons with a border, as in the chosen style: on the panel they stand out.
    w.inactive.bg_fill = rgb(226, 229, 234);
    w.inactive.weak_bg_fill = rgb(255, 255, 255);
    w.inactive.bg_stroke = Stroke::new(1.0, rgb(190, 195, 204));
    w.inactive.fg_stroke = Stroke::new(1.0, text);
    w.hovered.bg_fill = rgb(214, 219, 226);
    w.hovered.weak_bg_fill = rgb(234, 240, 250);
    w.hovered.bg_stroke = Stroke::new(1.0, LIGHT.accent);
    w.hovered.fg_stroke = Stroke::new(1.5, rgb(17, 20, 24));
    w.active.bg_fill = rgb(200, 207, 217);
    w.active.weak_bg_fill = rgb(200, 207, 217);
    w.active.bg_stroke = Stroke::new(1.0, LIGHT.accent);
    w.active.fg_stroke = Stroke::new(2.0, rgb(0, 0, 0));
    w.open.weak_bg_fill = rgb(226, 229, 234);
    w.open.bg_fill = rgb(226, 229, 234);
    w.open.fg_stroke = Stroke::new(1.0, text);

    v.selection.bg_fill = rgb(210, 226, 250);
    v.selection.stroke = Stroke::new(1.0, rgb(11, 61, 145));
    rounded(&mut v);
    v
}

fn dark() -> Visuals {
    let mut v = Visuals::dark();
    let text = rgb(215, 218, 223);
    v.panel_fill = rgb(32, 34, 37);
    v.window_fill = rgb(38, 40, 43);
    v.extreme_bg_color = rgb(20, 21, 23);
    v.faint_bg_color = rgb(38, 40, 43);
    v.code = code(rgb(44, 46, 50));
    v.window_stroke = Stroke::new(1.0, rgb(58, 61, 66));
    v.weak_text_color = Some(rgb(139, 145, 153));
    v.hyperlink_color = rgb(121, 168, 255);
    v.error_fg_color = rgb(255, 107, 107);
    v.warn_fg_color = rgb(240, 180, 76);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = v.panel_fill;
    w.noninteractive.weak_bg_fill = v.panel_fill;
    w.noninteractive.bg_stroke = Stroke::new(1.0, rgb(52, 55, 60));
    w.noninteractive.fg_stroke = Stroke::new(1.0, text);
    w.inactive.bg_fill = rgb(46, 49, 53);
    w.inactive.weak_bg_fill = rgb(46, 49, 53);
    w.inactive.bg_stroke = Stroke::new(1.0, rgb(78, 83, 90));
    w.inactive.fg_stroke = Stroke::new(1.0, text);
    w.hovered.bg_fill = rgb(56, 59, 64);
    w.hovered.weak_bg_fill = rgb(56, 59, 64);
    w.hovered.bg_stroke = Stroke::new(1.0, DARK.accent);
    w.hovered.fg_stroke = Stroke::new(1.5, rgb(255, 255, 255));
    w.active.bg_fill = rgb(67, 71, 78);
    w.active.weak_bg_fill = rgb(67, 71, 78);
    w.active.bg_stroke = Stroke::new(1.0, DARK.accent);
    w.active.fg_stroke = Stroke::new(2.0, rgb(255, 255, 255));
    w.open.weak_bg_fill = rgb(46, 49, 53);
    w.open.bg_fill = rgb(46, 49, 53);
    w.open.fg_stroke = Stroke::new(1.0, text);

    v.selection.bg_fill = rgb(43, 74, 126);
    v.selection.stroke = Stroke::new(1.0, rgb(255, 255, 255));
    rounded(&mut v);
    v
}

/// A file being read: a large spinner and `text` under it, in the middle of the space left (user,
/// 2026-11-06: a slow HEIC showed a small spinner only, or nothing); in `colour` when the
/// background is not the theme's (the viewer is always dark: in the light theme the text was dark
/// on dark).
pub fn loading(ui: &mut egui::Ui, text: String, colour: Option<Color32>) {
    let colour = colour.unwrap_or_else(|| ui.visuals().text_color());
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() / 2.0 - 40.0).max(0.0));
        ui.add(egui::Spinner::new().size(36.0).color(colour));
        ui.add_space(10.0);
        ui.label(egui::RichText::new(text).size(16.0).color(colour));
    });
}

/// Where a hint at the end of a wrapping bar goes, `width` wide with `left` free on this row and
/// `full` in a whole row.
#[derive(Debug, PartialEq)]
enum HintPlace {
    /// On this row, after the controls.
    Here,
    /// Whole on the row below.
    NextRow,
    /// Wider than a row: from the start of the row below, wrapped at the spaces.
    Wrapped,
}

fn hint_place(width: f32, left: f32, full: f32) -> HintPlace {
    if width <= left {
        HintPlace::Here
    } else if width <= full {
        HintPlace::NextRow
    } else {
        HintPlace::Wrapped
    }
}

/// A faint hint in a bar that wraps (`horizontal_wrapped`), in one piece. egui starts a long
/// label after the last control and goes on at the left edge of the row below: half a sentence
/// sat after the controls and half under them (the editor's Text tool, 2026-11-14).
pub fn bar_hint(ui: &mut egui::Ui, text: String) {
    let one_line = egui::WidgetText::from(egui::RichText::new(&text).weak()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let (left, full) = (ui.available_size_before_wrap().x, ui.available_width());
    match hint_place(one_line.size().x, left, full) {
        HintPlace::Here => {
            ui.label(one_line);
        }
        HintPlace::NextRow => {
            ui.end_row();
            ui.label(one_line);
        }
        HintPlace::Wrapped => {
            if left < full {
                ui.end_row();
            }
            ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
        }
    }
}

/// The width a text box needs to show `hint` on one line (its margins included).
pub fn hint_width(ui: &egui::Ui, hint: &str) -> f32 {
    let galley = egui::WidgetText::from(hint).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    galley.size().x + 2.0 * ui.spacing().button_padding.x + 4.0
}

/// `area` with `add` as its contents and solid scroll bars: they take room of their own beside the
/// rows and are seen as soon as there is more to scroll. egui's floating bar is drawn over the rows
/// and only under the pointer: it hid the last device of the panel, and nothing showed that more
/// was there. The handle has the grey of the grid's bar (`grid_bar::bar_style`): the buttons' grey
/// was hardly seen on the bar's white (Piero, 6/12). egui paints the bar with the colours of `ui`
/// and the contents with a copy of them taken as the area begins: the contents get the colours of
/// before back, so the controls inside stay as everywhere else.
pub(crate) fn solid_bars<R>(ui: &mut egui::Ui, area: egui::ScrollArea, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    solid_bars_shown(ui, area, add).inner
}

/// `solid_bars`, with what egui tells of the area it showed.
pub(crate) fn solid_bars_shown<R>(ui: &mut egui::Ui, area: egui::ScrollArea, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    bars_shown(ui, area, egui::style::ScrollStyle::solid(), add)
}

/// `solid_bars_shown` without egui's fade at the edges: it has one colour, and would go over the cards
/// behind the rows.
pub(crate) fn unfaded_bars_shown<R>(ui: &mut egui::Ui, area: egui::ScrollArea, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    let mut scroll = egui::style::ScrollStyle::solid();
    scroll.fade.strength = 0.0;
    bars_shown(ui, area, scroll, add)
}

fn bars_shown<R>(ui: &mut egui::Ui, area: egui::ScrollArea, scroll: egui::style::ScrollStyle, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    let before = ui.style().clone();
    crate::grid_bar::bar_style(ui, scroll);
    let widgets = before.visuals.widgets.clone();
    let shown = area.show(ui, |ui| {
        ui.visuals_mut().widgets = widgets;
        add(ui)
    });
    ui.set_style(before);
    shown
}

/// `text` on one line, cut where the room ends, with `whole` under the pointer: once, as egui adds
/// a tooltip of its own to a label it cut (two boxes, one on the other).
pub(crate) fn one_line(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>, whole: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add(egui::Label::new(text).truncate().show_tooltip_when_elided(false)).on_hover_text(whole)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The texts `draw` paints with the pointer resting at `at`, tooltips included, without a screen.
    pub(crate) fn texts_pointed(at: egui::Pos2, mut draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        fn texts(s: &egui::Shape, out: &mut Vec<String>) {
            match s {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let (ctx, area) = crate::addons_ui::tests::headless();
        ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
        let mut seen = Vec::new();
        for i in 0..6 {
            let events = if i == 0 { vec![egui::Event::PointerMoved(area.min + at.to_vec2())] } else { Vec::new() };
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), time: Some(f64::from(i)), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| draw(ui));
            out.textures_delta.clear();
            seen.clear();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut seen));
        }
        seen
    }

    /// A line cut has one tooltip, the whole text (D236 of 24/12: egui's own came over ours).
    #[test]
    fn a_line_cut_has_one_tooltip() {
        let whole = "/made-up/folder".repeat(12);
        let seen = texts_pointed(egui::pos2(30.0, 8.0), |ui| {
            ui.set_max_width(200.0);
            one_line(ui, &whole, &whole);
        });
        assert_eq!(seen, [whole.as_str(), whole.as_str()], "the line and one tooltip");
    }

    /// egui 0.38 put 4 points between rows, 3 before: every list, menu and window grew taller.
    #[test]
    fn rows_as_close_as_before() {
        let ctx = egui::Context::default();
        apply(&ctx, ThemeChoice::Dark);
        for theme in [Theme::Light, Theme::Dark] {
            assert_eq!(ctx.style_of(theme).spacing.item_spacing, egui::vec2(8.0, 3.0), "{theme:?}");
        }
    }

    /// WCAG contrast ratio of two colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let l = |c: Color32| {
            let ch = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (l(a), l(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// #383: Measure's line on the yellow of `alert`, its names in the bold font, the rest not;
    /// one size and one colour.
    #[test]
    fn alert_parts_bold_pieces() {
        let parts = [("Measure".to_string(), true), (" · ".to_string(), false), ("Distance".to_string(), true), (" 5".to_string(), false)];
        let job = alert_parts(&parts, &egui::Style::default(), egui::Align::Center);
        assert_eq!(job.text, " Measure · Distance 5 ");
        let bold = egui::FontFamily::Name(crate::BOLD.into());
        let fonts: Vec<bool> = job.sections.iter().map(|s| s.format.font_id.family == bold).collect();
        assert_eq!(fonts, [true, false, true, false]);
        assert!(job.sections.iter().all(|s| s.format.color == ALERT_TEXT && s.format.background == ALERT_YELLOW));
        assert!(job.sections.iter().all(|s| s.format.font_id.size == job.sections[0].format.font_id.size));
    }

    /// FD: the red of the button that deletes for good, on the window, in both themes.
    #[test]
    fn danger_contrast() {
        for v in [light(), dark()] {
            let ratio = contrast(danger(&v), v.window_fill);
            assert!(ratio >= 4.5, "dark {}: {ratio}", v.dark_mode);
        }
    }

    /// A list with `solid_bars` drawn in `v`, a radio button above it and one inside: every shape
    /// of the third frame (the bar is there from the second), flattened.
    fn solid_list(v: &Visuals) -> Vec<egui::Shape> {
        let ctx = egui::Context::default();
        let theme = if v.dark_mode { Theme::Dark } else { Theme::Light };
        ctx.set_visuals_of(theme, v.clone());
        ctx.set_theme(theme);
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 300.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                let _ = ui.radio(false, "outside");
                solid_bars(ui, egui::ScrollArea::vertical().max_height(80.0), |ui| {
                    let _ = ui.radio(false, "inside");
                    for i in 0..30 {
                        ui.label(format!("row {i}"));
                    }
                });
            });
            fn flat(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
                match s {
                    egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
                    s => out.push(s.clone()),
                }
            }
            // No painter: the textures are dropped as handled.
            out.textures_delta.clear();
            shapes.clear();
            out.shapes.iter().for_each(|c| flat(&c.shape, &mut shapes));
        }
        shapes
    }

    /// The solid bar's handle at rest is seen: at least 3:1 on the bar's own background, in both
    /// themes (Piero, 6/12: 1.3:1 in the light theme, the buttons' grey on white); the controls
    /// inside the list keep the colours they have outside it.
    #[test]
    fn solid_bar_handle_seen_controls_kept() {
        for v in [light(), dark()] {
            let shapes = solid_list(&v);
            let rects: Vec<&egui::epaint::RectShape> = shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { Some(r) } else { None }).collect();
            let [.., track, handle] = rects[..] else { panic!("dark {}: no scroll bar painted", v.dark_mode) };
            assert!(track.rect.contains_rect(handle.rect) && handle.rect.height() < track.rect.height(), "dark {}: not a bar, {track:?} {handle:?}", v.dark_mode);
            let ratio = contrast(handle.fill, track.fill);
            assert!(ratio >= 3.0, "dark {}: the handle {:?} on {:?} is {ratio:.2}:1", v.dark_mode, handle.fill, track.fill);
            let radios: Vec<Color32> = shapes.iter().filter_map(|s| if let egui::Shape::Circle(c) = s { Some(c.fill) } else { None }).collect();
            assert_eq!(radios.len(), 2, "dark {}: the two radio buttons", v.dark_mode);
            assert_eq!(radios[1], radios[0], "dark {}: the radio button inside the list is not as the one outside", v.dark_mode);
            assert_eq!(radios[0], v.widgets.inactive.bg_fill, "dark {}", v.dark_mode);
        }
    }

    /// Well above 4.5:1, so the thin letters' blended edges stay readable.
    #[test]
    fn alert_button_contrast() {
        assert!(contrast(Color32::WHITE, ALERT_RED) >= 7.0, "{}", contrast(Color32::WHITE, ALERT_RED));
    }

    /// The error bar's text on its background, in both themes: the detail too well above 4.5:1.
    #[test]
    fn error_bar_contrast() {
        for v in [light(), dark()] {
            let c = error_bar(&v);
            for (what, ink, least) in [("lead", c.lead, 12.0), ("text", c.text, 10.0), ("detail", c.detail, 6.5)] {
                let ratio = contrast(ink, c.fill);
                assert!(ratio >= least, "{what} dark {}: {ratio}", v.dark_mode);
            }
            assert!(contrast(c.band, c.fill) >= 3.0, "band dark {}", v.dark_mode);
        }
    }

    /// A hint goes after the controls when it fits, whole on the row below when a row holds it,
    /// wrapped from the start of a row only when no row does.
    #[test]
    fn bar_hint_in_one_piece() {
        assert_eq!(hint_place(300.0, 320.0, 900.0), HintPlace::Here);
        assert_eq!(hint_place(300.0, 120.0, 900.0), HintPlace::NextRow);
        assert_eq!(hint_place(300.0, 0.0, 300.0), HintPlace::NextRow);
        assert_eq!(hint_place(300.0, 120.0, 250.0), HintPlace::Wrapped);
    }
}
