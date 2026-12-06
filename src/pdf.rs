//! PDFs (#396), seen only: shown in the grid with their first page as the thumbnail, and in the
//! viewer one page at a time, drawn by the PDF engine (`pdf_engine`, an add-on); without it they
//! are in the grid all the same, with no preview, and the viewer offers the engine. Without the interface: the engine reads files on this
//! computer, so one from a phone or a server goes to a temporary copy (`OnDisk`), kept while the
//! PDF is open in the viewer, and where the viewer is in a PDF (`Place`).

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::ColorImage;

/// Long side of a page in the viewer (an A4 page 2172 × 3072, about 27 MB): sharp on a 4K
/// screen fitted to the window; past 100% it grows as a picture does.
pub(crate) const PAGE_SIDE: u32 = 3072;

/// A PDF by its name, whatever the engine.
pub(crate) fn pdf_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("pdf"))
}

fn engine_there() -> bool {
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
        }
    }
}

/// The start of the copies' names, by which those left by a copy of the app closed by force are
/// found again (`temp_file::remove_old_copies`); the test copy has its own.
pub(crate) fn temp_prefix() -> String {
    format!("{}-pdf-", crate::test_copy::NAME)
}

impl OnDisk {
    /// The file on this computer (`occt::local`), read where it is.
    pub(crate) fn local(path: PathBuf) -> Self {
        OnDisk { path, copy: false }
    }

