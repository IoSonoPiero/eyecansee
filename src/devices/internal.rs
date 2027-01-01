//! The disks inside this computer that Linux has mounted (a second disk in `/mnt/dati`): a row
//! each under "This computer", as the drives of Windows (LDI). Only the mount table, /dev and /sys
//! are read, never the disk: one that does not answer holds nothing.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::{Device, disk_of, external_in, host_path, unescape_mount};

/// The first folders of the system: a disk mounted in one of them is a part of it (`/boot/efi`,
/// `/var/lib/docker`), not a place for photos. `/run` too, but for the desktop's `/run/media`.
const SYSTEM: &[&str] = &[
    "bin", "boot", "dev", "efi", "esp", "etc", "gnu", "lib", "lib32", "lib64", "nix", "opt", "ostree", "proc", "recovery", "root", "run", "sbin", "snap", "sys",
    "sysroot", "tmp", "usr", "var",
];

/// Whose disk holds the system or the home folders: none of its mounts is a disk of its own (the
/// other btrfs subvolumes, a folder of it mounted elsewhere). In the Flatpak "/" is made up: the
/// computer's own is seen from /run/host.
const SYSTEM_DISKS: &[&str] = &["/", "/usr", "/etc", "/sysroot", "/boot", "/home", "/run/host/root", "/run/host/usr", "/run/host/etc"];

/// The disks of this computer mounted now; `labels`: the names of the partitions (`super::labels`).
pub(super) fn mounted(mounts: &str, labels: &HashMap<String, String>) -> Vec<Device> {
    let home = std::env::home_dir().unwrap_or_default();
    mounted_in(mounts, labels, &home.to_string_lossy(), Path::new("/dev"), Path::new("/sys/class/block"))
}

/// `mounted` for the home folder `home`, with `devs` and `block` in place of /dev and
/// /sys/class/block (folders made by a test). One row a disk, where it was mounted first.
fn mounted_in(mounts: &str, labels: &HashMap<String, String>, home: &str, devs: &Path, block: &Path) -> Vec<Device> {
    let known = |dev: &str| kernel_name(devs, dev);
    let mut seen: HashSet<String> = SYSTEM_DISKS.iter().copied().chain([home]).filter_map(|at| known(disk_of(mounts, at)?)).collect();
    let mut disks = Vec::new();
    for line in mounts.lines() {
        let mut fields = line.split(' ');
        let (Some(dev), Some(mount)) = (fields.next().and_then(known), fields.next()) else { continue };
        if seen.contains(&dev) || !inside(block, &dev) {
            continue;
        }
        let mount = host_path(unescape_mount(mount));
        if !for_files(&mount) {
            continue;
        }
        let name = labels.get(&dev).cloned().unwrap_or_else(|| crate::source::name(&mount).to_string());
        disks.push(Device { name, path: format!("{mount}/"), phone: false, serial: None, block: None, internal: true });
        seen.insert(dev);
    }
    disks
}

/// Whether a disk mounted at `mount` is there for the user's files: not in a folder of the system
/// (`SYSTEM`) nor in a hidden one, which the desktop does not show either.
fn for_files(mount: &str) -> bool {
    // Fedora Silverblue and the like: /mnt, /srv and /home are links into /var.
    let real = mount.strip_prefix("/var").filter(|p| ["/mnt/", "/srv/", "/home/"].iter().any(|at| p.starts_with(at))).unwrap_or(mount);
    let first = real.split('/').nth(1).unwrap_or_default();
    let system = first.is_empty() || SYSTEM.contains(&first) && !real.starts_with("/run/media/");
    !system && !real.contains("/.")
}

/// The name the kernel gives to what is mounted (`/dev/sdb1` → `sdb1`), through the links of /dev
/// (an encrypted disk or a volume, `/dev/mapper/luks-…` → `dm-0`). `None` when it is no device.
fn kernel_name(devs: &Path, mounted: &str) -> Option<String> {
    let mounted = unescape_mount(mounted);
    let dev = mounted.strip_prefix("/dev/")?;
    match std::fs::read_link(devs.join(dev)) {
        Ok(target) => Some(target.file_name()?.to_string_lossy().into_owned()),
        Err(_) => Some(dev.to_string()),
    }
}

