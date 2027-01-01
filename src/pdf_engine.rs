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

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::pdf_text::{FoundBlock, PageText, TextBlock};

mod ahead;
#[cfg(windows)]
mod appcontainer;
mod container;
mod feed;
mod given;
#[expect(dead_code, reason = "the OCR window will ask for them (PDF27)")]
pub(crate) mod ocr;
mod said;
mod start;
mod text;
mod write;
#[cfg(windows)]
mod job;

pub(crate) use ahead::{after_viewer, for_viewer};
pub(crate) use said::read_line;
pub(crate) use write::{NewPdf, Writable, rebuild, writable};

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
const FILE_ERRORS: [&str; 6] = ["pdf-error-read", "pdf-error-open", "pdf-error-password", "pdf-error-page", "pdf-error-size", write::NOT_MADE];

/// The longest password the engine takes (its `protocol::MAX_PASSWORD`).
const MAX_PASSWORD: usize = 1024;

/// How long a request may take: the engine gives up on a page after 20 s, this is the margin.
const WAIT: Duration = Duration::from_secs(30);
/// The same for a new PDF (`write::rebuild`): the engine gives up on it after 120 s.
const REBUILD_WAIT: Duration = Duration::from_secs(130);
/// How long the engine stays open without requests.
const IDLE: Duration = Duration::from_secs(60);
/// How long the engine has to say it is there, and then what it speaks.
const START: Duration = Duration::from_secs(10);
/// The same for the first start of a program: Windows and the antivirus read a file new to them
/// before it runs, and on a slow or busy PC that alone took over 10 s: the engine, just started,
/// was given up and started again outside its box (Windows 11, 21/12: no hello after 12 s in it).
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
    /// From engine 1.5 (`write`).
    Writable(Writable),
    /// A new PDF, and its pages, counted by the engine in it.
    Pdf { pages: u32, new: NewPdf },
    /// From engine 1.7 (`ocr`).
    Letters(ocr::LettersBlock),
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
    input: feed::Feed,
    said: Receiver<Said>,
    /// The files given, when it speaks protocol 2 (`given`); `None`: it reads the paths.
    given: Option<given::Given>,
    /// The protocol both speak; 1 when it does not say.
    protocol: u32,
    /// The PDFs it was asked about: one that was asked about another makes no new PDF
    /// (`ask_once`).
    asked: HashSet<PathBuf>,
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
    /// `REBUILD_WAIT`.
    rebuild_wait: Duration,
    idle: Duration,
    /// `FIRST_START` and `START`.
    first_start: Duration,
    later_start: Duration,
}

impl Engine {
    pub(crate) fn new(wait: Duration, idle: Duration) -> Self {
        Engine { running: Mutex::new(None), passwords: Mutex::new(HashMap::new()), unsafe_program: Mutex::new(None), known: Mutex::new(None), place: container::boxed, starts: std::sync::atomic::AtomicU64::new(0), wait, rebuild_wait: REBUILD_WAIT, idle, first_start: FIRST_START, later_start: START }
    }

