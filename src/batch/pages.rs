//! Converting and resizing a TIFF of several pages (#439): one page at a time in memory, each read
//! as the TIFF of that page alone (`rewrite::one`), so with its own metadata. Into a TIFF they
//! go in one file, all of them or no file, and into a PDF too (#22); into another format each has a
//! file of its own, with the number of the page in its name, and a page that cannot be read does
//! not stop the others.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::{Job, Made, Progress, SKIP_SAME_SIZE, SKIP_TOO_LARGE, Size, decodes, pdf, picture_made, saved_picture, tagged, too_large, with_ext};
use crate::encode::Format;
use crate::encode::pdf::{Document, Page};
use crate::encoders::LeftOut;
use crate::source::{Error, Store};
use crate::tiff_file::{self, Pages, rewrite};
use crate::transform::Turn;

/// A page could not be converted, so the TIFF of all of them was not made: with the page.
pub const PAGE_NOT_MADE: &str = "batch-page-not-made";
/// Pages missing from the end of the file, so the TIFF was not made; with the file.
pub const PAGES_CUT: &str = "batch-pages-cut";
/// The same, the pages that are there saved each in its file.
pub const PAGES_CUT_SOME: &str = "batch-pages-cut-some";
/// The pages could not be put together in one TIFF; with the file.
pub const PAGES_NOT_JOINED: &str = "batch-pages-not-joined";
/// `PAGE_NOT_MADE` and `PAGES_CUT` for a PDF: none of the pages of the TIFF is in one.
pub const PAGE_NOT_IN_PDF: &str = "batch-page-not-in-pdf";
pub const PAGES_CUT_PDF: &str = "batch-pages-cut-pdf";

/// A TIFF converted page by page.
pub(super) struct Paged {
    bytes: Arc<Vec<u8>>,
    name: String,
    sidecar: Option<Vec<u8>>,
    pages: Pages,
    /// Large pages decoded all the same (`view_memory::anyway`).
    anyway: bool,
    ram: u64,
}

impl Paged {
    /// The file `bytes` called `name`, when it is a TIFF that `job` works on page by page: several
    /// pages, or one whose small copy comes before it. `Err`: the bytes and the sidecar back.
    pub(super) fn of(bytes: Vec<u8>, name: &str, sidecar: Option<Vec<u8>>, job: &Job, anyway: bool) -> Result<Paged, (Vec<u8>, Option<Vec<u8>>)> {
        let found = decodes(job).then(|| tiff_file::count(&bytes, name)).flatten().and_then(|_| tiff_file::pages(&mut std::io::Cursor::new(&bytes)).ok());
        match found.filter(|p| p.cut || p.list.len() > 1 || p.list[0].at != p.first) {
            Some(pages) => Ok(Paged { bytes: Arc::new(bytes), name: name.to_string(), sidecar, pages, anyway, ram: crate::thumb_memory::ram() }),
            None => Err((bytes, sidecar)),
        }
    }

    /// All the pages go in one new file.
    pub(super) fn one_file(job: &Job) -> bool {
        job.format.is_none_or(|f| matches!(f, Format::Tiff | Format::Pdf))
    }

    /// The name of the page `n` (from 0), as its new file has it: "scan (page 3).tif".
    fn page_name(&self, n: usize, job: &Job) -> String {
        if self.pages.list.len() == 1 && !self.pages.cut { self.name.clone() } else { tagged(&self.name, &format!(" ({} {})", job.page, n + 1)) }
    }

    /// The page `n` as a file of its own with its name, unless too large for the memory.
    fn alone(&self, n: usize, job: &Job) -> Result<(Vec<u8>, String), Error> {
        let (page, name) = (rewrite::alone(&self.bytes, n), self.page_name(n, job));
        if !self.anyway && too_large(job, (&page, page.len() as u64, &name), self.ram).is_some() {
            return Err((SKIP_TOO_LARGE, name));
        }
        Ok((page, name))
    }

    /// The page `n` after `job`, its name without the tags of the job, and whether it was resized.
    fn made(&self, n: usize, job: &Job) -> Result<(Made, bool), Error> {
        let (page, name) = self.alone(n, job)?;
        let job = Job { anyway: self.anyway, ..job.clone() };
        picture_made(&page, &name, &job, &|_| None, (self.sidecar.as_deref(), true))
    }

    /// The new file of the page `n`, for a format of one picture.
    pub(super) fn file_of(&self, n: usize, job: &Job) -> Result<Made, Error> {
        self.made(n, job).map(|((name, data, left), resized)| (job.named(name, resized), data, left))
    }

