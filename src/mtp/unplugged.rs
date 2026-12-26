//! For the tests: a phone (mtp-rs's virtual one, a folder of this computer) whose cable is pulled in
//! the middle of a work, answering from then on as the true one did (P267, 26/12, from its log). Every
//! request that reaches the phone fails; what this app remembers of it still answers: `check_dir` and
//! `locate` of what was listed say it is there, and are to stay so here. `turn::PULLED` cuts only the
//! data on its way, and the phone answers all the rest. The names and the files are made up.
//!
//! Two limits: only a call that ends in `Result<_, mtp_rs::Error>` fails here before it is made
//! (`turn::Answer::failed`); the others (a file begun, or given up) still reach the virtual phone,
//! and count in `asked` all the same. What is written fails at its first piece (`cut`).

use std::path::PathBuf;
use std::sync::Mutex;

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

use super::Phone;
use crate::source::Store;

/// Whether the cable goes at this call: what it is, and its path.
type When = Box<dyn FnMut(&str, &str) -> bool + Send>;

/// The error a call fails with.
type Failure = fn() -> mtp_rs::Error;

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
}

impl Cable {
    fn pull(&mut self) {
        self.out = true;
        self.listed.take().into_iter().for_each(unregister_virtual_device);
    }
}

static CABLES: Mutex<Vec<Cable>> = Mutex::new(Vec::new());

fn cable<T>(serial: &str, f: impl FnOnce(&mut Cable) -> T) -> Option<T> {
    CABLES.lock().unwrap().iter_mut().find(|c| c.serial == serial).map(f)
}

/// The error of the request `what` for `path`, with the cable of the phone out.
pub(super) fn refused(serial: &str, what: &str, path: &str) -> Option<mtp_rs::Error> {
    cable(serial, |c| {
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

/// The error of data on its way, with the cable out.
pub(super) fn cut(serial: &str) -> Option<mtp_rs::Error> {
    cable(serial, |c| c.out.then(|| (c.error)()))?
}

/// The cable of the phone `serial` pulled now.
pub(crate) fn pull(serial: &str) {
    cable(serial, Cable::pull);
}

/// The phone `serial`, made of the folder `root`, among the devices: where it is there.
fn plug(serial: &str, root: &std::path::Path) -> u64 {
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.to_path_buf(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.into(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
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
        let listed = Some(plug(&serial, &root));
        let error = || mtp_rs::Error::Io { message: "hardware fault or protocol violation".into() };
        CABLES.lock().unwrap().push(Cable { serial: serial.clone(), when: None, out: false, listed, error, once: None, asked: Vec::new() });
        Plugged { store: Store::Mtp(std::sync::Arc::new(Phone::new(&serial))), serial, root }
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

    /// The cable back in, with what is on the phone now: the phone opened anew.
    pub(crate) fn plugged_again(&self) -> Store {
        let listed = plug(&self.serial, &self.root);
        cable(&self.serial, |c| (c.when, c.out, c.listed) = (None, false, Some(listed)));
        Store::Mtp(std::sync::Arc::new(Phone::new(&self.serial)))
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
        let mut all = CABLES.lock().unwrap();
        if let Some(at) = all.iter().position(|c| c.serial == self.serial) {
            all.swap_remove(at).pull();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
