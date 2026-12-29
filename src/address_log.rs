//! Addresses in the diagnostic log. One typed, given from outside or of a bookmark may hold a
//! password anywhere, also where it is read as a port, a folder or a server
//! (`ftp://user:pa/ss@server/`): until its place has opened, the log has only its scheme. The lines
//! about it that come before are written without what they would name (`hides`, asked by `log!` for
//! every line).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use percent_encoding::percent_decode_str;
use url::Url;

/// The addresses met in this run, only in memory and only with the log on.
#[derive(Default)]
struct Met {
    unopened: Vec<Unopened>,
    /// The folders read, as `Unopened::place`.
    opened: BTreeSet<String>,
    /// The parts of those folders, true names: of this computer, and of anything else.
    here: BTreeSet<String>,
    away: BTreeSet<String>,
}

struct Unopened {
    address: String,
    /// The folder it opens, a server's with its base; empty: it cannot be one.
    place: String,
    /// Its parts, in small letters.
    parts: Vec<String>,
}

static MET: Mutex<Met> = Mutex::new(Met { unopened: Vec::new(), opened: BTreeSet::new(), here: BTreeSet::new(), away: BTreeSet::new() });

fn met() -> std::sync::MutexGuard<'static, Met> {
    MET.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `address` for the log: whole, without its password, once its place has opened, and a path of this
/// computer that is there; otherwise only its scheme (`\\…` for a path on the network or written as
/// one, "//server/share" too, never looked at here: it could wait for ever; nor is, on Windows, a
/// drive not found on this computer yet, `win_root::seen_here`), and its parts stay out of the lines
/// after it.
/// Only for `log!(told: …)`, or the line would be taken for one that names it.
pub(crate) fn for_log(address: &str) -> String {
    let address = address.trim();
    let url = Url::parse(address).ok().filter(|u| u.scheme().len() > 1);
    let base = url.as_ref().and_then(crate::source::server_base);
    let path = url.as_ref().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok()).unwrap_or_else(|| PathBuf::from(address));
    let network = base.is_none() && (slashes(address).starts_with("//") || crate::source::in_gvfs("", &path.to_string_lossy()) || crate::share_wait::network_address(address));
    let there = base.is_none() && !network && crate::win_root::seen_here(&path) && path.exists();
    let place = match (&base, &url) {
        (Some(base), Some(url)) => server_place(base, &crate::source::server_folder(url)),
        _ => folder_here(&path.to_string_lossy()),
    };
    let mut met = met();
    if address.is_empty() || there || met.opened.range(place.clone()..).next().is_some_and(|o| under(o, &place)) {
        met.unopened.retain(|u| u.address != address);
        return format!("{:?}", crate::address::without_password(address));
    }
    if !met.unopened.iter().any(|u| u.address == address) {
        let read_as = base.zip(url).map(|(base, url)| format!("{base}{}", percent_decode_str(url.path().trim_start_matches('/')).decode_utf8_lossy()));
        met.unopened.push(Unopened { address: address.to_string(), place, parts: parts(address, read_as.as_deref()) });
    }
    told(address, network)
}

/// Whoever opens `address` (`source::open`, and what may ask before it), also without a line of its own.
pub(crate) fn opening(address: &str) {
    if crate::logging::log_enabled() {
        for_log(address);
    }
}

/// The folder `dir` of `base` was read: the log may name both, also where another address not opened has
/// the same words (a server mistyped, then right). A folder of this computer says nothing of a
/// server's: its name may be the one of a server typed.
pub(crate) fn opened(base: &str, dir: &str) {
    if crate::logging::log_enabled() {
        let whole = format!("{base}{dir}");
        let place = if base.contains("://") { server_place(base, dir) } else { folder_here(&whole) };
        let mut met = met();
        met.unopened.retain(|u| !under(&place, &u.place));
        let read = parts(&whole, None);
        if of_this_computer(&whole) { met.here.extend(read) } else { met.away.extend(read) }
        met.opened.insert(place);
    }
}

