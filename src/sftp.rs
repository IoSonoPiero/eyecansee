//! SFTP servers with `russh` and `russh-sftp` (pure Rust, Linux and Windows). One SSH connection
//! per server, shared by every request: `RawSftpSession` sends many requests at once and matches
//! the answers by id, so a file is read in pieces fetched together, not one after the other.
//! A connection that dropped, or stopped answering (`watch`), is opened again at the next
//! request, and the request that found it gone goes once more on the new one.
//!
//! Paths as for the other sources, relative to the server's "/" (folders end in "/").

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use bytes::Bytes;
use russh::client::Handle;
use russh_sftp::client::RawSftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileAttributes, OpenFlags, Packet, SftpHandle, StatusCode};

use crate::source::grown::{Span, grew};
use crate::source::{Error, Listing, NOT_FOUND, SILENT};

mod connect;
mod lost;
mod stamp;
mod watch;
mod write;
pub use connect::{Target, Unknown, forget, pending, rsa_login, trust, unknown};
use watch::{SILENCE, Watch, lost};

/// Requests in flight for one read or write.
const IN_FLIGHT: usize = 16;

pub struct Server {
    target: Target,
    /// The folder of `config`, `known_hosts` and the keys; `None` = `~/.ssh`.
    ssh: Option<std::path::PathBuf>,
    conn: tokio::sync::Mutex<Option<Arc<Conn>>>,
}

struct Conn {
    handle: Handle<connect::Client>,
    raw: RawSftpSession,
    /// The pieces of a read and of a write (`pieces`).
    read_len: u32,
    write_len: usize,
    /// The server renames a file over another in one request (`posix-rename@openssh.com`).
    posix_rename: bool,
    watch: Watch,
}

impl Conn {
    /// A request on this connection; `Timeout` when the connection stays silent (`watch`).
    async fn ask<T>(&self, req: impl Future<Output = Result<T, SftpError>>) -> Result<T, SftpError> {
        self.watch.ask(SILENCE, req).await
    }
}

/// Servers in use: the clipboard can keep the source of a copy, which then shares the connection.
static SERVERS: Mutex<Vec<Weak<Server>>> = Mutex::new(Vec::new());

/// Whether a connection to this server is open (a busy one counts as open).
pub fn connected(host: &str, port: Option<u16>, user: &str) -> bool {
    Server::at(host, port, user).iter().any(|s| s.conn.try_lock().map_or(true, |c| c.as_ref().is_some_and(|c| !c.handle.is_closed())))
}

/// Closes the connections to this server ("Close connection"); a later request opens a new one.
pub async fn disconnect(host: String, port: Option<u16>, user: String) {
    for s in Server::at(&host, port, &user) {
        if let Some(c) = s.conn.lock().await.take() {
            let r = c.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
            log!("sftp: disconnected from {host}: {r:?}");
        }
    }
}

/// Absolute path on the server.
fn abs(path: &str) -> String {
    format!("/{}", path.trim_end_matches('/'))
}

/// `label`: the server, for one that did not answer.
fn error(e: SftpError, path: &str, label: &str) -> Error {
    match &e {
        SftpError::Timeout => (SILENT, label.to_string()),
        SftpError::Status(s) if s.status_code == StatusCode::NoSuchFile => (NOT_FOUND, path.to_string()),
        SftpError::Status(s) if s.status_code == StatusCode::PermissionDenied => ("error-permission", path.to_string()),
        _ => ("error-detail", format!("{path}: {e}")),
    }
}

fn is_gone(e: &SftpError) -> bool {
    matches!(e, SftpError::Status(s) if s.status_code == StatusCode::NoSuchFile)
}

fn is_eof(e: &SftpError) -> bool {
    matches!(e, SftpError::Status(s) if s.status_code == StatusCode::Eof)
}

/// An open file, closed when dropped (the server limits how many stay open).
pub struct Opened {
    conn: Arc<Conn>,
    handle: SftpHandle,
}

impl Drop for Opened {
    fn drop(&mut self) {
        let (conn, handle) = (self.conn.clone(), std::mem::take(&mut self.handle));
        if handle.as_bytes().is_empty() {
            return; // closed already
        }
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move { conn.raw.close(handle).await });
        }
    }
}

/// Tries of a request that changes nothing on the server (reads, listings, the opening of a
/// file): the first, then on a new connection each time the one before dropped. On the link of
/// #75 a new connection sometimes stopped again within seconds (Windows to a NAS through a VPN);
/// three tries give up after about 3 × `SILENCE`, about the 60 s of a
/// single wait before.
const READ_TRIES: u32 = 3;

/// `$op`, an expression using the connection `$c` (`&Arc<Conn>`), run up to `$tries` times, each
/// on a new connection if the one before had dropped (twice when not given: an operation that
/// changes something, such as a rename, may have been done already). A macro, not a closure:
/// async closures over references are not `Send` for the tasks that run them.
macro_rules! retry {
    ($server:expr, $path:expr, |$c:ident| $op:expr) => {
        retry!($server, $path, 2, |$c| $op)
    };
    ($server:expr, $path:expr, $tries:expr, |$c:ident| $op:expr) => {{
        let mut left: u32 = $tries;
        loop {
            let conn = $server.session().await?;
            let r = {
                let $c = &conn;
                $op
            };
            left -= 1;
            match r {
                // A connection that dropped is forgotten even when no try is left.
                Err(e) if $server.dropped(&conn, &e).await && left > 0 => continue,
                r => break r.map_err(|e| error(e, $path, &$server.target.host)),
            }
        }
    }};
}

/// A folder being deleted (`Server::delete_but`): what is left of its listing, and whether all that
/// was looked at went.
struct Level {
    path: String,
    left: std::vec::IntoIter<(String, FileAttributes)>,
    emptied: bool,
}

impl Server {
    /// The server already in use for this address, or a new one (connected at the first request).
    pub fn shared(target: Target) -> Arc<Server> {
        let mut servers = SERVERS.lock().unwrap();
        servers.retain(|s| s.strong_count() > 0);
        if let Some(s) = servers.iter().filter_map(Weak::upgrade).find(|s| s.target == target) {
            return s;
        }
        let s = Arc::new(Server {
            target,
            #[cfg(not(test))]
            ssh: None,
            // Never the user's.
            #[cfg(test)]
            ssh: Some(crate::test_live::ssh_dir()),
            conn: tokio::sync::Mutex::const_new(None),
        });
        servers.push(Arc::downgrade(&s));
        s
    }

    /// A server of the tests, with its own folder in place of `~/.ssh`, not shared.
    #[cfg(test)]
    fn with_ssh_dir(target: Target, ssh: std::path::PathBuf) -> Arc<Server> {
        Arc::new(Server { target, ssh: Some(ssh), conn: tokio::sync::Mutex::const_new(None) })
    }

    /// Which server this is, whatever its password or key, for as long as the app runs.
    pub(crate) fn place(&self) -> String {
        let t = &self.target;
        format!("sftp {}@{}:{:?}", t.user, t.host, t.port)
    }

    /// The servers in use at this host, port and user, whatever their key or password.
    fn at(host: &str, port: Option<u16>, user: &str) -> Vec<Arc<Server>> {
        let servers = SERVERS.lock().unwrap();
        let same = |s: &Arc<Server>| s.target.host.eq_ignore_ascii_case(host) && s.target.port == port && s.target.user == user;
        servers.iter().filter_map(Weak::upgrade).filter(same).collect()
    }

    async fn session(&self) -> Result<Arc<Conn>, Error> {
        let mut conn = self.conn.lock().await;
        if let Some(c) = conn.as_ref().filter(|c| !c.handle.is_closed()) {
            return Ok(c.clone());
        }
        let t = std::time::Instant::now();
        let c = Arc::new(open(&self.target, self.ssh.as_deref()).await?);
        // The time on a line of its own: the first connection comes before the names may be written (`address_log`).
        log!("sftp {}: connected", self.target.host);
        log!(told: "sftp: connected in {:.2} s", t.elapsed().as_secs_f32());
        *conn = Some(c.clone());
        Ok(c)
    }

