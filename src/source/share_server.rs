//! The server of a network folder, for one line of the diagnostic log: a folder of a server whose
//! address is in the 100.64.0.0/10 range (shared address space, RFC 6598: some private networks
//! and the carrier-grade NAT of some Internet providers) or whose name ends in ".ts.net". A plain
//! fact for whoever reads the log, written once per server for each run, only with the log on.
//! Network folders are `\\server\share\…` paths on Windows and cifs, smb3 or nfs mounts on Linux.

use std::collections::BTreeSet;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::Path;
use std::sync::Mutex;

/// Servers already looked at in this run, by name in small letters (`\\NAS` and `\\nas` are one).
static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Writes the log line of the network folder holding the local folder `folder`, once per server
/// for each run; the server's name is resolved in a thread of its own, so the listing does not
/// wait for it. Nothing with the log off, nothing for a name that cannot be resolved (unless the
/// name alone says it).
pub(super) fn note(folder: &Path) {
    if !crate::logging::log_enabled() {
        return;
    }
    let Some((shown, host)) = server_of(&folder.to_string_lossy()) else { return };
    if !SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(host.to_ascii_lowercase()) {
        return;
    }
    std::thread::spawn(move || {
        let addrs: Vec<IpAddr> = (host.as_str(), 445).to_socket_addrs().map(|a| a.map(|s| s.ip()).collect()).unwrap_or_default();
        if let Some(line) = line(&shown, &host, &addrs) {
            log!("{line}");
        }
    });
}

/// The network folder (as shown in the log) and the server of a local folder: on Windows from
/// its UNC path, as `\\server\share`.
#[cfg(windows)]
fn server_of(folder: &str) -> Option<(String, String)> {
    let (server, share) = unc_share(folder)?;
    Some((format!(r"\\{server}\{share}"), server.to_string()))
}

/// The network folder (the mount's source) and the server of a local folder: on Linux from the
/// cifs, smb3 or nfs mount holding it.
#[cfg(target_os = "linux")]
fn server_of(folder: &str) -> Option<(String, String)> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").ok()?;
    let (source, fstype) = mount_of(&mounts, folder)?;
    let server = mount_server(&source, &fstype)?.to_string();
    Some((source, server))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn server_of(_: &str) -> Option<(String, String)> {
    None
}

/// An address in 100.64.0.0/10 (100.64.0.0 to 100.127.255.255). IPv6 addresses are left out.
fn in_range(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v4) if v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]))
}

/// A server name ending in ".ts.net", in any case.
fn ts_net(host: &str) -> bool {
    host.trim_end_matches('.').to_ascii_lowercase().ends_with(".ts.net")
}

/// Server and share of a UNC path: `\\server\share\…`, `\\?\UNC\server\share\…`, with "\" or
/// "/". A path with a drive letter or a device path (`\\?\C:\`, `\\.\…`) has none.
fn unc_share(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix(r"\\").or_else(|| path.strip_prefix("//"))?;
    let mut parts = rest.split(['\\', '/']);
    let mut server = parts.next()?;
    if server == "?" {
        if !parts.next()?.eq_ignore_ascii_case("UNC") {
            return None;
        }
        server = parts.next()?;
    }
    let share = parts.next()?;
    (!matches!(server, "" | "." | "?") && !share.is_empty()).then_some((server, share))
}

