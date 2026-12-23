//! What the document keeps of a page taken out, taken out with it (engine 1.5, for `rewrite`,
//! #453). A form's fields hang from the catalog (`/AcroForm`), not from the pages: with the page
//! gone, a field that was only there would stay in the file with its name and its value, seen by
//! nobody. PDFium has nothing to take a field out, so it is done before PDFium has the file: an
//! update added to the bytes in memory, as the layers have it (`layers::update`), in which
//! - a field whose every widget is on pages taken out becomes `null`, and leaves the lists of the
//!   fields, of its group and of the calculations; a group left empty goes too;
//! - a field with a widget also on a page that stays loses only the widgets that go;
//! - the other notes and links of the pages taken out become `null`: the tags name them;
//! - the words of the tags for those pages go (`tags`).
//!
//! PDFium then writes only the objects something still leads to. Nothing is guessed: what cannot be
//! followed, or an encrypted file (what is written would be read with another key), stays as it is,
//! and `stuck` says so.

use std::collections::{HashMap, HashSet};

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, Name, ObjRef, Object, String as Text};

use crate::pages::{Bytes, Password};
use crate::{inherit, layers, lex, tags};

/// The deepest groups of fields followed.
const MAX_DEPTH: usize = 64;

/// A field that stays: its own name, and its value.
pub type Field = (Vec<u8>, Vec<u8>);

/// What `without` made.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    /// The file without what the pages taken out left; `None` when there is nothing to change, or
    /// it cannot be.
    pub bytes: Option<Vec<u8>>,
    /// The fields `bytes` has, to be found again in the file made from it.
    pub fields: Vec<Field>,
    /// Some field is taken out in `bytes`.
    pub went: bool,
    /// Fields of the pages taken out stay in the file.
    pub stuck: bool,
}

/// What becomes of a field, or of a widget.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Goes,
    Stays,
    /// The file has no such object.
    Nothing,
}

/// The kinds of field that ask something more.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Button,
    Signature,
    Other,
}

fn open(data: &Bytes, password: Option<&Password>) -> Option<Pdf> {
    Pdf::new_with_password(data.clone(), password.map_or("", Password::as_str)).ok()
}

fn catalog(pdf: &Pdf) -> Option<Dict<'_>> {
    pdf.xref().get(pdf.xref().root_id())
}

/// Whether the file has something of a form: fields, or an XFA form.
fn has_form(root: &Dict) -> bool {
    root.get::<Dict>(b"AcroForm").is_some_and(|f| f.contains_key(b"XFA") || f.get::<Array>(b"Fields").is_some_and(|a| a.raw_iter().next().is_some()))
}

/// `data`, a PDF that `password` opens, without what its document keeps of the pages not `kept`
/// (one for each of its pages). `form`: whether PDFium, which writes the new file, sees a form in
/// it; asked when hayro cannot be relied on for that.
pub fn without(data: &Bytes, password: Option<&Password>, kept: &[bool], form: impl Fn() -> bool) -> Taken {
    let nothing = |stuck| Taken { stuck, ..Taken::default() };
    let Some(pdf) = open(data, password) else { return nothing(form()) };
    let Some(root) = catalog(&pdf) else { return nothing(true) };
    let mut walk = Walk::new(&pdf);
    let all = walk.all(&root, kept);
    // A file whose end is broken: hayro and PDFium each look for its objects by themselves, and may
    // not find the same ones. What hayro saw go, or not, says nothing of the new file.
    let Some(trailer) = layers::last_trailer(data) else { return nothing(form()) };
    let Some(dynamic) = all else { return nothing(has_form(&root)) };
    if walk.changed.is_empty() {
        return nothing(dynamic);
    }
    if trailer.encrypted {
        return nothing(dynamic || walk.went);
    }
    let bytes = layers::update(data, &trailer, walk.changed.into_iter().collect());
    Taken { bytes: Some(bytes), fields: walk.fields, went: walk.went, stuck: dynamic }
}

