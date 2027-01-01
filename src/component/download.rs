//! A download followed by the interface: in a thread of its own, one of each thing at a time, hashed and
//! counted as it arrives. The add-ons' (`component`) and the languages' of the text recognition
//! (`ocr_langs`).

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::time::Duration;

use crate::download_fault as dl;
use crate::fault::said;

/// The error of a download stopped by the user (`Download::cancel`): nobody reads it, as whoever stopped
/// it has forgotten it.
pub(crate) const CANCELLED: &str = "cancelled";

/// How long a download stopped by the user goes on, at most, before it is seen.
const LOOK: Duration = Duration::from_millis(50);

/// A download under way, followed by the interface.
#[derive(Default)]
pub struct Download {
    pub done: AtomicU64,
    /// Set at the end.
    pub result: std::sync::Mutex<Option<Result<(), String>>>,
    /// `GOING`, then one of the other two and no more.
    phase: AtomicU8,
}

const GOING: u8 = 0;
const STOPPED: u8 = 1;
const PLACING: u8 = 2;

impl Download {
    /// The user's Cancel. True: nothing of it will be in place, what was there before stays, and the
    /// files left aside go at once. False: it is already going in its place, and goes on to its end, a
    /// moment.
    pub(crate) fn cancel(&self) -> bool {
        self.turn(STOPPED)
    }

    /// From here on all of it goes in its place, and it is no longer stopped half way; an error when
    /// it was stopped before.
    pub(crate) fn place(&self) -> Result<(), String> {
        if self.turn(PLACING) { Ok(()) } else { Err(CANCELLED.into()) }
    }

    fn turn(&self, to: u8) -> bool {
        self.phase.compare_exchange(GOING, to, Ordering::SeqCst, Ordering::SeqCst).is_ok() || self.phase.load(Ordering::SeqCst) == to
    }

    fn stopped(&self) -> bool {
        self.phase.load(Ordering::SeqCst) == STOPPED
    }

    /// The lock `path` between the windows, waited for until this is stopped (`proc_lock::hold`).
    pub(crate) fn hold(&self, path: &Path) -> Result<Option<crate::proc_lock::Held>, String> {
        loop {
            match crate::proc_lock::hold_alone(path) {
                Ok(held) => return Ok(held),
                Err(()) if self.stopped() => return Err(CANCELLED.into()),
                Err(()) => std::thread::sleep(LOOK),
            }
        }
    }
}

/// The downloads started, by component: a second start of one under way gives it back (audit
/// 2.9: a second `install` removed the folder the first one was unpacking into).
static UNDER_WAY: std::sync::Mutex<Vec<(String, std::sync::Weak<Download>)>> = std::sync::Mutex::new(Vec::new());

/// `work` (the download of the component `kind`) in a thread of its own; `repaint` when it ends. The
/// one of `kind` under way, if there is one: its own `repaint` stays. Not one just stopped, which the
/// new one waits for (`Download::hold`).
pub(crate) fn begin(kind: &str, work: impl FnOnce(&Download) -> Result<(), String> + Send + 'static, repaint: impl Fn() + Send + 'static) -> std::sync::Arc<Download> {
    let mut under_way = UNDER_WAY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    under_way.retain(|(_, d)| d.upgrade().is_some_and(|d| !d.stopped() && d.result.lock().unwrap().is_none()));
    if let Some(d) = under_way.iter().filter(|(k, _)| *k == kind).find_map(|(_, d)| d.upgrade()) {
        log!("component {kind}: already downloading, the same download given back");
        return d;
    }
    let d = std::sync::Arc::new(Download::default());
    under_way.push((kind.to_string(), std::sync::Arc::downgrade(&d)));
    let (ends, kind) = (Ends(d.clone()), kind.to_string());
    crate::logging::spawn_named("component-download", move || {
        let r = work(&ends.0);
        if let Err(e) = &r {
            log!("component {kind}: not downloaded: {e:?}");
        }
        *ends.0.result.lock().unwrap() = Some(r);
        repaint();
    });
    d
}

/// A download that stops without a result (its thread panicked) ends with an error: not under
/// way for ever, so a new start can try again.
struct Ends(std::sync::Arc<Download>);

impl Drop for Ends {
    fn drop(&mut self) {
        let mut r = self.0.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if r.is_none() {
            *r = Some(Err(said("download-stopped", "")));
        }
    }
}

/// What is at `url`, `max` bytes at most, given to `each` as it arrives; `what`: what it is, for the log.
/// It is read in a thread of its own, so that a stopped download ends at once also while the network
/// says nothing (a name asked, a server that is silent): that thread writes nothing, and closes the
/// connection at its next bytes, or when the agent gives up.
pub(crate) fn stream(what: &str, url: &str, max: u64, agent: &ureq::Agent, on: &Download, mut each: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    let (tx, rx) = sync_channel::<Result<Vec<u8>, String>>(4);
    let (what, url, agent) = (what.to_string(), url.to_string(), agent.clone());
    crate::logging::spawn_named("download-read", move || {
        let all = || {
            let mut body = agent.get(&url).call().map_err(|e| dl::request(&what, &url, &e))?.into_body().into_reader().take(max);
            let mut buf = vec![0; 1 << 16];
            loop {
                let n = body.read(&mut buf).map_err(|e| dl::read(&what, &e))?;
                // Nobody listens any more: stopped, or refused.
                if n == 0 || tx.send(Ok(buf[..n].to_vec())).is_err() {
                    return Ok(());
                }
            }
        };
        if let Err(e) = all() {
            let _ = tx.send(Err(e));
        }
    });
    loop {
        let came = rx.recv_timeout(LOOK);
        if on.stopped() {
            return Err(CANCELLED.into());
        }
        match came {
            Ok(bytes) => each(&bytes?)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// The download of `url` into the file `to`, hashed and counted as it arrives. More bytes than
/// `size` or another SHA-256 than `sha256` is an error, before anything is unpacked: a file that is
/// not ours never expands on the disk. `what`: what it is, for the log.
pub(crate) fn fetch(what: &str, url: &str, (size, sha256): (u64, &str), agent: &ureq::Agent, to: &Path, on: &Download) -> Result<(), String> {
    let (mut ctx, mut total) = (ring::digest::Context::new(&ring::digest::SHA256), 0);
    let mut out = std::fs::File::create(to).map_err(|e| dl::local(what, &e))?;
    // One byte more than expected is enough to know it is too large.
    stream(what, url, size + 1, agent, on, |bytes| {
        ctx.update(bytes);
        on.done.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        total += bytes.len() as u64;
        if total > size {
            return Err(dl::damaged(what, format_args!("larger than expected: more than {size} bytes")));
        }
        out.write_all(bytes).map_err(|e| dl::local(what, &e))
    })?;
    let got: String = ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha256 {
        return Err(dl::damaged(what, format_args!("SHA-256 {got}, expected {sha256}")));
    }
    Ok(())
}
