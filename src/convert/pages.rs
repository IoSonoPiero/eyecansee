//! Save as… of a TIFF of several pages (#439): the page shown, or all of them in a new TIFF or in a
//! PDF (#22), each encoded with the options chosen, one at a time in memory.

use eframe::egui;

use super::Window;
use crate::App;
use crate::encode::{Format, Options, Original, pdf};
use crate::save_stop::{STOPPED, Stop};
use crate::source::{Error, Store};
use crate::tiff_file::mark::Mark;
use crate::tiff_file::rewrite;
use crate::transform::Turn;

/// A page could not be read or encoded, so nothing was saved; with its number.
pub(super) const PAGE_FAILED: &str = "convert-page-failed";

/// A page, or those made with the file they make, would take over half of the memory: nothing was saved,
/// and no page is at fault (R14.1).
const PAGES_TOO_LARGE: &str = "convert-pages-too-large";

/// How the errors of `PAGES_TOO_LARGE` begin, for the log.
const MEMORY: &str = "too large for the memory";

/// The formats whose files hold several pages.
fn many(f: Format) -> bool {
    matches!(f, Format::Tiff | Format::Pdf)
}

/// What is done to every page.
struct Work {
    options: Options,
    /// The page shown (from 0), which alone has the turn of the viewer.
    shown: usize,
    /// Which one it is, should the file have changed since.
    mark: Option<Mark>,
    /// The XMP beside the file (#24).
    sidecar: Option<Vec<u8>>,
    /// Large pages decoded all the same (`view_memory::anyway`).
    anyway: bool,
    stop: Stop,
    /// The name of the new file, and the most bytes it may have as a PDF.
    file: String,
    limit: usize,
    /// The memory of this computer.
    ram: u64,
}

impl App {
    /// How many pages the TIFF of the page `w` has, when it is one of several, also once its place was
    /// left; not the picture of the editor, which is that page alone.
    pub(crate) fn convert_page_count(&self, w: &Window) -> Option<usize> {
        if w.place.is_some() { w.pages } else { self.page_count(&w.path) }.filter(|n| *n > 1)
    }

    /// All the pages go in the new file.
    pub(super) fn convert_whole(&self, w: &Window) -> bool {
        w.all_pages && many(w.options.format) && self.convert_page_count(w).is_some()
    }

    /// Under the options of a TIFF or a PDF, for a file of several pages: the box of all of them,
    /// ticked at first.
    pub(super) fn pages_box(&self, ui: &mut egui::Ui, w: &mut Window) {
        if let Some(count) = self.convert_page_count(w).filter(|_| many(w.options.format)) {
            ui.checkbox(&mut w.all_pages, self.i18n.t_args("convert-all-pages", &[("total", &count.to_string())]));
        }
    }

    /// Which of the pictures of the file goes in the new one, when not all of them do.
    pub(super) fn pages_note(&self, w: &Window) -> Option<String> {
        let Some(count) = self.convert_page_count(w) else {
            // The other frames of an animation (as Convert… says, leaving it out).
            let frames = w.place.is_none() && self.animated.contains(&w.path) && self.page_count(&w.path).is_none();
            return frames.then(|| self.i18n.t("convert-first-only"));
        };
        let page = (w.at.unwrap_or(0) + 1).to_string();
        (!self.convert_whole(w)).then(|| self.i18n.t_args("convert-one-page", &[("n", &page), ("total", &count.to_string())]))
    }