    /// The new TIFF of all the pages, or none: a page less would go unsaid. `step`, called before
    /// each page with its number, stops the work when it is `false`.
    pub(super) fn tiff_of(&self, job: &Job, step: impl Fn(usize) -> bool) -> Result<Made, Error> {
        if self.pages.cut {
            return Err((PAGES_CUT, self.name.clone()));
        }
        let name = job.format.map_or_else(|| self.name.clone(), |f| with_ext(&self.name, f));
        // Only turned: nothing encoded again, a fax stays a fax.
        if job.format.is_none()
            && job.size == Size::Same
            && self.sidecar.is_none()
            && let Ok(data) = rewrite::turn(&self.bytes, job.turn, None)
        {
            return Ok((job.named(name, false), data, Default::default()));
        }
        // `None`: already of the size asked, copied as it is.
        let (mut made, mut any_resized) = (Vec::new(), false);
        for n in 0..self.pages.list.len() {
            if !step(n) {
                return Err((crate::save_stop::STOPPED, String::new()));
            }
            made.push(match self.made(n, job) {
                Ok(((_, data, _), resized)) => {
                    any_resized |= resized;
                    Some(data)
                }
                Err((SKIP_SAME_SIZE, _)) => None,
                Err((id, detail)) => {
                    log!("page {} of {:?} not converted: {id} {detail:?}", n + 1, self.name);
                    return Err((PAGE_NOT_MADE, self.page_name(n, job)));
                }
            });
            // The pages made stay there until the new file is, as large as they together.
            let need = self.bytes.len() + 2 * made.iter().flatten().map(Vec::len).sum::<usize>();
            if !self.anyway && crate::thumb_memory::over_half(need as u64, self.ram) {
                log!("{:?}: too large for the memory at the page {}", self.name, n + 1);
                return Err((SKIP_TOO_LARGE, self.name.clone()));
            }
        }
        if made.iter().all(Option::is_none) {
            return Err((SKIP_SAME_SIZE, self.name.clone()));
        }
        let mut data = self.joined(&made);
        // A page copied and one made new, in the two byte orders: the first encoded again too,
        // without loss.
        if data == Err(tiff_file::Error::ByteOrder) {
            let again = Job { format: Some(Format::Tiff), ..Job::default() };
            for (n, page) in made.iter_mut().enumerate().filter(|(_, page)| page.is_none()) {
                *page = Some(self.made(n, &again)?.0.1);
            }
            data = self.joined(&made);
        }
        match data {
            Ok(data) => Ok((job.named(name, any_resized), data, Default::default())),
            Err(e) => {
                log!("pages of {:?} not put together: {e:?}", self.name);
                Err((PAGES_NOT_JOINED, self.name.clone()))
            }
        }
    }

    /// Every page after `job` given to `take` as a page of a PDF, one at a time, or an error: a page
    /// less would go unsaid. `step` as in `tiff_of`. What the JPEGs of the pages leave out, and
    /// whether some were resized.
    pub(super) fn for_pdf(&self, job: &Job, step: impl Fn(usize) -> bool, mut take: impl FnMut(Page) -> Result<(), Error>) -> Result<(LeftOut, bool), Error> {
        if self.pages.cut {
            return Err((PAGES_CUT_PDF, self.name.clone()));
        }
        let (mut left, mut any_resized) = (LeftOut::default(), false);
        for n in 0..self.pages.list.len() {
            if !step(n) {
                return Err((crate::save_stop::STOPPED, String::new()));
            }
            let made = self.alone(n, job).and_then(|(page, name)| pdf::page_of(&page, &name, job, &|_| None, (self.sidecar.as_deref(), true)));
            let made = made.map_err(|(id, detail)| {
                log!("page {} of {:?} not in the PDF: {id} {detail:?}", n + 1, self.name);
                (PAGE_NOT_IN_PDF, self.page_name(n, job))
            })?;
            left = LeftOut { exif: left.exif || made.left.exif, xmp: left.xmp || made.left.xmp, iptc: left.iptc || made.left.iptc, icc: left.icc || made.left.icc, unread: left.unread || made.left.unread, ..left };
            any_resized |= made.resized;
            take(made.page)?;
        }
        Ok((left, any_resized))
    }

    /// The new PDF of all the pages, or none.
    pub(super) fn pdf_of(&self, job: &Job, step: impl Fn(usize) -> bool) -> Result<Made, Error> {
        let name = with_ext(&self.name, Format::Pdf);
        let mut doc = Document::new();
        let refused = |e| pdf::refused(&name, &self.name, e);
        let (left, resized) = self.for_pdf(job, step, |page| doc.add(page).map_err(refused))?;
        let data = doc.finish().map_err(refused)?;
        Ok((job.named(name, resized), data, left))
    }

