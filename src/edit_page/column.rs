//! The editor's tools (#423): a column attached to the left edge of the page, two buttons a row in
//! groups (Select and Selection; the tools that draw; Crop; the quarter turns, Resize, Filters).
//! Dragged by its grip it detaches into a small panel over the picture, which follows the pointer
//! and stays inside the picture's area; let go near the left edge, or with its button, it attaches
//! again. Where it is stays in the settings (`ToolsPlace`). The panel is as tall as its buttons and
//! never scrolls; in an editor too low for it, it is shown as the column until there is room again,
//! then back where it was, its place kept (Piero, 7/12). In a window too low for it the column
//! scrolls, its bar beside the buttons: nothing is cut, nothing moves to another place.

use eframe::egui::{self, Id, Order, Pos2, Rect, Sense, Vec2, vec2};

use super::tools::{TOOLS, filters_menu};
use super::{Tool, Window};
use crate::App;
use crate::i18n::I18n;
use crate::icons::{self, Line};
use crate::page_bar::{bar_button, tip};
use crate::settings::ToolsPlace;
use crate::transform::Op;

/// Within this many points of the left edge of the picture's area a column let go attaches again.
pub(super) const SNAP: f32 = 24.0;
/// Where the column detached with its button goes: near the top left corner of the area, past
/// `SNAP`, so that grabbing it and letting it go there leaves it detached.
const DETACHED_AT: [f32; 2] = [40.0, 24.0];
/// Height of the grip.
const GRIP: f32 = 22.0;
/// Room on each side of the attached column.
const MARGIN: f32 = 8.0;
/// The panel of the detached column.
const PALETTE: &str = "edit-tools-palette";

/// The column's drag under way, and whether its saved place was checked on this page.
#[derive(Default)]
pub(super) struct Drag {
    /// The pointer from the column's top left corner, while its grip is held.
    grab: Option<Vec2>,
    /// The place when the grip was taken: back to it when let go with no room for the panel.
    before: Option<ToolsPlace>,
    /// The saved place was checked against the picture's area (`opened`), in the first frame
    /// with room for the panel (`checked_now`).
    checked: bool,
    /// The detached panel has no room in the editor in this frame (`has_room`): the column is
    /// shown attached in its place.
    low: bool,
    /// The attached column scrolled in the last frame: its bar gets room of its own.
    scrolls: bool,
    /// The size of the detached panel worked out from the attached column (its grip, its rows
    /// and the panel's frame), for the room before the panel is ever drawn.
    estimate: Vec2,
}

/// The button after the grip.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Button {
    /// Detach, on.
    Detach,
    /// Detach, off: there is no room for the panel, its hint says so.
    NoRoom,
    /// Attach, on the detached panel.
    Attach,
}

/// The top of the column: whether its grip moves it (with its hint and the hand), and its button,
/// `detached` as saved and `low` with no room for the panel (Piero, 7/12 evening). With no room
/// the grip moves nothing, and the panel shown attached has no Attach button until there is.
pub(super) fn header(detached: bool, low: bool) -> (bool, Option<Button>) {
    match (detached, low) {
        (false, false) => (true, Some(Button::Detach)),
        (false, true) => (false, Some(Button::NoRoom)),
        (true, false) => (true, Some(Button::Attach)),
        (true, true) => (false, None),
    }
}

/// The place saved, at the opening of the editor with the picture's area `area` points large:
/// attached when its point is no number or not inside the area (a smaller window than when it was
/// saved, a file written by hand).
pub(super) fn opened(place: ToolsPlace, area: Vec2) -> ToolsPlace {
    match place {
        ToolsPlace::Detached([x, y]) if (0.0..area.x).contains(&x) && (0.0..area.y).contains(&y) => place,
        _ => ToolsPlace::Attached,
    }
}

/// The saved place is checked (`opened`) now, the panel `size` large (zero: not measured yet) and
/// the picture's area `area` large: attached, there is nothing to check; detached, only once the
/// panel is measured and has room. In an editor too low for it the panel is shown attached and its
/// place is kept as saved, even below the area (Piero, 7/12, 17:29), and checked when the room is
/// back.
pub(super) fn checked_now(place: ToolsPlace, size: Vec2, area: Vec2) -> bool {
    place == ToolsPlace::Attached || (size != Vec2::ZERO && has_room(size, area))
}

/// The top left corner of a column `size` large wanted at `at` in an area `area` large, moved so
/// that all of it is inside (at the top left when it is larger than the area).
pub(super) fn inside(at: Vec2, size: Vec2, area: Vec2) -> Vec2 {
    vec2(at.x.min(area.x - size.x).max(0.0), at.y.min(area.y - size.y).max(0.0))
}

/// The detached panel `size` large has room in the picture's area `area` points large: else it is
/// shown attached until there is (Piero, 7/12). A size not known yet (the panel not drawn yet: egui
/// measures it unseen in its first frame) counts as room.
pub(super) fn has_room(size: Vec2, area: Vec2) -> bool {
    size.x <= area.x && size.y <= area.y
}

