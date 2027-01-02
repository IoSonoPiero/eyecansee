//! What a screen reader is told beside the item the keys are on (`App::reader_on`): the entry of
//! the menus lit from the keyboard, the file the viewer goes to and its zoom, an error of the bar,
//! and on Linux the name of the window. Nothing of it is drawn, nor is it a stop of Tab: two nodes
//! with a text alone, which the reader says when they come (`Live`).

use eframe::egui::{self, Key, accesskit};

use crate::App;

/// What was told, from frame to frame (egui's memory).
#[derive(Clone, Default)]
struct Said {
    /// A tree was told before this frame's.
    begun: bool,
    /// Of this frame: the entry of the menus lit, and the text of the error bar.
    lit: Option<egui::Id>,
    error_now: String,
    error: Line,
    /// The text of the bar in the frame before.
    bar: String,
    /// The slideshow was there in the frame before, and what the bar told in it.
    show: bool,
    unsaid: String,
    /// The error said as the slideshow ended, which leaves the bar in the next frame, stays told.
    held: bool,
    /// Everything else: the file and the zoom of the viewer, the selection.
    line: Line,
    /// The folder of the grid, and how many were opened until now (`cell`).
    folder: Option<(String, String)>,
    folders: u64,
    /// The file in the viewer (its path) and its zoom as the status bar writes it.
    seen: Option<(String, String)>,
    /// How many items were selected in the grid, and whether that is still to be said.
    marked: usize,
    marked_due: bool,
    /// The window or page open, by the id of its title (`App::window_opened`).
    opened: Option<&'static str>,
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

/// The id of a cell or a row of the grid, `salt` its own. While a reader is there it is another each
/// time a folder is opened: Orca keeps as gone the item it was on, and back in the folder said
/// nothing of the same one, nor of what came next.
pub(crate) fn cell(ui: &egui::Ui, salt: impl egui::AsIdSalt) -> egui::Id {
    let mut folders = 0;
    with_said(ui.ctx(), |s| folders = s.folders);
    let id = ui.scope_id().with(salt);
    if folders == 0 { id } else { id.with(folders) }
}

/// The drop-down lists among the widgets `ids`: the entry chosen after the name, in words where the
/// value does not reach the reader (`OPEN_IN_WORDS`). One without a name stays without.
pub(super) fn lists(ctx: &egui::Context, ids: &[egui::Id]) {
    if !super::OPEN_IN_WORDS {
        return;
    }
    let told: Vec<_> = ids.iter().filter(|id| ctx.has_accesskit_node(**id)).collect();
    for id in &told {
        let list = ctx.accesskit_node_builder(**id, |n| (n.role() == accesskit::Role::ComboBox).then(|| n.clone())).flatten();
        let Some(list) = list else { continue };
        let label = told.iter().find(|l| list.labelled_by().contains(&l.accesskit_id()));
        let beside = || ctx.accesskit_node_builder(**label?, |l| l.value().or(l.label()).map(str::to_string))?;
        let name = list.label().map(str::to_string).or_else(beside);
        if let (Some(name), Some(value)) = (name, list.value().filter(|v| !v.is_empty())) {
            // "Format:", as Save as writes a name before its list.
            let name = name.trim_end_matches(':');
            ctx.accesskit_node_builder(**id, |n| n.set_label(format!("{name}, {value}")));
        }
    }
}

impl App {
    /// The name of the window for a screen reader, on Linux (on Windows it has it from the window
    /// itself): the title, but in the viewer (not in the editor) and the slideshow the program
    /// alone, as Orca says each new name: the file is said already. Before anything is drawn: it
    /// changes in the frame in which the item of the grid is no longer the one the keys are on, not
    /// in the one before.
    pub(crate) fn name_window(&self, ctx: &egui::Context) {
        if cfg!(target_os = "linux") {
            let name = if (self.viewing.is_some() && self.editor.is_none()) || self.show.is_some() { "EyeCanSee" } else { &self.title };
            ctx.accesskit_node_builder(egui::accesskit_root_id(), |window| window.set_label(name));
        }
        with_said(ctx, |s| {
            if s.folder.as_ref().is_none_or(|(base, dir)| (base, dir) != (&self.base, &self.dir)) {
                (s.folder, s.folders) = (Some((self.base.clone(), self.dir.clone())), s.folders + 1);
            }
        });
    }

