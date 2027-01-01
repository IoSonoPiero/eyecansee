//! `/syn/`, listed and answered as the FTP server of a Synology NAS does (SYNFTP, seen 26/12; here
//! every name and value is made up): no lines "." and ".." in MLSD nor in LIST, a link to a folder
//! as one in both ("type=Os.unix=slink:<where>", "l"), and MLST with the `unique` of a folder at
//! "<folder>/." and "<folder>/..", the ".." followed on the disk. The links with `relative` in their
//! name hold a relative path; the others a whole one, which MLST does not go through ("550"), as
//! there. That it answers "<folder>/." is supposed: only "<folder>" and "." were seen.
//! What a test changes of it (`Syn`) makes the servers that could fool those answers.
//!
//! What it holds: `keep/target/precious.jpg`, where the links lead; `top/`, with `a.jpg`, the links
//! `link` and `relative-link` (to `keep/target/`) and `self` (to `top/` itself), and `real/` with
//! `r.jpg` and `relative-up` (to `top/`); `pair/`, with `real/p.jpg` and `twin`, a link to it;
//! `plain/`, with no link, `sub/s.jpg`; and a trash with `link` and `gone/` (`g.jpg` and `link`).

use super::{Kind, Seen};

/// How `/syn/` is unlike a Synology NAS, for a test.
#[derive(Clone, Copy, Default)]
pub struct Syn {
    /// A link to a folder is listed as the folder it leads to, with its `unique`, and gone through.
    pub followed: bool,
    /// So, but with the `unique` of the link itself.
    pub own: bool,
    /// ".." taken off the path as text, with the name before it.
    pub by_text: bool,
    /// So, but only where that name is there: "550" otherwise.
    pub by_steps: bool,
    /// The answer to MLST of a path, given the usual one, in its place.
    pub twist: Option<fn(&str, &str) -> Option<String>>,
}

/// Whether the real folder `dir` is one of these.
pub(super) fn here(dir: &str) -> bool {
    dir == "syn" || dir.starts_with("syn/")
}

/// The `unique` of the item whose real path is `real`.
fn unique(real: &str) -> String {
    format!("F3U{}", real.bytes().map(|b| format!("{b:02x}")).collect::<String>())
}

fn facts(kind: &str, unique: &str, size: usize) -> String {
    format!("modify=20260101000000;type={kind};unique={unique};size={size};UNIX.mode=0777;UNIX.owner=fake;UNIX.group=users;")
}

/// The path a link holds.
fn held(name: &str, to: &str) -> String {
    if name.contains("relative") { format!("../{to}") } else { format!("/{to}") }
}

impl Seen {
    /// The lines of LIST of the real folder `dir` (`here`).
    pub(super) fn list_synology(&self, dir: &str) -> String {
        let syn = *self.syn.lock().unwrap();
        let line = |(name, kind): (String, &Kind)| match kind {
            Kind::Link(to) if !syn.followed && !syn.own => format!("lrwxrwxrwx   1 fake     users          18 Jan 01 00:00 {name} -> {}\r\n", held(&name, to)),
            Kind::Dir | Kind::Link(_) => format!("drwxrwxrwx   1 fake     users          18 Jan 01 00:00 {name}\r\n"),
            _ => format!("-rwxrwxrwx   1 fake     users {:>11} Jan 01 00:00 {name}\r\n", self.content(&format!("/{dir}/{name}")).map_or(0, <[u8]>::len)),
        };
        self.children(dir).into_iter().map(line).collect()
    }

    /// The lines of MLSD of the real folder `dir` (`here`).
    pub(super) fn mlsd_synology(&self, dir: &str) -> String {
        self.children(dir).into_iter().map(|(name, _)| format!("{} {name}\r\n", self.facts_synology(dir, &name).unwrap_or_default())).collect()
    }

    /// The facts of the item `name` of the real folder `dir`.
    fn facts_synology(&self, dir: &str, name: &str) -> Option<String> {
        let (syn, own) = (*self.syn.lock().unwrap(), unique(&format!("{dir}/{name}")));
        Some(match self.item(dir, name)? {
            Kind::Dir => facts("dir", &own, 18),
            Kind::Link(_) if syn.own => facts("dir", &own, 18),
            Kind::Link(to) if syn.followed => facts("dir", &unique(to), 18),
            Kind::Link(to) => facts(&format!("Os.unix=slink:{}", held(name, to)), &own, 18),
            _ => facts("file", &own, self.content(&format!("/{dir}/{name}")).map_or(0, <[u8]>::len)),
        })
    }

    /// The answer to MLST `path`, if it is of `/syn/`; every one asked is in `Seen::asked`.
    pub(super) fn mlst_synology(&self, path: &str) -> Option<String> {
        if !here(path.trim_matches('/')) {
            return None;
        }
        self.asked.lock().unwrap().push(format!("MLST {path}"));
        let said = match self.at_synology(path) {
            Some((facts, real)) => format!("250- Start of list for {path}\r\n {facts} /{real}\r\n250 End of list"),
            None => format!("550 {path} can't be listed"),
        };
        let twist = self.syn.lock().unwrap().twist;
        Some(twist.and_then(|twist| twist(path, &said)).unwrap_or(said))
    }

    /// The facts of what is at `path`, and its real path.
    fn at_synology(&self, path: &str) -> Option<(String, String)> {
        let syn = *self.syn.lock().unwrap();
        let mut path = path.to_string();
        if syn.by_text || syn.by_steps {
            let mut left: Vec<&str> = Vec::new();
            for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
                if part != ".." {
                    left.push(part);
                } else if syn.by_steps && self.folder(&left.join("/")).is_none() {
                    return None;
                } else {
                    left.pop();
                }
            }
            // A "." at the end is of the folder, a link gone through.
            path = format!("{}{}", left.join("/"), if path.ends_with("/.") { "/." } else { "" });
        }
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        // Folders gone through as the disk has them; the last item itself, a link not followed.
        let mut real = String::new();
        for (n, part) in parts.iter().enumerate() {
            match *part {
                "." => {}
                ".." => real = real.rsplit_once('/').map_or("", |(up, _)| up).to_string(),
                name if n + 1 == parts.len() && !real.is_empty() => return Some((self.facts_synology(&real, name)?, format!("{real}/{name}"))),
                name => match self.item(&real, name)? {
                    Kind::Link(_) if !syn.followed && !syn.own && !name.contains("relative") => return None,
                    Kind::Dir | Kind::Link(_) => real = self.folder(&format!("{real}/{name}"))?,
                    _ => return None,
                },
            }
        }
        Some((facts("dir", &unique(&real), 18), real))
    }
}
