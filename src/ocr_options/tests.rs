//! Tests of Options > OCR: made-up languages of a few bytes, from a release on 127.0.0.1
//! (`ocr_langs::tests`), or from nobody.

use eframe::egui::{self, accesskit};

use super::*;
use crate::ocr_langs::tests::{Release, SIGNED_2, day_2, made_up};
use crate::test_wait::Wait;

/// The tab without a screen, as wide as the page of the Options.
struct Screen {
    ctx: egui::Context,
    tab: Tab,
    downloads: Downloads,
    i18n: I18n,
    /// What a screen reader is told in the last frame.
    nodes: Vec<(accesskit::NodeId, accesskit::Node)>,
    focus: accesskit::NodeId,
    /// The texts painted in the last frame.
    texts: Vec<String>,
    /// The boxes of the two columns, in the last frame.
    boxes: Vec<egui::Rect>,
    /// The clock, in seconds: still between the frames, so that how long the disk takes does not tell a
    /// double click from two.
    now: f64,
    dir: std::path::PathBuf,
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Screen {
    /// Open on `languages`, in Italian, once the disk was read.
    fn open(languages: Languages) -> Screen {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        ctx.enable_accesskit();
        let dir = languages.dir().to_path_buf();
        let mut s = Screen { ctx, tab: Tab::with(languages), downloads: Downloads::default(), i18n: I18n::new("it"), nodes: Vec::new(), focus: accesskit::NodeId(0), texts: Vec::new(), boxes: Vec::new(), now: 1.0, dir };
        s.settle();
        s
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(572.0, 415.0))), time: Some(self.now), events, ..Default::default() };
        self.now += 1e-6;
        let (tab, downloads, i18n) = (&mut self.tab, &mut self.downloads, &self.i18n);
        let mut out = self.ctx.run_ui(input, |ui| tab.ui(ui, downloads, i18n));
        out.textures_delta.clear();
        let told = out.platform_output.accesskit_update.take().expect("no accessibility tree");
        (self.nodes, self.focus) = (told.nodes, told.focus);
        self.texts.clear();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape
                && c.clip_rect.intersects(t.visual_bounding_rect())
            {
                assert!(!t.galley.elided, "cut: {:?}", t.galley.text());
                self.texts.push(t.galley.text().to_string());
            }
        }
        // Drawn together, the last over the rows.
        let boxes = out.shapes.iter().rev().find_map(|c| if let egui::Shape::Vec(v) = &c.shape { Some(v) } else { None });
        self.boxes = boxes.into_iter().flatten().filter_map(|s| if let egui::Shape::Rect(r) = s { Some(r.rect) } else { None }).collect();
    }

    /// Frames until no download is under way and the disk was read after the last.
    fn settle(&mut self) {
        let wait = Wait::new();
        loop {
            self.frame(Vec::new());
            let t = &self.tab;
            if t.files.is_some() && t.reading.is_none() && !t.again && t.removing.is_empty() && self.downloads.languages.iter().all(|f| f.seen) {
                return self.frame(Vec::new());
            }
            wait.check(|| "the tab at rest".into());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Frames until `is` says so, with a download that goes on.
    fn until(&mut self, what: &str, is: impl Fn(&Screen) -> bool) {
        let wait = Wait::new();
        while !is(self) {
            self.frame(Vec::new());
            wait.check(|| what.into());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Another tab of the Options, then this one again; the engine is there.
    fn reopen(&mut self) {
        self.tab.left();
        self.tab.engine = Some(None);
        self.settle();
    }

    fn wheel(&mut self, down: f32) {
        let pos = egui::pos2(100.0, 300.0);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -down), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        // egui scrolls in steps, by the clock.
        for _ in 0..60 {
            self.now += 0.05;
            self.frame(Vec::new());
        }
    }

    /// The names seen, from the top, without what is in the columns.
    fn names(&self) -> Vec<&str> {
        self.texts.iter().map(String::as_str).filter(|t| t.starts_with(char::is_uppercase) && !["Cerca una lingua…", "Lingua", "Alfabeto", "Veloce", "Migliore", "Scarica", "Togli", "Aggiorna", "Annulla"].contains(t)).collect()
    }

    fn filter(&mut self, text: &str) {
        self.tab.filter = text.into();
        self.frame(Vec::new());
        self.frame(Vec::new());
    }

    /// The names of the buttons, for a screen reader, from the top.
    fn buttons(&self) -> Vec<String> {
        let mut found: Vec<_> = self.nodes.iter().filter(|(_, n)| n.role() == accesskit::Role::Button).filter_map(|(_, n)| Some((n.bounds()?, n.label()?.to_string()))).collect();
        found.sort_by(|(a, _), (b, _)| (a.y0, a.x0).partial_cmp(&(b.y0, b.x0)).unwrap());
        found.into_iter().map(|(_, name)| name).collect()
    }

    fn center(&self, name: &str) -> egui::Pos2 {
        let node = self.nodes.iter().find(|(_, n)| n.label() == Some(name));
        let b = node.and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("no {name:?} among {:?}", self.buttons()));
        egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
    }

    /// A click on the button `name`, a second after what was before.
    fn click(&mut self, name: &str) {
        self.now += 1.0;
        self.again(name);
    }

    /// A click on the button `name` right after the last: of one in the same place, the second of a
    /// double click.
    fn again(&mut self, name: &str) {
        self.press(self.center(name));
    }

    /// A click on `pos`, a tenth of a second after what was before.
    fn press(&mut self, pos: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        self.now += 0.1;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(Vec::new());
    }

    fn key(&mut self, key: egui::Key, pressed: bool, repeat: bool) {
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers: egui::Modifiers::NONE }]);
    }

    /// The keyboard brought to the button `name` with Tab; its id.
    fn focus(&mut self, name: &str) -> accesskit::NodeId {
        let id = self.nodes.iter().find(|(_, n)| n.label() == Some(name)).expect("no such button").0;
        for _ in 0..20 {
            if self.focus == id {
                return id;
            }
            self.key(egui::Key::Tab, true, false);
            self.key(egui::Key::Tab, false, false);
        }
        panic!("Tab does not reach {name:?}");
    }

    /// The names of the buttons in the order a screen reader goes through them.
    fn read_out(&self) -> Vec<&str> {
        let children: Vec<_> = self.nodes.iter().flat_map(|(_, n)| n.children()).collect();
        let mut next: Vec<_> = self.nodes.iter().map(|(id, _)| id).filter(|id| !children.contains(id)).collect();
        let mut names = Vec::new();
        while let Some(id) = next.pop() {
            let Some((_, n)) = self.nodes.iter().find(|(i, _)| i == id) else { continue };
            names.extend(n.label().filter(|_| n.role() == accesskit::Role::Button));
            next.extend(n.children().iter().rev());
        }
        names
    }

    fn says(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t == text)
    }
}

