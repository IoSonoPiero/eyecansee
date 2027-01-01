//! Updates from the GitHub releases: at startup (if enabled in Options) the latest release is
//! asked for in the background; a newer one is downloaded, checked against the SHA-256 GitHub
//! publishes for it, and installed when the user clicks "Install and restart".
//! Only copies that can replace themselves: the Windows installer and zip, the AppImage. The RPM
//! is updated by the system (`RPM`: dnf, or rpm-ostree on Fedora Atomic), the Store and Flatpak
//! copies by their own (`packaged`), the copy installed by Scoop by `scoop update` (`scoop`),
//! development builds (in `target`) never. The Store copy asks the Store whether it has a newer
//! version and offers its page (`Kind::Store`).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::download_fault as dl;
use crate::fault::said;

pub(crate) mod at_close;
#[cfg(windows)]
pub(crate) mod running;

const LATEST: &str = "https://api.github.com/repos/IoSonoPiero/eyecansee/releases/latest";

/// minisign public keys whose signatures an update must carry (`tools/sign-release.sh` signs the
/// release files on the developer's PC; the private key never goes to GitHub). To rotate the key, one
/// release accepts both the old and the new one.
pub(crate) const PUBLIC_KEYS: &[&str] = &["RWRgiMFmEPRN5JASovMqT3NdY1Ui/mhebEzDTdsmKDiXno3K/9B4/biD"];

/// How this copy was installed.
#[derive(Debug, Clone)]
pub enum Kind {
    /// Windows, Inno Setup: the new installer runs in the same mode (per user or for all), with only
    /// its progress window (`/SILENT`), which on a slow PC shows that something happens; it asks only
    /// for an EyeCanSee opened meanwhile to be closed, or when something goes wrong.
    Installer { all_users: bool },
    /// Windows zip: the files of the new zip replace the ones next to the exe.
    Zip,
    /// Linux AppImage at this path (`$APPIMAGE`): the new file takes its place.
    AppImage(PathBuf),
    /// Windows, from the Microsoft Store: the Store is asked for a newer version, and the button
    /// opens EyeCanSee's page there, where it is installed.
    #[cfg(windows)]
    Store,
}

/// EyeCanSee's page in the Microsoft Store app.
#[cfg(windows)]
const STORE_PAGE: &str = "ms-windows-store://pdp/?productid=9PK1598MXLBK";

/// Running from an MSIX package (the Microsoft Store): its folder is read-only and the Store
/// updates it.
#[cfg(windows)]
pub fn packaged() -> bool {
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    const APPMODEL_ERROR_NO_PACKAGE: u32 = 15700;
    let mut len = 0;
    // SAFETY: a null buffer with length 0 only asks for the length (ERROR_INSUFFICIENT_BUFFER in a package).
    unsafe { GetCurrentPackageFullName(&mut len, std::ptr::null_mut()) != APPMODEL_ERROR_NO_PACKAGE }
}

/// Running as a Flatpak: flatpak updates it (`flatpak update`, GNOME Software, Discover).
#[cfg(not(windows))]
pub fn packaged() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}

/// Built for the Fedora package: `eyecansee.spec` builds with the `rpm` feature, so the RPM of COPR
/// is known for sure. A test on the path (/usr/bin) would also take a copy built from the sources
/// and installed there by hand, which nothing updates.
pub const RPM: bool = cfg!(feature = "rpm");

/// Updated by the system, never by EyeCanSee: the Flatpak, the Fedora package and the copy
/// installed by Scoop. Their option "Check for updates at startup" would do nothing and is hidden;
/// the Store copy keeps it, as it asks the Store.
pub fn by_system() -> bool {
    RPM || (!cfg!(windows) && packaged()) || scoop()
}

/// The files Scoop writes in the folder of each version it installs, to tell how it installed it:
/// `scoop-install.json`, `install.json` in its older versions (`save_install_info`). A zip unpacked
/// by hand has neither.
const SCOOP_FILES: &[&str] = &["scoop-install.json", "install.json"];

/// Whether the copy in the folder `dir` was installed by Scoop (SCP1).
fn scoop_folder(dir: &Path) -> bool {
    SCOOP_FILES.iter().any(|name| dir.join(name).is_file())
}

/// This copy was installed by Scoop (Windows): Scoop updates it (`scoop update eyecansee`), in a
/// folder of the new version. Updated by EyeCanSee, the new files went into the folder of the old
/// one, and Scoop still believed it had that. Looked for once: the Options ask at every frame.
pub fn scoop() -> bool {
    static SCOOP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SCOOP.get_or_init(|| cfg!(windows) && std::env::current_exe().ok().is_some_and(|exe| exe.parent().is_some_and(scoop_folder)))
}

/// What Help > Check for updates says in a copy that EyeCanSee does not update (Fluent id).
pub fn not_updated_note() -> &'static str {
    // Fedora Atomic (Silverblue, Kinoite…) boots from an ostree deployment, which leaves this file:
    // the RPM is layered on it with rpm-ostree, and dnf cannot install there.
    let ostree = RPM && Path::new("/run/ostree-booted").exists();
    not_updated_id(!cfg!(windows) && packaged(), scoop(), RPM, ostree)
}

fn not_updated_id(flatpak: bool, scoop: bool, rpm: bool, ostree: bool) -> &'static str {
    match (flatpak, scoop, rpm, ostree) {
        (true, ..) => "update-flatpak",
        (false, true, ..) => "update-scoop",
        (false, false, true, true) => "update-rpm-ostree",
        (false, false, true, false) => "update-rpm",
        (false, false, false, _) => "update-unavailable",
    }
}

/// The AppImage this copy runs from (`$APPIMAGE`, `$APPDIR` and the executable). `APPDIR` with
/// its links resolved, as `current_exe` is (`/proc/self/exe`).
pub(crate) fn appimage() -> Option<PathBuf> {
    let appdir = std::env::var_os("APPDIR").map(|d| std::fs::canonicalize(&d).map_or(d, PathBuf::into_os_string));
    appimage_of(std::env::current_exe().ok().as_deref(), std::env::var_os("APPIMAGE"), appdir)
}

/// `appimage`, from what it reads: the file the runtime of an AppImage names, believed only when
/// this executable runs from inside its mount (`APPDIR`). A program started by another AppImage
/// inherits both variables: a copy built from source took that AppImage for its own, and the
/// update would have replaced it (audit C.2).
fn appimage_of(exe: Option<&Path>, appimage: Option<std::ffi::OsString>, appdir: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let inside = exe.zip(appdir).is_some_and(|(exe, dir)| exe.starts_with(dir));
    appimage.filter(|_| inside).map(PathBuf::from)
}

/// A Windows folder as text to compare: Windows tells no capitals apart, takes `/` for `\`, and
/// the installer writes its folder with a `\` at the end.
fn folder(path: &str) -> String {
    path.to_lowercase().replace('/', "\\").trim_end_matches('\\').to_owned()
}

/// Whether the installer put the copy in the folder `dir` for all users. The installer lets one
/// choose the folder, so the folder alone does not tell: the mode is the one of the installer's
/// key that names `dir`, for all users (`machine`) or for this user (`user`, see
/// `install_locations`). With `/CURRENTUSER` a copy for all users in `C:\EyeCanSee` stayed as it
/// was, and the update made a second copy for the user (DC1, 4/12/2026). With no key for this
/// folder, as before: for all users under `%ProgramFiles%`.
fn all_users(dir: &str, program_files: Option<&str>, machine: Option<&str>, user: Option<&str>) -> bool {
    let dir = folder(dir);
    let here = |location: Option<&str>| location.is_some_and(|l| folder(l) == dir);
    if here(machine) || here(user) {
        return here(machine);
    }
    program_files.map(folder).is_some_and(|p| dir.strip_prefix(&p).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\')))
}

/// Inno Setup's uninstall key of EyeCanSee, from the `AppId` of `tools/eyecansee.iss`: under
/// `HKEY_LOCAL_MACHINE` for a copy installed for all users, under `HKEY_CURRENT_USER` for one of
/// this user. The installer has always been a 64-bit one: nothing to look for in the 32-bit keys.
#[cfg(any(windows, test))]
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{26C8D984-C1DA-4C83-BE57-0DACFF7F2232}_is1";

/// The folder the installer wrote down (`InstallLocation` of its uninstall key) for the copy of
/// all users and for the one of this user.
#[cfg(windows)]
fn install_locations() -> (Option<String>, Option<String>) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let location = |root| registry_text(root, UNINSTALL_KEY, "InstallLocation");
    (location(HKEY_LOCAL_MACHINE), location(HKEY_CURRENT_USER))
}

/// Off Windows there is no installer: `Kind::detect` returns before it asks.
#[cfg(not(windows))]
fn install_locations() -> (Option<String>, Option<String>) {
    (None, None)
}

/// The text (`REG_SZ`) of `value` in the key `path` of `root`; `None` when it is missing, is not
/// text or is longer than 1023 characters.
#[cfg(windows)]
fn registry_text(root: windows_sys::Win32::System::Registry::HKEY, path: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, value) = (wide(path), wide(value));
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: both names end with a NUL; `size` is the length of `text` in bytes: RegGetValueW
    // writes no more than that, and ends the text it gives with a NUL.
    let read = unsafe {
        RegGetValueW(root, path.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut size)
    };
    if read != ERROR_SUCCESS {
        return None;
    }
    let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..len]))
}