/// The size of the detached panel as last drawn; before it ever is, as worked out from the
/// attached column (`estimate`), zero when neither was drawn.
fn palette_size(ctx: &egui::Context, estimate: Vec2) -> Vec2 {
    ctx.memory(|m| m.area_rect(Id::unique(PALETTE))).map_or(estimate, |r| r.size())
}

/// A column at `at` is near the left edge: let go there, it attaches again.
pub(super) fn near_edge(at: Vec2) -> bool {
    at.x <= SNAP
}

/// The place of a column let go with its top left corner at `at`.
pub(super) fn dropped(at: Vec2) -> ToolsPlace {
    if near_edge(at) { ToolsPlace::Attached } else { ToolsPlace::Detached([at.x, at.y]) }
}

/// The group of a tool in the column: Select and Selection, the tools that draw, Crop.
fn group(tool: Tool) -> u8 {
    match tool {
        Tool::Select | Tool::Marquee => 0,
        Tool::Draw(_) => 1,
        Tool::Crop => 2,
    }
}

/// Width of the column's buttons, two a row.
fn column_width(ui: &egui::Ui) -> f32 {
    let button = icons::BUTTON.x.max(icons::ICON + 2.0 * ui.spacing().button_padding.x);
    2.0 * button + ui.spacing().item_spacing.x
}

/// The grip's id: the same attached and detached, so a drag started on the column goes on once
/// it has become the panel.
pub(super) fn grip_id() -> Id {
    Id::unique("edit-tools-grip")
}

impl App {
    /// Before the picture takes the rest of the page: the saved place checked against the room
    /// there (`area`) once (`checked_now`); the column attached on the left when it is, or when the
    /// detached panel has no room there: then `true`.
    pub(super) fn tools_column(&mut self, ui: &mut egui::Ui, w: &mut Window) -> bool {
        let area = ui.available_rect_before_wrap().size();
        let size = palette_size(ui.ctx(), w.column.estimate);
        if !w.column.checked && checked_now(self.settings.edit_tools, size, area) {
            w.column.checked = true;
            self.settings.edit_tools = opened(self.settings.edit_tools, area);
        }
        w.column.low = !has_room(size, area);
        let detached = self.settings.edit_tools != ToolsPlace::Attached;
        if detached && !w.column.low {
            return false;
        }
        let bar = if w.column.scrolls { egui::style::ScrollStyle::solid().allocated_width() } else { 0.0 };
        let width = column_width(ui) + 2.0 * MARGIN + bar;
        egui::Panel::left("edit-tools-column").resizable(false).exact_size(width).show(ui, |ui| {
            let corner = ui.max_rect().min - vec2(MARGIN, 0.0);
            ui.add_space(4.0);
            let top = ui.cursor().top();
            self.tools_header(ui, w, corner, detached);
            let grip = ui.cursor().top() - top;
            let (scrolls, rows) = tools_list(ui, w, &self.i18n, ui.available_height());
            w.column.estimate = vec2(column_width(ui), grip + rows) + egui::Frame::window(ui.style()).total_margin().sum();
            if scrolls != std::mem::replace(&mut w.column.scrolls, scrolls) {
                ui.ctx().request_repaint();
            }
        });
        true
    }