/// The reason in `detail`, an error's, for the log: without the server or the path before it. An
/// address that cannot be read is its own detail, and what it has after a ": " no reason: asked alone,
/// as "/word" counts only at the start of a line (`hides`), and without its "/", as a server that
/// answered may quote a whole path ("550 /word: …").
pub(crate) fn log_cause(detail: &str) {
    if let Some((_, cause)) = detail.split_once(": ")
        && !hides(cause.trim())
        && !hides(&cause.replace('/', " "))
    {
        log!("cause: {cause}");
    }
}

/// Whether the folder `opened` is `place` or inside it.
fn under(opened: &str, place: &str) -> bool {
    !place.is_empty() && opened.starts_with(place)
}

fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

/// The folder `folder` of the server `base`, to compare: the server's name in small letters, as it is
/// the same in capitals; its user and its folders as they are.
fn server_place(base: &str, folder: &str) -> String {
    let name = base.rfind('@').map_or(base.find("://").map_or(0, |at| at + 3), |at| at + 1);
    format!("{}{}{folder}", &base[..name], base[name..].to_lowercase())
}

/// The folder a path opens, not a server's, to compare; empty if it does not start from a root.
fn folder_here(path: &str) -> String {
    let path = slashes(path);
    if !(of_this_computer(&path) || path.starts_with('/')) {
        return String::new();
    }
    let folder = crate::source::split(&path).0;
    // A share or a drive, Windows' own: the same in capitals.
    if path.starts_with("//") || !path.starts_with('/') { folder.to_lowercase() } else { folder }
}

/// `/home/…`, `C:\…`: not `\\server\…`, nor an address.
fn of_this_computer(path: &str) -> bool {
    matches!(path.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic()) || (path.starts_with('/') && !path.starts_with("//"))
}

/// Whether `line` names a part of an address not opened yet. A folder inside another ("…/part") does
/// not count: the parts of an address come at the start, or after its server. Nor the end of a
/// number ("0.22").
pub(crate) fn hides(line: &str) -> bool {
    let met = met();
    if met.unopened.is_empty() {
        return false;
    }
    let line = line.to_lowercase();
    let whole = |at: usize, part: &str| {
        let mut before = line[..at].chars().rev();
        let starts = match before.next() {
            Some('/') => matches!(before.next(), None | Some('/')),
            Some('.') if part.bytes().all(|b| b.is_ascii_digit()) => !before.next().is_some_and(|c| c.is_ascii_digit()),
            c => !c.is_some_and(char::is_alphanumeric),
        };
        starts && !line[at + part.len()..].starts_with(char::is_alphanumeric)
    };
    let named = |part: &str| line.match_indices(part).any(|(at, _)| whole(at, part));
    met.unopened.iter().any(|u| {
        let read = if of_this_computer(&u.address) { &met.here } else { &met.away };
        u.parts.iter().any(|part| !read.contains(part) && named(part))
    })
}

/// Schemes written as they are; anything else before the ":" may be the user of a password.
const SCHEMES: [&str; 8] = ["ftp", "ftps", "sftp", "mtp", "smb", "http", "https", "ssh"];

/// An address not opened yet: its scheme; the length of any other text.
fn told(address: &str, network: bool) -> String {
    let scheme = address.split_once(':').map(|(s, _)| s.to_ascii_lowercase()).filter(|s| SCHEMES.contains(&s.as_str()));
    match scheme {
        Some(scheme) => format!("{scheme}://…"),
        None if network => r"\\…".to_string(),
        None => format!("address not readable, {} characters", address.chars().count()),
    }
}