impl Kind {
    pub fn detect() -> Option<Kind> {
        // The private test copy is replaced by hand, never by a public release (`test_copy`); the
        // Fedora package by the system.
        if cfg!(feature = "test-copy") || RPM {
            return None;
        }
        // flatpak updates its own copies; the Microsoft Store too, but it is asked whether it has one.
        if packaged() {
            return Self::store();
        }
        if let Some(path) = appimage() {
            return Some(Kind::AppImage(path));
        }
        if !cfg!(windows) {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        if exe.components().any(|c| c.as_os_str() == "target") {
            return None;
        }
        Self::in_folder(exe.parent()?)
    }

    /// The kind of a Windows copy from the folder `dir` of its exe: the installer leaves its
    /// uninstaller there, the zip nothing; Scoop, which unpacks the zip, its own files (`None`:
    /// Scoop updates it).
    fn in_folder(dir: &Path) -> Option<Kind> {
        if scoop_folder(dir) {
            log!("update: installed by Scoop in {dir:?}, which updates it");
            return None;
        }
        if dir.join("unins000.exe").exists() {
            let program_files = std::env::var_os("ProgramFiles").map(|p| p.to_string_lossy().into_owned());
            let (machine, user) = install_locations();
            let all_users = all_users(&dir.to_string_lossy(), program_files.as_deref(), machine.as_deref(), user.as_deref());
            log!("update: installer in {dir:?}, key of all users {machine:?}, of this user {user:?}: all users {all_users}");
            return Some(Kind::Installer { all_users });
        }
        Some(Kind::Zip)
    }

    #[cfg(windows)]
    fn store() -> Option<Kind> {
        Some(Kind::Store)
    }

    #[cfg(not(windows))]
    fn store() -> Option<Kind> {
        None
    }

    /// End of the release file name for this kind.
    fn asset_suffix(&self) -> &'static str {
        match self {
            Kind::Installer { .. } => "-windows-x64-setup.exe",
            Kind::Zip => "-windows-x64.zip",
            Kind::AppImage(_) => "-x86_64.AppImage",
            #[cfg(windows)]
            Kind::Store => "",
        }
    }
}

/// A newer version downloaded and checked, waiting for "Install and restart".
#[derive(Debug, Clone)]
pub struct Ready {
    pub version: String,
    kind: Kind,
    file: PathBuf,
    /// The release's name of the file and its signature (`.minisig`), checked again before it
    /// is installed (`before_install`). Empty for the Store.
    name: String,
    minisig: String,
    /// Its SHA-256 in hex, as the download matched it: the helper that installs it checks it once
    /// more, just before (audit 6/12 S.8b). Empty for the Store.
    sha: String,
}

/// Automatic looks for an update after one was refused before it was installed (S8): at most one
/// until the next normal check (start, Help > Check for updates), so that a file changed again
/// each time it arrives is not downloaded and refused without end (Piero, 28/11).
static LOOKED_AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
pub(crate) static LOOKS_AGAIN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// After a refused update: whether to look for it again now.
pub fn again_after_refusal() -> bool {
    let again = !LOOKED_AGAIN.swap(true, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    if again {
        LOOKS_AGAIN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    again
}

/// A normal check (Help > Check for updates): one look again after a refusal is allowed anew.
pub fn normal_check() {
    LOOKED_AGAIN.store(false, std::sync::atomic::Ordering::Relaxed);
}

impl Ready {
    /// Whether it can still be installed: its file is there (`before_install` removes one that no
    /// longer passes its check; S8 of 28/11). The Store's has none.
    pub fn still_there(&self) -> bool {
        self.file.as_os_str().is_empty() || self.file.exists()
    }

    /// A newer version in the Microsoft Store: its button opens the Store page, nothing is installed here.
    pub fn in_store(&self) -> bool {
        #[cfg(windows)]
        return matches!(self.kind, Kind::Store);
        #[cfg(not(windows))]
        false
    }
}

/// "0.24.5" → (0, 24, 5); anything else (a suffix like "-test1") → `None`.
fn parse(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

/// No byte for this long while a file arrives: the download stops with an error. The time runs
/// from one piece to the next, never for the whole file (a component of 60 MB on a slow line takes
/// minutes); a working connection, however slow, delivers something every few seconds. 60 s is
/// twice the time allowed for the headers; the words of `download-stalled` say "a minute".
const STALL: Duration = Duration::from_secs(60);

/// The largest update accepted: about five times the largest file of a release today (the Windows
/// zip, 53 MB in 0.76.2). Beyond it the download stops instead of filling the disk.
const MAX_UPDATE: u64 = 256 << 20;

pub(crate) fn agent() -> ureq::Agent {
    agent_with(STALL)
}

/// `agent` that gives up after `stall` without a byte (`STALL`; the tests use a short one).
pub(crate) fn agent_with(stall: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(stall))
        .user_agent(concat!("EyeCanSee/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Asks GitHub for the latest release; if newer than `current`, downloads its file for `kind`,
/// counted in `downloading` meanwhile (the ✕ asks first then, `quit_jobs`). `Ok(None)` = already
/// up to date.
pub fn check(kind: Kind, current: &str, downloading: &AtomicUsize) -> Result<Option<Ready>, String> {
    #[cfg(windows)]
    if let Kind::Store = kind {
        return Ok(store_update()?.then(|| Ready { version: String::new(), kind, file: PathBuf::new(), name: String::new(), minisig: String::new(), sha: String::new() }));
    }
    check_at(LATEST, kind, current, downloading)
}

/// `check`, the latest release asked at `latest` (the tests' own server).
fn check_at(latest: &str, kind: Kind, current: &str, downloading: &AtomicUsize) -> Result<Option<Ready>, String> {
    let agent = agent();
    let text = agent.get(latest).call().and_then(|mut r| r.body_mut().read_to_string()).map_err(|e| dl::request("update", latest, &e))?;
    let release: serde_json::Value = serde_json::from_str(&text).map_err(|e| dl::other("update: the release", e))?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    let version = tag.trim_start_matches('v');
    match (parse(version), parse(current)) {
        (Some(new), Some(now)) if new > now => {}
        _ => return Ok(None),
    }
    let assets = release["assets"].as_array().map(Vec::as_slice).unwrap_or_default();
    let asset = assets
        .iter()
        .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(kind.asset_suffix())))
        .ok_or_else(|| {
            log!("update: no {} in {tag}", kind.asset_suffix());
            said("update-no-file", tag)
        })?;
    let (Some(name), Some(url)) = (asset["name"].as_str(), asset["browser_download_url"].as_str()) else {
        return Err(said("update-incomplete-file", tag));
    };
    // GitHub works the digest out itself when the file is uploaded.
    // It only catches a broken download: whoever can upload the file sets the digest too. The
    // signature is what proves the file comes from the developer.
    let sha = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).ok_or_else(|| said("update-no-sha", name))?;
    let signature = signature_url(assets, name, tag)?;
    let minisig = agent
        .get(signature)
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| dl::request("update: the signature", signature, &e))?;
    let signed = |path: &Path| {
        let mut f = std::fs::File::open(path).map_err(|e| dl::local("update", &e))?;
        verify_signature(&mut f, &minisig, name, version, PUBLIC_KEYS)
    };
    let file = match &kind {
        // Next to the AppImage, so that putting it in place is a rename on the same disk.
        Kind::AppImage(path) => path.with_extension("AppImage.new"),
        _ => std::env::temp_dir().join(name),
    };
    // The size GitHub gives for the file, if any, and never beyond `MAX_UPDATE`.
    let max = asset["size"].as_u64().unwrap_or(MAX_UPDATE).min(MAX_UPDATE);
    let counted = Counted::new(downloading);
    fetch(&agent, url, &file, sha, max, signed)?;
    drop(counted);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).map_err(|e| dl::local("update", &e))?;
    }
    // Only hex digits: the file's SHA-256 matched it (`download`).
    Ok(Some(Ready { version: version.to_string(), kind, file, name: name.to_string(), minisig, sha: sha.to_string() }))
}

/// One more in a count while it lives, one less once dropped, an error or a panic too.
struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Counted(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Whether the Microsoft Store has an update of this package. The Store does not say which version:
/// `StorePackageUpdate::Package` is the installed package, not the new one (seen with the real Store).
/// The Store answers only for a package it knows (the same name and publisher as in Partner Center).
#[cfg(windows)]
fn store_update() -> Result<bool, String> {
    use windows::Services::Store::StoreContext;
    let updates = StoreContext::GetDefault()
        .and_then(|c| c.GetAppAndOptionalStorePackageUpdatesAsync())
        .and_then(|op| op.join())
        .map_err(|e| dl::other("update: Microsoft Store", e))?;
    Ok(updates.Size().map_err(|e| dl::other("update: Microsoft Store", e))? > 0)
}

/// Opens EyeCanSee's page in the Microsoft Store app.
#[cfg(windows)]
pub fn open_store() -> Result<(), String> {
    open_uri(STORE_PAGE)
}

/// Opens an address of a Windows app (the Store, Settings) through the handler Windows registered
/// for it, as a link: `explorer <uri>` opened Documents instead. No console window. The address
/// must have no `&`, `^` or `"` for cmd (a `%` alone stays as it is: cmd expands only `%name%`).
#[cfg(windows)]
pub fn open_uri(uri: &str) -> Result<(), String> {
    if uri.contains(['&', '^', '"', '|', '<', '>']) {
        return Err(said("default-app-bad-address", uri));
    }
    uri_command(&crate::desktop_icon::system_root()?, uri).spawn().map(drop).map_err(|e| e.to_string())
}

/// `cmd` opening `uri` (`open_uri`): Windows' own, by its whole path (`desktop_icon::powershell_in`).
#[cfg(any(windows, test))]
fn uri_command(system_root: &Path, uri: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(system_root.join("System32").join("cmd.exe"));
    cmd.args(["/C", "start", "", uri]);
    no_console(&mut cmd);
    cmd
}

/// A program started without a console window.
fn no_console(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Off Windows there is no such address.
#[cfg(not(windows))]
pub fn open_uri(uri: &str) -> Result<(), String> {
    Err(said("default-app-bad-address", uri))
}

/// Download address of `<name>.minisig`: without it there is no update.
fn signature_url<'a>(assets: &'a [serde_json::Value], name: &str, tag: &str) -> Result<&'a str, String> {
    let sig = format!("{name}.minisig");
    assets
        .iter()
        .find(|a| a["name"].as_str() == Some(sig.as_str()))
        .and_then(|a| a["browser_download_url"].as_str())
        .ok_or_else(|| {
            log!("update: no {sig} in {tag}");
            said("update-no-signature", tag)
        })
}

