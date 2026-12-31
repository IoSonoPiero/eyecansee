//! Connected external devices: disks, USB sticks and SD cards, phones and cameras.
//! On Linux the system usually mounts them (udisks and gvfs): here we look at where it puts them
//! and browse them as local folders. Phones are opened directly over MTP (`mtp.rs`), even when
//! gvfs has mounted them; the gvfs mount remains for iPhones and as a fallback.
//! On Windows: drives from their letters (`drives`), phones via WPD.
//! Measured on 2026-10-20 on a phone in PTP mode via gvfs: listing a folder 0.2-0.6 s,
//! reading ~29 MB/s.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui::Context;
use percent_encoding::percent_decode_str;

use crate::loader::Msg;

mod internal;
#[cfg(target_os = "linux")]
pub(crate) use internal::numbered_inside;

#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub name: String,
    /// Absolute path ending in `/`, or `mtp://<serial>/` for the direct connection.
    pub path: String,
    pub phone: bool,
    /// USB serial number, to recognise the same phone when mounted and when connected directly.
    pub serial: Option<String>,
    /// Unmounted external partition (`/dev/sda1`): `path` is empty, a click mounts it.
    pub block: Option<String>,
    /// A disk inside this computer (`C:\`, `/mnt/dati`): goes under "This computer", not among the
    /// devices.
    pub internal: bool,
}

/// gvfs prefixes of phones and cameras; network shares and the like stay out.
const PHONE_SCHEMES: &[&str] = &["mtp", "gphoto2", "afc"];

/// "gphoto2:host=Xiaomi_POCO_X7_Pro_ABCD1234EFGH5678" → ("Xiaomi POCO X7 Pro", serial). The
/// serial is the last word if it is one of `known` (those the direct connection sees, in any
/// case: many are lower case hexadecimal, audit 2.21), or otherwise if it looks like one: at
/// least 8 upper case letters and digits.
fn gvfs_name(entry: &str, known: &[&str]) -> Option<(String, Option<String>)> {
    let (scheme, rest) = entry.split_once(':')?;
    if !PHONE_SCHEMES.contains(&scheme) {
        return None;
    }
    let host = rest.strip_prefix("host=").unwrap_or(rest);
    let host = percent_decode_str(host).decode_utf8_lossy();
    let mut words: Vec<&str> = host.split('_').filter(|w| !w.is_empty()).collect();
    let looks = |w: &str| w.len() >= 8 && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    let serial = |w: &str| known.contains(&w) || looks(w);
    let serial = if words.len() > 1 && words.last().is_some_and(|w| serial(w)) {
        words.pop().map(str::to_string)
    } else {
        None
    };
    Some((words.join(" "), serial))
}

fn entries(dir: &Path) -> Vec<(String, String)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), format!("{}/", e.path().to_string_lossy())))
        .collect()
}

/// Mounted external disks, wherever they are: /run/media or /media (automatic mounting) but also
/// /mnt from fstab (real case: ext4 partition of a USB SSD in /mnt/Linux, 2026-10-20). What counts
/// is the device, not the mount point: external if it sits on USB in /sys, or an SD card.
/// Flatpak: the host's file system is also under /run/host/root, and a disk mounted while the app
/// runs can be listed there first. The path without that prefix is the one the trash (the Path in
/// .trashinfo) and the file manager know (a stick in Silverblue, 2026-11-08; a disk in /mnt, 2026-10-26).
fn host_path(mount: String) -> String {
    match mount.strip_prefix("/run/host/root") {
        Some(p) if p.starts_with('/') && Path::new(p).exists() => p.to_string(),
        _ => mount,
    }
}

/// The labels of the partitions, by device: /dev/disk/by-label/<label> -> ../../sda1.
fn labels() -> HashMap<String, String> {
    let links = std::fs::read_dir("/dev/disk/by-label").into_iter().flatten().flatten();
    links
        .filter_map(|e| {
            let target = std::fs::read_link(e.path()).ok()?;
            let dev = target.file_name()?.to_string_lossy().into_owned();
            Some((dev, unescape_udev(&e.file_name().to_string_lossy())))
        })
        .collect()
}

fn external_disks(mounts: &str, labels: &HashMap<String, String>) -> Vec<Device> {
    let mut seen = std::collections::HashSet::new();
    let mut disks = Vec::new();
    for line in mounts.lines() {
        let mut fields = line.split(' ');
        let (Some(dev), Some(mount)) = (fields.next(), fields.next()) else { continue };
        let Some(dev) = dev.strip_prefix("/dev/") else { continue };
        if !is_external(dev) || !seen.insert(dev.to_string()) {
            continue;
        }
        let mount = host_path(unescape_mount(mount));
        let name = labels.get(dev).cloned().unwrap_or_else(|| {
            Path::new(&mount).file_name().map_or(dev.to_string(), |n| n.to_string_lossy().into_owned())
        });
        let path = format!("{}/", mount.trim_end_matches('/'));
        disks.push(Device { name, path, phone: false, serial: None, block: None, internal: false });
    }
    // External partitions with a file system that are not mounted: for example a partition with
    // a line in /etc/fstab, which the desktop does not mount by itself when plugged in. Type and
    // label from the udev database; encrypted (crypto) and swap stay out.
    for e in std::fs::read_dir("/sys/class/block").into_iter().flatten().flatten() {
        let dev = e.file_name().to_string_lossy().into_owned();
        if seen.contains(&dev) || !is_external(&dev) {
            continue;
        }
        let Ok(numbers) = std::fs::read_to_string(e.path().join("dev")) else { continue };
        let Ok(udev) = std::fs::read_to_string(format!("/run/udev/data/b{}", numbers.trim())) else { continue };
        let prop = |key: &str| udev.lines().find_map(|l| l.strip_prefix(&format!("E:{key}=")).map(str::to_string));
        if prop("ID_FS_USAGE").as_deref() != Some("filesystem") {
            continue;
        }
        let name = prop("ID_FS_LABEL_ENC").map(|l| unescape_udev(&l)).filter(|l| !l.is_empty()).unwrap_or_else(|| dev.clone());
        let block = Some(format!("/dev/{dev}"));
        disks.push(Device { name, path: String::new(), phone: false, serial: None, block, internal: false });
    }
    disks
}

/// Mounts a partition with udisks, like the file manager (honours /etc/fstab; if needed, the
/// system asks for the password with its own dialog). Replies with the mount path.
pub fn mount(block: String, tx: Sender<Msg>, ctx: Context) {
    let _ = std::thread::Builder::new().name("mount".into()).spawn(move || {
        let r = match std::process::Command::new("udisksctl").args(["mount", "-b", &block]).output() {
            // Flatpak: no udisksctl in the runtime, same call over D-Bus.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => mount_dbus(&block),
            // "Mounted /dev/sda1 at /mnt/Linux" (sometimes with a trailing full stop)
            Ok(o) if o.status.success() => {
                let out = String::from_utf8_lossy(&o.stdout);
                out.trim()
                    .strip_prefix(&format!("Mounted {block} at "))
                    .map(|p| p.trim_end_matches('.').to_string())
                    .ok_or_else(|| out.trim().to_string())
            }
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(format!("udisksctl: {e}")),
        };
        // Mounted meanwhile by the desktop (a disk just plugged in, clicked while still dimmed):
        // it is open all the same (2026-10-27).
        let r = r.or_else(|e| already_mounted(&e).ok_or(e)).map_err(not_allowed);
        let _ = tx.send(Msg::Mounted(r));
        ctx.request_repaint();
    });
}

