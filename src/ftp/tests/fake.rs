//! A small FTP server on 127.0.0.1 for the tests of `ftp.rs`: plain threads, passive mode, no
//! TLS. What it holds (`ITEMS`):
//! - `/loop/`: the file `a.jpg` and `again`, a link to the folder itself; as on Linux, a path
//!   through more than 40 links is refused;
//! - `/move/`, for a move (#183): `a.jpg`, `sub/b.jpg`, `keep/back` (a link to `/move/`) and
//!   `out` (a link to `/loop/`);
//! - `/album/`, as a hostile server could list it (audit 2.3): `a.jpg` and `../victim.txt`, read
//!   at the path the client makes with that name;
//! - `/beach/`, with a name Windows cannot write (audit 2.4): `a.jpg` and `Mare 12:30.jpg`;
//! - `/links/`, listed as SFTPGo lists a folder (a Hetzner Storage Box, L17 of 2026-11-21, `GO`):
//!   `due.jpg`, `self` (a link to the folder itself), `uno.jpg`, and `zeta.jpg`, a link to `uno.jpg`;
//! - `/cut/`: `a.jpg`, `b.jpg`, which the server stops sending before its end, and `c.jpg`.
//! - `/shared/`: `a.jpg` and `.a.jpg.eyecansee-new`, the new version of it another computer is
//!   sending (audit 2.29 (h)), dated as LIST dates it: the server's clock, in its own time zone.
//! - `/slow/a.png`, a file of 1 MiB that the server sends in 32 s (audit 27/11 V.7), read by RETR only;
//! - `/slow-list/`, a folder whose LIST sends a line every 2 s, 16 in all, and `/mute-list/`,
//!   whose LIST sends nothing for 20 s (audit 15/12 T.1);
//! - `/endless/`, as a hostile server could list it (audit 27/11 S.10): its LIST goes on, a line
//!   that is no item after another, for `ENDLESS` bytes or until the client stops reading;
//! - `/long/`, as a hostile server could send a file (audit 27/11 S.10): `declared.png`, whose
//!   SIZE says 1 MiB, and any other name, with no SIZE; RETR sends 64 MiB of each;
//! - `/disk/`: the files of a folder of this computer (`Seen::disk`), for the tests on real files;
//! - for a move onto itself through a link (audit 27/11 F.1): `/photos/album/x.jpg`, `/desk/album`
//!   (a link to `/photos/album/`), `/via` (a link to `/photos/album/` too), and another folder of
//!   that name, `/other/album/y.jpg`.
//! - for a link to a folder as each server writes it in MLSD (audit 27/11 DS7): `/target/` with
//!   `precious.jpg`, and one folder per server (`DIALECTS`), each with `link`, a link to
//!   `/target/`; `/pyftpdlib/` holds `sub/b.jpg` and the link, the others `a.jpg` and the link.
//! - for the LIST that tells those links when it goes wrong (audit 6/12 T.2), two more folders of
//!   `DIALECTS` as pyftpdlib lists them: `/list-refused/` (`a.jpg` and `link`), whose LIST is
//!   refused ("425"), and `/list-unread/` (`sub/b.jpg` and `link`), whose LIST writes the line of
//!   the link with a date no client reads (`ls --time-style=long-iso`);
//! - for the checks of a move before anything moves (MNT, #424), each folder with a fault of its
//!   rename of an original put aside (`.name.eyecansee-moving`): in `/refuse/` (`free.jpg`,
//!   `taken.jpg`) the rename aside is always refused ("550"); in `/hush/` (`a.jpg`) the first
//!   rename aside is made, then the server closes the connection without an answer, and so in
//!   `/hush-back/` (`b.jpg`) the first rename back; in `/stuck/` (`a.jpg`) the first rename back
//!   is refused; in `/down/` (`a.jpg`) the rename aside is not made, the connection closes and
//!   the server answers no new one any more, as a server gone. `/refuse-to/`, `/hush-to/`,
//!   `/stuck-to/` and `/down-to/` hold other files with those names (`ELSE`).
//!
//! - `/caps/` (`img_001.jpg` and the folder `photos`) and `/caps-dirs/` (the folder `Album` only),
//!   as a server that does not tell capitals apart (#433): a name there is found with other
//!   capitals too, as Windows finds it (`CAPS`); so in `/caps-odd/` (`gone`, a link to nothing,
//!   and `img_002.jpg`); `/caps-from/IMG_001.JPG`, to move into `/caps/`; `/caps-ren/` (`a.jpg`,
//!   `b.jpg`), for Rename (#434): RNTO onto a name found with other capitals replaces that file;
//!   in `/caps-stuck/` (`a.jpg`) RNTO from a name of a rename's step (`.eyecansee-rename-`) to any
//!   other name than `a.jpg` is refused, as a second step that fails; in `/caps-stuck-back/`
//!   (`a.jpg`) any RNTO from such a name, the way back too, and so in `/caps-stuck-dir/` (the
//!   folder `album`), for a folder (audit 15/12 F.1);
//! - `/nosize/`, as a server without SIZE (Q57 of 4/12): SIZE of anything there is "502 not
//!   implemented"; it lists `b.jpg`;
//! - for the pool of connections (audit 2.31): the SIZE of `/hang-up.jpg` is answered, then the
//!   server closes the connection, as one closes an idle connection after its time; the SIZE of
//!   `/mute.jpg` closes it without an answer; the SIZE of `/meet.jpg` is answered only once the
//!   client has opened `MEET` connections, and refused after `MEET_WAIT` without them (FT).
//!
//! Files are measured (SIZE), read (RETR) and deleted (DELE), folders deleted only when empty
//! (RMD), items renamed (RNFR, RNTO: a file there is replaced, a folder is not), as a real server
//! does. A link leads nowhere once what it leads to is gone or renamed. A file sent (STOR) is kept
//! apart, by its path (`Seen::stored`), whatever the folder; DELE and a rename take that path. It has no MLSD (as vsftpd) but in `GO` and in
//! the folders of `DIALECTS`: the client falls back to LIST, whose Unix lines describe the links.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::ftp::Target;

