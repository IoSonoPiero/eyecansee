//! The layers panel of a PDF (PDF38), the whole app without a screen with the stand-in engine: a
//! PDF with layers has the Layers button and Ctrl+L, its panel turns a layer off and the pages are
//! drawn again without it; an engine before 1.3 is said; a PDF without layers shows nothing new.

use eframe::egui::{Key, Modifiers};

use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::i18n::I18n;
use crate::pdf::fake;

/// The viewer on `b.pdf` with these bytes.
fn open(name: &str, bytes: Vec<u8>) -> (Harness, String) {
    let dir = folder(name, &["a.png", "c.png"]);
    std::fs::write(dir.join("b.pdf"), bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = I18n::new("en");
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf.docs.get(&b).is_some_and(|o| o.layers_asked && o.pages.get(&0).is_some_and(|d| d.picture.is_some())), "the PDF shown");
    h.keep_painted = true;
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    (h, b)
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_layers_of_a_pdf() {
    if own_folder_with("pdf_layers_view::tests::the_layers_of_a_pdf", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, b) = open("pdf-layers", fake::with_layers(fake::file(2, None), false));
    h.until(|a| a.pdf_layers().is_some(), "the layers read");
    h.frame(Vec::new());
    let button = h.painted.iter().find(|(t, _)| t == "Layers").map(|(_, r)| *r).expect("the Layers button");
    assert!(h.app.now_keys(&h.ctx).contains(&"hint-pdf-layers"), "Ctrl + L not in the Keys list");

    // The button opens the panel: titles, the layers with their boxes.
    h.click(button.center());
    h.frame(Vec::new());
    assert!(h.app.pdf.layers_panel);
    for name in ["Base", "È o", "Group", "Print", "Notes", "All on", "All off"] {
        assert!(h.visible(name), "{name} not in the panel");
    }
    // "Base" off: the pages drawn again without it.
    let base = h.painted.iter().find(|(t, _)| t == "Base").map(|(_, r)| *r).unwrap();
    h.click(base.center());
    h.frame(Vec::new());
    assert_eq!(h.app.pdf.docs[&b].hidden(), Some(vec![0, 1, 2]));
    h.until(|a| a.pdf.docs[&b].pages.get(&0).is_some_and(|d| d.picture.is_some()), "page 1 drawn again");
    // Read again (the PDF shown another time): as chosen.
    let ctx = h.ctx.clone();
    let known = Ok(Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample())));
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), known });
    assert_eq!(h.app.pdf.docs[&b].hidden(), Some(vec![0, 1, 2]), "the choice forgotten");

    // Ctrl+L closes it, and opens it again.
    h.key_with(Key::L, Modifiers::COMMAND);
    assert!(!h.app.pdf.layers_panel);
    h.key_with(Key::L, Modifiers::COMMAND);
    assert!(h.app.pdf.layers_panel);
    assert_eq!(h.app.viewing, Some(1));
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_older_engine_and_a_pdf_without_layers() {
    if own_folder_with("pdf_layers_view::tests::an_older_engine_and_a_pdf_without_layers", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, _) = open("pdf-layers-old", fake::with_layers(fake::file(2, None), true));
    h.until(|a| a.pdf_layers().is_some(), "the layers seen");
    h.key_with(Key::L, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.visible(&h.app.i18n.t(crate::pdf_layers::OLD)), "the older engine not said");

    let (mut h, _) = open("pdf-no-layers", fake::file(2, None));
    h.key_with(Key::L, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_layers().is_none() && !h.app.pdf.layers_panel);
    assert!(!h.painted.iter().any(|(t, _)| t == "Layers"), "a Layers button on a PDF without layers");
    assert!(!h.app.now_keys(&h.ctx).contains(&"hint-pdf-layers"));
}
