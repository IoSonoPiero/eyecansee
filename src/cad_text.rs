//! The texts of CAD drawings: where and how big (`Label`), from texts, multiline texts and
//! attributes, with AutoCAD's %% codes and the signs of its gdt font made Unicode; drawn with
//! their style's SHX font (`cad_shx`) when it is next to the drawing or in AutoCAD's folder.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use acadrust::CadDocument;
use acadrust::entities::EntityType;

use crate::cad::{Anchor, Baseline, n3, xy};
use crate::cad_geom::{Affine, P};
use crate::cad_shx::Shx;

/// A text to place: position, height and angle in its own coordinates.
pub(crate) struct Label {
    pub(crate) at: P,
    pub(crate) height: f64,
    pub(crate) angle: f64,
    pub(crate) text: String,
    pub(crate) anchor: (Anchor, Baseline),
    /// The text style's name ("" for the standard one).
    pub(crate) style: String,
}

/// A text style's SHX font, its big font for East Asian characters with the drawing's code page
/// (how their characters are numbered), and the style's width factor and slant (radians).
pub(crate) struct Font {
    shx: Arc<Shx>,
    big: Option<Arc<Shx>>,
    encoding: &'static encoding_rs::Encoding,
    width: f64,
    oblique: f64,
}

/// The encoding of a drawing's code page (`ANSI_936`...); for a big font in a drawing that does
/// not say, guessed from the font's lead bytes (Shift-JIS starts below 0xA0 and again at 0xE0,
/// Big5 takes 0x80-0xFF in one range, otherwise GBK).
fn encoding(code_page: &str, big: Option<&Shx>) -> &'static encoding_rs::Encoding {
    let n: u32 = code_page.trim().to_ascii_uppercase().trim_start_matches("ANSI_").parse().unwrap_or(0);
    match n {
        932 => encoding_rs::SHIFT_JIS,
        936 => encoding_rs::GBK,
        949 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        874 | 1250..=1258 => encoding_rs::Encoding::for_label(format!("windows-{n}").as_bytes()).unwrap_or(encoding_rs::WINDOWS_1252),
        _ => match big.map(|b| b.ranges.as_slice()) {
            Some(r) if r.iter().any(|&(lo, hi)| lo < 0xA0 && hi < 0xA0) => encoding_rs::SHIFT_JIS,
            Some([(lo, hi)]) if *lo <= 0x81 && *hi >= 0xFE => encoding_rs::BIG5,
            Some(_) => encoding_rs::GBK,
            None => encoding_rs::WINDOWS_1252,
        },
    }
}

/// A character's number in a code page: one byte, or a lead and a trail byte.
fn native(c: char, encoding: &'static encoding_rs::Encoding) -> Option<u16> {
    let mut buf = [0u8; 4];
    let (bytes, _, errors) = encoding.encode(c.encode_utf8(&mut buf));
    match (errors, bytes.as_ref()) {
        (false, [b]) => Some(u16::from(*b)),
        (false, [lead, trail]) => Some(u16::from_be_bytes([*lead, *trail])),
        _ => None,
    }
}

/// Different names of font files looked for in a drawing, each in several places: real ones have a
/// few.
const MAX_FONTS: usize = 256;

/// The fonts read for a drawing, by their path next to it in lower case: a file named in several
/// ways (`a.shx`, `./A.shx`) is read and kept once.
type Read = HashMap<String, Option<Arc<Shx>>>;

/// The SHX fonts of the drawing's text styles, by style name in lower case; a font file read
/// once even when several styles use it.
pub(crate) fn fonts(doc: &CadDocument, sibling: crate::model::Sibling) -> HashMap<String, Font> {
    let (mut files, mut read): (Read, Read) = Default::default();
    let mut load = |file: &str| {
        let file = file.trim();
        if file.is_empty() {
            return None;
        }
        let name = file.to_ascii_lowercase();
        if !files.contains_key(&name) && files.len() >= MAX_FONTS {
            return None;
        }
        files.entry(name).or_insert_with(|| font_file(file, sibling, &mut read)).clone()
    };
    let mut out = HashMap::new();
    for st in doc.text_styles.iter() {
        if !st.true_type_font.trim().is_empty() {
            continue;
        }
        let Some(shx) = load(&st.font_file) else { continue };
        let big = load(&st.big_font_file);
        let width = if st.width_factor > 0.0 && st.width_factor.is_finite() { st.width_factor } else { 1.0 };
        let oblique = if st.oblique_angle.is_finite() { st.oblique_angle } else { 0.0 };
        let encoding = encoding(&doc.header.code_page, big.as_deref());
        out.insert(st.name.to_ascii_lowercase(), Font { shx, big, encoding, width, oblique });
    }
    out
}

