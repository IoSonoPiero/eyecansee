//! Folders whose MLSD shows a link to a file as the file it leads to, with its size and its date,
//! and gives no `unique` (FTPFC, 23/12):
//! - `/dup-apache/` (`photo.jpg`, `link.jpg`, a link to it, and `copy.jpg`, a copy with another
//!   date) and `/dup-apache-two/` (the first two): LIST shows the link as a file too, so nothing
//!   tells it. As the Apache FtpServer 1.2.1 lists a folder (seen in podman, 23/12);
//! - `/dup-big/` (`photo.jpg`, `link.jpg` and `twin.jpg`, a copy with the same date) and
//!   `/dup-big-two/` (the first two): LIST shows the link as one. As pyftpdlib 2.2.0, but for the
//!   `unique`, which that gives on Linux. The files are over `listing::LINK_SIZE`, so the listing
//!   of the folder asks no LIST.

use super::{Kind, Seen};

/// The bytes of those files: more than a link can be long.
pub(super) const BIG: &[u8] = &[7; 9000];

/// Whether the real folder `dir` is one of them.
pub(super) fn here(dir: &str) -> bool {
    dir.starts_with("dup-apache") || dir.starts_with("dup-big")
}

/// The line of LIST of the item `name` of the real folder `dir`; `None`: not a folder of these.
pub(super) fn line(dir: &str, name: &str, kind: &Kind) -> Option<String> {
    let day = if name == "copy.jpg" { 17 } else { 14 };
    match kind {
        Kind::FileLink(_, to) if dir.starts_with("dup-big") => Some(format!("lrwxrwxrwx   1 root     root {:>12} Dec 23 10:00 {name} -> {to}\r\n", to.len())),
        _ => here(dir).then(|| format!("-rw-------   1 user group {:>12} Nov {day}  2023 {name}\r\n", BIG.len())),
    }
}

impl Seen {
    /// The lines of MLSD of the real folder `dir` (`here`).
    pub(super) fn mlsd_followed(&self, dir: &str) -> String {
        let day = |name: &str| if name == "copy.jpg" { 17 } else { 14 };
        self.children(dir).into_iter().map(|(name, _)| format!("Size={};Modify=202311{}221320.000;Type=file; {name}\r\n", BIG.len(), day(&name))).collect()
    }
}
