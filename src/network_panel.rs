//! The Network block of the left panel (#429), after Devices: the shares of the network this
//! computer reaches (`network::scan`) and those opened lately by their address, as the Devices
//! block shows the disks. There only when it has something; a click (or Enter, after Tab and the
//! arrows, as in the Bookmarks block) opens a share as the address bar would, the right click
//! takes a recent one out of the list. The shares are never read to draw the block: only a click
//! reaches them.

use std::collections::HashMap;

use eframe::egui::{self, Key, ScrollArea, Ui};

use crate::drag::To;
use crate::icons::Icon;
use crate::network::{self, Share};
use crate::tree::{Focus, block_title, leaf_row};
use crate::App;

/// The Network block of the left panel: part of `App` (moved out of `main.rs` on 2026-12-15,
/// audit A.3).
#[derive(Default)]
pub(crate) struct Shares {
    /// The shares of the network this computer reaches now (`network`, #429).
    pub(crate) network: Vec<network::Share>,
    /// The row of the Network block with the keyboard was changed from the keyboard: scrolled into
    /// view, as `scroll_to_device`.
    pub(crate) scroll_to_share: bool,
    /// The share of the address the user opened last by its own address (`choose_share`): a
    /// share removed from the Network block comes back only that way (R4 of 9/12).
    pub(crate) network_chosen: Option<String>,
}

/// One row of the block.
pub(crate) struct Row {
    name: String,
    /// What a click opens.
    open: String,
    hover: String,
    /// What is open is on it.
    here: bool,
    /// Opened by its address: the right click can take it out.
    recent: bool,
    /// The folder last open inside it, under its name as under a disk: its address and the part
    /// shown (`network::last_inside`). Not under the share open.
    under: Option<(String, String)>,
}

/// The rows: the shares reached now, then the recent ones not among them (`network::recent_shown`).
/// `here` is the address of what is open, `last` the panel's last folders (`App::last_dirs`).
fn rows(shares: &[Share], recent: &[String], here: &str, last: &HashMap<String, String>) -> Vec<Row> {
    let inside = |path: &str| here.starts_with(path) || here == path.trim_end_matches(['/', '\\']);
    let here_share = network::share_of(here).map(|s| s.to_lowercase());
    let mut rows: Vec<Row> = shares
        .iter()
        .map(|s| {
            let at: Vec<&str> = std::iter::once(s.path.as_str()).chain(s.unc.as_deref()).collect();
            // A drive mapped to the share open by its address: its last folder is the one open.
            let open = s.unc.as_deref().is_some_and(|u| here_share.as_deref() == Some(u.trim_end_matches('\\').to_lowercase().as_str()));
            let under = (!open).then(|| network::last_inside(last, &at)).flatten();
            Row { name: s.name.clone(), open: s.path.clone(), hover: s.unc.clone().unwrap_or_else(|| s.path.clone()), here: inside(&s.path), recent: false, under }
        })
        .collect();
    rows.extend(network::recent_shown(recent, shares).into_iter().map(|r| Row {
        here: here_share.as_deref() == Some(r.to_lowercase().as_str()),
        under: network::last_inside(last, &[&r]),
        name: r.clone(),
        open: r.clone(),
        hover: r,
        recent: true,
    }));
    for r in rows.iter_mut().filter(|r| r.here) {
        r.under = None;
    }
    rows
}

/// Where the row `i` of `before` is in `after`; `None` when it is gone.
fn same_row(before: &[Row], after: &[Row], i: usize) -> Option<usize> {
    let row = before.get(i)?;
    after.iter().position(|r| r.recent == row.recent && r.open.to_lowercase() == row.open.to_lowercase())
}

impl App {
    /// The rows of the Network block, in its order.
    pub(crate) fn network_rows(&self) -> Vec<Row> {
        rows(&self.shares.network, &self.settings.network_recent, &self.here(), &self.last_dirs)
    }

    /// The keyboard on the row `i` of the Network block, scrolled to.
    pub(crate) fn focus_network(&mut self, i: usize) {
        self.focus = Focus::Network(i);
        self.shares.scroll_to_share = true;
    }