/// UDisks2's refusal for want of the password ("NotAuthorizedDismissed": the system's dialog
/// closed) said in the user's language (`fault::said`), its raw text to the log; any other error
/// as it is.
fn not_allowed(error: String) -> String {
    if !error.contains("org.freedesktop.UDisks2.Error.NotAuthorized") {
        return error;
    }
    log!("mount refused: {error}");
    crate::fault::said("mount-not-allowed", "")
}

/// The mount point in UDisks2's "already mounted" error.
fn already_mounted(error: &str) -> Option<String> {
    let rest = &error[error.find("AlreadyMounted")?..];
    let start = rest.find(" at `")? + 5;
    Some(rest[start..].split('\'').next()?.to_string())
}

/// `udisksctl mount` done with `gdbus` (in the Flatpak runtime). Only sdX and mmcblkN names reach
/// here, which need no escaping in the object path.
fn mount_dbus(block: &str) -> Result<String, String> {
    let name = block.trim_start_matches("/dev/");
    let o = std::process::Command::new("gdbus")
        .args(["call", "--system", "--dest", "org.freedesktop.UDisks2", "--method", "org.freedesktop.UDisks2.Filesystem.Mount"])
        .arg(format!("--object-path=/org/freedesktop/UDisks2/block_devices/{name}"))
        .arg("{}")
        .output()
        .map_err(|e| format!("gdbus: {e}"))?;
    match o.status.success() {
        true => gvariant_path(&String::from_utf8_lossy(&o.stdout)).ok_or_else(|| String::from_utf8_lossy(&o.stdout).trim().to_string()),
        false => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
    }
}

/// `('/run/media/me/Disk',)` → `/run/media/me/Disk` (double quotes when the name has a `'`).
fn gvariant_path(out: &str) -> Option<String> {
    let s = out.trim().strip_prefix('(')?.strip_suffix(",)")?;
    let q = s.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    Some(s.strip_prefix(q)?.strip_suffix(q)?.to_string())
}

fn is_external(dev: &str) -> bool {
    external_in(Path::new("/sys/class/block"), dev)
}

/// Whether `path` is on an external disk, by the mount table and /sys alone.
#[cfg(target_os = "linux")]
pub(crate) fn on_external(path: &Path) -> bool {
    let mounts = crate::mounts::text().unwrap_or_default();
    disk_of(&mounts, &real_on_this_computer(path).to_string_lossy()).is_some_and(|disk| internal::external_below(Path::new("/dev"), Path::new("/sys/class/block"), disk))
}

/// `is_external` with `block` in place of /sys/class/block (a folder made by a test). A disk on
/// USB, or a card in a slot: the memory card driver tells its kind in `device/type`, "SD" for a
/// card, "MMC" for an eMMC, the memory soldered inside cheap laptops and mini PCs, which is no
/// external disk (#303 d). A kind not known stays a card, as every mmcblk was before.
pub(crate) fn external_in(block: &Path, dev: &str) -> bool {
    if let Some(disk) = mmc_disk(dev) {
        return std::fs::read_to_string(block.join(disk).join("device/type")).map_or(true, |kind| kind.trim() != "MMC");
    }
    std::fs::canonicalize(block.join(dev)).is_ok_and(|p| p.to_string_lossy().contains("/usb"))
}

/// The disk of a memory card's block device: `mmcblk0` for `mmcblk0`, its partition `mmcblk0p1`
/// and the eMMC's own areas `mmcblk0boot0` and `mmcblk0rpmb`; `None` for other devices.
fn mmc_disk(dev: &str) -> Option<&str> {
    let digits = dev.strip_prefix("mmcblk")?.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0).then(|| &dev[..6 + digits])
}

/// A device in `old` but no longer in `new` (by path) that holds the folder `current` (absolute,
/// as the address bar shows it): unplugged, or unmounted, with one of its folders open.
pub fn gone_under(old: &[Device], new: &[Device], current: &str) -> bool {
    old.iter()
        .filter(|d| !d.path.is_empty() && !new.iter().any(|n| n.path == d.path))
        .any(|d| current.starts_with(&d.path) || current == d.path.trim_end_matches(['/', '\\']))
}

/// The name of the device the open folder was on, when it is gone (`old` before, `new` after): a
/// phone connected directly by its serial (`base` is `mtp://<serial>/`), a disk, a stick or a
/// mounted phone by its path (`current`, the folder open). `None` when the open folder is not on a
/// device that went.
pub fn unplugged_name(old: &[Device], new: &[Device], base: &str, current: &str) -> Option<String> {
    let serial = base.strip_prefix("mtp://").map(|s| s.trim_end_matches('/'));
    let went = |d: &&Device| match (serial, d.serial.as_deref()) {
        (Some(s), Some(ds)) if s == ds => !new.iter().any(|n| n.serial.as_deref() == Some(s)),
        _ => !d.path.is_empty() && !new.iter().any(|n| n.path == d.path) && (current.starts_with(&d.path) || current == d.path.trim_end_matches(['/', '\\'])),
    };
    old.iter().find(went).map(|d| d.name.clone())
}

/// Tests: each of these folders, a real path, is the top of a disk for `mount_of`.
#[cfg(test)]
pub(crate) static TOPS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Where the disk that holds the absolute `path` of this computer is mounted, the deepest above it
/// as it is written (no link followed): only the mount table is read, never the disk. `None` on
/// Windows, where a disk unplugged takes its root with it.
pub fn mount_of(path: &str) -> Option<String> {
    #[cfg(test)]
    if let Some(top) = TOPS.lock().unwrap().iter().find(|top| std::path::Path::new(path).starts_with(top)) {
        return Some(top.clone());
    }
    let mounts = if cfg!(windows) { return None } else { crate::mounts::text()? };
    mount_in(&mounts, path).map(|(_, mount, _)| mount)
}

/// Is this absolute path on an NTFS disk? (Linux: `ntfs3`, or `fuseblk`, which is ntfs-3g on the
/// usual desktops [Inference: exFAT through FUSE would also match].) There Nautilus does not
/// restore from the trash, not even what GNOME itself put there (2026-10-22): the confirmation says so.
pub fn on_ntfs(path: &str) -> bool {
    std::fs::read_to_string("/proc/self/mounts").is_ok_and(|m| ntfs_in(&m, path))
}

