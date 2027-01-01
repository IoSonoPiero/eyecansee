//! PDFs (#396), seen only: shown in the grid with their first page as the thumbnail, and in the
//! viewer with their pages one under the other (`pdf_column`), drawn by the PDF engine
//! (`pdf_engine`, an add-on); without it they are in the grid all the same, with no preview, and
//! the viewer offers the engine. Without the interface: the engine reads files on this computer, so
//! one from a phone or a server goes to a temporary copy (`OnDisk`), kept while the PDF is open in
//! the viewer, and the size of every page (`page_sizes`).

use std::path::PathBuf;
use std::sync::{Arc, Weak};

use eframe::egui::ColorImage;

use crate::pdf_engine::ocr::{LettersBlock, OcrPage};
pub(crate) use crate::pdf_engine::{NewPdf, Writable};
use crate::pdf_text::{TextAnswer, TextAsk};

/// Long side of a page in the viewer (an A4 page 2172 × 3072, about 27 MB): sharp on a 4K
/// screen fitted to the window; past 100% it grows as a picture does.
pub(crate) const PAGE_SIDE: u32 = 3072;

/// A PDF by its name, whatever the engine.
pub(crate) fn pdf_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("pdf"))
}

pub(crate) fn engine_there() -> bool {
    #[cfg(test)]
    if fake::on() {
        return fake::there();
    }
    crate::pdf_engine::available()
}

/// An error of the engine as the loader sends it: its Fluent id and the detail (`fault::load_error`).
fn said((id, detail): (String, String)) -> String {
    format!("{id}\u{1}{detail}")
}

/// Whether the engine opens a PDF of `len` bytes; otherwise its error, as the loader sends it.
pub(crate) fn fits(len: u64) -> Result<(), String> {
    crate::pdf_engine::fits(len).map_err(said)
}

/// The PDF as the engine reads it: the file itself on this computer, or a copy of it in the
/// temporary folder, deleted when dropped.
pub(crate) struct OnDisk {
    path: PathBuf,
    copy: bool,
}

impl Drop for OnDisk {
    fn drop(&mut self) {
        if self.copy {
            let _ = std::fs::remove_file(&self.path);
            // Its password, if it had one: a later copy has another name (`pdf_password`).
            crate::pdf_engine::forget(&self.path);
            #[cfg(test)]
            fake::forget(&self.path);
        }
    }
}

/// The start of the copies' names, by which those left by a copy of the app closed by force are
/// found again (`temp_file::remove_old_copies`); the test copy has its own.
pub(crate) fn temp_prefix() -> String {
    format!("{}-pdf-", crate::test_copy::NAME)
}

/// The error of a PDF whose copy could not be written: why, in the user's language when it is known.
fn not_copied(e: std::io::Error) -> String {
    said(("pdf-error-read".into(), e.to_string()))
}

/// What a file of this computer was like (`OnDisk::seen`): its length and time, `None` when they
/// could not be read, never the same as another then.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen(Option<(u64, std::time::SystemTime)>);

impl Seen {
    /// Its length, 0 when it could not be read.
    pub(crate) fn len(&self) -> u64 {
        self.0.map_or(0, |s| s.0)
    }
}

impl OnDisk {
    /// The file on this computer (`occt::local`), read where it is.
    pub(crate) fn local(path: PathBuf) -> Self {
        OnDisk { path, copy: false }
    }

    /// A copy of a PDF of a phone or a server: a new file only the user can read
    /// (`temp_file::create`).
    pub(crate) fn copy(bytes: &[u8]) -> Result<Self, String> {
        let (path, mut f) = crate::temp_file::create(&temp_prefix(), "pdf").map_err(not_copied)?;
        let copy = OnDisk { path, copy: true };
        std::io::Write::write_all(&mut f, bytes).map_err(not_copied)?;
        Ok(copy)
    }