/// What was asked of the release, the list too.
fn asked(release: &Release) -> Vec<String> {
    std::mem::take(&mut *release.asked.lock().unwrap())
}

/// The tab opens with the sizes of the list in the program and asks nothing of the network; the files a
/// language loads count in its size, and a file the list has not has no button.
#[test]
fn opening_asks_nothing_of_the_network() {
    let (l, release) = made_up("tab-opens");
    let mut s = Screen::open(l.including_day_1());
    assert_eq!(s.buttons(), ["Scarica Bengalese, migliore", "Scarica Inglese, migliore", "Scarica Italiano, veloce", "Scarica Malayalam, migliore", "Scarica Alfabeto: Latino, veloce"]);
    let size = |key: Key| s.tab.files.as_ref().unwrap()[&key].1;
    assert_eq!(size((Quality::Best, "ben")), size((Quality::Best, "eng")) * 2, "two files as long");
    for text in ["Lingua", "Veloce", "Migliore", "Afrikaans"] {
        assert!(s.says(text), "{text}: {:?}", s.texts);
    }
    s.filter("ital");
    s.filter("");
    assert_eq!(asked(&release), [""; 0]);
}

/// The field filters the languages and the alphabets while one types, and says when it finds none.
#[test]
fn the_filter_finds_languages_and_alphabets() {
    let (l, _release) = made_up("tab-filter");
    let mut s = Screen::open(l.including_day_1());
    let title = "Non trovi la lingua? Scegli l'alfabeto";
    s.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL));
    let field = s.center("Cerca una lingua…");
    let button = |pressed| egui::Event::PointerButton { pos: field, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    s.frame(vec![egui::Event::PointerMoved(field)]);
    s.frame(vec![button(true)]);
    s.frame(vec![button(false)]);
    s.frame(vec![egui::Event::Text("ital".into())]);
    s.frame(Vec::new());
    assert!(s.says("Italiano") && s.says("Italiano (antico)") && !s.says("Inglese") && !s.says(title), "{:?}", s.texts);
    assert_eq!(s.buttons(), ["Scarica Italiano, veloce"]);
    s.filter("latin");
    assert!(s.says(title) && s.says("Latino") && !s.says("Italiano"), "{:?}", s.texts);
    s.filter("greco");
    assert_eq!(s.texts.iter().filter(|t| *t == "Greco").count(), 2, "the language and the alphabet: {:?}", s.texts);
    s.filter("zzz");
    assert!(s.says("Nessun risultato") && !s.says("Veloce"), "{:?}", s.texts);
}

