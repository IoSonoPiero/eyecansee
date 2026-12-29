//! Addresses in the diagnostic log. One typed, given from outside or of a bookmark may hold a
//! password anywhere, also where it is read as a port, a folder or a server
//! (`ftp://user:pa/ss@server/`): until its place has opened, the log has only its scheme, and its
//! server when that is certain. The lines about it that come before are written without what they
//! would name (`hides`, asked by `log!` for every line).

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
    /// The servers and phones with a folder read (their base), and those folders (after the base).
    opened: BTreeSet<String>,
}

struct Unopened {
    address: String,
    base: Option<String>,
    folder: String,
    /// Its parts, in small letters.
    parts: Vec<String>,
}

static MET: Mutex<Met> = Mutex::new(Met { unopened: Vec::new(), opened: BTreeSet::new() });

fn met() -> std::sync::MutexGuard<'static, Met> {
    MET.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `address` for the log: whole, without its password, once its place has opened, and a path of this
/// computer that is there; otherwise `told`, and its parts stay out of the lines after it.
/// Only for `log!(told: …)`, or the line would be taken for one that names it.
pub(crate) fn for_log(address: &str) -> String {
    let address = address.trim();
    let url = Url::parse(address).ok().filter(|u| u.scheme().len() > 1);
    let base = url.as_ref().and_then(crate::source::server_base);
    let folder = url.as_ref().map(crate::source::server_folder).unwrap_or_default();
    let known = base.as_ref().is_some_and(|b| met().opened.contains(b));
    if known && (folder.is_empty() || base.as_ref().is_some_and(|b| met().opened.contains(&format!("{b}{folder}")))) {
        return format!("{:?}", crate::address::without_password(address));
    }
    if address.is_empty() || (base.is_none() && is_there(address, url.as_ref())) {
        met().unopened.retain(|u| u.address != address);
        return format!("{address:?}");
    }
    let server = url.as_ref().and_then(|u| certain_server(address, u));
    let mut parts = parts(address, url.as_ref(), server.as_deref());
    if let Some(base) = base.as_ref().filter(|_| known) {
        without_base(&mut parts, base);
    }
    let mut met = met();
    if !met.unopened.iter().any(|u| u.address == address) {
        met.unopened.push(Unopened { address: address.to_string(), base, folder, parts });
    }
    told(address, server.as_deref())
}

/// Whoever opens `address` (`source::open`), also without a line of its own in the log.
pub(crate) fn opening(address: &str) {
    if crate::logging::log_enabled() {
        for_log(address);
    }
}

/// The folder `dir` of `base` was read: the log may name both. Of an address with another folder there
/// (its first folders are read too, for the tree), only the server was true.
pub(crate) fn opened(base: &str, dir: &str) {
    if crate::logging::log_enabled() && base.contains("://") {
        let mut met = met();
        met.unopened.retain(|u| u.base.as_deref() != Some(base) || !(u.folder.is_empty() || u.folder == dir));
        met.unopened.iter_mut().filter(|u| u.base.as_deref() == Some(base)).for_each(|u| without_base(&mut u.parts, base));
        met.opened.extend([base.to_string(), format!("{base}{dir}")]);
    }
}

/// `of` without the parts of `base`: its server answered.
fn without_base(of: &mut Vec<String>, base: &str) {
    let base = parts(base, None, None);
    of.retain(|p| !base.contains(p));
}

/// Whether `line` names a part of an address not opened yet. A folder inside another ("…/part") does
/// not count: the parts of an address come at the start, or after its server.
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
            c => !c.is_some_and(char::is_alphanumeric),
        };
        starts && !line[at + part.len()..].starts_with(char::is_alphanumeric)
    };
    met.unopened.iter().flat_map(|u| &u.parts).any(|part| line.match_indices(part.as_str()).any(|(at, _)| whole(at, part)))
}

