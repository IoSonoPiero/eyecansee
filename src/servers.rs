//! Saved servers (File > Open location): address, user, password, folder and, for SFTP, a key
//! file with its passphrase, so a server opens without typing them again.
//! Linux: `$XDG_CONFIG_HOME/eyecansee/servers.json` (only the user can read it), Windows:
//! `%APPDATA%\eyecansee\servers.json`. Kept apart from `settings.json`, which is not secret.
//! With a master password the file is `servers.vault`, encrypted (`vault.rs`), and the plain one
//! is removed.

use std::path::PathBuf;
use std::sync::Mutex;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

pub(crate) mod vault;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Saved {
    pub(crate) name: String,
    /// "ftp", "ftps" or "sftp".
    pub(crate) scheme: String,
    pub(crate) host: String,
    pub(crate) port: Option<u16>,
    pub(crate) user: String,
    pub(crate) password: String,
    pub(crate) folder: String,
    /// SFTP: a private key file (as typed: "~/" is the home folder) and its passphrase ("" = none).
    pub(crate) key_file: String,
    pub(crate) key_passphrase: String,
}

/// Without its password and the passphrase of its key, which a line of the log could show (audit 30/12 S30.d1).
impl std::fmt::Debug for Saved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Saved").field("name", &self.name).field("scheme", &self.scheme).field("host", &self.host).field("port", &self.port).field("user", &self.user).field("password", &"***").field("folder", &self.folder).field("key_file", &self.key_file).field("key_passphrase", &"***").finish()
    }
}

impl Saved {
    /// The key file, typed as in the address bar (`typed_address`: "~/", quotes around it); `None`
    /// when there is none.
    pub(crate) fn key(&self) -> Option<(PathBuf, String)> {
        let file = crate::navigation::typed_address(&self.key_file);
        (!file.is_empty()).then(|| (file.into(), self.key_passphrase.clone()))
    }
}

impl Saved {
    /// Its address without the password (found again by `find` when opened): what the left
    /// panel opens. `None` for a server name that is not valid in an address.
    pub(crate) fn address(&self) -> Option<String> {
        let mut u = url::Url::parse(&format!("{}://{}/", self.scheme, self.host.trim())).ok()?;
        u.set_port(self.port).ok()?;
        if !self.user.trim().is_empty() {
            u.set_username(self.user.trim()).ok()?;
        }
        u.set_path(&folder_path(&self.folder));
        Some(u.to_string())
    }
}

/// The path of an address for the `folder` typed in a field, for `Url::set_path`: as typed, since that
/// leaves a "%" as it is and takes a "\" for a "/" (audit 30/12 E.14, R08.1). With "/" at the end, or
/// its last part would be taken for a file.
pub(crate) fn folder_path(folder: &str) -> String {
    let folder = folder.trim().trim_matches('/').replace('%', "%25").replace('\\', "%5C");
    if folder.is_empty() { "/".to_string() } else { format!("/{folder}/") }
}

/// Where the saved servers are, as shown in the server manager.
pub(crate) fn file() -> String {
    let file = if encrypted_drawn() { vault_path() } else { path() };
    file.map(crate::win_root::said).unwrap_or_default()
}

fn path() -> Option<PathBuf> {
    crate::settings::config_path("servers.json")
}

/// The encrypted file, in place of `servers.json` once there is a master password.
fn vault_path() -> Option<PathBuf> {
    crate::settings::config_path("servers.vault")
}

/// The key of the master password, once given (until the program closes, or another window
/// changes the master password), with the servers last read or written with it: the only copy
/// left when `servers.vault` disappears while this window has the key (audit 8/12 SVR).
/// `rewritten`: the file written again from them, not said yet.
#[derive(Clone)]
struct Unlocked {
    key: vault::Key,
    servers: Vec<Saved>,
    rewritten: bool,
}

static KEY: Mutex<Option<Unlocked>> = Mutex::new(None);

/// The saved servers' two files and the key of the master password: those of the configuration
/// (`Files::config`), or a test's own.
struct Files<'a> {
    plain: Option<PathBuf>,
    vault: Option<PathBuf>,
    key: &'a Mutex<Option<Unlocked>>,
}

impl Files<'static> {
    fn config() -> Self {
        Files { plain: path(), vault: vault_path(), key: &KEY }
    }
}

/// Is there a master password (the servers are in the encrypted file)?
pub(crate) fn encrypted() -> bool {
    Files::config().encrypted()
}

/// Encrypted and not unlocked yet in this session: the servers cannot be read.
pub(crate) fn locked() -> bool {
    Files::config().locked()
}

/// What was drawn last of `encrypted`, and when it was asked.
static DRAWN: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);

/// `encrypted` for what is drawn in every frame: the disk, which may be one of the network, is asked
/// once a second at most, and after a change made here (audit 30/12 N03.4).
pub(crate) fn encrypted_drawn() -> bool {
    let last = *DRAWN.lock().unwrap();
    if let Some((_, there)) = last.filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(1)) {
        return there;
    }
    let there = encrypted();
    *DRAWN.lock().unwrap() = Some((std::time::Instant::now(), there));
    there
}

/// `encrypted_drawn` asks the disk the next time.
pub(crate) fn look_again() {
    *DRAWN.lock().unwrap() = None;
}

/// Tests: `encrypted_drawn` answered `there` this moment.
#[cfg(test)]
pub(crate) fn drawn_as(there: bool) {
    *DRAWN.lock().unwrap() = Some((std::time::Instant::now(), there));
}

/// `locked`, as `encrypted_drawn`.
pub(crate) fn locked_drawn() -> bool {
    KEY.lock().unwrap().is_none() && encrypted_drawn()
}

/// The encrypted file opened with the master password, not in use yet (`unlocked`).
pub(crate) struct Opened(Unlocked);

/// Tests: the master password given.
#[cfg(test)]
pub(crate) fn unlock(password: &str) -> Result<(), Option<String>> {
    opened(password).map(unlocked)
}

/// The saved servers opened from here on.
pub(crate) fn unlocked(opened: Opened) {
    *KEY.lock().unwrap() = Some(opened.0);
}

/// The master password, to read the encrypted file. `Err(None)`: wrong password. Half a second and
/// more: never on the window's thread.
pub(crate) fn opened(password: &str) -> Result<Opened, Option<String>> {
    let data = std::fs::read(vault_path().ok_or(Some(String::new()))?).map_err(|e| Some(e.to_string()))?;
    let (key, plain) = vault::open(password, &data)?;
    let servers = serde_json::from_slice(&plain).unwrap_or_default();
    Ok(Opened(Unlocked { key, servers, rewritten: false }))
}

/// Tests: another window changes the master password to `password`, from the key this window has:
/// this window keeps its key, which no longer opens the file (#130).
#[cfg(test)]
pub(crate) fn changed_in_another_window(password: &str) {
    let key = Mutex::new(KEY.lock().unwrap().clone());
    Files { plain: path(), vault: vault_path(), key: &key }.set_password(password).unwrap();
}

/// The pictures (`shots`, `master <password>`): the servers encrypted with `password`, then locked as
/// at the start of a session, so that the window that asks it opens.
#[cfg(feature = "shots")]
pub(crate) fn locked_with(password: &str) {
    set_password(password).unwrap_or_else(|e| panic!("shots: master password: {e}"));
    *KEY.lock().unwrap() = None;
}

/// The master password to ask before a saved server is used: locked, or changed in another window
/// and this window's key no longer opens the file (#130; `load_now` lets the key go). Not for a
/// plain file that cannot be read: there is no master password to ask then. First, `servers.vault`
/// gone while this window has the key: written again (audit 8/12 SVR); not written, nothing is
/// asked, and a save tries again, never in plain text.
pub(crate) fn needs_master() -> bool {
    let _ = Files::config().restore();
    locked() || (encrypted() && load_now().is_err())
}

