//! The address bar completes the name of the folder being typed (#380): the rest of the first
//! folder that matches, in grey after the cursor; Tab takes it with the separator after it. Only
//! on this computer's disks and memory sticks: phones and servers would read the network at every
//! letter. The folder typed into is read once, away from the interface, when the part before the
//! last separator changes; the letters after it choose among its folders in memory.

use std::path::Path;

/// What the address bar proposes: the grey text after the cursor, and the field's text once Tab
/// takes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Proposal {
    pub(crate) grey: String,
    pub(crate) text: String,
}

/// An address typed on this computer: not a phone or a server (`mtp://`, `sftp://` and the
/// others), not a phone, a camera or a share mounted by gvfs, not a share of the network on
/// Windows (`\\server\share`), not between quotes (Windows' Copy as path, pasted whole).
fn on_this_computer(typed: &str, windows: bool) -> bool {
    let t = typed.trim_start();
    !(t.contains("://") || t.contains("/gvfs/") || t.starts_with('"') || (windows && (t.starts_with(r"\\") || t.starts_with("//"))))
}

/// The folder typed into, as typed up to its last separator (included), and the start of the
/// name typed after it. On Windows `\` and `/` both separate.
pub(crate) fn split(typed: &str, windows: bool) -> Option<(&str, &str)> {
    if !on_this_computer(typed, windows) {
        return None;
    }
    let at = if windows { typed.rfind(['/', '\\']) } else { typed.rfind('/') }?;
    Some((&typed[..=at], &typed[at + 1..]))
}

/// Where in `name` the `typed` start ends, when `name` starts with it: capitals and small letters
/// apart, as on Linux, or together (`caseless`), as on Windows. Character by character: in a
/// name without their case some letters are longer or shorter in bytes.
fn covers(name: &str, typed: &str, caseless: bool) -> Option<usize> {
    let mut chars = name.char_indices();
    for t in typed.chars() {
        let (_, c) = chars.next()?;
        let same = if caseless { c.to_lowercase().eq(t.to_lowercase()) } else { c == t };
        if !same {
            return None;
        }
    }
    Some(chars.next().map_or(name.len(), |(i, _)| i))
}

/// The proposal for `typed`, among `folders` (the folders of the one typed into, in the grid's
/// order): the first that starts with what follows the last separator. None with nothing typed
/// after it (the bar shows the open folder, or Tab just took a name: Tab leaves the bar as
/// before), hidden folders only once the dot is typed. Tab writes the folder's own name, with its
/// capitals (on Windows `c:\us` becomes `c:\Users\`), then the separator typed last.
pub(crate) fn propose(typed: &str, folders: &[String], windows: bool) -> Option<Proposal> {
    let (parent, start) = split(typed, windows)?;
    if start.is_empty() {
        return None;
    }
    let hidden = start.starts_with('.');
    let (name, at) = folders.iter().filter(|f| hidden || !f.starts_with('.')).find_map(|f| covers(f, start, windows).map(|at| (f, at)))?;
    let sep = &parent[parent.len() - 1..];
    Some(Proposal { grey: format!("{}{sep}", &name[at..]), text: format!("{parent}{name}{sep}") })
}

