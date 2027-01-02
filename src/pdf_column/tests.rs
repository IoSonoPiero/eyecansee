use super::*;

const A4: [f32; 2] = [595.0, 842.0];
const A4_WIDE: [f32; 2] = [842.0, 595.0];
const A5: [f32; 2] = [420.0, 595.0];
const A3: [f32; 2] = [842.0, 1191.0];
/// The viewer of the tests: 1280 × 800 without the scroll bar.
const WINDOW: [f32; 2] = [1280.0 - BAR, 800.0];

fn column(sizes: &[[f32; 2]]) -> Column {
    Column::new(sizes.to_vec(), vec![false; sizes.len()])
}

fn frame(c: &Column) -> Frame<'_> {
    Frame { column: c, window: WINDOW, max_zoom: 2000 }
}

/// The page shown after each Page Down from the start, until it stops moving.
fn pages_down(c: &Column, zoom: Option<f32>) -> Vec<usize> {
    let f = frame(c);
    let mut p = Place { zoom, ..Place::default() };
    let mut seen = vec![p.shown(&p.layout(&f), WINDOW[1])];
    for _ in 0..=c.pages() {
        p.go(&f, Move::Page(1));
        seen.push(p.shown(&p.layout(&f), WINDOW[1]));
    }
    seen
}

/// Page Down shows 1, 2, … N, one at a time, then stays on the last (choices 1, 4, 5): pages as
/// wide as the window, pages shorter than the window, pages of mixed sizes, a last page shorter
/// than the window.
#[test]
fn page_down_goes_through_every_page_once() {
    let all = |n: usize| (0..n).chain([n - 1, n - 1]).collect::<Vec<_>>();
    assert_eq!(pages_down(&column(&[A4; 5]), None), all(5), "A4 at the zoom it opens at");
    assert_eq!(pages_down(&column(&[A4; 10]), Some(0.2)), all(10), "pages shorter than the window");
    assert_eq!(pages_down(&column(&[A4, A4_WIDE, A5, A3, A4, A5]), None), all(6), "mixed sizes");
    assert_eq!(pages_down(&column(&[A4, A4, A4, [595.0, 200.0]]), None), all(4), "a short last page");
}

/// PDFALTO (2/1): a PDF just opened stands where Home and the wheel bring it, the strip above its
/// first page in sight; and with the page shown taken out, the last one left is shown from its start,
/// not what is past the end of the pages.
#[test]
fn opened_at_the_start_and_the_last_page_taken_out() {
    for zoom in [None, Some(0.2), Some(4.0)] {
        let (six, five) = (column(&[A4; 6]), column(&[A4; 5]));
        let (before, after) = (frame(&six), frame(&five));
        let mut p = Place { zoom, ..Place::default() };
        assert_eq!(p.top(&p.layout(&before)), 0.0, "{zoom:?}");
        p.go(&before, Move::Last);
        p.seen = p.shown(&p.layout(&before), WINDOW[1]);
        assert_eq!((p.seen, p.lost(6)), (5, None));
        let gone = p.lost(5).expect("the page shown is no longer there");
        p = p.within(5);
        p.go(&after, gone);
        let l = p.layout(&after);
        assert_eq!(p.shown(&l, WINDOW[1]), 4, "{zoom:?}");
        assert_eq!(p.top(&l), l.start_of(4).min(l.max_top(WINDOW[1])), "{zoom:?}");
    }
}

/// Page Up comes back the same way; the status bar's arrows are Page Down and Page Up; past the
/// first page the start of the column.
#[test]
fn page_up_comes_back() {
    for (sizes, zoom) in [(vec![A4; 6], None), (vec![A4; 6], Some(0.2)), (vec![A4, A4_WIDE, A5, A3, A4, [595.0, 200.0]], None)] {
        let c = column(&sizes);
        let f = frame(&c);
        let mut p = Place { zoom, ..Place::default() };
        p.go(&f, Move::Last);
        let mut seen = vec![p.shown(&p.layout(&f), WINDOW[1])];
        for _ in 0..7 {
            p.go(&f, Move::Page(-1));
            seen.push(p.shown(&p.layout(&f), WINDOW[1]));
        }
        assert_eq!(seen, [5, 4, 3, 2, 1, 0, 0, 0], "{sizes:?} at {zoom:?}");
        assert_eq!(p.top(&p.layout(&f)), 0.0);
    }
}

