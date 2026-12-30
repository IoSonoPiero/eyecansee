//! What a document keeps of its pages, taken out with them: every file is made here, and every name,
//! value and word in them is made up. Words with `Gone` are those of the page taken out alone.

use std::path::Path;

use super::*;
use crate::pages::Pages;
use crate::protocol::Answer;
use crate::rewrite::tests::{Everything, engine, give, made, rebuild, shown, stream, texts};
use crate::tests::pdf_of;

/// A PDF put together an object at a time; the catalog is 1, the pages 2, page n (from 0) 3 + n.
struct Maker {
    objects: Vec<String>,
    notes: Vec<Vec<usize>>,
    /// More of the catalog, and of each page.
    root: String,
    page: String,
    /// The form: its fields, and more of it.
    fields: Vec<usize>,
    form: String,
}

const PAGES: [&str; 3] = ["ALPHA", "BRAVO", "CHARLIE"];

impl Maker {
    fn new() -> Self {
        let mut m = Maker { objects: vec![String::new(); 5], notes: vec![Vec::new(); 3], root: String::new(), page: String::new(), fields: Vec::new(), form: String::new() };
        // 6 to 8 the pages' words, 9 the font.
        for words in PAGES {
            m.add(shown(words));
        }
        m.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
        m
    }

    fn add(&mut self, object: String) -> usize {
        self.objects.push(object);
        self.objects.len()
    }

    fn next(&self) -> usize {
        self.objects.len() + 1
    }

    /// A widget on `page`, that shows `words`.
    fn widget(&mut self, page: usize, words: &str, more: &str) -> usize {
        let look = self.add(stream("/Type /XObject /Subtype /Form /BBox [0 0 180 20] /Resources << /Font << /F 9 0 R >> >>", &format!("BT /F 12 Tf 2 5 Td ({words}) Tj ET")));
        self.on(page, &format!("/AP << /N {look} 0 R >> {more}"))
    }

    /// A button on `page`, on in the state `state`.
    fn button(&mut self, page: usize, state: &str, more: &str) -> usize {
        let look = self.add(stream("/Type /XObject /Subtype /Form /BBox [0 0 20 20]", "0 0 20 20 re f"));
        self.on(page, &format!("/AP << /N << /{state} {look} 0 R /Off {look} 0 R >> >> /AS /Off {more}"))
    }

    fn on(&mut self, page: usize, more: &str) -> usize {
        let at = self.add(format!("<< /Type /Annot /Subtype /Widget /Rect [20 20 200 40] /F 4 /P {} 0 R {more} >>", 3 + page));
        self.notes[page].push(at);
        at
    }

    fn text(&mut self, page: usize, name: &str, value: &str, more: &str) -> usize {
        self.widget(page, value, &format!("/FT /Tx /T ({name}) /V ({value}) /DA (/F 12 Tf 0 g) {more}"))
    }

    fn all(mut self) -> Vec<String> {
        let refs = |of: &[usize]| of.iter().map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
        let form = if self.fields.is_empty() && self.form.is_empty() { String::new() } else { format!("/AcroForm << /Fields [{}] /DA (/F 12 Tf 0 g) /DR << /Font << /F 9 0 R >> >> {} >>", refs(&self.fields), self.form) };
        self.objects[0] = format!("<< /Type /Catalog /Pages 2 0 R {form} {} >>", self.root);
        self.objects[1] = "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".into();
        for (i, notes) in self.notes.iter().enumerate() {
            self.objects[2 + i] = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F 9 0 R >> >> /Contents {} 0 R /Annots [{}] {} >>", 6 + i, refs(notes), self.page);
        }
        self.objects
    }

    fn pdf(self) -> Vec<u8> {
        pdf_of(&self.all())
    }
}

