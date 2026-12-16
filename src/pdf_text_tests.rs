//! The text of a page without the engine: a page of characters as `fake::chars` writes them.

use super::*;

/// "ab cd" on a line, "inter-" broken, "national" on the next, ten points a character.
fn page() -> PageText {
    let mut chars = Vec::new();
    let mut push = |code: u32, flags: u8, x: f32, y: f32| {
        let w = if flags & GENERATED != 0 { 0.0 } else { 10.0 };
        chars.push(TextChar { code, flags, rect: [x, y, x + w, y + 16.0] });
    };
    for (i, c) in "ab cd".chars().enumerate() {
        push(c as u32, 0, 10.0 * i as f32, 0.0);
    }
    push(13, GENERATED, 50.0, 0.0);
    push(10, GENERATED, 50.0, 0.0);
    for (i, c) in "inter".chars().enumerate() {
        push(c as u32, 0, 10.0 * i as f32, 20.0);
    }
    push(2, HYPHEN, 50.0, 20.0);
    for (i, c) in "national".chars().enumerate() {
        push(c as u32, 0, 10.0 * i as f32, 40.0);
    }
    PageText { copy: true, size: [100.0, 60.0], chars }
}

#[test]
fn the_character_under_a_point_and_the_nearest() {
    let p = page();
    assert_eq!(p.char_at([12.0, 5.0]), Some(1));
    assert_eq!(p.char_at([95.0, 5.0]), None);
    // Past the end of the first line: its last letter, not one of the line below.
    assert_eq!(p.nearest([95.0, 5.0]), Some(4));
    assert_eq!(p.nearest([5.0, 55.0]), Some(13));
    assert_eq!(PageText::default().nearest([1.0, 1.0]), None);
}

#[test]
fn a_word_broken_at_the_end_of_a_line_is_whole() {
    let p = page();
    assert_eq!(p.word_at(0), 0..2);
    assert_eq!(p.word_at(2), 2..3, "a space alone");
    let broken = p.word_at(8);
    assert_eq!(p.text(broken.clone()), "international");
    assert_eq!(p.word_at(15), broken);
}

#[test]
fn text_to_copy_and_its_boxes() {
    let p = page();
    assert_eq!(p.text(0..p.chars.len()), "ab cd\ninternational");
    assert_eq!(p.text(3..9), "cd\nin");
    assert_eq!(p.text(40..90), "", "past the end");
    // One box for each line, the broken word on two.
    assert_eq!(p.boxes(0..p.chars.len()), vec![[0.0, 0.0, 50.0, 16.0], [0.0, 20.0, 60.0, 36.0], [0.0, 40.0, 80.0, 56.0]]);
}

#[test]
fn screen_and_page() {
    let rect = [100.0, 50.0, 300.0, 110.0];
    assert_eq!(to_page([150.0, 80.0], rect, [100.0, 60.0]), [25.0, 30.0]);
    assert_eq!(to_screen([25.0, 30.0, 50.0, 60.0], rect, [100.0, 60.0]), [150.0, 80.0, 200.0, 110.0]);
}

#[test]
fn a_query_too_long_is_cut_at_a_character() {
    let q = "è".repeat(600);
    assert_eq!(query(&q).len(), 1024);
    assert_eq!(query("abc"), "abc");
}

#[test]
fn requests_one_at_a_time() {
    let mut t = Texts::default();
    t.ask(TextAsk::Find { first: 0, count: 50, query: "x".into() });
    t.want_chars(&[3, 4]);
    t.want_chars(&[3]);
    assert_eq!(t.next(), Some(TextAsk::Chars(3)), "the pages on screen first");
    assert_eq!(t.next(), None, "one at a time");
    let page = page();
    t.arrived(&TextAsk::Chars(3), &TextAnswer::Chars(Some(page.clone())), &[3]);
    assert_eq!(t.copy, Some(true));
    t.want_chars(&[3]);
    assert_eq!(t.next(), Some(TextAsk::Chars(4)));
    // Not answered: not asked again by itself while on screen; once it has left the screen and
    // come back, asked again (PV.4, audit 8/12).
    t.not_answered(&TextAsk::Chars(4));
    t.want_chars(&[4]);
    assert!(matches!(t.next(), Some(TextAsk::Find { .. })));
    t.asking = None;
    t.want_chars(&[9]);
    assert_eq!(t.next(), Some(TextAsk::Chars(9)), "page 4 gone from the screen");
    t.asking = None;
    t.want_chars(&[4]);
    assert_eq!(t.next(), Some(TextAsk::Chars(4)), "back on screen: asked again");
    t.asking = None;
    // An engine before 1.2: nothing more asked.
    t.arrived(&TextAsk::Find { first: 0, count: 50, query: "x".into() }, &TextAnswer::Found(None), &[]);
    assert!(t.old_engine);
    t.want_chars(&[5]);
    assert_eq!(t.next(), None);
}

#[test]
fn the_pages_on_screen_are_kept() {
    let mut t = Texts::default();
    let shown: Vec<u32> = (0..30).collect();
    for p in 0..30 {
        t.arrived(&TextAsk::Chars(p), &TextAnswer::Chars(Some(page())), &shown);
    }
    assert_eq!(t.pages.len(), 30, "all on screen, all kept");
    for p in 30..40 {
        t.arrived(&TextAsk::Chars(p), &TextAnswer::Chars(Some(page())), &[35]);
    }
    assert_eq!(t.pages.len(), KEPT_PAGES);
    assert!(t.pages.contains_key(&35) && !t.pages.contains_key(&0));
}