/// Checks the minisign signature `minisig` of the file in `reader` with any of `keys`, then its
/// trusted comment (signed as well): it must name this very file and version, so that a genuine
/// signature of another file, or of an older release, cannot be passed off for this one.
fn verify_signature(reader: &mut impl Read, minisig: &str, name: &str, version: &str, keys: &[&str]) -> Result<(), String> {
    let comment = signed_comment(reader, minisig, name, keys)?;
    let expected = format!("file:{name} version:{version}");
    if comment != expected {
        log!("update: signature of {name} is for \"{comment}\", expected \"{expected}\"");
        return Err(said("update-signature-other", name));
    }
    Ok(())
}

/// Checks the minisign signature `minisig` of the file in `reader`, called `name` for the user, with
/// any of `keys`: its trusted comment, signed as well. What it says is for the caller to check.
pub(crate) fn signed_comment(reader: &mut impl Read, minisig: &str, name: &str, keys: &[&str]) -> Result<String, String> {
    use minisign_verify::{PublicKey, Signature};
    let bad = |e: minisign_verify::Error| {
        log!("update: signature of {name}: {e}");
        said("update-bad-signature", name)
    };
    let sig = Signature::decode(minisig).map_err(bad)?;
    let keys = keys.iter().map(|k| PublicKey::from_base64(k)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    // Only the key with the signature's key id starts a verifier.
    let mut verifier = keys
        .iter()
        .find_map(|k| k.verify_stream(&sig).ok())
        .ok_or_else(|| said("update-not-our-key", name))?;
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = reader.read(&mut buf).map_err(|e| dl::local("update", &e))?;
        if n == 0 {
            break;
        }
        verifier.update(&buf[..n]);
    }
    verifier.finalize().map_err(bad)?;
    Ok(sig.trusted_comment().to_string())
}

fn sha256_of(reader: &mut impl Read) -> Result<String, String> {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Ok(ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect())
}

/// The error of a download that stalled (`STALL`): the Fluent id of its words (`error_detail`).
pub(crate) const STALLED: &str = "download-stalled";

/// The error of a download (update or component) as the windows show it: ours in words
/// (`download_fault`), a refusal of the system in brief, and any other text not as it is (its raw
/// text is in the log where it was made, CAE) but as "try again later". Called at every frame:
/// nothing logged here.
pub(crate) fn error_detail(i18n: &crate::i18n::I18n, e: &str) -> String {
    i18n.told_known(e).unwrap_or_else(|| i18n.t(dl::TRY_LATER))
}

/// One download of an update at a time: the check at start and Help > Check for updates wrote
/// the same `.part` (audit 2.9).
static FETCHING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `file`, downloaded unless it is there already from an earlier start and never installed: no
/// need to fetch it again, but it is checked like a new download. A second check while one is
/// downloading waits for it, then finds its file there; in another window too (`fetch_here`).
fn fetch(agent: &ureq::Agent, url: &str, file: &Path, sha: &str, max: u64, signed: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    #[cfg(test)]
    if FETCHING.try_lock().is_err() {
        tests::WAITED.lock().unwrap().push(file.to_path_buf());
    }
    let _one = FETCHING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let lock = crate::thumbcache::cache_dir().filter(|d| std::fs::create_dir_all(d).is_ok()).map(|d| d.join("update.lock"));
    fetch_here(agent, url, file, sha, max, signed, lock.as_deref(), || log!("update: another window is downloading it: waiting"))
}

/// `fetch` in this window, holding `lock` (in the cache folder, never next to the AppImage),
/// `waiting` told first when another window holds it. Each window is a process of its own
/// (#130): two windows opened together wrote the same `.part`, and both downloads failed (audit
/// 8/12 C.2). Without `lock` (no cache folder), as before.
#[allow(clippy::too_many_arguments)]
fn fetch_here(
    agent: &ureq::Agent,
    url: &str,
    file: &Path,
    sha: &str,
    max: u64,
    signed: impl Fn(&Path) -> Result<(), String>,
    lock: Option<&Path>,
    waiting: impl FnOnce(),
) -> Result<(), String> {
    let _lock = lock.and_then(|l| crate::proc_lock::hold_noting(l, waiting));
    let cached = std::fs::File::open(file).ok().and_then(|mut f| sha256_of(&mut f).ok());
    if cached.as_deref() != Some(sha) || signed(file).is_err() {
        download(agent, url, file, sha, max, &signed)?;
    }
    Ok(())
}

/// Into a temporary name, renamed only once its SHA-256 matches and `signed` accepts it: a broken
/// or altered download never sits where it would be installed. More than `max` bytes is an error.
fn download(
    agent: &ureq::Agent,
    url: &str,
    file: &Path,
    sha: &str,
    max: u64,
    signed: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let part = file.with_extension("part");
    let r = (|| {
        let mut body = agent.get(url).call().map_err(|e| dl::request("update", url, &e))?.into_body().into_reader();
        let mut out = std::fs::File::create(&part).map_err(|e| dl::local("update", &e))?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = vec![0; 1 << 16];
        let mut total = 0u64;
        loop {
            let n = body.read(&mut buf).map_err(|e| dl::read("update", &e))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > max {
                return Err(dl::damaged("update", format_args!("larger than expected: more than {max} bytes")));
            }
            ctx.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| dl::local("update", &e))?;
        }
        let got: String = ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
        if got != sha {
            return Err(dl::damaged("update", format_args!("SHA-256 {got}, expected {sha}")));
        }
        drop(out);
        signed(&part)?;
        crate::source::rename_patient(&part, file).map_err(|e| dl::local("update", &e))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

/// The file about to be installed, checked again as when it arrived (`verify_signature`): it
/// waited in a folder other programs can write to (`%TEMP%`, next to the AppImage), maybe for
/// hours. One that no longer passes is removed: the next check downloads it again.
fn before_install(ready: &Ready, keys: &[&str]) -> Result<(), String> {
    #[cfg(windows)]
    if let Kind::Store = ready.kind {
        return Ok(());
    }
    let checked = std::fs::File::open(&ready.file)
        .map_err(|e| dl::local("update", &e))
        .and_then(|mut f| verify_signature(&mut f, &ready.minisig, &ready.name, &ready.version, keys));
    if let Err(e) = &checked {
        log!("update: {:?} not installed: {e}", ready.file);
        let _ = std::fs::remove_file(&ready.file);
    }
    checked
}

/// `before_install` at the click on the red button: a file refused is said at once, before any
/// question of the close.
pub fn check_file(ready: &Ready) -> Result<(), String> {
    before_install(ready, PUBLIC_KEYS)
}

/// Starts a helper that waits for EyeCanSee to exit, installs the new version and starts it. Only
/// with the window closing and the file just checked (`at_close::install`).
fn apply(ready: &Ready) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| dl::local("update", &e))?;
    let pid = std::process::id();
    match &ready.kind {
        Kind::AppImage(path) => {
            // The AppImage runtime leaves its mount open in EyeCanSee (fd 1023, not close-on-exec):
            // passed on to the new AppImage, it kept the old one mounted and running until the new
            // one exited. Every inherited descriptor is marked close-on-exec before the helper starts.
            #[cfg(target_os = "linux")]
            // SAFETY: only sets a flag on this process's own descriptors, closes none.
            unsafe {
                libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32);
            }
            appimage_helper(pid, &ready.file, path, &ready.sha).spawn().map(drop).map_err(|e| dl::local("update", &e))
        }
        Kind::Installer { all_users } => powershell(&installer_script(pid, &ready.file, &ready.sha, *all_users, &exe)).map_err(|e| dl::local("update", &e)),
        Kind::Zip => {
            let dir = exe.parent().ok_or_else(|| said("update-no-folder", ""))?;
            powershell(&zip_script(pid, &ready.file, &ready.sha, &ready.file.with_extension("unpacked"), dir, &exe)).map_err(|e| dl::local("update", &e))
        }
        // `Act::Update` opens the Store page instead (`in_store`).
        #[cfg(windows)]
        Kind::Store => Err(said("update-store-own", "")),
    }
}

/// The helper that puts the new AppImage `file` in place of `appimage` once the process `pid` has
/// exited, and starts it. Its SHA-256 is checked once more just before (audit 6/12 S.8b): one
/// that is no longer `sha` is removed, and the AppImage already there starts again.
fn appimage_helper(pid: u32, file: &Path, appimage: &Path, sha: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new("sh");
    cmd.args([
        "-c",
        r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; if [ "$(sha256sum < "$2" | cut -d ' ' -f 1)" = "$4" ]; then mv -f "$2" "$3" && exec "$3"; else rm -f "$2"; exec "$3"; fi"#,
        "sh",
    ]);
    cmd.arg(pid.to_string()).arg(file).arg(appimage).arg(sha);
    cmd
}

/// The PowerShell `if` that is true when the SHA-256 of `file` is still `sha` (`-eq` ignores the
/// case of the hex digits; a file gone has no hash).
fn hash_is(file: &Path, sha: &str) -> String {
    format!("((Get-FileHash -LiteralPath {} -Algorithm SHA256).Hash -eq '{sha}')", quote(file))
}

