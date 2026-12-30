//! For the tests: a phone (mtp-rs's virtual one, a folder of this computer) whose cable is pulled in
//! the middle of a work, answering from then on as the true one did (P267, 26/12, from its log). Every
//! request that reaches the phone fails; what this app remembers of it still answers: `check_dir` and
//! `locate` of what was listed say it is there, and are to stay so here. `turn::PULLED` cuts only the
//! data on its way, and the phone answers all the rest. The names and the files are made up.
//!
//! Two limits: only a call that ends in `Result<_, mtp_rs::Error>` fails here before it is made
//! (`turn::Answer::failed`); the others (a file begun, or given up) still reach the virtual phone,
//! and count in `asked` all the same. What is written fails at its first piece (`cut`).
//!
//! Plugged in again (`plugged_again`), a session of before stays dead, as the true phone's (TELRIA,
//! 26/12): mtp-rs's virtual phone goes on answering it. A session is known from its first request.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

use super::Phone;
use crate::source::Store;

/// Whether the cable goes at this call: what it is, and its path.
type When = Box<dyn FnMut(&str, &str) -> bool + Send>;

/// The error a call fails with.
type Failure = fn() -> mtp_rs::Error;

/// A session of the phone: its `Phone::handles`, held so that no other one takes its address.
type Session = Arc<Mutex<HashMap<String, mtp_rs::mtp::ObjectHandle>>>;

struct Cable {
    serial: String,
    when: Option<When>,
    out: bool,
    /// Where the phone is among the devices, which it leaves as the cable goes; `None`: it stays.
    listed: Option<u64>,
    error: Failure,
    /// The next call of this kind fails so, the cable still in.
    once: Option<(&'static str, Failure)>,
    /// The requests made once the cable was out.
    asked: Vec<String>,
    /// How many times the cable was put back in, and how many were over at each session's first request.
    plugs: u32,
    seen: Vec<(Session, u32)>,
    /// The error a new session does not open with.
    shut: Option<&'static str>,
}

impl Cable {
    fn pull(&mut self) {
        self.out = true;
        self.listed.take().into_iter().for_each(unregister_virtual_device);
    }

