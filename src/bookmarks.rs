//! Bookmarks, as the "Directory hotlist" of Total Commander (issue #25): places to go back to with
//! one click. The star next to the address bar adds; the drop-down beside it, the Bookmarks menu,
//! the block at the top of the left panel (`bookmark_panel`, #351) or Ctrl+Shift+D choose (Ctrl+D is Find duplicates). A bookmark is any address the address bar opens (a folder, a
//! disk, a phone's folder, a server's folder, an image), kept as the bar shows it (never with a
//! password) in `settings.json`, and opened as if typed there. One that cannot be opened (a
//! folder gone, a disk or phone not connected) is said so in a message, never removed.

use std::path::PathBuf;

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::actions::Act;
use crate::browser::MenuItem;
use crate::devices::{self, Device};
use crate::icons::{self, Line};
use crate::App;
use crate::confirm::FollowArea;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(default)]
pub struct Bookmark {
    /// As the menu shows it ("" = the address).
    pub name: String,
    /// As the address bar shows it.
    pub address: String,
}

impl Bookmark {
    pub fn label(&self) -> &str {
        if self.name.trim().is_empty() { &self.address } else { self.name.trim() }
    }
}

/// The star button's menu and the Configure window.
#[derive(Default)]
pub(crate) struct State {
    /// Bookmarks > Configure… is open.
    pub(crate) configuring: bool,
    /// The bookmarks as changed in it, put in the settings when it closes: these may be saved at any
    /// time, and an address being typed may hold a password (audit 30/12 N50.1).
    list: Option<Vec<Bookmark>>,
    /// The row of the Configure window whose name and address are being changed.
    editing: Option<usize>,
    /// The address of that row before the change, back if the new one is refused (`refused`).
    before: String,
    /// The star button and its menu, to open it from the keyboard.
    menu: Option<(egui::Id, egui::Id)>,
    /// The menu was opened from the keyboard: the button has the focus until it closes.
    keyed: bool,
    /// The bookmark highlighted in the left panel came from the keyboard: scroll to it once (#351).
    pub(crate) scroll_to_row: bool,
}

/// Where the bookmarks are, as their window says it.
pub(crate) fn file() -> String {
    crate::settings::config_path("settings.json").map(crate::win_root::said).unwrap_or_default()
}

/// The same place, with or without the separator at the end.
pub(crate) fn same(a: &str, b: &str) -> bool {
    same_on(cfg!(windows), a, b)
}

/// `same` on Windows (`windows`) or elsewhere. On Windows a place on a network share also written
/// with "/" or in other capitals (`network::share_key`): a bookmark of a share's root saved as
/// `\\nas\photos` is the root shown `\\nas\photos\` (since 9/12).
fn same_on(windows: bool, a: &str, b: &str) -> bool {
    let share = || crate::network::share_key(a).is_some_and(|k| crate::network::share_key(b) == Some(k));
    a.trim_end_matches(['/', '\\']) == b.trim_end_matches(['/', '\\']) || (windows && share())
}

/// Where the place is among the bookmarks, with or without the separator at the end.
pub(crate) fn position(list: &[Bookmark], address: &str) -> Option<usize> {
    list.iter().position(|b| same(&b.address, address))
}

/// Adds a bookmark at the end; `false` (and nothing added) when the place is already there.
pub(crate) fn add(list: &mut Vec<Bookmark>, name: &str, address: &str) -> bool {
    if position(list, address).is_some() {
        return false;
    }
    list.push(Bookmark { name: name.to_string(), address: address.to_string() });
    true
}

/// Moves the bookmark at `i` one place up or down; `false` at the ends.
pub(crate) fn shift(list: &mut [Bookmark], i: usize, up: bool) -> bool {
    let to = if up { i.checked_sub(1) } else { i.checked_add(1) };
    match to.filter(|&j| j < list.len() && i < list.len()) {
        Some(j) => {
            list.swap(i, j);
            true
        }
        None => false,
    }
}

/// The name a new bookmark gets: the device's name for the top of a disk or phone, otherwise
/// the last part of the address ("Camera", "beach.jpg"); the address itself for "/".
pub(crate) fn default_name(address: &str, devices: &[Device]) -> String {
    if let Some(d) = devices.iter().find(|d| !d.path.is_empty() && same(&d.path, address)) {
        return d.name.clone();
    }
    let last = address.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    // In a server's or a phone's address a "%" may be written "%25" (`navigation::shown`).
    if last.is_empty() { address.to_string() } else if address.contains("://") { crate::source::decode(last) } else { last.to_string() }
}

