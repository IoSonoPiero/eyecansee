//! The details view in the app without a screen (#449), on made-up folders.

use std::path::Path;

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape, accesskit, pos2, vec2};

use super::{ROW, TITLES, View};
use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::settings::{Settings, SortBy};

/// The app in the details view on `dir`, in Italian, with what is drawn kept.
pub(crate) fn details(dir: &Path) -> Harness {
    let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.view = View::Details);
    h.until(|a| a.items() > 0 && a.listing_pending.is_empty(), "the folder listed");
    h.app.i18n = crate::i18n::I18n::new("it");
    h.keep_painted = true;
    h.frame(Vec::new());
    h.frame(Vec::new());
    h
}

/// Files with the extension, the size (KB) and the date each has a different order by.
fn mixed(name: &str) -> std::path::PathBuf {
    let dir = folder(name, &[]);
    std::fs::create_dir(dir.join("Sea")).unwrap();
    std::fs::create_dir(dir.join("Lake")).unwrap();
    for (name, kb, secs) in [("a.png", 3, 1_700_000_300), ("b.bmp", 1, 1_700_000_100), ("c.jpg", 2, 1_700_000_200)] {
        std::fs::write(dir.join(name), vec![0; kb * 1024]).unwrap();
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        std::fs::File::options().write(true).open(dir.join(name)).unwrap().set_modified(when).unwrap();
    }
    dir
}

/// The middle of the row at position `p` (".." is 0), `x` points from the left of the grid.
pub(crate) fn row(h: &Harness, p: usize, x: f32) -> Pos2 {
    h.app.grid_rect.unwrap().min + vec2(x, (p as f32 + 0.5) * ROW)
}

/// The titles drawn, from the left, each with where it is.
pub(crate) fn titles(h: &Harness) -> Vec<(String, Rect)> {
    let top = h.app.grid_rect.unwrap().top();
    let strip = Rect::from_x_y_ranges(h.app.grid_rect.unwrap().x_range(), top - TITLES..=top);
    let mut found: Vec<_> = h.painted.iter().filter(|(_, r)| strip.contains_rect(*r)).cloned().collect();
    found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    found
}

pub(crate) fn click_title(h: &mut Harness, title: &str) {
    let at = titles(h).into_iter().find(|(t, _)| t == title).unwrap_or_else(|| panic!("no title {title}")).1.center();
    h.click(at);
    h.until(|a| !a.files().is_empty(), "the folder sorted");
    h.frame(Vec::new());
}

pub(crate) fn names(app: &App) -> Vec<&str> {
    (0..app.items()).filter_map(|i| app.item_path(i)).map(|p| p.trim_end_matches('/').rsplit('/').next().unwrap().to_string()).map(|n| &*n.leak()).collect()
}

fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    for k in 1..=4 {
        h.frame(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
    }
}

/// Time for a scroll to end, and for a click not to follow the one before.
fn settle(h: &mut Harness) {
    (0..60).for_each(|_| h.frame(Vec::new()));
}

fn release(h: &mut Harness, at: Pos2) {
    h.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    h.frame(Vec::new());
}

