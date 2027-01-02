//! The Network block of the left panel (#429): the shared folders of the network this computer
//! already reaches, and those opened lately by their address. On Linux the shares mounted as
//! folders (SMB, NFS, sshfs and the like, from /proc/self/mounts) and those the desktop opened
//! through gvfs (`smb-share:`, `sftp:`…); on Windows the network drives mapped to a letter. The
//! shares opened by address (`\\nas\Media\Films`) are remembered as the share alone
//! (`\\nas\Media`), the latest first. Nothing here reads a share itself: a server that is off
//! cannot stop the panel, only the click that opens it. No looking for the computers of the
//! network, no login from here: the system connects the share, as before.
//! Without the interface.

use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui::Context;

use crate::loader::Msg;

/// The shares opened by address kept in the panel.
pub const RECENT_MAX: usize = 10;

/// A shared folder of the network this computer reaches now.
#[derive(Clone, PartialEq, Debug)]
pub struct Share {
    /// As the panel shows it: "Media (nas)" on Linux, "Media (\\nas) (Z:)" on Windows.
    pub name: String,
    /// The folder that opens it, ending in a separator: "/mnt/nas/", "Z:\".
    pub path: String,
    /// The share behind a mapped drive ("\\nas\Media"), so a recent one is not shown twice.
    pub unc: Option<String>,
}

/// The gvfs mounts that are shares of the network; phones and cameras (mtp, gphoto2, afc) stay
/// in the Devices block.
const GVFS_KINDS: &[&str] = &["smb-share", "sftp", "ftp", "ftps", "dav", "davs", "nfs", "afp-volume"];

/// The shared folders mounted as folders in `mounts` (/proc/self/mounts): a file system of the
/// network (`devices::network_kind`) but gvfs' own (its shares are its entries, `gvfs_share`), each
/// mount point once (an NFS share mounted by autofs is listed by its `nfs` line only).
// On Windows only its test uses it.
#[cfg_attr(windows, allow(dead_code))]
fn mounted_in(mounts: &str) -> Vec<Share> {
    let mut seen = std::collections::HashSet::new();
    let mut shares = Vec::new();
    for line in mounts.lines() {
        let mut f = line.split(' ');
        let (Some(source), Some(mount), Some(kind)) = (f.next(), f.next(), f.next()) else { continue };
        if kind == "fuse.gvfsd-fuse" || !crate::devices::network_kind(kind) {
            continue;
        }
        let mount = crate::devices::unescape_mount(mount);
        if !seen.insert(mount.clone()) {
            continue;
        }
        let name = mount_name(&crate::devices::unescape_mount(source), &mount);
        shares.push(Share { name, path: format!("{}/", mount.trim_end_matches('/')), unc: None });
    }
    shares
}

/// The name of a mounted share from what it mounts: "photos (nas)" for `//nas/photos` (SMB),
/// `nas:/export/photos` (NFS), `me@nas:/photos` (sshfs) or `https://nas/photos` (WebDAV); the
/// server alone at its top (`nas:`); otherwise the name of the folder it is mounted on.
fn mount_name(source: &str, mount: &str) -> String {
    let url = source.contains("://").then(|| url::Url::parse(source).ok()).flatten();
    let (server, folder) = if let Some(u) = &url {
        (u.host_str().unwrap_or_default().to_string(), u.path().to_string())
    } else if let Some(rest) = source.strip_prefix("//") {
        let (s, f) = rest.split_once('/').unwrap_or((rest, ""));
        (s.to_string(), f.to_string())
    } else if let Some((host, path)) = source.split_once(':') {
        (host.rsplit('@').next().unwrap_or(host).to_string(), path.to_string())
    } else {
        (String::new(), String::new())
    };
    let folder = folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    match (server.is_empty(), folder.is_empty()) {
        (true, _) => std::path::Path::new(mount).file_name().map_or(mount.to_string(), |n| n.to_string_lossy().into_owned()),
        (false, true) => server,
        (false, false) => format!("{folder} ({server})"),
    }
}

