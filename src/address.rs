//! File > Open location: the window with a whole address or its parts, the fields shared with
//! the server manager, and the address for the log.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Key};
use percent_encoding::percent_decode_str;

use crate::servers::{self, Saved};
use crate::App;
use crate::confirm::FollowList;

/// Protocols of File > Open location.
const SCHEMES: &[&str] = &["ftp", "ftps", "sftp"];

/// File > Open location: a whole address, or its parts; File > Server manager: the saved servers.
#[derive(Clone, Default)]
pub(crate) struct AddressForm {
    pub(crate) url: String,
    pub(crate) scheme: usize,
    pub(crate) host: String,
    pub(crate) port: String,
    pub(crate) user: String,
    pub(crate) password: String,
    pub(crate) folder: String,
    /// The name it is saved with ("" = the server).
    pub(crate) name: String,
    pub(crate) key_file: String,
    pub(crate) key_passphrase: String,
    pub(crate) servers: Vec<Saved>,
    /// The saved server the fields come from; `None`: a new one.
    pub(crate) chosen: Option<usize>,
    /// Asking whether to delete the chosen server.
    pub(crate) deleting: bool,
    /// Why the servers could not be saved.
    pub(crate) error: Option<String>,
    /// Opened because the server refused the login: why, shown at the top of the window (behind
    /// it, in the grid and the side panel, it could not be read).
    pub(crate) refused: Option<String>,
    /// The refused server is a saved one: Enter is "Save and open", so its new password stays;
    /// otherwise Enter is "Open".
    pub(crate) enter_saves: bool,
    /// Opened because the saved key of this server (index) did not open: the message, shown
    /// above its fields until it is saved again.
    pub(crate) key_problem: Option<(usize, String)>,
    /// The key file chosen in the system window, filled in when it closes.
    pub(crate) key_pick: Arc<Mutex<Option<PathBuf>>>,
    /// Server manager: setting, changing or removing the master password.
    pub(crate) master: crate::vault_page::Change,
    /// Server manager: how strong the new master password typed is (`vault_page::strength`).
    pub(crate) strength: Option<u8>,
    /// Server manager: the new master password being set, on a thread of its own.
    pub(crate) setting: Option<crate::vault_page::Answer<Result<(), String>>>,
    /// Server manager: the saved servers just changed.
    pub(crate) changed: bool,
    /// Server manager: a new master password just saved (audit 8/12 SVA).
    pub(crate) master_set: bool,
    /// Server manager: the plain file of the servers is there and cannot be read (SVL).
    pub(crate) unreadable: bool,
    /// Just opened: the address field takes the focus.
    pub(crate) first: bool,
    /// Opened to ask for the password (`asking_password`): the password field takes the focus.
    pub(crate) password_focus: bool,
}

impl AddressForm {
    /// File > Open location.
    pub(crate) fn new() -> Self {
        Self { first: true, ..Default::default() }
    }

    /// File > Server manager: the saved servers, `on` chosen, found by what it is (Edit… in the
    /// panel: the row's place may be another server in the file, changed by another window, audit
    /// 8/12 T8.5); not there, or none: the first one.
    pub(crate) fn manager_on(on: Option<&Saved>) -> Self {
        let (servers, unreadable) = servers::load_said();
        let mut f = Self { servers, unreadable, ..Default::default() };
        let at = on.and_then(|on| f.servers.iter().position(|s| s == on));
        f.choose(at.or((!f.servers.is_empty()).then_some(0)));
        f
    }

    /// An FTP or FTPS address with a user but no password, as the last location is saved: the
    /// form filled in with its parts, waiting for the password. `None` for any other address,
    /// and for a saved server with its password.
    pub(crate) fn asking_password(address: &str) -> Option<Self> {
        let u = url::Url::parse(address).ok()?;
        if u.scheme() == "sftp" || u.username().is_empty() || u.password().is_some() || servers::find(address).is_some_and(|s| !s.password.is_empty()) {
            return None;
        }
        Self::for_password(address)
    }

    /// A server that refused the login: the form filled in with the address's parts, waiting for
    /// the password. `None` for an address that is not a server's.
    pub(crate) fn for_password(address: &str) -> Option<Self> {
        let u = url::Url::parse(address).ok()?;
        let scheme = SCHEMES.iter().position(|s| *s == u.scheme())?;
        let decode = |s: &str| percent_decode_str(s).decode_utf8_lossy().into_owned();
        Some(Self {
            scheme,
            host: u.host_str()?.to_string(),
            port: u.port().map(|p| p.to_string()).unwrap_or_default(),
            user: decode(u.username()),
            folder: crate::source::server_path(&u),
            password_focus: true,
            ..Default::default()
        })
    }

    /// The address to open: the one typed whole, read as in the address bar (`typed_address`),
    /// otherwise built from the parts (user and password escaped). `None`: nothing to open yet, or
    /// a port that is not a number.
    pub(crate) fn address(&self) -> Option<String> {
        if !self.url.trim().is_empty() {
            return Some(crate::navigation::typed_address(&self.url)).filter(|a| !a.is_empty());
        }
        let host = self.host.trim();
        if host.is_empty() {
            return None;
        }
        let mut u = url::Url::parse(&format!("{}://{host}/", SCHEMES[self.scheme])).ok()?;
        if !self.port.trim().is_empty() {
            u.set_port(Some(self.port.trim().parse().ok()?)).ok()?;
        }
        // Encoded here: `url` leaves a "%" as it is, and "ab%cd" came back as another password
        // (a Storage Box refused it, 2026-11-08).
        let encoded = |s: &str| percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string();
        // Spaces around a pasted user are not part of it; around a password they may be.
        if !self.user.trim().is_empty() {
            u.set_username(&encoded(self.user.trim())).ok()?;
        }
        if !self.password.is_empty() {
            u.set_password(Some(&encoded(&self.password))).ok()?;
        }
        u.set_path(&servers::folder_path(&self.folder));
        Some(u.to_string())
    }