/// Links the kernel follows in one path.
const LINKS: usize = 40;
const PHOTO: &[u8] = b"not a jpeg";
const HOSTILE: &[u8] = b"written by the server";
const UNO: &[u8] = b"the first photo, longer than the path of a link";
/// Another file with the name of one moved (MNT, #424).
pub const ELSE: &[u8] = b"another file, already there";

/// The folder listed as SFTPGo does (its MLSD and LIST as seen on a Storage Box, 2026-11-21):
/// MLSD tells a link as the file it is on the disk ("Type=file;Size=1" for a link to "."), LIST
/// with Go's letter "L" and no "-> where". A link to a folder read (RETR) starts a transfer with
/// no bytes, then "550 … is a directory"; SIZE of it is refused.
const GO: &str = "links";

/// Folders listed with MLSD as other servers write it (audit 27/11 DS7), each with the fact
/// `type` of `link`, a link to the folder `/target/`. Their LIST shows the link with an "l", as
/// the LIST of these servers does (`lstat`).
/// - pyftpdlib (`format_mlsx`: `os.stat`, the link followed: `type=dir`, and the `unique` of the
///   folder it leads to), ProFTPD with `ShowSymlinks off` (`mod_facts.c`: the type of the target)
///   and Pure-FTPd started with `-b` (`modernformat`: `stat` of the target): `dir`;
/// - ProFTPD (`ShowSymlinks` on, its default for MLSD): `OS.unix=symlink`, with `FactsOptions
///   UseSlink` `OS.unix=slink:/target`;
/// - Pure-FTPd (`modernformat`, `lstat`): `OS.unix=slink:`, the target written only for a guest.
const DIALECTS: &[(&str, &str)] = &[
    ("pyftpdlib", "dir"),
    ("proftpd-off", "dir"),
    ("pure-ftpd-b", "dir"),
    ("proftpd", "OS.unix=symlink"),
    ("proftpd-slink", "OS.unix=slink:/target"),
    ("pure-ftpd", "OS.unix=slink:"),
    (REFUSED, "dir"),
    (UNREAD, "dir"),
];

/// A folder of `DIALECTS` whose LIST is refused, and one whose LIST has a line no client reads:
/// the line of its link (audit 6/12 T.2).
const REFUSED: &str = "list-refused";
const UNREAD: &str = "list-unread";