fn ntfs_in(mounts: &str, path: &str) -> bool {
    mount_kind(mounts, path).is_some_and(|kind| matches!(kind, "fuseblk" | "ntfs" | "ntfs3"))
}

/// The type of the file system that holds the absolute `path`, as `mounts` (/proc/self/mounts)
/// says: the one mounted deepest above it.
pub(crate) fn mount_kind<'a>(mounts: &'a str, path: &str) -> Option<&'a str> {
    mount_in(mounts, path).map(|(_, _, kind)| kind)
}

/// What is mounted there (`/dev/sda1`), as `mount_kind`.
pub(crate) fn disk_of<'a>(mounts: &'a str, path: &str) -> Option<&'a str> {
    mount_in(mounts, path).map(|(disk, _, _)| disk)
}

/// The mount of `mount_kind`: what is mounted, where, and its type.
fn mount_in<'a>(mounts: &'a str, path: &str) -> Option<(&'a str, String, &'a str)> {
    let inside = |mount: &str| path == mount || path.starts_with(&format!("{}/", mount.trim_end_matches('/')));
    mounts
        .lines()
        .filter_map(|l| {
            let mut f = l.split(' ');
            let (disk, mount, kind) = (f.next()?, unescape_mount(f.next()?), f.next()?);
            inside(&mount).then_some((disk, mount, kind))
        })
        .max_by_key(|(_, mount, _)| mount.len())
}

/// Is this path of this computer on a share of the network, mounted as a folder (SMB, NFS, sshfs,
/// a share GNOME opened through gvfs, and the like)? Another computer may be writing there
/// (audit F.10 of 27/11). Not a phone or a camera through gvfs: only this computer writes there.
/// Through links, where it really is (a folder `~/NAS` that leads to `/mnt/nas`).
#[cfg(not(windows))]
pub fn on_network(path: &Path) -> bool {
    // Not even looked up: through gvfs every step on a phone can take seconds (FATTI).
    if gvfs_device(&path.to_string_lossy()) {
        return false;
    }
    crate::mounts::text().is_some_and(|m| network_through(&m, path, |p| std::fs::read_link(p).ok()))
}

/// `on_network` asked from the window: on Linux the same (it reads only the mount table and the
/// links of this computer, never the share).
#[cfg(not(windows))]
pub fn on_network_now(path: &Path) -> bool {
    on_network(path)
}

/// Whether `path` leads to a share of the network, by the mount table `mounts` (`lead`).
/// `canonicalize` walked the share too, and on one that did not answer failed (the folder lost
/// its timed reading) or waited, the window still (D6 of 9/12).
#[cfg_attr(windows, allow(dead_code))]
fn network_through(mounts: &str, path: &Path, read_link: impl Fn(&Path) -> Option<std::path::PathBuf>) -> bool {
    let full = lead(mounts, path, read_link);
    let full = full.to_string_lossy();
    !gvfs_device(&full) && mount_kind(mounts, &full).is_some_and(network_kind)
}

/// The folder `path` of this computer where it really is (`~/NAS/Films` → `/mnt/nas-prova/Films`),
/// as `lead` finds it in the mount table of now. For a drag (#429): a link to a share is the share.
pub fn real_on_this_computer(path: &Path) -> std::path::PathBuf {
    let mounts = crate::mounts::text().unwrap_or_default();
    lead(&mounts, path, |p| std::fs::read_link(p).ok())
}

/// Whether `path` leads into an automount not mounted yet: looking at it mounts what is there, often a
/// share whose server may not answer.
pub(crate) fn not_mounted_yet(path: &Path) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let mounts = crate::mounts::text().unwrap_or_default();
    let full = lead(&mounts, path, |p| std::fs::read_link(p).ok());
    mount_kind(&mounts, &full.to_string_lossy()) == Some("autofs")
}

/// Where `path` leads: its items followed one at a time, a link read (`read_link`) only on a file
/// system of this computer, by the mount table `mounts`; from the first item on a share of the
/// network (gvfs too), or an automount, the rest as written, without touching it: a share that does not answer
/// would wait, and through gvfs every step on a phone can take seconds (FATTI).
pub(crate) fn lead(mounts: &str, path: &Path, read_link: impl Fn(&Path) -> Option<std::path::PathBuf>) -> std::path::PathBuf {
    use std::path::{Component, PathBuf};
    let mut todo: Vec<PathBuf> = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()).components().rev().map(|c| PathBuf::from(c.as_os_str())).collect();
    let mut real = PathBuf::from("/");
    // As the kernel, which gives up after 40 links.
    let mut links = 0;
    while let Some(item) = todo.pop() {
        match item.components().next() {
            Some(Component::RootDir) => real = PathBuf::from("/"),
            Some(Component::ParentDir) => _ = real.pop(),
            Some(Component::Normal(name)) => {
                let next = real.join(name);
                // An automount not mounted yet (autofs) neither: looking inside mounts it.
                if mount_kind(mounts, &next.to_string_lossy()).is_some_and(|k| network_kind(k) || k == "autofs") {
                    return todo.iter().rev().fold(next, |p, rest| p.join(rest));
                }
                match read_link(&next).filter(|_| links < 40) {
                    Some(target) => {
                        links += 1;
                        todo.extend(target.components().rev().map(|c| PathBuf::from(c.as_os_str())));
                    }
                    None => real = next,
                }
            }
            _ => {}
        }
    }
    real
}

/// Windows: a network drive, mapped to a letter or a path `\\server\share` (`GetDriveTypeW`, as
/// `recycle_bin::has_recycle_bin`), also one switched off (`remote_root`).
/// Through a link or a junction on a disk of this computer, where the path really is
/// (`win_root::real_root_here`, as Linux does with `canonicalize`): `C:\NAS\Film`, with `C:\NAS` a link to
/// `\\nas\foto`, is on the network (Dischi 2 of 9/12).
#[cfg(windows)]
pub fn on_network(path: &Path) -> bool {
    let (root, kind) = match crate::win_root::real_root_here(path) {
        // Reached through a link: a share, not asked (it may not answer).
        Some((root, true, _)) if unc_root(&root) => return true,
        Some((root, _, kind)) => (root, kind),
        None => match path.ancestors().last() {
            Some(root) => (root.to_string_lossy().into_owned(), None),
            None => return false,
        },
    };
    let kind = kind.unwrap_or_else(|| crate::win_root::drive_kind(root.encode_utf16().collect()));
    let mut known = NETWORK_ROOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let remote = remote_root(&root, kind, &mut known);
    if remote && kind == DRIVE_NO_ROOT_DIR {
        log!("{root:?} not reached: still a share of the network");
    }
    remote
}