/// An SHX file by the name a style gives (`.shx` added when missing): next to the drawing, in a
/// `fonts` folder there, or (on Windows) in an AutoCAD installation's `Fonts` folder. The files
/// found are kept in `read`.
fn font_file(file: &str, sibling: crate::model::Sibling, read: &mut Read) -> Option<Arc<Shx>> {
    let name = if file.contains('.') { file.to_string() } else { format!("{file}.shx") };
    let base = name.rsplit(['/', '\\']).next()?.to_string();
    if !base.to_ascii_lowercase().ends_with(".shx") {
        return None;
    }
    let lower = base.to_ascii_lowercase();
    let near = [name.clone(), base.clone(), lower.clone(), format!("fonts/{base}"), format!("Fonts/{base}"), format!("fonts/{lower}")];
    let mut once = |path: String, bytes: &dyn Fn() -> Option<Vec<u8>>| match read.get(&path) {
        Some(font) => Some(font.clone()),
        None => {
            let font = crate::cad_shx::parse(bytes()?).map(Arc::new);
            read.insert(path, font.clone());
            Some(font)
        }
    };
    let found = near.iter().find_map(|n| once(crate::model::sibling_path("", n).unwrap_or_else(|| n.clone()).to_lowercase(), &|| sibling(n)));
    // A name that Windows keeps for a device, or with a drive, is not looked for in its folders.
    let folders = if crate::source::windows_name(&base) { autocad_fonts() } else { &[] };
    found.or_else(|| folders.iter().map(|d| d.join(&base)).find_map(|p| once(p.to_string_lossy().into_owned(), &|| std::fs::read(&p).ok())))?
}

/// The `Fonts` folders of AutoCAD and its relatives under Program Files, looked for once (they
/// were listed again for every font not found, audit 6.20).
fn autocad_fonts() -> &'static [std::path::PathBuf] {
    static FOLDERS: OnceLock<Vec<std::path::PathBuf>> = OnceLock::new();
    FOLDERS.get_or_init(|| {
        if !cfg!(windows) {
            return Vec::new();
        }
        let roots = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(|r| std::path::PathBuf::from(r).join("Autodesk"));
        roots.filter_map(|r| std::fs::read_dir(r).ok()).flatten().flatten().map(|e| e.path().join("Fonts")).filter(|p| p.is_dir()).collect()
    })
}

/// How long a file a source did not have is not asked for again: the thumbnails of a folder are
/// made in that time, and a font copied next to the drawings later is found after it.
const MISSED_FOR: Duration = Duration::from_secs(300);

/// Files next to drawings that a source did not have (audit 6.20), by their path in it, and
/// when: one source's, shared by the drawings it reads. Each font of a style is looked for under
/// six names, and every drawing of a folder asked for them again.
pub(crate) struct Missed {
    lasting: Duration,
    at: Mutex<HashMap<String, Instant>>,
}

impl Default for Missed {
    fn default() -> Self {
        Missed { lasting: MISSED_FOR, at: Mutex::default() }
    }
}

impl Missed {
    fn lately(&self, path: &str) -> bool {
        self.at.lock().unwrap().get(path).is_some_and(|t| t.elapsed() < self.lasting)
    }

    fn note(&self, path: String) {
        let mut at = self.at.lock().unwrap();
        if at.len() >= 4096 {
            at.retain(|_, t| t.elapsed() < self.lasting);
        }
        at.insert(path, Instant::now());
    }
}

/// `sibling` for the drawing `name`, not asking again for a file the source did not have lately
/// (`Missed`); what it has is read each time.
pub(crate) fn remembering<'a>(missed: &'a Missed, name: &'a str, sibling: crate::model::Sibling<'a>) -> impl Fn(&str) -> Option<Vec<u8>> + 'a {
    move |rel| {
        let Some(path) = crate::model::sibling_path(name, rel) else { return sibling(rel) };
        if missed.lately(&path) {
            return None;
        }
        let r = sibling(rel);
        if r.is_none() {
            missed.note(path);
        }
        r
    }
}

