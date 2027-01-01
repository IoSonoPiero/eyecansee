//! The text of a picture (OCR, #507), without windows: Tesseract, a program of its own downloaded
//! as an add-on (`component::OCR`, `tools/build-tesseract-*`), started for one page at a time
//! and given its pixels. An `Engine` gives back the text (`text`), the text as an invisible layer to lay
//! over a page that is already there (`text_layer`), or how the page is turned (`turn`).
//!
//! The functions block: one page each, on a thread of the caller, who decides how many at once (the
//! engine works on one thread). Errors are `(Fluent id, detail)`, and `CANCELLED`.
//!
//! Tesseract reads what it does not know as a picture as a list of files to open: it is only given
//! the pixels decoded here, as a PNM or a BMP made here on its standard input (`give`). That it ended
//! with 0 is not enough: it does so also without one of the languages. So the languages are looked for
//! first, and what it said and the end of a PDF are looked at.

use std::borrow::Cow;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use image::DynamicImage;

use crate::source::Error;

mod faint;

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
/// The most bytes of an answer: the text of a page is some KB.
const MAX_ANSWER: u64 = 64 << 20;
/// The most that is kept of what it says on its standard error.
const MAX_SAID: u64 = 1 << 20;
/// How often `cancel` is looked at.
const TICK: Duration = Duration::from_millis(50);

/// Under this confidence how a page is turned is in doubt (`turn`), and for one said to be upside down under
/// `SURE_DOWN`: then it is read both ways (`better_way`). Measured on 1/1/2027 on the 1528 pages of the UNLV
/// series, which are upright, and on 600 turned on purpose: the engine takes an upright page, of numbers or
/// badly printed, for one upside down (twice from 5 on, up to 9.8), and never for one on its side; a turned
/// one for an upright one up to 2.5.
const SURE: f32 = 5.0;
const SURE_DOWN: f32 = 12.0;
/// From this confidence on, of 100, a word read is sure, and a page read upside down has words: with this many
/// letters or more in them.
const SURE_WORD: f32 = 80.0;
const SURE_LETTERS: usize = 20;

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
    /// How sure the engine is: `SURE` or more, or `SURE_DOWN`.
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

/// How long a page of `pixels` may take: a safety net for an engine that never ends. An A4 page at
/// 300 dpi (9 million) full of the smallest text took 30 s on a fast computer, and has 5 minutes.
fn wait(pixels: u64) -> Duration {
    Duration::from_secs((60 + pixels * 30 / 1_000_000).min(1800))
}

fn failed(detail: impl std::fmt::Display) -> Error {
    (FAILED, detail.to_string())
}

/// What an engine that ended by itself said.
struct Said {
    status: ExitStatus,
    out: Vec<u8>,
    err: String,
}

/// A picture with its longest side under this is a photo or a small scan: it is read better larger
/// (`larger`). An A4 page at 300 dpi has 3508.
const SMALL: u32 = 2500;
/// The same for a page not in shadow, by the writing of its languages: the least of theirs (`small`). Measured
/// on 1/1/2027 on clean pages in 23 languages: those whose longest side is 800 gain up to 15 letters in a
/// hundred larger, and from 1700 on none does; but Arabic, Korean, Thai and Bengali lose from 1000 on.
const SMALL_EVEN: u32 = 1700;
const SMALL_EVEN_FEW: u32 = 900;
/// The parts of the longest side of a picture that the window of the local threshold is one of
/// (`local_threshold`): a tenth of an inch on an A4 page.
const WINDOWS: f64 = 35.0;

/// The most pixels the engine is given for a picture of `w` × `h`: those of one in shadow.
pub(crate) fn given(w: u64, h: u64) -> u64 {
    let pixels = w.saturating_mul(h);
    if w.max(h) < u64::from(SMALL) { pixels * 9 / 4 } else { pixels }
}

/// The engine, found once for many pages (`ocr_job`).
#[derive(Clone)]
pub(crate) struct Engine {
    program: PathBuf,
    cap: u64,
    wait: fn(u64) -> Duration,
    /// The picture goes as a BMP (`give`).
    bmp: bool,
}

impl Engine {
    pub(crate) fn here() -> Result<Engine, Error> {
        let program = program().ok_or_else(|| (MISSING, String::new()))?;
        Ok(Engine { program, cap: MEMORY_CAP, wait, bmp: cfg!(windows) })
    }

