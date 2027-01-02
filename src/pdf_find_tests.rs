//! The search of Ctrl+F without the interface (#425): blocks of pages from the page shown round to
//! it, the count as it grows, the next and the previous result round the ends, the answers of a
//! query typed before left out, the stops (no pages, an error, an engine before 1.2), a document
//! without text; and with the stand-in engine, case and accents aside and a word broken at the end
//! of a line found whole.

use super::*;
use crate::pdf_text::{FoundBlock, FoundPage};

/// The size of every page of the tests, in points.
fn size(_: u32) -> Option<[f32; 2]> {
    Some([300.0, 400.0])
}

/// A result of one character on `page`, at character `first`.
fn hit(first: u32) -> Hit {
    Hit { first, count: 1, boxes: vec![[first as f32, 10.0, first as f32 + 5.0, 20.0]] }
}

/// The engine's answer to `ask` over a document of `total` pages, at most `most` pages looked
/// through, with `hits(page)` results on each and characters on all.
fn answer(ask: &TextAsk, total: u32, most: u32, hits: impl Fn(u32) -> u32) -> Result<TextAnswer, String> {
    let TextAsk::Find { first, count, .. } = ask else { panic!("{ask:?}") };
    let pages = (*first..(first + count.min(&most)).min(total)).map(|page| FoundPage { page, chars: 100, hits: (0..hits(page)).map(hit).collect() }).collect();
    Ok(TextAnswer::Found(Some(FoundBlock { pages, total })))
}

/// The search done as the engine answers, each block asked once; the blocks asked.
fn run(f: &mut Find, total: u32, most: u32, hits: impl Fn(u32) -> u32 + Copy) -> Vec<(u32, u32)> {
    let mut asked = Vec::new();
    while let Some(ask) = f.ask() {
        let TextAsk::Find { first, count, .. } = &ask else { unreachable!() };
        asked.push((*first, *count));
        assert!(f.got(&ask, &answer(&ask, total, most, hits), size), "{ask:?} not taken");
        assert!(asked.len() < 1000, "the search does not end");
    }
    asked
}

fn found(f: &Find) -> Vec<(u32, u32)> {
    f.search.as_ref().map(|s| s.hits.iter().map(|(p, h)| (*p, h.first)).collect()).unwrap_or_default()
}

/// From the page shown to the end in blocks of `BLOCK` (shorter when the engine stops), then from
/// the first page back to it; the first result shown is the first from the page shown, and stays
/// the one shown as the results of the pages before come in front of it.
#[test]
fn blocks_from_the_page_shown_round_to_it() {
    let mut f = Find::default();
    f.open_on("a.pdf", 100);
    f.typed("x", 70);
    assert_eq!(f.said(), Said::Searching { page: 71, pages: 100 });
    // Pages 10 and 80 have a result each, page 90 two.
    let hits = |p: u32| match p {
        10 | 80 => 1,
        90 => 2,
        _ => 0,
    };
    let asked = run(&mut f, 100, 25, hits);
    assert_eq!(asked, [(70, 30), (95, 5), (0, 40), (25, 40), (50, 20)], "blocks of at most 25 pages answered");
    assert_eq!(found(&f), [(10, 0), (80, 0), (90, 0), (90, 1)], "in the order of the document");
    assert_eq!(f.said(), Said::Count { n: 2, total: 4, searching: false }, "page 80's still shown");
    assert_eq!(f.take_show(), Some((80, [0.0, 10.0, 5.0, 20.0])), "brought into view, once");
    assert_eq!(f.take_show(), None);

    f.step(1);
    f.step(1);
    assert_eq!(f.said(), Said::Count { n: 4, total: 4, searching: false });
    f.step(1);
    assert_eq!(f.said(), Said::Count { n: 1, total: 4, searching: false }, "after the last, the first");
    f.step(-1);
    assert_eq!(f.said(), Said::Count { n: 4, total: 4, searching: false }, "before the first, the last");
    assert_eq!(f.take_show().map(|s| s.0), Some(90));
    assert_eq!(f.hits_on(90).map(|(h, shown)| (h.first, shown)).collect::<Vec<_>>(), [(0, false), (1, true)]);
    assert_eq!(f.hits_on(50).count(), 0);
}