enum Kind {
    Dir,
    File(&'static [u8]),
    /// A link to this folder (its real path).
    Link(&'static str),
    /// A link to this file (its real folder and name), as `GO` lists it: SIZE and RETR follow it.
    FileLink(&'static str, &'static str),
    /// A file of this size that cannot be read: RETR starts, sends nothing, then refuses.
    Broken(usize),
}

/// What the server holds: real folder (no slash at its ends, "" for "/"), name, kind.
const ITEMS: &[(&str, &str, Kind)] = &[
    ("", "loop", Kind::Dir),
    ("loop", "a.jpg", Kind::File(PHOTO)),
    ("loop", "again", Kind::Link("loop")),
    ("", "move", Kind::Dir),
    ("move", "a.jpg", Kind::File(PHOTO)),
    ("move", "keep", Kind::Dir),
    ("move/keep", "back", Kind::Link("move")),
    ("move", "out", Kind::Link("loop")),
    ("move", "sub", Kind::Dir),
    ("move/sub", "b.jpg", Kind::File(PHOTO)),
    ("", "album", Kind::Dir),
    ("album", "a.jpg", Kind::File(PHOTO)),
    ("album", "../victim.txt", Kind::File(HOSTILE)),
    ("", "beach", Kind::Dir),
    ("beach", "a.jpg", Kind::File(PHOTO)),
    ("beach", "Mare 12:30.jpg", Kind::File(PHOTO)),
    ("", "links", Kind::Dir),
    ("links", "uno.jpg", Kind::File(UNO)),
    ("links", "self", Kind::Link("links")),
    ("links", "due.jpg", Kind::File(PHOTO)),
    ("links", "zeta.jpg", Kind::FileLink("links", "uno.jpg")),
    ("", "cut", Kind::Dir),
    ("cut", "a.jpg", Kind::File(PHOTO)),
    ("cut", "b.jpg", Kind::Broken(10)),
    ("cut", "c.jpg", Kind::File(PHOTO)),
    ("", "shared", Kind::Dir),
    ("shared", "a.jpg", Kind::File(PHOTO)),
    ("shared", ".a.jpg.eyecansee-new", Kind::File(b"being sent")),
    ("", "photos", Kind::Dir),
    ("photos", "album", Kind::Dir),
    ("photos/album", "x.jpg", Kind::File(PHOTO)),
    ("", "desk", Kind::Dir),
    ("desk", "album", Kind::Link("photos/album")),
    ("", "via", Kind::Link("photos/album")),
    ("", "other", Kind::Dir),
    ("other", "album", Kind::Dir),
    ("other/album", "y.jpg", Kind::File(PHOTO)),
    ("", "target", Kind::Dir),
    ("target", "precious.jpg", Kind::File(PHOTO)),
    ("", "pyftpdlib", Kind::Dir),
    ("pyftpdlib", "sub", Kind::Dir),
    ("pyftpdlib/sub", "b.jpg", Kind::File(PHOTO)),
    ("pyftpdlib", "link", Kind::Link("target")),
    ("", "proftpd-off", Kind::Dir),
    ("proftpd-off", "a.jpg", Kind::File(PHOTO)),
    ("proftpd-off", "link", Kind::Link("target")),
    ("", "pure-ftpd-b", Kind::Dir),
    ("pure-ftpd-b", "a.jpg", Kind::File(PHOTO)),
    ("pure-ftpd-b", "link", Kind::Link("target")),
    ("", "proftpd", Kind::Dir),
    ("proftpd", "a.jpg", Kind::File(PHOTO)),
    ("proftpd", "link", Kind::Link("target")),
    ("", "proftpd-slink", Kind::Dir),
    ("proftpd-slink", "a.jpg", Kind::File(PHOTO)),
    ("proftpd-slink", "link", Kind::Link("target")),
    ("", "pure-ftpd", Kind::Dir),
    ("pure-ftpd", "a.jpg", Kind::File(PHOTO)),
    ("pure-ftpd", "link", Kind::Link("target")),
    ("", REFUSED, Kind::Dir),
    (REFUSED, "a.jpg", Kind::File(PHOTO)),
    (REFUSED, "link", Kind::Link("target")),
    ("", UNREAD, Kind::Dir),
    (UNREAD, "sub", Kind::Dir),
    ("list-unread/sub", "b.jpg", Kind::File(PHOTO)),
    (UNREAD, "link", Kind::Link("target")),
    ("", "refuse", Kind::Dir),
    ("refuse", "free.jpg", Kind::File(PHOTO)),
    ("refuse", "taken.jpg", Kind::File(PHOTO)),
    ("", "refuse-to", Kind::Dir),
    ("refuse-to", "taken.jpg", Kind::File(ELSE)),
    ("", "hush", Kind::Dir),
    ("hush", "a.jpg", Kind::File(PHOTO)),
    ("", "hush-back", Kind::Dir),
    ("hush-back", "b.jpg", Kind::File(PHOTO)),
    ("", "hush-to", Kind::Dir),
    ("hush-to", "a.jpg", Kind::File(ELSE)),
    ("hush-to", "b.jpg", Kind::File(ELSE)),
    ("", "stuck", Kind::Dir),
    ("stuck", "a.jpg", Kind::File(PHOTO)),
    ("", "stuck-to", Kind::Dir),
    ("stuck-to", "a.jpg", Kind::File(ELSE)),
    ("", "down", Kind::Dir),
    ("down", "a.jpg", Kind::File(PHOTO)),
    ("", "down-to", Kind::Dir),
    ("down-to", "a.jpg", Kind::File(ELSE)),
    ("", "caps", Kind::Dir),
    ("caps", "img_001.jpg", Kind::File(PHOTO)),
    ("caps", "photos", Kind::Dir),
    ("", "caps-dirs", Kind::Dir),
    ("caps-dirs", "Album", Kind::Dir),
    ("", "caps-odd", Kind::Dir),
    ("caps-odd", "gone", Kind::Link("nowhere")),
    ("caps-odd", "img_002.jpg", Kind::File(PHOTO)),
    ("", "caps-from", Kind::Dir),
    ("caps-from", "IMG_001.JPG", Kind::File(ELSE)),
    ("", "caps-ren", Kind::Dir),
    ("caps-ren", "a.jpg", Kind::File(PHOTO)),
    ("caps-ren", "b.jpg", Kind::File(ELSE)),
    ("", "caps-stuck", Kind::Dir),
    ("caps-stuck", "a.jpg", Kind::File(PHOTO)),
    ("", "caps-stuck-back", Kind::Dir),
    ("caps-stuck-back", "a.jpg", Kind::File(PHOTO)),
    ("", "caps-stuck-dir", Kind::Dir),
    ("caps-stuck-dir", "album", Kind::Dir),
    ("", "nosize", Kind::Dir),
    ("nosize", "b.jpg", Kind::File(PHOTO)),
];

/// The folders whose names are found with other capitals too (#433).
const CAPS: &[&str] = &["caps", "caps-dirs", "caps-odd", "caps-ren", "caps-stuck", "caps-stuck-back", "caps-stuck-dir"];

/// What the rename of an original put aside meets in the folders of MNT (`fault`).
enum Fault {
    /// "550 not renamed".
    Refused,
    /// Renamed, then the connection closed without an answer.
    HungUp,
    /// Not renamed, the connection closed without an answer, and no new one answered.
    Gone,
}

/// An item as `ITEMS` has it: its real folder and its name.
type Key = (String, String);

/// The real path of an item of `ITEMS`.
fn real_path((dir, name): &Key) -> String {
    if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") }
}

/// What the client did: the folders listed, in order, and the items deleted.
#[derive(Default)]
pub struct Seen {
    pub listed: Mutex<Vec<String>>,
    /// Each item of `ITEMS` deleted.
    removed: Mutex<HashSet<Key>>,
    /// The items renamed: where each is now (real folder, name), and which item of `ITEMS` it is.
    moved: Mutex<HashMap<Key, Key>>,
    /// The path of every STOR, in order.
    pub stors: Mutex<Vec<String>>,
    /// The files sent and not deleted, by path, with what arrived of them.
    pub stored: Mutex<HashMap<String, Vec<u8>>>,
    /// A folder of this computer whose files the server gives as `/disk/<name>` (SIZE, RETR).
    pub disk: Mutex<Option<std::path::PathBuf>>,
    /// Control connections the client opened.
    pub connections: AtomicUsize,
    /// The folders of MNT whose fault came once already (`fault`).
    faulted: Mutex<HashSet<&'static str>>,
    /// The server is gone (`Fault::Gone`): a new connection is closed at once.
    gone: std::sync::atomic::AtomicBool,
    /// As a server over a network: every answer waits this long (a round trip), and the files of
    /// `disk` are sent at these bytes a second.
    pub pace: Mutex<Option<(std::time::Duration, u64)>>,
    /// RETR of the files of `disk`, and their bytes sent.
    pub retrs: AtomicUsize,
    pub sent: std::sync::atomic::AtomicU64,
    /// Every SIZE and CWD, with its path, in order.
    pub asked: Mutex<Vec<String>>,
}

impl Seen {
    /// The names in the folder `path` (links followed), as LIST gives them.
    pub fn names(&self, path: &str) -> Vec<String> {
        self.folder(path).map(|dir| self.children(&dir).into_iter().map(|(n, _)| n).collect()).unwrap_or_default()
    }

    /// Whether the item `name` of the real folder `dir` of `ITEMS` was deleted.
    pub fn deleted(&self, dir: &str, name: &str) -> bool {
        self.removed.lock().unwrap().contains(&(dir.to_string(), name.to_string()))
    }

    /// What is at `name` of the real folder `dir`, unless deleted or renamed away: its kind and
    /// which item of `ITEMS` it is.
    fn found(&self, dir: &str, name: &str) -> Option<(&'static Kind, Key)> {
        let key = (dir.to_string(), self.as_there(dir, name));
        let original = {
            let moved = self.moved.lock().unwrap();
            match moved.get(&key) {
                Some(original) => original.clone(),
                None if moved.values().any(|o| *o == key) => return None,
                None => key,
            }
        };
        if self.removed.lock().unwrap().contains(&original) {
            return None;
        }
        let kind = ITEMS.iter().find(|(d, n, _)| *d == original.0 && *n == original.1).map(|(_, _, k)| k)?;
        Some((kind, original))
    }

    /// `name` as the real folder `dir` has it: in `CAPS` the name there with other capitals. The
    /// name itself first, and a name renamed in comes before one of `ITEMS` renamed away (#434:
    /// "a.jpg" renamed "A.JPG" is there as "A.JPG").
    fn as_there(&self, dir: &str, name: &str) -> String {
        if !CAPS.contains(&dir) {
            return name.to_string();
        }
        let moved = self.moved.lock().unwrap();
        let away = |n: &str| moved.values().any(|o| o.0 == dir && o.1 == n) && !moved.contains_key(&(dir.to_string(), n.to_string()));
        let keys = moved.keys().filter(|k| k.0 == dir).map(|k| k.1.clone());
        let there: Vec<String> = keys.chain(ITEMS.iter().filter(|(d, n, _)| *d == dir && !away(n)).map(|(_, n, _)| n.to_string())).collect();
        let found = there.iter().find(|n| *n == name).or_else(|| there.iter().find(|n| n.eq_ignore_ascii_case(name)));
        found.cloned().unwrap_or_else(|| name.to_string())
    }

    /// The item `name` of the real folder `dir`, unless deleted or renamed away.
    fn item(&self, dir: &str, name: &str) -> Option<&'static Kind> {
        self.found(dir, name).map(|(kind, _)| kind)
    }

    /// The names and kinds of what the real folder `dir` holds, renamed items too.
    fn children(&self, dir: &str) -> Vec<(String, &'static Kind)> {
        let moved: Vec<String> = self.moved.lock().unwrap().keys().filter(|k| k.0 == dir).map(|k| k.1.clone()).collect();
        let mut seen = HashSet::new();
        let names = ITEMS.iter().filter(|(d, _, _)| *d == dir).map(|(_, n, _)| n.to_string()).chain(moved);
        // A name of `ITEMS` that is there with other capitals (renamed) is listed as it is there.
        names.filter(|n| seen.insert(n.clone()) && self.as_there(dir, n) == *n).filter_map(|n| self.item(dir, &n).map(|k| (n, k))).collect()
    }

    /// An item listed with a name that holds a path (audit 2.3), at the path the client makes
    /// with it ("/album/../victim.txt").
    fn verbatim(&self, path: &str) -> Option<&'static Kind> {
        ITEMS.iter().find(|(d, n, _)| n.contains('/') && format!("/{d}/{n}") == path).map(|(_, _, k)| k)
    }