/// Schemes written as they are; anything else before the ":" may be the user of a password.
const SCHEMES: [&str; 8] = ["ftp", "ftps", "sftp", "mtp", "smb", "http", "https", "ssh"];

/// An address not opened yet: its scheme and its server, if certain; the length of any other text.
fn told(address: &str, server: Option<&str>) -> String {
    let scheme = address.split_once(':').map(|(s, _)| s.to_ascii_lowercase()).filter(|s| SCHEMES.contains(&s.as_str()));
    match scheme {
        Some(scheme) => format!("{scheme}://{}", server.unwrap_or("…")),
        None => format!("address not readable, {} characters", address.chars().count()),
    }
}

/// The server of `address`, read as `url`, when nothing in it can be a piece of a password: no
/// password, no "@" but the one after the user, and written as a server is.
fn certain_server(address: &str, url: &Url) -> Option<String> {
    let rest = address.get(url.scheme().len()..)?.strip_prefix("://")?;
    let one_user = rest.matches('@').count() == usize::from(!url.username().is_empty());
    let host = url.host_str().filter(|h| !h.is_empty() && h.chars().all(|c| c.is_alphanumeric() || "-._:[]".contains(c)))?;
    (url.password().is_none() && one_user && !rest.starts_with(['/', '\\'])).then(|| host.to_string())
}

/// Whether `address` is a path of this computer that is there. One on the network is not looked at
/// (it could wait for ever): it is taken for one, unless a password could be in it.
fn is_there(address: &str, url: Option<&Url>) -> bool {
    let path = match url {
        Some(u) if u.scheme() == "file" => u.to_file_path().ok(),
        _ => Some(PathBuf::from(address)),
    };
    path.is_some_and(|p| if crate::share_wait::network_address(address) { !address.contains('@') && !address.chars().skip(2).any(|c| c == ':') } else { p.exists() })
}

