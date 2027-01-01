//! A download followed by the interface: in a thread of its own, one of each thing at a time, hashed and
//! counted as it arrives. The add-ons' (`component`) and the languages' of the text recognition
//! (`ocr_langs`).

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::download_fault as dl;
use crate::fault::said;

/// A download under way, followed by the interface.
#[derive(Default)]
pub struct Download {
    pub done: AtomicU64,
    /// Set at the end.
    pub result: std::sync::Mutex<Option<Result<(), String>>>,
}

/// The downloads started, by component: a second start of one under way gives it back (audit
/// 2.9: a second `install` removed the folder the first one was unpacking into).
static UNDER_WAY: std::sync::Mutex<Vec<(String, std::sync::Weak<Download>)>> = std::sync::Mutex::new(Vec::new());

/// `work` (the download of the component `kind`) in a thread of its own, counting into `done`;
/// `repaint` when it ends. The one of `kind` under way, if there is one: its own `repaint` stays.
pub(crate) fn begin(kind: &str, work: impl FnOnce(&AtomicU64) -> Result<(), String> + Send + 'static, repaint: impl Fn() + Send + 'static) -> std::sync::Arc<Download> {
    let mut under_way = UNDER_WAY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    under_way.retain(|(_, d)| d.upgrade().is_some_and(|d| d.result.lock().unwrap().is_none()));
    if let Some(d) = under_way.iter().filter(|(k, _)| *k == kind).find_map(|(_, d)| d.upgrade()) {
        log!("component {kind}: already downloading, the same download given back");
        return d;
    }
    let d = std::sync::Arc::new(Download::default());
    under_way.push((kind.to_string(), std::sync::Arc::downgrade(&d)));
    let (ends, kind) = (Ends(d.clone()), kind.to_string());
    crate::logging::spawn_named("component-download", move || {
        let r = work(&ends.0.done);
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

/// The download, hashed and counted as it is read.
struct Hashed<'a, R> {
    inner: R,
    ctx: ring::digest::Context,
    done: &'a AtomicU64,
}

impl<R: Read> Read for Hashed<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.ctx.update(&buf[..n]);
        self.done.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

/// The download of `url` into the file `to`, hashed and counted as it arrives. More bytes than
/// `size` or another SHA-256 than `sha256` is an error, before anything is unpacked: a file that is
/// not ours never expands on the disk. `what`: what it is, for the log.
pub(crate) fn fetch(what: &str, url: &str, (size, sha256): (u64, &str), agent: &ureq::Agent, to: &Path, done: &AtomicU64) -> Result<(), String> {
    let body = agent.get(url).call().map_err(|e| dl::request(what, url, &e))?.into_body().into_reader();
    // One byte more than expected is enough to know it is too large.
    let mut hashed = Hashed { inner: body.take(size + 1), ctx: ring::digest::Context::new(&ring::digest::SHA256), done };
    let mut out = std::fs::File::create(to).map_err(|e| dl::local(what, &e))?;
    let mut buf = vec![0; 1 << 16];
    let mut total = 0;
    loop {
        let n = hashed.read(&mut buf).map_err(|e| dl::read(what, &e))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > size {
            return Err(dl::damaged(what, format_args!("larger than expected: more than {size} bytes")));
        }
        out.write_all(&buf[..n]).map_err(|e| dl::local(what, &e))?;
    }
    let got: String = hashed.ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha256 {
        return Err(dl::damaged(what, format_args!("SHA-256 {got}, expected {sha256}")));
    }
    Ok(())
}