/// `objects` as programs write them today: all but the streams together in one, which does not say
/// them in its bytes, listed by a stream.
fn packed(objects: &[String]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.5\n".to_vec();
    let holder = objects.len() + 1;
    let mut rows = vec![[0u8, 0, 0, 0, 0, 0]];
    let row = |kind: u8, at: usize, i: usize| [kind, (at >> 16) as u8, (at >> 8) as u8, at as u8, (i >> 8) as u8, i as u8];
    let (mut heads, mut bodies, mut inside) = (String::new(), String::new(), 0);
    for (n, o) in objects.iter().enumerate() {
        if o.contains("\nstream\n") {
            rows.push(row(1, pdf.len(), 0));
            pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", n + 1).as_bytes());
        } else {
            rows.push(row(2, holder, inside));
            inside += 1;
            heads += &format!("{} {} ", n + 1, bodies.len());
            bodies += &format!("{o}\n");
        }
    }
    rows.push(row(1, pdf.len(), 0));
    let hex: String = heads.bytes().chain(bodies.bytes()).map(|b| format!("{b:02X}")).collect();
    pdf.extend_from_slice(format!("{holder} 0 obj\n{}\nendobj\n", stream(&format!("/Type /ObjStm /N {inside} /First {} /Filter /ASCIIHexDecode", heads.len()), &(hex + ">"))).as_bytes());
    let xref = pdf.len();
    rows.push(row(1, xref, 0));
    let hex: String = rows.iter().flatten().map(|b| format!("{b:02X}")).collect();
    pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\nstartxref\n{xref}\n%%EOF\n", holder + 1, stream(&format!("/Type /XRef /W [1 3 2] /Size {} /Root 1 0 R /Filter /ASCIIHexDecode", rows.len()), &(hex + ">"))).as_bytes());
    pdf
}

fn wide(words: &str) -> String {
    "FEFF".to_string() + &words.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>()
}

/// Three pages with a form over them: fields of every kind on the second alone, others on it and
/// on another page, others elsewhere.
fn form() -> Vec<String> {
    let mut m = Maker::new();
    let kept = m.text(0, "KeptField", "KeptValue", "");
    let script = m.add(stream("", "var gone = 'GoneScript';"));
    let rich = m.add(stream("", "<p>GoneRich</p>"));
    let gone = m.text(1, "GoneField", "GoneValue", &format!("/DV (GoneDefault) /TU (GoneHint) /TM (GoneExport) /RV {rich} 0 R /AA << /C << /S /JavaScript /JS {script} 0 R >> >>"));
    let unicode = m.widget(1, "x", &format!("/FT /Tx /T <{}> /V <{}> /TU (\\107\\157neOctal)", wide("GoneWideName"), wide("GoneWideValue")));
    let choice = m.widget(1, "GoneSecond", "/FT /Ch /T (GoneList) /Opt [(GoneFirst) [(GoneExport2) (GoneSecond)]] /V (GoneSecond) /I [1]");
    // One field on two pages.
    let shared = m.next();
    m.add(String::new());
    let both = [0, 1].map(|page| m.widget(page, "SharedValue", &format!("/Parent {shared} 0 R /MK << /CA ({}) >>", ["SharedLook", "GoneLook"][page])));
    m.objects[shared - 1] = format!("<< /FT /Tx /T (SharedField) /V (SharedValue) /Kids [{} 0 R {} 0 R] >>", both[0], both[1]);
    // A group with nothing left, whose last is a group too, and one with something.
    let person = m.next();
    m.add(String::new());
    let address = m.add(String::new());
    let name = m.text(1, "GoneName", "GoneNamed", &format!("/Parent {person} 0 R"));
    let street = m.text(1, "GoneStreet", "GoneStreetValue", &format!("/Parent {address} 0 R"));
    m.objects[person - 1] = format!("<< /T (GonePerson) /Kids [{name} 0 R {address} 0 R] >>");
    m.objects[address - 1] = format!("<< /T (GoneAddress) /Parent {person} 0 R /Kids [{street} 0 R] >>");
    let mixed = m.next();
    m.add(String::new());
    let here = m.text(2, "MixedKept", "MixedValue", &format!("/Parent {mixed} 0 R"));
    let there = m.text(1, "GoneMixed", "GoneMixedValue", &format!("/Parent {mixed} 0 R"));
    m.objects[mixed - 1] = format!("<< /T (MixedGroup) /Kids [{here} 0 R {there} 0 R] >>");
    // A total made of two fields, and a field on no page.
    let total = m.text(2, "Total", "42", "");
    let hidden = m.add("<< /FT /Tx /T (OnNoPage) /V (HiddenValue) >>".into());
    m.fields = vec![kept, gone, unicode, choice, shared, person, mixed, total, hidden];
    m.form = format!("/CO [{gone} 0 R {total} 0 R {street} 0 R] /NeedAppearances false");
    m.all()
}

const KEPT_WORDS: [&str; 11] = ["KeptField", "KeptValue", "SharedField", "SharedValue", "SharedLook", "MixedGroup", "MixedKept", "MixedValue", "Total", "OnNoPage", "HiddenValue"];