/// How much of the document the search has looked through, for the line under the field: it grows
/// with each block, past the last page and round from the first one too, and is no more once the
/// search is done, with nothing typed, or in a document without text.
#[test]
fn the_progress_of_the_search() {
    let mut f = Find::default();
    f.open_on("a.pdf", 100);
    assert_eq!(f.progress(), None, "nothing typed");
    f.typed("x", 70);
    let mut seen = vec![f.progress().unwrap()];
    while let Some(ask) = f.ask() {
        assert!(f.got(&ask, &answer(&ask, 100, 25, |_| 0), size));
        seen.extend(f.progress());
    }
    assert_eq!(seen, [0.0, 0.25, 0.3, 0.55, 0.8], "from page 71 to the end, then from the first page");
    assert_eq!((f.progress(), f.said()), (None, Said::NoResults), "done");
    f.typed("y", 0);
    assert_eq!(f.progress(), Some(0.0));
    f.old_engine();
    assert_eq!(f.progress(), None, "no text");
}

/// The count grows as the blocks come; from the first page, one round only; only results before
/// the page shown: the first of the document.
#[test]
fn the_count_grows() {
    let mut f = Find::default();
    f.open_on("a.pdf", 200);
    f.typed("x", 0);
    let first = f.ask().unwrap();
    assert_eq!(first, TextAsk::Find { first: 0, count: BLOCK, query: "x".into() });
    f.got(&first, &answer(&first, 200, 200, |_| 1), size);
    assert_eq!(f.said(), Said::Count { n: 1, total: BLOCK as usize, searching: true });
    let rest = run(&mut f, 200, 200, |_| 1);
    assert_eq!(rest.len(), 4, "{rest:?}");
    assert_eq!(f.said(), Said::Count { n: 1, total: 200, searching: false });

    let mut g = Find::default();
    g.open_on("a.pdf", 50);
    g.typed("x", 30);
    run(&mut g, 50, 50, |p| u32::from(p == 3));
    assert_eq!(g.said(), Said::Count { n: 1, total: 1, searching: false });
    assert_eq!(g.take_show().map(|s| s.0), Some(3), "round to the first page");
}

/// A query typed again starts again: the block of the one before, answered late, is left out; so
/// is one of another PDF's search (the same `Find` follows the PDF shown). Spaces alone, nothing
/// to look for.
#[test]
fn an_answer_of_a_query_typed_before_left_out() {
    let mut f = Find::default();
    f.open_on("a.pdf", 10);
    f.typed("ca", 0);
    let before = f.ask().unwrap();
    f.typed("caf", 0);
    assert!(!f.got(&before, &answer(&before, 10, 10, |_| 3), size), "taken");
    assert_eq!(f.said(), Said::Searching { page: 1, pages: 10 });
    assert_eq!(f.ask(), Some(TextAsk::Find { first: 0, count: 10, query: "caf".into() }));
    f.typed("   ", 0);
    assert_eq!((f.said(), f.ask()), (Said::Nothing, None));
    f.open_on("b.pdf", 3);
    assert_eq!(f.said(), Said::Nothing, "another PDF: a new search");
    let long = "é".repeat(600);
    f.typed(&long, 0);
    let Some(TextAsk::Find { query, .. }) = f.ask() else { panic!() };
    assert_eq!(query.len(), crate::pdf_text::MAX_QUERY, "cut to what the engine takes");
}