/// The parts of `address` a line could name, as typed and as read (`read_as`, its server and path),
/// decoded, and as `{:?}` writes them: each word, and the folders one inside another. Of a path of this
/// computer only what ends with its last name: the folders it goes through are there for other
/// lines too.
fn parts(address: &str, read_as: Option<&str>) -> Vec<String> {
    let here = of_this_computer(address);
    let mut parts = Vec::new();
    for text in [Some(address), read_as].into_iter().flatten() {
        let text = text.split_once("://").map_or(text, |(_, rest)| rest);
        parts.push(text.to_string());
        let path = slashes(text);
        let names: Vec<&str> = path.trim_matches('/').split('/').collect();
        for from in 0..names.len() {
            let ends = if here { names.len() - 1..names.len() } else { from..names.len() };
            parts.extend(ends.map(|to| names[from..=to].join("/")));
        }
        if !here {
            // The server and its port, as the errors have it, without the user.
            parts.extend(names[0].rsplit_once('@').map(|(_, server)| server.to_string()));
            parts.extend(text.split(['/', '\\', '?', '#', '@', ':']).map(String::from));
        }
    }
    let decoded: Vec<String> = parts.iter().map(|p| percent_decode_str(p).decode_utf8_lossy().into_owned()).collect();
    parts.extend(decoded);
    let quoted: Vec<String> = parts.iter().map(|p| format!("{p:?}").trim_matches('"').to_string()).collect();
    parts.extend(quoted);
    parts.iter_mut().for_each(|p| *p = p.trim().to_lowercase());
    parts.sort();
    parts.dedup();
    // "c:password" would hide every path of the drive C:.
    let drive = address.split_once(':').map(|(d, _)| d.to_lowercase()).filter(|d| d.len() == 1);
    parts.retain(|p| !p.is_empty() && drive.as_ref() != Some(p));
    parts
}

