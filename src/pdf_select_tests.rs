//! Selecting and copying without the interface: pages of characters made here, as the engine's
//! `chars` gives them (the fake engine has no character past the basic plane, no copying forbidden).

use super::*;
use crate::pdf_text::{GENERATED, HYPHEN, TextBlock, TextChar};

/// A page of `lines`, ten points a character, sixteen high, lines twenty points apart from the top:
/// `\u{2}` a hyphen breaking a word at the end of a line (PDFium joins the lines, no line end after
/// it), ` ` one of PDFium's spaces (generated, no box), `|` the second half of the character before.
fn page(lines: &[&str]) -> PageText {
    let mut chars = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let y = 20.0 * n as f32;
        let mut x = 0.0;
        for c in line.chars() {
            let (code, flags, w) = match c {
                ' ' => (32, GENERATED, 0.0),
                '\u{2}' => (2, HYPHEN, 10.0),
                '|' => (0, CONTINUED, 0.0),
                c => (c as u32, 0, 10.0),
            };
            // The second half has the box of the first.
            let rect = if c == '|' { chars.last().map_or([x, y, x, y + 16.0], |p: &TextChar| p.rect) } else { [x, y, x + w, y + 16.0] };
            chars.push(TextChar { code, flags, rect });
            x += if c == ' ' { 4.0 } else { w };
        }
        if n + 1 < lines.len() && !line.ends_with('\u{2}') {
            for code in [13, 10] {
                chars.push(TextChar { code, flags: GENERATED, rect: [x, y, x, y + 16.0] });
            }
        }
    }
    PageText { copy: true, size: [200.0, 100.0], chars }
}

fn texts(pages: &[PageText]) -> Texts {
    let mut t = Texts::default();
    for (i, p) in pages.iter().enumerate() {
        t.pages.insert(i as u32, Arc::new(p.clone()));
    }
    t.copy = pages.first().map(|p| p.copy);
    t
}

fn spot(page: u32, at: u32) -> Spot {
    Spot { page, at }
}

#[test]
fn from_a_point_to_another() {
    let p = page(&["Hello world", "second line"]);
    // In the first half of "e": before it; in the second half of "o": after it.
    assert_eq!(caret(&p, [12.0, 8.0]), Some(1));
    assert_eq!(caret(&p, [48.0, 8.0]), Some(5));
    // The gap between the two words is over the text; the margin far right of the line is not.
    assert!(near_text(&p, [51.0, 8.0]).is_some(), "between two words");
    assert_eq!(near_text(&p, [190.0, 8.0]), None);
    assert_eq!(near_text(&p, [5.0, 18.5]), None, "between two lines");
    let mut s = Selection::default();
    s.press(spot(0, 6));
    assert!(s.is_empty() && s.dragging, "a press alone selects nothing");
    // Dragged backwards, to the start of the line: the same as forwards.
    s.drag_to(spot(0, 0));
    assert_eq!(s.bounds(), Some((spot(0, 0), spot(0, 6))));
    s.drag_to(spot(0, 14));
    assert_eq!(s.range_on(0, p.chars.len()), Some(6..14));
    assert_eq!(s.range_on(1, 5), None);
    let t = texts(&[p]);
    assert_eq!(s.copy(&t), None, "on one page: copied at once");
    assert_eq!(s.told(), [Tell::Copied("world\ns".into())]);
    s.clear();
    assert!(s.is_empty() && s.copy(&t).is_none() && s.told().is_empty(), "nothing selected: nothing copied (the file is)");
}

#[test]
fn a_word_at_a_double_click_and_one_broken_by_a_hyphen_copied_whole() {
    let p = page(&["the inter\u{2}", "national text"]);
    let mut s = Selection::default();
    s.word(0, &p, 1);
    assert_eq!(s.bounds(), Some((spot(0, 0), spot(0, 3))));
    // "inter-" at the end of the line and "national" on the next: one word, copied without the hyphen.
    s.word(0, &p, 6);
    let t = texts(std::slice::from_ref(&p));
    s.copy(&t);
    assert_eq!(s.told(), [Tell::Copied("international".into())]);
    // Dragged over the two lines: the same.
    let mut s = Selection::default();
    s.press(spot(0, 4));
    s.drag_to(spot(0, 18));
    s.copy(&t);
    assert_eq!(s.told(), [Tell::Copied("international".into())]);
}

