//! An AutoCAD drawing saved in the other AutoCAD format, DWG ↔ DXF, with `acadrust`: the whole
//! document as read is written again, so its layers, blocks, layouts, styles and objects stay
//! (as many of the original's attributes as possible).

use std::io::Cursor;

use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};

/// The two formats a drawing can be saved in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Dwg,
    Dxf,
}

impl Target {
    pub fn ext(self) -> &'static str {
        match self {
            Target::Dwg => "dwg",
            Target::Dxf => "dxf",
        }
    }
}

/// DWG and DXF files: the others (HP-GL plots) have no document to save again.
pub fn can_convert(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".dwg") || lower.ends_with(".dxf")
}

fn document(bytes: &[u8], name: &str) -> Result<CadDocument, String> {
    if name.to_lowercase().ends_with(".dwg") {
        DwgReader::from_stream(Cursor::new(bytes)).read().map_err(|e| e.to_string())
    } else {
        DxfReader::from_reader(Cursor::new(bytes.to_vec())).and_then(|r| r.read()).map_err(|e| e.to_string())
    }
}

/// Why `convert_checked` gave no file.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The original does not open: why, as `cad::read` says it.
    NotRead(String),
    /// The new file could not be written or read back: the library's text, for the log.
    NotMade(String),
    /// The new file would show less than the original: what would be lost, as `lost` writes it
    /// for `said`.
    WouldLose(String),
}

/// The new file does not open: not said as the user's own file that does not ("the file is
/// damaged"), which is fine, but as an error not expected (`fault::job_failed`), why in the log.
fn not_read_back(e: String) -> Refused {
    Refused::NotMade(format!("the new file read back: {}", e.replace('\u{1}', " ")))
}

/// As `convert`, read back and compared with the original: refused when it shows less than the
/// original (`Refused::WouldLose`), since `acadrust` drops some things on the way (layouts of DXF
/// files saved as DWG, some table cells; 84 of 102 real drawings came out the same, 2026-11-02).
/// More is accepted: a DWG's tables showed more of themselves as DXF.
pub fn convert_checked(bytes: &[u8], name: &str, to: Target) -> Result<Vec<u8>, Refused> {
    let before = crate::cad::read(bytes, name).map_err(Refused::NotRead)?;
    let out = convert(bytes, name, to).map_err(Refused::NotMade)?;
    let after = crate::cad::read(&out, &format!("x.{}", to.ext())).map_err(not_read_back)?;
    match lost(&before, &after) {
        Some(what) => Err(Refused::WouldLose(what)),
        None => Ok(out),
    }
}

/// Between the parts of what a drawing would lose (`lost`), and between the fields of a part:
/// said in the user's language only when shown (`said`, #340).
const PART: char = '\u{3}';
const FIELD: char = '\u{4}';

/// What `after`, the drawing read back from the new file, shows less than `before`; `None` when
/// nothing. The model, each layout by its name and the layers are compared (audit 6.16: the
/// totals let a layout's elements moved into the model, or a layer lost, pass). Written for
/// `said`: the parts apart by `PART`, each a letter and its numbers or names apart by `FIELD`.
fn lost(before: &crate::cad::Drawing, after: &crate::cad::Drawing) -> Option<String> {
    let (items, sheets) = ((before.items.len(), after.items.len()), (before.sheets.len(), after.sheets.len()));
    let part = |fields: Vec<String>| fields.join(&FIELD.to_string());
    let mut what = Vec::new();
    if items.1 < items.0 || sheets.1 < sheets.0 {
        what.push(part(vec!["T".into(), items.0.to_string(), items.1.to_string(), sheets.0.to_string(), sheets.1.to_string()]));
    }
    for (name, sheet) in &before.sheets {
        let kept = after.sheets.iter().find(|(n, _)| n == name).map_or(0, |(_, s)| s.items.len());
        if kept < sheet.items.len() {
            what.push(part(vec!["L".into(), name.clone(), sheet.items.len().to_string(), kept.to_string()]));
        }
    }
    // A layer with something on it, gone: what is on it can no longer be shown or hidden as
    // before. An empty layer of the table that goes changes nothing that is seen.
    let names = |d: &crate::cad::Drawing| d.layers.iter().map(|l| l.name.to_lowercase()).collect::<std::collections::HashSet<_>>();
    let kept = names(after);
    let gone: Vec<&str> = used_layers(before).into_iter().filter(|l| !kept.contains(&l.to_lowercase())).collect();
    if !gone.is_empty() {
        what.push(part(std::iter::once("Y").chain(gone).map(String::from).collect()));
    }
    (!what.is_empty()).then(|| what.join(&PART.to_string()))
}

/// The detail of a drawing not saved (`batch::SKIP_WOULD_LOSE`): its name, `\u{1}`, and what it
/// would lose (`lost`).
pub(crate) fn would_lose(name: &str, lost: &str) -> String {
    format!("{name}\u{1}{lost}")
}