/// A click on a title sorts by it, ascending; a second one the other way; the item selected stays
/// the same file; the folders first and, but by date, A-Z. The resolution: `pixel_order`.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn titles_sort() {
    if own_folder("grid_list::tests::titles_sort") {
        return;
    }
    let mut h = details(&mixed("titles-sort"));
    let shown: Vec<String> = titles(&h).into_iter().map(|t| t.0).collect();
    assert_eq!(shown, ["Nome", "Tipo", "Dimensione", "Risoluzione", "Data di modifica"]);
    h.click(row(&h, 3, 100.0));
    let kept = h.app.item_path(h.app.selected);
    for (title, by, up, down) in [
        ("Tipo", SortBy::Type, ["Lake", "Sea", "b.bmp", "c.jpg", "a.png"], ["Lake", "Sea", "a.png", "c.jpg", "b.bmp"]),
        ("Dimensione", SortBy::Size, ["Lake", "Sea", "b.bmp", "c.jpg", "a.png"], ["Lake", "Sea", "a.png", "c.jpg", "b.bmp"]),
        ("Nome", SortBy::Name, ["Lake", "Sea", "a.png", "b.bmp", "c.jpg"], ["Lake", "Sea", "c.jpg", "b.bmp", "a.png"]),
    ] {
        for (desc, wanted) in [(false, up), (true, down), (false, up)] {
            click_title(&mut h, title);
            assert_eq!((h.app.settings.sort_by, h.app.settings.sort_desc), (by, desc), "{title}");
            assert_eq!(names(&h.app), wanted, "{title}, descending {desc}");
            assert_eq!(h.app.item_path(h.app.selected), kept, "{title}: another item selected");
        }
    }
    // Another column after a descending one starts ascending; the date is the file's.
    click_title(&mut h, "Nome");
    click_title(&mut h, "Data di modifica");
    assert_eq!((h.app.settings.sort_by, h.app.settings.sort_desc), (SortBy::Date, false));
    assert_eq!(names(&h.app)[2..], ["b.bmp", "c.jpg", "a.png"]);
    // The same order as the drop-down: the viewer's too.
    assert_eq!(h.app.files()[0].path.rsplit('/').next(), Some("b.bmp"));
}

/// The titles do not let what is behind them take the mouse: no selection rectangle, no menu of
/// the folder.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn titles_keep_the_mouse() {
    if own_folder("grid_list::tests::titles_keep_the_mouse") {
        return;
    }
    let mut h = details(&mixed("titles-mouse"));
    for title in ["Risoluzione", "Nome"] {
        let at = titles(&h).into_iter().find(|t| t.0 == title).unwrap().1.center();
        drag(&mut h, at, at + vec2(-60.0, 200.0));
        assert!(h.app.band.is_none() && h.app.marked.is_empty(), "{title}: a rectangle");
        release(&mut h, at + vec2(-60.0, 200.0));
        h.click_with(at, PointerButton::Secondary);
        assert!(!egui::Popup::is_any_open(&h.ctx), "{title}: a menu");
    }
    assert_eq!(h.app.settings.sort_by, SortBy::Name);
}

/// A double click and Enter on a folder's row, and on "..", change folder once the rows are drawn
/// (the crash of 20/10/2026 with the cells); a double click on a file opens the viewer.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn rows_open() {
    if own_folder("grid_list::tests::rows_open") {
        return;
    }
    let dir = mixed("rows-open");
    std::fs::write(dir.join("Lake/one.png"), b"made up").unwrap();
    let mut h = details(&dir);
    let double = |h: &mut Harness, at: Pos2| {
        let b = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.frame(vec![Event::PointerMoved(at)]);
        h.frame(vec![b(true), b(false)]);
        h.frame(vec![b(true), b(false)]);
        h.frame(Vec::new());
        settle(h);
    };
    for _ in 0..2 {
        let at = row(&h, 1, 100.0);
        double(&mut h, at);
        h.until(|a| a.dir.ends_with("Lake/") && a.files().len() == 1, "the folder Lake open");
        let at = row(&h, 0, 100.0);
        double(&mut h, at);
        h.until(|a| a.dir.ends_with("rows-open/") && a.files().len() == 3, "back up");
    }
    h.key(Key::Home);
    h.key(Key::Enter);
    h.until(|a| a.dir.ends_with("Lake/") && a.files().len() == 1, "the folder Lake open with Enter");
    h.key(Key::Backspace);
    h.until(|a| a.dir.ends_with("rows-open/") && a.files().len() == 3, "back up with Backspace");
    let at = row(&h, 4, 100.0);
    double(&mut h, at);
    assert_eq!(h.app.viewing, Some(1), "b.bmp in the viewer");
}