/// The PowerShell script that runs the installer `setup` once the process `pid` has exited, then
/// removes it and starts `exe`. The installer runs only if its SHA-256 is still `sha` (audit 6/12
/// S.8b): otherwise it is only removed, and the version already installed starts again. The file is
/// held open meanwhile, shared for reading only: installed for all users, Windows asks for an
/// administrator's rights for it, and a program of the same user could have put another one in its
/// place after the check (audit 0.80.0 P30b.1). Not opened, `$f` is empty: it does not run. Its messages
/// are not suppressed: with another EyeCanSee opened meanwhile (`App::install_update` stops before
/// if one is open already) it asks to close it, and an error is told.
fn installer_script(pid: u32, setup: &Path, sha: &str, all_users: bool, exe: &Path) -> String {
    let mode = if all_users { "/ALLUSERS" } else { "/CURRENTUSER" };
    format!(
        "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         $f = [IO.File]::Open({setup}, 'Open', 'Read', 'Read'); \
         if ($f -and (Get-FileHash -InputStream $f -Algorithm SHA256).Hash -eq '{sha}') {{ Start-Process -Wait -FilePath {setup} -ArgumentList '/SILENT','/NORESTART','{mode}' }}; \
         if ($f) {{ $f.Close() }}; \
         Remove-Item -LiteralPath {setup}; Start-Process -FilePath {exe}",
        setup = quote(setup),
        exe = quote(exe),
    )
}

/// The PowerShell script that puts the zip's files in `dir`, once the process `pid` has exited,
/// and starts `exe` again. The exe can stay locked for a moment after EyeCanSee has exited ("in
/// use by another process" when copying over it): renamed first, which Windows allows. On any
/// error the old one goes back, and EyeCanSee starts again in any case. Every path is taken
/// literally (in `-Path` a `[` or `]` is a wildcard: nothing copied, and no error), and the old
/// exe is removed only once the new one is there: otherwise the `catch` puts it back (audit C.1).
/// The zip is unpacked only if its SHA-256 is still `sha` (audit 6/12 S.8b).
fn zip_script(pid: u32, zip: &Path, sha: &str, unpacked: &Path, dir: &Path, exe: &Path) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         try {{ if (-not {same}) {{ throw 'the update is not the file that was checked' }}; \
         Expand-Archive -LiteralPath {zip} -DestinationPath {unpacked} -Force; \
         Move-Item -LiteralPath {exe} -Destination {old} -Force; \
         Get-ChildItem -LiteralPath {unpacked} -Force | Copy-Item -Destination {dir} -Recurse -Force; \
         if (-not (Test-Path -LiteralPath {exe} -PathType Leaf)) {{ throw 'eyecansee.exe not in the update' }}; \
         Remove-Item -LiteralPath {unpacked}, {zip} -Recurse -Force; \
         Remove-Item -LiteralPath {old} -ErrorAction SilentlyContinue }} \
         catch {{ if (-not (Test-Path -LiteralPath {exe})) {{ Move-Item -LiteralPath {old} -Destination {exe} }} }} \
         finally {{ Start-Process -FilePath {exe} }}",
        same = hash_is(zip, sha),
        zip = quote(zip),
        unpacked = quote(unpacked),
        dir = quote(dir),
        exe = quote(exe),
        old = quote(&exe.with_extension("exe.old")),
    )
}

/// What `restart` starts outside Windows: the AppImage itself, not the binary inside its mount
/// (gone once this process exits); otherwise this program, also once updated under it (audit 15/12
/// RV15, `new_window::this_program`).
#[cfg(not(windows))]
pub(crate) fn restarted() -> std::io::Result<PathBuf> {
    appimage().map_or_else(crate::new_window::this_program, Ok)
}

/// EyeCanSee started again once this process has exited (the window closing, `at_close`): after the
/// video engine is downloaded, which loaded only after a restart on Windows (2026-10-27). It opens
/// on the last folder, saved at closing.
pub fn restart() -> Result<(), String> {
    let pid = std::process::id();
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // With other windows open, a window of its own again, not handed to one of them (#130).
        let var = if crate::other_windows::alone() { String::new() } else { format!("$env:{} = '1'; ", crate::new_window::VAR) };
        powershell(&format!("{var}Wait-Process -Id {pid} -ErrorAction SilentlyContinue; Start-Process -FilePath {}", quote(&exe))).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let exe = restarted().map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        // SAFETY: only sets a flag on this process's own descriptors, closes none (see `apply`).
        unsafe {
            libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32);
        }
        // With other windows open, a window of its own again, not handed to one of them (#130).
        let mut sh = std::process::Command::new("sh");
        if !crate::other_windows::alone() {
            sh.env(crate::new_window::VAR, "1");
        }
        sh.args(["-c", r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; exec "$2""#, "sh"])
            .arg(pid.to_string())
            .arg(&exe)
            .spawn()
            .map(drop)
            .map_err(|e| e.to_string())
    }
}

/// A PowerShell literal string: in single quotes, a quote is written twice. PowerShell takes the
/// typographic quotes ‘ ’ ‚ ‛ for one too (`IsSingleQuote` in its tokenizer): a folder "D’Angelo"
/// ended the string there, and the update's script did not run (audit 2.22). Each is doubled the
/// same way, and stays as it is in the path.
fn quote(path: &Path) -> String {
    let mut quoted = String::from("'");
    for c in path.to_string_lossy().chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted.push('\'');
    quoted
}

fn powershell(script: &str) -> std::io::Result<()> {
    let root = crate::desktop_icon::system_root().map_err(std::io::Error::other)?;
    powershell_command(&root, script).spawn().map(drop)
}

/// PowerShell on `script`, without a console window: Windows' own (`powershell_in`).
fn powershell_command(system_root: &Path, script: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(crate::desktop_icon::powershell_in(system_root));
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    no_console(&mut cmd);
    cmd
}