fn pairs(fields: &[(&str, &str)]) -> Vec<Field> {
    fields.iter().map(|(n, v)| (n.as_bytes().to_vec(), v.as_bytes().to_vec())).collect()
}

fn fields_of(pdf: &[u8]) -> Vec<Field> {
    fields(&Bytes::new(pdf.to_vec()), None).unwrap()
}

/// The fields PDFium finds in `pdf`, by their whole names, with their values, sorted.
fn pdfium_fields(pages: &Pages, pdf: &[u8]) -> Vec<(String, String)> {
    let doc = pages.pdfium.unwrap().load_pdf_from_byte_slice(pdf, None).unwrap();
    let mut all: Vec<_> = doc.form().map(|f| f.field_values(doc.pages()).into_iter().map(|(n, v)| (n, v.unwrap_or_default())).collect()).unwrap_or_default();
    all.sort();
    all
}

/// A field that was only on a page taken out is nowhere in the new file, in no way of writing it;
/// one that is also elsewhere keeps its value and loses the widget; groups, calculations and the
/// other fields as they should. The same for a file written the old way and as today.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_fields_of_a_page_taken_out_go() {
    let mut pages = engine();
    let objects = form();
    let gone: Vec<&str> = "GoneField GoneValue GoneDefault GoneHint GoneExport GoneRich GoneScript GoneWideName GoneWideValue GoneOctal GoneList GoneFirst GoneSecond GoneExport2 GoneLook GonePerson GoneName GoneNamed GoneAddress GoneStreet GoneStreetValue GoneMixed GoneMixedValue".split(' ').collect();
    for (how, original) in [("plain", pdf_of(&objects)), ("packed", packed(&objects))] {
        give(&mut pages, "a.pdf", &original);
        let all = Everything::of(&original);
        assert!(gone.iter().chain(&KEPT_WORDS).all(|w| all.has(w)), "{how}: the search finds what is there");
        // Taken out where it is, and with the others moved and turned.
        for (plan, words) in [("0 2", ["ALPHA", "CHARLIE"]), ("2r1 0", ["CHARLIE", "ALPHA"])] {
            let new = made(&mut pages, "a.pdf", 3, plan);
            keep_for_poppler(&format!("form-{how}-{}", plan.len()), &new);
            let all = Everything::of(&new);
            assert_eq!(all.unlisted, 0, "{how}, {plan}");
            let left: Vec<_> = gone.iter().filter(|w| all.has(w)).collect();
            assert!(left.is_empty() && !all.has("Gone"), "{how}, {plan}: still there: {left:?}");
            assert!(KEPT_WORDS.iter().all(|w| all.has(w)), "{how}, {plan}");
            assert_eq!(texts(&mut pages, "new.pdf").iter().map(|t| t.split(' ').next().unwrap().to_string()).collect::<Vec<_>>(), words);
            assert_eq!(fields_of(&new), pairs(&[("KeptField", "KeptValue"), ("SharedField", "SharedValue"), ("MixedKept", "MixedValue"), ("MixedGroup", ""), ("Total", "42"), ("OnNoPage", "HiddenValue")]));
            let seen = pdfium_fields(&pages, &new);
            eprintln!("{how}, {plan}: {seen:?}");
            assert_eq!(seen, [("KeptField", "KeptValue"), ("MixedGroup.MixedKept", "MixedValue"), ("SharedField", "SharedValue"), ("Total", "42")].map(|(n, v)| (n.to_string(), v.to_string())));
        }
        // Nothing taken out: everything stays, also turned and moved.
        let new = made(&mut pages, "a.pdf", 3, "2 1r1 0");
        let all = Everything::of(&new);
        assert!(gone.iter().chain(&KEPT_WORDS).all(|w| all.has(w)), "{how}");
        // The page alone, in a file of its own: its fields, not the others'.
        let new = made(&mut pages, "a.pdf", 3, "1");
        let all = Everything::of(&new);
        assert!(["GoneField", "GoneValue", "GoneStreetValue", "SharedValue", "HiddenValue"].iter().all(|w| all.has(w)), "{how}");
        assert!(["KeptField", "KeptValue", "SharedLook", "MixedKept", "Total"].iter().all(|w| !all.has(w)), "{how}");
    }
}

/// The new files, for other programs to open, in the folder `EYECANSEE_FORMS_OUT` if given.
fn keep_for_poppler(name: &str, pdf: &[u8]) {
    if let Some(folder) = std::env::var_os("EYECANSEE_FORMS_OUT") {
        std::fs::write(Path::new(&folder).join(format!("{name}.pdf")), pdf).unwrap();
    }
}