    /// In the Network block (#429), as in the Bookmarks block: down and up change the highlighted
    /// row, Enter opens it. A row gone meanwhile (a share disconnected, a recent one removed) moves
    /// the keyboard to the last one, or to the grid when none is left (the block is gone).
    pub(crate) fn network_keys(&mut self, ctx: &egui::Context, i: usize) {
        let rows = self.network_rows();
        let n = rows.len();
        if i >= n {
            if n > 0 { self.focus_network(n - 1) } else { self.focus = Focus::Grid }
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, enter) = ctx.input(|k| (k.key_pressed(Key::ArrowDown), k.key_pressed(Key::ArrowUp), k.key_pressed(Key::Enter)));
        if down && i + 1 < n {
            self.focus_network(i + 1);
        } else if up && i > 0 {
            self.focus_network(i - 1);
        } else if enter {
            self.open_share(ctx, &rows[i].open);
        }
    }

    /// The shares of the network reached now, from `network::watch`.
    pub(crate) fn on_network(&mut self, shares: Vec<Share>) {
        log!("network: {:?}", shares.iter().map(|s| &s.path).collect::<Vec<_>>());
        #[cfg(feature = "shots")]
        crate::shots::network_last(&shares, &mut self.last_dirs);
        self.follow_drive(&shares);
        self.shares.network = shares;
    }

    /// An address opened (`source` its source): if it is on a share of the network by its address
    /// (`\\nas\Media\Films`), or by where its source really is (the share of a network drive,
    /// `Z:\Films`, shown on its letter: `source::on_letter`, when the drive leads to the share
    /// itself: `network::to_remember`), the share goes first among the recent ones.
    pub(crate) fn remember_share(&mut self, address: &str, source: &crate::source::Source) {
        let root = source.op.local_file("").map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
        self.remember_opened(address, &source.base, &root);
    }

    /// `remember_share` of an address opened, its source's `base` and `root`. A share the user
    /// removed from the list stays out, unless opened now from its own address (`choose_share`,
    /// R4 of 9/12).
    pub(crate) fn remember_opened(&mut self, address: &str, base: &str, root: &str) {
        let chosen = self.shares.network_chosen.take();
        let Some(share) = network::to_remember(address.trim(), base, root) else { return };
        let removed = self.settings.network_removed.len();
        if !network::may_remember(&mut self.settings.network_removed, &share, chosen.as_deref()) {
            log!("network: {share:?} removed from the list, not remembered");
            return;
        }
        let back = removed != self.settings.network_removed.len();
        if self.change_recent(|recent| network::remember(recent, &share)) || back {
            log!("network: {share:?} remembered");
            self.settings.save();
        }
    }

    /// The user opens `address` by its own address (address bar, Open location, a bookmark, a row
    /// of the panel): its share, if removed from the list, comes back (`remember_opened`).
    pub(crate) fn choose_share(&mut self, address: &str) {
        self.shares.network_chosen = network::chosen_share(address);
    }

    /// The recent shares changed by `change` (whether it changed them), the keyboard staying on
    /// the row it was on: a share opened goes first, and the outline stayed on the row now at
    /// its old place (R3 of 9/12).
    pub(crate) fn change_recent(&mut self, change: impl FnOnce(&mut Vec<String>) -> bool) -> bool {
        let before = self.network_rows();
        if !change(&mut self.settings.network_recent) {
            return false;
        }
        if let Focus::Network(i) = self.focus
            && let Some(j) = same_row(&before, &self.network_rows(), i)
        {
            self.focus = Focus::Network(j);
        }
        true
    }

    /// The Network block: nothing without a share. At most a quarter of the panel, with its own
    /// scroll bar, as Devices and Bookmarks.
    pub(crate) fn network_block(&mut self, ui: &mut Ui) {
        let rows = self.network_rows();
        if rows.is_empty() {
            return;
        }
        block_title(ui, &self.i18n.t("network"));
        let (mut open, mut forget) = (None, None);
        let max = ui.available_height() / 4.0;
        let area = ScrollArea::both().id_salt("network").max_height(max).auto_shrink([false, true]);
        crate::theme::solid_bars(ui, area, |ui| {
            for (i, row) in rows.iter().enumerate() {
                self.network_row(ui, i, row, &mut open, &mut forget);
            }
            self.drag_scroll(ui);
        });
        ui.separator();
        if let Some(share) = forget {
            log!("network: {share:?} forgotten");
            let mut gone = std::mem::take(&mut self.settings.network_removed);
            self.change_recent(|recent| {
                network::forget(recent, &mut gone, &share);
                true
            });
            self.settings.network_removed = gone;
            self.settings.save();
        }
        if let Some(path) = open {
            let ctx = ui.ctx().clone();
            self.open_share(&ctx, &path);
        }
    }