/// The parts of `address` a line could name, but its `server` if certain: as typed and as read
/// (`url`), decoded, and as `{:?}` writes them. Of a path of this computer, whole and its name: the
/// folders it goes through are there for other lines too.
fn parts(address: &str, url: Option<&Url>, server: Option<&str>) -> Vec<String> {
    let after = |s: &str| s.split_once("://").map_or(s, |(_, rest)| rest).to_string();
    let drive = matches!(address.as_bytes(), [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic());
    let mut parts: Vec<String> = if drive || (address.starts_with('/') && !address.starts_with("//")) {
        vec![address.to_string(), address.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().to_string()]
    } else {
        [Some(after(address)), url.map(|u| after(u.as_str()))].into_iter().flatten().flat_map(|s| s.split(['/', '\\', '?', '#', '@', ':']).map(String::from).collect::<Vec<_>>()).collect()
    };
    parts.retain(|p| server.is_none_or(|s| !s.eq_ignore_ascii_case(p)));
    let decoded: Vec<String> = parts.iter().map(|p| percent_decode_str(p).decode_utf8_lossy().into_owned()).collect();
    parts.extend(decoded);
    let quoted: Vec<String> = parts.iter().map(|p| format!("{p:?}").trim_matches('"').to_string()).collect();
    parts.extend(quoted);
    parts.iter_mut().for_each(|p| *p = p.trim().to_lowercase());
    parts.sort();
    parts.dedup();
    parts.retain(|p| !p.is_empty());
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
    const TYPED: [(&str, &str); 27] = [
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
        // The server certain, the rest not.
        ("sftp://h0st.invalid:40123", "sftp://h0st.invalid"),
        ("sftp://u5er@h0st.invalid/w0rd/", "sftp://h0st.invalid"),
        ("ftp://h0st.invalid/w0rd/", "ftp://h0st.invalid"),
        // No address at all, and paths that are not there.
        ("u5er:q7x", "address not readable, 8 characters"),
        ("u5er:q7x#zk9w@nas.example/Foto", "address not readable, 30 characters"),
        ("//u5er:q7x/zk9w@nas.example/", "address not readable, 28 characters"),
        ("q7x zk9w", "address not readable, 8 characters"),
        ("/q7x/zk9w", "address not readable, 9 characters"),
        ("file:///q7x/zk9w", "address not readable, 16 characters"),
    ];

    /// The same without the servers looked for: those of the rule as it was given, with names the
    /// network could know.
    #[test]
    fn only_the_scheme_and_a_certain_server() {
        let as_given = [
            ("ftp://mario:pa@ss/word@nas.example/", "ftp://…"),
            ("ftp://mario:12/secret-word@nas.example/", "ftp://…"),
            ("ftp://mario@example.com:made-up-password", "ftp://…"),
            ("ftp://mario:pa@ss", "ftp://…"),
            ("ftp://mario:1234#Abcd@nas.example/", "ftp://…"),
            ("ftp://mario:made-up@x/secret-word@nas.example/", "ftp://…"),
            ("sftp://mario:12345", "sftp://mario"),
            ("mario:password", "address not readable, 14 characters"),
            ("mtp://mario:made-up@x/secret-word", "mtp://…"),
            ("ftp://nas.example:2121/Foto/icon@2x.png", "ftp://…"),
            ("ftp://nas.example:2121/Foto/", "ftp://nas.example"),
        ];
        for (address, told) in TYPED.into_iter().chain(as_given) {
            let url = Url::parse(address).ok();
            let server = url.as_ref().and_then(|u| certain_server(address, u));
            assert_eq!(super::told(address, server.as_deref()), told, "{address}");
        }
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
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        let log = std::env::temp_dir().join(format!("eyecansee-address-log-{}.log", std::process::id()));
        if own_folder_with("address_log::tests::addresses_opened_with_the_log_on", &[("EYECANSEE_LOG", log.as_os_str())]) {
            let _ = std::fs::remove_file(&log);
            return;
        }
        let dir = folder("address-log", &["a.png"]);
        let mut h = Harness::new(&dir);
        let ctx = h.ctx.clone();
        for (address, _) in TYPED {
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
        h.app.open_source(&ctx, &dir.to_string_lossy());
        h.until(|a| a.listings.get(&a.dir).is_some_and(Result::is_ok), "the folder that is there");
        let text = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
        for (address, told) in TYPED {
            assert!(text.contains(&format!("open source {told}\n")) && text.contains(&format!("handed over: {told}\n")), "{address} not told as {told}:\n{text}");
        }
        assert!(text.contains("cannot be opened") && text.contains("open failed") && text.contains("listing not read"), "{text}");
        assert!(text.contains(&format!("open source {:?}", dir.to_string_lossy())), "{text}");
        // Without the time and the process at the start of each line.
        let lines = text.lines().map(|l| l.split_once("] ").map_or(l, |(_, l)| l).to_lowercase());
        let named: Vec<String> = lines.filter(|l| ["u5er", "q7x", "zk9w", "w0rd", "40123", "99999", "127.0.0.1", ":12", "nas.example"].iter().any(|p| l.contains(p))).collect();
        assert!(named.is_empty(), "{named:#?}");
    }

    /// Once a folder of the server is read, the lines name it, without the password; the parts
    /// of an address that never opened stay out.
    #[test]
    fn a_place_that_opened_is_named() {
        let log = std::env::temp_dir().join(format!("eyecansee-address-opened-{}.log", std::process::id()));
        if crate::audit_family_1::own_folder_with("address_log::tests::a_place_that_opened_is_named", &[("EYECANSEE_LOG", log.as_os_str())]) {
            let _ = std::fs::remove_file(&log);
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
        let text = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
        let lines: Vec<&str> = text.lines().filter_map(|l| l.split_once("] ")).map(|(_, l)| l).collect();
        assert_eq!(lines, ["folder {:?}", "folder \"Foto/\""]);
    }
}
