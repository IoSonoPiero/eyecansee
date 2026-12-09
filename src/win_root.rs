//! Where a path of Windows really is, for `GetDriveTypeW` (`devices::on_network`,
//! `devices::has_recycle_bin`): the root of the place a path leads to, through the links and the
//! junctions on its way that are on a disk of this computer, as Linux makes a path canonical. A
//! folder `C:\NAS` that leads to `\\nas\foto` is on the network; a stick mounted in a folder is a
//! stick (Dischi 2 of 9/12). Nothing is read on a share: one that does not answer cannot hold the
//! window. The reading of the roots without Windows, so that it is tested on Linux too.

/// `GetDriveTypeW`'s answers.
#[cfg_attr(not(windows), allow(dead_code))]
const DRIVE_REMOVABLE: u32 = 2;
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const DRIVE_FIXED: u32 = 3;
#[cfg_attr(not(windows), allow(dead_code))]
const DRIVE_RAMDISK: u32 = 6;

/// `GetDriveTypeW` of a root (`C:\`, `\\server\share\`), without its final NUL.
#[cfg(windows)]
pub(crate) fn drive_kind(root: Vec<u16>) -> u32 {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let wide: Vec<u16> = root.into_iter().chain([0]).collect();
    // SAFETY: a NUL-terminated wide string that outlives the call.
    unsafe { GetDriveTypeW(wide.as_ptr()) }
}

/// `real_root` of `path` on this computer: links and junctions read on the disks of this
/// computer only (removable, fixed, RAM disks), and the `GetDriveTypeW` of the root found when
/// it was already asked (a drive that does not answer is asked once). `None` for a name that is
/// not Unicode, or a relative path.
#[cfg(windows)]
pub(crate) fn real_root_here(path: &std::path::Path) -> Option<(String, bool, Option<u32>)> {
    let asked = std::cell::RefCell::new(None);
    let local = |root: &str| {
        let kind = drive_kind(root.encode_utf16().collect());
        *asked.borrow_mut() = Some((root.to_string(), kind));
        matches!(kind, DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_RAMDISK)
    };
    // `symlink_metadata` and `read_link` read the link itself, on this disk, not where it leads.
    let link = |at: &str| {
        let linked = std::fs::symlink_metadata(at).ok()?.file_type().is_symlink();
        linked.then(|| std::fs::read_link(at).ok()).flatten().map(|t| t.to_string_lossy().into_owned())
    };
    let (root, followed) = real_root(path.to_str()?, local, link)?;
    if followed {
        log!("{path:?} through a link: on {root:?}");
    }
    let kind = asked.into_inner().filter(|(r, _): &(String, u32)| *r == root).map(|(_, kind)| kind);
    Some((root, followed, kind))
}

