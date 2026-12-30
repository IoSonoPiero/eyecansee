//! File > Server manager: the saved servers on the left, their fields on the right (the same as
//! File > Open location, plus name, key file and passphrase); new, save, delete, connect.

use eframe::egui;

use crate::address::AddressForm;
use crate::vault_page::Change;
use crate::App;
use crate::confirm::FollowArea;

/// Save and Save and connect: `Ok` when they can be pressed; `Err` greyed out, with the id of the
/// text shown on them, when there is one. Greyed out with a text while the fields of a new master
/// password are open (Piero, 7/12, from P26: Save of the servers pressed in place of "Save the
/// master password", and the new one lost at the close without a word); without one while the
/// fields do not make a server.
pub(crate) fn can_save(f: &AddressForm) -> Result<(), Option<&'static str>> {
    if matches!(f.master, Change::New { .. }) {
        return Err(Some("srv-master-first"));
    }
    f.saved().map(|_| ()).ok_or(None)
}

/// Delete, as `can_save`: greyed out with the same text while the fields of a new master password
/// are open (Piero, 7/12), without one while no server is chosen.
pub(crate) fn can_delete(f: &AddressForm) -> Result<(), Option<&'static str>> {
    if matches!(f.master, Change::New { .. }) {
        return Err(Some("srv-master-first"));
    }
    f.chosen.map(|_| ()).ok_or(None)
}

impl App {
    /// The server manager (File > Server manager, Edit… of a saved server in the panel, a saved
    /// key that does not open), `prepare`d (a server chosen, the key's problem); first the master
    /// password when the saved servers cannot be read: locked, or the master password changed in
    /// another window, whose old key this window still has (it opened on an empty list, #130).
    /// `on`: the saved server to show (Edit… in the panel), kept for after the password.
    /// `false`: the password asked, the manager not open.
    pub(crate) fn open_server_manager(&mut self, on: Option<crate::servers::Saved>, prepare: impl FnOnce(&mut AddressForm)) -> bool {
        // A plain file that cannot be read asks for no master password (audit 8/12 T8.4).
        if crate::servers::needs_master() {
            self.ask_master(crate::vault_page::Then::Manager(on));
            return false;
        }
        let mut f = AddressForm::manager_on(on.as_ref());
        prepare(&mut f);
        self.server_manager = Some(f);
        true
    }