    fn passwords(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Password>> {
        self.passwords.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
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
        let said = self.ask_once(&mut self.running(), program, &format!("unlock {}", password.0.len()), password.0.as_bytes(), b"", path);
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
    /// since) gets it again, and the request is asked again; no other PDF is asked about between.
    fn ask_with(&'static self, program: &Path, words: &str, before: &[u8], path: &Path) -> Result<Answer, (String, String)> {
        self.ask_with_body(program, words, before, b"", path)
    }

    /// `ask_with` with `body` after the path, not counted in the length (`ocr::searchable`): only to an
    /// engine that has such requests, `Answer::Unknown` from another.
    fn ask_with_body(&'static self, program: &Path, words: &str, before: &[u8], body: &[u8], path: &Path) -> Result<Answer, (String, String)> {
        let mut running = self.running();
        let answer = self.ask_once(&mut running, program, words, before, body, path);
        if !matches!(&answer, Err((id, _)) if id == PASSWORD) {
            return answer;
        }
        let Some(password) = self.passwords().get(path).cloned() else { return answer };
        match self.ask_once(&mut running, program, &format!("unlock {}", password.0.len()), password.0.as_bytes(), b"", path) {
            Ok(Answer::Pages(_)) => self.ask_once(&mut running, program, words, before, body, path),
            _ => answer,
        }
    }

    /// `ask_with`, once, to the engine `running`. A new PDF is made by one that was asked about no
    /// other PDF: one made to take hold of the engine could write what it likes in this one, saved
    /// over the user's (M30.2, audit 30/12).
    fn ask_once(&'static self, running: &mut Option<Running>, program: &Path, words: &str, before: &[u8], body: &[u8], path: &Path) -> Result<Answer, (String, String)> {
        let raw = [before, &path_bytes(path)?].concat();
        // Past it the engine would take the rest for requests: the path of a file given too (`file`).
        if raw.len() > MAX_PATH {
            return Err(("pdf-error-read".to_string(), "path too long".to_string()));
        }
        let alone = makes_a_pdf(words);
        // Another program (the add-on was updated) or an engine that has ended: a new one.
        if running.as_mut().is_some_and(|r| r.program != program || !matches!(r.child.try_wait(), Ok(None)) || alone && r.asked.iter().any(|p| p != path)) {
            *running = None;
        }
        let mut said = None;
        for _ in 0..2 {
            if running.is_none() {
                *running = Some(self.start(program)?);
            }
            let r = running.as_mut().expect("started");
            if !body.is_empty() && r.protocol < ocr::PROTOCOL {
                return Ok(Answer::Unknown);
            }
            r.asked.insert(path.to_path_buf());
            match self.exchange(r, words, &raw, body, path) {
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
            Ok(Said::Answer(a)) if said::as_asked(words, &a) => return Ok(a),
            Ok(Said::Answer(_)) => Err(failed("not what was asked")),
            // An older engine: it read the whole request and goes on.
            Ok(Said::Error(code, detail)) if code == "request" && detail.starts_with(UNKNOWN_REQUEST) => return Ok(Answer::Unknown),
            Ok(Said::Error(code, detail)) if code == NO_PDFIUM => {
                log!("pdf engine: no text: {detail}");
                return Ok(Answer::Unknown);
            }
            Ok(Said::Error(code, detail)) => Err(error_id(&code, detail)),
            Ok(Said::Ready) => Err(failed("said hello twice")),
            Ok(Said::Gone(why)) => Err(failed(why)),
            Err(RecvTimeoutError::Timeout) => Err(("pdf-error-timeout".to_string(), self.wait_for(words).as_secs().to_string())),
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
    fn exchange(&self, r: &mut Running, words: &str, raw: &[u8], body: &[u8], path: &Path) -> Result<Result<Said, RecvTimeoutError>, given::NotGiven> {
        let raw_path = path_bytes(path).map_err(given::NotGiven::File)?;
        let mut again = false;
        loop {
            if let Some(files) = &mut r.given {
                given::give(&mut r.input, &r.said, files, path, &raw_path, again, self.wait)?;
            }
            r.input.allow(self.wait + given::time_to_read(body.len() as u64));
            send(&mut r.input, words, raw, body).map_err(|e| given::NotGiven::sent(e, |_| given::NotGiven::Gone))?;
            let said = r.said.recv_timeout(self.wait_for(words));
            if again || r.given.is_none() || !matches!(&said, Ok(Said::Error(code, _)) if code == given::ABSENT) {
                return Ok(said);
            }
            again = true;
        }
    }

    /// How long the answer to `words` may take.
    fn wait_for(&self, words: &str) -> Duration {
        if makes_a_pdf(words) { self.rebuild_wait } else { self.wait }
    }

    /// `program` is the one that would not start unprotected (`unsafe_program`).
    fn refused(&self, program: &Path) -> bool {
        self.unsafe_program.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_deref() == Some(program)
    }

    /// The engine's process, while it runs.
    #[cfg(test)]
    fn pid(&self) -> Option<u32> {
        self.running().as_ref().map(|r| r.child.id())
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
        "write" => write::NOT_MADE,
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

/// Whether the request `words` is answered by a new PDF.
fn makes_a_pdf(words: &str) -> bool {
    ["rebuild ", "searchable "].iter().any(|w| words.starts_with(w))
}

fn send(input: &mut feed::Feed, words: &str, path: &[u8], body: &[u8]) -> std::io::Result<()> {
    let mut request = format!("{words} {}\n", path.len()).into_bytes();
    request.extend_from_slice(path);
    input.write_all(&request)?;
    // In pieces: `Feed` copies each.
    body.chunks(64 * 1024).try_for_each(|piece| input.write_all(piece))?;
    input.flush()
}

#[cfg(test)]
mod tests;

#[cfg(all(test, windows))]
mod job_tests;

#[cfg(all(test, windows))]
mod appcontainer_tests;