/// The keys go a row at a time; Shift and Ctrl mark as in the cells; from the name a drag carries
/// the selection, from the rest of the row it draws the rectangle.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn selection_and_drags() {
    if own_folder("grid_list::tests::selection_and_drags") {
        return;
    }
    let mut h = details(&mixed("rows-selection"));
    h.key(Key::ArrowDown);
    assert_eq!((h.app.cursor, h.app.selected), (true, 0));
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.frame(vec![Event::ModifiersChanged(Modifiers::SHIFT)]);
    h.key_with(Key::ArrowDown, Modifiers::SHIFT);
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!((h.app.selected, h.app.marked.len()), (3, 2), "Shift + ↓");
    h.click(row(&h, 1, 100.0));
    assert!(h.app.marked.is_empty() && h.app.selected == 0);
    let at = row(&h, 5, 100.0);
    let b = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::COMMAND };
    h.frame(vec![Event::ModifiersChanged(Modifiers::COMMAND), Event::PointerMoved(at)]);
    h.frame(vec![b(true)]);
    h.frame(vec![b(false)]);
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!((h.app.selected, h.app.marked.len()), (4, 2), "Ctrl + click");
    // From the date of a.png to that of b.bmp: a rectangle, that marks the two rows.
    let far = h.app.grid_rect.unwrap().width() - 40.0;
    let (from, to) = (row(&h, 3, far), row(&h, 4, far - 100.0));
    drag(&mut h, from, to);
    assert!(h.app.drag.now.is_none() && h.app.band.is_some(), "no rectangle");
    let mut marked: Vec<&str> = h.app.marked.iter().map(|p| p.rsplit('/').next().unwrap()).collect();
    marked.sort_unstable();
    assert_eq!(marked, ["a.png", "b.bmp"]);
    release(&mut h, to);
    // From the name: the two of them, dropped on the row of Lake.
    let (from, to) = (row(&h, 3, 70.0), row(&h, 1, 70.0));
    drag(&mut h, from, to);
    let carried = h.app.drag.now.as_ref().expect("no drag from the name");
    assert_eq!(carried.paths.len(), 2);
    assert!(carried.seen.iter().any(|(r, _)| r.contains(to)), "the row of a folder takes no drop");
    h.key(Key::Escape);
    release(&mut h, to);
}

/// A folder of 3000 files: only the rows in sight are drawn and only their details asked, at the
/// top and scrolled to the middle; the queue keeps no copy of the files.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn thousands_of_rows() {
    if own_folder("grid_list::tests::thousands_of_rows") {
        return;
    }
    const N: usize = 3000;
    let names: Vec<String> = (0..N).map(|i| format!("a-made-up-name-{i:05}.png")).collect();
    let mut h = details(&folder("rows-many", &names.iter().map(String::as_str).collect::<Vec<_>>()));
    let in_sight = (h.app.grid_rect.unwrap().height() / ROW).ceil() as usize + 1;
    let drawn = |h: &Harness| h.painted.iter().filter(|(t, r)| t.starts_with("a-made-up-name-") && h.app.grid_rect.unwrap().x_range().contains(r.left()) && h.app.grid_rect.unwrap().expand(ROW).contains_rect(*r)).count();
    assert!((5..=in_sight).contains(&drawn(&h)), "{} rows drawn, {in_sight} in sight", drawn(&h));
    let asked = |h: &Harness| h.app.thumb_state.info_asked.len() + h.app.thumb_state.thumb_infos.len();
    assert!(asked(&h) <= 2 * in_sight, "{} details asked, {in_sight} rows in sight", asked(&h));
    // There at once: scrolled to, those the scroll goes by are asked too.
    h.app.grid_shown.top = Some(N / 2);
    settle(&mut h);
    assert!(h.visible(&names[N / 2]), "not scrolled to the middle");
    assert!((5..=in_sight).contains(&drawn(&h)), "{} rows drawn, {in_sight} in sight", drawn(&h));
    assert!(asked(&h) <= 5 * in_sight, "{} details asked, {in_sight} rows in sight", asked(&h));
    h.app.prefetch_thumbs(1000..1014, 1, 1, 0, N);
    let ((), held) = crate::test_alloc::peak(|| h.app.prefetch_thumbs(1020..1034, 1, 1, 0, N));
    assert!(held / N < 64, "{held} bytes held to queue {N} thumbnails");
}