    /// The real path of the folder `path`, links followed; `None`: not a folder, or through too
    /// many links.
    fn folder(&self, path: &str) -> Option<String> {
        let (mut real, mut links) = (String::new(), 0);
        for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
            real = match self.found(&real, part)? {
                (Kind::Dir, original) => real_path(&original),
                // Only to what is there.
                (Kind::Link(to), _) => {
                    links += 1;
                    self.folder(to)?
                }
                (Kind::File(_) | Kind::FileLink(..) | Kind::Broken(_), _) => return None,
            };
        }
        (links <= LINKS).then_some(real)
    }

    /// The real folder holding the last item of `path`, and its name.
    fn split<'a>(&self, path: &'a str) -> Option<(String, &'a str)> {
        let (parent, name) = path.trim_end_matches('/').rsplit_once('/')?;
        Some((self.folder(parent)?, name))
    }

    /// The lines of LIST for a folder; in `GO` as SFTPGo writes them; in `UNREAD` a link with a
    /// date in another form.
    fn listing(&self, path: &str) -> Option<String> {
        let dir = self.folder(path)?;
        let (go, unread) = (dir == GO, dir == UNREAD);
        let lines = self.children(&dir).into_iter().map(|(name, kind)| match kind {
            Kind::Dir => format!("drwxr-xr-x    2 me       users        4096 Oct 30 09:10 {name}\r\n"),
            Kind::File(c) => format!("-rw-r--r--    1 me       users {:>11} Oct 30 09:10 {name}\r\n", c.len()),
            Kind::Broken(size) => format!("-rw-r--r--    1 me       users {size:>11} Oct 30 09:10 {name}\r\n"),
            Kind::Link(_) | Kind::FileLink(..) if go => format!("Lrwxrwxrwx 1 ftp ftp {:>12} Nov 21 08:25 {name}\r\n", link_size(kind)),
            Kind::Link(to) if unread => format!("lrwxrwxrwx    1 me       users           1 2026-10-30 09:10 {name} -> /{to}\r\n"),
            Kind::Link(to) => format!("lrwxrwxrwx    1 me       users           1 Oct 30 09:10 {name} -> /{to}\r\n"),
            Kind::FileLink(d, n) => format!("lrwxrwxrwx    1 me       users           1 Oct 30 09:10 {name} -> /{d}/{n}\r\n"),
        });
        Some(lines.collect())
    }

    /// The lines of MLSD for a folder of `GO` or of `DIALECTS`; `None` elsewhere (no MLSD there).
    fn mlsd(&self, path: &str) -> Option<String> {
        let dir = self.folder(path)?;
        if let Some((_, link)) = DIALECTS.iter().find(|(d, _)| *d == dir) {
            return Some(self.mlsd_as(&dir, link));
        }
        let dir = Some(dir).filter(|d| d == GO)?;
        let lines = self.children(&dir).into_iter().map(|(name, kind)| match kind {
            Kind::Dir => format!("Type=dir;Size=0;Modify=20261121082501; {name}\r\n"),
            Kind::File(c) => format!("Type=file;Size={};Modify=20261121082501; {name}\r\n", c.len()),
            Kind::Broken(size) => format!("Type=file;Size={size};Modify=20261121082501; {name}\r\n"),
            Kind::Link(_) | Kind::FileLink(..) => format!("Type=file;Size={};Modify=20261121082504; {name}\r\n", link_size(kind)),
        });
        Some(lines.collect())
    }

    /// The lines of MLSD of a folder of `DIALECTS`, as its server writes them: `link` the fact
    /// `type` of a link to a folder; a link followed (`dir`) has the `unique` of where it leads.
    fn mlsd_as(&self, dir: &str, link: &str) -> String {
        let line = |kind: &Kind, name: &str| match kind {
            Kind::Dir => format!("modify=20261203100000;perm=elcmdf;type=dir;unique=803g{:x}; {name}\r\n", name.len()),
            Kind::File(c) => format!("modify=20261203100000;perm=radfw;size={};type=file;unique=803g1{:x}; {name}\r\n", c.len(), name.len()),
            Kind::Link(to) if link == "dir" => format!("modify=20261203100000;perm=elcmdf;type=dir;unique=803g{:x}; {name}\r\n", to.len()),
            Kind::Link(to) => format!("modify=20261203100000;size={};type={link};unique=803g2{:x};UNIX.mode=0777; {name}\r\n", to.len() + 1, name.len()),
            Kind::FileLink(..) | Kind::Broken(_) => unreachable!("not in the folders of DIALECTS"),
        };
        self.children(dir).into_iter().map(|(name, kind)| line(kind, &name)).collect()
    }

    /// The size of a file that cannot be read (`Kind::Broken`).
    fn broken(&self, path: &str) -> Option<usize> {
        match self.split(path).and_then(|(dir, name)| self.item(&dir, name))? {
            Kind::Broken(size) => Some(*size),
            _ => None,
        }
    }

    /// The file an item is, a link to a file followed; `None`: not a file.
    /// The bytes of a file: one of `ITEMS` (`content`) or one of `disk`.
    fn bytes(&self, path: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
        if let Some(c) = self.content(path) {
            return Some(c.into());
        }
        std::fs::read(self.disk_file(path)?).ok().map(Into::into)
    }

    /// The file of `disk` a path names.
    fn disk_file(&self, path: &str) -> Option<std::path::PathBuf> {
        let name = path.trim_start_matches('/').strip_prefix("disk/")?;
        Some(self.disk.lock().unwrap().as_ref()?.join(name))
    }

    fn content(&self, path: &str) -> Option<&'static [u8]> {
        let kind = self.split(path).and_then(|(dir, name)| self.item(&dir, name)).or_else(|| self.verbatim(path))?;
        match kind {
            Kind::File(c) => Some(c),
            Kind::FileLink(d, n) => match self.item(d, n)? {
                Kind::File(c) => Some(c),
                _ => None,
            },
            _ => None,
        }
    }

    /// DELE of a file or a link, RMD of an empty folder: whether it went.
    fn delete(&self, path: &str, folder: bool) -> bool {
        if !folder && self.stored.lock().unwrap().remove(path).is_some() {
            return true;
        }
        let Some((dir, name)) = self.split(path) else { return false };
        let empty = || self.listing(path).is_some_and(|l| l.is_empty());
        let Some((kind, original)) = self.found(&dir, name) else { return false };
        let deletable = match kind {
            Kind::Dir => folder && empty(),
            _ => !folder,
        };
        deletable && self.removed.lock().unwrap().insert(original)
    }

    /// The answer to RNFR `path`; `renaming`: the item to rename, if it is there.
    fn rename_from(&self, path: &str, renaming: &mut Option<String>) -> &'static str {
        let there = self.split(path).is_some_and(|(dir, name)| self.item(&dir, name).is_some()) || self.stored.lock().unwrap().contains_key(path);
        *renaming = there.then(|| path.to_string());
        if there { "350 ready for the new name" } else { "550 no such item" }
    }

    /// The answer to RNTO `path`, after RNFR (`renaming`).
    fn rename_to(&self, path: &str, renaming: &mut Option<String>) -> &'static str {
        match renaming.take() {
            Some(from) if self.rename(&from, path) => "250 renamed",
            _ => "550 not renamed",
        }
    }

    /// The fault RNTO `to` meets after RNFR `from` in the folders of MNT (#424), aside: the name
    /// `to` that of an original put aside; back: the name `from` that one.
    fn fault(&self, from: &str, to: &str) -> Option<Fault> {
        let aside = |p: &str| p.ends_with(".eyecansee-moving");
        let folder = |p: &str| p.trim_start_matches('/').split('/').next().unwrap_or("").to_string();
        if folder(to) == "caps-stuck" && from.contains(".eyecansee-rename-") && !to.ends_with("/a.jpg") {
            return Some(Fault::Refused);
        }
        if matches!(folder(to).as_str(), "caps-stuck-back" | "caps-stuck-dir") && from.contains(".eyecansee-rename-") {
            return Some(Fault::Refused);
        }
        let (always, once) = match folder(to).as_str() {
            "refuse" if aside(to) => (true, Fault::Refused),
            "hush" if aside(to) => (false, Fault::HungUp),
            "hush-back" if aside(from) => (false, Fault::HungUp),
            "stuck" if aside(from) => (false, Fault::Refused),
            "down" if aside(to) => (false, Fault::Gone),
            _ => return None,
        };
        let key = ["refuse", "hush", "hush-back", "stuck", "down"].into_iter().find(|f| *f == folder(to))?;
        (always || self.faulted.lock().unwrap().insert(key)).then_some(once)
    }

    /// RNFR `from`, RNTO `to`: whether it was renamed. A file at `to` is replaced, a folder is not.
    fn rename(&self, from: &str, to: &str) -> bool {
        let sent = self.stored.lock().unwrap().remove(from);
        if let Some(data) = sent {
            self.stored.lock().unwrap().insert(to.to_string(), data);
            return true;
        }
        let (Some((from_dir, from_name)), Some((to_dir, to_name))) = (self.split(from), self.split(to)) else { return false };
        let (old, new) = ((from_dir, from_name.to_string()), (to_dir, to_name.to_string()));
        let Some((_, original)) = self.found(&old.0, &old.1) else { return false };
        if old == new {
            return true;
        }
        match self.found(&new.0, &new.1) {
            Some((Kind::Dir, _)) => return false,
            Some((_, there)) => {
                self.removed.lock().unwrap().insert(there);
            }
            None => {}
        }
        let mut moved = self.moved.lock().unwrap();
        moved.remove(&old);
        if new != original {
            moved.insert(new, original);
        }
        true
    }
}