/// `without` on a file of `Maker`, its page `out` taken out: hayro reads it, PDFium is not asked.
fn cleaned(pdf: &[u8], out: usize) -> Taken {
    let kept = [0, 1, 2].map(|p| p != out);
    without(&Bytes::new(pdf.to_vec()), None, &kept, || unreachable!())
}

/// The object `n` of `pdf`, as written.
fn object(pdf: &[u8], n: usize) -> String {
    let pdf = Pdf::new(pdf.to_vec()).unwrap();
    let dict: Option<Dict> = pdf.xref().get(ObjRef::new(n as u32, 0).into());
    dict.map_or("null".into(), |d| std::string::String::from_utf8_lossy(d.data()).into_owned())
}

/// A group of buttons over two pages: the button of the page taken out goes; the value stays when
/// it is a button that stays, and is none when it was the one that went. With texts for its buttons
/// (`/Opt`), the others keep their places, and so their texts.
#[test]
fn a_group_of_buttons_is_divided() {
    let group = |chosen: &str, more: &str| {
        let mut m = Maker::new();
        let group = m.add(String::new());
        let buttons = [(0, "One"), (1, "GoneTwo"), (2, "Three")].map(|(page, state)| m.button(page, state, &format!("/Parent {group} 0 R")));
        let [a, b, c] = buttons;
        m.objects[group - 1] = format!("<< /FT /Btn /Ff 49152 /T (Group) /V /{chosen} /DV /{chosen} /Kids [{a} 0 R {b} 0 R {c} 0 R] {more} >>");
        m.fields = vec![group];
        (m.pdf(), group, buttons)
    };
    let (pdf, at, [a, b, c]) = group("One", "");
    let taken = cleaned(&pdf, 1);
    assert_eq!((&taken.fields[..], taken.went, taken.stuck), (&pairs(&[("Group", "One")])[..], true, false));
    let new = taken.bytes.unwrap();
    assert!(object(&new, at).contains(&format!("/Kids [{a} 0 R {c} 0 R]")), "{}", object(&new, at));
    assert_eq!(object(&new, b), "null");
    let (pdf, at, _) = group("GoneTwo", "");
    let taken = cleaned(&pdf, 1);
    assert_eq!(taken.fields, pairs(&[("Group", "Off")]));
    let written = object(&taken.bytes.unwrap(), at);
    assert!(written.contains("/V /Off") && written.contains("/DV /Off") && !written.contains("Gone"), "{written}");
    let (pdf, at, [a, b, c]) = group("One", "/Opt [(First text) (GoneText) (Third text)]");
    let new = cleaned(&pdf, 1).bytes.unwrap();
    let written = object(&new, at);
    assert!(written.contains("/Opt [(First text) () (Third text) ]") && written.contains(&format!("/Kids [{a} 0 R {b} 0 R {c} 0 R]")), "{written}");
    assert!(object(&new, b).contains("/Rect [0 0 0 0]") && !object(&new, b).contains("GoneTwo"));
}

/// The same groups through PDFium: nothing of the button left, the others there and drawn.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_group_of_buttons_divided_is_written() {
    let mut pages = engine();
    for (name, texts_of_buttons) in [("radio", ""), ("radio-texts", "/Opt [(First text) (GoneText) (Third text)]")] {
        let mut m = Maker::new();
        let group = m.add(String::new());
        let [a, b, c] = [(0, "One"), (1, "GoneTwo"), (2, "Three")].map(|(page, state)| m.button(page, state, &format!("/Parent {group} 0 R")));
        m.objects[group - 1] = format!("<< /FT /Btn /Ff 49152 /T (Group) /V /GoneTwo /Kids [{a} 0 R {b} 0 R {c} 0 R] {texts_of_buttons} >>");
        m.fields = vec![group];
        give(&mut pages, "a.pdf", &m.pdf());
        let new = made(&mut pages, "a.pdf", 3, "0 2");
        keep_for_poppler(name, &new);
        let all = Everything::of(&new);
        assert!(!all.has("Gone") && all.has("Three") && all.unlisted == 0, "{name}");
        assert_eq!(fields_of(&new), pairs(&[("Group", "Off")]));
    }
}