    /// A copy of a PDF of a phone or a server: a new file only the user can read
    /// (`temp_file::create`).
    pub(crate) fn copy(bytes: &[u8]) -> Result<Self, String> {
        let (path, mut f) = crate::temp_file::create(&temp_prefix(), "pdf").map_err(|e| e.to_string())?;
        let copy = OnDisk { path, copy: true };
        std::io::Write::write_all(&mut f, bytes).map_err(|e| e.to_string())?;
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

    /// Page `page` (from 0), its long side `side` at most.
    pub(crate) fn page(&self, page: u32, side: u32) -> Result<image::RgbaImage, String> {
        ready()?;
        #[cfg(test)]
        if fake::on() {
            return fake::render(&self.path, page, side).map_err(said);
        }
        crate::pdf_engine::render(&self.path, page, side).map_err(said)
    }

    /// The first page for the viewer, and the PDF with its pages to turn them.
    pub(crate) fn opened(self) -> Result<(ColorImage, Doc), String> {
        let pages = self.pages()?;
        let first = self.page(0, PAGE_SIDE)?;
        Ok((picture(first), Doc { file: Arc::new(self), pages }))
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

/// Without the engine the error the viewer and the grid tell (`missing`), not asked of it, and
/// before the file is read (from a phone or a server, whole, for nothing).
pub(crate) fn ready() -> Result<(), String> {
    if engine_there() { Ok(()) } else { Err(missing()) }
}

/// A page for the screen.
pub(crate) fn picture(page: image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([page.width() as usize, page.height() as usize], page.as_raw())
}

/// A PDF open in the viewer (or next to it): its file, kept while it is there, and its pages.
pub(crate) struct Doc {
    pub(crate) file: Arc<OnDisk>,
    pub(crate) pages: u32,
}

/// What the loader sends of a PDF for the viewer (`Msg::Pdf`).
pub(crate) enum Got {
    /// Read with its first page (in `Msg::Loaded`): the path and the PDF.
    Doc(String, Arc<Doc>),
    /// A page asked by the viewer (`Loader::pdf_page`).
    Page { path: String, page: u32, image: Result<ColorImage, String> },
}

/// Where the viewer is in a PDF: the page shown, the one asked and still being drawn, and why the
/// one shown could not be drawn.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Place {
    pub(crate) at: u32,
    pub(crate) wanted: Option<u32>,
    pub(crate) failed: Option<String>,
}

/// What a turn of the page asks (`Place::turn`).
#[derive(Debug, PartialEq)]
pub(crate) enum Turn {
    /// This page, to be drawn.
    Draw(u32),
    /// Back to the page shown, while another one was being drawn: nothing to draw.
    Back,
}

impl Place {
    /// The page the viewer is going to: the one being drawn, or the one shown.
    pub(crate) fn going(&self) -> u32 {
        self.wanted.unwrap_or(self.at)
    }

    /// Page Down (`down`) or Page Up, from the page asked last, among `pages`; `None` past the
    /// first or the last, where those keys go to another file as without pages.
    pub(crate) fn turn(&mut self, pages: u32, down: bool) -> Option<Turn> {
        let from = self.going();
        let to = if down { from + 1 } else { from.checked_sub(1)? };
        if to >= pages {
            return None;
        }
        if to == self.at && self.failed.is_none() {
            self.wanted = None;
            return Some(Turn::Back);
        }
        self.wanted = Some(to);
        Some(Turn::Draw(to))
    }

    /// Page `page` drawn (`Ok`) or not: true when it is the one asked last, now the page of the
    /// viewer. One asked before it, late, is dropped.
    pub(crate) fn arrived(&mut self, page: u32, r: Result<(), String>) -> bool {
        if self.wanted != Some(page) {
            return false;
        }
        (self.at, self.wanted, self.failed) = (page, None, r.err());
        true
    }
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
/// of its own colour (`colour`); a page it marks as broken gives an error.
#[cfg(test)]
pub(crate) mod fake {
    use std::path::Path;

    /// Set in the process of a test of the whole app (`own_folder_with`), whose PDFs are read on
    /// the loader's threads: the stand-in for all of them, there only.
    pub(crate) const VAR: &str = "EYECANSEE_FAKE_PDF";

    /// The stand-in is the engine: on this thread (`pretend_engine`), or in this process (`VAR`).
    pub(crate) fn on() -> bool {
        super::FAKE.get() || std::env::var_os(VAR).is_some()
    }

    /// The bytes of a fake PDF of `pages` pages, page `broken` not drawn.
    pub(crate) fn file(pages: u32, broken: Option<u32>) -> Vec<u8> {
        format!("%PDF-fake {pages} {}", broken.map_or(-1, i64::from)).into_bytes()
    }

    fn read(path: &Path) -> Result<(u32, Option<u32>), (String, String)> {
        let text = std::fs::read_to_string(path).map_err(|e| ("error-detail".to_string(), e.to_string()))?;
        let mut words = text.strip_prefix("%PDF-fake ").ok_or(("pdf-fake-broken".to_string(), String::new()))?.split(' ');
        let mut next = || words.next().and_then(|w| w.parse::<i64>().ok()).ok_or(("pdf-fake-broken".to_string(), String::new()));
        Ok((next()? as u32, u32::try_from(next()?).ok()))
    }

    /// The colour of page `page`.
    pub(crate) fn colour(page: u32) -> [u8; 4] {
        [(page * 40 % 256) as u8, 100, 200, 255]
    }

    pub(crate) fn page_count(path: &Path) -> Result<u32, (String, String)> {
        read(path).map(|(pages, _)| pages)
    }

    /// A page as tall as `side` (at most 80 pixels), three quarters as wide.
    pub(crate) fn render(path: &Path, page: u32, side: u32) -> Result<image::RgbaImage, (String, String)> {
        let (pages, broken) = read(path)?;
        if page >= pages || broken == Some(page) {
            return Err(("pdf-fake-page".to_string(), page.to_string()));
        }
        let h = side.min(80);
        Ok(image::RgbaImage::from_pixel(h * 3 / 4, h, image::Rgba(colour(page))))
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
        assert_eq!(first.pixels[0], eframe::egui::Color32::from_rgba_unmultiplied(0, 100, 200, 255));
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

    /// Page Down and Page Up go from the page asked last, not from the one shown, so pressed fast
    /// they go on; past the ends nothing (another file, as without pages); a page drawn late,
    /// asked before the last, is dropped.
    #[test]
    fn turning_the_pages() {
        let mut p = Place::default();
        assert_eq!(p.turn(3, false), None, "before the first");
        assert_eq!(p.turn(3, true), Some(Turn::Draw(1)));
        assert_eq!(p.turn(3, true), Some(Turn::Draw(2)));
        assert_eq!(p.turn(3, true), None, "past the last");
        assert_eq!(p.going(), 2);
        assert!(!p.arrived(1, Ok(())), "late: dropped");
        assert_eq!(p.at, 0);
        assert!(p.arrived(2, Ok(())));
        assert_eq!(p, Place { at: 2, wanted: None, failed: None });
        assert_eq!(p.turn(3, false), Some(Turn::Draw(1)));
        assert_eq!(p.turn(3, true), Some(Turn::Back), "back on the page shown: nothing to draw");
        assert_eq!(p, Place { at: 2, wanted: None, failed: None });
        assert_eq!(p.turn(3, false), Some(Turn::Draw(1)));
        assert!(p.arrived(1, Err("broken".into())));
        assert_eq!(p, Place { at: 1, wanted: None, failed: Some("broken".into()) });
    }
}
