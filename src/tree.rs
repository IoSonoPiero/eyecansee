//! Left panel: the Devices block (after the Bookmarks block, `bookmark_panel`) and the folder tree
//! of "This computer", with their keys (Tab between the parts of the window: `tab_order`).

use std::collections::HashMap;

use eframe::egui::{self, Color32, Key, Rect, ScrollArea, Ui, collapsing_header::CollapsingState};

use crate::actions::Act;
use crate::browser::{context_menu, focus_frame, selection_fill};
use crate::devices::Device;
use crate::drag::To;
use crate::icons::{self, Icon};
use crate::network::Share;
use crate::App;
use crate::source;

/// Part of the window that receives arrows and Tab.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Focus {
    Grid,
    /// Bookmark highlighted in the Bookmarks block (Enter opens it, #351).
    Bookmarks(usize),
    /// Device highlighted in the Devices block (Enter opens it).
    Devices(usize),
    /// Row highlighted in the Network block (Enter opens it, #429; `network_panel`).
    Network(usize),
    Tree,
}

/// Side of the icons in the left panel, in points.
const TREE_ICON: f32 = 16.0;

#[cfg(test)]
thread_local! {
    /// The rows of the tree drawn on this thread: folder, rectangle and id of the name (R2, audit
    /// 1.14: every subfolder of an open node was drawn at every frame, also out of view).
    static DRAWN: std::cell::RefCell<Vec<(String, Rect, egui::Id)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Item without an arrow, aligned with the tree nodes that have one.
fn leaf(ui: &mut Ui, icon: Icon, text: impl Into<egui::WidgetText>) -> egui::Response {
    leaf_row(ui, icon, text, false)
}

/// `leaf`, highlighted when `selected` (the bookmark of the place open, #351).
/// Cut short with "…" where the panel ends: a long name (the last folder of this computer, shown
/// whole) made the panel as wide as itself, 1000 points of a window of 1280.
pub(crate) fn leaf_row(ui: &mut Ui, icon: Icon, text: impl Into<egui::WidgetText>, selected: bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add_space(ui.spacing().icon_width);
        ui.add(egui::Button::selectable(selected, (icons::image(ui.ctx(), icon, TREE_ICON), text.into())).truncate())
    })
    .inner
}

/// The folder last visited on a device or a saved server, under its name (#314): one step in,
/// as the folders under the home in "This computer".
fn folder_line(ui: &mut Ui, shown: &str, address: &str) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add_space(ui.spacing().icon_width + ui.spacing().indent);
        ui.selectable_label(false, (icons::image(ui.ctx(), Icon::Folder, TREE_ICON), shown))
    })
    .inner
    .on_hover_text(crate::address::without_password(address))
}

/// Title of a block of the left panel: small grey capitals, so it does not look like an item.
pub(crate) fn block_title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_uppercase()).size(11.0).strong().color(ui.visuals().weak_text_color()));
}

impl App {
    /// External devices (if any) above the source's tree. The titles of the two blocks stay
    /// still: each block has its own scroll area.
    pub(crate) fn tree(&mut self, ui: &mut Ui) {
        // A click on a bookmark, a device or a network folder then corrects it to `Focus::Bookmarks`,
        // `Focus::Devices` or `Focus::Network`.
        if ui.input(|i| i.pointer.primary_pressed()) && ui.rect_contains_pointer(ui.max_rect()) {
            self.focus = Focus::Tree;
        }
        self.tree_rows.clear();
        self.tree_blocks(ui);
        if self.focus != Focus::Grid {
            focus_frame(ui);
        }
        // Once drawing is finished, as for the grid.
        match self.focus {
            Focus::Tree => self.tree_keys(ui.ctx()),
            Focus::Bookmarks(i) => self.bookmark_panel_keys(ui.ctx(), i),
            Focus::Devices(i) => self.devices_keys(ui.ctx(), i),
            Focus::Network(i) => self.network_keys(ui.ctx(), i),
            Focus::Grid => {}
        }
    }

    /// Devices of the Devices block, in the order they appear.
    pub(crate) fn external(&self) -> Vec<Device> {
        self.devices.iter().filter(|d| !d.internal).cloned().collect()
    }