/// Why a bookmark cannot be opened now (Fluent id): a phone that is not connected, a place on
/// this computer that does not exist (deleted, or on a disk that is not connected). `None` when it
/// looks fine, and for servers and shares of the network, which say what is wrong only once opened: a
/// share that does not answer, asked here, held the window (audit 30/12, E.9).
pub(crate) fn missing(address: &str, devices: &[Device]) -> Option<&'static str> {
    if devices::phone_missing(address, devices) {
        return Some("bm-missing-phone");
    }
    // As `source::open`: one-letter schemes are Windows drives.
    let path = match url::Url::parse(address).ok().filter(|u| u.scheme().len() > 1) {
        None => PathBuf::from(address),
        Some(u) if u.scheme() == "file" => u.to_file_path().ok()?,
        Some(_) => return None,
    };
    // Nor what may be one: a letter not seen yet in this run on Windows, an automount not mounted yet.
    if crate::share_wait::network_address(address) || !crate::win_root::seen_here(&path) || devices::not_mounted_yet(&path) {
        return None;
    }
    (!path.exists()).then_some("bm-missing-place")
}

impl App {
    /// The address of what is open: the image in the viewer, otherwise the folder.
    pub(crate) fn here(&self) -> String {
        match self.viewing.and_then(|i| self.files().get(i)) {
            Some(f) => self.display(&f.path),
            None => self.display(&self.dir),
        }
    }

    /// The address of a folder of the source (`path`, from a right-click menu), or of what is
    /// open (`None`).
    fn place(&self, path: Option<&str>) -> String {
        path.map_or_else(|| self.here(), |p| self.display(p))
    }

    /// The item of a folder's right-click menu, in the grid and in the left panel (issue #111),
    /// as the star: it adds the folder without opening it, or takes it away when it is a bookmark
    /// already. One folder at a time, as Rename and the file managers: with several marked it is
    /// greyed out.
    pub(crate) fn bookmark_entry(&self, path: &str, several: bool) -> MenuItem {
        let t = |id| self.i18n.t(id);
        let path = Some(path.to_string());
        Some(if several {
            (t("bm-star-folder"), String::new(), Act::Off(t("bm-one-only")))
        } else if position(&self.settings.bookmarks, &self.place(path.as_deref())).is_some() {
            (t("bm-remove"), String::new(), Act::RemoveBookmark(path))
        } else {
            (t("bm-star-folder"), String::new(), Act::AddBookmark(path))
        })
    }

    /// The items of the drop-down next to the star and of the Bookmarks menu: the bookmarks by
    /// name (the address on hover), then Add (in the menu only: the star adds) and Configure. The
    /// one chosen.
    pub(crate) fn bookmark_items(&self, ui: &mut egui::Ui, with_add: bool) -> Option<Act> {
        let t = |id| self.i18n.t(id);
        let mut chosen = None;
        let list = &self.settings.bookmarks;
        if list.is_empty() {
            ui.weak(t("bm-empty"));
        }
        for (i, b) in list.iter().enumerate() {
            let r = ui.add(icons::menu_item(ui, None, b.label().to_string(), String::new())).on_hover_text(&b.address);
            if crate::browser::chosen(&r) {
                chosen = Some(Act::Bookmark(i));
            }
        }
        ui.separator();
        if with_add {
            let have = self.here_kept();
            let add = t(if self.viewing.is_some() { "bm-add-image" } else { "bm-add-folder" });
            let r = ui.add_enabled(self.loader.is_some() && !have, icons::menu_item(ui, None, add, String::new()));
            if crate::browser::chosen(&crate::menu::keys_ui::greyed(r, t(if have { "bm-already" } else { "tb-off-no-folder" }))) {
                chosen = Some(Act::AddBookmark(None));
            }
        }
        if crate::browser::chosen(&ui.add(icons::menu_item(ui, None, t("bm-configure"), String::new()))) {
            chosen = Some(Act::Bookmarks);
        }
        chosen
    }

    /// The place shown is among the bookmarks.
    pub(crate) fn here_kept(&self) -> bool {
        position(&self.settings.bookmarks, &self.here()).is_some()
    }