/// An XFA form with ordinary fields too: its XML goes when a field does, and only then. One that is
/// the whole document stays, and is said.
#[test]
fn the_xml_of_a_form_goes_with_a_field() {
    let file = |on: usize, fields: bool, root: &str| {
        let mut m = Maker::new();
        let xml = m.add(stream("", "<xfa:data><GoneXml>GoneXmlValue</GoneXml></xfa:data>"));
        let kept = m.text(0, "Kept", "Value", "");
        let gone = m.text(on, "GoneField", "GoneValue", "");
        if fields {
            m.fields = vec![kept, gone];
        }
        m.form = format!("/XFA [(datasets) {xml} 0 R]");
        m.root = root.into();
        m.pdf()
    };
    let form = |pdf: &[u8]| object(pdf, 1);
    let taken = cleaned(&file(1, true, ""), 1);
    assert!(!taken.stuck && !form(&taken.bytes.unwrap()).contains("/XFA"));
    let taken = cleaned(&file(0, true, ""), 1);
    assert_eq!(taken, Taken::default(), "no field on the page taken out: as it is");
    for (dynamic, went) in [(file(1, true, "/NeedsRendering true"), true), (file(1, false, ""), false)] {
        let taken = cleaned(&dynamic, 1);
        assert!(taken.stuck && taken.went == went && form(&taken.bytes.unwrap()).contains("/XFA"));
    }
}

/// Signatures: one on a page taken out goes whole, with what the catalog says of it; one that stays
/// keeps the rest.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_signature_on_a_page_taken_out_goes() {
    let mut pages = engine();
    for (other, sign) in [(false, "sig-alone"), (true, "sig-other")] {
        let mut m = Maker::new();
        // Neither is a real signature.
        let signature = |m: &mut Maker, who: &str| m.add(format!("<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 10 20 10] /Contents <00112233> /Name ({who}) >>"));
        let gone = signature(&mut m, "GoneSigner");
        let field = m.on(1, &format!("/FT /Sig /T (GoneSignature) /V {gone} 0 R"));
        m.fields = vec![field];
        if other {
            let kept = signature(&mut m, "OtherSigner");
            let field = m.on(0, &format!("/FT /Sig /T (OtherSignature) /V {kept} 0 R"));
            m.fields.push(field);
        }
        m.form = "/SigFlags 3".into();
        m.root = format!("/Perms << /DocMDP {gone} 0 R >> /DSS << /Certs [] /VRI << /GoneHash << >> >> >>");
        give(&mut pages, "a.pdf", &m.pdf());
        let new = made(&mut pages, "a.pdf", 3, "0 2");
        keep_for_poppler(sign, &new);
        let all = Everything::of(&new);
        for w in ["GoneSigner", "GoneSignature", "DocMDP"] {
            assert!(!all.has(w), "{sign}: {w}");
        }
        for w in ["OtherSigner", "OtherSignature", "SigFlags", "DSS"] {
            assert_eq!(all.has(w), other, "{sign}: {w}");
        }
        let signatures = u32::from(other);
        assert_eq!(pages.writable(Path::new("new.pdf")), Answer::Writable { pdfium: true, change: true, signatures, pages: 2 });
    }
}

/// Three pages with tags: a picture's words and a link on each of the first two, a table that goes
/// over both, an element without content under another that goes.
fn tagged() -> Vec<u8> {
    let mut m = Maker::new();
    let link = |m: &mut Maker, page: usize, to: &str| {
        let at = m.add(format!("<< /Type /Annot /Subtype /Link /Rect [0 0 50 20] /A << /S /URI /URI (https://{to}.example/) >> >>"));
        m.notes[page].push(at);
        at
    };
    let links = [link(&mut m, 0, "kept"), link(&mut m, 1, "gone")];
    let field = m.text(1, "GoneField", "GoneValue", "");
    m.fields = vec![field];
    let (root, first) = (m.next(), m.next() + 1);
    let el = |s: &str, page: usize, kids: &str, more: &str| format!("<< /Type /StructElem /S /{s} /P {root} 0 R /Pg {} 0 R /K {kids} {more} >>", 3 + page);
    m.add(format!("<< /Type /StructTreeRoot /K [{}] /ParentTree << /Nums [1 [{} 0 R]] >> >>", (0..6).map(|i| format!("{} 0 R", first + i)).collect::<Vec<_>>().join(" "), first + 1));
    m.add(el("Figure", 0, "0", "/Alt (AltKept)"));
    m.add(el("Figure", 1, "0", "/Alt (GoneAlt) /ActualText (GoneActual) /T (GoneTitle) /E (GoneLong) /A << /O /Table /Summary (GoneSummary) >> /ID (id-two)"));
    m.add(el("Link", 0, &format!("[1 << /Type /OBJR /Obj {} 0 R >>]", links[0]), "/Alt (LinkKept)"));
    m.add(el("Link", 1, &format!("[1 << /Type /OBJR /Obj {} 0 R >>]", links[1]), "/Alt (GoneLink)"));
    m.add(el("Table", 0, "[2 << /Type /MCR /Pg 4 0 R /MCID 2 >>]", "/Alt (AltBoth)"));
    m.add(format!("<< /Type /StructElem /S /Sect /P {root} 0 R /T (GoneSection) /K [{} 0 R {} 0 R {} 0 R] >>", first + 6, first + 7, first + 8));
    m.add(el("Figure", 1, "[]", "/Alt (GoneEmpty)"));
    m.add("<< /Type /StructElem /S /Span /Alt (GoneNowhere) >>".into());
    m.add(format!("<< /Type /StructElem /S /Form /Alt (GoneForm) /K << /Type /OBJR /Obj {field} 0 R >> >>"));
    m.root = format!("/MarkInfo << /Marked true >> /StructTreeRoot {root} 0 R");
    m.pdf()
}

