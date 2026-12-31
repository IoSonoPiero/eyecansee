//! The layers panel of a PDF (PDF38), the whole app without a screen with the stand-in engine: a
//! PDF with layers has the Layers button and Ctrl+L, its panel turns a layer off and the pages are
//! drawn again without it; an engine before 1.3 is said; a PDF without layers shows nothing new.

use eframe::egui::{Key, Modifiers};

use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::i18n::I18n;
use crate::pdf::fake;

/// The PDF at `b` as the viewer has it now: what the engine's answers about it come from (D3).
fn from(h: &Harness, b: &str) -> std::sync::Weak<crate::pdf::Doc> {
    std::sync::Arc::downgrade(&h.app.pdf.docs[b].doc)
}

/// The viewer on `b.pdf` with these bytes.
fn open(name: &str, bytes: Vec<u8>) -> (Harness, String) {
    let dir = folder(name, &["a.png", "c.png"]);
    std::fs::write(dir.join("b.pdf"), bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = I18n::new("en");
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf.docs.get(&b).is_some_and(|o| o.layers_asked), "the PDF shown, its layers asked");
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
    let ctrl_l = |h: &Harness| h.app.list_rows("hint-pdf-view").iter().any(|(k, w)| k == "Ctrl + L" && w == "layers");
    assert!(ctrl_l(&h), "Ctrl + L not in the PDF's keys");
    assert!(!h.app.now_keys(&h.ctx).iter().any(|k| k.contains("layers")), "the layers in «Now»");

    // The button opens the panel: titles, the layers with their boxes.
    h.click(button.center());
    h.frame(Vec::new());
    assert!(h.app.pdf.layers_panel);
    for name in ["Base", "È o", "Group", "Print", "Notes", "All on", "All off"] {
        assert!(h.visible(name), "{name} not in the panel");
    }
    // "Base" off: the pages drawn again without it; those drawn and the strip's thumbnails stay on
    // screen in every frame until the new ones come (P70: no flash, as the CAD drawings).
    let drawn = |a: &crate::App| {
        let o = &a.pdf.docs[&b];
        o.pages.values().any(|d| d.picture.is_some()) && o.strip.thumbs.values().any(|t| t.picture.is_some())
    };
    h.until(drawn, "the pages and their thumbnails drawn");
    h.frame(Vec::new());
    let pictures = |h: &Harness| h.shapes.iter().filter(|s| matches!(s, eframe::egui::Shape::Mesh(m) if m.texture_id != eframe::egui::TextureId::default() && m.vertices.len() == 4)).count();
    let before = pictures(&h);
    let base = h.painted.iter().find(|(t, _)| t == "Base").map(|(_, r)| *r).unwrap();
    let press = |pressed| eframe::egui::Event::PointerButton { pos: base.center(), button: eframe::egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(vec![eframe::egui::Event::PointerMoved(base.center())]);
    h.frame(vec![press(true)]);
    for events in [vec![press(false)], Vec::new(), Vec::new()] {
        h.frame(events);
        assert!(pictures(&h) >= before, "{} pictures on screen, {before} before: a page or a thumbnail let go before the new one came", pictures(&h));
    }
    assert_eq!(h.app.pdf.docs[&b].hidden(), Some(vec![0, 1, 2]));
    h.until(|a| a.pdf.docs[&b].pages.get(&0).is_some_and(|d| d.picture.is_some()), "page 1 drawn again");
    // A strip's thumbnail drawn with the file's layers, come late: not kept (PDF36 with PDF38).
    let ctx = h.ctx.clone();
    h.app.pdf.docs.get_mut(&b).unwrap().strip.thumbs.clear();
    let image = Ok(eframe::egui::ColorImage::new([2, 2], vec![eframe::egui::Color32::RED; 4]));
    h.app.on_pdf(&ctx, crate::pdf::Got::Thumb { path: b.clone(), from: from(&h, &b), page: 0, hidden: None, image });
    assert!(!h.app.pdf.docs[&b].strip.thumbs.contains_key(&0), "a thumbnail with the file's layers kept");
    // Read again (the PDF shown another time): as chosen.
    let known = Ok(Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample())));
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), from: from(&h, &b), known });
    assert_eq!(h.app.pdf.docs[&b].hidden(), Some(vec![0, 1, 2]), "the choice forgotten");
    // V15.1 (audit 15/12): another file put in its place, as many layers with other names: its
    // own layers, not the names and the choice of the one before; nor the choice on another
    // server or phone with a PDF at the same path.
    let mut other = crate::pdf_layers::sample();
    other.rows[0].name = "Another file's layer".into();
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), from: from(&h, &b), known: Ok(Some(crate::pdf_layers::Known::Some(other.clone()))) });
    assert_eq!(h.app.pdf.docs[&b].layers, Some(crate::pdf_layers::Known::Some(other)), "the layers of the file before");
    let here = std::mem::replace(&mut h.app.base, "sftp://made-up-server".into());
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), from: from(&h, &b), known: Ok(Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample()))) });
    assert_eq!(h.app.pdf.docs[&b].layers, Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample())), "the choice made in another place");
    h.app.base = here;
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), from: from(&h, &b), known: Ok(Some(crate::pdf_layers::Known::Some(crate::pdf_layers::sample()))) });
    assert_eq!(h.app.pdf.docs[&b].hidden(), Some(vec![0, 1, 2]), "the choice forgotten after another file");

    // Ctrl+L closes it, and opens it again.
    h.key_with(Key::L, Modifiers::COMMAND);
    assert!(!h.app.pdf.layers_panel);
    h.key_with(Key::L, Modifiers::COMMAND);
    assert!(h.app.pdf.layers_panel);
    assert_eq!(h.app.viewing, Some(1));

    // One panel at the right at a time: the search's results hide it, it comes back after.
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && !h.app.pdf_layers_shown() && !h.visible("All on"));
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!h.app.pdf_find_open() && h.visible("All on"), "the layers not back after the search");
    // Ctrl+L with the search open: the search closed, the layers shown.
    h.key_with(Key::F, Modifiers::COMMAND);
    h.key_with(Key::L, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(!h.app.pdf_find_open() && h.visible("All on"));
    // The View menu's entry, as the button.
    h.app.layers_clicked();
    assert!(!h.app.pdf_layers_shown());

    // N09.1 (audit 30/12): with the panel closed a frame does not copy the layers.
    let mut many = crate::pdf_layers::sample();
    many.rows[0].name = "n".repeat(1 << 20);
    h.app.pdf.docs.get_mut(&b).unwrap().layers = Some(crate::pdf_layers::Known::Some(many));
    let mut asked = 0;
    let ctx = h.ctx.clone();
    ctx.run_ui(eframe::egui::RawInput::default(), |ui| asked = crate::test_alloc::peak_and_asked(|| h.app.pdf_layers_panel(ui)).2).textures_delta.clear();
    assert!(asked < 1 << 20, "{asked} bytes asked for a panel that is closed");
}

