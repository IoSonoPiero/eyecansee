//! FTP and FTPS servers with `suppaftp` (tokio, TLS in `ftp/tls.rs`): up to `POOL` connections per server, each with one
//! transfer at a time, kept open between requests. Passive mode, with the data connection to the
//! address of the control connection (`set_passive_nat_workaround`), as curl and FileZilla do: a
//! server behind NAT or a VPN often announces an address that cannot be reached (a NAS reached
//! through a VPN said 127.0.0.1).
//!
//! Paths as for the other sources, relative to the server's "/" (folders end in "/").

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bytes::Bytes;
use suppaftp::tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream};
use suppaftp::types::FileType;
use suppaftp::{FtpError, Mode, Status};
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::source::grown::{Span, grew};
use crate::source::{Error, Listing, NOT_FOUND, SILENT};

mod data;
mod listing;
mod spaces;
pub(crate) mod stopped;
mod tls;
use data::{Data, abort, close_data, not_whole, open_data, resync, send_chunks};
#[cfg(test)]
use data::{epsv_port, pasv_port};
use listing::{Dots, Item};
pub use tls::{Unknown, forget, pending, trust, unknown};
#[cfg(test)]
pub use tls::changed;

/// Connections per server: the thumbnails are read four at a time, as on SFTP.
pub const POOL: usize = 4;

/// A server that does not answer for this long is given up: a command or a listing as a whole, a
/// transfer when no byte moves (a server that never sent the data of an FTPS listing kept the app
/// waiting for good).
const WAIT: Duration = Duration::from_secs(30);

fn timed_out() -> FtpError {
    FtpError::ConnectionError(std::io::Error::new(std::io::ErrorKind::TimedOut, "the server does not answer"))
}

/// `f` within `WAIT`.
async fn waited<T>(f: impl std::future::Future<Output = Result<T, FtpError>>) -> Result<T, FtpError> {
    tokio::time::timeout(WAIT, f).await.unwrap_or_else(|_| Err(timed_out()))
}

/// Up to `limit` bytes, until the end; a pause longer than `WAIT` is an error.
async fn read_up_to(r: &mut (impl AsyncRead + Unpin), limit: u64) -> Result<Vec<u8>, FtpError> {
    let mut data = Vec::new();
    let mut buf = vec![0; 256 << 10];
    while (data.len() as u64) < limit {
        let want = buf.len().min((limit - data.len() as u64) as usize);
        let n = waited(async { r.read(&mut buf[..want]).await.map_err(FtpError::ConnectionError) }).await?;
        if n == 0 {
            break;
        }
        crate::place_watch::arrived(n as u64);
        data.extend_from_slice(&buf[..n]);
    }
    Ok(data)
}

type Stream = AsyncRustlsFtpStream;

/// Where to connect, as the address and the saved server give it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Target {
    pub host: String,
    pub port: u16,
    /// "" = anonymous.
    pub user: String,
    pub password: String,
    /// FTPS: TLS on the control and data connections (explicit, AUTH TLS).
    pub secure: bool,
}

pub struct Server {
    target: Target,
    idle: Mutex<Vec<Stream>>,
    permits: tokio::sync::Semaphore,
    /// FTPS: the TLS shared by the control and data connections.
    tls: Option<tokio_rustls::TlsConnector>,
    /// Whether a rename onto a file replaces it here (`UNKNOWN`, `REPLACES`, `REFUSES`): learnt
    /// at the first try (`rename_over`).
    over: AtomicU8,
    /// The server answered MLST "not implemented" (`unique`): not asked again.
    no_mlst: AtomicBool,
    /// The links the listings showed, to folders and to files (`is_known_link`).
    links: Mutex<HashSet<String>>,
    /// The dates in the last folders listed (`listed_date`).
    dates: Mutex<stamp::Dates>,
    /// Its greeting names a server whose LIST writes every link as one (`tree::lists_links`).
    lists_links: AtomicBool,
    /// It takes ".." off a path as text (`asked.rs`), once known.
    up_by_text: std::sync::OnceLock<bool>,
}

const UNKNOWN: u8 = 0;
const REPLACES: u8 = 1;
const REFUSES: u8 = 2;

/// A rename of `from` over a file (issue #92): `attempt` renames and gives `Some(status)` when
/// the server answers with a refusal. `None`: renaming over a file is refused here, known from
/// `over` (then not tried again) or from this answer; nothing has changed and the caller does
/// it another way. Learnt at the first answer: a server that has replaced once is not marked as
/// refusing by a later refusal with another cause.
async fn over<F: std::future::Future<Output = Result<Option<Status>, Error>>>(over: &AtomicU8, from: &str, attempt: impl FnOnce() -> F) -> Option<Result<(), Error>> {
    if over.load(Ordering::Relaxed) == REFUSES {
        return None;
    }
    match attempt().await {
        Ok(None) => {
            over.store(REPLACES, Ordering::Relaxed);
            Some(Ok(()))
        }
        Ok(Some(status)) => {
            if over.compare_exchange(UNKNOWN, REFUSES, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                log!("ftp: renaming {from:?} over a file refused ({status:?}): moving the file aside from now on");
            }
            None
        }
        Err(e) => Some(Err(e)),
    }
}

/// A connection taken from the pool; `ok` false: not given back (broken, or a transfer left in
/// an unknown state).
struct Conn {
    s: Stream,
    ok: bool,
}

/// Servers in use: the clipboard can keep the source of a copy, which then shares the connections.
static SERVERS: Mutex<Vec<Weak<Server>>> = Mutex::new(Vec::new());

/// Absolute path on the server.
fn abs(path: &str) -> String {
    format!("/{}", path.trim_end_matches('/'))
}

/// A server that stopped answering (`timed_out`, or the system's own time-out) is said as one, with
/// its `label`, as when it does not answer the connection (`Server::connect`).
fn silent(e: &FtpError) -> bool {
    matches!(e, FtpError::ConnectionError(io) if io.kind() == std::io::ErrorKind::TimedOut)
}

fn error(e: FtpError, path: &str, label: &str) -> Error {
    match &e {
        _ if silent(&e) => (SILENT, label.to_string()),
        FtpError::ConnectionError(io) if io.get_ref().is_some_and(|e| e.is::<Lost>()) => (crate::fault::TRANSFER_LOST, format!("{}\u{1}", crate::source::name(path))),
        FtpError::ConnectionError(io) if io.kind() == std::io::ErrorKind::FileTooLarge => ("error-ftp-listing-too-big", path.to_string()),
        FtpError::UnexpectedResponse(r) if r.status == Status::NotLoggedIn => ("error-login", path.to_string()),
        FtpError::UnexpectedResponse(r) if r.status == Status::FileUnavailable => {
            let body = String::from_utf8_lossy(&r.body).to_lowercase();
            if body.contains("permission") || body.contains("denied") {
                ("error-permission", path.to_string())
            } else {
                (NOT_FOUND, path.to_string())
            }
        }
        _ => ("error-detail", format!("{path}: {e}")),
    }
}

/// The most a folder's listing may hold: a hostile server could send one without an end, and it
/// was read whole (audit 27/11 S.10). A line of LIST is about 70 bytes: some 900,000 items.
pub(crate) const LISTING_MAX: u64 = 64 << 20;

/// The most a file read whole may bring (`Server::read`): the size the server gave plus a margin
/// of 1/16 of it, at least 1 MiB, for a file that grew a little between SIZE and RETR. Without a
/// size (refused, or `u32::MAX`, which says it is not known, as for a phone: audit F.11), half of
/// the memory `ram`, the line past which EyeCanSee reads no file whole (`meta_read`).
fn read_limit(size: Option<u64>, ram: u64) -> u64 {
    match known(size) {
        Some(size) => size.saturating_add((size / 16).max(1 << 20)),
        None => ram / 2,
    }
}

/// A file read whole whose size, as its server gives it, is over the whole memory `ram`: refused
/// before a byte of it is read, as no computer could hold it (audit 6/12 T.3: a hostile server
/// could say 2^50 bytes and send without an end). Under it the size is trusted as before: a file
/// over half of the memory opened anyway comes whole (`read_limit`). Said as a file that would
/// take too much memory to open (`model_limit::MEMORY`, said without its detail); FTP and SFTP.
pub(crate) fn over_memory(path: &str, size: u64, ram: u64) -> Option<Error> {
    (size > ram).then(|| {
        log!("{path:?}: {size} bytes said by the server, over the memory ({ram} bytes): not read");
        (crate::model_limit::MEMORY, format!("{path}: {size} bytes"))
    })
}

/// A size SIZE gave, unless it is `u32::MAX`, which says it is not known (audit F.11).
fn known(size: Option<u64>) -> Option<u64> {
    size.filter(|s| *s != u64::from(u32::MAX))
}

/// The connection is gone (closed by the server after its idle timeout, network down).
fn broken(e: &FtpError) -> bool {
    matches!(e, FtpError::ConnectionError(_) | FtpError::BadResponse)
        || matches!(e, FtpError::UnexpectedResponse(r) if r.status == Status::NotAvailable)
}

/// The servers in use at this host, port and user.
fn at(host: &str, port: u16, user: &str) -> Vec<Arc<Server>> {
    let servers = SERVERS.lock().unwrap();
    let same = |s: &Arc<Server>| s.target.host.eq_ignore_ascii_case(host) && s.target.port == port && s.target.user == user;
    servers.iter().filter_map(Weak::upgrade).filter(same).collect()
}

/// Whether a connection to this server is open.
pub fn connected(host: &str, port: u16, user: &str) -> bool {
    at(host, port, user).iter().any(|s| !s.idle.lock().unwrap().is_empty() || s.permits.available_permits() < POOL)
}

/// Closes the idle connections to this server ("Close connection"); a later request opens a new one.
pub async fn disconnect(host: String, port: u16, user: String) {
    for s in at(&host, port, &user) {
        let idle: Vec<Stream> = std::mem::take(&mut *s.idle.lock().unwrap());
        for mut c in idle {
            let _ = c.quit().await;
        }
        log!("ftp: disconnected from {host}");
    }
}

/// The connection of a transfer lost once its data had started moving (`once`), said with the
/// file's name (`fault::TRANSFER_LOST`).
#[derive(Debug)]
struct Lost;

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("connection lost during the transfer")
    }
}

impl std::error::Error for Lost {}