    /// How far the work on the pages is, of the `share` of the bar (thousandths) it has, told to `p`
    /// before each; `false` once cancelled.
    pub(super) fn step(&self, p: &Arc<Progress>, share: usize) -> impl Fn(usize) -> bool + use<> {
        let (count, p) = (self.pages.list.len(), p.clone());
        move |n| {
            p.part.store((n * share / count) as u32, Ordering::Relaxed);
            !p.cancel.load(Ordering::Relaxed)
        }
    }

    /// The TIFF of the pages `made`, those of the file itself where there is none.
    fn joined(&self, made: &[Option<Vec<u8>>]) -> Result<Vec<u8>, tiff_file::Error> {
        let pieces: Vec<_> = made.iter().enumerate().map(|(n, new)| match new {
            Some(new) => rewrite::Piece { file: new, page: 0, turn: Turn::default() },
            None => rewrite::Piece { file: &self.bytes, page: n, turn: Turn::default() },
        }).collect();
        rewrite::write(&pieces)
    }
}

/// The TIFF `paged` after `job`, written into `dest` of `out` and counted in `p`: one file, or one
/// for each page as it is made. Cancelled, the files already whole stay. `Err`: nothing of it saved.
pub(super) async fn run(paged: Paged, job: &Arc<Job>, p: &Arc<Progress>, (out, dest, taken): (&Store, &str, &mut HashSet<String>)) -> Result<(), Error> {
    let paged = Arc::new(paged);
    let (count, before) = (paged.pages.list.len(), paged.bytes.len() as u64);
    if Paged::one_file(job) {
        let (this, j, step) = (paged.clone(), job.clone(), paged.step(p, 500));
        let work = move || if j.format == Some(Format::Pdf) { this.pdf_of(&j, step) } else { this.tiff_of(&j, step) };
        let (name, data, left) = blocking(p, &paged.name, work).await?;
        // The other half of the bar is the writing.
        p.part.store(500, Ordering::Relaxed);
        return saved_picture(p, 1000, (out, dest, taken), &paged.name, (name, data, before, left)).await.map(drop);
    }
    let (mut saved, mut failed, mut stopped, mut written) = (0, Vec::new(), false, true);
    for n in 0..count {
        stopped = p.cancel.load(Ordering::Relaxed);
        if stopped {
            break;
        }
        let name = paged.page_name(n, job);
        *p.current.lock().unwrap() = name.clone();
        p.part.store((n * 1000 / count) as u32, Ordering::Relaxed);
        let (this, j) = (paged.clone(), job.clone());
        match blocking(p, &name, move || this.file_of(n, &j)).await {
            Ok((new_name, data, left)) => {
                // The size of the original once.
                let before = if saved == 0 { before } else { 0 };
                let end = ((n + 1) * 1000 / count) as u32;
                match saved_picture(p, end, (out, dest, taken), &name, (new_name, data, before, left)).await {
                    Ok(true) => saved += 1,
                    // Not written, and said: the others would fail the same (a full disk).
                    Ok(false) => written = false,
                    Err(_) => stopped = true,
                }
                if stopped || !written {
                    break;
                }
            }
            Err(_) if p.cancel.load(Ordering::Relaxed) => {
                stopped = true;
                break;
            }
            Err(e) => failed.push(e),
        }
    }
    if stopped {
        // The original is not done; the pages saved are said.
        p.page_files.fetch_add(saved, Ordering::Relaxed);
        return Err((crate::save_stop::STOPPED, String::new()));
    }
    if saved == 0 {
        return failed.into_iter().next().filter(|_| written).map_or(Ok(()), Err);
    }
    p.page_files.fetch_add(saved, Ordering::Relaxed);
    if written {
        p.paged.fetch_add(1, Ordering::Relaxed);
        if paged.pages.cut {
            failed.push((PAGES_CUT_SOME, paged.name.clone()));
        }
    }
    p.pages_left_out.lock().unwrap().extend(failed);
    Ok(())
}

/// `work` away from the runtime's threads, a HEIC encoded stopped by Cancel (#416).
async fn blocking(p: &Arc<Progress>, name: &str, work: impl FnOnce() -> Result<Made, Error> + Send + 'static) -> Result<Made, Error> {
    let p = p.clone();
    let made = tokio::task::spawn_blocking(move || crate::heic_write::stopping_when(move || p.cancel.load(Ordering::Relaxed), work)).await;
    made.unwrap_or_else(|e| Err(crate::ffmpeg_files::failed(name, e.to_string())))
}

#[cfg(test)]
pub(crate) mod tests;