    /// How many pages it has: none too (`/Kids []`), which a print says (`print::pdf_pages::sheets`).
    pub(crate) fn pages(&self) -> Result<u32, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::page_count(&self.path).map_err(said);
        }
        crate::pdf_engine::page_count(&self.path).map_err(said)
    }

    /// The size of every page in PDF points, without drawing them; `None` from an engine before
    /// 1.1 (add-on 8193-1), which does not know the request.
    pub(crate) fn sizes(&self) -> Result<Option<Vec<[f32; 2]>>, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::sizes(&self.path).map_err(said);
        }
        let sizes = crate::pdf_engine::page_sizes(&self.path).map_err(said)?;
        Ok(sizes.map(|s| s.into_iter().map(|p| [p.width, p.height]).collect()))
    }

    /// Whether its owner allows printing it (PST): yes when the engine cannot say (an engine before
    /// 1.4, an error), as before.
    pub(crate) fn print_allowed(&self) -> bool {
        #[cfg(test)]
        if fake::on() {
            return !fake::marked(&self.path, "+noprint");
        }
        match crate::pdf_engine::print_allowed(&self.path) {
            Ok(p) => p.unwrap_or(true),
            Err(e) => {
                log!("pdf: printing allowed not known: {}", said(e));
                true
            }
        }
    }

    /// What can be done with its pages; `None` from an engine before 1.5, which does not know the
    /// request.
    pub(crate) fn writable(&self) -> Result<Option<Writable>, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::writable(&self.path).map_err(said);
        }
        crate::pdf_engine::writable(&self.path).map_err(said)
    }

    /// A new PDF with the pages `plan` says of this one, which has `pages`
    /// (`pdf_pages::order`); `None` from an engine before 1.5.
    pub(crate) fn rebuild(&self, pages: u32, plan: &str) -> Result<Option<NewPdf>, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::rebuild(&self.path, pages, plan).map_err(said);
        }
        crate::pdf_engine::rebuild(&self.path, pages, plan).map_err(said)
    }

    /// How much text `count` pages from `first` have, fewer of them when the engine stopped; `None`
    /// from an engine before 1.7.
    pub(crate) fn letters(&self, first: u32, count: u32) -> Result<Option<LettersBlock>, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::letters(&self.path, first, count).map_err(said);
        }
        crate::pdf_engine::ocr::letters(&self.path, first, count).map_err(said)
    }

    /// A new PDF of this one, which has `pages`, with what the OCR `found` in some of them; `None`
    /// from an engine before 1.7.
    pub(crate) fn searchable(&self, pages: u32, found: &[OcrPage]) -> Result<Option<NewPdf>, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::searchable(&self.path, pages, found).map_err(said);
        }
        crate::pdf_engine::ocr::searchable(&self.path, pages, found).map_err(said)
    }

    /// A copy of a file of a phone or a server.
    pub(crate) fn is_copy(&self) -> bool {
        self.copy
    }

    /// What the file is like now.
    pub(crate) fn seen(&self) -> Seen {
        let meta = std::fs::metadata(&self.path);
        Seen(meta.and_then(|m| Ok((m.len(), m.modified()?))).ok())
    }

    /// Whether the file is as it was when `seen`.
    pub(crate) fn unchanged(&self, seen: &Seen) -> bool {
        seen.0.is_some() && self.seen().0 == seen.0
    }

    /// Whether `bytes`, those of the phone's or the server's file just read, are those of the copy:
    /// compared a piece at a time, not read whole in the memory once more.
    pub(crate) fn is(&self, bytes: &[u8]) -> bool {
        let same = || -> std::io::Result<bool> {
            let mut file = std::fs::File::open(&self.path)?;
            if file.metadata()?.len() != bytes.len() as u64 {
                return Ok(false);
            }
            let mut piece = vec![0; 64 * 1024];
            for part in bytes.chunks(piece.len()) {
                std::io::Read::read_exact(&mut file, &mut piece[..part.len()])?;
                if piece[..part.len()] != *part {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        same().unwrap_or(false)
    }

    /// Page `page` (from 0), its long side `side` at most.
    pub(crate) fn page(&self, page: u32, side: u32) -> Result<image::RgbaImage, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::render(&self.path, page, side).map_err(said);
        }
        crate::pdf_engine::render(&self.path, page, side).map_err(said)
    }

    /// `page` with the layers `hidden` off and the others on (PDF38); `None`: as the file is.
    pub(crate) fn page_hiding(&self, page: u32, side: u32, hidden: Option<&[u32]>) -> Result<image::RgbaImage, String> {
        let Some(hidden) = hidden else { return self.page(page, side) };
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::render_hiding(&self.path, page, side, hidden).map_err(said);
        }
        let image = crate::pdf_engine::render_hiding(&self.path, page, side, hidden).map_err(said)?;
        image.ok_or_else(|| said((crate::pdf_layers::OLD.to_string(), String::new())))
    }

    /// Its layers (PDF38): `None` for a file without; with an engine before 1.3, `OldEngine` for a
    /// file that seems to have them (`pdf_layers::marked`).
    pub(crate) fn layers(&self) -> Result<Option<crate::pdf_layers::Known>, String> {
        use crate::pdf_layers::Known;
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return Ok(fake::layers(&self.path));
        }
        Ok(match crate::pdf_engine::layers(&self.path).map_err(said)? {
            Some(l) if l.rows.is_empty() => None,
            Some(l) => Some(Known::Some(l)),
            None => crate::pdf_layers::marked(&self.path).then_some(Known::OldEngine),
        })
    }

    /// What the viewer asks of its text (#425): `None` inside from an engine before 1.2.
    pub(crate) fn text(&self, ask: &TextAsk) -> Result<TextAnswer, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::text(&self.path, ask).map_err(said);
        }
        let path = &self.path;
        Ok(match ask {
            TextAsk::Chars(page) => TextAnswer::Chars(crate::pdf_engine::page_chars(path, *page).map_err(said)?),
            TextAsk::Text { from, to } => TextAnswer::Text(crate::pdf_engine::page_text(path, *from, *to).map_err(said)?),
            TextAsk::Find { first, count, query } => TextAnswer::Found(crate::pdf_engine::find(path, *first, *count, query).map_err(said)?),
        })
    }

    /// Opens it with `password` (PDFPW, #425), kept for it while it is there.
    pub(crate) fn unlock(&self, password: &crate::pdf_engine::Password) -> Result<crate::pdf_engine::Unlocked, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return Ok(fake::unlock(&self.path, password));
        }
        crate::pdf_engine::unlock(&self.path, password).map_err(said)
    }

    /// Whether a password opened it (`unlock`): nothing of it is written on disk.
    pub(crate) fn unlocked(&self) -> bool {
        #[cfg(test)]
        if fake::on() {
            return fake::unlocked(&self.path);
        }
        crate::pdf_engine::unlocked(&self.path)
    }

    /// The first page for the viewer, and the PDF with its pages and their sizes. Sizes the engine
    /// cannot say (an older engine, an error) do not stop the PDF: they are guessed (`page_sizes`).
    pub(crate) fn opened(self) -> Result<(ColorImage, Doc), String> {
        let pages = self.pages()?;
        if pages == 0 {
            // What shows a PDF counts on one, whatever is drawn of it (M30.4, audit 30/12).
            return Err(said(("pdf-error-page".into(), "no pages".into())));
        }
        let sizes = self.sizes().unwrap_or_else(|e| {
            log!("pdf: no page sizes: {e}");
            None
        });
        let first = self.page(0, PAGE_SIDE)?;
        let (sizes, guessed) = page_sizes(sizes, pages, [first.width(), first.height()]);
        let print = self.print_allowed();
        Ok((picture(first), Doc { file: Arc::new(self), pages, sizes, guessed, print }))
    }
}

/// The error of a PDF read without the engine (`pdf_engine::MISSING`), as the loader sends it.
pub(crate) fn missing() -> String {
    said((crate::pdf_engine::MISSING.into(), String::new()))
}

/// An error that is only the engine missing: the grid shows the sign with the download badge, the
/// viewer offers the engine, and both are read again once it is downloaded.
pub(crate) fn is_missing(error: &str) -> bool {
    error == missing()
}

/// An error that is the engine not starting for want of protection (`pdf_engine::UNSAFE`): every PDF
/// has it here, and the grid says why.
pub(crate) fn is_unsafe(error: &str) -> bool {
    error.split_once('\u{1}').is_some_and(|(id, _)| id == crate::pdf_engine::UNSAFE)
}

