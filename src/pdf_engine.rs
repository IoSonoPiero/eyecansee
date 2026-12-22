//! PDF pages through the PDF engine (#396): a program of ours downloaded as an add-on
//! (`component::PDF`, `pdf-engine/` in the repository), with PDFium and, for the files PDFium
//! cannot open, hayro. It runs on its own, so a file that crashes it does not bring EyeCanSee
//! down. Feature `pdf`, on in every package.
//!
//! The engine is started at the first request and kept open while PDFs are asked for: it is
//! closed after `IDLE` without requests, and started again at the next one if it ended. One
//! request at a time; the others wait their turn. What they say to each other is written in
//! `pdf-engine/src/protocol.rs`.
//!
//! The functions block: they are called from the loader's threads, with the path of a local file
//! (one from a phone or a server goes to a temporary copy first, as for the CAD engine). Errors
//! are `(Fluent id, detail)`. EyeCanSee reads the file and gives the engine its bytes (protocol 2,
//! `given`); an engine before it is given the path, and reads the file itself. On Windows the
//! engine is started in a box without network and without the user's files (`appcontainer`), or,
//! where it cannot be, behind its own fence only (`container`).

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::fs::File;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::pdf_text::{FoundBlock, PageText, TextBlock};

#[cfg(windows)]
mod appcontainer;
mod container;
mod given;
mod said;
mod text;
#[cfg(windows)]
mod job;

pub(crate) use said::read_line;
use said::listen;

/// The error without the engine: the grid and the viewer offer the download.
pub(crate) const MISSING: &str = "pdf-engine-missing";
/// The engine did not start, ended halfway or answered nonsense.
const FAILED: &str = "pdf-engine-failed";
/// The engine will not start here: the system lacks what it shuts itself in with before it reads a
/// PDF (its `fence`), and it ended with `UNSAFE_CODE`. Said as it is, not as an engine that broke.
pub(crate) const UNSAFE: &str = "pdf-engine-unsafe";
/// How such an engine ends, before its hello (its `main.rs`, `UNSAFE`).
const UNSAFE_CODE: i32 = 20;
/// The first line of the engine (`protocol::HELLO`): the version of what they say to each other.
/// It stays the same when requests are added (`sizes`, engine 1.1): an older EyeCanSee checks it
/// word for word.
const HELLO: &str = "eyecansee-pdf-engine 1";
/// How an engine answers a request it has not got (`error request unknown request …`): an engine
/// older than the request, which goes on working.
const UNKNOWN_REQUEST: &str = "unknown request";
/// How an engine without PDFium (its library missing or not loading) answers a request about the
/// text: as an engine without text, which needs updating or downloading again (PM.1, audit 8/12).
const NO_PDFIUM: &str = "pdfium";
/// The longest request's last part (path, or query and path) an engine reads (its
/// `protocol::MAX_PATH`): past it an older engine would take the rest for requests.
const MAX_PATH: usize = 64 * 1024;
/// The longest side of a page the engine draws (its `pages::MAX_SIDE`): a larger answer is wrong.
const MAX_SIDE: u32 = 8192;
/// The largest file the engine opens (its `pages::MAX_FILE`): it reads it whole.
pub(crate) const MAX_FILE: u64 = 1 << 30;
/// The most pages of a PDF: past it a count is wrong (the largest PDF of the collection has 1 224;
/// the engine keeps the text of the first 2^20 pages only, `text::Kept`). A count past it asked the
/// memory for the sizes of every page at once (`pdf::page_sizes`), and a page past it for a sum
/// past the largest number (the next block of a search).
const MAX_PAGES: u32 = 1 << 20;
/// The longest line the engine says (C.1, audit 15/12): its longest are far shorter (a search's
/// match with a box for each of its lines, the list of a group of layers, tens of KB). Past it the
/// answer is wrong, not read on into the memory until the wait is over.
const MAX_LINE: u64 = 1 << 20;
/// A PDF that asks a password to be opened.
const PASSWORD: &str = "pdf-error-password";
/// The errors about the file itself: the engine is fine and stays open.
const FILE_ERRORS: [&str; 5] = ["pdf-error-read", "pdf-error-open", "pdf-error-password", "pdf-error-page", "pdf-error-size"];

