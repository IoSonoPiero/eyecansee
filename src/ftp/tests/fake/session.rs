//! The session of the fake FTP server (`super`): the commands of one connection, and the
//! transfers on its passive connections, the special ones (slow, endless, hostile) too.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;

use super::{Fault, PHOTO, REFUSED, Seen, Stop};

/// A sender of the data of a transfer, between "150" and "226".
type Sender = fn(&mut dyn FnMut(&str) -> std::io::Result<()>, TcpListener, &Seen) -> std::io::Result<()>;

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
fn refused(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener, _: &Seen) -> std::io::Result<()> {
    drop(listener);
    say("425 no data connection")
}

/// `/long/declared.png`: a file whose SIZE is `DECLARED`, and whose RETR sends `FLOOD` bytes. The
/// other files of `/long/` have no SIZE and send as much (audit 27/11 S.10: a hostile server).
pub(super) const LONG: &str = "long/declared.png";
pub(super) const DECLARED: usize = 1 << 20;
const FLOOD: usize = 64 << 20;

/// The RETR of a file of `/long/`: `FLOOD` bytes, a MiB at a time, or until the client goes.
fn flood(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener, _: &Seen) -> std::io::Result<()> {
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
fn endless(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener, _: &Seen) -> std::io::Result<()> {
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

/// The LIST of `/slow-list/`: a file a line, 16 in all, each when the test gives it (`Seen::steps`).
fn listed_slowly(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener, seen: &Seen) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    for i in 0..16 {
        seen.steps.take_blocking();
        to.write_all(format!("-rw-r--r--    1 me       users          10 Oct 30 09:10 {i:02}.jpg\r\n").as_bytes())?;
    }
    drop(to);
    say("226 sent")
}

/// The LIST of `/mute-list/`: nothing until the test says so (`Seen::steps`), then an empty folder.
fn mute(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener, seen: &Seen) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (to, _) = listener.accept()?;
    seen.steps.take_blocking();
    drop(to);
    say("226 sent")
}

/// The RETR of `/slow/a.png`: 1 MiB, 64 KiB each time the test gives them (`Seen::steps`): never
/// whole while a test waits for a read let go (audit P.3).
fn slowly(say: &mut dyn FnMut(&str) -> std::io::Result<()>, listener: TcpListener, seen: &Seen) -> std::io::Result<()> {
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    for _ in 0..16 {
        seen.steps.take_blocking();
        to.write_all(&[0u8; 64 << 10])?;
    }
    drop(to);
    say("226 sent")
}

/// Sends the file of `disk` from `from` at the pace of `Seen::pace`, a piece at a time, between
/// "150" and "226"; a client that closes the data connection before the end (a partial read)
/// is told "426", as a real server does, and its ABOR is answered after. With `Seen::hold` the
/// rest is not sent until then.
fn send_file(say: &mut impl FnMut(&str) -> std::io::Result<()>, listener: TcpListener, file: &std::path::Path, from: u64, seen: &Seen) -> std::io::Result<()> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(file)?;
    f.seek(std::io::SeekFrom::Start(from))?;
    seen.retrs.fetch_add(1, Ordering::SeqCst);
    say("150 here it comes")?;
    let (mut to, _) = listener.accept()?;
    let speed = seen.pace.lock().unwrap().map(|p| p.1);
    let (hold, mut here) = (seen.hold.load(Ordering::SeqCst), 0);
    let mut buf = vec![0; 64 << 10];
    loop {
        if hold != 0 && here >= hold && closed(&mut to)? {
            seen.cuts.fetch_add(1, Ordering::SeqCst);
            return say("426 transfer aborted");
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if let Some(speed) = speed {
            std::thread::sleep(std::time::Duration::from_secs_f64(n as f64 / speed as f64));
        }
        if to.write_all(&buf[..n]).is_err() {
            seen.cuts.fetch_add(1, Ordering::SeqCst);
            return say("426 transfer aborted");
        }
        seen.sent.fetch_add(n as u64, Ordering::SeqCst);
        here += n as u64;
    }
    drop(to);
    say("226 sent")
}

/// Waits until the client closes `data`, on which it sends nothing. `false`: not within the usual
/// limit, it wants the rest.
fn closed(data: &mut std::net::TcpStream) -> std::io::Result<bool> {
    use std::io::{ErrorKind, Read};
    data.set_read_timeout(Some(crate::test_wait::limit(crate::test_wait::SECS)))?;
    // Closed with bytes it did not read: an error, not an end.
    Ok(!matches!(data.read(&mut [0]), Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)))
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
    if path.contains("slow-up") || path.contains("mute-up") {
        return receive_slowly(say, from, path, seen);
    }
    if path.contains("held-up") {
        seen.stored.lock().unwrap().insert(path.to_string(), Vec::new());
        seen.steps.take_blocking();
    }
    let mut got = Vec::new();
    std::io::Read::read_to_end(&mut from, &mut got)?;
    if path.contains("cut-up") {
        got.truncate(got.len() / 2);
    }
    seen.stored.lock().unwrap().insert(path.to_string(), got);
    seen.arrived_now(path);
    if path.contains("answered-late") {
        seen.steps.take_blocking();
    }
    say("226 received")?;
    if path.contains("open-up") {
        // Never closed on this side: open until the tests end.
        std::mem::forget(from);
    }
    Ok(())
}