    /// The star's name (Fluent id): what a click does.
    pub(crate) fn star_label(&self) -> &'static str {
        if self.here_kept() {
            "bm-remove"
        } else if self.viewing.is_some() {
            "bm-star-image"
        } else {
            "bm-star-folder"
        }
    }

    /// Next to the address bar, as in Total Commander: the star adds the place shown, lit when it
    /// is a bookmark already, and then takes it away, as in the browsers; the drop-down beside it
    /// chooses one. Without the star (`star` false) when it is in the "More" menu of a narrow
    /// window.
    pub(crate) fn bookmark_button(&mut self, ui: &mut egui::Ui, star: bool) {
        let have = self.here_kept();
        if star && ui.add_enabled(self.loader.is_some(), icons::toggle(ui, have, if have { Line::StarFilled } else { Line::Star })).on_hover_text(self.i18n.t(self.star_label())).clicked() {
            self.act = Some(if have { Act::RemoveBookmark(None) } else { Act::AddBookmark(None) });
        }
        let (r, inner) = egui::containers::menu::MenuButton::from_button(menu_button(ui)).ui(ui, |ui| self.bookmark_items(ui, false));
        let menu = egui::Popup::default_response_id(&r);
        self.bookmarks.menu = Some((r.id, menu));
        // Opened with the keys: once closed, the keys go back to the grid.
        if self.bookmarks.keyed && !egui::Popup::is_id_open(ui.ctx(), menu) {
            self.bookmarks.keyed = false;
            r.surrender_focus();
        }
        r.on_hover_text(format!("{} ({})", self.i18n.t("bm-title"), self.i18n.t("key-bookmarks")));
        if let Some(a) = inner.and_then(|i| i.inner) {
            self.act = Some(a);
        }
    }

    /// Ctrl+Shift+D: the star menu, with the focus on its button (Down enters the menu, Enter
    /// chooses). Before Ctrl+D is read, which would take it too. Not in the viewer at full
    /// screen, which has no toolbar.
    pub(crate) fn bookmark_keys(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::D));
        let bare = self.viewing.is_some() && crate::viewer::full_screen(ctx);
        if pressed && !bare && !ctx.egui_wants_keyboard_input()
            && let Some((button, menu)) = self.bookmarks.menu
        {
            egui::Popup::open_id(ctx, menu);
            ctx.memory_mut(|m| m.request_focus(button));
            self.bookmarks.keyed = true;
        }
    }

    /// The items of the menus: open, add, remove, Configure….
    pub(crate) fn bookmark_act(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::Bookmark(i) => self.open_bookmark(ctx, i),
            Act::AddBookmark(path) => self.add_bookmark(ctx, path.as_deref()),
            Act::RemoveBookmark(path) => self.remove_bookmark(ctx, path.as_deref()),
            Act::RemoveBookmarkAt(i) => self.remove_bookmark_at(ctx, i),
            Act::Bookmarks => self.bookmarks.configuring = true,
            _ => {}
        }
    }

    /// Opens a bookmark as the address bar would. A place that is gone or a device that is not
    /// connected is said in a message, and the bookmark stays.
    pub(crate) fn open_bookmark(&mut self, ctx: &egui::Context, i: usize) {
        let Some(b) = self.settings.bookmarks.get(i).cloned() else { return };
        // Its share comes back to the Network block if removed (R4 of 9/12), also after a
        // question first.
        self.choose_share(&b.address);
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Bookmark(i)) {
            return;
        }
        // A folder of a share seen before is not looked at on the window's thread (Piero, 9/12).
        let gone = match self.seen_place(&b.address) {
            Some(s) => self.bookmark_gone(ctx, &b, &s),
            None => missing(&b.address, &self.devices),
        };
        if let Some(id) = gone {
            return self.tell_missing_bookmark(&b, id);
        }
        self.open_source(ctx, &b.address);
    }

    /// The bookmark `b` that cannot be opened, said with the reason `id`; it stays.
    pub(crate) fn tell_missing_bookmark(&mut self, b: &Bookmark, id: &str) {
        log!(told: "bookmark {} cannot be opened: {id}", crate::address_log::for_log(&b.address));
        let md = crate::save_dialogs::md;
        self.tell("bm-missing-title", self.i18n.t_args(id, &[("name", &md(b.label())), ("address", &md(&b.address))]));
    }

    /// "+ Add current folder" (in the viewer "+ Add this image"), or the folder `path` of a
    /// right-click menu, with the name of its last part; the status bar says so for a while.
    pub(crate) fn add_bookmark(&mut self, ctx: &egui::Context, path: Option<&str>) {
        if self.loader.is_none() {
            return;
        }
        let address = self.place(path);
        let name = default_name(&address, &self.devices);
        if add(&mut self.settings.bookmarks, &name, &address) {
            log!("bookmark added: {address:?}");
            self.settings.save();
            self.status.status_note = Some(self.i18n.t_args("bm-added", &[("name", &name)]));
            self.status.note_until = Some(ctx.input(|i| i.time) + 6.0);
        }
    }

    /// The lit star clicked (or "Remove from the bookmarks" on the folder `path` of a right-click
    /// menu): the place is no longer a bookmark; the status bar says so.
    fn remove_bookmark(&mut self, ctx: &egui::Context, path: Option<&str>) {
        if let Some(i) = position(&self.settings.bookmarks, &self.place(path)) {
            self.remove_bookmark_at(ctx, i);
        }
    }

    /// The bookmark at `i` is no longer one (also from the left panel, #351); the status bar
    /// says so.
    fn remove_bookmark_at(&mut self, ctx: &egui::Context, i: usize) {
        if i >= self.settings.bookmarks.len() {
            return;
        }
        let gone = self.settings.bookmarks.remove(i);
        log!(told: "bookmark removed: {}", crate::address_log::for_log(&gone.address));
        self.settings.save();
        self.status.status_note = Some(self.i18n.t_args("bm-removed", &[("name", gone.label())]));
        self.status.note_until = Some(ctx.input(|i| i.time) + 6.0);
    }

    /// Bookmarks > Configure…: rename, move up and down, remove. Saved when the window closes
    /// (Close, Enter or Esc).
    pub(crate) fn bookmarks_window(&mut self, ctx: &egui::Context) {
        if !self.bookmarks.configuring {
            return;
        }
        // In a field Esc reaches the window; elsewhere Enter and Esc arrive as `answer`.
        let id = "bookmarks";
        let mut close = crate::confirm::answer(ctx, &mut self.key_answer, id).is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut list = self.bookmarks.list.take().unwrap_or_else(|| self.settings.bookmarks.clone());
        let file = file();
        let mut editing = self.bookmarks.editing;
        let mut before = std::mem::take(&mut self.bookmarks.before);
        egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
            ui.set_width(640.0);
            crate::theme::title(ui, self.i18n.t("bm-title"));
            ui.add_space(8.0);
            self.bookmark_rows(ui, &mut list, &mut editing, &mut before);
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(self.i18n.t_args("bm-file", &[("path", &file)])).weak().small());
                ui.add_space(8.0);
                close |= ui.button(self.i18n.t("srv-close")).clicked();
            });
        });
        (self.bookmarks.list, self.bookmarks.editing, self.bookmarks.before) = (Some(list), editing, before);
        if close {
            self.end_configure();
            self.settings.save();
        }
    }

    /// Configure… is over, closed or with EyeCanSee: its list is the settings', still to be saved.
    pub(crate) fn end_configure(&mut self) {
        let State { list, editing, before, configuring, .. } = &mut self.bookmarks;
        *configuring = false;
        let Some(mut list) = list.take() else { return };
        end_change(&mut list, editing, before);
        // The others as they are: read when they were changed.
        for b in &mut list {
            let as_it_is = b.address.clone();
            read_as_typed(b, &as_it_is);
        }
        self.settings.bookmarks = list;
    }

    /// One box per bookmark: its name and address, up, down, change (the pencil: name and address
    /// in fields) and remove.
    fn bookmark_rows(&self, ui: &mut egui::Ui, list: &mut Vec<Bookmark>, editing: &mut Option<usize>, before: &mut String) {
        let t = |id| self.i18n.t(id);
        if list.is_empty() {
            ui.vertical_centered(|ui| ui.label(egui::RichText::new(t("bm-empty-configure")).weak()));
            return;
        }
        let n = list.len();
        let off = editing.and_then(|i| refused(list, i, before));
        let mut done = false;
        // (row, -1 up, 1 down, 0 remove), done after the rows are drawn.
        let mut change = None;
        egui::ScrollArea::vertical().max_height(400.0).auto_shrink([false, true]).show_follow(ui, |ui| {
            for (i, b) in list.iter_mut().enumerate() {
                egui::Frame::group(ui.style()).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if *editing == Some(i) {
                        done = self.bookmark_fields(ui, b, off);
                        return;
                    }
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let buttons = [(true, Line::Delete, "bm-remove", 0), (true, Line::Pen, "bm-edit", 2), (i + 1 < n, Line::Down, "bm-down", 1), (i > 0, Line::ChevronUp, "bm-up", -1)];
                            for (on, icon, tip, what) in buttons {
                                if ui.add_enabled(on, icons::small(ui, icon)).on_hover_text(t(tip)).clicked() {
                                    change = Some((i, what));
                                }
                            }
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.add(egui::Label::new(egui::RichText::new(b.label()).strong().size(15.0)).truncate());
                                crate::theme::one_line(ui, egui::RichText::new(&b.address).weak(), &b.address);
                            });
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });
        if done || change.is_some() {
            end_change(list, editing, before);
        }
        match change {
            Some((i, 0)) => {
                list.remove(i);
            }
            Some((i, 2)) => (*editing, *before) = (Some(i), list[i].address.clone()),
            Some((i, step)) => {
                shift(list, i, step < 0);
            }
            None => {}
        }
    }

    /// The name and the address of a bookmark in fields, and Done: `true` when done (also Enter).
    /// `off`: Done is off, and why (`refused`).
    fn bookmark_fields(&self, ui: &mut egui::Ui, b: &mut Bookmark, off: Option<&str>) -> bool {
        let t = |id| self.i18n.t(id);
        let mut done = false;
        let width = ui.available_width() - 100.0;
        egui::Grid::new("bm-edit").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            let label = ui.label(t("bm-name-hint"));
            let name = ui.add(egui::TextEdit::singleline(&mut b.name).desired_width(width)).labelled_by(label.id);
            ui.end_row();
            let label = ui.label(t("bm-address"));
            let address = ui.add(egui::TextEdit::singleline(&mut b.address).desired_width(width)).labelled_by(label.id);
            ui.end_row();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            done = enter && (name.lost_focus() || address.lost_focus());
        });
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            if let Some(why) = off.filter(|why| !why.is_empty()) {
                ui.label(crate::theme::alert(t(why)));
            }
            done |= ui.add_enabled(off.is_none(), egui::Button::new(t("bm-done"))).clicked();
        });
        done && off.is_none()
    }
}