/// The strokes of one line in the font's units, and its length: each character from the font
/// (by Unicode, else by its code-page byte), else from the big font at the same height, else a
/// question mark. At most `left` steps of the pen (`Shx::glyph`), taken from it.
fn line_strokes(font: &Font, line: &str, left: &mut usize) -> (Vec<Vec<P>>, f64) {
    let mut out = Vec::new();
    let mut x = 0.0;
    for c in line.chars() {
        // A DOS font numbers its letters by code page 437 (`Shx::code`), not by the drawing's.
        let byte = native(c, font.encoding).filter(|_| !font.shx.dos);
        let (shx, code) = match (font.shx.code(c), byte.filter(|&b| font.shx.has(b)), &font.big) {
            (Some(code), _, _) | (None, Some(code), _) => (&font.shx, code),
            (None, None, Some(big)) if byte.is_some_and(|b| big.has(b)) => (big, byte.unwrap_or(0)),
            _ => (&font.shx, font.shx.code('?').unwrap_or(0)),
        };
        let k = font.shx.above / shx.above;
        let (lines, advance) = shx.glyph(code, left);
        out.extend(lines.into_iter().map(|l| l.into_iter().map(|p| [x + p[0] * k, p[1] * k]).collect::<Vec<P>>()));
        x += advance * k;
    }
    (out, x)
}

/// The strokes of a text in `font`: at `at` (drawing units), capitals `height` high, turned by
/// `angle`, lines 5/3 of the height apart as AutoCAD sets them; at most `left` steps of the pen,
/// taken from it, as a font made on purpose can ask for millions in each letter.
pub(crate) fn strokes(font: &Font, at: P, height: f64, angle: f64, text: &str, anchor: (Anchor, Baseline), left: &mut usize) -> Vec<Vec<P>> {
    let k = height / font.shx.above;
    let slant = font.oblique.tan();
    let (s, c) = angle.sin_cos();
    let y0 = match anchor.1 {
        Baseline::Alphabetic => 0.0,
        Baseline::Middle => -height / 2.0,
        Baseline::Hanging => -height,
    };
    let mut out = Vec::new();
    for (row, line) in text.lines().enumerate() {
        let (lines, len) = line_strokes(font, line, left);
        let len = len * k * font.width;
        let x0 = match anchor.0 {
            Anchor::Start => 0.0,
            Anchor::Middle => -len / 2.0,
            Anchor::End => -len,
        };
        let y = y0 - row as f64 * height * 5.0 / 3.0;
        for l in lines {
            out.push(l.iter().map(|p| {
                let (x, yy) = (x0 + (p[0] * font.width + p[1] * slant) * k, y + p[1] * k);
                [at[0] + x * c - yy * s, at[1] + x * s + yy * c]
            }).collect());
        }
    }
    out
}


/// AutoCAD's codes in texts: %%c diameter, %%d degree, %%p plus-minus, %%nnn a character by its
/// number (127-129 as the signs of AutoCAD's fonts), %%% a percent sign; %%o and %%u (over- and underline on and off) dropped.
pub(crate) fn percent_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("%%") {
        out.push_str(&rest[..i]);
        rest = &rest[i + 2..];
        let digits = rest.bytes().take(3).take_while(u8::is_ascii_digit).count();
        if digits == 3 {
            // In AutoCAD's SHX fonts 127, 128 and 129 are the degree, plus-minus and diameter signs.
            out.extend(rest[..3].parse::<u32>().ok().and_then(|n| match n {
                127 => Some('°'),
                128 => Some('±'),
                129 => Some('\u{2300}'),
                n => char::from_u32(n),
            }));
            rest = &rest[3..];
            continue;
        }
        let Some(c) = rest.chars().next() else { break };
        match c.to_ascii_lowercase() {
            'c' => out.push('\u{2300}'),
            'd' => out.push('°'),
            'p' => out.push('±'),
            '%' => out.push('%'),
            'o' | 'u' => {}
            _ => {
                out.push_str("%%");
                out.push(c);
            }
        }
        rest = &rest[c.len_utf8()..];
    }
    out.push_str(rest);
    out
}