    /// The desktop-mounted phone whose root is `dir`. If the root is empty, the phone was locked
    /// or not in "File transfer" when it was connected (gvfs: "Get Storage information failed").
    pub(crate) fn phone_root(&self, dir: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.phone && d.path.trim_start_matches('/') == dir)
    }

    /// What a click on a device does.
    pub(crate) fn open_device(&mut self, ctx: &egui::Context, d: &Device) {
        if let Some(block) = &d.block {
            crate::devices::mount(block.clone(), self.tx.clone(), ctx.clone());
        } else if d.path == self.base {
            self.set_dir(String::new());
        } else if let Some(at) = disk_start(&self.last_dirs, &d.path, |f| std::path::Path::new(f).is_dir()) {
            if self.base == "/" { self.set_dir(at.trim_start_matches('/').to_string()) } else { self.open_source(ctx, &at) }
        } else {
            self.open_back(ctx, &d.path);
        }
    }

    /// The row (`tree_rows`) of the device `i` of the Devices block, if it is a tree: the one in use.
    pub(crate) fn device_node(&self, i: usize) -> Option<usize> {
        let d = self.devices.iter().filter(|d| !d.internal).nth(i)?;
        let dir = if d.path == self.base { "" } else { d.path.trim_start_matches('/') };
        self.tree_rows.get(..self.tree_split)?.iter().position(|(_, r)| r == dir)
    }

    /// In the Devices block: up and down change the highlighted device, Enter opens it.
    pub(crate) fn devices_keys(&mut self, ctx: &egui::Context, i: usize) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, enter, right, left) = ctx.input(|k| {
            let p = |key| k.key_pressed(key);
            (p(Key::ArrowDown), p(Key::ArrowUp), p(Key::Enter), p(Key::ArrowRight), p(Key::ArrowLeft))
        });
        let external = self.external();
        let node = self.device_node(i).and_then(|at| Some((at, CollapsingState::load(ctx, self.tree_rows[at].0)?)));
        let open = node.as_ref().is_some_and(|(_, s)| s.is_open());
        // Right and left open and close it.
        if (right || left) && let Some((_, mut state)) = node {
            state.set_open(right);
            state.store(ctx);
        } else if down && open && let Some((at, _)) = node {
            // Open: down enters its first folder and the arrows move to the tree.
            let (_, dir) = &self.tree_rows[at];
            if let Some((_, child)) = self.tree_rows.get(at + 1).filter(|(_, c)| c.starts_with(dir.as_str()) && c != dir) {
                let child = child.clone();
                self.focus = Focus::Tree;
                self.set_dir(child);
            }
        } else if down && i + 1 < external.len() {
            self.focus = Focus::Devices(i + 1);
            self.scroll_to_device = true;
        } else if up && i > 0 {
            self.focus = Focus::Devices(i - 1);
            self.scroll_to_device = true;
        } else if enter && let Some(d) = external.get(i) {
            self.open_device(ctx, d);
        }
    }

    /// Arrows in the tree: down and up move to the next or previous node; right opens the node,
    /// or if it is already open goes to the first subfolder; left closes it, or if closed goes up.
    pub(crate) fn tree_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, right, left, back) = ctx.input(|i| {
            let k = |key| i.key_pressed(key);
            (k(Key::ArrowDown), k(Key::ArrowUp), k(Key::ArrowRight), k(Key::ArrowLeft), k(Key::Backspace))
        });
        if back {
            self.go_up();
            return;
        }
        let Some(at) = self.tree_rows.iter().position(|(_, d)| *d == self.dir) else { return };
        let (id, dir) = self.tree_rows[at].clone();
        let mut state = CollapsingState::load(ctx, id);
        let open = state.as_ref().is_some_and(|s| s.is_open());
        let next = self.tree_rows.get(at + 1).map(|(_, d)| d.clone());
        let target = if down {
            next
        } else if up {
            at.checked_sub(1).map(|i| self.tree_rows[i].1.clone())
        } else if right && !open {
            if let Some(s) = &mut state {
                s.set_open(true);
            }
            None
        } else if right {
            next.filter(|d| d.starts_with(&dir) && *d != dir)
        } else if left && open {
            if let Some(s) = &mut state {
                s.set_open(false);
            }
            None
        } else if left {
            let parent = source::parent(&dir);
            (!dir.is_empty() && self.tree_rows.iter().any(|(_, d)| *d == parent)).then_some(parent)
        } else {
            None
        };
        if let Some(s) = state {
            s.store(ctx);
        }
        if let Some(d) = target {
            self.set_dir(d);
        }
    }

    /// The saved servers (File > Server manager): a click opens one in its saved folder (none: the
    /// folder the server starts in), or back there in the last folder visited inside it
    /// (`open_back`, #206), the open one is highlighted; right click: close its
    /// connection, edit it.
    fn server_block(&mut self, ui: &mut Ui) -> bool {
        // Encrypted and not unlocked yet: one row asking for the master password.
        if self.saved_servers.is_empty() && crate::servers::locked_drawn() {
            block_title(ui, &self.i18n.t("servers"));
            if leaf(ui, Icon::Server, self.i18n.t("vault-unlock-row")).clicked() {
                self.ask_master(crate::vault_page::Then::Panel);
            }
            ui.separator();
            return false;
        }
        // Their plain file there and unreadable (SVL): one row saying it, which opens the manager.
        if self.saved_servers.is_empty() && self.servers_unreadable {
            block_title(ui, &self.i18n.t("servers"));
            if leaf(ui, Icon::Server, self.i18n.t("srv-unreadable-row")).clicked() {
                log!("panel: servers file unreadable, server manager");
                self.open_server_manager(None, |_| {});
            }
            ui.separator();
            return false;
        }
        if self.saved_servers.is_empty() {
            return false;
        }
        block_title(ui, &self.i18n.t("servers"));
        let (mut open, mut close, mut edit, mut tree) = (None, None, None, false);
        let servers = self.saved_servers.clone();
        for (i, s) in servers.iter().enumerate() {
            let Some(address) = s.address() else { continue };
            let here = self.base.contains("://") && address.starts_with(&self.base);
            let ftp_port = s.port.unwrap_or(21);
            let live = here
                || s.scheme == "sftp" && crate::sftp::connected(&s.host, s.port, &s.user)
                || (s.scheme == "ftp" || s.scheme == "ftps") && crate::ftp::connected(&s.host, ftp_port, &s.user);
            let icon = icons::image(ui.ctx(), Icon::Server, TREE_ICON);
            let r = ui.selectable_label(here, (icon, s.name.as_str())).on_hover_text(crate::address::without_password(&address));
            self.drop_zone(ui, r.rect, To::Address(address.clone()), &s.name);
            // Its own address, not the last folder of the connection: that one is shared by the
            // servers with the same login, and its root ("") opened as the home. Back there, the
            // last folder visited reopens only inside its own folder (`open_back`).
            if r.clicked() {
                log!("panel: server {} of the list", i + 1);
                open = Some(address.clone());
            }
            if self.under_server(ui, i, &address, here, &mut tree) {
                open = Some(address.clone());
            }
            r.context_menu(|ui| {
                // Not during a copy: it could be using this connection.
                if ui.add_enabled(live && !self.server_in_use(), egui::Button::new(self.i18n.t("srv-disconnect"))).clicked() {
                    close = Some((here, s.clone()));
                }
                if ui.button(self.i18n.t("srv-edit")).clicked() {
                    edit = Some(s.clone());
                }
            });
        }
        ui.separator();
        let ctx = ui.ctx().clone();
        if let Some(address) = open {
            self.open_back(&ctx, &address);
        }
        if let Some((here, s)) = close {
            // Away from the server first, or the next listing would connect again.
            if here {
                let home = crate::navigation::home_or("/");
                self.open_source(&ctx, &home);
            }
            // Where you were on it goes too: under its row it looked still connected (Piero, 28/11).
            if let Some(address) = s.address() {
                crate::navigation::forget_server(&mut self.last_dirs, &crate::address::without_password(&address));
            }
            if s.scheme == "ftp" || s.scheme == "ftps" {
                self.rt.spawn(crate::ftp::disconnect(s.host, s.port.unwrap_or(21), s.user));
            } else {
                self.rt.spawn(crate::sftp::disconnect(s.host, s.port, s.user));
            }
        }
        // The server itself, not its place: another window may have changed the file (audit 8/12 T8.5).
        if let Some(s) = edit {
            self.open_server_manager(Some(s), |_| {});
        }
        tree
    }

    /// A copy, or another job, a conversion too, could be using the connection to a server.
    // ponytail: whichever place it works on
    fn server_in_use(&self) -> bool {
        let converting = self.batch.as_ref().and_then(crate::batch_page::Window::work).is_some_and(|(_, p)| !p.finished.load(std::sync::atomic::Ordering::Relaxed));
        self.transfer.is_some() || converting || !self.quit_jobs().is_empty()
    }

    /// Under a saved server (#314): the open one has its folders under its name, from its own
    /// folder down to the one open (`tree`: the first row holding it, two rows can share a login);
    /// another one the folder last visited there. Returns whether that folder was clicked.
    fn under_server(&mut self, ui: &mut Ui, i: usize, address: &str, here: bool, tree: &mut bool) -> bool {
        if here {
            let dir = address.strip_prefix(self.base.as_str()).filter(|d| !*tree && self.dir.starts_with(*d)).map(str::to_string);
            if let Some(dir) = dir {
                *tree = true;
                let label = if dir.is_empty() { "/".to_string() } else { dir.trim_end_matches('/').to_string() };
                ui.indent(("server-tree", i), |ui| self.tree_node(ui, "server", dir, Icon::Folder, &label, true));
            }
            return false;
        }
        let row = crate::address::without_password(address);
        crate::navigation::folder_under(&self.last_dirs, &row).is_some_and(|(at, shown)| self.drop_line(ui, &shown, &at))
    }

    /// `folder_line`, where a drag can drop too (#362). Returns whether it was clicked.
    pub(crate) fn drop_line(&mut self, ui: &mut Ui, shown: &str, address: &str) -> bool {
        let r = folder_line(ui, shown, address);
        self.drop_zone(ui, r.rect, To::Address(address.to_string()), shown);
        r.clicked()
    }

    /// `leaf` for a folder of this computer at `path`, where a drag can drop too (#362).
    fn drop_leaf(&mut self, ui: &mut Ui, icon: Icon, label: &str, path: &str) -> bool {
        let r = leaf(ui, icon, label);
        self.drop_zone(ui, r.rect, To::Address(path.to_string()), label);
        r.clicked()
    }

    /// "This computer" closed, with a phone, a server or an external disk in use: home, the last
    /// folder of the computer and, with a server, the drives.
    fn way_home(&mut self, ui: &mut Ui, internal: &[Device], remote: bool) {
        block_title(ui, &self.i18n.t("this-computer"));
        let home = crate::navigation::home_or("/");
        let r = ui.add(egui::Button::selectable(false, (icons::image(ui.ctx(), Icon::Home, TREE_ICON), home.as_str())).truncate());
        self.drop_zone(ui, r.rect, To::Address(home.clone()), &home);
        let mut go = r.clicked().then_some(home.clone());
        // The folders of this computer last open, to go back there.
        for d in computer_folders(&self.last_dirs, &self.devices, &self.shares.network, &home) {
            if self.drop_leaf(ui, Icon::Folder, &shown(&d), &d) {
                go = Some(d);
            }
        }
        for d in internal.iter().filter(|_| remote) {
            if self.drop_leaf(ui, Icon::InternalDisk, &d.name, &d.path) {
                go = Some(d.path.clone());
            }
        }
        if let Some(path) = go {
            let ctx = ui.ctx().clone();
            self.open_source(&ctx, &path);
        }
    }

    pub(crate) fn tree_blocks(&mut self, ui: &mut Ui) {
        let local = self.base == "/";
        // The internal drives go under "This computer", in the order of their letters or folders.
        let (mut internal, external): (Vec<_>, Vec<_>) = self.devices.iter().cloned().partition(|d| d.internal);
        internal.sort_by(|a, b| a.path.cmp(&b.path));
        self.bookmark_block(ui);
        if !external.is_empty() {
            block_title(ui, &self.i18n.t("devices"));
            // At most half of the panel, the rest goes to the computer's tree.
            let max = ui.available_height() * 0.5;
            // The scroll bar gets its own room: egui's default floating bar is drawn over the
            // rows and hid the last device (a phone's storage wider than the panel).
            let area = ScrollArea::both().id_salt("devices").max_height(max).auto_shrink([false, true]);
            crate::theme::solid_bars(ui, area, |ui| {
                // Mounted devices are local folders: with the local source they are browsed in
                // the tree; otherwise a click opens the device as a source (also the directly
                // connected ones, `mtp://`), and from there it is browsed here.
                for (i, d) in external.iter().enumerate() {
                    self.device_row(ui, i, d, local);
                }
                self.drag_scroll(ui);
            });
            ui.separator();
        }
        self.network_block(ui);
        // The arrows go through the folders of the open server too (under its name), and Tab into
        // the tree finds the open one among them (`tab_to_tree`).
        self.tree_split = self.tree_rows.len();
        let server_tree = self.server_block(ui);
        // With a device open the tree would be a duplicate: in its place, the way back home.
        // The way back is also needed if the open phone was unplugged (its error stays below).
        // With a phone or a server open, the computer stays one click away: home and the drives.
        let device_open = external.iter().any(|d| d.path == self.base);
        let remote = self.base.contains("://");
        // In a folder of an external disk, this computer is closed as for a phone (#314).
        let in_disk = local && self.disk_of(&self.dir).is_some();
        if device_open || remote || in_disk {
            self.way_home(ui, &internal, remote);
            // The open device or saved server already shows its folders under its name.
            if device_open || server_tree || in_disk {
                return;
            }
            ui.separator();
        }
        // The current folder is shown open in one block only: if it is inside a device,
        // the main tree does not open all the way to /run/user/…, nor into a share of the
        // Network block, whose row shows it open (ALBT).
        let in_share = local && crate::network::mount_holding(&self.shares.network, &self.dir).is_some();
        let in_device = in_share || local && self.devices.iter().any(|d| d.path.starts_with('/') && self.dir.starts_with(d.path.trim_start_matches('/')));
        let base = self.base.clone();
        if !base.contains("://") {
            block_title(ui, &self.i18n.t("this-computer"));
        }
        self.tree_scroll.tops.clear();
        let out = ScrollArea::both().id_salt("tree").auto_shrink(false).show(ui, |ui| {
            let origin = ui.max_rect().min;
            if let Some(at) = self.tree_scroll.next.take() {
                ui.scroll_to_rect(Rect::from_min_size(origin + at, egui::Vec2::splat(1.0)), Some(egui::Align::Min));
            }
            // Tree of the open source; the other internal drives open with a click.
            if !internal.iter().any(|d| d.path == base) {
                let icon = if base.starts_with("mtp://") { Icon::Phone } else { Icon::Folder };
                self.tree_node(ui, "tree", String::new(), icon, &base, !in_device);
            }
            for d in internal.iter().filter(|_| !remote) {
                if local {
                    // Linux: a disk is a folder of the same source, with its own row besides "/".
                    let dir = d.path.trim_start_matches('/').to_string();
                    self.tree_node(ui, INTERNAL, dir, Icon::InternalDisk, &d.name, !in_share);
                } else if d.path == base {
                    self.tree_node(ui, "tree", String::new(), Icon::InternalDisk, &d.name, !in_device);
                } else if leaf(ui, Icon::InternalDisk, d.name.as_str()).clicked() {
                    let ctx = ui.ctx().clone();
                    self.open_source(&ctx, &d.path);
                }
            }
            // After the rows: how far the tree goes is known (`drag::edge_step`).
            self.drag_scroll(ui);
            origin
        });
        self.tree_scroll_to_open(ui.ctx(), &out);
    }

    /// The folder open drawn in the "This computer" tree to be shown (`tree_node`): the tree
    /// scrolls in the next frame to have it in the middle, as far as it can, and stops on the top
    /// of a row, so that the first row shown is whole (Piero, 9/12). `out`: the tree's area, its
    /// rows starting at `out.inner`.
    fn tree_scroll_to_open(&mut self, ctx: &egui::Context, out: &egui::scroll_area::ScrollAreaOutput<egui::Pos2>) {
        let Some(row) = self.tree_scroll.reveal.take() else { return };
        let (origin, view) = (out.inner, out.inner_rect.size());
        let max = out.content_size - view;
        let tops: Vec<f32> = self.tree_scroll.tops.iter().map(|t| t - origin.y).collect();
        // Across, its start in the middle: a long name kept the tree at its end (ALBT).
        let x = (start_of(row, view.x).center().x - origin.x - view.x / 2.0).clamp(0.0, max.x.max(0.0));
        let y = whole_rows(row.center().y - origin.y - view.y / 2.0, &tops, max.y);
        self.tree_scroll.next = Some(egui::vec2(x, y));
        ctx.request_repaint();
    }

    /// One device of the Devices block: a tree node when it is open or, with this computer
    /// open, a folder of it; otherwise a row that opens it (dimmed and mounting it if needed).
    fn device_row(&mut self, ui: &mut Ui, i: usize, d: &Device, local: bool) {
        let icon = if d.phone { Icon::Phone } else { Icon::Disk };
        let label = d.name.clone();
        let (r, clicked) = if let Some(block) = &d.block {
            // Not mounted: dimmed name, a click mounts it.
            let hint = self.i18n.t_args("device-mount-hint", &[("device", block)]);
            let r = leaf(ui, icon, egui::RichText::new(label).weak()).on_hover_text(hint);
            let clicked = r.clicked();
            (r, clicked)
        } else if d.path == self.base {
            self.tree_node(ui, "device", String::new(), icon, &label, true)
        } else if local && d.path.starts_with('/') && self.dir.starts_with(d.path.trim_start_matches('/')) {
            let dir = d.path.trim_start_matches('/').to_string();
            self.tree_node(ui, "device", dir, icon, &label, true)
        } else {
            let r = leaf(ui, icon, label.as_str());
            // A disk, not a phone: the list of its storages takes nothing (#362).
            if !d.phone {
                self.drop_zone(ui, r.rect, To::Address(d.path.clone()), &label);
            }
            let clicked = r.clicked();
            (r, clicked)
        };
        // Only the place in use is a tree, open down to its folder; the others are closed, with
        // the folder last visited there under their name: a click goes back there (#314).
        let tree = d.path == self.base || local && d.path.starts_with('/') && self.dir.starts_with(d.path.trim_start_matches('/'));
        let under = (d.block.is_none() && !tree).then(|| crate::navigation::folder_under(&self.last_dirs, &d.path)).flatten();
        if let Some((address, shown)) = under
            && self.drop_line(ui, &shown, &address)
        {
            let ctx = ui.ctx().clone();
            self.focus = Focus::Devices(i);
            self.open_device(&ctx, d);
        }
        if clicked {
            self.focus = Focus::Devices(i);
            // The tree node has already opened its folder.
            if d.block.is_some() || !tree {
                let ctx = ui.ctx().clone();
                self.open_device(&ctx, d);
            }
        }
        if self.focus == Focus::Devices(i) {
            let stroke = ui.visuals().selection.stroke;
            ui.painter().rect_stroke(r.rect.expand(1.0), 2.0, stroke, egui::StrokeKind::Outside);
            self.reader_on(&r);
            // Only when arriving from the keyboard: on every frame the mouse wheel
            // could not scroll away from the device.
            if std::mem::take(&mut self.scroll_to_device) {
                ui.scroll_to_rect(r.rect, None);
            }
        }
    }

    /// A closed row of the tree out of view (R2, audit 1.14): no drawing, only its place among the
    /// rows for the keys (`tree_rows`) and its room, `pitch` down the panel and `width` across.
    /// Its room takes one id, as the drawn row does, so the rows drawn after it keep theirs.
    fn row_out_of_view(&mut self, ui: &mut Ui, id: egui::Id, dir: String, pitch: f32, width: f32) {
        // A drag held on it while it was in view stops counting, as when the pointer leaves it.
        self.spring(ui, Rect::NOTHING, id);
        // Closed from now on, as when it is drawn the first time off the way to the open folder:
        // going into it later (the arrows, the grid) does not open it as a row never seen.
        if CollapsingState::load(ui.ctx(), id).is_none() {
            CollapsingState::load_with_default_open(ui.ctx(), id, false).store(ui.ctx());
        }
        self.tree_rows.push((id, dir));
        ui.allocate_space(egui::vec2(width, pitch - ui.spacing().item_spacing.y));
    }

    /// `salt` tells apart the same path shown in two blocks (devices and tree).
    /// `may_reveal`: this block may open by itself down to the current folder.
    /// Returns the name and whether it was clicked.
    pub(crate) fn tree_node(&mut self, ui: &mut Ui, salt: &str, dir: String, icon: Icon, label: &str, may_reveal: bool) -> (egui::Response, bool) {
        let id = ui.make_persistent_id((salt, &dir));
        self.tree_rows.push((id, dir.clone()));
        let on_path = self.dir.starts_with(&dir);
        // Open at the start: the current folder and its ancestors, only in the block containing
        // them (the root always). Only for a row drawn for the first time: egui keeps the state
        // of a row already drawn, open or closed.
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, on_path && (may_reveal || dir.is_empty()));
        // After a folder change (also from the grid) the ancestors reopen until the folder has
        // been shown; then they can be closed by hand. Not the folder itself: going down with
        // the arrows would open every node instead of moving to the next one.
        let selected = self.dir == dir;
        let reveal = may_reveal && self.reveal && on_path;
        if reveal && !selected {
            state.set_open(true);
        }
        let mut clicked = false;
        if in_computer(salt) {
            self.tree_scroll.tops.push(ui.cursor().top());
        }
        let header = state.show_header(ui, |ui| {
            // In the part receiving the keyboard: solid blue with white text; elsewhere faint.
            if self.focus == Focus::Tree {
                ui.visuals_mut().selection.bg_fill = crate::theme::solid(ui.visuals());
                ui.visuals_mut().selection.stroke.color = Color32::WHITE;
            } else {
                ui.visuals_mut().selection.bg_fill = selection_fill(ui, false);
            }
            let response = ui.selectable_label(selected, (icons::image(ui.ctx(), icon, TREE_ICON), label));
            let rect = response.rect;
            #[cfg(test)]
            DRAWN.with(|d| d.borrow_mut().push((dir.clone(), rect, response.id)));
            if reveal && selected {
                // "This computer" on whole rows (`tree_scroll_to_open`); the other blocks as egui does.
                if in_computer(salt) {
                    self.tree_scroll.reveal = Some(rect);
                } else {
                    // Across, as "This computer": the start of the row (ALBT).
                    ui.scroll_to_rect(start_of(rect, ui.clip_rect().width()), Some(egui::Align::Center));
                }
                self.reveal = false;
            }
            if response.clicked() {
                self.set_dir(dir.clone());
                clicked = true;
            }
            response.context_menu(|ui| {
                let items = self.item_menu(Some(dir.clone()), Some(Act::OpenDir(dir.clone())));
                if let Some(a) = context_menu(ui, items) {
                    self.act = Some(a);
                }
            });
            response
        });
        let open = header.is_open();
        let (triangle, name, _) = header.body(|ui| self.tree_body(ui, salt, &dir, (on_path, selected), may_reveal));
        // For a screen reader: the folder it opens and closes, and which it is now.
        triangle.widget_info(|| egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, true, label));
        ui.ctx().accesskit_node_builder(triangle.id, |node| node.set_expanded(open));
        let name = name.inner;
        let rect = name.rect;
        self.tree_row_said(&name, label, icon == Icon::Folder, (selected, open));
        self.drop_zone(ui, rect, To::Here(dir.clone()), label);
        // A click on the name also opens the node (the arrows do not, see above); so does a drag
        // held on it for a moment (#362).
        if (clicked || self.spring(ui, rect, id)) && let Some(mut state) = CollapsingState::load(ui.ctx(), id) {
            state.set_open(true);
            state.store(ui.ctx());
        }
        (name, clicked)
    }

    /// What is under the open node `dir` of the tree: its subfolders, or why they are not there.
    /// `on_path`, `selected`: `dir` was on the way to the open folder, or that folder, when its
    /// row was drawn.
    fn tree_body(&mut self, ui: &mut Ui, salt: &str, dir: &str, (on_path, selected): (bool, bool), may_reveal: bool) {
        match self.listings.get(dir) {
            Some(Ok(listing)) => {
                let mut size = None;
                let by_date = self.settings.sort_by == crate::settings::SortBy::Date;
                for child in rows_under(&listing.dirs, dir, &self.dir, by_date) {
                    // Only in the tree of "This computer": a phone's or a server's root is "" too.
                    #[cfg(feature = "shots")]
                    if self.base == "/" && crate::shots::tree_hides(dir, &child) {
                        continue;
                    }
                    let label = if source::is_trash(&child) { self.i18n.t("trash") } else { self.item_name(&child) };
                    let id = ui.make_persistent_id((salt, &child));
                    let closed = !self.dir.starts_with(&child) && closed_row(ui.ctx(), id);
                    if let Some(RowSize { pitch, beside }) = size
                        && closed
                        && !near_view(ui, pitch)
                    {
                        if in_computer(salt) {
                            self.tree_scroll.tops.push(ui.cursor().top());
                        }
                        self.row_out_of_view(ui, id, child, pitch, beside + name_width(ui, &label));
                        continue;
                    }
                    let at = ui.cursor().min;
                    let rect = self.tree_node(ui, salt, child, Icon::Folder, &label, may_reveal).0.rect;
                    if size.is_none() && closed && closed_row(ui.ctx(), id) {
                        size = Some(RowSize { pitch: ui.cursor().top() - at.y, beside: rect.right() - at.x - name_width(ui, &label) });
                    }
                }
            }
            // Not readable on the way to the open folder (a server's "/"): the way down still shows.
            Some(Err(_)) if on_path && !selected => {
                let child = next_on_path(dir, &self.dir);
                let label = self.item_name(&child);
                self.tree_node(ui, salt, child, Icon::Folder, &label, may_reveal);
            }
            // Only the start of the message, on one line: the whole one is in the grid (the red
            // paragraph under a phone that is not there filled the column, Piero 20/11).
            Some(Err(e)) => {
                crate::theme::one_line(ui, crate::error_bar::short_text(ui, e), e.as_str());
            }
            None => {
                self.request_listing(dir);
                ui.spinner();
            }
        }
    }
}