    /// After a request failed on `c`: was it the connection that dropped (`watch::lost`)? Then it
    /// is forgotten, and the next request connects again. Forgotten once: the other requests that
    /// were waiting on it must not drop the new connection.
    async fn dropped(&self, c: &Arc<Conn>, e: &SftpError) -> bool {
        if !lost(c.handle.is_closed(), e) {
            return false;
        }
        let mut conn = self.conn.lock().await;
        if conn.as_ref().is_some_and(|now| Arc::ptr_eq(now, c)) {
            conn.take();
            log!("sftp {}: {e}, connecting again", self.target.host);
        }
        true
    }

    /// The result of a last try on `c`, as the app's error; a connection that dropped is forgotten
    /// all the same.
    async fn checked<T>(&self, c: &Arc<Conn>, r: Result<T, SftpError>, path: &str) -> Result<T, Error> {
        if let Err(e) = &r {
            self.dropped(c, e).await;
        }
        r.map_err(|e| error(e, path, &self.target.host))
    }

    /// The folder the server starts in (usually the user's home), as a source path.
    pub async fn home(&self) -> Result<String, Error> {
        let name = retry!(self, ".", READ_TRIES, |c| c.ask(c.raw.realpath(".")).await)?;
        let home = name.files.first().map(|f| f.filename.trim_matches('/').to_string()).unwrap_or_default();
        Ok(if home.is_empty() { home } else { format!("{home}/") })
    }

    /// The absolute path with links resolved (the server's `realpath`).
    pub async fn real_path(&self, path: &str) -> Result<String, Error> {
        let name = retry!(self, path, READ_TRIES, |c| c.ask(c.raw.realpath(abs(path))).await)?;
        Ok(name.files.first().map(|f| f.filename.clone()).unwrap_or_default())
    }

    async fn stat(&self, path: &str) -> Result<FileAttributes, Error> {
        retry!(self, path, READ_TRIES, |c| c.ask(c.raw.stat(abs(path))).await.map(|a| a.attrs))
    }

    /// Everything in a folder but "." and "..", with its attributes.
    async fn entries(&self, dir: &str) -> Result<Vec<(String, FileAttributes)>, Error> {
        retry!(self, dir, READ_TRIES, |c| read_dir(c, dir).await)?
    }

    /// The attributes `a` of the entry `path`, those of what it leads to for a symlink: asked, one
    /// request. The listing has those of the link itself, its size the few bytes of the path it
    /// holds (24/12, SPL).
    async fn led_to(&self, path: &str, a: &FileAttributes) -> Result<FileAttributes, Error> {
        if a.file_type().is_symlink() { self.stat(path).await } else { Ok(a.clone()) }
    }

