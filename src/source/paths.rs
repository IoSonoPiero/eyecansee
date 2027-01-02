//! Addresses and paths: an address opened as a `Source` (local path, `file://`, `ftp://`, `ftps://`,
//! `sftp://`, `mtp://`), the folder and file in a path, names and parents, and what a path says
//! about where it is (a gvfs mount, a temporary copy made by Windows).

use std::path::{Path, PathBuf};

use opendal::{Operator, services};
use percent_encoding::percent_decode_str;
use url::Url;

use super::{ADDRESS_MISSING, BAD_NAME, Error, NETWORK_UNREACHED, Source, Store};
use crate::decode::is_media;

/// Is `path` (of a store at `root`) under a gvfs mount: `/run/user/<uid>/gvfs/`, or
/// `$XDG_RUNTIME_DIR/gvfs/`, or the `~/.gvfs/` of old versions, or a folder "gvfs" holding a mount
/// by its name ("gvfs/mtp:host=…", "gvfs/smb-share:server=…,share=…"). A folder of the user called
/// "gvfs" is an ordinary folder (audit 2.29).
pub fn in_gvfs(root: &str, path: &str) -> bool {
    let mut full = format!("{root}/{path}");
    while full.contains("//") {
        full = full.replace("//", "/");
    }
    gvfs_mount(&full, std::env::var("XDG_RUNTIME_DIR").ok().as_deref(), std::env::home_dir().as_deref())
}

/// `in_gvfs` of a whole path, with the runtime folder and the home given.
fn gvfs_mount(full: &str, runtime: Option<&str>, home: Option<&Path>) -> bool {
    let under = |dir: String| full.starts_with(&format!("{}/", dir.trim_end_matches('/')));
    let run_user = full.strip_prefix("/run/user/").and_then(|r| r.split_once('/')).is_some_and(|(uid, rest)| !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()) && rest.starts_with("gvfs/"));
    let named = full.split_once("/gvfs/").and_then(|(_, rest)| rest.split('/').next()).is_some_and(|mount| mount.split_once(':').is_some_and(|(kind, keys)| !kind.is_empty() && keys.contains('=')));
    run_user || named || runtime.is_some_and(|r| under(format!("{r}/gvfs"))) || home.is_some_and(|h| under(format!("{}/.gvfs", h.display())))
}

/// A temporary copy Windows made of a file it cannot hand over as a path, kept in its internet
/// cache: a phone photo opened with a double click in File Explorer arrives as
/// `C:\Users\<user>\AppData\Local\Microsoft\Windows\INetCache\IE\<random>\<name>[1].jpg`
/// (seen on Windows 11 with a phone in "File transfer" mode, issue #47). Saving over it would
/// change only the copy, not the file on the phone.
pub fn windows_temp_copy(path: &str) -> bool {
    path.replace('\\', "/").to_ascii_lowercase().contains("/microsoft/windows/inetcache/")
}

/// Splits a relative path into (folder, file) if the last element is an image or a video. A path
/// ending with "/" is a folder, whatever its name ("trip.png/", audit 2.29).
pub(crate) fn split(path: &str) -> (String, Option<String>) {
    let folder = path.ends_with('/');
    let path = path.trim_matches('/');
    let dir = |d: &str| if d.is_empty() { String::new() } else { format!("{d}/") };
    match path.rsplit_once('/').unwrap_or(("", path)) {
        (d, name) if is_media(name) && !folder => (dir(d), Some(path.to_string())),
        _ => (dir(path), None),
    }
}

pub(crate) fn decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// Last element of a relative path, for labels and titles.
pub fn name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// Folder containing `dir` ("" if `dir` is already the root).
pub fn parent(dir: &str) -> String {
    match dir.trim_end_matches('/').rsplit_once('/') {
        Some((p, _)) => format!("{p}/"),
        None => String::new(),
    }
}

/// The same path of this computer whoever wrote it: OpenDAL canonicalizes its root (on Windows
/// `\\?\C:\…` with long names), the folder watcher and the temp folder do not
/// (`C:\Users\RUNNER~1\…`), and a folder may be reached through a link. The folder canonicalized, the
/// name kept: the file may not exist yet.
pub(crate) fn same_form(path: &Path) -> PathBuf {
    match (path.parent().and_then(|p| p.canonicalize().ok()), path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    }
}

/// Whether a name sent by a phone or a server can become one item of a path at the destination
/// of a copy: a single item, not "." nor "..", with no "/" or "\" (a separator on Windows), no
/// drive ("C:") and no control characters. A server can send any text: "../x" written as it is
/// would land outside the folder pasted (audit 2.3).
pub fn safe_name(name: &str) -> bool {
    let drive = matches!(name.as_bytes(), [l, b':', ..] if l.is_ascii_alphabetic());
    !(name.is_empty() || name == "." || name == ".." || drive || name.chars().any(|c| c == '/' || c == '\\' || c.is_control()))
}

