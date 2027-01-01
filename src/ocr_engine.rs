//! The text of a picture (OCR, #507), without windows: Tesseract, a program of its own downloaded
//! as an add-on (`component::OCR`, `tools/build-tesseract-linux.sh`), started for one page at a time
//! and given its pixels. It gives back the text (`text`), the text as an invisible layer to lay over
//! a page that is already there (`text_layer`), the picture with its text in a new PDF
//! (`searchable`), or how the page is turned (`turn`).
//!
//! The functions block: one page each, on a thread of the caller, who decides how many at once (the
//! engine works on one thread). Errors are `(Fluent id, detail)`, and `CANCELLED`.
//!
//! Tesseract reads what it does not know as a picture as a list of files to open: it is only given
//! the pixels decoded here, as a PNM made here on its standard input, or a file made here
//! (`Picture`). That it ended with 0 is not enough: it does so also without one of the languages. So
//! the languages are looked for first, and what it said and the end of a PDF are looked at.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use image::DynamicImage;

use crate::source::Error;

/// The error without the engine.
pub(crate) const MISSING: &str = "ocr-engine-missing";
/// The engine did not start, ended halfway or answered nonsense.
pub(crate) const FAILED: &str = "ocr-engine-failed";
/// A language is not on this computer, or the engine cannot read its file; the detail is its name
/// as the engine has it (`ita`, `script/Latin`).
pub(crate) const LANGUAGE: &str = "ocr-language-failed";
/// More pixels than are read, or more memory than `MEMORY_CAP`.
pub(crate) const TOO_LARGE: &str = "ocr-too-large";
/// The page took longer than its time (`wait`).
pub(crate) const TIMEOUT: &str = "ocr-timeout";
/// Stopped by its `cancel`: nothing to say, so not a Fluent id.
pub(crate) const CANCELLED: &str = "cancelled";

/// The longest side Tesseract takes.
const MAX_SIDE: u32 = 32_767;
/// The most pixels: in colour they take the engine 3.3 GB (13.5 bytes each, 4.7 in grey: measured on
/// 1/1/2027).
const MAX_PIXELS: u64 = 250_000_000;
/// The most memory the engine may take, as the CAD engine.
const MEMORY_CAP: u64 = crate::occt_engine::MEMORY_CAP;
/// The most bytes of an answer besides the picture in it: the text of a page is some KB.
const MAX_ANSWER: u64 = 64 << 20;
/// The most that is kept of what it says on its standard error.
const MAX_SAID: u64 = 1 << 20;
/// How often `cancel` is looked at.
const TICK: Duration = Duration::from_millis(50);

/// Under this confidence the page is left as it is (`turn`). Measured on 1/1/2027 on 1568 pages made
/// for it, in fourteen writings, from one line to thirty-five, clean and with noise up to past what
/// can be read: from 5 on, 2 would be turned wrong, from 3 on 20, from 2 on 60; of the clean ones with
/// three lines or more, 238 of 280 are put right. Pages without text stay under 2.1.
const SURE: f32 = 5.0;

/// A picture to read, as it is seen: already turned as its EXIF says.
#[derive(Clone, Copy)]
pub(crate) struct Page<'a> {
    pub(crate) image: &'a DynamicImage,
    /// Its resolution: the PDFs measure its pixels × 72 / `dpi` points.
    pub(crate) dpi: u32,
}

/// The languages to read a page in.
#[derive(Clone, Copy)]
pub(crate) struct Languages<'a> {
    /// The folder of their files.
    pub(crate) folder: &'a Path,
    /// Their names as the engine has them (`ita`, `script/Latin`), the main one first.
    pub(crate) names: &'a [String],
}

/// How a page is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    /// The degrees clockwise that put it upright: 0, 90, 180 or 270.
    pub(crate) clockwise: u16,
    /// How sure the engine is: `SURE` or more.
    pub(crate) confidence: f32,
}

/// The engine's program: `EYECANSEE_OCR_ENGINE` (to try a build), otherwise the add-on.
fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("EYECANSEE_OCR_ENGINE") {
        return Some(PathBuf::from(p));
    }
    crate::component::OCR.and_then(|c| crate::component::on_disk(&c)).map(crate::win_root::for_a_child)
}

/// The engine is installed. Asked at every frame: from memory (`component::Presence`).
pub(crate) fn available() -> bool {
    static THERE: crate::component::Presence = crate::component::Presence::new();
    THERE.get(|| program().is_some())
}