    pub(crate) fn server_manager_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.server_manager.take() else { return };
        // In a field Esc reaches the window; elsewhere it arrives as `answer`.
        let id = "server-manager";
        let esc = crate::confirm::answer(ctx, &mut self.key_answer, id) == Some(false) || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // Esc on a question cancels the question only.
        let asked = f.deleting || f.master == Change::Remove;
        let mut close = esc && !asked;
        if esc && asked {
            (f.deleting, f.master) = (false, if f.master == Change::Remove { Change::None } else { f.master.clone() });
        }
        let mut connect = None;
        egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
            ui.set_width(700.0);
            crate::theme::title(ui, self.i18n.t("srv-title"));
            ui.add_space(4.0);
            self.master_section(ui, &mut f);
            ui.add_space(8.0);
            // In place of "No saved servers", across the window (SVL).
            if f.unreadable {
                crate::error_bar::inline(ui, &self.i18n.t("srv-unreadable-list"));
                ui.add_space(8.0);
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| self.server_list(ui, &mut f));
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    if let Some((_, problem)) = f.key_problem.as_ref().filter(|(i, _)| f.chosen == Some(*i)) {
                        crate::error_bar::inline(ui, problem);
                        ui.add_space(6.0);
                    }
                    egui::Grid::new("srv-fields").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| self.address_grid(ui, &mut f, true));
                });
            });
            ui.add_space(6.0);
            ui.label(egui::RichText::new(self.i18n.t_args(if crate::servers::encrypted_drawn() { "srv-file-vault" } else { "srv-file" }, &[("path", &crate::servers::file())])).weak().small());
            if f.url.is_empty() && !f.port.trim().is_empty() && f.port.trim().parse::<u16>().is_err() {
                crate::error_bar::hint(ui, &self.i18n.t("addr-bad-port"));
            }
            if let Some(e) = &f.error {
                crate::error_bar::inline(ui, &self.i18n.told_under("srv-save-failed", e));
            }
            ui.add_space(8.0);
            if f.deleting {
                self.server_delete_row(ui, &mut f);
            } else {
                (close, connect) = self.server_buttons(ui, &mut f, close);
            }
        });
        if std::mem::take(&mut f.master_set) {
            self.settings.plain_warning_again();
        }
        if std::mem::take(&mut f.changed) {
            self.plain_servers_notice();
        }
        if self.saved_servers != f.servers {
            self.saved_servers = f.servers.clone();
        }
        self.servers_unreadable = f.unreadable;
        // A new master password being set is waited for: its end is said here.
        self.server_manager = (!close || f.setting.is_some()).then_some(f);
        if let Some(address) = connect {
            self.server_manager = None;
            self.open_source(ctx, &address);
        }
    }

    /// The saved servers read again for the panel, with whether their file cannot be read (SVL).
    pub(crate) fn reload_servers(&mut self) {
        (self.saved_servers, self.servers_unreadable) = crate::servers::load_said();
    }

    /// The servers just saved without a master password, the first time: "Servers saved in plain
    /// text", said once (Server manager and Open location's "Save and open").
    pub(crate) fn plain_servers_notice(&mut self) {
        if crate::servers::encrypted() || !self.settings.plain_warning_due() {
            return;
        }
        let (title, text) = (self.i18n.t("vault-plain-title"), self.i18n.t("vault-plain-warning"));
        self.notice = Some(crate::save_dialogs::Notice { warning: true, ..crate::save_dialogs::Notice::new(title, text) });
    }

    /// `servers.vault` gone while this window had the master password, written again from the
    /// servers it remembered (audit 8/12 SVR): "Servers file written again", said once each time,
    /// as "Servers saved in plain text" is said; behind a message already open.
    pub(crate) fn rewritten_servers_notice(&mut self) {
        if !crate::servers::take_rewritten() {
            return;
        }
        let (title, text) = (self.i18n.t("vault-rewritten-title"), self.i18n.t("vault-rewritten-text"));
        self.tell_notice(crate::save_dialogs::Notice { warning: true, ..crate::save_dialogs::Notice::new(title, text) });
    }

    /// The saved servers, the chosen one highlighted, and "New server" below.
    fn server_list(&self, ui: &mut egui::Ui, f: &mut AddressForm) {
        ui.set_width(190.0);
        egui::ScrollArea::vertical().id_salt("srv-list").max_height(300.0).auto_shrink([false, true]).show_follow(ui, |ui| {
            if f.servers.is_empty() && !f.unreadable {
                ui.label(egui::RichText::new(self.i18n.t("srv-empty")).weak());
            }
            let mut chosen = f.chosen;
            for (i, s) in f.servers.iter().enumerate() {
                let icon = crate::icons::image(ui.ctx(), crate::icons::Icon::Server, 16.0);
                if ui.add(egui::Button::selectable(f.chosen == Some(i), (icon, s.name.as_str()))).clicked() {
                    chosen = Some(i);
                }
            }
            if chosen != f.chosen {
                f.choose(chosen);
            }
        });
        ui.add_space(6.0);
        if ui.button(self.i18n.t("srv-new")).clicked() {
            f.choose(None);
        }
    }

    /// Connect (saving first), Save, Delete, Close: whether to close, and the address to open.
    fn server_buttons(&self, ui: &mut egui::Ui, f: &mut AddressForm, mut close: bool) -> (bool, Option<String>) {
        let t = |id| self.i18n.t(id);
        let mut connect = None;
        let (save, delete) = (can_save(f), can_delete(f));
        let button = |ui: &mut egui::Ui, label: String, can: Result<(), Option<&'static str>>| {
            let r = ui.add_enabled(can.is_ok(), egui::Button::new(label));
            match can {
                Err(Some(why)) => r.on_disabled_hover_text(t(why)),
                _ => r,
            }
        };
        ui.horizontal(|ui| {
            if button(ui, t("srv-connect"), save).clicked() {
                log!("server manager: save and connect");
                f.store();
                connect = f.chosen.and_then(|i| f.servers.get(i)).and_then(|s| s.address()).filter(|_| f.error.is_none());
            }
            if button(ui, t("srv-save"), save).clicked() {
                log!("server manager: save");
                f.store();
            }
            if button(ui, t("srv-delete"), delete).clicked() {
                // One question at a time: they share the keys of the window.
                f.deleting = true;
                if f.master == Change::Remove {
                    f.master = Change::None;
                }
            }
            if ui.button(t("srv-close")).clicked() {
                log!("server manager: close");
                close = true;
            }
        });
        (close, connect)
    }

    /// "Delete this server?" in place of the buttons, on Cancel: it cannot be undone (#311).
    fn server_delete_row(&self, ui: &mut egui::Ui, f: &mut AddressForm) {
        let name = f.chosen.and_then(|i| f.servers.get(i)).map(|s| s.name.clone()).unwrap_or_default();
        ui.label(self.i18n.t_args("srv-delete-ask", &[("name", &name)]));
        let labels = [(self.i18n.t("delete-yes"), true), (self.i18n.t("delete-no"), true)];
        match ui.horizontal(|ui| crate::confirm::buttons(ui, "server-manager", &labels, 1)).inner {
            Some(0) => f.remove(),
            Some(_) => f.deleting = false,
            None => {}
        }
    }
}