/// Whether Windows can write `name` as the name of a file or a folder (`safe_name` comes first):
/// none of `<>:"|?*`, no final dot or space, not a name it keeps for a device (Microsoft's "Naming
/// Files, Paths, and Namespaces"). A server or a phone allows them, Windows does not, and what it
/// writes instead is another file: "Beach 12:30.jpg" writes into a hidden stream of an empty file
/// "Beach 12", "a.jpg." becomes "a.jpg", "NUL.jpg" goes nowhere (audit 2.4). Elsewhere these names
/// are fine.
pub fn windows_name(name: &str) -> bool {
    // "NUL.txt" and "NUL.tar.gz" are NUL too.
    let base = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
    let port = |p: &str| base.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| matches!(c, '1'..='9' | '¹' | '²' | '³')));
    let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL") || port("COM") || port("LPT");
    !(device || name.ends_with(['.', ' ']) || name.contains(['<', '>', ':', '"', '|', '?', '*']))
}

/// Whether a new file named `name`, made from the name of a file of a phone or a server (Convert,
/// Resize, the audio jobs), can be written as it is in its destination: in a folder of Windows
/// (`windows`) only one item of a path (`safe_name`: "..\x.png" is a path there) that Windows
/// can write (`windows_name`: "Beach 12:30.png" would write into a hidden stream of an empty file
/// "Beach 12"), as a paste decides for the file itself (`transfer::allowed`, audit 2.4). Elsewhere
/// the name is one item ("/" cannot be in it) and is written as it is.
pub fn new_name_fits(windows: bool, name: &str) -> bool {
    !windows || (safe_name(name) && windows_name(name))
}

/// Whether a name typed for an item of a folder (Rename, New folder, the subfolder of Convert) can
/// be one: not empty, not "." nor "..", no "/" or "\"; in a folder of Windows (`windows`) also a
/// name Windows can write, as a new name of Convert (`new_name_fits`): "a:b" there would make a
/// hidden stream of a file "a", "NUL" no file at all (audit 2.4, Q9).
pub fn typed_name_fits(windows: bool, name: &str) -> bool {
    !(name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\'])) && new_name_fits(windows, name)
}

/// Whether `store` is a folder of this computer on Windows (`windows`: `cfg!(windows)`, given so
/// that a test can play Windows on Linux), where some names of a phone or a server cannot be
/// written (`new_name_fits`); a server or a phone there takes them.
pub fn windows_folder(windows: bool, store: &Store) -> bool {
    windows && matches!(store, Store::Dal(_))
}

/// The name of a server for the system and for its certificate: an IPv6 address without the "[" and
/// "]" it has in an address (audit 30/12 N49.4).
pub(crate) fn bare_host(host: &str) -> &str {
    host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host)
}

/// The base of the source `url` opens, on a server or a phone: without the password, which never
/// appears in the address bar.
pub(crate) fn server_base(url: &Url) -> Option<String> {
    let host = url.host_str().filter(|_| url.scheme() != "file")?;
    if url.scheme() == "mtp" {
        return Some(format!("mtp://{}/", decode(host)));
    }
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    if url.username().is_empty() {
        return Some(format!("{}://{host}{port}/", url.scheme()));
    }
    let with = |user: &str| format!("{}://{user}@{host}{port}/", url.scheme());
    // As it is read by a person, unless it would open another place: on FTP a "\" ends the server's
    // name, a ":" starts the password (audit 30/12 N49.1).
    let user = decode(url.username());
    let same = |u: Url| u.password().is_none() && decode(u.username()) == user && u.host_str() == Some(host) && u.port() == url.port();
    let base = with(&user);
    Some(if Url::parse(&base).is_ok_and(same) { base } else { with(url.username()) })
}

/// The path `url` holds, decoded: with what comes after "?" and "#", which in the address of a server
/// or a phone are part of a name ("Album #2", Synology's "#recycle"; audit 30/12 N49.1).
pub(crate) fn server_path(url: &Url) -> String {
    let after = |mark: char, part: Option<&str>| part.map(|p| format!("{mark}{p}")).unwrap_or_default();
    decode(&format!("{}{}{}", url.path(), after('?', url.query()), after('#', url.fragment())))
}

/// The folder of that source `url` opens.
pub(crate) fn server_folder(url: &Url) -> String {
    split(&server_path(url)).0
}

/// Accepts a local path or `file://`, `ftp://`, `ftps://`, `sftp://`, `mtp://`. The error names `arg`
/// with what may be a password covered.
pub fn open(arg: &str) -> Result<Source, Error> {
    crate::address_log::opening(arg);
    open_typed(arg).map_err(|(id, detail)| match id {
        // What the system said: covered already where it names the path (`local`).
        "error-path" | "error-source" => (id, detail),
        _ => (id, crate::address::typed_covered(&detail)),
    })
}