    /// The text of `page`, its lines and paragraphs as the engine finds them; empty for a page without.
    pub(crate) fn text(&self, page: Page, languages: Languages, cancel: &AtomicBool) -> Result<String, Error> {
        // Without it a space goes after each word found, also in Japanese, Chinese and Thai, which
        // have none; with it only where there is one.
        let count = |out: &[u8]| letters(String::from_utf8_lossy(out).split_whitespace());
        let out = self.read(page, languages, &["preserve_interword_spaces=1", "tessedit_create_txt=1"], count, faint::into_text, cancel)?;
        // Nothing marks the end of a text, and a page without text is nothing at all.
        let text = std::str::from_utf8(&out).map_err(failed)?;
        // On Windows its lines end as Windows' do.
        Ok(one_space(&text.trim_end().replace("\r\n", "\n")))
    }

    /// A PDF of one page as large as `page`, with its text only, invisible, each word where it is in the
    /// picture: to lay over a page that is already there.
    pub(crate) fn text_layer(&self, page: Page, languages: Languages, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let count = |layer: &[u8]| letters(layer_words(layer).unwrap_or_default().iter().map(String::as_str));
        whole_pdf(self.read(page, languages, &["tessedit_create_pdf=1", "textonly_pdf=1"], count, faint::into_layer, cancel)?)
    }

    /// What the engine answers, with the `settings`, for `page`: in shadow (`treated`), the one of its two
    /// answers with more letters (`count`), as on a page of pictures or on a coloured background the treatment
    /// may lose the text; not in shadow, with the lines it misses added by `add` (`faint`).
    fn read(&self, page: Page, languages: Languages, settings: &[&str], count: impl Fn(&[u8]) -> usize, add: faint::Add, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        checked(languages)?;
        let image = pixels(page, cancel)?;
        let page = Page { image: &image, ..page };
        let Some((image, dpi, threshold)) = Engine::treated(&image, page.dpi) else {
            let (image, dpi) = if image.width().max(image.height()) < small(languages.names) { larger(Cow::Borrowed(&image), page.dpi) } else { (Cow::Borrowed(&*image), page.dpi) };
            return self.with_faint(Page { image: &image, dpi }, languages, settings, add, cancel);
        };
        let plain = self.answer(page, languages, settings, &[], cancel)?;
        let treated = self.answer(Page { image: &image, dpi }, languages, settings, &threshold, cancel)?;
        Ok(if count(&treated) >= count(&plain) { treated } else { plain })
    }

    /// What the engine answers for the pixels of `page`, as they are.
    fn answer(&self, page: Page, languages: Languages, settings: &[&str], threshold: &[String], cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let names = checked(languages)?;
        let settings = settings.iter().copied().chain(threshold.iter().map(String::as_str));
        let more: Vec<&str> = ["-l", &names].into_iter().chain(settings.flat_map(|s| ["-c", s])).collect();
        self.good(self.run(languages.folder, &arguments(page.dpi, &more), page, cancel)?)
    }