/// A block of no pages, an error and an engine before 1.2 each stop the search, never asked
/// again; nothing found then is not "no text", but an engine before 1.2 and a document whose
/// pages have no characters are. A search the engine stopped says so, not "No results" nor a
/// count as if done (PV.2, audit 8/12), with what it found before.
#[test]
fn the_search_stops() {
    let start = || {
        let mut f = Find::default();
        f.open_on("a.pdf", 10);
        f.typed("x", 0);
        let ask = f.ask().unwrap();
        (f, ask)
    };
    let (mut f, ask) = start();
    f.got(&ask, &Ok(TextAnswer::Found(Some(FoundBlock { pages: vec![], total: 10 }))), size);
    assert_eq!((f.ask(), f.said()), (None, Said::Stopped { n: 0, total: 0 }), "no pages");
    let (mut f, ask) = start();
    f.got(&ask, &Err("engine gone".into()), size);
    assert_eq!((f.ask(), f.said()), (None, Said::Stopped { n: 0, total: 0 }), "an error");
    // A result in the first block, an error in the second: stopped, the result kept.
    let mut f = Find::default();
    f.open_on("a.pdf", 100);
    f.typed("x", 0);
    let ask = f.ask().unwrap();
    f.got(&ask, &answer(&ask, 100, 100, |p| u32::from(p == 3)), size);
    assert_eq!(f.said(), Said::Count { n: 1, total: 1, searching: true });
    let ask = f.ask().unwrap();
    f.got(&ask, &Err("engine gone".into()), size);
    assert_eq!((f.ask(), f.said()), (None, Said::Stopped { n: 1, total: 1 }), "stopped halfway");
    f.step(1);
    assert_eq!(f.take_show().map(|(p, _)| p), Some(3), "its result still gone to");
    let (mut f, ask) = start();
    f.got(&ask, &Ok(TextAnswer::Found(None)), size);
    assert_eq!((f.ask(), f.said()), (None, Said::OldEngine), "an engine before 1.2, not a scan (PM.1)");
    let (mut f, _) = start();
    f.old_engine();
    assert_eq!((f.ask(), f.said()), (None, Said::OldEngine), "known before asking");
    assert!(!f.searching());

    let (mut f, ask) = start();
    let none = FoundBlock { pages: (0..10).map(|page| FoundPage { page, chars: 0, hits: vec![] }).collect(), total: 10 };
    f.got(&ask, &Ok(TextAnswer::Found(Some(none))), size);
    assert_eq!(f.said(), Said::NoText, "a scan: no page with characters");
    f.typed("y", 0);
    assert_eq!(f.said(), Said::NoText, "still, for another query");
    let (mut f, ask) = start();
    let mixed = FoundBlock { pages: (0..10).map(|page| FoundPage { page, chars: u32::from(page == 4), hits: vec![] }).collect(), total: 10 };
    f.got(&ask, &Ok(TextAnswer::Found(Some(mixed))), size);
    assert_eq!(f.said(), Said::NoResults, "some text: no results");
    f.step(1);
    assert_eq!(f.take_show(), None, "nothing to go to");
}

/// PV.9 (audit 8/12): a block with a page the search did not ask (before the first asked, past the
/// last, the largest number, or out of order) is a wrong answer: the search stops there, as after
/// an error, without its results. Before, the largest page overflowed counting the next block, a
/// page past those asked after the round counted its results twice, and pages out of order broke
/// the order of the results.
#[test]
fn a_block_with_pages_not_asked_stops_the_search() {
    // The first block of a search from page 70 of 100, looked through: page 80 has a result.
    let started = || {
        let mut f = Find::default();
        f.open_on("a.pdf", 100);
        f.typed("x", 70);
        let ask = f.ask().unwrap();
        f.got(&ask, &answer(&ask, 100, 100, |p| u32::from(p == 80)), size);
        assert_eq!(f.said(), Said::Count { n: 1, total: 1, searching: true });
        f
    };
    let block = |pages: &[u32]| Ok(TextAnswer::Found(Some(FoundBlock { pages: pages.iter().map(|&page| FoundPage { page, chars: 100, hits: vec![hit(0)] }).collect(), total: 100 })));
    let wrong: [&[u32]; 4] = [&[0, u32::MAX], &[0, 1, 80], &[39, 40], &[5, 3]];
    for pages in wrong {
        let mut f = started();
        let ask = f.ask().unwrap();
        assert_eq!(ask, TextAsk::Find { first: 0, count: 40, query: "x".into() }, "round from the first page");
        assert!(f.got(&ask, &block(pages), size));
        assert_eq!((f.ask(), f.said()), (None, Said::Stopped { n: 1, total: 1 }), "{pages:?}: stopped, its results left out");
        assert_eq!(found(&f), [(80, 0)]);
    }
    // A page before the first asked, in the first block.
    let mut f = Find::default();
    f.open_on("a.pdf", 100);
    f.typed("x", 70);
    let ask = f.ask().unwrap();
    assert!(f.got(&ask, &block(&[10, 70]), size));
    assert_eq!((f.ask(), f.said(), found(&f)), (None, Said::Stopped { n: 0, total: 0 }, vec![]));
    // The pages asked, fewer than asked: taken.
    let mut f = started();
    let ask = f.ask().unwrap();
    assert!(f.got(&ask, &block(&[0, 1, 2]), size));
    assert_eq!(f.said(), Said::Count { n: 4, total: 4, searching: true });
}