    /// Save pressed with all the pages: the original read again, its pages made one after the
    /// other and written as the new file `path` of `to`, the place `base`, under a name free there. `true`: started.
    /// The original is where it was opened, also once that place was left (D430): one not there, or
    /// with fewer pages than the box said, saves nothing, never one page or some of them in silence.
    pub(super) fn save_all_pages(&self, ctx: &egui::Context, w: &Window, (to, base): (Store, String), path: String, stop: Stop) -> bool {
        let left = w.place.as_ref().map(|p| p.store.in_use());
        let Some(from) = left.or_else(|| self.loader.as_ref().map(crate::loader::Loader::store)) else { return false };
        let (original, asked) = (w.path.clone(), self.convert_page_count(w).unwrap_or(0));
        let (options, shown, anyway) = (w.options, w.at.unwrap_or(0), crate::view_memory::anyway(w.original_base(&self.base), &w.path, false));
        let file = crate::source::name(&path).to_string();
        let (tx, ctx, mark) = (self.tx.clone(), ctx.clone(), w.original.as_ref().and_then(|r| r.as_ref().ok()).and_then(|(o, ..)| o.mark));
        self.rt.spawn(async move {
            let made = async {
                let bytes = from.read(&original).await?;
                let sidecar = crate::sidecar::read(&from, &original).await.map(|s| s.xmp);
                let work = Work { options, shown, mark, sidecar, anyway, stop: stop.clone(), file, limit: pdf::LIMIT, ram: crate::thumb_memory::ram() };
                let name = original.clone();
                let pages = move || match rewrite::whole(&bytes) {
                    Ok(there) if there < asked => Err((crate::save_back::pages::changed(true), crate::source::name(&name).to_string())),
                    _ => all_pages(&bytes, &name, &work),
                };
                tokio::task::spawn_blocking(pages).await.unwrap_or_else(|e| Err(crate::ffmpeg_files::failed(crate::source::name(&original), e.to_string())))
            };
            let r = match made.await {
                Ok(data) => match crate::save_stop::write_free(&to, &path, data, &stop).await {
                    Err(e) => Err(to.told(e).await),
                    saved => saved,
                },
                Err(e) => Err(from.told(e).await),
            };
            let _ = tx.send(crate::loader::Msg::Saved(base, path, r));
            ctx.request_repaint();
        });
        true
    }
}

/// The new file of every page of the TIFF `bytes` called `name`: all of them, or an error. A PDF
/// past its limit stops at the page that goes past it.
fn all_pages(bytes: &[u8], name: &str, work: &Work) -> Result<Vec<u8>, Error> {
    let count = rewrite::whole(bytes).map_err(|e| e.source())?;
    let shown = match work.mark {
        Some(mark) if !work.options.turn.is_none() => mark.find(bytes).ok_or_else(|| (crate::save_back::pages::changed(true), crate::source::name(name).to_string()))?,
        _ => work.shown,
    };
    let (mut made, mut document) = (Vec::new(), pdf::Document::within(work.limit));
    let past_limit = || (pdf::PAST_LIMIT, work.file.clone());
    for n in 0..count {
        if work.stop.raised() {
            return Err((STOPPED, String::new()));
        }
        let page = page(&rewrite::alone(bytes, n), name, n == shown, work, work.ram).and_then(|(original, o)| match o.format {
            Format::Pdf => document.add(original.pdf_page(&o)?),
            _ => {
                made.push(original.encode(&o)?);
                // The pages made stay there until the new file is, as large as they together.
                let need = (bytes.len() + 2 * made.iter().map(Vec::len).sum::<usize>()) as u64;
                if !work.anyway && crate::thumb_memory::over_half(need, work.ram) { Err(format!("{MEMORY} with those before: {} MiB", need >> 20)) } else { Ok(()) }
            }
        });
        page.map_err(|e| {
            log!("save as: page {} of {name:?} not made: {e}", n + 1);
            match e {
                e if e == pdf::PAST_LIMIT => past_limit(),
                e if e.starts_with(MEMORY) => (PAGES_TOO_LARGE, String::new()),
                _ => (PAGE_FAILED, (n + 1).to_string()),
            }
        })?;
    }
    match work.options.format {
        // Else refused only without pages, or with more than a PDF counts.
        Format::Pdf => document.finish().map_err(|e| if e == pdf::PAST_LIMIT { past_limit() } else { ("convert-error-other", e) }),
        _ => rewrite::join(&made).map_err(|e| e.source()),
    }
}

/// A page (`shown`: the one shown), alone in the file `bytes`, and the options it is encoded with,
/// as the page of Save as… encodes that one.
fn page(bytes: &[u8], name: &str, shown: bool, work: &Work, ram: u64) -> Result<(Original, Options), String> {
    let size = bytes.len() as u64;
    if !work.anyway && let Some(need) = crate::view_memory::estimate(bytes, size, name, crate::view_memory::Use::Whole).over_half(bytes.len(), size, name, ram) {
        return Err(format!("{MEMORY}: {} MiB", need >> 20));
    }
    let image = crate::decode::decode_full(bytes, name)?;
    let turn = if shown { work.options.turn } else { Turn::default() };
    Ok((Original::with_meta_beside(image, bytes, name, work.sidecar.as_deref()).alone(), Options { turn, ..work.options }))
}

/// Where the file of the page goes: the folder chosen, or the open place.
pub(super) fn destination(w: &Window, app: &App) -> Option<Store> {
    w.dest_store().or_else(|| app.loader.as_ref().map(crate::loader::Loader::store))
}

#[cfg(test)]
mod tests;
