//! The layouts of a CAD drawing (paper space): the sheet, what is drawn on it (title block,
//! border, notes) and its viewports, windows on the model space at their scale, cut to their
//! frame and without the layers frozen in them. Each becomes a `cad::Drawing` of its own.
// ponytail: viewports seen from above (no 3D views) and rectangular (no clipping outlines)

use acadrust::entities::{EntityType, Viewport};
use acadrust::objects::{Layout, ObjectType};
use acadrust::CadDocument;

use crate::cad::{CONTINUOUS, Context, Drawing, Spent, Stroke, WHITE, Walk};
use crate::cad_geom::Affine;
use crate::cad_image::Pictures;

/// The sheet, a little lighter than the background.
const PAPER: [u8; 3] = [46, 54, 64];
/// The viewport of the sheet itself: not a window on the model.
const SHEET_VIEWPORT: i16 = 1;

type Fonts = std::rc::Rc<std::collections::HashMap<String, crate::cad_text::Font>>;
/// The drawing's layers and their numbers by name (`cad_layers::table`).
pub(crate) type Layers<'a> = (&'a [crate::cad_layers::Layer], &'a std::rc::Rc<std::collections::HashMap<String, u32>>);

/// The layouts of `doc` (not its model) in tab order; those with the same number by handle, as
/// `objects` gives them in an order that changes at each reading.
pub(crate) fn in_tab_order(doc: &CadDocument) -> Vec<&Layout> {
    let mut layouts: Vec<&Layout> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) if !l.name.eq_ignore_ascii_case("Model") => Some(l),
            _ => None,
        })
        .collect();
    layouts.sort_by_key(|l| (l.tab_order, l.handle));
    layouts
}

/// Every layout with something on it, in tab order; a layout that cannot be drawn is left out.
/// `spent`: what the model spent of the file's caps, which the layouts share (`cad::Spent`), and
/// then what the file spent in all; `pictures`: those of the file, the model's and then all of
/// them (`cad_image::Pictures`, audit 15/12 M.1).
pub(crate) fn sheets(doc: &CadDocument, sibling: crate::model::Sibling, fonts: &Fonts, layers: Layers, spent: &mut Spent, pictures: &mut Pictures) -> Vec<(String, std::sync::Arc<Drawing>)> {
    in_tab_order(doc).into_iter().filter_map(|l| Some((l.name.clone(), std::sync::Arc::new(sheet(doc, l, sibling, fonts, layers, spent, pictures)?)))).collect()
}

fn viewport(e: &EntityType) -> Option<&Viewport> {
    match e {
        EntityType::Viewport(v) => Some(v),
        _ => None,
    }
}

