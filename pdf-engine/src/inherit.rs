//! What a page takes from the groups it is in (engine 1.5, for `rewrite`). A PDF keeps its pages in
//! a tree; a page without its own `/Resources`, `/MediaBox`, `/CropBox` or `/Rotate` has those of
//! the group above it (ISO 32000, 7.7.3.4). PDFium's `FPDF_MovePages` takes a page out of its group
//! and puts it in another as it is written: it would lose its fonts, its size or its turn, or take
//! those of the group it lands in (seen on 23/12/2026: a page turned by its group, moved, came out
//! upright). So, before pages are moved, each page is given what it takes, written in it: an update
//! added to the bytes in memory, as the layers have it (`layers::update`). Only for a file with a
//! group under the first that has something to give: a move changes nothing in the others.

use std::collections::HashMap;
use std::rc::Rc;

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, ObjRef};

use crate::layers::{trailer, update};
use crate::lex;
use crate::pages::{Bytes, MAX_FILE, Password};

/// What is inherited.
const KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
/// The values of `KEYS`, as the file writes them.
type Given = [Option<Rc<[u8]>>; 4];

/// The deepest groups followed, and the most pages and groups together: PDFium itself opens a
/// little more than a million pages.
const MAX_DEPTH: usize = 64;
const MAX_VISITS: usize = 2 << 20;

/// The pages found, each with its dictionary and what it takes from above.
struct Tree<'a> {
    pdf: &'a Pdf,
    pages: Vec<(ObjRef, Dict<'a>, Given)>,
    /// A group under the first has something of `KEYS`.
    groups_give: bool,
    /// Every group has as many pages as it says.
    counted: bool,
    visits: usize,
}

impl<'a> Tree<'a> {
    /// The pages of `pdf`, in their order; `None` when its groups cannot be followed.
    fn of(pdf: &'a Pdf) -> Option<Self> {
        let mut tree = Tree { pdf, pages: Vec::new(), groups_give: false, counted: true, visits: 0 };
        let root: Dict = pdf.xref().get(pdf.xref().root_id())?;
        tree.walk(root.get_ref(b"Pages")?, &Given::default(), 0)?;
        Some(tree)
    }

    /// Goes through the page or group `at`, `depth` steps under the first group; `None` when it
    /// cannot be followed.
    fn walk(&mut self, at: ObjRef, above: &Given, depth: usize) -> Option<()> {
        self.visits += 1;
        if depth > MAX_DEPTH || self.visits > MAX_VISITS {
            return None;
        }
        let dict: Dict<'a> = self.pdf.xref().get(at.into())?;
        let Some(kids) = dict.get::<Array>(b"Kids") else {
            self.pages.push((at, dict, above.clone()));
            return Some(());
        };
        // A group that cannot be read (a key twice) would be taken for one that gives nothing.
        lex::entries(dict.data())?;
        let own = KEYS.map(|k| lex::get(dict.data(), k).map(Rc::from));
        self.groups_give |= depth > 0 && own.iter().any(Option::is_some);
        let mut given = above.clone();
        for (g, o) in given.iter_mut().zip(own) {
            *g = o.or(g.take());
        }
        let before = self.pages.len();
        for kid in kids.raw_iter() {
            self.walk(kid.as_obj_ref()?, &given, depth + 1)?;
        }
        self.counted &= dict.get::<u32>(b"Count") == u32::try_from(self.pages.len() - before).ok();
        Some(())
    }
}

/// The pages of `pdf` in their order, each with its dictionary; `None` when they cannot be followed,
/// or a group has not as many as it says: PDFium goes by that number, and would take another page
/// for the one meant.
pub fn pages(pdf: &Pdf) -> Option<Vec<(ObjRef, Dict<'_>)>> {
    let tree = Tree::of(pdf).filter(|t| t.counted)?;
    Some(tree.pages.into_iter().map(|(at, dict, _)| (at, dict)).collect())
}

/// Which of hayro's pages each page is: hayro lists once a page the file lists twice, PDFium each time.
/// Empty when they cannot be followed: then the same of both.
pub fn hayro_s(pdf: &Pdf) -> Vec<usize> {
    let mut first = HashMap::new();
    pages(pdf).unwrap_or_default().iter().map(|(at, _)| { let n = first.len(); *first.entry(*at).or_insert(n) }).collect()
}

/// A page, its dictionary, and the `/Resources` the groups above it give, as written there.
pub type GivenPage<'a> = (ObjRef, Dict<'a>, Option<Rc<[u8]>>);

/// `pages`, each with what its groups give.
pub fn pages_given(pdf: &Pdf) -> Option<Vec<GivenPage<'_>>> {
    let tree = Tree::of(pdf).filter(|t| t.counted)?;
    Some(tree.pages.into_iter().map(|(at, dict, [resources, ..])| (at, dict, resources)).collect())
}

/// `data`, a PDF that `password` opens, with every page holding all it takes from the groups above
/// it: `Ok(None)` when its pages can be moved as they are; an error when they cannot, and the file
/// cannot be changed (encrypted, or its structure not followed).
pub fn own(data: &Bytes, password: Option<&Password>) -> Result<Option<Vec<u8>>, &'static str> {
    const UNKNOWN: &str = "its groups of pages cannot be followed";
    let pdf = Pdf::new_with_password(data.clone(), password.map_or("", Password::as_str)).map_err(|_| UNKNOWN)?;
    let tree = Tree::of(&pdf).ok_or(UNKNOWN)?;
    if !tree.groups_give {
        return Ok(None);
    }
    let changed = trailer(data).and_then(|t| Some(update(data, &t, written_all(&tree.pages, MAX_FILE.saturating_sub(data.len() as u64))?)));
    changed.map(Some).ok_or("its pages take what their group gives, and it cannot be changed")
}

/// Every page as `written`; `None` past `most` bytes together: what one group gives is written again
/// in each of its pages, and a file made for it could ask for any memory.
fn written_all(pages: &[(ObjRef, Dict, Given)], most: u64) -> Option<Vec<(ObjRef, Vec<u8>)>> {
    let mut all = Vec::with_capacity(pages.len());
    let mut bytes = 0;
    for page in pages {
        let new = written(page)?;
        bytes += new.1.len() as u64;
        if bytes > most {
            return None;
        }
        all.push(new);
    }
    Some(all)
}

/// The page with every value of `KEYS` in it: its own, the one given, or what a page without has.
fn written((at, dict, given): &(ObjRef, Dict, Given)) -> Option<(ObjRef, Vec<u8>)> {
    let raw = dict.data();
    let [resources, media, crop, rotate] = std::array::from_fn(|i| lex::get(raw, KEYS[i]).or(given[i].as_deref()));
    // PDFium's page without a size, a letter; without a crop, the whole of it.
    let media = media.unwrap_or(b"[0 0 612 792]");
    let all = [resources.unwrap_or(b"<< >>"), media, crop.unwrap_or(media), rotate.unwrap_or(b"0")];
    let new: Vec<(&[u8], &[u8])> = KEYS.into_iter().zip(all).collect();
    Some((*at, lex::rewrite(raw, &[], &new)?))
}
