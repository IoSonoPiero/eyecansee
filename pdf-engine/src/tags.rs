//! The words of the tags for the pages taken out (engine 1.5, for `forms`, #453). A tagged PDF has,
//! beside its pages, a tree of elements for those who listen to it (ISO 32000, 14.7): the text that
//! stands for a picture, for an abbreviation, a title. An element all of whose content was on pages
//! taken out keeps its place in the tree, which other lists of the file name, and nothing of what
//! it said. The tree itself is not touched: with one that cannot be followed nothing changes.

use std::collections::HashSet;

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, ObjRef, Object};

use crate::lex;

/// The deepest elements followed, and the most: more than a book of thousands of pages has.
const MAX_DEPTH: usize = 128;
const MAX_VISITS: usize = 4 << 20;

/// What an element without its words keeps: what it is, and where it is in the tree.
const KEPT: [&[u8]; 9] = [b"Type", b"S", b"P", b"Pg", b"K", b"ID", b"NS", b"C", b"R"];

/// Where the content of an element is.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Out,
    Stays,
    /// It has none.
    Nowhere,
}

impl Place {
    fn and(self, other: Place) -> Place {
        match (self, other) {
            (Place::Nowhere, p) | (p, Place::Nowhere) => p,
            (Place::Out, Place::Out) => Place::Out,
            _ => Place::Stays,
        }
    }
}

struct Tree<'a, F> {
    pdf: &'a Pdf,
    pages_out: &'a HashSet<ObjRef>,
    note_goes: F,
    seen: HashSet<ObjRef>,
    visits: usize,
    /// Elements without content of their own, until one above says where they are; then those out.
    open: Vec<(ObjRef, Dict<'a>)>,
    out: Vec<(ObjRef, Dict<'a>)>,
}

/// The elements of the pages `pages_out` that say something, written again without it; `note_goes`
/// tells the notes taken out.
pub fn without<'a>(pdf: &'a Pdf, root: &Dict<'a>, pages_out: &'a HashSet<ObjRef>, note_goes: impl Fn(ObjRef) -> bool) -> Vec<(ObjRef, Vec<u8>)> {
    let Some(top) = root.get::<Dict>(b"StructTreeRoot") else { return Vec::new() };
    let mut tree = Tree { pdf, pages_out, note_goes, seen: HashSet::new(), visits: 0, open: Vec::new(), out: Vec::new() };
    if tree.kids(&top, None, 0).is_none() {
        return Vec::new();
    }
    let silent = |(at, dict): &(ObjRef, Dict)| {
        let drop: Vec<&[u8]> = lex::entries(dict.data())?.into_iter().map(|(k, _)| k).filter(|k| !KEPT.contains(k)).collect();
        if drop.is_empty() { None } else { Some((*at, lex::rewrite(dict.data(), &drop, &[])?)) }
    };
    tree.out.iter().filter_map(silent).collect()
}

impl<'a, F: Fn(ObjRef) -> bool> Tree<'a, F> {
    fn page(&self, dict: &Dict) -> Option<Place> {
        dict.get_ref(b"Pg").map(|p| if self.pages_out.contains(&p) { Place::Out } else { Place::Stays })
    }

    /// Where the content under `dict` is, itself on `page`; `None` when it cannot be followed.
    fn kids(&mut self, dict: &Dict<'a>, page: Option<Place>, depth: usize) -> Option<Place> {
        dict.get_raw::<Object>(b"K").map_or(Some(Place::Nowhere), |k| self.kid(k, page, depth))
    }

    fn kid(&mut self, kid: MaybeRef<Object<'a>>, page: Option<Place>, depth: usize) -> Option<Place> {
        self.visits += 1;
        if depth > MAX_DEPTH || self.visits > MAX_VISITS {
            return None;
        }
        let (at, kid) = match kid {
            MaybeRef::NotRef(o) => (None, o),
            MaybeRef::Ref(r) => {
                if !self.seen.insert(r) {
                    return None;
                }
                let Some(o) = self.pdf.xref().get::<Object>(r.into()) else { return Some(Place::Nowhere) };
                (Some(r), o)
            }
        };
        match kid {
            Object::Dict(d) => self.element(at, &d, page, depth),
            Object::Array(a) => {
                lex::items(a.data())?;
                self.each(&a, page, depth)
            }
            // The number of a piece of the page.
            Object::Number(_) => Some(page.unwrap_or(Place::Stays)),
            _ => Some(Place::Nowhere),
        }
    }

    fn each(&mut self, list: &Array<'a>, page: Option<Place>, depth: usize) -> Option<Place> {
        let mut all = Place::Nowhere;
        for kid in list.raw_iter() {
            all = all.and(self.kid(kid, page, depth + 1)?);
        }
        Some(all)
    }

    fn element(&mut self, at: Option<ObjRef>, dict: &Dict<'a>, above: Option<Place>, depth: usize) -> Option<Place> {
        let own = self.page(dict);
        let kind = dict.get::<Name>(b"Type");
        match kind.as_ref().map(|k| k.as_ref()) {
            Some(b"MCR") => return Some(own.or(above).unwrap_or(Place::Stays)),
            Some(b"OBJR") => {
                let goes = dict.get_ref(b"Obj").is_some_and(&self.note_goes);
                return Some(if goes { Place::Out } else { own.or(above).unwrap_or(Place::Stays) });
            }
            _ => {}
        }
        let mark = self.open.len();
        let mut place = self.kids(dict, own, depth + 1)?;
        if place == Place::Nowhere {
            place = own.unwrap_or(Place::Nowhere);
        }
        self.open.extend(at.map(|at| (at, dict.clone())));
        match place {
            Place::Out => self.out.extend(self.open.drain(mark..)),
            Place::Stays => self.open.truncate(mark),
            Place::Nowhere => {}
        }
        Some(place)
    }
}