/// The longest password the engine takes (its `protocol::MAX_PASSWORD`).
const MAX_PASSWORD: usize = 1024;

/// How long a request may take: the engine gives up on a page after 20 s, this is the margin.
const WAIT: Duration = Duration::from_secs(30);
/// How long the engine stays open without requests.
const IDLE: Duration = Duration::from_secs(60);
/// How long the engine has to say it is there, and then what it speaks.
const START: Duration = Duration::from_secs(10);
/// The same for the first start of a program: Windows and the antivirus read a file new to them
/// before it runs, and on a slow or busy PC that alone took over 10 s: the engine, just started,
/// was given up and started again outside its box (winvm, 21/12: no hello after 12 s in it).
const FIRST_START: Duration = Duration::from_secs(30);

/// The engine's program: `EYECANSEE_PDF_ENGINE` (to try a build), otherwise the add-on.
fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("EYECANSEE_PDF_ENGINE") {
        return Some(PathBuf::from(p));
    }
    crate::component::PDF.and_then(|c| crate::component::on_disk(&c)).map(crate::win_root::for_a_child)
}

/// The engine is installed and can be used. Asked at every frame: from memory, the disk looked
/// at again only after a download (`component::Presence`).
pub(crate) fn available() -> bool {
    static THERE: crate::component::Presence = crate::component::Presence::new();
    THERE.get(|| program().is_some())
}

fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| Engine::new(WAIT, IDLE))
}

fn missing() -> (String, String) {
    (MISSING.to_string(), String::new())
}

/// The engine here was found not to start for want of protection (`UNSAFE`): known at the first
/// PDF asked, until EyeCanSee is closed. Asked at every frame: the disk is looked at only then.
pub(crate) fn known_unsafe() -> bool {
    let known = engine().unsafe_program.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some();
    known && program().is_some_and(|p| engine().refused(&p))
}

/// The viewer's requests waiting for the engine or being answered: the thumbnails wait for them
/// (`after_viewer`), so that the pages on screen come first (PDF35). A count, not a queue: one
/// thumbnail may slip in between two pages of the viewer.
pub(crate) struct Ahead {
    viewer: Mutex<u32>,
    done: std::sync::Condvar,
}

/// The longest a thumbnail waits for the viewer: a page of the viewer takes 20 s at most.
const BEHIND: Duration = Duration::from_secs(25);

impl Ahead {
    pub(crate) const fn new() -> Self {
        Ahead { viewer: Mutex::new(0), done: std::sync::Condvar::new() }
    }

    /// `ask` for the viewer: the thumbnails wait until it has its answer.
    pub(crate) fn first<T>(&self, ask: impl FnOnce() -> T) -> T {
        *self.viewer.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        // Counted down also when `ask` panics: a thumbnail never waits for a request gone.
        struct Done<'a>(&'a Ahead);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                let mut n = self.0.viewer.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                *n = n.saturating_sub(1);
                self.0.done.notify_all();
            }
        }
        let _done = Done(self);
        ask()
    }

    /// Waits while the viewer has requests (at most `wait`).
    pub(crate) fn after(&self, wait: Duration) {
        let n = self.viewer.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = self.done.wait_timeout_while(n, wait, |n| *n > 0);
    }
}

static AHEAD: Ahead = Ahead::new();

/// `ask` for the viewer, ahead of the thumbnails.
pub(crate) fn for_viewer<T>(ask: impl FnOnce() -> T) -> T {
    AHEAD.first(ask)
}

/// Before a thumbnail: the viewer's requests first.
pub(crate) fn after_viewer() {
    AHEAD.after(BEHIND);
}

/// How many pages the PDF at `path` has.
pub(crate) fn page_count(path: &Path) -> Result<u32, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().count(&program, path)
}

