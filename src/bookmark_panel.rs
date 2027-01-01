//! The Bookmarks block at the top of the left panel (#351), as the bookmarks of Nautilus, the
//! Places of Dolphin and Quick access of Windows Explorer: the bookmarks in their order, each with
//! its name and an icon for where it is; a click opens one as the drop-down next to the star does,
//! a right click opens, configures or removes it. There only when there is a bookmark, as Devices
//! only with a device. Tab and the arrows reach it as the other blocks.

use eframe::egui::{self, Key, ScrollArea, Ui};

use crate::actions::Act;
use crate::bookmarks::same;
use crate::browser::{MenuItem, context_menu};
use crate::devices::Device;
use crate::icons::Icon;
use crate::tree::{Focus, block_title, leaf_row};
use crate::App;

/// The icon of a bookmark, from its address and the devices connected only: nothing is read from
/// the disk, so a place gone or a disk that does not answer cannot stop the panel (whether it opens
/// is said on the click, as from the drop-down). A picture or a video; on a phone; on a server; on
/// a disk or USB stick (also one not connected now, under `/media` or `/run/media`); a drive of
/// this computer (its top); otherwise a folder.
pub(crate) fn icon(address: &str, devices: &[Device]) -> Icon {
    let folder = address.ends_with(['/', '\\']);
    let name = address.rsplit(['/', '\\']).next().unwrap_or_default();
    let scheme = url::Url::parse(address).ok().map(|u| u.scheme().to_string()).filter(|s| s.len() > 1);
    let device = devices.iter().filter(|d| !d.path.is_empty()).find(|d| same(&d.path, address) || address.starts_with(d.path.as_str()));
    if !folder && crate::decode::is_media(name) {
        Icon::Picture
    } else if scheme.as_deref() == Some("mtp") || address.contains("/gvfs/mtp:") || device.is_some_and(|d| d.phone) {
        Icon::Phone
    } else if matches!(scheme.as_deref(), Some("sftp" | "ftp" | "ftps")) {
        Icon::Server
    } else if let Some(d) = device.filter(|d| d.internal) {
        if same(&d.path, address) { Icon::InternalDisk } else { Icon::Folder }
    } else if device.is_some() || ["/media/", "/run/media/"].iter().any(|m| address.starts_with(m)) {
        Icon::Disk
    } else {
        Icon::Folder
    }
}

impl App {
    /// The Bookmarks block: nothing without bookmarks. At most a third of the panel, with its own
    /// scroll bar, so that many bookmarks do not push the computer's folders away.
    pub(crate) fn bookmark_block(&mut self, ui: &mut Ui) {
        let list = self.settings.bookmarks.clone();
        if list.is_empty() {
            return;
        }
        block_title(ui, &self.i18n.t("bm-title"));
        let here = self.here();
        let mut chosen = None;
        let max = ui.available_height() / 3.0;
        // The scroll bar gets its own room, as in the Devices block.
        let area = ScrollArea::both().id_salt("bookmarks").max_height(max).auto_shrink([false, true]);
        crate::theme::solid_bars(ui, area, |ui| {
            for (i, b) in list.iter().enumerate() {
                let icon = icon(&b.address, &self.devices);
                let r = leaf_row(ui, icon, b.label(), same(&b.address, &here)).on_hover_text(&b.address);
                if icon == Icon::Folder {
                    self.folder_said(&r, b.label());
                }
                if r.clicked() {
                    log!(told: "panel: bookmark {}", crate::address_log::for_log(&b.address));
                    self.focus = Focus::Bookmarks(i);
                    chosen = Some(Act::Bookmark(i));
                }
                r.context_menu(|ui| {
                    if let Some(a) = context_menu(ui, self.bookmark_menu(i)) {
                        chosen = Some(a);
                    }
                });
                if self.focus == Focus::Bookmarks(i) {
                    self.reader_on(&r);
                    let stroke = ui.visuals().selection.stroke;
                    ui.painter().rect_stroke(r.rect.expand(1.0), 2.0, stroke, egui::StrokeKind::Outside);
                    // Only when arriving from the keyboard, as for the devices.
                    if std::mem::take(&mut self.bookmarks.scroll_to_row) {
                        ui.scroll_to_rect(r.rect, None);
                    }
                }
            }
        });
        ui.separator();
        if let Some(a) = chosen {
            self.act = Some(a);
        }
    }

    /// The right-click menu of a bookmark in the panel: open it, Configure… (names and order),
    /// remove it.
    fn bookmark_menu(&self, i: usize) -> Vec<MenuItem> {
        let t = |id| self.i18n.t(id);
        vec![
            Some((t("menu-open-selected"), String::new(), Act::Bookmark(i))),
            Some((t("bm-configure"), String::new(), Act::Bookmarks)),
            None,
            Some((t("bm-remove"), String::new(), Act::RemoveBookmarkAt(i))),
        ]
    }