#[test]
fn copying_forbidden_by_the_author_is_refused() {
    let mut p = page(&["secret words"]);
    p.copy = false;
    let t = texts(&[p]);
    let mut s = Selection::default();
    s.press(spot(0, 0));
    s.drag_to(spot(0, 6));
    assert_eq!(s.copy(&t), None);
    assert_eq!(s.told(), [Tell::Denied], "no text on the clipboard");
    // Over several pages, the engine saying it only with the text.
    let mut s = Selection::default();
    let ask = s.all(2, None).unwrap();
    let block = TextBlock { copy: false, pages: vec![(0, "secret".into()), (1, "words".into())] };
    assert_eq!(s.got(&ask, &Ok(TextAnswer::Text(Some(block)))), None);
    assert!(s.told().is_empty(), "Ctrl+A alone copies nothing");
    assert_eq!(s.copy(&Texts::default()), None);
    assert_eq!(s.told(), [Tell::Denied]);
    // Known before: Ctrl+A asks nothing of the engine.
    assert_eq!(Selection::default().all(2, Some(false)), None);
}

/// The author's rule not kept (Options > PDF): the text is copied anyway, on one page and over
/// several.
#[test]
fn copying_forbidden_copied_with_the_rule_off() {
    let mut p = page(&["secret words"]);
    p.copy = false;
    let t = texts(&[p]);
    let mut s = Selection { copy_anyway: true, ..Selection::default() };
    s.press(spot(0, 0));
    s.drag_to(spot(0, 6));
    assert_eq!(s.copy(&t), None);
    assert_eq!(s.told(), [Tell::Copied("secret".into())]);
    let mut s = Selection { copy_anyway: true, ..Selection::default() };
    let ask = s.all(2, Some(false)).expect("Ctrl+A gathers the text");
    let block = TextBlock { copy: false, pages: vec![(0, "secret".into()), (1, "words".into())] };
    assert_eq!(s.got(&ask, &Ok(TextAnswer::Text(Some(block)))), None);
    assert_eq!(s.copy(&Texts::default()), None);
    assert_eq!(s.told(), [Tell::Copied("secret\nwords".into())]);
}

#[test]
fn a_character_past_the_basic_plane_is_whole() {
    // "A😀B", the 😀 given by PDFium as two halves with the same box (`astral-chars.pdf`).
    let p = page(&["A\u{1F600}|B"]);
    // The pointer in the second half of 😀's box: after both halves, never between them.
    assert_eq!(caret(&p, [18.0, 8.0]), Some(3));
    assert_eq!(caret(&p, [12.0, 8.0]), Some(1));
    let mut s = Selection::default();
    s.word(0, &p, 1);
    assert_eq!(s.bounds(), Some((spot(0, 1), spot(0, 3))), "a double click on it");
    s.copy(&texts(std::slice::from_ref(&p)));
    assert_eq!(s.told(), [Tell::Copied("\u{1F600}".into())]);
    let mut s = Selection::default();
    s.press(spot(0, 0));
    s.drag_to(caret(&p, [18.0, 8.0]).map(|at| spot(0, at)).unwrap());
    s.copy(&texts(&[p]));
    assert_eq!(s.told(), [Tell::Copied("A\u{1F600}".into())]);
}

#[test]
fn over_several_pages_the_text_is_gathered_a_block_at_a_time() {
    let t = texts(&[page(&["one"]), page(&["two"])]);
    let mut s = Selection::default();
    s.press(spot(0, 1));
    s.drag_to(spot(3, 2));
    let ask = s.copy(&t).unwrap();
    assert_eq!(ask, TextAsk::Text { from: (0, 1), to: (3, 2) });
    assert_eq!(s.copy(&t), None, "pressed again while gathering");
    assert_eq!(s.told(), [Tell::Busy(4)]);
    // The engine stopped after two pages, the gathering going on for two seconds already: the rest
    // asked from the third, "Gathering…" said.
    long_ago(&mut s);
    let block = |pages: &[(u32, &str)]| Ok(TextAnswer::Text(Some(TextBlock { copy: true, pages: pages.iter().map(|(p, t)| (*p, t.to_string())).collect() })));
    let next = s.got(&ask, &block(&[(0, "ne"), (1, "two")])).unwrap();
    assert_eq!(next, TextAsk::Text { from: (2, 0), to: (3, 2) });
    assert_eq!(s.got(&ask, &block(&[(0, "again")])), None, "an answer to a block not asked now");
    assert_eq!(s.told(), [Tell::Busy(4)]);
    // A page without text (a scan) leaves no empty line.
    assert_eq!(s.got(&next, &block(&[(2, ""), (3, "fo")])), None);
    assert_eq!(s.told(), [Tell::Gathered(4), Tell::Copied("ne\ntwo\nfo".into())]);
    assert!(!s.gathering());
    // Copied again: from what was gathered.
    assert_eq!(s.copy(&t), None);
    assert_eq!(s.told(), [Tell::Copied("ne\ntwo\nfo".into())]);
    // The selection changed while gathering: the answer is not taken.
    let ask = s.copy(&t);
    assert!(ask.is_none());
    s.told();
    s.drag_to(spot(2, 0));
    let ask = s.copy(&t).unwrap();
    s.drag_to(spot(2, 1));
    assert_eq!(s.got(&ask, &block(&[(0, "ne")])), None);
    assert!(s.told().is_empty() && !s.gathering());
}