/// Download, then Remove; one that another loads stays, and says which; a list with another file for it
/// offers Update.
#[test]
fn a_language_comes_and_goes() {
    let (l, release) = made_up("tab-goes");
    let mut s = Screen::open(l.including_day_1());
    s.filter("bengalese");
    s.click("Scarica Bengalese, migliore");
    s.settle();
    assert_eq!(asked(&release), ["ocr-languages.txt.minisig", "ocr-languages.txt", "eng.best.traineddata", "ben.best.traineddata"]);
    assert!(s.downloads.languages.is_empty() && s.says("scaricata"), "{:?}", s.texts);
    assert_eq!(s.buttons(), ["Togli Bengalese, migliore"]);
    s.filter("inglese");
    s.click("Togli Inglese, migliore");
    s.settle();
    assert!(s.says("Non si può togliere: serve a Bengalese."), "{:?}", s.texts);
    assert_eq!(s.buttons(), ["Togli Inglese, migliore"]);

    release.publish(&day_2(), SIGNED_2, 2);
    s.filter("ital");
    s.click("Scarica Italiano, veloce");
    s.settle();
    assert!(!s.says("Non si può togliere: serve a Bengalese."));
    // That download brought the new list: the English on the disk is now the older one.
    s.filter("inglese");
    assert_eq!(s.buttons(), ["Aggiorna Inglese, migliore", "Togli Inglese, migliore"]);
    s.click("Aggiorna Inglese, migliore");
    s.settle();
    assert_eq!(s.buttons(), ["Togli Inglese, migliore"]);
    s.filter("bengalese");
    s.click("Togli Bengalese, migliore");
    s.settle();
    assert_eq!(s.buttons(), ["Scarica Bengalese, migliore"]);
    s.filter("inglese");
    s.click("Togli Inglese, migliore");
    s.settle();
    assert_eq!(s.buttons(), ["Scarica Inglese, migliore"]);
}

/// The second click of a double one does not undo the first: Download does not become Remove, nor Remove
/// Download.
#[test]
fn a_double_click_is_pressed_once() {
    let (l, release) = made_up("tab-double");
    let mut s = Screen::open(l.including_day_1());
    s.filter("malay");
    let (download, remove) = ("Scarica Malayalam, migliore", "Togli Malayalam, migliore");
    s.click(download);
    s.settle();
    s.again(remove);
    s.settle();
    assert_eq!(s.buttons(), [remove]);
    asked(&release);
    s.click(remove);
    s.settle();
    s.again(download);
    s.settle();
    assert_eq!((s.buttons(), asked(&release)), (vec![download.to_string()], vec![]));
}