/// With the stand-in engine (the engine's `FIND_FLAGS`): «CAFE» finds «café» on each page, the
/// word broken by a hyphen at the end of a line is found whole, its boxes on two lines; a word
/// that is not there, nothing.
#[test]
fn case_accents_and_a_broken_word_with_the_stand_in() {
    let dir = crate::test_folders::Scratch::new("ecs-pdf-find");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, crate::pdf::fake::file(5, None)).unwrap();
    let search = |q: &str| {
        let mut f = Find::default();
        f.open_on("a.pdf", 5);
        f.typed(q, 0);
        let mut blocks = 0;
        while let Some(ask) = f.ask() {
            assert!(f.got(&ask, &crate::pdf::fake::text(&pdf, &ask).map_err(|e| e.0), size), "{q:?}: the answer to {ask:?} not taken");
            blocks += 1;
            assert!(blocks < 1000, "{q:?}: the search does not end");
        }
        assert_eq!(blocks, 3, "the stand-in looks through two pages at a time");
        f
    };
    let f = search("CAFE");
    assert_eq!(f.said(), Said::Count { n: 1, total: 5, searching: false });
    let f = search("international");
    let hits: Vec<_> = f.hits_on(2).collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0.boxes.len(), 2, "on two lines");
    assert_eq!(search("fake international text second").said(), Said::Count { n: 1, total: 5, searching: false }, "a line end as a space");
    assert_eq!(search("nowhere").said(), Said::NoResults);
}

/// A box PDFium puts wholly off the page (a CJK character of `chrome-print.pdf` at y −199) is not
/// painted nor brought into view; one partly on the page is.
#[test]
fn boxes_off_the_page_left_out() {
    let mut f = Find::default();
    f.open_on("a.pdf", 1);
    f.typed("x", 0);
    let ask = f.ask().unwrap();
    let hits = vec![Hit { first: 0, count: 2, boxes: vec![[10.0, -199.0, 20.0, -183.0], [1400.0, 50.0, 1420.0, 66.0], [290.0, 50.0, 310.0, 66.0]] }];
    let block = FoundBlock { pages: vec![FoundPage { page: 0, chars: 5, hits }], total: 1 };
    f.got(&ask, &Ok(TextAnswer::Found(Some(block))), size);
    assert_eq!(f.hits_on(0).map(|(h, _)| h.boxes.clone()).collect::<Vec<_>>(), [vec![[290.0, 50.0, 310.0, 66.0]]]);
    assert_eq!(f.take_show(), Some((0, [290.0, 50.0, 310.0, 66.0])));
}