    /// The `entries` of `dir`, in their order, each with what it leads to (`led_to`): the links asked
    /// about `IN_FLIGHT` at a time (audit 30/12 N03.d1).
    fn led_all(&self, dir: &str, entries: Vec<(String, FileAttributes)>) -> impl futures_util::Stream<Item = (String, FileAttributes, Result<FileAttributes, Error>)> {
        use futures_util::StreamExt;
        let ask = move |(name, a): (String, FileAttributes)| {
            let path = format!("{dir}{name}");
            async move {
                let real = self.led_to(&path, &a).await;
                (name, a, real)
            }
        };
        futures_util::stream::iter(entries).map(ask).buffered(IN_FLIGHT)
    }

    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        use futures_util::StreamExt;
        let mut listing = Listing::default();
        let mut entries = std::pin::pin!(self.led_all(dir, self.entries(dir).await?));
        while let Some((name, a, real)) = entries.next().await {
            let real = match real {
                // The server has stopped: no waiting again for each link after it (audit 30/12 N48.d2).
                Err(e) if e.0 == SILENT => return Err(e),
                real => real,
            };
            let is_dir = real.as_ref().is_ok_and(|r| r.file_type().is_dir());
            let path = format!("{dir}{name}{}", if is_dir { "/" } else { "" });
            let modified = a.mtime.map(|t| t.to_string()).unwrap_or_default();
            let size = real.map_or(a.size, |r| r.size).unwrap_or(0);
            // A trash that is a link is none (audit of 30/12, S30b.4).
            let linked = is_dir && name == crate::source::TRASH_DIR && a.file_type().is_symlink();
            listing.add(path, &name, is_dir, size, modified, !linked);
        }
        listing.sort();
        Ok(listing)
    }

    pub async fn names(&self, dir: &str) -> Result<HashSet<String>, Error> {
        Ok(self.entries(dir).await?.into_iter().map(|(n, _)| n).collect())
    }

    /// `names`, each with whether it is a folder (`Store::entries`); a link is followed.
    pub async fn kinds(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        use futures_util::StreamExt;
        let entries = self.led_all(dir, self.entries(dir).await?);
        Ok(entries.map(|(n, _, real)| (n, real.is_ok_and(|r| r.file_type().is_dir()))).collect().await)
    }

    pub async fn size(&self, path: &str) -> Result<u64, Error> {
        Ok(self.stat(path).await?.size.unwrap_or(0))
    }

    pub async fn is_dir(&self, path: &str) -> bool {
        self.stat(path).await.is_ok_and(|a| a.file_type().is_dir())
    }

    pub async fn check_dir(&self, dir: &str) -> Result<(), Error> {
        match self.stat(dir).await? {
            a if a.file_type().is_dir() => Ok(()),
            _ => Err((NOT_FOUND, dir.to_string())),
        }
    }

    async fn open_file(&self, path: &str, flags: OpenFlags) -> Result<Opened, Error> {
        self.open_counted(path, flags, &mut 0).await
    }

    /// `open_file`; `asked`: how many times, more than once when a connection dropped.
    async fn open_counted(&self, path: &str, flags: OpenFlags, asked: &mut u32) -> Result<Opened, Error> {
        retry!(self, path, READ_TRIES, |c| {
            *asked += 1;
            open_file(c, path, flags).await
        })
    }

    /// A whole file. The reads below go again on a new connection when one dropped
    /// (`READ_TRIES`): reading the same bytes again changes nothing (#75).
    pub async fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.read_within(path, crate::thumb_memory::ram()).await
    }

    /// `read` on a computer with `ram` bytes of memory: up to the size the server gives, nothing
    /// when it is over `ram`, or without one up to half of `ram`, as FTP (`ftp::read_limit`).
    async fn read_within(&self, path: &str, ram: u64) -> Result<Vec<u8>, Error> {
        retry!(self, path, READ_TRIES, |c| read_whole(c, path, ram).await)?
    }

    pub async fn read_range(&self, path: &str, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        retry!(self, path, READ_TRIES, |c| read_from(c, path, offset, len).await)
    }

    /// Creates a folder whose parent exists; nothing if it is already there.
    pub async fn create_dir(&self, dir: &str) -> Result<(), Error> {
        let made = retry!(self, dir, |c| c.ask(c.raw.mkdir(abs(dir), FileAttributes::default())).await);
        match made {
            Err(_) if self.is_dir(dir).await => Ok(()),
            r => r.map(|_| ()),
        }
    }

    /// Creates a folder and the ones above it that are missing.
    pub async fn create_dir_all(&self, dir: &str) -> Result<(), Error> {
        let mut at = String::new();
        for part in dir.split('/').filter(|p| !p.is_empty()) {
            at = format!("{at}{part}/");
            if !self.is_dir(&at).await {
                self.create_dir(&at).await?;
            }
        }
        Ok(())
    }

    /// Renames or moves a file or folder on the server itself; `to` must be free.
    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        self.renamed(from, to, false).await
    }

    /// Renames the file `from` over the file `to` in one request, as `rename(2)` does, where the
    /// server can (`posix-rename@openssh.com`: OpenSSH and most servers); `None` where it cannot.
    pub async fn rename_over(&self, from: &str, to: &str) -> Option<Result<(), Error>> {
        match self.session().await {
            Ok(c) if !c.posix_rename => None,
            Ok(_) => Some(self.posix_rename(from, to).await),
            Err(e) => Some(Err(e)),
        }
    }

    async fn posix_rename(&self, from: &str, to: &str) -> Result<(), Error> {
        self.renamed(from, to, true).await
    }

    pub async fn exists(&self, path: &str) -> bool {
        self.lstat(path).await.is_ok()
    }

    /// Is nothing at `path`, as the server says? An answer that does not come is not "nothing".
    pub async fn absent(&self, path: &str) -> bool {
        matches!(self.lstat(path).await, Err((NOT_FOUND, _)))
    }

    /// Whether `path` is a link (`lstat`). One that cannot be read is an error, never "not a link"
    /// (B1 of 18/12: a link to a folder not told was gone down, and what it leads to went).
    pub async fn is_link(&self, path: &str) -> Result<bool, Error> {
        self.lstat(path).await.map(|a| a.file_type().is_symlink())
    }

    async fn lstat(&self, path: &str) -> Result<FileAttributes, Error> {
        retry!(self, path, READ_TRIES, |c| c.ask(c.raw.lstat(abs(path))).await.map(|a| a.attrs))
    }

    /// Deletes a file, or a folder with everything inside it.
    pub async fn delete(&self, path: &str) -> Result<(), Error> {
        // A link to a folder, shown as a folder: the link goes, never what is in the folder it
        // leads to (16/12, FTL).
        if !path.ends_with('/') || self.is_link(path).await? {
            return self.remove(path, false).await;
        }
        self.delete_but(path, &[]).await.map(|_| ())
    }

    /// Deletes a folder with everything inside it but the items `kept` (paths as `walk` gives
    /// them: the links to folders a move left out, #183) and the folders that hold one; whether
    /// the folder went.
    /// The folders open from `path` down are kept in a list, not in calls one inside another, which
    /// ended the stack of the thread before `MAX_DEPTH` (audit 30/12 T30c.2).
    pub async fn delete_but(&self, path: &str, kept: &[String]) -> Result<bool, Error> {
        let mut open = vec![self.level(path, path.to_string()).await?];
        loop {
            let at = open.last_mut().expect("a folder open until the return");
            let Some((name, a)) = at.left.next() else {
                let went = at.emptied;
                if went {
                    self.remove_dir(&at.path).await?;
                }
                open.pop();
                match open.last_mut() {
                    Some(holding) => holding.emptied &= went,
                    None => return Ok(went),
                }
                continue;
            };
            let child = format!("{}{name}", at.path);
            if kept.contains(&child) {
                at.emptied = false;
            } else if a.file_type().is_dir() && !self.is_link(&child).await? {
                // A symlink is removed, never followed: asked for each, as a listing that showed what
                // links lead to would have the folder behind one emptied (audit 30/12 N48.d1).
                let below = self.level(path, format!("{child}/")).await?;
                open.push(below);
            } else {
                self.remove(&child, false).await?;
            }
        }
    }

    /// The folder `path` of a deletion (`delete_but`), `top` or one below it, listed: no deeper than a
    /// copy goes (`source::too_deep`), as a hostile server could tell of folders without an end.
    async fn level(&self, top: &str, path: String) -> Result<Level, Error> {
        crate::source::too_deep(top, &path)?;
        let left = self.entries(&path).await?.into_iter();
        Ok(Level { path, left, emptied: true })
    }

    /// Removes an empty folder; the server refuses one that is not.
    pub async fn remove_dir(&self, path: &str) -> Result<(), Error> {
        self.remove(path, true).await
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too
    /// (`transfer::place`), folders before what they contain: path and size (folders end in "/",
    /// size 0).
    /// A link to a folder is followed only when it leads out of every folder walked so far: one to
    /// the folder itself, to a folder above or to a folder inside is left out, so the same files
    /// do not come again and again (#183).
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        let mut found = Vec::new();
        let mut todo = vec![dir.to_string()];
        // The real paths of the folders walked from the top: the first one and each link followed.
        let mut roots = vec![self.real_path(dir).await?];
        while let Some(d) = todo.pop() {
            if p.cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            crate::source::too_deep(dir, &d)?;
            *p.current.lock().unwrap() = d.clone();
            for (name, a) in self.entries(&d).await? {
                let path = format!("{d}{name}");
                let real = match self.led_to(&path, &a).await {
                    Ok(real) => real,
                    Err(e) if e.0 == SILENT => return Err(e),
                    // Never copied by the size of the link: cut there without a word, and a move
                    // would then delete the link (24/12, SPL; on FTP `ftp::tree`).
                    Err(e) => {
                        log!("sftp: {path:?} left out of the walk, what it leads to not known: {e:?}");
                        p.failed.lock().unwrap().push((path, e));
                        continue;
                    }
                };
                if real.file_type().is_dir() {
                    if a.file_type().is_symlink() && !self.new_root(&path, &mut roots).await {
                        log!("sftp: {path:?} left out of the walk: a link to a folder walked anyway");
                        p.links_skipped.lock().unwrap().push(path.clone());
                        continue;
                    }
                    found.push((format!("{path}/"), 0));
                    todo.push(format!("{path}/"));
                } else {
                    if let Some(date) = real.mtime {
                        p.last.dated(&path, date.into());
                        p.dates.saw(&path, &date.to_string());
                    }
                    found.push((path, real.size.unwrap_or(0)));
                }
                p.found.fetch_add(1, Ordering::Relaxed);
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }

    /// Whether the link `path` leads out of every folder in `roots` and around none of them; if
    /// so, its real path joins them. A link that cannot be resolved is not followed.
    async fn new_root(&self, path: &str, roots: &mut Vec<String>) -> bool {
        let Ok(real) = self.real_path(path).await else { return false };
        if roots.iter().any(|r| within(&real, r) || within(r, &real)) {
            return false;
        }
        roots.push(real);
        true
    }

    /// Reads `span` of a file in chunks of `chunk` bytes, handing each to `push`.
    pub async fn send<F, Fut>(&self, path: &str, span: Span, chunk: u64, cancel: &AtomicBool, push: F) -> Result<(), Error>
    where
        F: Fn(Bytes) -> Fut,
        Fut: std::future::Future<Output = Result<(), Error>>,
    {
        let mut f = self.open_file(path, OpenFlags::READ).await?;
        let (mut at, mut buf, mut left) = (span.from, Vec::new(), READ_TRIES);
        loop {
            let from = at;
            match read_ahead(&f, path, span, chunk, cancel, (&mut at, &mut buf), &push).await {
                Ok(()) => return Ok(()),
                Err(Err(e)) => return Err(e),
                // What a dropped connection lost is read again, the file opened on a new one (#75).
                Err(Ok(e)) => {
                    left = if at > from { READ_TRIES } else { left } - 1;
                    if !(self.dropped(&f.conn, &e).await && left > 0) {
                        return Err(error(e, path, &self.target.host));
                    }
                    f = self.open_file(path, OpenFlags::READ).await?;
                }
            }
        }
    }
}

/// Reads `f` from `at` to `size` with about 4 MiB always asked ahead, whatever the size of the
/// pieces (asking a chunk at a time and waiting for it slowed downloads), handing `push` `chunk`
/// bytes at a time. `at` follows the bytes received, `buf` holds those not yet pushed. Errors: the
/// server's, or ours (cancelled, file shorter, `push`; longer too, for a `whole` one: the byte
/// past its end is asked with the last pieces, and only one that comes says so).
async fn read_ahead<F, Fut>(f: &Opened, path: &str, Span { size, whole, .. }: Span, chunk: u64, cancel: &AtomicBool, (at, buf): (&mut u64, &mut Vec<u8>), push: &F) -> Result<(), Result<SftpError, Error>>
where
    F: Fn(Bytes) -> Fut,
    Fut: std::future::Future<Output = Result<(), Error>>,
{
    use futures_util::StreamExt;
    let piece = u64::from(f.conn.read_len);
    let ahead = ((4 << 20) / piece) as usize;
    let mut reads = futures_util::stream::FuturesOrdered::new();
    let mut next = *at;
    while *at < size {
        while reads.len() < ahead && next < size {
            let n = piece.min(size - next);
            reads.push_back(read_piece(&f.conn, &f.handle, next, n as u32));
            next += n;
            if whole && next == size {
                reads.push_back(read_piece(&f.conn, &f.handle, size, 1));
            }
        }
        let Some(part) = reads.next().await else { break };
        let part = part.map_err(Ok)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(Err(("error-cancelled", String::new())));
        }
        if (part.len() as u64) < piece.min(size - *at) {
            return Err(Err((crate::fault::SERVER_CUT, format!("{}\u{1}", crate::source::name(path)))));
        }
        *at += part.len() as u64;
        buf.extend(part);
        if buf.len() as u64 >= chunk || *at == size {
            push(Bytes::from(std::mem::take(buf))).await.map_err(Err)?;
        }
    }
    let past = match reads.next().await {
        None if whole && size == 0 => Some(read_piece(&f.conn, &f.handle, 0, 1).await),
        past => past,
    };
    if past.is_some_and(|p| p.is_ok_and(|p| !p.is_empty())) {
        return Err(Err(grew(path)));
    }
    Ok(())
}

