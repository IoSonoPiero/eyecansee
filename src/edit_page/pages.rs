//! The editor on a page of a TIFF of several (#439): the page it opens, and its saves, a copy or
//! over the original, which have all the pages with that one edited, the others not compressed
//! again. Save as… has the page alone, as the picture of any other file.

use std::sync::Arc;

use crate::App;
use crate::edit::doc::Doc;
use crate::edit::save::{self, Depth, Plan};
use crate::encode::{Format, Original, TiffCompression};
use crate::meta_strip::Keep;
use crate::source::Error;
use crate::tiff_file::mark::Mark;
use crate::tiff_file::rewrite;

/// The page edited is no longer in the file, or not surely: nothing is written.
const CHANGED: &str = "edit-page-changed";

pub(super) fn changed(name: &str) -> Error {
    (CHANGED, name.to_string())
}

/// The file a save starts from and where the page edited, known by `mark`, is in it. `before`: the
/// one the save before started from, with its place; `now`: the file `name` as it is, read when
/// there was none, or when it is not the one last read or written. The pages others took out or
/// changed stay so, and the page edited is found where it is: never another in its place (the
/// first save took it by its number alone).
/// `written`: the page as the last save over the file left it, in whose place goes the one of
/// `before`, for the save to start from the original as always.
pub(super) fn start(mark: Option<Mark>, (before, at): (Option<Arc<Vec<u8>>>, usize), now: Option<Arc<Vec<u8>>>, written: Option<Option<Mark>>, name: &str) -> Result<(Arc<Vec<u8>>, usize), Error> {
    let (before, now) = match (before, now) {
        (Some(before), None) => return Ok((before, at)),
        (None, None) => return Err(changed(name)),
        (before, Some(now)) => (before, now),
    };
    // A picture alone in its file, then and now, is saved as any other.
    if !mark.is_some_and(|m| m.several) && !crate::save_back::pages::in_pages(&now, name) {
        return Ok((before.unwrap_or(now), at));
    }
    match (before, written) {
        (Some(before), _) if before == now => Ok((before, at)),
        (Some(before), Some(written)) => {
            let there = written.and_then(|m| m.find(&now)).ok_or_else(|| changed(name))?;
            log!("edit: the file changed, its page {} is now {}", at + 1, there + 1);
            let back = rewrite::one(&before, at).and_then(|page| rewrite::replace_page(&now, there, &page));
            Ok((Arc::new(back.map_err(|e| e.source())?), there))
        }
        _ => {
            let there = mark.and_then(|m| m.find(&now)).ok_or_else(|| changed(name))?;
            Ok((now, there))
        }
    }
}

/// A page of a file of several, in a save of the editor (`save::Prepared`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Page {
    /// From 0.
    pub(super) at: usize,
    pub(super) total: usize,
}

impl Page {
    /// The page `at` of the file `bytes` called `name`, when it is written by its pages
    /// (`save_back::pages::in_pages`): one with its thumbnail too.
    pub(super) fn of(bytes: &[u8], name: &str, at: usize) -> Option<Page> {
        let total = crate::save_back::pages::in_pages(bytes, name).then(|| crate::tiff_file::count(bytes, name))??;
        Some(Page { at, total })
    }

    /// `edit::save::plan_keeping` for this page: `bytes` is the whole file. Only turned, with all
    /// its metadata, its tag alone changes: not one page is compressed again, and a fax stays one.
    pub(super) fn plan(self, (doc, original): (&Doc, &Original), bytes: &[u8], (name, word, taken): (&str, &str, &[String]), keep: Keep) -> Result<Plan, Error> {
        // Pages not all there are said now, not once the file is confirmed.
        rewrite::whole(bytes).map_err(|e| e.source())?;
        let turned = keep == Keep::All && original.sidecar.is_none() && save::turned_only(doc, original);
        let data = if turned { Some(rewrite::turn(bytes, doc.turn, Some(self.at)).map_err(|e| e.source())?) } else { None };
        let depth = if turned { Depth::Kept } else { save::tiff_depth(original) };
        // A page only turned keeps its blocks as they are.
        let meta_left_out = if turned { Default::default() } else { save::left_out(doc, original, Format::Tiff, keep) };
        Ok(Plan { name: save::copy_name(name, None, word, taken), format: Format::Tiff, lossy: false, depth, data, hdr_lost: false, beyond: Default::default(), meta_left_out })
    }