/// The columns in windows narrower and narrower, in both languages: Type, Resolution, Date and Size
/// go in this order, and nothing but the names is ever cut, neither a title nor the longest values.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn narrower_and_narrower() {
    if own_folder("grid_list::tests::narrower_and_narrower") {
        return;
    }
    let dir = folder("rows-narrow", &["a-made-up-name-so-long-that-it-is-cut-in-every-window-not-as-wide-as-two-screens-one-beside-the-other-0123456789.webp"]);
    let mut h = details(&dir);
    h.until(|a| a.thumb_state.generated.contains(&0), "its thumbnail");
    let version = crate::thumb_details::version(&h.app.files()[0]);
    for lang in ["it", "en"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        let mut seen: Vec<usize> = Vec::new();
        for width in [1280.0, 1000.0, 900.0, 800.0, 700.0, 600.0, 500.0, 400.0] {
            h.size = vec2(width, 700.0);
            // As a scan of a large sheet.
            h.app.thumb_state.thumb_infos.insert(version.clone(), crate::thumb_details::Info { pixels: Some([30000, 30000]), ..Default::default() });
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            let shown = titles(&h);
            assert_eq!(shown[0].0, h.app.i18n.t("sort-name"), "{lang}, {width}");
            seen.push(shown.len());
            let grid = h.app.grid_rect.unwrap();
            let own = Rect::from_min_max(pos2(grid.left(), grid.top() - TITLES), pos2(grid.right(), grid.top() + 2.0 * ROW));
            for (shape, clip) in h.shapes.iter().zip(&h.shapes_clip) {
                if let Shape::Text(t) = shape && own.contains_rect(t.visual_bounding_rect()) && !t.galley.text().starts_with("a-made-up") {
                    assert!(!t.galley.elided && clip.expand(0.5).contains_rect(t.visual_bounding_rect()), "{lang}, {width}: {:?} cut", t.galley.text());
                }
            }
        }
        assert!(seen.is_sorted_by(|a, b| a >= b) && seen[0] == 5 && *seen.last().unwrap() <= 2, "{lang}: {seen:?}");
    }
}

/// From a view to the other: the same items in sight, the selected one too, the marks kept, the
/// slider where it was; a rectangle being drawn is given up. The choice is kept for the next start.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn from_a_view_to_the_other() {
    if own_folder("grid_list::tests::from_a_view_to_the_other") {
        return;
    }
    const N: usize = 400;
    let names: Vec<String> = (0..N).map(|i| format!("n-{i:03}.png")).collect();
    let mut h = Harness::new(&folder("rows-switch", &names.iter().map(String::as_str).collect::<Vec<_>>()));
    h.until(|a| a.files().len() == N && a.listing_pending.is_empty(), "the folder listed");
    h.keep_painted = true;
    let side = h.app.thumb_size;
    let select = |h: &mut Harness, i: usize| {
        (h.app.selected, h.app.cursor, h.app.scroll_to_selected) = (i, true, true);
        settle(h);
    };
    let go = |h: &mut Harness, view: View| {
        h.app.act = Some(crate::actions::Act::View(view));
        settle(h);
        assert_eq!(h.app.settings.view, view);
    };
    select(&mut h, 200);
    h.app.marked = [200, 201].iter().filter_map(|i| h.app.item_path(*i)).collect();
    let first = h.app.grid_shown.seen.start;
    for _ in 0..3 {
        go(&mut h, View::Details);
        assert!(h.visible(&names[200]), "the selected one out of sight in the rows");
        go(&mut h, View::Grid);
        assert!(h.visible(&names[200]), "the selected one out of sight in the cells");
    }
    assert_eq!((h.app.selected, h.app.marked.len(), h.app.thumb_size), (200, 2, side));
    // The selected one far away: the items that were in sight stay, not the selected one.
    h.app.cursor = false;
    h.app.marked.clear();
    let before = h.app.grid_shown.seen.clone();
    assert!(before.start.abs_diff(first) <= 10, "gone from {first} to {}", before.start);
    go(&mut h, View::Details);
    assert_eq!(h.app.grid_shown.seen.start, before.start);
    go(&mut h, View::Grid);
    assert_eq!(h.app.grid_shown.seen.start, before.start);
    // At the end nothing goes past it.
    select(&mut h, N - 1);
    go(&mut h, View::Details);
    assert!(h.visible(&names[N - 1]) && h.app.grid_shown.seen.end == N + 1, "{:?}", h.app.grid_shown.seen);
    // A rectangle of the rows is not one of the cells.
    let far = h.app.grid_rect.unwrap().width() - 40.0;
    let (from, to) = (row(&h, 3, far), row(&h, 4, far - 100.0));
    drag(&mut h, from, to);
    assert!(h.app.band.is_some());
    go(&mut h, View::Grid);
    assert!(h.app.band.is_none(), "the rectangle goes on in the cells");
    release(&mut h, to);
    go(&mut h, View::Details);
    assert_eq!(Settings::load().view, View::Details, "not kept");
    assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().view, View::Grid, "the settings of an older version");
}

