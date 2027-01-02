//! The folders where a job of a window that is no more may have left an original hidden (NASRIP, SRVNAS:
//! `save_lock::saving`, `Store::left_aside`): each is read again, as if the user opened it, and nothing else.
//! What becomes of what is found there is all of `Store::list`, with its rules: a line only says where to
//! look. On FTP it says the hidden names too, which a server may leave out of its listings.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::{LOG, Line, Log, MAX_AGE, disk_of, lock, now, on_its_disk};
use crate::source::{self, Store};
use crate::trash::{QUIET, hidden_names, leftover};

/// An item a job was putting another in the place of, or the hidden name its original was left under.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Aside {
    /// As those of a `Piece`.
    pub(super) n: u64,
    pub(super) place: String,
    pub(super) path: String,
    pub(super) disk: Option<String>,
    pub(super) share: bool,
    pub(super) at: u64,
    /// When its folder was last read for it, by this window.
    #[serde(skip)]
    pub(super) looked: Option<Instant>,
}

impl Aside {
    /// The folder it is in, and its name there.
    fn split(&self) -> (String, String) {
        if !self.place.is_empty() {
            return (source::parent(&self.path), source::name(&self.path).to_string());
        }
        let path = Path::new(&self.path);
        let text = |p: Option<&std::ffi::OsStr>| p.and_then(|p| p.to_str()).unwrap_or_default().to_string();
        (text(path.parent().map(Path::as_os_str)), text(path.file_name()))
    }

    /// Whether it is one this file writes down, not too old.
    pub(super) fn ours(&self) -> bool {
        let whole = !self.place.is_empty() || Path::new(&self.path).is_absolute();
        whole && !self.split().1.is_empty() && now().saturating_sub(self.at) <= MAX_AGE
    }

    /// Whether another computer may be at work there.
    fn shared(&self) -> bool {
        self.share || !self.place.is_empty() && !self.place.starts_with("phone ")
    }

    /// Whether something of it is still hidden in `dir` of `op`, just read; `None`: no answer.
    async fn left(&self, op: &Store, dir: &str) -> Option<bool> {
        let own = self.split().1;
        let asked: Vec<String> = if leftover(&own) { vec![own.clone()] } else { hidden_names(&own) };
        let mut unlisted = false;
        for name in asked.iter().filter(|_| matches!(op, Store::Ftp(_))) {
            unlisted |= op.there(&format!("{dir}{name}")).await || op.there(&format!("{dir}{name}/")).await;
        }
        // After those: a server gone meanwhile does not give them.
        let names: HashSet<String> = op.names(dir).await.ok()?;
        Some(unlisted || names.contains(&own) && leftover(&own) || crate::trash::any_hidden(&names, &own))
    }
}

/// A job that puts another item in the place of `path` of `place` (`save_lock::key`) begins: the number of its line.
pub(crate) fn job(place: &str, path: &str) -> Option<u64> {
    write_down(&LOG, place, path, true)
}

/// Those jobs are over.
pub(crate) fn jobs_over(lines: &[u64]) {
    if !lines.is_empty() {
        let mut log = lock(&LOG);
        lines.iter().for_each(|n| log.done(*n));
    }
}

/// The original hidden as `path` of `place` may stay so: its folder is to be read again.
pub(crate) fn left(place: &str, path: &str) {
    write_down(&LOG, place, path, false);
}

pub(super) fn write_down(log: &Mutex<Log>, place: &str, path: &str, runs: bool) -> Option<u64> {
    // A name that is no text was changed to be one (`save_lock::key`).
    if path.contains(char::REPLACEMENT_CHARACTER) {
        return None;
    }
    let path = path.trim_end_matches('/').to_string();
    let (share, disk) = if place.is_empty() { disk_of(Path::new(&path)) } else { (false, None) };
    if place.is_empty() && !share && disk.is_none() {
        return None;
    }
    let aside = Aside { n: 0, place: place.to_string(), path, disk, share, at: now(), looked: None };
    let mut log = lock(log);
    if !runs && log.asides.iter().any(|a| a.place == aside.place && a.path == aside.path) {
        return None;
    }
    let aside = log.written(aside)?;
    let n = aside.n;
    match runs {
        true => log.jobs.push(aside),
        false => log.asides.push(aside),
    }
    Some(n)
}

impl Log {
    fn written(&mut self, mut aside: Aside) -> Option<Aside> {
        aside.n = self.number()?;
        self.write(&Line::Aside(aside.clone())).then_some(aside)
    }

    /// `aside`, of a window that is no more, waits for its place here; `false`: it could not be written down.
    pub(super) fn add_aside(&mut self, aside: Aside) -> bool {
        let Some(aside) = self.written(aside) else { return false };
        if aside.place.starts_with("ftp") {
            crate::trash::ask_by_name(&aside.place, &aside.path);
        }
        self.asides.push(aside);
        true
    }
}

/// The folders of those that wait, `which` of them, read on `op`, or on this computer when `None`, each once
/// in `QUIET`: whether one is to be read again then. In `said` the files as before their last change
/// (`Listing::cut_short`).
pub(super) async fn look(log: &Mutex<Log>, op: Option<&Store>, which: impl Fn(&Aside) -> bool, at: Instant, said: &mut Vec<String>) -> bool {
    let due = |a: &Aside| a.looked.is_none_or(|looked| at.saturating_duration_since(looked) >= QUIET);
    let mut asides: Vec<Aside> = lock(log).asides.iter().filter(|a| a.place.is_empty() == op.is_none() && which(a) && due(a)).cloned().collect();
    if op.is_none() && !asides.is_empty() {
        let there = move || asides.into_iter().filter(|a| on_its_disk(&a.path, a.share, a.disk.as_ref())).collect();
        asides = tokio::task::spawn_blocking(there).await.unwrap_or_default();
    }
    let mut folders: BTreeMap<String, Vec<Aside>> = BTreeMap::new();
    for a in asides {
        lock(log).asides.iter_mut().filter(|b| b.n == a.n).for_each(|b| b.looked = Some(at));
        folders.entry(a.split().0).or_default().push(a);
    }
    let mut later = false;
    for (folder, asides) in folders {
        let (op, dir) = match op {
            Some(op) => (op.clone(), folder),
            None => match source::open(&folder) {
                Ok(s) => (s.op, s.dir),
                Err(_) => continue,
            },
        };
        let read = op.list(&dir).await;
        log!("job log: {dir:?} read for {} left there: {:?}", asides.len(), read.as_ref().map(|l| &l.cut_short));
        match read {
            Ok(listing) => said.extend(listing.cut_short),
            // The place answers, and the folder is gone with all that was in it.
            Err((source::NOT_FOUND, _)) => {
                asides.iter().for_each(|a| lock(log).done(a.n));
                continue;
            }
            Err(_) => continue,
        }
        for a in asides {
            match a.left(&op, &dir).await {
                Some(true) => later |= a.shared(),
                Some(false) => lock(log).done(a.n),
                None => {}
            }
        }
    }
    later
}
