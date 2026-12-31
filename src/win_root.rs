//! Where a path of Windows really is, for `GetDriveTypeW` (`devices::on_network`,
//! `recycle_bin::has_recycle_bin`): the root of the place a path leads to, through the links and the
//! junctions on its way that are on a disk of this computer, as Linux makes a path canonical. A
//! folder `C:\NAS` that leads to `\\nas\foto` is on the network; a stick mounted in a folder is a
//! stick (Dischi 2 of 9/12). Nothing is read on a share: one that does not answer cannot hold the
//! window. The reading of the roots without Windows, so that it is tested on Linux too. And where
//! the add-ons of the Microsoft Store copy really are, for the programs it starts (`for_a_child`).

use std::path::{Path, PathBuf};

/// `GetDriveTypeW`'s answers.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const DRIVE_REMOVABLE: u32 = 2;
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
        let here = matches!(kind, DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_RAMDISK);
        if here {
            seen(root);
        }
        here
    };
    let (root, followed) = real_root(path.to_str()?, local, link_here)?;
    if followed {
        log!("{path:?} through a link: on {root:?}");
    }
    let kind = asked.into_inner().filter(|(r, _): &(String, u32)| *r == root).map(|(_, kind)| kind);
    Some((root, followed, kind))
}

/// The target of the link or junction `at`, read on its own disk, not where it leads
/// (`symlink_metadata`, `read_link`); `None` for anything else.
#[cfg(windows)]
fn link_here(at: &str) -> Option<String> {
    let linked = std::fs::symlink_metadata(at).ok()?.file_type().is_symlink();
    linked.then(|| std::fs::read_link(at).ok()).flatten().map(|t| t.to_string_lossy().into_owned())
}

/// The root `root` is a disk of this computer (`LOCAL_ROOTS`).
#[cfg(windows)]
pub(crate) fn seen(root: &str) {
    LOCAL_ROOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(root_key(root));
}

/// The letter of `root` was given to a drive of the network: its links are not read from the window,
/// which a share that does not answer would hold.
#[cfg(windows)]
pub(crate) fn forget(root: &str) {
    LOCAL_ROOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&root_key(root));
}

/// The roots found on a disk of this computer in this run (`real_root_here`, and the drives listed by
/// `devices::scan`; by `root_key`): their links are read also from the window (`network_here_now`),
/// where Windows is not asked.
#[cfg(windows)]
static LOCAL_ROOTS: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// A root as `LOCAL_ROOTS` keeps it: `C:\` and `\\?\C:\` the same, capitals or not.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn root_key(root: &str) -> String {
    root.strip_prefix(r"\\?\").filter(|r| r.as_bytes().get(1) == Some(&b':')).unwrap_or(root).to_ascii_lowercase()
}

/// `network_now` of `path` from the window: links read only on the roots found on a disk of this
/// computer before (`LOCAL_ROOTS`), the roots of the network as `network` knows them. `None` for
/// a name that is not Unicode, or a relative path.
#[cfg(windows)]
pub(crate) fn network_here_now(path: &std::path::Path, network: impl Fn(&str) -> bool) -> Option<bool> {
    let local = |root: &str| LOCAL_ROOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&root_key(root));
    network_now(path.to_str()?, local, network, link_here)
}

/// Whether the window may look at `path` on the disk (`Path::exists`): on Windows only on a disk of
/// this computer found before (`LOCAL_ROOTS`), through its links. Elsewhere the mount table has said
/// already what is on the network (`devices::on_network_now`).
#[cfg(windows)]
pub(crate) fn seen_here(path: &std::path::Path) -> bool {
    let local = |root: &str| LOCAL_ROOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&root_key(root));
    path.to_str().is_some_and(|path| on_a_disk_seen(path, local, link_here))
}

#[cfg(not(windows))]
pub(crate) fn seen_here(_: &std::path::Path) -> bool {
    true
}

/// Whether the Windows path `path` leads, as `real_root` follows it, to a disk of this computer found
/// before (`local`). A letter never asked may be a drive of the network whose share does not answer:
/// looked at from the window, it would hold it.
#[cfg_attr(not(windows), allow(dead_code))]
fn on_a_disk_seen(path: &str, local: impl Fn(&str) -> bool, link: impl Fn(&str) -> Option<String>) -> bool {
    real_root(path, &local, link).is_some_and(|(root, _)| !crate::devices::unc_root(&root) && local(&root))
}