/// `servers.vault` written again from the servers this window remembered since this was last
/// asked: to say once (audit 8/12 SVR).
pub(crate) fn take_rewritten() -> bool {
    KEY.lock().unwrap().as_mut().is_some_and(|u| std::mem::take(&mut u.rewritten))
}

/// Missing file, or encrypted and locked: no servers. Unreadable plain file: set aside as `.bad`,
/// as for the settings.
pub(crate) fn load() -> Vec<Saved> {
    Files::config().load()
}

/// The plain file is there and cannot be read (SVL): `load` gave no servers for that, not because
/// there are none. Asked where the list is read, not at each frame.
pub(crate) fn unreadable() -> bool {
    Files::config().unreadable()
}

/// `load`, and whether its empty list is a plain file that cannot be read (`unreadable`).
pub(crate) fn load_said() -> (Vec<Saved>, bool) {
    let list = load();
    let unreadable = list.is_empty() && unreadable();
    (list, unreadable)
}

/// The saved servers as the files have them now, for a change of the server manager (#130): an
/// error, never an empty list, when they cannot be read with this window's key.
pub(crate) fn load_now() -> std::io::Result<Vec<Saved>> {
    Files::config().load_now()
}

/// Every change, at once: encrypted with the master password's key when there is one,
/// otherwise in plain text.
pub(crate) fn save(servers: &[Saved]) -> std::io::Result<()> {
    Files::config().save(servers).inspect_err(|e| log!("servers: save ERROR {e}"))
}

/// A new master password (also in place of the old one, or to encrypt the plain file): the
/// servers written encrypted, then the plain file removed. As slow as `opened`.
pub(crate) fn set_password(password: &str) -> std::io::Result<()> {
    let r = Files::config().set_password(password);
    *DRAWN.lock().unwrap() = None;
    r
}

/// No master password any more: the servers written in plain text, then the encrypted file removed.
pub(crate) fn remove_password() -> std::io::Result<()> {
    let r = Files::config().remove_password();
    *DRAWN.lock().unwrap() = None;
    r
}

/// The lock of the saved servers between windows (#130), held by a change from the reading to the
/// writing (`AddressForm::change`, "Save and open"): until it is dropped no other window changes
/// them (audit 8/12 T8.3). `None` when it cannot be made: as before, without it.
pub(crate) fn hold() -> Option<crate::proc_lock::Held> {
    Files::config().hold()
}

impl Files<'_> {
    /// `hold`: `servers.lock` beside the files. Without it two windows saving at once could lose
    /// a server, or, one removing the master password while the other saved, both files.
    fn hold(&self) -> Option<crate::proc_lock::Held> {
        let dir = self.plain.as_ref().or(self.vault.as_ref())?.parent()?;
        std::fs::create_dir_all(dir).ok()?;
        crate::proc_lock::hold(&dir.join("servers.lock"))
    }

    fn encrypted(&self) -> bool {
        self.vault.as_ref().is_some_and(|p| p.exists())
    }

    fn locked(&self) -> bool {
        self.encrypted() && self.key.lock().unwrap().is_none()
    }

    /// `unreadable`: plain, there, and `load_now` refuses it (no rights, not UTF-8; not JSON and
    /// not set aside, which `load` does as well).
    fn unreadable(&self) -> bool {
        !self.encrypted() && self.plain_there() && self.load_now().is_err()
    }

    /// `servers.vault` gone with the key here: the servers this window remembers, nothing written
    /// (the panel, `find`; `load_now` and `needs_master` write the file again).
    fn load(&self) -> Vec<Saved> {
        if self.gone() {
            return self.key.lock().unwrap().as_ref().map(|u| u.servers.clone()).unwrap_or_default();
        }
        if self.encrypted() {
            return self.read_vault().unwrap_or_default();
        }
        let Some(path) = &self.plain else { return Vec::new() };
        let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
        plain_list(path, &text).unwrap_or_default()
    }

    /// `load`, but an error when the file cannot be read: the encrypted one not opened with the
    /// key, or the plain one there and unreadable (no rights, not UTF-8; not JSON and not set aside):
    /// read as an empty list and saved, it took the place of the servers (audit 8/12 T8.4). None there: no servers.
    /// `servers.vault` gone with the key here: first written again (`rewrite`; the caller holds the
    /// lock of the servers, as every change does).
    fn load_now(&self) -> std::io::Result<Vec<Saved>> {
        self.rewrite()?;
        if self.encrypted() {
            return self.read_vault();
        }
        let Some(path) = &self.plain else { return Ok(Vec::new()) };
        match std::fs::read_to_string(path).and_then(|text| plain_list(path, &text)) {
            Ok(list) => Ok(list),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => {
                log!("servers: {} cannot be read: {e}", path.display());
                Err(std::io::Error::other(crate::fault::said("srv-unreadable", "")))
            }
        }
    }

    /// The encrypted file opened with the key. One the key does not open was sealed by another
    /// window with a new master password (#130): the key is let go, and the servers are locked
    /// until the new one is typed.
    fn open_vault(&self) -> std::io::Result<Vec<u8>> {
        let mut key = self.key.lock().unwrap();
        let k = key.as_ref().map(|u| u.key.clone()).ok_or_else(locked_error)?;
        let data = std::fs::read(self.vault.as_ref().ok_or(std::io::ErrorKind::NotFound)?)?;
        vault::open_with(&k, &data).ok_or_else(|| {
            log!("servers: the master password changed in another window, locked");
            *key = None;
            locked_error()
        })
    }

    fn save(&self, servers: &[Saved]) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(servers)?;
        let key = self.key.lock().unwrap().as_ref().map(|u| u.key.clone());
        match key {
            // Never over a file this key does not open (#130: sealed by another window).
            Some(_) if self.encrypted() && self.open_vault().is_err() => Err(locked_error()),
            // Also with `servers.vault` gone and no `servers.json`: never in plain text while the
            // key is here (audit 8/12 SVR).
            Some(key) if self.encrypted() || !self.plain_there() => {
                self.write_vault(&key, &text)?;
                self.remember(servers);
                Ok(())
            }
            // The master password removed in another window (#130): it wrote `servers.json` before
            // removing `servers.vault`. In plain text, as it chose.
            Some(_) => {
                *self.key.lock().unwrap() = None;
                write_safely(self.plain.as_ref().ok_or(std::io::ErrorKind::NotFound)?, &text, |_| true)
            }
            None if self.encrypted() => Err(locked_error()),
            None => write_safely(self.plain.as_ref().ok_or(std::io::ErrorKind::NotFound)?, &text, |_| true),
        }
    }

    /// Locked, the list read is empty: written, it would take the place of the servers (audit
    /// 2.20). Refused, as `save` does.
    fn set_password(&self, password: &str) -> std::io::Result<()> {
        let _lock = self.hold();
        if self.locked() {
            return Err(locked_error());
        }
        let servers = self.load_now()?;
        let key = vault::new_key(password).map_err(std::io::Error::other)?;
        self.write_vault(&key, &serde_json::to_vec_pretty(&servers)?)?;
        let mut held = self.key.lock().unwrap();
        let rewritten = held.as_ref().is_some_and(|u| u.rewritten);
        *held = Some(Unlocked { key, servers, rewritten });
        Ok(())
    }

    fn remove_password(&self) -> std::io::Result<()> {
        let _lock = self.hold();
        if self.locked() {
            return Err(locked_error());
        }
        let servers = self.load_now()?;
        write_safely(self.plain.as_ref().ok_or(std::io::ErrorKind::NotFound)?, &serde_json::to_vec_pretty(&servers)?, |_| true)?;
        // Already gone when another window removed the master password first (#130).
        remove_if_there(self.vault.as_ref().ok_or(std::io::ErrorKind::NotFound)?)?;
        *self.key.lock().unwrap() = None;
        Ok(())
    }

    /// The encrypted file opened with the key and read; the servers remembered with the key.
    fn read_vault(&self) -> std::io::Result<Vec<Saved>> {
        let servers: Vec<Saved> = serde_json::from_slice(&self.open_vault()?).unwrap_or_default();
        self.remember(&servers);
        Ok(servers)
    }

    /// The servers just read or written with the key, kept beside it (audit 8/12 SVR).
    fn remember(&self, servers: &[Saved]) {
        if let Some(u) = self.key.lock().unwrap().as_mut() {
            u.servers = servers.to_vec();
        }
    }

    /// Is `servers.json` there? Not when that cannot be told: never in plain text then.
    fn plain_there(&self) -> bool {
        self.plain.as_ref().is_some_and(|p| matches!(p.try_exists(), Ok(true)))
    }

    /// Audit 8/12 SVR: `servers.vault` gone while this window has the key, and no `servers.json`.
    /// No window leaves the files so (removing the master password writes `servers.json` first):
    /// removed by hand, a sync tool, a folder restored.
    fn gone(&self) -> bool {
        let missing = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| matches!(p.try_exists(), Ok(false)));
        self.key.lock().unwrap().is_some() && missing(&self.vault) && missing(&self.plain)
    }

    /// `rewrite` under the lock of the servers, for a reading outside a change (`needs_master`).
    fn restore(&self) -> std::io::Result<()> {
        if !self.gone() {
            return Ok(());
        }
        let _lock = self.hold();
        self.rewrite()
    }

    /// `gone`: `servers.vault` written again at once, encrypted with the key, from the servers this
    /// window remembers, to be said once (`take_rewritten`). A server another window added after
    /// this one last read them does not come back. The caller holds the lock of the servers.
    fn rewrite(&self) -> std::io::Result<()> {
        if !self.gone() {
            return Ok(());
        }
        let Some(u) = self.key.lock().unwrap().clone() else { return Ok(()) };
        log!("servers: servers.vault gone, written again with {} servers this window remembered", u.servers.len());
        self.write_vault(&u.key, &serde_json::to_vec_pretty(&u.servers)?)?;
        if let Some(u) = self.key.lock().unwrap().as_mut() {
            u.rewritten = true;
        }
        Ok(())
    }

    /// The encrypted file, checked by opening it again before it replaces the old one; a plain file
    /// left over (a switch interrupted halfway) goes after it.
    fn write_vault(&self, key: &vault::Key, text: &[u8]) -> std::io::Result<()> {
        let data = vault::seal(key, text).map_err(std::io::Error::other)?;
        write_safely(self.vault.as_ref().ok_or(std::io::ErrorKind::NotFound)?, &data, |d| vault::open_with(key, d).as_deref() == Some(text))?;
        self.plain.as_ref().map_or(Ok(()), |p| remove_if_there(p))
    }
}

