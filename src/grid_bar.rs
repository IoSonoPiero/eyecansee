//! The grid's scroll bar: always visible and wide, and its drag followed by EyeCanSee once egui
//! has let go of it (the pointer out of the window).

use eframe::egui::{self, Rect, Ui};

use crate::App;

/// Length of the scroll bar handle, as egui computes it: proportional to the visible part,
/// never below the style's minimum.
fn handle_len(ui: &Ui, rect: Rect, content: f32) -> f32 {
    let h = rect.height();
    (h * h / content.max(h)).max(ui.spacing().scroll.handle_min_length).min(h)
}

/// Top edge of the handle for a given scroll offset.
fn handle_top(ui: &Ui, rect: Rect, content: f32, offset: f32) -> f32 {
    let max = (content - rect.height()).max(1.0);
    rect.top() + offset / max * (rect.height() - handle_len(ui, rect, content))
}

/// The grid's scroll bar in `ui`: handle grey like the weak text, darker under the mouse.
pub(crate) fn bar_style(ui: &mut Ui, scroll: egui::style::ScrollStyle) {
    ui.spacing_mut().scroll = scroll;
    let (weak, strong, selection) = (ui.visuals().weak_text_color(), ui.visuals().text_color(), ui.visuals().selection.bg_fill);
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_fill = weak;
    widgets.hovered.bg_fill = strong;
    widgets.active.bg_fill = selection;
}

impl App {
    /// Follows the drag of the grid's scroll bar: it starts with a press on the bar's strip (to
    /// the right of `rect`, the cell area) and ends on release. While egui follows it, remembers
    /// where on the handle the mouse is (`grab`).
    pub(crate) fn track_bar(&mut self, ui: &Ui, rect: Rect, content: f32, offset: f32) {
        let (pressed, down, pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.latest_pos()));
        let strip = Rect::from_x_y_ranges(rect.right()..=rect.right() + ui.spacing().scroll.allocated_width(), rect.y_range());
        let top = handle_top(ui, rect, content, offset);
        if pressed && let Some(p) = pos && strip.contains(p) {
            self.bar_drag = Some(crate::BarDrag { grab: p.y - top, lost: false });
        }
        match (&mut self.bar_drag, pos) {
            (Some(_), _) if !down => self.bar_drag = None,
            (Some(d), None) => d.lost = true,
            (Some(d), Some(p)) if !d.lost => d.grab = p.y - top,
            _ => {}
        }
    }

    /// Mouse back in with the button still pressed: egui has let go of the bar (egui 0.37's
    /// `interaction.rs` ends the drag when the pointer leaves the window, and on Wayland passing
    /// over GNOME's top bar is enough). From here EyeCanSee decides the scrolling: the handle
    /// returns under the mouse, at the point where it was grabbed.
    pub(crate) fn bar_offset(&self, ui: &Ui, rect: Rect, content: f32) -> Option<f32> {
        let d = self.bar_drag.as_ref().filter(|d| d.lost)?;
        let p = ui.input(|i| i.pointer.latest_pos())?;
        let max = (content - rect.height()).max(0.0);
        let travel = rect.height() - handle_len(ui, rect, content);
        if max <= 0.0 || travel <= 0.0 {
            return None;
        }
        Some(((p.y - d.grab - rect.top()) / travel * max).clamp(0.0, max))
    }
}

/// Drag of the grid's scroll bar; `lost` when the pointer has left the window and egui has
/// stopped following it.
pub(crate) struct BarDrag {
    /// Distance of the mouse from the top edge of the handle.
    grab: f32,
    lost: bool,
}