/// The start of a page: its top in sight under the thin strip; Page Down from the middle of a
/// page goes to the start of the next one.
#[test]
fn page_down_shows_the_start_of_the_page() {
    let c = column(&[A4; 4]);
    let f = frame(&c);
    let mut p = Place::default();
    p.go(&f, Move::Arrow(1));
    p.go(&f, Move::Page(1));
    let l = p.layout(&f);
    assert_eq!(p.top(&l), l.tops[1] - GAP);
    assert_eq!((p.page, p.aim), (0, Some(1)), "the top in the strip under page 1, page 2 shown");
}

/// Home and End: the first and the last page (choice 6); past the end the wheel and Page Down
/// stop at the bottom of the last page (choice 1).
#[test]
fn home_end_and_the_end_of_the_column() {
    let c = column(&[A4; 3]);
    let f = frame(&c);
    let mut p = Place::default();
    p.go(&f, Move::Last);
    let l = p.layout(&f);
    assert_eq!((p.shown(&l, 800.0), p.top(&l)), (2, l.tops[2] - GAP));
    p.go(&f, Move::Page(1));
    assert_eq!(p.top(&l), l.max_top(800.0), "Page Down on the last page: its bottom");
    p.go(&f, Move::By([0.0, 5000.0]));
    assert_eq!(p.top(&l), l.max_top(800.0), "the wheel stops at the end");
    assert_eq!(p.shown(&l, 800.0), 2);
    p.go(&f, Move::First);
    assert_eq!((p.shown(&l, 800.0), p.top(&l)), (0, 0.0));
    p.go(&f, Move::By([0.0, -50.0]));
    assert_eq!(p.top(&l), 0.0, "nothing above the first page");
}

/// Up and Down scroll a tenth of the window (choice 7); the page shown is again the one that takes
/// most of the window, once scrolled away from the one gone to.
#[test]
fn the_arrows_scroll_a_little() {
    let c = column(&[A4; 3]);
    let f = frame(&c);
    let mut p = Place::default();
    p.go(&f, Move::Page(1));
    let l = p.layout(&f);
    let top = p.top(&l);
    p.go(&f, Move::Arrow(1));
    assert!((p.top(&l) - (top + 80.0)).abs() < 1e-3);
    assert_eq!(p.aim, None);
    p.go(&f, Move::Arrow(-1));
    p.go(&f, Move::Arrow(-1));
    assert!((p.top(&l) - (top - 80.0)).abs() < 1e-3);
    assert_eq!(p.shown(&l, 800.0), 1, "most of the window is still page 2");
}

/// The zoom a PDF opens at: a whole page in the window, larger than its real size too, up to 400% (PDFZOOM);
/// the middle sides of the pages, so that a fold-out does not shrink the others.
#[test]
fn the_zoom_it_opens_at() {
    let c = column(&[A4; 3]);
    // On a wide screen, on its side and upright: no side of the page past the window, one of them at its edges.
    for page in [A4, A4_WIDE] {
        let window = [2560.0, 1300.0];
        let c = column(&[page; 3]);
        let l = c.layout(c.start(window));
        let left = [0, 1].map(|side| window[side] - l.sizes[0][side] - 2.0 * GAP);
        assert!(c.start(window) > 1.0 && left.iter().all(|v| *v > -1e-2) && left.iter().any(|v| *v < 1e-2), "{page:?}: {left:?}");
    }
    assert_eq!(column(&[[30.0, 20.0]]).start(WINDOW), MOST_START, "a page as small as a stamp");
    let narrow = c.start([600.0, 800.0]);
    assert!((narrow - (600.0 - 2.0 * GAP) / (595.0 * REAL)).abs() < 1e-5);
    let l = c.layout(narrow);
    assert!((l.sizes[0][0] + 2.0 * GAP - 600.0).abs() < 1e-3, "the page as wide as the window");
    let fold = column(&[A4, A4, [1684.0, 595.0], A4]);
    assert_eq!(fold.start([600.0, 800.0]), narrow);
    let b = c.bounds([600.0, 800.0], 2000);
    assert_eq!((b.fit, b.actual, b.low, b.max), (narrow, 1.0, LEAST, 20.0));
}