fn open_typed(arg: &str) -> Result<Source, Error> {
    // "C:\photos" would be read as a URL with scheme "c": one-letter schemes are paths.
    let url = Url::parse(arg).ok().filter(|u| u.scheme().len() > 1);
    let Some(url) = url else { return local(Path::new(arg)) };
    if url.scheme() == "file" {
        let path = url.to_file_path().map_err(|_| ("error-path", arg.to_string()))?;
        return local(&path);
    }

    let host = url.host_str().ok_or(("error-no-host", arg.to_string()))?;
    let base = server_base(&url).unwrap_or_default();
    let (dir, start) = split(&server_path(&url));
    if url.scheme() == "mtp" {
        let serial = decode(host);
        let op = Store::Mtp(crate::mtp::Phone::shared(&serial));
        return Ok(Source { op, base, dir, start, home: false });
    }
    // A saved server gives what the address leaves out: password and key, and only those.
    let found = crate::servers::find(arg);
    let saved = found.clone().unwrap_or_default();
    let password = url.password().map(decode).or_else(|| Some(saved.password.clone()).filter(|p| !p.is_empty()));
    if url.scheme() == "sftp" {
        let (user, port, key) = (decode(url.username()), url.port(), saved.key());
        let target = crate::sftp::Target { user, host: host.to_string(), port, password, key, saved: found.is_some() };
        let home = dir.is_empty() && start.is_none();
        return Ok(Source { op: Store::Sftp(crate::sftp::Server::shared(target)), base, dir, start, home });
    }
    if let scheme @ ("ftp" | "ftps") = url.scheme() {
        let (user, port, secure) = (decode(url.username()), url.port_or_known_default().unwrap_or(21), scheme == "ftps");
        let target = crate::ftp::Target { host: host.to_string(), port, user, password: password.unwrap_or_default(), secure };
        let home = dir.is_empty() && start.is_none();
        return Ok(Source { op: Store::Ftp(crate::ftp::Server::shared(target)), base, dir, start, home });
    }
    Err(("error-unsupported", url.scheme().to_string()))
}