/// Connected, logged in, with the SFTP subsystem started. The steps after the login within
/// `SILENCE`: the lock of the connection is held meanwhile, and every request waits for it (#75).
async fn open(t: &Target, ssh: Option<&std::path::Path>) -> Result<Conn, Error> {
    let handle = connect::connect(t, ssh).await?;
    match tokio::time::timeout(SILENCE, start(handle, t)).await {
        Ok(r) => r,
        Err(_) => Err((SILENT, t.host.clone())),
    }
}

/// The SFTP subsystem started on a connection logged in.
async fn start(handle: Handle<connect::Client>, t: &Target) -> Result<Conn, Error> {
    let detail = |e: &dyn std::fmt::Display| ("error-detail", format!("{}: {e}", t.host));
    let channel = handle.channel_open_session().await.map_err(|e| detail(&e))?;
    // A server with SSH but no SFTP (a NAS with SFTP off) refuses here.
    channel.request_subsystem(true, "sftp").await.map_err(|e| ("error-no-sftp", format!("{}: {e}", t.host)))?;
    let config = russh_sftp::client::Config { max_packet_len: PACKET_IN, ..Default::default() };
    let mut raw = RawSftpSession::new_with_config(channel.into_stream(), config);
    let version = raw.init().await.map_err(|e| ("error-no-sftp", format!("{}: {e}", t.host)))?;
    let posix_rename = version.extensions.get(POSIX_RENAME).is_some_and(|v| v == "1");
    log!("sftp {}: extensions {:?}", t.host, version.extensions);
    let (mut read_len, mut write_len) = (PIECE_MIN as u32, PIECE_MIN as usize);
    if let Ok(limits) = raw.limits().await {
        (read_len, write_len) = pieces(&limits);
        raw.set_limits(limits.into());
    }
    // Only a last resort: a connection that stopped is found by `Conn::ask` after `SILENCE`.
    raw.set_timeout(60);
    Ok(Conn { handle, raw, read_len, write_len, posix_rename, watch: Watch::default() })
}

/// The longest SFTP packet taken from a server, as russh-sftp is told (256 KiB when not told). A
/// longer one ends the SFTP channel there, and every request waiting on it fails ("sender
/// dropped"); the connection is then made again, for nothing. Four times the packet our own
/// requests are made for (`PACKET`), for an answer whose length is the server's choice: the
/// names of a folder, which no limit of `limits@openssh.com` binds (OpenSSH sends 100 at a time,
/// some 55 KB). It is also the most memory a server can make a packet cost, one packet at a time,
/// and it changes nothing of what is sent.
const PACKET_IN: u32 = 1 << 20;
/// The packet a piece read or written must fit in with its header: the longest OpenSSH takes and
/// sends, and so does its own client.
const PACKET: u32 = 256 << 10;
/// The room left in a packet for what goes with the bytes of a read or of a write (kind, id,
/// handle, place, length: 9 bytes in the answer to a read, some 30 in a write), as OpenSSH leaves
/// in its own limits.
const HEADER: u64 = 1024;
/// The piece every server must take, asked of one that tells no limits.
const PIECE_MIN: u64 = 32 << 10;

/// The pieces of a read and of a write on a server that tells these limits
/// (`limits@openssh.com`): as large as it allows, and never so large that a piece with its header
/// is over `PACKET`, whatever the server says. A server that allowed 256 KiB and more answered a
/// read with a packet 9 bytes over it, and no file over 262135 bytes could be read from it
/// (24/12; OpenSSH allows 255 KiB). A write also fits the packets the server says it takes.
fn pieces(limits: &russh_sftp::extensions::LimitsExtension) -> (u32, usize) {
    let most = u64::from(PACKET) - HEADER;
    // 0: the server does not say.
    let theirs = if limits.max_packet_len == 0 { most } else { limits.max_packet_len.saturating_sub(HEADER) };
    let read = limits.max_read_len.min(most).max(PIECE_MIN);
    let write = limits.max_write_len.min(most).min(theirs).max(PIECE_MIN);
    (read as u32, write as usize)
}

/// The extension that renames over a file; its request carries the two paths as SFTP strings.
const POSIX_RENAME: &str = "posix-rename@openssh.com";

async fn posix_rename(c: &Conn, from: &str, to: &str) -> Result<(), SftpError> {
    let mut data = Vec::new();
    for p in [abs(from), abs(to)] {
        data.extend_from_slice(&(p.len() as u32).to_be_bytes());
        data.extend_from_slice(p.as_bytes());
    }
    match c.ask(c.raw.extended(POSIX_RENAME, data)).await? {
        Packet::Status(s) if s.status_code == StatusCode::Ok => Ok(()),
        Packet::Status(s) => Err(s.into()),
        _ => Err(SftpError::UnexpectedPacket),
    }
}

/// What an item counts toward `ftp::LISTING_MAX`, besides its name: about a line of FTP's LIST.
const ITEM_BYTES: usize = 70;

/// Everything in a folder but "." and "..", with its attributes. A hostile server could list a
/// folder without an end (audit 6/12 T.3): past `ftp::LISTING_MAX` (its names, and `ITEM_BYTES`
/// for each item) the reading stops, with the error of FTP.
async fn read_dir(c: &Conn, dir: &str) -> Result<Result<Vec<(String, FileAttributes)>, Error>, SftpError> {
    let handle = c.ask(c.raw.opendir(abs(dir))).await?.handle;
    let (mut all, mut bytes) = (Vec::new(), 0usize);
    let r = loop {
        match c.ask(c.raw.readdir(&handle)).await {
            // No names: the end too, as for OpenSSH's client. A hostile server could go on so for
            // ever, under the limit (audit 30/12 T30c.1).
            Ok(name) if name.files.is_empty() => break Ok(Ok(all)),
            Ok(name) => {
                crate::place_watch::arrived(name.files.len() as u64);
                bytes = name.files.iter().fold(bytes, |n, f| n.saturating_add(f.filename.len() + ITEM_BYTES));
                if bytes as u64 > crate::ftp::LISTING_MAX {
                    log!("sftp: the listing of {dir:?} is over {} bytes: not read further", crate::ftp::LISTING_MAX);
                    break Ok(Err(("error-ftp-listing-too-big", dir.to_string())));
                }
                all.extend(name.files.into_iter().filter(|f| f.filename != "." && f.filename != "..").map(|f| (f.filename, f.attrs)));
            }
            Err(e) if is_eof(&e) => break Ok(Ok(all)),
            Err(e) => break Err(e),
        }
    };
    // Not on a connection that stopped: that would wait for the silence once more.
    if r.as_ref().err().is_none_or(|e| !lost(false, e)) {
        let _ = c.ask(c.raw.close(handle)).await;
    }
    r
}