/// A line of the log (`logging::line`: all of them) with the password of an address in it covered,
/// as a library's error may repeat it (a proxy's). Where the address ends is not known, so all from
/// its first ":" to the last "@" of the line goes. A `file:///` address has no password.
pub(crate) fn covered(line: &str) -> Cow<'_, str> {
    let after = line.match_indices("://").map(|(at, s)| at + s.len()).find(|&from| !(line[..from].ends_with("file://") && line[from..].starts_with('/')));
    let cover = |from: usize| {
        let colon = from + line[from..].find(':')?;
        let at = line.rfind('@').filter(|at| *at > colon)?;
        Some(format!("{}:***{}", &line[..colon], &line[at..]))
    };
    after.and_then(cover).map_or(line.into(), Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, all of them: the user `u5er`, a password in pieces, `q7x`, `zk9w` and `w0rd` (or the
    /// number 40123), servers that do not exist (`.invalid` and `.example` never do) and this
    /// computer on a port where nothing listens. What the log has of each one.
    const TYPED: [(&str, &str); 33] = [
        // Read as something else: the rest of the password as the server, the port, the folder.
        ("ftp://u5er:q7x@zk9w.invalid/w0rd@nas.example/", "ftp://…"),
        ("ftp://u5er.invalid:12/w0rd@nas.example/", "ftp://…"),
        ("sftp://u5er.invalid:12/w0rd@nas.example/", "sftp://…"),
        ("sftp://127.0.0.1:12/zk9w/w0rd@nas.example/", "sftp://…"),
        ("ftp://u5er.invalid:40123#W0rd@nas.example/", "ftp://…"),
        ("ftp://u5er.invalid:40123?w0rd@nas.example/", "ftp://…"),
        ("ftp://u5er:q7x@zk9w.invalid", "ftp://…"),
        ("ftp:///q7x.invalid/w0rd", "ftp://…"),
        ("sftp://u5er%3Aq7x.invalid/", "sftp://…"),
        // Not readable.
        ("ftp://u5er:q7x#zk9w@nas.example/", "ftp://…"),
        ("ftp://u5er:q7x/zk9w@nas.example/Foto/", "ftp://…"),
        ("ftp://u5er:q7x?zk9w@nas.example/", "ftp://…"),
        ("ftp://u5er:q7x zk9w@nas.example:99999/", "ftp://…"),
        ("ftps://u5er@home.example:q7x/zk9w@nas.example:port/", "ftps://…"),
        ("ftp://u5er@home.example:q7x-zk9w", "ftp://…"),
        ("ftp://u5er:q7x", "ftp://…"),
        ("sftp:/u5er:q7x/zk9w@nas.example/", "sftp://…"),
        ("https://u5er:q7x@h0st.invalid/", "https://…"),
        // No address at all, and paths that are not there.
        ("u5er:q7x", "address not readable, 8 characters"),
        ("u5er:q7x#zk9w@nas.example/Foto", "address not readable, 30 characters"),
        // Its own error: what is after the ": " is no cause.
        ("u5er: /q7x", "address not readable, 10 characters"),
        ("//u5er:q7x/zk9w@nas.example/", r"\\…"),
        ("q7x zk9w", "address not readable, 8 characters"),
        ("/q7x/zk9w", "address not readable, 9 characters"),
        ("file:///q7x/zk9w", "address not readable, 16 characters"),
        // Read well, by a server that may be the password: each in a run of its own (`ALONE`).
        ("sftp://h0st.invalid:40123", "sftp://…"),
        ("sftp://u5er@h0st.invalid/w0rd/", "sftp://…"),
        ("ftp://h0st.invalid/w0rd/", "ftp://…"),
        ("ftp://w0rd.invalid", "ftp://…"),
        ("ftp://u5er@w0rd.invalid", "ftp://…"),
        ("ftp://w0rd.invalid:21/x", "ftp://…"),
        (r"\\w0rd.invalid\x", r"\\…"),
        ("//w0rd.invalid/x", r"\\…"),
    ];
    /// The last ones of `TYPED`: the words of the others would hide a line that names them.
    const ALONE: [&str; 9] = ["", "25", "26", "27", "28", "29", "30", "31", "32"];

    /// The test `name` in a run of its own for each of `phases`, with the log on in a file; `false` in that run.
    fn logged(name: &str, phases: &[&str]) -> bool {
        let log = std::env::temp_dir().join(format!("eyecansee-{name}-{}.log", std::process::id()));
        let ran = crate::audit_family_1::own_folder_phases(&format!("address_log::tests::{name}"), &[("EYECANSEE_LOG", log.as_os_str())], phases);
        if ran {
            let _ = std::fs::remove_file(&log);
        }
        ran
    }

    fn text() -> String {
        std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap()
    }

    /// The lines of the log that name a piece of `TYPED`, without the time and the process at their start.
    fn named(text: &str) -> Vec<String> {
        let lines = text.lines().map(|l| l.split_once("] ").map_or(l, |(_, l)| l).to_lowercase());
        let pieces = ["u5er", "q7x", "zk9w", "w0rd", "h0st", ".invalid", "40123", "99999", "127.0.0.1", ":12", "nas.example"];
        lines.filter(|l| pieces.iter().any(|p| l.contains(p))).collect()
    }

    /// The same without the servers looked for: those of the rule as it was given, with names the
    /// network could know.
    #[test]
    #[cfg_attr(windows, ignore = "the paths of this list are not those of Windows")]
    fn only_the_scheme() {
        if logged("only_the_scheme", &[""]) {
            return;
        }
        let as_given = [
            ("ftp://mario:pa@ss/word@nas.example/", "ftp://…"),
            ("ftp://mario:12/secret-word@nas.example/", "ftp://…"),
            ("ftp://mario@example.com:made-up-password", "ftp://…"),
            ("ftp://mario:pa@ss", "ftp://…"),
            ("ftp://mario:1234#Abcd@nas.example/", "ftp://…"),
            ("ftp://mario:made-up@x/secret-word@nas.example/", "ftp://…"),
            ("sftp://mario:12345", "sftp://…"),
            ("mario:password", "address not readable, 14 characters"),
            ("mtp://mario:made-up@x/secret-word", "mtp://…"),
            ("ftp://nas.example:2121/Foto/icon@2x.png", "ftp://…"),
            ("ftp://nas.example:2121/Foto/", "ftp://…"),
            ("ftp://made-up-password", "ftp://…"),
            ("ftp://u5er@made-up-password", "ftp://…"),
            ("ftp://made-up-password:21/x", "ftp://…"),
            (r"\\made-up-password\x", r"\\…"),
            ("//made-up-password/x", r"\\…"),
        ];
        for (address, told) in TYPED.into_iter().chain(as_given) {
            assert_eq!(for_log(address), told, "{address}");
        }
        // A phone or a share mounted by gvfs is not looked at, as one that does not answer waits:
        // this one is there, and is not said to be.
        let mount = std::env::temp_dir().join(format!("eyecansee-made-up-{}/gvfs/mtp:host=Made_up", std::process::id()));
        std::fs::create_dir_all(&mount).unwrap();
        assert_eq!(for_log(&mount.to_string_lossy()), r"\\…");
        std::fs::remove_dir_all(mount.ancestors().nth(2).unwrap()).unwrap();
        // Nor one that begins as a share does on Windows ("//server/share"): this folder is there.
        assert_eq!(for_log(&format!("/{}", std::env::temp_dir().display())), r"\\…");
    }

    #[test]
    fn a_password_covered_in_any_line() {
        assert_eq!(covered("ERROR ftp://me:not-a-real/password@nas.example/: gone"), "ERROR ftp://me:***@nas.example/: gone");
        // Meant so: with a port and an "@" after it, what is between may be a password, and goes.
        assert_eq!(covered("ftp://nas.example:2121/Foto/icon@2x.png"), "ftp://nas.example:***@2x.png");
        for line in ["ftp://me:***@nas.example/", "sftp://me@nas.example/a@b/", "ftp://nas.example:2121/Foto/", "saved as \"/home/x/12:30 a@b.jpg\"", r"C:\Foto @casa", "file:///C:/Foto%20@casa/"] {
            assert_eq!(covered(line), line);
        }
    }

    /// The whole log with each address typed in the bar, given from outside and in a bookmark, all
    /// opened (none can be); then a folder that is there, written as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn addresses_opened_with_the_log_on() {
        use crate::audit_family_1::{Harness, folder};
        if logged("addresses_opened_with_the_log_on", &ALONE) {
            return;
        }
        let of_phase = match crate::audit_family_1::phase().parse::<usize>() {
            Ok(i) => &TYPED[i..=i],
            Err(_) => &TYPED[..25],
        };
        let dir = folder("address-log", &["a.png"]);
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        for &(address, _) in of_phase {
            for way in 0..3 {
                (h.app.error, h.app.notice, h.app.open_address) = (None, None, None);
                match way {
                    0 => h.app.open_source(&ctx, &crate::navigation::typed_address(address)),
                    1 => h.app.tx.send(crate::loader::Msg::Open(address.into())).unwrap(),
                    _ => {
                        h.app.settings.bookmarks = vec![crate::bookmarks::Bookmark { name: "made up".into(), address: address.into() }];
                        h.app.open_bookmark(&ctx, 0);
                    }
                }
                h.frame(Vec::new());
                h.until(|a| a.error.is_some() || a.notice.is_some() || a.listings.get(&a.dir).is_some_and(Result::is_err), address);
            }
        }
        // A file taken for a folder: why it does not open, without its path.
        h.app.error = None;
        h.app.open_source(&ctx, &dir.join("a.png/made-up").to_string_lossy());
        h.until(|a| a.error.is_some(), "a file taken for a folder");
        h.app.open_source(&ctx, &dir.to_string_lossy());
        h.until(|a| a.listings.get(&a.dir).is_some_and(Result::is_ok), "the folder that is there");
        let text = text();
        for &(address, told) in of_phase {
            assert!(text.contains(&format!("open source {told}\n")) && text.contains(&format!("handed over: {told}\n")), "{address} not told as {told}:\n{text}");
        }
        assert!(text.contains(&format!("open source {:?}", dir.to_string_lossy())), "{text}");
        assert!(named(&text).is_empty(), "{:#?}", named(&text));
        if of_phase.len() > 1 {
            assert!(text.contains("cannot be opened") && text.contains("open failed") && text.contains("listing not read"), "{text}");
            // Why, without the server: of a port where nothing listens.
            assert!(text.contains("cause: Connection refused"), "{text}");
        }
        // Linux's words for it.
        if cfg!(target_os = "linux") {
            assert!(text.contains("cause: Not a directory"), "{text}");
        }
    }

    /// An image turned and not saved: what is asked before opening an address does not name it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_address_that_waits_for_the_changes() {
        if logged("an_address_that_waits_for_the_changes", &[""]) {
            return;
        }
        let (_, mut h) = crate::audit_family_1::turned_in_viewer("address-waits");
        let ctx = h.ctx.clone();
        for address in ["sftp:/u5er:q7x/zk9w@nas.example/", "//u5er:q7x/zk9w@nas.example/", "u5er:q7x", "ftp://u5er:q7x"] {
            for outside in [false, true] {
                *met() = Met::default();
                match outside {
                    false => h.app.open_source(&ctx, address),
                    true => h.app.open_outside(&ctx, address),
                }
                assert!(h.app.after_turn.take().is_some(), "{address} opened without asking");
            }
        }
        let text = text();
        assert_eq!(text.matches("changes not saved: asking before").count(), 8, "{text}");
        assert!(named(&text).is_empty(), "{:#?}", named(&text));
    }

    /// Once a folder of the server is read, the lines name it, without the password; the parts
    /// of an address that never opened stay out.
    #[test]
    fn a_place_that_opened_is_named() {
        if logged("a_place_that_opened_is_named", &[""]) {
            return;
        }
        let address = "ftp://u5er:not-a-real-password@h0st.invalid:2121/Foto/";
        assert_eq!(for_log(address), "ftp://…");
        for line in ["folder \"Foto/\"", "ftp h0st.invalid:2121: connected", "ERROR 2121", "as u5er in 0.1 s", "\"not-a-real-password\""] {
            assert!(hides(line), "{line}");
        }
        // Not a word that only holds a part, nor a folder of this computer with the same name.
        for line in ["folder \"home/u5er/Foto/\"", "Fotografie", "12121 bytes"] {
            assert!(!hides(line), "{line}");
        }
        log!("folder {:?}", "Foto/");
        // Its first folder read, for the tree: the server is true, the folder not yet.
        opened("ftp://u5er@h0st.invalid:2121/", "");
        assert!(hides("folder \"Foto/\"") && !hides("ftp h0st.invalid:2121: connected"));
        assert_eq!(for_log(address), "ftp://…");
        opened("ftp://u5er@h0st.invalid:2121/", "Foto/");
        assert!(!hides("folder \"Foto/\""));
        assert_eq!(for_log(address), "\"ftp://u5er:***@h0st.invalid:2121/Foto/\"");
        // Another address of that server, whose folder may be a piece of a password.
        assert_eq!(for_log("ftp://u5er@h0st.invalid:2121/w0rd@nas.example/"), "ftp://…");
        assert!(hides("listing \"w0rd@nas.example/\"") && !hides("folder \"Foto/\""));
        log!("folder {:?}", "Foto/");
        let text = text();
        let lines: Vec<&str> = text.lines().filter_map(|l| l.split_once("] ")).map(|(_, l)| l).collect();
        assert_eq!(lines, ["folder {:?}", "folder \"Foto/\""]);
    }

    /// What a server that answered has in common with an address that never opened is written again;
    /// the rest of that address never.
    #[test]
    fn a_wrong_address_does_not_hide_the_right_one() {
        if logged("a_wrong_address_does_not_hide_the_right_one", &[""]) {
            return;
        }
        let hidden = |lines: &[&str]| lines.iter().for_each(|l| assert!(hides(l), "written: {l}"));
        let written = |lines: &[&str]| lines.iter().for_each(|l| assert!(!hides(l), "hidden: {l}"));
        // The server mistyped, then right.
        for_log("ftp://u5er:not-a-real-password@wr0ng.invalid:23/Foto/");
        hidden(&["connected as u5er", "port 23", "folder \"Foto/\""]);
        written(&["read in 0.23 s"]);
        opened("ftp://u5er@h0st.invalid:23/", "Foto/");
        written(&["connected as u5er", "port 23", "folder \"Foto/\"", "place of ftp://u5er@h0st.invalid:23/Foto/"]);
        hidden(&["ftp wr0ng.invalid:23: gone", "\"not-a-real-password\"", "place of ftp://u5er@wr0ng.invalid:23/Foto/"]);
        // Every word of it known, not together: the password may be the port of another server.
        for_log("ftp://u5er:23");
        hidden(&["asking before Open(\"ftp://u5er:23\")", "ftp u5er:23: gone"]);
        // The last folder of a saved server, inside its own.
        *met() = Met::default();
        for_log("sftp://u5er@h0st.invalid/Foto/");
        opened("sftp://u5er@h0st.invalid/", "Foto/2024/");
        assert_eq!(for_log("sftp://u5er@h0st.invalid/Foto/"), "\"sftp://u5er@h0st.invalid/Foto/\"");
        // Its server read, a folder of it not, alone or inside one read.
        for_log("sftp://u5er@h0st.invalid/w0rd/");
        for_log("sftp://u5er@h0st.invalid/Foto/q7x/");
        hidden(&["place of sftp://u5er@h0st.invalid/w0rd/: None", "folder \"w0rd/\"", "folder \"Foto/q7x/\"", "title \"sftp://u5er@h0st.invalid/Foto/q7x/ - EyeCanSee\""]);
        written(&["folder \"Foto/\"", "place of sftp://u5er@h0st.invalid/Foto/2024/: None"]);
        // A folder of this computer does not say that a server of that name is there.
        *met() = Met::default();
        for_log("ftp://made-up-password");
        opened("/", "home/made-up-password/");
        hidden(&["ftp made-up-password: gone"]);
        written(&["folder \"home/made-up-password/\""]);
        // Not a drive.
        for_log("c:w0rd");
        hidden(&["\"w0rd\"", "\"c:w0rd\""]);
        written(&[r"C:\Foto", r#""C:\\Foto""#]);
        // A share, once its folder is read.
        let share = r"\\h0st.invalid\Foto\2024";
        assert_eq!(for_log(share), r"\\…");
        hidden(&[r#"place of \\h0st.invalid\Foto\2024/"#, r#"title "\\\\h0st.invalid\\Foto\\2024""#, "folder \"2024/\""]);
        opened(r"\\h0st.invalid\Foto\", "2024/");
        assert_eq!(for_log(share), format!("{share:?}"));
        written(&["folder \"2024/\"", r"place of \\h0st.invalid\Foto\2024/"]);
        // A file typed in a folder read is not looked for. A password read as its name is still between
        // the ":" and the "@", and covered in the line.
        *met() = Met::default();
        opened("ftp://h0st.invalid/", "");
        let told = for_log("ftp://h0st.invalid:/w0rd@nas.mov");
        assert_eq!(covered(&format!("open source {told}")), "open source \"ftp://h0st.invalid:***@nas.mov\"");
        // A server that answered may quote a path in its error: a folder of an address not opened is
        // no reason, after a "/" either.
        *met() = Met::default();
        for_log("ftp://u5er:12/q7x/zk9w@nas.example/");
        log_cause("u5er:12: [550] /q7x: made-up words of a server");
        log_cause("u5er:12: Connection refused (os error 111)");
        let text = text();
        assert!(text.contains("cause: Connection refused") && named(&text).is_empty(), "{text}");
    }

    /// A share or a drive of Windows, and the name of a server, are the same place in capitals; a
    /// user, a folder of a server and a path of Linux are not.
    #[test]
    fn the_same_place_in_capitals() {
        assert_eq!(folder_here(r"\\H0ST.invalid\Foto\2024"), folder_here(r"\\h0st.invalid\foto\2024\"));
        assert!(under(&folder_here("//h0st.invalid/foto/2024/"), &folder_here(r"\\H0ST.invalid\Foto")));
        assert_eq!(folder_here(r"C:\Foto"), folder_here("c:/foto/"));
        assert_ne!(folder_here("/home/Foto"), folder_here("/home/foto"));
        assert_eq!(server_place("sftp://u5er@H0ST.invalid:2222/", "Foto/"), "sftp://u5er@h0st.invalid:2222/Foto/");
        assert_eq!(server_place("ftp://H0ST.invalid/", ""), "ftp://h0st.invalid/");
        assert_ne!(server_place("sftp://U5er@h0st.invalid/", ""), server_place("sftp://u5er@h0st.invalid/", ""));
    }
}