/// A transfer whose data has started moving cannot be tried again on a new connection: the
/// chunks already sent are gone, and the file would end up short.
fn once(began: &AtomicBool) -> Result<(), FtpError> {
    match began.swap(true, Ordering::Relaxed) {
        true => Err(FtpError::ConnectionError(std::io::Error::other(Lost))),
        false => Ok(()),
    }
}

/// A file whose data ended before its size (`Server::send`): the server's answer to the transfer
/// says why, after a data connection closed early. A Storage Box (SFTPGo) reading a link to a
/// folder sends nothing, then "550 … is a directory"; the bar said "Connection error: early eof"
/// (L17 of 2026-11-21). The error said plainly (`fault::SERVER_CUT`), with the server's answer as
/// the detail; whether the connection can still be used.
async fn cut_short(s: &mut Stream, data: Data, path: &str) -> (Error, bool) {
    drop(data);
    let answer = waited(s.read_response_in(&[Status::ClosingDataConnection, Status::RequestedFileActionOk])).await;
    log!("ftp: {path:?} ended before its size; the server then said {answer:?}");
    let (detail, ok) = match answer {
        Err(FtpError::UnexpectedResponse(r)) => (String::from_utf8_lossy(&r.body).trim().to_string(), r.status != Status::NotAvailable),
        // "Transfer complete": the file is shorter than listed.
        Ok(r) => (String::from_utf8_lossy(&r.body).trim().to_string(), true),
        Err(e) => (e.to_string(), false),
    };
    ((crate::fault::SERVER_CUT, format!("{}\u{1}{detail}", crate::source::name(path))), ok)
}

/// After an operation on a pooled connection (`fresh`: opened for it; `ok`: the operation found
/// nothing wrong with it), with its error if it failed: whether the connection still works (it
/// goes back to the pool) and whether the operation is tried again, once, on a new connection:
/// an idle one that turned out closed by the server meanwhile (`with!`). An answer of the server
/// (a file not there) leaves the connection working and is the result.
fn after(fresh: bool, ok: bool, error: Option<&FtpError>) -> (bool, bool) {
    let Some(e) = error else { return (ok, false) };
    let ok = ok && !broken(e);
    (ok, !fresh && !ok)
}

/// `$op`, an expression using the pooled connection `$c` (`&mut Conn`) and giving a
/// `Result<_, FtpError>`, as `Result<_, Error>`. An idle connection the server has closed in the
/// meantime is replaced once by a new one. A macro, not an async closure: those futures are not
/// `Send` for the tasks that run them.
macro_rules! with {
    // Commands and listings: the whole operation within `WAIT`.
    ($server:expr, $path:expr, |$c:ident| $op:expr) => {
        with!($server, $path, transfer |$c| waited(async { $op }).await)
    };
    // Transfers: as long as they take; their reads and writes have `WAIT` each.
    ($server:expr, $path:expr, transfer |$c:ident| $op:expr) => {{
        let server: &Server = $server;
        let _permit = server.permits.acquire().await.map_err(|e| ("error-detail", e.to_string()))?;
        loop {
            let idle = server.idle.lock().unwrap().pop();
            let fresh = idle.is_none();
            let s = match idle {
                Some(s) => s,
                None => server.connect().await?,
            };
            let mut conn = Conn { s, ok: true };
            let r = {
                let $c: &mut Conn = &mut conn;
                $op
            };
            let (ok, again) = after(fresh, conn.ok, r.as_ref().err());
            conn.ok = ok;
            if again {
                continue;
            }
            if conn.ok {
                server.idle.lock().unwrap().push(conn.s);
            }
            break r.map_err(|e| error(e, $path, &server.label()));
        }
    }};
}

// After `with!`, which they use.
mod asked;
mod lost;
mod stamp;
mod tree;
pub(crate) use tree::FileTold;

impl Server {
    /// The server already in use for this address, or a new one (connected at the first request).
    pub fn shared(target: Target) -> Arc<Server> {
        let mut servers = SERVERS.lock().unwrap();
        servers.retain(|s| s.strong_count() > 0);
        if let Some(s) = servers.iter().filter_map(Weak::upgrade).find(|s| s.target == target) {
            return s;
        }
        let key = format!("{}:{}", target.host, target.port);
        let tls = target.secure.then(|| tls::connector(&target.host, &key));
        let s = Arc::new(Server { target, idle: Mutex::new(Vec::new()), permits: tokio::sync::Semaphore::new(POOL), tls, over: AtomicU8::new(UNKNOWN), no_mlst: AtomicBool::new(false), links: Mutex::default(), dates: Mutex::default(), lists_links: AtomicBool::new(false), up_by_text: Default::default() });
        servers.push(Arc::downgrade(&s));
        s
    }

    /// Which server this is, whatever its password, for as long as the app runs.
    pub(crate) fn place(&self) -> String {
        let t = &self.target;
        format!("ftp{} {}@{}:{}", if t.secure { "s" } else { "" }, t.user, t.host, t.port)
    }

    fn label(&self) -> String {
        let t = &self.target;
        if t.port == 21 { t.host.clone() } else { format!("{}:{}", t.host, t.port) }
    }

    /// A new connection, logged in, binary transfers, passive mode to the server's own address.
    async fn connect(&self) -> Result<Stream, Error> {
        let t = &self.target;
        let label = self.label();
        let started = std::time::Instant::now();
        let connecting = Stream::connect(format!("{}:{}", t.host, t.port));
        let mut s = match tokio::time::timeout(Duration::from_secs(20), connecting).await {
            Err(_) => return Err((SILENT, label)),
            Ok(Err(e)) => return Err(("error-detail", format!("{label}: {e}"))),
            Ok(Ok(s)) => s,
        };
        self.lists_links.store(tree::lists_links(s.get_welcome_msg().unwrap_or_default()), Ordering::Relaxed);
        // EPSV in IPv6, where PASV cannot work (a Storage Box answers it with 421); PASV in IPv4,
        // where old servers may lack EPSV.
        if s.get_ref().await.peer_addr().inspect(|a| crate::save_dialogs::saving::reached(&t.host, a.ip())).is_ok_and(|a| a.is_ipv6()) {
            s.set_mode(Mode::ExtendedPassive);
        } else {
            s.set_mode(Mode::Passive);
            s.set_passive_nat_workaround(true);
        }
        if let Some(tls) = &self.tls {
            let key = format!("{}:{}", t.host, t.port);
            s = waited(s.into_secure(AsyncRustlsConnector::from(tls.clone()), &t.host)).await.map_err(|e| match tls::waiting(&key) {
                true => ("error-cert-unknown", label.clone()),
                false if silent(&e) => (SILENT, label.clone()),
                false => ("error-detail", format!("{label}: {e}")),
            })?;
        }
        let (user, password) = if t.user.is_empty() { ("anonymous", "anonymous@") } else { (t.user.as_str(), t.password.as_str()) };
        waited(s.login(user, password)).await.map_err(|e| match e {
            FtpError::UnexpectedResponse(r) if r.status == Status::NotLoggedIn => ("error-login", format!("{user}@{label}")),
            e if silent(&e) => (SILENT, label.clone()),
            e => ("error-detail", format!("{label}: {e}")),
        })?;
        waited(s.transfer_type(FileType::Binary)).await.map_err(|e| error(e, &label, &label))?;
        // The time on a line of its own: the first connection comes before the names may be written (`address_log`).
        log!("ftp {label}: connected as {user}");
        log!(told: "ftp: connected in {:.2} s", started.elapsed().as_secs_f64());
        Ok(s)
    }

    /// `open_data` with this server's TLS.
    async fn data(&self, s: &mut Stream, cmd: String, offset: u64) -> Result<Data, FtpError> {
        open_data(s, self.tls.as_ref(), &self.target.host, cmd, offset, &AtomicBool::new(false)).await
    }

    /// The folder the server starts in (usually the user's home), as a source path.
    pub async fn home(&self) -> Result<String, Error> {
        let home = with!(self, "", |c| c.s.pwd().await)?;
        let home = home.trim_matches('/');
        Ok(if home.is_empty() { String::new() } else { format!("{home}/") })
    }

    /// The text of a listing of `dir`: `cmd` is MLSD or LIST. Past `LISTING_MAX` the reading
    /// stops, and the connection, left in the middle of the transfer, is not used again. As a
    /// transfer, each step within `WAIT`, not the whole: a long listing that goes on arriving is
    /// waited for (audit 15/12 T.1).
    async fn listing(&self, s: &mut Stream, cmd: &str, dir: &str) -> Result<String, FtpError> {
        let mut d = waited(self.data(s, format!("{cmd} {}", abs(dir)), 0)).await?;
        let bytes = read_up_to(&mut d, LISTING_MAX + 1).await?;
        if bytes.len() as u64 > LISTING_MAX {
            return Err(FtpError::ConnectionError(std::io::Error::new(std::io::ErrorKind::FileTooLarge, "listing larger than 64 MiB")));
        }
        waited(close_data(s, d, false)).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Everything in a folder but "." and "..": MLSD where the server has it (exact times),
    /// otherwise LIST. A small file of MLSD may be a link: then one LIST of the folder tells the
    /// links (`listing::mark_links`), never a request for each item.
    async fn entries(&self, dir: &str) -> Result<Vec<Item>, Error> {
        self.entries_for(dir, false).await.map(|(items, _)| items)
    }

    /// `entries` for going down the folders (`walk`, `delete_but`): a folder of MLSD may be a
    /// link too (pyftpdlib, ProFTPD with `ShowSymlinks off`, Pure-FTPd with `-b` follow it), so
    /// one LIST tells the links among the folders as well (audit 27/11 DS7: the deletion went
    /// down such a link and deleted what is in the folder it leads to). If that LIST fails, so
    /// does this (audit 6/12 T.2); `entries` goes on with MLSD. With the `unique` of the folder
    /// and of the one above it, where MLSD gives them (`listing::Dots`, `tree.rs`).
    async fn entries_below(&self, dir: &str) -> Result<(Vec<Item>, Dots), Error> {
        self.entries_for(dir, true).await
    }

    /// `entries`; `folders`: a folder of MLSD may be a link (`entries_below`).
    async fn entries_for(&self, dir: &str, folders: bool) -> Result<(Vec<Item>, Dots), Error> {
        let (text, mlsd) = with!(self, dir, transfer |c| async {
            match self.listing(&mut c.s, "MLSD", dir).await {
                Ok(text) => Ok((text, true)),
                Err(FtpError::UnexpectedResponse(r)) if matches!(r.status, Status::NotImplemented | Status::BadCommand | Status::BadArguments) => {
                    Ok((self.listing(&mut c.s, "LIST", dir).await?, false))
                }
                Err(e) => Err(e),
            }
        }
        .await)?;
        let mut items = if mlsd { listing::items(&text, true) } else { self.read_list(dir, &text).await? };
        let dots = if mlsd { listing::dots(&text) } else { Dots::default() };
        if mlsd && listing::may_hide_links(&items, folders) {
            match with!(self, dir, transfer |c| self.listing(&mut c.s, "LIST", dir).await) {
                Ok(list) => listing::mark_links(&mut items, &list, folders),
                Err(e) => {
                    log!("ftp: LIST of {dir:?} for the links failed: {e:?}");
                    // Going down the folders, one could be a link: never gone down unknown (audit
                    // 6/12 T.2, a deletion emptied the folder it leads to).
                    if folders {
                        return Err(e);
                    }
                }
            }
        }
        Ok((items, dots))
    }

    /// Is this entry a folder? A symlink is followed.
    async fn entry_is_dir(&self, path: &str, f: &Item) -> bool {
        if f.link { self.is_dir(path).await } else { f.dir }
    }

    /// The size of a file listed: of a link to a file the size of the file, asked (SIZE), not
    /// the length of the path the link holds, which the listing gives (a copy would be cut short).
    async fn file_size(&self, path: &str, f: &Item) -> u64 {
        if !f.link {
            return f.size;
        }
        self.size(path).await.unwrap_or_else(|e| {
            log!("ftp: size of the link {path:?} not known: {e:?}");
            f.size
        })
    }

    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        let (mut listing, mut links) = (Listing::default(), Vec::new());
        let items = self.entries(dir).await?;
        self.saw_dates(dir, &items);
        for f in items {
            let at = format!("{dir}{}", f.name);
            let is_dir = self.entry_is_dir(&at, &f).await;
            let size = if is_dir { f.size } else { self.file_size(&at, &f).await };
            let path = format!("{at}{}", if is_dir { "/" } else { "" });
            let modified = f.seconds().map(|s| s.to_string()).unwrap_or_default();
            if f.link {
                links.push(path.clone());
            }
            listing.add(path, &f.name, is_dir, size, modified, true);
        }
        self.saw_links(dir, links);
        listing.sort();
        Ok(listing)
    }