    /// Whether the session of `phone` is one of before the cable was last put back in.
    fn dead(&mut self, phone: &Phone) -> bool {
        let since = self.seen.iter().find(|(s, _)| Arc::ptr_eq(s, &phone.handles)).map(|(_, since)| *since);
        let since = since.unwrap_or_else(|| {
            self.seen.push((phone.handles.clone(), self.plugs));
            self.plugs
        });
        since < self.plugs
    }
}

static CABLES: Mutex<Vec<Cable>> = Mutex::new(Vec::new());

fn cable<T>(serial: &str, f: impl FnOnce(&mut Cable) -> T) -> Option<T> {
    CABLES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter_mut().find(|c| c.serial == serial).map(f)
}

/// The error of the request `what` for `path`, with the cable of `phone` out, or put back in since its
/// session was opened.
pub(super) fn refused(phone: &Phone, what: &str, path: &str) -> Option<mtp_rs::Error> {
    cable(&phone.serial, |c| {
        if c.dead(phone) {
            return Some(mtp_rs::Error::Disconnected);
        }
        if let Some((_, error)) = c.once.take_if(|(call, _)| *call == what) {
            return Some(error());
        }
        if !c.out && c.when.as_mut().is_some_and(|when| when(what, path)) {
            c.pull();
        }
        c.out.then(|| {
            c.asked.push(format!("{what} {path}"));
            (c.error)()
        })
    })?
}

/// The error the phone `serial` does not open with (`Plugged::shut`).
pub(super) fn shut(serial: &str) -> Option<crate::source::Error> {
    cable(serial, |c| c.shut)?.map(|id| (id, "made up: held".into()))
}

/// The errors of a phone held by another program or the desktop, or not opened directly, whose
/// sentences in the grid name F5 or a button only it has.
pub(crate) const HELD: [&str; 4] = ["error-device-busy", "error-device-kde", "error-device-kde-back", "error-use-mount"];

/// `said`, by a paste or a save from a phone that does not open with `id` (`HELD`), is what to do there
/// (D433), and no sentence of the grid.
#[track_caller]
pub(crate) fn said_out_of_the_grid(i18n: &crate::i18n::I18n, id: &str, said: &str) {
    let expected = i18n.t(if id == "error-use-mount" { "error-use-mount-once" } else { "error-device-busy-once" });
    assert!(said.contains(&expected), "{id}: {said}");
    assert!(!said.contains("F5") && HELD.iter().all(|old| !said.contains(&i18n.error(old, ""))), "{id}, as in the grid: {said}");
}

/// The error of data on its way, with the cable out.
pub(super) fn cut(serial: &str) -> Option<mtp_rs::Error> {
    cable(serial, |c| c.out.then(|| (c.error)()))?
}

/// The cable of the phone `serial` pulled now.
pub(crate) fn pull(serial: &str) {
    cable(serial, Cable::pull);
}

/// The phone `serial`, made of the folder `root`, among the devices: where it is there. Not `opens`:
/// it is given no storage, and mtp-rs's virtual phone then refuses to open (`open_virtual`, 0.43.1):
/// a phone not ready ("error-not-ready"), as a true one charging only. It cannot open and show no
/// storage ("error-no-storage"), as a true one locked does.
fn plug(serial: &str, root: &std::path::Path, opens: bool) -> u64 {
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.to_path_buf(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.into(), storages: if opens { vec![storage] } else { Vec::new() }, watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    register_virtual_device(&config).location_id
}

/// A phone with files, plugged in until it is told otherwise.
pub(crate) struct Plugged {
    pub(crate) store: Store,
    pub(crate) serial: String,
    root: PathBuf,
}

impl Plugged {
    /// With `files` (path, content) in its internal storage; `what`: the test.
    pub(crate) fn new(what: &str, files: &[(&str, Vec<u8>)]) -> Plugged {
        let serial = format!("eyecansee-test-unplugged-{what}-{}", std::process::id());
        let root = std::env::temp_dir().join(&serial);
        let _ = std::fs::remove_dir_all(&root);
        for (path, data) in files {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, data).unwrap();
        }
        let listed = Some(plug(&serial, &root, true));
        let error = || mtp_rs::Error::Io { message: "hardware fault or protocol violation".into() };
        CABLES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Cable { serial: serial.clone(), when: None, out: false, listed, error, once: None, asked: Vec::new(), plugs: 0, seen: Vec::new(), shut: None });
        Plugged { store: Store::Mtp(Arc::new(Phone::new(&serial))), serial, root }
    }

    pub(crate) fn base(&self) -> String {
        format!("mtp://{}/", self.serial)
    }

    /// The path of `file` as the phone is asked for it, and where it is on this computer.
    pub(crate) fn path(&self, file: &str) -> String {
        format!("Internal storage/{file}")
    }

    pub(crate) fn file(&self, file: &str) -> PathBuf {
        self.root.join(file)
    }

    /// The names in the folder `dir` of the phone, in order, hidden ones too, without the rests of
    /// writes the cable cut short: each under a hidden name of `part`, smaller than the whole file
    /// that name tells, its write over, so the next listing of the folder deletes it
    /// (`part::left_behind`, `Phone::tidy_parts`). Any other hidden file there fails the test.
    pub(crate) fn names(&self, dir: &str) -> Vec<String> {
        let ended = super::part::ended();
        let mut names = Vec::new();
        for e in std::fs::read_dir(self.root.join(dir)).unwrap().flatten() {
            let (name, size) = (e.file_name().into_string().unwrap(), e.metadata().unwrap().len());
            if !super::part::is_part(&name) {
                names.push(name);
                continue;
            }
            let rest = crate::source::File { path: self.path(&format!("{dir}/{name}")), size, modified: String::new() };
            assert!(super::part::left_behind(&self.serial, &rest, (ended, true), super::part::now()), "{name}, {size} bytes: not a rest the next listing deletes");
        }
        names.sort();
        names
    }