/// A share the desktop opened through gvfs, from its entry in the gvfs folder `gvfs`:
/// "smb-share:server=nas,share=photos" → "photos (nas)", "sftp:host=nas,user=me" → "nas".
/// `None` for phones, cameras and anything else. Also the made-up shares of the guide's pictures
/// (`made_up`).
fn gvfs_share(gvfs: &str, entry: &str) -> Option<Share> {
    let (kind, keys) = entry.split_once(':')?;
    if !GVFS_KINDS.contains(&kind) {
        return None;
    }
    let decode = |v: &str| percent_encoding::percent_decode_str(v).decode_utf8_lossy().into_owned();
    let key = |k: &str| keys.split(',').find_map(|kv| kv.strip_prefix(k)?.strip_prefix('=')).map(decode);
    let server = key("server").or_else(|| key("host")).filter(|s| !s.is_empty())?;
    let folder = key("share").or_else(|| key("volume")).or_else(|| key("prefix").map(|p| p.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string()));
    let name = match folder.filter(|f| !f.is_empty()) {
        Some(f) => format!("{f} ({server})"),
        None => server,
    };
    Some(Share { name, path: format!("{}/{entry}/", gvfs.trim_end_matches('/')), unc: None })
}

/// The name of a mapped drive, as File Explorer writes it: "Media (\\nas) (Z:)" for `\\nas\Media`,
/// "Films (\\nas\Media) (Z:)" for a folder inside a share; "Z:" when the share is not known.
// On Linux only its test uses it.
#[cfg_attr(not(windows), allow(dead_code))]
fn drive_name(letter: char, unc: Option<&str>) -> String {
    match unc.map(|u| u.trim_end_matches('\\')).and_then(|u| u.rsplit_once('\\')).filter(|(at, last)| at.len() > 1 && !last.is_empty()) {
        Some((at, last)) => format!("{last} ({at}) ({letter}:)"),
        None => format!("{letter}:"),
    }
}

/// Linux: the mount point of the share of `shares` that holds the folder `dir` of this computer
/// (written from "/", as its sources write it: `mnt/nas-prova/Films/`), the innermost one;
/// `None` for a folder on no share. Only the names are compared: a share that does not answer
/// cannot stop the drag that asks (#429).
pub fn mount_holding<'a>(shares: &'a [Share], dir: &str) -> Option<&'a str> {
    let dir = format!("{}/", dir.trim_matches('/'));
    let inside = |s: &&Share| {
        let at = s.path.trim_matches('/');
        !at.is_empty() && dir.starts_with(&format!("{at}/"))
    };
    shares.iter().filter(inside).map(|s| s.path.as_str()).max_by_key(|p| p.len())
}

/// The share (`\\server\share`) of a path on it: `\\nas\Media\Films` and `\\?\UNC\nas\Media\Films`
/// give `\\nas\Media`, as does `UNC\nas\Media\` (what `source::shown_path` gave for a share before
/// it wrote `\\nas\Media\`). `None` for any other path, also `\\?\C:\…` and `\\.\…`.
pub fn share_of(address: &str) -> Option<String> {
    split_share(address).map(|(share, _)| share)
}

/// `share_of`, and whether the path goes on below the share (`\\nas\Media\Films`: `true`).
fn split_share(address: &str) -> Option<(String, bool)> {
    let starts = |prefix: &str| address.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix));
    let rest = if starts(r"\\?\UNC\") {
        &address[8..]
    } else if starts(r"UNC\") {
        &address[4..]
    } else if address.starts_with(r"\\") && !starts(r"\\?\") && !starts(r"\\.\") {
        &address[2..]
    } else {
        return None;
    };
    let mut parts = rest.split(['\\', '/']);
    let server = parts.next().filter(|s| !s.is_empty())?;
    let share = parts.next().filter(|s| !s.is_empty())?;
    Some((format!(r"\\{server}\{share}"), parts.any(|p| !p.is_empty())))
}

/// Under a row of the Network block, as under a disk (Piero, 9/12): the folder last open inside
/// the share at `at` (the row's address, then the share behind a mapped drive), from `last` (the
/// panel's last folders, by the place they were open in, `App::last_dirs`): its address and the
/// part shown under the row. `None` at the share's top or with nothing there. Capitals and a
/// separator at the end not told apart: `\\nas\Media` is the place `\\nas\Media\`.
pub fn last_inside(last: &std::collections::HashMap<String, String>, at: &[&str]) -> Option<(String, String)> {
    let top = |p: &str| share_key(p).unwrap_or_else(|| p.trim_end_matches(['/', '\\']).to_lowercase());
    at.iter().filter(|a| !top(a).is_empty()).find_map(|a| {
        let (key, full) = last.iter().find(|(k, _)| !k.contains("://") && top(k) == top(a))?;
        let rest = full.get(key.len()..)?.trim_matches(['/', '\\']);
        (!rest.is_empty()).then(|| (full.clone(), rest.to_string()))
    })
}