/// The point of the PDF under the pointer stays there with Ctrl and the wheel and the pinch; the
/// keys zoom around the middle; 0 goes back to the zoom it opens at, 1 to 100% (choice 12); −
/// stops there on the way down.
#[test]
fn the_zoom_keeps_the_point_under_the_pointer() {
    let c = column(&[A4; 5]);
    let f = Frame { column: &c, window: [600.0, 800.0], max_zoom: 2000 };
    let mut p = Place::default();
    p.go(&f, Move::Page(2));
    p.go(&f, Move::Arrow(1));
    let pointer = [400.0, 300.0];
    let under = |p: &Place| {
        let l = p.layout(&f);
        let (page, into) = l.at(p.top(&l) + pointer[1]);
        let across = (p.left(&l, 600.0) + pointer[0] - l.width(600.0) / 2.0) / l.scale;
        (page, into / l.scale, across)
    };
    let before = under(&p);
    assert!(p.zoom_by(&f, Zooming { wheel: 2.0, pointer: Some(pointer), ..Zooming::default() }));
    let after = under(&p);
    assert_eq!(before.0, after.0);
    assert!((before.1 - after.1).abs() < 0.01 && (before.2 - after.2).abs() < 0.01, "{before:?} {after:?}");
    let start = c.start(f.window);
    assert!((p.zoom.unwrap() - start * 1.69).abs() < 1e-4);
    assert!(p.zoom_by(&f, Zooming { pinch: 0.5, pointer: Some(pointer), ..Zooming::default() }));
    assert_eq!(p.zoom, None, "the pinch stops at the zoom it opens at");
    assert!(p.zoom_by(&f, Zooming { actual: true, ..Zooming::default() }));
    assert_eq!(p.zoom, Some(1.0));
    assert!(p.zoom_by(&f, Zooming { zoom_out: true, ..Zooming::default() }));
    assert_eq!(p.zoom, None, "− stops at the zoom it opens at");
    assert!(p.zoom_by(&f, Zooming { zoom_out: true, ..Zooming::default() }));
    assert!((p.zoom.unwrap() - start / 1.5).abs() < 1e-5, "then goes on below");
    assert!(p.zoom_by(&f, Zooming { start: true, ..Zooming::default() }));
    assert_eq!(p.zoom, None);
    assert!(!p.zoom_by(&f, Zooming::default()), "nothing asked");
    assert!(p.zoom_by(&f, Zooming { ask: Some(Ask::To(50.0)), ..Zooming::default() }));
    assert_eq!(p.zoom, Some(20.0), "the status bar's zoom within the Options' largest");
}

/// 1 is 100% and 0 the whole page from any zoom, at the first press, also where the whole page is larger than
/// 100% (PDFZOOM): 1 from a zoom above it stopped at the whole page.
#[test]
fn one_is_the_real_size_and_zero_the_whole_page() {
    for (c, larger) in [(column(&[A4_WIDE; 2]), true), (column(&[A3; 2]), false)] {
        let f = Frame { column: &c, window: if larger { [2560.0, 1300.0] } else { [1280.0, 800.0] }, max_zoom: 2000 };
        assert_eq!(c.start(f.window) > 1.0, larger);
        for from in [None, Some(0.3), Some(6.0)] {
            let mut p = Place { zoom: from, ..Place::default() };
            p.zoom_by(&f, Zooming { actual: true, ..Zooming::default() });
            assert_eq!(p.zoom, Some(1.0), "1 from {from:?}");
            p.zoom = from;
            p.zoom_by(&f, Zooming { start: true, ..Zooming::default() });
            assert_eq!(p.zoom, None, "0 from {from:?}");
        }
    }
}

/// Zoomed past the window's width a page moves sideways (the wheel with Shift, the touchpad,
/// dragging, the bar at the bottom), never past its edges; narrower, it stays in the middle.
#[test]
fn sideways_within_the_column() {
    let c = column(&[A4; 2]);
    let f = frame(&c);
    let mut p = Place { zoom: Some(4.0), ..Place::default() };
    let l = p.layout(&f);
    let room = l.width(WINDOW[0]) - WINDOW[0];
    assert!(room > 0.0);
    assert_eq!(p.left(&l, WINDOW[0]), room / 2.0, "in the middle");
    p.go(&f, Move::By([-1.0e6, 0.0]));
    assert_eq!(p.left(&l, WINDOW[0]), 0.0);
    p.go(&f, Move::Left(1.0e6));
    assert_eq!(p.left(&l, WINDOW[0]), room);
    let mut q = Place::default();
    q.go(&f, Move::By([300.0, 0.0]));
    assert_eq!(q.left(&q.layout(&f), WINDOW[0]), 0.0, "narrower than the window: nothing to move");
}