/// The size of a page in points, as `render` draws it (turned by the page's /Rotate); 0 × 0 for a
/// page the engine could not measure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PageSize {
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// The size of every page of the PDF at `path`, without drawing them (for the pages one under the
/// other, PDF35). `Ok(None)`: an engine older than 1.1 (add-on 8193-1), which does not know the
/// request; it stays open and draws as before.
pub(crate) fn page_sizes(path: &Path) -> Result<Option<Vec<PageSize>>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().sizes(&program, path)
}

/// The characters of page `page` of the PDF at `path`, with their boxes (#425). `Ok(None)`: an
/// engine older than 1.2 (add-on 8193-2 or before), which has no text; it stays open.
pub(crate) fn page_chars(path: &Path, page: u32) -> Result<Option<PageText>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().chars(&program, path, page)
}

/// The text to copy from character `from.1` of page `from.0` to character `to.1` (not included)
/// of page `to.0`: fewer pages than asked when the engine stopped, ask again from the next.
/// `Ok(None)`: an engine older than 1.2.
pub(crate) fn page_text(path: &Path, from: (u32, u32), to: (u32, u32)) -> Result<Option<TextBlock>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().text(&program, path, from, to)
}

/// `query` in `count` pages from `first`, case, accents and broken words as Piero chose them
/// (`pdf_text::FIND_FLAGS`): fewer pages than asked when the engine stopped, ask again from the
/// next. `Ok(None)`: an engine older than 1.2.
pub(crate) fn find(path: &Path, first: u32, count: u32, query: &str) -> Result<Option<FoundBlock>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().find(&program, path, first, count, crate::pdf_text::FIND_FLAGS, crate::pdf_text::query(query))
}

/// The password of a PDF that asks one to be opened (PDFPW, #425): in memory only. Never written
/// nor logged: `{:?}` hides it, and it goes to the engine on its input only, never on its
/// command line.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Password(String);

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(…)")
    }
}

impl Password {
    pub(crate) fn new(typed: &str) -> Self {
        Password(typed.to_string())
    }

    /// What was typed, for the stand-in engine of the tests (`pdf::fake`).
    #[cfg(test)]
    pub(crate) fn typed_for_tests(&self) -> &str {
        &self.0
    }

    /// One the engine reads: within its limit, without a NUL (the engine refuses it).
    fn sendable(&self) -> bool {
        self.0.len() <= MAX_PASSWORD && !self.0.contains('\0')
    }
}

/// What a password did to a PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unlocked {
    /// It opens the PDF (or the PDF asks none): the engine keeps it for that file.
    Open,
    Wrong,
    /// An engine older than 1.4 (add-on 8193-5), which takes no password.
    OldEngine,
}

/// Opens the PDF at `path` with `password` (PDFPW): kept for it while EyeCanSee stays open.
pub(crate) fn unlock(path: &Path, password: &Password) -> Result<Unlocked, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().unlock(&program, path, password)
}

/// Whether a password opened the PDF at `path` (`unlock`): of it nothing goes on disk.
pub(crate) fn unlocked(path: &Path) -> bool {
    engine().has_password(path)
}

/// The password of the PDF at `path` forgotten: a copy of a phone's or a server's, deleted.
pub(crate) fn forget(path: &Path) {
    engine().passwords().remove(path);
}

/// The layers of the PDF at `path` (PDF38). `Ok(None)`: an engine older than 1.3.
pub(crate) fn layers(path: &Path) -> Result<Option<crate::pdf_layers::Layers>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().layers(&program, path)
}

/// Whether the owner of the PDF at `path` allows printing it (PST, engine 1.4: bit 3 of /P).
/// `Ok(None)`: an engine older than 1.4, which does not say.
pub(crate) fn print_allowed(path: &Path) -> Result<Option<bool>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    match engine().ask(&program, "permissions", path)? {
        Answer::Permissions { print } => Ok(Some(print)),
        Answer::Unknown => Ok(None),
        _ => Err(failed("not the permissions")),
    }
}

