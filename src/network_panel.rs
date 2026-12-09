//! The Network block of the left panel (#429), after Devices: the shares of the network this
//! computer reaches (`network::scan`) and those opened lately by their address, as the Devices
//! block shows the disks. There only when it has something; a click opens a share as the address
//! bar would, the right click takes a recent one out of the list. The shares are never read to
//! draw the block: only a click reaches them.

use eframe::egui::{self, ScrollArea, Ui};

use crate::drag::To;
use crate::icons::Icon;
use crate::network::{self, Share};
use crate::tree::{block_title, leaf_row};
use crate::App;

/// One row of the block.
struct Row {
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
    /// The shares of the network reached now, from `network::watch`.
    pub(crate) fn on_network(&mut self, shares: Vec<Share>) {
        log!("network: {:?}", shares.iter().map(|s| &s.path).collect::<Vec<_>>());
        self.network = shares;
    }

    /// An address opened (`base` the base of its source): if it is on a share of the network by
    /// its address (`\\nas\Media\Films`), the share goes first among the recent ones.
    pub(crate) fn remember_share(&mut self, address: &str, base: &str) {
        let Some(share) = network::share_of(address.trim()).or_else(|| network::share_of(base)) else { return };
        if network::remember(&mut self.settings.network_recent, &share) {
            log!("network: {share:?} remembered");
            self.settings.save();
        }
    }

    /// The Network block: nothing without a share. At most a quarter of the panel, with its own
    /// scroll bar, as Devices and Bookmarks.
    pub(crate) fn network_block(&mut self, ui: &mut Ui) {
        let rows = rows(&self.network, &self.settings.network_recent, &self.here());
        if rows.is_empty() {
            return;
        }
        block_title(ui, &self.i18n.t("network"));
        let (mut open, mut forget) = (None, None);
        let max = ui.available_height() / 4.0;
        let area = ScrollArea::both().id_salt("network").max_height(max).auto_shrink([false, true]);
        crate::theme::solid_bars(ui, area, |ui| {
            for row in &rows {
                let r = leaf_row(ui, Icon::Server, row.name.as_str(), row.here).on_hover_text(&row.hover);
                self.drop_zone(ui, r.rect, To::Address(row.open.clone()), &row.name);
                if r.clicked() {
                    open = Some(row.open.clone());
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