    /// The fields of a saved server, or empty ones for a new server.
    pub(crate) fn choose(&mut self, chosen: Option<usize>) {
        let s = chosen.and_then(|i| self.servers.get(i)).cloned().unwrap_or_default();
        self.scheme = SCHEMES.iter().position(|x| *x == s.scheme).unwrap_or(0);
        self.port = s.port.map(|p| p.to_string()).unwrap_or_default();
        (self.name, self.host, self.user, self.password, self.folder) = (s.name, s.host, s.user, s.password, s.folder);
        (self.key_file, self.key_passphrase) = (s.key_file, s.key_passphrase);
        (self.chosen, self.deleting, self.error) = (chosen, false, None);
        self.url.clear();
    }

    /// The fields as a saved server, without the spaces around them (passwords and passphrases
    /// as typed: spaces can be part of them). `None` without a server or with a bad port.
    pub(crate) fn saved(&self) -> Option<Saved> {
        let host = self.host.trim();
        let port = self.port.trim();
        let port = if port.is_empty() { None } else { Some(port.parse().ok()?) };
        let sftp = SCHEMES[self.scheme] == "sftp";
        (self.url.trim().is_empty() && !host.is_empty()).then(|| Saved {
            name: if self.name.trim().is_empty() { host.to_string() } else { self.name.trim().to_string() },
            scheme: SCHEMES[self.scheme].to_string(),
            host: host.to_string(),
            port,
            user: self.user.trim().to_string(),
            password: self.password.clone(),
            folder: self.folder.trim().to_string(),
            key_file: if sftp { self.key_file.trim().to_string() } else { String::new() },
            key_passphrase: if sftp { self.key_passphrase.clone() } else { String::new() },
        })
    }

    /// What "Save and open" writes: the fields, or the whole address typed when it is a server's
    /// (read as `address` does, its password as typed). `None` for a local folder or another kind
    /// of address.
    pub(crate) fn to_keep(&self) -> Option<Saved> {
        if self.url.trim().is_empty() {
            return self.saved();
        }
        let url = crate::navigation::typed_address(&self.url);
        let password = url::Url::parse(&url).ok()?.password().map(|p| percent_decode_str(p).decode_utf8_lossy().into_owned()).unwrap_or_default();
        Self { password, ..Self::for_password(&url)? }.saved()
    }

    /// Save: the chosen server changed, or a new one added; then the file written and the fields
    /// shown as saved (trimmed). Not saved: the fields stay as typed, with the reason (audit 8/12
    /// T8.1: they went empty, or back to the old values).
    pub(crate) fn store(&mut self) {
        let Some(s) = self.saved() else { return };
        let error = self.change(Some(s)).err().map(|e| e.to_string());
        if error.is_none() {
            self.choose(self.chosen);
        }
        (self.error, self.key_problem) = (error, None);
    }

    /// The chosen server deleted, the fields emptied for a new one.
    pub(crate) fn remove(&mut self) {
        if self.chosen.is_some_and(|i| i < self.servers.len()) {
            let error = self.change(None).err().map(|e| e.to_string());
            self.choose(None);
            self.error = error;
        }
    }

    /// The chosen server changed to `now` (`None`: removed; no server chosen: `now` added), on the
    /// servers as the file has them now: another window may have saved some since this one read
    /// them (#130); then written. Not readable (locked, or the master password changed in another
    /// window): nothing changed, the error said.
    fn change(&mut self, now: Option<Saved>) -> std::io::Result<()> {
        let _lock = servers::hold();
        let was = self.chosen.and_then(|i| self.servers.get(i)).cloned();
        let (list, chosen) = servers::changed(servers::load_now()?, &self.servers, was.as_ref(), now);
        servers::save(&list)?;
        self.changed |= list != self.servers;
        (self.servers, self.chosen, self.unreadable) = (list, chosen, false);
        Ok(())
    }
}

/// A row of the grid: label and one-line field.
fn field(ui: &mut egui::Ui, label: String, text: &mut String, hint: String, password: bool) -> egui::Response {
    let label = ui.label(label);
    let edit = egui::TextEdit::singleline(text).hint_text(hint).password(password).desired_width(300.0);
    let response = if password { crate::password_form::secret_field(ui, true, edit) } else { ui.add(edit) };
    ui.end_row();
    response.labelled_by(label.id)
}

