//! The jump to a name typed in the grid and the filter of Ctrl+I (#350), as Total Commander,
//! Dolphin and Gwenview do: the keys, the box of the jump, the filter's field, the listing shown.
//! The matching, without egui, is in `name_match`; the choices still open are written there.

use std::collections::HashSet;

use eframe::egui::{self, Key, Modifiers};

use crate::name_match::{self, Jump, Pattern};
use crate::source::{self, Listing};
use crate::{App, Focus};

/// The jump and the filter of the open folder.
#[derive(Default)]
pub(crate) struct Names {
    pub(crate) jump: Option<Jump>,
    pub(crate) filter: Option<Filter>,
    /// The picture opened by its address or from the duplicates: shown in the folder open also when
    /// View > Show leaves it out (audit 30/12 N28.1), until another folder opens or Show is chosen.
    pub(crate) asked: Option<String>,
    /// Whether each folder tells capitals apart, for the names typed in it (#434).
    pub(crate) folds: crate::name_case::Folds,
}

/// The filter on: its text, the folder it filters and that folder's listing whole.
pub(crate) struct Filter {
    pub(crate) text: String,
    dir: String,
    base: String,
    /// The listing as read (View > Show and the order applied): the filter is worked out from it
    /// at each letter, and the folder is not read again (a phone or a server would be slow).
    full: Option<Listing>,
    /// The field takes the keyboard in the next frame (Ctrl+I).
    focus: bool,
}

impl Filter {
    /// The number of folders and files the folder has without the filter.
    pub(crate) fn total(&self) -> Option<usize> {
        self.full.as_ref().map(|l| l.dirs.len() + l.files.len())
    }
}

/// The id of the filter's field.
fn field_id() -> egui::Id {
    egui::Id::unique("name-filter-field")
}

impl App {
    /// The filter of the folder open, if it has one with some text.
    pub(crate) fn filter_on(&self) -> Option<&Filter> {
        self.names.filter.as_ref().filter(|f| f.dir == self.dir && f.base == self.base && !f.text.is_empty())
    }

    /// The listing that says which names `dir` has: its listing read or, with the filter on that
    /// folder, its listing whole, with what the filter hides (audit 6/12 F.1: Save as… wrote over
    /// a file hidden by it). `None`: no good listing of `dir` (gone, or in error).
    pub(crate) fn names_of(&self, dir: &str) -> Option<&Listing> {
        let Some(Ok(l)) = self.listings.get(dir) else { return None };
        let whole = self.names.filter.as_ref().filter(|f| f.dir == dir && f.base == self.base).and_then(|f| f.full.as_ref());
        Some(whole.unwrap_or(l))
    }

    /// What an empty grid says: with the filter on, that nothing matches it.
    pub(crate) fn empty_text(&self) -> String {
        match self.filter_on() {
            Some(f) => self.i18n.t_args("filter-nothing", &[("text", &f.text)]),
            None => self.i18n.t("folder-empty"),
        }
    }

    /// Ctrl+I and View > Filter…: the filter opens, or its field takes the keyboard again.
    pub(crate) fn open_filter(&mut self) {
        if self.viewing.is_some() {
            return;
        }
        if self.names.filter.as_ref().is_some_and(|f| f.dir != self.dir || f.base != self.base) {
            self.close_filter();
        }
        let full = match self.listings.get(&self.dir) {
            Some(Ok(l)) => Some(l.clone()),
            _ => None,
        };
        let (dir, base) = (self.dir.clone(), self.base.clone());
        let f = self.names.filter.get_or_insert_with(|| {
            log!("filter opened");
            Filter { text: String::new(), dir, base, full, focus: false }
        });
        f.focus = true;
        self.names.jump = None;
    }

    /// The filter worked out again from the folder's listing whole (a letter typed or taken
    /// back): what it hides is no longer marked, and the selection follows its item.
    fn apply_filter(&mut self) {
        let Some(f) = &self.names.filter else { return };
        if f.dir != self.dir || f.base != self.base {
            return;
        }
        let Some(full) = &f.full else { return };
        let new = name_match::filtered(full, &f.text);
        // Never the text typed, only how many characters (the guide, Options > Diagnostics).
        log!("filter {} characters: {} folders, {} files of {}", f.text.chars().count(), new.dirs.len(), new.files.len(), full.dirs.len() + full.files.len());
        let dir = self.dir.clone();
        self.swap_listing(&dir, new);
        self.marks_shown();
    }