/// The gathering under way as if it had started `NOTE_AFTER` ago.
fn long_ago(s: &mut Selection) {
    let g = s.gather.as_mut().unwrap();
    g.started = Instant::now().checked_sub(NOTE_AFTER).unwrap_or(g.started);
}

/// The gathering under way as if it had only just started, however long the test took to get here
/// (a computer under load, R2P.3): `elapsed()` of an instant still to come is zero.
fn just_started(s: &mut Selection) {
    let g = s.gather.as_mut().unwrap();
    g.started = Instant::now().checked_add(Duration::from_secs(3600)).unwrap_or(g.started);
}

/// A long document's text gathered `BLOCK` pages at a time (PV.3, audit 8/12): the pages waiting
/// to be drawn are not held up by one request of two seconds; "Gathering…" only once it has gone
/// on for two seconds, as when the engine's first answer came back short.
#[test]
fn a_long_document_is_gathered_a_few_pages_at_a_time() {
    let mut s = Selection::default();
    let ask = s.all(100, None).unwrap();
    just_started(&mut s);
    assert_eq!(ask, TextAsk::Text { from: (0, 0), to: (BLOCK - 1, u32::MAX) });
    let block = |pages: std::ops::Range<u32>| Ok(TextAnswer::Text(Some(TextBlock { copy: true, pages: pages.map(|p| (p, format!("p{p}"))).collect() })));
    let next = s.got(&ask, &block(0..BLOCK)).unwrap();
    assert_eq!(next, TextAsk::Text { from: (BLOCK, 0), to: (2 * BLOCK - 1, u32::MAX) });
    assert!(s.told().is_empty(), "a short gathering says nothing");
    // The engine stopped sooner: the next block from the page after.
    let next2 = s.got(&next, &block(BLOCK..BLOCK + 3)).unwrap();
    assert_eq!(next2, TextAsk::Text { from: (BLOCK + 3, 0), to: (BLOCK + 3 + BLOCK - 1, u32::MAX) });
    long_ago(&mut s);
    let last = s.got(&next2, &block(BLOCK + 3..2 * BLOCK + 3)).unwrap();
    assert_eq!(last, TextAsk::Text { from: (2 * BLOCK + 3, 0), to: (99, u32::MAX) }, "the last block up to the end");
    assert_eq!(s.told(), [Tell::Busy(100)]);
    assert_eq!(s.got(&last, &block(2 * BLOCK + 3..100)), None);
    assert_eq!(s.told(), [Tell::Gathered(100)]);
    // A selection ending inside a page: the last block ends there.
    let mut s = Selection::default();
    s.press(spot(0, 3));
    s.drag_to(spot(50, 7));
    let ask = s.copy(&Texts::default()).unwrap();
    assert_eq!(ask, TextAsk::Text { from: (0, 3), to: (BLOCK - 1, u32::MAX) });
    assert_eq!(s.got(&ask, &block(0..BLOCK)), Some(TextAsk::Text { from: (BLOCK, 0), to: (50, 7) }));
}

/// The text gathered has a ceiling, all pages together. Past it, the pages are taken as pages
/// without text, and what was gathered is copied, saying up to which page (PDFTAG, D556).
#[test]
fn the_text_gathered_has_a_ceiling() {
    let mut s = Selection { most_gathered: Some(10), ..Selection::default() };
    s.press(spot(0, 0));
    s.drag_to(spot(50, 2));
    let ask = s.copy(&Texts::default()).unwrap();
    s.told();
    let block = Ok(TextAnswer::Text(Some(TextBlock { copy: true, pages: vec![(0, "abcd".into()), (1, "efgh".into()), (2, "ijkl".into())] })));
    assert_eq!(s.got(&ask, &block), None, "nothing more asked");
    assert_eq!(s.told(), [Tell::CopiedTo("abcd\nefgh".into(), 2)]);
    assert!(!s.gathering());
    // Copied again from what was gathered: the same said.
    assert_eq!(s.copy(&Texts::default()), None);
    assert_eq!(s.told(), [Tell::CopiedTo("abcd\nefgh".into(), 2)]);
}