/// `on_network` asked from the window, without asking Windows: `GetDriveTypeW` opens the root, and
/// on a share that does not answer waits as long as it (audit of 9/12, item 1). A root
/// `\\server\share\` is of the network; a drive letter as `on_network` last found it, asked when
/// its place was opened (`opening::start`). Through the links on a disk of this computer found
/// then, where the path really is (`win_root::network_here_now`): a folder entered from the grid
/// through `C:\NAS`, a link to a share, is on the network (Dischi 2 of 9/12).
#[cfg(windows)]
pub fn on_network_now(path: &Path) -> bool {
    let known = |root: &str| NETWORK_ROOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&root.to_ascii_lowercase());
    crate::win_root::network_here_now(path, known).unwrap_or_else(|| {
        let Some(root) = path.ancestors().last() else { return false };
        let root = root.to_string_lossy();
        unc_root(&root) || known(&root)
    })
}

/// The roots of paths (`Z:\`, `\\server\share\`) found on the network in this run (`remote_root`).
#[cfg(windows)]
static NETWORK_ROOTS: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// `GetDriveTypeW`: a root that is not there, a drive of the network.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const DRIVE_NO_ROOT_DIR: u32 = 1;
#[cfg_attr(not(windows), allow(dead_code))]
const DRIVE_REMOTE: u32 = 4;

/// Whether the root `root` of a path (`Z:\`, `\\server\share\`) is on the network, `GetDriveTypeW`
/// giving `kind`; `known`: the roots found on the network before, in this run. A share switched
/// off, or a network drive disconnected, gives DRIVE_NO_ROOT_DIR (Windows 11, 9/12): a root
/// `\\server\share\` is of the network all the same, a letter if it was before, so that its
/// folder keeps its timed reading and comes back by itself (`watch::NetworkReread`). A letter
/// given to another disk is forgotten, and one of a disk given to the network by `win_root`.
#[cfg_attr(not(windows), allow(dead_code))]
fn remote_root(root: &str, kind: u32, known: &mut std::collections::BTreeSet<String>) -> bool {
    let key = root.to_ascii_lowercase();
    match kind {
        DRIVE_REMOTE => {
            #[cfg(windows)]
            crate::win_root::forget(root);
            known.insert(key);
            true
        }
        DRIVE_NO_ROOT_DIR => unc_root(root) || known.contains(&key),
        _ => {
            known.remove(&key);
            false
        }
    }
}