/// Ties go to the first page; a page drawn after its size was guessed takes its true shape.
#[test]
fn most_shown_and_guessed_sizes() {
    let c = column(&[A4; 4]);
    let l = c.layout(0.2);
    assert_eq!(l.most_shown(0.0, 800.0), 0);
    assert_eq!(l.visible(0.0, 800.0), 0..4);
    assert_eq!(l.visible(l.tops[1] + 10.0, 50.0), 1..2);
    let mut g = Column::new(vec![A4, A4], vec![false, true]);
    assert!(!g.drawn(0, [100, 100]), "a size the engine gave is kept");
    assert!(g.drawn(1, [200, 100]));
    assert_eq!(g.sizes[1], [595.0, 297.5]);
    assert!(!g.drawn(1, [100, 200]), "once");
    assert_eq!(Column::new(Vec::new(), Vec::new()).pages(), 1);
}

/// Back on a PDF: the place within its pages.
#[test]
fn a_place_within_the_pages() {
    let p = Place { zoom: Some(2.0), page: 7, into: 30.0, seen: 7, x: 4.0, aim: Some(7) };
    assert_eq!(p.within(10), p);
    assert_eq!(p.within(5), Place { zoom: Some(2.0), ..Place::default() });
}

/// The side a page is drawn at: rounded up to 256 pixels, the screen's density in, at most 8192.
#[test]
fn the_side_a_page_is_drawn_at() {
    assert_eq!(side(A4, REAL, 1.0), 1280);
    assert_eq!(side(A4, REAL, 2.0), 2304);
    assert_eq!(side(A4, 0.01, 1.0), 256);
    assert_eq!(side(A4, 100.0, 2.0), MOST);
    assert_eq!(need(MOST, true), MOST);
    assert_eq!(need(MOST, false), crate::pdf::PAGE_SIDE);
}

/// The pages asked: those on screen first, the one shown first, then one before and two after; a
/// page is asked again only larger, on screen, once the zoom has stopped, never in a loop for the
/// side asked (the engine's pages come at most 8192 pixels, the stand-in's 80).
#[test]
fn which_page_to_ask_for() {
    let c = column(&[A4; 10]);
    let l = c.layout(0.2);
    let top = l.start_of(4);
    let shown = l.most_shown(top, 800.0);
    let w = wanted(&l, top, 800.0, shown);
    assert_eq!(w.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [4, 5, 6, 7, 3, 8, 9]);
    assert!(w.iter().all(|&(p, on)| on == (4..8).contains(&p)));
    let mut asked: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
    let need = |_: usize, on: bool| need(4096, on);
    while let Some((page, side)) = next_ask(&w, need, |p| asked.get(&p).copied(), true) {
        assert!(asked.insert(page, side).is_none(), "page {page} asked twice");
    }
    assert_eq!(asked.len(), 7);
    assert_eq!((asked[&4], asked[&3]), (4096, crate::pdf::PAGE_SIDE));
    let bigger = |_: usize, on: bool| super::need(8192, on);
    assert_eq!(next_ask(&w, bigger, |p| asked.get(&p).copied(), false), None, "not while zooming");
    assert_eq!(next_ask(&w, bigger, |p| asked.get(&p).copied(), true), Some((4, 8192)));
}

/// The pages let go: never those wanted; those far from the one shown, and the farthest while
/// they take more than the memory allowed.
#[test]
fn which_pages_to_let_go() {
    let held: Vec<(usize, usize)> = (0..20).map(|p| (p, 10)).collect();
    let kept = [10, 11, 12];
    assert_eq!(to_drop(&held, &kept, 10, 1000), [0usize, 1, 19].iter().copied().filter(|p| p.abs_diff(10) > FAR).collect::<Vec<_>>());
    let dropped = to_drop(&held, &kept, 10, 100);
    assert_eq!(held.len() - dropped.len(), 10);
    assert!(kept.iter().all(|p| !dropped.contains(p)));
    assert_eq!(to_drop(&[(3, 900)], &[3], 3, 10), Vec::<usize>::new(), "the pages on screen stay");
}