#[cfg(test)]
mod killed;
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The download of an update is counted while it runs, for the ✕ to ask (`quit_jobs`), and
    /// no longer once it has ended (an error too, its `?` dropping the count) or panicked.
    #[test]
    fn a_download_counted_while_it_runs() {
        let n = AtomicUsize::new(0);
        let counted = Counted::new(&n);
        assert_eq!(n.load(Ordering::Relaxed), 1);
        drop(counted);
        assert_eq!(n.load(Ordering::Relaxed), 0);
        let _ = std::panic::catch_unwind(|| {
            let _counted = Counted::new(&n);
            panic!("made up");
        });
        assert_eq!(n.load(Ordering::Relaxed), 0, "still counted after a panic");
    }

    /// The download that `check` starts is counted while it runs (LL3, LL4), and no longer once it has
    /// ended (here in an error: the signature, made up, is not one). A release made up for the test,
    /// served on 127.0.0.1; its file held half way by its server until the count is looked at.
    #[test]
    fn a_download_counted_while_check_runs_it() {
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sha = sha256_of(&mut &body[..]).unwrap();
        let dir = scratch("counted");
        let name = "EyeCanSee-99.0.0-x86_64.AppImage";
        let (open, gate) = std::sync::mpsc::channel();
        let file_url = serve_gated(body.clone(), 1000, gate);
        let sig_url = serve_once(b"not a signature".to_vec(), 15, Duration::ZERO);
        let release = serde_json::json!({ "tag_name": "v99.0.0", "assets": [
            { "name": name, "browser_download_url": file_url, "digest": format!("sha256:{sha}"), "size": body.len() },
            { "name": format!("{name}.minisig"), "browser_download_url": sig_url },
        ] });
        let release = release.to_string().into_bytes();
        let latest = serve_once(release.clone(), release.len(), Duration::ZERO);
        let appimage = dir.join("EyeCanSee.AppImage");
        let part = appimage.with_extension("AppImage.new").with_extension("part");
        let downloading: &'static AtomicUsize = Box::leak(Box::new(AtomicUsize::new(0)));
        let kind = Kind::AppImage(appimage);
        let checked = std::thread::spawn(move || check_at(&latest, kind, "0.1.0", downloading));
        let wait = crate::test_wait::Wait::new();
        while !std::fs::metadata(&part).is_ok_and(|m| m.len() > 0) {
            wait.check(|| "the download started".into());
            assert!(!checked.is_finished(), "the download did not start");
            std::thread::sleep(Duration::from_millis(5));
        }
        let while_it_runs = downloading.load(Ordering::Relaxed);
        open.send(()).unwrap();
        let checked = checked.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(while_it_runs, 1, "not counted while it runs");
        assert!(checked.is_err(), "the made-up signature passed");
        assert_eq!(downloading.load(Ordering::Relaxed), 0, "still counted once ended");
    }

    /// SCP1: a copy installed by Scoop is a zip that Scoop unpacked in a folder of its own for each
    /// version, where it writes how it installed it. EyeCanSee updated it by itself: the new files
    /// went into the folder of the old version, and Scoop still believed it had that one. Scoop
    /// updates it; a zip unpacked by hand still updates itself. The files are made up: empty.
    #[test]
    fn scp1_a_copy_installed_by_scoop_does_not_update_itself() {
        let base = std::env::temp_dir().join(format!("eyecansee-scp1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for (name, scoop) in [("scoop-install.json", true), ("install.json", true), ("notes.json", false)] {
            let dir = base.join(name.replace('.', "-")).join("0.78.0");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("eyecansee.exe"), b"").unwrap();
            std::fs::write(dir.join(name), b"{}").unwrap();
            let kind = Kind::in_folder(&dir);
            assert_eq!(kind.is_none(), scoop, "{name}: {kind:?}");
            if !scoop {
                assert!(matches!(kind, Some(Kind::Zip)), "{name}: {kind:?}");
            }
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// The installer's mode from the folder of the exe alone: for all users under `%ProgramFiles%`,
    /// whatever the capitals and the `\` at the end; not in a folder whose name only begins like it.
    #[test]
    fn installed_for_all_users_under_program_files() {
        let pf = Some(r"C:\Program Files");
        assert!(all_users(r"C:\Program Files\EyeCanSee", pf, None, None));
        assert!(all_users(r"c:\program files\EyeCanSee\", Some(r"C:\Program Files\"), None, None));
        assert!(all_users("C:/Program Files/EyeCanSee", pf, None, None));
        assert!(!all_users(r"C:\Program Files2\EyeCanSee", pf, None, None));
        assert!(!all_users(r"C:\Users\me\AppData\Local\Programs\EyeCanSee", pf, None, None));
        assert!(!all_users(r"C:\Program Files\EyeCanSee", None, None, None));
    }

    /// DC1: the installer lets one choose the folder, so a copy for all users is not always under
    /// `%ProgramFiles%`. The mode is the one of the installer's key that names the folder of the
    /// exe: updated in the other mode, this copy stayed as it was and a second one was made.
    #[test]
    fn dc1_installed_for_all_users_in_a_chosen_folder() {
        let pf = Some(r"C:\Program Files");
        let local = r"C:\Users\me\AppData\Local\Programs\EyeCanSee\";
        // For all users in a folder of one's own, as the installer writes it (a `\` at the end).
        assert!(all_users(r"C:\EyeCanSee", pf, Some(r"C:\EyeCanSee\"), None));
        assert!(all_users(r"c:\eyecansee", pf, Some(r"C:\EyeCanSee"), None));
        // A PC the old rule already left with two copies: each is updated in its own mode.
        assert!(all_users(r"C:\EyeCanSee", pf, Some(r"C:\EyeCanSee\"), Some(local)));
        assert!(!all_users(local, pf, Some(r"C:\EyeCanSee\"), Some(local)));
        // For this user in a folder under `%ProgramFiles%` he can write to: no administrator asked.
        assert!(!all_users(r"C:\Program Files\Mine\EyeCanSee", pf, None, Some(r"C:\Program Files\Mine\EyeCanSee\")));
        // Both keys name the folder (installed twice there): for all users.
        assert!(all_users(r"D:\Apps\EyeCanSee", pf, Some(r"D:\Apps\EyeCanSee\"), Some(r"D:\Apps\EyeCanSee\")));
        // No key names the folder (a copy moved by hand, a key that cannot be read): as before.
        assert!(!all_users(r"D:\Moved\EyeCanSee", pf, Some(r"C:\EyeCanSee\"), Some(local)));
        assert!(all_users(r"C:\Program Files\EyeCanSee", pf, Some(""), Some(local)));
    }

    /// The key read is the one the installer writes: its `AppId` (where `{{` stands for `{`), then `_is1`.
    #[test]
    fn uninstall_key_of_the_installer() {
        let iss = include_str!("../tools/eyecansee.iss");
        let id = iss.lines().find_map(|l| l.strip_prefix("AppId={")).expect("AppId");
        assert_eq!(UNINSTALL_KEY.rsplit('\\').next(), Some(format!("{id}_is1").as_str()));
    }

    /// The registry read as text, on a value every Windows has: `ProgramFilesDir` is `%ProgramFiles%`.
    #[cfg(windows)]
    #[test]
    fn registry_text_read() {
        use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let key = r"Software\Microsoft\Windows\CurrentVersion";
        let dir = registry_text(HKEY_LOCAL_MACHINE, key, "ProgramFilesDir").expect("ProgramFilesDir");
        assert_eq!(folder(&dir), folder(&std::env::var("ProgramFiles").unwrap()));
        assert_eq!(registry_text(HKEY_LOCAL_MACHINE, key, "EyeCanSee has no such value"), None);
        assert_eq!(registry_text(HKEY_LOCAL_MACHINE, r"Software\EyeCanSee has no such key", "ProgramFilesDir"), None);
    }

    #[test]
    fn versions_and_hash() {
        assert_eq!(parse("0.24.5"), Some((0, 24, 5)));
        assert!(parse("0.25.0") > parse("0.24.10"));
        assert_eq!(parse("0.21.0-test3"), None);
        assert_eq!(parse("1.2"), None);
        assert_eq!(
            sha256_of(&mut &b"abc"[..]).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(quote(Path::new(r"C:\Users\O'Neil\a.exe")), r"'C:\Users\O''Neil\a.exe'");
    }

    /// A PowerShell single-quoted string at the start of `s`, read as PowerShell reads it: it
    /// opens and closes with any of ' ‘ ’ ‚ ‛, and two of them in a row inside it stand for the first
    /// one (its tokenizer, `IsSingleQuote`). The text, and what follows the closing quote.
    fn ps_literal(s: &str) -> Option<(String, &str)> {
        let quote = |c: char| matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}');
        let mut chars = s.char_indices().peekable();
        if !chars.next().is_some_and(|(_, c)| quote(c)) {
            return None;
        }
        let mut text = String::new();
        while let Some((i, c)) = chars.next() {
            if !quote(c) {
                text.push(c);
            } else if chars.peek().is_some_and(|(_, n)| quote(*n)) {
                text.push(c);
                chars.next();
            } else {
                return Some((text, &s[i + c.len_utf8()..]));
            }
        }
        None
    }

    /// Audit 2.22: a folder with a typographic apostrophe (’, as Word and phones write it) in the
    /// path of the exe or of the download. PowerShell ends a single-quoted string at any of four
    /// quote characters besides ': the path was cut there, the rest of it read as commands, and
    /// the script of the update did not run (EyeCanSee closed, nothing installed, not started
    /// again). The path must come back whole from its literal, with nothing after it.
    #[test]
    fn quoted_paths_with_typographic_apostrophes() {
        for path in [r"C:\Users\O'Neil\a.exe", r"C:\Users\D’Angelo\AppData\Local\EyeCanSee\eyecansee.exe", r"D:\‘Foto’\‚x‛\''’’\a.zip"] {
            let quoted = quote(Path::new(path));
            assert_eq!(ps_literal(&quoted), Some((path.to_string(), "")), "{quoted}");
        }
    }

    /// Audit 2.22 (#338) with PowerShell itself: a script made as the update's (`quote`, `-Command`)
    /// copies a file in a folder with ’ and ‘ in its name. Run on Windows 11: `--ignored
    /// quoted_paths_run_in_powershell_live`.
    #[cfg(windows)]
    #[test]
    #[ignore = "runs PowerShell"]
    fn quoted_paths_run_in_powershell_live() {
        let dir = std::env::temp_dir().join(format!("eyecansee-2-22-{}", std::process::id())).join("D’Angelo ‘foto’");
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("a.txt"), dir.join("b.txt"));
        std::fs::write(&from, "2.22").unwrap();
        let script = format!("$ErrorActionPreference = 'Stop'; Copy-Item -LiteralPath {} -Destination {}", quote(&from), quote(&to));
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().unwrap();
        let copied = std::fs::read_to_string(&to).ok();
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        assert!(out.status.success(), "{script}\n{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(copied.as_deref(), Some("2.22"), "{script}");
    }

    /// Audit C.1 (#338): the zip's script takes every path literally (a `[` or `]` in `-Path` is a
    /// wildcard: nothing copied, and no error), and removes the old exe only once the new one is
    /// there; otherwise it throws, and the `catch` puts the old one back.
    #[test]
    fn zip_script_keeps_an_exe_in_the_folder() {
        let (zip, unpacked) = (Path::new(r"D:\Temp [x]\EyeCanSee.zip"), Path::new(r"D:\Temp [x]\EyeCanSee.unpacked"));
        let (dir, exe) = (Path::new(r"C:\Apps\EyeCanSee [1]"), Path::new(r"C:\Apps\EyeCanSee [1]\eyecansee.exe"));
        let s = zip_script(7, zip, "ab12", unpacked, dir, exe);
        assert!(!s.contains(" -Path ") && !s.contains("Join-Path"), "{s}");
        let (body, catch) = s.split_once("catch").unwrap();
        let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("not in the try: {what}\n{s}"));
        let copy = at(&format!("Get-ChildItem -LiteralPath {} -Force | Copy-Item -Destination {} -Recurse -Force;", quote(unpacked), quote(dir)));
        let check = at(&format!("if (-not (Test-Path -LiteralPath {} -PathType Leaf)) {{ throw", quote(exe)));
        let old = quote(Path::new(r"C:\Apps\EyeCanSee [1]\eyecansee.exe.old"));
        let remove = at(&format!("Remove-Item -LiteralPath {old}"));
        assert!(copy < check && check < remove, "{s}");
        assert!(catch.contains(&format!("Move-Item -LiteralPath {old} -Destination {}", quote(exe))), "{s}");
    }

    /// Audit 6/12 S.8b: the installer runs, and the zip is unpacked, only if the file's SHA-256 is
    /// still the one checked; the installer is removed and the installed version starts in any case.
    #[test]
    fn s8b_scripts_check_the_file_again() {
        let (setup, exe) = (Path::new(r"C:\Temp\EyeCanSee-9.9.9-setup.exe"), Path::new(r"C:\Apps\EyeCanSee\eyecansee.exe"));
        let s = installer_script(7, setup, "ab12", true, exe);
        // Audit 0.80.0 P30b.1: the file held open from before its SHA-256 is read until the installer
        // has ended, shared for reading only, so that nothing can change, rename or delete it between
        // the two; not opened (another program writes in it), it does not run.
        let mut rest = &s[..];
        for part in [
            "Wait-Process".to_string(),
            format!("$f = [IO.File]::Open({}, 'Open', 'Read', 'Read');", quote(setup)),
            format!("if ($f -and (Get-FileHash -InputStream $f -Algorithm SHA256).Hash -eq 'ab12') {{ Start-Process -Wait -FilePath {} ", quote(setup)),
            "if ($f) { $f.Close() };".to_string(),
            format!("Remove-Item -LiteralPath {}", quote(setup)),
        ] {
            let at = rest.find(&part).unwrap_or_else(|| panic!("not where it belongs: {part}\n{s}"));
            rest = &rest[at + part.len()..];
        }
        assert!(s.ends_with(&format!("Start-Process -FilePath {}", quote(exe))) && s.contains("'/ALLUSERS' }"), "{s}");
        let zip = Path::new(r"C:\Temp\EyeCanSee.zip");
        let z = zip_script(7, zip, "ab12", &zip.with_extension("unpacked"), Path::new(r"C:\Apps\EyeCanSee"), exe);
        let check = z.find(&format!("try {{ if (-not ((Get-FileHash -LiteralPath {} -Algorithm SHA256).Hash -eq 'ab12')) {{ throw", quote(zip)));
        assert!(check.is_some_and(|c| c < z.find("Expand-Archive").unwrap()), "{z}");
    }

    /// Audit 0.80.0 P30.d5: the helper of an update is Windows' own PowerShell, by its whole path,
    /// not the first `powershell` found.
    #[test]
    fn p30_d5_the_helper_is_the_powershell_of_windows() {
        let root = Path::new("C:/Windows");
        let cmd = powershell_command(root, "made up");
        let program = Path::new(cmd.get_program());
        assert!(program.starts_with(root.join("System32")) && program.ends_with("powershell.exe"), "{program:?}");
        assert_eq!(cmd.get_args().last(), Some("made up".as_ref()));
        // Audit 30/12 E.27: cmd, for an address of a Windows app, and Explorer, for a folder, too.
        let cmd = uri_command(root, "ms-settings:made-up");
        assert_eq!(Path::new(cmd.get_program()), root.join("System32").join("cmd.exe"));
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["/C", "start", "", "ms-settings:made-up"]);
        assert_eq!(crate::desktop_icon::explorer_in(root), root.join("explorer.exe"));
    }

    /// An EyeCanSee opened after the click on the red button (a photo opened from Explorer while
    /// the update waits) is still there when the installer starts: the installer's request to
    /// close it is shown (`PrepareToInstall` in `tools/eyecansee.iss`). Suppressed, nothing was
    /// installed and the version of before started again without a word.
    #[test]
    fn the_installer_of_an_update_shows_its_messages() {
        let s = installer_script(7, Path::new(r"C:\Temp\setup.exe"), "ab12", false, Path::new(r"C:\Apps\EyeCanSee\eyecansee.exe"));
        assert!(s.contains("-ArgumentList '/SILENT','/NORESTART','/CURRENTUSER' }"), "{s}");
    }

    /// Audit 6/12 S.8b with `sh` itself: the new AppImage takes the place of the old one and starts
    /// only with the SHA-256 checked; a file changed since is removed and the old one starts.
    #[cfg(target_os = "linux")]
    #[test]
    fn s8b_appimage_helper_checks_the_file_again() {
        use std::os::unix::fs::PermissionsExt;
        let base = scratch("s8b");
        let run = |name: &str, change: bool| -> (String, bool) {
            let dir = base.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let (new, app, ran) = (dir.join("EyeCanSee.AppImage.new"), dir.join("EyeCanSee.AppImage"), dir.join("ran"));
            for (path, which) in [(&new, "new"), (&app, "old")] {
                std::fs::write(path, format!("#!/bin/sh\necho {which} > '{}'\n", ran.display())).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let sha = sha256_of(&mut std::fs::File::open(&new).unwrap()).unwrap();
            if change {
                std::fs::write(&new, "#!/bin/sh\necho changed\n").unwrap();
            }
            // An exited process for the wait.
            let mut gone = std::process::Command::new("true").spawn().unwrap();
            gone.wait().unwrap();
            let status = appimage_helper(gone.id(), &new, &app, &sha).status().unwrap();
            assert!(status.success(), "{name}: {status}");
            (std::fs::read_to_string(&ran).unwrap_or_default().trim().to_string(), new.exists())
        };
        let (same, changed) = (run("same", false), run("changed", true));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(same, ("new".to_string(), false), "the file as it was checked: in place and started");
        assert_eq!(changed, ("old".to_string(), false), "a file changed since: removed, the old AppImage started");
    }

    /// Audit C.1 with PowerShell itself, in folders with `[` and `]`: an update with the exe
    /// replaces it, one without leaves the old exe in place. Run on Windows 11: `--ignored
    /// zip_script_runs_in_powershell_live`.
    #[cfg(windows)]
    #[test]
    #[ignore = "runs PowerShell"]
    fn zip_script_runs_in_powershell_live() {
        let base = std::env::temp_dir().join(format!("eyecansee-c-1-{}", std::process::id()));
        let run = |name: &str, files: &[&str]| -> (Option<String>, bool, bool) {
            let (temp, dir) = (base.join(name).join("Temp [x]"), base.join(name).join("EyeCanSee [1]"));
            let new = temp.join("new");
            std::fs::create_dir_all(&new).unwrap();
            // A program's folder as installed: `modules\coders` is there already.
            std::fs::create_dir_all(dir.join(r"modules\coders")).unwrap();
            std::fs::write(dir.join(r"modules\coders\old.dll"), "old").unwrap();
            for f in files {
                std::fs::create_dir_all(new.join(f).parent().unwrap()).unwrap();
                std::fs::write(new.join(f), "new").unwrap();
            }
            let exe = dir.join("eyecansee.exe");
            std::fs::write(&exe, "old").unwrap();
            let zip = temp.join("EyeCanSee.zip");
            // The zip made by .NET: Compress-Archive of PowerShell 5.1 cannot take a folder named
            // with "[x]" even with -LiteralPath, so the script itself was never reached (Windows 11, 28/11).
            let pack = format!("$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::CreateFromDirectory({}, {})", quote(&new), quote(&zip));
            let out = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &pack]).output().unwrap();
            assert!(out.status.success(), "{pack}\n{}", String::from_utf8_lossy(&out.stderr));
            // An exited process for `Wait-Process`, and the script without its last start.
            let mut gone = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
            gone.wait().unwrap();
            let sha = sha256_of(&mut std::fs::File::open(&zip).unwrap()).unwrap();
            let sha = if name == "changed" { "0".repeat(64) } else { sha };
            let script = zip_script(gone.id(), &zip, &sha, &zip.with_extension("unpacked"), &dir, &exe).replace(&format!("Start-Process -FilePath {}", quote(&exe)), "");
            let out = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().unwrap();
            assert!(out.status.success(), "{script}\n{}", String::from_utf8_lossy(&out.stderr));
            let modules = dir.join(r"modules\coders\m.dll").is_file() && !dir.join(r"modules\modules").exists();
            (std::fs::read_to_string(&exe).ok(), dir.join("x.dll").is_file(), modules)
        };
        let with_exe = run("with", &["eyecansee.exe", "x.dll", r"modules\coders\m.dll"]);
        let without = run("without", &["x.dll"]);
        let changed = run("changed", &["eyecansee.exe", "x.dll"]);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(with_exe, (Some("new".to_string()), true, true), "the update with its exe, modules merged");
        assert_eq!(without.0.as_deref(), Some("old"), "an update without the exe keeps the old one");
        assert_eq!((changed.0.as_deref(), changed.1), (Some("old"), false), "audit 6/12 S.8b: a zip changed since it was checked is not unpacked");
    }

    /// Audit C.2: `APPIMAGE` names this copy only when its executable runs from inside the
    /// AppImage's mount (`APPDIR`): a program started by another AppImage inherits both.
    #[test]
    fn appimage_only_from_inside_its_mount() {
        use std::ffi::OsString;
        let (file, mount) = (Some(OsString::from("/home/u/Apps/Other.AppImage")), Some(OsString::from("/tmp/.mount_OtherAb12")));
        let at = |exe: &str, appimage: &Option<OsString>, appdir: &Option<OsString>| appimage_of(Some(Path::new(exe)), appimage.clone(), appdir.clone());
        assert_eq!(at("/tmp/.mount_OtherAb12/usr/bin/eyecansee", &file, &mount), Some(PathBuf::from("/home/u/Apps/Other.AppImage")), "inside its AppImage");
        assert_eq!(at("/usr/local/bin/eyecansee", &file, &mount), None, "built from source, started by another AppImage");
        assert_eq!(at("/tmp/.mount_OtherAb12x/usr/bin/eyecansee", &file, &mount), None, "a mount with a longer name");
        assert_eq!(at("/tmp/.mount_OtherAb12/usr/bin/eyecansee", &file, &None), None, "no APPDIR");
        assert_eq!(at("/tmp/.mount_OtherAb12/usr/bin/eyecansee", &None, &mount), None, "no APPIMAGE");
        assert_eq!(appimage_of(None, file, mount), None, "no executable");
    }

    /// Issue #69: the Fedora package says how the system updates it, rpm-ostree on Fedora Atomic.
    #[test]
    fn not_updated_notes() {
        assert_eq!(not_updated_id(true, false, false, false), "update-flatpak");
        assert_eq!(not_updated_id(false, false, true, false), "update-rpm");
        assert_eq!(not_updated_id(false, false, true, true), "update-rpm-ostree");
        assert_eq!(not_updated_id(false, false, false, false), "update-unavailable");
        assert_eq!(not_updated_id(false, true, false, false), "update-scoop");
        // Only the spec builds the RPM: its build must keep the feature, or the option comes back.
        let spec = include_str!("../eyecansee.spec");
        assert!(spec.lines().any(|l| l.starts_with("cargo build") && l.contains("--features rpm")));
    }

    // Made with minisign 0.12 and two throwaway keys without password, A and B:
    // `minisign -S -s <key> -m <file> -t "<trusted comment>"` on a file holding FILE.
    const FILE: &[u8] = b"EyeCanSee test file\n";
    const KEY_A: &str = "RWQZas4plfKtEJBZ5hmmDaJ6b3pS5e9p43SogP/4U90uWV4qNdpucEOw";
    const KEY_B: &str = "RWTctaf0T4JxFe/ws2QoOpbFdzLpTzrNikfnyhBa8vU/iFxn266hPx/b";
    const NAME: &str = "EyeCanSee-9.9.9-x86_64.AppImage";
    const SIGNED_A: &str = "untrusted comment: signature from minisign secret key
RUQZas4plfKtEJWeS1kw6KBFBh/Gk49H9gWB0cwcsoEm0GUN8n+EEMyYU5OA7jncG838TUd94dwQsPkIPyFlV1IK295wzQwaVAs=
trusted comment: file:EyeCanSee-9.9.9-x86_64.AppImage version:9.9.9
50s9rYoeF2r919oMbb3E/9ju0fuk/aw6M/UFV03+YOmecrtJIkILMboq7P3ilOrRCcLlQ7Ukn4mIijcidD9xCA==
";
    const SIGNED_B: &str = "untrusted comment: signature from minisign secret key
RUTctaf0T4JxFXtypyobDMlxP4olZ6YITt7yMA2UJFIFwjO3uEbxawI0Xi8oHLkLBFkFWkjfwiRa13Yx+uG3HbYtGSGk55q6dAw=
trusted comment: file:EyeCanSee-9.9.9-x86_64.AppImage version:9.9.9
YV6pBbYT/oRZIHaULe6Gz4knBaQYQqklKWfFMQrVOnRVXEHxKA9I3g3KJbtZBjrT+wd7oLYOJj9LXy/68nymBg==
";
    const OLDER_VERSION: &str = "untrusted comment: signature from minisign secret key
RUQZas4plfKtEJWeS1kw6KBFBh/Gk49H9gWB0cwcsoEm0GUN8n+EEMyYU5OA7jncG838TUd94dwQsPkIPyFlV1IK295wzQwaVAs=
trusted comment: file:EyeCanSee-9.9.9-x86_64.AppImage version:9.9.8
+krccYs+9AUVsctzjLDzMpzHGgo7XbeySQWuwWKvvLgS1ecaIXto5dda6jbIpkQNmcIZgl2jPc0ShdoCsXHHAQ==
";
    const OTHER_FILE: &str = "untrusted comment: signature from minisign secret key
RUQZas4plfKtEJWeS1kw6KBFBh/Gk49H9gWB0cwcsoEm0GUN8n+EEMyYU5OA7jncG838TUd94dwQsPkIPyFlV1IK295wzQwaVAs=
trusted comment: file:EyeCanSee-9.9.9-windows-x64.zip version:9.9.9
ZNx9ootxLvzxqaW3Js8GQuuaRfw38173uezh9m7748ttQQ1wAqg5dxcDI9Q+3YopKvqk/hWD2HljErLOigFmAw==
";

    fn verify(file: &[u8], minisig: &str, keys: &[&str]) -> Result<(), String> {
        verify_signature(&mut &file[..], minisig, NAME, "9.9.9", keys)
    }

    /// A file ready to install that will not pass `before_install`: a signature that is not its
    /// own (S8 of 28/11, the red button after a refused update).
    pub(crate) fn refused_ready(dir: &std::path::Path) -> Ready {
        let file = dir.join(NAME);
        std::fs::write(&file, b"another program").unwrap();
        Ready { version: "9.9.9".into(), kind: Kind::AppImage(dir.join("EyeCanSee.AppImage")), file, name: NAME.into(), minisig: SIGNED_A.into(), sha: String::new() }
    }

    /// The file waits in a folder other programs can write to, maybe for hours: it is checked
    /// again just before it is installed, and one changed since it arrived is not installed but
    /// removed.
    #[test]
    fn checked_again_before_install() {
        let dir = std::env::temp_dir().join(format!("eyecansee-before-install-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(NAME);
        std::fs::write(&file, FILE).unwrap();
        let ready = Ready { version: "9.9.9".into(), kind: Kind::AppImage(dir.join("EyeCanSee.AppImage")), file: file.clone(), name: NAME.into(), minisig: SIGNED_A.into(), sha: String::new() };
        let as_it_came = before_install(&ready, &[KEY_A]);
        std::fs::write(&file, b"another program").unwrap();
        let changed = before_install(&ready, &[KEY_A]);
        let left = file.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(as_it_came, Ok(()));
        assert!(changed.is_err() && !left, "{changed:?}, file left: {left}");
    }

    /// Audit 0.80.0 P30b.4: a download with the SHA-256 GitHub gives but signed for another file is
    /// refused before it takes its name: neither the file nor its `.part` is left. The same with its
    /// own signature is there. A made-up file and the throwaway key A, served on 127.0.0.1.
    #[test]
    fn a_right_sha_with_a_wrong_signature_leaves_nothing() {
        let dir = scratch("wrong-signature");
        let file = dir.join("EyeCanSee.AppImage.new");
        let get = |body: &[u8]| {
            let (url, sha) = (serve_once(body.to_vec(), body.len(), Duration::ZERO), sha256_of(&mut &body[..]).unwrap());
            let signed = |p: &Path| {
                assert!(!file.exists(), "in its place before its signature was checked");
                verify(&std::fs::read(p).unwrap(), SIGNED_A, &[KEY_A])
            };
            fetch_here(&agent_with(crate::test_wait::limit(60)), &url, &file, &sha, MAX_UPDATE, signed, None, || {})
        };
        let other = get(b"another program");
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        let own = get(FILE);
        let there = std::fs::read(&file).ok();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(other, Err(said("update-bad-signature", NAME)));
        assert!(left.is_empty(), "left behind: {left:?}");
        assert_eq!((own, there.as_deref()), (Ok(()), Some(FILE)));
    }

    #[test]
    fn signatures() {
        assert_eq!(verify(FILE, SIGNED_A, &[KEY_A]), Ok(()));
        // Any of the accepted keys (rotation).
        assert_eq!(verify(FILE, SIGNED_B, &[KEY_A, KEY_B]), Ok(()));
        assert!(verify(b"EyeCanSee test file!\n", SIGNED_A, &[KEY_A]).is_err());
        assert!(verify(FILE, SIGNED_B, &[KEY_A]).is_err());
        assert!(verify(FILE, OLDER_VERSION, &[KEY_A]).is_err());
        assert!(verify(FILE, OTHER_FILE, &[KEY_A]).is_err());
        assert!(verify(FILE, "", &[KEY_A]).is_err());
        // The trusted comment cannot be edited: it is signed with the file.
        assert!(verify(FILE, &SIGNED_A.replace("version:9.9.9", "version:9.9.8"), &[KEY_A]).is_err());
    }

    /// Audit 2.30 (Q30): why an update was refused reaches the user in their language, as a stall
    /// did (`error_detail`), not in English under "Impossibile controllare gli aggiornamenti:".
    #[test]
    fn q30_refused_update_said() {
        let it = crate::i18n::I18n::new("it");
        let said = |r: Result<(), String>| error_detail(&it, &r.unwrap_err());
        assert_eq!(said(verify(FILE, SIGNED_B, &[KEY_A])), format!("{NAME} non è firmato con una chiave di EyeCanSee"));
        assert_eq!(said(verify(FILE, OTHER_FILE, &[KEY_A])), format!("la firma di {NAME} è di un altro file o di un'altra versione"));
        assert_eq!(said(verify(FILE, "", &[KEY_A])), format!("la firma di {NAME} non è valida"));
        assert_eq!(said(verify(b"EyeCanSee test file!\n", SIGNED_A, &[KEY_A])), format!("la firma di {NAME} non è valida"));
        let assets = serde_json::json!([{ "name": NAME, "browser_download_url": "https://example.org/a" }]);
        let none = signature_url(assets.as_array().unwrap(), NAME, "v9.9.9").map(drop);
        assert_eq!(said(none), "la versione v9.9.9 non ha la firma di questo file");
    }

    /// Audit 2.30 on Windows (QW): an address cmd cannot take, and an update asked of the Store
    /// copy, travel as words of the program (`fault::said`), not in English.
    #[cfg(windows)]
    #[test]
    fn q30_windows_errors_said() {
        let it = crate::i18n::I18n::new("it");
        let bad = open_uri("ms-settings:a&b").unwrap_err();
        assert_eq!(bad, "default-app-bad-address\u{1}ms-settings:a&b");
        assert_eq!(error_detail(&it, &bad), "L'indirizzo non si può aprire: ms-settings:a&b");
        let store = Ready { version: "9.9.9".into(), kind: Kind::Store, file: PathBuf::new(), name: String::new(), minisig: String::new(), sha: String::new() };
        let own = apply(&store).unwrap_err();
        assert_eq!(own, "update-store-own\u{1}");
        assert_eq!(error_detail(&it, &own), "il Microsoft Store installa da sé i suoi aggiornamenti");
    }

    #[test]
    fn public_keys() {
        for k in PUBLIC_KEYS {
            minisign_verify::PublicKey::from_base64(k).unwrap();
        }
    }

    #[test]
    fn signature_asset() {
        let assets = serde_json::json!([
            { "name": NAME, "browser_download_url": "https://example.org/a" },
            { "name": "EyeCanSee-9.9.9-windows-x64.zip.minisig", "browser_download_url": "https://example.org/b" },
        ]);
        let assets = assets.as_array().unwrap();
        assert!(signature_url(assets, NAME, "v9.9.9").is_err());
        assert_eq!(signature_url(assets, "EyeCanSee-9.9.9-windows-x64.zip", "v9.9.9"), Ok("https://example.org/b"));
    }

    /// A server on 127.0.0.1 for one download: it answers the first request with the headers of a
    /// file of `body.len()` bytes and the first `sent` of them, then stays silent with the
    /// connection open for `hold`. Its address.
    pub(crate) fn serve_once(body: Vec<u8>, sent: usize, hold: Duration) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0; 4096]);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n", body.len());
            // The client may close first (an error found early): not this thread's business.
            let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body[..sent.min(body.len())]));
            std::thread::sleep(hold);
        });
        url
    }

    /// As `serve_once`, the rest of the body sent once `gate` says so (or is dropped).
    fn serve_gated(body: Vec<u8>, sent: usize, gate: std::sync::mpsc::Receiver<()>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0; 4096]);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body[..sent]));
            let _ = gate.recv();
            let _ = s.write_all(&body[sent..]);
        });
        url
    }

    /// The files whose download waited for another one of this window (`FETCHING`).
    pub(super) static WAITED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

    /// Audit 2.9 (a): two checks for updates at once (the one at start, Help > Check for updates)
    /// download the same file: the second one waits for the first, then finds its file there and
    /// checked. Before, it emptied the `.part` the first one was writing, and the first one failed.
    /// The first download is held half way by its server until the second one waits for it, or has
    /// ended.
    #[test]
    fn audit_2_9_two_downloads_of_one_update() {
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sha = sha256_of(&mut &body[..]).unwrap();
        let dir = scratch("twice");
        let file = dir.join("file.bin");
        let (open, gate) = std::sync::mpsc::channel();
        let urls = [serve_gated(body.clone(), 1000, gate), serve_once(body.clone(), body.len(), Duration::ZERO)];
        let fetching = |url: String| {
            let (file, sha, body) = (file.clone(), sha.clone(), body.clone());
            let whole = move |p: &Path| (std::fs::read(p).ok().as_deref() == Some(&body[..])).then_some(()).ok_or_else(|| "not the file".to_string());
            std::thread::spawn(move || fetch(&agent_with(crate::test_wait::limit(60)), &url, &file, &sha, MAX_UPDATE, whole))
        };
        let [first_url, second_url] = urls;
        let first = fetching(first_url);
        let part = file.with_extension("part");
        let wait = crate::test_wait::Wait::new();
        wait.until("the first download started", || std::fs::metadata(&part).is_ok_and(|m| m.len() > 0));
        // The first one may have waited too, for the download of another test.
        let waited = || WAITED.lock().unwrap().iter().filter(|f| **f == file).count();
        let before = waited();
        let second = fetching(second_url);
        wait.until("the second download waiting", || second.is_finished() || waited() > before);
        open.send(()).unwrap();
        let (first, second) = (first.join().unwrap(), second.join().unwrap());
        let got = std::fs::read(&file).ok();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((first, second), (Ok(()), Ok(())));
        assert!(got.as_deref() == Some(&body[..]), "the file is not whole");
    }

    /// A folder of its own for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Audit 8/12 C.2: two windows (two processes, `FETCHING` not shared) download the same
    /// update. The second waits for the first, which its server holds half way until then, and
    /// finds its file there: its own server is never asked, and the file is whole.
    #[test]
    fn audit_8_12_c2_two_windows_download_one_update() {
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sha = sha256_of(&mut &body[..]).unwrap();
        let dir = scratch("two-windows");
        let (file, lock) = (dir.join("file.bin"), dir.join("update.lock"));
        let (open, gate) = std::sync::mpsc::channel();
        let (sent, half) = std::sync::mpsc::channel();
        let first_url = serve_gated_told(body.clone(), 1000, gate, sent);
        // The second window's server: a listener only, asked whether anyone connected at the end.
        let second_server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let second_url = format!("http://{}/file.bin", second_server.local_addr().unwrap());
        let (waits, waiting) = std::sync::mpsc::channel();
        let window = |url: String, told: Option<std::sync::mpsc::Sender<()>>| {
            let (file, lock, sha, body) = (file.clone(), lock.clone(), sha.clone(), body.clone());
            let whole = move |p: &Path| (std::fs::read(p).ok().as_deref() == Some(&body[..])).then_some(()).ok_or_else(|| "not the file".to_string());
            std::thread::spawn(move || {
                let told = move || told.into_iter().for_each(|t| t.send(()).unwrap());
                fetch_here(&agent_with(crate::test_wait::limit(60)), &url, &file, &sha, MAX_UPDATE, whole, Some(&lock), told)
            })
        };
        let first = window(first_url, None);
        half.recv_timeout(crate::test_wait::limit(60)).expect("the first download did not start");
        let second = window(second_url, Some(waits));
        let waited = waiting.recv_timeout(crate::test_wait::limit(60));
        open.send(()).unwrap();
        let (first, second) = (first.join().unwrap(), second.join().unwrap());
        let got = std::fs::read(&file).ok();
        second_server.set_nonblocking(true).unwrap();
        let asked = second_server.accept().is_ok();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(waited.is_ok(), "the second window did not wait for the first");
        assert_eq!((first, second), (Ok(()), Ok(())));
        assert!(got.as_deref() == Some(&body[..]), "the file is not whole");
        assert!(!asked, "the second window downloaded it again");
    }

    /// As `serve_gated`, `sent` told once the first part is out.
    fn serve_gated_told(body: Vec<u8>, part: usize, gate: std::sync::mpsc::Receiver<()>, sent: std::sync::mpsc::Sender<()>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0; 4096]);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body[..part]));
            let _ = sent.send(());
            let _ = gate.recv();
            let _ = s.write_all(&body[part..]);
        });
        url
    }

    /// Audit 2.15 (a): a download whose body stops arriving, with the connection left open (a
    /// network that drops without closing it), ends with an error once no byte has come for the
    /// stall time (`STALL`, here 1 s). The server sends the headers of a file of 1 MB, 1000
    /// bytes of it, then nothing more. Another download, begun before from a server as silent, with
    /// a stall time of an hour, is still waiting then: what ended the first is its stall time, not
    /// another limit, which would have ended that one before.
    #[test]
    fn audit_2_15_stalled_body() {
        let dir = scratch("stalled");
        // The server is silent until the first of the three is dropped.
        let get = |name: &str, stall| {
            let (open, gate) = std::sync::mpsc::channel::<()>();
            let (file, url) = (dir.join(name), serve_gated(vec![7; 1_000_000], 1000, gate));
            let to = file.clone();
            (open, file, std::thread::spawn(move || download(&agent_with(stall), &url, &to, "00", MAX_UPDATE, |_| Ok(()))))
        };
        let (open, patient, waiting) = get("patient.bin", Duration::from_secs(3600));
        let wait = crate::test_wait::Wait::new();
        wait.until("the patient download begun", || std::fs::metadata(patient.with_extension("part")).is_ok_and(|m| m.len() > 0));
        let (_open, file, stalled) = get("file.bin", Duration::from_secs(1));
        let wait = crate::test_wait::Wait::new();
        wait.until("the stalled download ended", || stalled.is_finished());
        let still = !waiting.is_finished();
        let r = stalled.join().unwrap();
        let left = file.with_extension("part").exists() || file.exists();
        drop(open);
        let _ = waiting.join();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r, Err(crate::update::STALLED.into()));
        assert!(still, "ended by another limit than its stall time");
        assert!(!left, "a stalled download left a file");
    }

    /// A download larger than `max` stops there, and nothing is left; one within it is put in place.
    #[test]
    fn download_size_ceiling() {
        let body = vec![5u8; 3000];
        let sha = sha256_of(&mut &body[..]).unwrap();
        let dir = scratch("ceiling");
        let file = dir.join("file.bin");
        let url = serve_once(body.clone(), body.len(), Duration::ZERO);
        let r = download(&agent_with(crate::test_wait::limit(60)), &url, &file, &sha, 1000, |_| Ok(()));
        let left = file.with_extension("part").exists() || file.exists();
        let url = serve_once(body.clone(), body.len(), Duration::ZERO);
        let ok = download(&agent_with(crate::test_wait::limit(60)), &url, &file, &sha, 3000, |_| Ok(()));
        let got = std::fs::read(&file).ok();
        let part = file.with_extension("part").exists();
        let _ = std::fs::remove_dir_all(&dir);
        // Said in the user's language (audit 2.30, Q30), as the windows show it.
        let it = crate::i18n::I18n::new("it");
        assert_eq!(r.map_err(|e| error_detail(&it, &e)), Err("il file è arrivato rovinato.".into()));
        assert!(!left, "a download beyond the ceiling left a file");
        assert_eq!(ok, Ok(()));
        assert_eq!(got.as_deref(), Some(&body[..]));
        assert!(!part);
    }

    /// `cargo test update_live -- --ignored --nocapture`: the whole check against the real latest
    /// release, as an AppImage would do it (download, size, SHA-256, signature), in a temporary folder.
    #[test]
    #[ignore = "downloads the real latest release"]
    fn update_live() {
        let dir = scratch("live");
        let r = check(Kind::AppImage(dir.join("x.AppImage")), "0.0.1", &AtomicUsize::new(0));
        let got = std::fs::metadata(dir.join("x.AppImage.new")).map(|m| m.len());
        let left = std::fs::read_dir(&dir).unwrap().count();
        let _ = std::fs::remove_dir_all(&dir);
        println!("{r:?}, {got:?} bytes");
        assert!(r.unwrap().is_some());
        assert_eq!(left, 1);
    }
}