/// A root `\\server\share\` (also `\\?\UNC\server\share\`), not a disk's `\\?\C:\` nor a device's `\\.\`;
/// also a whole path under it (`source::paths::missing`).
pub(crate) fn unc_root(root: &str) -> bool {
    let verbatim_unc = root.get(..8).is_some_and(|p| p.eq_ignore_ascii_case(r"\\?\UNC\"));
    verbatim_unc || (root.starts_with(r"\\") && !root.starts_with(r"\\?\") && !root.starts_with(r"\\.\"))
}

// Its test only: a path already real (`network_through` follows the links).
#[cfg(test)]
fn network_in(mounts: &str, path: &str) -> bool {
    !gvfs_device(path) && mount_kind(mounts, path).is_some_and(network_kind)
}

/// A phone or a camera through gvfs: only this computer writes there.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn gvfs_device(path: &str) -> bool {
    // All of them, iPhones (afc) too: one was taken for a share of the network (D8 of 9/12).
    PHONE_SCHEMES.iter().any(|scheme| path.contains(&format!("/gvfs/{scheme}:")))
}

/// A file system of the network, as /proc/self/mounts names it (also gvfs' own, `fuse.gvfsd-fuse`).
pub(crate) fn network_kind(kind: &str) -> bool {
    matches!(kind, "nfs" | "nfs4" | "cifs" | "smb3" | "smbfs" | "ncpfs" | "afs" | "ceph" | "glusterfs" | "9p" | "davfs")
        || kind.strip_prefix("fuse.").is_some_and(|f| matches!(f, "sshfs" | "rclone" | "s3fs" | "curlftpfs" | "glusterfs" | "davfs2" | "gvfsd-fuse"))
}

/// /proc/self/mounts writes spaces and the like in octal: "Sea\040photos" → "Sea photos".
pub(crate) fn unescape_mount(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let octal = b.get(i + 1..i + 4).and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok());
        match (b[i], octal) {
            (b'\\', Some(c)) => {
                out.push(c);
                i += 4;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// udev writes special characters in labels as "\x20".
fn unescape_udev(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'\\' && b.get(i + 1) == Some(&b'x'))
            .then(|| b.get(i + 2..i + 4).and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 16).ok()))
            .flatten();
        match hex {
            Some(c) => {
                out.push(c);
                i += 4;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Windows drives with a readable file system. External (`drive_external`): removable (USB
/// sticks, cards) and fixed disks on USB or SD, like USB SSDs that Windows considers fixed; not an
/// eMMC inside. Drives without media (empty card reader) do not answer `GetVolumeInformationW`
/// and stay out.
// ponytail: no network drives (a server that is off would block the scan) and no CD/DVD
#[cfg(windows)]
fn drives() -> Vec<Device> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_RAMDISK: u32 = 6;

    // SAFETY: a plain call without arguments.
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for (i, letter) in ('A'..='Z').enumerate() {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!(r"{letter}:\");
        // SAFETY: a NUL-terminated wide string that outlives the call.
        let kind = unsafe { GetDriveTypeW(wide(&root).as_ptr()) };
        if ![DRIVE_REMOVABLE, DRIVE_FIXED, DRIVE_RAMDISK].contains(&kind) {
            continue;
        }
        let mut label = [0u16; 261];
        // SAFETY: a NUL-terminated wide root alive for the call; `label` is written within the length
        // given (in characters); the values not wanted are null, the file system name with length 0.
        let ok = unsafe {
            GetVolumeInformationW(
                wide(&root).as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 {
            continue;
        }
        crate::win_root::seen(&root);
        let len = label.iter().position(|&c| c == 0).unwrap_or(label.len());
        let label = String::from_utf16_lossy(&label[..len]);
        // Like File Explorer: "Backup (D:)", just "D:" without a label.
        let name = if label.is_empty() { format!("{letter}:") } else { format!("{label} ({letter}:)") };
        let disk = if kind == DRIVE_FIXED { drive_disk(letter) } else { None };
        let external = drive_external(kind == DRIVE_REMOVABLE, kind == DRIVE_FIXED, disk);
        drives.push(Device { name, path: root, phone: false, serial: None, block: None, internal: !external });
    }
    drives
}

/// The bus of the disk under a Windows drive, as `IOCTL_STORAGE_QUERY_PROPERTY` tells it
/// (`STORAGE_BUS_TYPE`); only the buses that decide whether the drive is external, or a stick (`stick`).
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Bus {
    Usb,
    Sd,
    Mmc,
    Other,
}

/// The disk under a Windows drive: its bus, and whether its media can be taken out
/// (`STORAGE_DEVICE_DESCRIPTOR.RemovableMedia`).
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct DriveDisk {
    pub(crate) bus: Bus,
    pub(crate) removable_media: bool,
}

/// Is a Windows drive external? `removable` and `fixed` are its kind (`GetDriveTypeW`), `disk`
/// what the disk under it tells (`None` if it does not answer). External: removable drives (USB
/// sticks, cards) and fixed ones on USB or SD, like USB SSDs that Windows considers fixed. On the
/// MMC bus only if the media comes out: an eMMC, the memory soldered inside cheap laptops, has
/// fixed media and is a drive of the computer (#303 d), as on Linux (`external_in`).
// On Linux only its test uses it.
#[cfg_attr(not(windows), allow(dead_code))]
fn drive_external(removable: bool, fixed: bool, disk: Option<DriveDisk>) -> bool {
    removable
        || (fixed
            && disk.is_some_and(|d| match d.bus {
                Bus::Usb | Bus::Sd => true,
                Bus::Mmc => d.removable_media,
                Bus::Other => false,
            }))
}

/// "C:" as Windows APIs take it: UTF-16 ending in a zero.
#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The disk holding the drive (bus and removable media); opened without access rights, enough
/// for the query.
#[cfg(windows)]
pub(crate) fn drive_disk(letter: char) -> Option<DriveDisk> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        BusTypeMmc, BusTypeSd, BusTypeUsb, CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
        StorageDeviceProperty,
    };
    // SAFETY: the path is a NUL-terminated wide string alive for `CreateFileW`; the handle is
    // checked and closed once; `query` and `desc` are plain structs (all zeros is valid for `desc`)
    // passed with their sizes.
    unsafe {
        let handle = CreateFileW(
            wide(&format!(r"\\.\{letter}:")).as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut desc: STORAGE_DEVICE_DESCRIPTOR = std::mem::zeroed();
        let mut returned = 0;
        let ok = DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&raw mut desc).cast(),
            size_of::<STORAGE_DEVICE_DESCRIPTOR>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        );
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        let bus = [(BusTypeUsb, Bus::Usb), (BusTypeSd, Bus::Sd), (BusTypeMmc, Bus::Mmc)]
            .into_iter()
            .find(|&(kind, _)| kind == desc.BusType)
            .map_or(Bus::Other, |(_, bus)| bus);
        Some(DriveDisk { bus, removable_media: desc.RemovableMedia != 0 })
    }
}

/// A file or folder of a phone mounted by gvfs (`…/gvfs/mtp:host=<name>_<serial>/<storage>/…`), as
/// handed over by the file manager, as the address of the direct connection to the same phone
/// (`mtp://<serial>/<storage>/…`) when `devices` has it (issue #46): faster, and Save cannot
/// overwrite through gvfs (#45). The storages have the same names both ways. Cameras (gphoto2)
/// and iPhones (afc) name their folders otherwise and stay on gvfs.
pub fn direct_address(address: &str, devices: &[Device]) -> Option<String> {
    // Characters that would end the path of a URL ('%' first: `source::open` decodes the path).
    const CUT: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS.add(b'%').add(b'#').add(b'?');
    let (_, rest) = address.split_once("/gvfs/")?;
    let (entry, inner) = rest.split_once('/').unwrap_or((rest, ""));
    if !entry.starts_with("mtp:") {
        return None;
    }
    let known: Vec<&str> = devices.iter().filter_map(|d| d.serial.as_deref()).collect();
    let base = format!("mtp://{}/", gvfs_name(entry, &known)?.1?);
    devices.iter().any(|d| d.path == base).then(|| format!("{base}{}", percent_encoding::utf8_percent_encode(inner, CUT)))
}

/// An `mtp://<serial>/…` address whose phone is not connected (no device in `devices` has that
/// serial; on GNOME the same phone may show up as a gvfs mount, with the serial too). `false` for
/// any other address.
pub fn phone_missing(address: &str, devices: &[Device]) -> bool {
    let serial = address.strip_prefix("mtp://").map(|s| s.split('/').next().unwrap_or_default());
    serial.is_some_and(|s| !devices.iter().any(|d| d.serial.as_deref() == Some(s)))
}

/// An address as people read it, in a message: a phone's own part (`mtp://<serial>/`, or its gvfs
/// mount) replaced by the phone's name, as the panel on the left shows it ("Redmi Note 9 Pro/
/// Internal shared storage/Download/"); any other address as it is.
pub fn named(address: &str, devices: &[Device]) -> String {
    devices
        .iter()
        .filter(|d| d.phone && !d.path.is_empty())
        .find_map(|d| address.strip_prefix(d.path.as_str()).map(|rest| format!("{}/{rest}", d.name)))
        .unwrap_or_else(|| address.to_string())
}

/// gvfs mount of the phone with this serial (which `scan` does not show: it opens directly).
pub fn gvfs_mount(serial: &str) -> Option<String> {
    let run = std::env::var_os("XDG_RUNTIME_DIR")?;
    entries(&Path::new(&run).join("gvfs"))
        .into_iter()
        .find(|(entry, _)| gvfs_name(entry, &[serial]).and_then(|(_, s)| s).as_deref() == Some(serial))
        .map(|(_, path)| path)
}

pub fn scan() -> Vec<Device> {
    let mut devices = Vec::new();
    if cfg!(target_os = "linux")
        && let Ok(mounts) = std::fs::read_to_string("/proc/self/mounts")
    {
        let labels = labels();
        devices.extend(external_disks(&mounts, &labels));
        devices.extend(internal::mounted(&mounts, &labels));
    }
    #[cfg(windows)]
    devices.extend(drives());
    // Phones on USB: listing them reads only the descriptors, it does not open the device.
    let usb = mtp_rs::mtp::MtpDevice::list_devices().unwrap_or_default();
    let known: Vec<&str> = usb.iter().filter_map(|d| d.serial_number.as_deref()).collect();
    let mut mounted = Vec::new();
    if let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") {
        for (entry, path) in entries(&Path::new(&run).join("gvfs")) {
            if let Some((name, serial)) = gvfs_name(&entry, &known) {
                // A phone the direct connection sees opens directly even if gvfs mounted it
                // (`mtp::release_from_desktop`): the mount remains only for the others (iPhone).
                let direct = serial.as_ref().is_some_and(|s| usb.iter().any(|d| d.serial_number.as_ref() == Some(s)));
                if direct && !entry.starts_with("afc:") {
                    continue;
                }
                mounted.extend(serial.clone());
                devices.push(Device { name, path, phone: true, serial, block: None, internal: false });
            }
        }
    }
    // Direct connection. Without a serial there would be no way to reopen it.
    for d in usb {
        let Some(serial) = d.serial_number.filter(|s| !mounted.contains(s)) else { continue };
        let name = [d.manufacturer, d.product].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let name = if name.is_empty() { serial.clone() } else { name };
        let path = format!("mtp://{serial}/");
        devices.push(Device { name, path, phone: true, serial: Some(serial), block: None, internal: false });
    }
    devices.sort_by_key(|d| d.name.to_lowercase());
    devices
}

/// Tests that make up devices and shares, in a process of their own: those of this computer are never sent, neither by
/// `watch` nor by `network::watch`. The first list could come after the made-up one, and take its place.
#[cfg(test)]
pub(crate) static UNWATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Checks every 2 s and notifies the UI only when the list changes. Separate thread: a hung gvfs
/// mount (unreachable phone) can block the read without stopping the rest.
pub fn watch(tx: Sender<Msg>, ctx: Context) {
    #[cfg(test)]
    if UNWATCHED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("devices".into()).spawn(move || {
        let mut last = None;
        loop {
            let now = scan();
            if last.as_ref() != Some(&now) {
                if tx.send(Msg::Devices(now.clone())).is_err() {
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
    use super::*;

    /// Windows 11, 9/12: with the share switched off, or the network drive Z: disconnected,
    /// `GetDriveTypeW` gives DRIVE_NO_ROOT_DIR (1), not DRIVE_REMOTE (4): its folder, opened or
    /// read again with F5 then, was not taken for one of the network, had no timed reading and
    /// never came back by itself. A root `\\server\share\` is of the network all the same, a
    /// letter if it was before in this run; a letter given to another disk forgets it.
    #[test]
    fn a_share_switched_off_stays_on_the_network() {
        let mut known = std::collections::BTreeSet::new();
        let mut remote = |root: &str, kind: u32| remote_root(root, kind, &mut known);
        assert!(remote(r"\\nas\Media\", DRIVE_REMOTE) && remote(r"Z:\", DRIVE_REMOTE), "a share, a network drive");
        assert!(remote(r"\\nas\Media\", DRIVE_NO_ROOT_DIR), "a share switched off");
        assert!(remote(r"\\?\UNC\other\Photos\", DRIVE_NO_ROOT_DIR), "a share switched off, never seen before");
        assert!(remote(r"z:\", DRIVE_NO_ROOT_DIR), "the network drive disconnected");
        assert!(!remote(r"Y:\", DRIVE_NO_ROOT_DIR), "a letter never seen on the network");
        assert!(!remote(r"\\?\C:\", DRIVE_NO_ROOT_DIR) && !remote(r"\\.\X:\", DRIVE_NO_ROOT_DIR), "a disk, a device");
        assert!(!remote(r"C:\", 3) && !remote(r"Z:\", 3), "a disk of this computer, also on a letter once of the network");
        assert!(!remote(r"Z:\", DRIVE_NO_ROOT_DIR), "the letter given to a disk still taken for the network");
    }

    /// The letter of a stick given later to a drive of the network is no longer one the window may look
    /// at. No drive is needed: what Windows says of the letter is made up.
    #[cfg(windows)]
    #[test]
    fn a_letter_given_to_the_network_is_no_longer_a_disk_seen() {
        let seen = || crate::win_root::seen_here(Path::new(r"V:\made-up"));
        crate::win_root::seen(r"V:\");
        assert!(seen());
        assert!(remote_root(r"V:\", DRIVE_REMOTE, &mut std::collections::BTreeSet::new()));
        assert!(!seen());
    }

    /// #303 (d): every mmcblk was an external disk, also the eMMC inside a laptop, so its system
    /// partitions showed among the disks to unplug. Only a card is external; the kind comes from
    /// the driver (`device/type`), here in a folder made as /sys/class/block.
    #[test]
    fn an_emmc_inside_is_no_external_disk() {
        let block = std::env::temp_dir().join(format!("eyecansee-sys-block-{}", std::process::id()));
        let card = |dev: &str, kind: &str| {
            std::fs::create_dir_all(block.join(dev).join("device")).unwrap();
            std::fs::write(block.join(dev).join("device/type"), format!("{kind}\n")).unwrap();
        };
        card("mmcblk0", "MMC");
        card("mmcblk1", "SD");
        card("mmcblk2", "SDIO");
        std::fs::create_dir_all(block.join("mmcblk3")).unwrap(); // no kind told
        let external = |dev: &str| external_in(&block, dev);
        for dev in ["mmcblk0", "mmcblk0p1", "mmcblk0p12", "mmcblk0boot0", "mmcblk0rpmb"] {
            assert!(!external(dev), "{dev}: the eMMC inside taken for an external disk");
        }
        for dev in ["mmcblk1", "mmcblk1p1", "mmcblk2p1", "mmcblk3p1", "mmcblk9p1"] {
            assert!(external(dev), "{dev}: a memory card not taken for an external disk");
        }
        assert!(!external("nvme0n1p1") && !external("sda1"), "a disk inside, not on USB");
        assert_eq!(mmc_disk("mmcblk"), None);
        let _ = std::fs::remove_dir_all(&block);
    }

    /// #303 (d) on Windows: a fixed drive on the MMC bus was an external disk, also the eMMC
    /// inside a laptop, so its drive (often C:) showed among the disks to unplug. As on Linux, an
    /// MMC whose media does not come out is inside; cards and USB stay external.
    #[test]
    fn an_emmc_drive_inside_is_no_external_disk_on_windows() {
        let disk = |bus, removable_media| Some(DriveDisk { bus, removable_media });
        let fixed = |d| drive_external(false, true, d);
        assert!(!fixed(disk(Bus::Mmc, false)), "the eMMC inside taken for an external disk");
        assert!(fixed(disk(Bus::Mmc, true)), "an MMC card that comes out not taken for an external disk");
        assert!(fixed(disk(Bus::Sd, false)) && fixed(disk(Bus::Sd, true)), "an SD card not external");
        assert!(fixed(disk(Bus::Usb, false)), "a USB SSD Windows calls fixed not external");
        assert!(!fixed(disk(Bus::Other, false)) && !fixed(None), "a disk inside (SATA, NVMe) taken for external");
        assert!(drive_external(true, false, None), "a USB stick or a card in its slot not external");
        assert!(!drive_external(false, false, None), "a RAM disk taken for external");
    }

    /// A phone's address in a message: its name in place of `mtp://<serial>/`; another phone, a
    /// disk or a server as they are.
    #[test]
    fn phone_address_by_name() {
        let device = |name: &str, path: &str, phone| Device { name: name.into(), path: path.into(), phone, serial: None, block: None, internal: false };
        let devices = [device("Phone One", "mtp://ABCD1234/", true), device("Stick", "/run/media/me/Stick/", false)];
        assert_eq!(named("mtp://ABCD1234/Internal storage/Download/", &devices), "Phone One/Internal storage/Download/");
        assert_eq!(named("mtp://OTHER99/Internal storage/", &devices), "mtp://OTHER99/Internal storage/");
        assert_eq!(named("/run/media/me/Stick/photos/", &devices), "/run/media/me/Stick/photos/");
        assert_eq!(named("sftp://me@example.org/photos/", &devices), "sftp://me@example.org/photos/");
    }

    /// Issue #46: a phone file handed over by the file manager opens through the direct
    /// connection, only for a phone that connection sees and only for MTP mounts.
    #[test]
    fn gvfs_phone_to_direct() {
        let phone = |path: &str| Device { name: "Phone".into(), path: path.into(), phone: true, serial: None, block: None, internal: false };
        let devices = [phone("mtp://ABCD1234EFGH/")];
        let gvfs = "/run/user/1000/gvfs/mtp:host=Maker_Phone_ABCD1234EFGH/Internal storage/DCIM/a #1.jpg";
        assert_eq!(direct_address(gvfs, &devices).as_deref(), Some("mtp://ABCD1234EFGH/Internal storage/DCIM/a %231.jpg"));
        let opened = crate::source::open(&direct_address(gvfs, &devices).unwrap()).unwrap();
        assert_eq!((opened.dir.as_str(), opened.start.as_deref()), ("Internal storage/DCIM/", Some("Internal storage/DCIM/a #1.jpg")));
        assert_eq!(direct_address("/run/user/1000/gvfs/mtp:host=Maker_Phone_ABCD1234EFGH/", &devices).as_deref(), Some("mtp://ABCD1234EFGH/"));
        // Another phone, a camera, a disk: as they were.
        assert_eq!(direct_address(gvfs, &[phone("mtp://OTHER1234567/")]), None);
        assert_eq!(direct_address("/run/user/1000/gvfs/gphoto2:host=Maker_Phone_ABCD1234EFGH/DCIM/a.jpg", &devices), None);
        assert_eq!(direct_address("/home/me/a.jpg", &devices), None);
    }

    /// Audit 2.21: many phones have a serial in lower case hexadecimal (`adb devices` shows
    /// "1a2b3c4d"), and gvfs writes it as it is at the end of its mount name. The serial was
    /// recognised only in upper case: a file of such a phone handed over by the file manager
    /// stayed on gvfs, and the phone showed up twice (its gvfs mount and its direct connection).
    /// The names and the serials are made up.
    #[test]
    fn gvfs_phone_with_a_lower_case_serial() {
        let phone = |serial: &str| Device { name: "Phone".into(), path: format!("mtp://{serial}/"), phone: true, serial: Some(serial.into()), block: None, internal: false };
        let gvfs = "/run/user/1000/gvfs/mtp:host=Made_Up_Phone_fake0serial1/Internal shared storage/DCIM/a.jpg";
        assert_eq!(direct_address(gvfs, &[phone("fake0serial1")]).as_deref(), Some("mtp://fake0serial1/Internal shared storage/DCIM/a.jpg"));
        let mixed = "/run/user/1000/gvfs/mtp:host=Made_Up_Nord_fake00SERIAL/DCIM/";
        assert_eq!(direct_address(mixed, &[phone("fake00SERIAL")]).as_deref(), Some("mtp://fake00SERIAL/DCIM/"));
        // The list of devices and the gvfs mount of a phone by its serial (`scan`, `gvfs_mount`).
        let entry = "mtp:host=Made_Up_Phone_fake0serial1";
        assert_eq!(gvfs_name(entry, &["fake0serial1"]), Some(("Made Up Phone".into(), Some("fake0serial1".into()))));
        // A phone the direct connection does not see: its name as gvfs writes it, no serial.
        assert_eq!(gvfs_name(entry, &[]), Some(("Made Up Phone fake0serial1".into(), None)));
        assert_eq!(gvfs_name("mtp:host=Maker_tablet_notebook", &["other123"]), Some(("Maker tablet notebook".into(), None)));
    }

    #[test]
    fn phone_not_connected() {
        let phone = Device { name: "Phone".into(), path: "mtp://ABCD1234EFGH/".into(), phone: true, serial: Some("ABCD1234EFGH".into()), block: None, internal: false };
        assert!(!phone_missing("mtp://ABCD1234EFGH/Internal storage/DCIM/", std::slice::from_ref(&phone)));
        assert!(phone_missing("mtp://OTHER1234567/Internal storage/", &[phone]));
        assert!(!phone_missing("/home/me/Pictures/", &[]));
        assert!(!phone_missing("sftp://me@nas/", &[]));
    }

    // Linux paths (the Flatpak's sandbox): /tmp is not there on Windows.
    #[cfg(not(windows))]
    #[test]
    fn host_path_outside_the_sandbox() {
        assert_eq!(host_path("/run/host/root/tmp".into()), "/tmp");
        assert_eq!(host_path("/run/host/root/no-such-mount-here".into()), "/run/host/root/no-such-mount-here");
        assert_eq!(host_path("/run/host/rootless".into()), "/run/host/rootless");
        assert_eq!(host_path("/run/media/me/Disk".into()), "/run/media/me/Disk");
    }

    #[test]
    fn mount_reply() {
        assert_eq!(gvariant_path("('/run/media/me/Backup Linux',)\n").as_deref(), Some("/run/media/me/Backup Linux"));
        assert_eq!(gvariant_path("(\"/run/media/me/Made-up's\",)").as_deref(), Some("/run/media/me/Made-up's"));
        assert_eq!(gvariant_path("()"), None);
        let e = "Error mounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.AlreadyMounted: Device /dev/sdb1 is already mounted at `/run/media/me/SD CARD'.";
        assert_eq!(already_mounted(e).as_deref(), Some("/run/media/me/SD CARD"));
        assert_eq!(already_mounted("Error mounting /dev/sdb1: not authorized"), None);
    }

    /// The password dialog of the system closed: said in the user's language (Fable, 7/12), not
    /// UDisks2's English; another error as it is.
    #[test]
    fn mount_not_allowed_said() {
        let e = "Error mounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.NotAuthorizedDismissed: Not authorized to perform operation";
        assert_eq!(not_allowed(e.into()), crate::fault::said("mount-not-allowed", ""));
        assert_eq!(not_allowed("Error mounting /dev/sdb1: wrong fs type".into()), "Error mounting /dev/sdb1: wrong fs type");
        let it = crate::i18n::I18n::new("it");
        assert_eq!(it.told_in("error-mount", &not_allowed(e.into())), "Impossibile aprire il disco.\n(il sistema non ha dato il permesso)");
    }

    /// The names and the serials are made up.
    #[test]
    fn names() {
        let name = |e| gvfs_name(e, &[]).map(|(n, s)| (n, s.unwrap_or_default()));
        assert_eq!(name("gphoto2:host=Xiaomi_POCO_X7_Pro_ABCD1234EFGH5678"), Some(("Xiaomi POCO X7 Pro".into(), "ABCD1234EFGH5678".into())));
        assert_eq!(name("mtp:host=MADEUP_Phone_FAKESERIAL01"), Some(("MADEUP Phone".into(), "FAKESERIAL01".into())));
        assert_eq!(name("mtp:host=Pixel"), Some(("Pixel".into(), String::new())));
        assert_eq!(gvfs_name("smb-share:server=nas,share=photos", &[]), None);
        assert_eq!(unescape_mount("/mnt/Sea\\040photos"), "/mnt/Sea photos");
        let mounts = "/dev/nvme0n1p3 / btrfs rw 0 0\n/dev/sda2 /run/media/u/My\\040Disk fuseblk rw 0 0\n/dev/sda1 /mnt/Linux ext4 rw 0 0\n";
        assert!(ntfs_in(mounts, "/run/media/u/My Disk/photos/a.jpg"));
        assert!(!ntfs_in(mounts, "/run/media/u/My Diskette/a.jpg"));
        assert!(!ntfs_in(mounts, "/mnt/Linux/a.jpg"));
        assert!(!ntfs_in(mounts, "/home/u/a.jpg"));
        // Audit F.10 of 27/11: shares of the network, not a phone through gvfs.
        let mounts = "/dev/nvme0n1p3 / btrfs rw 0 0\n//nas/photos /mnt/nas cifs rw 0 0\nnas:/srv /mnt/nfs nfs4 rw 0 0\nu@box: /home/u/box fuse.sshfs rw 0 0\ngvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse rw 0 0\n/dev/sda1 /mnt/nas/usb ext4 rw 0 0\n";
        for path in ["/mnt/nas/a.jpg", "/mnt/nfs/b/c.jpg", "/home/u/box/a.jpg", "/run/user/1000/gvfs/smb-share:server=nas,share=photos/a.jpg"] {
            assert!(network_in(mounts, path), "{path}");
        }
        // An iPhone through gvfs (afc) is a phone too, never a share (D8 of 9/12).
        for path in ["/home/u/a.jpg", "/mnt/nas/usb/a.jpg", "/mnt/nasty/a.jpg", "/run/user/1000/gvfs/mtp:host=Phone_X/DCIM/a.jpg", "/run/user/1000/gvfs/afc:host=00008030-001/DCIM/a.jpg"] {
            assert!(!network_in(mounts, path), "{path}");
        }
        assert_eq!(unescape_mount("/mnt/Linux"), "/mnt/Linux");
        assert_eq!(unescape_udev("MY\\x20DISK\\x2020\\x2f07"), "MY DISK 20/07");
    }

    /// D6 (9/12): a share reached through a link of this computer (`~/NAS` → `/mnt/nas-prova`)
    /// is of the network also when the share does not answer: `canonicalize` failed there (or
    /// waited, the window still), and the folder lost its timed reading. The link is read on this
    /// computer; the share itself is never touched (here it is not even there).
    #[test]
    #[cfg(not(windows))]
    fn a_share_through_a_link_without_touching_it() {
        let dir = std::env::temp_dir().join(format!("ecs-d6-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let share = dir.join("mnt/nas-prova");
        std::os::unix::fs::symlink(&share, dir.join("home/NAS")).unwrap();
        std::os::unix::fs::symlink("../mnt/nas-prova/foto", dir.join("home/Foto")).unwrap();
        // An automount of the share not mounted yet: not looked inside (that would mount it).
        let auto = dir.join("auto/nas-prova");
        std::os::unix::fs::symlink(&auto, dir.join("home/Auto")).unwrap();
        let mounts = format!("/dev/nvme0n1p3 / btrfs rw 0 0\n//nas-prova/foto {} cifs rw 0 0\nsystemd-1 {} autofs rw 0 0\n", share.display(), auto.display());
        let touched = std::cell::RefCell::new(Vec::new());
        let read_link = |p: &Path| {
            touched.borrow_mut().push(p.to_path_buf());
            std::fs::read_link(p).ok()
        };
        for p in ["home/NAS/", "home/NAS/2026/a.jpg", "home/Foto", "home/./x/../NAS/2026", "mnt/nas-prova"] {
            assert!(network_through(&mounts, &dir.join(p), read_link), "{p}");
        }
        assert!(!network_through(&mounts, &dir.join("home"), read_link));
        assert!(!network_through(&mounts, &dir.join("mnt/nas-prova-2/a.jpg"), read_link));
        assert!(!network_through(&mounts, &dir.join("home/Auto/2026"), read_link), "an automount not mounted yet");
        assert!(touched.borrow().iter().all(|p| !p.starts_with(&share) && !p.starts_with(&auto)), "the share touched: {:?}", touched.borrow());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unplugged() {
        let disk = |path: &str| Device { name: "Stick".into(), path: path.into(), phone: false, serial: None, block: None, internal: false };
        let old = [disk("/run/media/u/STICK/"), disk("/mnt/Linux/")];
        let new = [disk("/mnt/Linux/")];
        assert!(gone_under(&old, &new, "/run/media/u/STICK/DCIM/"));
        assert!(gone_under(&old, &new, "/run/media/u/STICK/"));
        assert!(!gone_under(&old, &new, "/run/media/u/STICKER/"));
        assert!(!gone_under(&old, &new, "/mnt/Linux/photos/"));
        assert!(!gone_under(&old, &old, "/run/media/u/STICK/DCIM/"));
        // Windows: a drive is its own root.
        assert!(gone_under(&[disk("D:\\")], &[], "D:\\Photos\\"));
        // Unmounted partitions have no path: never a match.
        assert!(!gone_under(&[disk("")], &[], "/home/u/"));
    }

    /// The name said when the device of the open folder goes: a phone by its serial, a disk or a
    /// stick by its path; none when the open folder is elsewhere.
    #[test]
    fn unplugged_names() {
        let disk = |name: &str, path: &str| Device { name: name.into(), path: path.into(), phone: false, serial: None, block: None, internal: false };
        let phone = Device { name: "Xiaomi POCO X6 Pro 5G".into(), path: "mtp://ABC123/".into(), phone: true, serial: Some("ABC123".into()), block: None, internal: false };
        let old = [disk("Backup Linux", "/run/media/u/Backup Linux/"), phone.clone()];
        assert_eq!(unplugged_name(&old, &old[..1], "mtp://ABC123/", "mtp://ABC123/Internal shared storage/DCIM/"), Some("Xiaomi POCO X6 Pro 5G".into()));
        assert_eq!(unplugged_name(&old, &old[1..], "/", "/run/media/u/Backup Linux/Photos/"), Some("Backup Linux".into()));
        assert_eq!(unplugged_name(&old, &old[1..], "/", "/home/u/Pictures/"), None, "the open folder is on the computer");
        assert_eq!(unplugged_name(&old, &old, "mtp://ABC123/", "mtp://ABC123/"), None, "nothing went");
        assert_eq!(unplugged_name(&old, &old[..1], "/", "/home/u/"), None, "the phone went, but its folder was not open");
    }

    /// What it sees now: `cargo test devices_now -- --ignored --nocapture`
    #[test]
    #[ignore = "prints the devices of this computer"]
    fn devices_now() {
        for d in mtp_rs::mtp::MtpDevice::list_devices().unwrap() {
            println!("USB MTP: {:?} {:?} serial {:?}", d.manufacturer, d.product, d.serial_number);
        }
        let start = std::time::Instant::now();
        let devices = scan();
        println!("{devices:#?}\nin {:?}", start.elapsed());
        #[cfg(target_os = "linux")]
        {
            let (start, mounts) = (std::time::Instant::now(), std::fs::read_to_string("/proc/self/mounts").unwrap());
            let disks = internal::mounted(&mounts, &labels());
            println!("internal disks: {} in {:?}", disks.len(), start.elapsed());
        }
    }
}