/// The resolution arrives in its column also with nothing chosen under the thumbnails, for a file
/// whose thumbnail was made in the cells.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn resolution_arrives() {
    if own_folder("grid_list::tests::resolution_arrives") {
        return;
    }
    let dir = folder("rows-resolution", &[]);
    image::RgbImage::new(400, 200).save(dir.join("made-up.png")).unwrap();
    let none = crate::thumb_details::Details { pixels: false, size: false, date: false, duration: false, drawing: false, ..Default::default() };
    let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.thumb_details = none);
    h.until(|a| a.thumb_state.generated.contains(&0), "its thumbnail");
    h.keep_painted = true;
    h.app.set_view(View::Details);
    h.until(|a| a.thumb_state.thumb_infos.values().any(|i| i.pixels == Some([400, 200])), "its resolution");
    h.frame(Vec::new());
    assert!(h.visible("400 × 200"));
}

/// The button after the order, Ctrl + 1 and Ctrl + 2 and the entries of View change the view, the
/// tick on the one there; the slider is grey in the rows and says why, and comes back as it was.
/// The keys do nothing in a field, with AltGr, or in the viewer.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn button_keys_and_menu() {
    if own_folder("grid_list::tests::button_keys_and_menu") {
        return;
    }
    let mut h = details(&mixed("view-commands"));
    h.app.thumb_size = 224.0;
    h.frame(Vec::new());
    let view = |h: &Harness| h.app.settings.view;
    let find = |h: &Harness, text: &str| h.painted.iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text:?} not drawn")).1.center();
    // Grey, a click on the slider leaves the size; the mouse over it says why.
    let slider = find(&h, "224 px") - vec2(60.0, 0.0);
    h.frame(vec![Event::PointerMoved(slider)]);
    settle(&mut h);
    assert!(h.painted.iter().any(|t| t.0.contains("le miniature hanno una misura sola")), "the grey slider says nothing");
    h.click(slider);
    assert_eq!(h.app.thumb_size, 224.0, "the grey slider moved");
    h.key_with(Key::Num1, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert_eq!((view(&h), h.app.thumb_size), (View::Grid, 224.0), "Ctrl + 1");
    h.key_with(Key::Num1, Modifiers::COMMAND);
    assert_eq!(view(&h), View::Grid, "Ctrl + 1 again");
    let ctrl_alt = Modifiers::COMMAND | Modifiers::ALT;
    h.frame(vec![Event::ModifiersChanged(ctrl_alt)]);
    h.key_with(Key::Num2, ctrl_alt);
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(view(&h), View::Grid, "AltGr + 2");
    h.key_with(Key::Num2, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert_eq!(view(&h), View::Details, "Ctrl + 2");
    // The button: between the direction of the order and the picture before the slider.
    let button = find(&h, "224 px") - vec2(48.0 / 2.0 + 8.0 + 100.0 + 8.0 + 18.0 + 8.0 + 17.0, 0.0);
    h.frame(vec![Event::PointerMoved(button)]);
    settle(&mut h);
    assert!(h.painted.iter().any(|t| t.0 == "Vista a griglia (Ctrl + 1)"), "no button there");
    h.click(button);
    assert_eq!(view(&h), View::Grid, "the button");
    h.click(button);
    assert_eq!(view(&h), View::Details, "the button, back");
    for (name, wanted) in [("Griglia", View::Grid), ("Dettagli", View::Details)] {
        let menu = find(&h, "Visualizza");
        h.click(menu);
        settle(&mut h);
        let entry = h.painted.iter().find(|t| t.0.ends_with(name)).unwrap_or_else(|| panic!("no entry {name}")).clone();
        assert!(!entry.0.starts_with('✔') && h.painted.iter().filter(|t| ["✔ Griglia", "✔ Dettagli"].contains(&&*t.0)).count() == 1, "{name}: the tick");
        h.click(entry.1.center());
        settle(&mut h);
        assert_eq!(view(&h), wanted, "View > {name}");
    }
    // In the field of the filter they are the field's, and in the viewer nothing changes.
    h.key_with(Key::I, Modifiers::COMMAND);
    settle(&mut h);
    h.key_with(Key::Num1, Modifiers::COMMAND);
    assert_eq!(view(&h), View::Details, "Ctrl + 1 in a field");
    h.app.close_filter();
    h.blur();
    h.frame(Vec::new());
    h.app.activate(2);
    h.frame(Vec::new());
    h.key_with(Key::Num1, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.viewing.is_some() && view(&h) == View::Details, "Ctrl + 1 in the viewer");
}

/// The filter, F5, renaming and the right-click menu work on the rows as on the cells.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_rest_of_the_grid() {
    if own_folder("grid_list::tests::the_rest_of_the_grid") {
        return;
    }
    let dir = mixed("rows-rest");
    let mut h = details(&dir);
    h.key_with(Key::I, Modifiers::COMMAND);
    h.frame(Vec::new());
    h.frame(vec![Event::Text("c.jpg".into())]);
    h.frame(Vec::new());
    assert!(h.visible("c.jpg") && !h.visible("a.png"), "the filter");
    h.app.close_filter();
    h.frame(Vec::new());
    h.click(row(&h, 4, 100.0));
    assert!(h.app.item_path(h.app.selected).is_some_and(|p| p.ends_with("b.bmp")), "the click");
    std::fs::write(dir.join("a2.png"), b"made up").unwrap();
    h.until(|a| a.files().len() == 4, "the new file listed by itself");
    h.frame(Vec::new());
    assert!(h.visible("a2.png"));
    let now = h.app.item_path(h.app.selected);
    assert!(now.as_ref().is_some_and(|p| p.ends_with("b.bmp")), "{now:?} selected with the new file");
    std::fs::remove_file(dir.join("a.png")).unwrap();
    h.key(Key::F5);
    h.until(|a| a.files().len() == 3 && a.listing_pending.is_empty(), "F5");
    h.frame(Vec::new());
    assert!(h.visible("a2.png") && !h.visible("a.png"), "the rows after F5");
    h.click(row(&h, 4, 100.0));
    h.key(Key::F2);
    assert!(h.app.rename.as_ref().is_some_and(|r| r.1.ends_with("b.bmp")), "F2");
    h.app.rename = None;
    h.frame(Vec::new());
    h.click_with(row(&h, 3, 400.0), PointerButton::Secondary);
    assert!(egui::Popup::is_any_open(&h.ctx), "no menu on the right click");
    assert!(h.app.item_path(h.app.selected).is_some_and(|p| p.ends_with("a2.png")), "the menu of another item");
}

