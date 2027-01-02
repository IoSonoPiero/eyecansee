//! A small SFTP server on 127.0.0.1 for the tests of `sftp.rs`, made with the server halves of
//! `russh` and `russh-sftp` (no dependency added). It answers what reading needs (listings,
//! attributes, `realpath`, reads) and deletions (`remove`; `rmdir` of an empty folder only, as a
//! real server). A file there opened to be emptied (`TRUNCATE`) is written over (`World::written`);
//! an exclusive creation (`EXCLUDE`) of a name there is refused with a plain failure, as OpenSSH
//! answers EEXIST in SFTP v3. What it holds:
//! - `/loop/`: the file `a.jpg` and `again`, a link to the folder itself. As on Linux, a path
//!   through more than 40 links is refused (ELOOP: measured with `stat` on a real folder);
//! - `/move/`, for a move (#183): `a.jpg`, `sub/b.jpg`, `keep/back` (a link to `/move/`) and
//!   `out` (a link to `/loop/`);
//! - `/numb/`, with `link`, a link to `/loop/` whose `lstat` always fails, though the folder it
//!   leads to is read (B1 of 18/12: a double fault, which may never happen);
//! - `/flaky/`, with `a.jpg` and `link`, a link to `/loop/`, whose own `realpath` is answered the
//!   first time only, then fails (B1C, 19/12: the end of a move asks it once more);
//! - for a move onto itself a level below (FCU, 19/12, as on FTP): `/f1-from/album/2024/x.jpg`
//!   and `/f1-to/album/`, a real folder, holding `2024`, a link to `/f1-from/album/2024/`;
//! - for the links to files (24/12, SPL): `/lf/`, with `a.jpg`, `out` (a link to `/loop/`),
//!   `long.jpg`, a link to `/lf-real/long.jpg`, and `gone.jpg`, a link to a file that is not there:
//!   as in every listing of SFTP, each has the attributes of the link itself (`LINK_SIZE`);
//! - `/album/`, as a hostile server could list it (audit 2.3): `a.jpg` and `../victim.txt`, read
//!   at the path the client makes with that name;
//! - the files given to `start`, in "/": a name, the size the server declares for it and its
//!   real content, which may be much shorter. Two kinds of names change how the server reads
//!   them (audit 2.31): `short-…`, answered at most `SHORT` bytes a read, as servers may; and
//!   `drop-<n>-…`, whose first `n` reads or deletions end the connection instead of answering;
//! - as a hostile server could (audit 6/12 T.3): `/endless/`, a folder whose listing never ends,
//!   and files of `start` without an end (`endless-…`, every read answered in full) or whose size
//!   the server does not tell (declared `NO_SIZE`);
//! - as a slow server that goes on sending (audit 15/12 T.1): files of `start` named `slow-…`,
//!   every read answered when the test says so (`World::steps`), and `/slow/`, listed as
//!   `/endless/`, each answer so; every write of a file `slow-…` too, as on a slow line out (16/12
//!   D2); of one made in `/up/`, `slow-…` or hidden as `.slow-…`, after 2 ms, and `held-…` or
//!   `.held-…` when the test says so;
//! - `/blank/`, whose listing goes on with answers of no names (audit 30/12 T30c.1), and `/deep/`,
//!   `first.jpg` and folders one inside another (`deeper`, T30c.2), listed after it;
//! - `/up/`, the only folder where new files can be made (TFS, 19/12): `a.jpg` and `full-b.jpg`
//!   are there. A file made there is listed and read as it was written, and can be renamed, never
//!   over another, as OpenSSH does (D16D, 24/12); every write of a
//!   file whose name holds `full-` past its first `FULL` bytes is refused with a plain failure,
//!   as OpenSSH answers a full disk in SFTP v3 [Inference: ENOSPC is not one of v3's codes];
//! - `/up/.EyeCanSee-trash/`, only when `World::trash` is set (SALEDI): files are made, renamed and
//!   deleted there as in `/up/`, and from one to the other;
//! - `/unsaid/`, with `a.jpg` and `sub/b.jpg`, and any file of `start` named `unsaid…`: a
//!   deletion there is done, and the connection ended instead of the answer (24/12);
//! - `/wide/`, a folder of `WIDE` files listed in one answer of some 400 KB, more than OpenSSH
//!   ever sends (100 names an answer) but allowed to a server whose packets are longer, and
//!   `/too-wide/`, of `TOO_WIDE` files in one answer of more than 1 MiB;
//! - `limits@openssh.com`, only when `World::limits` is set (before the first request, which
//!   connects): the server then says those limits and answers a read with at most that many
//!   bytes, as OpenSSH does with its own. It takes packets up to `LARGE`'s from the client.
//!
//! Requests are answered one at a time, in order, as `russh-sftp` serves them (and as OpenSSH's
//! `sftp-server` does [Inference]).
//!
//! The client finds the server's key in a `known_hosts` of its own, in a temporary folder that
//! takes the place of `~/.ssh` (`Server::with_ssh_dir`): `~/.ssh` is never read nor written, and
//! the environment of the process is not touched, so these tests run with all the others.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use russh::keys::PrivateKey;
use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::server::{Auth, ChannelOpenHandle, Msg, Server as _, Session};
use russh::{Channel, ChannelId};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use russh_sftp::protocol::{Attrs, Data, ExtendedReply, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, Status, StatusCode, Version};