/// The text of `page`, its lines and paragraphs as the engine finds them; empty for a page without.
pub(crate) fn text(page: Page, languages: Languages, cancel: &AtomicBool) -> Result<String, Error> {
    Engine::here()?.text(page, languages, cancel)
}

/// A PDF of one page as large as `page`, with its text only, invisible, each word where it is in the
/// picture: to lay over a page that is already there.
pub(crate) fn text_layer(page: Page, languages: Languages, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
    Engine::here()?.text_layer(page, languages, cancel)
}

/// A PDF of one page: `page` with its text over it, invisible. `jpeg`: the file it was decoded from,
/// if it is a JPEG, which goes into the PDF as it is, its metadata too, when a PDF shows it as the
/// picture is seen (`goes_as_it_is`); otherwise the pixels, without loss.
pub(crate) fn searchable(page: Page, jpeg: Option<&[u8]>, languages: Languages, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
    Engine::here()?.searchable(page, jpeg, languages, cancel)
}

/// How `page` is turned, by quarters; `None` when it cannot be told: too little text, or too little
/// sure. Needs no language.
pub(crate) fn turn(page: Page, cancel: &AtomicBool) -> Result<Option<Turn>, Error> {
    Engine::here()?.turn(page, cancel)
}

/// How long a page of `pixels` may take: a safety net for an engine that never ends. An A4 page at
/// 300 dpi (9 million) full of the smallest text took 30 s on a fast computer, and has 5 minutes.
fn wait(pixels: u64) -> Duration {
    Duration::from_secs((60 + pixels * 30 / 1_000_000).min(1800))
}

/// The start of the names of the files made for the engine, by which those left by a copy of the app
/// closed by force are found again (`temp_file::remove_old_copies`).
pub(crate) fn temp_prefix() -> String {
    format!("{}-ocr-", crate::test_copy::NAME)
}

fn failed(detail: impl std::fmt::Display) -> Error {
    (FAILED, detail.to_string())
}