    /// The cable goes at the first call `when` says yes to.
    pub(crate) fn goes_when(&self, when: impl FnMut(&str, &str) -> bool + Send + 'static) {
        cable(&self.serial, |c| c.when = Some(Box::new(when)));
    }

    /// The cable back in, with what is on the phone now: the phone opened anew. The sessions of before
    /// stay dead.
    pub(crate) fn plugged_again(&self) -> Store {
        self.back(true)
    }

    /// The cable out, and the app of `h`, on this phone or with a page of it, seeing it gone by itself:
    /// its session forgotten, the home folder open (`App::on_devices`).
    pub(crate) fn lost_in(&self, h: &mut crate::audit_family_1::Harness) {
        h.until(|a| self.seen_by(a), "the phone among the devices");
        pull(&self.serial);
        h.until(|a| !self.seen_by(a) && !a.base.starts_with("mtp://") && a.loader.is_some(), "the phone seen gone, the home folder open");
    }

    /// The cable back in after `lost_in`, and seen: the app opens nothing of it by itself. `old`, a
    /// session of before, is still dead.
    pub(crate) fn back_in(&self, h: &mut crate::audit_family_1::Harness, old: &Store) {
        self.plugged_again();
        h.until(|a| self.seen_by(a), "the phone among the devices again");
        let through_old = h.app.rt.block_on(old.list(&self.path("DCIM/"))).map(|_| ()).map_err(|e| e.0);
        assert_eq!(through_old, Err(super::DISCONNECTED), "the session of before answers");
    }

    fn seen_by(&self, a: &crate::App) -> bool {
        a.devices.iter().any(|d| d.serial.as_deref() == Some(self.serial.as_str()))
    }

    /// `plugged_again`, the phone not ready: it is among the devices and does not open (`plug`).
    #[cfg(all(feature = "print", feature = "pdf"))]
    pub(crate) fn plugged_not_opening(&self) {
        self.back(false);
    }

    fn back(&self, opens: bool) -> Store {
        let listed = plug(&self.serial, &self.root, opens);
        cable(&self.serial, |c| (c.when, c.out, c.listed, c.plugs) = (None, false, Some(listed), c.plugs + 1));
        Store::Mtp(Arc::new(Phone::new(&self.serial)))
    }

    /// A session opened from now on does not open, with the error `id` (`HELD`): mtp-rs's virtual phone
    /// is never held by another program.
    pub(crate) fn shut(&self, id: &'static str) {
        cable(&self.serial, |c| c.shut = Some(id));
    }

    /// The calls fail with `error` then.
    pub(crate) fn says(&self, error: fn() -> mtp_rs::Error) {
        cable(&self.serial, |c| c.error = error);
    }

    /// The next call `what` is refused with `error`, once: the phone answers all the others.
    pub(crate) fn refuses_once(&self, what: &'static str, error: Failure) {
        cable(&self.serial, |c| c.once = Some((what, error)));
    }

    /// The phone stays among the devices, answering nothing: the device to take away at the end.
    pub(crate) fn stays_listed(&self) -> Option<u64> {
        cable(&self.serial, |c| c.listed.take())?
    }

    /// The requests made to the phone since the cable went.
    pub(crate) fn asked(&self) -> Vec<String> {
        cable(&self.serial, |c| c.asked.clone()).unwrap()
    }
}

impl Drop for Plugged {
    fn drop(&mut self) {
        let mut all = CABLES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(at) = all.iter().position(|c| c.serial == self.serial) {
            all.swap_remove(at).pull();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