/// The `salt` (`App::tree_node`) of the internal disks of Linux, under the tree of "/".
const INTERNAL: &str = "internal-disk";

/// Whether a row of `salt` is in the scrolling tree of "This computer".
fn in_computer(salt: &str) -> bool {
    salt == "tree" || salt == INTERNAL
}

/// The room a closed row of the tree takes, measured on one drawn (R2): down the panel, with the
/// space after it, and across it besides its name.
#[derive(Clone, Copy)]
struct RowSize {
    pitch: f32,
    beside: f32,
}

/// Whether the row `id` of the tree is closed, with nothing under it to draw, not even closing.
fn closed_row(ctx: &egui::Context, id: egui::Id) -> bool {
    CollapsingState::load(ctx, id).is_none_or(|s| !s.is_open() && s.openness(ctx) <= 0.0)
}

/// How wide `label` is written on a row of the tree or of a list of folders.
fn name_width(ui: &Ui, label: &str) -> f32 {
    egui::WidgetText::from(label).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button).size().x
}

/// Whether a row `pitch` high at the cursor of `ui` is in view or next to it, one row above or
/// below (R2): those are drawn, so the keys find the next row there.
pub(crate) fn near_view(ui: &Ui, pitch: f32) -> bool {
    let (top, clip) = (ui.cursor().top(), ui.clip_rect());
    top + 2.0 * pitch > clip.top() && top - pitch < clip.bottom()
}

