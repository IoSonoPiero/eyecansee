//! "Extract pages…" and "Remove pages…" of a TIFF (#439), without the window (`pages_page.rs`):
//! which pages, the new file's name, the two writings. The pages are copied as they are, never
//! decoded (`tiff_file::rewrite`). A new file never takes another's place; the original changes
//! only through `kept::replace`, as with Save, and only while it is the file the window showed.

use std::ops::RangeInclusive;
use std::sync::Arc;

use crate::frames::{Pages, Sequence};
use crate::kept::Kept;
use crate::replace::seen::Seen;
use crate::save_stop::Stop;
use crate::source::{self, Deletion, Error, Store};
use crate::tiff_file::rewrite::{self, Piece};
use crate::transform::Turn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Extract,
    Remove,
}

/// The two entries of the menus, in their order.
pub(crate) const MENU: [(Op, &str); 2] = [(Op::Extract, "menu-pages-extract"), (Op::Remove, "menu-pages-remove")];

/// The extensions of a TIFF (`new_name`).
pub(crate) const TIFF: [&str; 2] = ["tif", "tiff"];

/// The file is not the one the window showed any more: nothing written.
const CHANGED: &str = "pages-file-changed";
/// The file has one page only, or is no TIFF.
pub(crate) const ONE_PAGE: &str = "pages-off-one";

/// Longest list of pages in the name of a new file, in characters: beyond it how many they are.
const LONGEST: usize = 40;
/// Most bytes of a name, for every file system (255), with room for " (2)".
const NAME_BYTES: usize = 240;

/// Which pages are chosen, with the last one touched: a click with Shift goes on from there.
#[derive(Default)]
pub(crate) struct Choice {
    on: Vec<bool>,
    last: Option<usize>,
}

impl Choice {
    /// Of `len` pages, `first` chosen.
    pub(crate) fn new(len: usize, first: Option<usize>) -> Self {
        let mut c = Choice { on: vec![false; len], last: None };
        if let Some(n) = first.filter(|n| *n < len) {
            c.click(n, false);
        }
        c
    }

    pub(crate) fn has(&self, n: usize) -> bool {
        self.on.get(n) == Some(&true)
    }

    /// The page `n` in or out; with `shift` all those from the last one touched to it, as it.
    pub(crate) fn click(&mut self, n: usize, shift: bool) {
        let to = !self.has(n);
        let from = self.last.filter(|_| shift).unwrap_or(n);
        let range: RangeInclusive<usize> = from.min(n)..=from.max(n);
        self.on[range].fill(to);
        self.last = Some(n);
    }

    pub(crate) fn all(&mut self, on: bool) {
        self.on.fill(on);
        self.last = None;
    }

    /// The pages chosen (`true`) or the others, from 0, in order.
    pub(crate) fn pages(&self, chosen: bool) -> Vec<usize> {
        (0..self.on.len()).filter(|&n| self.on[n] == chosen).collect()
    }
}

/// `pages` (from 0, in order) as a person writes them: "2-4, 7".
pub(crate) fn ranges(pages: &[usize]) -> String {
    let runs = pages.chunk_by(|a, b| a + 1 == *b);
    let said = runs.map(|r| match (r[0] + 1, r[r.len() - 1] + 1) {
        (a, b) if a == b => a.to_string(),
        (a, b) => format!("{a}-{b}"),
    });
    said.collect::<Vec<_>>().join(", ")
}

/// The name of the new file with `pages` of `name`: "scan (pages 2-4).tif", with the user's
/// words (`said`: how many, which ones or none when they are too many to list, given back
/// "pages 2-4" or "12 pages"). A name that ends with none of `exts`, those of the format, gets the
/// first of them: another format's becomes a ".tif".
pub(crate) fn new_name(name: &str, pages: &[usize], exts: &[&str], said: impl Fn(usize, Option<&str>) -> String) -> String {
    let list = ranges(pages);
    let what = said(pages.len(), Some(&*list).filter(|l| l.len() <= LONGEST));
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && exts.iter().any(|e| ext.eq_ignore_ascii_case(e)) => (stem, ext),
        Some((stem, _)) if !stem.is_empty() => (stem, exts[0]),
        _ => (name, exts[0]),
    };
    let mut end = stem.len().min(NAME_BYTES.saturating_sub(what.len() + ext.len() + 4));
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} ({what}).{ext}", stem[..end].trim_end())
}