/// The size a link has on the disk: the length of the path it holds.
fn link_size(kind: &Kind) -> usize {
    match kind {
        Kind::Link(to) if *to == GO => 1,
        Kind::Link(to) => to.len() + 1,
        Kind::FileLink(_, n) => n.len(),
        _ => 0,
    }
}

/// A sender of the data of a transfer, between "150" and "226".
type Sender = fn(&mut dyn FnMut(&str) -> std::io::Result<()>, TcpListener) -> std::io::Result<()>;

/// The transfers sent by a function of their own: the RETR of `/slow/a.png` and of the files of
/// `/long/`, the LIST of `/endless/` and of `REFUSED`.
fn special(command: &str, path: &str) -> Option<Sender> {
    match (command.to_ascii_uppercase().as_str(), path.trim_matches('/')) {
        ("RETR", "slow/a.png") => Some(slowly),
        ("RETR", p) if p.starts_with("long/") => Some(flood),
        ("LIST", "endless") => Some(endless),
        ("LIST", "slow-list") => Some(listed_slowly),
        ("LIST", "mute-list") => Some(mute),
        ("LIST", REFUSED) => Some(refused),
        _ => None,
    }
}

/// The LIST of `REFUSED`: no data connection (audit 6/12 T.2).
fn refused(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener) -> std::io::Result<()> {
    drop(listener);
    say("425 no data connection")
}