impl App {
    /// File > Open location: an address typed whole, or protocol, server, port, user, password
    /// and folder in their own fields.
    pub(crate) fn address_window(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.open_address.clone() else { return };
        let t = |id| self.i18n.t(id);
        let address = f.address();
        let bad_port = f.url.trim().is_empty() && !f.port.trim().is_empty() && f.port.trim().parse::<u16>().is_err();
        // In a field Enter and Esc reach the window; elsewhere they arrive as `answer`.
        let id = "open-address";
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, id);
        let mut answer = ctx.input(|i| if i.key_pressed(Key::Escape) || keys == Some(false) { Some(false) } else { None });
        let mut save = None;
        egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
            ui.set_width(460.0);
            crate::theme::title(ui, t("addr-title"));
            ui.add_space(4.0);
            if let Some(why) = &f.refused {
                crate::error_bar::inline(ui, why);
                ui.add_space(6.0);
            }
            let url = ui.add(egui::TextEdit::singleline(&mut f.url).hint_text(t("tb-address-hint")).desired_width(f32::INFINITY)).accessible_name(t("bm-address"));
            if f.first {
                url.request_focus();
                f.first = false;
            }
            ui.add_space(8.0);
            ui.label(t("addr-or"));
            ui.add_space(4.0);
            ui.add_enabled_ui(f.url.trim().is_empty(), |ui| {
                egui::Grid::new("addr-parts").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| self.address_grid(ui, &mut f, false));
            });
            if bad_port {
                crate::error_bar::hint(ui, &t("addr-bad-port"));
            }
            ui.add_space(8.0);
            if let Some(e) = &f.error {
                crate::error_bar::inline(ui, &self.i18n.told_under("srv-save-failed", e));
            }
            // Enter: Open, without saving.
            let enter = keys == Some(true) || ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                let keep = address.as_ref().and(f.to_keep());
                let enter_saves = enter && f.enter_saves && keep.is_some();
                if ui.add_enabled(keep.is_some(), egui::Button::new(t("addr-save-open"))).on_hover_text(t("addr-save-open-hint")).on_disabled_hover_text(t("addr-save-open-local")).clicked() || enter_saves {
                    log!("open location: save and open");
                    save = keep;
                    answer = Some(true);
                }
                if ui.add_enabled(address.is_some(), egui::Button::new(t("addr-open"))).clicked() || (enter && !enter_saves && address.is_some()) {
                    answer = Some(true);
                }
                if ui.button(t("delete-no")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match (answer, address) {
            (Some(true), Some(a)) => self.address_answered(ctx, f, save, a),
            (Some(_), _) => self.open_address = None,
            (None, _) => self.open_address = Some(f),
        }
    }

    /// Open location answered: the server saved first ("Save and open", after the master
    /// password when the saved servers are locked), then the address opened. Not saved: the
    /// window stays, with the reason.
    pub(crate) fn address_answered(&mut self, ctx: &egui::Context, mut f: AddressForm, save: Option<Saved>, address: String) {
        self.open_address = None;
        match save {
            Some(s) if servers::needs_master() => self.ask_master(crate::vault_page::Then::SaveOpen(s, address)),
            Some(s) => match self.keep_server(s) {
                Ok(()) => self.open_source(ctx, &address),
                Err(e) => {
                    f.error = Some(e);
                    self.open_address = Some(f);
                }
            },
            None => {
                self.choose_share(&address);
                self.open_source(ctx, &address);
            }
        }
    }

    /// "Save and open": the saved server with this login gets the password, or a new one is
    /// added; the file written (encrypted when there is a master password: never in plain text
    /// then, `servers::save` refuses while locked), the panel updated.
    pub(crate) fn keep_server(&mut self, s: Saved) -> Result<(), String> {
        // From the reading to the writing, no other window changes them (audit 8/12 T8.3); as the
        // file has it now, or nothing written (audit 8/12 T8.4).
        let _lock = servers::hold();
        let mut list = servers::load_now().map_err(|e| e.to_string())?;
        let kept = servers::keep(&mut list, s);
        log!("open location: saved server {kept:?}");
        if kept == servers::Kept::Same {
            return Ok(());
        }
        servers::save(&list).map_err(|e| e.to_string())?;
        (self.saved_servers, self.servers_unreadable) = (list, false);
        self.plain_servers_notice();
        Ok(())
    }

    /// The fields of an address; for the server manager (`saved`) also name, key file and passphrase.
    pub(crate) fn address_grid(&self, ui: &mut egui::Ui, f: &mut AddressForm, saved: bool) {
        let t = |id| self.i18n.t(id);
        if saved {
            let host_hint = f.host.clone();
            field(ui, t("addr-name"), &mut f.name, host_hint, false);
        }
        let label = ui.label(t("addr-protocol"));
        egui::ComboBox::from_id_salt("addr-scheme").selected_text(SCHEMES[f.scheme].to_uppercase()).show_list(ui, |ui| {
            for (i, s) in SCHEMES.iter().enumerate() {
                crate::confirm::choice(ui, &mut f.scheme, i, s.to_uppercase());
            }
        })
        .response
        .labelled_by(label.id);
        ui.end_row();
        field(ui, t("addr-host"), &mut f.host, String::new(), false);
        let sftp = SCHEMES[f.scheme] == "sftp";
        field(ui, t("addr-port"), &mut f.port, if sftp { "22" } else { "21" }.to_string(), false);
        field(ui, t("addr-user"), &mut f.user, t("addr-user-hint"), false);
        let password = field(ui, t("addr-password"), &mut f.password, String::new(), true);
        if f.password_focus {
            password.request_focus();
            f.password_focus = false;
        }
        field(ui, t("addr-folder"), &mut f.folder, "/".to_string(), false);
        if saved && sftp {
            let label = ui.label(t("addr-key"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut f.key_file).hint_text(t("addr-key-hint")).desired_width(210.0)).labelled_by(label.id);
                if ui.button(t("batch-browse")).clicked() {
                    self.pick_key(ui.ctx(), f.key_pick.clone());
                }
                if let Some(p) = f.key_pick.lock().unwrap().take() {
                    f.key_file = p.to_string_lossy().into_owned();
                }
            });
            ui.end_row();
            field(ui, t("addr-passphrase"), &mut f.key_passphrase, String::new(), true);
        }
    }

    /// The system window for the key file, opening in ~/.ssh, or in the home folder without it.
    fn pick_key(&self, ctx: &egui::Context, slot: Arc<Mutex<Option<PathBuf>>>) {
        let ctx = ctx.clone();
        let mut dialog = crate::window_parent::file_dialog().set_title(self.i18n.t("addr-key"));
        if let Some(home) = std::env::home_dir() {
            let ssh = home.join(".ssh");
            dialog = dialog.set_directory(if ssh.is_dir() { ssh } else { home });
        }
        self.rt.spawn(async move {
            if let Some(file) = dialog.pick_file().await {
                *slot.lock().unwrap() = Some(file.path().to_path_buf());
                ctx.request_repaint();
            }
        });
    }
}

/// What may be a password in something typed as an address (`password_in`).
struct MayBe {
    /// From after its ":" to the "@" of the server, or to the end.
    at: std::ops::Range<usize>,
    /// It may be a port instead, followed by a folder with an "@" in its name.
    port: bool,
    /// Not in a folder, nor in the name of a file.
    server: bool,
}