/// The fields of `data`, in the order of `Taken::fields`; `None` when they cannot be followed.
pub fn fields(data: &Bytes) -> Option<Vec<Field>> {
    let pdf = open(data, None)?;
    let mut walk = Walk::new(&pdf);
    walk.form(&catalog(&pdf)?)?;
    Some(walk.fields)
}

/// The objects of the list at `key` of `dict`; `None` when it holds something else.
fn refs(dict: &Dict, key: &[u8]) -> Option<Vec<ObjRef>> {
    let Some(list) = dict.get::<Array>(key) else { return Some(Vec::new()) };
    let items = lex::items(list.data())?;
    items.into_iter().filter(|i| *i != b"null").map(|i| lex::reference(i).map(|(n, g)| ObjRef::new(n, g))).collect()
}

fn list(refs: impl Iterator<Item = ObjRef>) -> Vec<u8> {
    format!("[{}]", refs.map(|r| r.to_string()).collect::<Vec<_>>().join(" ")).into_bytes()
}

/// What `Walk::form` found.
struct Form {
    /// An XFA form that is the whole document, or has fields of its own: its data are not taken out.
    dynamic: bool,
}

struct Walk<'a> {
    pdf: &'a Pdf,
    /// The pages taken out, and the notes (widgets are notes) of theirs and of the pages that stay.
    pages_out: HashSet<ObjRef>,
    out: HashSet<ObjRef>,
    stay: HashSet<ObjRef>,
    /// The fields walked; `None` while one is: a group that holds itself.
    seen: HashMap<ObjRef, Option<Fate>>,
    /// The objects to be written again.
    changed: HashMap<ObjRef, Vec<u8>>,
    fields: Vec<Field>,
    went: bool,
    /// A signature field goes, with these signatures; another one signed stays.
    signature_went: bool,
    signatures_out: Vec<ObjRef>,
    signature_stays: bool,
}

impl<'a> Walk<'a> {
    fn new(pdf: &'a Pdf) -> Self {
        Walk {
            pdf,
            pages_out: HashSet::new(),
            out: HashSet::new(),
            stay: HashSet::new(),
            seen: HashMap::new(),
            changed: HashMap::new(),
            fields: Vec::new(),
            went: false,
            signature_went: false,
            signatures_out: Vec::new(),
            signature_stays: false,
        }
    }

    /// Everything of the pages not `kept`; whether the form is `Form::dynamic`.
    fn all(&mut self, root: &Dict<'a>, kept: &[bool]) -> Option<bool> {
        let pages = inherit::pages(self.pdf)?;
        if pages.len() != kept.len() {
            return None;
        }
        for ((at, page), kept) in pages.iter().zip(kept) {
            let notes = page.get::<Array>(b"Annots").map_or(Some(Vec::new()), |a| lex::items(a.data()))?;
            let notes = notes.into_iter().filter_map(lex::reference).map(|(n, g)| ObjRef::new(n, g));
            if *kept {
                self.stay.extend(notes);
            } else {
                self.out.extend(notes);
                self.pages_out.insert(*at);
            }
        }
        // A page the file lists twice, one of them kept, stays.
        for ((at, _), _) in pages.iter().zip(kept).filter(|(_, kept)| **kept) {
            self.pages_out.remove(at);
        }
        let form = self.form(root)?;
        for at in self.out.iter().filter(|a| !self.stay.contains(a) && self.seen.get(a) != Some(&Some(Fate::Stays))) {
            // What is not a note is not taken for one: the file may use it elsewhere.
            let note = self.pdf.xref().get::<Dict>((*at).into()).is_some_and(|d| d.contains_key(b"Subtype") && d.contains_key(b"Rect"));
            if note {
                self.changed.entry(*at).or_insert(b"null".to_vec());
            }
        }
        let words = tags::without(self.pdf, root, &self.pages_out, |note| self.changed.contains_key(&note));
        for (at, element) in words {
            self.changed.entry(at).or_insert(element);
        }
        Some(form.dynamic)
    }

