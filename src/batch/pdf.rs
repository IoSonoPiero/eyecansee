//! Convert… of several pictures into one PDF (#22): a page for each, in the order of the grid, and
//! the pages of a TIFF one after the other. One picture decoded at a time; in memory stay only the
//! pages already compressed, and the file is written once they are all there: cancelled, too large
//! or with the disk full, nothing of it stays. What cannot be read is left out and said, the PDF
//! is made with the others. Videos and audio files are converted as always, beside it.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::{Job, Progress, away, meta_too_large, prepared, read_picture};
use crate::encode::pdf::{self, Document, Page};
use crate::encode::{Format, Options, Original};
use crate::encoders::LeftOut;
use crate::ffmpeg_files::failed;
use crate::save_stop::{STOPPED, Stop, write_free};
use crate::source::{self, Error, Store};
use crate::transform::Turn;

/// The PDF would be past `pdf::LIMIT`, so it was not made; with its name.
pub const TOO_LARGE: &str = pdf::PAST_LIMIT;
/// None of the pictures could be read, so there is no PDF; with its name.
pub const NOTHING: &str = "batch-pdf-nothing";
/// The PDF could not be written, with why.
pub const NOT_MADE: &str = "batch-pdf-not-made";

/// A picture made into a page.
pub(super) struct Made {
    pub(super) page: Page,
    /// What its JPEG has no room for (#217).
    pub(super) left: LeftOut,
    pub(super) resized: bool,
}

/// The picture `bytes` (named `name`) after `job` as a page. `page`: as in `picture_made`.
pub(super) fn page_of(bytes: &[u8], name: &str, job: &Job, sibling: crate::model::Sibling, (sidecar, page): (Option<&[u8]>, bool)) -> Result<Made, Error> {
    let ready = prepared(bytes, name, job, sibling, page)?;
    let options = Options { format: Format::Pdf, turn: Turn::default(), ..job.options };
    let original = Original::with_meta_beside(ready.image, bytes, name, sidecar).changed(ready.cut.is_some()).part(ready.cut.is_some()).alone().turned(job.turn);
    let page = original.pdf_page(&options).map_err(|e| failed(name, e))?;
    Ok(Made { page, left: original.left_out(&options), resized: ready.resized })
}

/// Why the PDF `pdf`, made of the file `name`, was not made.
pub(super) fn refused(pdf: &str, name: &str, e: String) -> Error {
    if e == TOO_LARGE { (TOO_LARGE, pdf.to_string()) } else { failed(name, e) }
}

/// The name of the file for the one `typed`, with or without ".pdf"; `None` when it is empty. A dot
/// in it is no extension: "Beach 12.30" is "Beach 12.30.pdf".
pub(crate) fn file_name(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let at = typed.len().checked_sub(4).filter(|at| typed.is_char_boundary(*at) && typed[*at..].eq_ignore_ascii_case(".pdf"));
    let stem = typed[..at.unwrap_or(typed.len())].trim_end();
    (!stem.is_empty()).then(|| format!("{stem}.pdf"))
}

/// The PDF of all the pictures of a work, as it is being made. Once `Progress::one_pdf` says how it
/// ended, the pictures left are not read.
pub(super) struct One {
    name: String,
    doc: Document,
    /// The pictures in it, and the bytes of their files.
    images: usize,
    before: u64,
    /// Those with a part of their metadata left out, said if the PDF is made.
    left_out_meta: Vec<(&'static str, String)>,
}

impl One {
    /// The PDF `job` asks for, if it does. One whose name the destination cannot hold is not begun.
    pub(super) fn of(job: &Job, p: &Progress) -> Option<One> {
        let name = job.one_pdf.clone().filter(|_| job.format == Some(Format::Pdf))?;
        if let Err(e) = p.fits(&name) {
            end(p, Err(e));
        }
        Some(One { name, doc: Document::new(), images: 0, before: 0, left_out_meta: Vec::new() })
    }