/// That detail as the summary shows it, in the language of `i18n`: "a.dxf (2 → 1 elements, …)".
pub(crate) fn said(i18n: &crate::i18n::I18n, detail: &str) -> String {
    let Some((name, lost)) = detail.split_once('\u{1}') else { return detail.to_string() };
    let parts: Vec<String> = lost
        .split(PART)
        .filter_map(|p| match p.split(FIELD).collect::<Vec<_>>().as_slice() {
            ["T", a, b, c, d] => Some(i18n.t_args("drawing-lost-totals", &[("before", a), ("after", b), ("layouts_before", c), ("layouts_after", d)])),
            ["L", layout, a, b] => Some(i18n.t_args("drawing-lost-layout", &[("name", layout), ("before", a), ("after", b)])),
            ["Y", layers @ ..] => Some(i18n.t_args("drawing-lost-layers", &[("n", &layers.len().to_string()), ("names", &layers.join(", "))])),
            _ => None,
        })
        .collect();
    format!("{name} ({})", parts.join(", "))
}

/// The names of the layers something is on, in the model or in a layout.
fn used_layers(d: &crate::cad::Drawing) -> Vec<&str> {
    let mut used = std::collections::BTreeSet::new();
    for part in std::iter::once(d).chain(d.sheets.iter().map(|(_, s)| s.as_ref())) {
        for &set in &part.on {
            used.extend(part.sets.get(set as usize).into_iter().flatten().copied());
        }
    }
    used.into_iter().filter_map(|l| d.layers.get(l as usize)).map(|l| l.name.as_str()).collect()
}