    /// The form of the document, with the changes it needs; `None` when it cannot be followed.
    fn form(&mut self, root: &Dict<'a>) -> Option<Form> {
        let Some(form) = root.get::<Dict>(b"AcroForm") else { return Some(Form { dynamic: false }) };
        let top = refs(&form, b"Fields")?;
        for field in &top {
            self.field(*field, Kind::Other, 0)?;
        }
        let xfa = form.contains_key(b"XFA");
        let dynamic = xfa && (top.is_empty() || root.get::<bool>(b"NeedsRendering") == Some(true));
        if !self.went {
            return Some(Form { dynamic });
        }
        let goes = |f: &ObjRef| self.seen.get(f) == Some(&Some(Fate::Goes));
        let fields = list(top.into_iter().filter(|f| !goes(f)));
        let order = list(refs(&form, b"CO")?.into_iter().filter(|f| !goes(f)));
        let mut add: Vec<(&[u8], &[u8])> = vec![(b"Fields", &fields)];
        if form.contains_key(b"CO") {
            add.push((b"CO", &order));
        }
        let mut drop: Vec<&[u8]> = Vec::new();
        if xfa && !dynamic {
            // The same fields and values once more, written as XML; without it the form is an
            // ordinary one, as its fields already are.
            drop.push(b"XFA");
        }
        let mut of_root: Vec<&[u8]> = Vec::new();
        if self.signature_went {
            // What names a signature taken out: a reader would look for it.
            if !self.signature_stays {
                drop.push(b"SigFlags");
                of_root.extend([&b"Perms"[..], b"DSS"]);
            } else if self.names_one_out(root) {
                of_root.push(b"Perms");
            }
        }
        let new = lex::rewrite(form.data(), &drop, &add)?;
        let root_id = self.pdf.xref().root_id();
        let root_at = ObjRef::new(root_id.obj_number, root_id.gen_number);
        match root.get_ref(b"AcroForm") {
            Some(at) => {
                self.changed.insert(at, new);
                if !of_root.is_empty() {
                    self.changed.insert(root_at, lex::rewrite(root.data(), &of_root, &[])?);
                }
            }
            None => {
                self.changed.insert(root_at, lex::rewrite(root.data(), &of_root, &[(b"AcroForm", &new)])?);
            }
        }
        Some(Form { dynamic })
    }

    /// Whether what the document allows (`/Perms`) rests on a signature taken out.
    fn names_one_out(&self, root: &Dict) -> bool {
        let Some(perms) = root.get::<Dict>(b"Perms") else { return false };
        perms.keys().any(|k| perms.get_ref(&*k).is_some_and(|r| self.signatures_out.contains(&r)))
    }

    /// What becomes of the field or widget `at`, of the kind its group gives; `None` when it cannot
    /// be followed.
    fn field(&mut self, at: ObjRef, above: Kind, depth: usize) -> Option<Fate> {
        if let Some(known) = self.seen.get(&at) {
            return *known;
        }
        if depth > MAX_DEPTH {
            return None;
        }
        self.seen.insert(at, None);
        let fate = match self.pdf.xref().get::<Dict>(at.into()) {
            Some(dict) => self.field_of(at, &dict, above, depth)?,
            None => Fate::Nothing,
        };
        self.seen.insert(at, Some(fate));
        Some(fate)
    }

    fn field_of(&mut self, at: ObjRef, dict: &Dict<'a>, above: Kind, depth: usize) -> Option<Fate> {
        let kind = dict.get::<Name>(b"FT").map_or(above, |n| match n.as_ref() {
            b"Btn" => Kind::Button,
            b"Sig" => Kind::Signature,
            _ => Kind::Other,
        });
        let kids = refs(dict, b"Kids")?;
        let fates = kids.iter().map(|k| self.field(*k, kind, depth + 1)).collect::<Option<Vec<_>>>()?;
        let goes = if fates.iter().all(|f| *f == Fate::Nothing) {
            self.widget_goes(at, dict)
        } else {
            fates.contains(&Fate::Goes) && !fates.contains(&Fate::Stays) && !self.stay.contains(&at)
        };
        if goes {
            self.went = true;
            self.signature_went |= kind == Kind::Signature;
            if kind == Kind::Signature {
                self.signatures_out.extend(dict.get_ref(b"V"));
            }
            self.changed.insert(at, b"null".to_vec());
            return Some(Fate::Goes);
        }
        let mut value = value(dict);
        if fates.contains(&Fate::Goes) && self.part(at, dict, kind, &kids, &fates)? {
            value = b"Off".to_vec();
        }
        self.signature_stays |= kind == Kind::Signature && dict.contains_key(b"V");
        if let Some(name) = dict.get::<Text>(b"T") {
            self.fields.push((name.as_bytes().to_vec(), value));
        }
        Some(Fate::Stays)
    }

