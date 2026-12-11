//! The list of results without the interface (PDF37): the piece of sentence around a match, cut at
//! a word and on one line, the match whole across a line end and a hyphen, cut to a panel's width
//! from the left; which pages are asked for the rows in sight.

use super::*;
use crate::pdf_text::{GENERATED, HYPHEN, TextChar};

/// A page of the characters of `lines`, a line each, with PDFium's line ends between them; a line
/// ending in `-` has the hyphen that breaks a word, with no line end after it (as PDFium joins
/// the two lines).
fn page(lines: &[&str]) -> PageText {
    let mut chars = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let y = row as f32 * 20.0;
        let broken = line.ends_with('-');
        let line = line.strip_suffix('-').unwrap_or(line);
        for (i, c) in line.chars().enumerate() {
            let (code, flags) = if c == ' ' { (32, GENERATED) } else { (c as u32, 0) };
            chars.push(TextChar { code, flags, rect: [i as f32 * 10.0, y, i as f32 * 10.0 + 10.0, y + 16.0] });
        }
        if broken {
            chars.push(TextChar { code: 2, flags: HYPHEN, rect: [0.0; 4] });
        } else if row + 1 < lines.len() {
            for code in [13, 10] {
                chars.push(TextChar { code, flags: GENERATED, rect: [0.0; 4] });
            }
        }
    }
    PageText { copy: true, size: [600.0, 800.0], chars }
}

/// Where `word` starts in the characters of `t`.
fn at(t: &PageText, word: &str) -> usize {
    let codes: Vec<u32> = word.chars().map(|c| c as u32).collect();
    t.chars.windows(codes.len()).position(|w| w.iter().map(|c| c.code).eq(codes.iter().copied())).expect(word)
}

#[test]
fn the_sentence_around_a_match() {
    let t = page(&["The cat sat on the mat."]);
    let s = snippet(&t, at(&t, "sat"), 3);
    assert_eq!(s, Snippet { before: "The cat ".into(), found: "sat".into(), after: " on the mat.".into() });
    // At the start and at the end of the page: nothing cut, nothing before or after.
    let s = snippet(&t, 0, 3);
    assert_eq!((s.before.as_str(), s.found.as_str()), ("", "The"));
    let s = snippet(&t, at(&t, "mat"), 4);
    assert_eq!((s.found.as_str(), s.after.as_str()), ("mat.", ""));
}

#[test]
fn line_ends_are_spaces_and_a_broken_word_is_whole() {
    let t = page(&["first line", "second inter-", "national line"]);
    let s = snippet(&t, at(&t, "second"), 6);
    assert_eq!((s.before.as_str(), s.after.as_str()), ("first line ", " international line"));
    // The match across the hyphen at the end of the line: whole, without the hyphen.
    let from = at(&t, "inter");
    let to = at(&t, "national") + "national".len();
    assert_eq!(snippet(&t, from, to - from).found, "international");
}

#[test]
fn a_long_sentence_is_cut_at_a_word() {
    let words: Vec<String> = (0..60).map(|i| format!("w{i:02}")).collect();
    let t = page(&[&words.join(" ")]);
    // "20" of "w20": `BEFORE` characters before it start inside "w10".
    let s = snippet(&t, at(&t, "w20") + 1, 2);
    assert!(s.before.starts_with(CUT), "{s:?}");
    // From the start of the next word, and not more than `BEFORE` characters.
    let body = s.before.strip_prefix(CUT).unwrap();
    assert!(body.starts_with("w11 ") && body.ends_with(" w19 w") && body.len() <= BEFORE, "{s:?}");
    assert!(s.after.ends_with(CUT) && s.after.chars().count() <= AFTER + 1, "{s:?}");
    assert_eq!(s.found, "20");
}

#[test]
fn what_is_before_the_match_is_cut_from_the_left_to_fit() {
    let before = "…one two three ";
    assert_eq!(fit_before(before, |_| true), before);
    assert_eq!(fit_before(before, |s| s.chars().count() <= 11), "…two three ");
    assert_eq!(fit_before(before, |s| s.chars().count() <= 9), "…three ");
    assert_eq!(fit_before(before, |s| s.chars().count() <= 6), CUT, "not even the last word");
    assert_eq!(fit_before(before, |_| false), "");
    assert_eq!(fit_before("one two ", |s| s.chars().count() <= 6), "…two ");
}

#[test]
fn the_pages_of_the_rows_in_sight_are_asked_once() {
    let hit = |first: u32| Hit { first, count: 1, boxes: Vec::new() };
    let (a, b, c) = (hit(1), hit(5), hit(2));
    let mut s = Snippets::default();
    let rows = [(3, &a), (3, &b), (7, &c)];
    assert_eq!(s.wanted(rows.iter().copied()), [3, 7]);
    assert!(s.wanted(rows.iter().copied()).is_empty(), "asked again");
    // Read: the sentences of all the results of the page.
    let t = page(&["abcdefgh"]);
    s.page_read(3, &t, [&a, &b].into_iter());
    assert_eq!(s.get(3, 5).map(|s| s.found.as_str()), Some("f"));
    assert!(s.get(7, 2).is_none());
    s.failed(7);
    assert!(s.is_failed(7));
    // A new search starts from nothing.
    let mut s = Snippets::default();
    s.failed(7);
    assert_eq!(s.wanted(rows.iter().copied()), [3], "a page that failed asked");
}

/// P72 (Piero, 8/12): a panel on the right is dragged at most to a third of the viewer, and never
/// under egui's least width; the narrower the window, the narrower it may be.
#[test]
fn a_panel_at_most_a_third_of_the_viewer() {
    assert_eq!(panel_most(2400.0), 800.0);
    assert_eq!(panel_most(600.0), 200.0);
    assert_eq!(panel_most(150.0), PANEL_LEAST);
    assert!(panel_most(1200.0) < panel_most(2400.0));
}