/// `receive` of a file taken slowly, in the folder from its first bytes, as a server writes it;
/// one deleted meanwhile stays so. `mute-up`: after 64 KiB nothing more is read or answered.
fn receive_slowly(say: &mut impl FnMut(&str) -> std::io::Result<()>, mut from: TcpStream, path: &str, seen: &Seen) -> std::io::Result<()> {
    seen.stored.lock().unwrap().insert(path.to_string(), Vec::new());
    let (mut piece, mut had) = (vec![0; 16 << 10], 0);
    loop {
        let n = std::io::Read::read(&mut from, &mut piece)?;
        if n == 0 {
            return say("226 received");
        }
        had += n;
        if let Some(file) = seen.stored.lock().unwrap().get_mut(path) {
            file.extend_from_slice(&piece[..n]);
        }
        if path.contains("mute-up") && had >= 64 << 10 {
            seen.mute.store(true, Ordering::SeqCst);
            silence();
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Nothing more from this connection, left open (longer than any test waits).
fn silence() {
    std::thread::sleep(std::time::Duration::from_secs(120));
}

/// STOR `path`: refused in `IN_REFUSED` (TFD) and for a name with `refused-` and the code (ALTFIL),
/// else received (`receive`); `late-` and the code: taken, then refused, nothing of it kept;
/// `unanswered`: the connection closed instead of an answer.
fn stor(say: &mut impl FnMut(&str) -> std::io::Result<()>, data: Option<TcpListener>, path: &str, seen: &Seen) -> std::io::Result<()> {
    if path.trim_start_matches('/').starts_with(&format!("{}/", super::IN_REFUSED)) {
        return say("553 not written");
    }
    if path.contains("unanswered") {
        return Err(std::io::ErrorKind::ConnectionAborted.into());
    }
    let code = |how: &str| path.split_once(how).and_then(|(_, rest)| rest.get(..3)).map(|code| format!("{code} not written"));
    if let Some(answer) = code("refused-") {
        return say(&answer);
    }
    if let (Some(answer), Some(listener)) = (code("late-"), &data) {
        say("150 send it")?;
        std::io::copy(&mut listener.accept()?.0, &mut std::io::sink())?;
        return say(&answer);
    }
    match data {
        Some(listener) => receive(say, listener, path, seen),
        None => say("425 no data connection"),
    }
}

/// The answer to QUIT, or nothing (`Seen::no_bye`).
fn farewell(seen: &Seen) -> &'static str {
    if seen.no_bye.load(Ordering::SeqCst) {
        silence();
    }
    "221 bye"
}

/// The answer to a password: a made-up one beginning with "aloud-" is refused with itself in the answer
/// (audit 30/12 T30b.2).
fn logged_in(password: &str) -> String {
    if password.starts_with("aloud-") { format!("421 no room for {password} now") } else { "230 logged in".into() }
}

/// `command` written in `Seen::asked` when it is SIZE or CWD; whether the connection closes at it
/// (`Seen::stops`), or nothing more comes from it.
fn stops(seen: &Seen, command: &str, path: &str) -> bool {
    let command = command.to_ascii_uppercase();
    if ["SIZE", "CWD"].contains(&command.as_str()) {
        seen.asked.lock().unwrap().push(format!("{command} {path}"));
    }
    let stop = seen.stops.lock().unwrap().filter(|(at, _)| command.eq_ignore_ascii_case(at));
    match stop {
        Some((_, Stop::Silent)) => silence(),
        Some((_, Stop::Gone)) => seen.gone.store(true, Ordering::SeqCst),
        None => {}
    }
    matches!(stop, Some((_, Stop::Gone)))
}

/// RMD `path`: in `/rb/told-no…` done, and refused all the same. With the greeting `NO_REASON` a refusal is said as
/// vsftpd says every one, whatever it is for.
fn rmd(seen: &Seen, path: &str) -> &'static str {
    match seen.delete(path, true) {
        _ if path.starts_with("/rb/told-no") => "550 No such directory",
        true => "250 deleted",
        false if *seen.greeting.lock().unwrap() == Some(super::NO_REASON) => "550 Remove directory operation failed.",
        false => "550 Directory not empty",
    }
}

pub(super) fn session(control: TcpStream, seen: &Seen) -> std::io::Result<()> {
    if seen.mute.load(Ordering::SeqCst) {
        silence();
    }
    let mut out = control.try_clone()?;
    let rtt = seen.pace.lock().unwrap().map(|p| p.0);
    let mut say = |line: &str| {
        if let Some(rtt) = rtt {
            std::thread::sleep(rtt);
        }
        out.write_all(format!("{line}\r\n").as_bytes())
    };
    say(&format!("220 {}", seen.greeting.lock().unwrap().unwrap_or("test server")))?;
    let mut data: Option<TcpListener> = None;
    let mut renaming: Option<String> = None;
    let mut rest = 0;
    // The folder of the last CWD, for PWD and a LIST with no path.
    let mut cwd = "/".to_string();
    for line in BufReader::new(control).lines() {
        let line = line?;
        let (command, path) = line.split_once(' ').unwrap_or((&line, ""));
        let bare = command.eq_ignore_ascii_case("LIST") && path.is_empty();
        let path = if bare { cwd.clone() } else { path.to_string() };
        let path = path.as_str();
        if stops(seen, command, path) {
            return Ok(());
        }
        if paced(command, path, &mut rest, &mut data, &mut say, seen)? {
            continue;
        }
        match command.to_ascii_uppercase().as_str() {
            "USER" => say("331 password, please")?,
            "PASS" => say(&logged_in(path))?,
            "TYPE" | "NOOP" => say("200 fine")?,
            "PWD" => say(&format!("257 \"{cwd}\" is the current folder"))?,
            "QUIT" => return say(farewell(seen)),
            "PASV" => data = Some(passive(&mut say)?),
            "CWD" => say(changed(seen, path, &mut cwd))?,
            c if special(c, path).is_some() => match (special(c, path), data.take()) {
                (Some(send), Some(listener)) => send(&mut say, listener, seen)?,
                _ => say("425 no data connection")?,
            },
            "LIST" => listed(seen, path, bare, data.take(), &mut say)?,
            "MLST" => say(&seen.mlst(path).unwrap_or_else(|| if seen.has_mlst(path) { "550 no such item" } else { "500 unknown command" }.into()))?,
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
            "STOR" => stor(&mut say, data.take(), path, seen)?,
            "SIZE" if path.trim_matches('/') == "hang-up.jpg" => return say(&format!("213 {}", PHOTO.len())),
            "SIZE" if path.trim_matches('/') == "mute.jpg" => return Ok(()),
            "SIZE" if path.trim_matches('/') == "meet.jpg" => say(if met(seen) { "213 10" } else { "550 the other connection never came" })?,
            "SIZE" if path.trim_start_matches('/').starts_with("nosize") => say("502 SIZE not implemented")?,
            "SIZE" => match seen.bytes(path).map(|b| b.len()).or_else(|| seen.broken(path)).or_else(|| (path.trim_matches('/') == LONG).then_some(DECLARED)) {
                Some(size) => say(&format!("213 {size}"))?,
                None => say("550 no such file")?,
            },
            "RNFR" | "RNTO" => if renamed(seen, command, path, &mut renaming, &mut say)? { return Ok(()) },
            // Done, and the connection closed instead of the answer.
            "DELE" | "RMD" if path.starts_with("/unsaid") && seen.delete(path, command.eq_ignore_ascii_case("RMD")) => return Ok(()),
            "DELE" => say(dele(seen, path))?,
            "RMD" => say(rmd(seen, path))?,
            other => say(&seen.dates(other, path))?,
        }
    }
    Ok(())
}

/// DELE `path`, written in `Seen::deles`: as a server refuses it in `/pf/` (`proftpd::refused`),
/// elsewhere a file or a link deleted.
fn dele(seen: &Seen, path: &str) -> &'static str {
    seen.deles.lock().unwrap().push(path.to_string());
    match super::proftpd::refused(seen, path) {
        Some(answer) => answer,
        None if seen.delete(path, false) => "250 deleted",
        None => "550 not deleted",
    }
}