/// Tests: the app on a folder, one saved server ("Home NAS") encrypted and unlocked here, in the
/// panel, then the master password changed in another window: this window's key no longer opens
/// the file (#130).
#[cfg(test)]
pub(crate) fn changed_elsewhere(name: &str) -> crate::audit_family_1::Harness {
    let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder(name, &["a.jpg"]));
    let nas = crate::servers::Saved { name: "Home NAS".into(), scheme: "ftp".into(), host: "nas.invalid".into(), ..Default::default() };
    crate::servers::save(std::slice::from_ref(&nas)).unwrap();
    crate::servers::set_password("Made-up-master-password-for-the-tests").unwrap();
    h.app.saved_servers = crate::servers::load();
    crate::servers::changed_in_another_window("Another-made-up-password-for-the-tests");
    for _ in 0..10 {
        h.frame(Vec::new());
    }
    h
}

/// Tests: the master password asked, the server manager not open (on an empty list).
#[cfg(test)]
pub(crate) fn password_asked(h: &crate::audit_family_1::Harness) {
    let servers = h.app.server_manager.as_ref().map(|f| f.servers.len());
    assert!(h.app.unlock.is_some() && servers.is_none(), "opened with {servers:?} servers, not asking the new master password");
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Key};

    use crate::address::AddressForm;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::vault_page::Change;

    /// The server manager open on one saved server.
    fn manager(name: &str) -> Harness {
        let mut h = Harness::new(&folder(name, &["a.jpg"]));
        let mut f = AddressForm::manager_on(None);
        f.servers = vec![crate::servers::Saved { name: "nas".into(), scheme: "ftp".into(), host: "nas.invalid".into(), ..Default::default() }];
        f.choose(Some(0));
        h.app.server_manager = Some(f);
        h.frame(Vec::new());
        h
    }

    /// SVL (14/12): `servers.json` there and not UTF-8 (made-up names, as one saved in another
    /// encoding by hand): the panel has the Servers section with one row saying it, which opens
    /// the server manager; there the red bar says it in place of "No saved servers". The file is
    /// not written over. It showed no Servers section and an empty manager, without a word.
    #[test]
    fn an_unreadable_servers_file_is_said() {
        if own_folder("server_manager::tests::an_unreadable_servers_file_is_said") {
            return;
        }
        let mut h = Harness::new(&folder("svl-unreadable", &["a.jpg"]));
        let file = crate::settings::config_path("servers.json").unwrap();
        let ansi = b"[{\"name\": \"Citt\xe0\", \"scheme\": \"ftp\", \"host\": \"nas.invalid\"}]".to_vec();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &ansi).unwrap();
        h.app.reload_servers();
        h.keep_painted = true;
        h.frame(Vec::new());
        let (row, list, empty) = (h.app.i18n.t("srv-unreadable-row"), h.app.i18n.t("srv-unreadable-list"), h.app.i18n.t("srv-empty"));
        let at = h.painted.iter().find(|(t, _)| *t == row).map(|(_, r)| r.center());
        let Some(at) = at else { panic!("no row in the panel: {:?}", h.painted.iter().map(|(t, _)| t).collect::<Vec<_>>()) };
        h.click(at);
        h.frame(Vec::new());
        // The bar is painted whole, or its bold start apart.
        let bar = h.painted.iter().any(|(t, _)| t.chars().count() > 20 && list.starts_with(t.as_str()));
        let empty = h.painted.iter().any(|(t, _)| *t == empty);
        let opened = h.app.server_manager.as_ref().map(|f| (f.unreadable, f.servers.len()));
        let kept = std::fs::read(&file).ok();
        assert_eq!(opened, Some((true, 0)), "(said, servers) of the server manager");
        assert!(bar && !empty, "red bar {bar}, \"No saved servers\" {empty}");
        assert_eq!(kept, Some(ansi), "the file was written over");
    }

    fn form(h: &Harness) -> &AddressForm {
        h.app.server_manager.as_ref().expect("the server manager closed")
    }

    /// The question in place of the buttons, as from its button (which had the keyboard).
    fn ask(h: &mut Harness, question: impl Fn(&mut AddressForm)) {
        h.focus_somewhere();
        question(h.app.server_manager.as_mut().unwrap());
        h.frame(Vec::new());
    }

    /// The middle of the button `label` painted in the last frame (`keep_painted`).
    fn button_at(h: &Harness, label: &str) -> egui::Pos2 {
        h.painted.iter().find(|(s, _)| s == label).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("{label:?} not painted"))
    }

    /// Save and Save and connect, from the fields of the server and of a new master password;
    /// Delete, from the server chosen and the fields of a new master password.
    #[test]
    fn save_greyed_out_while_a_new_master_password_is_typed() {
        let server = AddressForm { host: "nas.invalid".into(), ..Default::default() };
        let typing = Change::New { first: "violet-harbor-lantern-93".into(), again: String::new() };
        let cases = [
            (Change::None, true, Ok(())),
            (Change::None, false, Err(None)),
            (Change::Remove, true, Ok(())),
            (Change::Remove, false, Err(None)),
            (typing.clone(), true, Err(Some("srv-master-first"))),
            (typing, false, Err(Some("srv-master-first"))),
        ];
        for (master, filled, want) in cases {
            let f = if filled { AddressForm { master: master.clone(), ..server.clone() } } else { AddressForm { master: master.clone(), ..Default::default() } };
            assert_eq!(super::can_save(&f), want, "server filled in {filled}");
        }
        let chosen = AddressForm { chosen: Some(0), ..Default::default() };
        let typing = Change::New { first: String::new(), again: String::new() };
        for (master, chosen, want) in [(Change::None, &chosen, Ok(())), (Change::Remove, &chosen, Ok(())), (Change::None, &AddressForm::default(), Err(None)), (typing.clone(), &chosen, Err(Some("srv-master-first"))), (typing, &AddressForm::default(), Err(Some("srv-master-first")))] {
            let f = AddressForm { master, ..chosen.clone() };
            assert_eq!(super::can_delete(&f), want, "chosen {:?}", f.chosen);
        }
    }

    /// Piero, 7/12 (P26): the fields of a new master password open, Save, Save and connect and
    /// Delete of the servers are greyed out, say why under the pointer, and save or delete nothing;
    /// the new password stays typed. Cancelled, Save saves again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn server_buttons_wait_for_the_new_master_password() {
        if own_folder("server_manager::tests::server_buttons_wait_for_the_new_master_password") {
            return;
        }
        let mut h = manager("srv-grey");
        let typed = Change::New { first: "violet-harbor-lantern-93".into(), again: "violet-harbor-lantern-93".into() };
        {
            let f = h.app.server_manager.as_mut().unwrap();
            f.name = "changed".into();
            f.master = typed.clone();
        }
        h.keep_painted = true;
        // Until the window has faded in.
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let t = |h: &Harness, id: &str| h.app.i18n.t(id);
        let (save, connect, delete, why) = (t(&h, "srv-save"), t(&h, "srv-connect"), t(&h, "srv-delete"), t(&h, "srv-master-first"));
        for label in [&save, &connect, &delete] {
            let at = button_at(&h, label);
            // The pointer away first: the tooltip of the button before could cover this one.
            h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
            h.frame(Vec::new());
            h.click(at);
            assert!(h.app.server_manager.is_some(), "{label}: the window closed");
            assert!(form(&h).master == typed, "{label}: the new master password went");
            assert_eq!(form(&h).servers[0].name, "nas", "{label}: the server was saved");
            assert!(!form(&h).deleting && form(&h).servers.len() == 1, "{label}: Delete asked, or the server deleted");
            // egui shows no tooltip right after a click: the pointer out and back, then still.
            h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
            h.frame(vec![egui::Event::PointerMoved(at)]);
            for _ in 0..60 {
                h.frame(Vec::new());
            }
            assert!(h.visible(&why), "{label}: no {why:?} under the pointer");
        }
        // The pointer away first: the tooltip would cover Save.
        h.app.server_manager.as_mut().unwrap().master = Change::None;
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
        h.frame(Vec::new());
        let at = button_at(&h, &save);
        h.click(at);
        assert_eq!(form(&h).servers[0].name, "changed", "Save, the new master password cancelled: not saved");
    }

    /// #311: "Delete this server?" opens on Cancel: Enter keeps the server; Tab goes to Delete,
    /// Enter deletes it. Esc cancels the question, the window stays.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn deleting_a_server_opens_on_cancel() {
        if own_folder("server_manager::tests::deleting_a_server_opens_on_cancel") {
            return;
        }
        let mut h = manager("srv-delete");
        ask(&mut h, |f| f.deleting = true);
        h.key(Key::Enter);
        assert!(!form(&h).deleting && form(&h).servers.len() == 1, "Enter on the question deleted the server, or left the question");
        ask(&mut h, |f| f.deleting = true);
        h.key(Key::Escape);
        assert!(!form(&h).deleting && form(&h).servers.len() == 1, "Esc did not cancel the question");
        ask(&mut h, |f| f.deleting = true);
        h.key(Key::Tab);
        h.key(Key::Enter);
        assert!(form(&h).servers.is_empty() && h.app.saved_servers.is_empty(), "Tab and Enter did not delete the server");
    }

    /// Audit 8/12 T8.5 (c): with "Delete this server?" open, Set master password closes the
    /// question, as Remove does: its Delete stayed, and deleted the server while the new master
    /// password was typed (Piero, 7/12: Delete greyed out then).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_new_master_password_closes_the_delete_question() {
        if own_folder("server_manager::tests::a_new_master_password_closes_the_delete_question") {
            return;
        }
        let mut h = manager("srv-delete-master");
        h.app.server_manager.as_mut().unwrap().deleting = true;
        h.keep_painted = true;
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let set = h.app.i18n.t("vault-set");
        let at = button_at(&h, &set);
        h.click(at);
        let f = form(&h);
        assert!(matches!(f.master, Change::New { .. }), "the fields of a new master password not open");
        assert!(!f.deleting, "\"Delete this server?\" still open");
    }

    /// #311: "Remove the master password?" opens on Cancel: Enter keeps it; Esc cancels the
    /// question and leaves the window open; Tab goes to Remove, Enter removes it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn removing_the_master_password_opens_on_cancel() {
        if own_folder("server_manager::tests::removing_the_master_password_opens_on_cancel") {
            return;
        }
        let mut h = manager("srv-vault");
        crate::servers::set_password("correct horse battery staple 311").unwrap();
        ask(&mut h, |f| f.master = Change::Remove);
        h.key(Key::Enter);
        assert!(form(&h).master == Change::None && crate::servers::encrypted(), "Enter on the question removed the master password, or left the question");
        ask(&mut h, |f| f.master = Change::Remove);
        h.key(Key::Escape);
        assert!(form(&h).master == Change::None && crate::servers::encrypted(), "Esc did not cancel the question only");
        ask(&mut h, |f| f.master = Change::Remove);
        h.key(Key::Tab);
        h.key(Key::Enter);
        assert!(!crate::servers::encrypted(), "Tab and Enter did not remove the master password");
    }

    /// Audit 8/12 SVA (Piero, 8/12): "Servers saved in plain text" already said, a master password
    /// set in the server manager makes it due again (also at the next start: the settings file
    /// says so); the master password removed, the next save of a server in plain text says it,
    /// once. It was said once in the life of the settings.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn plain_servers_said_again_after_a_master_password() {
        if own_folder("server_manager::tests::plain_servers_said_again_after_a_master_password") {
            return;
        }
        let mut h = manager("srv-plain-again");
        assert!(h.app.settings.servers_plain_warned, "the warning not taken as said at the start");
        let password = "Made-up-master-password-for-the-tests".to_string();
        h.app.server_manager.as_mut().unwrap().master = Change::New { first: password.clone(), again: password };
        h.keep_painted = true;
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let at = button_at(&h, &h.app.i18n.t("vault-save"));
        h.click(at);
        h.until(|a| a.server_manager.as_ref().is_some_and(|f| f.setting.is_none()), "the master password set");
        assert!(crate::servers::encrypted() && form(&h).error.is_none(), "the master password not set: {:?}", form(&h).error);
        let file = crate::settings_merge::now(&crate::settings::config_path("settings.json").unwrap(), "servers_plain_warned");
        assert_eq!(file, Some(serde_json::Value::Bool(false)), "the settings file does not say the warning is due again");
        crate::servers::remove_password().unwrap();
        let save = |h: &mut Harness, name: &str| {
            h.app.notice = None;
            h.app.server_manager.as_mut().unwrap().name = name.into();
            h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
            h.frame(Vec::new());
            let at = button_at(h, &h.app.i18n.t("srv-save"));
            h.click(at);
            assert_eq!(form(h).servers[0].name, name, "not saved");
            h.app.notice.as_ref().map(|n| n.title.clone())
        };
        let title = h.app.i18n.t("vault-plain-title");
        assert_eq!(save(&mut h, "changed"), Some(title), "not said after the master password");
        assert_eq!(save(&mut h, "changed again"), None, "said twice");
    }

    /// "Save the master password" pressed, its thread held at the lock of the servers until what is
    /// returned is dropped.
    fn setting_held(h: &mut Harness) -> crate::proc_lock::Held {
        let password = "Made-up-master-password-for-the-tests".to_string();
        h.app.server_manager.as_mut().unwrap().master = Change::New { first: password.clone(), again: password };
        h.keep_painted = true;
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let at = button_at(h, &h.app.i18n.t("vault-save"));
        let held = crate::servers::hold().expect("the lock");
        h.click(at);
        h.until(|_| crate::proc_lock::waited_for("servers.lock".as_ref()), "the master password at the lock");
        assert!(form(h).setting.is_some(), "not being set");
        held
    }

    /// R10.1 and R12.3: the ✕ of EyeCanSee while the new master password is being set waits for its
    /// end, then EyeCanSee closes by itself, the servers encrypted; the end without a ✕ (the session's)
    /// waits too. Save and connect cannot be pressed meanwhile.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_close_waits_for_the_new_master_password() {
        if own_folder("server_manager::tests::the_close_waits_for_the_new_master_password") {
            return;
        }
        let mut h = manager("srv-close-setting");
        let held = setting_held(&mut h);
        assert_eq!(super::can_save(form(&h)), Err(Some("srv-master-first")));
        assert!(crate::save_end::any(), "an end without a ✕ would not wait for it");
        assert!(!h.close(), "closed, the master password not set");
        for _ in 0..5 {
            h.frame(Vec::new());
        }
        assert!(h.app.ending.quitting.is_none(), "closing before the master password is set");
        drop(held);
        h.until(|a| a.ending.quitting.is_some(), "EyeCanSee closes by itself");
        assert!(crate::servers::encrypted(), "the master password not set");
        assert!(h.close(), "its own close held back");
    }

    /// R10.1: the new master password that cannot be set keeps EyeCanSee open after the ✕, with why;
    /// the next ✕ closes it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_master_password_not_set_is_said_after_the_close() {
        if own_folder("server_manager::tests::a_master_password_not_set_is_said_after_the_close") {
            return;
        }
        let mut h = manager("srv-close-failed");
        let held = setting_held(&mut h);
        assert!(!h.close(), "closed, the master password not set");
        // Something else in the place of the file: it cannot be written.
        std::fs::create_dir_all(crate::settings::config_path("servers.vault").unwrap()).unwrap();
        drop(held);
        h.until(|a| a.server_manager.as_ref().is_some_and(|f| f.setting.is_none()), "its end");
        assert!(form(&h).error.is_some() && h.app.ending.quitting.is_none(), "not said: {:?}", form(&h).error);
        assert!(h.close(), "the next ✕ held back");
    }

    /// #130: the master password changed in another window while this one still has the old key,
    /// nothing saved here in between: File > Server manager asks for the password, as when the
    /// servers are locked, and does not open on an empty list.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn server_manager_after_a_master_password_changed_elsewhere() {
        if own_folder("server_manager::tests::server_manager_after_a_master_password_changed_elsewhere") {
            return;
        }
        let mut h = super::changed_elsewhere("srv-elsewhere");
        let ctx = h.ctx.clone();
        h.app.run(&ctx, crate::actions::Act::Servers);
        super::password_asked(&h);
    }

    /// Audit 8/12 SVR: the master password open in this window, then `servers.vault` gone (removed
    /// by hand, a sync tool) and no `servers.json`: File > Server manager opens on the servers this
    /// window remembered with the master password on (the file written again, encrypted) and says
    /// "Servers file written again" once. It opened on an empty list with "No master password",
    /// and the next save wrote the plain file. With `servers.json` there (the master password
    /// removed in another window) nothing is written again and nothing said.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_servers_file_written_again_when_gone() {
        if own_folder("server_manager::tests::the_servers_file_written_again_when_gone") {
            return;
        }
        let mut h = Harness::new(&folder("srv-gone", &["a.jpg"]));
        let nas = crate::servers::Saved { name: "Home NAS".into(), scheme: "ftp".into(), host: "nas.invalid".into(), password: "segreta".into(), ..Default::default() };
        crate::servers::save(std::slice::from_ref(&nas)).unwrap();
        crate::servers::set_password("Made-up-master-password-for-the-tests").unwrap();
        let (vault, plain) = (crate::settings::config_path("servers.vault").unwrap(), crate::settings::config_path("servers.json").unwrap());
        let ctx = h.ctx.clone();
        let open = |h: &mut Harness| {
            (h.app.server_manager, h.app.notice) = (None, None);
            h.app.run(&ctx, crate::actions::Act::Servers);
            h.frame(Vec::new());
            let servers = h.app.server_manager.as_ref().map(|f| f.servers.clone());
            (servers, crate::servers::encrypted(), plain.exists(), h.app.notice.as_ref().map(|n| n.title.clone()))
        };
        std::fs::remove_file(&vault).unwrap();
        let title = h.app.i18n.t("vault-rewritten-title");
        assert_eq!(open(&mut h), (Some(vec![nas.clone()]), true, false, Some(title)), "(servers, encrypted, plain file, message)");
        assert_eq!(open(&mut h), (Some(vec![nas.clone()]), true, false, None), "said twice");
        std::fs::write(&plain, serde_json::to_vec(std::slice::from_ref(&nas)).unwrap()).unwrap();
        std::fs::remove_file(&vault).unwrap();
        assert_eq!(open(&mut h), (Some(vec![nas]), false, true, None), "the master password removed elsewhere");
    }
}