use crate::sftp::{Server, Target};
use crate::ftp::tests::fake::deeper;
use crate::source::TRASH_DIR;

/// Links the kernel follows in one path.
const LINKS: usize = 40;
const PHOTO: &[u8] = b"not a jpeg";
/// The file `/lf/long.jpg` leads to.
pub const LONG: &[u8] = b"not a jpeg, and longer than the link that leads to it";
const HOSTILE: &[u8] = b"written by the server";
/// The most bytes a read of a file named `short-…` answers.
pub const SHORT: usize = 1000;
/// The size declared for a file of `start` whose size the server does not tell.
pub const NO_SIZE: u64 = u64::MAX;
/// Items in each answer of the listing of `/endless/`, and the length of their names.
const ENDLESS_ITEMS: usize = 500;
const ENDLESS_NAME: usize = 60;
/// The link of `/told-dir/` that its listing shows as a folder (audit 30/12 N48.d1).
const TOLD_DIR: &str = "shown-as-a-folder";
/// Answers of no names the listing of `/blank/` gives before its end: a hostile server has no end.
const BLANKS: usize = 1000;
/// The names of the links of `/many-links/`, a letter each, all to `/led-to/`: more than the client
/// asks about together.
pub const MANY_LINKS: &str = "abcdefghijklmnopqrstuvwxyz";
/// The bytes a file whose name holds `full-` takes in `/up/` before its writes are refused.
pub const FULL: usize = 64 << 10;
/// The limits a real server said on 24/12 (packet, read, write, open handles), twice those of
/// OpenSSH (262144, 261120, 261120): a read of 256 KiB is answered whole there.
pub const LARGE: [u64; 4] = [524_288, 523_264, 523_264, 1016];
/// The files of `/wide/` and of `/too-wide/`, each folder listed in one answer.
pub const WIDE: usize = 2000;
pub const TOO_WIDE: usize = 6000;
/// The link whose `lstat` always fails (B1 of 18/12).
const NUMB: &str = "/numb/link";
/// The folder whose `realpath` is answered once only (B1C, 19/12).
const FLAKY: &str = "/flaky";

/// The size of a link itself, in the listings and to `lstat`.
const LINK_SIZE: u64 = 1;