/// What may be a password in `typed`, after the user's ":". Not in a path of this computer, nor of one on
/// the network, but for "//user:password@server"; a port alone, or a ":" in a folder, is not one.
fn password_in(typed: &str) -> Option<MayBe> {
    let slash = ['/', '\\'];
    let drive = matches!(typed.as_bytes(), [d, b':', rest @ ..] if d.is_ascii_alphabetic() && (matches!(rest, [] | [b'/' | b'\\', ..]) || !typed.contains('@')));
    let share = ["//", r"\\"].iter().find_map(|s| typed.strip_prefix(s)).is_some_and(|t| t.split(slash).next().is_some_and(|host| host.contains(':')));
    if drive || typed.starts_with("file:") || (typed.starts_with(slash) && !share) {
        return None;
    }
    // "://" inside the password is not the scheme's.
    let whole = typed.find("://").filter(|at| !typed[..*at].contains([':', '/', '@'])).map(|at| at + 1);
    let known = || typed.split_once(':').filter(|(t, _)| SCHEMES.iter().any(|s| s.eq_ignore_ascii_case(t))).map(|(t, _)| t.len() + 1);
    let scheme = whole.or_else(known);
    let from = scheme.unwrap_or(0);
    let from = from + typed[from..].len() - typed[from..].trim_start_matches(slash).len();
    let start = from + user_colon(&typed[from..])? + 1;
    let rest = &typed[start..];
    let end = rest.rfind('@');
    let server = !typed[from..start].contains(slash);
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = &rest[..rest.len() - after.len()];
    let port = (scheme.is_some() || share) && server && (after.is_empty() || after.starts_with('/')) && (digits.is_empty() || digits.parse::<u16>().is_ok());
    if end.is_none() && (port || !server) {
        return None;
    }
    // Without a scheme nor a server after it, it may be the name of a file.
    let server = server && (scheme.is_some() || share || end.is_some());
    Some(MayBe { at: start..end.map_or(typed.len(), |at| start + at), port, server })
}

/// The first ":" of `server`, but those of an IPv6 address in its brackets.
fn user_colon(server: &str) -> Option<usize> {
    let mut at = 0;
    while let Some(next) = server[at..].find([':', '[']).map(|n| at + n) {
        let ipv6 = server[next..].starts_with('[') && (next == 0 || server[..next].ends_with('@'));
        at = match server[next..].find(']') {
            Some(end) if ipv6 => next + end,
            _ if server[next..].starts_with(':') => return Some(next),
            _ => next + 1,
        };
    }
    None
}

/// What was typed as an address and is none, for the screen and the log: what may be a password, after
/// the user's ":", becomes "***" (audit 30/12 A30b.1). Not a path of this computer, nor one on the network.
pub(crate) fn typed_covered(typed: &str) -> String {
    password_in(typed).map_or_else(|| typed.to_string(), |p| format!("{}***{}", &typed[..p.at.start], &typed[p.at.end..]))
}

/// The address to keep: without its password, also in a form that is not read as an address.
pub(crate) fn to_keep(address: &str) -> String {
    match url::Url::parse(address.trim()) {
        Ok(mut u) if u.password().is_some() => {
            let _ = u.set_password(None);
            u.to_string()
        }
        Ok(u) if u.scheme() == "mtp" => address.to_string(),
        _ => match password_in(address) {
            Some(p) if p.server && (!p.port || no_port(address, &p)) => without(address, &p),
            _ => address.to_string(),
        },
    }
}

/// `p`, read as a port and a folder in the address `address`, saved by itself, is a password all the same
/// (PWDRAR, "ftp://user:12/word@server/"): a number no server listens on, after a word that is no server
/// with a domain, and an "@" inside the name of a folder.
fn no_port(address: &str, p: &MayBe) -> bool {
    let port = address[p.at.clone()].split('/').next().unwrap_or_default();
    // Under 1024 those of the servers opened here, and of their like.
    let used = !port.starts_with('0') && port.parse::<u16>().is_ok_and(|n| n >= 1024 || [20, 21, 22, 80, 115, 139, 443, 445, 989, 990].contains(&n));
    !used && lone_word(server_before(address, p.at.start - 1)) && inside_a_name(address, p.at.end)
}

/// What is between the "//" of the scheme, or the "@" of a user, and `end`.
fn server_before(address: &str, end: usize) -> &str {
    let from = address.find("://").map_or(0, |at| at + 3).min(end);
    &address[from..end]
}

/// Neither a server with a domain, an address in numbers, nor this computer: as likely a user, or a piece of
/// a password, as the name of a server of the home network.
fn lone_word(server: &str) -> bool {
    !server.contains(['.', ':', '[', '@']) && !server.eq_ignore_ascii_case("localhost")
}

/// The "@" at `at` has something before and after it, in the same name: not "/@made-up/", nor "/made@/".
fn inside_a_name(address: &str, at: usize) -> bool {
    let end = |c: char| matches!(c, '/' | '\\');
    !address[..at].ends_with(end) && address[at..].strip_prefix('@').is_some_and(|name| !name.is_empty() && !name.starts_with(end))
}

/// Where a password typed with an "@" and a "/" in it ends (PWDRAR, "ftp://user:pa@ro/la@server/"): read up
/// to its first "@", its other pieces were kept as a server and a folder. Not where what is after that "@" is
/// a server for sure: with a domain or a port, in numbers, or the one of `before`.
fn password_beyond(typed: &str, before: &str) -> Option<MayBe> {
    let (u, p) = (url::Url::parse(typed.trim()).ok().filter(|u| u.password().is_some())?, password_in(typed)?);
    let server = typed[typed.find("://")? + 3..].split(['/', '\\', '?', '#']).next()?;
    let beyond = p.at.end >= typed.find("://")? + 3 + server.len();
    let known = url::Url::parse(before).is_ok_and(|b| b.host_str() == u.host_str());
    (p.server && beyond && !known && lone_word(server.rsplit('@').next()?) && inside_a_name(typed, p.at.end)).then_some(p)
}

