//! The list of the results of Ctrl+F in the viewer of a PDF (PDF37), the whole app without a screen
//! with the stand-in engine: shown with the box, its rows with the results, each row with its sentence and page, a click
//! that shows its result, the row of the result shown following Enter, gone with the box.

use eframe::egui::{self, Key, Modifiers};

use super::ROWS;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::i18n::I18n;
use crate::pdf::fake;
use crate::pdf_find::Said;

fn rows() -> Vec<(usize, egui::Rect)> {
    ROWS.with(|r| r.borrow().clone())
}

/// Every result of the search has its piece of sentence.
fn all_read(a: &crate::App) -> bool {
    let (hits, _) = a.pdf.find.results();
    !hits.is_empty() && hits.iter().all(|(p, h)| a.pdf.find.list.get(*p, h.first).is_some())
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_list_of_the_results() {
    if own_folder_with("pdf_find_list_view::tests::the_list_of_the_results", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-find-list", &["a.png", "c.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(5, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = I18n::new("en");
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_open().as_deref() == Some(b.as_str()), "the PDF shown");

    // The box open, nothing found yet: the list, with no rows.
    h.key_with(Key::F, Modifiers::COMMAND);
    ROWS.with(|r| r.borrow_mut().clear());
    h.keep_painted = true;
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && rows().is_empty() && h.visible("Results"), "no list, or rows before anything was found");

    // Across the hyphen that breaks it at the end of the line, on each of the 5 pages.
    h.frame(vec![egui::Event::Text("international".into())]);
    h.until(|a| a.pdf.find.said() == Said::Count { n: 1, total: 5, searching: false }, "the five found");
    h.until(all_read, "the sentences of the rows read");
    h.frame(Vec::new());
    assert_eq!(rows().iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2, 3, 4], "a row for each result");
    let (hits, _) = h.app.pdf.find.results();
    let s = h.app.pdf.find.list.get(hits[2].0, hits[2].1.first).unwrap().clone();
    assert_eq!((s.before.as_str(), s.found.as_str(), s.after.as_str()), ("Page 3 of a fake ", "international", " text Second line, café"));
    for page in 1..=5 {
        assert!(h.painted.iter().any(|(t, _)| *t == format!("p. {page}")), "the number of page {page}");
    }
    let sentences = h.painted.iter().filter(|(t, _)| t.contains("international text Second line")).count();
    assert_eq!(sentences, 5, "the sentence of each row: {:?}", h.painted);
    // The rows on the right of the viewer, beside the pages, one under the other.
    let r = rows();
    assert!(r.iter().all(|(_, rect)| rect.left() > h.size.x / 2.0), "{r:?}");
    assert!(r.windows(2).all(|w| w[0].1.bottom() <= w[1].1.top() + 0.5), "{r:?}");

    // A click on the fourth row: its result shown, on page 4, the keyboard back in the box.
    h.click(r[3].1.center());
    h.frame(Vec::new());
    assert_eq!(h.app.pdf.find.said(), Said::Count { n: 4, total: 5, searching: false }, "the row clicked not shown");
    assert!(h.app.pdf.places.get(&b).is_some_and(|p| p.page >= 2), "the result of page 4 not brought into view");
    assert!(h.ctx.memory(|m| m.has_focus(crate::pdf_find_view::field_id())), "the keyboard not back in the box");
    h.key(Key::Enter);
    assert_eq!(h.app.pdf.find.said(), Said::Count { n: 5, total: 5, searching: false }, "Enter after the click");
    assert_eq!(h.app.pdf.find.results().1, Some(4));

    // Esc: the box and its list gone; the viewer stays.
    h.key(Key::Escape);
    ROWS.with(|r| r.borrow_mut().clear());
    h.frame(Vec::new());
    assert!(!h.app.pdf_find_open() && rows().is_empty() && h.app.viewing == Some(1), "the list stayed, or the viewer closed");
}