/// Each row and title has a role and a name for a screen reader.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn rows_for_a_screen_reader() {
    if own_folder("grid_list::tests::rows_for_a_screen_reader") {
        return;
    }
    let mut h = details(&mixed("rows-reader"));
    h.click(row(&h, 3, 100.0));
    h.ctx.enable_accesskit();
    let nodes = h.nodes();
    let rows: Vec<_> = nodes.iter().filter(|n| n.role() == accesskit::Role::ListBoxOption).collect();
    assert_eq!(rows.len(), 6, "{rows:?}");
    let named = |start: &str| rows.iter().find(|n| n.label().is_some_and(|l| l.starts_with(start))).unwrap_or_else(|| panic!("no row {start}"));
    assert!(named("a.png, PNG, 3\u{a0}KB, ").is_selected() == Some(true) && named("b.bmp, BMP").is_selected() == Some(false));
    named("Lake, Cartella, ");
    named("Cartella superiore");
    let button = |label: &str| nodes.iter().any(|n| n.role() == accesskit::Role::Button && n.label() == Some(label));
    assert!(button("Nome, Ordine crescente") && button("Dimensione") && button("Risoluzione"));
}

/// The rows (or the cells) move while the mouse is busy with one: a file that comes first, read by
/// itself. What was begun stays with its file, never with the one that took its place: Delete of
/// the right-click menu open, a press released after, the second click of a double one.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_mouse_stays_with_its_file() {
    if own_folder("grid_list::tests::the_mouse_stays_with_its_file") {
        return;
    }
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for view in [View::Details, View::Grid] {
        let dir = folder(&format!("mouse-{view:?}"), &["m.png", "n.png", "o.png", "p.png"]);
        let mut h = details(&dir);
        h.app.set_view(view);
        settle(&mut h);
        let grid = h.app.grid_rect.unwrap();
        let at = |h: &Harness, text: &str| h.painted.iter().find(|(t, r)| t == text && grid.contains_rect(*r)).unwrap_or_else(|| panic!("{view:?}: no {text}")).1.center();
        let comes = |h: &mut Harness, name: &str| {
            let n = h.app.files().len();
            std::fs::copy(dir.join("p.png"), dir.join(name)).unwrap();
            h.app.relist(h.app.dir.clone());
            h.until(|a| a.files().len() == n + 1 && a.listing_pending.is_empty(), "the file that comes first");
            h.frame(Vec::new());
        };
        let name = |p: Option<String>| p.map(|p| p.rsplit('/').next().unwrap().to_string());

        // The menu.
        let n = at(&h, "n.png");
        h.click_with(n, PointerButton::Secondary);
        comes(&mut h, "c.png");
        assert_ne!(at(&h, "n.png"), n, "{view:?}: nothing moved");
        let delete = h.painted.iter().find(|(t, _)| t == "Elimina…").expect("the menu closed").1.center();
        h.click(delete);
        let asked = h.app.delete_restore.delete_confirm.take().expect("no deletion asked");
        assert_eq!(asked.paths.iter().map(|p| name(Some(p.clone())).unwrap()).collect::<Vec<_>>(), ["n.png"], "{view:?}: another file to delete");
        settle(&mut h);

        // A press, released once the rows moved: n.png is clicked.
        h.click(at(&h, "p.png"));
        settle(&mut h);
        let n = at(&h, "n.png");
        h.frame(vec![Event::PointerMoved(n)]);
        h.frame(vec![button(n, true)]);
        comes(&mut h, "b.png");
        h.frame(vec![button(n, false)]);
        h.frame(Vec::new());
        assert_eq!(name(h.app.item_path(h.app.selected)).as_deref(), Some("n.png"), "{view:?}: another file clicked");
        settle(&mut h);

        // The second click falls on another file: a click on it, it does not open.
        let n = at(&h, "n.png");
        h.clock = Some(h.ctx.input(|i| i.time));
        h.frame(vec![button(n, true), button(n, false)]);
        comes(&mut h, "a.png");
        h.frame(vec![button(n, true), button(n, false)]);
        h.frame(Vec::new());
        assert_eq!(h.app.viewing, None, "{view:?}: the file that came under the mouse opened");
        assert_eq!(name(h.app.item_path(h.app.selected)).as_deref(), Some("m.png"), "{view:?}");
        // Two on the same one open it.
        h.clock = Some(h.ctx.input(|i| i.time) + 2.0);
        let n = at(&h, "n.png");
        h.frame(vec![Event::PointerMoved(n)]);
        h.frame(vec![button(n, true), button(n, false)]);
        h.frame(vec![button(n, true), button(n, false)]);
        h.frame(Vec::new());
        assert_eq!(name(h.app.viewing.map(|i| h.app.files()[i].path.clone())).as_deref(), Some("n.png"), "{view:?}: a double click");
    }
}