#[cfg(test)]
thread_local! {
    /// Layouts drawn on this thread (audit 6.14).
    pub(crate) static DRAWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn sheet(doc: &CadDocument, l: &Layout, sibling: crate::model::Sibling, fonts: &Fonts, layers: Layers, spent: &mut Spent, pictures: &mut Pictures) -> Option<Drawing> {
    let name = &doc.block_records.iter().find(|b| b.handle == l.block_record)?.name;
    let entities: Vec<&EntityType> = doc.entities_in_block(name).collect();
    // A layout with only its own viewport is empty (Layout1 and Layout2 of most drawings).
    if entities.iter().all(|e| viewport(e).is_some_and(|v| v.id == SHEET_VIEWPORT)) {
        return None;
    }
    #[cfg(test)]
    DRAWN.with(|n| n.set(n.get() + 1));
    let mut d = Drawing { layers: layers.0.to_vec(), ..Default::default() };
    let mut walk = Walk::new(doc, &mut d).after(*spent);
    walk.pictures = std::mem::take(pictures).for_sheet();
    walk.sibling = sibling;
    walk.fonts = fonts.clone();
    walk.index = layers.1.clone();
    let drawn = draw(doc, l, &entities, &mut walk).and_then(|()| walk.finish());
    // Spent also by a layout left out: the time it took, and the pictures it read.
    *spent = walk.spent();
    *pictures = std::mem::take(&mut walk.pictures);
    if let Err(e) = drawn {
        log!("drawing: layout {} left out: {e}", l.name);
        return None;
    }
    (!d.items.is_empty()).then_some(d)
}

/// The sheet of `l`, its `entities` and the model in its viewports.
fn draw(doc: &CadDocument, l: &Layout, entities: &[&EntityType], walk: &mut Walk) -> Result<(), String> {
    let (lo, hi) = (l.min_limits, l.max_limits);
    if hi.0 > lo.0 && hi.1 > lo.1 {
        let paper = vec![[lo.0, lo.1], [hi.0, lo.1], [hi.0, hi.1], [lo.0, hi.1], [lo.0, lo.1]];
        walk.line(paper, &Affine::IDENTITY, PAPER, Some(1.0), Stroke::default())?;
    }
    let top = Context { t: Affine::IDENTITY, layer: None, color: WHITE, style: CONTINUOUS, depth: 0, set: 0 };
    for e in entities {
        match viewport(e) {
            Some(v) if v.id != SHEET_VIEWPORT => window(doc, walk, v)?,
            Some(_) => {}
            None => walk.entity(e, &top)?,
        }
    }
    Ok(())
}

/// A viewport: its frame, then the model space placed at its scale and cut to it.
fn window(doc: &CadDocument, walk: &mut Walk, v: &Viewport) -> Result<(), String> {
    if v.status.is_off || v.width <= 0.0 || v.height <= 0.0 || v.view_height <= 0.0 {
        return Ok(());
    }
    let (c, half) = ([v.center.x, v.center.y], [v.width / 2.0, v.height / 2.0]);
    let frame = vec![[c[0] - half[0], c[1] - half[1]], [c[0] + half[0], c[1] - half[1]], [c[0] + half[0], c[1] + half[1]], [c[0] - half[0], c[1] + half[1]], [c[0] - half[0], c[1] - half[1]]];
    walk.line(frame, &Affine::IDENTITY, [150, 150, 150], None, Stroke::default())?;
    let k = v.height / v.view_height;
    let t = Affine::translate(c[0], c[1])
        .then_inner(&Affine::rotate(v.twist_angle))
        .then_inner(&Affine::scale(k, k))
        .then_inner(&Affine::translate(-(v.view_center.x + v.view_target.x), -(v.view_center.y + v.view_target.y)));
    walk.clip = Some([c[0] - half[0], c[1] - half[1], c[0] + half[0], c[1] + half[1]]);
    walk.frozen = doc.layers.iter().filter(|l| v.frozen_layers.contains(&l.handle)).map(|l| l.name.to_lowercase()).collect();
    let ctx = Context { t, layer: None, color: WHITE, style: CONTINUOUS, depth: 0, set: 0 };
    let r = doc.model_space_entities().try_for_each(|e| walk.entity(e, &ctx));
    (walk.clip, walk.frozen) = (None, Vec::new());
    r
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use acadrust::entities::{EntityType, Viewport};
    use acadrust::types::Vector3;

    use crate::cad::Item;

    /// Audit 6.23: a DXF written here whose model has a line from (0, 0) to (10, 10), with a
    /// layout `A` showing it in a window 20 × 20 at half its size, and a layout `E` with nothing.
    fn window_at_half() -> Vec<u8> {
        let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n10\n21\n10\n31\n0\n0\nENDSEC\n0\nEOF\n";
        let mut doc = acadrust::DxfReader::from_reader(Cursor::new(dxf.as_bytes().to_vec())).and_then(|r| r.read()).unwrap();
        doc.add_layout("A").unwrap();
        let mut v = Viewport::new();
        v.id = 2;
        v.center = Vector3::new(5.0, 5.0, 0.0);
        (v.width, v.height, v.view_height) = (20.0, 20.0, 40.0);
        v.view_center = Vector3::new(5.0, 5.0, 0.0);
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(v)), "A").unwrap();
        doc.add_layout("E").unwrap();
        acadrust::DxfWriter::new(&doc).write_to_vec().unwrap()
    }

    /// Audit 6.23: the window frames the model at its scale, around its centre; a layout with
    /// nothing on it is left out.
    #[test]
    fn audit_6_23_window_on_the_model() {
        let d = crate::cad::read(&window_at_half(), "a.dxf").unwrap();
        let names: Vec<&str> = d.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["A"]);
        let lines: Vec<&Vec<[f64; 2]>> = d.sheets[0].1.items.iter().filter_map(|i| if let Item::Line { pts, .. } = i { Some(pts) } else { None }).collect();
        let frame = vec![[-5.0, -5.0], [15.0, -5.0], [15.0, 15.0], [-5.0, 15.0], [-5.0, -5.0]];
        assert!(lines.contains(&&frame), "the window's frame: {lines:?}");
        assert!(lines.contains(&&vec![[2.5, 2.5], [7.5, 7.5]]), "the model's line at half its size: {lines:?}");
    }

    /// N55.7: layouts with the same number in the tabs came in an order that changed at each
    /// reading, and with it the title block taken for the line under the thumbnail.
    #[test]
    fn n55_7_layouts_with_the_same_number_keep_their_order() {
        let mut doc = acadrust::DxfReader::from_reader(Cursor::new(window_at_half())).and_then(|r| r.read()).unwrap();
        for name in ["B", "C", "D"] {
            doc.add_layout(name).unwrap();
            let mut v = Viewport::new();
            (v.id, v.width, v.height, v.view_height) = (2, 20.0, 20.0, 40.0);
            doc.add_entity_to_layout(EntityType::Viewport(Box::new(v)), name).unwrap();
        }
        for o in doc.objects.values_mut() {
            if let acadrust::objects::ObjectType::Layout(l) = o {
                l.tab_order = 1;
            }
        }
        let file = acadrust::DxfWriter::new(&doc).write_to_vec().unwrap();
        for _ in 0..10 {
            let d = crate::cad::read(&file, "a.dxf").unwrap();
            let names: Vec<&str> = d.sheets.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["A", "B", "C", "D"]);
        }
    }

    // `notes/test-files` is the developer's private collection: the tests that read it are left out on
    // purpose (`#[ignore]`). The public zips of the `test-files` release hold other files.
    /// A drawing with two layouts made by ezdxf (`notes/test-files/cad/genera_cad.py`): the sheet,
    /// its frame and title, and viewports showing the model at their scale.
    #[test]
    #[ignore = "a drawing of the private collection: EYECANSEE_LAYOUT"]
    fn layouts_live() {
        let path = std::env::var("EYECANSEE_LAYOUT").expect("EYECANSEE_LAYOUT");
        let d = crate::cad::read(&std::fs::read(&path).unwrap(), &path).unwrap();
        for (name, sheet) in &d.sheets {
            println!("{name}: {} items", sheet.items.len());
            if let Ok(out) = std::env::var("EYECANSEE_LAYOUT_OUT") {
                crate::decode::cad_render(sheet, 1600, None).unwrap().save(format!("{out}/{name}.png")).unwrap();
            }
        }
        assert!(!d.sheets.is_empty());
    }
}