/// What the engine is given to read.
enum Input<'a> {
    /// The header of a PNM and its pixels, on the standard input.
    Pixels(String, &'a [u8]),
    /// A file made here.
    File(&'a Path),
}

/// What an engine that ended by itself said.
struct Said {
    status: ExitStatus,
    out: Vec<u8>,
    err: String,
}

/// The engine found once for many pages (`ocr_job`), its functions those of this module.
#[derive(Clone)]
pub(crate) struct Engine {
    program: PathBuf,
    cap: u64,
    wait: fn(u64) -> Duration,
}

impl Engine {
    pub(crate) fn here() -> Result<Engine, Error> {
        let program = program().ok_or_else(|| (MISSING, String::new()))?;
        Ok(Engine { program, cap: MEMORY_CAP, wait })
    }

    pub(crate) fn text(&self, page: Page, languages: Languages, cancel: &AtomicBool) -> Result<String, Error> {
        // Without it a space goes after each word found, also in Japanese, Chinese and Thai, which
        // have none; with it only where there is one.
        let out = self.read(page, languages, &["preserve_interword_spaces=1"], cancel)?;
        // Nothing marks the end of a text, and a page without text is nothing at all.
        let text = std::str::from_utf8(&out).map_err(failed)?;
        Ok(one_space(text.trim_end()))
    }

    pub(crate) fn text_layer(&self, page: Page, languages: Languages, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        whole_pdf(self.read(page, languages, &["tessedit_create_pdf=1", "textonly_pdf=1"], cancel)?)
    }

    /// What the engine answers, with the `settings`, for `page` on its standard input.
    fn read(&self, page: Page, languages: Languages, settings: &[&str], cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let names = checked(languages)?;
        let image = pixels(page, cancel)?;
        self.answer(pnm(&image), page, (languages.folder, &names), settings, MAX_ANSWER, cancel)
    }

    fn searchable(&self, page: Page, jpeg: Option<&[u8]>, languages: Languages, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let names = checked(languages)?;
        fits(page)?;
        // In a file, not on the standard input: a picture that comes from there is compressed again,
        // with loss. A file's JPEG, or the pixels of its PNG, go into the PDF as they are.
        let picture = match jpeg.filter(|j| goes_as_it_is(j, page.image)) {
            Some(jpeg) => Picture::new("jpg", jpeg)?,
            None => {
                let image = pixels(page, cancel)?;
                Picture::new("png", &png(&image)?)?
            }
        };
        let most = picture.len + MAX_ANSWER;
        whole_pdf(self.answer(Input::File(&picture.path), page, (languages.folder, &names), &["tessedit_create_pdf=1"], most, cancel)?)
    }

    pub(crate) fn turn(&self, page: Page, cancel: &AtomicBool) -> Result<Option<Turn>, Error> {
        // `osd.traineddata`, which is not a language, comes with the program.
        let folder = self.program.parent().unwrap_or(Path::new("."));
        let image = pixels(page, cancel)?;
        let said = self.run(&arguments(OsStr::new("-"), folder, page.dpi, &["--psm", "0"]), pnm(&image), page, MAX_ANSWER, cancel)?;
        if !said.status.success() && said.err.contains("Too few characters") {
            return Ok(None);
        }
        let turn = turned(&String::from_utf8_lossy(&self.good(said)?)).ok_or_else(|| failed("not how a page is turned"))?;
        log!("ocr engine: {turn:?}");
        Ok((turn.confidence >= SURE).then_some(turn))
    }

    /// `run` for the text of a page, its answer good (`good`).
    fn answer(&self, input: Input, page: Page, (folder, names): (&Path, &str), settings: &[&str], most: u64, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let file = match input {
            Input::Pixels(..) => OsStr::new("-"),
            Input::File(path) => path.as_os_str(),
        };
        let more: Vec<&str> = ["-l", names].into_iter().chain(settings.iter().flat_map(|s| ["-c", s])).collect();
        self.good(self.run(&arguments(file, folder, page.dpi, &more), input, page, most, cancel)?)
    }

    /// The answer of an engine that did all it was asked, by all it says.
    fn good(&self, said: Said) -> Result<Vec<u8>, Error> {
        if !said.err.trim().is_empty() {
            log!("ocr engine: {}: {}", said.status, said.err.trim());
        }
        // It goes on without a language when it has another.
        if let Some((_, rest)) = said.err.split_once("Failed loading language '") {
            let name = rest.split('\'').next().unwrap_or_default();
            // `turn`'s own file, not one of the user's languages: the add-on is damaged.
            return Err(if name == "osd" { failed("osd.traineddata") } else { (LANGUAGE, name.to_string()) });
        }
        // Tesseract's words, and Leptonica's (`malloc fail`, `calloc fail`).
        if said.err.contains("bad_alloc") || said.err.contains("alloc fail") {
            return Err((TOO_LARGE, String::new()));
        }
        if !said.status.success() {
            return Err(failed(format_args!("{}: {}", said.status, said.err.trim())));
        }
        Ok(said.out)
    }

    /// The engine started with `args` on `input`, and waited for. Stopped when `cancel` says so, past
    /// its time (`wait`), or past `most` bytes of answer.
    fn run(&self, args: &[OsString], input: Input, page: Page, most: u64, cancel: &AtomicBool) -> Result<Said, Error> {
        let mut cmd = Command::new(&self.program);
        // Where the system's Tesseract has its languages: not ours.
        cmd.args(args).env_remove("TESSDATA_PREFIX").stderr(Stdio::piped()).stdout(Stdio::piped());
        cmd.stdin(if matches!(input, Input::Pixels(..)) { Stdio::piped() } else { Stdio::null() });
        // It dies with this thread, has no more memory than `cap`, leaves no core dump, opens no console.
        crate::occt_engine::held(&mut cmd, self.cap);
        let stop = Stop { cancel, start: Instant::now(), wait: (self.wait)(count(page.image)) };
        let child = cmd.spawn().map_err(|e| failed(format_args!("{} did not start: {e}", self.program.display())))?;
        #[cfg(windows)]
        let job = crate::win_job::hold("ocr engine", &child, Some(self.cap));
        let mut engine = crate::occt_engine::Running {
            child,
            #[cfg(windows)]
            job,
        };
        let (stdin, stdout, stderr) = (engine.child.stdin.take(), engine.child.stdout.take().expect("piped"), engine.child.stderr.take().expect("piped"));
        // All three at once: one that waits for the other would stop them both.
        std::thread::scope(|s| {
            if let (Some(mut to), Input::Pixels(header, pixels)) = (stdin, input) {
                // An error is an engine that has ended: its end says why.
                s.spawn(move || to.write_all(header.as_bytes()).and_then(|()| to.write_all(pixels)));
            }
            let err = s.spawn(move || said_aside(stderr));
            let (tx, answer) = std::sync::mpsc::channel();
            s.spawn(move || tx.send(up_to(stdout, most)));
            let ended = until_its_end(&mut engine, &answer, &stop);
            if ended.is_err() {
                // Now, not once the threads have ended: they read until it does.
                let _ = engine.child.kill();
            }
            let (out, status) = ended?;
            Ok(Said { status, out, err: err.join().unwrap_or_default() })
        })
    }
}

/// When an engine at work is to be stopped.
struct Stop<'a> {
    cancel: &'a AtomicBool,
    start: Instant,
    wait: Duration,
}