/// Whether the Windows path `path` is on a share of the network, asked from the window, where
/// Windows is never asked (`GetDriveTypeW` opens the root, and a share that does not answer held
/// the window, audit of 9/12 item 1): as `real_root`, the links read only on the roots already
/// found on a disk of this computer (`local`), and the root it leads to a share, or one already
/// found on the network (`network`). `C:\NAS\Film`, entered from the grid with `C:\NAS` a link
/// to `\\nas\foto`, is on the network (Dischi 2 of 9/12). A link to a drive not asked yet in this
/// run stays where it leads, not of the network, as a letter never seen.
#[cfg_attr(not(windows), allow(dead_code))]
fn network_now(path: &str, local: impl Fn(&str) -> bool, network: impl Fn(&str) -> bool, link: impl Fn(&str) -> Option<String>) -> Option<bool> {
    real_root(path, local, link).map(|(root, _)| crate::devices::unc_root(&root) || network(&root))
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

/// `path`, an add-on EyeCanSee starts or a folder it asks Explorer for, as another program finds
/// it. The Microsoft Store copy is shown its own files in `%LOCALAPPDATA%\eyecansee`, while
/// Windows keeps them in the package's `LocalCache`; what it starts is outside the package and is
/// shown no such thing. By the path shown here the PDF engine ran without finding the pdfium.dll
/// next to it (no text to select, copy or find), and Explorer opened nothing (Windows 11, 13/12). The
/// same path on every other copy, and when Windows does not tell the real one.
pub(crate) fn for_a_child(path: PathBuf) -> PathBuf {
    static KNOWN: Known = Known::new(Vec::new());
    #[cfg(test)]
    if tests::AS_STORE.get() {
        return tests::stored(&path);
    }
    if !(cfg!(windows) && crate::update::packaged()) {
        return path;
    }
    real_path(path, &KNOWN, |p| std::fs::canonicalize(p).ok())
}

/// `path`, a file or folder of EyeCanSee's own, as its windows say it: where the person finds it
/// in Explorer (`for_a_child`; the Store copy named a folder that was not there, 13/12).
pub(crate) fn said(path: PathBuf) -> String {
    for_a_child(path).display().to_string()
}

/// The real paths found: the add-ons are asked for at every frame, the disk is not (P.9 of 6/12).
type Known = std::sync::Mutex<Vec<(PathBuf, PathBuf)>>;

/// A file not written yet (the saved servers, before the first) by its folder: the server manager
/// says where it will be.
fn real_path(path: PathBuf, known: &Known, real: impl Fn(&Path) -> Option<PathBuf>) -> PathBuf {
    let mut known = known.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, there)) = known.iter().find(|(shown, _)| *shown == path) {
        return there.clone();
    }
    let real = |p: &Path| real(p).and_then(|p| plain(&p));
    let in_its_folder = || Some(real(path.parent()?)?.join(path.file_name()?));
    let Some(there) = real(&path).or_else(in_its_folder) else { return path };
    known.push((path, there.clone()));
    there
}