/// A result whose boxes are all off its page is counted, and Enter on it brings the top of its
/// page into view (PV.6, audit 8/12: the count changed, the view stayed still).
#[test]
fn a_result_without_boxes_brings_its_page() {
    let mut f = Find::default();
    f.open_on("a.pdf", 10);
    f.typed("x", 0);
    let ask = f.ask().unwrap();
    let off = Hit { first: 0, count: 1, boxes: vec![[10.0, -199.0, 20.0, -183.0]] };
    let pages = [FoundPage { page: 2, chars: 5, hits: vec![hit(4)] }, FoundPage { page: 6, chars: 5, hits: vec![off] }];
    let block = FoundBlock { pages: (0..10).map(|p| pages.iter().find(|x| x.page == p).cloned().unwrap_or(FoundPage { page: p, chars: 5, hits: vec![] })).collect(), total: 10 };
    f.got(&ask, &Ok(TextAnswer::Found(Some(block))), size);
    assert_eq!(f.said(), Said::Count { n: 1, total: 2, searching: false });
    assert_eq!(f.take_show().map(|(p, _)| p), Some(2));
    f.step(1);
    assert_eq!(f.said(), Said::Count { n: 2, total: 2, searching: false });
    assert_eq!(f.take_show(), Some((6, [0.0; 4])), "the top of its page");
}

/// P72 (PDF37): the list of results fills from the top, each row with its sentence: none before
/// the pages above it are looked through (the search goes round from the page shown), none before
/// the row above it, so that the rows shown never change nor move.
#[test]
fn the_list_fills_from_the_top() {
    let t = crate::pdf_text::PageText { copy: true, size: [300.0, 400.0], chars: (0..5).map(|i| crate::pdf_text::TextChar { code: 'x' as u32, flags: 0, rect: [i as f32 * 10.0, 0.0, i as f32 * 10.0 + 10.0, 16.0] }).collect() };
    let mut f = Find::default();
    f.open_on("a.pdf", 100);
    f.typed("x", 70);
    let hits = |p: u32| u32::from(matches!(p, 10 | 80 | 90));
    // The first block, from the page shown: pages 0 to 69 not looked through yet.
    let ask = f.ask().unwrap();
    assert!(f.got(&ask, &answer(&ask, 100, 25, hits), size));
    f.chars_read(80, Some(&t));
    f.chars_read(90, Some(&t));
    assert_eq!(f.list_ready(), 0, "rows shown before the pages above them were looked through");
    run(&mut f, 100, 25, hits);
    assert_eq!(found(&f), [(10, 0), (80, 0), (90, 0)]);
    assert_eq!(f.list_ready(), 0, "a row shown before the one above it has its sentence");
    assert_eq!(f.take_follow(), None, "the row of the result shown followed before it is in the list");
    f.chars_read(10, Some(&t));
    assert_eq!(f.list_ready(), 3);
    assert_eq!(f.take_follow(), Some(1), "the row of the result shown, page 81, not followed once in the list");
    assert_eq!(f.take_follow(), None, "followed twice");
    // N09.2 (audit 30/12): the rows ready are not gone through again in every frame: with their
    // sentences taken away behind its back they are still ready, and their pages not asked.
    f.list = Default::default();
    assert_eq!(f.list_ready(), 3, "the rows ready looked at again");
    assert_eq!(f.list_wanted(0..3), Vec::<u32>::new(), "the pages of the rows ready looked for again");
    // Another search starts from none.
    f.typed("xy", 0);
    assert_eq!(f.list_ready(), 0);
    // A page the engine could not read: its row with the page number only, not waited for.
    let mut g = Find::default();
    g.open_on("a.pdf", 100);
    g.typed("x", 0);
    run(&mut g, 100, 100, hits);
    g.chars_read(10, None);
    g.chars_read(80, Some(&t));
    assert_eq!(g.list_ready(), 2);
}