/// The scroll bar's thumb follows the window's place; dragged, it brings the window there.
#[test]
fn the_scroll_bar() {
    assert_eq!(thumb(800.0, 800.0, 700.0, 0.0), None, "the column fits");
    let (at, len) = thumb(800.0, 800.0, 8000.0, 0.0).unwrap();
    assert_eq!((at, len), (0.0, 80.0));
    let (at, _) = thumb(800.0, 800.0, 8000.0, 7200.0).unwrap();
    assert_eq!(at, 720.0);
    let (_, len) = thumb(800.0, 800.0, 800_000.0, 0.0).unwrap();
    assert_eq!(len, THUMB, "long PDFs keep a thumb to grab");
    assert_eq!(thumb_to(800.0, 800.0, 8000.0, 360.0, 80.0), 3600.0);
    assert_eq!(thumb_to(800.0, 800.0, 8000.0, 2000.0, 80.0), 7200.0);
}

/// The status bar's size of a page in whole millimetres: A4 and US Letter as they are printed, the
/// page asked for among pages of other sizes, none past the last; a guessed page (an engine
/// before 1.1) as set right once drawn.
#[test]
fn the_size_of_a_page_in_millimetres() {
    let c = Column::new(vec![[595.0, 842.0], [612.0, 792.0], [842.0, 595.0]], vec![]);
    assert_eq!(c.page_mm(0), Some([210, 297]), "A4");
    assert_eq!(c.page_mm(1), Some([216, 279]), "US Letter");
    assert_eq!(c.page_mm(2), Some([297, 210]), "A4 landscape");
    assert_eq!(c.page_mm(3), None);
    let mut guessed = Column::new(vec![[595.0, 842.0], [595.0, 842.0]], vec![false, true]);
    guessed.drawn(1, [3072, 2172]);
    assert_eq!(guessed.page_mm(1), Some([210, 148]));
}

/// The small copy of a page just drawn (Piero, 7/12): the halved copy a quarter of the page on each
/// side, never longer than 512 pixels; the smallest of a small page; the page itself without halves.
#[test]
fn the_small_copy_of_a_page() {
    let copies = |long: usize| -> Vec<[usize; 2]> { std::iter::successors(Some(long), |l| (l / 2 >= 128).then_some(l / 2)).map(|l| [l * 7 / 10, l]).collect() };
    assert_eq!(small_copy(&copies(1280)), 2, "1280: the one of 320");
    assert_eq!(small_copy(&copies(8192)), 4, "8192: the one of 512");
    assert_eq!(small_copy(&copies(300)), 1, "300: the smallest, of 150");
    assert_eq!(small_copy(&[[90, 120]]), 0, "a page without halves: itself");
    assert_eq!(small_copy(&[]), 0);
}

/// The small copies let go only past their own memory, the farthest first, never those wanted;
/// a page shows itself, else its small copy (blurred), else a grey sheet.
#[test]
fn small_copies_kept_and_shown() {
    let held: Vec<(usize, usize)> = (0..600).map(|p| (p, 290 << 10)).collect();
    let dropped = small_to_drop(&held, &[300], 300);
    let kept_bytes: usize = held.iter().filter(|(p, _)| !dropped.contains(p)).map(|(_, b)| b).sum();
    assert!(kept_bytes <= SMALL_MEMORY && kept_bytes + (290 << 10) > SMALL_MEMORY, "{kept_bytes}");
    assert!(!dropped.contains(&300) && dropped.contains(&0) && !dropped.contains(&310), "the farthest first");
    assert_eq!(small_to_drop(&held[..20], &[], 0), Vec::<usize>::new(), "far, within the memory: kept");
    assert_eq!(Look::of(true, true), Look::Sharp);
    assert_eq!(Look::of(false, true), Look::Small);
    assert_eq!(Look::of(false, false), Look::Grey);
}