/// What the tags say of a page taken out goes, and the links and fields they name; the tree stays
/// whole, and what they say of the pages that stay.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_words_of_the_tags_go() {
    let mut pages = engine();
    let original = tagged();
    give(&mut pages, "a.pdf", &original);
    let new = made(&mut pages, "a.pdf", 3, "0 2");
    keep_for_poppler("tagged", &new);
    let (before, all) = (Everything::of(&original), Everything::of(&new));
    for w in "GoneAlt GoneActual GoneTitle GoneLong GoneSummary GoneLink gone.example GoneSection GoneEmpty GoneNowhere GoneForm GoneField GoneValue".split(' ') {
        assert!(before.has(w) && !all.has(w), "{w}");
    }
    for w in ["AltKept", "LinkKept", "AltBoth", "kept.example", "id-two"] {
        assert!(all.has(w), "{w}");
    }
    assert_eq!(all.unlisted, 0);
    let elements = |pdf: &[u8]| Pdf::new(pdf.to_vec()).unwrap().objects().into_iter().filter(|o| matches!(o, Object::Dict(d) if d.get::<Name>(b"Type").is_some_and(|t| t.as_ref() == b"StructElem"))).count();
    assert_eq!((elements(&original), elements(&new)), (9, 9));
}

/// What cannot be followed, or not changed, stays as it is: the file is made, its fields are in it,
/// and it is said.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn what_cannot_be_taken_out_is_said() {
    let mut pages = engine();
    // Encrypted, with no password to open it (/O and /ID made up, /U computed for them:
    // `signatures_and_what_the_owner_allows`).
    let id = "22".repeat(16);
    let u = "1CAC337202AC554E0B4E82D370E9A6D416946827AD6C190F1B25B8C5571C05CF";
    let encrypt = format!("/Encrypt << /Filter /Standard /V 1 /R 2 /P -4 /O <{}> /U <{u}> >> /ID [<{id}> <{id}>] >>\nstartxref", "11".repeat(32));
    let locked = std::string::String::from_utf8(pdf_of(&form())).unwrap().replace(">>\nstartxref", &encrypt).into_bytes();
    // A group that holds itself.
    let mut m = Maker::new();
    let field = m.text(1, "GoneField", "GoneValue", "");
    let round = m.next();
    m.add(format!("<< /T (Round) /Kids [{round} 0 R {field} 0 R] >>"));
    m.fields = vec![round];
    let round = m.pdf();
    for (what, pdf) in [("locked", locked), ("round", round)] {
        give(&mut pages, "a.pdf", &pdf);
        let Answer::Pdf { pages: 2, bytes, stuck: true, .. } = rebuild(&mut pages, "a.pdf", 3, "0 2") else { panic!("{what}") };
        if what == "round" {
            assert!(Everything::of(&bytes).has("GoneValue"));
        }
        // Every page kept: nothing to say.
        assert!(matches!(rebuild(&mut pages, "a.pdf", 3, "2 1 0"), Answer::Pdf { stuck: false, .. }), "{what}");
    }
}