/// The share to remember of an address opened (`address`, as given), from the address itself or
/// its source's `base` (`\\nas\Media\`), or from the folder its source really reads (`root`:
/// `\\?\UNC\nas\Media\` behind a network drive `Z:\`) only when the drive leads to the share
/// itself: a drive mapped to a folder inside it (`net use Y: \\nas\Media\Films`) added a row
/// `\\nas\Media` nobody opened (R5 of 9/12).
pub fn to_remember(address: &str, base: &str, root: &str) -> Option<String> {
    let whole = || split_share(root).filter(|(_, deeper)| !deeper).map(|(share, _)| share);
    share_of(address).or_else(|| share_of(base)).or_else(whole)
}

/// The same share, capitals or not: Windows does not tell them apart; also written with "/" or
/// with "\" at the end (`share_key`).
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase() || share_key(a).is_some_and(|k| share_key(b) == Some(k))
}

/// A path on a network share (`\\nas\Media\Films`, also `//nas/Media/Films/`) as Windows reads
/// it, to tell whether two are the same place: "\" for "/", none at the end, small letters.
/// `None` for a path not on a share. A share opened at its root shows `\\nas\Media\` since 9/12,
/// `\\nas\Media` before: what was kept of it then is the same place.
pub fn share_key(path: &str) -> Option<String> {
    let path = path.trim().replace('/', "\\");
    share_of(&path)?;
    Some(path.trim_end_matches('\\').to_lowercase())
}

/// `share` opened now: first in `recent`, once, as last written; at most `RECENT_MAX`. Whether
/// the list changed.
pub fn remember(recent: &mut Vec<String>, share: &str) -> bool {
    if recent.first().is_some_and(|s| s == share) && recent.len() <= RECENT_MAX {
        return false;
    }
    recent.retain(|s| !same(s, share));
    recent.insert(0, share.to_string());
    recent.truncate(RECENT_MAX);
    true
}

/// "Remove from the list": out of `recent`, and among the `removed` ones (`may_remember`).
pub fn forget(recent: &mut Vec<String>, removed: &mut Vec<String>, share: &str) {
    recent.retain(|s| !same(s, share));
    if !removed.iter().any(|s| same(s, share)) {
        removed.push(share.to_string());
    }
}

/// Whether `share`, just opened, may go among the recent ones: not if the user removed it from
/// the list (`removed`), unless they opened it now from its own address (`chosen`: the share of
/// what they typed or picked, `chosen_share`); then it is no longer one of the removed ones.
/// A removed share came back at the start ("remember location") and through a drive letter
/// mapped to it (R4 of 9/12, Piero's choice A).
pub fn may_remember(removed: &mut Vec<String>, share: &str, chosen: Option<&str>) -> bool {
    if !removed.iter().any(|s| same(s, share)) {
        return true;
    }
    if !chosen.is_some_and(|c| same(c, share)) {
        return false;
    }
    removed.retain(|s| !same(s, share));
    true
}

/// The share of an address the user opens by its own address (address bar, Open location, a
/// bookmark, a row of the panel): `\\nas\Media\Films`, also typed `//nas/Media/Films`. Not a
/// drive letter's (`Z:\`), not a link's.
pub fn chosen_share(address: &str) -> Option<String> {
    share_of(&address.trim().replace('/', "\\"))
}

/// The recent shares the panel shows: not those of a mapped drive in `mounted`, already there
/// under their letter; at most `RECENT_MAX` (two windows may each have added some).
pub fn recent_shown(recent: &[String], mounted: &[Share]) -> Vec<String> {
    let mapped = |r: &String| mounted.iter().filter_map(|m| m.unc.as_deref()).any(|u| same(u.trim_end_matches('\\'), r));
    recent.iter().filter(|r| !mapped(r)).take(RECENT_MAX).cloned().collect()
}

/// The shares of the network this computer reaches now, by name. In the guide's pictures only the
/// made-up ones of the scene (`made_up`): the shares of the computer taking them must not show there.
pub fn scan() -> Vec<Share> {
    if cfg!(feature = "shots") {
        return made_up(&scene_shares());
    }
    #[cfg(windows)]
    let mut shares = mapped_drives();
    #[cfg(not(windows))]
    let mut shares = mounted_and_gvfs();
    shares.sort_by_key(|s| s.name.to_lowercase());
    shares
}