    /// Only the marks of what the open folder shows are left.
    pub(crate) fn marks_shown(&mut self) {
        let Some(Ok(l)) = self.listings.get(&self.dir) else { return };
        if !self.marked.is_empty() {
            let shown: HashSet<&str> = l.dirs.iter().map(String::as_str).chain(l.files.iter().map(|f| f.path.as_str())).collect();
            self.marked.retain(|p| shown.contains(p.as_str()));
        }
    }

    /// Esc, the ✕ or another folder: the filter closes, and its folder shows everything again.
    pub(crate) fn close_filter(&mut self) {
        let Some(f) = self.names.filter.take() else { return };
        log!("filter closed");
        if f.base == self.base
            && let Some(full) = f.full
        {
            self.swap_listing(&f.dir, full);
        }
    }

    /// Another folder opens (`set_dir`, before it changes): the jump box closes; the filter
    /// closes, or goes on in `dir` (`FILTER_CLOSES_ON_LEAVE`). F5 opens the same folder: it stays.
    pub(crate) fn leave_names(&mut self, dir: &str) {
        self.names.jump = None;
        let Some(f) = &self.names.filter else { return };
        if f.dir == dir && f.base == self.base {
            return;
        }
        let text = f.text.clone();
        self.close_filter();
        if !name_match::FILTER_CLOSES_ON_LEAVE {
            let full = match self.listings.get(dir) {
                Some(Ok(l)) => Some(l.clone()),
                _ => None,
            };
            self.names.filter = Some(Filter { text, dir: dir.to_string(), base: self.base.clone(), full, focus: false });
        }
    }

    /// After `set_dir`: a filter that went on into the new folder (`FILTER_CLOSES_ON_LEAVE` off)
    /// filters its listing already read.
    pub(crate) fn filter_entered(&mut self) {
        if !name_match::FILTER_CLOSES_ON_LEAVE {
            self.apply_filter();
        }
    }

    /// A listing read (`on_listed`): of the folder filtered, it is kept whole and filtered.
    pub(crate) fn filter_arrived(&mut self, dir: &str, l: &mut Listing) {
        let Some(f) = &mut self.names.filter else { return };
        if f.dir != dir || f.base != self.base {
            return;
        }
        let whole = std::mem::take(l);
        *l = name_match::filtered(&whole, &f.text);
        f.full = Some(whole);
    }

    /// Items deleted or moved away from `dir` (`remove_items`): out of the listing whole too,
    /// or they came back when the filter closed.
    pub(crate) fn filter_removed(&mut self, dir: &str, gone: &HashSet<&str>) {
        let Some(f) = &mut self.names.filter else { return };
        if f.dir != dir {
            return;
        }
        if let Some(full) = &mut f.full {
            full.dirs.retain(|d| !gone.contains(d.as_str()));
            full.files.retain(|x| !gone.contains(x.path.as_str()));
            full.kinds = Default::default();
        }
    }

    /// A file renamed (`renamed`): under its new name in the listing whole too.
    pub(crate) fn filter_renamed(&mut self, old: &str, new: &str) {
        let Some(full) = self.names.filter.as_mut().and_then(|f| f.full.as_mut()) else { return };
        if let Some(file) = full.files.iter_mut().find(|f| f.path == old) {
            file.path = new.to_string();
            full.kinds = Default::default();
        }
    }

    /// The open folder with the files the filter hides, if it is read.
    pub(crate) fn whole_listing(&self) -> Option<&Listing> {
        let whole = self.names.filter.as_ref().filter(|f| f.dir == self.dir && f.base == self.base).and_then(|f| f.full.as_ref());
        whole.or_else(|| self.listings.get(&self.dir)?.as_ref().ok())
    }

    /// Another order (`set_sort`): the listing whole too.
    pub(crate) fn filter_sorted(&mut self) {
        let Some(mut f) = self.names.filter.take() else { return };
        if let Some(full) = &mut f.full {
            self.put_in_order(&f.dir, full);
        }
        self.names.filter = Some(f);
    }