/// Why the pages of a file cannot be taken out or removed (a Fluent id): `one` file chosen, a
/// TIFF (`tiff`) whose number of pages, if known, is `pages`, in a trash, and what keeps a file
/// here from being written over (`Store::no_overwrite`). A phone's or a server's TIFF not read
/// yet is not known to have one page: the window says so.
pub(crate) fn off_id(op: Op, one: bool, tiff: bool, pages: Option<usize>, trash: bool, no_overwrite: Option<&'static str>) -> Option<&'static str> {
    match (op, no_overwrite) {
        _ if !one => Some("pages-off-choose"),
        _ if !tiff => Some("pages-off-kind"),
        _ if pages.is_some_and(|n| n < 2) => Some(ONE_PAGE),
        _ if trash => Some("off-trash-change"),
        // A new file next to a temporary copy of Windows would be lost with it.
        (_, Some("save-temp-copy")) => Some("pages-off-temp"),
        (Op::Remove, Some(_)) => Some("pages-off-here"),
        _ => None,
    }
}

/// The TIFF `path` of the source `base` read for the window.
pub(crate) async fn read(op: &Store, base: &str, path: &str) -> Result<Arc<Sequence>, Error> {
    // Read whole and written again: the two together within the memory, as the viewer's pictures.
    let size = op.size(path).await?;
    if rewrite::too_large(size, crate::thumb_memory::ram()).is_some() {
        return Err(("pages-too-large", String::new()));
    }
    let bytes = crate::open_copy::read(op, path).await?;
    Pages::new(base, path, bytes).map(|p| Arc::new(Sequence::Pages(Box::new(p)))).map_err(|_| (ONE_PAGE, String::new()))
}

/// The pages `keep` of `file` as a new TIFF. `whole`: only of a file whose pages are all there.
async fn made(file: Arc<Sequence>, keep: Vec<usize>, whole: bool) -> Result<Vec<u8>, Error> {
    let make = move || {
        let Sequence::Pages(pages) = &*file else { return Err((ONE_PAGE, String::new())) };
        let made = pages.with_file(|bytes| match whole {
            true => rewrite::keep(bytes, &keep),
            // Of a damaged file the pages that are there: they are saved from it.
            false => rewrite::write(&keep.iter().map(|&page| Piece { file: bytes, page, turn: Turn::default() }).collect::<Vec<_>>()),
        });
        made.map_err(|e| e.source())
    };
    tokio::task::spawn_blocking(make).await.unwrap_or_else(|e| Err(("error-detail", e.to_string())))
}

/// The pages `keep` of `file` in the new file `path`, or under the first name free beside it; the
/// path written. Stopped (`stop`), nothing is left of it.
pub(crate) async fn extract(op: &Store, path: &str, file: Arc<Sequence>, keep: Vec<usize>, stop: &Stop) -> Result<String, Error> {
    let data = made(file, keep, false).await?;
    crate::save_stop::write_free(op, path, data, stop).await
}

/// The TIFF `path` with the pages `keep` alone, the original sent where Save sends it (`how`).
/// Refused when the file is not `file` any more: another program changed its pages, and those
/// chosen may not be these.
pub(crate) async fn remove(op: &Store, base: &str, path: &str, file: Arc<Sequence>, keep: Vec<usize>, how: Deletion) -> Result<(), (Error, Option<Box<Kept>>)> {
    let alone = |e| (e, None);
    let seen = Seen::of(op, path).await;
    let now = match crate::open_copy::kept(op, path).await {
        Some(bytes) => bytes,
        None => op.read(path).await.map_err(alone)?,
    };
    if !matches!(&*file, Sequence::Pages(p) if p.with_file(|f| f == now)) {
        return Err(alone((CHANGED, source::name(path).to_string())));
    }
    let seen = seen.read(now).await.map_err(alone)?.1;
    let data = made(file, keep, true).await.map_err(alone)?;
    crate::kept::replace(op, base, path, data, how, &seen).await
}

#[cfg(test)]
mod tests;