/// The folders in `dir`, in the grid's order (`source::natural`), links to folders among them;
/// none on a share of the network. Read away from the interface: a slow memory stick, or a folder
/// with thousands of folders in it, takes its time.
pub(crate) fn folders(dir: &Path) -> Vec<String> {
    if crate::devices::on_network(dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| match e.file_type() {
            Ok(t) if t.is_symlink() => std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort_by(|a, b| crate::source::natural(a, b));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    /// The text after Tab, for `typed` among `folders` on one system.
    fn after_tab(typed: &str, folders: &[&str], windows: bool) -> Option<String> {
        propose(typed, &names(folders), windows).map(|p| p.text)
    }

    /// The first folder in the grid's order: "photo2" before "photo10", capitals and small letters
    /// together; more letters narrow it.
    #[test]
    fn natural_order() {
        let mut f = names(&["photo10", "Photo3", "photo2", "pictures"]);
        f.sort_by(|a, b| crate::source::natural(a, b));
        assert_eq!(f, ["photo2", "Photo3", "photo10", "pictures"]);
        let p = propose("/home/anna/p", &f, false).unwrap();
        assert_eq!(p, Proposal { grey: "hoto2/".into(), text: "/home/anna/photo2/".into() });
        assert_eq!(propose("/home/anna/pi", &f, false).unwrap().grey, "ctures/");
        assert_eq!(propose("/home/anna/photo1", &f, false).unwrap().grey, "0/");
        assert_eq!(propose("/home/anna/px", &f, false), None);
    }

    /// Linux: capitals and small letters apart, as in a terminal. Windows: together, and Tab
    /// writes the folder's own name. The rule is a parameter: Windows' is tried here on Linux.
    #[test]
    fn capitals_on_each_system() {
        let f = ["Pictures", "pictures old"];
        assert_eq!(after_tab("/home/anna/P", &f, false).as_deref(), Some("/home/anna/Pictures/"));
        assert_eq!(after_tab("/home/anna/p", &f, false).as_deref(), Some("/home/anna/pictures old/"));
        assert_eq!(after_tab("/home/anna/PI", &f, false), None);
        assert_eq!(after_tab(r"C:\Users\anna\pI", &f, true).as_deref(), Some(r"C:\Users\anna\Pictures\"));
        assert_eq!(propose(r"C:\Users\anna\pI", &names(&f), true).unwrap().grey, r"ctures\");
        // Letters whose small one is longer or shorter in bytes: no slice in the middle of one.
        assert_eq!(after_tab("/x/İ", &["İstanbul"], false).as_deref(), Some("/x/İstanbul/"));
        assert_eq!(after_tab(r"D:\ı", &["Istanbul"], true), None);
        assert_eq!(after_tab(r"D:\ǅ", &["ǆemal"], true).as_deref(), Some(r"D:\ǆemal\"));
        assert_eq!(after_tab(r"D:\ä", &["Äpfel"], true).as_deref(), Some(r"D:\Äpfel\"));
        assert_eq!(after_tab("/x/ä", &["Äpfel"], false), None);
    }

    /// Hidden folders (a dot in front) only once the dot is typed.
    #[test]
    fn hidden_only_after_the_dot() {
        let f = [".config", ".cache", "cache", "config"];
        assert_eq!(propose("/home/anna/c", &names(&f), false).unwrap().text, "/home/anna/cache/");
        assert_eq!(propose("/home/anna/.c", &names(&f), false).unwrap().text, "/home/anna/.config/");
        assert_eq!(propose("/home/anna/.ca", &names(&f), false).unwrap().text, "/home/anna/.cache/");
        assert_eq!(after_tab("/home/anna/co", &[".config"], false), None);
    }

    /// The separator typed last goes after the name; on Linux `\` is a letter of a name. Nothing
    /// typed after the separator: no proposal, so Tab leaves the bar as before. A whole name
    /// typed: only its separator in grey.
    #[test]
    fn separators() {
        let f = ["Pictures"];
        assert_eq!(after_tab("C:/Users/anna/Pi", &f, true).as_deref(), Some("C:/Users/anna/Pictures/"));
        assert_eq!(after_tab(r"C:\Users/anna\Pi", &f, true).as_deref(), Some(r"C:\Users/anna\Pictures\"));
        assert_eq!(split(r"/home/a\b", false), Some(("/home/", r"a\b")));
        assert_eq!(split(r"C:\Users\an", true), Some((r"C:\Users\", "an")));
        assert_eq!(split("C:", true), None);
        assert_eq!(split("Pictures", false), None);
        assert_eq!(after_tab("/", &f, false), None);
        assert_eq!(after_tab("/home/anna/", &f, false), None);
        assert_eq!(after_tab(r"C:\", &f, true), None);
        assert_eq!(propose("/home/anna/Pictures", &names(&f), false).unwrap(), Proposal { grey: "/".into(), text: "/home/anna/Pictures/".into() });
        assert_eq!(after_tab("~/Pi", &f, false).as_deref(), Some("~/Pictures/"));
        assert_eq!(after_tab("/P", &f, false).as_deref(), Some("/Pictures/"));
    }

    /// No proposal for phones, servers, gvfs mounts, shares of the network on Windows, quotes.
    #[test]
    fn none_for_phones_and_servers() {
        let f = ["DCIM", "Pictures"];
        for typed in ["mtp://R58N123/Internal storage/D", "sftp://anna@nas.lan/P", "ftp://nas.lan/P", "ftps://nas.lan:990/P", "SFTP://nas/P", "/run/user/1000/gvfs/mtp:host=Phone/Internal storage/D", "\"/home/anna/P"] {
            assert_eq!(after_tab(typed, &f, false), None, "{typed}");
            assert_eq!(after_tab(typed, &f, true), None, "{typed} on Windows");
        }
        assert_eq!(after_tab(r"\\nas\photos\P", &f, true), None);
        assert_eq!(after_tab("//nas/photos/P", &f, true), None);
        // On Linux `//` is the root.
        assert_eq!(after_tab("//home/P", &f, false).as_deref(), Some("//home/Pictures/"));
        // Spaces in front are kept, as Enter takes them away.
        assert_eq!(after_tab("  /home/P", &f, false).as_deref(), Some("  /home/Pictures/"));
    }

    /// Only folders, and links to folders; files, links to files and broken links stay out; in
    /// the grid's order.
    #[test]
    fn only_folders_are_read() {
        let dir = std::env::temp_dir().join(format!("eyecansee-complete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["photo10", "photo2", ".hidden", "Zeta"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("photo1.jpg"), b"x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("Zeta"), dir.join("link to zeta")).unwrap();
            std::os::unix::fs::symlink(dir.join("photo1.jpg"), dir.join("link to a file")).unwrap();
            std::os::unix::fs::symlink(dir.join("gone"), dir.join("broken")).unwrap();
        }
        let read = folders(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let want: &[&str] = if cfg!(unix) { &[".hidden", "link to zeta", "photo2", "photo10", "Zeta"] } else { &[".hidden", "photo2", "photo10", "Zeta"] };
        assert_eq!(read, want);
        assert!(folders(&dir).is_empty());
    }
}