    /// Whether `at`, with nothing under it, was only on pages taken out: a field that is on no page
    /// at all stays.
    fn widget_goes(&self, at: ObjRef, dict: &Dict) -> bool {
        let there = || dict.get::<Name>(b"Subtype").is_some_and(|s| s.as_ref() == b"Widget") && dict.get_ref(b"P").is_some_and(|p| self.pages_out.contains(&p));
        !self.stay.contains(&at) && (self.out.contains(&at) || there())
    }

    /// The field `at` without those of its `kids` that go: whether its value, too, was only theirs
    /// (the button chosen of a group is on a page taken out) and is now none.
    fn part(&mut self, at: ObjRef, dict: &Dict<'a>, kind: Kind, kids: &[ObjRef], fates: &[Fate]) -> Option<bool> {
        let goes = |i: usize| fates[i] == Fate::Goes;
        let mut add: Vec<(&[u8], Vec<u8>)> = Vec::new();
        let texts = if kind == Kind::Button { dict.get::<Array>(b"Opt").and_then(|a| lex::items(a.data())) } else { None };
        if let Some(texts) = texts.filter(|t| t.len() == kids.len()) {
            // The buttons of the group are numbered by their place, and so are their texts: one that
            // goes leaves its place, with nothing in it, or the others would take another's text.
            let mut left = b"[".to_vec();
            for (i, text) in texts.into_iter().enumerate() {
                left.extend_from_slice(if goes(i) { b"()" } else { text });
                left.push(b' ');
                if goes(i) {
                    self.changed.insert(kids[i], format!("<< /Type /Annot /Subtype /Widget /Rect [0 0 0 0] /F 2 /Parent {at} >>").into_bytes());
                }
            }
            left.push(b']');
            add.push((b"Opt", left));
        } else {
            add.push((b"Kids", list((0..kids.len()).filter(|i| !goes(*i)).map(|i| kids[i]))));
        }
        let mut off = false;
        for key in [&b"V"[..], b"DV"] {
            let Some(chosen) = dict.get::<Name>(key).filter(|n| kind == Kind::Button && n.as_ref() != b"Off") else { continue };
            let has = |i: usize| self.pdf.xref().get::<Dict>(kids[i].into()).map(|k| shows(&k, &chosen));
            let (mut out, mut stays) = (false, false);
            for i in 0..kids.len() {
                match (goes(i), has(i)) {
                    (true, Some(Some(true))) => out = true,
                    // One whose looks are not known may be the chosen one.
                    (false, Some(None | Some(true))) => stays = true,
                    _ => {}
                }
            }
            if out && !stays {
                off |= key == b"V";
                add.push((key, b"/Off".to_vec()));
            }
        }
        let add: Vec<(&[u8], &[u8])> = add.iter().map(|(k, v)| (*k, &v[..])).collect();
        self.changed.insert(at, lex::rewrite(dict.data(), &[], &add)?);
        Some(off)
    }
}

/// Whether the button `widget` is on when its field has the value `chosen`: it has a look by that
/// name. `None` when it has no looks to tell by.
fn shows(widget: &Dict, chosen: &Name) -> Option<bool> {
    Some(widget.get::<Dict>(b"AP")?.get::<Dict>(b"N")?.contains_key(chosen))
}

/// The value of a field, enough to tell it from another.
fn value(dict: &Dict) -> Vec<u8> {
    match dict.get::<Object>(b"V") {
        None | Some(Object::Null(_)) => Vec::new(),
        Some(Object::String(s)) => s.as_bytes().to_vec(),
        Some(Object::Name(n)) => n.as_ref().to_vec(),
        Some(_) => b"something else".to_vec(),
    }
}

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;