    /// A row of the Network block, the folder last open inside its share under it (Piero, 9/12,
    /// as under a disk): what a click asks to open goes in `open`, a share removed from the list
    /// in `forget`.
    fn network_row(&mut self, ui: &mut Ui, i: usize, row: &Row, open: &mut Option<String>, forget: &mut Option<String>) {
        // Known by its share, not its place: a menu open on it stays on it when the list
        // changes under it ("Remove from the list" took the row then there, R3 of 9/12).
        // A scope of its own: under `push_id` the ids still counted the rows before it.
        let id = egui::Id::unique(("network-row", row.recent, &row.open));
        let r = ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| leaf_row(ui, Icon::Server, row.name.as_str(), row.here)).inner.on_hover_text(&row.hover);
        self.drop_zone(ui, r.rect, To::Address(row.open.clone()), &row.name);
        if r.clicked() {
            self.focus = Focus::Network(i);
            *open = Some(row.open.clone());
        }
        if self.focus == Focus::Network(i) {
            self.reader_on(&r);
            let stroke = ui.visuals().selection.stroke;
            ui.painter().rect_stroke(r.rect.expand(1.0), 2.0, stroke, egui::StrokeKind::Outside);
            // Only when arriving from the keyboard, as for the devices.
            if std::mem::take(&mut self.shares.scroll_to_share) {
                ui.scroll_to_rect(r.rect, None);
            }
        }
        if row.recent {
            r.context_menu(|ui| {
                if crate::browser::chosen(&ui.button(self.i18n.t("network-forget"))) {
                    *forget = Some(row.open.clone());
                }
            });
        }
        // Under the row, out of its scope: the outline and the menu stay on the row.
        if let Some((full, shown)) = &row.under
            && self.drop_line(ui, shown, full)
        {
            self.focus = Focus::Network(i);
            *open = Some(full.clone());
        }
    }

    /// A click on a share: with this computer open, a share mounted as a folder is one of its
    /// folders, as a disk of the Devices block; otherwise it opens as the address bar opens it.
    fn open_share(&mut self, ctx: &egui::Context, path: &str) {
        log!("panel: network {path:?}");
        if self.base == "/" && path.starts_with('/') {
            self.set_dir(path.trim_start_matches('/').to_string());
        } else {
            self.choose_share(path);
            self.open_source(ctx, path);
        }
    }
}

#[cfg(test)]
mod tests {
    // The servers, shares, disks and folders of these tests are made up.
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui::{self, Key, Modifiers};