    /// An `image` in shadow as it is read better, with its resolution and its threshold: a small picture larger,
    /// and its black and white made bit by bit, not with one threshold for the whole page. `None`: an even one.
    /// Measured on 1/1/2027: on pages in shadow in 23 languages it helps them all; on even ones the threshold
    /// helps no writing, and reads Arabic worse; for larger see `small`.
    fn treated<'a>(image: &'a DynamicImage, dpi: u32) -> Option<(Cow<'a, DynamicImage>, u32, Vec<String>)> {
        if !in_shadow(image) {
            return None;
        }
        let (image, dpi) = larger(Cow::Borrowed(image), dpi);
        let threshold = local_threshold(&image, dpi);
        Some((image, dpi, threshold))
    }

    /// The degrees clockwise that put upright a `page` in doubt (`turn`), read as it is and upside down: it is
    /// upside down when it has more than twice the letters in sure words so. One on its side is read by the
    /// engine as it is when its top is on the right, and upside down when it is on the left: most of its words
    /// are then taller than wide. Measured on 1/1/2027 on 500 pages in doubt: an upright page has at most
    /// 0.52 times as many letters upside down, one to be turned at least 4.6 times.
    pub(crate) fn better_way(&self, page: Page, languages: Languages, cancel: &AtomicBool) -> Result<u16, Error> {
        checked(languages)?;
        let image = pixels(page, cancel)?;
        let (image, dpi, threshold) = Engine::treated(&image, page.dpi).unwrap_or((Cow::Borrowed(&image), page.dpi, Vec::new()));
        let sure = |image: &DynamicImage| Ok(sure_letters(&self.answer(Page { image, dpi }, languages, &["tessedit_create_tsv=1"], &threshold, cancel)?));
        let (as_it_is, down) = (sure(&image)?, sure(&image.rotate180())?);
        let on_its_side = |(all, tall): (usize, usize)| all >= SURE_LETTERS && tall * 2 > all;
        Ok(match down.0 >= SURE_LETTERS && down.0 > 2 * as_it_is.0 {
            true if on_its_side(down) => 90,
            true => 180,
            false if on_its_side(as_it_is) => 270,
            false => 0,
        })
    }

    /// How `page` is turned, by quarters; `None` when it is in doubt: too little text, or too little sure.
    /// Needs no language.
    pub(crate) fn turn(&self, page: Page, cancel: &AtomicBool) -> Result<Option<Turn>, Error> {
        // `osd.traineddata`, which is not a language, comes with the program.
        let folder = self.program.parent().unwrap_or(Path::new("."));
        let image = pixels(page, cancel)?;
        let said = self.run(folder, &arguments(page.dpi, &["--psm", "0"]), Page { image: &image, dpi: page.dpi }, cancel)?;
        if !said.status.success() && said.err.contains("Too few characters") {
            return Ok(None);
        }
        let turn = turned(&String::from_utf8_lossy(&self.good(said)?)).ok_or_else(|| failed("not how a page is turned"))?;
        log!("ocr engine: {turn:?}");
        Ok((turn.confidence >= if turn.clockwise == 180 { SURE_DOWN } else { SURE }).then_some(turn))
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
        // Tesseract's words (the second as MSVC says them), and Leptonica's (`malloc fail`, `calloc fail`).
        if ["bad_alloc", "bad allocation", "alloc fail"].iter().any(|w| said.err.contains(w)) {
            return Err((TOO_LARGE, String::new()));
        }
        if !said.status.success() {
            return Err(failed(format_args!("{}: {}", said.status, said.err.trim())));
        }
        Ok(said.out)
    }

    /// The engine started in `folder`, where its languages are, with `args` on the picture of `page`
    /// (`pixels`), and waited for. Stopped when `cancel` says so, past its time (`wait`), or past
    /// `MAX_ANSWER` bytes.
    fn run(&self, folder: &Path, args: &[String], page: Page, cancel: &AtomicBool) -> Result<Said, Error> {
        let mut cmd = Command::new(&self.program);
        // Where the system's Tesseract has its languages: not ours.
        cmd.args(args).current_dir(folder).env_remove("TESSDATA_PREFIX").stdin(Stdio::piped()).stderr(Stdio::piped()).stdout(Stdio::piped());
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
        let (mut stdin, stdout, stderr) = (engine.child.stdin.take().expect("piped"), engine.child.stdout.take().expect("piped"), engine.child.stderr.take().expect("piped"));
        // All three at once: one that waits for the other would stop them both.
        std::thread::scope(|s| {
            // An error is an engine that has ended: its end says why.
            s.spawn(move || give(&mut stdin, page.image, self.bmp));
            let err = s.spawn(move || said_aside(stderr));
            let (tx, answer) = std::sync::mpsc::channel();
            s.spawn(move || tx.send(up_to(stdout, MAX_ANSWER)));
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

/// The engine's arguments: its standard input read, the answer on its output, the languages in the folder
/// it is started in (`run`). Not by its path: on Windows the engine reads its arguments in the system's
/// code page, which has not every letter a user's folder may have.
fn arguments(dpi: u32, more: &[&str]) -> Vec<String> {
    let dpi = dpi.clamp(1, 1_000_000).to_string();
    ["-", "-", "--tessdata-dir", ".", "--dpi", &dpi].iter().chain(more).map(|a| a.to_string()).collect()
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

/// How many blocks a picture of `w` × `h` is made of, across and down, and the middle one of the values of the
/// pixels of each, row after row.
fn middles(w: u32, h: u32, value: impl Fn(u32, u32) -> u8) -> (u32, u32, Vec<u8>) {
    // A sixteenth of the longest side: some lines of text, and of a small picture not the inside of a letter.
    let side = (w.max(h) / 16).max(64);
    let (across, down) = ((w / side).max(1), (h / side).max(1));
    let step = (side / 32).max(1) as usize;
    let middle = |x: u32, y: u32| {
        let rows = (h * y / down..h * (y + 1) / down).step_by(step);
        let mut values: Vec<u8> = rows.flat_map(|y| (w * x / across..w * (x + 1) / across).step_by(step).map(move |x| (x, y))).map(|(x, y)| value(x, y)).collect();
        let middle = values.len() / 2;
        *values.select_nth_unstable(middle).1
    };
    (across, down, (0..down).flat_map(|y| (0..across).map(move |x| (x, y))).map(|(x, y)| middle(x, y)).collect())
}

/// Some of the page is in shadow: the paper of its darkest parts has less than three quarters of the light of
/// the brightest. The paper of a part is the middle grey of a block, which has less ink than paper, whether
/// the text is dark or light. The twentieth part of the blocks at either end is not looked at, as a stain or a
/// small figure, nor those with less than an eighth of the light of the brightest: not paper, but the black
/// edge of a scan or a picture. Measured on 1/1/2027: with one threshold for the whole page the text starts to
/// be lost under 0.7; good scans, of a book of 1860 too, have 0.92 or more; the darkest shadow has 0.17.
fn in_shadow(image: &DynamicImage) -> bool {
    use image::{GenericImageView, Pixel};
    let (w, h) = image.dimensions();
    let (.., mut papers) = middles(w, h, |x, y| image.get_pixel(x, y).to_luma().0[0]);
    papers.sort_unstable();
    let light = u32::from(papers[papers.len() - 1 - papers.len() / 20]);
    papers.retain(|p| u32::from(*p) * 8 >= light);
    u32::from(papers[papers.len() / 20]) * 4 < light * 3
}

/// Under how many pixels of its longest side an even page in the languages `names` is read larger. Not in
/// the writings that were not measured: with one of those, never.
fn small(names: &[String]) -> u32 {
    let of = |name: &String| match name.trim_start_matches("script/") {
        "amh" | "tir" | "bod" | "dzo" | "chr" | "div" | "guj" | "iku" | "kan" | "khm" | "lao" | "mal" | "mya" | "ori" | "pan" | "sin" | "syr" | "tel" | "deu_latf" => 0,
        "Canadian_Aboriginal" | "Cherokee" | "Ethiopic" | "Fraktur" | "Gujarati" | "Gurmukhi" | "Kannada" | "Khmer" | "Lao" | "Malayalam" | "Myanmar" | "Oriya" | "Sinhala" | "Syriac" | "Telugu" | "Thaana" | "Tibetan" => 0,
        vertical if vertical.ends_with("_vert") => 0,
        "ara" | "fas" | "urd" | "pus" | "snd" | "uig" | "kor" | "tha" | "ben" | "asm" | "Arabic" | "Hangul" | "Thai" | "Bengali" => SMALL_EVEN_FEW,
        _ => SMALL_EVEN,
    };
    names.iter().map(of).min().unwrap_or(0)
}

/// A small `image` one and a half times as large, and its resolution with it: the page stays as large as
/// it was, and each word where it was.
fn larger(image: Cow<DynamicImage>, dpi: u32) -> (Cow<DynamicImage>, u32) {
    let more = dpi.saturating_add(dpi / 2);
    if image.width().max(image.height()) >= SMALL || more == dpi {
        return (image, dpi);
    }
    // By the resolutions, which are whole numbers: 175 dpi become 262.
    let side = |v: u32| (f64::from(v) * f64::from(more) / f64::from(dpi)).round() as u32;
    (Cow::Owned(image.resize_exact(side(image.width()), side(image.height()), image::imageops::FilterType::Lanczos3)), more)
}

/// The settings for a threshold of its own (Sauvola's) around each pixel of `image`, in a window the
/// engine takes in inches.
fn local_threshold(image: &DynamicImage, dpi: u32) -> Vec<String> {
    let window = f64::from(image.width().max(image.height())) / WINDOWS / f64::from(dpi.max(1));
    vec!["thresholding_method=2".into(), "thresholding_kfactor=0.2".into(), format!("thresholding_window_size={window:.4}")]
}

/// `image` (`pixels`) written to the engine as a PNM, with nothing to compress nor to copy, or as a
/// `bmp`, row by row: on Windows Leptonica writes a PNM to a temporary file on the disk and reads it
/// from there, and a BMP from the memory.
fn give(engine: &mut impl Write, image: &DynamicImage, bmp: bool) -> std::io::Result<()> {
    let (w, h, channels) = (image.width(), image.height(), if image.color().has_color() { 3 } else { 1 });
    if !bmp {
        engine.write_all(format!("P{}\n{w} {h}\n255\n", if channels == 3 { 6 } else { 5 }).as_bytes())?;
        return engine.write_all(image.as_bytes());
    }
    // Each row ends at a multiple of 4 bytes.
    let (row, head) = ((w * channels).next_multiple_of(4), 54);
    engine.write_all(b"BM")?;
    // The size of the file, where its pixels start, that of the rest of the header, one plane of so many
    // bits; the rest (compression, resolution, colours) is 0: none.
    for field in [head + row * h, 0, head, 40, w, h, 1 | (channels * 8) << 16, 0, 0, 0, 0, 0, 0] {
        engine.write_all(&field.to_le_bytes())?;
    }
    // From the bottom up, blue first.
    let mut line = vec![0; row as usize];
    for pixels in image.as_bytes().chunks_exact((w * channels) as usize).rev() {
        line[..pixels.len()].copy_from_slice(pixels);
        if channels == 3 {
            line[..pixels.len()].as_chunks_mut::<3>().0.iter_mut().for_each(|p| p.swap(0, 2));
        }
        engine.write_all(&line)?;
    }
    Ok(())
}

/// The letters and digits in the `words` of three or more, which are seldom made of stains; in Chinese and
/// Japanese, where a word is often one sign, in all.
fn letters<'a>(words: impl Iterator<Item = &'a str>) -> usize {
    let of = |word: &str| word.chars().filter(|c| c.is_alphanumeric()).count();
    words.map(|w| if of(w) >= 3 || signs(w) { of(w) } else { 0 }).sum()
}

/// A `word` of Chinese or Japanese, which are written also from top to bottom.
fn signs(word: &str) -> bool {
    word.chars().any(|c| c >= '\u{2E80}')
}

/// The words of an answer as a table, by the twelve columns of their rows: a 5, the numbers of the page, the
/// block, the paragraph, the line and the word, its left, top, width and height, how sure it is and the word.
fn words_of(table: &str) -> impl Iterator<Item = [&str; 12]> {
    table.lines().filter_map(|row| row.split('\t').collect::<Vec<_>>().try_into().ok()).filter(|w: &[&str; 12]| w[0] == "5")
}

/// The `letters` in the sure words of an answer as a table, and those of them in words taller than wide.
fn sure_letters(table: &[u8]) -> (usize, usize) {
    let (mut all, mut tall) = (0, 0);
    for [.., width, height, sure, word] in words_of(&String::from_utf8_lossy(table)) {
        let [width, height, sure] = [width, height, sure].map(|n| n.parse().unwrap_or(0.0));
        if sure >= SURE_WORD {
            let letters = letters(std::iter::once(word));
            all += letters;
            tall += if height > width && !signs(word) { letters } else { 0 };
        }
    }
    (all, tall)
}

/// Whether the `layer` of a page (`text_layer`) has a text: one without is a PDF all the same. One not read
/// so is taken for a page with a text.
pub(crate) fn has_words(layer: &[u8]) -> bool {
    layer_words(layer).is_none_or(|words| words.iter().any(|w| w.contains(|c| ![' ', '\u{A0}', '\0'].contains(&c))))
}

/// The words of the `layer` of a page: in its content each is the codes of its letters with a space after
/// (`[ <00740065006E0020> ] TJ`). `None`: no such content.
fn layer_words(layer: &[u8]) -> Option<Vec<String>> {
    let (_, content) = content(layer)?;
    let codes = content.split(|b| *b == b'<').skip(1).filter_map(|c| c.split(|b| *b == b'>').next());
    let code = |c: &[u8]| std::str::from_utf8(c).ok().and_then(|c| u16::from_str_radix(c, 16).ok()).unwrap_or(0xFFFD);
    Some(codes.map(|c| String::from_utf16_lossy(&c.chunks(4).map(code).collect::<Vec<_>>())).collect())
}

/// The content of the page of a `layer`, which is compressed, and where it starts there: the last, as one given
/// more words has the old one too (`faint`).
fn content(layer: &[u8]) -> Option<(usize, Vec<u8>)> {
    const START: &[u8] = b"stream\n";
    let (mut at, mut last) = (0, None);
    while let Some(next) = crate::binary::find(&layer[at..], START) {
        at += next + START.len();
        let mut content = Vec::new();
        // The other streams are the letters of the font, and its table.
        let _ = flate2::read::ZlibDecoder::new(&layer[at..]).take(MAX_ANSWER).read_to_end(&mut content);
        if content.starts_with(b"q ") {
            last = Some((at, content));
        }
    }
    last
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

#[cfg(all(test, windows))]
mod win_tests;

#[cfg(all(test, any(target_os = "linux", windows)))]
mod live_tests;