    /// Once everything is drawn: names, and what is new in this frame. In the slideshow nothing is
    /// said; an error come in it, once it ends (`error_said`).
    pub(crate) fn tell_reader(&self, ctx: &egui::Context) {
        super::name_egui_controls(ctx, &self.i18n);
        if !super::reader_asked(ctx) {
            return;
        }
        // Of the first tree a reader says nothing: what is there already comes with the next frame.
        let Some(mut said) = ctx.data_mut(|d| d.remove_temp::<Said>(said_id()).filter(|s| s.begun)) else {
            ctx.data_mut(|d| d.insert_temp(said_id(), Said { begun: true, ..Said::default() }));
            ctx.request_repaint();
            return;
        };
        if let Some(entry) = said.lit.take() {
            // Told by the control that has the keyboard, or by the window, as in `reader_on`.
            let has = ctx.memory(|m| m.focused()).filter(|id| ctx.has_accesskit_node(*id));
            ctx.accesskit_node_builder(has.unwrap_or_else(egui::accesskit_root_id), |node| node.set_active_descendant(entry.accesskit_id()));
        }
        let new = self.error_said(&mut said);
        if self.show.is_none() {
            self.viewer_said(ctx, &mut said, new);
            self.selection_said(ctx, &mut said);
            let opened = self.window_opened();
            if let Some(title) = opened.filter(|_| opened != said.opened) {
                said.line.say(self.i18n.t(title));
            }
            said.opened = opened;
        }
        said.error.tell(ctx, accesskit::Role::Alert, accesskit::Live::Assertive);
        said.line.tell(ctx, accesskit::Role::Status, accesskit::Live::Polite);
        ctx.data_mut(|d| d.insert_temp(said_id(), said));
    }

    /// The error of the bar, said as it comes; whether it did. One come during the slideshow, a Save
    /// that failed on a server, is said as that ends (ORCPRE, Piero, 25/12), though the bar goes with
    /// it (`error_leaves_with_page`); closed with its ✕ before, it is not.
    fn error_said(&self, said: &mut Said) -> bool {
        let error = std::mem::take(&mut said.error_now);
        let changed = said.bar != error;
        said.bar.clone_from(&error);
        let ended = std::mem::replace(&mut said.show, self.show.is_some()) && self.show.is_none();
        if self.show.is_some() {
            if changed {
                said.unsaid = error;
            }
            return false;
        }
        let late = std::mem::take(&mut said.unsaid);
        if ended && (changed || !late.is_empty()) {
            // Gone from the bar already, or about to.
            said.held = error.is_empty() || self.error.is_some();
            said.error.say(if error.is_empty() { late } else { error });
            return !said.error.text.is_empty();
        }
        if !changed {
            return false;
        }
        if !(std::mem::take(&mut said.held) && error.is_empty()) {
            said.error.say(error);
        }
        true
    }

    /// Save as, Convert or Resize, or the Options, open over the grid or the viewer: the title it is
    /// drawn with. The editor has its picture in the name of the window.
    pub(crate) fn window_opened(&self) -> Option<&'static str> {
        if self.options {
            Some("options-title")
        } else if self.convert.is_some() {
            Some("convert-title")
        } else {
            // Not once it works, in its box in the corner.
            self.batch.as_ref().filter(|b| !b.running()).and(self.batch_form.as_ref()).map(|f| f.titles().0)
        }
    }

    /// The name of the file the viewer went to, or its zoom changed by a key: not by the wheel,
    /// the pinch, a drag, nor by the slider, which says its own. An error come with the file
    /// (`error`) names it already.
    fn viewer_said(&self, ctx: &egui::Context, said: &mut Said, error: bool) {
        // Under the editor or a window nothing; closed, the file again.
        let viewing = self.viewing.filter(|_| self.editor.is_none() && self.window_opened().is_none());
        let Some(path) = viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone()) else {
            if said.seen.take().is_some() {
                said.line.text = String::new();
            }
            return;
        };
        let zoom = crate::zoom::percent_text(self.zoom_shown, &self.i18n.t("decimal-separator"), &self.i18n.t("unit-percent"));
        let (wheel, key) = ctx.input(|i| {
            // Enter and Space: the zoom typed in the status bar, its − and +.
            let keys = [Key::Plus, Key::Equals, Key::Minus, Key::Num0, Key::Num1, Key::Enter, Key::Space];
            (i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. })), keys.iter().any(|k| crate::viewer::presses(i, *k).next().is_some()))
        });
        match &said.seen {
            Some((p, z)) if *p == path => {
                if *z != zoom && key && !wheel && !crate::zoom_bar::slider_focused(ctx) {
                    said.line.say(zoom.clone());
                }
            }
            _ => {
                let name = crate::source::name(&path);
                let silent = wheel || (error && said.error.text.contains(name));
                said.line.say(if silent { String::new() } else { name.to_string() });
            }
        }
        said.seen = Some((path, zoom));
    }
    /// How many are selected in the grid, as the status bar writes it, once they changed: when Shift
    /// and Ctrl are up again and no button is down. With Shift and an arrow held the items alone
    /// are said, as they come.
    fn selection_said(&self, ctx: &egui::Context, said: &mut Said) {
        let marked = if self.viewing.is_none() { self.marked.len() } else { 0 };
        if marked != said.marked {
            (said.marked, said.marked_due) = (marked, marked > 0);
        }
        if said.marked_due && ctx.input(|i| i.modifiers.is_none() && !i.pointer.any_down()) {
            said.marked_due = false;
            said.line.say(self.marked_text().unwrap_or_default());
        }
    }
}