/// What the server holds besides the files of `start`: real folder (no slash at its ends, "" for
/// "/"), name, item (a link holds the real path of its folder, one to a file the folder and the
/// name of that file).
const ITEMS: &[(&str, &str, Item<'static>)] = &[
    ("", "loop", Item::Dir),
    ("loop", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("loop", "again", Item::Link("loop")),
    ("", "move", Item::Dir),
    ("move", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("move", "keep", Item::Dir),
    ("move/keep", "back", Item::Link("move")),
    ("move", "out", Item::Link("loop")),
    ("move", "sub", Item::Dir),
    ("move/sub", "b.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("", "numb", Item::Dir),
    ("numb", "link", Item::Link("loop")),
    ("", "flaky", Item::Dir),
    ("flaky", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("flaky", "link", Item::Link("loop")),
    ("", "f1-from", Item::Dir),
    ("f1-from", "album", Item::Dir),
    ("f1-from/album", "2024", Item::Dir),
    ("f1-from/album/2024", "x.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("", "f1-to", Item::Dir),
    ("f1-to", "album", Item::Dir),
    ("f1-to/album", "2024", Item::Link("f1-from/album/2024")),
    ("", "lf", Item::Dir),
    ("lf", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("lf", "gone.jpg", Item::FileLink("lf-real", "gone.jpg")),
    ("lf", "long.jpg", Item::FileLink("lf-real", "long.jpg")),
    ("lf", "out", Item::Link("loop")),
    ("", "lf-real", Item::Dir),
    ("lf-real", "long.jpg", Item::File(LONG.len() as u64, LONG)),
    ("", "album", Item::Dir),
    ("album", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("album", "../victim.txt", Item::File(HOSTILE.len() as u64, HOSTILE)),
    ("", "endless", Item::Dir),
    ("", "slow", Item::Dir),
    ("", "blank", Item::Dir),
    ("", "deep", Item::Dir),
    ("deep", "first.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("", "told-dir", Item::Dir),
    ("told-dir", TOLD_DIR, Item::Link("led-to")),
    ("", "led-to", Item::Dir),
    ("led-to", "kept.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("", "many-links", Item::Dir),
    ("", "unsaid", Item::Dir),
    ("unsaid", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("unsaid", "sub", Item::Dir),
    ("unsaid/sub", "b.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("", "wide", Item::Dir),
    ("", "too-wide", Item::Dir),
    ("", "up", Item::Dir),
    ("up", "a.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
    ("up", "full-b.jpg", Item::File(PHOTO.len() as u64, PHOTO)),
];

pub struct World {
    files: Vec<(String, u64, Vec<u8>)>,
    /// The folders listed, in order, as the client asked for them.
    pub listed: Mutex<Vec<String>>,
    /// The paths whose attributes were asked one by one (`stat`), in order.
    pub asked: Mutex<Vec<String>>,
    /// Real folder and name of each item deleted.
    removed: Mutex<HashSet<(String, String)>>,
    /// The temporary folder in place of `~/.ssh`, removed with the server.
    pub ssh: std::path::PathBuf,
    /// SSH connections the client made.
    pub connections: AtomicUsize,
    /// Reads and deletions that ended the connection, by file (`drop-<n>-…`).
    drops: Mutex<HashMap<String, usize>>,
    /// The files there opened to be emptied, by real path, with what was written in them since.
    pub written: Mutex<HashMap<String, Vec<u8>>>,
    /// There is a trash folder in `/up/`.
    pub trash: std::sync::atomic::AtomicBool,
    /// The names of the files made in `/up/` and not deleted, those in its trash with its name. ponytail: leaked, a few for each
    /// test, so that they are listed as the other items.
    made: Mutex<HashSet<&'static str>>,
    /// The times `realpath` of `FLAKY` was asked.
    flaky: AtomicUsize,
    /// The renames asked, "from > to", and how they go.
    pub renamed: Mutex<Vec<String>>,
    pub renames: Mutex<Renames>,
    /// The next file made in `/up/` is made, and the connection ended instead of the answer.
    pub lose_open: std::sync::atomic::AtomicBool,
    /// The answers of a slow server, given by the test.
    pub steps: crate::test_wait::Steps,
    /// What the server says in `limits@openssh.com` (as `LARGE`); `None`: no such extension.
    pub limits: Mutex<Option<[u64; 4]>>,
    /// The paths whose attributes are refused when asked one by one (`stat`), and how.
    pub untold: Mutex<HashMap<String, StatusCode>>,
    /// The dates of the files changed meanwhile, by path.
    pub dates: Mutex<HashMap<String, u32>>,
    /// The writes and the deletions asked, done or not; and the SFTP sessions that are over.
    pub writes: AtomicUsize,
    pub removes: AtomicUsize,
    pub over: AtomicUsize,
    /// The folders opened to be listed and not closed.
    pub open_dirs: AtomicUsize,
    /// STAT is never answered, on a new connection too; the first of each makes the silence pass.
    pub deaf: std::sync::atomic::AtomicBool,
    /// The answers of no names given for `/blank/`.
    pub blanks: AtomicUsize,
    /// What a test does as the server gets a request that changes something, or the look at a name
    /// before it, after so many others (ANNSRV).
    pub at_request: Mutex<Option<(usize, Request)>>,
    /// Only the first connection is let in; how many were not.
    pub alone: std::sync::atomic::AtomicBool,
    pub refused: AtomicUsize,
    /// The listings give every file its first date, whatever `stat` says.
    pub first_dates: std::sync::atomic::AtomicBool,
}

/// The connection in use ended, as by a line that drops: the server still answers on a new one.
pub async fn cut(server: &Server) {
    if let Some(conn) = server.conn.lock().await.clone() {
        let _ = conn.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }
}

/// What a test does at a request (`World::at_request`).
pub type Request = Box<dyn FnOnce() + Send>;

/// How a rename in `/up/` goes.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Renames {
    /// Done, or refused when the new name is taken.
    #[default]
    Done,
    /// Refused, as in a folder where files can be made and nothing else.
    Refused,
    /// The first one done, and the connection ended instead of the answer.
    Unanswered,
    /// Done also over a file there, as some servers do.
    Over,
    /// The first one not done: the file goes, the new name is left as it was, and the connection
    /// is ended instead of the answer (what no server does: a rename that is not sure).
    Vanished,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ssh);
    }
}

#[derive(Clone, Copy)]
enum Item<'a> {
    Dir,
    File(u64, &'a [u8]),
    Link(&'a str),
    FileLink(&'a str, &'a str),
}

/// Where the real folder `dir` is in `/up/`, "" for that one; `None`: no files are made there.
fn within(dir: &str) -> Option<&str> {
    match dir {
        "up" => Some(""),
        _ => dir.strip_prefix("up/").filter(|d| *d == TRASH_DIR),
    }
}

impl World {
    /// The items of the real folder `dir` not deleted: name and item.
    fn items(&self, dir: &str) -> Vec<(&str, Item<'_>)> {
        let removed = self.removed.lock().unwrap();
        let root = self.files.iter().filter(|_| dir.is_empty()).map(|(n, declared, content)| (n.as_str(), Item::File(*declared, content)));
        let items = ITEMS.iter().filter(|(d, _, _)| *d == dir).map(|(_, n, item)| (*n, *item));
        let made: Vec<&'static str> = self.made.lock().unwrap().iter().copied().filter(|n| n.rsplit_once('/').map_or("", |(d, _)| d) == within(dir).unwrap_or("-")).collect();
        let made = made.into_iter().map(|n| (n.rsplit('/').next().unwrap_or(n), Item::File(self.wrote(n).map_or(0, |w| w.len() as u64), &[])));
        let trash = (dir == "up" && self.trash.load(Ordering::SeqCst)).then_some((TRASH_DIR, Item::Dir));
        let deep = deeper(dir).then_some(("a", Item::Dir));
        let links = (0..MANY_LINKS.len()).filter(|_| dir == "many-links").map(|i| (&MANY_LINKS[i..=i], Item::Link("led-to")));
        root.chain(items).chain(links).chain(deep).chain(made).chain(trash).filter(|(n, _)| !removed.contains(&(dir.to_string(), n.to_string()))).collect()
    }

    fn item(&self, dir: &str, name: &str) -> Option<Item<'_>> {
        self.items(dir).into_iter().find(|(n, _)| *n == name).map(|(_, item)| item)
    }

    /// The real folder holding the last item of `path` and its name, links followed on the way.
    fn split<'p>(&self, path: &'p str) -> Result<(String, &'p str), StatusCode> {
        let (parent, name) = path.trim_end_matches('/').rsplit_once('/').unwrap_or(("", path));
        match self.at(parent)? {
            (real, Item::Dir) => Ok((real.trim_start_matches('/').to_string(), name)),
            _ => Err(StatusCode::NoSuchFile),
        }
    }

    /// What is at `path`, links followed, and where it really is. An item listed with a name that
    /// holds a path (audit 2.3) is at the path the client makes with it ("/album/../victim.txt").
    fn at(&self, path: &str) -> Result<(String, Item<'_>), StatusCode> {
        if let Some((_, _, item)) = ITEMS.iter().find(|(d, n, _)| n.contains('/') && format!("/{d}/{n}") == path) {
            return Ok((path.to_string(), *item));
        }
        let (mut real, mut item, mut links) = (String::new(), Item::Dir, 0);
        for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
            if !matches!(item, Item::Dir) {
                return Err(StatusCode::NoSuchFile);
            }
            item = self.item(&real, part).ok_or(StatusCode::NoSuchFile)?;
            real = match item {
                Item::Link(to) => {
                    links += 1;
                    item = Item::Dir;
                    to.to_string()
                }
                Item::FileLink(dir, name) => {
                    links += 1;
                    item = self.item(dir, name).ok_or(StatusCode::NoSuchFile)?;
                    format!("{dir}/{name}")
                }
                _ if real.is_empty() => part.to_string(),
                _ => format!("{real}/{part}"),
            };
        }
        if links > LINKS {
            return Err(StatusCode::Failure); // as OpenSSH answers ELOOP
        }
        Ok((format!("/{real}"), item))
    }

    /// Whether this read or deletion of the file `real` ends the connection: the first `n` of
    /// `drop-<n>-…`.
    fn drop_now(&self, real: &str) -> bool {
        let Some(n) = real.strip_prefix("/drop-").and_then(|r| r.split('-').next()).and_then(|n| n.parse::<usize>().ok()) else { return false };
        let mut drops = self.drops.lock().unwrap();
        let done = drops.entry(real.to_string()).or_default();
        *done += 1;
        *done <= n
    }

    fn attrs(&self, path: &str) -> Result<FileAttributes, StatusCode> {
        Ok(match self.at(path)?.1 {
            Item::File(declared, _) => FileAttributes { mtime: Some(self.date(path)), ..file_attrs(declared) },
            _ => attrs(0o040_755, 4096),
        })
    }

    /// The date of the file at `path`.
    fn date(&self, path: &str) -> u32 {
        self.dates.lock().unwrap().get(path).copied().unwrap_or(1_700_000_000)
    }

    /// A new file `path` in `/up/`, empty; `None` where none can be made (any other folder, a
    /// name taken).
    fn make(&self, path: &str) -> Option<String> {
        let (dir, name) = self.split(path).ok()?;
        if within(&dir).is_none() || self.item(&dir, name).is_some() {
            return None;
        }
        let real = format!("/{dir}/{name}");
        self.made.lock().unwrap().insert(Box::leak(real["/up/".len()..].to_string().into_boxed_str()));
        self.written.lock().unwrap().insert(real.clone(), Vec::new());
        Some(real)
    }

    /// What was written in the file `name` made in `/up/`.
    pub fn wrote(&self, name: &str) -> Option<Vec<u8>> {
        self.written.lock().unwrap().get(&format!("/up/{name}")).cloned()
    }

    /// The file made in `/up/` renamed there (`Renames`).
    fn rename(&self, from: &str, to: &str) -> Result<(), StatusCode> {
        let how = *self.renames.lock().unwrap();
        self.renamed.lock().unwrap().push(format!("{from} > {to}"));
        let (Some(old), (dir, new)) = (from.strip_prefix("/up/"), self.split(to)?) else { return Err(StatusCode::NoSuchFile) };
        // As OpenSSH, the item to rename is looked for first: without it, "no such file" whatever
        // is at the new name.
        if !self.made.lock().unwrap().contains(old) {
            return Err(StatusCode::NoSuchFile);
        }
        if how == Renames::Vanished {
            self.written.lock().unwrap().remove(from);
            self.made.lock().unwrap().remove(old);
            return Ok(());
        }
        let there = within(&dir).is_none() || self.item(&dir, new).is_some();
        if how == Renames::Refused || (there && how != Renames::Over) {
            return Err(StatusCode::Failure);
        }
        let mut made = self.made.lock().unwrap();
        made.remove(old);
        let to = format!("/{dir}/{new}");
        made.insert(Box::leak(to.strip_prefix("/up/").unwrap_or(new).to_string().into_boxed_str()));
        let mut written = self.written.lock().unwrap();
        let content = written.remove(from).unwrap_or_default();
        // The date goes with the file.
        let mut dates = self.dates.lock().unwrap();
        match dates.remove(from) {
            Some(date) => dates.insert(to.clone(), date),
            None => dates.remove(&to),
        };
        written.insert(to, content);
        Ok(())
    }

    /// A request for `World::at_request`.
    fn asked_now(&self) {
        let mut at = self.at_request.lock().unwrap();
        match &mut *at {
            Some((left @ 1.., _)) => *left -= 1,
            Some(_) => at.take().unwrap().1(),
            None => {}
        }
    }

    /// The names in `/up/`, sorted, files made there included.
    pub fn up(&self) -> Vec<String> {
        self.names("up")
    }

    /// The names in the real folder `dir`, sorted, without those deleted.
    pub fn names(&self, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = self.items(dir).into_iter().map(|(n, _)| n.to_string()).collect();
        names.sort();
        names
    }

    /// `remove` of a file or a link (`folder` false), `rmdir` of an empty folder.
    fn delete(&self, path: &str, folder: bool) -> Result<(), StatusCode> {
        let (dir, name) = self.split(path)?;
        let path = format!("/{dir}/{name}");
        if !folder && within(&dir).is_some() && self.made.lock().unwrap().remove(&path["/up/".len()..]) {
            self.written.lock().unwrap().remove(&path);
            return Ok(());
        }
        let inside = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
        let deletable = match self.item(&dir, name).ok_or(StatusCode::NoSuchFile)? {
            Item::Dir => folder && self.items(&inside).is_empty(),
            _ => !folder,
        };
        if !deletable {
            return Err(StatusCode::Failure);
        }
        self.removed.lock().unwrap().insert((dir, name.to_string()));
        Ok(())
    }
}

fn attrs(mode: u32, size: u64) -> FileAttributes {
    FileAttributes { size: Some(size), uid: None, user: None, gid: None, group: None, permissions: Some(mode), atime: Some(1_700_000_000), mtime: Some(1_700_000_000) }
}

/// A file's attributes, without a size when it is declared `NO_SIZE`.
fn file_attrs(declared: u64) -> FileAttributes {
    FileAttributes { size: (declared != NO_SIZE).then_some(declared), ..attrs(0o100_644, declared) }
}

fn ok(id: u32) -> Status {
    Status { id, status_code: StatusCode::Ok, error_message: "Ok".into(), language_tag: "en-US".into() }
}

/// One SFTP session: the folders opened and not yet read, and its SSH connection.
struct Sftp {
    world: Arc<World>,
    unread: HashMap<String, String>,
    opened: u32,
    /// Items of `/endless/` listed so far.
    endless: usize,
    ssh: russh::server::Handle,
}

impl Drop for Sftp {
    fn drop(&mut self) {
        self.world.over.fetch_add(1, Ordering::SeqCst);
    }
}

impl Sftp {
    /// The connection ends and the request is never answered (`drop-<n>-…`).
    async fn hang_up(&self) {
        let _ = self.ssh.disconnect(russh::Disconnect::ByApplication, String::new(), String::new()).await;
        std::future::pending::<()>().await;
    }
}

impl Sftp {
    /// After a deletion of `path` that was done: in `/unsaid/`, or of a file `unsaid…`, the
    /// connection ends and the answer never goes.
    async fn unsaid(&self, path: &str) {
        if path.starts_with("/unsaid") {
            self.hang_up().await;
        }
    }
}

/// A handle as the text it was made from (our handles are paths and "dir-<n>").
fn text(handle: &SftpHandle) -> String {
    String::from_utf8_lossy(handle.as_bytes()).into_owned()
}

impl russh_sftp::server::Handler for Sftp {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _version: u32, _extensions: HashMap<String, String>) -> Result<Version, StatusCode> {
        Ok(Version::new())
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, StatusCode> {
        if path.trim_end_matches('/') == FLAKY && self.world.flaky.fetch_add(1, Ordering::SeqCst) > 0 {
            return Err(StatusCode::Failure);
        }
        Ok(Name { id, files: vec![File::dummy(self.world.at(&path)?.0)] })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        self.world.asked.lock().unwrap().push(path.clone());
        if self.world.deaf.load(Ordering::SeqCst) {
            // The silence passes here, on the clock of the runtime (`current_thread`), stopped for this alone:
            // a new connection, on a real socket, must not run out of its time meanwhile.
            tokio::time::pause();
            tokio::time::advance(crate::sftp::SILENCE + std::time::Duration::from_secs(1)).await;
            tokio::time::resume();
            std::future::pending::<()>().await;
        }
        if let Some(how) = self.world.untold.lock().unwrap().get(&path) {
            return Err(*how);
        }
        Ok(Attrs { id, attrs: self.world.attrs(&path)? })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        self.world.asked_now();
        if path.trim_end_matches('/') == NUMB {
            return Err(StatusCode::Failure);
        }
        let (dir, name) = self.world.split(&path)?;
        if matches!(self.world.item(&dir, name), Some(Item::Link(_) | Item::FileLink(..))) {
            return Ok(Attrs { id, attrs: attrs(0o120_777, LINK_SIZE) });
        }
        Ok(Attrs { id, attrs: self.world.attrs(&path)? })
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, StatusCode> {
        let (real, item) = self.world.at(&path)?;
        if !matches!(item, Item::Dir) {
            return Err(StatusCode::Failure);
        }
        self.world.listed.lock().unwrap().push(path);
        self.opened += 1;
        self.world.open_dirs.fetch_add(1, Ordering::SeqCst);
        let handle = format!("dir-{}", self.opened);
        self.unread.insert(handle.clone(), real);
        Ok(Handle { id, handle: handle.into() })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusCode> {
        let handle = text(&handle);
        let slow = self.unread.get(&handle).is_some_and(|real| real == "/slow");
        if slow {
            self.world.steps.take().await;
        }
        if slow || self.unread.get(&handle).is_some_and(|real| real == "/endless") {
            let first = self.endless;
            self.endless += ENDLESS_ITEMS;
            let files = (first..self.endless).map(|i| File::new(format!("{i:0ENDLESS_NAME$}.jpg"), file_attrs(1)));
            return Ok(Name { id, files: files.collect() });
        }
        if self.unread.get(&handle).is_some_and(|real| real == "/blank") && self.world.blanks.fetch_add(1, Ordering::SeqCst) < BLANKS {
            return Ok(Name { id, files: Vec::new() });
        }
        let Some(real) = self.unread.remove(&handle) else { return Err(StatusCode::Eof) };
        if let Some(count) = [("/wide", WIDE), ("/too-wide", TOO_WIDE)].iter().find_map(|(dir, n)| (real == *dir).then_some(*n)) {
            let files = (0..count).map(|i| File::new(format!("{i:0ENDLESS_NAME$}.jpg"), file_attrs(1)));
            return Ok(Name { id, files: files.collect() });
        }
        let items = self.world.items(real.trim_start_matches('/'));
        let files = items.into_iter().map(|(name, item)| match item {
            Item::Dir => File::new(name, attrs(0o040_755, 4096)),
            Item::Link(_) if name == TOLD_DIR => File::new(name, attrs(0o040_755, 4096)),
            Item::File(declared, _) if self.world.first_dates.load(Ordering::SeqCst) => File::new(name, file_attrs(declared)),
            Item::File(declared, _) => File::new(name, FileAttributes { mtime: Some(self.world.date(&format!("/{}/{name}", real.trim_matches('/')))), ..file_attrs(declared) }),
            Item::Link(_) | Item::FileLink(..) => File::new(name, attrs(0o120_777, LINK_SIZE)),
        });
        Ok(Name { id, files: files.collect() })
    }

    async fn open(&mut self, id: u32, filename: String, flags: OpenFlags, _attrs: FileAttributes) -> Result<Handle, StatusCode> {
        self.world.asked_now();
        if flags.contains(OpenFlags::CREATE)
            && let Some(real) = self.world.make(&filename)
        {
            if self.world.lose_open.swap(false, Ordering::Relaxed) {
                self.hang_up().await;
            }
            return Ok(Handle { id, handle: real.into() });
        }
        match self.world.at(&filename)? {
            _ if flags.contains(OpenFlags::CREATE | OpenFlags::EXCLUDE) => Err(StatusCode::Failure),
            (real, Item::File(..)) => {
                if flags.contains(OpenFlags::TRUNCATE) {
                    self.world.written.lock().unwrap().insert(real.clone(), Vec::new());
                }
                Ok(Handle { id, handle: real.into() })
            }
            _ => Err(StatusCode::Failure),
        }
    }

    async fn write(&mut self, id: u32, handle: SftpHandle, offset: u64, data: Vec<u8>) -> Result<Status, StatusCode> {
        self.world.writes.fetch_add(1, Ordering::SeqCst);
        self.world.asked_now();
        let handle = text(&handle);
        if handle.starts_with("/slow-") || (handle.starts_with("/up/") && handle.contains("held-")) {
            self.world.steps.take().await;
        } else if handle.starts_with("/up/") && handle.contains("slow-") {
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
        let mut written = self.world.written.lock().unwrap();
        let content = written.get_mut(&handle).ok_or(StatusCode::OpUnsupported)?;
        let at = usize::try_from(offset).map_err(|_| StatusCode::Failure)?;
        if handle.starts_with("/up/") && handle.contains("full-") && at + data.len() > FULL {
            return Err(StatusCode::Failure);
        }
        if content.len() < at + data.len() {
            content.resize(at + data.len(), 0);
        }
        content[at..at + data.len()].copy_from_slice(&data);
        // Written now: the date it was given before is gone.
        self.world.dates.lock().unwrap().remove(&handle);
        Ok(ok(id))
    }

    /// The date of a file (DATSRV), refused for a name with `no-date`.
    async fn fsetstat(&mut self, id: u32, handle: SftpHandle, attrs: FileAttributes) -> Result<Status, StatusCode> {
        let handle = text(&handle);
        if handle.contains("no-date") {
            return Err(StatusCode::PermissionDenied);
        }
        // Nothing but the date is ever asked to change.
        if (attrs.size, attrs.permissions, attrs.uid, attrs.gid) != (None, None, None, None) {
            return Err(StatusCode::BadMessage);
        }
        if let Some(date) = attrs.mtime {
            self.world.dates.lock().unwrap().insert(handle, date);
        }
        Ok(ok(id))
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, StatusCode> {
        Ok(Attrs { id, attrs: self.world.attrs(&text(&handle))? })
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Result<Data, StatusCode> {
        let (real, Item::File(_, content)) = self.world.at(&text(&handle))? else { return Err(StatusCode::Failure) };
        if self.world.drop_now(&real) {
            self.hang_up().await;
        }
        if real.starts_with("/endless-") {
            return Ok(Data { id, data: vec![b'x'; len as usize] });
        }
        if real.starts_with("/slow-") {
            self.world.steps.take().await;
        }
        let made = real.strip_prefix("/up/").and_then(|n| self.world.wrote(n));
        let content = made.as_deref().unwrap_or(content);
        let limit = self.world.limits.lock().unwrap().map_or(usize::MAX, |l| l[1] as usize);
        let most = if real.starts_with("/short-") { SHORT } else { limit };
        let from = usize::try_from(offset).unwrap_or(usize::MAX).min(content.len());
        let data = &content[from..content.len().min(from.saturating_add(most.min(len as usize)))];
        if data.is_empty() { Err(StatusCode::Eof) } else { Ok(Data { id, data: data.to_vec() }) }
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, StatusCode> {
        self.world.asked_now();
        if text(&handle).starts_with("dir-") {
            self.world.open_dirs.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(ok(id))
    }

    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, StatusCode> {
        self.world.removes.fetch_add(1, Ordering::SeqCst);
        self.world.asked_now();
        if self.world.drop_now(&filename) {
            self.hang_up().await;
        }
        self.world.delete(&filename, false)?;
        self.unsaid(&filename).await;
        Ok(ok(id))
    }

    async fn rename(&mut self, id: u32, oldpath: String, newpath: String) -> Result<Status, StatusCode> {
        self.world.asked_now();
        self.world.rename(&oldpath, &newpath)?;
        if newpath.contains("named-late") {
            self.world.steps.take().await;
        }
        let unanswered = std::mem::take(&mut *self.world.renames.lock().unwrap());
        if matches!(unanswered, Renames::Unanswered | Renames::Vanished) {
            self.hang_up().await;
        }
        *self.world.renames.lock().unwrap() = unanswered;
        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        self.world.delete(&path, true)?;
        self.unsaid(&path).await;
        Ok(ok(id))
    }

    async fn extended(&mut self, id: u32, request: String, _data: Vec<u8>) -> Result<Packet, StatusCode> {
        match *self.world.limits.lock().unwrap() {
            Some(limits) if request == "limits@openssh.com" => Ok(ExtendedReply { id, data: limits.iter().flat_map(|n| n.to_be_bytes()).collect() }.into()),
            _ => Err(StatusCode::OpUnsupported),
        }
    }
}

/// One SSH connection: any password is accepted (`World::alone`), the only subsystem is "sftp".
struct Ssh {
    first: bool,
    world: Arc<World>,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl russh::server::Handler for Ssh {
    type Error = russh::Error;

    async fn auth_password(&mut self, _user: &str, _password: &str) -> Result<Auth, russh::Error> {
        if !self.first && self.world.alone.load(Ordering::SeqCst) {
            self.world.refused.fetch_add(1, Ordering::SeqCst);
            return Ok(Auth::reject());
        }
        Ok(Auth::Accept)
    }

    async fn channel_open_session(&mut self, channel: Channel<Msg>, reply: ChannelOpenHandle, _session: &mut Session) -> Result<(), russh::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(&mut self, id: ChannelId, name: &str, session: &mut Session) -> Result<(), russh::Error> {
        match self.channels.remove(&id) {
            Some(channel) if name == "sftp" => {
                session.channel_success(id)?;
                let sftp = Sftp { world: self.world.clone(), unread: HashMap::new(), opened: 0, endless: 0, ssh: session.handle() };
                let config = russh_sftp::server::Config { max_client_packet_len: LARGE[0] as u32 };
                russh_sftp::server::run_with_config(channel.into_stream(), sftp, config).await;
            }
            _ => session.channel_failure(id)?,
        }
        Ok(())
    }
}

struct Listener(Arc<World>);

impl russh::server::Server for Listener {
    type Handler = Ssh;

    fn new_client(&mut self, _peer: Option<std::net::SocketAddr>) -> Ssh {
        let first = self.0.connections.fetch_add(1, Ordering::SeqCst) == 0;
        Ssh { first, world: self.0.clone(), channels: HashMap::new() }
    }
}

/// A temporary folder in place of `~/.ssh`, whose `known_hosts` has the key of the server on
/// `port`: one per server (its number is in the name), as the tests run together. Not by its port,
/// which another server may be given again before this one's folder goes (audit 30/12 N19.d1).
fn ssh_with_known_host(port: u16, key: &PrivateKey) -> std::path::PathBuf {
    static SERVERS: AtomicUsize = AtomicUsize::new(0);
    let ssh = std::env::temp_dir().join(format!("eyecansee-sftp-fake-{}-{}", std::process::id(), SERVERS.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&ssh).unwrap();
    let line = format!("[127.0.0.1]:{port} {}\n", key.public_key().to_openssh().unwrap());
    std::fs::write(ssh.join("known_hosts"), line).unwrap();
    ssh
}

/// Starts the server on a free port of 127.0.0.1, in the runtime of the caller, with these files
/// in "/" (name, declared size, content). The client connected to it, and what the server saw.
pub async fn start(files: &[(&str, u64, &[u8])]) -> (Arc<Server>, Arc<World>) {
    let (key, socket) = open().await;
    let port = socket.local_addr().unwrap().port();
    listen(files, key, socket, port)
}

/// Where `server` of `world` is, for `again`.
pub fn address(server: &Server, world: &World) -> String {
    format!("fake-sftp://{} {}", server.target.port.unwrap(), world.ssh.display())
}

/// The server of `address`, reached by another process.
pub fn again(address: &str) -> Arc<Server> {
    let (port, ssh) = address.strip_prefix("fake-sftp://").unwrap().split_once(' ').unwrap();
    Server::with_ssh_dir(target(port.parse().unwrap()), ssh.into())
}

fn target(port: u16) -> Target {
    Target { user: "tester".into(), host: "127.0.0.1".into(), port: Some(port), password: Some("x".into()), key: None, saved: true }
}

/// `start` with nothing in "/", behind a line that passes what it is given with `later` and `delay`.
pub async fn start_far<F>(delay: std::time::Duration, later: impl Fn(OwnedReadHalf, OwnedWriteHalf, std::time::Duration) -> F + Send + 'static) -> (Arc<Server>, Arc<World>)
where
    F: Future<Output = ()> + Send + 'static,
{
    let (key, socket) = open().await;
    let (_, line) = open().await;
    let (to, port) = (socket.local_addr().unwrap(), line.local_addr().unwrap().port());
    tokio::spawn(async move {
        while let Ok((near, _)) = line.accept().await {
            let far = tokio::net::TcpStream::connect(to).await.unwrap();
            let _ = (near.set_nodelay(true), far.set_nodelay(true));
            let ((a, b), (c, d)) = (near.into_split(), far.into_split());
            tokio::spawn(later(a, d, delay));
            tokio::spawn(later(c, b, delay));
        }
    });
    listen(&[], key, socket, port)
}

/// The server's key, fixed and only for it, and a free port of 127.0.0.1.
async fn open() -> (PrivateKey, tokio::net::TcpListener) {
    let key = PrivateKey::from(Ed25519Keypair::from_seed(&[7; 32]));
    (key, tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap())
}

/// The server on `socket`, reached by its client at `port`.
fn listen(files: &[(&str, u64, &[u8])], key: PrivateKey, socket: tokio::net::TcpListener, port: u16) -> (Arc<Server>, Arc<World>) {
    let files = files.iter().map(|(name, declared, content)| (name.to_string(), *declared, content.to_vec())).collect();
    let ssh = ssh_with_known_host(port, &key);
    let world = Arc::new(World { files, listed: Mutex::default(), asked: Mutex::default(), trash: Default::default(), removed: Mutex::new(HashSet::new()), ssh: ssh.clone(), connections: AtomicUsize::new(0), drops: Mutex::default(), written: Mutex::default(), made: Mutex::default(), flaky: AtomicUsize::new(0), renamed: Mutex::default(), renames: Mutex::default(), lose_open: Default::default(), steps: Default::default(), limits: Mutex::default(), untold: Mutex::default(), dates: Mutex::default(), first_dates: Default::default(), writes: AtomicUsize::new(0), removes: AtomicUsize::new(0), over: AtomicUsize::new(0), open_dirs: AtomicUsize::new(0), deaf: Default::default(), blanks: AtomicUsize::new(0), at_request: Mutex::default(), alone: Default::default(), refused: AtomicUsize::new(0) });
    // A login refused (`World::alone`) is refused at once, not after a second.
    let config = Arc::new(russh::server::Config { keys: vec![key], auth_rejection_time: std::time::Duration::ZERO, ..Default::default() });
    let mut listener = Listener(world.clone());
    tokio::spawn(async move { listener.run_on_socket(config, &socket).await });
    (Server::with_ssh_dir(target(port), ssh), world)
}