/// The page typed in the status bar: its start at the window's top, and the page shown; past the
/// last page, the last.
#[test]
fn the_page_typed_in_the_status_bar() {
    let c = column(&[A4; 10]);
    let f = frame(&c);
    let mut p = Place::default();
    p.go(&f, Move::To(6));
    let l = p.layout(&f);
    assert!((p.top(&l) - l.start_of(6)).abs() < 0.5, "the start of page 7: {}", p.top(&l));
    assert_eq!(p.shown(&l, WINDOW[1]), 6);
    p.go(&f, Move::To(99));
    assert_eq!(p.shown(&p.layout(&f), WINDOW[1]), 9, "past the last page: the last");
    p.go(&f, Move::To(0));
    assert_eq!((p.shown(&p.layout(&f), WINDOW[1]), p.top(&p.layout(&f))), (0, 0.0));
}

/// A result of Ctrl+F (#425): far down the column, it comes to the middle of the window; already
/// in sight, nothing moves; under the box of the search at the top, it comes down; zoomed in, a
/// word at the right edge of a page comes sideways into the window.
#[test]
fn a_result_brought_into_view() {
    let c = column(&[A4; 10]);
    let f = frame(&c);
    let mut p = Place::default();
    let word = [100.0, 400.0, 160.0, 416.0];
    p.go(&f, Move::Show { page: 6, rect: word });
    let l = p.layout(&f);
    let middle = l.tops[6] + 408.0 * l.scale - p.top(&l);
    assert!((middle - WINDOW[1] / 2.0).abs() < 1.0, "in the middle: {middle}");
    assert_eq!(p.shown(&l, WINDOW[1]), 6);
    let before = p;
    p.go(&f, Move::Show { page: 6, rect: [100.0, 450.0, 160.0, 466.0] });
    assert_eq!(p, before, "in sight: nothing moves");
    let at_top = (p.top(&l) - l.tops[6]) / l.scale + 5.0;
    p.go(&f, Move::Show { page: 6, rect: [100.0, at_top, 160.0, at_top + 16.0] });
    assert!(p.top(&l) < before.top(&l), "under the box of the search: brought down");

    let mut z = Place { zoom: Some(4.0), ..Place::default() };
    z.go(&f, Move::Show { page: 0, rect: [560.0, 100.0, 590.0, 116.0] });
    let l = z.layout(&f);
    let x = l.left_of(0, WINDOW[0]) + 575.0 * l.scale - z.left(&l, WINDOW[0]);
    assert!(x > 0.0 && x < WINDOW[0], "sideways into the window: {x}");
    z.go(&f, Move::Show { page: 99, rect: word });
    assert_eq!(z.page, 0, "no such page: nothing moves");
}

/// The pages of a PDF of a million pages of varied widths: a pass of the viewer (about ten asks of
/// the layout and of the zoom's limits, `pdf_column_view::pdf_column`, and the pages on screen)
/// takes less than a frame at 60 per second in `--release`, also while zooming (PV.7, audit 8/12:
/// the width a PDF opens at was found by sorting every page's width at each of them).
#[test]
#[ignore = "a time, measured in --release"]
fn a_million_pages_in_less_than_a_frame() {
    let sizes: Vec<[f32; 2]> = (0..1_000_000u32).map(|i| [400.0 + (i.wrapping_mul(2_654_435_761) % 500) as f32, 700.0]).collect();
    let c = column(&sizes);
    let f = frame(&c);
    let mut p = Place::default();
    p.go(&f, Move::Top(5.0e8));
    let mut slowest = std::time::Duration::ZERO;
    for pass in 0..10 {
        // A new zoom at each pass, as while zooming.
        p.zoom = Some(0.5 + pass as f32 / 100.0);
        let start = std::time::Instant::now();
        for _ in 0..10 {
            let l = p.layout(&f);
            let _ = f.bounds();
            let top = p.top(&l);
            assert!(!l.visible(top, WINDOW[1]).is_empty());
            let _ = p.shown(&l, WINDOW[1]);
        }
        slowest = slowest.max(start.elapsed());
    }
    println!("the slowest pass of a million pages: {slowest:?}");
    assert!(slowest < std::time::Duration::from_millis(16), "{slowest:?}");
}