/// Without the engine the error the viewer and the grid tell (`missing`), not asked of it, and
/// before the file is read (from a phone or a server, whole, for nothing); alike with an engine
/// known not to start here (`pdf_engine::known_unsafe`).
pub(crate) fn ready() -> Result<(), String> {
    if !engine_there() {
        Err(missing())
    } else if crate::pdf_engine::known_unsafe() {
        Err(said((crate::pdf_engine::UNSAFE.into(), String::new())))
    } else {
        Ok(())
    }
}

/// The long side of a page whose size nothing says: an A4 page's, in PDF points.
const GUESSED_SIDE: f32 = 842.0;

/// The size in PDF points of each of `pages` pages, from what the engine said (`got`, `None` for an
/// older engine, `0 0` for a page it could not measure), and which of them were guessed: as large
/// as the first page, itself as long as an A4 page with the shape of its picture, `first` pixels,
/// when the engine did not say it.
pub(crate) fn page_sizes(got: Option<Vec<[f32; 2]>>, pages: u32, first: [u32; 2]) -> (Vec<[f32; 2]>, Vec<bool>) {
    let got = got.unwrap_or_default();
    let known = |i: usize| got.get(i).copied().filter(|s| s[0] > 0.0 && s[1] > 0.0);
    let long = first[0].max(first[1]).max(1) as f32;
    let shape = [first[0].max(1) as f32 / long * GUESSED_SIDE, first[1].max(1) as f32 / long * GUESSED_SIDE];
    let one = known(0).unwrap_or(shape);
    (0..pages.max(1) as usize).map(|i| (known(i).unwrap_or(one), i > 0 && known(i).is_none())).unzip()
}

/// A page for the screen.
pub(crate) fn picture(page: image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([page.width() as usize, page.height() as usize], page.as_raw())
}

/// A PDF open in the viewer (or next to it): its file, kept while it is there, and its pages with
/// their sizes in PDF points (`page_sizes`).
pub(crate) struct Doc {
    pub(crate) file: Arc<OnDisk>,
    pub(crate) pages: u32,
    pub(crate) sizes: Vec<[f32; 2]>,
    pub(crate) guessed: Vec<bool>,
    /// Its owner allows printing it (PST, `OnDisk::print_allowed`).
    #[cfg_attr(not(feature = "print"), allow(dead_code))]
    pub(crate) print: bool,
}

/// What the loader sends of a PDF for the viewer (`Msg::Pdf`). All but `Doc` come `from` the PDF
/// as read when they were asked (D3, 16/12): one read again since (F5 on a PDF of a phone or a
/// server that changed) leaves them out (`pdf_view::on_pdf`). Weak, so that its copy goes with it.
pub(crate) enum Got {
    /// Read with its first page (in `Msg::Loaded`): the path and the PDF.
    Doc(String, Arc<Doc>),
    /// A page asked by the viewer at a side (`Loader::pdf_page`), with its smaller copies, drawn
    /// with the layers `hidden` (PDF38).
    Page { path: String, from: Weak<Doc>, page: u32, side: u32, hidden: Option<Vec<u32>>, image: Result<crate::mipmap::Halved, String> },
    /// Its layers (`Loader::pdf_layers`, PDF38).
    Layers { path: String, from: Weak<Doc>, known: Result<Option<crate::pdf_layers::Known>, String> },
    /// A page's thumbnail for the strip at the pages' left (`Loader::pdf_thumb`, PDF36), drawn with
    /// the layers `hidden` as the pages (PDF38).
    Thumb { path: String, from: Weak<Doc>, page: u32, hidden: Option<Vec<u32>>, image: Result<ColorImage, String> },
    /// The answer to a request about the text (`Loader::pdf_text`, #425), with the request.
    Text { path: String, from: Weak<Doc>, ask: TextAsk, answer: Result<TextAnswer, String> },
}