/// Three pages, the catalog among the packed objects, with a field on the second or with none, and
/// a link there.
fn packed_form(field: bool, catalog: impl Fn(&str) -> String) -> (Vec<u8>, usize) {
    let mut m = Maker::new();
    let at = m.next() + 1;
    if field {
        let field = m.text(1, "GoneField", "GoneValue", "");
        assert_eq!(field, at);
        m.fields = vec![field];
    }
    let link = m.add("<< /Type /Annot /Subtype /Link /Rect [0 0 50 20] /A << /S /URI /URI (https://gone.example/) >> >>".into());
    m.notes[1].push(link);
    let mut objects = m.all();
    objects[0] = catalog(&objects[0]);
    (packed(&objects), at)
}

/// A file hayro does not open and PDFium does (here the group of the pages written in the catalog
/// itself): its form, packed with the catalog, is asked of PDFium.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_form_only_pdfium_reads_is_said() {
    let mut pages = engine();
    let inside = |c: &str| c.replace("/Pages 2 0 R", "/Pages << /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>");
    for field in [true, false] {
        let (pdf, _) = packed_form(field, inside);
        assert!(open(&Bytes::new(pdf.clone()), None).is_none(), "hayro opens it");
        assert!(!pdf.windows(8).any(|w| w == b"AcroForm"), "seen in its bytes");
        give(&mut pages, "a.pdf", &pdf);
        let Answer::Pdf { pages: 2, bytes, stuck, words: false } = rebuild(&mut pages, "a.pdf", 3, "0 2") else { panic!("not made") };
        // Nor does hayro open the new one: PDFium writes its texts as they are.
        assert_eq!((stuck, bytes.windows(9).any(|w| w == b"GoneValue")), (field, field));
    }
}

/// A file whose end is broken, and hayro finds in it an old object where PDFium finds the field: it
/// sees nothing go. PDFium writes the file whole first, and there the field is found, and goes.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn the_fields_of_a_broken_file_go() {
    let mut pages = engine();
    for field in [true, false] {
        let (pdf, at) = packed_form(field, str::to_string);
        // The field as it was before, still in the file; the place of the table is wrong.
        let text = std::string::String::from_utf8(pdf).unwrap().replacen("%PDF-1.5\n", &format!("%PDF-1.5\n{at} 0 obj\nnull\nendobj\n"), 1);
        let (body, _) = text.rsplit_once("startxref").unwrap();
        let pdf = format!("{body}startxref\n5\n%%EOF\n").into_bytes();
        let taken = without(&Bytes::new(pdf.clone()), None, &[true, false, true], || field);
        assert!(!taken.went, "hayro finds the field");
        give(&mut pages, "a.pdf", &pdf);
        let Answer::Pdf { pages: 2, bytes, stuck, words: false } = rebuild(&mut pages, "a.pdf", 3, "0 2") else { panic!("not made") };
        assert!(!stuck && !Everything::of(&bytes).has("Gone"));
    }
}

/// The lists of the form name no field taken out.
#[test]
fn the_calculations_forget_a_field_taken_out() {
    let new = cleaned(&pdf_of(&form()), 1).bytes.unwrap();
    let pdf = Pdf::new(new).unwrap();
    let form: Dict = catalog(&pdf).unwrap().get(b"AcroForm").unwrap();
    for (list, n) in [(&b"Fields"[..], 5), (b"CO", 1)] {
        let named = refs(&form, list).unwrap();
        assert!(named.len() == n && named.iter().all(|r| pdf.xref().get::<Dict>((*r).into()).is_some()), "{named:?}");
    }
}

/// A file without its fields that does not come out right is not given: here the group of the pages
/// calls itself a note of the page taken out. It is made with them, and said.
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn a_doubtful_file_is_made_again() {
    let mut pages = engine();
    let mut m = Maker::new();
    let field = m.text(1, "GoneField", "GoneValue", "");
    m.fields = vec![field];
    m.notes[1].push(2);
    let mut objects = m.all();
    objects[1] = objects[1].replace("/Count 3", "/Count 3 /Subtype /Odd /Rect [0 0 1 1]");
    give(&mut pages, "a.pdf", &pdf_of(&objects));
    let Answer::Pdf { pages: 2, bytes, stuck: true, .. } = rebuild(&mut pages, "a.pdf", 3, "0 2") else { panic!("not made") };
    assert!(Everything::of(&bytes).has("GoneValue"));
    give(&mut pages, "new.pdf", &bytes);
    assert_eq!(texts(&mut pages, "new.pdf"), ["ALPHA", "CHARLIE"]);
}