/// The guide's pictures (feature `shots`): `shares` of the made-up server `nas`, as gvfs shows a
/// share the desktop opened (`photos (nas)`); their folders are never read.
fn made_up(shares: &[String]) -> Vec<Share> {
    shares.iter().filter_map(|s| gvfs_share("/run/user/1000/gvfs", &format!("smb-share:server=nas,share={s}"))).collect()
}

/// The shares the scene of the guide's pictures names (`shots::network`); none elsewhere.
fn scene_shares() -> Vec<String> {
    #[cfg(feature = "shots")]
    return crate::shots::network();
    #[cfg(not(feature = "shots"))]
    Vec::new()
}

/// Linux: the shares mounted as folders, then those of gvfs. Only the names of gvfs' entries are
/// read, as for the phones (`devices::scan`).
#[cfg(not(windows))]
fn mounted_and_gvfs() -> Vec<Share> {
    let mut shares = std::fs::read_to_string("/proc/self/mounts").map(|m| mounted_in(&m)).unwrap_or_default();
    if let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") {
        let gvfs = std::path::Path::new(&run).join("gvfs");
        let entries = std::fs::read_dir(&gvfs).into_iter().flatten().flatten();
        shares.extend(entries.filter_map(|e| gvfs_share(&gvfs.to_string_lossy(), &e.file_name().to_string_lossy())));
    }
    shares
}

/// Windows: the drive letters of the network (`DRIVE_REMOTE`) and the share behind each
/// (`WNetGetConnectionW`, which answers also for a drive not connected now). The drive itself is
/// never read: a server that is off would hold the scan.
#[cfg(windows)]
fn mapped_drives() -> Vec<Share> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_REMOTE: u32 = 4;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY: a plain call without arguments.
    let mask = unsafe { GetLogicalDrives() };
    let mut shares = Vec::new();
    for (i, letter) in ('A'..='Z').enumerate() {
        let root = format!(r"{letter}:\");
        // SAFETY: a NUL-terminated wide string that outlives the call.
        if mask & (1 << i) == 0 || unsafe { GetDriveTypeW(wide(&root).as_ptr()) } != DRIVE_REMOTE {
            continue;
        }
        let unc = drive_share(letter).filter(|u| !u.is_empty());
        shares.push(Share { name: drive_name(letter, unc.as_deref()), path: root, unc });
    }
    shares
}

/// The share a drive letter of the network leads to (`WNetGetConnectionW`, which answers also for
/// a drive not connected now, without reading the drive); `None` for a letter not of the network.
#[cfg(windows)]
fn drive_share(letter: char) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_CONNECTION_UNAVAIL;
    use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
    let name = format!("{letter}:").encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut remote = [0u16; 1024];
    let mut len = remote.len() as u32;
    // SAFETY: a NUL-terminated wide name alive for the call; `remote` is written within `len`
    // characters, the length given.
    let r = unsafe { WNetGetConnectionW(name.as_ptr(), remote.as_mut_ptr(), &mut len) };
    (r == 0 || r == ERROR_CONNECTION_UNAVAIL).then(|| {
        let end = remote.iter().position(|&c| c == 0).unwrap_or(remote.len());
        String::from_utf16_lossy(&remote[..end])
    })
}

/// Off Windows no letter is a drive.
#[cfg(not(any(windows, test)))]
fn drive_share(_: char) -> Option<String> {
    None
}

#[cfg(all(test, not(windows)))]
fn drive_share(letter: char) -> Option<String> {
    DRIVES.lock().unwrap().iter().find(|(l, _)| *l == letter).map(|(_, share)| share.to_string())
}

/// Tests, not on Windows: made-up drives of the network and their shares, for a test in a process of its own.
#[cfg(test)]
pub(crate) static DRIVES: std::sync::Mutex<Vec<(char, &str)>> = std::sync::Mutex::new(Vec::new());

/// Whether a drive letter is one of the network, also a drive not connected now (`drive_share`:
/// the drive is not read); never off Windows.
pub fn network_letter(letter: char) -> bool {
    drive_share(letter).is_some()
}

/// Whether the drive letters `a` and `b` are of the network and lead to one share (`drive_share`: neither is
/// read). One that leads to a folder of the share of the other is not told.
pub(crate) fn one_share(a: char, b: char) -> bool {
    let share = |letter: char| drive_share(letter.to_ascii_uppercase()).filter(|s| !s.is_empty()).map(|s| s.trim_end_matches('\\').to_lowercase());
    share(a).is_some_and(|a| share(b) == Some(a))
}