/// `/long/declared.png`: a file whose SIZE is `DECLARED`, and whose RETR sends `FLOOD` bytes. The
/// other files of `/long/` have no SIZE and send as much (audit 27/11 S.10: a hostile server).
const LONG: &str = "long/declared.png";
const DECLARED: usize = 1 << 20;
const FLOOD: usize = 64 << 20;

/// The RETR of a file of `/long/`: `FLOOD` bytes, a MiB at a time, or until the client goes.
fn flood(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    let mib = vec![7u8; 1 << 20];
    for _ in 0..FLOOD / mib.len() {
        to.write_all(&mib)?;
    }
    drop(to);
    say("226 sent")
}

/// What the LIST of `/endless/` sends: more than any listing a client should keep.
const ENDLESS: usize = 80 << 20;

/// The LIST of `/endless/`: lines of nothing, a MiB at a time, until `ENDLESS` or the client goes.
fn endless(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    let line = format!("{}\r\n", "x".repeat(1022));
    let mib = line.repeat(1024);
    for _ in 0..ENDLESS / mib.len() {
        to.write_all(mib.as_bytes())?;
    }
    drop(to);
    say("226 sent")
}

/// The LIST of `/slow-list/`: a file a line, one every 2 s, 16 in all, or until the client goes.
fn listed_slowly(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    for i in 0..16 {
        to.write_all(format!("-rw-r--r--    1 me       users          10 Oct 30 09:10 {i:02}.jpg\r\n").as_bytes())?;
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    drop(to);
    say("226 sent")
}

/// The LIST of `/mute-list/`: nothing for 20 s, then an empty folder.
fn mute(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (to, _) = listener.accept()?;
    std::thread::sleep(std::time::Duration::from_secs(20));
    drop(to);
    say("226 sent")
}

/// The RETR of `/slow/a.png`: 1 MiB, 64 KiB every 2 s, or until the client goes: far longer than
/// a test waits for a read let go (audit P.3).
fn slowly(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    for _ in 0..16 {
        to.write_all(&[0u8; 64 << 10])?;
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    drop(to);
    say("226 sent")
}

/// Sends the file of `disk` from `from` at the pace of `Seen::pace`, a piece at a time, between
/// "150" and "226"; a client that closes the data connection before the end (a partial read)
/// is told "426", as a real server does, and its ABOR is answered after.
fn send_file(say: &mut impl FnMut(&str) -> std::io::Result<()>, listener: TcpListener, file: &std::path::Path, from: u64, seen: &Seen) -> std::io::Result<()> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(file)?;
    f.seek(std::io::SeekFrom::Start(from))?;
    seen.retrs.fetch_add(1, Ordering::SeqCst);
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    let speed = seen.pace.lock().unwrap().map(|p| p.1);
    let mut buf = vec![0; 64 << 10];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if let Some(speed) = speed {
            std::thread::sleep(std::time::Duration::from_secs_f64(n as f64 / speed as f64));
        }
        if to.write_all(&buf[..n]).is_err() {
            return say("426 transfer aborted");
        }
        seen.sent.fetch_add(n as u64, Ordering::SeqCst);
    }
    drop(to);
    say("226 sent")
}