    /// The keyboard on the bookmark `i` of the panel, scrolled to.
    pub(crate) fn focus_bookmark(&mut self, i: usize) {
        self.focus = Focus::Bookmarks(i);
        self.bookmarks.scroll_to_row = true;
    }

    /// In the Bookmarks block: down and up change the highlighted bookmark, Enter opens it. A
    /// bookmark removed meanwhile moves the keyboard to the last one, or to the grid when none is
    /// left (the block is gone).
    pub(crate) fn bookmark_panel_keys(&mut self, ctx: &egui::Context, i: usize) {
        let n = self.settings.bookmarks.len();
        if i >= n {
            if n > 0 { self.focus_bookmark(n - 1) } else { self.focus = Focus::Grid }
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, up, enter) = ctx.input(|k| (k.key_pressed(Key::ArrowDown), k.key_pressed(Key::ArrowUp), k.key_pressed(Key::Enter)));
        if down && i + 1 < n {
            self.focus_bookmark(i + 1);
        } else if up && i > 0 {
            self.focus_bookmark(i - 1);
        } else if enter {
            self.act = Some(Act::Bookmark(i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::bookmarks::Bookmark;

    fn device(name: &str, path: &str, phone: bool, internal: bool) -> Device {
        Device { name: name.into(), path: path.into(), phone, serial: None, block: None, internal }
    }

    /// The devices, servers and folders are made up.
    #[test]
    fn icons_by_where_the_bookmark_is() {
        let devices = [
            device("Maker Phone", "/run/user/1000/gvfs/mtp:host=Maker_Phone/", true, false),
            device("USB STICK", "/media/me/USB STICK/", false, false),
            device("Data (D:)", "D:\\", false, true),
        ];
        let cases = [
            ("/home/me/Photos/", Icon::Folder),
            ("/home/me/Photos/beach.jpg", Icon::Picture),
            ("/home/me/Videos/trip.mp4", Icon::Picture),
            ("C:\\Users\\me\\Pictures\\", Icon::Folder),
            ("mtp://ABCD1234EFGH/Internal storage/DCIM/", Icon::Phone),
            ("/run/user/1000/gvfs/mtp:host=Maker_Phone/Internal storage/", Icon::Phone),
            // A phone mounted by the desktop and not connected now.
            ("/run/user/1000/gvfs/mtp:host=Other_Phone/Internal storage/", Icon::Phone),
            ("sftp://me@nas.lan/srv/photos/", Icon::Server),
            ("ftp://nas.lan/Photos/", Icon::Server),
            ("ftps://nas.lan/", Icon::Server),
            ("/media/me/USB STICK/", Icon::Disk),
            ("/media/me/USB STICK/Photos/", Icon::Disk),
            // A disk not connected now.
            ("/run/media/me/BACKUP/Pictures/", Icon::Disk),
            ("D:\\", Icon::InternalDisk),
            ("D:\\Photos\\", Icon::Folder),
            ("/", Icon::Folder),
        ];
        for (address, want) in cases {
            assert_eq!(icon(address, &devices), want, "{address}");
        }
    }

    /// A folder of the test with a subfolder `far`, the app open on it, two bookmarks: the folder
    /// itself ("Here") and `far` ("Faraway").
    fn with_two(name: &str) -> (Harness, String) {
        let dir = folder(name, &["a.png", "b.png", "c.png"]);
        std::fs::create_dir_all(dir.join("far")).unwrap();
        let mut h = Harness::new(&dir);
        let here = format!("{}/", dir.display());
        let far = format!("{here}far/");
        h.app.settings.bookmarks = vec![Bookmark { name: "Here".into(), address: here }, Bookmark { name: "Faraway".into(), address: far.clone() }];
        h.frame(Vec::new());
        (h, far)
    }

    fn painted_at(h: &Harness, text: &str) -> Option<egui::Rect> {
        h.painted.iter().find(|(t, _)| t == text).map(|(_, r)| *r)
    }

    /// #351: the block is at the top of the left panel, above This computer, only with bookmarks.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_block_only_with_bookmarks() {
        if own_folder("bookmark_panel::tests::the_block_only_with_bookmarks") {
            return;
        }
        let mut h = Harness::new(&folder("bm-panel-block", &["a.png"]));
        h.keep_painted = true;
        h.frame(Vec::new());
        let title = h.app.i18n.t("bm-title").to_uppercase();
        let computer = h.app.i18n.t("this-computer").to_uppercase();
        assert!(painted_at(&h, &title).is_none(), "a Bookmarks block without bookmarks");
        let (mut h, _) = with_two("bm-panel-block-two");
        h.keep_painted = true;
        h.frame(Vec::new());
        let top = painted_at(&h, &title).expect("the Bookmarks block shown");
        let far = painted_at(&h, "Faraway").expect("the bookmark Faraway in the panel");
        let tree = painted_at(&h, &computer).expect("This computer shown");
        assert!(top.max.y <= far.min.y && far.max.y <= tree.min.y, "not at the top of the panel: {top:?} {far:?} {tree:?}");
        assert!(far.max.x < 260.0, "Faraway not in the left panel: {far:?}");
    }

    /// #351: a click on a bookmark of the panel opens it, as the drop-down does.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_click_opens_the_bookmark() {
        if own_folder("bookmark_panel::tests::a_click_opens_the_bookmark") {
            return;
        }
        let (mut h, far) = with_two("bm-panel-click");
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = painted_at(&h, "Faraway").expect("the bookmark Faraway in the panel").center();
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.frame(vec![ev(true)]);
        h.frame(vec![ev(false)]);
        h.until(|a| same(&a.display(&a.dir), &far), "Faraway opened by its click");
        assert_eq!(h.app.focus, Focus::Bookmarks(1), "the keyboard on the bookmark clicked");
    }

    /// #351: Tab goes from the last item of the grid to the bookmarks, one by one, then on to the
    /// devices, the network folders or the folders; Shift+Tab back; the arrows move between them and Enter opens one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_and_arrows_reach_the_bookmarks() {
        if own_folder("bookmark_panel::tests::tab_and_arrows_reach_the_bookmarks") {
            return;
        }
        let (mut h, far) = with_two("bm-panel-keys");
        let last = h.app.items() - 1;
        (h.app.cursor, h.app.selected, h.app.focus) = (true, last, Focus::Grid);
        h.key(Key::Tab);
        assert_eq!(h.app.focus, Focus::Bookmarks(0), "Tab from the last item");
        h.key(Key::Tab);
        assert_eq!(h.app.focus, Focus::Bookmarks(1), "Tab from the first bookmark");
        h.key(Key::Tab);
        assert!(matches!(h.app.focus, Focus::Devices(0) | Focus::Network(0) | Focus::Tree), "Tab from the last bookmark: {:?}", h.app.focus);
        let shift = egui::Modifiers::SHIFT;
        h.app.focus = Focus::Bookmarks(1);
        h.key_with(Key::Tab, shift);
        assert_eq!(h.app.focus, Focus::Bookmarks(0), "Shift+Tab from the second bookmark");
        h.key_with(Key::Tab, shift);
        assert_eq!(h.app.focus, Focus::Grid, "Shift+Tab from the first bookmark");
        h.app.focus = Focus::Bookmarks(0);
        h.key(Key::ArrowDown);
        assert_eq!(h.app.focus, Focus::Bookmarks(1), "↓");
        h.key(Key::ArrowDown);
        assert_eq!(h.app.focus, Focus::Bookmarks(1), "↓ on the last bookmark");
        h.key(Key::ArrowUp);
        h.key(Key::ArrowDown);
        h.key(Key::Enter);
        h.until(|a| same(&a.display(&a.dir), &far), "Faraway opened with Enter");
    }

    /// #351: Enter on a bookmark whose place is gone says so, as the drop-down; Enter then closes
    /// the message, and does not open the bookmark again under it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn enter_on_a_bookmark_gone() {
        if own_folder("bookmark_panel::tests::enter_on_a_bookmark_gone") {
            return;
        }
        let (mut h, far) = with_two("bm-panel-gone");
        h.app.settings.bookmarks.push(Bookmark { name: "Gone".into(), address: format!("{far}gone/") });
        let dir = h.app.dir.clone();
        h.app.focus = Focus::Bookmarks(2);
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.notice.is_some(), "no message for a bookmark gone");
        h.key(Key::Enter);
        for _ in 0..3 {
            h.frame(Vec::new());
            assert!(h.app.notice.is_none(), "Enter did not close the message, or opened it again");
        }
        assert_eq!((h.app.dir.as_str(), h.app.settings.bookmarks.len()), (dir.as_str(), 3), "the folder changed, or the bookmark went away");
    }

    /// #351: Remove of the right-click menu takes the bookmark away from the list; the keyboard on
    /// a bookmark no longer there moves to the last one, and to the grid with none left, where the
    /// block is gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn removed_from_the_panel() {
        if own_folder("bookmark_panel::tests::removed_from_the_panel") {
            return;
        }
        let (mut h, _) = with_two("bm-panel-remove");
        assert!(matches!(h.app.bookmark_menu(1).last(), Some(Some((_, _, Act::RemoveBookmarkAt(1))))), "Remove in the menu of the second bookmark");
        h.app.focus = Focus::Bookmarks(1);
        h.app.act = Some(Act::RemoveBookmarkAt(1));
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert_eq!(h.app.settings.bookmarks.iter().map(Bookmark::label).collect::<Vec<_>>(), ["Here"]);
        assert_eq!(h.app.focus, Focus::Bookmarks(0), "the keyboard on a bookmark removed");
        h.app.act = Some(Act::RemoveBookmarkAt(0));
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.app.settings.bookmarks.is_empty());
        assert_eq!(h.app.focus, Focus::Grid, "the keyboard in a block gone");
        h.keep_painted = true;
        h.frame(Vec::new());
        assert!(painted_at(&h, &h.app.i18n.t("bm-title").to_uppercase()).is_none(), "the block without bookmarks");
    }
}