    /// The links the listing of `dir` showed, in place of those it showed before.
    fn saw_links(&self, dir: &str, links: Vec<String>) {
        let mut known = self.links.lock().unwrap();
        known.retain(|l| l.strip_prefix(dir).is_none_or(|name| name.trim_end_matches('/').contains('/')));
        known.extend(links);
    }

    /// Whether the folder or file `path` is a link, as the last listing of its folder showed:
    /// Duplicates does not go down it (16/12, FTL), as `walk` does not, nor takes a link to a file
    /// for a copy of it (23/12, FTPDUP).
    pub fn is_known_link(&self, path: &str) -> bool {
        self.links.lock().unwrap().contains(path)
    }

    /// The `unique` fact of MLST for `path`: the same for a file or folder whatever path it is
    /// reached by, through a link too (ProFTPD: its device and inode, 16/12, FTL). `None` where the
    /// server has no MLST (vsftpd) or does not give it.
    pub async fn unique(&self, path: &str) -> Option<String> {
        if self.no_mlst.load(Ordering::Relaxed) {
            return None;
        }
        listing::unique(&self.mlst(path).await.ok().flatten()?)
    }

    /// The line of facts MLST gives for `path`; `None` where it is refused.
    async fn mlst(&self, path: &str) -> Result<Option<String>, Error> {
        with!(self, path, |c| match c.s.mlst(Some(&abs(path))).await {
            Ok(line) => Ok(Some(line)),
            Err(FtpError::UnexpectedResponse(r)) if matches!(r.status, Status::NotImplemented | Status::BadCommand) => {
                self.no_mlst.store(true, Ordering::Relaxed);
                Ok(None)
            }
            Err(FtpError::UnexpectedResponse(_)) => Ok(None),
            Err(e) => Err(e),
        })
    }

    pub async fn names(&self, dir: &str) -> Result<HashSet<String>, Error> {
        let items = self.entries(dir).await?;
        self.saw_dates(dir, &items);
        Ok(items.into_iter().map(|f| f.name).collect())
    }

    /// `names`, each with whether it is a folder (`Store::entries`); a link is followed.
    pub async fn kinds(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        let mut kinds = Vec::new();
        for f in self.entries(dir).await? {
            let folder = self.entry_is_dir(&format!("{dir}{}", f.name), &f).await;
            kinds.push((f.name, folder));
        }
        Ok(kinds)
    }

    pub async fn size(&self, path: &str) -> Result<u64, Error> {
        with!(self, path, |c| c.s.size(abs(path)).await).map(|n| n as u64)
    }

    pub async fn is_dir(&self, path: &str) -> bool {
        self.check_dir(path).await.is_ok()
    }

    pub async fn check_dir(&self, dir: &str) -> Result<(), Error> {
        with!(self, dir, |c| c.s.cwd(abs(dir)).await)
    }

