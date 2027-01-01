//! More than one window (#130): a file opened from outside goes to the window used last that has
//! no editor or Save as open; only when every window has one open does it get a new window. Each
//! window listens also on a name of its own (`eyecansee-<user>-<id>.sock`) and is listed in
//! `windows/` in the cache folder, an empty file named by its id whose time is when the window was
//! last used (made, or brought to the front). A start hands its address to the windows of the
//! list in that order (`route`): the first that takes it says `ok`, one editing says `own`. A
//! window gone without leaving the list (closed by force) answers nobody: its file is removed.
//! The name of the first window stays as before, for the starts of 0.78.0 and before. The first
//! window, which listens on that name too, writes `first` in its file of the list: stuck, it is
//! not asked again on that name (one wait, not two).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use super::{Handover, Inbox, TIMES, Times, hand_over_within, listen_within};

/// The folder of the list.
pub(super) fn dir() -> Option<PathBuf> {
    crate::thumbcache::cache_dir().map(|d| d.join("windows"))
}

/// The name a window listens on besides `base` (`single::socket`), by its id.
fn own_socket(base: &str, id: &str) -> String {
    format!("{}-{id}.sock", base.strip_suffix(".sock").unwrap_or(base))
}

/// How a start's hand-over to the windows of the list went.
#[derive(Debug, PartialEq)]
pub(super) enum Routed {
    /// A window took it: the start exits.
    Taken,
    /// Every window of the list is editing: a window of its own.
    AllEditing,
    /// No window answered (none listed, or all gone): as before #130, by the first window's name.
    Nobody,
    /// No window took it, and the first window, which holds the first window's name too, did not
    /// answer in time: asked again on that name, it would hold the start as long again (check of
    /// 16/12, D12). Or two windows did not: the others are not asked. A window of its own.
    Stuck,
}

/// The start: `address` to the windows of the list in `dir`, the one used last first.
pub(super) fn route_in(dir: &Path, base: &str, address: &str, token: Option<&str>, times: Times) -> Routed {
    let (mut editing, mut first_stuck, mut silent) = (false, false, 0);
    for id in by_use(dir) {
        match hand_over_within(&own_socket(base, &id), address, token, times) {
            Handover::Done => {
                log!("single instance: handed to the window used last that is not editing");
                return Routed::Taken;
            }
            Handover::Own => editing = true,
            Handover::Nobody => {
                let line = off_the_list(&dir.join(&id));
                log!("{line}");
            }
            // Stuck: the next one, and not asked again on the first window's name if it is that one.
            // A window gone keeps no listening, so a file of a first window closed by force
            // answers `Nobody` above, never this.
            Handover::Silent => {
                first_stuck |= is_first(&dir.join(&id));
                silent += 1;
                if silent == 2 {
                    log!("single instance: two windows did not answer, the others not asked");
                    return Routed::Stuck;
                }
            }
            // Closing, full, gone meanwhile, or another user's: the next one.
            Handover::Again | Handover::Full | Handover::Gone | Handover::Foreign => {}
        }
    }
    match (editing, first_stuck) {
        (true, _) => Routed::AllEditing,
        (false, true) => {
            log!("single instance: the first window did not answer, not asked again");
            Routed::Stuck
        }
        (false, false) => Routed::Nobody,
    }
}

/// What the first window writes in its file of the list.
const FIRST: &[u8] = b"first";

/// Whether `window`, a file of the list, is the first window's.
fn is_first(window: &Path) -> bool {
    std::fs::read(window).is_ok_and(|text| text == FIRST)
}

/// The ids in the list, the one used last first.
fn by_use(dir: &Path) -> Vec<String> {
    let mut listed: Vec<(SystemTime, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().into_string().ok()?)))
        .filter(|(_, id)| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect();
    listed.sort_by(|a, b| b.cmp(a));
    listed.into_iter().map(|(_, id)| id).collect()
}

/// This window in the list, with its own listening: dropped, it leaves the list after the
/// listening has stopped.
pub(crate) struct Listed {
    pub(super) inbox: Option<Inbox>,
    file: PathBuf,
}

impl Drop for Listed {
    fn drop(&mut self) {
        drop(self.inbox.take());
        let _ = std::fs::remove_file(&self.file);
    }
}

/// At the making of the window: it listens on its own name and joins the list, as used now;
/// `first`: it holds the first window's name too.
pub(super) fn join(base: &str, first: bool) -> Option<Listed> {
    join_in(&dir()?, base, crate::other_windows::id(), first, TIMES)
}

pub(super) fn join_in(dir: &Path, base: &str, id: &str, first: bool, times: Times) -> Option<Listed> {
    let inbox = listen_within(&own_socket(base, id), times).map_err(|e| log!("single instance: own name not made ({e})")).ok()?;
    std::fs::create_dir_all(dir).ok()?;
    let file = dir.join(id);
    std::fs::write(&file, if first { FIRST } else { b"" }).ok()?;
    Some(Listed { inbox: Some(inbox), file })
}

/// Whether the window had the focus at the last pass.
static FOCUSED: AtomicBool = AtomicBool::new(false);

/// Every pass: the window that comes to the front is the one used last.
pub(super) fn note_focus(listed: &Listed, focused: bool) {
    if focused && !FOCUSED.swap(true, Ordering::Relaxed) {
        used(&listed.file);
    } else if !focused {
        FOCUSED.store(false, Ordering::Relaxed);
    }
}