    /// The whole file with this page edited (`edit::save::save_keeping`). The page is written in
    /// the byte order of this computer: in a file of the other one, more than 8 bits per colour go
    /// only not compressed.
    pub(super) fn make(self, (doc, original): (&Doc, &Original), bytes: &[u8], keep: Keep) -> Result<Vec<u8>, Error> {
        let page = save::tiff_page(doc, original, &crate::decode::usvg_options(), keep);
        let made = match rewrite::replace_page(bytes, self.at, &page(TiffCompression::Lzw)?) {
            Err(crate::tiff_file::Error::ByteOrder) => rewrite::replace_page(bytes, self.at, &page(TiffCompression::None)?),
            made => made,
        };
        made.map_err(|e| e.source())
    }
}

/// What the page of the TIFF `bytes` is no more once saved as `plan` says, as a Fluent id: 1 bit
/// per pixel (a fax) and CMYK are written in greys or RGB. Not when only its tag changes.
pub(super) fn becomes(bytes: &[u8], page: Option<Page>, plan: &Plan) -> Option<&'static str> {
    const CMYK: u64 = 5;
    if plan.format != Format::Tiff || page.is_some() && plan.data.is_some() {
        return None;
    }
    let at = page.map_or(0, |page| page.at);
    // Without the tag, 1 bit.
    if rewrite::numbers(bytes, at, rewrite::PHOTOMETRIC) == [CMYK] {
        Some("edit-page-cmyk")
    } else if rewrite::numbers(bytes, at, rewrite::BITS_PER_SAMPLE).iter().all(|bits| *bits == 1) {
        Some("edit-page-1-bit")
    } else {
        None
    }
}

/// The memory the page `at` of `bytes` needs to be edited, when more than half of this computer's.
pub(crate) fn page_too_large(bytes: &[u8], name: &str, at: usize) -> Option<u64> {
    let (page, size) = (first(bytes.to_vec(), at), bytes.len() as u64);
    crate::view_memory::estimate(&page, size, name, crate::view_memory::Use::Whole).over_half(page.len(), size, name, crate::thumb_memory::ram())
}

/// The TIFF `bytes` as a file whose picture is its page `at`.
pub(super) fn first(mut bytes: Vec<u8>, at: usize) -> Vec<u8> {
    let page = crate::tiff_file::pages(&mut std::io::Cursor::new(&bytes)).ok().and_then(|p| p.list.get(at).map(|p| p.at));
    if let Some(page) = page {
        crate::tiff_file::point_at(&mut bytes, page);
    }
    bytes
}

impl App {
    /// The editor is off for the picture `path`: animated, only its first frame would be saved.
    /// Not for a TIFF, found with several pages: one of them is edited.
    pub(super) fn edit_refused(&self, path: &str) -> bool {
        self.animated.contains(path) && Format::of_file(self.real_name(path)) != Some(Format::Tiff)
    }

    /// "Page 1 of 5" in the editor's status bar, for a TIFF of several.
    pub(super) fn edit_page_of(&self, w: &super::Window) -> Option<String> {
        let total = self.page_count(&w.path).filter(|n| *n > 1 && !w.new)?;
        Some(self.i18n.t_args("edit-page", &[("page", &(w.at + 1).to_string()), ("total", &total.to_string())]))
    }

    /// What the confirmation of a save says of the pages (`over`: over the original), a paragraph
    /// each; empty for a file of one.
    pub(super) fn edit_pages_text(&self, page: Option<Page>, over: bool) -> String {
        let Some(Page { at, total: total @ 2.. }) = page else { return String::new() };
        let id = if over { "save-one-page" } else { "edit-copy-pages" };
        format!("\n\n{}", self.i18n.t_args(id, &[("page", &(at + 1).to_string()), ("total", &total.to_string())]))
    }
}

#[cfg(test)]
#[path = "pages/tests.rs"]
mod tests;
