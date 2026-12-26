//! MLSD as ProFTPD writes it with `ShowSymlinks off` (seen on a ProFTPD 1.3.8 in podman, 19/12,
//! FCU), for the folders of `faithful`: the lines "." (`type=cdir`) and ".." (`type=pdir`) first,
//! with the `unique` of the folder and of the folder above it as the computer resolves them (the
//! ".." of a folder reached through a link is the folder above the one it leads to); a link to a
//! folder as `type=dir`, with the `unique` of the folder it leads to and a `size` fact (the length
//! of the path it holds), which a folder has not. The `unique` of a folder is that of MLST
//! (`Seen::mlst`).
//!
//! What `/pf/` holds, as the test server in podman did: `walk/` with `a.jpg`, `sub/b.jpg`,
//! `sib/s.jpg`, and links to folders: `out` (to `/pf/keep/`, outside), `self` (to `walk/`
//! itself), `up` (to `/pf/`), `zsib` (to `sib/`, beside it) and `sib/deep` (to `sub/`);
//! `keep/k.jpg`; `locked/` (`a.jpg`, and `link`, to `/pf/keep/`), whose link the server refuses
//! to delete with a "550" that does not say "permission" (B2 of 18/12, `refused`); `bits/`
//! (`a.jpg`, `uid.jpg`, `gid/in.jpg`, `sticky/in.jpg`), with the special bits that `mode` gives. A folder of
//! `walk/` deleted with DELE is refused with "550 Permission denied" (B2 of 18/12: a server may
//! say so for a folder, `refused`); elsewhere as the fake server refuses it ("550 not deleted").

use super::{Kind, Seen};

/// The folders listed as ProFTPD with `ShowSymlinks off` lists them: those of `OFF`, those their
/// links lead to, and `/pf/`, `/f1-from/` and `/f1-to/` with everything below them; so too `/rb/`,
/// its links told as links, `/rb-off/` (`super::broken`) and `/lf/`.
pub(super) fn faithful(dir: &str) -> bool {
    let tree = |top: &str| dir == top || dir.strip_prefix(top).is_some_and(|d| d.starts_with('/'));
    super::OFF.contains(&dir) || matches!(dir, "target" | "dup-off/real") || ["pf", "f1-from", "f1-to", "rb", "rb-off", "lf"].into_iter().any(tree)
}

/// The `unique` of a folder (`kind` 'd') or of a file ('f') at its real path, as `Seen::mlst`
/// gives it.
pub(super) fn unique(kind: char, real: &str) -> String {
    format!("{kind}{real}").bytes().map(|b| format!("{b:02x}")).collect()
}

/// The fact `UNIX.mode` of the item at `real`, of five digits as ProFTPD writes one with a special
/// bit (26/12, FTPBIT); "" of the others, which these listings give without it.
fn mode(real: &str) -> &'static str {
    match real {
        "pf/bits/gid" => "UNIX.mode=02775;",
        "pf/bits/sticky" => "UNIX.mode=01777;",
        "pf/bits/uid.jpg" => "UNIX.mode=04755;",
        _ => "",
    }
}

/// The answer to DELE of `path` in `/pf/` that is not the fake server's own: a folder of `walk/`
/// refused with "Permission denied", the link of `locked/` with another "550". `None`: as
/// everywhere.
pub(super) fn refused(seen: &Seen, path: &str) -> Option<&'static str> {
    let whole = path.trim_matches('/');
    if whole == "pf/locked/link" {
        return Some("550 Delete operation failed");
    }
    if whole != "pf/walk" && !whole.starts_with("pf/walk/") {
        return None;
    }
    let (dir, name) = seen.split(path)?;
    matches!(seen.found(&dir, name)?.0, Kind::Dir).then_some("550 Permission denied")
}

impl Seen {
    /// The lines of MLSD of the real folder `dir` (`faithful`).
    pub(super) fn mlsd_proftpd(&self, dir: &str) -> String {
        let parent = dir.rsplit_once('/').map_or("", |(p, _)| p);
        let mut lines = format!("modify=20261219100000;perm=flcdmpe;type=cdir;unique={}; .\r\n", unique('d', dir));
        lines += &format!("modify=20261219100000;perm=flcdmpe;type=pdir;unique={}; ..\r\n", unique('d', parent));
        for (name, kind) in self.children(dir) {
            // A link that leads nowhere is left out (`super::broken`).
            if (super::broken::on(dir) || super::broken::off(dir)) && self.dangling(kind) {
                continue;
            }
            let real = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
            lines += &match kind {
                Kind::Dir => format!("modify=20261219100000;perm=flcdmpe;type=dir;unique={};{} {name}\r\n", unique('d', &real), mode(&real)),
                Kind::Link(_) if super::broken::on(dir) => format!("modify=20261219100000;perm=adfrw;type=OS.unix=symlink;unique={}; {name}\r\n", unique('l', &real)),
                Kind::Link(to) => match self.folder(to) {
                    Some(there) => format!("modify=20261219100000;perm=flcdmpe;size={};type=dir;unique={}; {name}\r\n", to.len(), unique('d', &there)),
                    // A link whose folder is gone (`sib/deep` once `sub/` is deleted): as the link
                    // itself, ProFTPD's `lstat` [Unverified on a real ProFTPD].
                    None => format!("modify=20261219100000;perm=adfrw;type=OS.unix=symlink;unique={}; {name}\r\n", unique('l', &real)),
                },
                Kind::File(c) => format!("modify=20261219100000;perm=adfrw;size={};type=file;unique={};{} {name}\r\n", c.len(), unique('f', &real), mode(&real)),
                // Only with `Seen::tells`: as a file of its size.
                Kind::Broken(size) => format!("modify=20261219100000;perm=adfrw;size={size};type=file;unique={}; {name}\r\n", unique('f', &real)),
                // The size of the link itself, the length of the path it holds (23/12, FTPLF).
                Kind::FileLink(to, file) => format!("modify=20261219100000;perm=adfrw;size={};type=file;unique={}; {name}\r\n", format!("../{to}/{file}").len(), unique('f', &format!("{to}/{file}"))),
            };
        }
        lines
    }
}
