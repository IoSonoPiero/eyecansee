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

    // P72 (Piero, 8/12): its edge dragged far to the left, the list at most a third of the
    // viewer; the window narrowed to 675 points with the strip, narrower still, the pages seen.
    let edge = |r: &[(usize, egui::Rect)]| r[0].1.left() - 8.0;
    let drag = |h: &mut Harness, from: f32, to: f32| {
        let at = |x| egui::pos2(x, 300.0);
        let press = |pressed, x| egui::Event::PointerButton { pos: at(x), button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.frame(vec![egui::Event::PointerMoved(at(from))]);
        h.frame(vec![press(true, from)]);
        for x in [from - 50.0, to] {
            h.frame(vec![egui::Event::PointerMoved(at(x))]);
        }
        h.frame(vec![press(false, to)]);
        h.frame(Vec::new());
    };
    drag(&mut h, edge(&rows()), 40.0);
    let wide = h.size.x - edge(&rows());
    assert!(wide > super::WIDTH + 50.0 && wide <= h.size.x / 3.0 + 1.0, "the list {wide} points wide in a window of {}", h.size.x);
    h.size.x = 675.0;
    crate::pdf_strip_view::ROWS.with(|r| r.borrow_mut().clear());
    h.frame(Vec::new());
    h.frame(Vec::new());
    let strip = crate::pdf_strip_view::ROWS.with(|r| r.borrow().iter().map(|(_, r, _)| r.right()).fold(0.0, f32::max));
    let left = edge(&rows());
    assert!(strip > 0.0 && h.size.x - left <= 675.0 / 3.0 + 1.0, "the strip ends at {strip}, the list from {left}");
    assert!(left - strip > 200.0, "no room for the pages: the strip ends at {strip}, the list from {left}");

    // Esc: the box and its list gone; the viewer stays.
    h.key(Key::Escape);
    ROWS.with(|r| r.borrow_mut().clear());
    h.frame(Vec::new());
    assert!(!h.app.pdf_find_open() && rows().is_empty() && h.app.viewing == Some(1), "the list stayed, or the viewer closed");
}