async fn open_file(c: &Arc<Conn>, path: &str, flags: OpenFlags) -> Result<Opened, SftpError> {
    let handle = c.ask(c.raw.open(abs(path), flags, FileAttributes::default())).await?.handle;
    Ok(Opened { conn: c.clone(), handle })
}

/// A whole file, on the connection `c`: up to the size the server gives (`read_at` stops there),
/// nothing of a file said to be larger than the memory `ram` (`ftp::over_memory`, audit 6/12 T.3).
/// Without a size (rare servers), one piece at a time until the end, but no further than half of
/// the memory `ram`, the line past which EyeCanSee reads no file whole: a hostile server could
/// send a file without an end (audit 6/12 T.3; FTP stops there too, `ftp::read_limit`).
async fn read_whole(c: &Arc<Conn>, path: &str, ram: u64) -> Result<Result<Vec<u8>, Error>, SftpError> {
    let f = open_file(c, path, OpenFlags::READ).await?;
    if let Some(size) = c.ask(c.raw.fstat(&f.handle)).await?.attrs.size {
        if let Some(refused) = crate::ftp::over_memory(path, size, ram) {
            return Ok(Err(refused));
        }
        return read_at(&f, 0, size).await.map(Ok);
    }
    let limit = ram / 2;
    let mut data = Vec::new();
    loop {
        let part = read_piece(c, &f.handle, data.len() as u64, c.read_len).await?;
        if part.is_empty() {
            return Ok(Ok(data));
        }
        data.extend(part);
        if data.len() as u64 > limit {
            log!("sftp: {path:?} {} ({limit} bytes): not read further", crate::fault::OVER_HALF_MEMORY);
            return Ok(Err((crate::fault::OVER_HALF_MEMORY, format!("{}\u{1}{limit}", crate::source::name(path)))));
        }
    }
}

/// `len` bytes of a file from `offset`, on the connection `c`.
async fn read_from(c: &Arc<Conn>, path: &str, offset: u64, len: u64) -> Result<Vec<u8>, SftpError> {
    read_at(&open_file(c, path, OpenFlags::READ).await?, offset, len).await
}

/// `len` bytes from `offset`, fewer at the end of the file: pieces fetched together, `IN_FLIGHT`
/// at a time. `len` may be the size the server declares, which is not trusted (#184): the memory
/// reserved at the start is one batch at most, the buffer grows with the bytes that arrive, and
/// the end stops at the largest offset.
async fn read_at(f: &Opened, offset: u64, len: u64) -> Result<Vec<u8>, SftpError> {
    let piece = u64::from(f.conn.read_len);
    let end = offset.saturating_add(len);
    let mut data = Vec::with_capacity(len.min(piece * IN_FLIGHT as u64) as usize);
    let mut at = offset;
    while at < end {
        let mut reads = Vec::with_capacity(IN_FLIGHT);
        while reads.len() < IN_FLIGHT && at < end {
            let n = piece.min(end - at);
            reads.push(read_piece(&f.conn, &f.handle, at, n as u32));
            at += n;
        }
        for part in futures_util::future::try_join_all(reads).await? {
            let short = part.len() < piece as usize;
            data.extend(part);
            if short {
                break; // end of the file
            }
        }
        if data.len() as u64 != at - offset {
            break;
        }
    }
    // Not the room grown for a file that came out shorter, or doubled while it arrived.
    data.shrink_to_fit();
    Ok(data)
}