/// A page of `n` characters.
fn page_of(n: usize) -> PageText {
    PageText { copy: true, size: [600.0, 800.0], chars: vec![TextChar { code: 'a' as u32, flags: 0, rect: [0.0, 0.0, 1.0, 1.0] }; n] }
}

/// The characters kept have a ceiling, all pages together, those on screen too. The pages nearest
/// the first on screen stay; one on screen let go is not asked again while the screen shows the
/// same pages (the engine would work for ever).
#[test]
fn the_characters_kept_have_a_ceiling_also_on_screen() {
    let mut t = Texts::keeping(10_000);
    let shown: Vec<u32> = (0..100).collect();
    for p in 0..100 {
        t.want_chars(&shown);
        let ask = t.next().expect("a page on screen asked");
        assert_eq!(ask, TextAsk::Chars(p), "nearest first, none asked again");
        t.arrived(&ask, &TextAnswer::Chars(Some(page_of(1000))), &shown);
        let held: usize = t.pages.values().map(|p| p.chars.len()).sum();
        assert!(held <= 10_000, "{held} characters kept after page {p}");
    }
    let mut kept: Vec<u32> = t.pages.keys().copied().collect();
    kept.sort_unstable();
    assert_eq!(kept, (0..10).collect::<Vec<_>>(), "the nearest to the first on screen");
    t.want_chars(&shown);
    assert_eq!(t.next(), None, "the pages let go are not asked again");
    // Off the screen, the furthest go first, as past `KEPT_PAGES`.
    let mut t = Texts::keeping(10_000);
    for p in 0..10 {
        t.arrived(&TextAsk::Chars(p), &TextAnswer::Chars(Some(page_of(1000))), &[]);
    }
    t.arrived(&TextAsk::Chars(20), &TextAnswer::Chars(Some(page_of(1000))), &[20]);
    assert!(t.pages.contains_key(&20) && !t.pages.contains_key(&0) && t.pages.len() == 10);
    assert!(!t.failed.contains(&0), "a page off the screen is asked again once on screen");
}

/// `chrome-print.pdf` (7/12): PDFium gives "日" a box above the page and some Arabic letters boxes
/// far to its right; joined to the letters after them they painted a column over half the page.
#[test]
fn boxes_off_the_page_or_far_from_the_one_before_are_apart() {
    let c = |code: char, rect: [f32; 4]| TextChar { code: code as u32, flags: 0, rect };
    let chars = vec![
        c('日', [35.4, -199.7, 73.6, -150.7]),
        c('本', [62.7, 285.4, 76.7, 298.9]),
        c('語', [76.7, 285.4, 90.7, 299.4]),
        c('ل', [1583.5, -14.5, 1594.4, 30.3]),
        // The same line, a word further on; then a letter of the line below without PDFium's line end.
        c('中', [104.7, 285.4, 118.7, 299.4]),
        c('x', [62.7, 305.4, 76.7, 319.4]),
    ];
    let p = PageText { copy: true, size: [595.0, 842.0], chars };
    assert_eq!(p.boxes(0..6), vec![[62.7, 285.4, 118.7, 299.4], [62.7, 305.4, 76.7, 319.4]]);
}

/// The pages on screen let go for the ceiling, asked of the engine until none is left to ask.
/// How many were asked.
fn ask_all(t: &mut Texts, shown: &[u32]) -> usize {
    for asked in 0..=shown.len() {
        t.want_chars(shown);
        let Some(ask) = t.next() else { return asked };
        t.arrived(&ask, &TextAnswer::Chars(Some(page_of(1000))), shown);
    }
    panic!("pages asked again and again on a screen that did not change");
}

/// Z8.1 (audit 8/12): a page on screen let go for the ceiling is asked again once the screen shows
/// other pages, also when it stays on it (zoomed in on alone); on a screen that does not change,
/// the pages let go are asked once.
#[test]
fn a_page_let_go_for_the_ceiling_comes_back_when_the_screen_changes() {
    let mut t = Texts::keeping(10_000);
    let shown: Vec<u32> = (0..100).collect();
    assert_eq!(ask_all(&mut t, &shown), 100);
    assert!(!t.pages.contains_key(&50), "let go for the ceiling");
    assert_eq!(ask_all(&mut t, &[50]), 1, "zoomed in on it alone: asked again");
    assert!(t.pages.contains_key(&50));
    // Back to all the pages: those let go are asked once more, then no more.
    assert_eq!(ask_all(&mut t, &shown), 90);
    assert_eq!(ask_all(&mut t, &shown), 0);
}

/// S.3 (audit 15/12): what is looked for in a PDF never goes to the log, which logs a request the
/// engine did not answer with `{:?}` (`pdf_view::pdf_text_arrived`): only its length, as for a
/// password (#350, PRIVACY: no letters typed in a field). The query is made up for the test.
#[test]
fn the_query_is_not_in_the_log() {
    let ask = TextAsk::Find { first: 3, count: 40, query: "made-up-query".into() };
    let said = format!("{ask:?}");
    assert!(!said.contains("made-up-query"), "{said}");
    assert!(said.contains("first: 3") && said.contains("count: 40") && said.contains("13 bytes"), "{said}");
    assert_eq!(format!("{:?}", TextAsk::Chars(7)), "Chars(7)");
    assert_eq!(format!("{:?}", TextAsk::Text { from: (1, 2), to: (3, 4) }), "Text { from: (1, 2), to: (3, 4) }");
}
