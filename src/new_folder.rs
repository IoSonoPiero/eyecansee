//! New folder: a name asked as Rename asks it, the folder made in the folder open (or in the
//! folder right-clicked), then selected.

use eframe::egui;

use crate::{App, source};

impl App {
    /// Can a folder be made in the folder open? Not in a trash, not among the storages of a phone.
    pub(crate) fn can_make_folder(&self) -> bool {
        self.viewing.is_none() && self.can_make_folder_in(&self.dir)
    }

    pub(crate) fn can_make_folder_in(&self, dir: &str) -> bool {
        // Phones: not among their storages, opened directly or mounted by the desktop.
        self.loader.is_some() && !source::is_trash(dir) && !source::in_trash(dir) && !(self.base.starts_with("mtp://") && dir.is_empty()) && self.phone_root(dir).is_none()
    }

    /// In `dir` (a folder right-clicked), or in the folder open.
    pub(crate) fn ask_new_folder(&mut self, dir: Option<String>) {
        let dir = dir.unwrap_or_else(|| self.dir.clone());
        if !(self.can_make_folder_in(&dir) && (dir != self.dir || self.can_make_folder())) || self.new_folder.is_some() {
            return;
        }
        // A folder not opened yet: its names arrive while the name is asked, and the window
        // checks them as they come.
        self.request_listing(&dir);
        // With the filter on, what it hides too (audit 6/12 F.1).
        let taken = self.names_of(&dir).map(|l| l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).map(|p| source::name(p).to_string()).collect()).unwrap_or_default();
        let name = source::free_name(&taken, &self.i18n.t("new-folder-name"));
        log!("new folder? in {dir:?}");
        self.new_folder = Some((name, dir, true));
    }

    pub(crate) fn new_folder_window(&mut self, ctx: &egui::Context) {
        let Some((mut name, dir, first)) = self.new_folder.clone() else { return };
        let trimmed = name.trim().to_string();
        self.ask_folds(ctx, &dir, first);
        let problem = self.name_problem(&dir, &trimmed, None);
        let texts = (self.i18n.t("new-folder-title"), self.i18n.t("new-folder-ok"), self.i18n.t("delete-no"));
        let select = first.then(|| name.chars().count());
        match crate::file_dialogs::name_window(ctx, "new-folder", texts, &mut name, select, problem.map(crate::file_dialogs::NameLine::Problem), &mut self.key_answer) {
            Some(true) => {
                if let Some(loader) = &self.loader {
                    loader.make_folder(format!("{dir}{trimmed}/"));
                }
                self.new_folder = None;
            }
            Some(false) => self.new_folder = None,
            None => self.new_folder = Some((name, dir, false)),
        }
    }

    /// Made: the folder is read again and the new one selected; or the error.
    pub(crate) fn on_made_folder(&mut self, path: String, r: Result<(), source::Error>) {
        match r {
            Ok(()) => {
                log!("folder made {path:?}");
                self.select_after = Some(path.clone());
                self.relist(source::parent(&path));
            }
            Err((id, detail)) => {
                log!("new folder {path:?}: ERROR {id} {detail}");
                self.say_failed(&[self.display(&path)], self.i18n.error(id, &detail));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// A new folder whose name the phone refuses (24/12): said with the name, nothing made, and
    /// the grid stays as it was. On mtp-rs's virtual phone, which refuses what the disks here do.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_name_the_phone_refuses_is_said() {
        if own_folder("new_folder::tests::a_name_the_phone_refuses_is_said") {
            return;
        }
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = folder("new-folder-refused", &[]);
        let dcim = root.join("phone/DCIM");
        std::fs::create_dir_all(dcim.join("there")).unwrap();
        // A made-up serial.
        let serial = format!("eyecansee-test-new-folder-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let mut h = Harness::start(&format!("mtp://{serial}/Internal storage/DCIM/"));
        let dirs = |a: &crate::App| a.listings.get(&a.dir).and_then(|l| l.as_ref().ok()).map(|l| l.dirs.len());
        h.until(|a| dirs(a) == Some(1), "the folder of the phone listed");
        let refused = if cfg!(windows) { "what?".to_string() } else { "\u{e8}".repeat(200) };
        h.app.loader.as_ref().unwrap().make_folder(format!("{}{refused}/", h.app.dir));
        h.until(|a| a.error.is_some(), "the refusal said");
        assert_eq!(h.app.error, Some(h.app.i18n.error(crate::mtp::NAME_REFUSED, &refused)));
        assert_eq!((dirs(&h.app), h.app.select_after.is_none()), (Some(1), true));
        drop(h);
        unregister_virtual_device(device.location_id);
        let left: Vec<_> = std::fs::read_dir(&dcim).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["there"], "on the phone");
    }

    /// A folder the phone does not make and gives no reason for (24/12): said with its name and
    /// what to try, not "device error: GeneralError". A folder of this computer nothing can be
    /// written in, for the virtual phone.
    #[cfg(unix)]
    #[test]
    fn a_folder_not_made_for_no_reason_is_said() {
        use std::os::unix::fs::PermissionsExt;
        if own_folder("new_folder::tests::a_folder_not_made_for_no_reason_is_said") {
            return;
        }
        crate::test_skip::as_a_user();
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = folder("new-folder-unexplained", &[]);
        let dcim = root.join("phone/DCIM");
        std::fs::create_dir_all(dcim.join("there")).unwrap();
        // A made-up serial.
        let serial = format!("eyecansee-test-new-unexplained-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let mut h = Harness::start(&format!("mtp://{serial}/Internal storage/DCIM/"));
        h.until(|a| a.listings.get(&a.dir).is_some_and(|l| l.is_ok()), "the folder of the phone listed");
        let shut = |mode| std::fs::set_permissions(&dcim, std::fs::Permissions::from_mode(mode)).unwrap();
        shut(0o555);
        h.app.loader.as_ref().unwrap().make_folder(format!("{}holiday/", h.app.dir));
        h.until(|a| a.error.is_some(), "the refusal said");
        shut(0o755);
        assert_eq!(h.app.error, Some(h.app.i18n.error(crate::mtp::UNEXPLAINED, "holiday")));
        drop(h);
        unregister_virtual_device(device.location_id);
    }
}