fn local(path: &Path) -> Result<Source, Error> {
    let lossy = path.to_string_lossy();
    let real = path.canonicalize().map_err(|e| match e.kind() == std::io::ErrorKind::NotFound {
        true if lossy.contains(char::REPLACEMENT_CHARACTER) => (BAD_NAME, lossy.to_string()), // an argument whose name is not valid UTF-8 (`bad_name`)
        // An address typed, given on the command line or chosen that is not there: said with the
        // address, not as a file gone meanwhile (NT, 5/12); a network one as out of reach (P87).
        true => (missing(cfg!(windows), &lossy, crate::network::network_letter), lossy.to_string()),
        false => ("error-path", format!("{}: {e}", crate::address::typed_covered(&lossy))),
    })?;
    let given = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let drive_root = |letter: char| Path::new(&format!(r"{letter}:\")).canonicalize().ok().map(|p| p.to_string_lossy().into_owned());
    let (root, base, rel) = match on_letter(&given.to_string_lossy(), &real.to_string_lossy(), drive_root) {
        Some(place) => place,
        None => {
            // "/" on Linux, "\\?\C:\" on Windows.
            let root = real.ancestors().last().unwrap_or(&real);
            let rel = real.strip_prefix(root).unwrap_or(&real);
            let rel = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            let (root, base) = whole_root(&root.to_string_lossy());
            (root, base, rel)
        }
    };
    // A folder is a folder, also with the name of an image: the disk says.
    let slash = if real.is_dir() { "/" } else { "" };
    let (mut dir, mut start) = split(&format!("{}{slash}", rel.join("/")));
    // A file that is no picture nor video is a file all the same: the window opens its folder
    // (`App::opened`), and where a folder is asked for it is refused as a photo is.
    if start.is_none() && real.is_file() {
        start = Some(rel.join("/"));
        dir = parent(&dir);
    }
    let op = Operator::new(services::Fs::default().root(&root)).map_err(|e| ("error-source", e.to_string()))?;
    Ok(Source { op: Store::Dal(op), base, dir, start, home: false })
}

/// The error of an address of this computer that is not there: on Windows (`windows`) a network
/// address, `\\server\share\…` (also `\\?\UNC\…`, or typed as `//server/share`), is out of reach
/// (`NETWORK_UNREACHED`): with the network off Windows answers "not found" at once, and "check the
/// address" was said of a right one (P87, 9/12); its sentence names the address too, for a
/// folder mistyped on a share that is on. So also a path on a drive letter of the network
/// (`network_letter`, connected now or not), as its share (ZMSG; Piero, 16/12). Any other
/// address, a disk's too, `ADDRESS_MISSING`. On Linux "//server/share" is a folder of this computer.
fn missing(windows: bool, address: &str, network_letter: impl FnOnce(char) -> bool) -> &'static str {
    let address = address.replace('/', "\\");
    match windows && (crate::devices::unc_root(&address) || drive_letter(&address).is_some_and(network_letter)) {
        true => NETWORK_UNREACHED,
        false => ADDRESS_MISSING,
    }
}

/// A path given on a drive letter (`given`, made absolute) that Windows made canonical as a path
/// of a network share (`canonical`): a network drive. `Z:\foto` comes back as its share's
/// `\\?\UNC\nas\photos\foto`, and its folders were shown, titled and put in the tree as
/// `\\nas\photos\foto\` (Windows 11, 9/12). Kept on its letter: the root of the source is the drive's
/// own root made canonical (`drive_root` of the letter: `\\?\UNC\nas\photos\`, or a folder of the
/// share when the drive leads there), the base shown "Z:\", and the items of the path under it.
/// `None` for anything else, and when the path does not lead under its drive (a link out of it):
/// then shown as its share, as before.
fn on_letter(given: &str, canonical: &str, drive_root: impl FnOnce(char) -> Option<String>) -> Option<(String, String, Vec<String>)> {
    let starts = |s: &str, prefix: &str| s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix));
    let letter = drive_letter(given)?;
    if !starts(canonical, r"\\?\UNC\") {
        return None;
    }
    let root = drive_root(letter).filter(|root| starts(root, r"\\?\UNC\"))?;
    let prefix = root.trim_end_matches('\\');
    let rest = canonical.get(prefix.len()..).filter(|rest| starts(canonical, prefix) && (rest.is_empty() || rest.starts_with('\\')))?;
    let items = rest.split('\\').filter(|s| !s.is_empty()).map(String::from).collect();
    Some((root, format!(r"{letter}:\"), items))
}

/// The drive letter of a path of Windows (`Z:\foto`, `\\?\Z:\foto`), in capitals; `None` for a
/// path without one (`\\server\share`, `\\.\X:\`, `foto`).
fn drive_letter(path: &str) -> Option<char> {
    match path.strip_prefix(r"\\?\").unwrap_or(path).as_bytes() {
        [l, b':', ..] if l.is_ascii_alphabetic() => Some(l.to_ascii_uppercase() as char),
        _ => None,
    }
}

/// The root of a folder of this computer (`root`: the first item of its path made canonical,
/// "/" on Linux, "\\?\C:\" on Windows) and the base shown for it (`shown_path`). A network
/// share opened at its root comes as `\\?\UNC\nas\photos`, without the "\" at the end that a
/// share opened at one of its folders has: it gets it, so the same share has one base and its
/// folders are not shown `\\nas\photosFilm\` (Windows 11, 9/12).
// ponytail: Windows' "\\?\" prefix is hidden only in the bar; it is really needed only for paths over 260 characters
fn whole_root(root: &str) -> (String, String) {
    let root = match crate::devices::unc_root(root) && !root.ends_with('\\') {
        true => format!("{root}\\"),
        false => root.to_string(),
    };
    let base = shown_path(&root).into_owned();
    (root, base)
}

/// A path as it is shown, as Windows programs write it: without the "\\?\" Windows puts before a
/// path made canonical, a network share's "\\?\UNC\server\share\" as "\\server\share\" (the
/// operations keep the long form: it lets them reach paths over 260 characters). Shown as
/// "UNC\server\share\", a share's folders had that title and were not watched (9/12).
pub fn shown_path(path: &str) -> std::borrow::Cow<'_, str> {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => path.trim_start_matches(r"\\?\").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The new names of Convert from a phone or a server (audit 2.4): in a folder of Windows only
    /// what a paste of the file would write; elsewhere every name it makes.
    #[test]
    fn new_names_in_a_folder_of_windows() {
        for good in ["Beach 12.30.png", "Sunset (600 px).jpg", "a (2).webp", "Città.avif"] {
            assert!(new_name_fits(true, good) && new_name_fits(false, good), "{good:?}");
        }
        for bad in ["Beach 12:30.png", "NUL.png", "a.png.", "a.png ", "..\\x.png", "a\\b.png", "what?.jpg", "tab\t.png"] {
            assert!(!new_name_fits(true, bad) && new_name_fits(false, bad), "{bad:?}");
        }
    }

    /// Audit 30/12 N49.1: a folder of a server or a phone with "#" or "?" in its name opens from its
    /// address as the bar shows it: cut there, another folder opened (Synology has "#recycle").
    #[test]
    fn a_folder_with_a_hash_or_a_question_mark() {
        for base in ["sftp://me@nas.invalid/", "ftp://me@nas.invalid:2121/", "ftps://nas.invalid/", "mtp://MADEUPSERIAL/"] {
            for dir in ["Trip/Album #2/", "Trip/What?/", "#recycle/2024/", "a?b#c?d/", "Trip/Caffè 100%/"] {
                let address = crate::navigation::shown(base, dir);
                let s = open(&address).unwrap();
                assert_eq!((s.base.as_str(), s.dir.as_str(), s.start), (base, dir, None), "{address}");
                assert_eq!(server_folder(&Url::parse(&address).unwrap()), dir, "{address}");
            }
        }
        let s = open("sftp://me@nas.invalid/Trip/a#1.jpg").unwrap();
        assert_eq!((s.dir.as_str(), s.start.as_deref()), ("Trip/", Some("Trip/a#1.jpg")));
    }

    /// Audit 30/12 N49.1: a "%" with two digits after it in a folder's name, and a "\" or a ":" in the
    /// user's, are written so that the address opens the same place; any other name as it is.
    #[test]
    fn the_address_shown_opens_the_same_place() {
        for (scheme, user, written) in [("ftp", r"MADEUP\me", "MADEUP%5Cme"), ("sftp", "me:too", "me%3Atoo"), ("ftp", "me%41", "me%2541"), ("sftp", r"MADEUP\me", r"MADEUP\me"), ("sftp", "me too", "me too"), ("ftp", "me@home", "me@home")] {
            let mut u = Url::parse(&format!("{scheme}://nas.invalid/")).unwrap();
            u.set_username(&percent_encoding::utf8_percent_encode(user, percent_encoding::NON_ALPHANUMERIC).to_string()).unwrap();
            let base = server_base(&u).unwrap();
            assert_eq!(base, format!("{scheme}://{written}@nas.invalid/"));
            let read = Url::parse(&base).unwrap();
            assert_eq!((decode(read.username()).as_str(), read.host_str(), read.password()), (user, Some("nas.invalid"), None), "{base}");
            assert_eq!(server_base(&read), Some(base));
        }
        for (dir, written) in [("50%20off/", "50%2520off/"), ("a%2541/", "a%252541/"), ("100%/a%b/%zz/", "100%/a%b/%zz/"), ("100%é/", "100%é/")] {
            for base in ["sftp://me@nas.invalid/", "mtp://MADEUPSERIAL/"] {
                let address = crate::navigation::shown(base, dir);
                assert_eq!(address, format!("{base}{written}"));
                assert_eq!(open(&address).unwrap().dir, dir, "{address}");
            }
            assert_eq!(crate::navigation::shown("/", dir), format!("/{dir}"), "a folder of this computer");
        }
    }

    /// A file that is no picture nor video is told as a file, in its folder: it was told as a folder no
    /// longer there. A path that is not there stays an error.
    #[test]
    fn a_file_of_another_kind_is_a_file_in_its_folder() {
        let folder = open(env!("CARGO_MANIFEST_DIR")).unwrap();
        let file = open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
        assert_eq!(file.start, Some(format!("{}Cargo.toml", folder.dir)));
        assert_eq!((file.base, file.dir), (folder.base, folder.dir));
        assert!(open(concat!(env!("CARGO_MANIFEST_DIR"), "/made-up-and-missing.toml")).is_err());
    }

    /// Audit 30/12 A30b.1: an address with a password that cannot be read was said, and drawn, with it.
    /// Made-up users, passwords and servers.
    #[test]
    fn a_password_in_an_address_not_read_is_covered() {
        for (typed, said) in [
            ("u5er:made-up-password", "u5er:***"),
            ("u5er:made-up password@nas.invalid/a/", "u5er:***@nas.invalid/a/"),
            ("sftp:u5er:made-up-password@nas.invalid", "sftp:u5er:***@nas.invalid"),
            ("sftp://u5er:made-up-password@", "sftp://u5er:***@"),
            ("sftp://u5er:made-up@password@", "sftp://u5er:***@"),
            // Without the server after it, or with the server before it (R01.1).
            ("sftp://u5er:made-up-password", "sftp://u5er:***"),
            ("ftp://u5er@nas.invalid:made-up-password", "ftp://u5er@nas.invalid:***"),
            ("//u5er:made-up-password@nas.invalid/", "//u5er:***@nas.invalid/"),
            ("a:made-up-password@nas.invalid", "a:***@nas.invalid"),
            ("u5er:made://up-password@nas.invalid", "u5er:***@nas.invalid"),
            ("sftp:///al*b_1/c_d.jpg", "sftp:///al*b_1/c_d.jpg"),
            ("/made up/a:b@c/not there", "/made up/a:b@c/not there"),
        ] {
            let e = open(typed).err().unwrap_or_else(|| panic!("{typed} opened"));
            assert!(e.1.contains(said) && !e.1.contains("password"), "{typed}: {e:?}");
        }
    }

    /// R01.2: a relative path that is there and does not open is said with why; "***" took its place.
    /// The tests run in the folder of the sources: a path through a file of it.
    #[cfg(unix)]
    #[test]
    fn a_relative_path_not_opened_says_why() {
        let (id, detail) = open("Cargo.toml/made up").err().unwrap();
        assert_eq!(id, "error-path");
        assert!(detail.starts_with("Cargo.toml/made up: ") && crate::fault::os_code(&detail) == Some(libc::ENOTDIR), "{detail}");
    }

    /// Only a folder of this computer, on Windows, keeps out the names Windows cannot hold; a
    /// server or a phone takes them, and elsewhere a folder of this computer takes them too.
    #[test]
    fn a_folder_of_windows_is_one_of_this_computer() {
        let here = open(&std::env::temp_dir().to_string_lossy()).unwrap().op;
        let server = open("ftp://server.invalid/photos/").unwrap().op;
        assert!(windows_folder(true, &here));
        assert!(!windows_folder(false, &here) && !windows_folder(true, &server));
    }

    /// P87 (9/12): with the network off, a network address typed on Windows said "does not exist:
    /// check the address"; it is out of reach. Anything else, and every path on Linux, does not exist.
    #[test]
    fn a_network_address_not_there_is_out_of_reach() {
        for unc in [r"\\nas-prova\foto\Film", r"\\nas-prova\foto", r"\\?\UNC\nas-prova\foto\Film", r"\\?\unc\nas-prova\foto", "//nas-prova/foto/Film"] {
            assert_eq!(missing(true, unc, |_| false), NETWORK_UNREACHED, "{unc}");
            assert_eq!(missing(false, unc, |_| false), ADDRESS_MISSING, "{unc} on Linux");
        }
        for here in [r"C:\foto", r"\\?\C:\foto", r"\\.\X:\", "foto", "/home/anna/foto"] {
            assert_eq!(missing(true, here, |_| false), ADDRESS_MISSING, "{here}");
            assert_eq!(missing(false, here, |_| false), ADDRESS_MISSING, "{here} on Linux");
        }
    }

    /// ZMSG (9/12; Piero, 16/12): with the network off, `Z:\foto` typed on a network drive said
    /// "does not exist: check the address", while its share `\\nas\photos\foto` said out of reach.
    /// A path on a drive letter of the network, connected now or not, is out of reach as one on
    /// its share, also when only the folder is missing; one on a disk of this computer, and every
    /// path on Linux, does not exist.
    #[test]
    fn a_path_on_a_network_drive_not_there_is_out_of_reach() {
        // Made-up answer of Windows: Z: is a network drive, every other letter a disk.
        let z = |l: char| l == 'Z';
        for on_z in [r"Z:\foto", r"z:\foto\Film", r"\\?\Z:\foto", "Z:/foto", r"Z:\", "Z:foto"] {
            assert_eq!(missing(true, on_z, z), NETWORK_UNREACHED, "{on_z}");
            assert_eq!(missing(false, on_z, z), ADDRESS_MISSING, "{on_z} on Linux");
        }
        for disk in [r"C:\foto", r"\\?\D:\foto", r"\\.\Z:\", "foto"] {
            assert_eq!(missing(true, disk, z), ADDRESS_MISSING, "{disk}");
        }
    }

    /// A network drive (Windows 11, 9/12: "Z:\foto" shown and titled as "\\localhost\GiroProva\foto\"):
    /// the folder opened on its letter stays there in the address bar and the title, also typed
    /// in small letters, as "\\?\Z:\", with the final "\" of the bar, or as a file; the source
    /// reads the drive's own root, also when the drive leads to a folder of the share.
    #[test]
    fn a_network_drive_keeps_its_letter() {
        let share = |l: char| (l == 'Z').then(|| r"\\?\UNC\nas\GiroProva\".to_string());
        let place = |given: &str, canonical: &str| on_letter(given, canonical, share).map(|(root, base, items)| (root, base, items.join("/")));
        let on_z = |items: &str| Some((r"\\?\UNC\nas\GiroProva\".to_string(), r"Z:\".to_string(), items.to_string()));
        assert_eq!(place(r"Z:\foto", r"\\?\UNC\nas\GiroProva\foto"), on_z("foto"));
        for given in [r"z:\foto", r"\\?\Z:\foto", r"Z:\foto\", "Z:/foto"] {
            assert_eq!(place(given, r"\\?\UNC\nas\GiroProva\foto"), on_z("foto"), "{given}");
        }
        assert_eq!(place(r"Z:\foto\a.jpg", r"\\?\UNC\nas\GiroProva\foto\a.jpg"), on_z("foto/a.jpg"));
        assert_eq!(place(r"Z:\", r"\\?\UNC\nas\GiroProva\"), on_z(""));
        assert_eq!(place(r"Z:\", r"\\?\UNC\nas\GiroProva"), on_z(""));
        // Server and share in other capitals: Windows does not tell them apart.
        assert_eq!(place(r"Z:\foto", r"\\?\UNC\NAS\giroprova\foto"), on_z("foto"));
        // A drive that leads to a folder of the share, its root written with or without "\".
        for root in [r"\\?\UNC\nas\GiroProva\Anni\2026", r"\\?\UNC\nas\GiroProva\Anni\2026\"] {
            let deep = on_letter(r"Y:\mare\a.png", r"\\?\UNC\nas\GiroProva\Anni\2026\mare\a.png", |_| Some(root.to_string()));
            assert_eq!(deep, Some((root.to_string(), r"Y:\".to_string(), vec!["mare".to_string(), "a.png".to_string()])));
        }
        // What the bar and the title show of it.
        let (_, base, _) = on_letter(r"Z:\foto", r"\\?\UNC\nas\GiroProva\foto", share).unwrap();
        let folder = crate::navigation::shown(&base, "foto/");
        assert_eq!(crate::navigation::window_title(None, None, &folder), r"Z:\foto\ - EyeCanSee");
    }

    /// A network share opened at its root (`\\nas-prova\foto`, by its row, typed with "\" or "/",
    /// with or without the "\" at the end): Windows makes it canonical without the final "\"
    /// (`\\?\UNC\nas-prova\foto`), and its folder `Film` was shown and titled
    /// `\\nas-prova\fotoFilm\` (Windows 11, 9/12). Its root and base end with "\", as when the share is
    /// opened at one of its folders; a disk and Linux as before.
    #[test]
    fn a_share_opened_at_its_root() {
        let whole = (r"\\?\UNC\nas-prova\foto\".to_string(), r"\\nas-prova\foto\".to_string());
        for root in [r"\\?\UNC\nas-prova\foto", r"\\?\UNC\nas-prova\foto\"] {
            assert_eq!(whole_root(root), whole, "{root}");
        }
        let (_, base) = whole_root(r"\\?\UNC\nas-prova\foto");
        let at = |dir: &str| crate::navigation::window_title(None, None, &crate::navigation::shown(&base, dir));
        assert_eq!(at("Film/"), r"\\nas-prova\foto\Film\ - EyeCanSee");
        assert_eq!(at("Film/Vecchi/"), r"\\nas-prova\foto\Film\Vecchi\ - EyeCanSee");
        assert_eq!(at(""), r"\\nas-prova\foto\ - EyeCanSee", "back up at the root");
        assert_eq!(whole_root(r"\\?\C:\"), (r"\\?\C:\".to_string(), r"C:\".to_string()));
        assert_eq!(whole_root("/"), ("/".to_string(), "/".to_string()));
    }

    /// What is not a folder of a network drive stays as it was: a share opened by its path
    /// (`\\nas\share`), a disk of this computer (`C:\`, made canonical as `\\?\C:\`), a path of
    /// Linux; and a path of a network drive that leads out of it (a link to another share), or
    /// whose drive cannot be read, is shown as its share.
    #[test]
    fn not_a_network_drive_stays_as_it_was() {
        let never = |_: char| -> Option<String> { panic!("no drive to ask") };
        assert_eq!(on_letter(r"\\nas\GiroProva\foto", r"\\?\UNC\nas\GiroProva\foto", never), None);
        assert_eq!(on_letter(r"\\?\UNC\nas\GiroProva\foto", r"\\?\UNC\nas\GiroProva\foto", never), None);
        assert_eq!(on_letter(r"C:\Users\me", r"\\?\C:\Users\me", never), None);
        assert_eq!(on_letter(r"\\?\C:\Users\me", r"\\?\C:\Users\me", never), None);
        assert_eq!(on_letter("/home/me/Z:/foto", "/home/me/Z:/foto", never), None);
        let share = |_| Some(r"\\?\UNC\nas\GiroProva\".to_string());
        assert_eq!(on_letter(r"Z:\out", r"\\?\UNC\other\Media\foto", share), None);
        assert_eq!(on_letter(r"Z:\out", r"\\?\UNC\nas\GiroProvaVecchia\foto", share), None);
        assert_eq!(on_letter(r"Z:\foto", r"\\?\UNC\nas\GiroProva\foto", |_| None), None);
        assert_eq!(on_letter(r"Z:\foto", r"\\?\UNC\nas\GiroProva\foto", |_| Some(String::new())), None);
        // The disk of this computer opened as before: "\\?\" hidden, the share's form for UNC.
        assert_eq!(shown_path(r"\\?\C:\"), r"C:\");
        assert_eq!(shown_path(r"\\?\UNC\nas\GiroProva\"), r"\\nas\GiroProva\");
        let here = open(env!("CARGO_MANIFEST_DIR")).unwrap();
        let letter = matches!(here.base.as_bytes(), [l, b':', b'\\'] if l.is_ascii_uppercase());
        assert!(if cfg!(windows) { letter } else { here.base == "/" }, "{}", here.base);
    }

    #[test]
    fn paths_and_open() {
        assert_eq!(split("/photos/sea/"), ("photos/sea/".into(), None));
        assert_eq!(split("/photos/a.JPG"), ("photos/".into(), Some("photos/a.JPG".into())));
        assert_eq!(split("/a.png"), ("".into(), Some("a.png".into())));
        assert_eq!(split("/"), ("".into(), None));
        assert_eq!((parent("a/b/"), parent("a/"), parent("")), ("a/".into(), "".into(), "".into()));
        assert_eq!((name("a/b/"), name("a/c.jpg")), ("b", "c.jpg"));
        // Building the FTP operator does not open connections.
        let s = open("ftp://me:p%40ss@nas.lan/Sea%20photos/a.png").unwrap();
        assert_eq!((s.base.as_str(), s.dir.as_str()), ("ftp://me@nas.lan/", "Sea photos/"));
        assert_eq!(s.start.as_deref(), Some("Sea photos/a.png"));
        assert_eq!(open("gopher://x/").err().map(|e| e.0), Some("error-unsupported"));
        // The checkout folder can have any name (/src in the AppImage container).
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).file_name().unwrap().to_string_lossy();
        let l = open(env!("CARGO_MANIFEST_DIR")).unwrap();
        assert!(l.dir.ends_with(&format!("{here}/")) && l.start.is_none());
        assert!(in_gvfs("/", "run/user/1000/gvfs/mtp:host=X/DCIM/") && in_gvfs("/run/user/1000/gvfs/", "a.jpg"));
        assert!(!in_gvfs("/", "home/me/a.jpg"));
        // Issue #47: the path Windows 11 handed over for a phone photo opened from File Explorer, with made-up names.
        assert!(windows_temp_copy(r"C:\Users\Ann\AppData\Local\Microsoft\Windows\INetCache\IE\MADEUP01\photo-47[1].jpg"));
        assert!(windows_temp_copy("C:\\/Users/Ann/AppData/Local/Microsoft/Windows/INetCache/IE/MADEUP01/photo-47[1].jpg"));
        for normal in [r"C:\Users\Ann\Pictures\IMG_0001.jpg", r"D:\Photos\Microsoft\Windows\a.jpg", r"C:\Users\Ann\INetCache\a.jpg", "/home/me/Microsoft/a.jpg"] {
            assert!(!windows_temp_copy(normal), "{normal}");
        }
    }

    /// Audit 2.29 (a): only a gvfs mount is one, not any folder called "gvfs" (Save was refused
    /// there, and Replace missing when pasting).
    #[test]
    fn audit_2_29_a_folder_called_gvfs() {
        assert!(in_gvfs("/", "run/user/1000/gvfs/smb-share:server=nas,share=foto/a.jpg"));
        for ordinary in [("/", "home/me/src/gvfs/foto.jpg"), ("/home/me", "gvfs/a.jpg"), ("/", "run/user/1000/x/gvfs/a.jpg"), ("/", "mnt/gvfs/a.jpg")] {
            assert!(!in_gvfs(ordinary.0, ordinary.1), "{ordinary:?}");
        }
        let home = Path::new("/home/me");
        assert!(gvfs_mount("/tmp/run-me/gvfs/mtp:host=X/a.jpg", Some("/tmp/run-me"), None));
        assert!(gvfs_mount("/home/me/.gvfs/share/a.jpg", None, Some(home)));
        assert!(!gvfs_mount("/home/me/gvfs/a.jpg", Some("/run/user/1000"), Some(home)));
        assert!(gvfs_mount("/tmp/test/gvfs/mtp:host=Phone_X/DCIM/a.jpg", None, None), "a mount by its name");
        assert!(!gvfs_mount("/home/me/gvfs/12:30/a.jpg", None, None));
    }

    /// Audit 2.29 (b): a folder whose name ends like an image ("trip.png/") opens as a folder, from
    /// this computer (asked to the disk) and from a server's address (by its final "/").
    #[test]
    fn audit_2_29_b_folder_with_an_image_name() {
        assert_eq!(split("/trip.png/"), ("trip.png/".into(), None));
        assert_eq!(split("/trip.png"), ("".into(), Some("trip.png".into())));
        let dir = std::env::temp_dir().join(format!("eyecansee-folder-png-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("trip.png")).unwrap();
        std::fs::write(dir.join("trip.png/a.jpg"), b"x").unwrap();
        let opened = open(&dir.join("trip.png").to_string_lossy());
        let file = open(&dir.join("trip.png/a.jpg").to_string_lossy());
        std::fs::remove_dir_all(&dir).unwrap();
        let opened = opened.unwrap();
        assert!(opened.dir.ends_with("trip.png/") && opened.start.is_none(), "{:?} {:?}", opened.dir, opened.start);
        assert!(file.unwrap().start.is_some_and(|s| s.ends_with("trip.png/a.jpg")));
    }

    /// Names a phone or a server may send: only one item of a path is kept (audit 2.3).
    #[test]
    fn safe_names() {
        for good in ["a.jpg", "IMG 0001.JPG", ".hidden", "...", "a..b.jpg", "12:30.jpg", "1:2.png", "Ünïcode ✓.png", ".EyeCanSee-trash"] {
            assert!(safe_name(good), "{good:?} refused");
        }
        let bad = ["", ".", "..", "../victim.txt", "a/b", "/etc/passwd", "a\\b", "..\\victim.txt", "\\\\server\\share", "C:", "C:x.jpg", "c:\\Windows", "z:", "a\0b", "a\nb", "\u{7f}", "a\u{85}b"];
        for bad in bad {
            assert!(!safe_name(bad), "{bad:?} accepted");
        }
    }

    /// Names Windows cannot write as they are (audit 2.4).
    #[test]
    fn windows_names() {
        let good = ["a.jpg", "IMG 0001.JPG", ".hidden", "a..b.jpg", "Ünïcode ✓.png", "CONSOLE.jpg", "con1.jpg", "COM10.jpg", "LPT0.txt", "COM.jpg", "NULL.png", "a.CON", "x CON.jpg", "COM1x.jpg", "AUX_1.jpg"];
        for good in good {
            assert!(windows_name(good), "{good:?} refused");
        }
        let bad = ["Mare 12:30.jpg", "1:2.png", "a<b.jpg", "a>b.jpg", "say \"hi\".jpg", "a|b.jpg", "why?.jpg", "*.jpg", "a.jpg.", "a.jpg ", "...", "folder.", "CON", "con.jpg", "NUL.tar.gz", "nul .txt", "Aux.png", "PRN", "COM1", "com9.jpg", "LPT1.txt", "COM¹.jpg", "lpt³"];
        for bad in bad {
            assert!(!windows_name(bad), "{bad:?} accepted");
        }
    }
}