impl Stop<'_> {
    fn check(&self) -> Result<(), Error> {
        stopped(self.cancel)?;
        if self.start.elapsed() >= self.wait {
            log!("ocr engine: stopped after {:.1?}", self.start.elapsed());
            return Err((TIMEOUT, String::new()));
        }
        Ok(())
    }
}

fn stopped(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) { Err((CANCELLED, String::new())) } else { Ok(()) }
}

/// The whole answer and how the engine ended, unless it is to be stopped first.
fn until_its_end(engine: &mut crate::occt_engine::Running, answer: &std::sync::mpsc::Receiver<Result<Vec<u8>, String>>, stop: &Stop) -> Result<(Vec<u8>, ExitStatus), Error> {
    let out = loop {
        match answer.recv_timeout(TICK) {
            Ok(out) => break out.map_err(failed)?,
            Err(RecvTimeoutError::Timeout) => stop.check()?,
            Err(RecvTimeoutError::Disconnected) => return Err(failed("its reader ended")),
        }
    };
    // Its answer has ended, it is about to.
    loop {
        if let Some(status) = engine.child.try_wait().map_err(failed)? {
            stopped(stop.cancel)?;
            return Ok((out, status));
        }
        stop.check()?;
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// All that `output` says, or an error past `most` bytes.
fn up_to(output: impl Read, most: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    output.take(most + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > most { Err(format!("more than {most} bytes of answer")) } else { Ok(out) }
}

/// The first `MAX_SAID` bytes of `output`; the rest is read all the same, or the engine would wait.
fn said_aside(mut output: impl Read) -> String {
    let mut said = Vec::new();
    let _ = output.by_ref().take(MAX_SAID).read_to_end(&mut said);
    let _ = std::io::copy(&mut output, &mut std::io::sink());
    String::from_utf8_lossy(&said).into_owned()
}

/// `text` with one space where the engine, asked to keep them, puts several for a wide gap.
fn one_space(text: &str) -> String {
    let mut one = String::with_capacity(text.len());
    for c in text.chars() {
        if c != ' ' || !one.ends_with(' ') {
            one.push(c);
        }
    }
    one
}

/// The engine's arguments: `input` read, the answer on its standard output, the languages in `folder`.
fn arguments(input: &OsStr, folder: &Path, dpi: u32, more: &[&str]) -> Vec<OsString> {
    let dpi = dpi.clamp(1, 1_000_000).to_string();
    let first = [input, OsStr::new("-"), OsStr::new("--tessdata-dir"), folder.as_os_str(), OsStr::new("--dpi"), OsStr::new(&dpi)];
    first.into_iter().chain(more.iter().map(OsStr::new)).map(OsStr::to_owned).collect()
}

/// The names of the languages as the engine takes them together (`ita+eng`), each with its file
/// there: it says nothing of one missing when it has another. A name is only letters, digits, `_`
/// and `/`: nothing the engine reads otherwise (`+`, `~`) or that leads out of the folder.
pub(crate) fn checked(languages: Languages) -> Result<String, Error> {
    for name in languages.names {
        let plain = name.split('/').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        let file = languages.folder.join(format!("{name}.traineddata"));
        if !plain || !file.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
            return Err((LANGUAGE, name.clone()));
        }
    }
    if languages.names.is_empty() { Err((LANGUAGE, String::new())) } else { Ok(languages.names.join("+")) }
}

fn count(image: &DynamicImage) -> u64 {
    u64::from(image.width()) * u64::from(image.height())
}

/// `page` is within what the engine reads.
fn fits(page: Page) -> Result<(), Error> {
    let (w, h) = (page.image.width(), page.image.height());
    match w.min(h) {
        0 => Err(failed("a picture without pixels")),
        _ if w.max(h) > MAX_SIDE || count(page.image) > MAX_PIXELS => Err((TOO_LARGE, format!("{w} × {h}"))),
        _ => Ok(()),
    }
}

/// The pixels the engine is given: 8 bits, the transparency on white. In greys without colours, a
/// third of the time and of the memory less; with them in colour, as it tells apart a text and a
/// background that would be the same grey.
fn pixels<'a>(page: Page<'a>, cancel: &AtomicBool) -> Result<Cow<'a, DynamicImage>, Error> {
    stopped(cancel)?;
    fits(page)?;
    if let DynamicImage::ImageLuma8(_) = page.image {
        return Ok(Cow::Borrowed(page.image));
    }
    let image = crate::encode::pixels(page.image, crate::encode::Format::Jpeg);
    let grey = image.as_rgb8().is_some_and(|i| i.as_raw().as_chunks::<3>().0.iter().all(|[r, g, b]| r == g && g == b));
    Ok(if grey { Cow::Owned(DynamicImage::ImageLuma8(image.to_luma8())) } else { image })
}