/// A path of this computer as the panel shows it: with this system's separators ("C:\\Users/me/"
/// was shown as stored), without the last one.
fn shown(d: &str) -> String {
    d.replace('/', std::path::MAIN_SEPARATOR_STR).trim_end_matches(std::path::MAIN_SEPARATOR).to_string()
}

/// Whether `path` is a disk of this computer: a mount point on Linux ("/run/media/me/STICK/"), a
/// drive on Windows ("E:\"); not a phone opened directly ("mtp://…"), nor an unmounted partition
/// (no path).
fn local_disk(path: &str) -> bool {
    !path.is_empty() && !path.contains("://")
}

/// Whether the folder `dir` of this computer is inside the disk `root`; on Windows the drive
/// letter in any case.
fn inside(dir: &str, root: &str) -> bool {
    if root.starts_with('/') {
        dir.starts_with(root)
    } else {
        dir.get(..root.len()).is_some_and(|p| p.eq_ignore_ascii_case(root))
    }
}

/// The "This computer" tree scrolling by itself to the folder open (`tree_scroll_to_open`).
#[derive(Default)]
pub(crate) struct TreeScroll {
    /// The tops of its rows drawn in this frame, on the screen.
    tops: Vec<f32>,
    /// The row of the folder open, drawn in this frame, to be shown.
    reveal: Option<Rect>,
    /// Where to scroll it in the next frame, from the top left of its rows.
    next: Option<egui::Vec2>,
}

/// The start of the row `row` that the tree scrolls by itself to show in a view `view` wide: up to
/// half the view, so that a very long name (a share mounted by GNOME, `smb-share:server=…`) does not
/// take the tree across to its middle, the other names read only in part (ALBT, Piero 9/12).
fn start_of(row: Rect, view: f32) -> Rect {
    Rect::from_min_max(row.min, egui::pos2(row.min.x + row.width().min(view / 2.0), row.max.y))
}

/// How far the tree scrolls down by itself to show a row (`wanted`, from the top of its rows): up
/// to the top of the row there (one of `tops`, from the top of the rows), so that the first row
/// shown is whole (Piero, 9/12); never beyond `max`, the most it can scroll.
fn whole_rows(wanted: f32, tops: &[f32], max: f32) -> f32 {
    let wanted = wanted.clamp(0.0, max.max(0.0));
    tops.iter().copied().filter(|t| *t <= wanted + 0.5).fold(0.0, f32::max)
}