    /// Ctrl+I on the grid: the filter, or back to its field. Not in the viewer or under a window.
    pub(crate) fn filter_keys(&mut self, ctx: &egui::Context) {
        if self.viewing.is_some() || ctx.memory(|m| m.top_modal_layer()).is_some() {
            return;
        }
        let ours = ctx.memory(|m| m.focused()) == Some(field_id());
        if (ours || !ctx.egui_wants_keyboard_input()) && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::I)) {
            self.open_filter();
        }
    }

    /// The filter's field above the grid: what it lets through, as you type. Enter or ↓ give the
    /// keyboard back to the grid with the filter on (Dolphin); Esc or the ✕ close it.
    pub(crate) fn filter_bar(&mut self, ui: &mut egui::Ui) {
        let i18n = &self.i18n;
        let Some(f) = &mut self.names.filter else { return };
        let (mut changed, mut close, mut to_grid) = (false, false, false);
        ui.horizontal(|ui| {
            // Off the grid's border, as the cells are (Piero, P2 of 30/11).
            ui.add_space(6.0);
            let label = ui.label(i18n.t("filter-label"));
            let field = egui::TextEdit::singleline(&mut f.text).id(field_id()).hint_text(i18n.t("filter-hint")).desired_width(260.0);
            let r = ui.add(field).labelled_by(label.id);
            if std::mem::take(&mut f.focus) {
                r.request_focus();
            }
            changed = r.changed();
            let (enter, down, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Escape)));
            if r.lost_focus() && esc {
                close = true;
            } else if (r.has_focus() && down) || (r.lost_focus() && enter) {
                to_grid = true;
                r.surrender_focus();
                // Enter only gives the keyboard back: it does not open the item selected too.
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            }
            close |= ui.add(crate::icons::small(ui, crate::icons::Line::Close)).on_hover_text(i18n.t("filter-close")).clicked();
        });
        if close {
            self.close_filter();
        } else if changed {
            self.apply_filter();
        }
        if close || to_grid {
            self.focus = Focus::Grid;
        }
    }

    /// The names of the grid's items, folders then files, in its order.
    fn item_names(&self) -> Vec<&str> {
        let Some(Ok(l)) = self.listings.get(&self.dir) else { return Vec::new() };
        l.dirs.iter().map(|d| source::name(d)).chain(l.files.iter().map(|f| source::name(&f.path))).collect()
    }

    /// The item `i` selected by the jump, alone, and shown.
    fn jump_select(&mut self, i: usize) {
        (self.selected, self.cursor, self.up_selected, self.anchor) = (i, true, false, i);
        self.marked.clear();
        self.scroll_to_selected = true;
    }

    /// The jump goes to `found`, or says nothing matched.
    fn jump_land(&mut self, found: Option<usize>) {
        if let Some(i) = found {
            self.jump_select(i);
        }
        if let Some(j) = &mut self.names.jump {
            j.missed = found.is_none();
        }
    }

    /// Letters typed in the grid (`typed`, at `now`): the jump box opens, or takes them, and the
    /// selection goes to the first name that starts so. A space does not open it.
    fn jump_typed(&mut self, typed: &str, now: f64) {
        let fresh = self.names.jump.is_none();
        let typed = if fresh { typed.trim_start() } else { typed };
        if typed.is_empty() {
            return;
        }
        let mut j = self.names.jump.take().unwrap_or_default();
        j.text.push_str(typed);
        j.last = now;
        let found = name_match::jump_to(&self.item_names(), &j.text, self.cursor.then_some(self.selected), fresh);
        self.names.jump = Some(j);
        self.jump_land(found);
    }

    /// ↓ and ↑ with the box open: the next and the previous name that matches, round the end.
    fn jump_step(&mut self, back: bool, now: f64) {
        let Some(j) = &mut self.names.jump else { return };
        j.last = now;
        let pattern = Pattern::jump(&j.text);
        let names = self.item_names();
        let n = names.len().max(1);
        let from = match (self.cursor.then_some(self.selected), back) {
            (Some(s), false) => s + 1,
            (Some(s), true) => s + n - 1,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        let found = name_match::find(&names, &pattern, from, back);
        self.jump_land(found);
    }

    /// Backspace with the box open: the last letter taken back; the box closes when empty.
    fn jump_back(&mut self, now: f64) {
        let Some(j) = &mut self.names.jump else { return };
        j.text.pop();
        j.last = now;
        if j.text.is_empty() {
            self.names.jump = None;
            return;
        }
        let text = j.text.clone();
        let found = name_match::jump_to(&self.item_names(), &text, self.cursor.then_some(self.selected), false);
        self.jump_land(found);
    }

    /// The keys of the jump and the filter, before the grid's (`grid_keys`, with the grid's
    /// keyboard): letters; with the box open ↓ ↑, Backspace and Esc are its own and Enter closes it;
    /// without it, Esc closes the filter. The box closes after `JUMP_SECS` or with a click.
    pub(crate) fn name_keys(&mut self, ctx: &egui::Context) {
        let (now, pressed) = ctx.input(|i| (i.time, i.pointer.any_pressed()));
        if pressed || self.names.jump.as_ref().is_some_and(|j| j.expired(now)) {
            self.names.jump = None;
        }
        let typed: String = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.as_str()) } else { None }).collect());
        if !typed.is_empty() {
            self.jump_typed(&typed, now);
            // The scroll to the item happens in the next frame: asked now (as the arrows).
            ctx.request_repaint();
        }
        if self.names.jump.is_none() {
            if self.names.filter.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.close_filter();
            }
            return;
        }
        // With Shift, Ctrl or Alt at the press they are the grid's.
        let plain = |i: &mut egui::InputState, key| crate::viewer::presses(i, key).any(|m| m.is_none()) && i.consume_key(Modifiers::NONE, key);
        let (down, up, back, esc, enter) =
            ctx.input_mut(|i| (plain(i, Key::ArrowDown), plain(i, Key::ArrowUp), plain(i, Key::Backspace), plain(i, Key::Escape), i.key_pressed(Key::Enter)));
        if down || up {
            self.jump_step(up, now);
        }
        if back {
            self.jump_back(now);
        }
        if down || up || back {
            ctx.request_repaint();
        }
        if esc || enter {
            self.names.jump = None;
        }
        if let Some(j) = &self.names.jump {
            ctx.request_repaint_after_secs((name_match::JUMP_SECS - (now - j.last)) as f32 + 0.05);
        }
    }

    /// The box of the jump, at the bottom left of the grid (`rect`): "Go to:" and the text typed,
    /// red when no name starts so.
    pub(crate) fn jump_box(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        // The pause is checked here too: the box is drawn before the keys of the grid
        // (`name_keys`), and a frame that only found it over would leave it on screen.
        let now = ctx.input(|i| i.time);
        if self.focus != Focus::Grid || self.names.jump.as_ref().is_some_and(|j| j.expired(now)) {
            self.names.jump = None;
        }
        let Some(j) = &self.names.jump else { return };
        let at = rect.left_bottom() + egui::vec2(10.0, -10.0);
        egui::Area::new(egui::Id::unique("jump-box")).order(egui::Order::Middle).fixed_pos(at).pivot(egui::Align2::LEFT_BOTTOM).interactable(false).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(self.i18n.t("jump-box"));
                    let color = if j.missed { ui.visuals().error_fg_color } else { ui.visuals().strong_text_color() };
                    ui.label(egui::RichText::new(&j.text).strong().color(color));
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Key, Modifiers};

    use crate::Focus;
    use crate::audit_family_1::{Harness, folder, own_folder, own_folder_with};

    /// The app on a folder of `names` (pictures) and `dirs` (folders), the grid with the
    /// keyboard and the first item selected.
    fn grid_on(test: &str, names: &[&str], dirs: &[&str]) -> Harness {
        let dir = folder(test, names);
        for d in dirs {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == names.len() && a.listing_dirs() == dirs.len() && a.listing_pending.is_empty(), "the folder listed");
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, Focus::Grid);
        h.frame(Vec::new());
        h
    }

    fn typed(h: &mut Harness, text: &str) {
        h.frame(vec![egui::Event::Text(text.into())]);
    }

    /// The name of the item selected in the grid.
    fn selected(h: &Harness) -> String {
        h.app.item_names().get(h.app.selected).map(|s| s.to_string()).unwrap_or_default()
    }

    fn shown(h: &Harness) -> Vec<String> {
        h.app.item_names().iter().map(|s| s.to_string()).collect()
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn letters_jump_to_the_name() {
        if own_folder("name_find::tests::letters_jump_to_the_name") {
            return;
        }
        let mut h = grid_on("jump-letters", &["apple.png", "peach.png", "pear.png", "Perché.png", "plum.png"], &["photos"]);
        let dir = h.app.dir.clone();
        assert_eq!(selected(&h), "photos");
        // The first letter goes on from the item after the selected one.
        typed(&mut h, "p");
        assert_eq!(selected(&h), "peach.png");
        assert_eq!(h.app.names.jump.as_ref().map(|j| j.text.as_str()), Some("p"), "the box shows the letters");
        typed(&mut h, "l");
        assert_eq!(selected(&h), "plum.png");
        // ↓ and ↑: the next and the previous name that matches, round the end.
        typed(&mut h, "*");
        h.key(Key::Backspace);
        h.key(Key::Backspace);
        assert_eq!(selected(&h), "plum.png", "Backspace takes back a letter, the selection stays on a name that matches");
        h.key(Key::ArrowDown);
        assert_eq!(selected(&h), "photos", "↓ round the end of the folder");
        h.key(Key::ArrowDown);
        assert_eq!(selected(&h), "peach.png");
        h.key(Key::ArrowUp);
        assert_eq!(selected(&h), "photos");
        assert_eq!(h.app.dir, dir, "Backspace with the box open does not go up");
        // Accents and case do not count; `*` is any run of letters.
        h.key(Key::Backspace);
        assert!(h.app.names.jump.is_none(), "the box closes when empty");
        typed(&mut h, "PERCHE");
        assert_eq!(selected(&h), "Perché.png");
        h.key(Key::Escape);
        assert!(h.app.names.jump.is_none(), "Esc closes the box");
        assert_eq!(selected(&h), "Perché.png", "Esc leaves the selection where it is");
        typed(&mut h, "*um");
        assert_eq!(selected(&h), "plum.png");
        // Nothing matches: the box says so, the selection does not move.
        typed(&mut h, "x");
        assert!(h.app.names.jump.as_ref().is_some_and(|j| j.missed));
        assert_eq!(selected(&h), "plum.png");
        // After the pause the box closes, and a letter starts again.
        h.app.names.jump.as_mut().unwrap().last -= crate::name_match::JUMP_SECS + 1.0;
        // Piero, P1 of 30/11: the box stayed on screen until a key (Alt) made another frame,
        // since the box was drawn before the keys found the pause over.
        h.keep_painted = true;
        h.frame(Vec::new());
        assert!(h.app.names.jump.is_none(), "the box closes after the pause");
        let go_to = h.app.i18n.t("jump-box");
        assert!(!h.painted.iter().any(|(t, _)| t.contains(go_to.trim_end_matches(':').trim())), "the box still drawn after the pause: {:?}", h.painted);
        h.keep_painted = false;
        // A space alone does not open it; the same letter twice goes on.
        typed(&mut h, " ");
        assert!(h.app.names.jump.is_none(), "a space opened the box");
        typed(&mut h, "a");
        assert_eq!(selected(&h), "apple.png");
        h.key(Key::Escape);
        typed(&mut h, "pp");
        assert_eq!(selected(&h), "peach.png", "the same letter again: the next one starting with it");
        h.key(Key::Escape);
        // Enter opens the item selected and closes the box.
        typed(&mut h, "ph");
        assert_eq!(selected(&h), "photos");
        h.key(Key::Enter);
        assert!(h.app.names.jump.is_none());
        assert!(h.app.dir.ends_with("photos/"), "Enter opened the folder: {:?}", h.app.dir);
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn letters_reach_only_the_grid() {
        if own_folder("name_find::tests::letters_reach_only_the_grid") {
            return;
        }
        let mut h = grid_on("jump-only-grid", &["a.png", "b.png"], &[]);
        h.app.focus = Focus::Tree;
        typed(&mut h, "b");
        assert!(h.app.names.jump.is_none(), "letters reached the grid from the folders on the left");
        h.app.focus = Focus::Grid;
        h.app.viewing = Some(0);
        h.frame(Vec::new());
        typed(&mut h, "b");
        assert!(h.app.names.jump.is_none(), "letters reached the grid from the viewer");
        assert_eq!(h.app.viewing, Some(0));
        h.key_with(Key::I, Modifiers::COMMAND);
        assert!(h.app.names.filter.is_none(), "Ctrl+I opened the filter in the viewer");
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_filter_shows_only_what_matches() {
        if own_folder("name_find::tests::the_filter_shows_only_what_matches") {
            return;
        }
        let mut h = grid_on("filter-names", &["Al mare.png", "mare 2.png", "monti.png", "x.png"], &["Mare 2024", "sea"]);
        let monti = h.app.files().iter().find(|f| f.path.ends_with("monti.png")).unwrap().path.clone();
        h.app.marked.insert(monti.clone());
        h.key_with(Key::I, Modifiers::COMMAND);
        assert!(h.app.names.filter.is_some(), "Ctrl+I");
        h.frame(Vec::new());
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(super::field_id()), "the field has the keyboard");
        typed(&mut h, "mare");
        assert_eq!(shown(&h), ["Mare 2024", "Al mare.png", "mare 2.png"]);
        assert!(!h.app.marked.contains(&monti), "a file hidden is no longer marked");
        assert!(h.app.filter_on().is_some_and(|f| f.total() == Some(6)));
        // Enter gives the keyboard back to the grid; the filter stays, the letters jump among
        // what it shows; Ctrl+A marks only that.
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(!h.ctx.egui_wants_keyboard_input(), "the field kept the keyboard");
        assert_eq!(shown(&h).len(), 3);
        typed(&mut h, "m");
        assert_eq!(selected(&h), "mare 2.png");
        h.key(Key::Escape);
        assert!(h.app.names.filter.is_some(), "the first Esc closes the box of the letters only");
        h.app.select_all();
        assert_eq!(h.app.marked.len(), 3, "Ctrl+A with the filter on");
        // A pattern with `*`: the whole name.
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        h.ctx.memory_mut(|m| m.request_focus(super::field_id()));
        h.app.names.filter.as_mut().unwrap().text.clear();
        typed(&mut h, "*2*");
        assert_eq!(shown(&h), ["Mare 2024", "mare 2.png"]);
        // Esc in the field closes the filter: everything again.
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.names.filter.is_none(), "Esc in the field");
        assert_eq!(shown(&h).len(), 6);
        // Esc from the grid closes it too.
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        typed(&mut h, "monti");
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert_eq!(shown(&h), ["monti.png"]);
        h.key(Key::Escape);
        assert!(h.app.names.filter.is_none(), "Esc in the grid");
        assert_eq!(shown(&h).len(), 6);
    }

    /// The guide (Options > Diagnostics): what you type in a field is never written to the log,
    /// only how many characters. The filter's field too: its lines count the letters typed. The
    /// log is read from the environment once per process, so the test runs in a child of its own
    /// with `EYECANSEE_LOG` naming a file outside the child's folder, read here afterwards.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_filter_logs_how_many_characters_not_the_text() {
        const NAME: &str = "name_find::tests::the_filter_logs_how_many_characters_not_the_text";
        let log = std::env::temp_dir().join(format!("eyecansee-filter-log-{}.log", std::process::id()));
        let parent = std::env::var_os("AUDIT_ENV").is_none();
        if parent {
            let _ = std::fs::remove_file(&log);
        }
        if own_folder_with(NAME, &[("EYECANSEE_LOG", log.as_os_str())]) {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            let _ = std::fs::remove_file(&log);
            assert!(text.contains("filter opened"), "the child wrote no log:\n{text}");
            assert!(!text.contains("zq7kx"), "the text typed in the filter is in the log:\n{text}");
            assert!(text.contains("filter 6 characters"), "the log does not count the characters:\n{text}");
            return;
        }
        let mut h = grid_on("filter-log", &["sea.png", "hill.png"], &[]);
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        typed(&mut h, "zq7kxé");
        assert!(shown(&h).is_empty(), "the filter worked on the folder");
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_filter_and_the_folder() {
        if own_folder("name_find::tests::the_filter_and_the_folder") {
            return;
        }
        let mut h = grid_on("filter-folder", &["a1.png", "a2.png", "b.png"], &["sub"]);
        let dir = h.app.dir.clone();
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        typed(&mut h, "a");
        assert_eq!(shown(&h), ["a1.png", "a2.png"]);
        // F5 keeps it, on the folder read again.
        h.app.refresh();
        h.until(|a| a.listing_pending.is_empty() && !a.files().is_empty(), "the folder read again");
        assert_eq!(shown(&h), ["a1.png", "a2.png"], "F5");
        // A file deleted with the filter on does not come back when it closes.
        let a2 = h.app.files()[1].path.clone();
        std::fs::remove_file(crate::audit_family_1::guard().join("filter-folder").join("a2.png")).unwrap();
        h.app.remove_item(&a2, false);
        assert_eq!(shown(&h), ["a1.png"]);
        h.app.close_filter();
        assert_eq!(shown(&h), ["sub", "a1.png", "b.png"]);
        // Another folder closes it; back in this one, everything shows.
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        typed(&mut h, "b.p");
        assert_eq!(shown(&h), ["b.png"]);
        h.app.set_dir(format!("{dir}sub/"));
        assert_eq!(h.app.names.filter.is_none(), crate::name_match::FILTER_CLOSES_ON_LEAVE);
        h.app.set_dir(dir);
        h.until(|a| a.listing_pending.is_empty() && !a.files().is_empty(), "back in the folder");
        assert_eq!(shown(&h), ["sub", "a1.png", "b.png"]);
    }

    /// Audit 6/12 F.1: Rename and New folder looked at the names the filter lets through: a name
    /// hidden by it was free, the window did not say it is taken (Rename then failed with an
    /// error, New folder proposed a name taken). The names hidden count as without the filter.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn names_hidden_by_the_filter_are_taken() {
        if own_folder("name_find::tests::names_hidden_by_the_filter_are_taken") {
            return;
        }
        let mut h = grid_on("filter-taken", &["mare.jpg", "mare.png"], &[]);
        let new_folder = h.app.i18n.t("new-folder-name");
        std::fs::create_dir(crate::audit_family_1::guard().join("filter-taken").join(&new_folder)).unwrap();
        h.app.refresh();
        h.until(|a| a.listing_dirs() == 1 && a.listing_pending.is_empty(), "the folder read again");
        h.key_with(Key::I, Modifiers::COMMAND);
        h.frame(Vec::new());
        typed(&mut h, "png");
        assert_eq!(shown(&h), ["mare.png"], "the filter on");
        let (dir, taken) = (h.app.dir.clone(), Some(h.app.i18n.t("rename-taken")));
        assert_eq!(h.app.name_problem(&dir, "mare.jpg", Some("mare.png")), taken, "Rename: a file hidden by the filter");
        assert_eq!(h.app.name_problem(&dir, &new_folder, None), taken, "New folder: a folder hidden by the filter");
        h.app.ask_new_folder(None);
        let proposed = h.app.new_folder.as_ref().map(|(name, _, _)| name.clone());
        assert_eq!(proposed, Some(format!("{new_folder} (2)")), "New folder proposed the name of a folder hidden by the filter");
    }

    /// #434: Rename to the name of another item with other capitals ("B.JPG" where "b.jpg" is)
    /// said nothing; where capitals do not count (Windows, FAT, a phone, a server of Windows) the
    /// other file could be lost. Such a name is taken, for New folder too, until the place says
    /// it tells capitals apart; then (a temporary folder of Linux) both names stay possible
    /// (Piero, 11/12). The capitals of the item itself always change.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn names_with_other_capitals_are_taken() {
        if own_folder("name_find::tests::names_with_other_capitals_are_taken") {
            return;
        }
        let mut h = grid_on("capitals-taken", &["a.jpg", "b.jpg"], &["Album"]);
        let (dir, taken) = (h.app.dir.clone(), Some(h.app.i18n.t("rename-taken")));
        assert_eq!(h.app.name_problem(&dir, "B.JPG", Some("a.jpg")), taken, "Rename: another file's name with other capitals, not known yet");
        assert_eq!(h.app.name_problem(&dir, "album", Some("a.jpg")), taken, "Rename: a folder's name with other capitals, not known yet");
        assert_eq!(h.app.name_problem(&dir, "ALBUM", None), taken, "New folder: a folder's name with other capitals, not known yet");
        assert_eq!(h.app.name_problem(&dir, "A.JPG", Some("a.jpg")), None, "the capitals of the item itself");
        assert_eq!(h.app.name_problem(&dir, "a.jpg", Some("a.jpg")), None, "the same name");
        h.app.ask_folds(&h.ctx.clone(), &dir, false);
        h.until(|a| a.names.folds.known(&a.base, &a.dir), "the disk asked");
        let other = taken.clone().filter(|_| cfg!(windows));
        assert_eq!(h.app.name_problem(&dir, "B.JPG", Some("a.jpg")), other, "Rename, the disk asked");
        assert_eq!(h.app.name_problem(&dir, "ALBUM", None), other, "New folder, the disk asked");
        assert_eq!(h.app.name_problem(&dir, "b.jpg", Some("a.jpg")), taken, "the very name");
        assert_eq!(h.app.name_problem(&dir, "A.JPG", Some("a.jpg")), None, "the capitals of the item itself");
        // An answer of before (here "one name", given for the folder when it was empty, say) is
        // asked again when Rename opens.
        let base = h.app.base.clone();
        h.app.names.folds.set(&base, &dir, true);
        h.app.ask_rename(Some(format!("{dir}a.jpg")));
        h.frame(Vec::new());
        h.until(|a| a.names.folds.known(&a.base, &a.dir), "the disk asked again");
        assert_eq!(h.app.name_problem(&dir, "B.JPG", Some("a.jpg")), None, "an answer of before kept");
        h.app.rename = None;
    }

    /// Piero 11/12 (#435): `.EyeCanSee-trash` is the name of EyeCanSee's trash folder on phones,
    /// servers and sticks: a folder of the user's with that name was taken for the trash, and
    /// emptying the trash lost its files. Rename and New folder refuse it, as a name that is not
    /// valid, also with other capitals where they do not count or until the place says; where
    /// the place tells capitals apart (a temporary folder of Linux), only the very name.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_trash_name_is_not_valid() {
        use crate::trash::TRASH_DIR;
        if own_folder("name_find::tests::the_trash_name_is_not_valid") {
            return;
        }
        let h = grid_on("trash-name", &["a.jpg"], &["Album"]);
        let (dir, bad) = (h.app.dir.clone(), Some(h.app.i18n.t("rename-bad")));
        let others = [".eyecansee-trash", ".EYECANSEE-TRASH", ".EyeCanSee-Trash"];
        for name in [TRASH_DIR].into_iter().chain(others) {
            assert_eq!(h.app.name_problem(&dir, name, Some("a.jpg")), bad, "Rename of a file: {name:?}, not known yet");
            assert_eq!(h.app.name_problem(&dir, name, Some("Album")), bad, "Rename of a folder: {name:?}, not known yet");
            assert_eq!(h.app.name_problem(&dir, name, None), bad, "New folder: {name:?}, not known yet");
        }
        let base = h.app.base.clone();
        h.app.names.folds.set(&base, &dir, false);
        assert_eq!(h.app.name_problem(&dir, TRASH_DIR, Some("a.jpg")), bad, "the very name, capitals told apart");
        assert_eq!(h.app.name_problem(&dir, TRASH_DIR, None), bad, "the very name, capitals told apart");
        for name in others {
            assert_eq!(h.app.name_problem(&dir, name, Some("a.jpg")), None, "{name:?}, capitals told apart");
            assert_eq!(h.app.name_problem(&dir, name, None), None, "{name:?}, capitals told apart");
        }
        for name in [".EyeCanSee-trash2", "EyeCanSee-trash", ".EyeCanSee"] {
            assert_eq!(h.app.name_problem(&dir, name, None), None, "{name:?}");
        }
    }
}