/// Nor does Enter held down, which the system sends again and again.
#[test]
fn a_key_held_down_is_pressed_once() {
    let (l, release) = made_up("tab-held");
    let mut s = Screen::open(l.including_day_1());
    s.filter("latin");
    let (download, remove) = ("Scarica Alfabeto: Latino, veloce", "Togli Alfabeto: Latino, veloce");
    let id = s.focus(download);
    for after in [remove, download] {
        asked(&release);
        s.now += 1.0;
        s.key(egui::Key::Enter, true, false);
        // Held well past the end of the download, or of the removal.
        for _ in 0..3 {
            s.settle();
            for _ in 0..5 {
                s.key(egui::Key::Enter, true, true);
            }
        }
        s.settle();
        assert_eq!((s.buttons(), s.focus), (vec![after.to_string()], id));
        let files = asked(&release).iter().filter(|n| n.ends_with(".traineddata")).count();
        assert_eq!(files, usize::from(after == remove), "files downloaded");
        s.key(egui::Key::Enter, false, false);
    }
}

/// Cancel stops the download: Download is back with the keyboard on it, nothing is left on the disk, and
/// an older version stays with its two buttons. A double click on Cancel, or Enter held down, does not
/// start it again.
#[test]
fn cancel_stops_a_language() {
    let (l, release) = made_up("tab-cancel");
    let part = l.dir().join(".part-tessdata");
    let mut s = Screen::open(l.including_day_1());
    let file = "ita.fast.traineddata";
    s.filter("ital");
    let (download, cancel, update, remove) = ("Scarica Italiano, veloce", "Annulla Italiano, veloce", "Aggiorna Italiano, veloce", "Togli Italiano, veloce");
    let half_way = |s: &Screen| s.downloads.languages.first().is_some_and(|f| f.download.done.load(Ordering::Relaxed) == 3);
    let gone = |part: &std::path::Path| Wait::new().until("the files aside gone", || !part.exists());
    release.silence(&[file]);
    s.click(download);
    s.until("the first bytes", half_way);
    assert_eq!(s.buttons(), [cancel]);
    assert!(part.exists(), "nothing aside half way");
    s.click(cancel);
    assert!(s.downloads.languages.is_empty());
    asked(&release);
    s.again(download);
    assert_eq!((s.buttons(), s.downloads.languages.len()), (vec![download.to_string()], 0));
    gone(&part);

    // With the keyboard, and an older version on the disk.
    release.silence(&[]);
    s.click(download);
    s.settle();
    release.publish(&day_2(), SIGNED_2, 2);
    s.filter("latin");
    s.click("Scarica Alfabeto: Latino, veloce");
    s.settle();
    s.filter("ital");
    assert_eq!(s.buttons(), [update, remove]);
    release.silence(&[file]);
    // From Update Tab goes to Remove, as a screen reader does.
    assert_eq!(s.read_out(), [update, remove]);
    s.focus(update);
    s.key(egui::Key::Tab, true, false);
    s.key(egui::Key::Tab, false, false);
    let id = s.focus;
    assert!(s.nodes.iter().any(|(i, n)| *i == id && n.label() == Some(remove)));
    // Update gone, the keyboard is on Cancel.
    s.focus(update);
    s.now += 1.0;
    s.key(egui::Key::Enter, true, false);
    s.key(egui::Key::Enter, false, false);
    s.until("the first bytes", half_way);
    assert_eq!((s.buttons(), s.focus), (vec![cancel.to_string()], id));
    s.now += 1.0;
    s.key(egui::Key::Enter, true, false);
    for _ in 0..5 {
        s.now += 0.1;
        s.key(egui::Key::Enter, true, true);
    }
    assert_eq!((s.buttons(), s.focus, s.downloads.languages.len()), (vec![update.to_string(), remove.to_string()], id, 0));
    gone(&part);
    s.key(egui::Key::Enter, false, false);
    s.click(remove);
    s.settle();
    assert_eq!(s.buttons(), [download]);
}