/// CLIUNO: a frame so slow that both clicks of a double click are in it. On an item never clicked
/// before they open it, in both views; not when one is on another item: two rows side by side, or
/// a press begun on a file that has moved away since.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn two_clicks_in_one_frame_open() {
    if own_folder("grid_list::tests::two_clicks_in_one_frame_open") {
        return;
    }
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let viewing = |h: &Harness| h.app.viewing.map(|i| h.app.files()[i].path.rsplit('/').next().unwrap().to_string());
    for view in [View::Details, View::Grid] {
        let dir = folder(&format!("one-frame-{view:?}"), &["m.png", "n.png", "o.png", "p.png"]);
        let mut h = details(&dir);
        h.app.set_view(view);
        settle(&mut h);
        let grid = h.app.grid_rect.unwrap();
        let at = |h: &Harness, text: &str| h.painted.iter().find(|(t, r)| t == text && grid.contains_rect(*r)).unwrap_or_else(|| panic!("{view:?}: no {text}")).1.center();

        if view == View::Details {
            // The end of a row and the start of the next, 4 points away: a double click for egui.
            let edge = row(&h, 1, 100.0) + vec2(0.0, ROW / 2.0);
            let (above, below) = (edge - vec2(0.0, 2.0), edge + vec2(0.0, 2.0));
            h.frame(vec![Event::PointerMoved(below)]);
            h.frame(vec![button(above, true), button(above, false), button(below, true), button(below, false)]);
            h.frame(Vec::new());
            assert_eq!(viewing(&h), None, "two rows clicked, one opened");
            settle(&mut h);
        }

        // Pressed on n.png; let go, and clicked again, once m.png's place is taken and all moved.
        let n = at(&h, "n.png");
        h.frame(vec![Event::PointerMoved(n)]);
        h.clock = Some(h.ctx.input(|i| i.time));
        h.frame(vec![button(n, true)]);
        std::fs::copy(dir.join("p.png"), dir.join("a.png")).unwrap();
        h.app.relist(h.app.dir.clone());
        h.until(|a| a.files().len() == 5 && a.listing_pending.is_empty(), "the file that comes first");
        h.frame(Vec::new());
        assert_ne!(at(&h, "n.png"), n, "{view:?}: nothing moved");
        h.frame(vec![button(n, false), button(n, true), button(n, false)]);
        h.frame(Vec::new());
        assert_eq!(viewing(&h), None, "{view:?}: the file that came under the mouse opened");

        h.clock = Some(h.ctx.input(|i| i.time) + 2.0);
        let o = at(&h, "o.png");
        h.frame(vec![Event::PointerMoved(o)]);
        h.frame(vec![button(o, true), button(o, false), button(o, true), button(o, false)]);
        h.frame(Vec::new());
        assert_eq!(viewing(&h).as_deref(), Some("o.png"), "{view:?}: a double click in one frame");
    }
}