/// `render` with the layers `hidden` off and the others on (PDF38). `Ok(None)`: an engine older
/// than 1.3.
pub(crate) fn render_hiding(path: &Path, page: u32, max_side: u32, hidden: &[u32]) -> Result<Option<image::RgbaImage>, (String, String)> {
    let program = program().ok_or_else(missing)?;
    let hidden: Vec<String> = hidden.iter().map(u32::to_string).collect();
    match engine().ask(&program, format!("render {page} {max_side} hide {}", hidden.join(" ")).trim_end(), path)? {
        Answer::Image(i) => Ok(Some(i)),
        Answer::Unknown => Ok(None),
        _ => Err(failed("not an image")),
    }
}

/// Page `page` (from 0) of the PDF at `path`, at most `max_side` pixels on its longer side.
pub(crate) fn render(path: &Path, page: u32, max_side: u32) -> Result<image::RgbaImage, (String, String)> {
    let program = program().ok_or_else(missing)?;
    engine().draw(&program, path, page, max_side)
}

fn failed(detail: impl std::fmt::Display) -> (String, String) {
    (FAILED.to_string(), detail.to_string())
}

/// What the engine says, as its reader passes it on.
enum Said {
    Ready,
    Answer(Answer),
    /// `error <code> <detail>`.
    Error(String, String),
    /// It ended, or said something that is not in the protocol: it is not listened to any more.
    Gone(String),
}

enum Answer {
    Pages(u32),
    Image(image::RgbaImage),
    Sizes(Vec<PageSize>),
    /// From engine 1.2 (`text`).
    Chars(PageText),
    Text(TextBlock),
    Found(FoundBlock),
    /// From engine 1.3 (PDF38).
    Layers(crate::pdf_layers::Layers),
    /// From engine 1.4 (PST): whether the owner allows printing (copying comes with the text).
    Permissions { print: bool },
    /// The engine does not know the request (`UNKNOWN_REQUEST`).
    Unknown,
    /// The version of the protocol it speaks (`given::speaks_2`), and whether its PDFium is loaded
    /// (`None`: not said).
    Protocol(u32, Option<bool>),
    /// A file given, of so many bytes (protocol 2, `given::give`).
    Given(u64),
}