/// A row of a feature control frame as text: cells apart, the letters of the gdt font as the
/// symbols they draw.
pub(crate) fn gdt(s: &str) -> String {
    let symbol = |c: char| match c {
        'a' => '∠', 'b' => '⊥', 'c' => '⏥', 'd' => '⌓', 'e' => '○', 'f' => '∥', 'g' => '⌭', 'h' => '↗', 'i' => '⌯', 'j' => '⌖',
        'k' => '⌒', 'l' => 'Ⓛ', 'm' => 'Ⓜ', 'n' => '⌀', 'p' => 'Ⓟ', 'r' => '◎', 's' => 'Ⓢ', 't' => '⌰', 'u' => '⏤', c => c,
    };
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("{\\Fgdt;") {
        out.push_str(&rest[..i]);
        rest = &rest[i + 7..];
        let end = rest.find('}').unwrap_or(rest.len());
        out.extend(rest[..end].chars().map(symbol));
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out.push_str(rest);
    percent_codes(&out.replace("%%v", " | ").replace("%%V", " | ")).trim_matches([' ', '|']).to_string()
}

/// Texts (TEXT, MTEXT) with their coordinate system.
pub(crate) fn label(e: &EntityType) -> Option<(Affine, Label)> {
    match e {
        EntityType::Text(x) => {
            use acadrust::entities::{TextHorizontalAlignment as H, TextVerticalAlignment as V};
            let h = match x.horizontal_alignment {
                H::Left | H::Aligned | H::Fit => Anchor::Start,
                H::Center | H::Middle => Anchor::Middle,
                H::Right => Anchor::End,
            };
            let v = match x.vertical_alignment {
                _ if x.horizontal_alignment == H::Middle => Baseline::Middle,
                V::Baseline | V::Bottom => Baseline::Alphabetic,
                V::Middle => Baseline::Middle,
                V::Top => Baseline::Hanging,
            };
            // Aligned text sits on its alignment point, left text on its insertion point.
            let at = if h == Anchor::Start && v == Baseline::Alphabetic { &x.insertion_point } else { x.alignment_point.as_ref().unwrap_or(&x.insertion_point) };
            let l = Label { at: xy(at), height: x.height, angle: x.rotation, text: percent_codes(&x.value), anchor: (h, v), style: x.style.clone() };
            Some((Affine::ocs(n3(&x.normal)), l))
        }
        EntityType::MText(m) => {
            let text = acadrust::entities::mtext_format::parse_mtext(&m.value, true).to_plain_text();
            let angle = m.dwg_x_direction.as_ref().map_or(m.rotation, |d| d.y.atan2(d.x));
            // 1-9: top, middle, bottom rows of left, centre, right.
            let a = m.attachment_point as i32 - 1;
            let h = [Anchor::Start, Anchor::Middle, Anchor::End][(a % 3).clamp(0, 2) as usize];
            let v = [Baseline::Hanging, Baseline::Middle, Baseline::Alphabetic][(a / 3).clamp(0, 2) as usize];
            Some((Affine::IDENTITY, Label { at: xy(&m.insertion_point), height: m.height, angle, text, anchor: (h, v), style: m.style.clone() }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad_svg::text_box;

    #[test]
    fn feature_control_frames() {
        assert_eq!(gdt("{\\Fgdt;j}%%v{\\Fgdt;n}0.1{\\Fgdt;m}%%vA%%vB"), "⌖ | ⌀0.1Ⓜ | A | B");
    }

    #[test]
    fn percent_codes_and_text_boxes() {
        assert_eq!(percent_codes("%%c20 90%%d %%p0.1 %%1292 90%%127 %%065 50%%% %%uA%%u"), "\u{2300}20 90° ±0.1 \u{2300}2 90° A 50% A");
        // Centred, turned by 90°: the box goes up and down from the point, to the left of it.
        let b = text_box([0.0, 0.0], 1.0, std::f64::consts::FRAC_PI_2, "ABCD", (Anchor::Middle, Baseline::Alphabetic));
        assert!(b.iter().any(|p| p[1] < -1.0) && b.iter().any(|p| p[1] > 1.0) && b.iter().any(|p| p[0] < -1.0));
    }

    /// A drawing whose text style uses the SHX font `font`, which may be missing.
    fn styled(font: &str) -> String {
        format!("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nSTYLE\n70\n1\n0\nSTYLE\n2\nS\n70\n0\n40\n0\n41\n1\n50\n0\n71\n0\n42\n1\n3\n{font}\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n10\n21\n10\n31\n0\n0\nTEXT\n8\n0\n10\n0\n20\n0\n30\n0\n40\n1\n1\nA\n7\nS\n0\nENDSEC\n0\nEOF\n")
    }

    /// Audit 6.20: a font missing next to the drawings of a folder was asked for under six names
    /// by every drawing; a folder of 200 drawings on a phone made 1200 reads for nothing. Three
    /// drawings of one folder of the same source ask the source for those six names once.
    #[test]
    fn audit_6_20_missing_font_asked_once_per_folder() {
        let asked = std::cell::Cell::new(0);
        let source = |_: &str| {
            asked.set(asked.get() + 1);
            None
        };
        let missed = Missed::default();
        let dxf = styled("MyFont");
        let read = |name: &str| crate::cad::read_with(dxf.as_bytes(), name, &remembering(&missed, name, &source)).unwrap();
        read("d/a.dxf");
        // Six names for each font, MyFont and txt of the standard style the reader adds: 12 reads
        // before, 8 names that differ.
        let first = asked.get();
        assert_eq!(first, 8);
        read("d/b.dxf");
        read("d/c.dxf");
        assert_eq!(asked.get(), first, "reads of the source for the missing fonts, two more drawings of the folder");
        // Another folder is asked; a font copied next to the drawings is found once the misses
        // are old.
        read("e/a.dxf");
        assert_eq!(asked.get(), 2 * first);
        let (missed, before) = (Missed { lasting: Duration::ZERO, ..Missed::default() }, asked.get());
        crate::cad::read_with(dxf.as_bytes(), "d/a.dxf", &remembering(&missed, "d/a.dxf", &source)).unwrap();
        crate::cad::read_with(dxf.as_bytes(), "d/a.dxf", &remembering(&missed, "d/a.dxf", &source)).unwrap();
        assert_eq!(asked.get() - before, 24);
    }
}
#[cfg(test)]
mod shx_live {
    use super::*;

    /// Texts drawn with the SHX fonts in `EYECANSEE_SHX` (folder) into `EYECANSEE_SHX_OUT` (PNG).
    #[test]
    #[ignore = "SHX fonts of your own: EYECANSEE_SHX"]
    fn shx_live() {
        let (dir, out) = (std::env::var("EYECANSEE_SHX").expect("EYECANSEE_SHX"), std::env::var("EYECANSEE_SHX_OUT").expect("EYECANSEE_SHX_OUT"));
        let load = |n: &str| crate::cad_shx::parse(std::fs::read(format!("{dir}/{n}")).ok()?).map(Arc::new);
        let rows = [("txt.shx", None, "ABC abc 0123 °±⌀ àèé €", encoding_rs::WINDOWS_1252), ("TXT8.SHX", None, "ABC abc 0123 àèéüß ° ± ⌀ ½", encoding_rs::WINDOWS_1252), ("ROMANS8.SHX", None, "Perché così? Größe 20°±0,1 ⌀5", encoding_rs::WINDOWS_1252), ("tssdeng.shx", Some("hztxt.shx"), "长度 66.04 中文测试 ABC", encoding_rs::GBK), ("simplex.shx", Some("hztxt.shx"), "长度 中文测试 ABC", encoding_rs::GBK), ("simplex.shx", Some("gbcbig.shx"), "长度 中文测试 ABC", encoding_rs::GBK), ("tssdeng.shx", None, "长度 中文测试 ABC", encoding_rs::GBK), ("simplex.shx", Some("chineset.shx"), "長度 中文測試 ABC", encoding_rs::BIG5), ("simplex.shx", Some("extfont.shx"), "日本語テスト ABC", encoding_rs::SHIFT_JIS), ("romans.shx", Some("GHS.SHX"), "한국어 시험 ABC", encoding_rs::EUC_KR)];
        let mut d = crate::cad::Drawing::default();
        for (i, (main, big, text, encoding)) in rows.iter().enumerate() {
            let Some(shx) = load(main) else { continue };
            let font = Font { shx, big: big.and_then(load), encoding, width: 1.0, oblique: 0.0 };
            for pts in strokes(&font, [0.0, -(i as f64) * 20.0], 10.0, 0.0, text, (Anchor::Start, Baseline::Alphabetic), &mut { usize::MAX }) {
                Arc::make_mut(&mut d.items).push(crate::cad::Item::Line { pts, color: [255; 3], fill: None, stroke: crate::cad::Stroke { dash: Vec::new(), weight: crate::cad::THIN } });
            }
        }
        crate::decode::cad_render(&d, 1600, None).unwrap().save(format!("{out}/shx.png")).unwrap();
    }
}