/// Sends `data` on the passive connection, between "150" and "226".
fn send(say: &mut impl FnMut(&str) -> std::io::Result<()>, listener: TcpListener, data: &[u8]) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    to.write_all(data)?;
    drop(to);
    say("226 sent")
}

/// The commands for reading the files of `disk` as from a server over a network: REST, then
/// RETR from there (`send_file`), SIZE, and ABOR after a transfer cut short. Whether `command`
/// was one of them.
fn paced(command: &str, path: &str, rest: &mut u64, data: &mut Option<TcpListener>, say: &mut impl FnMut(&str) -> std::io::Result<()>, seen: &Seen) -> std::io::Result<bool> {
    let file = seen.disk_file(path).filter(|f| f.is_file());
    match (command.to_ascii_uppercase().as_str(), file) {
        ("REST", _) => match path.parse() {
            Ok(at) => {
                *rest = at;
                say("350 restarting there")?
            }
            Err(_) => say("501 not a number")?,
        },
        ("ABOR", _) => say("226 nothing under way")?,
        ("RETR", Some(file)) => match data.take() {
            Some(listener) => send_file(say, listener, &file, std::mem::take(rest), seen)?,
            None => say("425 no data connection")?,
        },
        ("SIZE", Some(file)) => say(&format!("213 {}", std::fs::metadata(file)?.len()))?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// PASV: a passive connection opened, and its port told.
fn passive(say: &mut impl FnMut(&str) -> std::io::Result<()>) -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    say(&format!("227 Entering Passive Mode (127,0,0,1,{},{})", port >> 8, port & 255))?;
    Ok(listener)
}

/// STOR `path`: the file received on the passive connection, kept in `Seen::stored`.
fn receive(say: &mut impl FnMut(&str) -> std::io::Result<()>, listener: TcpListener, path: &str, seen: &Seen) -> std::io::Result<()> {
    seen.stors.lock().unwrap().push(path.to_string());
    say("150 send it")?;
    let (mut from, _) = listener.accept()?;
    let mut got = Vec::new();
    std::io::Read::read_to_end(&mut from, &mut got)?;
    seen.stored.lock().unwrap().insert(path.to_string(), got);
    say("226 received")
}

fn session(control: TcpStream, seen: &Seen) -> std::io::Result<()> {
    let mut out = control.try_clone()?;
    let rtt = seen.pace.lock().unwrap().map(|p| p.0);
    let mut say = |line: &str| {
        if let Some(rtt) = rtt {
            std::thread::sleep(rtt);
        }
        out.write_all(format!("{line}\r\n").as_bytes())
    };
    say("220 test server")?;
    let mut data: Option<TcpListener> = None;
    let mut renaming: Option<String> = None;
    let mut rest = 0;
    for line in BufReader::new(control).lines() {
        let line = line?;
        let (command, path) = line.split_once(' ').unwrap_or((&line, ""));
        if ["SIZE", "CWD"].contains(&command.to_ascii_uppercase().as_str()) {
            seen.asked.lock().unwrap().push(format!("{} {path}", command.to_ascii_uppercase()));
        }
        if paced(command, path, &mut rest, &mut data, &mut say, seen)? {
            continue;
        }
        match command.to_ascii_uppercase().as_str() {
            "USER" => say("331 password, please")?,
            "PASS" => say("230 logged in")?,
            "TYPE" | "NOOP" => say("200 fine")?,
            "PWD" => say("257 \"/\" is the current folder")?,
            "QUIT" => return say("221 bye"),
            "PASV" => data = Some(passive(&mut say)?),
            "CWD" => say(if seen.folder(path).is_some() { "250 fine" } else { "550 no such folder" })?,
            c if special(c, path).is_some() => match (special(c, path), data.take()) {
                (Some(send), Some(listener)) => send(&mut say, listener)?,
                _ => say("425 no data connection")?,
            },
            "LIST" => match (seen.listing(path), data.take()) {
                (Some(lines), Some(listener)) => {
                    seen.listed.lock().unwrap().push(path.to_string());
                    send(&mut say, listener, lines.as_bytes())?;
                }
                _ => say("550 no such folder")?,
            },
            "MLSD" => match (seen.mlsd(path), data.take()) {
                (Some(lines), Some(listener)) => {
                    seen.listed.lock().unwrap().push(format!("MLSD {path}"));
                    send(&mut say, listener, lines.as_bytes())?;
                }
                (None, listener) => {
                    data = listener;
                    say("500 unknown command")?
                }
                _ => say("550 no such folder")?,
            },
            "RETR" => match (seen.bytes(path), data.take()) {
                (Some(content), Some(listener)) => send(&mut say, listener, &content)?,
                // SFTPGo: a folder read starts the transfer, sends nothing and then refuses.
                (None, Some(listener)) if seen.folder(path).is_some() || seen.broken(path).is_some() => {
                    say("150 Using transfer connection")?;
                    drop(listener.accept()?);
                    let why = if seen.broken(path).is_some() { "input/output error" } else { "is a directory" };
                    say(&format!("550 Issue during transfer: read {path}: {why}"))?
                }
                _ => say("550 no such file")?,
            },
            "STOR" => match data.take() {
                Some(listener) => receive(&mut say, listener, path, seen)?,
                None => say("425 no data connection")?,
            },
            "SIZE" if path.trim_matches('/') == "hang-up.jpg" => return say(&format!("213 {}", PHOTO.len())),
            "SIZE" if path.trim_matches('/') == "mute.jpg" => return Ok(()),
            "SIZE" if path.trim_matches('/') == "meet.jpg" => say(if met(seen) { "213 10" } else { "550 the other connection never came" })?,
            "SIZE" if path.trim_start_matches('/').starts_with("nosize/") => say("502 SIZE not implemented")?,
            "SIZE" => match seen.bytes(path).map(|b| b.len()).or_else(|| seen.broken(path)).or_else(|| (path.trim_matches('/') == LONG).then_some(DECLARED)) {
                Some(size) => say(&format!("213 {size}"))?,
                None => say("550 no such file")?,
            },
            "RNFR" | "RNTO" => if renamed(seen, command, path, &mut renaming, &mut say)? { return Ok(()) },
            "DELE" | "RMD" => say(if seen.delete(path, command.eq_ignore_ascii_case("RMD")) { "250 deleted" } else { "550 not deleted" })?,
            _ => say("500 unknown command")?,
        }
    }
    Ok(())
}

/// RNFR `path`, or RNTO `path` after it (`renaming`), with the faults of MNT (`Seen::fault`):
/// whether the server closes the connection now, without an answer.
fn renamed(seen: &Seen, command: &str, path: &str, renaming: &mut Option<String>, say: &mut impl FnMut(&str) -> std::io::Result<()>) -> std::io::Result<bool> {
    if command.eq_ignore_ascii_case("RNFR") {
        say(seen.rename_from(path, renaming))?;
        return Ok(false);
    }
    match renaming.as_deref().and_then(|from| seen.fault(from, path)) {
        Some(Fault::Refused) => {
            *renaming = None;
            say("550 not renamed")?;
        }
        Some(Fault::HungUp) => {
            seen.rename_to(path, renaming);
            return Ok(true);
        }
        Some(Fault::Gone) => {
            seen.gone.store(true, Ordering::SeqCst);
            return Ok(true);
        }
        None => say(seen.rename_to(path, renaming))?,
    }
    Ok(false)
}

/// Connections `/meet.jpg` waits for, and for how long at most.
const MEET: usize = 2;
const MEET_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether the client has opened `MEET` connections, waited for up to `MEET_WAIT`.
fn met(seen: &Seen) -> bool {
    let until = std::time::Instant::now() + MEET_WAIT;
    while seen.connections.load(Ordering::SeqCst) < MEET {
        if std::time::Instant::now() > until {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    true
}

/// Starts the server on a free port of 127.0.0.1. Where to connect, and what the server saw.
pub fn start() -> (Target, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let control = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = control.local_addr().unwrap().port();
    let shared = seen.clone();
    std::thread::spawn(move || {
        for connection in control.incoming().flatten() {
            let seen = shared.clone();
            if seen.gone.load(Ordering::SeqCst) {
                continue;
            }
            seen.connections.fetch_add(1, Ordering::SeqCst);
            // A client that leaves in the middle of a command ends its session, nothing more.
            std::thread::spawn(move || session(connection, &seen));
        }
    });
    (Target { host: "127.0.0.1".into(), port, user: "tester".into(), password: "x".into(), secure: false }, seen)
}