    /// The app on a folder with the made-up shares `media` and `photos` (its subfolders) in the
    /// Network block, and no recent one. Those of this computer are not looked for: their list would
    /// take the place of this one.
    fn with_shares(name: &str) -> (Harness, String) {
        crate::devices::UNWATCHED.store(true, std::sync::atomic::Ordering::Relaxed);
        let dir = folder(name, &["a.png"]);
        for s in ["media", "photos"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        let mut h = Harness::new(&dir);
        let here = format!("{}/", dir.display());
        let share = |n: &str| Share { name: format!("{n} (nas)"), path: format!("{here}{n}/"), unc: None };
        h.app.shares.network = vec![share("media"), share("photos")];
        h.app.settings.network_recent.clear();
        h.frame(Vec::new());
        (h, format!("{here}photos/"))
    }

    /// #429: Tab and Shift+Tab reach the rows of the Network block one by one, between the devices
    /// and the tree; the arrows move between them and Enter opens one, as in the Bookmarks block.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_and_arrows_reach_the_network() {
        if own_folder("network_panel::tests::tab_and_arrows_reach_the_network") {
            return;
        }
        let (mut h, photos) = with_shares("net-panel-keys");
        let shift = Modifiers::SHIFT;
        h.app.focus = Focus::Tree;
        h.key_with(Key::Tab, shift);
        assert_eq!(h.app.focus, Focus::Network(1), "Shift+Tab from the tree");
        h.key_with(Key::Tab, shift);
        assert_eq!(h.app.focus, Focus::Network(0), "Shift+Tab from the second row");
        h.key_with(Key::Tab, shift);
        assert!(matches!(h.app.focus, Focus::Devices(_) | Focus::Bookmarks(_) | Focus::Grid), "Shift+Tab from the first row: {:?}", h.app.focus);
        h.app.focus = Focus::Network(0);
        h.key(Key::Tab);
        assert_eq!(h.app.focus, Focus::Network(1), "Tab from the first row");
        h.key(Key::Tab);
        assert_eq!(h.app.focus, Focus::Tree, "Tab from the last row");
        h.app.focus = Focus::Network(0);
        h.key(Key::ArrowDown);
        assert_eq!(h.app.focus, Focus::Network(1), "↓");
        h.key(Key::ArrowDown);
        assert_eq!(h.app.focus, Focus::Network(1), "↓ on the last row");
        h.key(Key::ArrowUp);
        assert_eq!(h.app.focus, Focus::Network(0), "↑");
        h.key(Key::ArrowDown);
        h.key(Key::Enter);
        h.until(|a| crate::bookmarks::same(&a.display(&a.dir), &photos), "photos opened with Enter");
    }