fn used(file: &Path) {
    let now = std::fs::OpenOptions::new().write(true).open(file).and_then(|f| f.set_modified(SystemTime::now()));
    if let Err(e) = now {
        log!("single instance: the time of use not written ({e})");
    }
}

/// `window`, the file of a window closed by force, taken off the list; the line for the log.
/// Never called inside `log!`, which runs nothing with the log off.
fn off_the_list(window: &std::path::Path) -> String {
    match std::fs::remove_file(window) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => format!("single instance: a window closed by force not taken off the list: {e}"),
        _ => "single instance: a window closed by force left the list".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::{Routed, join_in, own_socket, route_in};
    use crate::single::tests::TIMES;
    use crate::test_wait::Wait;

    fn test_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-route-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The log says that the window stayed in the list, with why: "left" was written before trying.
    /// A folder is not removed as a file, on any system.
    #[test]
    fn the_log_tells_a_window_that_stayed_in_the_list() {
        let dir = test_dir("stayed");
        let window = dir.join("00000000000000ff");
        std::fs::write(&window, b"").unwrap();
        let gone = super::off_the_list(&window);
        // Another start took it off meanwhile: not a failure.
        let twice = super::off_the_list(&window);
        std::fs::create_dir(&window).unwrap();
        let why = std::fs::remove_file(&window).unwrap_err();
        let stayed = super::off_the_list(&window);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(gone, "single instance: a window closed by force left the list");
        assert_eq!(twice, gone);
        assert_eq!(stayed, format!("single instance: a window closed by force not taken off the list: {why}"));
    }

    #[test]
    fn own_names() {
        assert_eq!(own_socket("eyecansee-me.sock", "00000000000000ab"), "eyecansee-me-00000000000000ab.sock");
    }

    /// Audit 30/12 N01.d2: windows that do not answer are not asked one after the other, each for as long as a window has
    /// to answer: after two, a window of its own.
    #[test]
    fn two_windows_that_do_not_answer_are_enough() {
        use crate::single::tests::{HANDED, SHORT};
        let dir = test_dir("stuck");
        let base = format!("eyecansee-test-{}-route-stuck.sock", std::process::id());
        // Their windows ran once, then got stuck: no `wait`, and no answer.
        let stuck = ["000000000000000a", "000000000000000b", "000000000000000c"].map(|id| join_in(&dir, &base, id, false, SHORT).unwrap());
        stuck.iter().for_each(|w| assert!(w.inbox.as_ref().unwrap().take(false).is_empty()));
        let asked = HANDED.get();
        let routed = route_in(&dir, &base, "/a.png", None, SHORT);
        let asked = HANDED.get() - asked;
        drop(stuck);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((asked, routed), (2, Routed::Stuck));
    }

    /// Three windows: the one used last is editing, the one before is not, and takes the file; a
    /// window closed by force leaves the list; with every window editing, a window of its own.
    #[test]
    fn to_the_window_used_last_that_is_not_editing() {
        let dir = test_dir("last");
        let base = format!("eyecansee-test-{}-route.sock", std::process::id());
        let (old, before, last) = ("000000000000000a", "000000000000000b", "000000000000000c");
        let old = join_in(&dir, &base, old, false, TIMES).unwrap();
        let before = join_in(&dir, &base, before, false, TIMES).unwrap();
        let last = join_in(&dir, &base, last, false, TIMES).unwrap();
        let t = SystemTime::now();
        for (listed, ago) in [(&old, 30), (&before, 20), (&last, 10)] {
            std::fs::File::options().write(true).open(&listed.file).unwrap().set_modified(t - Duration::from_secs(ago)).unwrap();
        }
        // Gone without leaving the list.
        std::fs::write(dir.join("00000000000000ff"), b"").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (d, b) = (dir.clone(), base.clone());
        std::thread::spawn(move || tx.send(route_in(&d, &b, "/a.png", None, TIMES)));
        let (mut got, wait) = ((Vec::new(), Vec::new(), Vec::new()), Wait::new());
        let routed = loop {
            got.0.extend(last.inbox.as_ref().unwrap().take(true));
            got.1.extend(before.inbox.as_ref().unwrap().take(false));
            got.2.extend(old.inbox.as_ref().unwrap().take(false));
            if let Ok(r) = rx.try_recv() {
                break Some(r);
            }
            if wait.over() {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(routed, Some(Routed::Taken));
        assert_eq!(got, (vec![], vec![("/a.png".to_string(), None)], vec![]), "not the window used last that is not editing");
        assert!(!dir.join("00000000000000ff").exists(), "a window gone left in the list");
        // All editing.
        let (tx, rx) = std::sync::mpsc::channel();
        let (d, b) = (dir.clone(), base.clone());
        std::thread::spawn(move || tx.send(route_in(&d, &b, "/b.png", None, TIMES)));
        let wait = Wait::new();
        let routed = loop {
            for listed in [&old, &before, &last] {
                assert!(listed.inbox.as_ref().unwrap().take(true).is_empty());
            }
            if let Ok(r) = rx.try_recv() {
                break Some(r);
            }
            if wait.over() {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(routed, Some(Routed::AllEditing));
        // Closed: they leave the list, and a start finds nobody.
        drop((old, before, last));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "a window closed left in the list");
        assert_eq!(route_in(&dir, &base, "/c.png", None, TIMES), Routed::Nobody);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