/// `\\?\C:\…`, as Windows tells where a file really is, without its prefix. `None` for what is
/// not the same without it: a share, a volume without a letter, a path of 260 characters or more.
fn plain(path: &Path) -> Option<PathBuf> {
    let rest = path.to_str()?.strip_prefix(r"\\?\")?;
    let disk = matches!(rest.as_bytes(), [letter, b':', b'\\', ..] if letter.is_ascii_alphabetic());
    (disk && rest.encode_utf16().count() < 260).then(|| PathBuf::from(rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// This thread's test as in the Store copy: `for_a_child` gives `stored`.
        pub(super) static AS_STORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A made-up real place of `path`.
    pub(super) fn stored(path: &Path) -> PathBuf {
        PathBuf::from(format!("made-up-package/{}", path.display()))
    }

    /// What the windows say of EyeCanSee's own files in the Store copy is where they really are: the
    /// image kept when a phone or a server does not take it, the saved servers, the bookmarks. Found
    /// on Windows 11 on 13/12 with the package of 0.78.0: that folder, typed in Explorer, was not there.
    #[test]
    fn the_windows_say_where_the_store_copy_s_files_are() {
        let files: [fn() -> String; 3] = [crate::servers::file, crate::bookmarks::file, crate::kept::tests::folder_said];
        let shown = files.map(|f| f());
        AS_STORE.set(true);
        let store = files.map(|f| f());
        AS_STORE.set(false);
        for (shown, store) in shown.iter().zip(&store) {
            assert!(!shown.is_empty() && !shown.contains("made-up-package"), "{shown}");
            assert_eq!(store, &stored(Path::new(shown)).display().to_string());
        }
    }

    /// The Store copy's own files (13/12): the programs it starts get the real path, without the
    /// prefix, asked of the disk once; a path Windows does not tell, or that needs its prefix,
    /// stays as it is and is asked again. Every other copy as before.
    #[test]
    fn the_store_copy_s_own_files_by_their_real_path() {
        let shown = || PathBuf::from(r"C:\Users\made-up\AppData\Local\eyecansee\components-store\pdf-engine-1\engine.exe");
        let there = r"C:\Users\made-up\AppData\Local\Packages\MadeUp_0\LocalCache\Local\eyecansee\components-store\pdf-engine-1\engine.exe";
        assert_eq!(for_a_child(shown()), shown(), "not the Store copy");
        let known = Known::default();
        assert_eq!(real_path(shown(), &known, |_| None), shown());
        let long = format!(r"\\?\C:\{}\engine.exe", "a".repeat(250));
        for needed in [r"\\?\UNC\nas-prova\a\engine.exe", r"\\?\Volume{0000-1111}\engine.exe", r"\\?\C:", long.as_str()] {
            assert_eq!(real_path(shown(), &known, |_| Some(PathBuf::from(needed))), shown(), "{needed}");
        }
        assert_eq!(real_path(shown(), &known, |_| Some(PathBuf::from(format!(r"\\?\{there}")))), PathBuf::from(there));
        assert_eq!(real_path(shown(), &known, |_| panic!("asked again")), PathBuf::from(there));
    }

    /// Found on Windows 11 on 13/12: with no server saved yet, the server manager of the Store copy still
    /// named the folder that is not there. A folder missing too stays as it is.
    #[test]
    fn a_file_not_written_yet_by_its_folder() {
        let shown = || PathBuf::from("C:/made-up/eyecansee/servers.json");
        let folder = |p: &Path| (p == Path::new("C:/made-up/eyecansee")).then(|| PathBuf::from(r"\\?\C:\made-up\package\eyecansee"));
        assert_eq!(real_path(shown(), &Known::default(), |_| None), shown());
        assert_eq!(real_path(shown(), &Known::default(), folder), Path::new(r"C:\made-up\package\eyecansee").join("servers.json"));
    }

    /// The window looks only at a disk of this computer found before: not at a letter never asked (a
    /// drive of the network with its share off), nor through a link that leads to one or to a share.
    #[test]
    fn the_window_looks_only_at_a_disk_seen() {
        let links = [(r"C:\NAS", r"\\nas-prova\foto"), (r"C:\ToZ", r"Z:\Film")];
        let local = |root: &str| root_key(root) == r"c:\";
        let link = |at: &str| links.iter().find(|(l, _)| l.eq_ignore_ascii_case(at)).map(|(_, t)| t.to_string());
        let seen = |path: &str| on_a_disk_seen(path, local, link);
        assert!(seen(r"C:\Foto\a.jpg") && seen("c:/foto") && seen(r"\\?\C:\Foto"));
        for path in [r"Z:\Film", r"\\nas-prova\foto\2024", "//nas-prova/foto", r"C:\NAS\2024", r"C:\ToZ\a.jpg", "foto", "made-up:word"] {
            assert!(!seen(path), "{path}");
        }
    }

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

    /// Dischi 2 of 9/12 with the share watched away from the window (audit of 9/12, item 1): from
    /// the window, a folder entered from the grid through a link under `C:\` to a share is on the
    /// network, Windows never asked; links read only on the roots found on a disk of this
    /// computer before, nothing on a share nor on a drive not asked yet; a root found on the
    /// network before (`Z:\`) is one.
    #[test]
    fn on_the_network_from_the_window_through_links() {
        let links = [(r"C:\NAS", r"\\?\UNC\nas-prova\foto"), (r"C:\ToZ", r"Z:\Film"), (r"C:\ToY", r"Y:\Film"), (r"C:\Old", r"C:\Users")];
        let local = |root: &str| root_key(root) == r"c:\";
        let link = |at: &str| {
            let at = at.strip_prefix(r"\\?\").unwrap_or(at);
            assert!(at.get(..2).is_some_and(|d| d.eq_ignore_ascii_case("C:")), "{at} read: not a disk found before");
            links.iter().find(|(l, _)| l.eq_ignore_ascii_case(at)).map(|(_, t)| t.to_string())
        };
        let network = |root: &str| root.eq_ignore_ascii_case(r"Z:\");
        let now = |path: &str| network_now(path, local, network, link);
        assert_eq!(now(r"C:\NAS\Film"), Some(true), "through a link to a share");
        assert_eq!(now(r"\\?\C:\NAS\Film"), Some(true), "made canonical");
        assert_eq!(now(r"C:\ToZ\a.jpg"), Some(true), "through a link to a drive of the network found before");
        assert_eq!(now(r"C:\ToY\a.jpg"), Some(false), "a drive not asked yet: not of the network");
        assert_eq!(now(r"C:\Old\me"), Some(false));
        assert_eq!(now(r"C:\Users\me"), Some(false));
        assert_eq!(now(r"\\nas-prova\foto\Film"), Some(true));
        assert_eq!(now(r"Z:\Film"), Some(true));
        assert_eq!(now(r"D:\Foto"), Some(false), "a disk not found before: nothing read on it");
        assert_eq!(now(r"foto\a.jpg"), None);
        assert_eq!(root_key(r"\\?\C:\"), root_key(r"c:\"));
        assert_eq!(root_key(r"\\?\UNC\nas\foto\"), r"\\?\unc\nas\foto\");
    }
}