/// The text asked for a gathering taken away (Esc, a click, a new selection) leaves the queue, so
/// it does not keep the engine busy for nothing (PV.3); the block a gathering waits for stays.
#[test]
fn a_gathering_taken_away_leaves_the_queue() {
    let mut t = Texts::default();
    let mut s = Selection::default();
    let ask = s.all(100, None).unwrap();
    t.ask(TextAsk::Chars(3));
    t.ask(ask.clone());
    t.drop_text(s.asked());
    assert_eq!(Vec::from(t.queue.clone()), [TextAsk::Chars(3), ask.clone()], "still wanted");
    s.clear();
    t.drop_text(s.asked());
    assert_eq!(Vec::from(t.queue.clone()), [TextAsk::Chars(3)]);
    // A new selection: the old block goes, the new one stays.
    let old = s.all(100, None).unwrap();
    t.ask(old);
    s.press(spot(1, 0));
    s.drag_to(spot(60, 0));
    let new = s.copy(&t).unwrap();
    t.ask(new.clone());
    t.drop_text(s.asked());
    assert_eq!(Vec::from(t.queue.clone()), [TextAsk::Chars(3), new]);
}

#[test]
fn select_all_and_a_document_without_text() {
    let mut s = Selection::default();
    let ask = s.all(3, None).unwrap();
    assert_eq!(ask, TextAsk::Text { from: (0, 0), to: (2, u32::MAX) });
    assert_eq!(s.range_on(1, 40), Some(0..40), "every page whole");
    assert_eq!(s.range_on(2, 7), Some(0..7));
    let none = Ok(TextAnswer::Text(Some(TextBlock { copy: true, pages: vec![(0, String::new()), (1, " \n".into()), (2, String::new())] })));
    assert_eq!(s.got(&ask, &none), None);
    assert_eq!(s.told(), [Tell::NoText]);
    assert!(s.is_empty(), "nothing selected in a scan");
    // An engine before 1.2 (or without PDFium): said apart, not as a scan (PM.1, audit 8/12).
    let ask = s.all(3, None).unwrap();
    s.got(&ask, &Ok(TextAnswer::Text(None)));
    assert_eq!(s.told(), [Tell::OldEngine]);
    // An error, or no page in the answer: the gathering ends, never asked again.
    let ask = s.all(3, None).unwrap();
    assert_eq!(s.got(&ask, &Err("broken".into())), None);
    assert!(!s.gathering());
    assert!(s.told().is_empty(), "Ctrl+A alone: nothing to say");
    // Ctrl+C over several pages, the engine not answering: said (PV.4, audit 8/12).
    let mut c = Selection::default();
    c.press(spot(0, 0));
    c.drag_to(spot(2, 1));
    let ask = c.copy(&Texts::default()).unwrap();
    assert_eq!(c.got(&ask, &Err("timeout".into())), None);
    assert_eq!(c.told(), [Tell::NotCopied]);
    assert!(!c.gathering() && !c.is_empty(), "the selection stays, to copy again");
    let ask = s.all(3, None).unwrap();
    assert_eq!(s.got(&ask, &Ok(TextAnswer::Text(Some(TextBlock { copy: true, pages: Vec::new() })))), None);
    assert!(!s.gathering() && s.told() == [Tell::NoText]);
    // Without text for certain: an engine without it, or every page read empty; a first page
    // without text (a cover) is not enough.
    let mut t = Texts::default();
    assert!(!without_text(&t, 1), "nothing read yet");
    t.pages.insert(0, Arc::new(PageText::default()));
    assert!(without_text(&t, 1));
    assert!(!without_text(&t, 420), "a cover");
    t.pages.insert(1, Arc::new(page(&["a"])));
    assert!(!without_text(&t, 2));
    assert!(without_text(&Texts { old_engine: true, ..Texts::default() }, 420));
}

#[test]
fn the_page_under_the_pointer_and_past_it() {
    let p = page(&["Hello world"]);
    let pages: Pages = HashMap::from([(0, Arc::new(p.clone())), (1, Arc::new(p))]);
    // Drawn at twice their size, one under the other.
    let on_screen = [(0, [100.0, 0.0, 500.0, 200.0]), (1, [100.0, 210.0, 500.0, 410.0])];
    assert_eq!(press_spot(&on_screen, &pages, [125.0, 10.0]), Some(spot(0, 1)));
    assert_eq!(press_spot(&on_screen, &pages, [125.0, 100.0]), None, "under the text: the page moves");
    assert_eq!(word_spot(&on_screen, &pages, [125.0, 220.0]), Some((1, 1)));
    // Dragged into the gap between the pages and past the bottom of the view.
    assert_eq!(drag_spot(&on_screen, &pages, [99.0, 205.0]).map(|s| s.page), Some(0));
    assert_eq!(drag_spot(&on_screen, &pages, [600.0, 900.0]), Some(spot(1, 11)));
}