/// The layout at a zoom is worked out once and shared by the many asks of a pass (PV.7, audit
/// 8/12), again after a page's size changes; the pages on screen, found by halves, are those a
/// look through every page finds.
#[test]
fn the_layout_is_shared_and_the_pages_on_screen_found_by_halves() {
    let mut c = Column::new(vec![A4, A4_WIDE, A5, A3, [600.0, 0.0], A4], vec![false, false, false, false, false, true]);
    let (a, b) = (c.layout(1.0), c.layout(1.0));
    assert!(Arc::ptr_eq(&a, &b), "the same zoom: the same layout");
    assert!(!Arc::ptr_eq(&a, &c.layout(0.5)));
    let before = c.layout(1.0);
    assert!(c.drawn(5, [100, 200]));
    let after = c.layout(1.0);
    assert!(!Arc::ptr_eq(&before, &after) && after.sizes[5][1] > before.sizes[5][1], "a page's size changed");
    let looked = |l: &Layout, top: f32, height: f32| {
        let first = l.tops.iter().zip(&l.sizes).position(|(t, s)| t + s[1] > top).unwrap_or(l.tops.len());
        first..l.tops.partition_point(|t| *t < top + height).max(first)
    };
    for top in (-20..(after.total as i32 + 40)).step_by(7) {
        for height in [1.0, 300.0, 5000.0] {
            assert_eq!(after.visible(top as f32, height), looked(&after, top as f32, height), "top {top}, height {height}");
        }
    }
}

/// NV (doubts of 16/12, PDF 1; 16/12 PNE): the sizes the real engine (add-on 8193-6, PDFium) said
/// on 16/12/2026 for made-up PDFs with a huge MediaBox written as a decimal number
/// (`[0 0 100 300000…0.0]`): PDFium passes them through, up to about 3e38. A tall page among A4
/// ones, at the zoom a PDF opens at and at 2000%: End shows the last page, Page Down from the
/// start goes through every page, the window's top stays a real number. The status bar keeps the
/// page's real size.
#[test]
fn a_huge_page_keeps_the_column_usable() {
    let mut wrong = Vec::new();
    for zoom in [None, Some(20.0)] {
        for tall in [3e38_f32, 3e37, 1e12, 3e10] {
            let mut sizes = vec![A4; 6];
            sizes[2] = [100.0, tall];
            let c = column(&sizes);
            let f = frame(&c);
            let mut p = Place { zoom, ..Place::default() };
            p.go(&f, Move::Last);
            let l = p.layout(&f);
            let top = p.top(&l);
            let shown = l.visible(top, WINDOW[1]);
            if !top.is_finite() || !shown.contains(&5) {
                wrong.push(format!("{tall:e} at {zoom:?}: after End the top is {top} and the pages shown {shown:?}"));
            }
            let mut p = Place { zoom, ..Place::default() };
            let mut seen = vec![];
            for _ in 0..8 {
                p.go(&f, Move::Page(1));
                seen.push(p.shown(&p.layout(&f), WINDOW[1]));
            }
            if seen != [1, 2, 3, 4, 5, 5, 5, 5] {
                wrong.push(format!("{tall:e} at {zoom:?}: pages shown by Page Down {seen:?}"));
            }
            assert_eq!(c.page_mm(2).unwrap()[1], (tall * MM).round() as u32, "the status bar's size of the tall page");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// N08.3 (audit 30/12): pages as wide as the largest number, made up: the zoom the PDF opens at is
/// still above 0, and the limits around it too.
#[test]
fn pages_of_a_huge_width_open_at_a_zoom_above_0() {
    for wide in [f32::MAX, 3e38, 2.6e38, 1e30] {
        let c = column(&[[wide, 842.0]; 3]);
        let b = c.bounds(WINDOW, 2000);
        assert!(b.fit > 0.0 && b.low > 0.0 && b.fit <= 1.0, "{wide:e}: {}, {}", b.fit, b.low);
    }
}

/// 16/12 PNE: a page below the column's limit keeps its size on screen, at any zoom: a page of
/// 5 km at the zoom a PDF opens at, of 14 400 points (the most of the PDF format) at 2000%.
#[test]
fn a_page_below_the_limit_keeps_its_size() {
    for (side, zoom) in [(14_400.0_f32, 20.0_f32), (1.4e7, 1.0)] {
        let c = column(&[A4, [side, side], A4]);
        let l = c.layout(zoom);
        assert_eq!(l.sizes[1], [side * (zoom * REAL); 2], "{side} at {zoom}");
    }
}