/// R23.2: with very many results the list reads the sentences of the rows in sight and of some after them,
/// not of them all; scrolled down it goes on from there, and the row of a result far down that Enter goes to
/// still comes into it.
#[test]
fn the_list_reads_ahead_only_so_far() {
    let t = crate::pdf_text::PageText { copy: true, size: [300.0, 400.0], chars: vec![crate::pdf_text::TextChar { code: 'x' as u32, flags: 0, rect: [0.0, 0.0, 10.0, 16.0] }; 100] };
    let mut f = Find::default();
    f.open_on("a.pdf", 1000);
    f.typed("x", 0);
    run(&mut f, 1000, 100, |_| 50);
    assert_eq!(f.results().0.len(), 50_000);
    assert_eq!(f.take_follow(), None);
    // The passes of the interface with the rows `sight` on screen, until nothing more is asked: the pages read.
    let passes = |f: &mut Find, sight: std::ops::Range<usize>| {
        let mut read = 0;
        loop {
            let pages = f.list_wanted(f.list_ask(sight.clone()));
            if pages.is_empty() {
                return read;
            }
            read += pages.len();
            pages.into_iter().for_each(|p| f.chars_read(p, Some(&t)));
        }
    };
    let (read, held) = crate::test_alloc::peak(|| passes(&mut f, 0..40));
    println!("40 rows in sight of 50000: {read} pages read of 1000, {held} bytes at most");
    assert!((340..=450).contains(&f.list_ready()) && read < 10, "{} rows ready, {read} pages read", f.list_ready());
    assert!(f.list_waiting(), "nothing more to come");
    // The first result, shown from the start, is followed; then the rows after the last in sight.
    assert_eq!(f.take_follow(), Some(0));
    let end = f.list_ready();
    passes(&mut f, end - 39..end + 1);
    assert!((end + 300..end + 450).contains(&f.list_ready()), "scrolled to the end: {}", f.list_ready());
    // Shift+Enter a few times from the first: a result of page 990.
    f.choose(49_540);
    f.step(1);
    passes(&mut f, 0..40);
    assert_eq!(f.take_follow(), Some(49_541), "its row never comes");
}

/// P.1 (audit 15/12): the results kept have a ceiling on the whole document (`MAX_FOUND`, here
/// smaller), not only on a page: a PDF made on purpose, thousands of pages of the same letter, no
/// longer fills the memory. Past it the search stops with the results up to there, in the order of
/// the document (those of the block past it cut where the ceiling is), says so, and is not asked
/// again; the result shown stays the same. Reaching the ceiling just so does not stop it.
#[test]
fn the_results_kept_have_a_ceiling_on_the_whole_document() {
    // From page 90 of 100, ten results a page, at most 250: pages 90 to 99, then round from the
    // first page, a block of 400 results of which 150 are kept (pages 0 to 14).
    let mut f = Find { most: Some(250), ..Find::default() };
    f.open_on("a.pdf", 100);
    f.typed("x", 90);
    let asked = run(&mut f, 100, 100, |_| 10);
    assert_eq!(asked, [(90, 10), (0, 40)], "asked again once stopped");
    let kept = found(&f);
    assert_eq!(kept.len(), 250);
    assert_eq!((kept[0], kept[149], kept[150], kept[249]), ((0, 0), (14, 9), (90, 0), (99, 9)), "not the first ones of the document");
    assert_eq!(f.said(), Said::TooMany { n: 151, total: 250 }, "page 91's first result still shown");
    assert!(!f.searching());
    f.step(1);
    assert_eq!(f.said(), Said::TooMany { n: 152, total: 250 }, "its results still gone to");

    // 400 results in the first block of a search from the first page, at most 400: not stopped
    // there; the next block, past the ceiling, stops it.
    let mut f = Find { most: Some(400), ..Find::default() };
    f.open_on("a.pdf", 100);
    f.typed("x", 0);
    let asked = run(&mut f, 100, 100, |_| 10);
    assert_eq!(asked, [(0, 40), (40, 40)]);
    assert_eq!((found(&f).len(), f.said()), (400, Said::TooMany { n: 1, total: 400 }));
    // Past the ceiling on pages without results: done as always.
    let mut f = Find { most: Some(400), ..Find::default() };
    f.open_on("a.pdf", 100);
    f.typed("x", 0);
    run(&mut f, 100, 100, |p| if p < 40 { 10 } else { 0 });
    assert_eq!(f.said(), Said::Count { n: 1, total: 400, searching: false });
}