/// Checks every 2 s, as `devices::watch`, in a thread of its own (a share that does not answer
/// holds only this one), and tells the UI only when the list changes.
pub fn watch(tx: Sender<Msg>, ctx: Context) {
    #[cfg(test)]
    if crate::devices::UNWATCHED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("network".into()).spawn(move || {
        let mut last = None;
        loop {
            let now = scan();
            if last.as_ref() != Some(&now) {
                if tx.send(Msg::Network(now.clone())).is_err() {
                    return;
                }
                ctx.request_repaint();
                last = Some(now);
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(test)]
mod tests {
    // The servers, shares, disks and folders of these tests are made up.
    use super::*;

    /// #429: the shares mounted as folders, with their names; not gvfs' own folder, not the
    /// automounter's line, not a disk, each mount point once.
    #[test]
    fn mounted_shares_from_the_mounts() {
        let mounts = "/dev/nvme0n1p3 / btrfs rw 0 0\n\
            //nas/photos /mnt/nas cifs rw 0 0\n\
            //nas/Sea\\040photos /mnt/sea smb3 rw 0 0\n\
            /etc/auto.nfs /mnt/auto autofs rw 0 0\n\
            box:/export/films /mnt/auto/films nfs4 rw 0 0\n\
            box:/ /mnt/box nfs rw 0 0\n\
            me@host.example: /home/me/host fuse.sshfs rw 0 0\n\
            https://dav.example/remote/files/ /mnt/dav fuse.davfs2 rw 0 0\n\
            gvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse rw 0 0\n\
            /dev/sda1 /mnt/nas/usb ext4 rw 0 0\n\
            //nas/photos /mnt/nas cifs rw 0 0\n";
        let got: Vec<(String, String)> = mounted_in(mounts).into_iter().map(|s| (s.name, s.path)).collect();
        let want = [
            ("photos (nas)", "/mnt/nas/"),
            ("Sea photos (nas)", "/mnt/sea/"),
            ("films (box)", "/mnt/auto/films/"),
            ("box", "/mnt/box/"),
            ("host.example", "/home/me/host/"),
            ("files (dav.example)", "/mnt/dav/"),
        ];
        assert_eq!(got, want.map(|(n, p)| (n.to_string(), p.to_string())));
    }

    /// #429, Piero's list 9: the share holding a folder of this computer, by its mount point, the
    /// innermost; not a folder beside it whose name begins the same.
    #[test]
    fn the_share_holding_a_folder() {
        let share = |path: &str| Share { name: String::new(), path: path.into(), unc: None };
        let shares = [share("/mnt/nas-prova/"), share("/mnt/nas-prova/inner/"), share("/run/user/1000/gvfs/smb-share:server=nas-prova,share=foto/")];
        assert_eq!(mount_holding(&shares, "mnt/nas-prova/"), Some("/mnt/nas-prova/"));
        assert_eq!(mount_holding(&shares, "mnt/nas-prova"), Some("/mnt/nas-prova/"));
        assert_eq!(mount_holding(&shares, "mnt/nas-prova/Films/2024/"), Some("/mnt/nas-prova/"));
        assert_eq!(mount_holding(&shares, "mnt/nas-prova/inner/x/"), Some("/mnt/nas-prova/inner/"));
        assert_eq!(mount_holding(&shares, "run/user/1000/gvfs/smb-share:server=nas-prova,share=foto/a/"), Some("/run/user/1000/gvfs/smb-share:server=nas-prova,share=foto/"));
        assert_eq!(mount_holding(&shares, "mnt/nas-prova2/"), None);
        assert_eq!(mount_holding(&shares, "mnt/"), None);
        assert_eq!(mount_holding(&shares, "home/me/Pictures/"), None);
        assert_eq!(mount_holding(&shares, ""), None);
        assert_eq!(mount_holding(&[share("/")], "home/me/"), None, "a share at / holds nothing");
    }

    /// #429: the shares GNOME opened through gvfs; phones and cameras stay among the devices.
    #[test]
    fn gvfs_shares_by_their_entries() {
        let gvfs = "/run/user/1000/gvfs";
        let share = |entry: &str| gvfs_share(gvfs, entry).map(|s| (s.name, s.path));
        assert_eq!(
            share("smb-share:server=nas,share=photos"),
            Some(("photos (nas)".into(), "/run/user/1000/gvfs/smb-share:server=nas,share=photos/".into()))
        );
        assert_eq!(share("smb-share:domain=HOME,server=nas,share=my%20films,user=me").map(|s| s.0), Some("my films (nas)".into()));
        assert_eq!(share("sftp:host=box.example,user=me").map(|s| s.0), Some("box.example".into()));
        assert_eq!(share("dav:host=dav.example,ssl=true,prefix=%2Fremote%2Ffiles").map(|s| s.0), Some("files (dav.example)".into()));
        for entry in ["mtp:host=Phone_ABCD1234EFGH", "gphoto2:host=Camera", "afc:host=00008030-001", "smb-share:share=x", "trash"] {
            assert_eq!(share(entry), None, "{entry}");
        }
    }

    /// #429: the made-up shares of the guide's pictures, named as gvfs names a share of `nas`.
    #[test]
    fn made_up_shares_of_the_pictures() {
        let names: Vec<String> = made_up(&["media".into(), "foto".into()]).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["media (nas)", "foto (nas)"]);
        assert!(scene_shares().is_empty() || cfg!(feature = "shots"));
    }

    #[test]
    fn the_share_of_a_path() {
        let share = Some(r"\\nas\Media".to_string());
        for path in [r"\\nas\Media", r"\\nas\Media\", r"\\nas\Media\Films\2024", r"\\?\UNC\nas\Media\Films", r"\\?\unc\nas\Media", r"UNC\nas\Media\", r"\\nas\Media/Films"] {
            assert_eq!(share_of(path), share, "{path}");
        }
        for path in [r"C:\Users", r"\\?\C:\Users", r"\\.\PhysicalDrive0", r"\\nas", r"\\nas\", r"\\", "/mnt/nas", "//nas/Media", "sftp://nas/Media", ""] {
            assert_eq!(share_of(path), None, "{path}");
        }
    }

    /// R5 of 9/12: a share is remembered by its address, or by a drive that leads to the share
    /// itself; a drive mapped to a folder inside it adds no row of the whole share.
    /// A share opened at its root has the base `\\nas-prova\foto\` (Windows 11, 9/12; before
    /// `\\nas-prova\foto`). What was kept of it before, written with or without the "\" at the
    /// end, with "/" or in other capitals, is the same share: a recent one is not added twice, a
    /// removed one stays removed when the share comes back by its drive at the start, the folder
    /// last open under its row is found.
    #[test]
    fn a_share_kept_before_is_the_same() {
        let saved = [r"\\nas-prova\foto", "//nas-prova/foto", r"\\NAS-PROVA\Foto", r"\\nas-prova\foto\"];
        let opened = to_remember(r"\\nas-prova\foto\", r"\\nas-prova\foto\", r"\\?\UNC\nas-prova\foto\").unwrap();
        for s in saved {
            let mut recent = vec![s.to_string()];
            remember(&mut recent, &opened);
            assert_eq!(recent.len(), 1, "{s}: added twice");
            for root in [r"\\?\UNC\nas-prova\foto", r"\\?\UNC\nas-prova\foto\"] {
                let share = to_remember(r"Z:\", r"Z:\", root).unwrap();
                let mut removed = vec![s.to_string()];
                assert!(!may_remember(&mut removed, &share, None), "{s}: removed, back by its drive from {root}");
                assert_eq!(removed.len(), 1);
            }
            let last = std::collections::HashMap::from([(r"\\nas-prova\foto\".to_string(), r"\\nas-prova\foto\Film/".to_string())]);
            assert_eq!(last_inside(&last, &[s]).map(|(_, under)| under).as_deref(), Some("Film"), "{s}");
        }
        assert!(!same("//nas-prova/foto", r"\\nas-prova\fotografie"));
    }

    #[test]
    fn the_share_remembered_of_an_address() {
        let share = Some(r"\\nas-prova\foto".to_string());
        assert_eq!(to_remember(r"\\nas-prova\foto\Film", r"\\nas-prova\foto\", r"\\?\UNC\nas-prova\foto\"), share);
        assert_eq!(to_remember("//nas-prova/foto/Film", r"\\nas-prova\foto\", r"\\?\UNC\nas-prova\foto\"), share, "typed with slashes");
        assert_eq!(to_remember(r"Z:\Film", r"Z:\", r"\\?\UNC\nas-prova\foto\"), share, "a drive mapped to the share");
        assert_eq!(to_remember(r"Z:\", r"Z:\", r"\\?\UNC\nas-prova\foto"), share);
        assert_eq!(to_remember(r"Y:\", r"Y:\", r"\\?\UNC\nas-prova\foto\Film\"), None, "a drive mapped to a folder of the share");
        assert_eq!(to_remember(r"Y:\2024", r"Y:\", r"\\?\UNC\nas-prova\foto\Film"), None);
        assert_eq!(to_remember(r"C:\Users", r"C:\", r"\\?\C:\"), None);
        assert_eq!(to_remember("/home/me", "/", "/"), None);
    }

    /// #429: the recent shares: the latest first, once whatever its capitals (written as the
    /// last time), at most ten; "Remove from the list"; those of a mapped drive not shown again.
    #[test]
    fn the_recent_shares() {
        let mut recent = Vec::new();
        assert!(remember(&mut recent, r"\\nas\Media"));
        assert!(remember(&mut recent, r"\\nas\Photos"));
        assert!(remember(&mut recent, r"\\NAS\media"));
        assert_eq!(recent, [r"\\NAS\media", r"\\nas\Photos"]);
        assert!(!remember(&mut recent, r"\\NAS\media"), "the first again changes nothing");
        for i in 0..12 {
            remember(&mut recent, &format!(r"\\box\share{i}"));
        }
        assert_eq!(recent.len(), RECENT_MAX);
        assert_eq!(recent[0], r"\\box\share11");
        assert!(!recent.iter().any(|r| r.contains("nas")), "the oldest go: {recent:?}");
        let mut removed = Vec::new();
        forget(&mut recent, &mut removed, r"\\BOX\Share11");
        forget(&mut recent, &mut removed, r"\\box\share11");
        assert_eq!(removed, [r"\\BOX\Share11"], "removed once");
        assert_eq!(recent[0], r"\\box\share10");
        assert_eq!(recent.len(), RECENT_MAX - 1);
        let mapped = [Share { name: drive_name('Z', Some(r"\\Box\Share10")), path: r"Z:\".into(), unc: Some(r"\\Box\Share10".into()) }];
        let shown = recent_shown(&recent, &mapped);
        assert_eq!(shown.len(), RECENT_MAX - 2);
        assert_eq!(shown[0], r"\\box\share9");
        let many: Vec<String> = (0..15).map(|i| format!(r"\\x\{i}")).collect();
        assert_eq!(recent_shown(&many, &[]).len(), RECENT_MAX);
    }

    /// R4 of 9/12 (Piero's choice A): a share removed from the list is not remembered again by an
    /// open that is not from its own address (the start, a drive letter, a link: `chosen` none or
    /// another share); opened from its own address it is, and is no longer a removed one.
    #[test]
    fn a_removed_share_comes_back_only_from_its_address() {
        let foto = r"\\nas-prova\foto";
        let mut removed = vec![foto.to_string()];
        assert!(may_remember(&mut removed, r"\\nas-prova\media", None), "one never removed");
        assert!(!may_remember(&mut removed, foto, None), "the start, a drive letter");
        assert!(!may_remember(&mut removed, foto, Some(r"\\nas-prova\media")), "another share chosen");
        assert_eq!(removed, [foto]);
        assert!(may_remember(&mut removed, foto, Some(r"\\NAS-PROVA\Foto")), "its own address");
        assert!(removed.is_empty());
        assert_eq!(chosen_share(r" \\nas-prova\foto\Film "), Some(foto.to_string()));
        assert_eq!(chosen_share("//nas-prova/foto/Film"), Some(foto.to_string()));
        for address in [r"Z:\Film", r"C:\NAS", "sftp://nas-prova/foto", "/mnt/nas-prova"] {
            assert_eq!(chosen_share(address), None, "{address}");
        }
    }

    /// #429: a mapped drive named as File Explorer names it.
    #[test]
    fn mapped_drive_names() {
        assert_eq!(drive_name('Z', Some(r"\\nas\Media")), r"Media (\\nas) (Z:)");
        assert_eq!(drive_name('Y', Some(r"\\nas\Media\Films\")), r"Films (\\nas\Media) (Y:)");
        assert_eq!(drive_name('X', None), "X:");
        assert_eq!(drive_name('X', Some("")), "X:");
    }
}