/// `n` bytes from `at`, fewer only at the end of the file (servers may answer with less).
async fn read_piece(c: &Conn, handle: &SftpHandle, at: u64, n: u32) -> Result<Vec<u8>, SftpError> {
    let mut data = Vec::with_capacity(n as usize);
    while data.len() < n as usize {
        match c.ask(c.raw.read(handle, at + data.len() as u64, n - data.len() as u32)).await {
            Ok(d) if d.data.is_empty() => break,
            Ok(d) => {
                crate::place_watch::arrived(d.data.len() as u64);
                data.extend(d.data);
            }
            Err(e) if is_eof(&e) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(data)
}

/// Whether the absolute path `path` is `folder` or lies below it.
fn within(path: &str, folder: &str) -> bool {
    let (path, folder) = (path.trim_end_matches('/'), folder.trim_end_matches('/'));
    path == folder || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::source::grown::Span;
    use crate::source::{self, Deletion, Store};
    use bytes::Bytes;

    mod failed;
    pub(crate) mod fake;
    mod file_links;
    mod hostile;
    mod key_live;
    mod limits;
    mod limits_live;
    mod lost_answers;
    mod reached;
    mod reads;
    mod writes;

    #[test]
    fn absolute_paths() {
        assert_eq!(super::abs(""), "/");
        assert_eq!(super::abs("home/me/Photos/"), "/home/me/Photos");
        assert_eq!(super::abs("home/me/a.jpg"), "/home/me/a.jpg");
    }

    /// Writes 10 MB in chunks as a copy does, reads it back; `Store` operations on a real server.
    async fn write(op: &Store, path: &str, data: &[u8]) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let chunks: Vec<bytes::Bytes> = data.chunks(1 << 20).map(bytes::Bytes::copy_from_slice).collect();
        let feed = async move {
            for c in chunks {
                tx.send(Ok(c)).await.unwrap();
            }
        };
        let (r, ()) = tokio::join!(op.write_chunks(path, data.len() as u64, rx), feed);
        r.unwrap();
    }

    /// Every operation on a real server, in a new folder that is deleted at the end.
    /// `EYECANSEE_SFTP=sftp://user@host:port/folder/ cargo test --release sftp_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
    fn sftp_live() {
        server_live("EYECANSEE_SFTP");
    }

    /// The same on an FTP server (`ftp.rs`), with `EYECANSEE_FTP`.
    #[test]
    #[ignore = "needs a real FTP server: EYECANSEE_FTP"]
    fn ftp_live() {
        server_live("EYECANSEE_FTP");
    }

    /// The connection cut in the middle of a write, a read of a range and a whole read: each goes
    /// on, on a new connection, and the file comes back whole (#75). In a new folder, deleted.
    /// `EYECANSEE_SFTP=sftp://user@host:port/folder/ cargo test --release sftp_cut_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
    fn sftp_cut_live() {
        let url = crate::test_live::address("EYECANSEE_SFTP");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let s = source::open(&url).unwrap();
            let Store::Sftp(server) = &s.op else { panic!("not SFTP") };
            let home = server.home().await.unwrap();
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let dir = format!("{}eyecansee-test-{secs}/", if s.home { &home } else { &s.dir });
            let (op, file) = (&s.op, format!("{dir}cut.bin"));
            crate::test_live::in_a_folder(op, &dir, async {
                let data: Vec<u8> = (0..256u32 << 20).map(|i| (i.wrapping_mul(2654435761) >> 11) as u8).collect();
                let conn = || async { server.conn.lock().await.clone().expect("a connection") };
                // The connection in use closed, as a stalled one is left, once the operation is under
                // way on it; it must have gone on, on a new one.
                let cut = async |what: &str, before: std::sync::Arc<super::Conn>| {
                    println!("{what}: cut: {:?}", before.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await);
                    before
                };
                let reading = async |what: &str| {
                    let (before, wait) = (conn().await, crate::test_wait::Wait::new());
                    let (mut answers, mut last) = (0, before.watch.heard.load(std::sync::atomic::Ordering::Relaxed));
                    // The first answers may be of what comes before the bytes (the size of the file).
                    while answers < 10 {
                        wait.check(|| format!("{what}: ten answers of the server"));
                        let heard = before.watch.heard.load(std::sync::atomic::Ordering::Relaxed);
                        answers += usize::from(heard != std::mem::replace(&mut last, heard));
                        tokio::task::yield_now().await;
                    }
                    cut(what, before).await
                };
                let t = std::time::Instant::now();
                // Cut with 8 pieces taken of a channel that holds 4, and 248 still to give.
                let (tx, rx) = tokio::sync::mpsc::channel(4);
                let feed = async {
                    let mut before = None;
                    for (i, c) in data.chunks(1 << 20).enumerate() {
                        if i == 8 {
                            before = Some(cut("write", conn().await).await);
                        }
                        tx.send(Ok(Bytes::copy_from_slice(c))).await.unwrap();
                    }
                    drop(tx);
                    before.unwrap()
                };
                let (written, before) = tokio::join!(op.write_chunks(&file, data.len() as u64, rx), feed);
                written.unwrap();
                println!("write 256 MB with a cut: {:?}", t.elapsed());
                assert!(!std::sync::Arc::ptr_eq(&before, &conn().await), "the write ended before the cut");
                assert_eq!(op.size(&file).await.unwrap(), data.len() as u64);
                let t = std::time::Instant::now();
                let (part, before) = tokio::join!(op.read_range(&file, 1 << 20, 200 << 20), reading("range"));
                println!("range of 200 MB with a cut: {:?}", t.elapsed());
                assert!(!std::sync::Arc::ptr_eq(&before, &conn().await), "the read ended before the cut");
                assert!(part.unwrap() == data[1 << 20..201 << 20], "range differs");
                let t = std::time::Instant::now();
                let (whole, before) = tokio::join!(op.read(&file), reading("read"));
                println!("read 256 MB with a cut: {:?}", t.elapsed());
                assert!(!std::sync::Arc::ptr_eq(&before, &conn().await), "the read ended before the cut");
                assert!(whole.unwrap() == data, "read back differs");
            })
            .await;
        });
    }

    fn server_live(var: &str) {
        let url = crate::test_live::address(var);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let s = source::open(&url).unwrap();
            let t = std::time::Instant::now();
            let home = match &s.op {
                Store::Sftp(server) => server.home().await.unwrap(),
                Store::Ftp(server) => server.home().await.unwrap(),
                _ => panic!("not a server"),
            };
            println!("home: {home:?} ({:?}, connection included)", t.elapsed());
            let t = std::time::Instant::now();
            let names = s.op.names(&s.dir).await.map(|n| n.len());
            println!("names of {:?}: {names:?} in {:?}", s.dir, t.elapsed());
            let t = std::time::Instant::now();
            let listed = s.op.list(&s.dir).await.map(|l| l.files.len());
            println!("list: {listed:?} in {:?}", t.elapsed());
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            // As the app: an address without a folder opens in the server's starting folder.
            let dir = format!("{}eyecansee-test-{secs}/", if s.home { &home } else { &s.dir });
            let op = &s.op;
            crate::test_live::in_a_folder(op, &dir, async {
                let data: Vec<u8> = (0..10u32 << 20).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
                let t = std::time::Instant::now();
                write(op, &format!("{dir}a.bin"), &data).await;
                println!("write 10 MB: {:?}", t.elapsed());
                assert_eq!(op.size(&format!("{dir}a.bin")).await.unwrap(), data.len() as u64);
                let t = std::time::Instant::now();
                assert!(op.read(&format!("{dir}a.bin")).await.unwrap() == data, "read back differs");
                println!("read 10 MB: {:?}", t.elapsed());
                let part = op.read_range(&format!("{dir}a.bin"), 5_000_000, 300_000).await.unwrap();
                assert!(part == data[5_000_000..5_300_000], "range differs");
                write(op, &format!("{dir}x.jpg"), b"not really a jpeg").await;
                let l = op.list(&dir).await.unwrap();
                assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), [format!("{dir}x.jpg")]);
                // Renames: a file, never over another item, a folder; moves into new folders.
                op.rename(&format!("{dir}x.jpg"), "y.jpg").await.unwrap();
                assert_eq!(op.rename(&format!("{dir}y.jpg"), "a.bin").await.unwrap_err().0, "error-exists");
                op.create_dir(&format!("{dir}sub/")).await.unwrap();
                op.create_dir(&format!("{dir}sub/")).await.unwrap(); // already there: fine
                op.move_into(&format!("{dir}y.jpg"), &format!("{dir}sub/inner/"), "z.jpg").await.unwrap();
                op.rename(&format!("{dir}sub/"), "sub2").await.unwrap();
                assert!(op.is_dir(&format!("{dir}sub2/inner/")).await);
                // The trash folder: a file, then a whole folder.
                op.delete(&format!("{dir}sub2/inner/z.jpg"), Deletion::TrashFolder).await.unwrap();
                assert_eq!(op.size(&format!("{dir}sub2/inner/{}/z.jpg", source::TRASH_DIR)).await.unwrap(), 17);
                op.delete(&format!("{dir}sub2/"), Deletion::TrashFolder).await.unwrap();
                assert!(op.is_dir(&format!("{dir}{}/sub2/inner/", source::TRASH_DIR)).await);
                let walked = op.walk(&dir, &crate::transfer::Progress::default()).await.unwrap();
                println!("walk: {walked:?}");
                assert!(walked.iter().any(|(p, _)| p.ends_with(&format!("{}/sub2/inner/{}/z.jpg", source::TRASH_DIR, source::TRASH_DIR))), "the trash is walked too");
                assert_eq!(op.read(&format!("{dir}nothing.jpg")).await.unwrap_err().0, source::NOT_FOUND);
            })
            .await;
            assert_eq!(op.check_dir(&dir).await.unwrap_err().0, source::NOT_FOUND);
        });
    }

    /// Audit 2.17 (a): a file of 10 bytes for which the server declares 2^50 must be read (or
    /// refused) without asking for memory by the declared size. `read_at` made the list of all
    /// the pieces first: 2^35 of them, 512 GiB, and the program was closed by the failed
    /// allocation. Server: `tests/fake.rs`. Since audit 6/12 T.3 it is refused, as over the whole
    /// memory (`ftp::over_memory`), before a byte is read.
    #[test]
    fn audit_2_17_declared_size_huge() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let content = b"0123456789";
            let (server, _world) = fake::start(&[("huge.bin", 1 << 50, content)]).await;
            assert_eq!(server.size("huge.bin").await.unwrap(), 1 << 50);
            println!("reading 10 bytes declared as 2^50");
            let r = server.read("huge.bin").await;
            println!("read: {:?}", r.as_ref().map(|d| d.len()));
            assert_eq!(r.map(|d| d.len()).map_err(|e| e.0), Err(crate::model_limit::MEMORY));
        });
    }

    /// Audit 2.17 (b): the same with 256 MiB declared, which the list of the pieces survives: the
    /// 10 bytes came back in a buffer that reserved the whole declared size
    /// (`Vec::with_capacity(len)`). More than 64 MiB reserved before a byte arrives is too much.
    /// (With 1 GiB declared and 3 GB of address space allowed, the reservation itself failed and
    /// closed the test: "memory allocation of 1073741824 bytes failed".)
    #[test]
    fn audit_2_17_capacity_as_declared() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let content = b"0123456789";
            let (server, _world) = fake::start(&[("large.bin", 256 << 20, content)]).await;
            let data = server.read("large.bin").await.unwrap();
            println!("read {} bytes, capacity reserved {} bytes", data.len(), data.capacity());
            assert_eq!(data, content);
            assert!(data.capacity() <= 64 << 20, "{} bytes reserved for {} read", data.capacity(), data.len());
        });
    }

    /// Audit 2.17 (c): a range that ends beyond the largest offset (`offset + len` overflows)
    /// must give an error or what is there (nothing), not a panic. The offsets of a range come
    /// from the file itself (the atoms of an MP4, `video_read.rs`).
    #[test]
    fn audit_2_17_range_overflow() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[("ten.bin", 10, b"0123456789")]).await;
            assert_eq!(server.read_range("ten.bin", 2, 100).await.unwrap(), b"23456789");
            let r = server.read_range("ten.bin", u64::MAX - 4, 10).await;
            println!("range beyond the largest offset: {r:?}");
            assert!(r.is_ok_and(|d| d.is_empty()));
        });
    }

    /// Audit 2.30 (Q30): a file that ends before the size the server listed is said as with FTP,
    /// "The server stopped sending "short.bin" before its end", in the user's language; it reached
    /// the user as "short.bin: file shorter than expected".
    #[test]
    fn a_file_shorter_than_listed_is_said_as_cut() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[("short.bin", 100, b"0123456789")]).await;
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let r = server.send("short.bin", Span { from: 0, size: 100, whole: false }, 1 << 20, &cancel, |_| async { Ok(()) }).await;
            assert_eq!(r, Err((crate::fault::SERVER_CUT, "short.bin\u{1}".to_string())));
        });
    }

    /// A path is within a folder when it is the folder or lies below it, the root holding all.
    #[test]
    fn path_within_folder() {
        assert!(super::within("/a/b", "/a"));
        assert!(super::within("/a/", "/a"));
        assert!(super::within("/a", "/"));
        assert!(super::within("/", "/"));
        assert!(!super::within("/ab", "/a"));
        assert!(!super::within("/a", "/a/b"));
    }

    /// Audit 2.16 (SFTP): a folder with a link to itself (`loop/again` → `loop/`) must be walked
    /// once. `walk` followed the link with `stat` and had no memory of the folders seen, so it went
    /// down `again/again/…` until the server refused the path (Linux: more than 40 links), and a
    /// copy of the folder held the same file once per level. Server: `tests/fake.rs`.
    #[test]
    fn audit_2_16_walk_link_to_itself() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, world) = fake::start(&[]).await;
            let t = std::time::Instant::now();
            let walked = server.walk("loop/", &crate::transfer::Progress::default()).await.unwrap();
            let copies = walked.iter().filter(|(p, _)| p.ends_with("/a.jpg")).count();
            let longest = walked.iter().map(|(p, _)| p.len()).max().unwrap_or(0);
            let listed = world.listed.lock().unwrap().len();
            println!("walk of loop/ in {:.2?}: {} items, a.jpg {copies} times, {listed} folders listed, longest path {longest} characters", t.elapsed(), walked.len());
            assert_eq!(copies, 1, "the only file of the folder found {copies} times");
        });
    }

    /// Q42 (4/12): a paste writes a file under a name it saw free ("Keep both", a new file); an
    /// item that took that name meanwhile stays, and the copy stops with "already exists", as on
    /// this computer (`transfer::claim`). It was emptied and written over. Server: `tests/fake.rs`.
    #[test]
    fn q42_a_name_taken_meanwhile_is_not_written_over() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, world) = fake::start(&[]).await;
            let op = Store::Sftp(server);
            let chunks = || {
                let (tx, rx) = tokio::sync::mpsc::channel(1);
                tx.try_send(Ok(Bytes::from_static(b"pasted"))).unwrap();
                rx
            };
            let r = crate::replace::write_file(&op, "album/a.jpg", 6, chunks(), Some(false)).await;
            assert_eq!(r, Err(("error-exists", "a.jpg".to_string())));
            assert_eq!(*world.written.lock().unwrap(), Default::default(), "album/a.jpg written over");
            assert!(op.exists("album/a.jpg").await, "album/a.jpg gone");
            // A file replaced on purpose (`write_chunks`) is written over on the fake server.
            op.write_chunks("loop/a.jpg", 6, chunks()).await.unwrap();
            assert_eq!(world.written.lock().unwrap().get("/loop/a.jpg").map(Vec::as_slice), Some(&b"pasted"[..]));
        });
    }

    /// 16/12, FTL (seen on FTP): the link to a folder itself chosen and deleted, as the grid shows
    /// it (a folder): the link goes, not what is in the folder it leads to. Server: `tests/fake.rs`
    /// (`move/out` → `loop/`).
    #[test]
    fn ftl_delete_of_a_link_to_a_folder_itself() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let r = server.delete("move/out/").await;
            let mut left: Vec<String> = server.names("loop/").await.unwrap().into_iter().collect();
            left.sort();
            println!("delete of move/out/: {r:?}; loop/ holds {left:?}");
            assert_eq!(left, ["a.jpg", "again"], "where the link leads was touched");
            assert_eq!(r, Ok(()));
            assert!(!server.names("move/").await.unwrap().contains("out"), "the link is still there");
        });
    }

    /// 16/12, FTL (seen on FTP): the link to a folder itself moved to another device (Cut, Paste):
    /// what it leads to is copied, then only the link goes. Server: `tests/fake.rs` (`move/out`
    /// → `loop/`).
    #[test]
    fn ftl_move_of_a_link_to_a_folder_itself() {
        use crate::transfer::{Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-sftp-ftl-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let server = Store::Sftp(server);
            let clip = Clip { op: server.clone(), base: "sftp://test-move/".into(), paths: vec!["move/out/".into()], cut: true, text: String::new() };
            let p = Progress::default();
            let (_, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let mut left: Vec<String> = server.names("loop/").await.unwrap().into_iter().collect();
            left.sort();
            println!("move of move/out/: {r:?}; loop/ holds {left:?}");
            assert_eq!(left, ["a.jpg", "again"], "where the link leads was touched");
            assert_eq!(r, Ok(()));
            assert_eq!(std::fs::read(dir.join("out/a.jpg")).unwrap(), b"not a jpeg");
            assert!(!server.names("move/").await.unwrap().contains("out"), "the link is still there");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// B1 of 18/12: the link to a folder itself chosen and deleted, its `lstat` not answered
    /// (`numb/link` → `loop/`, `tests/fake.rs`). Not told from a folder, it was gone down and what
    /// is in the folder it leads to went. The deletion stops before anything goes.
    #[test]
    fn b1_delete_of_a_link_whose_lstat_fails() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let r = server.delete("numb/link/").await;
            let mut left: Vec<String> = server.names("loop/").await.unwrap().into_iter().collect();
            left.sort();
            println!("delete of numb/link/: {r:?}; loop/ holds {left:?}");
            assert_eq!(left, ["a.jpg", "again"], "where the link leads was touched");
            assert!(r.is_err(), "a link not told from a folder said deleted: {r:?}");
        });
    }

    /// B1 of 18/12: the link to a folder itself moved to another device, its `lstat` not
    /// answered (`numb/link` → `loop/`): what it leads to is copied, then nothing goes from the
    /// server, as it cannot be told a link; the move says so.
    #[test]
    fn b1_move_of_a_link_whose_lstat_fails() {
        use crate::transfer::{Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-sftp-b1-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let server = Store::Sftp(server);
            let clip = Clip { op: server.clone(), base: "sftp://test-move/".into(), paths: vec!["numb/link/".into()], cut: true, text: String::new() };
            let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &Progress::default()).await;
            let mut left: Vec<String> = server.names("loop/").await.unwrap().into_iter().collect();
            left.sort();
            println!("move of numb/link/: {r:?}, gone {gone:?}; loop/ holds {left:?}");
            assert_eq!(left, ["a.jpg", "again"], "where the link leads was touched");
            assert!(gone.is_empty(), "{gone:?}");
            assert!(r.is_err(), "the move said done: {r:?}");
            assert_eq!(std::fs::read(dir.join("link/a.jpg")).unwrap(), b"not a jpeg", "the copy");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// B1C of 19/12: a folder moved to another device (`flaky/`, holding `link`, a link to
    /// `loop/`, which the walk follows), whose real path the server answers no more at the end.
    /// The links followed were not told: what is in `loop/` went with the originals. Nothing goes
    /// from the server, and the move says the error.
    #[test]
    fn b1c_move_of_a_folder_whose_real_path_fails() {
        use crate::transfer::{Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-sftp-b1c-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let server = Store::Sftp(server);
            let clip = Clip { op: server.clone(), base: "sftp://test-move/".into(), paths: vec!["flaky/".into()], cut: true, text: String::new() };
            let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &Progress::default()).await;
            let mut left: Vec<String> = server.names("loop/").await.unwrap().into_iter().collect();
            left.sort();
            let own: Vec<String> = server.names("flaky/").await.unwrap().into_iter().collect();
            println!("move of flaky/: {r:?}, gone {gone:?}; loop/ holds {left:?}, flaky/ {own:?}");
            assert_eq!(left, ["a.jpg", "again"], "where the link leads was touched");
            assert!(own.contains(&"a.jpg".to_string()), "an original went: {own:?}");
            assert!(gone.is_empty(), "{gone:?}");
            assert!(r.is_err(), "the move said done: {r:?}");
            assert_eq!(std::fs::read(dir.join("flaky/a.jpg")).unwrap(), b"not a jpeg", "the copy");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FCU, 19/12, as on FTP (`ftp.rs`, `fcu_ftp_folder_merged_into_a_folder_with_a_link_to_itself`):
    /// `f1-from/album/` cut and merged (Replace) into `f1-to/`, whose `album` holds `2024`, a link
    /// to `f1-from/album/2024/`. The move stops before anything is written or deleted.
    #[test]
    fn fcu_sftp_folder_merged_into_a_folder_with_a_link_to_itself() {
        use crate::transfer::{Choice, Clip, Progress, run};
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, world) = fake::start(&[]).await;
            let server = Store::Sftp(server);
            let clip = Clip { op: server.clone(), base: "sftp://test-fcu/".into(), paths: vec!["f1-from/album/".into()], cut: true, text: String::new() };
            let replace = std::collections::HashMap::from([("f1-from/album/".to_string(), Choice::Replace)]);
            let (gone, r) = run(&clip, &server, "sftp://test-fcu/", "f1-to/", &replace, &Progress::default()).await;
            let left: Vec<String> = server.names("f1-from/album/2024/").await.unwrap().into_iter().collect();
            println!("move of f1-from/album/: {r:?}, gone {gone:?}; 2024 holds {left:?}");
            assert_eq!(left, ["x.jpg"], "x.jpg is gone");
            assert!(world.written.lock().unwrap().is_empty(), "written over itself");
            assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
            assert!(gone.is_empty(), "{gone:?}");
        });
    }

    /// 16/12, FTL (seen on FTP): Duplicates with the subfolders: one file reached by two paths
    /// (`move/a.jpg` and `move/keep/back/a.jpg`, `back` a link to `move/`) is one file, not a copy.
    /// Server: `tests/fake.rs`.
    #[test]
    fn ftl_duplicates_one_file_through_a_link() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let groups = crate::duplicates::find(&Store::Sftp(server), "move/", true, &Default::default()).await.unwrap();
            let paths: Vec<Vec<String>> = groups.iter().map(|g| g.files.iter().map(|f| f.path.clone()).collect()).collect();
            println!("groups: {paths:?}");
            assert!(!paths.iter().flatten().any(|p| p.starts_with("move/keep/back/")), "a file through the link given as a copy: {paths:?}");
        });
    }

    /// D17 (16/12): Save as… under a name free in a listing read before, taken since by another
    /// computer (`album/a.jpg`): it stays, the new file is tried under the first name free then.
    /// The fake server makes no new files: that one is refused as "not found".
    #[test]
    fn d17_save_as_onto_a_name_taken_since_goes_beside() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, world) = fake::start(&[]).await;
            let op = Store::Sftp(server);
            let written = crate::replace::write_beside(&op, "album/a.jpg", b"ours".to_vec()).await;
            assert_eq!(written, Err(("error-not-found", "album/a (2).jpg".to_string())));
            assert_eq!(*world.written.lock().unwrap(), Default::default(), "album/a.jpg written over");
        });
    }

    /// A link to a folder already walked, left out, is counted for the end of the copy (#183).
    /// Server: `tests/fake.rs` (`loop/again` → `loop/`).
    #[test]
    fn walk_counts_links_left_out() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _) = fake::start(&[]).await;
            let p = crate::transfer::Progress::default();
            let walked = server.walk("loop/", &p).await.unwrap();
            assert_eq!(walked.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), ["loop/a.jpg"]);
            assert_eq!(*p.links_skipped.lock().unwrap(), ["loop/again"]);
        });
    }

    /// A move of a folder with links to folders left out (#183): only what was copied goes from
    /// the server; the links stay where they were, with the folders that hold them, and the
    /// folder is not gone. Server: `tests/fake.rs`: `move/keep/back` → `move/` is left out;
    /// `move/out` → `loop/` leads outside, so it is copied and, as before, only the link goes
    /// (`loop/again` inside it is left out, and stays).
    #[test]
    fn move_keeps_links_left_out() {
        use crate::transfer::{Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-sftp-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dest")).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let server = Store::Sftp(server);
            let clip = Clip { op: server.clone(), base: "sftp://test-move/".into(), paths: vec!["move/".into()], cut: true, text: String::new() };
            let p = Progress::default();
            let (gone, r) = run(&clip, &local, "test-local://", "dest/", &std::collections::HashMap::new(), &p).await;
            r.clone().unwrap();
            assert!(gone.is_empty(), "the folder that holds the links is not gone: {gone:?}");
            let mut left = p.links_skipped.lock().unwrap().clone();
            left.sort();
            assert_eq!(left, ["move/keep/back", "move/out/again"]);
            assert_eq!(crate::transfer::links_to_say(&r, &p).map(|l| l.len()), Some(2));
            assert_eq!(std::fs::read(dir.join("dest/move/a.jpg")).unwrap(), b"not a jpeg");
            assert_eq!(std::fs::read(dir.join("dest/move/sub/b.jpg")).unwrap(), b"not a jpeg");
            assert_eq!(std::fs::read(dir.join("dest/move/out/a.jpg")).unwrap(), b"not a jpeg");
            assert!(dir.join("dest/move/keep").is_dir());
            let names = |d: &'static str| async { server.names(d).await.unwrap().into_iter().collect::<std::collections::BTreeSet<_>>() };
            assert_eq!(names("move/").await, ["keep"].map(String::from).into());
            assert_eq!(names("move/keep/").await, ["back"].map(String::from).into());
            assert_eq!(names("loop/").await, ["a.jpg", "again"].map(String::from).into(), "where a link leads is not touched");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Audit 2.3 on SFTP: a name a server lists with a path in it (`album/../victim.txt`), in a
    /// folder pasted over one of the same name, is left out instead of written outside the folder
    /// over a file of the computer; the rest is copied, the copy ends with a message naming it, and a move
    /// keeps the folder on the server. Server: `tests/fake.rs`.
    #[test]
    fn audit_2_3_names_checked() {
        use crate::transfer::{Choice, Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-sftp-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Pictures/album")).unwrap();
        std::fs::write(dir.join("Pictures/album/a.jpg"), b"the computer's a.jpg").unwrap();
        std::fs::write(dir.join("Pictures/victim.txt"), b"the computer's file").unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let choices = std::collections::HashMap::from([("album/".to_string(), Choice::Replace)]);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (server, _world) = fake::start(&[]).await;
            let server = Store::Sftp(server);
            for cut in [false, true] {
                let clip = Clip { op: server.clone(), base: "sftp://test-names/".into(), paths: vec!["album/".into()], cut, text: String::new() };
                let p = Progress::default();
                let (gone, r) = run(&clip, &local, "test-local://", "Pictures/", &choices, &p).await;
                assert_eq!(std::fs::read(dir.join("Pictures/victim.txt")).unwrap(), b"the computer's file", "a file outside the folder pasted was written over");
                assert_eq!((r, p.refused.lock().unwrap().clone()), (Ok(()), vec!["album/../victim.txt".to_string()]), "cut: {cut}");
                assert_eq!(std::fs::read(dir.join("Pictures/album/a.jpg")).unwrap(), b"not a jpeg", "the rest is copied");
                assert!(gone.is_empty(), "a folder with an item left out stays: {gone:?}");
                let names = server.names("album/").await.unwrap().into_iter().collect::<std::collections::BTreeSet<_>>();
                assert_eq!(names, ["../victim.txt", "a.jpg"].map(String::from).into());
            }
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
