//! The master password of the saved servers: asked once per session before the first one is used
//! (the window `Unlock`), and set, changed or removed at the top of File > Server manager, with a
//! strength meter and the password typed twice.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32};

use crate::address::AddressForm;
use crate::password_form::{Field, Said, Texts};
use crate::{App, servers};

/// What waits for the master password.
#[derive(Clone)]
pub(crate) enum Then {
    Open(String),
    /// File > Open location's "Save and open": the server to save, then the address to open.
    SaveOpen(servers::Saved, String),
    /// The server manager, on this server (Edit… in the panel), found by what it is: by its place it
    /// could be another one in the file read after the unlock (audit 8/12 T8.5).
    Manager(Option<servers::Saved>),
    /// The left panel's list of servers.
    Panel,
    /// Changed versions left by an earlier start, to be sent (`kept::start`).
    Kept,
}

/// What a job on a thread of its own answers, once it has.
pub(crate) type Answer<T> = Arc<Mutex<Option<T>>>;

/// `job`, the key of a master password derived, on a thread of its own: on the window's the window
/// stood still for half a second and more (audit 30/12 N03.3).
fn aside<T: Send + 'static>(ctx: &egui::Context, job: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    let (answer, ctx) = (Answer::default(), ctx.clone());
    let to = Arc::clone(&answer);
    std::thread::spawn(move || {
        let done = job();
        *to.lock().unwrap() = Some(done);
        ctx.request_repaint();
    });
    answer
}

/// The answer of `job`, once it is there: then the job is over.
fn answered<T>(job: &mut Option<Answer<T>>) -> Option<T> {
    let answer = job.as_ref()?.lock().unwrap().take()?;
    *job = None;
    Some(answer)
}

/// How strong `password` is, reckoned again only when it has `changed` (audit 30/12 N03.4). `kept` goes
/// with the window of the password: in egui's memory it would stay until EyeCanSee closes.
pub(crate) fn strength(kept: &mut Option<u8>, changed: bool, password: &str) -> u8 {
    if changed {
        *kept = None;
    }
    *kept.get_or_insert_with(|| {
        #[cfg(test)]
        tests::RECKONED.with(|n| n.set(n.get() + 1));
        servers::vault::strength(password)
    })
}

/// The window asking for the master password.
#[derive(Clone)]
pub(crate) struct Unlock {
    password: String,
    wrong: Option<String>,
    then: Then,
    /// The field takes the keyboard (`password_form`).
    focus: bool,
    /// The eye: the password typed shown.
    shown: bool,
    /// The password being tried.
    trying: Option<Answer<Result<servers::Opened, Option<String>>>>,
}

impl Unlock {
    pub(crate) fn new(then: Then) -> Self {
        Unlock { password: String::new(), wrong: None, then, focus: true, shown: false, trying: None }
    }
}

/// Set, change or remove, at the top of the server manager.
#[derive(Clone, Default, PartialEq)]
pub(crate) enum Change {
    #[default]
    None,
    /// A new password (also in place of the old one), typed twice.
    New { first: String, again: String },
    Remove,
}

/// The strength a new master password needs ("strong" for zxcvbn).
pub(crate) const STRONG: u8 = 3;

/// Is it an address of a server (the master password may hold its password and key)?
pub(crate) fn remote(address: &str) -> bool {
    ["ftp://", "ftps://", "sftp://"].iter().any(|s| address.trim().to_ascii_lowercase().starts_with(s))
}

pub(crate) fn strength_color(score: u8) -> Color32 {
    match score {
        0 | 1 => Color32::from_rgb(0xd3, 0x2f, 0x2f),
        2 => Color32::from_rgb(0xf5, 0x7c, 0x00),
        3 => Color32::from_rgb(0x7c, 0xb3, 0x42),
        _ => Color32::from_rgb(0x2e, 0x7d, 0x32),
    }
}

impl App {
    /// The master password before what waits for it; locked servers: nothing else happens.
    pub(crate) fn ask_master(&mut self, then: Then) {
        // Whoever asks has just looked at the file: what was drawn before may say that there is none.
        servers::look_again();
        self.unlock = Some(Unlock::new(then));
    }

