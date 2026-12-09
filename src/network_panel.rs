//! The Network block of the left panel (#429), after Devices: the shares of the network this
//! computer reaches (`network::scan`) and those opened lately by their address, as the Devices
//! block shows the disks. There only when it has something; a click (or Enter, after Tab and the
//! arrows, as in the Bookmarks block) opens a share as the address bar would, the right click
//! takes a recent one out of the list. The shares are never read to draw the block: only a click
//! reaches them.

use eframe::egui::{self, Key, ScrollArea, Ui};

use crate::drag::To;
use crate::icons::Icon;
use crate::network::{self, Share};
use crate::tree::{Focus, block_title, leaf_row};
use crate::App;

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
}

/// The rows: the shares reached now, then the recent ones not among them (`network::recent_shown`).
/// `here` is the address of what is open.
fn rows(shares: &[Share], recent: &[String], here: &str) -> Vec<Row> {
    let inside = |path: &str| here.starts_with(path) || here == path.trim_end_matches(['/', '\\']);
    let here_share = network::share_of(here).map(|s| s.to_lowercase());
    let mut rows: Vec<Row> = shares
        .iter()
        .map(|s| Row { name: s.name.clone(), open: s.path.clone(), hover: s.unc.clone().unwrap_or_else(|| s.path.clone()), here: inside(&s.path), recent: false })
        .collect();
    rows.extend(network::recent_shown(recent, shares).into_iter().map(|r| Row {
        here: here_share.as_deref() == Some(r.to_lowercase().as_str()),
        name: r.clone(),
        open: r.clone(),
        hover: r,
        recent: true,
    }));
    rows
}

impl App {
    /// The rows of the Network block, in its order.
    pub(crate) fn network_rows(&self) -> Vec<Row> {
        rows(&self.network, &self.settings.network_recent, &self.here())
    }

    /// The keyboard on the row `i` of the Network block, scrolled to.
    pub(crate) fn focus_network(&mut self, i: usize) {
        self.focus = Focus::Network(i);
        self.scroll_to_share = true;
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
        self.network = shares;
    }

    /// An address opened (`source` its source): if it is on a share of the network by its address
    /// (`\\nas\Media\Films`), or by where its source really is (the share of a network drive,
    /// `Z:\Films`, shown on its letter: `source::on_letter`, when the drive leads to the share
    /// itself: `network::to_remember`), the share goes first among the recent ones.
    pub(crate) fn remember_share(&mut self, address: &str, source: &crate::source::Source) {
        let root = source.op.local_file("").map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(share) = network::to_remember(address.trim(), &source.base, &root) else { return };
        if network::remember(&mut self.settings.network_recent, &share) {
            log!("network: {share:?} remembered");
            self.settings.save();
        }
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
                let r = leaf_row(ui, Icon::Server, row.name.as_str(), row.here).on_hover_text(&row.hover);
                self.drop_zone(ui, r.rect, To::Address(row.open.clone()), &row.name);
                if r.clicked() {
                    self.focus = Focus::Network(i);
                    open = Some(row.open.clone());
                }
                if self.focus == Focus::Network(i) {
                    let stroke = ui.visuals().selection.stroke;
                    ui.painter().rect_stroke(r.rect.expand(1.0), 2.0, stroke, egui::StrokeKind::Outside);
                    // Only when arriving from the keyboard, as for the devices.
                    if std::mem::take(&mut self.scroll_to_share) {
                        ui.scroll_to_rect(r.rect, None);
                    }
                }
                if row.recent {
                    r.context_menu(|ui| {
                        if ui.button(self.i18n.t("network-forget")).clicked() {
                            forget = Some(row.open.clone());
                        }
                    });
                }
            }
            self.drag_scroll(ui);
        });
        ui.separator();
        if let Some(share) = forget {
            log!("network: {share:?} forgotten");
            network::forget(&mut self.settings.network_recent, &share);
            self.settings.save();
        }
        if let Some(path) = open {
            let ctx = ui.ctx().clone();
            self.open_share(&ctx, &path);
        }
    }

    /// A click on a share: with this computer open, a share mounted as a folder is one of its
    /// folders, as a disk of the Devices block; otherwise it opens as the address bar opens it.
    fn open_share(&mut self, ctx: &egui::Context, path: &str) {
        log!("panel: network {path:?}");
        if self.base == "/" && path.starts_with('/') {
            self.set_dir(path.trim_start_matches('/').to_string());
        } else {
            self.open_source(ctx, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui::{Key, Modifiers};

    /// The app on a folder with the made-up shares `media` and `photos` (its subfolders) in the
    /// Network block, and no recent one. Those of this computer, sent once at the start by
    /// `network::watch`, are taken in first.
    fn with_shares(name: &str) -> (Harness, String) {
        let dir = folder(name, &["a.png"]);
        for s in ["media", "photos"] {
            std::fs::create_dir_all(dir.join(s)).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.frame(Vec::new());
        h.frame(Vec::new());
        let here = format!("{}/", dir.display());
        let share = |n: &str| Share { name: format!("{n} (nas)"), path: format!("{here}{n}/"), unc: None };
        h.app.network = vec![share("media"), share("photos")];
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
        h.app.network.pop();
        h.frame(Vec::new());
        assert_eq!(h.app.focus, Focus::Network(0), "the keyboard on a row gone");
        h.app.network.clear();
        h.frame(Vec::new());
        assert_eq!(h.app.focus, Focus::Grid, "the keyboard in a block gone");
    }

    /// #429: the shares reached first, then the recent ones not mapped to a letter; the one open
    /// highlighted, also when Windows writes it otherwise.
    #[test]
    fn the_rows_of_the_block() {
        let mapped = Share { name: r"Media (\\nas) (Z:)".into(), path: r"Z:\".into(), unc: Some(r"\\nas\Media".into()) };
        let recent = [r"\\nas\media".to_string(), r"\\box\Photos".to_string()];
        let rows = rows(std::slice::from_ref(&mapped), &recent, r"UNC\box\photos\2024\");
        let got: Vec<(&str, &str, bool, bool)> = rows.iter().map(|r| (r.name.as_str(), r.hover.as_str(), r.here, r.recent)).collect();
        assert_eq!(got, [(r"Media (\\nas) (Z:)", r"\\nas\Media", false, false), (r"\\box\Photos", r"\\box\Photos", true, true)]);
        let rows = super::rows(&[mapped], &[], r"Z:\Films\a.jpg");
        assert!(rows[0].here);
        let mounted = Share { name: "photos (nas)".into(), path: "/mnt/nas/".into(), unc: None };
        let rows = super::rows(std::slice::from_ref(&mounted), &[], "/mnt/nas");
        assert!(rows[0].here && rows[0].hover == "/mnt/nas/");
        assert!(!super::rows(&[mounted], &[], "/mnt/nasty/").remove(0).here);
        assert!(super::rows(&[], &[], "/home/me/").is_empty());
    }
}