/// A second click after Update, on it or on the place of Remove, neither cancels the download nor removes
/// the older version; nor does one right after Cancel, where Remove is back.
#[test]
fn a_click_after_update_removes_nothing() {
    let (l, release) = made_up("tab-update");
    let mut s = Screen::open(l.including_day_1());
    let (cancel, update, remove) = ("Annulla Italiano, veloce", "Aggiorna Italiano, veloce", "Togli Italiano, veloce");
    s.filter("ital");
    s.click("Scarica Italiano, veloce");
    s.settle();
    release.publish(&day_2(), SIGNED_2, 2);
    // The new list arrives with another language.
    s.filter("latin");
    s.click("Scarica Alfabeto: Latino, veloce");
    s.settle();
    s.filter("ital");
    release.silence(&["ita.fast.traineddata"]);
    let places = [update, remove].map(|name| s.center(name));
    for second in places {
        s.click(update);
        s.press(second);
        assert_eq!((s.buttons(), s.downloads.languages.len()), (vec![cancel.to_string()], 1));
        s.click(cancel);
        s.press(places[1]);
        s.settle();
        assert_eq!((s.buttons(), s.downloads.languages.len()), (vec![update.to_string(), remove.to_string()], 0));
    }
}

/// A click meant for Cancel that comes just as the download ends does not remove what has arrived.
#[test]
fn a_late_cancel_removes_nothing() {
    let (l, _release) = made_up("tab-late");
    let mut s = Screen::open(l.including_day_1());
    s.filter("ital");
    s.click("Scarica Italiano, veloce");
    s.settle();
    // As if it was still under way, and ended now.
    let d = Arc::new(Download::default());
    s.downloads.languages.push(Flight { key: (Quality::Fast, "ita"), total: 200, download: d.clone(), seen: false });
    s.now += 5.0;
    s.frame(Vec::new());
    assert_eq!(s.buttons(), ["Annulla Italiano, veloce"]);
    s.now += 5.0;
    *d.result.lock().unwrap() = Some(Ok(()));
    s.settle();
    s.again("Togli Italiano, veloce");
    s.settle();
    assert_eq!(s.buttons(), ["Togli Italiano, veloce"]);
    s.click("Togli Italiano, veloce");
    s.settle();
    assert_eq!(s.buttons(), ["Scarica Italiano, veloce"]);
}

/// What was here when the tab opened is at the top, under its title, alphabets too and named as such. A
/// row does not move while one looks at it: one downloaded or removed is moved when the tab opens again.
#[test]
fn rows_stay_in_their_place() {
    let (l, _release) = made_up("tab-order");
    let mut s = Screen::open(l.including_day_1());
    let first = |s: &Screen, n: usize| s.names().into_iter().take(n).map(str::to_string).collect::<Vec<_>>();
    assert_eq!(first(&s, 2), ["Afrikaans", "Albanese"]);
    for (filter, button) in [("ital", "Scarica Italiano, veloce"), ("latin", "Scarica Alfabeto: Latino, veloce"), ("bengalese", "Scarica Bengalese, migliore")] {
        s.filter(filter);
        s.click(button);
        s.settle();
    }
    s.filter("");
    assert_eq!(first(&s, 2), ["Afrikaans", "Albanese"]);
    s.filter("ital");
    assert_eq!(s.names(), ["Italiano", "Italiano (antico)"]);
    s.filter("");
    s.reopen();
    let here = ["Scaricate", "Bengalese", "Inglese", "Italiano", "Alfabeto: Latino", "Altre lingue", "Afrikaans"];
    assert_eq!(first(&s, 7), here);
    s.filter("ital");
    assert_eq!(s.names(), ["Scaricate", "Italiano", "Altre lingue", "Italiano (antico)"]);
    s.click("Togli Italiano, veloce");
    s.settle();
    assert_eq!(s.names(), ["Scaricate", "Italiano", "Altre lingue", "Italiano (antico)"]);
    s.filter("");
    assert_eq!(first(&s, 7), here);
    s.reopen();
    assert_eq!(first(&s, 6), ["Scaricate", "Bengalese", "Inglese", "Alfabeto: Latino", "Altre lingue", "Afrikaans"]);
}