    pub(crate) fn unlock_window(&mut self, ctx: &egui::Context) {
        let Some(mut u) = self.unlock.clone() else { return };
        // The master password removed in another window meanwhile (#130): nothing to unlock, what
        // waited goes on; it said "The file of the servers cannot be read" (audit 8/12 T8.2).
        if !servers::encrypted_drawn() {
            log!("servers: no master password any more, nothing to unlock");
            self.unlock = None;
            self.reload_servers();
            self.after_unlock(ctx, u.then);
            return;
        }
        match answered(&mut u.trying) {
            Some(Ok(opened)) => {
                log!("servers unlocked");
                servers::unlocked(opened);
                self.unlock = None;
                self.reload_servers();
                self.after_unlock(ctx, u.then);
                return;
            }
            Some(Err(e)) => {
                u.wrong = Some(e.map_or(self.i18n.t("vault-wrong"), |e| self.i18n.told_in("vault-unreadable", &e)));
                u.focus = true;
            }
            None => {}
        }
        let t = |id| self.i18n.t(id);
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "unlock");
        let texts = Texts {
            title: t("vault-unlock-title"),
            name: None,
            text: t("vault-unlock-text"),
            note: t("password-note"),
            wrong: u.wrong.clone(),
            field: t("crypt-password"),
            eye: t("crypt-show"),
            open: t("vault-unlock"),
            cancel: t("delete-no"),
        };
        let field = Field { typed: &mut u.password, shown: &mut u.shown, focus: &mut u.focus, busy: u.trying.is_some() };
        let answer = crate::password_form::draw(ctx, "unlock", &texts, field, keys).map(|s| s == Said::Open);
        match answer {
            Some(true) => {
                let password = std::mem::take(&mut u.password);
                (u.trying, u.wrong) = (Some(aside(ctx, move || servers::opened(&password))), None);
                self.unlock = Some(u);
            }
            Some(false) => self.unlock = None,
            None => self.unlock = Some(u),
        }
    }

    /// What waited for the master password.
    fn after_unlock(&mut self, ctx: &egui::Context, then: Then) {
        match then {
            Then::Open(address) => self.open_source(ctx, &address),
            Then::SaveOpen(s, address) => match self.keep_server(s) {
                Ok(()) => self.open_source(ctx, &address),
                Err(e) => self.error = Some(self.i18n.told_under("srv-save-failed", &e)),
            },
            Then::Manager(on) => self.server_manager = Some(AddressForm::manager_on(on.as_ref())),
            Then::Panel => {}
            Then::Kept => self.kept_start_unlocked(ctx),
        }
    }

    /// The master password at the top of the server manager, standing out: its state, and set,
    /// change or remove. Without it, in the warning colours with the triangle, as the error bar and
    /// the message about servers saved in plain text.
    pub(crate) fn master_section(&self, ui: &mut egui::Ui, f: &mut AddressForm) {
        let t = |id| self.i18n.t(id);
        if let Some(set) = answered(&mut f.setting) {
            (f.error, f.master) = (set.err(), Change::None);
            f.master_set = f.error.is_none();
            log!("master password set: {:?}", f.error);
        }
        let encrypted = servers::encrypted_drawn();
        let (frame, ink) = match encrypted {
            true => (egui::Frame::group(ui.style()).stroke(egui::Stroke::new(2.0, crate::theme::good(ui.visuals()))), crate::theme::good(ui.visuals())),
            false => (crate::theme::warning_frame(ui.visuals()), crate::theme::warning_text(ui.visuals())),
        };
        frame.inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if !encrypted {
                    crate::theme::warning_icon(ui, 20.0);
                }
                ui.label(egui::RichText::new(t(if encrypted { "vault-on" } else { "vault-off" })).strong().color(ink));
            });
            match f.master.clone() {
                Change::None => {
                    ui.label(t(if encrypted { "vault-on-hint" } else { "vault-off-hint" }));
                    ui.horizontal(|ui| {
                        // One question at a time: "Delete this server?" goes (audit 8/12 T8.5).
                        if ui.button(t(if encrypted { "vault-change" } else { "vault-set" })).clicked() {
                            (f.master, f.strength, f.deleting) = (Change::New { first: String::new(), again: String::new() }, None, false);
                        }
                        if encrypted && ui.button(t("vault-remove")).clicked() {
                            (f.master, f.deleting) = (Change::Remove, false);
                        }
                    });
                }
                Change::New { .. } => self.new_master(ui, f),
                Change::Remove => {
                    crate::error_bar::inline(ui, &t("vault-remove-warning"));
                    // On Cancel: the servers go back to plain text (#311).
                    let labels = [(t("vault-remove-yes"), true), (t("delete-no"), true)];
                    match ui.horizontal(|ui| crate::confirm::buttons(ui, "server-manager", &labels, 1)).inner {
                        Some(0) => {
                            f.error = servers::remove_password().err().map(|e| e.to_string());
                            log!("master password removed: {:?}", f.error);
                            f.master = Change::None;
                        }
                        Some(_) => f.master = Change::None,
                        None => {}
                    }
                }
            }
        });
    }

    /// A new master password: typed twice, its strength in colour, saved only when strong.
    fn new_master(&self, ui: &mut egui::Ui, f: &mut AddressForm) {
        let t = |id| self.i18n.t(id);
        let Change::New { mut first, mut again } = f.master.clone() else { return };
        // While it is being set, nothing here can be changed.
        let idle = f.setting.is_none();
        let mut changed = false;
        egui::Grid::new("vault-new").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            let label = ui.label(t("vault-new"));
            changed = crate::password_form::secret_field(ui, idle, egui::TextEdit::singleline(&mut first).password(true).desired_width(260.0)).labelled_by(label.id).changed();
            ui.end_row();
            let label = ui.label(t("vault-again"));
            crate::password_form::secret_field(ui, idle, egui::TextEdit::singleline(&mut again).password(true).desired_width(260.0)).labelled_by(label.id);
            ui.end_row();
        });
        let score = strength(&mut f.strength, changed, &first);
        let color = strength_color(score);
        let label = self.i18n.t(&format!("vault-strength-{score}"));
        ui.add(egui::ProgressBar::new((score as f32 + 1.0) / 5.0).fill(color).desired_width(380.0).text(label));
        let same = !first.is_empty() && first == again;
        if score < STRONG {
            // The colour stays on the bar: in it the text read badly (red or orange, low contrast).
            crate::error_bar::hint(ui, &t("vault-too-weak"));
        } else if !again.is_empty() && !same {
            crate::error_bar::hint(ui, &t("vault-different"));
        }
        ui.label(egui::RichText::new(t("vault-forget")).small());
        ui.horizontal(|ui| {
            if ui.add_enabled(idle && same && score >= STRONG, egui::Button::new(t("vault-save"))).clicked() {
                let password = first.clone();
                // The end waits for it (`save_end`), and the ✕ too (`close_during_master`).
                let set = crate::save_end::under_way(async move { servers::set_password(&password).map_err(|e| e.to_string()) });
                let rt = self.rt.handle().clone();
                f.setting = Some(aside(ui.ctx(), move || rt.block_on(set)));
            }
            if ui.add_enabled(idle, egui::Button::new(t("delete-no"))).clicked() {
                f.master = Change::None;
                return;
            }
            f.master = Change::New { first: std::mem::take(&mut first), again: std::mem::take(&mut again) };
        });
    }
}