/// `inside` of the device of number `dev` (`st_dev`), with `sys` in place of /sys. One not known there is not.
#[cfg(target_os = "linux")]
pub(crate) fn numbered_inside(sys: &Path, dev: u64) -> bool {
    let at = sys.join(format!("dev/block/{}:{}", libc::major(dev), libc::minor(dev))).canonicalize();
    at.is_ok_and(|at| at.file_name().is_some_and(|name| inside(&sys.join("class/block"), &name.to_string_lossy())))
}

/// Whether what is mounted as `disk` is on an external disk (`external_in`), or made of one: an encrypted stick.
#[cfg(target_os = "linux")]
pub(super) fn external_below(devs: &Path, block: &Path, disk: &str) -> bool {
    fn made_of(block: &Path, dev: &str) -> bool {
        let under = std::fs::read_dir(block.join(dev).join("slaves")).into_iter().flatten().flatten();
        external_in(block, dev) || under.into_iter().any(|e| made_of(block, &e.file_name().to_string_lossy()))
    }
    kernel_name(devs, disk).is_some_and(|dev| made_of(block, &dev))
}

/// Is the device `dev` on disks of this computer only? What it is made of is looked at (`slaves`
/// in /sys): the partition under an encrypted one, the disks of a RAID or of a volume. Not an
/// external disk, a CD, nor a file mounted as a disk (`loop`: snaps, disk images).
fn inside(block: &Path, dev: &str) -> bool {
    let Ok(dir) = block.join(dev).canonicalize() else { return false };
    // A partition's are its disk's (a RAID made by the firmware, `md126p1`).
    let disk = if dir.join("partition").exists() { dir.parent().unwrap_or(&dir) } else { &dir };
    let under: Vec<String> = std::fs::read_dir(disk.join("slaves")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    if !under.is_empty() {
        return under.iter().all(|dev| inside(block, dev));
    }
    // Not any "/virtual/": an NVMe disk can be in /sys/devices/virtual/nvme-subsystem.
    !external_in(block, dev) && !dev.starts_with("sr") && !dir.to_string_lossy().contains("/virtual/block/")
}

// Made-up /dev and /sys, with their links: not on Windows.
#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    /// A /dev and a /sys of made-up disks, in a folder of this run. Two disks inside (`nvme0n1`
    /// with the system, `sdb`), one on USB (`sdc`), a CD, an eMMC and a card, an NVMe disk seen
    /// through its subsystem, a loop device, encrypted partitions inside (`dm-0`, `dm-1`) and on
    /// USB (`dm-2`), a firmware RAID (`md126p1`) and an encrypted file (`dm-3`).
    fn made_up(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("eyecansee-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let link = |to: &Path, at: std::path::PathBuf| std::os::unix::fs::symlink(to, at).unwrap();
        let (class, devs) = (root.join("class"), root.join("dev"));
        std::fs::create_dir_all(&class).unwrap();
        std::fs::create_dir_all(devs.join("mapper")).unwrap();
        let disk = |at: &str, name: &str, parts: &[&str], slaves: &[&str]| {
            let dir = root.join("devices").join(at).join(name);
            std::fs::create_dir_all(dir.join("slaves")).unwrap();
            link(&dir, class.join(name));
            for part in parts {
                std::fs::create_dir_all(dir.join(part)).unwrap();
                std::fs::write(dir.join(part).join("partition"), "1\n").unwrap();
                link(&dir.join(part), class.join(part));
            }
            for s in slaves {
                std::fs::write(dir.join("slaves").join(s), "").unwrap();
            }
            dir
        };
        disk("pci0/nvme/nvme0", "nvme0n1", &["nvme0n1p1", "nvme0n1p2", "nvme0n1p3"], &[]);
        disk("virtual/nvme-subsystem/nvme-subsys1", "nvme1n1", &["nvme1n1p1"], &[]);
        disk("pci0/ata1/block", "sdb", &["sdb1", "sdb2", "sdb3"], &[]);
        disk("pci0/usb2/block", "sdc", &["sdc1", "sdc2"], &[]);
        disk("pci0/ata2/block", "sr0", &[], &[]);
        for (dev, part, kind) in [("mmcblk0", "mmcblk0p1", "MMC"), ("mmcblk1", "mmcblk1p1", "SD")] {
            let dir = disk("pci0/mmc/block", dev, &[part], &[]);
            std::fs::create_dir(dir.join("device")).unwrap();
            std::fs::write(dir.join("device/type"), format!("{kind}\n")).unwrap();
        }
        disk("virtual/block", "loop0", &[], &[]);
        disk("virtual/block", "md126", &["md126p1"], &["sdb"]);
        for (dm, under) in [("dm-0", "nvme0n1p3"), ("dm-1", "sdb2"), ("dm-2", "sdc2"), ("dm-3", "loop0")] {
            disk("virtual/block", dm, &[], &[under]);
            link(&Path::new("..").join(dm), devs.join("mapper").join(format!("luks-{dm}")));
        }
        root
    }

    /// The names and folders of the disks found in `mounts`, for the made-up user "me".
    fn found(root: &Path, mounts: &str, labels: &[(&str, &str)]) -> Vec<(String, String)> {
        let labels = labels.iter().map(|(dev, label)| (dev.to_string(), label.to_string())).collect();
        let disks = mounted_in(mounts, &labels, "/home/me", &root.join("dev"), &root.join("class"));
        assert!(disks.iter().all(|d| d.internal && !d.phone && d.block.is_none()));
        disks.into_iter().map(|d| (d.name, d.path)).collect()
    }

    fn row(name: &str, path: &str) -> (String, String) {
        (name.to_string(), path.to_string())
    }

    /// LDI: a row for each disk inside mounted for files, none for the parts of the system.
    #[test]
    fn a_row_for_each_disk_inside() {
        let root = made_up("internal-disks");
        let system = "/dev/mapper/luks-dm-0 / btrfs rw,subvol=/root 0 0\n\
            /dev/mapper/luks-dm-0 /home btrfs rw,subvol=/home 0 0\n\
            /dev/mapper/luks-dm-0 /mnt/snapshots btrfs rw,subvol=/ 0 0\n\
            /dev/nvme0n1p2 /boot ext4 rw 0 0\n\
            /dev/nvme0n1p1 /boot/efi vfat rw 0 0\n\
            overlay /var/lib/docker/rootfs/made-up overlay rw 0 0\n\
            tmpfs /tmp tmpfs rw 0 0\n\
            /dev/fuse /run/user/1000/doc fuse rw 0 0\n\
            fake-host:/share /mnt/share nfs4 rw 0 0\n\
            /etc/auto.nfs /mnt/auto autofs rw 0 0\n\
            /dev/loop0 /snap/made-up/1 squashfs ro 0 0\n\
            /dev/loop0 /mnt/image iso9660 ro 0 0\n";
        assert_eq!(found(&root, system, &[]), [], "a part of the system taken for a disk");
        let with = |more: &str, labels: &[(&str, &str)]| found(&root, &format!("{system}{more}"), labels);
        assert_eq!(with("/dev/sdb1 /mnt/dati ext4 rw 0 0\n", &[]), [row("dati", "/mnt/dati/")]);
        assert_eq!(with("/dev/sdb1 /mnt/dati\\040finti fuseblk rw 0 0\n", &[]), [row("dati finti", "/mnt/dati finti/")]);
        assert_eq!(with("/dev/sdb1 /mnt/dati ext4 rw 0 0\n", &[("sdb1", "Fake label")]), [row("Fake label", "/mnt/dati/")], "its label");
        // Mounted twice (a folder of it elsewhere too), one row; its folder for Docker does not hide it.
        let twice = "/dev/sdb1 /var/lib/docker ext4 rw 0 0\n/dev/sdb1 /mnt/dati ext4 rw 0 0\n/dev/sdb1 /home/me/Foto ext4 rw 0 0\n";
        assert_eq!(with(twice, &[]), [row("dati", "/mnt/dati/")]);
        // Encrypted, a RAID of the firmware, an eMMC, an NVMe disk through its subsystem.
        for dev in ["mapper/luks-dm-1", "md126p1", "mmcblk0p1", "nvme1n1p1"] {
            assert_eq!(with(&format!("/dev/{dev} /data ext4 rw 0 0\n"), &[]), [row("data", "/data/")], "{dev}");
        }
        // External (in the Devices block, or encrypted on USB), a CD, an encrypted file, one gone.
        for dev in ["sdc1", "mapper/luks-dm-2", "mmcblk1p1", "sr0", "mapper/luks-dm-3", "sdz1"] {
            assert_eq!(with(&format!("/dev/{dev} /run/media/me/FAKE ext4 rw 0 0\n"), &[]), [], "{dev}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The home folders on a disk of their own: it is theirs, wherever else it is mounted.
    #[test]
    fn the_disk_of_the_home_folders_has_no_row() {
        let root = made_up("internal-home");
        for home in ["/home", "/home/me"] {
            let mounts = format!("/dev/nvme0n1p3 / ext4 rw 0 0\n/dev/sdb1 {home} btrfs rw 0 0\n/dev/sdb1 /mnt/whole btrfs rw 0 0\n/dev/sdb2 /home/me/Dati ext4 rw 0 0\n");
            assert_eq!(found(&root, &mounts, &[]), [row("Dati", "/home/me/Dati/")], "{home}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// As the Flatpak sees it (table of 23/12): "/" is made up, every folder of the computer is a
    /// mount of the system's disk, also /mnt and /media, and each disk is under /run/host/root too.
    #[test]
    fn inside_the_flatpak() {
        let root = made_up("internal-flatpak");
        // With the home folders on another disk than the system.
        let mounts = "tmpfs / tmpfs rw 0 0\n\
            /dev/nvme0n1p3 /usr btrfs ro 0 0\n\
            /dev/nvme0n1p3 /.snapshots btrfs rw 0 0\n\
            /dev/sdb2 /home btrfs rw 0 0\n\
            /dev/nvme0n1p3 /image btrfs rw 0 0\n\
            /dev/nvme0n1p3 /media btrfs rw 0 0\n\
            /dev/nvme0n1p3 /mnt btrfs rw 0 0\n\
            /dev/sdb1 /mnt/dati ext4 rw 0 0\n\
            /dev/nvme0n1p3 /run/host/root btrfs rw 0 0\n\
            /dev/nvme0n1p2 /run/host/root/boot ext4 rw 0 0\n\
            /dev/nvme0n1p1 /run/host/root/boot/efi vfat rw 0 0\n\
            /dev/sdb2 /run/host/root/home btrfs rw 0 0\n\
            /dev/sdb1 /run/host/root/mnt/dati ext4 rw 0 0\n\
            /dev/sdb3 /run/host/root/not-reached-made-up ext4 rw 0 0\n";
        assert_eq!(found(&root, mounts, &[]), [row("dati", "/mnt/dati/")]);
        // The runtime in the user's folders: the system's disk is known by /run/host.
        let user = mounts.replace("/dev/nvme0n1p3 /usr", "/dev/sdb2 /usr");
        assert_eq!(found(&root, &user, &[]), [row("dati", "/mnt/dati/")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn places_for_files() {
        for at in ["/mnt/dati", "/mnt", "/media/dati", "/run/media/me/FAKE", "/data", "/srv/foto", "/home/me/Dati", "/var/mnt/dati", "/var/home/me/Dati"] {
            assert!(for_files(at), "{at}");
        }
        for at in ["/", "", "/boot", "/boot/efi", "/efi", "/recovery", "/var", "/var/lib/libvirt/images", "/var/home", "/opt/made-up", "/run/timeshift/1/backup", "/run/host/root/data", "/.snapshots", "/home/me/.cache/made-up", "/nix/store"] {
            assert!(!for_files(at), "{at}");
        }
    }

    /// K30.6: what is mounted of an encrypted stick is made of a disk on USB.
    #[test]
    fn an_encrypted_stick_is_external() {
        let root = made_up("external-disks");
        let external = |disk: &str| external_below(&root.join("dev"), &root.join("class"), disk);
        for (disk, is) in [("/dev/sdc1", true), ("/dev/mapper/luks-dm-2", true), ("/dev/mmcblk1p1", true), ("/dev/sdb1", false), ("/dev/mmcblk0p1", false), ("/dev/mapper/luks-dm-0", false), ("/dev/mapper/luks-dm-3", false), ("/dev/md126p1", false), ("tmpfs", false)] {
            assert_eq!(external(disk), is, "{disk}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