/// S15.5 (audit 15/12, choice B of Piero): a file whose layers kept the engine past its time (a
/// PDF made on purpose can, 20 s each time) does not have them asked again while EyeCanSee stays
/// open: its pages are shown without the Layers button, as when they cannot be read.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn layers_past_their_time_not_asked_again() {
    if own_folder_with("pdf_layers_view::tests::layers_past_their_time_not_asked_again", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, b) = open("pdf-layers-slow", fake::with_layers(fake::file(2, None), false));
    h.until(|a| a.pdf_layers().is_some(), "the layers read");
    // The engine past its time on them (made up: the stand-in answers at once).
    let ctx = h.ctx.clone();
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), from: from(&h, &b), known: Err("pdf-error-timeout\u{1}20".into()) });
    assert!(h.app.pdf_layers().is_none());
    // The PDF read again (shown another time): its layers not asked.
    h.app.pdf.docs.get_mut(&b).unwrap().layers_asked = false;
    let asked = || crate::loader::LAYERS_ASKED.load(std::sync::atomic::Ordering::SeqCst);
    let before = asked();
    h.until(|a| a.pdf.docs[&b].layers_asked, "the layers' turn");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert_eq!(asked(), before, "asked again");
    assert!(h.app.pdf_layers().is_none(), "asked again");
    // Another error, not a time past: asked again as before.
    let (mut h, b) = open("pdf-layers-error", fake::with_layers(fake::file(2, None), false));
    h.until(|a| a.pdf_layers().is_some(), "the layers read");
    let ctx = h.ctx.clone();
    h.app.on_pdf(&ctx, crate::pdf::Got::Layers { path: b.clone(), from: from(&h, &b), known: Err("pdf-error-read\u{1}made up".into()) });
    h.app.pdf.docs.get_mut(&b).unwrap().layers_asked = false;
    h.until(|a| a.pdf_layers().is_some(), "the layers asked again after another error");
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
    assert!(!h.app.list_rows("hint-pdf-view").iter().any(|(k, _)| k == "Ctrl + L"), "Ctrl + L on a PDF without layers");
}