    /// After the picture, over it: the detached column at its place inside `area`, the picture's
    /// area, and the drag of its grip followed. `column`: the column was drawn attached in this
    /// frame.
    pub(super) fn tools_palette(&mut self, ctx: &egui::Context, w: &mut Window, area: Rect, column: bool) {
        let size = palette_size(ctx, w.column.estimate);
        self.follow_grip(ctx, w, area, size);
        // No room for the panel: the column was drawn in its place.
        if w.column.low {
            return;
        }
        // Just detached, by its grip or its button: the column was drawn in this frame, with the
        // grip's id; the panel from the next.
        if column {
            ctx.request_repaint();
            return;
        }
        let ToolsPlace::Detached([x, y]) = self.settings.edit_tools else { return };
        let corner = area.min + inside(vec2(x, y), size, area.size());
        egui::Area::new(Id::unique(PALETTE)).order(Order::Middle).fixed_pos(corner).show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                self.tools_header(ui, w, corner, true);
                // As tall as its buttons: no bar over them; `has_room` keeps it in the area.
                tool_rows(ui, w, &self.i18n);
            });
        });
    }

    /// The grip held: the column's corner follows the pointer inside `area` (the column `size`
    /// large), the left edge lit when letting it go there attaches it; let go, it stays there or
    /// attaches, and the place is saved.
    fn follow_grip(&mut self, ctx: &egui::Context, w: &mut Window, area: Rect, size: Vec2) {
        let Some(grab) = w.column.grab else { return };
        // Let go: there, not where a slow frame brought the pointer after.
        let let_go = ctx.input(crate::input_hook::drag_let_go).map(|(at, _)| at);
        let (down, pointer) = ctx.input(|i| (i.pointer.primary_down() && let_go.is_none(), let_go.or(i.pointer.latest_pos())));
        let at = pointer.map(|p| inside(p - grab - area.min, size, area.size()));
        if let Some(at) = at {
            self.settings.edit_tools = ToolsPlace::Detached([at.x, at.y]);
        }
        if !down {
            w.column.grab = None;
            let before = w.column.before.take();
            // With no room for the panel nothing was seen to move: nothing is saved.
            if w.column.low && let Some(before) = before {
                self.settings.edit_tools = before;
                return;
            }
            if let ToolsPlace::Detached([x, y]) = self.settings.edit_tools {
                self.settings.edit_tools = dropped(vec2(x, y));
            }
            self.settings.save();
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        if at.is_some_and(near_edge) {
            let edge = Rect::from_min_size(area.min, vec2(4.0, area.height()));
            let color = ctx.global_style().visuals.selection.bg_fill;
            ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("edit-tools-edge"))).rect_filled(edge, 0.0, color);
        }
    }

    /// The grip, which detaches the column or moves it, and the button that detaches it
    /// (`detached`: attaches it), as `header` says. `corner`: the column's top left corner.
    fn tools_header(&mut self, ui: &mut egui::Ui, w: &mut Window, corner: Pos2, detached: bool) {
        let i18n = &self.i18n;
        let width = column_width(ui);
        let (moves, button) = header(detached, w.column.low);
        let place = self.settings.edit_tools;
        ui.horizontal(|ui| {
            ui.set_width(width);
            let small = icons::SMALL_ICON + 2.0 * ui.spacing().button_padding.x;
            let (rect, _) = ui.allocate_exact_size(vec2(width - small - ui.spacing().item_spacing.x, GRIP), Sense::hover());
            let grip = ui.interact(rect, grip_id(), if moves { Sense::drag() } else { Sense::hover() });
            let hint = i18n.t("edit-tools-grip");
            grip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Unknown, true, &hint));
            paint_grip(ui, rect);
            if grip.drag_started()
                && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(grip.interact_pointer_pos())
            {
                w.column.grab = Some(p - corner);
                w.column.before = Some(place);
            }
            if moves {
                if grip.hovered() && w.column.grab.is_none() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                grip.on_hover_text(hint);
            }
            let Some(button) = button else { return };
            let (icon, id) = match button {
                Button::Detach => (Line::Detach, "edit-tools-detach"),
                Button::NoRoom => (Line::Detach, "edit-tools-no-room"),
                Button::Attach => (Line::Attach, "edit-tools-attach"),
            };
            let on = button != Button::NoRoom;
            if ui.add_enabled(on, icons::small(ui, icon)).on_hover_text(i18n.t(id)).on_disabled_hover_text(i18n.t(id)).clicked() {
                self.settings.edit_tools = if detached { ToolsPlace::Attached } else { ToolsPlace::Detached(DETACHED_AT) };
                self.settings.save();
            }
        });
        ui.add_space(2.0);
    }
}

/// The grip's dots, two rows of six.
fn paint_grip(ui: &egui::Ui, rect: Rect) {
    let dot = ui.visuals().weak_text_color();
    for row in 0..2 {
        for col in 0..6 {
            let c = rect.left_center() + vec2(6.0 + col as f32 * 6.0, (row as f32 - 0.5) * 6.0);
            ui.painter().circle_filled(c, 1.6, dot);
        }
    }
}

/// The attached column's rows, scrolled when they are taller than `room`, with a solid bar of its
/// own beside them: egui's floating bar was drawn over the second button of each row (P20). `true`
/// when they are taller, and their height.
fn tools_list(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, room: f32) -> (bool, f32) {
    let area = egui::ScrollArea::vertical().id_salt("edit-tools-column-list").max_height(room);
    let tall = crate::theme::solid_bars(ui, area, |ui| {
        tool_rows(ui, w, i18n);
        ui.min_rect().height()
    });
    (tall > room + 0.5, tall)
}

/// The tools two a row, in groups, then the quarter turns, Resize and Filters, as wide as the
/// column.
fn tool_rows(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) {
    let width = column_width(ui);
    ui.vertical(|ui| {
        ui.set_width(width);
        for (n, tools) in TOOLS.chunk_by(|a, b| group(a.0) == group(b.0)).enumerate() {
            if n > 0 {
                ui.separator();
            }
            for pair in tools.chunks(2) {
                ui.horizontal(|ui| {
                    for &(tool, icon, id, key) in pair {
                        if bar_button(ui, icons::toggle(ui, w.tool == tool, icon), tip(i18n, id, key.name()), None) {
                            w.choose(tool);
                        }
                    }
                });
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            for (op, icon, id, key) in [(Op::Ccw, Line::RotateCcw, "tf-rotate-ccw", "key-rotate-ccw"), (Op::Cw, Line::RotateCw, "tf-rotate-cw", "key-rotate-cw")] {
                if bar_button(ui, icons::button(ui, icon), tip(i18n, id, &i18n.t(key)), None) {
                    w.turn(op);
                }
            }
        });
        ui.horizontal(|ui| {
            if bar_button(ui, icons::button(ui, Line::Batch), format!("{}\n{}", tip(i18n, "edit-resize", &i18n.t("key-edit-resize")), i18n.t("edit-resize-hint")), None) {
                w.ask_resize();
            }
            filters_menu(ui, w, i18n);
        });
    });
}

#[cfg(test)]
mod tests;