/// Files without a form, or with nothing on the page, are not changed; a page the file lists twice,
/// one of the two kept, keeps its field; a group of pages that miscounts them is not followed.
#[test]
fn only_what_was_there_alone_goes() {
    let mut m = Maker::new();
    assert_eq!(cleaned(&Maker::new().pdf(), 1), Taken::default());
    let field = m.text(0, "Kept", "Value", "");
    // One that says its page, which does not list it.
    let unlisted = m.text(0, "Unlisted", "Value", "");
    m.notes[0].retain(|n| *n != unlisted);
    m.fields = vec![field, unlisted];
    let pdf = m.pdf();
    assert_eq!(cleaned(&pdf, 1), Taken::default());
    let changed = |from: &str, to: &str| {
        assert_eq!(from.len(), to.len());
        std::string::String::from_utf8(pdf.clone()).unwrap().replace(from, to).into_bytes()
    };
    let twice = changed("[3 0 R 4 0 R 5 0 R]", "[3 0 R 3 0 R 5 0 R]");
    assert_eq!(cleaned(&twice, 1), Taken::default());
    assert!(cleaned(&twice, 2) == Taken::default());
    let taken = cleaned(&pdf, 0);
    assert!(taken.went && taken.fields.is_empty(), "{:?}", taken.fields);
    let miscounted = changed("/Count 3", "/Count 4");
    assert_eq!(cleaned(&miscounted, 0), Taken { stuck: true, words: true, ..Taken::default() });
    // What the page calls a note and is not one stays: here its own font.
    let mut m = Maker::new();
    m.notes[1].push(9);
    assert_eq!(cleaned(&m.pdf(), 1), Taken::default());
}

/// A measure, to be read: it fails on none of what it says. Every PDF of two pages or more under a
/// folder is made without its first page and without its last; for each, a line says whether its
/// other pages are drawn as before ("drawn the same") and one each value still in it of a field
/// that went ("still there"). The new files that lost a field, in `EYECANSEE_FORMS_OUT`.
#[test]
#[ignore = "needs PDFium and the collection, or another folder of PDFs: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn the_collection_without_a_page() {
    let mut pages = engine();
    let mut folders = vec![std::path::PathBuf::from(std::env::var_os("EYECANSEE_TEST_FILES").expect("EYECANSEE_TEST_FILES"))];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "pdf") {
                files.push(path);
            }
        }
    }
    files.sort();
    let (a, b) = (Path::new("a.pdf"), Path::new("new.pdf"));
    for path in files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let data = std::fs::read(&path).unwrap();
        give(&mut pages, "a.pdf", &data);
        let Answer::Writable { pdfium: true, pages: n @ 2.., .. } = pages.writable(a) else { continue };
        for (what, plan, first) in [("first", format!("1-{}", n - 1), 1), ("last", format!("0-{}", n - 2), 0)] {
            let plan = if n == 2 { first.to_string() } else { plan };
            let t = std::time::Instant::now();
            let (bytes, stuck, words) = match rebuild(&mut pages, "a.pdf", n, &plan) {
                Answer::Pdf { bytes, stuck, words, .. } => (bytes, stuck, words),
                e => {
                    eprintln!("{name}: {e:?}");
                    continue;
                }
            };
            let took = t.elapsed();
            give(&mut pages, "new.pdf", &bytes);
            let same = (0..3.min(n - 1)).all(|p| pages.render(a, p + first, 300, None) == pages.render(b, p, 300, None));
            let kept: Vec<bool> = (0..n).map(|p| p >= first && p < n - 1 + first).collect();
            let taken = without(&Bytes::new(data.clone()), None, &kept, || true);
            let before = fields(&Bytes::new(data.clone()), None).unwrap_or_default();
            let after = fields(&Bytes::new(bytes.clone()), None).unwrap_or_default();
            let went: Vec<_> = before.iter().filter(|f| !after.contains(f)).collect();
            eprintln!("{name} without its {what}: stuck {stuck}, words {words}, changed {}, fields {} then {}, drawn the same {same}, {took:?}, {} bytes", taken.bytes.is_some(), before.len(), after.len(), bytes.len());
            if taken.went && !stuck {
                keep_for_poppler(&format!("{name}-{what}"), &bytes);
                let all = Everything::of(&bytes);
                for (field, value) in went.into_iter().filter(|(_, v)| v.len() > 5 && !after.iter().any(|(_, a)| a == v)) {
                    let words = std::string::String::from_utf8_lossy(value).into_owned();
                    if all.has(&words) {
                        eprintln!("  still there: {:?} of {:?}", words, std::string::String::from_utf8_lossy(field));
                    }
                }
            }
        }
    }
}