    pub async fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.read_within(path, crate::thumb_memory::ram()).await
    }

    /// `read` on a computer with `ram` bytes of memory: up to `read_limit` bytes (audit 27/11
    /// S.10, #183: read to its end, a file without an end filled the memory), nothing of a file
    /// said to be larger than the memory (`over_memory`). The size is asked
    /// (SIZE) on the connection held, one command more per file, as SFTP asks it (`fstat`). Past
    /// the limit the read stops with an error, the connection, left in the middle of the
    /// transfer, is not used again, and the file is not read again on another one.
    async fn read_within(&self, path: &str, ram: u64) -> Result<Vec<u8>, Error> {
        with!(self, path, transfer |c| async {
            let size = match waited(c.s.size(abs(path))).await {
                Ok(n) => Some(n as u64),
                // Refused, or an answer that is no number: not known.
                Err(FtpError::UnexpectedResponse(_) | FtpError::BadResponse) => None,
                Err(e) => return Err(e),
            };
            if let Some(refused) = known(size).and_then(|size| over_memory(path, size, ram)) {
                return Ok(Err(refused));
            }
            let limit = read_limit(size, ram);
            let why = match known(size) {
                Some(size) => (crate::fault::LONGER_THAN_SAID, size),
                None => (crate::fault::OVER_HALF_MEMORY, limit),
            };
            let mut d = waited(self.data(&mut c.s, format!("RETR {}", abs(path)), 0)).await?;
            let data = read_up_to(&mut d, limit.saturating_add(1)).await?;
            if data.len() as u64 > limit {
                log!("ftp: {path:?} {} ({} bytes): not read further", why.0, why.1);
                c.ok = false;
                return Ok(Err((why.0, format!("{}\u{1}{}", crate::source::name(path), why.1))));
            }
            waited(close_data(&mut c.s, d, false)).await?;
            Ok::<_, FtpError>(Ok(data))
        }
        .await)?
    }

    /// `len` bytes from `offset`, fewer at the end of the file. A transfer stopped before the end
    /// is aborted; a connection whose abort fails is not used again.
    pub async fn read_range(&self, path: &str, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        with!(self, path, transfer |c| async {
            let mut d = waited(self.data(&mut c.s, format!("RETR {}", abs(path)), offset)).await?;
            let data = read_up_to(&mut d, len).await?;
            if (data.len() as u64) < len {
                waited(close_data(&mut c.s, d, false)).await?;
            } else if let Err(e) = waited(async { abort(&mut c.s, d).await?; resync(&mut c.s).await }).await {
                log!("ftp: abort after a partial read of {path}: {e}");
                c.ok = false;
            }
            Ok::<_, FtpError>(data)
        }
        .await)
    }

    /// Writes a file from the chunks of a copy, replacing one with the same name; removed if the
    /// chunks end with an error or the transfer fails. An error of the chunks (the source, Cancel)
    /// travels apart from the server's, as in `send`: the connection is not taken for lost, the
    /// upload not tried again on another one, and the reason is the real one (audit 2.8).
    /// `new`: a name the caller saw free; a SIZE answered just before says an item took it
    /// meanwhile, which stays: "already exists" (Q57). Any other answer (550, a server without
    /// SIZE) writes as before; a moment between the two commands stays uncovered.
    /// Removed only if it is ours (ALTFIL): a STOR refused, or never answered, made nothing we know
    /// of, and what is there may be someone else's. Nor after a "550" or a "553" that comes once the
    /// server had said yes, as some do instead of refusing at once, unless the name was seen free.
    pub async fn write_chunks(&self, path: &str, mut chunks: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>, new: bool) -> Result<(), Error> {
        // Without `new` it is a hidden name of ours (`replace::write_here`).
        let free = !new || match self.size(path).await {
            Ok(_) => return Err(("error-exists", crate::source::name(path).to_string())),
            Err(e) => e.0 == NOT_FOUND,
        };
        let source: Mutex<Option<Error>> = Mutex::new(None);
        let (began, accepted, refused) = (AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false));
        let r: Result<(), Error> = (async {
            with!(self, path, transfer |c| async {
                let mut d = waited(open_data(&mut c.s, self.tls.as_ref(), &self.target.host, format!("STOR {}", abs(path)), 0, &accepted)).await?;
                once(&began)?;
                crate::save_stop::opened(path);
                let mut sent = 0;
                if let Some(e) = send_chunks(&mut d, &mut chunks, &mut sent).await? {
                    *source.lock().unwrap() = Some(e);
                    // The transfer ended here, its answer read: the connection stays in step.
                    if let Err(e) = waited(close_data(&mut c.s, d, true)).await {
                        log!("ftp: closing the upload of {path} cut short: {e}");
                        c.ok = false;
                    }
                    return Ok(());
                }
                waited(close_data(&mut c.s, d, true)).await.inspect_err(|e| {
                    let no = matches!(e, FtpError::UnexpectedResponse(r) if [Status::FileUnavailable, Status::BadFilename].contains(&r.status));
                    refused.store(no, Ordering::Relaxed);
                })?;
                *source.lock().unwrap() = not_whole(&mut c.s, path, sent).await?;
                Ok(())
            }
            .await)
        })
        .await;
        let r = match source.into_inner().unwrap() {
            Some(e) => Err(e),
            None => r,
        };
        if let Err(e) = &r {
            if accepted.into_inner() && (free || !refused.into_inner()) {
                let gone = self.delete(path).await;
                log!("ftp: write {path:?} failed ({e:?}), what was written deleted: {gone:?}");
            } else {
                log!("ftp: write {path:?} failed ({e:?}), not seen made here: what is there, if anything, is left");
            }
        }
        r
    }

    /// Creates a folder whose parent exists; nothing if it is already there.
    pub async fn create_dir(&self, dir: &str) -> Result<(), Error> {
        match with!(self, dir, |c| c.s.mkdir(abs(dir)).await) {
            Err(_) if self.is_dir(dir).await => Ok(()),
            r => r,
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

    /// Renames or moves a file or folder on the server itself (RNFR, RNTO); `to` must be free. The
    /// server is asked for `to` itself just before, a file by SIZE, a folder by CWD: many servers
    /// replace a file there with RNTO, and the listings the callers looked at may leave it out
    /// (vsftpd, the names with a dot: #459). "Already exists" then. A server without SIZE renames
    /// as before; one that does not answer is not asked for the rename too.
    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Error> {
        let folder = from.ends_with('/');
        let there = if folder { self.check_dir(to).await } else { self.size(to).await.map(drop) };
        let free = match there {
            Ok(()) => return Err(("error-exists", to.to_string())),
            Err(e) if e.0 == SILENT => return Err(e),
            Err(e) => e.0 == NOT_FOUND,
        };
        let mut tries = 0;
        let r = with!(self, from, |c| {
            tries += 1;
            c.s.rename(abs(from), abs(to)).await
        });
        match r {
            Err((NOT_FOUND, _)) if free && tries > 1 && self.renamed(from, to).await => Ok(()),
            r => r,
        }
    }

    /// Tests: as on a server that refuses to rename over a file (`rename_over`).
    #[cfg(test)]
    pub(crate) fn refuses_over(&self) {
        self.over.store(REFUSES, Ordering::Relaxed);
    }

    /// `from` renamed `to`, replacing the file there, with one RNFR/RNTO (issue #92): many
    /// servers (vsftpd, ProFTPD, a Storage Box) replace it, others refuse and leave both files as
    /// they were. `None` where it is refused (see `over`): the caller moves the file aside first.
    pub async fn rename_over(&self, from: &str, to: &str) -> Option<Result<(), Error>> {
        over(&self.over, from, || async {
            let mut tries = 0;
            let refused = with!(self, from, |c| {
                tries += 1;
                match c.s.rename(abs(from), abs(to)).await {
                    // An answer of the server: refused. 421 is a connection closing, as for `broken`.
                    Err(FtpError::UnexpectedResponse(r)) if r.status != Status::NotAvailable => Ok(Some(r.status)),
                    Err(e) => Err(e),
                    Ok(()) => Ok(None),
                }
            })?;
            self.refused_over(from, refused, tries).await
        })
        .await
    }

    pub async fn exists(&self, path: &str) -> bool {
        let name = crate::source::name(path);
        self.names(&crate::source::parent(path)).await.is_ok_and(|n| n.contains(name))
    }

    /// Reads a span of a file in chunks of `chunk` bytes, handing each to `push`.
    pub async fn send<F, Fut>(&self, path: &str, Span { from, size, whole }: Span, chunk: u64, cancel: &AtomicBool, push: F) -> Result<(), Error>
    where
        F: Fn(Bytes) -> Fut,
        Fut: std::future::Future<Output = Result<(), Error>>,
    {
        // Errors of `push` (the destination) travel apart from the server's.
        let pushed: Mutex<Option<Error>> = Mutex::new(None);
        let began = AtomicBool::new(false);
        let r: Result<(), Error> = (async {
            with!(self, path, transfer |c| async {
                let mut r = waited(self.data(&mut c.s, format!("RETR {}", abs(path)), from)).await?;
                once(&began)?;
                let mut at = from;
                while at < size {
                    let stop = if cancel.load(Ordering::Relaxed) { Some(("error-cancelled", String::new())) } else { None };
                    let mut data = vec![0; chunk.min(size - at) as usize];
                    let read = match stop {
                        None => waited(async { r.read_exact(&mut data).await.map_err(FtpError::ConnectionError) }).await.map(|_| ()),
                        Some(_) => Ok(()),
                    };
                    let failed = match (stop, read) {
                        (Some(e), _) => Some(e),
                        (None, Err(FtpError::ConnectionError(e))) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                            let (e, ok) = cut_short(&mut c.s, r, path).await;
                            *pushed.lock().unwrap() = Some(e);
                            c.ok &= ok;
                            return Ok(());
                        }
                        (None, Err(e)) => Some(error(e, path, &self.label())),
                        (None, Ok(())) => {
                            at += data.len() as u64;
                            push(Bytes::from(data)).await.err()
                        }
                    };
                    if let Some(e) = failed {
                        *pushed.lock().unwrap() = Some(e);
                        if waited(async { abort(&mut c.s, r).await?; resync(&mut c.s).await }).await.is_err() {
                            c.ok = false;
                        }
                        return Ok(());
                    }
                }
                // The server sends to the end of the file: one byte more, it is longer.
                if whole && waited(async { r.read_exact(&mut [0]).await.map_err(FtpError::ConnectionError) }).await.is_ok() {
                    *pushed.lock().unwrap() = Some(grew(path));
                    if waited(async { abort(&mut c.s, r).await?; resync(&mut c.s).await }).await.is_err() {
                        c.ok = false;
                    }
                    return Ok(());
                }
                waited(close_data(&mut c.s, r, false)).await
            }
            .await)
        })
        .await;
        match pushed.into_inner().unwrap() {
            Some(e) => Err(e),
            None => r,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) mod fake;
    mod aborts;
    mod not_ours;
    mod broken_links;
    mod file_links;
    mod files_told;
    mod folders_asked;
    mod hidden_live;
    mod hidden_names;
    mod links_listed;
    mod links_off;
    mod links_told;
    mod lost_answers;
    mod move_told;
    pub(crate) mod names_told;
    mod pool;
    mod proftpd_live;
    mod sent_whole;
    mod size_told;
    mod slow;
    mod spaces;
    mod special_bits;
    mod why_told;

    /// Audit 2.30: a server that stopped answering in the middle of a command or a transfer is
    /// said in the user's language, with the server's name, as one that does not answer the
    /// connection; it showed "a.jpg: Connection error: the server does not answer". Other
    /// errors of the connection keep their detail.
    #[test]
    fn a_server_that_stops_answering_is_said_as_such() {
        use suppaftp::FtpError;
        assert_eq!(super::error(super::timed_out(), "Foto/a.jpg", "nas.lan"), (crate::source::SILENT, "nas.lan".to_string()));
        let os = FtpError::ConnectionError(std::io::Error::from(std::io::ErrorKind::TimedOut));
        assert_eq!(super::error(os, "Foto/a.jpg", "nas.lan:2121"), (crate::source::SILENT, "nas.lan:2121".to_string()));
        let reset = FtpError::ConnectionError(std::io::Error::from(std::io::ErrorKind::ConnectionReset));
        let (id, detail) = super::error(reset, "Foto/a.jpg", "nas.lan");
        assert_eq!((id, detail.starts_with("Foto/a.jpg: ")), ("error-detail", true));
        let said = crate::i18n::I18n::new("it").error(crate::source::SILENT, "nas.lan");
        assert!(said.starts_with("Il server nas.lan non risponde"), "{said}");
    }

    /// Audit 2.30 (Q30): a transfer whose connection was lost once its data had started moving
    /// (`once`) is said in the user's language, with the file's name; it reached the user as
    /// "a.jpg: Connection error: connection lost during the transfer".
    #[test]
    fn a_transfer_lost_midway_is_said_with_its_name() {
        use std::sync::atomic::AtomicBool;
        assert!(super::once(&AtomicBool::new(false)).is_ok());
        let lost = super::once(&AtomicBool::new(true)).unwrap_err();
        assert_eq!(super::error(lost, "Foto/a.jpg", "nas.lan"), ("error-transfer-lost", "a.jpg\u{1}".to_string()));
    }

    #[test]
    fn listed_items() {
        let unix = super::listing::parse("-rw-r--r--    1 me       users     1234 Oct 30 09:10 a b.jpg", false).unwrap();
        assert_eq!((unix.name.as_str(), unix.size, unix.dir), ("a b.jpg", 1234, false));
        let dir = super::listing::parse("drwxr-xr-x    2 me       users     4096 Jan  1  2025 Foto", false).unwrap();
        assert!(dir.dir);
        let mlsd = super::listing::parse("type=file;size=42;modify=20261030091000; x.mp4", true).unwrap();
        assert_eq!((mlsd.name.as_str(), mlsd.size), ("x.mp4", 42));
        assert_eq!(super::abs("Foto/2026/"), "/Foto/2026");
        assert_eq!(super::abs(""), "/");
        assert_eq!(super::pasv_port("Entering Passive Mode (127,0,0,1,217,125)."), Some(55677));
        assert_eq!(super::pasv_port("Entering Passive Mode"), None);
        assert_eq!(super::epsv_port("Entering Extended Passive Mode (|||55677|)"), Some(55677));
        assert_eq!(super::epsv_port("Entering Extended Passive Mode"), None);
    }

    /// Audit 2.19: the six numbers of a PASV answer are bytes; one beyond 255 is a bad answer,
    /// not a port worked out by overflowing (a panic in a debug build).
    #[test]
    fn audit_2_19_pasv_numbers_over_255() {
        for bad in ["(1,2,3,4,300,0)", "(1,2,3,4,0,256)", "(1,2,3,4,255,65535)", "(999,2,3,4,1,1)"] {
            assert_eq!(std::panic::catch_unwind(|| super::pasv_port(bad)).ok(), Some(None), "{bad}");
        }
        assert_eq!(super::pasv_port("227 Entering Passive Mode (10,0,0,2,255,255)"), Some(65535));
        assert_eq!(super::pasv_port("(10,0,0,2,0,21)"), Some(21));
    }

    /// Renaming over a file (issue #92): done where the server replaces; where it refuses, `None`
    /// (the caller moves the original aside) and never tried again on that server; an error of
    /// the connection is an error. A server that replaced once stays so after a refusal.
    #[test]
    fn rename_over_learnt() {
        use super::*;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let tries = std::cell::Cell::new(0);
        let attempt = |answer: Result<Option<Status>, Error>| {
            let tries = &tries;
            move || async move {
                tries.set(tries.get() + 1);
                answer
            }
        };
        // Replaces.
        let memo = AtomicU8::new(UNKNOWN);
        assert_eq!(rt.block_on(over(&memo, "a", attempt(Ok(None)))), Some(Ok(())));
        assert_eq!(memo.load(Ordering::Relaxed), REPLACES);
        assert_eq!(rt.block_on(over(&memo, "a", attempt(Ok(Some(Status::FileUnavailable))))), None);
        assert_eq!(memo.load(Ordering::Relaxed), REPLACES);
        // Refuses: remembered, not tried again.
        let memo = AtomicU8::new(UNKNOWN);
        assert_eq!(rt.block_on(over(&memo, "a", attempt(Ok(Some(Status::BadFilename))))), None);
        assert_eq!(memo.load(Ordering::Relaxed), REFUSES);
        tries.set(0);
        assert_eq!(rt.block_on(over(&memo, "a", attempt(Ok(None)))), None);
        assert_eq!(tries.get(), 0);
        // The connection lost: an error, nothing learnt.
        let memo = AtomicU8::new(UNKNOWN);
        let lost: Error = ("error-detail", "a: connection lost".to_string());
        assert_eq!(rt.block_on(over(&memo, "a", attempt(Err(lost.clone())))), Some(Err(lost)));
        assert_eq!(memo.load(Ordering::Relaxed), UNKNOWN);
    }

    /// Audit S.10 (b) (27/11): the listing of a folder was read whole, whatever its size: a
    /// hostile server that never ends it takes all the memory. Past `LISTING_MAX` the reading
    /// stops, with an error of its own. The server here sends 80 MiB of lines that are no item.
    #[test]
    fn an_endless_listing_is_stopped() {
        let (target, _) = fake::start();
        let r = tokio::runtime::Runtime::new().unwrap().block_on(super::Server::shared(target).names("endless/"));
        let said = r.as_ref().map(|names| names.len()).map_err(|e| e.0);
        assert_eq!(said, Err("error-ftp-listing-too-big"), "the listing read whole");
    }

    /// Audit 2.16 (FTP): a folder with a link to itself (`loop/again` → `loop/`) must be walked
    /// once. `walk` took a link the server lets it enter (CWD) for a folder and had no memory of
    /// the folders seen, so it went down `again/again/…` until the server refused the path (Linux:
    /// more than 40 links), and a copy of the folder held the same file once per level.
    /// Server: `tests/fake.rs`.
    #[test]
    fn audit_2_16_walk_link_to_itself() {
        let (target, seen) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            let t = std::time::Instant::now();
            let walked = server.walk("loop/", &crate::transfer::Progress::default()).await.unwrap();
            let copies = walked.iter().filter(|(p, _)| p.ends_with("/a.jpg")).count();
            let longest = walked.iter().map(|(p, _)| p.len()).max().unwrap_or(0);
            let listed = seen.listed.lock().unwrap().len();
            println!("walk of loop/ in {:.2?}: {} items, a.jpg {copies} times, {listed} folders listed, longest path {longest} characters", t.elapsed(), walked.len());
            assert_eq!(copies, 1, "the only file of the folder found {copies} times");
        });
    }

    /// A link to a folder left out of the walk is counted, for the end of the copy (#183).
    /// Server: `tests/fake.rs` (`loop/again` → `loop/`).
    #[test]
    fn walk_counts_links_left_out() {
        let (target, _) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let p = crate::transfer::Progress::default();
            let walked = super::Server::shared(target).walk("loop/", &p).await.unwrap();
            assert_eq!(walked, vec![("loop/a.jpg".to_string(), 10)]);
            assert_eq!(*p.links_skipped.lock().unwrap(), ["loop/again"]);
        });
    }

    /// A move of a folder with links to folders left out (#183): only what was copied goes from
    /// the server; the links stay where they were, with the folders that hold them, and the
    /// folder is not gone. Server: `tests/fake.rs` (`move/keep/back` → `move/`, `move/out` →
    /// `loop/`: on FTP both left out), listing as one that tells links (`Seen::tells`: where the
    /// listings do not, nothing goes, B2C of 19/12).
    #[test]
    fn move_keeps_links_left_out() {
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        let (target, seen) = fake::start();
        seen.tells.store(true, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dest")).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let server = Store::Ftp(super::Server::shared(target));
        let clip = Clip { op: server.clone(), base: "ftp://test-move/".into(), paths: vec!["move/".into()], cut: true, text: String::new() };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let p = Progress::default();
            let (gone, r) = run(&clip, &local, "test-local://", "dest/", &std::collections::HashMap::new(), &p).await;
            r.clone().unwrap();
            assert!(gone.is_empty(), "the folder that holds the links is not gone: {gone:?}");
            let mut left = p.links_skipped.lock().unwrap().clone();
            left.sort();
            assert_eq!(left, ["move/keep/back", "move/out"]);
            assert_eq!(crate::transfer::links_to_say(&r, &p).map(|l| l.len()), Some(2));
            assert_eq!(std::fs::read(dir.join("dest/move/a.jpg")).unwrap(), b"not a jpeg");
            assert_eq!(std::fs::read(dir.join("dest/move/sub/b.jpg")).unwrap(), b"not a jpeg");
            assert!(dir.join("dest/move/keep").is_dir() && !dir.join("dest/move/out").exists());
            let names = |d: &'static str| async { server.names(d).await.unwrap().into_iter().collect::<std::collections::BTreeSet<_>>() };
            assert_eq!(names("move/").await, ["keep", "out"].map(String::from).into());
            assert_eq!(names("move/keep/").await, ["back"].map(String::from).into());
            assert_eq!(names("loop/").await, ["a.jpg", "again"].map(String::from).into(), "where a link leads is not touched");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Audit 2.25: `Store::entries` tells folders from files as `is_dir` asked of each name did,
    /// links followed: to a folder (`loop/again`, `move/out`, `links/self`) a folder, to a file
    /// (`links/zeta.jpg`) a file. Server: `tests/fake.rs`.
    #[test]
    fn entries_tell_folders_as_is_dir() {
        let (target, _) = fake::start();
        let op = crate::source::Store::Ftp(super::Server::shared(target));
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut folders = Vec::new();
            for dir in ["loop/", "move/", "links/"] {
                for (n, folder) in op.entries(dir).await.unwrap() {
                    assert_eq!(folder, op.is_dir(&format!("{dir}{n}/")).await, "{dir}{n}");
                    if folder {
                        folders.push(format!("{dir}{n}"));
                    }
                }
            }
            folders.sort();
            assert_eq!(folders, ["links/self", "loop/again", "move/keep", "move/out", "move/sub"]);
        });
    }

    /// Audit 27/11 DS7: a link to a folder that MLSD lists as a folder (`type=dir`: pyftpdlib,
    /// ProFTPD with `ShowSymlinks off`, Pure-FTPd with `-b` follow the link) was gone down by the
    /// deletion of the folder that holds it, which deleted what is in the folder it leads to, and
    /// then failed on the link (RMD). These servers give no lines "." and ".." in MLSD, and
    /// nothing tells the link without touching it: nothing goes (B2C, 19/12; DELE told it before),
    /// where it leads least of all. Server: `tests/fake.rs` (`DIALECTS`, each `link` → `/target/`).
    #[test]
    fn ds7_delete_does_not_go_down_a_link_mlsd_calls_a_folder() {
        let (target, seen) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            for dir in ["pyftpdlib", "proftpd-off", "pure-ftpd-b"] {
                let r = server.delete(&format!("{dir}/")).await;
                println!("delete of {dir}/: {r:?}; listed {:?}", seen.listed.lock().unwrap());
                assert!(!seen.deleted("target", "precious.jpg"), "{dir}: the file where the link leads was deleted");
                assert_eq!(r.map_err(|e| e.0), Err("delete-folder-or-link"), "{dir}");
                assert!(!seen.deleted(dir, "link") && !seen.deleted("", dir), "{dir}: deleted, not told");
            }
        });
    }

    /// Audit 27/11 DS7: the same link gone down by `walk`, so a copy brought the files of the
    /// folder it leads to and a move took them from there. Now it is left out and said (#183).
    /// Where LIST too shows the link as a folder (ProFTPD with `ShowSymlinks off`, 16/12, FTL), its
    /// ".." tells it: `links_off.rs`, `links_told.rs` (FCU, 19/12).
    #[test]
    fn ds7_walk_leaves_out_a_link_mlsd_calls_a_folder() {
        let (target, _) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            for dir in ["pyftpdlib", "pure-ftpd-b"] {
                let p = crate::transfer::Progress::default();
                let walked = server.walk(&format!("{dir}/"), &p).await.unwrap();
                let paths: Vec<&str> = walked.iter().map(|(path, _)| path.as_str()).collect();
                assert!(paths.iter().all(|path| !path.contains("link")), "{dir}: the link gone down: {paths:?}");
                assert_eq!(*p.links_skipped.lock().unwrap(), [format!("{dir}/link")], "{dir}");
            }
        });
    }

    /// Audit 27/11 DS7 (Q2), the other way of MLSD: ProFTPD (`OS.unix=symlink`,
    /// `OS.unix=slink:/…`) and Pure-FTPd (`OS.unix=slink:`) say the link is one. `suppaftp` does
    /// not read that type, and the line was left out: the deletion did not see the link and
    /// ended with an error (RMD refused, the folder not empty). The link is seen
    /// (`ds7_os_unix_link_listed_as_a_link`); the folder that holds it, with no lines "." and ".."
    /// in this MLSD, is not told from a link without touching it: nothing goes (B2C, 19/12).
    #[test]
    fn ds7_delete_with_a_link_mlsd_calls_os_unix() {
        let (target, seen) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            for dir in ["proftpd", "proftpd-slink", "pure-ftpd"] {
                let r = server.delete(&format!("{dir}/")).await;
                println!("delete of {dir}/: {r:?}");
                assert!(!seen.deleted("target", "precious.jpg"), "{dir}: the file where the link leads was deleted");
                assert_eq!(r.map_err(|e| e.0), Err("delete-folder-or-link"), "{dir}");
                assert!(!seen.deleted(dir, "a.jpg") && !seen.deleted(dir, "link") && !seen.deleted("", dir), "{dir}: deleted, not told");
            }
            assert!(!seen.deleted("", "target"), "the folder where the links lead was deleted");
        });
    }

    /// Audit 27/11 DS7 (Q2): the same links are seen in their folder, as links (to a folder,
    /// which they lead to).
    #[test]
    fn ds7_os_unix_link_listed_as_a_link() {
        let (target, _) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            for dir in ["proftpd", "proftpd-slink", "pure-ftpd"] {
                let dir = format!("{dir}/");
                let links: Vec<String> = server.entries(&dir).await.unwrap().into_iter().filter(|f| f.link).map(|f| f.name).collect();
                assert_eq!(links, ["link"], "{dir}");
                let mut kinds = server.kinds(&dir).await.unwrap();
                kinds.sort();
                assert_eq!(kinds, [("a.jpg".to_string(), false), ("link".to_string(), true)], "{dir}");
            }
        });
    }

    /// Audit 27/11 DS7 (Q2): `walk` leaves the same links out and counts them (#183), as the
    /// other links to folders.
    #[test]
    fn ds7_walk_leaves_out_an_os_unix_link() {
        let (target, _) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            for dir in ["proftpd", "proftpd-slink", "pure-ftpd"] {
                let p = crate::transfer::Progress::default();
                let walked = server.walk(&format!("{dir}/"), &p).await.unwrap();
                assert_eq!(walked, [(format!("{dir}/a.jpg"), 10)], "{dir}");
                assert_eq!(*p.links_skipped.lock().unwrap(), [format!("{dir}/link")], "{dir}");
            }
        });
    }

    /// Audit 6/12 T.2: the LIST that tells which folders of MLSD are links refused ("425"). The
    /// deletion went on with MLSD, went down `link` and deleted what is in the folder it leads
    /// to. Now the deletion and `walk` stop with the error, before anything is deleted; reading
    /// the folder still goes on with MLSD (SFTPGo, where the links hide among the files).
    /// Server: `tests/fake.rs` (`/list-refused/`, `link` → `/target/`).
    #[test]
    fn t2_list_refused_stops_the_deletion_and_the_walk() {
        let (target, seen) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            let r = server.delete("list-refused/").await;
            println!("delete of list-refused/: {r:?}; listed {:?}", seen.listed.lock().unwrap());
            assert!(!seen.deleted("target", "precious.jpg"), "the file where the link leads was deleted");
            assert_eq!(r.as_ref().map_err(|e| e.0), Err("error-detail"), "{r:?}");
            assert!(!seen.deleted("list-refused", "a.jpg") && !seen.deleted("list-refused", "link"), "deleted before the error");
            let p = crate::transfer::Progress::default();
            let walked = server.walk("list-refused/", &p).await;
            assert_eq!(walked.as_ref().map_err(|e| e.0), Err("error-detail"), "{walked:?}");
            let mut names: Vec<String> = server.entries("list-refused/").await.unwrap().into_iter().map(|f| f.name).collect();
            names.sort();
            assert_eq!(names, ["a.jpg", "link"]);
        });
    }

    /// Audit 6/12 T.2: the same LIST with the line of the link in a form no client reads. A folder
    /// of MLSD that the LIST does not show counts as a link: `walk` leaves it out and says it
    /// (#183); `sub`, which the LIST shows, is gone down as before. The deletion, with no lines
    /// "." and ".." in this MLSD to tell the folders, deletes nothing (B2C, 19/12).
    /// Server: `tests/fake.rs` (`/list-unread/`, `link` → `/target/`).
    #[test]
    fn t2_list_not_understood_does_not_go_down_the_link() {
        let (target, seen) = fake::start();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let server = super::Server::shared(target);
            let p = crate::transfer::Progress::default();
            let walked = server.walk("list-unread/", &p).await.unwrap();
            let paths: Vec<&str> = walked.iter().map(|(path, _)| path.as_str()).collect();
            assert_eq!(paths, ["list-unread/sub/", "list-unread/sub/b.jpg"]);
            assert_eq!(*p.links_skipped.lock().unwrap(), ["list-unread/link"]);
            let r = server.delete("list-unread/").await;
            println!("delete of list-unread/: {r:?}; listed {:?}", seen.listed.lock().unwrap());
            assert!(!seen.deleted("target", "precious.jpg"), "the file where the link leads was deleted");
            assert_eq!(r.map_err(|e| e.0), Err("delete-folder-or-link"));
            assert!(!seen.deleted("list-unread/sub", "b.jpg") && !seen.deleted("list-unread", "link") && !seen.deleted("", "list-unread"));
        });
    }

    /// L17 of 2026-11-21 (#183): a copy of a folder of a Storage Box (SFTPGo) with `self`, a link
    /// to the folder itself, brought only `due.jpg`. MLSD told the link as a file of 1 byte, LIST
    /// with Go's "L", which was not read; the copy read it, got no bytes ("Connection error: early
    /// eof") and stopped there, before `uno.jpg`. Now the link is left out and said, the photos are
    /// copied, and `zeta.jpg`, a link to `uno.jpg`, comes whole, not cut to the 7 bytes of the link.
    /// Server: `tests/fake.rs` (`/links/`).
    #[test]
    fn copy_of_a_folder_with_a_link_listed_by_sftpgo() {
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        let (target, _) = fake::start();
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-sftpgo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let server = Store::Ftp(super::Server::shared(target));
        let clip = Clip { op: server, base: "ftp://test-sftpgo/".into(), paths: vec!["links/".into()], cut: false, text: String::new() };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let p = Progress::default();
            let (_, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let copied: std::collections::BTreeSet<String> = std::fs::read_dir(dir.join("links")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            println!("copy of links/: {r:?}; copied {copied:?}; links left out {:?}", p.links_skipped.lock().unwrap());
            assert_eq!(r, Ok(()));
            assert_eq!(copied, ["due.jpg", "uno.jpg", "zeta.jpg"].map(String::from).into());
            assert_eq!(*p.links_skipped.lock().unwrap(), ["links/self"]);
            assert_eq!(crate::transfer::links_to_say(&r, &p).map(|l| l.len()), Some(1));
            assert_eq!(std::fs::read(dir.join("links/zeta.jpg")).unwrap(), std::fs::read(dir.join("links/uno.jpg")).unwrap());
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file the server stops sending before its end, in a folder copied (L17 of 2026-11-21):
    /// the copy stopped there, and the files after it were never copied. Now it is left out, the
    /// others are copied, the message at the end names it with the server's answer (not "early
    /// eof"), and nothing of it is left at the destination. Moved, the files copied go from the
    /// server, the one not read stays, with its folder. Server: `tests/fake.rs` (`/cut/`), listing
    /// as one that tells links (`Seen::tells`, B2C of 19/12).
    #[test]
    fn a_file_not_read_is_left_out_and_said() {
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for cut in [false, true] {
                let to = if cut { "moved/" } else { "copied/" };
                std::fs::create_dir_all(dir.join(to)).unwrap();
                let (target, seen) = fake::start();
                seen.tells.store(true, std::sync::atomic::Ordering::SeqCst);
                let server = Store::Ftp(super::Server::shared(target));
                let clip = Clip { op: server.clone(), base: "ftp://test-cut/".into(), paths: vec!["cut/".into()], cut, text: String::new() };
                let p = Progress::default();
                let (gone, r) = run(&clip, &local, "test-local://", to, &std::collections::HashMap::new(), &p).await;
                let copied: std::collections::BTreeSet<String> = std::fs::read_dir(dir.join(to).join("cut")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                let failed = p.failed.lock().unwrap().clone();
                println!("cut: {cut}: {r:?}; copied {copied:?}; not read {failed:?}");
                assert_eq!(r, Ok(()), "cut: {cut}");
                assert_eq!(copied, ["a.jpg", "c.jpg"].map(String::from).into(), "cut: {cut}: nothing of b.jpg is left");
                assert_eq!(failed.len(), 1);
                assert_eq!(failed[0].0, "cut/b.jpg");
                let said = crate::i18n::I18n::new("en").error(failed[0].1.0, &failed[0].1.1);
                assert!(said.starts_with("The server stopped sending \"b.jpg\" before the end.\n(") && !said.contains("eof"), "{said}");
                let left = server.names("cut/").await.unwrap().into_iter().collect::<std::collections::BTreeSet<_>>();
                if cut {
                    assert!(gone.is_empty(), "the folder stays: {gone:?}");
                    assert_eq!(left, ["b.jpg"].map(String::from).into());
                    assert!(p.left.lock().unwrap().is_empty(), "b.jpg is said once: {:?}", p.left.lock().unwrap());
                } else {
                    assert_eq!(left.len(), 3);
                }
            }
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The copy of L17 (2026-11-21) from a real server, into a folder of this computer that goes
    /// after: `<dir>collegamenti/` (`due.jpg`, `uno.jpg`, `self` a link to the folder) and
    /// `<dir>link-file/` (`foto.jpg`, a link to `../collegamenti/uno.jpg`, made for the test with
    /// `symlink` of sftp and removed after: on 2026-11-21 it was). Nothing is written on the
    /// server. Plain FTP, the address from the environment:
    /// `EYECANSEE_FTP_HOST=… EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=… EYECANSEE_FTP_DIR=prove-078/
    /// cargo test ftp_links_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a real FTP server: EYECANSEE_FTP_HOST"]
    fn ftp_links_live() {
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"));
        let target = super::Target { host: var("EYECANSEE_FTP_HOST"), port: 21, user: var("EYECANSEE_FTP_USER"), password: var("EYECANSEE_FTP_PASSWORD"), secure: false };
        let top = var("EYECANSEE_FTP_DIR");
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let server = Store::Ftp(super::Server::shared(target));
        let paths = vec![format!("{top}collegamenti/"), format!("{top}link-file/")];
        let clip = Clip { op: server, base: "ftp://live/".into(), paths, cut: false, text: String::new() };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let p = Progress::default();
            let t = std::time::Instant::now();
            let (_, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let size = |f: &str| std::fs::metadata(dir.join(f)).map(|m| m.len()).ok();
            let names = |d: &str| std::fs::read_dir(dir.join(d)).map(|e| e.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<std::collections::BTreeSet<_>>()).unwrap_or_default();
            println!("copy in {:.2?}: {r:?}", t.elapsed());
            println!("collegamenti: {:?}; link-file: {:?}", names("collegamenti"), names("link-file"));
            println!("links left out {:?}; not read {:?}", p.links_skipped.lock().unwrap(), p.failed.lock().unwrap());
            println!("uno.jpg {:?} bytes, foto.jpg {:?} bytes", size("collegamenti/uno.jpg"), size("link-file/foto.jpg"));
            assert_eq!(r, Ok(()));
            assert_eq!(names("collegamenti"), ["due.jpg", "uno.jpg"].map(String::from).into());
            assert_eq!(*p.links_skipped.lock().unwrap(), [format!("{top}collegamenti/self")]);
            assert!(p.failed.lock().unwrap().is_empty());
            assert_eq!(std::fs::read(dir.join("link-file/foto.jpg")).unwrap(), std::fs::read(dir.join("collegamenti/uno.jpg")).unwrap());
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Audit 2.3: a name a server lists with a path in it (`album/../victim.txt`), in a folder
    /// pasted over one of the same name (Replace: the two merge), was written outside the folder,
    /// over a file of the computer, and the copy said it worked. Names sent by a server are now
    /// checked before they become local paths: the item is left out, the rest copied, the copy
    /// ends with a message naming it, and a move keeps the folder on the server. Server: `tests/fake.rs`.
    #[test]
    fn audit_2_3_a_name_from_a_server_writes_outside_the_folder() {
        use crate::source::Store;
        use crate::transfer::{Choice, Clip, Progress, run};
        let (target, _) = fake::start();
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Pictures/album")).unwrap();
        std::fs::write(dir.join("Pictures/album/a.jpg"), b"the computer's a.jpg").unwrap();
        std::fs::write(dir.join("Pictures/victim.txt"), b"the computer's file").unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let server = Store::Ftp(super::Server::shared(target));
        let choices = std::collections::HashMap::from([("album/".to_string(), Choice::Replace)]);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for cut in [false, true] {
                let clip = Clip { op: server.clone(), base: "ftp://test-names/".into(), paths: vec!["album/".into()], cut, text: String::new() };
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

    /// Audit 2.4: a name a server takes and Windows does not (`Mare 12:30.jpg`), moved to a folder
    /// of Windows. On NTFS the colon opened the hidden stream `30.jpg` of an empty file `Mare 12`:
    /// the move said it worked, the folder showed a file of 0 bytes and the server's file was
    /// deleted. On Windows such a name is now left out, alone or in a folder moved, the rest is
    /// moved and the copy ends with a message naming it; elsewhere the name is copied as it is. Server:
    /// `tests/fake.rs`, listing as one that tells links (`Seen::tells`, B2C of 19/12).
    #[test]
    fn audit_2_4_windows_colon_in_a_name_from_a_server() {
        use crate::source::Store;
        use crate::transfer::{Clip, Progress, run};
        let dir = std::env::temp_dir().join(format!("eyecansee-ftp-colon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let shown = |d: &str| std::fs::read_dir(dir.join(d)).map(|e| e.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len())).collect::<std::collections::BTreeSet<_>>()).unwrap_or_default();
        let none = std::collections::HashMap::new();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            // The file alone, then its folder: a server each, as found at the start.
            for (path, to) in [("beach/Mare 12:30.jpg", "alone/"), ("beach/", "folder/")] {
                std::fs::create_dir_all(dir.join(to)).unwrap();
                let (target, seen) = fake::start();
                seen.tells.store(true, std::sync::atomic::Ordering::SeqCst);
                let server = Store::Ftp(super::Server::shared(target));
                let clip = Clip { op: server.clone(), base: "ftp://test-colon/".into(), paths: vec![path.into()], cut: true, text: String::new() };
                let p = Progress::default();
                let (gone, r) = run(&clip, &local, "test-local://", to, &none, &p).await;
                let on_server = server.names("beach/").await.unwrap_or_default();
                let copied = shown(&format!("{to}{}", if path.ends_with('/') { "beach/" } else { "" }));
                let photo = || ("a.jpg".to_string(), 10);
                if cfg!(windows) {
                    assert_eq!((r, p.refused.lock().unwrap().clone()), (Ok(()), vec!["beach/Mare 12:30.jpg".to_string()]), "{path}");
                    assert!(gone.is_empty(), "{path}: {gone:?}");
                    assert!(on_server.contains("Mare 12:30.jpg") && on_server.contains("a.jpg"), "{path}: the server holds {on_server:?}");
                    let expected: std::collections::BTreeSet<_> = if path.ends_with('/') { [photo()].into() } else { Default::default() };
                    assert_eq!(copied, expected, "{path}: no empty \"Mare 12\"");
                } else {
                    assert_eq!(r, Ok(()), "{path}");
                    assert_eq!(gone, [path], "{path}");
                    assert!(!on_server.contains("Mare 12:30.jpg"), "{path}: moved");
                    assert!(copied.contains(&("Mare 12:30.jpg".to_string(), 10)), "{path}: copied as it is: {copied:?}");
                }
            }
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Audit 2.8: chunks of an upload that end with an error (a phone unplugged, Cancel) are not
    /// a connection lost: one STOR only, with idle connections in the pool that stay there, the
    /// error of the chunks in the result, nothing left on the server.
    #[test]
    fn audit_2_8_error_of_the_chunks_is_not_a_lost_connection() {
        let (target, seen) = fake::start();
        let server = super::Server::shared(target);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            // Two idle connections in the pool, opened here. Two `size` joined did not always leave
            // two: the first one sometimes ended within its first poll, and the second then took
            // its connection, as the pool should (FT: 20 runs in 1500 on one core).
            for _ in 0..2 {
                let s = server.connect().await.unwrap();
                server.idle.lock().unwrap().push(s);
            }
            assert_eq!((seen.connections.load(std::sync::atomic::Ordering::SeqCst), server.idle.lock().unwrap().len()), (2, 2));
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            tx.send(Ok(bytes::Bytes::from_static(b"half"))).await.unwrap();
            tx.send(Err(std::io::Error::other("the phone was unplugged"))).await.unwrap();
            drop(tx);
            let r = server.write_chunks("loop/new.jpg", rx, false).await;
            let stors = seen.stors.lock().unwrap().clone();
            assert!(r.as_ref().is_err_and(|e| e.1.contains("the phone was unplugged")), "{r:?}");
            assert_eq!(stors, ["/loop/new.jpg"], "tried again on other connections");
            assert!(seen.stored.lock().unwrap().is_empty(), "the half file is left");
            assert_eq!(server.idle.lock().unwrap().len(), 2, "connections thrown away");
        });
    }

    /// Q57 (4/12, Q42 on FTP): a paste writes a file under a name it saw free ("Keep both", a new
    /// file); an item that took that name meanwhile stays, and the copy stops with "already
    /// exists", as on this computer, phones and SFTP. STOR wrote over it. A name free (SIZE says
    /// "550") and a server without SIZE ("502") are written as before. Server: `tests/fake.rs`.
    #[test]
    fn q57_a_name_taken_meanwhile_is_not_written_over() {
        let (target, seen) = fake::start();
        let op = crate::source::Store::Ftp(super::Server::shared(target));
        let chunks = || {
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            tx.try_send(Ok(bytes::Bytes::from_static(b"pasted"))).unwrap();
            rx
        };
        let write = |path| crate::replace::write_file(&op, path, 6, chunks(), Some(false));
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let taken = write("loop/a.jpg").await;
            let (free, no_size) = (write("loop/new.jpg").await, write("nosize/a.jpg").await);
            assert_eq!(taken, Err(("error-exists", "a.jpg".to_string())));
            assert_eq!(*seen.stors.lock().unwrap(), ["/loop/new.jpg", "/nosize/a.jpg"], "written over");
            assert_eq!((free, no_size), (Ok(()), Ok(())));
        });
    }

    /// Audit 2.29 (h): another computer is saving `shared/a.jpg` on the server, and its new
    /// version is on its way as `.a.jpg.eyecansee-new`. This computer opens the folder: the hidden
    /// file looked like the rest of a save cut short, and was deleted (the other computer's save
    /// failed). `save_lock::saving_now` knows only the saves of this process. Its date cannot tell: it is the
    /// server's clock (LIST: in the server's time zone, to the minute), not this computer's.
    #[test]
    fn audit_2_29_h_upload_of_another_computer_left_alone() {
        let (target, seen) = fake::start();
        let op = crate::source::Store::Ftp(super::Server::shared(target));
        let l = tokio::runtime::Runtime::new().unwrap().block_on(op.list("shared/")).unwrap();
        assert_eq!(l.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["shared/a.jpg"]);
        assert!(!seen.deleted("shared", ".a.jpg.eyecansee-new"), "the file another computer is sending was deleted");
        // Still the same, same size and date, five minutes later by this computer's clock: the
        // rest of a save cut short, it goes.
        let rt = tokio::runtime::Runtime::new().unwrap();
        let later = std::time::Instant::now() + std::time::Duration::from_secs(5 * 60 + 1);
        rt.block_on(op.recover_at("shared/", &l.leftovers, later));
        assert!(seen.deleted("shared", ".a.jpg.eyecansee-new"), "a new file that stayed the same was kept");
        assert!(!seen.deleted("shared", "a.jpg"));
    }

    /// Audit 2.23 (a): on a server too, an upload whose chunks bring fewer bytes than the size is
    /// an error, and the file is deleted.
    #[test]
    fn audit_2_23_upload_shorter_than_its_size() {
        let (target, seen) = fake::start();
        let op = crate::source::Store::Ftp(super::Server::shared(target));
        let (tx, rx) = tokio::sync::mpsc::channel(2);
        tx.try_send(Ok(bytes::Bytes::from_static(b"12345"))).unwrap();
        drop(tx);
        let r = tokio::runtime::Runtime::new().unwrap().block_on(op.write_chunks("loop/short.jpg", 10, rx));
        assert!(r.is_err(), "{r:?}");
        assert!(seen.stored.lock().unwrap().is_empty(), "{:?}", seen.stored.lock().unwrap().keys());
    }

    /// A move on the fake server with Replace for each item (`fake.rs`): what `run` gave, and
    /// the items gone.
    fn moved_on_the_server(items: &[&str], to_dir: &str) -> (std::sync::Arc<fake::Seen>, Vec<String>, Result<(), crate::source::Error>) {
        moved_on(items, to_dir, false)
    }

    /// `moved_on_the_server`; `tells`: the server lists as one that tells links (`Seen::tells`).
    fn moved_on(items: &[&str], to_dir: &str, tells: bool) -> (std::sync::Arc<fake::Seen>, Vec<String>, Result<(), crate::source::Error>) {
        use crate::transfer::{Choice, Clip, Progress, run};
        let (target, seen) = fake::start();
        seen.tells.store(tells, std::sync::atomic::Ordering::SeqCst);
        let server = crate::source::Store::Ftp(super::Server::shared(target));
        let paths: Vec<String> = items.iter().map(|i| i.to_string()).collect();
        let replace = paths.iter().map(|p| (p.clone(), Choice::Replace)).collect();
        let clip = Clip { op: server.clone(), base: "ftp://test-f1/".into(), paths, cut: true, text: String::new() };
        let (gone, r) = tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, &server, "ftp://test-f1/", to_dir, &replace, &Progress::default()));
        (seen, gone, r)
    }

    /// The names in a folder of the fake server, sorted.
    fn names_on(seen: &fake::Seen, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = seen.names(dir);
        names.sort();
        names
    }

    /// Audit F.1 of 27/11 (#195) on FTP: `photos/album/` cut and merged (Replace) into `desk/`,
    /// where `desk/album` is a link of the server to `photos/album/`. FTP cannot ask where a link
    /// leads: each file was written over itself through the link and then deleted as the
    /// original, and the folder went whole. The move stops before anything is written, saying so.
    #[test]
    fn f1_ftp_folder_merged_into_a_link_to_itself() {
        let (seen, gone, r) = moved_on_the_server(&["photos/album/"], "desk/");
        assert!(!seen.deleted("photos/album", "x.jpg"), "x.jpg is gone (paste: {r:?}, gone: {gone:?})");
        assert!(seen.stors.lock().unwrap().is_empty(), "written over itself: {:?}", seen.stors.lock().unwrap());
        assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
        assert!(gone.is_empty(), "{gone:?}");
        assert_eq!(names_on(&seen, "photos"), ["album"], "nothing left aside");
        assert_eq!(names_on(&seen, "photos/album"), ["x.jpg"]);
    }

    /// Audit F.1 of 27/11 (#195) on FTP, a file: `photos/album/x.jpg` cut and pasted with Replace
    /// into `via/`, a link of the server to its own folder. A rename on a server goes only onto a
    /// free name, so the file there went first: it was the original, and the rename found nothing.
    #[test]
    fn f1_ftp_file_replacing_itself_through_a_link() {
        let (seen, gone, r) = moved_on_the_server(&["photos/album/x.jpg"], "via/");
        assert!(!seen.deleted("photos/album", "x.jpg"), "x.jpg is gone (paste: {r:?}, gone: {gone:?})");
        assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
        assert!(gone.is_empty(), "{gone:?}");
        assert_eq!(names_on(&seen, "photos/album"), ["x.jpg"], "nothing left aside");
    }

    /// Audit F.1 of 27/11 (#195) on FTP, a level below (FCU, 19/12): `f1-from/album/` cut and
    /// merged (Replace) into `f1-to/`, whose `album` is a real folder but holds `2024`, a link of
    /// the server to `f1-from/album/2024/`. Each file of `2024` was written over itself through the
    /// link, then deleted as the original. The move stops before anything is written, saying so.
    #[test]
    fn fcu_ftp_folder_merged_into_a_folder_with_a_link_to_itself() {
        let (seen, gone, r) = moved_on_the_server(&["f1-from/album/"], "f1-to/");
        println!("paste: {r:?}, gone: {gone:?}, sent: {:?}", seen.stors.lock().unwrap());
        assert!(!seen.deleted("f1-from/album/2024", "x.jpg"), "x.jpg is gone (paste: {r:?}, gone: {gone:?})");
        assert!(seen.stors.lock().unwrap().is_empty(), "written over itself: {:?}", seen.stors.lock().unwrap());
        assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
        assert!(gone.is_empty(), "{gone:?}");
    }

    /// The same with a server that has LIST only, no MLSD nor MLST (as vsftpd): the `unique` of
    /// MLST cannot tell the link (`/f2-to/album/2024`, a link to `/f2-from/album/2024/`).
    #[test]
    fn fcu_ftp_merged_into_a_folder_with_a_link_to_itself_list_only() {
        let (seen, gone, r) = moved_on_the_server(&["f2-from/album/"], "f2-to/");
        println!("paste: {r:?}, gone: {gone:?}, sent: {:?}", seen.stors.lock().unwrap());
        assert!(!seen.deleted("f2-from/album/2024", "x.jpg"), "x.jpg is gone (paste: {r:?}, gone: {gone:?})");
        assert!(seen.stors.lock().unwrap().is_empty(), "written over itself: {:?}", seen.stors.lock().unwrap());
        assert_eq!(r.map_err(|e| e.0), Err("error-move-same-item"));
        assert!(gone.is_empty(), "{gone:?}");
    }

    /// Next to the two above: a move on the same FTP server with Replace onto an item that is
    /// another one still replaces it. A file over a file with its name (`loop/a.jpg` into `move/`),
    /// a folder merged into a real folder with its name (`other/album/` into `photos/`), on a
    /// server whose listings tell links (`Seen::tells`: where they do not, nothing goes, B2C).
    #[test]
    fn f1_ftp_replace_onto_another_item_still_moves() {
        let (seen, gone, r) = moved_on(&["loop/a.jpg"], "move/", true);
        assert_eq!((r, gone), (Ok(()), vec!["loop/a.jpg".to_string()]));
        assert!(seen.deleted("move", "a.jpg"), "the file there was replaced");
        assert_eq!(names_on(&seen, "loop"), ["again"]);
        assert!(names_on(&seen, "move").contains(&"a.jpg".to_string()));
        let (seen, gone, r) = moved_on(&["other/album/"], "photos/", true);
        assert_eq!((r, gone), (Ok(()), vec!["other/album/".to_string()]));
        assert_eq!(seen.stored.lock().unwrap().get("/photos/album/y.jpg").map(Vec::as_slice), Some(&b"not a jpeg"[..]));
        assert!(seen.deleted("other/album", "y.jpg") && seen.deleted("other", "album"));
        assert!(!seen.deleted("photos/album", "x.jpg"));
    }

    /// Audit 27/11 S.10 (b), a file read whole (#183): RETR was read to its end, however long, so
    /// a hostile server could fill the memory with one picture. The read stops past the size
    /// SIZE gives plus a margin, or past half of the memory when the server gives no size.
    /// Scaled: the files send 64 MiB, one says 1 MiB, the computer has 4 MiB: the read stops at
    /// 2 MiB, and the memory it takes stays far below what was sent.
    #[test]
    fn a_file_longer_than_its_size_is_stopped() {
        let (target, _) = fake::start();
        let server = super::Server::shared(target);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ram = 4 << 20;
        // Said in the user's language (audit 2.30, Q30): the name, and the size the server gave or
        // half of the memory.
        for (path, why) in [("long/declared.png", ("error-longer-than-said", "declared.png\u{1}1048576")), ("long/unsized.png", ("error-over-half-memory", "unsized.png\u{1}2097152"))] {
            let (r, peak) = crate::test_alloc::peak(|| rt.block_on(server.read_within(path, ram)));
            assert_eq!(r.as_ref().map(Vec::len).map_err(|e| (e.0, e.1.as_str())), Err(why), "{path}");
            assert!(peak < 16 << 20, "{path}: {} MiB taken to read it", peak >> 20);
        }
        assert_eq!(rt.block_on(server.read_within("loop/a.jpg", ram)).unwrap(), b"not a jpeg", "a file as long as its size");
        assert_eq!(rt.block_on(server.read_within("links/zeta.jpg", ram)).unwrap().len(), 47, "a link to a file, its size asked");
    }

    /// Audit 6/12 T.3: a file whose SIZE is over the whole memory is refused before RETR, nothing
    /// of it read, said as a file that would take too much memory to open; the connection stays
    /// good. Scaled: `long/declared.png` says 1 MiB and sends 64 MiB, the computer has 512 KiB.
    #[test]
    fn a_file_said_larger_than_the_memory_is_not_read() {
        let (target, _) = fake::start();
        let server = super::Server::shared(target);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (r, peak) = crate::test_alloc::peak(|| rt.block_on(server.read_within("long/declared.png", 512 << 10)));
        assert_eq!(r.map_err(|e| e.0), Err(crate::model_limit::MEMORY));
        assert!(peak < 1 << 20, "{} KiB taken", peak >> 10);
        assert_eq!(rt.block_on(server.read_within("loop/a.jpg", 512 << 10)).unwrap(), b"not a jpeg", "the connection after it");
        let i18n = crate::i18n::I18n::new("it");
        assert_eq!(i18n.error(crate::model_limit::MEMORY, "long/declared.png: 1048576 bytes"), i18n.t(crate::model_limit::MEMORY), "said without its detail");
    }

    /// What a file read whole may bring: its size plus 1/16, at least 1 MiB more; without a size
    /// (or with `u32::MAX`, a size not known), half of the memory. Never an overflow.
    #[test]
    fn read_limits() {
        let (mib, gib) = (1u64 << 20, 1u64 << 30);
        assert_eq!(super::read_limit(Some(0), 16 * gib), mib);
        assert_eq!(super::read_limit(Some(10), 16 * gib), 10 + mib);
        assert_eq!(super::read_limit(Some(4 * gib), 16 * gib), 4 * gib + gib / 4, "a big video");
        assert_eq!(super::read_limit(Some(5 * gib), 2 * gib), 5 * gib + 5 * gib / 16, "not the memory: it was asked for");
        assert_eq!(super::read_limit(Some(u32::MAX.into()), 16 * gib), 8 * gib);
        assert_eq!(super::read_limit(None, 16 * gib), 8 * gib);
        assert_eq!(super::read_limit(Some(u64::MAX), 16 * gib), u64::MAX);
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// The limit of a file read whole (`read_limit`) on the big files of the collection
    /// (`notes/test-files`, not in the CI): TIFF, PSD, PSB and videos, given by the fake server
    /// with their true size, come whole. The collection: `notes/test-files` or `EYECANSEE_TEST_FILES`.
    /// `cargo test ftp_read_real_files -- --ignored --nocapture`
    #[test]
    #[ignore = "the private collection: notes/test-files or EYECANSEE_TEST_FILES"]
    fn ftp_read_real_files() {
        let files = std::env::var_os("EYECANSEE_TEST_FILES").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("notes/test-files"), std::path::PathBuf::from);
        let (target, seen) = fake::start();
        let server = super::Server::shared(target);
        let rt = tokio::runtime::Runtime::new().unwrap();
        for f in ["formati/x.tif", "formati/x.tiff", "formati/x.psd", "formati/x.psb", "psd/layer_effects.psd", "generati/VID_verticale_prova.mp4", "foto-video/Ocean waves.mp4"] {
            let file = files.join(f);
            *seen.disk.lock().unwrap() = file.parent().map(std::path::Path::to_path_buf);
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            let read = rt.block_on(server.read(&format!("disk/{name}"))).unwrap();
            println!("{f}: {} bytes read", read.len());
            assert!(read == std::fs::read(&file).unwrap(), "{f}");
        }
    }
}