/// The head of the names says what the first row seen is: the alphabets scrolled to, or alone with the
/// filter, and the languages again on the way back. The columns stay where they are.
#[test]
fn the_head_follows_the_list() {
    let (l, _release) = made_up("tab-head");
    let mut s = Screen::open(l.including_day_1());
    for (lang, language, alphabet, one) in [("it", "Lingua", "Alfabeto", "Etiope"), ("en", "Language", "Alphabet", "Ethiopic")] {
        s.i18n = I18n::new(lang);
        s.filter("");
        let head = |s: &Screen| (s.says(language), s.says(alphabet));
        let columns = |s: &Screen| s.nodes.iter().filter(|(_, n)| n.value().is_some_and(|v| ["Veloce", "Migliore", "Fast", "Best"].contains(&v))).filter_map(|(_, n)| n.bounds()).map(|b| b.x0).collect::<Vec<_>>();
        let before = columns(&s);
        assert!(!before.is_empty());
        assert_eq!(head(&s), (true, false), "{lang}");
        s.wheel(100_000.0);
        assert_eq!((head(&s), columns(&s)), ((false, true), before.clone()), "{lang}: at the end");
        // Back to the first alphabets, the last languages over them.
        s.wheel(-36.0 * ROW);
        assert_eq!(head(&s), (true, false), "{lang}: {:?}", s.texts);
        s.wheel(-100_000.0);
        assert_eq!(head(&s), (true, false), "{lang}: at the top");
        s.filter(one);
        assert_eq!(head(&s), (false, true), "{lang}: an alphabet alone, {:?}", s.texts);
        s.filter("a");
        assert_eq!(head(&s), (true, false), "{lang}: a language first");
    }
}

/// Without the OCR engine its row is over the list, with its size and Download; once it is there the row
/// says so, and is no longer shown when the tab opens again. None on a system that has no engine yet.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_engine_is_offered_while_it_is_missing() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("ocr_options::tests::the_engine_is_offered_while_it_is_missing") {
        return;
    }
    let Some(c) = crate::component::OCR else { return };
    let mut h = Harness::new(&folder("opt-ocr-engine", &["a.png"]));
    h.app.first_start = None;
    h.app.i18n = I18n::new("it");
    h.keep_painted = true;
    let shown = |h: &mut Harness, tab| {
        (h.app.options, h.app.options_tab) = (true, tab);
        h.until(|a| tab != crate::OptTab::Ocr || a.ocr_tab.read(), "the tab");
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        [&format!("Motore OCR {}", c.shown), &crate::human::size(&h.app.i18n, c.size), "Scaricato."].map(|t| h.visible(t))
    };
    assert_eq!(shown(&mut h, crate::OptTab::Ocr), [true, true, false]);
    let d = Arc::new(Download::default());
    h.app.downloads.ocr = Some(d.clone());
    crate::component::pretend_installed(&c);
    *d.result.lock().unwrap() = Some(Ok(()));
    assert_eq!(shown(&mut h, crate::OptTab::Ocr), [true, true, true], "the list must not jump");
    shown(&mut h, crate::OptTab::General);
    assert_eq!(shown(&mut h, crate::OptTab::Ocr), [false; 3]);
    assert!(h.visible("Cerca una lingua…"));
}

/// The longest names are whole, on two lines where one has no room for them, in their column and apart from
/// each other; also as alphabets among the languages already here.
#[test]
fn long_names_are_whole() {
    let (l, _release) = made_up("tab-long");
    let mut s = Screen::open(l.including_day_1());
    s.i18n = I18n::new("en");
    for here in [false, true] {
        s.tab.here = here.then(|| vec!["script-HanS_vert", "script-HanT_vert"]);
        s.filter("vertical");
        let bounds = |text: &str| s.nodes.iter().find(|(_, n)| n.value() == Some(text)).and_then(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("no {text:?} in {:?}", s.texts));
        let fast = bounds("Fast");
        let names = ["Chinese (Simplified, Vertical)", "Chinese (Traditional, Vertical)"].map(|n| bounds(&if here { format!("Alphabet: {n}") } else { n.into() }));
        assert!(names.iter().all(|b| b.x1 < fast.x0), "{names:?} over {fast:?}");
        assert!(names[0].y1 <= names[1].y0, "{names:?}");
        // In this window one line has room for them without "Alphabet".
        assert_eq!(names[0].y1 - names[0].y0 > 1.5 * (fast.y1 - fast.y0), here, "{names:?}");
    }
}