/// Whether the folder `dir` of this computer is on one of the external disks among `devices` (a
/// USB stick): it is shown under the disk, not under "This computer" (#314), also on Windows
/// (WD: "E:\prova-377/" was under both).
fn on_external_disk(devices: &[Device], dir: &str) -> bool {
    devices.iter().any(|e| !e.internal && local_disk(&e.path) && inside(dir, &e.path))
}

/// The folders of this computer last open (`last_dirs`), for "This computer" to go back there,
/// in natural order: not those of a phone or a server, nor those on an external disk among
/// `devices`, nor those of a share of the network (one of `shares`, or `\\server\share\`: under
/// its row of the Network block, Piero 9/12), nor the `home` folder again.
fn computer_folders(last_dirs: &HashMap<String, String>, devices: &[Device], shares: &[Share], home: &str) -> Vec<String> {
    // Also a folder of a share kept as the computer's: opened before the shares were known (at
    // the start, in a share).
    let network = |base: &str, d: &str| shares.iter().any(|s| s.path == base) || crate::network::share_of(base).is_some() || crate::network::mount_holding(shares, d).is_some();
    let mut last: Vec<&String> = last_dirs.iter().filter(|(base, d)| !base.contains("://") && !network(base, d) && !on_external_disk(devices, d)).map(|(_, d)| d).collect();
    last.sort_by(|a, b| source::natural(a, b));
    last.into_iter().filter(|d| !shown(d).eq_ignore_ascii_case(&shown(home))).cloned().collect()
}

/// Where a click on the device at `path` opens, if it is a disk of this computer: the folder
/// last visited on it (#314), if it is still there (`is_dir`; another stick of the same label,
/// or the folder removed elsewhere: its root, audit 27/11 F.12). `None` for a phone opened
/// directly. Also on Windows (WU, Piero 4/12: a click on "E:" opened its root).
fn disk_start(last_dirs: &HashMap<String, String>, path: &str, is_dir: impl Fn(&str) -> bool) -> Option<String> {
    if !local_disk(path) {
        return None;
    }
    let last = crate::navigation::folder_under(last_dirs, path).map(|(full, _)| full).filter(|full| is_dir(full));
    Some(last.unwrap_or_else(|| path.to_string()))
}

/// The subfolder of `dir` on the way to `open` (both ending in "/", `dir` an ancestor of `open`).
fn next_on_path(dir: &str, open: &str) -> String {
    let rest = &open[dir.len()..];
    format!("{dir}{}", rest.find('/').map_or(rest, |i| &rest[..=i]))
}