#[cfg(test)]
thread_local! {
    /// The engine taken as there, with the stand-in `fake`, on this thread (`pretend_engine`).
    static FAKE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The engine taken as there on the test's thread until the guard is dropped, drawing the PDFs
/// made by `fake::file`.
#[cfg(test)]
pub(crate) fn pretend_engine() -> Pretend {
    Pretend(FAKE.replace(true))
}

/// The guard of `pretend_engine`: puts back what was there.
#[cfg(test)]
pub(crate) struct Pretend(bool);

#[cfg(test)]
impl Drop for Pretend {
    fn drop(&mut self) {
        FAKE.set(self.0);
    }
}

/// A stand-in for the engine, for the tests: a "PDF" written by `file` has the pages it says, each
/// of its own colour (`colour`) and of its own size (`file_sized`, 300 × 400 points otherwise); a
/// page it marks as broken gives an error. Each page has the text `TEXT` (`chars`), and `find`
/// finds a query in it as the engine with `FIND_FLAGS` does, for the letters of `TEXT`: case and
/// the accents of `fold` aside, a line end as a space, a word broken at the end of a line whole;
/// it looks through `FIND_PAGES` pages at most, as the engine stops after about 2 s. An engine
/// before 1.1 (`old`) has no text.
#[cfg(test)]
pub(crate) mod fake {
    use std::path::Path;

    use crate::pdf_text::{FoundBlock, FoundPage, GENERATED, HYPHEN, Hit, PageText, TextAnswer, TextAsk, TextBlock, TextChar};

    /// Set in the process of a test of the whole app (`own_folder_with`), whose PDFs are read on
    /// the loader's threads: the stand-in for all of them, there only.
    pub(crate) const VAR: &str = "EYECANSEE_FAKE_PDF";

    /// How many `+slow` files the engine has gone on with: each waits here while a test holds it.
    pub(crate) static SLOW: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

    /// A page's size when the file does not say it, in PDF points.
    pub(crate) const SIZE: [f32; 2] = [300.0, 400.0];

    /// The stand-in is the engine: on this thread (`pretend_engine`), or in this process (`VAR`).
    pub(crate) fn on() -> bool {
        super::FAKE.get() || std::env::var_os(VAR).is_some()
    }

    /// `VAR` for an engine still to be downloaded: there once `component::pretend_installed` put it.
    pub(crate) const LATER: &str = "later";

    pub(crate) fn there() -> bool {
        std::env::var_os(VAR).is_none_or(|v| v != LATER) || crate::component::PDF.is_some_and(|c| crate::component::on_disk(&c).is_some())
    }

    /// The bytes of a fake PDF of `pages` pages, page `broken` not drawn.
    pub(crate) fn file(pages: u32, broken: Option<u32>) -> Vec<u8> {
        file_sized(pages, broken, "")
    }

    /// `file` with the sizes of its pages: `old`, an engine before 1.1 that cannot say them; or
    /// `WxH` of each page, comma separated (`0x0`: a page the engine could not measure; the last
    /// for the pages after it).
    pub(crate) fn file_sized(pages: u32, broken: Option<u32>, sizes: &str) -> Vec<u8> {
        format!("%PDF-fake {pages} {} {sizes}", broken.map_or(-1, i64::from)).trim_end().as_bytes().to_vec()
    }

    struct Fake {
        pages: u32,
        broken: Option<u32>,
        /// `None`: an engine before 1.1.
        sizes: Option<Vec<[f32; 2]>>,
    }

    fn bad() -> (String, String) {
        ("pdf-fake-broken".to_string(), String::new())
    }

    /// `bytes` of `file` with layers (`crate::pdf_layers::sample`), or seen as having them by an
    /// engine before 1.3 (`old`).
    pub(crate) fn with_layers(mut bytes: Vec<u8>, old: bool) -> Vec<u8> {
        bytes.extend_from_slice(if old { b" +old-layers" } else { b" +layers" });
        bytes
    }

    /// `bytes` of `file` whose owner forbids printing (PST).
    #[cfg_attr(not(feature = "print"), allow(dead_code))]
    pub(crate) fn no_print(mut bytes: Vec<u8>) -> Vec<u8> {
        bytes.extend_from_slice(b" +noprint");
        bytes
    }

    /// `bytes` of `file` whose author forbids copying its text (choice 10 of PDF22).
    pub(crate) fn no_copy(mut bytes: Vec<u8>) -> Vec<u8> {
        bytes.extend_from_slice(b" +nocopy");
        bytes
    }

    /// `bytes` of `file` with one more mark for `writable`: `+signed` (a digital signature),
    /// `+nochange` (its owner forbids changing it), `+hayro` (PDFium does not open it), `+old` (an
    /// engine before 1.5). For `rebuild`: `+dies` (the engine stops), `+refused` (it made a file that
    /// cannot be read), `+late` (it gave up at its limit), `+garbage` (what comes is no PDF), `+slow` (it waits for `SLOW`), `+stuck` (it
    /// has a form, whose fields the engine cannot take out), `+words` (nor the words of its tags).
    pub(crate) fn with_mark(mut bytes: Vec<u8>, mark: &str) -> Vec<u8> {
        bytes.extend_from_slice(format!(" {mark}").as_bytes());
        bytes
    }

    pub(crate) fn writable(path: &Path) -> Result<Option<super::Writable>, (String, String)> {
        let f = read(path)?;
        if before_1_5(path, &f) {
            return Ok(None);
        }
        Ok(Some(super::Writable { pdfium: !marked(path, "+hayro"), change: !marked(path, "+nochange"), signatures: marked(path, "+signed").into(), pages: f.pages }))
    }

    fn before_1_5(path: &Path, f: &Fake) -> bool {
        f.sizes.is_none() || marked(path, "+old") || marked(path, "+old-engine")
    }

    /// The new file, a fake one too: the pages of `plan` with their sizes, those turned on their side
    /// with the other shape, the marks it had and `+plan:` with the plan (`plan_in`). Their colours
    /// are by their place (`colour`), not those they had.
    pub(crate) fn rebuild(path: &Path, pages: u32, plan: &str) -> Result<Option<super::NewPdf>, (String, String)> {
        let f = read(path)?;
        let Some(sizes) = f.sizes.as_ref().filter(|_| !before_1_5(path, &f)) else { return Ok(None) };
        if marked(path, "+slow") {
            *SLOW.lock().unwrap() += 1;
        }
        if let Some(wrong) = spoiled(path)? {
            return Ok(Some(wrong));
        }
        if marked(path, "+hayro") {
            return Err(("pdf-error-write".to_string(), "no pdfium".to_string()));
        }
        let sheets = sheets(plan).ok_or_else(|| ("pdf-engine-failed".to_string(), format!("request: bad plan {plan}")))?;
        if pages != f.pages || sheets.iter().any(|s| s.0 >= pages) {
            return Err(("pdf-error-page".to_string(), format!("{} pages", f.pages)));
        }
        let broken = sheets.iter().position(|s| Some(s.0) == f.broken).map(|n| n as u32);
        let size = |&(from, turn): &(u32, u8)| {
            let [w, h] = sizes[from as usize];
            if turn % 2 == 1 { format!("{h}x{w}") } else { format!("{w}x{h}") }
        };
        let made = file_sized(sheets.len() as u32, broken, &sheets.iter().map(size).collect::<Vec<_>>().join(","));
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let marks = text.split(' ').filter(|w| w.starts_with('+') && !w.starts_with(PLAN));
        let made = marks.fold(made, with_mark);
        let bytes = with_mark(made, &format!("{PLAN}{}", plan.replace(' ', ",")));
        let stays = |mark| marked(path, mark) && sheets.len() < pages as usize;
        Ok(Some(super::NewPdf { bytes, stuck: stays("+stuck"), words: stays("+words") }))
    }

    /// What the engine does wrong making a new PDF of the one at `path`, by its marks (`with_mark`).
    fn spoiled(path: &Path) -> Result<Option<super::NewPdf>, (String, String)> {
        if marked(path, "+dies") {
            return Err(("pdf-engine-failed".to_string(), "made up: stopped".to_string()));
        }
        if marked(path, "+refused") {
            return Err(("pdf-error-write".to_string(), "the new file cannot be read".to_string()));
        }
        if marked(path, "+late") {
            return Err(("pdf-error-timeout".to_string(), "120".to_string()));
        }
        Ok(marked(path, "+garbage").then(|| super::NewPdf { bytes: b"not a PDF".to_vec(), stuck: false, words: false }))
    }

    /// How much text the pages have, two at most for each request: those of the mark `+text:0,2` are
    /// written, the others scans. `+before-1.7`: an engine that does not know the request.
    pub(crate) fn letters(path: &Path, first: u32, count: u32) -> Result<Option<super::LettersBlock>, (String, String)> {
        let total = read(path)?.pages;
        if marked(path, "+before-1.7") {
            return Ok(None);
        }
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let written: Vec<u32> = text.split(' ').find_map(|w| w.strip_prefix("+text:")).map_or(Vec::new(), |l| l.split(',').filter_map(|n| n.parse().ok()).collect());
        let page = |n| crate::pdf_engine::ocr::PageLetters { letters: if written.contains(&n) { 500 } else { 0 }, hidden: 0, images: 100 };
        Ok(Some(super::LettersBlock { pages: (first..first.saturating_add(count.min(2)).min(total)).map(page).collect(), total }))
    }

    /// The same file with a mark of what it was given (`ocr_in`).
    pub(crate) fn searchable(path: &Path, pages: u32, found: &[super::OcrPage]) -> Result<Option<super::NewPdf>, (String, String)> {
        if marked(path, "+before-1.7") {
            return Ok(None);
        }
        if let Some(wrong) = spoiled(path)? {
            return Ok(Some(wrong));
        }
        if pages != read(path)?.pages || found.iter().any(|f| f.page >= pages) {
            return Err(("pdf-error-page".to_string(), format!("not {pages} pages")));
        }
        let words = |f: &super::OcrPage| String::from_utf8_lossy(&f.text).lines().nth(1).unwrap_or_default().replace(' ', "_");
        let given: Vec<String> = found.iter().map(|f| format!("{}r{}:{}", f.page, f.turn, words(f))).collect();
        let bytes = std::fs::read(path).map_err(|e| ("error-detail".to_string(), e.to_string()))?;
        Ok(Some(super::NewPdf { bytes: with_mark(bytes, &format!("{OCR}{}", given.join(","))), stuck: false, words: false }))
    }

    const OCR: &str = "+ocr:";

    /// What the PDF `bytes` was given by `searchable`: "0r1:some_words" for each page, `r` and its
    /// quarters, the second line of the PDF with its text. The fake engine it is asked with is on Linux.
    #[cfg(target_os = "linux")]
    pub(crate) fn ocr_in(bytes: &[u8]) -> Option<Vec<String>> {
        let text = String::from_utf8_lossy(bytes);
        text.rsplit(' ').find_map(|w| w.strip_prefix(OCR)).map(|g| g.split(',').map(str::to_string).collect())
    }

    /// The pages of a PDF made by `encode::pdf`, which the OCR has the engine open.
    pub(crate) fn real_pages(bytes: &[u8]) -> Option<u32> {
        let text = String::from_utf8_lossy(bytes);
        text.starts_with("%PDF-1").then(|| text.matches("/Type/Page/").count() as u32)
    }

    /// The mark of a file made by `rebuild`: its plan, commas for the spaces, as marks have none.
    const PLAN: &str = "+plan:";

    /// The plan the fake PDF `bytes` was made with (`rebuild`), as it was asked.
    pub(crate) fn plan_in(bytes: &[u8]) -> Option<String> {
        let text = std::str::from_utf8(bytes).ok()?;
        text.split(' ').find_map(|w| w.strip_prefix(PLAN)).map(|p| p.replace(',', " "))
    }

    /// The pages of a plan and their quarters; `None` for one the engine refuses: not written as it
    /// should be, empty, a page twice.
    fn sheets(plan: &str) -> Option<Vec<(u32, u8)>> {
        let mut sheets: Vec<(u32, u8)> = Vec::new();
        for item in plan.split(' ') {
            let (pages, turn) = match item.split_once('r') {
                Some((pages, turn)) => (pages, turn.parse().ok().filter(|t| (1..=3).contains(t))?),
                None => (item, 0),
            };
            let (a, b): (u32, u32) = match pages.split_once('-') {
                Some((a, b)) => (a.parse().ok()?, b.parse().ok()?),
                None => (pages.parse().ok()?, pages.parse().ok()?),
            };
            if a > b || (a == b && pages.contains('-')) || sheets.iter().any(|s| (a..=b).contains(&s.0)) {
                return None;
            }
            sheets.extend((a..=b).map(|n| (n, turn)));
        }
        Some(sheets)
    }

    /// The file has the mark `word` (`with_layers`, `no_print`, `no_copy`, `with_mark`).
    pub(crate) fn marked(path: &Path, word: &str) -> bool {
        std::fs::read_to_string(path).is_ok_and(|t| t.split(' ').any(|w| w == word))
    }

    pub(crate) fn layers(path: &Path) -> Option<crate::pdf_layers::Known> {
        let text = std::fs::read_to_string(path).ok()?;
        let has = |w: &str| text.split(' ').any(|t| t == w);
        if has("+layers") {
            Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample()))
        } else {
            has("+old-layers").then_some(crate::pdf_layers::Known::OldEngine)
        }
    }

    /// `render` with layers hidden: its green less by 10 for each.
    pub(crate) fn render_hiding(path: &Path, page: u32, side: u32, hidden: &[u32]) -> Result<image::RgbaImage, (String, String)> {
        let mut image = render(path, page, side)?;
        for p in image.pixels_mut() {
            p.0[1] = 100 - 10 * hidden.len().min(10) as u8;
        }
        Ok(image)
    }

    /// `bytes` of `file` that ask `password` to be opened (PDFPW); `old`: with an engine before
    /// 1.4, which takes no password.
    pub(crate) fn locked(mut bytes: Vec<u8>, password: &str, old: bool) -> Vec<u8> {
        bytes.extend_from_slice(format!(" +password={}", hex(password)).as_bytes());
        if old {
            bytes.extend_from_slice(b" +old-engine");
        }
        bytes
    }

    /// The passwords given (`unlock`) that open their files, by path.
    fn passwords() -> std::sync::MutexGuard<'static, std::collections::HashMap<std::path::PathBuf, String>> {
        static GIVEN: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, String>>> = std::sync::LazyLock::new(Default::default);
        GIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The password `file` asks, in hex (`locked`), and whether the engine is older than 1.4.
    fn asks(path: &Path) -> (Option<String>, bool) {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let hex = text.split(' ').find_map(|w| w.strip_prefix("+password=")).map(str::to_string);
        (hex, text.split(' ').any(|w| w == "+old-engine"))
    }

    fn hex(password: &str) -> String {
        password.bytes().map(|b| format!("{b:02x}")).collect()
    }

    pub(crate) fn unlock(path: &Path, password: &crate::pdf_engine::Password) -> crate::pdf_engine::Unlocked {
        use crate::pdf_engine::Unlocked;
        let typed = password.typed_for_tests();
        match asks(path) {
            (_, true) => Unlocked::OldEngine,
            (Some(h), _) if h != hex(typed) => Unlocked::Wrong,
            _ => {
                passwords().insert(path.to_path_buf(), typed.to_string());
                Unlocked::Open
            }
        }
    }

    pub(crate) fn unlocked(path: &Path) -> bool {
        passwords().contains_key(path)
    }

    pub(crate) fn forget(path: &Path) {
        passwords().remove(path);
    }

    fn read(path: &Path) -> Result<Fake, (String, String)> {
        if let Some(pages) = std::fs::read(path).ok().and_then(|b| real_pages(&b)) {
            return Ok(Fake { pages, broken: None, sizes: Some(vec![SIZE; pages as usize]) });
        }
        let text = std::fs::read_to_string(path).map_err(|e| ("error-detail".to_string(), e.to_string()))?;
        if let (Some(h), _) = asks(path)
            && passwords().get(path).is_none_or(|p| hex(p) != h)
        {
            return Err(("pdf-error-password".to_string(), String::new()));
        }
        let text = text.split(' ').filter(|w| !w.starts_with('+')).collect::<Vec<_>>().join(" ");
        let mut words = text.strip_prefix("%PDF-fake ").ok_or_else(bad)?.split(' ');
        let mut next = || words.next().and_then(|w| w.parse::<i64>().ok()).ok_or_else(bad);
        let (pages, broken) = (next()? as u32, u32::try_from(next()?).ok());
        let sizes = match words.next() {
            Some("old") => None,
            None | Some("") => Some(vec![super::fake::SIZE; pages as usize]),
            Some(list) => {
                let size = |s: &str| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]));
                let given: Vec<[f32; 2]> = list.split(',').map(size).collect::<Option<_>>().ok_or_else(bad)?;
                Some((0..pages as usize).map(|i| given[i.min(given.len() - 1)]).collect())
            }
        };
        Ok(Fake { pages, broken, sizes })
    }

    /// The colour of page `page`.
    pub(crate) fn colour(page: u32) -> [u8; 4] {
        [(page * 40 % 256) as u8, 100, 200, 255]
    }

    pub(crate) fn page_count(path: &Path) -> Result<u32, (String, String)> {
        read(path).map(|f| f.pages)
    }

    pub(crate) fn sizes(path: &Path) -> Result<Option<Vec<[f32; 2]>>, (String, String)> {
        read(path).map(|f| f.sizes)
    }

    /// A page with the shape of its size, its long side `side` and at most 80 pixels.
    pub(crate) fn render(path: &Path, page: u32, side: u32) -> Result<image::RgbaImage, (String, String)> {
        let f = read(path)?;
        if page >= f.pages || f.broken == Some(page) {
            return Err(("pdf-fake-page".to_string(), page.to_string()));
        }
        let [w, h] = f.sizes.as_ref().map_or(SIZE, |s| s[page as usize]);
        let [w, h] = if w > 0.0 && h > 0.0 { [w, h] } else { SIZE };
        let long = side.min(80) as f32;
        let px = |v: f32| ((v / w.max(h) * long).round() as u32).max(1);
        Ok(image::RgbaImage::from_pixel(px(w), px(h), image::Rgba(colour(page))))
    }

    /// The text of every page, `{p}` its number from 1: `\u{2}` is a hyphen that breaks a word at
    /// the end of a line, `\n` PDFium's line end (`\r\n`, generated).
    pub(crate) const TEXT: &str = "Page {p} of a fake inter\u{2}national text\nSecond line, café";

    /// The characters of page `page`, ten points wide and sixteen high, lines twenty points apart
    /// from 20, 30; `None` from an engine before 1.1.
    pub(crate) fn chars(path: &Path, page: u32) -> Result<Option<PageText>, (String, String)> {
        let f = read(path)?;
        if page >= f.pages || f.broken == Some(page) {
            return Err(("pdf-fake-page".to_string(), page.to_string()));
        }
        let Some(sizes) = f.sizes else { return Ok(None) };
        let (mut x, mut y, mut chars) = (20.0, 30.0, Vec::new());
        for c in TEXT.replace("{p}", &(page + 1).to_string()).chars() {
            let rect = [x, y, x + 10.0, y + 16.0];
            match c {
                '\n' => {
                    let end = [x, y, x, y + 16.0];
                    chars.extend([13, 10].map(|code| TextChar { code, flags: GENERATED, rect: end }));
                }
                '\u{2}' => chars.push(TextChar { code: 2, flags: HYPHEN, rect }),
                c => chars.push(TextChar { code: c as u32, flags: 0, rect }),
            }
            (x, y) = if matches!(c, '\n' | '\u{2}') { (20.0, y + 20.0) } else { (x + 10.0, y) };
        }
        Ok(Some(PageText { copy: !marked(path, "+nocopy"), size: sizes[page as usize], chars }))
    }

    /// The most pages one `find` looks through, as the engine stops after about 2 s.
    pub(crate) const FIND_PAGES: u32 = 2;

    /// The letters of a page as `find` compares them, each with its character: the hyphen that
    /// breaks a word at the end of a line and the line end after it left out, the line end `\r\n`
    /// one space.
    fn page_letters(t: &PageText) -> Vec<(char, usize)> {
        let mut out = Vec::new();
        let mut joined = false;
        for (i, c) in t.chars.iter().enumerate() {
            match (c.flags & HYPHEN != 0, c.code) {
                (true, _) => joined = true,
                (false, 13) if !joined => out.push((' ', i)),
                (false, 10 | 13) => {}
                (false, code) => {
                    joined = false;
                    out.push((char::from_u32(code).unwrap_or('\0'), i));
                }
            }
        }
        out
    }

    /// Letters without case nor the accents of `TEXT` (the engine folds them all).
    fn folded(letters: impl IntoIterator<Item = (char, usize)>) -> Vec<(char, usize)> {
        let plain = |c: char| match c {
            'à' | 'á' => 'a',
            'è' | 'é' => 'e',
            'ì' | 'í' => 'i',
            'ò' | 'ó' => 'o',
            'ù' | 'ú' => 'u',
            c => c,
        };
        letters.into_iter().map(|(c, i)| (plain(c.to_lowercase().next().unwrap_or(c)), i)).collect()
    }

    /// `ask` answered as the engine would.
    pub(crate) fn text(path: &Path, ask: &TextAsk) -> Result<TextAnswer, (String, String)> {
        Ok(match ask {
            TextAsk::Chars(page) => TextAnswer::Chars(chars(path, *page)?),
            TextAsk::Text { from, to } => {
                let last = page_count(path)?.saturating_sub(1).min(to.0);
                let mut pages = Vec::new();
                for p in from.0..=last {
                    let Some(t) = chars(path, p)? else { return Ok(TextAnswer::Text(None)) };
                    let start = if p == from.0 { from.1 as usize } else { 0 };
                    let end = if p == to.0 { to.1 as usize } else { usize::MAX };
                    pages.push((p, t.text(start..end)));
                }
                TextAnswer::Text(Some(TextBlock { copy: !marked(path, "+nocopy"), pages }))
            }
            TextAsk::Find { first, count, query } => {
                let total = page_count(path)?;
                let q: Vec<char> = folded(query.chars().map(|c| (c, 0))).into_iter().map(|(c, _)| c).collect();
                let mut pages = Vec::new();
                for p in *first..first.saturating_add((*count).min(FIND_PAGES)).min(total) {
                    let Some(t) = chars(path, p)? else { return Ok(TextAnswer::Found(None)) };
                    let letters = folded(page_letters(&t));
                    // An empty query finds nothing, as the engine.
                    let starts = if q.is_empty() { 0 } else { (letters.len() + 1).saturating_sub(q.len()) };
                    let mut hits: Vec<Hit> = Vec::new();
                    for i in 0..starts {
                        let from = letters[i].1;
                        if letters[i..i + q.len()].iter().map(|l| l.0).ne(q.iter().copied()) || hits.last().is_some_and(|h| (h.first + h.count) as usize > from) {
                            continue;
                        }
                        let to = letters[i + q.len() - 1].1 + 1;
                        hits.push(Hit { first: from as u32, count: (to - from) as u32, boxes: t.boxes(from..to) });
                    }
                    pages.push(FoundPage { page: p, chars: t.chars.len() as u32, hits });
                }
                TextAnswer::Found(Some(FoundBlock { pages, total }))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new folder of the test's own in the temporary folder, not named as EyeCanSee's own temporary
    /// files (`temp_file::old`): one started meanwhile would take it away.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ecs-pdf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A PDF is in the grid with the engine or without it (Piero, 6/12): without it, with no
    /// preview (`ready`).
    #[test]
    fn a_pdf_is_shown_with_or_without_the_engine() {
        assert!(pdf_name("Docs/Contract.PDF") && !pdf_name("a.pdf.txt") && !pdf_name("pdf"));
        assert!(crate::decode::is_pdf("Docs/Contract.PDF") && !crate::decode::is_pdf("a.jpg"));
        let mut listing = crate::source::Listing::default();
        listing.add("Docs/contract.pdf".into(), "contract.pdf", false, 10, String::new(), true);
        assert_eq!(listing.files.len(), 1, "a PDF hidden without the engine");
        assert!(crate::decode::is_media("contract.pdf") && !crate::slideshow::in_show("contract.pdf"));
        assert!(is_missing(&ready().unwrap_err()), "no preview without the engine");
        let _engine = pretend_engine();
        assert!(crate::decode::is_pdf("contract.pdf") && ready().is_ok());
    }

    /// A copy of a PDF of a phone or a server is read by the engine, and deleted once dropped;
    /// the file of this computer is read where it is, and never deleted.
    #[test]
    fn a_copy_goes_when_dropped_the_file_stays() {
        let _engine = pretend_engine();
        let copy = OnDisk::copy(&fake::file(3, None)).unwrap();
        let path = copy.path.clone();
        assert!(path.file_name().unwrap().to_string_lossy().starts_with(&temp_prefix()));
        let (first, doc) = copy.opened().unwrap();
        assert_eq!(doc.pages, 3);
        assert_eq!(first.pixels()[0], eframe::egui::Color32::from_rgba_unmultiplied(0, 100, 200, 255));
        let second = doc.file.page(1, PAGE_SIDE).unwrap();
        assert_eq!(second.get_pixel(0, 0).0, fake::colour(1));
        drop(doc);
        assert!(!path.exists(), "the copy left behind");

        let dir = folder("stays");
        let own = dir.join("a.pdf");
        std::fs::write(&own, fake::file(1, None)).unwrap();
        drop(OnDisk::local(own.clone()).opened().unwrap());
        assert!(own.exists(), "the user's file deleted");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What the stand-in says of a PDF's pages and the new file it makes, itself a stand-in PDF.
    #[test]
    fn the_pages_changed_by_the_stand_in() {
        let _engine = pretend_engine();
        let on = |bytes: &[u8]| OnDisk::copy(bytes).unwrap();
        let plain = fake::file_sized(4, Some(2), "100x200,300x400");
        let can = |mark: &str| on(&fake::with_mark(plain.clone(), mark)).writable().unwrap();
        let all = Writable { pdfium: true, change: true, signatures: 0, pages: 4 };
        assert_eq!(on(&plain).writable(), Ok(Some(all)));
        assert_eq!(can("+signed"), Some(Writable { signatures: 1, ..all }));
        assert_eq!(can("+nochange"), Some(Writable { change: false, ..all }));
        assert_eq!(can("+hayro"), Some(Writable { pdfium: false, ..all }));
        assert_eq!(can("+old"), None);

        // Page 1 out, 3 and 4 first, the first page turned.
        let made = on(&fake::with_mark(plain.clone(), "+nocopy")).rebuild(4, "2-3 0r1").unwrap().unwrap().bytes;
        assert_eq!(fake::plan_in(&made).as_deref(), Some("2-3 0r1"));
        let new = on(&made);
        assert_eq!((new.pages(), new.sizes()), (Ok(3), Ok(Some(vec![[300.0, 400.0], [300.0, 400.0], [200.0, 100.0]]))));
        assert!(new.page(0, 50).is_err() && new.page(1, 50).is_ok() && fake::marked(&new.path, "+nocopy"));
        let again = new.rebuild(3, "1").unwrap().unwrap().bytes;
        assert_eq!(fake::plan_in(&again).as_deref(), Some("1"), "the plan of the one before");

        for (pages, plan, id) in [(4, "", "pdf-engine-failed"), (4, "0 0", "pdf-engine-failed"), (4, "0-2 1", "pdf-engine-failed"), (4, "0r4", "pdf-engine-failed"), (4, "2-1", "pdf-engine-failed"), (4, "3-4", "pdf-error-page"), (5, "0", "pdf-error-page")] {
            assert!(on(&plain).rebuild(pages, plan).unwrap_err().starts_with(id), "{pages} {plan:?}");
        }
        assert!(on(&fake::with_mark(plain.clone(), "+hayro")).rebuild(4, "0").unwrap_err().starts_with("pdf-error-write"));
        let stuck = |plan: &str| on(&fake::with_mark(plain.clone(), "+stuck")).rebuild(4, plan).unwrap().unwrap().stuck;
        assert_eq!([stuck("0 2-3"), stuck("3 0-2")], [true, false]);
        assert_eq!(on(&fake::with_mark(plain, "+old")).rebuild(4, "0"), Ok(None));
    }

    /// A file of this computer changed since: its length, its time, gone. A copy of a phone's or a
    /// server's: only the same bytes are its file.
    #[test]
    fn a_file_changed_since_is_known() {
        let dir = folder("seen");
        let path = dir.join("a.pdf");
        std::fs::write(&path, fake::file(2, None)).unwrap();
        let file = OnDisk::local(path.clone());
        let seen = file.seen();
        assert!(file.unchanged(&seen) && !file.is_copy());
        let time = |secs| std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
        time(1_000);
        assert!(!file.unchanged(&seen), "another time");
        let seen = file.seen();
        std::fs::write(&path, fake::file(20, None)).unwrap();
        time(1_000);
        assert!(!file.unchanged(&seen), "another length");
        std::fs::remove_file(&path).unwrap();
        let gone = file.seen();
        assert!(!file.unchanged(&seen) && !file.unchanged(&gone), "gone");
        std::fs::remove_dir_all(&dir).unwrap();

        // Longer than a piece, the last byte in the second one.
        let bytes: Vec<u8> = (0..70_000u32).map(|n| n as u8).collect();
        let copy = OnDisk::copy(&bytes).unwrap();
        let mut other = bytes.clone();
        *other.last_mut().unwrap() ^= 1;
        assert!(copy.is_copy() && copy.is(&bytes) && !copy.is(&other) && !copy.is(&bytes[..69_999]) && !copy.is(&[]));
    }

    /// Without the engine the viewer is told so, not asked of it (`pdf_engine::MISSING`); a page
    /// the engine cannot draw gives its error, with its id.
    #[test]
    fn missing_engine_and_broken_page() {
        let dir = folder("missing");
        let path = dir.join("a.pdf");
        std::fs::write(&path, fake::file(2, Some(1))).unwrap();
        let file = OnDisk::local(path);
        assert_eq!(file.pages().unwrap_err(), format!("{}\u{1}", crate::pdf_engine::MISSING));
        let _engine = pretend_engine();
        assert_eq!(file.pages(), Ok(2));
        assert_eq!(file.page(1, 100).unwrap_err(), "pdf-fake-page\u{1}1");
        // M30.4 (audit 30/12): no pages is an error to show it, whatever is drawn of it then.
        let none = OnDisk::copy(&fake::file(0, None)).unwrap();
        assert_eq!(none.pages(), Ok(0), "a print says it in its own words");
        assert_eq!(none.opened().map(|(_, doc)| doc.pages).unwrap_err(), "pdf-error-page\u{1}no pages");
        let missing = format!("{}\u{1}", crate::pdf_engine::MISSING);
        assert_eq!(crate::i18n::I18n::new("en").load_error(&missing), "The PDF engine is missing.");
        assert_eq!(crate::i18n::I18n::new("it").load_error(&missing), "Manca il motore PDF.");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The sizes of the pages: as the engine says them; a page it could not measure as the first
    /// one, guessed; with an engine before 1.1 all as the first page, itself the shape of its
    /// picture and as long as an A4 page.
    #[test]
    fn the_sizes_of_the_pages() {
        let said = Some(vec![[595.0, 842.0], [0.0, 0.0], [842.0, 595.0]]);
        let (sizes, guessed) = page_sizes(said, 3, [100, 141]);
        assert_eq!(sizes, [[595.0, 842.0], [595.0, 842.0], [842.0, 595.0]]);
        assert_eq!(guessed, [false, true, false]);
        let (sizes, guessed) = page_sizes(None, 2, [300, 150]);
        assert_eq!(sizes, [[842.0, 421.0], [842.0, 421.0]]);
        assert_eq!(guessed, [false, true]);
        assert_eq!(page_sizes(Some(vec![[10.0, 20.0]]), 2, [1, 2]).0, [[10.0, 20.0], [10.0, 20.0]], "fewer sizes than pages");

        let dir = folder("sizes");
        let (mixed, old) = (dir.join("mixed.pdf"), dir.join("old.pdf"));
        std::fs::write(&mixed, fake::file_sized(3, None, "600x800,0x0,800x600")).unwrap();
        std::fs::write(&old, fake::file_sized(2, None, "old")).unwrap();
        let _engine = pretend_engine();
        let doc = OnDisk::local(mixed).opened().unwrap().1;
        assert_eq!((doc.sizes, doc.guessed), (vec![[600.0, 800.0], [600.0, 800.0], [800.0, 600.0]], vec![false, true, false]));
        assert_eq!(OnDisk::local(dir.join("mixed.pdf")).page(2, 40).unwrap().dimensions(), (40, 30));
        let (first, doc) = OnDisk::local(old).opened().unwrap();
        assert_eq!(first.resolution(), [60, 80]);
        assert_eq!((doc.sizes, doc.guessed), (vec![[631.5, 842.0], [631.5, 842.0]], vec![false, true]));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