/// Why the address being changed in the row `i` cannot stay (Fluent id): it is another bookmark's;
/// "" when there is none, which shows by itself (audit 30/12 N50.4). `before`: as it was.
fn refused(list: &[Bookmark], i: usize, before: &str) -> Option<&'static str> {
    let mut b = list.get(i)?.clone();
    read_as_typed(&mut b, before);
    let taken = || list.iter().enumerate().any(|(j, other)| j != i && same(&other.address, &b.address));
    if b.address.is_empty() { Some("") } else { taken().then_some("bm-already") }
}

/// The change of the row `editing` is over: its address read, or the one `before` when it is refused.
fn end_change(list: &mut [Bookmark], editing: &mut Option<usize>, before: &str) {
    let Some(i) = editing.take().filter(|i| *i < list.len()) else { return };
    if refused(list, i, before).is_some() {
        list[i].address = before.to_string();
    }
    read_as_typed(&mut list[i], before);
}

/// The address typed for `b` in place of `before`, as the address bar reads it and as it is kept:
/// without a password.
fn read_as_typed(b: &mut Bookmark, before: &str) {
    b.address = crate::address::typed_to_keep(&crate::navigation::typed_address(&b.address), before);
}

/// The Bookmarks drop-down of the toolbar: its icon and a small arrow (`toolbar::RowParts`).
pub(crate) fn menu_button(ui: &egui::Ui) -> egui::Button<'static> {
    egui::Button::new((icons::line(ui, Line::Bookmark, 18.0), icons::line(ui, Line::Down, 14.0))).min_size(icons::BUTTON)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bookmark being changed in Bookmarks > Configure: Tab goes through its two fields and
    /// Done, each with its name for a screen reader.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_goes_through_the_fields_of_a_bookmark() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("bookmarks::tests::tab_goes_through_the_fields_of_a_bookmark") {
            return;
        }
        let mut h = Harness::new(&folder("bookmark-fields", &["a.png"]));
        h.app.settings.bookmarks = vec![Bookmark { name: "x".into(), address: "/".into() }];
        (h.app.bookmarks.configuring, h.app.bookmarks.editing) = (true, Some(0));
        h.frame(Vec::new());
        crate::window_keys::both_ways(&mut h, "Bookmarks, one being changed", 4);
        assert_eq!(h.app.bookmarks.editing, Some(0), "the fields closed");
    }

    /// A share opened at its root shows `\\nas-prova\foto\` (Windows 11, 9/12; it showed
    /// `\\nas-prova\foto`): a bookmark saved before, without the "\" at the end, written with "/"
    /// or in other capitals, is still its place on Windows, highlighted and not added twice.
    /// Elsewhere capitals and "//" are other folders, as before.
    #[test]
    fn a_bookmark_of_a_share_saved_before() {
        let here = r"\\nas-prova\foto\";
        for saved in [r"\\nas-prova\foto", "//nas-prova/foto", r"\\NAS-PROVA\Foto", "//NAS-prova/foto/"] {
            assert!(same_on(true, saved, here), "{saved}");
            assert!(same_on(true, &format!("{}/Film", saved.trim_end_matches('/')), r"\\nas-prova\foto\Film\"), "{saved}");
            assert!(!same_on(true, saved, r"\\nas-prova\fotografie\"), "{saved}");
        }
        let mut list = vec![Bookmark { name: "foto".into(), address: r"\\nas-prova\foto".into() }];
        assert_eq!(position(&list, here), Some(0));
        assert!(!add(&mut list, "foto", here) && list.len() == 1, "added twice");
        assert!(!same_on(false, "//nas-prova/foto", here) && !same_on(false, "/home/Me", "/home/me/"));
        assert!(same_on(false, "/home/me", "/home/me/"));
    }

    fn names(list: &[Bookmark]) -> Vec<&str> {
        list.iter().map(Bookmark::label).collect()
    }

    #[test]
    fn add_move_remove() {
        let mut list = Vec::new();
        assert!(add(&mut list, "Photos", "/home/me/Photos/"));
        assert!(add(&mut list, "Camera", "mtp://ABCD1234EFGH/Internal storage/DCIM/Camera/"));
        assert!(add(&mut list, "NAS", "sftp://me@nas.lan/srv/photos/"));
        // The same place again, with or without the separator at the end: not added.
        assert!(!add(&mut list, "Again", "/home/me/Photos"));
        assert!(!add(&mut list, "Again", "sftp://me@nas.lan/srv/photos/"));
        assert_eq!(names(&list), ["Photos", "Camera", "NAS"]);
        assert!(shift(&mut list, 2, true));
        assert_eq!(names(&list), ["Photos", "NAS", "Camera"]);
        assert!(shift(&mut list, 0, false));
        assert_eq!(names(&list), ["NAS", "Photos", "Camera"]);
        // At the ends, and past them: nothing moves.
        assert!(!shift(&mut list, 0, true));
        assert!(!shift(&mut list, 2, false));
        assert!(!shift(&mut list, 7, true));
        assert_eq!(names(&list), ["NAS", "Photos", "Camera"]);
        // A name emptied: the address is shown; a name with spaces around is shown without them.
        list[0].name = "  ".into();
        list[1].name = " Holidays ".into();
        assert_eq!(names(&list), ["sftp://me@nas.lan/srv/photos/", "Holidays", "Camera"]);
    }

    /// A folder added from its right-click menu (issue #111) is the same bookmark as the folder
    /// open: the star is lit there, and its menu offers to remove it.
    #[test]
    fn folder_of_a_menu_is_the_folder_open() {
        use crate::navigation::shown;
        let mut list = Vec::new();
        let places = [("/", "home/me/Photos/"), ("C:\\", "Users/me/Pictures/"), ("mtp://ABCD1234EFGH/", "Internal storage/DCIM/"), ("sftp://me@nas.lan/", "srv/photos/"), ("/", "")];
        for (base, folder) in places {
            let address = shown(base, folder);
            assert!(add(&mut list, &default_name(&address, &[]), &address));
            assert!(!add(&mut list, "Again", &address));
            // Typed in the address bar without the separator at the end: the same place.
            assert!(position(&list, address.trim_end_matches(['/', '\\'])).is_some(), "{address}");
        }
        assert_eq!(names(&list), ["Photos", "Pictures", "DCIM", "photos", "/"]);
        assert_eq!(list[1].address, "C:\\Users\\me\\Pictures\\");
        assert_eq!(position(&list, &shown("sftp://me@nas.lan/", "srv/photos/")), Some(3));
        assert_eq!(position(&list, "/home/me/"), None);
    }

    #[test]
    fn names_of_new_bookmarks() {
        let phone = Device { name: "Maker Phone".into(), path: "mtp://ABCD1234EFGH/".into(), phone: true, serial: Some("ABCD1234EFGH".into()), block: None, internal: false };
        let devices = [phone];
        assert_eq!(default_name("/home/me/Photos/", &devices), "Photos");
        assert_eq!(default_name("C:\\Users\\me\\Pictures\\", &devices), "Pictures");
        assert_eq!(default_name("/home/me/Photos/beach.jpg", &devices), "beach.jpg");
        assert_eq!(default_name("mtp://ABCD1234EFGH/", &devices), "Maker Phone");
        assert_eq!(default_name("mtp://ABCD1234EFGH/Internal storage/DCIM/Camera/", &devices), "Camera");
        assert_eq!(default_name("sftp://me@nas.lan/", &devices), "me@nas.lan");
        assert_eq!(default_name("/", &devices), "/");
        assert_eq!(default_name("E:\\", &devices), "E:");
    }

    /// The disk of the temporary folder, found as the list of the disks finds it (on Windows).
    fn temporary_disk_seen() {
        #[cfg(windows)]
        crate::win_root::seen(&std::env::temp_dir().to_string_lossy()[..3]);
    }

    #[test]
    fn missing_places() {
        temporary_disk_seen();
        let dir = std::env::temp_dir().join(format!("eyecansee-bookmarks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let here = format!("{}/", dir.display());
        assert_eq!(missing(&here, &[]), None);
        assert_eq!(missing(&format!("{here}gone/"), &[]), Some("bm-missing-place"));
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(missing(&here, &[]), Some("bm-missing-place"));
        // A phone not connected; a server is known only once connected.
        assert_eq!(missing("mtp://ABCD1234EFGH/Internal storage/", &[]), Some("bm-missing-phone"));
        assert_eq!(missing("sftp://me@nas.lan/srv/", &[]), None);
        assert_eq!(missing("ftp://nas.lan/Photos/", &[]), None);
    }

    /// Audit 30/12 E.9: a folder of a share of the network, also one never opened in this run, is not looked for on the
    /// window's thread, which stood still with its server off: the opening looks, on a thread, and says it.
    #[test]
    fn a_place_of_the_network_is_not_looked_for() {
        temporary_disk_seen();
        let gone = std::env::temp_dir().join(format!("eyecansee-bookmarks-made-up-{}/", std::process::id())).display().to_string();
        assert_eq!(missing(&gone, &[]), Some("bm-missing-place"));
        crate::watch::AS_NETWORK.set(true);
        let seen = missing(&gone, &[]);
        crate::watch::AS_NETWORK.set(false);
        assert_eq!(seen, None, "looked for on a share");
        #[cfg(windows)]
        assert_eq!(missing(r"\\made-up-server\share\folder\", &[]), None);
    }

    /// R03.2: nor is a folder of an automount not mounted yet, whose server may be off (a made-up mount
    /// table), nor on Windows a letter not seen yet, which may be a drive of the network.
    #[test]
    fn a_place_that_may_be_of_the_network_is_not_looked_for() {
        #[cfg(windows)]
        assert_eq!(missing(r"Y:\made-up\", &[]), None);
        #[cfg(target_os = "linux")]
        {
            let table = "/dev/made-up / btrfs rw 0 0\nsystemd-1 /made-up/nas autofs rw 0 0\n";
            let seen = |address: &str| crate::mounts::pretend(table, || missing(address, &[]));
            assert_eq!(seen("/made-up/nas/foto/"), None, "looked for: that mounts it");
            assert_eq!(seen("/made-up/nas-2/foto/"), Some("bm-missing-place"));
        }
    }

    /// R03.5: EyeCanSee closed with Configure… still open keeps what was changed there; an address
    /// still being typed goes in as at the end of its change, or not at all when it is refused.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_changes_of_configure_are_kept_at_the_close() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("bookmarks::tests::the_changes_of_configure_are_kept_at_the_close") {
            return;
        }
        let list = ["/made up/a/", "/made up/b/", "/made up/c/"].map(|a| Bookmark { name: String::new(), address: a.into() }).to_vec();
        let mut h = Harness::new(&folder("bookmark-close", &["a.png"]));
        for (typed, kept) in [("ftp://me:made-up-password@nas.invalid/a/", "ftp://me@nas.invalid/a/"), ("/made up/c", "/made up/b/"), ("", "/made up/b/")] {
            h.app.settings.bookmarks = list.clone();
            h.app.settings.save();
            h.app.bookmarks = State { configuring: true, ..Default::default() };
            h.frame(Vec::new());
            let state = &mut h.app.bookmarks;
            let changed = state.list.as_mut().unwrap();
            changed.remove(0);
            changed[0].address = typed.into();
            (state.editing, state.before) = (Some(0), "/made up/b/".into());
            h.app.first_at_exit();
            let saved = std::fs::read_to_string(crate::settings::config_path("settings.json").unwrap()).unwrap();
            let there: Vec<_> = crate::settings::Settings::load_from(&crate::settings::config_path("settings.json").unwrap()).bookmarks.into_iter().map(|b| b.address).collect();
            assert_eq!(there, [kept, "/made up/c/"], "{typed:?}");
            assert!(!saved.contains("made-up-password"), "{saved}");
        }
    }

    /// R08.2: a password written so that the address is not read as one, or is read as a port and a
    /// folder, is not kept either: typed in Configure…, or in the settings from before. Made up.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_password_not_read_as_one_is_not_kept() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("bookmarks::tests::a_password_not_read_as_one_is_not_kept") {
            return;
        }
        let file = crate::settings::config_path("settings.json").unwrap();
        let mut h = Harness::new(&folder("bookmark-unread", &["a.png"]));
        for (typed, before, kept) in [
            ("ftp://u5er:made/up@nas.invalid/", "/a/", "ftp://u5er@nas.invalid/"),
            ("ftp://u5er:12/made-up@nas.invalid/", "/a/", "ftp://u5er@nas.invalid/"),
            // The folder of a server known already, with an "@" in its name.
            ("ftp://nas.invalid:2121/made@up/", "ftp://nas.invalid:2121/b/", "ftp://nas.invalid:2121/made@up/"),
        ] {
            h.app.settings.bookmarks = vec![Bookmark { name: "x".into(), address: before.into() }];
            h.app.bookmarks = State { configuring: true, editing: Some(0), before: before.into(), list: Some(vec![Bookmark { name: "x".into(), address: typed.into() }]), ..Default::default() };
            h.frame(Vec::new());
            h.key(egui::Key::Escape);
            assert_eq!(h.app.settings.bookmarks[0].address, kept, "{typed}");
            assert!(std::fs::read_to_string(&file).unwrap().contains(kept), "{typed}: not saved");
        }
        let old = r#"{"bookmarks": [{"name": "x", "address": "ftp://u5er:made/up@nas.invalid/"}, {"name": "y", "address": "ftp://nas.invalid:2121/photo/@made-up/"}]}"#;
        std::fs::write(&file, old).unwrap();
        let read: Vec<_> = crate::settings::Settings::load_from(&file).bookmarks.into_iter().map(|b| b.address).collect();
        assert_eq!(read, ["ftp://u5er@nas.invalid/", "ftp://nas.invalid:2121/photo/@made-up/"], "from the settings: the bookmark stays, its password does not");
    }

    /// An address changed in Configure… is read as in the address bar, and kept as the bar shows it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_address_changed_as_in_the_bar() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("bookmarks::tests::an_address_changed_as_in_the_bar") {
            return;
        }
        let mut h = Harness::new(&folder("bookmark-home", &["a.png"]));
        let typed = ["~/Made up", r#" "/made up/a" "#, "sftp://me:made-up@nas.invalid/~/a/"];
        h.app.settings.bookmarks = typed.map(|a| Bookmark { name: String::new(), address: a.into() }).to_vec();
        h.app.bookmarks.configuring = true;
        h.frame(Vec::new());
        h.key(egui::Key::Escape);
        assert!(!h.app.bookmarks.configuring);
        let home = std::env::home_dir().unwrap().join("Made up");
        let kept: Vec<_> = h.app.settings.bookmarks.iter().map(|b| b.address.as_str()).collect();
        assert_eq!(kept, [&*home.to_string_lossy(), "/made up/a", "sftp://me@nas.invalid/~/a/"]);
    }

    /// Audit 30/12 N50.4: no bookmark ends without an address, or with another's.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_address_empty_or_of_another_bookmark_is_refused() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("bookmarks::tests::an_address_empty_or_of_another_bookmark_is_refused") {
            return;
        }
        let list = ["/made up/a/", "/made up/b/"].map(|a| Bookmark { name: String::new(), address: a.into() }).to_vec();
        let mut h = Harness::new(&folder("bookmark-refused", &["a.png"]));
        h.keep_painted = true;
        for (typed, line, kept) in [("", false, "/made up/a/"), ("  ", false, "/made up/a/"), ("/made up/b", true, "/made up/a/"), ("/made up/c/", false, "/made up/c/")] {
            h.app.settings.bookmarks = list.clone();
            h.app.bookmarks = State { configuring: true, editing: Some(0), before: list[0].address.clone(), list: Some(list.clone()), ..Default::default() };
            h.app.bookmarks.list.as_mut().unwrap()[0].address = typed.into();
            h.frame(Vec::new());
            h.frame(Vec::new());
            let already = h.app.i18n.t("bm-already");
            assert_eq!(h.painted.iter().any(|(t, _)| t.trim() == already), line, "{typed:?}: the line");
            // The name, then Enter: done only with an address of its own.
            h.key(egui::Key::Tab);
            h.key(egui::Key::Enter);
            assert_eq!(h.app.bookmarks.editing.is_none(), kept == "/made up/c/", "{typed:?}: done");
            h.key(egui::Key::Escape);
            assert!(!h.app.bookmarks.configuring, "{typed:?}: still open");
            assert_eq!(h.app.settings.bookmarks[0].address, kept, "{typed:?}");
        }
    }

    /// Audit 30/12 N50.2: a bookmark kept with "***" in place of its password is read without it.
    #[test]
    fn a_password_covered_before_is_dropped() {
        let dir = std::env::temp_dir().join(format!("eyecansee-bookmark-covered-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"bookmarks": [{"name": "x", "address": "ftp://me:***@nas.invalid/a/"}, {"name": "y", "address": "/made up/a:b@c/"}]}"#).unwrap();
        let read: Vec<_> = crate::settings::Settings::load_from(&file).bookmarks.into_iter().map(|b| b.address).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read, ["ftp://me@nas.invalid/a/", "/made up/a:b@c/"]);
    }

    /// Audit 30/12 N50.1: a password (made up) typed in an address is never in the settings, which
    /// may be saved at any time, not even while Configure… is open; nor is what is typed there.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_password_typed_never_reaches_the_settings() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("bookmarks::tests::a_password_typed_never_reaches_the_settings") {
            return;
        }
        let mut h = Harness::new(&folder("bookmark-password", &["a.png"]));
        h.app.settings.bookmarks = vec![Bookmark { name: "x".into(), address: String::new() }];
        (h.app.bookmarks.configuring, h.app.bookmarks.editing) = (true, Some(0));
        h.frame(Vec::new());
        // The name, then the address.
        h.key(egui::Key::Tab);
        h.key(egui::Key::Tab);
        h.frame(vec![egui::Event::Text("ftp://me:made-up-password@nas.invalid/a/".into())]);
        h.frame(Vec::new());
        assert_eq!(h.app.settings.bookmarks[0].address, "", "in the settings while typed");
        h.key(egui::Key::Escape);
        assert!(!h.app.bookmarks.configuring);
        assert_eq!(h.app.settings.bookmarks[0].address, "ftp://me@nas.invalid/a/");
        let saved = std::fs::read_to_string(crate::settings::config_path("settings.json").unwrap()).unwrap();
        assert!(saved.contains("ftp://me@nas.invalid/a/") && !saved.contains("made-up-password"), "{saved}");
    }

    /// Settings written before bookmarks existed read with none; bookmarks are written and read back.
    #[test]
    fn kept_in_settings() {
        let s: crate::settings::Settings = serde_json::from_str(r#"{"thumb_cache_mb": 50}"#).unwrap();
        assert!(s.bookmarks.is_empty());
        let mut s = s;
        add(&mut s.bookmarks, "Camera", "mtp://ABCD1234EFGH/Internal storage/DCIM/Camera/");
        let back: crate::settings::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.bookmarks, s.bookmarks);
    }

    /// Add shows the empty star and Remove the lit one, in every menu that draws them.
    #[test]
    fn star_empty_to_add_filled_to_remove() {
        assert_eq!(Act::AddBookmark(None).icon(), Some(Line::Star));
        assert_eq!(Act::RemoveBookmark(None).icon(), Some(Line::StarFilled));
        assert_eq!(Act::AddBookmark(Some("/a".into())).icon(), Some(Line::Star));
        assert_eq!(Act::RemoveBookmark(Some("/a".into())).icon(), Some(Line::StarFilled));
    }
}