/// The time of a frame with 5000 files, in both views, with no screen reader and with one: the
/// arrow held down from the middle of the folder. Twice, which also prints what the child says.
#[test]
#[ignore = "a measure: by name, in --release"]
fn grid_frames_measure() {
    if crate::audit_family_1::own_folder_phases("grid_list::tests::grid_frames_measure", &[], &["first", "second"]) {
        return;
    }
    const N: usize = 5000;
    let names: Vec<String> = (0..N).map(|i| format!("n{i:04}.png")).collect();
    let dir = folder("frames-measure", &names.iter().map(String::as_str).collect::<Vec<_>>());
    for view in [View::Grid, View::Details] {
        let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.view = view);
        // The threads that make the thumbnails would be measured too.
        h.until_within(300, |a| a.items() == N && a.thumb_state.generated.len() == N, "the thumbnails made");
        for reader in [false, true] {
            if reader {
                h.ctx.enable_accesskit();
            }
            (h.app.cursor, h.app.selected, h.app.scroll_to_selected) = (true, N / 2, true);
            settle(&mut h);
            let mut took: Vec<_> = (0..1000)
                .map(|_| {
                    let start = std::time::Instant::now();
                    h.key(Key::ArrowRight);
                    start.elapsed()
                })
                .collect();
            took.sort();
            println!("{view:?}, screen reader {reader}: median {:?}, 95% under {:?}", took[500], took[950]);
        }
    }
}
