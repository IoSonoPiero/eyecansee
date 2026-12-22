//! PDFs (#396), seen only: shown in the grid with their first page as the thumbnail, and in the
//! viewer with their pages one under the other (`pdf_column`), drawn by the PDF engine
//! (`pdf_engine`, an add-on); without it they are in the grid all the same, with no preview, and
//! the viewer offers the engine. Without the interface: the engine reads files on this computer, so
//! one from a phone or a server goes to a temporary copy (`OnDisk`), kept while the PDF is open in
//! the viewer, and the size of every page (`page_sizes`).

use std::path::PathBuf;
use std::sync::{Arc, Weak};

use eframe::egui::ColorImage;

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
        return true;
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

    /// How many pages it has (at least one).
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

    /// A page's size when the file does not say it, in PDF points.
    pub(crate) const SIZE: [f32; 2] = [300.0, 400.0];

    /// The stand-in is the engine: on this thread (`pretend_engine`), or in this process (`VAR`).
    pub(crate) fn on() -> bool {
        super::FAKE.get() || std::env::var_os(VAR).is_some()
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

    /// The file has the mark `word` (`with_layers`, `no_print`, `no_copy`).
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

    /// A new folder of the test's own in the temporary folder.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-pdf-{name}-{}", std::process::id()));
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