/// CWD `path`: the folder of a LIST with no path (`cwd`), if it is one.
fn changed(seen: &Seen, path: &str, cwd: &mut String) -> &'static str {
    if seen.folder(path).is_none() {
        return "550 no such folder";
    }
    *cwd = path.to_string();
    "250 fine"
}

/// LIST `path`; `bare`: with no path, the folder of the last CWD, its name not read as a pattern.
/// `LIST -a <path>`: as vsftpd, hidden names too (`Seen::list_all`).
fn listed(seen: &Seen, path: &str, bare: bool, data: Option<TcpListener>, say: &mut impl FnMut(&str) -> std::io::Result<()>) -> std::io::Result<()> {
    let answer = match path.strip_prefix("-a ") {
        Some(all) => match seen.list_all(all) {
            Ok(lines) => Some(lines),
            Err(refusal) => return say(refusal),
        },
        None if bare => seen.listing(path),
        None => seen.list_answer(path),
    };
    match (answer, data) {
        (Some(lines), Some(listener)) => {
            seen.listed.lock().unwrap().push(path.to_string());
            send(say, listener, lines.as_bytes())
        }
        _ => say("550 no such folder"),
    }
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

/// Connections `/meet.jpg` waits for, and for how long at most, in seconds (three times as long
/// on the CI, `test_wait`).
const MEET: usize = 2;
const MEET_WAIT: u64 = 60;

/// Whether the client has opened `MEET` connections, waited for up to `MEET_WAIT`.
fn met(seen: &Seen) -> bool {
    let wait = crate::test_wait::Wait::within(MEET_WAIT);
    while seen.connections.load(Ordering::SeqCst) < MEET {
        if wait.over() {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    true
}
