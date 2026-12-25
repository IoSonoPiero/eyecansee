//! What a screen reader is told beside the item the keys are on (`App::reader_on`): the entry of
//! the menus lit from the keyboard, the file the viewer goes to and its zoom, an error of the bar,
//! and on Linux the name of the window. Nothing of it is drawn, nor is it a stop of Tab: two nodes
//! with a text alone, which the reader says when they come (`Live`).

use eframe::egui::{self, Key, accesskit};

use crate::App;

/// What was told, from frame to frame (egui's memory).
#[derive(Clone, Default)]
struct Said {
    /// Of this frame: the entry of the menus lit, and the text of the error bar.
    lit: Option<egui::Id>,
    error_now: String,
    error: Line,
    viewer: Line,
    /// The file in the viewer (its path) and its zoom as the status bar writes it.
    seen: Option<(String, String)>,
}

/// A text said once. Each one is another node than the one before: the same text is said again,
/// and only once, not as the new name of a node too.
#[derive(Clone, Default)]
struct Line {
    text: String,
    odd: bool,
}

impl Line {
    fn say(&mut self, text: String) {
        *self = Line { text, odd: !self.odd };
    }

    /// Its node, in every frame until another text (none: no node).
    fn tell(&self, ctx: &egui::Context, role: accesskit::Role, live: accesskit::Live) {
        if self.text.is_empty() {
            return;
        }
        ctx.accesskit_node_builder(egui::Id::unique(("reader-said", role as u8, self.odd)), |node| {
            node.set_role(role);
            node.set_live(live);
            node.set_label(self.text.as_str());
        });
    }
}

fn said_id() -> egui::Id {
    egui::Id::unique("reader-said")
}

fn with_said(ctx: &egui::Context, f: impl FnOnce(&mut Said)) {
    if super::reader_asked(ctx) {
        ctx.data_mut(|d| f(d.get_temp_mut_or_default(said_id())));
    }
}

/// A menu of the bar or an entry of one, lit from the keyboard and just drawn. The first of a
/// frame stays: an entry is drawn before the menu it is in.
pub(crate) fn lit(r: &egui::Response) {
    with_said(&r.ctx, |s| s.lit = s.lit.or(Some(r.id)));
}

/// The error bar is drawn with `text`.
pub(crate) fn error(ctx: &egui::Context, text: &str) {
    with_said(ctx, |s| s.error_now = text.to_string());
}

impl App {
    /// Once everything is drawn: names, and what is new in this frame. In the slideshow nothing is
    /// said.
    pub(crate) fn tell_reader(&self, ctx: &egui::Context) {
        super::name_egui_controls(ctx, &self.i18n);
        // On Windows a reader has the name of the window from the window itself.
        #[cfg(target_os = "linux")]
        ctx.accesskit_node_builder(egui::accesskit_root_id(), |window| window.set_label(self.title.as_str()));
        if !super::reader_asked(ctx) {
            return;
        }
        let mut said: Said = ctx.data_mut(|d| d.remove_temp(said_id())).unwrap_or_default();
        if let Some(entry) = said.lit.take() {
            // Told by the control that has the keyboard, or by the window, as in `reader_on`.
            let has = ctx.memory(|m| m.focused()).filter(|id| ctx.has_accesskit_node(*id));
            ctx.accesskit_node_builder(has.unwrap_or_else(egui::accesskit_root_id), |node| node.set_active_descendant(entry.accesskit_id()));
        }
        let error = std::mem::take(&mut said.error_now);
        if self.show.is_none() {
            let new = said.error.text != error;
            if new {
                said.error.say(error);
            }
            self.viewer_said(ctx, &mut said, new);
        }
        said.error.tell(ctx, accesskit::Role::Alert, accesskit::Live::Assertive);
        said.viewer.tell(ctx, accesskit::Role::Status, accesskit::Live::Polite);
        ctx.data_mut(|d| d.insert_temp(said_id(), said));
    }

    /// The name of the file the viewer went to, or its zoom changed by a key: not by the wheel,
    /// the pinch, a drag, nor by the slider, which says its own. An error come with the file
    /// (`error`) names it already.
    fn viewer_said(&self, ctx: &egui::Context, said: &mut Said, error: bool) {
        let Some(path) = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone()) else {
            (said.seen, said.viewer.text) = (None, String::new());
            return;
        };
        let zoom = crate::zoom::percent_text(self.zoom_shown, &self.i18n.t("decimal-separator"), &self.i18n.t("unit-percent"));
        let (wheel, key) = ctx.input(|i| {
            // Enter and Space: the zoom typed in the status bar, its − and +.
            let keys = [Key::Plus, Key::Equals, Key::Minus, Key::Num0, Key::Num1, Key::Enter, Key::Space];
            (i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. })), keys.iter().any(|k| crate::viewer::plain_press(i, *k)))
        });
        match &said.seen {
            Some((p, z)) if *p == path => {
                if *z != zoom && key && !wheel && !crate::zoom_bar::slider_focused(ctx) {
                    said.viewer.say(zoom.clone());
                }
            }
            _ => {
                let name = crate::source::name(&path);
                let silent = wheel || (error && said.error.text.contains(name));
                said.viewer.say(if silent { String::new() } else { name.to_string() });
            }
        }
        said.seen = Some((path, zoom));
    }
}