/// A download that fails says why under its language, as the add-ons do, and can be tried again; it is
/// still said after the Options were closed and opened.
#[test]
fn a_failed_download_says_why() {
    let (l, _release) = made_up("tab-fails");
    let mut s = Screen::open(l.including_day_1().without_network());
    let why = "Scaricamento non riuscito: controlla la connessione a internet.";
    s.filter("malay");
    s.click("Scarica Malayalam, migliore");
    s.settle();
    assert!(s.says(why), "{:?}", s.texts);
    assert_eq!(s.buttons(), ["Scarica Malayalam, migliore"]);
    s.reopen();
    assert!(s.says(why), "{:?}", s.texts);
}

/// Under way: the bar with how far it is, and Cancel; the keyboard that pressed Download is on it, and on
/// the button of the end.
#[test]
fn a_download_under_way() {
    let (l, _release) = made_up("tab-runs");
    let mut s = Screen::open(l.including_day_1());
    s.filter("ital");
    let name = "Scarica Italiano, veloce";
    let id = s.focus(name);
    // A download that goes on until the test ends it.
    let d = Arc::new(Download::default());
    s.downloads.languages.push(Flight { key: (Quality::Fast, "ita"), total: 200, download: d.clone(), seen: false });
    d.done.store(90, Ordering::Relaxed);
    for _ in 0..3 {
        s.frame(Vec::new());
    }
    assert!(s.downloads.languages[0].running() && s.says("45%"), "{:?}", s.texts);
    assert_eq!(s.buttons(), ["Annulla Italiano, veloce"]);
    assert_eq!(s.focus, id, "the keyboard left the language");
    assert!(s.nodes.iter().any(|(_, n)| n.value().or(n.label()) == Some("Italiano, veloce: Scaricamento: 90\u{a0}byte di 200\u{a0}byte")), "{:?}", s.nodes);
    // It ends with an error: its button is back, with the keyboard on it.
    *d.result.lock().unwrap() = Some(Err("x".into()));
    s.settle();
    assert_eq!((s.buttons(), s.focus), (vec![name.to_string()], id));
}

/// What is on the disk is read when the tab opens and after a download or a removal, not while it draws.
#[test]
fn the_disk_is_not_read_at_every_frame() {
    let (l, _release) = made_up("tab-disk");
    let file = l.folder(Quality::Fast).join("ita.traineddata");
    let mut s = Screen::open(l.including_day_1());
    s.filter("ital");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"made-up").unwrap();
    for _ in 0..5 {
        s.frame(Vec::new());
        assert!(s.tab.reading.is_none());
    }
    assert_eq!(s.buttons(), ["Scarica Italiano, veloce"]);
    s.tab.again = true;
    s.settle();
    assert_eq!(s.buttons(), ["Aggiorna Italiano, veloce", "Togli Italiano, veloce"]);
}

/// A removal while a download goes on, here or in another window, is refused and says so.
#[test]
fn nothing_is_removed_during_a_download() {
    for lang in ["it", "en"] {
        let said = kept_text(&I18n::new(lang), (Quality::Fast, "ita"), Ok(Removal::Busy)).unwrap();
        assert_eq!(said, if lang == "it" { "Uno scaricamento è ancora in corso." } else { "A download is still in progress." });
        // And one that others need says which, with commas.
        let said = kept_text(&I18n::new(lang), (Quality::Best, "eng"), Ok(Removal::Needed(vec!["ben".into(), "mal".into()]))).unwrap();
        assert_eq!(said, if lang == "it" { "Non si può togliere: serve a Bengalese, Malayalam." } else { "Can't be removed: needed by Bengali, Malayalam." });
    }
}

/// In both languages the texts of the columns have their room, the longest names are cut and not
/// drawn over them, and nothing goes past the page.
#[test]
fn nothing_goes_over_the_columns() {
    let (l, _release) = made_up("tab-room");
    let mut s = Screen::open(l.including_day_1());
    for lang in ["it", "en"] {
        s.i18n = I18n::new(lang);
        s.filter("");
        s.filter("a");
        let (ctx, i18n) = (s.ctx.clone(), &s.i18n);
        crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| {
            let look = Look::new(ui, i18n);
            let (name, columns) = look.split(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(556.0, ROW)));
            assert!(name.width() > 150.0, "{lang}: {} points for the names", name.width());
            assert!(name.right() < columns[0].left() && columns[0].right() < columns[1].left(), "{lang}");
        });
    }
}