/// The folders under the open node `dir` of the tree: those listed (`dirs`) and, in its place by
/// name, the one on the way to the folder `open` when the listing leaves it out (a hidden folder,
/// ".cache/": the way down to the folder in use shows as through any other, AN). Not a folder
/// listed in other capitals (an address typed on Windows). The trash of a folder, which the listing
/// leaves out too, is a row only while it is open (Q59), named as the trash (`tree_body`).
/// `by_date`: `dirs` in the grid's order by date, put back by name here.
fn rows_under(dirs: &[String], dir: &str, open: &str, by_date: bool) -> Vec<String> {
    let mut rows = dirs.to_vec();
    // The tree keeps its folders by name, also while the grid has them by date (Piero, 7/12:
    // the sorting is the grid's).
    if by_date {
        rows.sort_by(|a, b| source::natural(a, b));
    }
    let inside = open.len() > dir.len() && open.starts_with(dir);
    // Name against name: whole paths would go through the folder they share at every one listed.
    let listed = |name: &str| dirs.iter().any(|d| d.strip_prefix(dir).is_some_and(|n| source::same_name(n, name)));
    let way = inside.then(|| next_on_path(dir, open)).filter(|w| !listed(&w[dir.len()..]));
    if let Some(way) = way {
        rows.insert(rows.partition_point(|d| source::natural(d, &way).is_lt()), way);
    }
    rows
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use eframe::egui::{self, Key, Rect};

    use super::{DRAWN, Focus};
    use crate::devices::Device;
    use crate::network::Share;

    /// #130: Edit… of a saved server in the panel, after another window changed the master
    /// password: the password asked first, not the server manager on an empty list.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn edit_after_a_master_password_changed_elsewhere() {
        use crate::audit_family_1::own_folder;
        if own_folder("tree::tests::edit_after_a_master_password_changed_elsewhere") {
            return;
        }
        let mut h = crate::server_manager::changed_elsewhere("tree-elsewhere");
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = |h: &crate::audit_family_1::Harness, text: &str| h.painted.iter().find(|(s, _)| s == text).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("{text:?} not painted"));
        let row = at(&h, "Home NAS");
        h.click_with(row, egui::PointerButton::Secondary);
        let edit = at(&h, &h.app.i18n.t("srv-edit"));
        h.click(edit);
        crate::server_manager::password_asked(&h);
    }

    /// Audit 8/12 T8.5 (b): another window added a server at the top of the file, this panel still
    /// shows the old list: Edit… of a row opens the server manager on that server, not on the one
    /// now in its place in the file.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn edit_opens_its_own_server() {
        use crate::audit_family_1::own_folder;
        if own_folder("tree::tests::edit_opens_its_own_server") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("tree-edit-own", &["a.jpg"]));
        let server = |name: &str| crate::servers::Saved { name: name.into(), scheme: "ftp".into(), host: format!("{}.invalid", name.to_lowercase()), ..Default::default() };
        let (first, second, added) = (server("First"), server("Second"), server("Added"));
        h.app.saved_servers = vec![first.clone(), second.clone()];
        crate::servers::save(&[added, first, second]).unwrap();
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = |h: &crate::audit_family_1::Harness, text: &str| h.painted.iter().find(|(s, _)| s == text).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("{text:?} not painted"));
        let row = at(&h, "Second");
        h.click_with(row, egui::PointerButton::Secondary);
        let edit = at(&h, &h.app.i18n.t("srv-edit"));
        h.click(edit);
        let f = h.app.server_manager.as_ref().expect("the server manager not open");
        assert_eq!(f.chosen.and_then(|i| f.servers.get(i)).map(|s| s.name.as_str()), Some("Second"), "another server chosen");
    }

    /// Audit 30/12 N52.2: Disconnect of a server is off while a deletion or another job may be using the connection, as
    /// during a copy.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn no_disconnect_during_a_job() {
        if crate::audit_family_1::own_folder("tree::tests::no_disconnect_during_a_job") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("tree-off", &["a.jpg"]));
        assert!(!h.app.server_in_use());
        h.app.deleting.left = 3;
        assert!(h.app.server_in_use(), "during a deletion");
        h.app.deleting.left = 0;
        assert!(!h.app.server_in_use());
    }

    fn disk(path: &str, internal: bool) -> Device {
        Device { name: "Stick".into(), path: path.into(), phone: false, serial: None, block: None, internal }
    }

    /// A folder of a USB stick goes under the stick, not under "This computer" too, on Linux
    /// and on Windows (WD: `E:\prova-377` under both, prova W3 of 4/12). The names are made up.
    #[test]
    fn a_stick_folder_only_under_the_stick() {
        let at = |k: &str, v: &str| (k.to_string(), v.to_string());
        // As stored on Windows: the source's base ("E:\") and the folder ("prova-377/").
        let last = HashMap::from([at("E:\\", "E:\\prova-377/"), at("C:\\", "C:\\prova-377/Foto/")]);
        let devices = [disk("E:\\", false), disk("C:\\", true)];
        assert_eq!(super::computer_folders(&last, &devices, &[], "C:\\Users\\me"), ["C:\\prova-377/Foto/"]);
        // Linux: the stick's mount point.
        let last = HashMap::from([at("/run/media/me/STICK/", "/run/media/me/STICK/DCIM/"), at("/", "/home/me/Pictures/")]);
        let devices = [disk("/run/media/me/STICK/", false)];
        assert_eq!(super::computer_folders(&last, &devices, &[], "/home/me"), ["/home/me/Pictures/"]);
        // Unplugged, or never a device: under "This computer".
        assert_eq!(super::computer_folders(&last, &[], &[], "/home/me").len(), 2);
        // An unmounted partition has no path: it holds nothing.
        let unmounted = Device { block: Some("/dev/sdb1".into()), ..disk("", false) };
        assert_eq!(super::computer_folders(&last, &[unmounted], &[], "/home/me").len(), 2);
    }

    /// ALBT: the part of a row the tree scrolls by itself to show: a short row whole, of a long one
    /// its start, half the view wide.
    #[test]
    fn the_start_of_a_long_row() {
        let row = |x: f32, w: f32| Rect::from_min_size(egui::pos2(x, 100.0), egui::vec2(w, 20.0));
        assert_eq!(super::start_of(row(40.0, 80.0), 240.0), row(40.0, 80.0));
        assert_eq!(super::start_of(row(40.0, 1400.0), 240.0), row(40.0, 120.0));
        assert_eq!(super::start_of(row(400.0, 1400.0), 240.0), row(400.0, 120.0), "deep in the tree, its start");
    }

    /// The offset of the tree scrolled by itself: up to the top of a row, within what it can scroll.
    #[test]
    fn whole_rows_only() {
        let tops = [0.0, 23.0, 46.0, 69.0, 92.0];
        assert_eq!(super::whole_rows(30.5, &tops, 200.0), 23.0);
        assert_eq!(super::whole_rows(46.2, &tops, 200.0), 46.0);
        assert_eq!(super::whole_rows(-12.0, &tops, 200.0), 0.0, "above the first row");
        assert_eq!(super::whole_rows(80.0, &tops, 50.0), 46.0, "beyond what it can scroll");
        assert_eq!(super::whole_rows(80.0, &tops, -10.0), 0.0, "the tree all in sight");
    }

    /// Piero, 9/12: the tree scrolled by itself to the folder open stops on whole rows, its first
    /// row shown never cut at the top (the side panel's picture had "/" half shown). Several
    /// heights of the window, as the room of the tree changes with the blocks above it; the user's
    /// own scrolling is not changed.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_tree_scrolls_by_itself_to_whole_rows() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("tree::tests::the_tree_scrolls_by_itself_to_whole_rows") {
            return;
        }
        const N: usize = 40;
        let root = folder("tree-whole", &["a.png"]);
        for i in 0..N {
            std::fs::create_dir(root.join(format!("d{i:02}"))).unwrap();
        }
        let mut h = Harness::new(&root);
        let here = h.app.dir.clone();
        h.until(|app| app.tree_rows.iter().filter(|(_, d)| d.starts_with(&here)).count() > N, "the subfolders rows of the tree");
        for (k, height) in [600.0, 609.0, 618.0, 627.0, 636.0, 645.0].into_iter().enumerate() {
            h.size = egui::vec2(1280.0, height);
            let name = format!("d{:02}", 20 + k);
            h.app.set_dir(format!("{here}{name}/"));
            h.until(|app| !app.reveal, "the folder open shown in the tree");
            // The scrolling may glide (egui's animation): its end.
            for _ in 0..90 {
                h.frame(Vec::new());
            }
            h.keep_painted = true;
            h.frame(Vec::new());
            let painted: Vec<(&String, &Rect, &Rect)> = h.painted.iter().zip(&h.painted_clip).map(|((t, r), c)| (t, r, c)).collect();
            let (_, open, clip) = painted.iter().find(|(t, _, c)| **t == name && c.left() < 400.0).copied().unwrap_or_else(|| panic!("{height}: {name} not painted"));
            assert!(clip.contains_rect(*open), "{height}: the folder open not in sight");
            let cut: Vec<&String> = painted.iter().filter(|(_, r, c)| *c == clip && r.top() < clip.top() - 0.5 && r.bottom() > clip.top() + 0.5).map(|(t, _, _)| *t).collect();
            assert!(cut.is_empty(), "{height}: {cut:?} cut at the top of the tree");
            h.keep_painted = false;
        }
    }

    /// P241 of the 0.80.0: a folder moved in part (a file of it not read), into the folder open: the
    /// tree stays where it is, the folder open in sight in every frame. The listings of all the
    /// folders above the file left were dropped, "/" included: the tree, a spinner in its place,
    /// scrolled to its top. Read again: the destination and, among the folders the move changed,
    /// the one open in the tree; one closed there is let go, and nothing above them is read.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_moved_in_part_leaves_the_tree_in_place() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("tree::tests::a_folder_moved_in_part_leaves_the_tree_in_place") {
            return;
        }
        const N: usize = 40;
        let root = folder("tree-part", &["a.png"]);
        for i in 0..N {
            std::fs::create_dir(root.join(format!("d{i:02}"))).unwrap();
        }
        folder("tree-part/d20/trip", &["left.png"]);
        let mut h = Harness::new(&root);
        h.size = egui::vec2(1280.0, 600.0);
        let here = h.app.dir.clone();
        let (from, trip, to) = (format!("{here}d20/"), format!("{here}d20/trip/"), format!("{here}d25/"));
        for from_open in [true, false] {
            for dir in [&trip, &to] {
                h.app.set_dir(dir.clone());
                h.until(|app| !app.reveal && app.listing_pending.is_empty(), "the folder open shown in the tree");
                settle(&mut h);
            }
            for (id, dir) in h.app.tree_rows.clone() {
                if dir == trip || dir == from {
                    let mut state = egui::collapsing_header::CollapsingState::load(&h.ctx, id).unwrap();
                    state.set_open(from_open && dir == from);
                    state.store(&h.ctx);
                }
            }
            settle(&mut h);
            assert!([&from, &trip].iter().all(|d| h.app.listings.contains_key(*d)), "read before the move");
            let p = std::sync::Arc::new(crate::transfer::Progress::default());
            p.tops.set([from.clone(), to.clone()]).unwrap();
            p.failed.lock().unwrap().push((format!("{trip}left.png"), ("error-detail", "made up".into())));
            h.app.transfer = Some((p, true, h.app.base.clone(), to.clone()));
            h.keep_painted = true;
            h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Ok(()))).unwrap();
            // The readings started in that frame, not those still on their way after it: a quick
            // disk answers within it.
            crate::loader::LISTED.with(|l| l.borrow_mut().clear());
            h.frame(Vec::new());
            assert!(h.app.transfer.is_none(), "the end of the move taken in");
            let mut read = crate::loader::LISTED.with(|l| l.take());
            read.sort();
            read.dedup();
            let trip_kept = h.app.listings.contains_key(&trip);
            for k in 0..90 {
                let seen = h.painted.iter().zip(&h.painted_clip).any(|((t, r), c)| t == "d25" && c.left() < 400.0 && c.contains_rect(*r));
                assert!(seen, "frame {k}: the folder open not in sight in the tree (d20/ open: {from_open})");
                h.frame(Vec::new());
            }
            let wanted = if from_open { vec![from.clone(), to.clone()] } else { vec![to.clone()] };
            assert_eq!(read, wanted, "the folders read again (d20/ open in the tree: {from_open})");
            assert!(!trip_kept, "a folder changed and closed in the tree, kept as it was");
            h.keep_painted = false;
            h.app.notice = None;
        }
    }

    /// Piero, 9/12: a folder of a share of the network goes under its row of the Network block,
    /// not under "This computer" too: a share mounted on Linux, a drive mapped to it or the share
    /// by its address on Windows. The names are made up.
    #[test]
    fn a_share_folder_only_under_its_row() {
        let at = |k: &str, v: &str| (k.to_string(), v.to_string());
        let last = HashMap::from([
            at("/", "/home/me/Pictures/"),
            at("/mnt/nas-prova/", "/mnt/nas-prova/2024/"),
            at("Z:\\", "Z:\\Film/"),
            at("\\\\nas-prova\\foto\\", "\\\\nas-prova\\foto\\2023/"),
            at("C:\\", "C:\\Foto/"),
        ]);
        let share = |path: &str| Share { name: "nas-prova".into(), path: path.into(), unc: None };
        let shares = [share("/mnt/nas-prova/"), share("Z:\\")];
        let mut got = super::computer_folders(&last, &[], &shares, "/home/me");
        got.sort();
        assert_eq!(got, ["/home/me/Pictures/", "C:\\Foto/"]);
        // Opened in a share before the shares were known: kept as the computer's, shown under its row.
        let last = HashMap::from([at("/", "/mnt/nas-prova/vecchia/")]);
        assert!(super::computer_folders(&last, &[], &shares, "/home/me").is_empty());
    }

    /// ALBT (Piero, 10/12): a share of the Network block open, "This computer" does not open by
    /// itself down to it (all of /run/user/… on Linux): its row of the Network block shows it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_share_open_not_revealed_in_the_tree() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("tree::tests::a_share_open_not_revealed_in_the_tree") {
            return;
        }
        let root = folder("tree-share", &["a.png"]);
        std::fs::create_dir_all(root.join("gvfs/media/2024")).unwrap();
        let mut h = Harness::new(&root);
        let here = h.app.dir.clone();
        let gvfs = format!("{here}gvfs/");
        h.until(|app| app.tree_rows.iter().any(|(_, d)| *d == gvfs), "the test folder open in the tree");
        // The shares of this computer, sent once at the start by `network::watch`, taken in first.
        h.frame(Vec::new());
        h.frame(Vec::new());
        h.app.shares.network = vec![Share { name: "media (nas)".into(), path: format!("/{gvfs}media/"), unc: None }];
        h.app.set_dir(format!("{gvfs}media/2024/"));
        settle(&mut h);
        assert_eq!(h.app.shares.network.len(), 1, "the shares of this computer in place of the test one");
        let opened: Vec<String> = h.app.tree_rows.iter().map(|(_, d)| d.clone()).filter(|d| d.starts_with(&gvfs)).collect();
        assert_eq!(opened, [gvfs], "the tree opened by itself into the share");
    }

    /// LDI: a disk inside mounted by Linux has its row under "This computer": a click opens it
    /// there, "/" not opened by itself down to it; unmounted, its row goes and the home folder
    /// opens.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_internal_disk_under_this_computer() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("tree::tests::an_internal_disk_under_this_computer") {
            return;
        }
        let root = folder("tree-internal", &["a.png"]);
        std::fs::create_dir_all(root.join("mnt/disk/2024/sea")).unwrap();
        let mut h = Harness::new(&root);
        let here = h.app.dir.clone();
        // The devices and the shares of this computer, sent at the start, taken in first.
        h.frame(Vec::new());
        h.frame(Vec::new());
        let path = format!("{here}mnt/disk/");
        h.app.devices = vec![Device { name: "Fake disk".into(), ..disk(&format!("/{path}"), true) }];
        h.until(|app| !app.reveal, "the folder open shown in the tree");
        settle(&mut h);
        let below = |h: &Harness| h.app.tree_rows.iter().map(|(_, d)| d.clone()).filter(|d| d.starts_with(&path)).collect::<Vec<_>>();
        assert_eq!(below(&h), [path.as_str()], "its row, closed");
        // Its row comes after the whole tree of "/", open here down to the test's folder: as many
        // rows above it as this computer has folders on the way, and the tree scrolled across to
        // the folder open, its first rows cut on the left (the middle of the disk's name was out of
        // the panel: a click there opened nothing). "/" closed by hand, as with its arrow: the two
        // rows alone, in sight whatever this computer holds.
        let (slash, _) = h.app.tree_rows.iter().find(|(_, d)| d.is_empty()).expect("no row for \"/\"");
        let mut state = egui::collapsing_header::CollapsingState::load(&h.ctx, *slash).unwrap();
        state.set_open(false);
        state.store(&h.ctx);
        settle(&mut h);
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = |h: &Harness, text: &str| h.painted.iter().find(|(s, r)| s == text && r.left() < 400.0).map(|(_, r)| r.center());
        assert!(at(&h, &h.app.i18n.t("devices").to_uppercase()).is_none(), "among the devices to unplug");
        let row = at(&h, "Fake disk").expect("no row for the disk inside");
        assert!(h.visible("Fake disk"), "the row of the disk inside not in sight");
        h.click(row);
        assert_eq!(h.app.dir, path);
        h.app.set_dir(format!("{path}2024/sea/"));
        settle(&mut h);
        let sub = |s: &str| format!("{path}{s}");
        assert_eq!(below(&h), [path.clone(), sub("2024/"), sub("2024/sea/")], "open once, under its own row");
        h.app.tx.send(crate::loader::Msg::Devices(Vec::new())).unwrap();
        h.frame(Vec::new());
        settle(&mut h);
        assert!(!h.app.dir.starts_with(&path), "still in the disk unmounted");
        assert_eq!(h.app.error, Some(h.app.i18n.t_plain("place-unreached-home", &[("place", "Fake disk")])));
        assert!(at(&h, "Fake disk").is_none(), "the row of a disk unmounted");
    }

    /// ALBT (Piero, 9/12): a folder of this computer with a very long name open, the tree does not
    /// slide across to the middle of its name: the other folders beside it are still read whole.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_long_name_open_does_not_slide_the_tree() {
        if crate::audit_family_1::own_folder("tree::tests::a_long_name_open_does_not_slide_the_tree") {
            return;
        }
        long_name_open("tree-long", false);
    }

    /// ALBT, on a USB stick: its tree in the Devices block does not slide either.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_long_name_open_does_not_slide_a_stick() {
        if crate::audit_family_1::own_folder("tree::tests::a_long_name_open_does_not_slide_a_stick") {
            return;
        }
        long_name_open("tree-long-stick", true);
    }

    /// A folder with a very long name opened beside "aaa" and "zzz", in "This computer" or on a
    /// stick (`stick`): both still in sight, whole, in the panel.
    fn long_name_open(name: &str, stick: bool) {
        use crate::audit_family_1::{Harness, folder};
        let root = folder(name, &["a.png"]);
        // A made-up name, as long as a share mounted by GNOME with a long one.
        let long = format!("smb-share:server=nas-prova,share={}", "cartella-finta-".repeat(12));
        for d in ["aaa", "zzz", long.as_str()] {
            std::fs::create_dir(root.join(d)).unwrap();
        }
        let mut h = Harness::new(&root);
        let here = h.app.dir.clone();
        h.until(|app| app.tree_rows.iter().filter(|(_, d)| d.starts_with(&here)).count() > 3, "the subfolders rows of the tree");
        if stick {
            // The devices of this computer, sent at the start, taken in first; then the test's stick.
            h.frame(Vec::new());
            h.frame(Vec::new());
            h.app.devices = vec![Device { path: format!("/{here}"), ..disk("", false) }];
        }
        h.app.set_dir(format!("{here}{long}/"));
        h.until(|app| !app.reveal, "the folder open shown in the tree");
        // The scrolling may glide (egui's animation): its end.
        for _ in 0..90 {
            h.frame(Vec::new());
        }
        h.keep_painted = true;
        h.frame(Vec::new());
        assert!(!stick || h.app.devices.len() == 1, "the devices of this computer in place of the test's stick");
        for name in ["aaa", "zzz"] {
            let (r, clip) = h.painted.iter().zip(&h.painted_clip).find(|((t, _), c)| t == name && c.left() < 400.0).map(|((_, r), c)| (*r, *c)).unwrap_or_else(|| panic!("{name} not painted in the panel"));
            assert!(clip.expand(0.5).contains_rect(r), "{name} cut: drawn at {r:?}, the panel shows {clip:?}");
        }
    }

    /// A click on a stick opens the folder last visited on it, if it is still there, otherwise
    /// its root, on Linux and on Windows (WU, Piero 4/12); a phone opened directly has its own
    /// way back (`open_back`). The names are made up.
    #[test]
    fn a_stick_opens_at_its_last_folder() {
        let at = |k: &str, v: &str| (k.to_string(), v.to_string());
        let last = HashMap::from([at("E:\\", "E:\\prova-377/"), at("/run/media/me/STICK/", "/run/media/me/STICK/DCIM/")]);
        let start = |path: &str, there: bool| super::disk_start(&last, path, |_| there);
        assert_eq!(start("E:\\", true).as_deref(), Some("E:\\prova-377/"));
        assert_eq!(start("E:\\", false).as_deref(), Some("E:\\"), "a folder gone: the root");
        assert_eq!(start("F:\\", true).as_deref(), Some("F:\\"), "nothing remembered there");
        assert_eq!(start("/run/media/me/STICK/", true).as_deref(), Some("/run/media/me/STICK/DCIM/"));
        assert_eq!(start("/run/media/me/STICK/", false).as_deref(), Some("/run/media/me/STICK/"));
        assert_eq!(start("mtp://SERIAL1234/", true), None);
    }

    /// R2 (audit 1.14): a folder of thousands of subfolders open in the tree draws only the rows
    /// in view. Every subfolder is still a row for the keys, in its place and with the same id,
    /// and the arrows go on past the bottom of the panel, which follows them.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn only_the_rows_in_view_drawn() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("tree::tests::only_the_rows_in_view_drawn") {
            return;
        }
        const N: usize = 3000;
        let root = folder("many-folders", &["a.png"]);
        for i in 0..N {
            std::fs::create_dir(root.join(format!("d{i:04}"))).unwrap();
        }
        let mut h = Harness::new(&root);
        let here = h.app.dir.clone();
        let sub = |i: usize| format!("{here}d{i:04}/");
        h.until(|app| matches!(app.listings.get(&app.dir), Some(Ok(l)) if l.dirs.len() == N), "the subfolders listed");
        // The way down to the test folder, also through a hidden folder (a temporary folder in
        // `~/.cache`), which the listings leave out (`rows_under`).
        h.until(|app| app.tree_rows.iter().any(|(_, d)| *d == here), "the way down to the test folder");
        h.app.set_dir(sub(1500));
        let (_, rows) = settle(&mut h);
        let kids = h.app.tree_rows.iter().filter(|(_, d)| d.starts_with(&here) && *d != here).count();
        assert_eq!(kids, N, "every subfolder a row for the keys");
        // Gone into from elsewhere, a subfolder stays closed, as one drawn closed before: the
        // arrows go on to the next one, not into it.
        let (id, _) = h.app.tree_rows.iter().find(|(_, d)| *d == sub(1500)).unwrap();
        let state = egui::collapsing_header::CollapsingState::load(&h.ctx, *id);
        assert!(state.is_some_and(|s| !s.is_open()), "d1500 opened by going into it");
        // In its place: the rows above it take the room they took drawn.
        let (top, _) = row(&rows, &here);
        let (a, _) = row(&rows, &sub(1500));
        // Not from d1500, open with nothing under it.
        let pitch = row(&rows, &sub(1502)).0.top() - row(&rows, &sub(1501)).0.top();
        assert!((a.top() - top.top() - 1501.0 * pitch).abs() < 1.0, "d1500 at {} from its folder, {pitch} a row", a.top() - top.top());
        let (_, id) = row(&rows, &sub(1505));
        h.app.set_dir(sub(1510));
        let (took, rows) = settle(&mut h);
        eprintln!("R2, tree: {} rows drawn of {N} in {took:?}", rows.len());
        assert_eq!(row(&rows, &sub(1505)).1, id, "the same row with another id after a scroll");
        // The arrows past the bottom of the panel: the panel follows.
        h.app.focus = Focus::Tree;
        for _ in 0..40 {
            h.key(Key::ArrowDown);
        }
        assert_eq!(h.app.dir, sub(1550));
        let (_, last) = settle(&mut h);
        let (r, _) = row(&last, &sub(1550));
        assert!(r.top() >= 0.0 && r.bottom() <= h.size.y, "the folder reached with the arrows out of view: {r:?}");
        assert!(rows.len() < 200, "{} rows drawn in one frame, {took:?}", rows.len());
        menu_and_wheel(&mut h, &sub(1550), r);
    }

    /// AN: the way to a folder open inside a hidden folder (".inside/", which the listings leave
    /// out) shows in the tree as through any other folder, open down to the folder in use and in
    /// its place by name; the hidden folders next to it stay out, and so does it once left.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_way_through_a_hidden_folder_shown() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("tree::tests::the_way_through_a_hidden_folder_shown") {
            return;
        }
        let root = folder("hidden-way", &[]);
        for other in [".other", "b", "Z"] {
            std::fs::create_dir(root.join(other)).unwrap();
        }
        let mut h = Harness::new(&folder("hidden-way/.inside/x/y", &["a.png"]));
        let here = h.app.dir.clone();
        let top = here.strip_suffix(".inside/x/y/").unwrap().to_string();
        let at = |sub: &str| format!("{top}{sub}");
        h.until(|app| app.tree_rows.iter().any(|(_, d)| *d == here), "the open folder a row of the tree");
        let (_, rows) = settle(&mut h);
        let (r, _) = row(&rows, &here);
        assert!(r.top() >= 0.0 && r.bottom() <= h.size.y, "the open folder out of view: {r:?}");
        // Every step of the way a row, the hidden one among the folders listed next to it.
        let under = |h: &Harness, dir: &str| -> Vec<String> { h.app.tree_rows.iter().filter(|(_, d)| d.starts_with(dir) && d != dir).map(|(_, d)| d.clone()).collect() };
        assert_eq!(under(&h, &top), [at(".inside/"), at(".inside/x/"), here.clone(), at("b/"), at("Z/")]);
        // The arrows go up the way as on any other, also onto the hidden folder.
        h.app.focus = Focus::Tree;
        h.key(Key::ArrowUp);
        h.key(Key::ArrowUp);
        assert_eq!(h.app.dir, at(".inside/"));
        settle(&mut h);
        assert_eq!(under(&h, &top), [at(".inside/"), at(".inside/x/"), here, at("b/"), at("Z/")]);
        // Left for a folder next to it, it is a hidden folder as the others.
        h.app.set_dir(at("b/"));
        settle(&mut h);
        assert_eq!(under(&h, &top), [at("b/"), at("Z/")]);
    }

    /// The rows of the tree drawn in a frame, as the test drew them (`DRAWN`).
    type Rows = Vec<(String, Rect, egui::Id)>;

    /// Frames until a scroll of the tree is over; how long the last one took, and its rows.
    fn settle(h: &mut crate::audit_family_1::Harness) -> (std::time::Duration, Rows) {
        for _ in 0..60 {
            h.frame(Vec::new());
        }
        DRAWN.with(|d| d.borrow_mut().clear());
        let start = std::time::Instant::now();
        h.frame(Vec::new());
        (start.elapsed(), DRAWN.with(|d| d.take()))
    }

    /// Where the row of `dir` was drawn, and the id of its name.
    fn row(rows: &Rows, dir: &str) -> (Rect, egui::Id) {
        rows.iter().find(|(d, ..)| d == dir).map(|(_, r, id)| (*r, *id)).unwrap_or_else(|| panic!("{dir} not drawn"))
    }

    /// The right-click menu of the folder `dir`, drawn at `r`: the wheel does not scroll the
    /// panel under it, so its row stays drawn and the menu open; with no menu it scrolls.
    fn menu_and_wheel(h: &mut crate::audit_family_1::Harness, dir: &str, r: Rect) {
        let at = r.center();
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.frame(vec![ev(true)]);
        h.frame(vec![ev(false)]);
        h.frame(Vec::new());
        assert!(egui::Popup::is_any_open(&h.ctx), "the menu of {dir} open");
        let wheel = || egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 3000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
        let over = egui::Event::PointerMoved(egui::pos2(at.x, h.size.y / 2.0 + 150.0));
        h.frame(vec![over.clone(), wheel()]);
        let (_, after) = settle(h);
        let moved = row(&after, dir).0.top() - r.top();
        // Other tests make and delete folders next to this one's, each a row of the tree above: a few
        // rows are not the wheel, which would send this one out of the panel.
        assert!(egui::Popup::is_any_open(&h.ctx) && moved.abs() < 200.0, "the menu open, the panel still: {dir} moved by {moved}");
        // The same wheel with no menu open scrolls the panel.
        h.key(Key::Escape);
        h.frame(vec![over, wheel()]);
        let (_, after) = settle(h);
        assert!(after.iter().all(|(d, rect, _)| d != dir || rect.top() != r.top()), "the wheel did not scroll the panel");
    }

    /// AN: under an open node, the folder on the way to the open one is a row also when the
    /// listing leaves it out, in its place by name; nothing is added off the way, for a folder
    /// listed (in any capitals); the trash of a folder only while it is open (Q59).
    #[test]
    fn a_folder_left_out_on_the_way_is_a_row() {
        let dirs = ["home/me/b/".to_string(), "home/me/Z/".to_string()];
        let rows = |open: &str| super::rows_under(&dirs, "home/me/", open, false);
        assert_eq!(rows("home/me/.cache/x/"), ["home/me/.cache/", "home/me/b/", "home/me/Z/"]);
        assert_eq!(rows("home/me/.cache/"), ["home/me/.cache/", "home/me/b/", "home/me/Z/"]);
        // Not listed for another reason (made a moment ago): between its neighbours, or last.
        assert_eq!(rows("home/me/c 2/"), ["home/me/b/", "home/me/c 2/", "home/me/Z/"]);
        assert_eq!(rows("home/me/zz/top/"), ["home/me/b/", "home/me/Z/", "home/me/zz/"]);
        // Listed, the open folder itself, a folder elsewhere: the listing as it is.
        for open in ["home/me/b/x/", "home/me/", "home/", "home/you/.cache/", ""] {
            assert_eq!(rows(open), dirs, "{open:?}");
        }
        // Listed in other capitals (an address typed on Windows): no second row.
        assert_eq!(rows("home/me/B/x/"), dirs);
        // The trash of a folder: a row while it, or a folder inside it, is open (Q59).
        let trash = format!("home/me/{}/", crate::source::TRASH_DIR);
        assert_eq!(rows(&trash), [trash.as_str(), "home/me/b/", "home/me/Z/"]);
        assert_eq!(rows(&format!("{trash}old/")), [trash.as_str(), "home/me/b/", "home/me/Z/"]);
        // The root of the source ("").
        assert_eq!(super::rows_under(&["home/".to_string()], "", ".hidden/x/", false), [".hidden/", "home/"]);
        assert_eq!(super::rows_under(&[], "", "srv/", false), ["srv/"]);
        // The grid sorted by date: the tree by name all the same, the way in its place.
        let by_date = ["home/me/Z/".to_string(), "home/me/b/".to_string()];
        assert_eq!(super::rows_under(&by_date, "home/me/", "home/me/c 2/", true), ["home/me/b/", "home/me/c 2/", "home/me/Z/"]);
    }

    #[test]
    fn way_down_to_the_open_folder() {
        assert_eq!(super::next_on_path("", "home/me/Foto/"), "home/");
        assert_eq!(super::next_on_path("home/", "home/me/Foto/"), "home/me/");
        assert_eq!(super::next_on_path("home/me/", "home/me/Foto/"), "home/me/Foto/");
    }
}