/// Source and file system type of the mount holding `path`, from the text of `/proc/self/mounts`:
/// the longest mount point that is `path` or one of its parents (the later line when two are
/// equal), with the octal escapes of the table (`\040` for a space) read back.
#[cfg(any(target_os = "linux", test))]
fn mount_of(mounts: &str, path: &str) -> Option<(String, String)> {
    let mut best: Option<(usize, String, String)> = None;
    for l in mounts.lines() {
        let mut fields = l.split(' ');
        let (Some(source), Some(point), Some(fstype)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let point = unescape(point);
        let under = point == "/" || path == point || path.strip_prefix(point.as_str()).is_some_and(|r| r.starts_with('/'));
        if under && best.as_ref().is_none_or(|b| point.len() >= b.0) {
            best = Some((point.len(), unescape(source), fstype.to_string()));
        }
    }
    best.map(|(_, source, fstype)| (source, fstype))
}

/// A field of `/proc/self/mounts` with its octal escapes (`\040`, `\011`, `\012`, `\134`) read back.
#[cfg(any(target_os = "linux", test))]
fn unescape(field: &str) -> String {
    let (bytes, mut out, mut i) = (field.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let octal = field.get(i + 1..i + 4).filter(|o| bytes[i] == b'\\' && o.bytes().all(|b| (b'0'..=b'7').contains(&b)));
        match octal.and_then(|o| u8::from_str_radix(o, 8).ok()) {
            Some(b) => {
                out.push(b);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The server of a network mount: `//server/share` for cifs and smb3, `server:/path` (or
/// `[address]:/path`) for nfs and nfs4; other file systems have none.
#[cfg(any(target_os = "linux", test))]
fn mount_server<'a>(source: &'a str, fstype: &str) -> Option<&'a str> {
    match fstype {
        "cifs" | "smb3" => unc_share(source).map(|(server, _)| server),
        "nfs" | "nfs4" => {
            let (host, _) = match source.strip_prefix('[') {
                Some(rest) => rest.split_once("]:")?,
                None => source.split_once(':')?,
            };
            (!host.is_empty()).then_some(host)
        }
        _ => None,
    }
}

/// The log line for the network folder `shown` on `host`, with the addresses `host` resolved to:
/// one line whatever the reasons, none when there is no reason.
fn line(shown: &str, host: &str, addrs: &[IpAddr]) -> Option<String> {
    let mut why = Vec::new();
    if let Some(ip) = addrs.iter().find(|ip| in_range(**ip)) {
        why.push(format!("server address {ip}, in the 100.64/10 range"));
    }
    if ts_net(host) {
        why.push("name ends in .ts.net".to_string());
    }
    (!why.is_empty()).then(|| format!("network folder \"{shown}\": {}", why.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn the_100_64_range() {
        assert!(!in_range(ip("100.63.255.255")));
        assert!(in_range(ip("100.64.0.0")));
        assert!(in_range(ip("100.70.1.2")));
        assert!(in_range(ip("100.127.255.255")));
        assert!(!in_range(ip("100.128.0.0")));
        assert!(!in_range(ip("192.0.2.10")));
        assert!(!in_range(ip("2001:db8::1")));
        assert!(!in_range(ip("::ffff:100.70.1.2")));
    }

    #[test]
    fn names_ending_in_ts_net() {
        assert!(ts_net("nas.example-net.ts.net"));
        assert!(ts_net("NAS.Example-Net.TS.NET"));
        assert!(ts_net("nas.example-net.ts.net."));
        assert!(!ts_net("nas.lan"));
        assert!(!ts_net("nas.example"));
        assert!(!ts_net("ts.net.example"));
        assert!(!ts_net("notts.net"));
    }

    #[test]
    fn server_and_share_of_a_unc_path() {
        for path in [r"\\nas.example\photos", r"\\nas.example\photos\", r"\\nas.example\photos\2026\trip", r"\\?\UNC\nas.example\photos\", r"\\?\unc\nas.example\photos\2026", "//nas.example/photos/2026", "//?/UNC/nas.example/photos"] {
            assert_eq!(unc_share(path), Some(("nas.example", "photos")), "{path}");
        }
        assert_eq!(unc_share(r"\\100.70.1.2\share"), Some(("100.70.1.2", "share")));
        for path in [r"\\?\C:\", r"C:\photos", r"\\.\PhysicalDrive0", r"\\nas.example", r"\\nas.example\", r"\\", "/home/user/photos", r"\\?\UNC\nas.example"] {
            assert_eq!(unc_share(path), None, "{path}");
        }
    }

    const MOUNTS: &str = "\
/dev/nvme0n1p3 / btrfs rw,relatime 0 0
/dev/nvme0n1p3 /home btrfs rw,relatime 0 0
//nas.example/photos /mnt/nas cifs rw,vers=3.1.1 0 0
100.70.1.2:/export/video /mnt/nas2 nfs4 rw,vers=4.2 0 0
//nas.example/my\\040pictures /mnt/my\\040share smb3 rw 0 0
[fd00::5]:/export /mnt/v6 nfs rw 0 0
//nas.example/old /mnt/nas cifs rw 0 0
";

    #[test]
    fn the_mount_of_a_folder() {
        let of = |path| mount_of(MOUNTS, path);
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        // The later of two mounts on the same point covers the first.
        assert_eq!(of("/mnt/nas/2026/trip"), pair("//nas.example/old", "cifs"));
        assert_eq!(of("/mnt/nas"), pair("//nas.example/old", "cifs"));
        assert_eq!(of("/mnt/nas2/films"), pair("100.70.1.2:/export/video", "nfs4"));
        assert_eq!(of("/mnt/my share/x"), pair("//nas.example/my pictures", "smb3"));
        assert_eq!(of("/mnt/nasty"), pair("/dev/nvme0n1p3", "btrfs"));
        assert_eq!(of("/home/user/photos"), pair("/dev/nvme0n1p3", "btrfs"));
        assert_eq!(mount_of("", "/home"), None);
    }

    #[test]
    fn the_server_of_a_mount() {
        assert_eq!(mount_server("//nas.example/photos", "cifs"), Some("nas.example"));
        assert_eq!(mount_server("//100.70.1.2/photos", "smb3"), Some("100.70.1.2"));
        assert_eq!(mount_server("nas.example:/export/video", "nfs"), Some("nas.example"));
        assert_eq!(mount_server("100.70.1.2:/export", "nfs4"), Some("100.70.1.2"));
        assert_eq!(mount_server("[fd00::5]:/export", "nfs"), Some("fd00::5"));
        assert_eq!(mount_server("/dev/nvme0n1p3", "btrfs"), None);
        assert_eq!(mount_server("//nas.example/photos", "fuse.sshfs"), None);
        assert_eq!(mount_server("photos", "cifs"), None);
        assert_eq!(mount_server("/export", "nfs"), None);
    }

    #[test]
    fn the_log_line() {
        let shown = r"\\nas.example\photos";
        assert_eq!(line(shown, "nas.example", &[ip("fd00::5"), ip("192.0.2.10"), ip("100.70.1.2")]).as_deref(), Some(r#"network folder "\\nas.example\photos": server address 100.70.1.2, in the 100.64/10 range"#));
        assert_eq!(line(shown, "nas.example-net.ts.net", &[]).as_deref(), Some(r#"network folder "\\nas.example\photos": name ends in .ts.net"#));
        // Both: one line.
        assert_eq!(line(shown, "NAS.example-net.ts.net", &[ip("100.70.1.2")]).as_deref(), Some(r#"network folder "\\nas.example\photos": server address 100.70.1.2, in the 100.64/10 range, name ends in .ts.net"#));
        assert_eq!(line(shown, "nas.example", &[ip("192.0.2.10")]), None);
        assert_eq!(line(shown, "nas.example", &[]), None);
    }
}