/// Fast and Best are two boxes apart from each other, and in every row, whatever its state, what is said
/// of a file is in the box of its button, next to it.
#[test]
fn each_version_is_in_its_box() {
    let (l, _release) = made_up("tab-boxes");
    let mut s = Screen::open(l.including_day_1());
    // Made-up sizes, from the shortest to the widest.
    for (lang, filter) in [("it", "ital"), ("en", "ital")] {
        s.i18n = I18n::new(lang);
        for state in [State::Missing, State::Ready] {
            for bytes in [1, 200 << 20] {
                for code in ["ita", "ita_old"] {
                    for quality in [Quality::Fast, Quality::Best] {
                        s.tab.files.as_mut().unwrap().insert((quality, code), (state, bytes));
                    }
                }
                s.filter(filter);
                let said = if state == State::Ready { s.i18n.t("opt-ocr-downloaded") } else { crate::human::size(&s.i18n, bytes) };
                let [fast, best] = s.boxes[..] else { panic!("{lang}: the boxes are {:?}", s.boxes) };
                assert!(fast.right() + 8.0 <= best.left(), "{lang}: {fast:?} and {best:?} touch");
                let found = |role, is: &dyn Fn(&accesskit::Node) -> bool| s.nodes.iter().filter(|(_, n)| n.role() == role && is(n)).filter_map(|(_, n)| n.bounds()).map(|b| egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32))).collect::<Vec<_>>();
                let buttons = found(accesskit::Role::Button, &|_| true);
                let texts = found(accesskit::Role::Label, &|n| n.value() == Some(said.as_str()));
                assert_eq!((buttons.len(), texts.len()), (4, 4), "{lang}, {said}: two rows of two");
                for b in &buttons {
                    let inside = [fast, best].into_iter().find(|f| f.contains_rect(*b)).unwrap_or_else(|| panic!("{lang}: {b:?} out of {fast:?} and {best:?}"));
                    let own: Vec<_> = texts.iter().filter(|t| inside.contains_rect(**t) && b.y_range().contains(t.center().y)).collect();
                    assert!(own.len() == 1 && (0.0..=GAP + 1.0).contains(&(b.left() - own[0].right())), "{lang}, {said}: {own:?} beside {b:?}");
                }
            }
        }
    }
}

/// The window of the Options is as large on this tab as on the others, in both languages, and in the
/// smallest window of EyeCanSee the page stays inside it. Nothing of the tab is over its edges.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_window_keeps_its_size() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("ocr_options::tests::the_window_keeps_its_size") {
        return;
    }
    let mut h = Harness::new(&folder("opt-ocr-size", &["a.png"]));
    h.app.options = true;
    for (lang, size) in ["it", "en"].into_iter().flat_map(|l| [(l, egui::vec2(1280.0, 800.0)), (l, egui::Vec2::from(crate::frame::LEAST_WINDOW))]) {
        h.app.i18n = I18n::new(lang);
        h.size = size;
        let window = |h: &mut Harness, tab| {
            h.app.options_tab = tab;
            h.until(|a| tab != crate::OptTab::Ocr || a.ocr_tab.read(), "the tab");
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            h.ctx.memory(|m| m.area_rect(egui::Id::unique("options"))).expect("no Options window")
        };
        h.app.ocr_tab = Tab::filtered("ital");
        let (general, ocr) = (window(&mut h, crate::OptTab::General), window(&mut h, crate::OptTab::Ocr));
        assert_eq!(general.size(), ocr.size(), "{lang} {size:?}");
        let rects = h.ctx.viewport(|v| v.prev_pass.widgets.layers().filter(|(l, _)| l.order == egui::Order::Middle).flat_map(|(_, w)| w.iter().map(|w| w.rect)).collect::<Vec<_>>());
        let right = rects.iter().map(|r| r.right()).fold(0.0, f32::max);
        assert!(right <= ocr.right(), "{lang} {size:?}: a control up to {right}, past {}", ocr.right());
    }
}
