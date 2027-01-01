//! The engine started, in its box or behind its own fence, up to its hello and the protocol it
//! speaks; and closed once nobody has asked it anything for a while.

use std::io::BufReader;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use super::job;
use super::said::listen;
use super::{Engine, Running, Said, UNSAFE, UNSAFE_CODE, container, failed, given};

/// Whether an engine that ended so before its hello has no protection here: it says it
/// (`UNSAFE_CODE`), or the system ended it as it asked for it (SIGSYS, the signal of a sandbox's filter).
fn without_protection(status: std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    if std::os::unix::process::ExitStatusExt::signal(&status) == Some(libc::SIGSYS) {
        log!("pdf engine: ended by signal {} (SIGSYS) before its hello: a sandbox forbids its protection", libc::SIGSYS);
        return true;
    }
    let said = status.code() == Some(UNSAFE_CODE);
    if said {
        log!("pdf engine: ended with {UNSAFE_CODE} before its hello: this system lacks the protection it needs");
    }
    said
}

impl Engine {
    /// Why the engine `r` gave no hello (`why`, as its reader says), from how it ended.
    fn not_started(&self, r: &mut Running, why: String) -> (String, String) {
        let end = Instant::now() + Duration::from_secs(1);
        let unsafe_here = loop {
            match r.child.try_wait() {
                // Its output has ended, it is about to.
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
                Ok(Some(status)) => break without_protection(status),
                _ => break false,
            }
        };
        if !unsafe_here {
            return failed(why);
        }
        self.unprotected(r)
    }

    /// The engine `r` cannot be shut in here: its error, and it is not started again.
    fn unprotected(&self, r: &Running) -> (String, String) {
        *self.unsafe_program.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r.program.clone());
        (UNSAFE.to_string(), String::new())
    }

    /// Until when `program`, started now, may take to say its hello: longer the first time
    /// (`FIRST_START`), as later its file has been read already.
    fn hello_by(&self, program: &Path) -> Instant {
        let last = self.known.lock().unwrap_or_else(std::sync::PoisonError::into_inner).replace(program.to_path_buf());
        Instant::now() + if last.as_deref() == Some(program) { self.later_start } else { self.first_start }
    }

    /// Starts `program` and waits for its hello; then a thread closes it once idle. In its box first
    /// (`place`): one that does not start or work there (an engine of protocol 1 reads the PDFs by
    /// their paths, which the box does not let it) is started again outside it, behind its own
    /// fence, as in 0.79.0 (Piero, 19/12 20:09). The time of a first start is one for both: an
    /// engine that ended at once in its box leaves the rest of it to the other; after one that took
    /// it all, the other has `START`, as its file has been read by then. So a program that never
    /// says anything is given up after 40 s, not 60.
    pub(super) fn start(&'static self, program: &Path) -> Result<Running, (String, String)> {
        if self.refused(program) {
            return Err((UNSAFE.to_string(), String::new()));
        }
        let by = self.hello_by(program);
        match self.start_in(program, self.place, by) {
            Err(container::Start::Unboxed(why)) => {
                log!("pdf engine: not working in its box ({why}): started again behind its own fence only");
                self.start_in(program, |_| None, by).map_err(container::Start::error)
            }
            r => r.map_err(container::Start::error),
        }
    }

    /// `start`, in the place `place` gives; the engine has until `by` to say its hello and what it
    /// speaks, and `later_start` at least for each.
    fn start_in(&'static self, program: &Path, place: fn(&mut Command) -> container::Boxed, by: Instant) -> Result<Running, container::Start> {
        log!("pdf engine: started: {}", program.display());
        let mut cmd = Command::new(program);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console at all: with CREATE_NO_WINDOW Windows starts a program of its own for it
            // (conhost.exe), in a job made for one.
            cmd.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
        }
        let mut child = container::spawn(&mut cmd, place).map_err(|e| failed(format!("{}: {e}", program.display())))?;
        // Before it is asked anything.
        #[cfg(windows)]
        let job = crate::win_job::hold("pdf engine", &child, None);
        let (input, output) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        // No room in it: what nobody asked is not read on into the memory (M30.1, audit 30/12).
        let (tx, said) = std::sync::mpsc::sync_channel(0);
        let start = self.starts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let mut r = Running {
            program: program.to_path_buf(),
            child,
            #[cfg(windows)]
            job,
            input: super::feed::Feed::new(input, self.wait).map_err(failed)?,
            said,
            given: None,
            protocol: 1,
            asked: Default::default(),
            last: Instant::now(),
            start,
        };
        std::thread::Builder::new().name("pdf-engine-reader".into()).spawn(move || listen(BufReader::new(output), |s| tx.send(s).is_ok())).map_err(failed)?;
        let left = || by.saturating_duration_since(Instant::now()).max(self.later_start);
        match r.said.recv_timeout(left()) {
            Ok(Said::Ready) => {}
            Ok(Said::Gone(why)) if r.child.boxed => return Err(container::Start::Unboxed(format!("no hello: {why}"))),
            Ok(Said::Gone(why)) => return Err(self.not_started(&mut r, why).into()),
            _ if r.child.boxed => return Err(container::Start::Unboxed("no hello".into())),
            _ => return Err(failed("the engine did not say hello").into()),
        }
        // In no job nothing would keep it from starting programs but its own block.
        #[cfg(windows)]
        if r.job.is_none() && !job::starts_no_programs(&r.child) {
            log!("pdf engine: closed: in no job, and nothing keeps it from starting other programs");
            return Err(self.unprotected(&r).into());
        }
        match given::speaks_2(&mut r.input, &r.said, left()) {
            // Hayro alone in its box, PDFium outside it: the box is what is given up.
            Ok(Some((_, false))) if r.child.boxed => return Err(container::Start::Unboxed("PDFium does not start there".into())),
            Ok(Some((protocol, _))) => (r.protocol, r.given) = (protocol, Some(given::Given::new())),
            Ok(None) if r.child.boxed => return Err(container::Start::Unboxed("protocol 1, the paths".into())),
            Ok(None) => log!("pdf engine: protocol 1 (an older engine): it reads the files by their paths"),
            Err(e) if r.child.boxed => return Err(container::Start::Unboxed(e.1)),
            Err(e) => return Err(e.into()),
        }
        if r.child.boxed {
            log!("pdf engine: in its box (AppContainer: no network, none of the user's files)");
        }
        r.last = Instant::now();
        std::thread::Builder::new().name("pdf-engine-idle".into()).spawn(move || self.close_when_idle(start)).map_err(failed)?;
        Ok(r)
    }

    /// Closes the engine of start `start` once it has had no request for `idle`; returns when it
    /// is closed or another engine took its place.
    fn close_when_idle(&self, start: u64) {
        loop {
            std::thread::sleep((self.idle / 4).clamp(Duration::from_millis(20), Duration::from_secs(5)));
            let mut running = self.running();
            match running.as_ref() {
                Some(r) if r.start == start => {
                    if r.last.elapsed() >= self.idle {
                        *running = None;
                        return;
                    }
                }
                _ => return,
            }
        }
    }
}