#[cfg(test)]
mod tests {
    use super::Then;
    use crate::audit_family_1::own_folder;

    thread_local! {
        /// How many times `strength` reckoned one.
        pub(super) static RECKONED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Audit 8/12 T8.2: the master password changed in another window while this one still has the
    /// old key. A saved server opened from the panel, or "Save and open", asks for the new master
    /// password first; they tried the server without its password and key (a login refused, one
    /// more failed attempt in the server's log), or said the servers are locked.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_saved_server_after_a_master_password_changed_elsewhere() {
        if own_folder("vault_page::tests::a_saved_server_after_a_master_password_changed_elsewhere") {
            return;
        }
        let mut h = crate::server_manager::changed_elsewhere("vault-open-elsewhere");
        let (ctx, base) = (h.ctx.clone(), h.app.base.clone());
        h.app.open_back(&ctx, "ftp://nas.invalid/");
        assert!(matches!(h.app.unlock.as_ref().map(|u| &u.then), Some(Then::Open(_))), "the server opened without the master password");
        assert_eq!(h.app.base, base, "a source opened");
        h.app.unlock = None;
        let nas = crate::servers::Saved { scheme: "ftp".into(), host: "nas.invalid".into(), password: "new".into(), ..Default::default() };
        h.app.address_answered(&ctx, crate::address::AddressForm::default(), Some(nas), "ftp://nas.invalid/".into());
        assert!(matches!(h.app.unlock.as_ref().map(|u| &u.then), Some(Then::SaveOpen(..))), "Save and open without the master password");
        assert!(h.app.open_address.is_none() && h.app.base == base, "the error said, or a source opened");
    }