/// `image` (`pixels`) as a PNM: nothing to compress, and nothing copied.
fn pnm(image: &DynamicImage) -> Input<'_> {
    let kind = if image.color().has_color() { 6 } else { 5 };
    Input::Pixels(format!("P{kind}\n{} {}\n255\n", image.width(), image.height()), image.as_bytes())
}

/// `image` (`pixels`) as a PNG, whose compressed pixels the PDF takes as they are: compressed as the
/// pictures saved as PDF.
fn png(image: &DynamicImage) -> Result<Vec<u8>, Error> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut file = Vec::new();
    image.write_with_encoder(PngEncoder::new_with_quality(&mut file, CompressionType::Level(6), FilterType::Adaptive)).map_err(failed)?;
    Ok(file)
}

/// Whether the file `jpeg` shows in a PDF what `image`, decoded from it, is: as large, not turned by
/// its EXIF, which a PDF does not read, and of a kind every reader has (`plain_jpeg`: the engine makes
/// no PDF of a CMYK one).
fn goes_as_it_is(jpeg: &[u8], image: &DynamicImage) -> bool {
    crate::encode::pdf::plain_jpeg(jpeg).is_some_and(|(size, _)| size == [image.width(), image.height()]) && crate::transform::exif_turn(jpeg).is_none()
}

/// Whether the `layer` of a page (`text_layer`) has a text: one without is a PDF all the same. Its
/// words are in the content of the page, compressed, each as the codes of its letters with a space
/// after (`[ <00740065006E0020> ] TJ`). One not read so is taken for a page with a text.
pub(crate) fn has_words(layer: &[u8]) -> bool {
    const START: &[u8] = b"stream\n";
    let (mut rest, mut known) = (layer, false);
    while let Some(at) = crate::binary::find(rest, START) {
        rest = &rest[at + START.len()..];
        let mut content = Vec::new();
        // The other streams are the letters of the font, and its table.
        let _ = flate2::read::ZlibDecoder::new(rest).take(MAX_ANSWER).read_to_end(&mut content);
        if !content.starts_with(b"q ") {
            continue;
        }
        known = true;
        let codes = content.split(|b| *b == b'<').skip(1).filter_map(|c| c.split(|b| *b == b'>').next());
        if codes.flat_map(|c| c.chunks(4)).any(|code| ![&b"0020"[..], b"00A0", b"0000"].contains(&code)) {
            return true;
        }
    }
    !known
}

/// A picture in a file of its own for the engine, only the user's, gone when dropped.
struct Picture {
    path: PathBuf,
    len: u64,
}

impl Picture {
    fn new(ext: &str, bytes: &[u8]) -> Result<Picture, Error> {
        let local = |e: std::io::Error| ("error-detail", e.to_string());
        let (path, mut file) = crate::temp_file::create(&temp_prefix(), ext).map_err(local)?;
        let picture = Picture { path, len: bytes.len() as u64 };
        file.write_all(bytes).map_err(local)?;
        Ok(picture)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `pdf`, if it is there from its start to its end.
fn whole_pdf(pdf: Vec<u8>) -> Result<Vec<u8>, Error> {
    if pdf.starts_with(b"%PDF-") && pdf.trim_ascii_end().ends_with(b"%%EOF") { Ok(pdf) } else { Err(failed("the PDF is cut short")) }
}

/// What the engine says of how a page is turned (`--psm 0`): `Rotate` are the degrees clockwise that
/// put it upright.
fn turned(said: &str) -> Option<Turn> {
    let value = |name: &str| said.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':')).map(str::trim);
    let clockwise = value("Rotate")?.parse().ok().filter(|d| matches!(d, 0 | 90 | 180 | 270))?;
    Some(Turn { clockwise, confidence: value("Orientation confidence")?.parse().ok()? })
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(all(test, target_os = "linux"))]
mod live_tests;