    /// The picture at `path` (named `name`) after `job` as the next page; a TIFF, all its pages or
    /// none. `Err`: it is not in the PDF, which goes on without it.
    pub(super) async fn add(&mut self, op: &Store, path: &str, name: &str, job: &Arc<Job>, p: &Arc<Progress>) -> Result<(), Error> {
        if p.one_pdf.lock().unwrap().is_some() {
            return Ok(());
        }
        let (read, before) = read_picture(op, path, name, job).await?;
        let (room, n, q) = (self.doc.room(), name.to_string(), p.clone());
        let made = match read {
            Ok(paged) => away(op, path, job, p, move |j, _| {
                let (mut pages, mut weight) = (Vec::new(), 0);
                let (left, _) = paged.for_pdf(j, paged.step(&q, 1000), |page| {
                    weight += page.len();
                    pages.push(page);
                    if weight > room { Err((TOO_LARGE, n.clone())) } else { Ok(()) }
                })?;
                Ok((pages, left))
            }).await,
            Err((bytes, sidecar)) => away(op, path, job, p, move |j, sibling| {
                let made = page_of(&bytes, &n, j, sibling, (sidecar.as_deref(), false))?;
                if made.page.len() > room { Err((TOO_LARGE, n)) } else { Ok((vec![made.page], made.left)) }
            }).await,
        };
        // Weighed again with what describes each page: past the limit nothing is made, so a part of
        // a TIFF never stays in.
        let made = made.and_then(|(pages, left)| {
            pages.into_iter().try_for_each(|page| self.doc.add(page)).map_err(|e| refused(&self.name, name, e))?;
            Ok(left)
        });
        let left = match made {
            Err((TOO_LARGE, _)) => {
                log!("batch: the PDF {:?} is past its limit with {name:?}, after {} pictures", self.name, self.images);
                end(p, Err((TOO_LARGE, self.name.clone())));
                self.doc = Document::new();
                return Ok(());
            }
            made => made?,
        };
        self.images += 1;
        self.before += before;
        self.left_out_meta.extend(meta_too_large(name, left));
        Ok(())
    }

    /// Every picture seen: the PDF written into `dest` of `out`, under a name free there. Cancelled, or
    /// with the phone of the pictures gone, nothing is written and its pictures are not done.
    pub(super) async fn write(self, p: &Progress, out: &Store, dest: &str) {
        if p.one_pdf.lock().unwrap().is_some() {
            return;
        }
        let One { name, doc, images, before, left_out_meta } = self;
        if p.cancel.load(Ordering::Relaxed) || p.phone_gone() {
            p.done.fetch_sub(images, Ordering::Relaxed);
            return;
        }
        if doc.pages() == 0 {
            return end(p, Err((NOTHING, name)));
        }
        *p.current.lock().unwrap() = name.clone();
        p.part.store(0, Ordering::Relaxed);
        let pages = doc.pages();
        let data = match doc.finish() {
            Ok(data) => data,
            Err(e) => return end(p, Err(refused(&name, &name, e))),
        };
        let after = data.len() as u64;
        match stopped_by(p, |stop| async move { write_free(out, &format!("{dest}{name}"), data, &stop).await }).await {
            Ok(path) => {
                p.sized(Some(before), Some(after));
                p.in_pdf.store(images, Ordering::Relaxed);
                p.pdf_pages.store(pages, Ordering::Relaxed);
                p.left_out_meta.lock().unwrap().extend(left_out_meta);
                end(p, Ok(source::name(&path).to_string()));
                p.saved.lock().unwrap().push(path);
            }
            Err((STOPPED, _)) => {
                p.done.fetch_sub(images, Ordering::Relaxed);
            }
            Err(e) => end(p, Err(e)),
        }
    }
}

/// How the PDF ended, for the summary: the name it got, or why it was not made.
fn end(p: &Progress, r: Result<String, Error>) {
    *p.one_pdf.lock().unwrap() = Some(r);
}

/// `write`, given a stop raised by the Cancel of the work.
async fn stopped_by<T, F: Future<Output = T>>(p: &Progress, write: impl FnOnce(Stop) -> F) -> T {
    let stop = Stop::default();
    let write = write(stop.clone());
    let watch = async {
        while !p.cancel.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        stop.raise();
        std::future::pending::<std::convert::Infallible>().await
    };
    tokio::select! {
        r = write => r,
        never = watch => match never {},
    }
}

#[cfg(test)]
mod tests;