    /// Audit 30/12 N03.3: the master password is tried on a thread of its own: the frame that gives it
    /// ends with the window still there, waiting; a wrong one is said, the right one goes on.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_master_password_is_tried_aside() {
        if own_folder("vault_page::tests::the_master_password_is_tried_aside") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("vault-aside", &["a.jpg"]));
        crate::servers::set_password("Made-up-master-password-for-the-tests").unwrap();
        h.app.ask_master(Then::Manager(None));
        let mut give = |password: &str| {
            h.frame(Vec::new());
            h.app.unlock.as_mut().unwrap().password = password.into();
            h.key(eframe::egui::Key::Enter);
            assert!(h.app.unlock.as_ref().is_some_and(|u| u.trying.is_some() && u.password.is_empty()), "not tried aside");
            h.until(|a| a.unlock.as_ref().is_none_or(|u| u.trying.is_none()), "the password tried");
            (h.app.unlock.as_ref().map(|u| u.wrong.is_some()), h.app.server_manager.is_some())
        };
        assert_eq!(give("A-wrong-made-up-password"), (Some(true), false), "(still asked, as wrong; the server manager)");
        assert_eq!(give("Made-up-master-password-for-the-tests"), (None, true));
    }

    /// Audit 30/12 N03.4: how strong a password is follows what is typed, and is kept while it stays.
    /// R12.1: nothing made from the password stays in egui's memory, which nobody empties. In the
    /// window itself, the first field typed in.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_strength_follows_the_password() {
        use eframe::egui::{Event, Id, Key};
        if own_folder("vault_page::tests::the_strength_follows_the_password") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("vault-strength", &["a.jpg"]));
        h.app.open_server_manager(None, |_| {});
        let strong = "violet-harbor-lantern-93";
        h.app.server_manager.as_mut().unwrap().master = super::Change::New { first: "a".into(), again: String::new() };
        h.keep_painted = true;
        let said = |h: &mut crate::audit_family_1::Harness, password: &str| {
            for _ in 0..30 {
                h.frame(Vec::new());
            }
            let word = h.app.i18n.t(&format!("vault-strength-{}", crate::servers::vault::strength(password)));
            assert!(h.painted.iter().any(|(t, _)| *t == word), "{password}: {word:?} not said: {:?}", h.painted);
            RECKONED.with(|n| n.replace(0))
        };
        assert_eq!(said(&mut h, "a"), 1, "reckoned again with the password as it was");
        // Its field, under its label.
        let label = h.app.i18n.t("vault-new");
        let at = h.painted.iter().find(|(t, _)| *t == label).unwrap().1.right_center();
        h.click(at + eframe::egui::vec2(60.0, 0.0));
        h.key_with(Key::A, eframe::egui::Modifiers::COMMAND);
        h.frame(vec![Event::Text(strong.into())]);
        assert_eq!(said(&mut h, strong), 1, "of the new password, once");
        assert!(h.ctx.data(|d| d.get_temp::<(Id, u8)>(Id::unique("vault-strength"))).is_none(), "kept in egui's memory");
    }

    /// R12.2: the master password set in another window a moment ago, this window having just drawn
    /// that there is none: it is asked all the same.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_master_password_just_set_elsewhere_is_asked() {
        if own_folder("vault_page::tests::a_master_password_just_set_elsewhere_is_asked") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("vault-just-set", &["a.jpg"]));
        crate::servers::changed_in_another_window("Made-up-master-password-for-the-tests");
        // As drawn just before: the second it is kept cannot run out during the test.
        crate::servers::drawn_as(false);
        assert!(!h.app.open_server_manager(None, |_| {}), "opened without the master password");
        h.frame(Vec::new());
        assert!(h.app.unlock.is_some() && h.app.server_manager.is_none(), "not asked");
    }

    /// Audit 8/12 T8.2: the master password asked, then removed in another window: nothing to
    /// unlock, what waited goes on (here the server manager, on the servers now in plain text); it
    /// said "The file of the servers cannot be read" at every try.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_master_password_removed_while_asked() {
        if own_folder("vault_page::tests::the_master_password_removed_while_asked") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("vault-removed", &["a.jpg"]));
        let nas = crate::servers::Saved { name: "Home NAS".into(), scheme: "ftp".into(), host: "nas.invalid".into(), ..Default::default() };
        crate::servers::save(std::slice::from_ref(&nas)).unwrap();
        crate::servers::set_password("Made-up-master-password-for-the-tests").unwrap();
        h.app.ask_master(Then::Manager(None));
        h.frame(Vec::new());
        crate::servers::remove_password().unwrap();
        h.frame(Vec::new());
        assert!(h.app.unlock.is_none(), "still asking for a master password that is not there");
        assert_eq!(h.app.server_manager.as_ref().map(|f| f.servers.clone()), Some(vec![nas.clone()]), "the server manager not open on the servers");
        assert_eq!(h.app.saved_servers, vec![nas]);
    }

    /// Audit 8/12 T8.5 (a): Edit… of the second saved server after another window changed the
    /// master password: once the new one is typed, the server manager opens on that server; it
    /// opened on the first one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn edit_waits_for_the_master_password_on_its_server() {
        if own_folder("vault_page::tests::edit_waits_for_the_master_password_on_its_server") {
            return;
        }
        let mut h = crate::server_manager::changed_elsewhere("vault-edit-on");
        crate::servers::unlock("Another-made-up-password-for-the-tests").unwrap();
        let second = crate::servers::Saved { name: "Second".into(), scheme: "sftp".into(), host: "second.invalid".into(), ..Default::default() };
        let mut both = crate::servers::load();
        both.push(second.clone());
        crate::servers::save(&both).unwrap();
        crate::servers::changed_in_another_window("A-third-made-up-password-for-the-tests");
        h.app.saved_servers = both;
        assert!(!h.app.open_server_manager(Some(second.clone()), |_| {}), "opened without the new master password");
        let then = h.app.unlock.take().expect("the master password not asked").then;
        crate::servers::unlock("A-third-made-up-password-for-the-tests").unwrap();
        let ctx = h.ctx.clone();
        h.app.after_unlock(&ctx, then);
        let f = h.app.server_manager.as_ref().expect("the server manager not open");
        assert_eq!(f.chosen.and_then(|i| f.servers.get(i)).map(|s| s.name.as_str()), Some("Second"), "another server chosen");
    }

    /// Audit 8/12 T8.2, with T8.4: a plain file of the servers that cannot be read asks for no
    /// master password (there is none).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn no_master_password_for_an_unreadable_plain_file() {
        if own_folder("vault_page::tests::no_master_password_for_an_unreadable_plain_file") {
            return;
        }
        let file = crate::settings::config_path("servers.json").unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"[{\"host\": \"Citt\xe0\"}]").unwrap();
        assert!(!crate::servers::needs_master());
    }

    #[test]
    fn server_addresses() {
        for a in ["sftp://nas/", "ftp://me@nas.lan/Foto/", " FTPS://nas:21/"] {
            assert!(super::remote(a), "{a}");
        }
        for a in ["/home/me/Foto/", "mtp://X/", "C:\\Foto"] {
            assert!(!super::remote(a), "{a}");
        }
    }
}