/// `to_keep` of an address just typed in place of `before`: "ftp://user:12/word@server/" is read as a
/// port and a folder, and may hold a password. The port of `before`, or one after "user@server", is one.
pub(crate) fn typed_to_keep(typed: &str, before: &str) -> String {
    if let Some(p) = password_beyond(typed, before) {
        return to_keep(&without(typed, &p));
    }
    let kept = to_keep(typed);
    match password_in(&kept) {
        Some(p) if p.server && p.port && !kept[..p.at.start].contains('@') => {
            let port = kept[p.at.clone()].find('/').map_or(p.at.end, |at| p.at.start + at + 1);
            if before.starts_with(&kept[..port]) { kept } else { without(&kept, &p) }
        }
        _ => kept,
    }
}

/// `address` without what may be a password in it, nor its ":".
fn without(address: &str, p: &MayBe) -> String {
    format!("{}{}", &address[..p.at.start - 1], &address[p.at.end..])
}

/// The address for the log: a password becomes "***".
pub(crate) fn without_password(address: &str) -> String {
    match url::Url::parse(address.trim()) {
        Ok(mut u) if u.password().is_some() => {
            let _ = u.set_password(Some("***"));
            u.to_string()
        }
        _ => address.to_string(),
    }
}

#[cfg(test)]
mod tests {
    /// The window has the name of the menu item that opens it, without the "…", in every
    /// language, and so have the guide's page and its section (audit 8/12 G8.2).
    #[test]
    fn titled_as_the_menu_item() {
        for (code, _) in crate::i18n::languages() {
            let i18n = crate::i18n::I18n::new(code);
            let title = i18n.t("addr-title");
            assert_eq!(title, i18n.t("menu-open-location").trim_end_matches('…'), "{code}");
            let page = crate::help::PAGES.iter().find(|p| p.0 == code && p.1 == "address").map(|p| p.2).unwrap_or_default();
            let first = page.lines().next().unwrap_or_default();
            assert!(first.ends_with(&format!(" {title}")), "{code}: the guide's page is titled {first:?}");
            assert!(page.lines().any(|l| l == format!("## {title}")), "{code}: no section \"## {title}\" in the guide");
        }
    }