/// The drawing `bytes` (named `name`) as `to`, in the AutoCAD version it was saved with.
pub fn convert(bytes: &[u8], name: &str, to: Target) -> Result<Vec<u8>, String> {
    let doc = document(bytes, name)?;
    match to {
        Target::Dwg => DwgWriter::write_to_vec(&doc).map_err(|e| e.to_string()),
        Target::Dxf => {
            let mut out = Vec::new();
            DxfWriter::new(&doc).write_to_writer(&mut out).map_err(|e| e.to_string())?;
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new file that does not open is not said with the words of the user's file (ERR2D).
    #[test]
    fn a_new_file_not_read_back() {
        let Refused::NotMade(e) = not_read_back(crate::occt_engine::unreadable()) else { panic!("not of the new file") };
        let (id, detail) = crate::ffmpeg_files::failed("a.dxf", e);
        assert_eq!(crate::i18n::I18n::new("it").error(id, &detail), "a.dxf: errore imprevisto");
    }

    const DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n62\n1\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nCIRCLE\n8\n0\n10\n50\n20\n25\n30\n0\n40\n10\n0\nENDSEC\n0\nEOF\n";

    #[test]
    fn dxf_to_dwg_and_back() {
        let before = crate::cad::read(DXF.as_bytes(), "a.dxf").unwrap();
        let dwg = convert(DXF.as_bytes(), "a.dxf", Target::Dwg).unwrap();
        let back = crate::cad::read(&dwg, "a.dwg").unwrap();
        assert_eq!(back.items.len(), before.items.len());
        let dxf = convert(&dwg, "a.dwg", Target::Dxf).unwrap();
        assert_eq!(crate::cad::read(&dxf, "a.dxf").unwrap().items.len(), before.items.len());
    }

    /// Audit 6.16: a new file that keeps as many elements and layouts in all, but loses what is
    /// on a layout (moved into the model) or a layer, is refused.
    #[test]
    fn audit_6_16_layouts_and_layers_compared() {
        use crate::cad::{Drawing, Item, Stroke};
        let line = || Item::Line { pts: vec![[0.0, 0.0], [1.0, 1.0]], color: [255; 3], fill: None, stroke: Stroke::default() };
        let layer = |name: &str| crate::cad_layers::Layer { name: name.into(), color: [255; 3], shown: true };
        let sheet = |n: usize| ("Layout1".to_string(), std::sync::Arc::new(Drawing { items: std::sync::Arc::new((0..n).map(|_| line()).collect()), ..Default::default() }));
        // The model's elements on layer 1 ("walls"), as `cad_layers` numbers them.
        let drawing = |model: usize, on_sheet: usize, layers: &[&str]| Drawing {
            items: std::sync::Arc::new((0..model).map(|_| line()).collect()),
            sheets: vec![sheet(on_sheet)],
            layers: layers.iter().map(|l| layer(l)).collect(),
            sets: vec![Vec::new(), vec![1]],
            on: vec![1; model],
            ..Default::default()
        };
        let before = drawing(2, 3, &["0", "walls"]);
        assert_eq!(lost(&before, &drawing(2, 3, &["0", "walls"])), None);
        assert!(lost(&before, &drawing(5, 0, &["0", "walls"])).is_some(), "the layout's elements moved into the model");
        let en = crate::i18n::I18n::new("en");
        let gone = lost(&before, &drawing(2, 3, &["0", "doors"])).expect("a layer with something on it lost");
        assert_eq!(said(&en, &would_lose("a.dxf", &gone)), "a.dxf (layer walls)");
        // An empty layer of the table that goes changes nothing that is seen.
        assert_eq!(lost(&drawing(2, 3, &["0", "walls", "empty"]), &drawing(2, 3, &["0", "walls"])), None);
        // More is accepted, as before.
        assert_eq!(lost(&before, &drawing(3, 4, &["0", "walls", "doors"])), None);
    }

    /// #340: what a drawing would lose is said in the language of the summary, also the
    /// elements and layouts that were already said in English.
    #[test]
    fn lost_said_in_the_language() {
        use crate::cad::{Drawing, Item, Stroke};
        let line = || Item::Line { pts: vec![[0.0, 0.0], [1.0, 1.0]], color: [255; 3], fill: None, stroke: Stroke::default() };
        let sheet = |n: usize| ("Layout1".to_string(), std::sync::Arc::new(Drawing { items: std::sync::Arc::new((0..n).map(|_| line()).collect()), ..Default::default() }));
        let before = Drawing { items: vec![line(), line()].into(), sheets: vec![sheet(2)], ..Default::default() };
        let after = Drawing { items: vec![line()].into(), ..Default::default() };
        let detail = would_lose("a.dxf", &lost(&before, &after).unwrap());
        let it = crate::i18n::I18n::new("it").error(crate::batch::SKIP_WOULD_LOSE, &detail);
        assert!(it.starts_with("a.dxf (2 → 1 elementi, 1 → 0 layout, layout Layout1: 2 → 0 elementi)"), "{it}");
        let en = crate::i18n::I18n::new("en").error(crate::batch::SKIP_WOULD_LOSE, &detail);
        assert!(en.starts_with("a.dxf (2 → 1 elements, 1 → 0 layouts, layout Layout1: 2 → 0 elements)"), "{en}");
        // In the list of the summary too.
        let (line, _) = crate::batch_summary::item(&crate::i18n::I18n::new("it"), crate::batch::SKIP_WOULD_LOSE, &detail, true);
        assert!(line.contains("2 → 0 elementi") && !line.contains("elements"), "{line}");
    }

    /// Every DWG and DXF under `EYECANSEE_CAD` (subfolders too) saved as the other format and
    /// read back: what is drawn before and after, layouts, and the pictures in
    /// `EYECANSEE_CAD_OUT` to compare by eye.
    #[test]
    #[ignore = "drawings of your own: EYECANSEE_CAD"]
    fn cad_convert_live() {
        let dir = std::env::var("EYECANSEE_CAD").expect("EYECANSEE_CAD");
        let out = std::env::var("EYECANSEE_CAD_OUT").ok();
        let mut stack = vec![std::path::PathBuf::from(dir)];
        let (mut same, mut total) = (0, 0);
        while let Some(d) = stack.pop() {
            for f in std::fs::read_dir(&d).unwrap().flatten() {
                let path = f.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = f.file_name().to_string_lossy().to_string();
                if !can_convert(&name) {
                    continue;
                }
                let bytes = std::fs::read(&path).unwrap();
                let Ok(before) = crate::cad::read(&bytes, &name) else { continue };
                let to = if name.to_lowercase().ends_with(".dwg") { Target::Dxf } else { Target::Dwg };
                total += 1;
                let result = std::panic::catch_unwind(|| convert(&bytes, &name, to));
                let converted = match result {
                    Ok(Ok(c)) => c,
                    Ok(Err(e)) => {
                        println!("{name} -> {}: WRITE ERROR {e}", to.ext());
                        continue;
                    }
                    Err(_) => {
                        println!("{name} -> {}: WRITE PANIC", to.ext());
                        continue;
                    }
                };
                let new_name = format!("{name}.{}", to.ext());
                match std::panic::catch_unwind(|| crate::cad::read(&converted, &new_name)) {
                    Ok(Ok(after)) => {
                        let ok = after.items.len() == before.items.len() && after.sheets.len() == before.sheets.len();
                        same += usize::from(ok);
                        println!("{name} -> {}: items {} -> {}, layouts {} -> {}{}", to.ext(), before.items.len(), after.items.len(), before.sheets.len(), after.sheets.len(), if ok { "" } else { "  <-- DIFFERENT" });
                        // What `convert_checked` would say: refused, and why.
                        if let Some(what) = lost(&before, &after) {
                            println!("    refused: {}", said(&crate::i18n::I18n::new("en"), &would_lose(&name, &what)));
                        }
                        if let Some(out) = &out {
                            for (d, tag) in [(&before, "a"), (&after, "b")] {
                                if let Ok(img) = crate::decode::cad_render(d, 1200, None) {
                                    let _ = img.save(format!("{out}/{name}.{tag}.png"));
                                }
                            }
                        }
                    }
                    Ok(Err(e)) => println!("{name} -> {}: READ BACK ERROR {e}", to.ext()),
                    Err(_) => println!("{name} -> {}: READ BACK PANIC", to.ext()),
                }
            }
        }
        println!("same drawing: {same} of {total}");
    }
}