    /// #429: a click on a row gives it the keyboard; a row gone (the share disconnected) moves the
    /// keyboard to the last one left, and to the grid when the block is gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_keyboard_on_a_row_gone() {
        if own_folder("network_panel::tests::the_keyboard_on_a_row_gone") {
            return;
        }
        let (mut h, _) = with_shares("net-panel-gone");
        h.app.focus = Focus::Network(1);
        h.app.shares.network.pop();
        h.frame(Vec::new());
        assert_eq!(h.app.focus, Focus::Network(0), "the keyboard on a row gone");
        h.app.shares.network.clear();
        h.frame(Vec::new());
        assert_eq!(h.app.focus, Focus::Grid, "the keyboard in a block gone");
    }

    /// R3 of 9/12: a share opened goes first among the recent ones, and the keyboard goes with it;
    /// a row on the keyboard moved by another one opened goes on having it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_keyboard_follows_its_row() {
        if own_folder("network_panel::tests::the_keyboard_follows_its_row") {
            return;
        }
        let (mut h, _) = with_shares("net-panel-follow");
        let (media, foto) = (r"\\nas-prova\media", r"\\nas-prova\foto");
        h.app.settings.network_recent = vec![media.into(), foto.into()];
        h.frame(Vec::new());
        h.app.focus = Focus::Network(3);
        assert!(h.app.change_recent(|r| network::remember(r, foto)));
        assert_eq!(h.app.settings.network_recent, [foto, media]);
        assert_eq!(h.app.focus, Focus::Network(2), "the keyboard on the share opened, now the first recent one");
        h.app.focus = Focus::Network(3);
        h.app.change_recent(|r| network::remember(r, r"\\nas-prova\nuova"));
        assert_eq!(h.app.focus, Focus::Network(4), "the keyboard on the share moved down");
    }

    /// R3 of 9/12: "Remove from the list" takes the row right-clicked, also when the list changed
    /// while the menu was open (a share opened in another window, or by the address bar).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn remove_takes_the_row_right_clicked() {
        if own_folder("network_panel::tests::remove_takes_the_row_right_clicked") {
            return;
        }
        let (mut h, _) = with_shares("net-panel-menu");
        let (media, foto) = (r"\\nas-prova\media", r"\\nas-prova\foto");
        h.app.settings.network_recent = vec![media.into(), foto.into()];
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = |h: &Harness, text: &str| h.painted.iter().find(|(t, _)| t == text).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("{text:?} not painted"));
        let row = at(&h, foto);
        h.click_with(row, egui::PointerButton::Secondary);
        let forget = h.app.i18n.t("network-forget");
        assert!(h.visible(&forget), "the menu open");
        h.app.settings.network_recent.insert(0, r"\\nas-prova\nuova".into());
        h.frame(Vec::new());
        let item = at(&h, &forget);
        h.click(item);
        assert_eq!(h.app.settings.network_recent, [r"\\nas-prova\nuova", media]);
        assert_eq!(h.app.settings.network_removed, [foto], "remembered as removed");
    }

    /// R4 of 9/12 (Piero's choice A): a share removed from the list does not come back at the
    /// start ("remember location") nor through a drive letter mapped to it; it comes back when
    /// opened from its own address: the address bar, a row of the panel, a bookmark, from outside
    /// (command line, File Explorer). On Linux the
    /// share is not there: the open fails, and what it remembers is given by hand, as Windows
    /// would give it (`remember_opened`). Not to be run on Windows as it is: there the open would look
    /// for that server on the network.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_removed_share_comes_back_only_from_its_address() {
        if own_folder("network_panel::tests::a_removed_share_comes_back_only_from_its_address") {
            return;
        }
        let (mut h, _) = with_shares("net-panel-removed");
        let (foto, film, root) = (r"\\nas-prova\foto", r"\\nas-prova\foto\Film", r"\\?\UNC\nas-prova\foto\");
        let removed = |h: &mut Harness| {
            h.app.settings.network_recent.clear();
            h.app.settings.network_removed = vec![foto.into()];
        };
        let opened = |h: &mut Harness, address: &str, base: &str| {
            h.app.remember_opened(address, base, root);
            h.app.settings.network_recent.iter().any(|r| r == foto)
        };
        let typed = |h: &mut Harness, address: &str| {
            h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
            h.app.address.clear();
            h.frame(Vec::new());
            h.frame(vec![egui::Event::Text(address.to_string())]);
            h.key(Key::Enter);
        };
        removed(&mut h);
        assert!(!opened(&mut h, film, r"\\nas-prova\foto\"), "at the start, nothing chosen");
        typed(&mut h, r"Z:\Film");
        assert!(!opened(&mut h, r"Z:\Film", r"Z:\"), "through Z:, typed in the address bar");
        assert_eq!(h.app.settings.network_removed, [foto]);
        typed(&mut h, film);
        assert!(opened(&mut h, film, r"\\nas-prova\foto\"), "its address typed in the address bar");
        assert!(h.app.settings.network_removed.is_empty(), "no longer a removed one");
        // A row of the panel (still among the recent ones of another window).
        removed(&mut h);
        h.app.settings.network_recent = vec![foto.into()];
        h.frame(Vec::new());
        h.app.focus = Focus::Network(2);
        h.key(Key::Enter);
        assert!(opened(&mut h, foto, r"\\nas-prova\foto\"), "a row of the panel");
        assert!(h.app.settings.network_removed.is_empty());
        // A bookmark: on Linux not there, said in a message, its share chosen all the same.
        removed(&mut h);
        h.app.settings.bookmarks.push(crate::bookmarks::Bookmark { name: String::new(), address: film.into() });
        h.app.open_bookmark(&h.ctx.clone(), h.app.settings.bookmarks.len() - 1);
        assert!(opened(&mut h, film, r"\\nas-prova\foto\"), "a bookmark");
        // From outside: the command line, a file opened from File Explorer.
        removed(&mut h);
        h.app.notice = None;
        h.app.open_outside(&h.ctx.clone(), film);
        assert!(opened(&mut h, film, r"\\nas-prova\foto\"), "from outside");
    }

    /// Piero, 9/12: under each share of the Network block, as under a disk, the folder last open
    /// inside it, each share its own also after a folder of the computer and a disk plugged; a
    /// click on it opens that folder. Nothing under the share open, nor under one never entered.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn each_share_shows_its_last_folder() {
        if own_folder("network_panel::tests::each_share_shows_its_last_folder") {
            return;
        }
        let (mut h, _) = with_shares("net-panel-line");
        let root = h.app.dir.clone();
        for d in ["media/2024", "photos/old"] {
            std::fs::create_dir_all(format!("/{root}{d}")).unwrap();
        }
        h.app.set_dir(format!("{root}media/2024/"));
        h.app.set_dir(format!("{root}photos/old/"));
        h.app.set_dir(root.clone());
        h.app.tx.send(crate::loader::Msg::Devices(Vec::new())).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.last_dirs.get("/"), Some(&format!("/{root}")), "the computer keeps its own");
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = |h: &Harness, text: &str| h.painted.iter().find(|(t, _)| t == text).map(|(_, r)| r.center());
        assert!(at(&h, "old").is_some(), "no line under photos");
        let line = at(&h, "2024").expect("no line under media");
        h.click(line);
        h.until(|a| a.dir == format!("{root}media/2024/"), "the folder of the line opened");
        assert_eq!(h.app.focus, Focus::Network(0), "the keyboard on its row");
        let rows = h.app.network_rows();
        assert!(rows[0].here && rows[0].under.is_none(), "a line under the share open");
        assert_eq!(rows[1].under.as_ref().map(|(_, s)| s.as_str()), Some("old"));
    }

    /// DRLMP (Piero, 9/12): a file dragged over the row of a share flickered it fast. Near the top
    /// of the Network block, all its rows in sight, the drag asked it to scroll up at every frame;
    /// egui moved it past its start and back, its fade at the edge pulsing over the row. Now the
    /// block stays still: no fade drawn over the row, frame after frame.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_row_under_a_drag_does_not_flicker() {
        if own_folder("network_panel::tests::the_row_under_a_drag_does_not_flicker") {
            return;
        }
        let (mut h, photos) = with_shares("net-panel-drlmp");
        // One share: the block one row high.
        let media = photos.replace("photos/", "media/");
        h.app.shares.network.retain(|s| s.path == media);
        h.until(|a| a.files().len() == 1, "the folder listed");
        h.frame(Vec::new());
        let a = *crate::drag::tests::cells(&h).last().expect("a.png in the grid");
        crate::drag::tests::drag_to(&mut h, a.center(), a.center() + egui::vec2(40.0, 40.0));
        let zone = |h: &Harness| h.app.drag.now.as_ref().and_then(|d| d.seen.iter().find(|(_, t)| matches!(&t.to, crate::drag::To::Address(a) if *a == media)).map(|(r, _)| *r));
        // The first row, at the top of the block.
        let row = zone(&h).expect("the row of media (nas) a place to drop");
        h.keep_painted = true;
        // A fade is a mesh shaded from one colour to another.
        let shaded = |s: &egui::Shape| matches!(s, egui::Shape::Mesh(m) if m.vertices.windows(2).any(|v| v[0].color != v[1].color));
        for i in 0..30 {
            h.frame(vec![egui::Event::PointerMoved(row.center())]);
            assert_eq!(zone(&h), Some(row), "frame {i}: the row moved");
            let over: Vec<egui::Rect> = h.shapes.iter().filter(|s| shaded(s) && s.visual_bounding_rect().intersects(row)).map(|s| s.visual_bounding_rect()).collect();
            assert!(over.is_empty(), "frame {i}: a fade over the row {row:?}: {over:?}");
        }
    }

    /// The row of `before` found in `after` by what it opens, capitals or not.
    #[test]
    fn the_same_row_after_a_change() {
        let before = rows(&[], &[r"\\nas\a".into(), r"\\nas\b".into()], "", &HashMap::new());
        let after = rows(&[], &[r"\\NAS\B".into(), r"\\nas\a".into()], "", &HashMap::new());
        assert_eq!(same_row(&before, &after, 1), Some(0));
        assert_eq!(same_row(&before, &after, 0), Some(1));
        assert_eq!(same_row(&before, &after[..1], 0), None, "gone");
        assert_eq!(same_row(&before, &after, 5), None);
    }

    /// #429: the shares reached first, then the recent ones not mapped to a letter; the one open
    /// highlighted, also when Windows writes it otherwise.
    #[test]
    fn the_rows_of_the_block() {
        let mapped = Share { name: r"Media (\\nas) (Z:)".into(), path: r"Z:\".into(), unc: Some(r"\\nas\Media".into()) };
        let recent = [r"\\nas\media".to_string(), r"\\box\Photos".to_string()];
        let none = HashMap::new();
        let rows = rows(std::slice::from_ref(&mapped), &recent, r"UNC\box\photos\2024\", &none);
        let got: Vec<(&str, &str, bool, bool)> = rows.iter().map(|r| (r.name.as_str(), r.hover.as_str(), r.here, r.recent)).collect();
        assert_eq!(got, [(r"Media (\\nas) (Z:)", r"\\nas\Media", false, false), (r"\\box\Photos", r"\\box\Photos", true, true)]);
        let rows = super::rows(&[mapped], &[], r"Z:\Films\a.jpg", &none);
        assert!(rows[0].here);
        let mounted = Share { name: "photos (nas)".into(), path: "/mnt/nas/".into(), unc: None };
        let rows = super::rows(std::slice::from_ref(&mounted), &[], "/mnt/nas", &none);
        assert!(rows[0].here && rows[0].hover == "/mnt/nas/");
        assert!(!super::rows(&[mounted], &[], "/mnt/nasty/", &none).remove(0).here);
        assert!(super::rows(&[], &[], "/home/me/", &none).is_empty());
    }

    /// Piero, 9/12: under each row the folder last open inside its share, from the panel's last
    /// folders as each system writes them: Linux by the mount point, Windows by the source's base
    /// (`\\nas-prova\media\`, `Z:\`) with the folder written with "/". The row of a share opened
    /// by its address has no "\" at the end and may have other capitals; a drive mapped to the
    /// share shows also what was open by its address. Nothing at the top of a share, nothing under
    /// a share whose name only starts the same, nothing under the one open.
    #[test]
    fn the_line_under_each_row() {
        let at = |k: &str, v: &str| (k.to_string(), v.to_string());
        let last = HashMap::from([
            at("/", "/home/me/Pictures/"),
            at("/mnt/nas-prova/", "/mnt/nas-prova/2024/mare/"),
            at(r"\\nas-prova\media\", r"\\nas-prova\media\Film/Vecchi/"),
            at(r"\\nas-prova\mediaold\", r"\\nas-prova\mediaold\"),
            at(r"\\nas-prova\archivio\", r"\\nas-prova\archivio\2023/"),
            at(r"Y:\", r"Y:\Lavoro/"),
            at("sftp://me@nas-prova/", "sftp://me@nas-prova/foto/"),
        ]);
        let share = |name: &str, path: &str, unc: Option<&str>| Share { name: name.into(), path: path.into(), unc: unc.map(String::from) };
        let shares = [
            share("2024 (nas-prova)", "/mnt/nas-prova/", None),
            share(r"media (\\nas-prova) (Z:)", r"Z:\", Some(r"\\nas-prova\media")),
            share(r"lavoro (\\nas-prova) (Y:)", r"Y:\", Some(r"\\nas-prova\lavoro")),
            share("foto (nas-prova)", "/mnt/foto/", None),
        ];
        let recent = [r"\\NAS-PROVA\Archivio", r"\\nas-prova\mediaold", r"\\nas-prova\med", r"\\nas-prova\altro"].map(String::from);
        let under = |here: &str| -> Vec<Option<String>> { rows(&shares, &recent, here, &last).into_iter().map(|r| r.under.map(|(_, s)| s)).collect() };
        let some = |s: &str| Some(s.to_string());
        assert_eq!(under("/home/me/"), [some("2024/mare"), some("Film/Vecchi"), some("Lavoro"), None, some("2023"), None, None, None]);
        let rows = rows(&shares, &recent, "/home/me/", &last);
        assert_eq!(rows[0].under.as_ref().map(|(f, _)| f.as_str()), Some("/mnt/nas-prova/2024/mare/"), "the line opens its folder");
        assert_eq!(rows[4].under.as_ref().map(|(f, _)| f.as_str()), Some(r"\\nas-prova\archivio\2023/"));
        assert_eq!(under("/mnt/nas-prova/2024/")[0], None, "a line under the share open");
        assert_eq!(under(r"\\nas-prova\Media\Film\")[1], None, "a line under a drive mapped to the share open by its address");
        assert_eq!(network::last_inside(&last, &[""]), None);
    }
}