    /// The password typed in Open location and in Server manager does not come back with Ctrl+Z in the
    /// same window opened later, nor under another server.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_z_does_not_give_the_password_back() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Event, Key, Modifiers};
        if own_folder("address::tests::ctrl_z_does_not_give_the_password_back") {
            return;
        }
        const TYPED: &str = "made-up test password";
        let mut h = Harness::new(&folder("address-undo", &["a.png"]));
        let mut clock = 1000.0;
        // egui keeps a step to go back to once the text has been still for a second.
        let mut still = |h: &mut Harness| {
            for _ in 0..4 {
                clock += 1.0;
                h.clock = Some(clock);
                h.frame(Vec::new());
            }
        };
        fn form(h: &mut Harness, manager: bool) -> &mut Option<super::AddressForm> {
            if manager { &mut h.app.server_manager } else { &mut h.app.open_address }
        }
        for manager in [false, true] {
            for typed in [true, false] {
                *form(&mut h, manager) = Some(super::AddressForm { host: "made.up.invalid".into(), password_focus: true, ..Default::default() });
                still(&mut h);
                assert!(h.ctx.text_edit_focused(), "manager {manager}: no keyboard");
                if typed {
                    h.frame(vec![Event::Text(TYPED.into())]);
                    still(&mut h);
                    assert_eq!(form(&mut h, manager).as_ref().unwrap().password, TYPED, "manager {manager}");
                } else {
                    h.key_with(Key::Z, Modifiers::COMMAND);
                    still(&mut h);
                    assert_eq!(form(&mut h, manager).as_ref().unwrap().password, "", "manager {manager}: the password is back");
                }
                *form(&mut h, manager) = None;
                still(&mut h);
            }
        }
    }

    #[test]
    fn open_location_address() {
        let f = |host: &str, port: &str, user: &str, password: &str, folder: &str| {
            super::AddressForm { host: host.into(), port: port.into(), user: user.into(), password: password.into(), folder: folder.into(), ..Default::default() }.address()
        };
        assert_eq!(f("", "", "", "", ""), None);
        assert_eq!(f("nas.example", "", "", "", ""), Some("ftp://nas.example/".into()));
        assert_eq!(f("127.0.0.1", "2121", "", "", "/Foto/2026/"), Some("ftp://127.0.0.1:2121/Foto/2026/".into()));
        assert_eq!(f("nas.example", "", "me@home", "p:w/d", "Foto"), Some("ftp://me%40home:p%3Aw%2Fd@nas.example/Foto/".into()));
        assert_eq!(f("nas.example", "porta", "", "", ""), None);
        // Every character of a password comes back as it was typed, "%" too.
        for c in "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ €àèé§°£".chars() {
            let typed = format!("ab{c}cd{c}");
            let u = url::Url::parse(&f("nas.example", "", &typed, &typed, "").unwrap()).unwrap();
            let back = |s: &str| super::percent_decode_str(s).decode_utf8_lossy().into_owned();
            // The user without the spaces around it (`fields_trimmed`).
            assert_eq!((back(u.username()), u.password().map(back)), (typed.trim().to_string(), Some(typed)), "{c:?}");
        }
        let whole = super::AddressForm { url: " C:\\Foto ".into(), host: "ignored".into(), ..Default::default() };
        assert_eq!(whole.address(), Some("C:\\Foto".into()));
    }

    /// The address typed whole is read as in the address bar: `~`, quotes around it, a drive alone.
    #[test]
    fn whole_address_as_in_the_bar() {
        let form = |url: &str| super::AddressForm { url: url.into(), host: "ignored.invalid".into(), ..Default::default() };
        let home = std::env::home_dir().unwrap();
        let there = |sub: &str| Some(home.join(sub).to_string_lossy().into_owned());
        assert_eq!(form(" ~/Pictures/a.jpg ").address(), there("Pictures/a.jpg"));
        assert_eq!(form("~").address(), there(""));
        assert_eq!(form(r#""~/a b""#).address(), there("a b"));
        assert_eq!(form(r#" "C:\Photos\" "#).address(), Some(r"C:\Photos\".into()));
        assert_eq!(form("d:").address(), Some(if cfg!(windows) { r"d:\" } else { "d:" }.into()));
        // Folders of this computer: nothing for "Save and open".
        for a in ["~", "~/Pictures", r#""~/a b""#, "d:", r#""C:\Photos\""#] {
            assert_eq!(form(a).to_keep(), None, "{a}");
        }
        // A server and its password as typed, `~` and quotes in them too.
        for a in ["sftp://me:~p%22w@nas.invalid/~/a/", "ftp://nas.invalid/~", "~other/a"] {
            assert_eq!(form(a).address().as_deref(), Some(a));
        }
        // Quotes with nothing in them: nothing to open, nor the server of the fields greyed out.
        assert_eq!(form(r#""""#).address(), None);
    }

    /// The window itself: `~/…` typed, Enter opens that folder of the home folder.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_of_the_home_folder_opens() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        let home = std::env::temp_dir().join(format!("ecs-address-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Made up")).unwrap();
        if own_folder_with("address::tests::a_folder_of_the_home_folder_opens", &[("HOME", home.as_os_str())]) {
            let _ = std::fs::remove_dir_all(&home);
            return;
        }
        let a = folder("address-home", &["a.png"]);
        std::fs::copy(a.join("a.png"), std::env::home_dir().unwrap().join("Made up/h.png")).unwrap();
        let mut h = Harness::new(&a);
        h.app.open_address = Some(super::AddressForm { url: "~/Made up".into(), ..super::AddressForm::new() });
        h.frame(Vec::new());
        h.key(eframe::egui::Key::Enter);
        h.until(|app| app.error.is_some() || app.files().first().is_some_and(|f| f.path.ends_with("h.png")), "the folder opens");
        assert_eq!(h.app.error, None);
        assert!(h.app.open_address.is_none() && !crate::settings::config_path("servers.json").unwrap().exists());
    }

    #[test]
    fn password_asked_at_start() {
        let f = super::AddressForm::asking_password("ftp://me%40home@nas.example:2121/Sea%20photos/").unwrap();
        assert_eq!((f.scheme, f.host.as_str(), f.port.as_str(), f.user.as_str()), (0, "nas.example", "2121", "me@home"));
        assert_eq!((f.folder.as_str(), f.password.as_str(), f.password_focus), ("/Sea photos/", "", true));
        let typed = super::AddressForm { password: "p:w".into(), ..f };
        assert_eq!(typed.address(), Some("ftp://me%40home:p%3Aw@nas.example:2121/Sea%20photos/".into()));
        assert_eq!(super::AddressForm::asking_password("ftps://me@nas.example/").map(|f| f.scheme), Some(1));
        // Anonymous FTP, a password already there, SFTP (keys), local folders: nothing to ask.
        for a in ["ftp://nas.example/Foto/", "ftp://me:secret@nas.example/", "sftp://me@nas.example/", "/home/me/Foto/", "mtp://X/"] {
            assert!(super::AddressForm::asking_password(a).is_none(), "{a}");
        }
    }

    /// R08.1, R10.3: in the fields, a folder whose name holds a "%" or a "\" is the one opened, as for a
    /// saved server: "%41" was read as "A", and "\" as "/". So is the one of an address whose password
    /// is asked for. Made-up names.
    #[test]
    fn a_folder_with_a_percent_or_a_backslash() {
        let opened = |address: &str| crate::source::open(address).map(|o| o.dir).ok();
        for scheme in 0..super::SCHEMES.len() {
            for folder in ["100%41 made up", "Trip/50%25 off", r"a\b", "100%", "a#b?c"] {
                let f = super::AddressForm { scheme, host: "nas.invalid".into(), user: "made-up".into(), password: "pw".into(), folder: folder.into(), ..Default::default() };
                let address = f.address().unwrap();
                assert_eq!(opened(&address), Some(format!("{folder}/")), "{address}");
                let asked = super::AddressForm::for_password(&address).unwrap();
                assert_eq!(opened(&asked.address().unwrap()), Some(format!("{folder}/")), "{address}, asked for");
            }
        }
    }

    #[test]
    fn saved_server_fields() {
        let nas = crate::servers::Saved { name: "NAS".into(), scheme: "sftp".into(), host: "nas.example".into(), port: Some(2222), user: "me".into(), password: "pw".into(), key_file: "~/.ssh/id".into(), ..Default::default() };
        let mut f = super::AddressForm { servers: vec![nas.clone()], url: "typed".into(), ..Default::default() };
        f.choose(Some(0));
        assert_eq!((f.scheme, f.port.as_str(), f.url.as_str(), f.chosen), (2, "2222", "", Some(0)));
        assert_eq!(f.saved(), Some(nas));
        assert_eq!(f.address(), Some("sftp://me:pw@nas.example:2222/".into()));
        // No name: the server's; FTP keeps no key; a bad port or a whole address saves nothing.
        f.name.clear();
        f.scheme = 0;
        assert_eq!(f.saved().map(|s| (s.name, s.key_file)), Some(("nas.example".into(), String::new())));
        let bad = super::AddressForm { port: "x".into(), ..f.clone() };
        assert_eq!(bad.saved(), None);
        let whole = super::AddressForm { url: "ftp://other/".into(), ..f.clone() };
        assert_eq!(whole.saved(), None);
        f.choose(None);
        assert_eq!((f.host.as_str(), f.password.as_str(), f.chosen, f.servers.len()), ("", "", None, 1));
    }

    #[test]
    fn fields_trimmed() {
        // Pasted with spaces around: saved and opened without them; passwords and passphrases as typed.
        let f = super::AddressForm {
            scheme: 2,
            name: " NAS ".into(),
            host: " nas.example ".into(),
            port: " 2222 ".into(),
            user: " me ".into(),
            password: " pw ".into(),
            folder: " /Foto/ ".into(),
            key_file: " ~/.ssh/id ".into(),
            key_passphrase: " phrase ".into(),
            ..Default::default()
        };
        let s = f.saved().unwrap();
        assert_eq!((s.name.as_str(), s.host.as_str(), s.port, s.user.as_str(), s.folder.as_str()), ("NAS", "nas.example", Some(2222), "me", "/Foto/"));
        assert_eq!((s.key_file.as_str(), s.password.as_str(), s.key_passphrase.as_str()), ("~/.ssh/id", " pw ", " phrase "));
        assert_eq!(s.address(), Some("sftp://me@nas.example:2222/Foto/".into()));
        assert_eq!(f.address(), Some("sftp://me:%20pw%20@nas.example:2222/Foto/".into()));
    }

    #[test]
    fn save_and_open_server() {
        // Asked after a refused login: the fields, named after the server, the password as typed.
        let asked = super::AddressForm::for_password("sftp://me@nas.example:2222/srv/photos/").unwrap();
        let s = super::AddressForm { password: " p w ".into(), ..asked }.to_keep().unwrap();
        assert_eq!((s.name.as_str(), s.scheme.as_str(), s.host.as_str(), s.port, s.user.as_str()), ("nas.example", "sftp", "nas.example", Some(2222), "me"));
        assert_eq!((s.password.as_str(), s.folder.as_str(), s.key_file.as_str()), (" p w ", "/srv/photos/", ""));
        // A whole server address: its parts, the password decoded.
        let whole = |url: &str| super::AddressForm { url: url.into(), host: "ignored".into(), ..Default::default() }.to_keep();
        let s = whole(" ftp://me%40home:p%3Aw@nas.example/Foto/ ").unwrap();
        assert_eq!((s.scheme.as_str(), s.host.as_str(), s.port, s.user.as_str(), s.password.as_str(), s.folder.as_str()), ("ftp", "nas.example", None, "me@home", "p:w", "/Foto/"));
        // In quotes, as `address` opens it: the same server; quotes in its password stay.
        assert_eq!(whole(r#" "ftp://me%40home:p%3Aw@nas.example/Foto/" "#), Some(s));
        assert_eq!(whole(r#""ftp://me:%22pw%22@nas.example/""#).map(|s| s.password), Some(r#""pw""#.into()));
        assert_eq!(whole(r#""""#), None);
        // A local folder, a phone, a picture: nothing to save.
        for a in ["/home/me/Foto/", "C:\\Foto", "mtp://X/", "~/beach.jpg"] {
            assert_eq!(whole(a), None, "{a}");
        }
    }

    /// Audit 8/12 T8.3: a Save of the server manager waits while another window holds the lock of
    /// the servers (its change between reading and writing), then saves on what that one wrote.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_save_waits_for_another_window() {
        if crate::audit_family_1::own_folder("address::tests::a_save_waits_for_another_window") {
            return;
        }
        let other = crate::servers::Saved { name: "other".into(), scheme: "ftp".into(), host: "other.invalid".into(), ..Default::default() };
        crate::servers::save(&[]).unwrap();
        let held = crate::servers::hold().expect("the lock");
        let save = std::thread::spawn(|| {
            let mut f = super::AddressForm { host: "new.invalid".into(), ..Default::default() };
            f.store();
            f.error
        });
        let wait = crate::test_wait::Wait::new();
        wait.until("the save at the lock of the servers", || save.is_finished() || crate::proc_lock::waited_for("servers.lock".as_ref()));
        let early = save.is_finished();
        // What the other window writes before it lets go.
        crate::servers::save(std::slice::from_ref(&other)).unwrap();
        drop(held);
        let error = save.join().unwrap();
        let hosts: Vec<_> = crate::servers::load().into_iter().map(|s| s.host).collect();
        assert!(!early, "saved while another window held the lock");
        assert_eq!(error, None);
        assert_eq!(hosts, ["other.invalid", "new.invalid"], "a server lost");
    }

    /// Audit 8/12 T8.1: a Save that fails (here the master password changed in another window,
    /// #130) leaves the fields as typed, as in 0.78.0; they went empty, or back to the old values.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_failed_save_keeps_the_fields() {
        if crate::audit_family_1::own_folder("address::tests::a_failed_save_keeps_the_fields") {
            return;
        }
        let _h = crate::server_manager::changed_elsewhere("addr-failed-save");
        let mut f = super::AddressForm { host: "new.invalid".into(), user: "me".into(), password: "typed pw".into(), ..Default::default() };
        f.store();
        assert!(f.error.is_some(), "saved with the old key");
        assert_eq!((f.host.as_str(), f.user.as_str(), f.password.as_str()), ("new.invalid", "me", "typed pw"), "the fields typed are lost");
    }

    /// Audit 8/12 T8.4: the plain file of the servers there but unreadable (not UTF-8): Save in the
    /// server manager and "Save and open" say why and write nothing; they wrote a list of the one
    /// server over all the others.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_unreadable_servers_file_is_not_written_over() {
        if crate::audit_family_1::own_folder("address::tests::an_unreadable_servers_file_is_not_written_over") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("addr-unreadable", &["a.jpg"]));
        let file = crate::settings::config_path("servers.json").unwrap();
        let ansi = b"[{\"name\": \"Citt\xe0\", \"scheme\": \"ftp\", \"host\": \"nas.example\"}]".to_vec();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &ansi).unwrap();
        let mut f = super::AddressForm { host: "new.invalid".into(), ..Default::default() };
        f.store();
        assert_eq!(f.error.as_deref(), Some("srv-unreadable\u{1}"), "Save");
        let kept = h.app.keep_server(crate::servers::Saved { scheme: "ftp".into(), host: "other.invalid".into(), ..Default::default() });
        assert_eq!(kept, Err("srv-unreadable\u{1}".to_string()), "Save and open");
        assert_eq!(std::fs::read(&file).unwrap(), ansi, "the file was written over");
        h.frame(Vec::new());
    }

    /// R01.1, R08.2: what may be a password is covered on the screen, and out of what is kept; a port,
    /// a folder, a name and an IPv6 server are not one. Made-up users, passwords and servers.
    #[test]
    fn what_may_be_a_password() {
        for (typed, covered, kept) in [
            ("ftp://u5er:made/up@nas.invalid/a/", "ftp://u5er:***@nas.invalid/a/", "ftp://u5er@nas.invalid/a/"),
            ("ftp://u5er:q7x#zk9w@nas.invalid/", "ftp://u5er:***@nas.invalid/", "ftp://u5er@nas.invalid/"),
            ("ftp://u5er:12#zk9w@nas.invalid/", "ftp://u5er:***@nas.invalid/", "ftp://u5er@nas.invalid/"),
            ("sftp:/u5er:q7x/zk9w@nas.invalid/", "sftp:/u5er:***@nas.invalid/", "sftp:/u5er@nas.invalid/"),
            ("u5er:q7x@nas.invalid/a/", "u5er:***@nas.invalid/a/", "u5er@nas.invalid/a/"),
            ("ftp://u5er@nas.invalid:q7x", "ftp://u5er@nas.invalid:***", "ftp://u5er@nas.invalid"),
            ("sftp://u5er:q7x", "sftp://u5er:***", "sftp://u5er"),
            ("sftp://u5er@[fe80::1]:q7x", "sftp://u5er@[fe80::1]:***", "sftp://u5er@[fe80::1]"),
        ] {
            assert_eq!(super::typed_covered(typed), covered);
            assert_eq!(super::to_keep(typed), kept);
        }
        for whole in ["ftp://nas.invalid:2121/Foto/", "ftp://nas.invalid:2121", "ftp://nas.invalid/Foto 12:30/", "sftp://me@[fe80::1]/a/", "ftp://[::1]:2121/a/", "Foto/12:30.jpg", r"C:\a:b@c", "C:/a", "C:", "/a:b@c/", r"\\?\C:\a@b", "file:///a:b@c/", "mtp://MADEUP/a/"] {
            assert_eq!(super::typed_covered(whole), whole);
            assert_eq!(super::to_keep(whole), whole);
        }
        // Read as they are: folders with an "@" in their name.
        for whole in ["ftp://nas.invalid:2121/photo/@made-up/", "ftp://nas.invalid/12:30 a@b/", "mtp://MADEUP/a:b@c/"] {
            assert_eq!(super::to_keep(whole), whole);
        }
    }

    /// PWDRAR: a bookmark saved before with a password read as a port and a folder, when it can be no
    /// port; a server with a folder that has an "@" in its name stays whole. All made up.
    #[test]
    fn a_password_saved_as_a_port() {
        for (saved, kept) in [
            ("ftp://u5er:12/w0rd@nas.invalid/", "ftp://u5er@nas.invalid/"),
            ("sftp://u5er:007/w0rd@nas/a/", "sftp://u5er@nas/a/"),
            ("ftp://u5er:/w0rd@nas.invalid/", "ftp://u5er@nas.invalid/"),
        ] {
            assert_eq!(super::to_keep(saved), kept, "{saved}");
        }
        for whole in [
            "ftp://nas:2121/made@up/",
            "ftp://nas:21/made@up/",
            "sftp://nas:22/made@up/",
            "ftp://nas.invalid:12/made@up/",
            "ftp://127.0.0.1:12/made@up/",
            "ftp://localhost:12/made@up/",
            "ftp://[::1]:12/made@up/",
            "ftp://u5er@nas:12/made@up/",
            "ftp://nas:12/a/@made-up/",
            "ftp://nas:12/made@/",
            "ftp://nas:12/Foto/",
        ] {
            assert_eq!(super::to_keep(whole), whole);
        }
    }

    /// PWDRAR: a password with both an "@" and a "/" in it, typed in an address: no piece of it is kept. A
    /// folder with an "@" in its name stays, where what is before it is a server; always so without a
    /// password typed. All made up.
    #[test]
    fn a_password_with_an_at_and_a_slash() {
        let keep = |typed: &str| super::typed_to_keep(typed, "/a/");
        for (typed, kept) in [
            ("ftp://u5er:q7x@zk9w/w0rd@nas.invalid/", "ftp://u5er@nas.invalid/"),
            ("sftp://u5er:q7x@zk9w/a/w0rd@nas/Foto/", "sftp://u5er@nas/Foto/"),
            ("ftp://u5er:q7x@zk9w#w0rd@nas.invalid/", "ftp://u5er@nas.invalid/"),
        ] {
            assert_eq!(keep(typed), kept, "{typed}");
        }
        for (typed, kept) in [
            ("ftp://u5er:q7x@nas.invalid/made@up/", "ftp://u5er@nas.invalid/made@up/"),
            ("ftp://u5er:q7x@nas:2121/made@up/", "ftp://u5er@nas:2121/made@up/"),
            ("ftp://u5er:q7x@127.0.0.1/made@up/", "ftp://u5er@127.0.0.1/made@up/"),
            ("ftp://u5er:q7x@localhost/made@up/", "ftp://u5er@localhost/made@up/"),
            ("ftp://u5er:q7x@[::1]/made@up/", "ftp://u5er@[::1]/made@up/"),
            ("ftp://u5er:q7x@nas/a/@made-up/", "ftp://u5er@nas/a/@made-up/"),
            ("ftp://u5er:q7x@nas/Foto/", "ftp://u5er@nas/Foto/"),
            ("ftp://u5er:q7x@zk9w@nas/Foto/", "ftp://u5er@nas/Foto/"),
            ("ftp://u5er@nas/made@up/", "ftp://u5er@nas/made@up/"),
        ] {
            assert_eq!(keep(typed), kept, "{typed}");
        }
        // The server of the address there before.
        assert_eq!(super::typed_to_keep("ftp://u5er:q7x@nas/made@up/", "ftp://u5er@nas/b/"), "ftp://u5er@nas/made@up/");
    }

    #[test]
    fn password_out_of_log() {
        assert_eq!(super::without_password("ftp://me:secret@nas.example/Foto/"), "ftp://me:***@nas.example/Foto/");
        assert_eq!(super::without_password("ftp://nas.example/"), "ftp://nas.example/");
        assert_eq!(super::without_password("C:\\Foto"), "C:\\Foto");
    }
}