/// The engine while it runs.
struct Running {
    program: PathBuf,
    child: container::Process,
    /// What holds it in (`win_job`); it ends with this too.
    #[cfg(windows)]
    job: Option<crate::win_job::Job>,
    input: File,
    said: Receiver<Said>,
    /// The files given, when it speaks protocol 2 (`given`); `None`: it reads the paths.
    given: Option<given::Given>,
    last: Instant,
    /// Which start this is: the idle closer of an earlier one leaves it alone.
    start: u64,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Our own child, by its handle: nothing else is stopped.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) struct Engine {
    running: Mutex<Option<Running>>,
    /// The passwords that opened PDFs (`unlock`), by path: given again to an engine started since
    /// (it ended idle, or on a file), at the first `error password` about that path.
    passwords: Mutex<HashMap<PathBuf, Password>>,
    /// The program that ended for want of protection (`UNSAFE`): not started again, as nothing
    /// changes while the system runs. Another one (the add-on updated) is tried.
    unsafe_program: Mutex<Option<PathBuf>>,
    /// The program started last: another one, or the first, has `first_start` to say its hello.
    known: Mutex<Option<PathBuf>>,
    /// Where the engine is started (`container::boxed`).
    place: fn(&mut Command) -> container::Boxed,
    starts: std::sync::atomic::AtomicU64,
    wait: Duration,
    idle: Duration,
    /// `FIRST_START` and `START`.
    first_start: Duration,
    later_start: Duration,
}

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
    pub(crate) fn new(wait: Duration, idle: Duration) -> Self {
        Engine { running: Mutex::new(None), passwords: Mutex::new(HashMap::new()), unsafe_program: Mutex::new(None), known: Mutex::new(None), place: container::boxed, starts: std::sync::atomic::AtomicU64::new(0), wait, idle, first_start: FIRST_START, later_start: START }
    }

    fn passwords(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Password>> {
        self.passwords.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn has_password(&self, path: &Path) -> bool {
        self.passwords().contains_key(path)
    }

    /// `password` for the PDF at `path`: kept before it is sent, so that what the engine draws
    /// with it is known as such (`unlocked`) from the start, and dropped when it does not open it.
    fn unlock(&'static self, program: &Path, path: &Path, password: &Password) -> Result<Unlocked, (String, String)> {
        if !password.sendable() || password.0.len() + path_bytes(path)?.len() > MAX_PATH {
            return Ok(Unlocked::Wrong);
        }
        let before = self.passwords().insert(path.to_path_buf(), password.clone());
        let said = self.ask_once(program, &format!("unlock {}", password.0.len()), password.0.as_bytes(), path);
        let unlocked = match said {
            Ok(Answer::Pages(_)) => Ok(Unlocked::Open),
            Ok(Answer::Unknown) => Ok(Unlocked::OldEngine),
            Err((id, _)) if id == PASSWORD => Ok(Unlocked::Wrong),
            Ok(_) => Err(failed("not a count")),
            Err(e) => Err(e),
        };
        if unlocked != Ok(Unlocked::Open) {
            let mut kept = self.passwords();
            match before {
                Some(b) => kept.insert(path.to_path_buf(), b),
                None => kept.remove(path),
            };
        }
        unlocked
    }

    fn count(&'static self, program: &Path, path: &Path) -> Result<u32, (String, String)> {
        match self.ask(program, "pages", path)? {
            Answer::Pages(n) => Ok(n),
            _ => Err(failed("not a count")),
        }
    }

    fn draw(&'static self, program: &Path, path: &Path, page: u32, max_side: u32) -> Result<image::RgbaImage, (String, String)> {
        match self.ask(program, &format!("render {page} {max_side}"), path)? {
            Answer::Image(i) => Ok(i),
            _ => Err(failed("not an image")),
        }
    }

    fn sizes(&'static self, program: &Path, path: &Path) -> Result<Option<Vec<PageSize>>, (String, String)> {
        match self.ask(program, "sizes", path)? {
            Answer::Sizes(s) => Ok(Some(s)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not the sizes of the pages")),
        }
    }

    fn layers(&'static self, program: &Path, path: &Path) -> Result<Option<crate::pdf_layers::Layers>, (String, String)> {
        match self.ask(program, "layers", path)? {
            Answer::Layers(l) => Ok(Some(l)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not the layers")),
        }
    }

    fn chars(&'static self, program: &Path, path: &Path, page: u32) -> Result<Option<PageText>, (String, String)> {
        match self.ask(program, &format!("chars {page}"), path)? {
            Answer::Chars(c) => Ok(Some(c)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not the characters of a page")),
        }
    }

    fn text(&'static self, program: &Path, path: &Path, from: (u32, u32), to: (u32, u32)) -> Result<Option<TextBlock>, (String, String)> {
        match self.ask(program, &format!("text {} {} {} {}", from.0, from.1, to.0, to.1), path)? {
            Answer::Text(t) => Ok(Some(t)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not the text of pages")),
        }
    }

    /// `query` (at most `pdf_text::MAX_QUERY` bytes) in `count` pages from `first`, with `flags`.
    /// Query and path together within `MAX_PATH`, which an older engine reads past: refused
    /// before they are sent.
    fn find(&'static self, program: &Path, path: &Path, first: u32, count: u32, flags: u32, query: &str) -> Result<Option<FoundBlock>, (String, String)> {
        if query.len() > crate::pdf_text::MAX_QUERY || query.len() + path_bytes(path)?.len() > MAX_PATH {
            return Err(("pdf-error-read".to_string(), "query or path too long".to_string()));
        }
        match self.ask_with(program, &format!("find {first} {count} {flags} {}", query.len()), query.as_bytes(), path)? {
            Answer::Found(f) => Ok(Some(f)),
            Answer::Unknown => Ok(None),
            _ => Err(failed("not what was found")),
        }
    }

    /// Sends `words` and `path` to the engine `program` (started if needed) and waits for its
    /// answer. An engine that ended between two requests is started again and asked again; one
    /// that ends on this request is not (the same file would end it again): the next request
    /// starts it.
    fn ask(&'static self, program: &Path, words: &str, path: &Path) -> Result<Answer, (String, String)> {
        self.ask_with(program, words, b"", path)
    }

    /// `ask` with `before` sent ahead of the path, counted in the length (`find`'s query). A PDF
    /// opened with a password (`unlock`) that the engine does not know any more (one started
    /// since) gets it again, and the request is asked again.
    fn ask_with(&'static self, program: &Path, words: &str, before: &[u8], path: &Path) -> Result<Answer, (String, String)> {
        let answer = self.ask_once(program, words, before, path);
        if !matches!(&answer, Err((id, _)) if id == PASSWORD) {
            return answer;
        }
        let Some(password) = self.passwords().get(path).cloned() else { return answer };
        match self.ask_once(program, &format!("unlock {}", password.0.len()), password.0.as_bytes(), path) {
            Ok(Answer::Pages(_)) => self.ask_once(program, words, before, path),
            _ => answer,
        }
    }

    /// `ask_with`, once.
    fn ask_once(&'static self, program: &Path, words: &str, before: &[u8], path: &Path) -> Result<Answer, (String, String)> {
        let raw = [before, &path_bytes(path)?].concat();
        // Past it the engine would take the rest for requests: the path of a file given too (`file`).
        if raw.len() > MAX_PATH {
            return Err(("pdf-error-read".to_string(), "path too long".to_string()));
        }
        let mut running = self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Another program (the add-on was updated) or an engine that has ended: a new one.
        if running.as_mut().is_some_and(|r| r.program != program || !matches!(r.child.try_wait(), Ok(None))) {
            *running = None;
        }
        let mut said = None;
        for _ in 0..2 {
            if running.is_none() {
                *running = Some(self.start(program)?);
            }
            let r = running.as_mut().expect("started");
            match self.exchange(r, words, &raw, path) {
                Ok(s) => {
                    said = Some(s);
                    break;
                }
                // It has ended: started again.
                Err(given::NotGiven::Gone) => *running = None,
                Err(given::NotGiven::File(e)) => return Err(e),
                Err(given::NotGiven::OutOfStep(e)) => {
                    *running = None;
                    return Err(e);
                }
            }
        }
        let Some(said) = said else { return Err(failed("the engine does not take requests")) };
        let r = running.as_mut().expect("started");
        r.last = Instant::now();
        let result = match said {
            Ok(Said::Answer(a)) => return Ok(a),
            // An older engine: it read the whole request and goes on.
            Ok(Said::Error(code, detail)) if code == "request" && detail.starts_with(UNKNOWN_REQUEST) => return Ok(Answer::Unknown),
            Ok(Said::Error(code, detail)) if code == NO_PDFIUM => {
                log!("pdf engine: no text: {detail}");
                return Ok(Answer::Unknown);
            }
            Ok(Said::Error(code, detail)) => Err(error_id(&code, detail)),
            Ok(Said::Ready) => Err(failed("said hello twice")),
            Ok(Said::Gone(why)) => Err(failed(why)),
            Err(RecvTimeoutError::Timeout) => Err(("pdf-error-timeout".to_string(), self.wait.as_secs().to_string())),
            Err(RecvTimeoutError::Disconnected) => Err(failed("the engine ended")),
        };
        // After anything but an error about the file (a timeout, an engine gone), a new engine.
        if !matches!(&result, Err((id, _)) if FILE_ERRORS.contains(&id.as_str())) {
            *running = None;
        }
        result
    }

    /// Sends the request to `r` and waits for what it says; to an engine speaking protocol 2 the file
    /// at `path` first, when it has not got it as it is now, and again once when it says it let it go
    /// (`given::ABSENT`). `NotGiven::Gone`: it did not take the request.
    fn exchange(&self, r: &mut Running, words: &str, raw: &[u8], path: &Path) -> Result<Result<Said, RecvTimeoutError>, given::NotGiven> {
        let raw_path = path_bytes(path).map_err(given::NotGiven::File)?;
        let mut again = false;
        loop {
            if let Some(files) = &mut r.given {
                given::give(&mut r.input, &r.said, files, path, &raw_path, again, self.wait)?;
            }
            send(&mut r.input, words, raw).map_err(|_| given::NotGiven::Gone)?;
            let said = r.said.recv_timeout(self.wait);
            if again || r.given.is_none() || !matches!(&said, Ok(Said::Error(code, _)) if code == given::ABSENT) {
                return Ok(said);
            }
            again = true;
        }
    }

    /// `program` is the one that would not start unprotected (`unsafe_program`).
    fn refused(&self, program: &Path) -> bool {
        self.unsafe_program.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_deref() == Some(program)
    }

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
    fn start(&'static self, program: &Path) -> Result<Running, (String, String)> {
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
        let (tx, said) = std::sync::mpsc::channel();
        let start = self.starts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let mut r = Running {
            program: program.to_path_buf(),
            child,
            #[cfg(windows)]
            job,
            input,
            said,
            given: None,
            last: Instant::now(),
            start,
        };
        std::thread::Builder::new().name("pdf-engine-reader".into()).spawn(move || listen(BufReader::new(output), &tx)).map_err(failed)?;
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
            Ok(Some(false)) if r.child.boxed => return Err(container::Start::Unboxed("PDFium does not start there".into())),
            Ok(Some(_)) => r.given = Some(given::Given::new()),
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
            let mut running = self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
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

    /// The engine's process, while it runs.
    #[cfg(test)]
    fn pid(&self) -> Option<u32> {
        self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map(|r| r.child.id())
    }
}

/// The Fluent id of the engine's error `code`. The engine's words go to the log: a PDF that
/// does not open is said without them (PDFE, Piero 7/12: "PdfiumLibraryInternalError(FormatError)").
fn error_id(code: &str, detail: String) -> (String, String) {
    log!("pdf engine: error {code}: {detail}");
    let id = match code {
        "read" => "pdf-error-read",
        "password" => "pdf-error-password",
        "page" => "pdf-error-page",
        // Past the engine's largest file (1 GB), said apart: not "damaged" (PM.4, audit 8/12).
        "size" => "pdf-error-size",
        "timeout" => "pdf-error-timeout",
        // The engine did not understand: what follows may be out of step, a new engine next time.
        "request" => return failed(format!("request: {detail}")),
        // A file given again and still not there (protocol 2): an engine that is wrong.
        given::ABSENT => return failed(format!("{code}: {detail}")),
        // open, panic and what a newer engine may say.
        _ => return ("pdf-error-open".to_string(), if detail.is_empty() { code.to_string() } else { format!("{code}: {detail}") }),
    };
    (id.to_string(), detail)
}

/// Whether the engine opens a file of `len` bytes; otherwise its error, as the engine says it
/// (`error size <len> bytes`): a PDF of a phone or a server is not read nor copied for it (PV.1).
pub(crate) fn fits(len: u64) -> Result<(), (String, String)> {
    if len > MAX_FILE { Err(error_id("size", format!("{len} bytes"))) } else { Ok(()) }
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> Result<Vec<u8>, (String, String)> {
    use std::os::unix::ffi::OsStrExt;
    Ok(path.as_os_str().as_bytes().to_vec())
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Result<Vec<u8>, (String, String)> {
    path.to_str().map(|s| s.as_bytes().to_vec()).ok_or_else(|| ("pdf-error-read".to_string(), path.display().to_string()))
}

fn send(input: &mut File, words: &str, path: &[u8]) -> std::io::Result<()> {
    let mut request = format!("{words} {}\n", path.len()).into_bytes();
    request.extend_from_slice(path);
    input.write_all(&request)?;
    input.flush()
}

#[cfg(test)]
mod tests;

#[cfg(all(test, windows))]
mod job_tests;

#[cfg(all(test, windows))]
mod appcontainer_tests;