/// The servers of the plain file; one that is not JSON is set aside as `.bad`, as for the settings:
/// no servers then, or the error when it stays where it is.
fn plain_list(path: &std::path::Path, text: &str) -> std::io::Result<Vec<Saved>> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).or_else(|_| {
        // Beside the one set aside before, never in its place (audit 30/12 T30c.5).
        std::fs::rename(path, crate::set_aside::beside(path))?;
        Ok(Vec::new())
    })
}

/// A file removed; one already gone (another window removed it first, #130) is no error.
fn remove_if_there(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

fn locked_error() -> std::io::Error {
    std::io::Error::other(crate::fault::said("srv-locked", ""))
}

/// Written to a temporary file (only the user can read it on Linux), flushed to the disk, read
/// back and checked with `good`, then renamed over `path`: the old file stays whole until the new
/// one is. At any failure the temporary file goes too (audit 8/12 R2.4: with a full disk it stayed).
pub(crate) fn write_safely(path: &std::path::Path, data: &[u8], good: impl Fn(&[u8]) -> bool) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().ok_or(std::io::ErrorKind::NotFound)?)?;
    // This window's name, not its pid: in Flatpak two windows can have the same (audit 8/12 T8.3).
    let tmp = path.with_extension(format!("{}.tmp", crate::other_windows::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let f = options.open(&tmp)?;
    let r = write_checked(f, &tmp, data, good).and_then(|()| std::fs::rename(&tmp, path));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// `write_safely`: `data` written into `f`, just made as `tmp`, flushed to the disk, read back and
/// checked with `good`.
fn write_checked(mut f: std::fs::File, tmp: &std::path::Path, data: &[u8], good: impl Fn(&[u8]) -> bool) -> std::io::Result<()> {
    std::io::Write::write_all(&mut f, data)?;
    f.sync_all()?;
    drop(f);
    let back = std::fs::read(tmp)?;
    if back != data || !good(&back) {
        return Err(std::io::Error::other(crate::fault::said("srv-read-back", "")));
    }
    Ok(())
}

/// The saved server an address points to: same protocol, server, port and user. Of two saved
/// with the same login (another key, another folder), the one whose folder holds the address's.
pub(crate) fn find(address: &str) -> Option<Saved> {
    find_in(load(), address)
}

fn find_in(mut servers: Vec<Saved>, address: &str) -> Option<Saved> {
    let i = find_index(&servers, address)?;
    Some(servers.swap_remove(i))
}

/// Where `find` finds the address among `servers`.
fn find_index(servers: &[Saved], address: &str) -> Option<usize> {
    let u = url::Url::parse(address).ok()?;
    let host = u.host_str()?;
    let user = percent_decode_str(u.username()).decode_utf8_lossy();
    let wanted = port(u.scheme(), u.port());
    let path = crate::source::server_path(&u).trim_matches('/').to_string();
    // How much of the path the saved folder covers: none for another folder.
    let covers = |s: &Saved| {
        let folder = s.folder.trim().trim_matches('/');
        let inside = folder.is_empty() || path == folder || path.starts_with(&format!("{folder}/"));
        inside.then_some(folder.len())
    };
    let same = |s: &Saved| s.scheme == u.scheme() && s.host.trim().eq_ignore_ascii_case(host) && port(&s.scheme, s.port) == wanted && s.user.trim() == user;
    // The first of the longest folders; no folder holding the path: the first one, as before.
    servers.iter().enumerate().filter(|(_, s)| same(s)).max_by_key(|(i, s)| (covers(s), std::cmp::Reverse(*i))).map(|(i, _)| i)
}

/// What File > Open location's "Save and open" did to the saved servers.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    /// A new server, at the end.
    Added,
    /// The password of this saved server changed.
    Updated(usize),
    /// Nothing to write: the same password, or none typed for a saved server.
    Same,
}

/// "Save and open": the saved server `new` logs in as (found as `find` does) gets its password,
/// keeping its name, folder and key (the folder typed is where to go now, not where the server
/// starts); none: `new` is added. An empty password does not wipe a saved one.
pub(crate) fn keep(servers: &mut Vec<Saved>, new: Saved) -> Kept {
    let Some(i) = new.address().and_then(|a| find_index(servers, &a)) else {
        servers.push(new);
        return Kept::Added;
    };
    if new.password.is_empty() || servers[i].password == new.password {
        return Kept::Same;
    }
    servers[i].password = new.password;
    Kept::Updated(i)
}

/// The port, the protocol's own when none is written: an address drops ":21" from ftp://.
fn port(scheme: &str, port: Option<u16>) -> Option<u16> {
    port.or(match scheme {
        "ftp" | "ftps" => Some(21),
        "sftp" => Some(22),
        _ => None,
    })
}

/// A change of the server manager made on the list as the file has it now (#130: another window
/// may have saved servers since this one read them): `was` (the server as this window read it)
/// replaced by `now`, or removed with `now` `None`; `now` added at the end when `was` is not there
/// any more (or is `None`: a new server). With the index of `now`. A server changed meanwhile in
/// the other window and changed here too is the one server there with its name that this window
/// did not read (`known`): it takes this window's change in its place (audit 8/12 T8.5 (d): it was
/// added at the end, two nearly the same). None or more such, or a server without a name: at the
/// end, as before; one this window read is never taken for another.
pub(crate) fn changed(mut fresh: Vec<Saved>, known: &[Saved], was: Option<&Saved>, now: Option<Saved>) -> (Vec<Saved>, Option<usize>) {
    let at = was.and_then(|w| fresh.iter().position(|s| s == w)).or_else(|| {
        let w = was.filter(|w| now.is_some() && !w.name.is_empty())?;
        let mut named = fresh.iter().enumerate().filter(|(_, s)| s.name == w.name && !known.contains(s)).map(|(i, _)| i);
        named.next().filter(|_| named.next().is_none())
    });
    match (at, now) {
        (Some(i), Some(now)) => {
            fresh[i] = now;
            (fresh, Some(i))
        }
        (Some(i), None) => {
            fresh.remove(i);
            (fresh, None)
        }
        (None, Some(now)) => {
            fresh.push(now);
            let i = fresh.len() - 1;
            (fresh, Some(i))
        }
        (None, None) => (fresh, None),
    }
}

#[cfg(test)]
mod tests {
    /// #130: the server manager of one window changes, adds or removes a server on the list as the
    /// file has it now, so a server saved meanwhile in another window stays.
    #[test]
    fn a_change_keeps_what_another_window_saved() {
        let server = |name: &str| super::Saved { name: name.into(), host: format!("{name}.lan"), ..Default::default() };
        let (a, b, other) = (server("a"), server("b"), server("other"));
        let fresh = vec![a.clone(), other.clone(), b.clone()];
        // What this window read: a and b (other was saved meanwhile in the other window).
        let read = vec![a.clone(), b.clone()];
        let a2 = super::Saved { port: Some(21), ..a.clone() };
        assert_eq!(super::changed(fresh.clone(), &read, Some(&a), Some(a2.clone())), (vec![a2, other.clone(), b.clone()], Some(0)));
        assert_eq!(super::changed(fresh.clone(), &read, Some(&b), None), (vec![a.clone(), other.clone()], None));
        let new = server("new");
        assert_eq!(super::changed(fresh.clone(), &read, None, Some(new.clone())), (vec![a.clone(), other.clone(), b.clone(), new.clone()], Some(3)));
        // Removed in the other window meanwhile: changed here, it comes back at the end.
        assert_eq!(super::changed(vec![other.clone()], &read, Some(&a), Some(new.clone())), (vec![other.clone(), new.clone()], Some(1)));
        assert_eq!(super::changed(vec![other.clone()], &read, Some(&a), None), (vec![other.clone()], None));
        // Audit 8/12 T8.5 (d): changed meanwhile in the other window (here its port), changed here:
        // the one server with its name gets this window's change, in its place; it was added at the
        // end, two servers nearly the same. Two with that name: at the end, as before.
        let theirs = super::Saved { port: Some(2121), ..a.clone() };
        assert_eq!(super::changed(vec![theirs.clone(), other.clone()], &read, Some(&a), Some(new.clone())), (vec![new.clone(), other.clone()], Some(0)));
        let twice = vec![theirs.clone(), other.clone(), super::Saved { folder: "/x".into(), ..theirs.clone() }];
        assert_eq!(super::changed(twice.clone(), &read, Some(&a), Some(new.clone())).1, Some(3));
        let nameless = super::Saved { name: String::new(), ..a.clone() };
        let theirs_nameless = super::Saved { port: Some(2121), ..nameless.clone() };
        assert_eq!(super::changed(vec![theirs_nameless], &read, Some(&nameless), Some(new.clone())).1, Some(1), "a server without a name taken for another");
        // Two with the name this window knew (a and its namesake y), a deleted in the other window:
        // a changed here comes back at the end, y stays as it is (the change of a is not y's).
        let y = super::Saved { folder: "/y".into(), ..a.clone() };
        let read_both = vec![a.clone(), y.clone()];
        assert_eq!(super::changed(vec![y.clone(), other.clone()], &read_both, Some(&a), Some(new.clone())), (vec![y, other.clone(), new.clone()], Some(2)));
        // Deleted here: only the server as this window read it, never one changed meanwhile.
        assert_eq!(super::changed(vec![theirs.clone(), other.clone()], &read, Some(&a), None), (vec![theirs, other], None));
    }

    use super::Saved;

    /// Audit 2.30 (Q30): a file of the servers that does not read back as written, and saved
    /// servers still locked, travel as words of the program (`fault::said`), put in the user's
    /// language where they are shown; they were English under "Impossibile salvare i server:".
    #[test]
    fn q30_save_errors_said() {
        let dir = std::env::temp_dir().join(format!("eyecansee-q30-servers-{}", std::process::id()));
        let r = super::write_safely(&dir.join("servers.json"), b"[]", |_| false);
        let left = std::fs::read_dir(&dir).map_or(0, Iterator::count);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r.map_err(|e| e.to_string()), Err("srv-read-back\u{1}".to_string()));
        assert_eq!(left, 0, "a file left");
        assert_eq!(super::locked_error().to_string(), "srv-locked\u{1}");
    }

    #[test]
    fn found_by_address() {
        let nas = Saved { name: "NAS".into(), scheme: "sftp".into(), host: "nas.lan".into(), port: Some(2222), user: "me@home".into(), ..Default::default() };
        let ftp = Saved { scheme: "ftp".into(), host: "nas.lan".into(), ..Default::default() };
        let find = |a: &str| super::find_in(vec![nas.clone(), ftp.clone()], a).map(|s| s.scheme);
        assert_eq!(find("sftp://me%40home@NAS.lan:2222/Foto/"), Some("sftp".into()));
        assert_eq!(find("ftp://nas.lan/"), Some("ftp".into()));
        // The protocol's own port, written or not, is the same server.
        let ftp21 = Saved { scheme: "ftp".into(), host: "box".into(), port: Some(21), ..Default::default() };
        assert!(super::find_in(vec![ftp21.clone()], &ftp21.address().unwrap()).is_some());
        assert!(super::find_in(vec![ftp21], "ftp://box:21/").is_some());
        let sftp = Saved { scheme: "sftp".into(), host: "box".into(), ..Default::default() };
        assert!(super::find_in(vec![sftp], "sftp://box:22/").is_some());
        // Another port, user or protocol is another server.
        for a in ["sftp://me%40home@nas.lan/", "sftp://other@nas.lan:2222/", "ftps://nas.lan/", "/home/me/"] {
            assert_eq!(find(a), None, "{a}");
        }
    }

    #[test]
    fn address_without_password() {
        let s = Saved { scheme: "sftp".into(), host: "nas.lan".into(), port: Some(2222), user: "me@home".into(), password: "pw".into(), folder: "/Foto/2026".into(), ..Default::default() };
        assert_eq!(s.address(), Some("sftp://me%40home@nas.lan:2222/Foto/2026/".into()));
        assert_eq!(super::find_in(vec![s.clone()], &s.address().unwrap()).map(|s| s.password), Some("pw".into()));
        let ftp = Saved { scheme: "ftp".into(), host: "nas.lan".into(), ..Default::default() };
        assert_eq!(ftp.address(), Some("ftp://nas.lan/".into()));
    }

    /// Audit 30/12 E.14: a folder whose name holds a "%", or a "\", is the one opened, as it was
    /// typed: "%41" was read as "A", and "\" as "/". Made-up names.
    #[test]
    fn a_folder_with_a_percent_or_a_backslash() {
        for scheme in ["sftp", "ftp", "ftps"] {
            for folder in ["100%41 made up", "Trip/50%25 off", r"a\b", "100%", "a#b?c"] {
                let s = Saved { scheme: scheme.into(), host: "nas.invalid".into(), user: "made-up".into(), password: "pw".into(), folder: folder.into(), ..Default::default() };
                let address = s.address().unwrap();
                assert_eq!(crate::source::open(&address).map(|o| o.dir).ok(), Some(format!("{folder}/")), "{address}");
                assert_eq!(super::find_in(vec![s], &address).map(|s| s.password), Some("pw".into()), "{address}");
            }
        }
    }

    #[test]
    fn same_login_other_folder() {
        // Two servers with the same login: the address of each finds that one, with its key.
        let home = Saved { name: "Home".into(), scheme: "sftp".into(), host: "nas.lan".into(), port: Some(2222), user: "me".into(), key_passphrase: "a".into(), ..Default::default() };
        let photos = Saved { name: "Photos".into(), folder: "/srv/photos/2026".into(), key_passphrase: "b".into(), ..home.clone() };
        let find = |a: &str| super::find_in(vec![home.clone(), photos.clone()], a).map(|s| s.name);
        assert_eq!(find(&photos.address().unwrap()), Some("Photos".into()));
        assert_eq!(find("sftp://me@nas.lan:2222/srv/photos/2026/May/"), Some("Photos".into()));
        assert_eq!(find(&home.address().unwrap()), Some("Home".into()));
        assert_eq!(find("sftp://me@nas.lan:2222/srv/photos/2026-old/"), Some("Home".into()));
        // Neither folder holds it: the first of them, as before.
        let other = Saved { folder: "/other".into(), ..photos.clone() };
        assert_eq!(super::find_in(vec![photos.clone(), other], "sftp://me@nas.lan:2222/tmp/").map(|s| s.folder), Some("/srv/photos/2026".into()));
    }

    /// A click on a saved server in the panel opens its address: its folder, not the home the
    /// server starts in (an empty folder only).
    #[test]
    fn panel_opens_saved_folder() {
        for scheme in ["sftp", "ftp"] {
            let s = Saved { scheme: scheme.into(), host: "nas.lan".into(), port: Some(2222), user: "me".into(), folder: "/srv/photos/2026".into(), ..Default::default() };
            let opened = crate::source::open(&s.address().unwrap()).unwrap();
            assert_eq!((opened.dir.as_str(), opened.home), ("srv/photos/2026/", false), "{scheme}");
            let home = Saved { folder: String::new(), ..s };
            assert!(crate::source::open(&home.address().unwrap()).unwrap().home, "{scheme}");
        }
    }

    #[test]
    fn saved_with_spaces() {
        // Saved with spaces around by an older version: still found and opened without them.
        let old = Saved { scheme: "sftp".into(), host: " nas.lan".into(), user: " me".into(), folder: " /Foto ".into(), ..Default::default() };
        assert_eq!(old.address(), Some("sftp://me@nas.lan/Foto/".into()));
        assert!(super::find_in(vec![old], "sftp://me@nas.lan/").is_some());
    }

    #[test]
    fn key_file() {
        let s = |f: &str| Saved { key_file: f.into(), key_passphrase: "pw".into(), ..Default::default() }.key();
        assert_eq!(s(" "), None);
        assert_eq!(s("/keys/id"), Some(("/keys/id".into(), "pw".into())));
        assert_eq!(s("~/.ssh/id").unwrap().0, std::env::home_dir().unwrap().join(".ssh/id"));
        // In quotes, as Windows' "Copy as path" gives it.
        assert_eq!(s(r#" "C:\keys\my id" "#).unwrap().0, std::path::Path::new(r"C:\keys\my id"));
        assert_eq!(s(r#""""#), None);
    }

    /// Plain, then encrypted, locked as after a restart, unlocked, changed, plain again; the
    /// right file at every step. Writes the files: only with a temporary configuration,
    /// `XDG_CONFIG_HOME=$(mktemp -d) cargo test --release vault_switch_live -- --ignored`.
    #[test]
    #[ignore = "writes the configuration: only with a temporary XDG_CONFIG_HOME"]
    fn vault_switch_live() {
        let dir = super::path().unwrap().parent().unwrap().to_path_buf();
        assert!(dir.starts_with(std::env::temp_dir()), "only with a temporary configuration");
        let nas = Saved { name: "NAS".into(), scheme: "ftp".into(), host: "nas.lan".into(), password: "segreta".into(), ..Default::default() };
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        super::save(std::slice::from_ref(&nas)).unwrap();
        assert!(plain.exists() && !vault.exists());
        super::set_password("Made-up-master-password-for-the-tests").unwrap();
        assert!(!plain.exists() && vault.exists() && super::encrypted());
        assert!(!std::fs::read(&vault).unwrap().windows(7).any(|w| w == b"segreta"), "the password is not in clear");
        // As after a restart: locked, nothing to read, nothing written.
        *super::KEY.lock().unwrap() = None;
        assert!(super::locked() && super::load().is_empty() && super::find("ftp://nas.lan/").is_none());
        assert!(super::save(&[]).is_err());
        assert!(matches!(super::unlock("made-up-master-password-for-the-tests"), Err(None)));
        super::unlock("Made-up-master-password-for-the-tests").unwrap();
        assert_eq!(super::load(), vec![nas.clone()]);
        let moved = Saved { port: Some(2121), ..nas.clone() };
        super::save(std::slice::from_ref(&moved)).unwrap();
        super::set_password("Another-made-up-password-for-the-tests").unwrap();
        *super::KEY.lock().unwrap() = None;
        assert!(matches!(super::unlock("Made-up-master-password-for-the-tests"), Err(None)));
        super::unlock("Another-made-up-password-for-the-tests").unwrap();
        assert_eq!(super::load(), vec![moved.clone()]);
        super::remove_password().unwrap();
        assert!(plain.exists() && !vault.exists() && !super::locked());
        assert_eq!(super::load(), vec![moved]);
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name()).filter(|n| n.to_string_lossy().ends_with(".tmp")).collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    /// Audit 2.20 (a): with the encrypted file locked (a restart, no master password typed),
    /// a new master password or none is refused, as a save is: the list read locked is empty,
    /// and written it would take the place of the servers. A folder and a key of the test's own.
    #[test]
    fn audit_2_20_password_changes_refused_while_locked() {
        let dir = std::env::temp_dir().join(format!("eyecansee-vault-locked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let nas = Saved { name: "NAS".into(), scheme: "ftp".into(), host: "nas.lan".into(), ..Default::default() };
        let sealed = super::vault::seal(&super::vault::new_key("Made-up-master-password-for-the-tests").unwrap(), &serde_json::to_vec(&[nas]).unwrap()).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        std::fs::write(&vault, &sealed).unwrap();
        let key = std::sync::Mutex::new(None);
        let files = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &key };
        assert!(files.locked());
        let set = files.set_password("Another-made-up-password-for-the-tests");
        let removed = files.remove_password();
        let (now, plain_made) = (std::fs::read(&vault).ok(), plain.exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(set.is_err(), "a new master password while locked");
        assert!(removed.is_err(), "no master password while locked");
        assert_eq!(now.as_deref(), Some(&sealed[..]), "the encrypted file changed");
        assert!(!plain_made, "an empty plain list written");
    }

    /// #130: another window changes the master password. This window's key no longer opens the
    /// file: its servers read as an error, not as an empty list; a save, or a new master password,
    /// is refused and the file stays as the other window wrote it; the servers are locked until
    /// the new password is typed.
    #[test]
    fn a_master_password_changed_in_another_window() {
        let dir = std::env::temp_dir().join(format!("eyecansee-vault-two-windows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        let nas = Saved { name: "NAS".into(), scheme: "ftp".into(), host: "nas.lan".into(), ..Default::default() };
        let (this_key, other_key) = (std::sync::Mutex::new(None), std::sync::Mutex::new(None));
        let this = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &this_key };
        let other = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &other_key };
        this.save(std::slice::from_ref(&nas)).unwrap();
        this.set_password("Made-up-master-password-for-the-tests").unwrap();
        *other_key.lock().unwrap() = this_key.lock().unwrap().clone();
        other.set_password("Another-made-up-password-for-the-tests").unwrap();
        let sealed = std::fs::read(&vault).unwrap();
        let read = this.load_now().map_err(|_| ());
        let saved = this.save(&[]);
        let set = this.set_password("Una-terza-frase-lunga-per-il-NAS");
        let (now, locked) = (std::fs::read(&vault).unwrap(), this.locked());
        let theirs = other.load();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read, Err(()), "read as an empty list");
        assert!(saved.is_err() && set.is_err(), "written with the old key");
        assert_eq!(now, sealed, "the other window's file changed");
        assert!(locked, "not locked until the new password");
        assert_eq!(theirs, vec![nas]);
    }

    /// P26 (7/12) step by step, two windows on the same files: the second unlocks as `unlock` does
    /// (the key derived from the password and the file). The first changes the master password:
    /// a server saved in the second is refused, the file stays as the first wrote it, the second is
    /// locked, and only the new password opens the three servers. Then the other changes made
    /// elsewhere: a master password set while this window reads plain text, and one removed while
    /// this window still has the key, also when this window removes it too.
    #[test]
    fn p26_two_windows_never_undo_each_other() {
        let dir = std::env::temp_dir().join(format!("eyecansee-vault-p26-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        let server = |name: &str| Saved { name: name.into(), scheme: "ftp".into(), host: format!("{name}.invalid"), ..Default::default() };
        let three = vec![server("uno"), server("due"), server("tre")];
        let (first_key, second_key) = (std::sync::Mutex::new(None), std::sync::Mutex::new(None));
        let first = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &first_key };
        let second = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &second_key };
        let (a, b) = ("Made-up-master-password-for-the-tests", "Another-made-up-password-for-the-tests");
        let unlock = |files: &super::Files, password: &str| {
            let (key, plain) = super::vault::open(password, &std::fs::read(&vault).unwrap()).unwrap();
            *files.key.lock().unwrap() = Some(super::Unlocked { key, servers: serde_json::from_slice(&plain).unwrap(), rewritten: false });
        };
        first.save(&three).unwrap();
        // A master password set in the first window while the second reads plain text.
        first.set_password(a).unwrap();
        let plain_window = second.save(&[server("quattro")]).map_err(|e| e.to_string());
        assert_eq!(plain_window, Err("srv-locked\u{1}".into()), "the second window wrote over a master password set elsewhere");
        unlock(&second, a);
        assert_eq!(second.load_now().unwrap(), three);
        // P26: the first window changes it, the second saves "Prova quattro" with the old key.
        first.set_password(b).unwrap();
        let sealed = std::fs::read(&vault).unwrap();
        let mut four = three.clone();
        four.push(server("quattro"));
        let saved = second.load_now().and_then(|_| second.save(&four)).map_err(|e| e.to_string());
        let (now, locked) = (std::fs::read(&vault).unwrap(), second.locked());
        let old_opens = super::vault::open(a, &now).is_ok();
        let new_opens = super::vault::open(b, &now).map(|(_, p)| serde_json::from_slice::<Vec<Saved>>(&p).unwrap()).ok();
        // The master password removed in the first window while the second still has the key; then
        // the second removes it too.
        unlock(&second, b);
        first.remove_password().unwrap();
        let removed_twice = second.remove_password().map_err(|e| e.to_string());
        let (after, still_locked) = (first.load(), second.locked());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(saved, Err("srv-locked\u{1}".into()), "saved with the old master password");
        assert_eq!(now, sealed, "the file the first window wrote changed");
        assert!(locked, "the second window not locked until the new password");
        assert!(!old_opens, "the old master password opens the file");
        assert_eq!(new_opens, Some(three.clone()), "the new master password does not open the three servers");
        assert_eq!(removed_twice, Ok(()), "removed in both windows: an error");
        assert_eq!(after, three);
        assert!(!still_locked);
    }

    /// Audit 30/12 S30.d1: a server written with `{:?}`, in a line of the log say, does not show its
    /// password nor the passphrase of its key (made-up ones).
    #[test]
    fn no_password_in_a_server_as_debug_writes_it() {
        let (password, passphrase) = ("made-up-password", "made-up-passphrase");
        let saved = Saved { host: "nas.invalid".into(), password: password.into(), key_file: "/made up/key".into(), key_passphrase: passphrase.into(), ..Default::default() };
        let ftp = crate::ftp::Target { host: "nas.invalid".into(), port: 21, user: "me".into(), password: password.into(), secure: false };
        let sftp = crate::sftp::Target { user: "me".into(), host: "nas.invalid".into(), port: None, password: Some(password.into()), key: saved.key(), saved: true };
        for text in [format!("{saved:?}"), format!("{ftp:?}"), format!("{sftp:?}")] {
            assert!(text.contains("nas.invalid") && !text.contains("made-up-pass"), "{text}");
        }
    }

    /// Audit 30/12 T30c.5: a second file that is not JSON does not take the place of the first one
    /// set aside: both stay, as they were.
    #[test]
    fn each_file_set_aside_stays() {
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, key) = (dir.join("servers.json"), std::sync::Mutex::new(None));
        let files = super::Files { plain: Some(plain.clone()), vault: Some(dir.join("servers.vault")), key: &key };
        for made_up in ["{one", "{two", "{three"] {
            std::fs::write(&plain, made_up).unwrap();
            assert_eq!(files.load(), []);
        }
        let mut kept: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
        kept.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(kept, ["{one", "{three", "{two"]);
    }

    /// Audit 8/12 T8.3: a new master password, or none, waits while another window holds the lock
    /// of the servers (its change between reading and writing), then is made. Without the lock,
    /// one window removing the master password while the other saved could leave no file at all.
    #[test]
    fn master_password_changes_wait_for_another_window() {
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        let nas = Saved { name: "NAS".into(), scheme: "ftp".into(), host: "nas.lan".into(), ..Default::default() };
        let key = std::sync::Mutex::new(None);
        let files = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &key };
        files.save(std::slice::from_ref(&nas)).unwrap();
        let mut seen = Vec::new();
        for set in [true, false] {
            let held = files.hold().expect("the lock");
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::scope(|s| {
                s.spawn(|| {
                    let r = if set { files.set_password("Made-up-master-password-for-the-tests") } else { files.remove_password() };
                    tx.send(r.is_ok()).unwrap();
                });
                let wait = crate::test_wait::Wait::new();
                let early = loop {
                    if rx.try_recv().is_ok() {
                        break true;
                    }
                    if crate::proc_lock::waited_for(&dir.join("servers.lock")) {
                        break false;
                    }
                    wait.check(|| "the change at the lock of the servers".into());
                    std::thread::sleep(std::time::Duration::from_millis(1));
                };
                let files_then = (plain.exists(), vault.exists());
                drop(held);
                // The tests' own limit, longer on the CI (it was 60 s fixed): a key is derived meanwhile.
                seen.push((set, early, files_then, rx.recv_timeout(crate::test_wait::limit(60)).ok()));
            });
        }
        let after = files.load_now().ok();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(seen, [(true, false, (true, false), Some(true)), (false, false, (false, true), Some(true))], "(set, done while held, (plain, vault) while held, done)");
        assert_eq!(after, Some(vec![nas]));
    }

    /// Audit 8/12 T8.4: the plain file there but unreadable (here not UTF-8, as one saved in ANSI
    /// by hand on Windows): read as an error, not as an empty list, and nothing written over it,
    /// also by a new master password. A missing file is no servers.
    #[test]
    fn an_unreadable_plain_file_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        let key = std::sync::Mutex::new(None);
        let files = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &key };
        let missing = files.load_now().map_err(|e| e.to_string());
        let ansi = b"[{\"name\": \"Citt\xe0\", \"scheme\": \"ftp\", \"host\": \"nas.lan\"}]".to_vec();
        std::fs::write(&plain, &ansi).unwrap();
        let read = files.load_now().map_err(|e| e.to_string());
        let set = files.set_password("Made-up-master-password-for-the-tests").map_err(|e| e.to_string());
        let (now, vault_made) = (std::fs::read(&plain).ok(), vault.exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(missing, Ok(Vec::new()), "a missing file");
        assert_eq!(read, Err("srv-unreadable\u{1}".into()), "read as a list");
        assert_eq!(set, Err("srv-unreadable\u{1}".into()), "a master password set on an empty list");
        assert_eq!(now.as_deref(), Some(&ansi[..]), "the file was written over");
        assert!(!vault_made, "an encrypted file of no servers");
    }

    /// The plain file is not JSON and cannot be set aside (a folder with the name of the copy in
    /// the way): an error, not an empty list, and nothing written over it, also by a new master
    /// password.
    #[test]
    fn a_plain_file_not_set_aside_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-not-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("servers.json.bad")).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        let key = std::sync::Mutex::new(None);
        let files = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &key };
        let text = r#"[{"name": "Made up", "scheme": "ftp", "host": "nas.invalid"}"#;
        std::fs::write(&plain, text).unwrap();
        let shown = files.load();
        // As every change does: the list read now, then written with the change.
        let added = Saved { scheme: "ftp".into(), host: "new.invalid".into(), ..Default::default() };
        let change = files.load_now().map_err(|e| e.to_string()).and_then(|mut list| {
            list.push(added);
            files.save(&list).map_err(|e| e.to_string())
        });
        let after_change = std::fs::read_to_string(&plain).ok();
        std::fs::write(&plain, text).unwrap();
        let set = files.set_password("Made-up-master-password-for-the-tests").map_err(|e| e.to_string());
        let (after_set, vault_made) = (std::fs::read_to_string(&plain).ok(), vault.exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(shown, Vec::new());
        assert_eq!(after_change.as_deref(), Some(text), "the file was written over by a change");
        assert_eq!((after_set.as_deref(), vault_made), (Some(text), false), "the file went with a new master password");
        assert_eq!((change, set), (Err("srv-unreadable\u{1}".into()), Err("srv-unreadable\u{1}".into())));
    }

    /// SVL (14/12): a plain file that is there and cannot be read (not UTF-8; not JSON and not set
    /// aside) is told apart from no servers, for the panel and the server manager; a missing
    /// file, a good one, one not JSON that went aside as `.bad`, and an encrypted one are not.
    /// Nothing is written over it.
    #[test]
    fn an_unreadable_plain_file_is_said() {
        #[cfg(unix)]
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-said-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (plain, vault) = (dir.join("servers.json"), dir.join("servers.vault"));
        let key = std::sync::Mutex::new(None);
        let files = super::Files { plain: Some(plain.clone()), vault: Some(vault.clone()), key: &key };
        let missing = files.unreadable();
        std::fs::write(&plain, "[]").unwrap();
        let good = files.unreadable();
        // Made-up names, as one saved in ANSI by hand on Windows.
        let ansi = b"[{\"name\": \"Citt\xe0\", \"scheme\": \"ftp\", \"host\": \"nas.invalid\"}]".to_vec();
        std::fs::write(&plain, &ansi).unwrap();
        let not_utf8 = (files.unreadable(), std::fs::read(&plain).ok() == Some(ansi));
        let broken = r#"[{"name": "Made up", "scheme": "ftp""#;
        std::fs::write(&plain, broken).unwrap();
        let aside = (files.unreadable(), plain.exists(), dir.join("servers.json.bad").exists());
        std::fs::remove_file(dir.join("servers.json.bad")).unwrap();
        std::fs::create_dir_all(dir.join("servers.json.bad")).unwrap();
        std::fs::write(&plain, broken).unwrap();
        let not_aside = (files.unreadable(), std::fs::read_to_string(&plain).ok().as_deref() == Some(broken));
        // No rights to read it.
        #[cfg(unix)]
        let no_rights = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&plain, "[]").unwrap();
            std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o000)).unwrap();
            let said = files.unreadable();
            std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o600)).unwrap();
            said
        };
        #[cfg(not(unix))]
        let no_rights = true;
        std::fs::remove_file(&plain).unwrap();
        std::fs::write(&vault, b"not opened without the key").unwrap();
        let encrypted = files.unreadable();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!missing && !good, "no servers, or good ones, said unreadable");
        assert_eq!(not_utf8, (true, true), "a file not UTF-8 (said, kept)");
        assert_eq!(aside, (false, false, true), "a file not JSON set aside (said, there, aside)");
        assert_eq!(not_aside, (true, true), "a file not JSON not set aside (said, kept)");
        assert!(no_rights, "a file without the rights to read it not said");
        assert!(!encrypted, "an encrypted file: the master password is asked instead");
    }

    /// Audit 8/12 SVR: `test` on a folder of its own with three servers under a master password,
    /// this window unlocked, then `servers.vault` gone (removed by hand, a sync tool) and no
    /// `servers.json`: no window removing the master password leaves the files so. The folder goes
    /// after; with what `test` saw, and the three servers.
    fn vault_gone<R>(name: &str, test: impl FnOnce(&std::path::Path, &super::Files) -> R) -> (R, Vec<Saved>) {
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let server = |name: &str| Saved { name: name.into(), scheme: "ftp".into(), host: format!("{name}.invalid"), password: format!("segreta-{name}"), ..Default::default() };
        let three = vec![server("uno"), server("due"), server("tre")];
        let key = std::sync::Mutex::new(None);
        let files = super::Files { plain: Some(dir.join("servers.json")), vault: Some(dir.join("servers.vault")), key: &key };
        files.save(&three).unwrap();
        files.set_password(MASTER).unwrap();
        std::fs::remove_file(dir.join("servers.vault")).unwrap();
        let seen = test(&dir, &files);
        let _ = std::fs::remove_dir_all(&dir);
        (seen, three)
    }

    const MASTER: &str = "Made-up-master-password-for-the-tests";

    /// Every file of `dir` with one of the servers' passwords in plain text.
    fn in_clear(dir: &std::path::Path) -> Vec<String> {
        let files = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path());
        files.filter(|p| std::fs::read(p).is_ok_and(|d| d.windows(8).any(|w| w == b"segreta-"))).map(|p| p.display().to_string()).collect()
    }

    /// `servers.vault` of `dir` opened with the master password.
    fn opened(dir: &std::path::Path) -> Option<Vec<Saved>> {
        let (_, plain) = super::vault::open(MASTER, &std::fs::read(dir.join("servers.vault")).ok()?).ok()?;
        serde_json::from_slice(&plain).ok()
    }

    /// Audit 8/12 SVR: with the key of the master password in hand and `servers.vault` gone, a save
    /// writes `servers.vault`, encrypted with that key, never `servers.json` in plain text; the key
    /// stays. It wrote the plain file and let the key go.
    #[test]
    fn a_save_without_the_encrypted_file_stays_encrypted() {
        let ((saved, plain, vault, clear, kept), three) = vault_gone("svr-save", |dir, files| {
            let saved = files.save(&[Saved { name: "uno".into(), password: "segreta-uno".into(), ..Default::default() }]).map_err(|e| e.to_string());
            (saved, dir.join("servers.json").exists(), opened(dir), in_clear(dir), files.key.lock().unwrap().is_some())
        });
        assert_eq!(saved, Ok(()));
        assert!(!plain, "written in plain text");
        assert_eq!(vault.map(|v| v.len()), Some(1), "not written encrypted with the master password");
        assert!(clear.is_empty(), "passwords in clear in {clear:?}");
        assert!(kept, "the key let go");
        assert_eq!(three.len(), 3);
    }

    /// Audit 8/12 SVR: in the same case the first reading of the servers gives the three this window
    /// remembers, not an empty list, and writes `servers.vault` again at once (so the server manager
    /// says the master password is on); a save after it keeps the three and adds the new one.
    #[test]
    fn the_encrypted_file_written_again_at_the_first_reading() {
        let new = Saved { name: "quattro".into(), scheme: "sftp".into(), host: "quattro.invalid".into(), ..Default::default() };
        let ((read, encrypted, clear, said, saved, after, plain), three) = vault_gone("svr-read", |dir, files| {
            let read = files.load_now().map_err(|e| e.to_string());
            let (encrypted, clear) = (files.encrypted(), in_clear(dir));
            let to_say = |files: &super::Files| files.key.lock().unwrap().as_mut().is_some_and(|u| std::mem::take(&mut u.rewritten));
            // Said once: a second reading finds the file there.
            let first = to_say(files);
            let again = files.load_now().is_ok() && to_say(files);
            let said = (first, again);
            let mut four = read.clone().unwrap_or_default();
            four.push(new.clone());
            let saved = files.save(&four).map_err(|e| e.to_string());
            (read, encrypted, clear, said, saved, opened(dir), dir.join("servers.json").exists())
        });
        assert_eq!(read, Ok(three.clone()), "not the servers this window remembered");
        assert!(encrypted, "servers.vault not written again");
        assert!(clear.is_empty(), "passwords in clear in {clear:?}");
        assert_eq!(said, (true, false), "(to say after the first reading, after the second)");
        assert_eq!(saved, Ok(()));
        let mut four = three;
        four.push(new);
        assert_eq!(after, Some(four));
        assert!(!plain, "written in plain text");
    }

    /// Audit 8/12 SVR, the right case that stays: the master password removed in another window
    /// (`servers.json` there, `servers.vault` gone): this window writes in plain text, as that
    /// window chose, and lets its key go; nothing is written encrypted again.
    #[test]
    fn removed_in_another_window_stays_plain() {
        let other = Saved { name: "altro".into(), scheme: "ftp".into(), host: "altro.invalid".into(), ..Default::default() };
        let ((read, saved, vault, plain, kept), _) = vault_gone("svr-removed", |dir, files| {
            // What the other window's `remove_password` wrote first, before removing servers.vault.
            std::fs::write(dir.join("servers.json"), serde_json::to_vec_pretty(std::slice::from_ref(&other)).unwrap()).unwrap();
            let read = files.load_now().map_err(|e| e.to_string());
            let saved = files.save(&[]).map_err(|e| e.to_string());
            (read, saved, dir.join("servers.vault").exists(), std::fs::read(dir.join("servers.json")).ok(), files.key.lock().unwrap().is_some())
        });
        assert_eq!(read, Ok(vec![other]), "not the plain file the other window wrote");
        assert_eq!(saved, Ok(()));
        assert!(!vault, "written encrypted again over a master password removed elsewhere");
        assert_eq!(plain.as_deref(), Some(&b"[]"[..]));
        assert!(!kept, "the key kept");
    }

    #[test]
    fn kept_from_open_location() {
        let home = Saved { name: "Home".into(), scheme: "sftp".into(), host: "nas.lan".into(), port: Some(2222), user: "me".into(), password: "old".into(), key_file: "~/.ssh/id".into(), ..Default::default() };
        let photos = Saved { name: "Photos".into(), folder: "/srv/photos".into(), ..home.clone() };
        let typed = |folder: &str, password: &str| Saved { name: "nas.lan".into(), folder: folder.into(), password: password.into(), key_file: String::new(), ..home.clone() };
        // The same login in a folder of "Photos": that one gets the password, nothing else changes.
        let mut list = vec![home.clone(), photos.clone()];
        assert_eq!(super::keep(&mut list, typed("/srv/photos/2026/", " new ")), super::Kept::Updated(1));
        assert_eq!(list, vec![home.clone(), Saved { password: " new ".into(), ..photos.clone() }]);
        // Elsewhere on the server: the first one, its folder and key kept.
        assert_eq!(super::keep(&mut list, typed("/tmp/", "pw")), super::Kept::Updated(0));
        assert_eq!(list[0], Saved { password: "pw".into(), ..home.clone() });
        // The same password, or none: nothing to write.
        assert_eq!(super::keep(&mut list, typed("/", "pw")), super::Kept::Same);
        assert_eq!(super::keep(&mut list, typed("/", "")), super::Kept::Same);
        assert_eq!(list[0].password, "pw");
        // Another user, port or protocol: a new server at the end, as typed.
        for other in [Saved { user: "you".into(), ..typed("/", "x") }, Saved { port: None, ..typed("/", "x") }, Saved { scheme: "ftp".into(), ..typed("/", "x") }] {
            let mut list = vec![home.clone()];
            assert_eq!(super::keep(&mut list, other.clone()), super::Kept::Added);
            assert_eq!(list, vec![home.clone(), other]);
        }
    }

    #[test]
    fn missing_fields_are_empty() {
        let s: Vec<Saved> = serde_json::from_str(r#"[{"name": "NAS", "scheme": "ftp", "host": "nas.lan"}]"#).unwrap();
        assert_eq!((s[0].port, s[0].password.as_str()), (None, ""));
    }

    /// Audit 8/12 R2.4: a save of the servers that fails while the temporary file is written (a
    /// full disk: `/dev/full` behind its name) leaves no temporary file in the folder.
    #[cfg(target_os = "linux")]
    #[test]
    fn audit_8_12_r2_4_failed_write_leaves_no_temporary_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-servers-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("servers.json");
        let tmp = path.with_extension(format!("{}.tmp", crate::other_windows::id()));
        std::os::unix::fs::symlink("/dev/full", &tmp).unwrap();
        let r = super::write_safely(&path, b"[]", |_| true);
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.is_err(), "the full disk said so");
        assert!(left.is_empty(), "left in the folder: {left:?}");
    }
}