/// The root of a Windows path, as `GetDriveTypeW` takes it, and the rest: `C:\` (also `\\?\C:\`),
/// `\\server\share\` (also `\\?\UNC\server\share\`), `\\?\Volume{…}\` (a junction to a volume,
/// a stick mounted in a folder). `\??\` as `\\?\` (a link's target as NTFS keeps it). `None`
/// for a relative path or a device's `\\.\`.
#[cfg_attr(not(windows), allow(dead_code))]
fn split_root(path: &str) -> Option<(String, String)> {
    let path = path.replace('/', "\\");
    let path = match path.strip_prefix(r"\??\") {
        Some(rest) => format!(r"\\?\{rest}"),
        None => path,
    };
    let starts = |prefix: &str| path.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix));
    // How many items after the prefix make the root: server and share, or the volume.
    let (prefix, items) = match () {
        _ if starts(r"\\?\UNC\") => (8, 2),
        _ if starts(r"\\.\") => return None,
        // A disk's `\\?\C:\` or a volume's `\\?\Volume{…}\`.
        _ if starts(r"\\?\") => (4, 1),
        _ if starts(r"\\") => (2, 2),
        _ if path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic() => (0, 1),
        _ => return None,
    };
    let mut parts = path[prefix..].splitn(items + 1, '\\');
    let root: Vec<&str> = parts.by_ref().take(items).collect();
    if root.len() < items || root.iter().any(|p| p.is_empty()) {
        return None;
    }
    let rest = parts.next().unwrap_or_default().trim_start_matches('\\').to_string();
    Some((format!("{}{}\\", &path[..prefix], root.join("\\")), rest))
}

/// The root of where the Windows path `path` really is, and whether a link led there: the links
/// and junctions on its way (`link` of a path gives the target of one, `None` for anything
/// else) followed while they are on a disk of this computer (`local`, of a root), as Linux makes
/// a path canonical. `C:\NAS\Film`, with `C:\NAS` a link to `\\nas\foto`, is on `\\nas\foto\`;
/// `C:\Stick`, where a stick is mounted, on the stick's `\\?\Volume{…}\`. Nothing is looked at on
/// a share, nor past a link that leads to one: a share that does not answer cannot hold the
/// window (Dischi 2 of 9/12). A link to a relative path is not followed. `None` when `path` has
/// no root.
#[cfg_attr(not(windows), allow(dead_code))]
fn real_root(path: &str, local: impl Fn(&str) -> bool, link: impl Fn(&str) -> Option<String>) -> Option<(String, bool)> {
    let (mut root, mut rest) = split_root(path)?;
    let mut followed = false;
    // Links to links: a few, and never round in a circle.
    for _ in 0..8 {
        if crate::devices::unc_root(&root) || !local(&root) {
            break;
        }
        let items: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
        let mut at = root.clone();
        let mut next = None;
        for (k, item) in items.iter().enumerate() {
            at = format!("{}{item}", if at.ends_with('\\') { at.clone() } else { format!("{at}\\") });
            let Some(target) = link(&at) else { continue };
            // A link to a relative path: not followed, and nothing past it is looked at (what is
            // under it could be on a share).
            let Some((target_root, target_rest)) = split_root(&target) else { return Some((root, followed)) };
            let after = items[k + 1..].join("\\");
            next = Some((target_root, [target_rest.trim_end_matches('\\'), &after].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\\")));
            break;
        }
        let Some(place) = next else { break };
        (root, rest) = place;
        followed = true;
    }
    Some((root, followed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dischi 2 of 9/12: on Windows, where a path really is, through the links and junctions on
    /// a disk of this computer; nothing asked on a share or a network drive, nor past a link
    /// that leads to one.
    #[test]
    fn the_real_root_through_links() {
        let links = [
            (r"C:\NAS", r"\\?\UNC\nas-prova\foto"),
            (r"C:\NT", r"\??\UNC\nas-prova\foto\"),
            (r"C:\Plain", r"\\nas-prova\foto"),
            (r"C:\Stick", r"\\?\Volume{0000-1111}\"),
            (r"C:\Old", r"C:\Users"),
            (r"C:\Rel", r"..\Users"),
            (r"C:\Loop", r"C:\Loop"),
            (r"C:\ToZ", r"Z:\Film"),
        ];
        let local = |root: &str| !root.eq_ignore_ascii_case(r"Z:\") && !crate::devices::unc_root(root);
        let link = |at: &str| {
            assert!(!crate::devices::unc_root(at) && !at.starts_with("Z:"), "{at} asked: it is on the network");
            assert!(!at.to_lowercase().contains(r"\rel\"), "{at} asked: past a link not followed");
            let at = at.strip_prefix(r"\\?\").unwrap_or(at);
            links.iter().find(|(l, _)| l.eq_ignore_ascii_case(at)).map(|(_, t)| t.to_string())
        };
        let root = |path: &str| real_root(path, local, link);
        let at = |root: &str, followed: bool| Some((root.to_string(), followed));
        let share = r"\\?\UNC\nas-prova\foto\";
        assert_eq!(root(r"C:\NAS\Film\a.jpg"), at(share, true));
        assert_eq!(root(r"c:\nas\Film"), at(share, true), "capitals or not");
        assert_eq!(root(r"\\?\C:\NAS\Film"), at(share, true), "made canonical");
        assert_eq!(root("C:/NAS/Film"), at(share, true));
        assert_eq!(root(r"C:\NAS"), at(share, true), "the link itself");
        assert_eq!(root(r"C:\NT\Film"), at(share, true), "the target as NTFS keeps it");
        assert_eq!(root(r"C:\Plain\Film"), at(r"\\nas-prova\foto\", true));
        assert_eq!(root(r"C:\Stick\DCIM\a.jpg"), at(r"\\?\Volume{0000-1111}\", true), "a stick mounted in a folder");
        assert_eq!(root(r"C:\Old\me\a.jpg"), at(r"C:\", true));
        assert_eq!(root(r"C:\ToZ\a.jpg"), at(r"Z:\", true), "a link to a network drive");
        assert_eq!(root(r"C:\Users\me\a.jpg"), at(r"C:\", false));
        assert_eq!(root(r"\\?\C:\Users"), at(r"\\?\C:\", false));
        assert_eq!(root(r"C:\Rel\a.jpg"), at(r"C:\", false), "a relative link is not followed");
        assert_eq!(root(r"C:\Loop\a.jpg"), at(r"C:\", true), "a circle ends");
        assert_eq!(root(r"Z:\Film\a.jpg"), at(r"Z:\", false));
        assert_eq!(root(r"\\nas-prova\foto\Film"), at(r"\\nas-prova\foto\", false));
        assert_eq!(root(r"\\?\UNC\nas-prova\foto\Film"), at(share, false));
        for path in [r"foto\a.jpg", r"\\.\PhysicalDrive0", r"\\nas-prova", r"\\nas-prova\", ""] {
            assert_eq!(root(path), None, "{path}");
        }
    }
}
