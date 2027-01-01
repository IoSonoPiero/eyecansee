//! Options > OCR (#507): the languages of the text recognition, each in its two versions, to download,
//! update or remove (Piero, 1/1/2027: `notes/bozze/finestra-ocr.md`, drawing 2). A field that filters
//! while one types, those already here under a title of their own, the other languages, then the
//! alphabets under theirs; over all of them the OCR engine, while it is missing. Opening it asks nothing of
//! the network: the sizes come from the list there is (`Languages::known`). What is on the disk is read in
//! a thread, when the tab opens and again when a download or a removal ends, never while it draws.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;

use crate::addons_ui::{CANCEL, on_purpose};
use crate::component::{Addon, Download, Have};
use crate::downloads::Downloads;
use crate::i18n::I18n;
use crate::ocr_langs::names::{self, Named};
use crate::ocr_langs::{Languages, Quality, Removal, State};

#[cfg(test)]
mod tests;

/// The two columns, with the id of their heads.
const COLUMNS: [(Quality, &str); 2] = [(Quality::Fast, "opt-ocr-fast"), (Quality::Best, "opt-ocr-best")];
/// Height of a row, and of its buttons.
const ROW: f32 = 28.0;
const BUTTON: f32 = 24.0;
/// Between the size and its button, from the edge of a box to what is in it, and between the two boxes.
const GAP: f32 = 8.0;
const INSIDE: f32 = 6.0;
const BETWEEN: f32 = 12.0;
/// Removes a file: the Fluent id of its button.
const REMOVE: &str = "opt-resize-remove";
/// Side of the triangle of a warning.
const WARNING: f32 = 14.0;

/// A file of a language: its version and its code.
pub(crate) type Key = (Quality, &'static str);

/// A download of a language, under way or ended: in `App::downloads`, as it goes on after the Options
/// close.
pub(crate) struct Flight {
    key: Key,
    /// The bytes it takes, the languages it loads too.
    total: u64,
    download: Arc<Download>,
    /// It ended, and the disk was read again for it, or is going to be.
    seen: bool,
}

impl Flight {
    /// The download of `key`, `total` bytes, started.
    pub(crate) fn start(ctx: &egui::Context, languages: &Arc<Languages>, key: Key, total: u64) -> Flight {
        log!("ocr: downloading the language {key:?}");
        let repaint = ctx.clone();
        Flight { key, total, download: crate::ocr_langs::start(languages.clone(), key.0, key.1, move || repaint.request_repaint()), seen: false }
    }

    pub(crate) fn key(&self) -> Key {
        self.key
    }

    pub(crate) fn running(&self) -> bool {
        self.download.result.lock().unwrap().is_none()
    }

    /// The bytes that came, and all of them.
    pub(crate) fn bytes(&self) -> (u64, u64) {
        (self.download.done.load(Ordering::Relaxed), self.total)
    }

    /// The user's Cancel (`Download::cancel`).
    pub(crate) fn cancel(&self) -> bool {
        self.download.cancel()
    }

    /// Made up: one that never ends, no network reached.
    #[cfg(test)]
    pub(crate) fn forever() -> Flight {
        Flight { key: (Quality::Fast, "ita"), total: 1, download: Arc::default(), seen: false }
    }

    /// Made up, of `key`: the test that holds `download` says how it goes.
    #[cfg(all(test, feature = "pdf", target_os = "linux"))]
    pub(crate) fn made_up(key: Key, total: u64, download: Arc<Download>) -> Flight {
        Flight { key, total, download, seen: false }
    }

    pub(crate) fn error(&self) -> Option<String> {
        self.download.result.lock().unwrap().clone()?.err()
    }
}

/// What the thread found: each file, with the bytes to download for it; and the removals that did not go
/// as asked.
#[derive(Default)]
struct Read {
    files: HashMap<Key, (State, u64)>,
    kept: Vec<(Key, Result<Removal, String>)>,
}

/// The names of the two lists, in alphabetical order, in the language `of`.
struct Names {
    of: &'static str,
    languages: Vec<Named>,
    alphabets: Vec<Named>,
}

/// What was pressed in a row.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Download(Key, u64),
    Remove(Key),
    Cancel(Key),
}

/// The groups of the list, in their order: what was here when the tab opened, languages and alphabets; the
/// other languages; the other alphabets.
type Groups<'a> = [Vec<&'a Named>; 3];
const HERE: usize = 0;
const ALPHABETS: usize = 2;

/// The tab, while it is shown.
#[derive(Default)]
pub(crate) struct Tab {
    /// The OCR engine, if it was missing when the tab opened. Once downloaded its row says so until the
    /// tab is opened again: gone at once, the list under it would jump.
    engine: Option<Option<(Addon, Have)>>,
    /// Inside, `None`: this system has no folder for the app's data.
    languages: Option<Option<Arc<Languages>>>,
    names: Option<Names>,
    filter: String,
    files: Option<HashMap<Key, (State, u64)>>,
    /// The codes here when the tab opened, which stay at the top until it is opened again (Piero,
    /// 1/1/2027: a row does not move while one looks at it).
    here: Option<Vec<&'static str>>,
    /// The first row seen is one of the alphabets: the head of the names says so.
    alphabets_first: bool,
    /// Why the last Remove of a file did not remove it.
    kept: HashMap<Key, String>,
    reading: Option<Receiver<Read>>,
    /// The disk is to be read again, after these removals, once the thread at work has ended.
    again: bool,
    removing: Vec<Key>,
}

impl Tab {
    /// The tab on the languages of a test, the engine there.
    #[cfg(test)]
    fn with(languages: Languages) -> Self {
        Tab { languages: Some(Some(Arc::new(languages))), engine: Some(None), ..Default::default() }
    }

    /// Another tab of the Options is shown: this one starts again when it is back, but for the filter.
    pub(crate) fn left(&mut self) {
        if self.engine.is_some() {
            *self = Tab { languages: self.languages.take(), filter: std::mem::take(&mut self.filter), removing: std::mem::take(&mut self.removing), ..Default::default() };
        }
    }

    /// The tab filtered by `filter`, for the tests of the window of the Options; `read` once its rows are
    /// there.
    #[cfg(test)]
    pub(crate) fn filtered(filter: &str) -> Self {
        Tab { filter: filter.into(), ..Default::default() }
    }

    #[cfg(test)]
    pub(crate) fn read(&self) -> bool {
        self.files.is_some()
    }

    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, downloads: &mut Downloads, i18n: &I18n) {
        let Some(languages) = self.languages.get_or_insert_with(|| Languages::here().map(Arc::new)).clone() else {
            return warning(ui, &crate::addons_ui::failed_text(i18n, &crate::fault::said("download-no-data-folder", "")));
        };
        if let Some((a, have)) = self.engine.get_or_insert_with(engine_missing) {
            if let Some(what) = crate::addons_ui::row(ui, (a, have), downloads.get(a.component.kind), i18n, crate::addons_ui::Control::Button) {
                downloads.pressed(a.component, what, ui.ctx());
            }
            ui.add_space(8.0);
        }
        self.follow(ui.ctx(), &languages, &mut downloads.languages, i18n);
        let hint = i18n.t("opt-ocr-search");
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(&hint).desired_width(f32::INFINITY)).accessible_name(&hint);
        ui.add_space(4.0);
        if let Some(press) = self.list(ui, &downloads.languages, i18n) {
            self.pressed(ui.ctx(), press, &languages, &mut downloads.languages);
        }
    }

    /// The list, once the disk was read; what was pressed.
    fn list(&mut self, ui: &mut egui::Ui, flights: &[Flight], i18n: &I18n) -> Option<Press> {
        let Some(files) = &self.files else {
            ui.spinner();
            return None;
        };
        if self.names.as_ref().is_none_or(|n| n.of != i18n.code) {
            self.names = Some(Names { of: i18n.code, languages: names::languages(i18n), alphabets: names::alphabets(i18n) });
        }
        let names = self.names.as_ref()?;
        let on_disk = |code: &&str| COLUMNS.iter().any(|(quality, _)| files.iter().any(|(key, (state, _))| *key == (*quality, *code) && *state != State::Missing));
        let here = self.here.get_or_insert_with(|| names::codes().filter(on_disk).collect());
        let [languages, alphabets] = [&names.languages, &names.alphabets].map(|n| names::filtered(n, &self.filter).into_iter().partition::<Vec<_>, _>(|n| here.contains(&n.code)));
        let groups = [[languages.0, alphabets.0].concat(), languages.1, alphabets.1];
        let page = Page { i18n, files, kept: &self.kept, flights, look: Look::new(ui, i18n), some_here: !here.is_empty() };
        let (pressed, first) = page.ui(ui, &groups, self.alphabets_first);
        let alphabets_first = first == Some(ALPHABETS);
        if alphabets_first != self.alphabets_first {
            self.alphabets_first = alphabets_first;
            ui.ctx().request_repaint();
        }
        pressed
    }

    fn pressed(&mut self, ctx: &egui::Context, press: Press, languages: &Arc<Languages>, flights: &mut Vec<Flight>) {
        match press {
            Press::Download(key, total) => {
                self.kept.clear();
                flights.retain(|f| f.key != key);
                flights.push(Flight::start(ctx, languages, key, total));
            }
            Press::Remove(key) => {
                self.kept.clear();
                self.removing.push(key);
            }
            // Forgotten at once, as if never started; one already going in its place ends by itself.
            Press::Cancel(key) => {
                log!("options: the download of the language {key:?} cancelled");
                flights.retain(|f| f.key != key || !f.download.cancel());
            }
        }
        ctx.request_repaint();
    }

    /// What the thread read is taken, and another starts when there is something new to read or to
    /// remove.
    fn follow(&mut self, ctx: &egui::Context, languages: &Arc<Languages>, flights: &mut Vec<Flight>, i18n: &I18n) {
        self.again |= self.files.is_none() && self.reading.is_none();
        for f in flights.iter_mut().filter(|f| !f.seen && !f.running()) {
            f.seen = true;
            self.again = true;
        }
        match self.reading.as_ref().map(Receiver::try_recv) {
            Some(Ok(read)) => {
                self.reading = None;
                self.kept.extend(read.kept.into_iter().filter_map(|(key, r)| Some((key, kept_text(i18n, key, r)?))));
                // One that ended is shown by its file, unless it ended after this was read; one that
                // failed stays until its file is there.
                if !self.again {
                    flights.retain(|f| f.running() || f.error().is_some() && read.files.get(&f.key).is_none_or(|(state, _)| *state != State::Ready));
                }
                self.files = Some(read.files);
            }
            // The thread stopped without an answer: the names are there, with nothing to press.
            Some(Err(TryRecvError::Disconnected)) => {
                self.reading = None;
                self.files.get_or_insert_default();
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if self.reading.is_none() && (self.again || !self.removing.is_empty()) {
            self.again = false;
            let (tx, rx) = channel();
            let (languages, removing, ctx) = (languages.clone(), std::mem::take(&mut self.removing), ctx.clone());
            crate::logging::spawn_named("ocr-languages", move || {
                let _ = tx.send(read(&languages, removing));
                ctx.request_repaint();
            });
            self.reading = Some(rx);
        }
    }
}

/// The OCR engine and where it is, when there is none to use and this system has one to download.
fn engine_missing() -> Option<(Addon, Have)> {
    let engine = crate::component::OCR.filter(|_| !crate::ocr_engine::available())?;
    let row = crate::component::addons().into_iter().find(|a| a.component.kind == engine.kind)?;
    Some((row, crate::component::have(&row)))
}

/// `removing` removed, then where every language and alphabet is.
fn read(languages: &Languages, removing: Vec<Key>) -> Read {
    let kept = removing.into_iter().map(|key| (key, languages.remove(key.0, key.1))).collect();
    let list = languages.known();
    let file = |key: Key| {
        let state = languages.state(list.as_ref(), key.0, key.1);
        (key, (state, list.as_ref().map_or(0, |l| languages.to_download(l, key.0, key.1))))
    };
    Read { files: names::codes().flat_map(|code| COLUMNS.map(|(quality, _)| file((quality, code)))).collect(), kept }
}

/// Why a file is still there after Remove; `None`: it is not.
fn kept_text(i18n: &I18n, key: Key, removal: Result<Removal, String>) -> Option<String> {
    match removal {
        Ok(Removal::Done) => None,
        Ok(Removal::Needed(codes)) => {
            let names: Vec<String> = codes.iter().map(|code| names::name_anywhere(i18n, code)).collect();
            Some(i18n.t_args("opt-ocr-needed", &[("languages", &names.join(", "))]))
        }
        // The first sentence of the question of the ✕; the others are about closing.
        Ok(Removal::Busy) => crate::save_dialogs::plain(&i18n.t("quit-download-ask")).lines().next().map(str::to_string),
        Err(e) => {
            log!("options: the language {key:?} not removed: {e:?}");
            Some(crate::update::error_detail(i18n, &e))
        }
    }
}

/// A line of warning, as the error of an add-on: cut where the room ends, whole under the pointer.
fn warning(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        crate::theme::warning_icon(ui, WARNING);
        crate::theme::one_line(ui, text, text);
    });
}

/// The widths of a column, the same for both: the widest text that can be in it, and the widest button.
struct Look {
    said: f32,
    button: f32,
}

impl Look {
    fn new(ui: &egui::Ui, i18n: &I18n) -> Look {
        // As wide as a button with it, without the 4 points that a field has for its cursor: the names
        // need them.
        let wide = |text: &str| crate::theme::hint_width(ui, text) - 4.0;
        let widest = |texts: [String; 2]| texts.iter().map(|t| wide(t)).fold(0.0, f32::max);
        let button = |id: &str| wide(&i18n.t(id));
        // The largest file of today is 97 MB (1/1/2027); the size of two together may be more.
        let size = crate::human::size(i18n, 200 << 20);
        // Update too, on the left of Remove.
        Look { said: widest([i18n.t("opt-ocr-downloaded"), size]).max(button("addon-update")), button: ["addon-download", "addon-update", REMOVE, CANCEL].map(button).into_iter().fold(0.0, f32::max) }
    }

    fn column(&self) -> f32 {
        self.said + GAP + self.button
    }

    /// The name's place in `row`, and the one of each column, inside its box.
    fn split(&self, row: egui::Rect) -> (egui::Rect, [egui::Rect; 2]) {
        let boxes = self.boxes(row);
        (row.with_max_x(boxes[0].left() - GAP), boxes.map(|b| b.shrink2(egui::vec2(INSIDE, 0.0))))
    }

    /// The boxes of the two columns, as high as `row`.
    fn boxes(&self, row: egui::Rect) -> [egui::Rect; 2] {
        let width = self.column() + 2.0 * INSIDE;
        let best = row.with_min_x(row.right() - width);
        [best.translate(egui::vec2(-width - BETWEEN, 0.0)), best]
    }
}

/// What the lists are drawn from.
struct Page<'a> {
    i18n: &'a I18n,
    files: &'a HashMap<Key, (State, u64)>,
    kept: &'a HashMap<Key, String>,
    flights: &'a [Flight],
    look: Look,
    /// Something was here when the tab opened: the other languages have a title too.
    some_here: bool,
}

impl Page<'_> {
    /// The heads, which stay, and the `groups` found; what was pressed, and the group of the first row
    /// seen. `alphabets`: the one of the last frame was of the alphabets.
    fn ui(&self, ui: &mut egui::Ui, groups: &Groups, alphabets: bool) -> (Option<Press>, Option<usize>) {
        if groups.iter().all(Vec::is_empty) {
            ui.weak(self.i18n.t("pdf-find-none"));
            return (None, None);
        }
        // The rows leave the scroll bar its room also when it is not there: they stay under their heads.
        let width = ui.available_width() - egui::style::ScrollStyle::solid().allocated_width();
        let (behind, corner) = (ui.painter().add(egui::Shape::Noop), ui.cursor().min);
        let room = self.look.split(egui::Rect::from_min_size(corner, egui::vec2(width, ROW))).0.width();
        ui.spacing_mut().item_spacing.y = 0.0;
        self.heads(ui, width, if alphabets { "opt-ocr-alphabet" } else { "opt-ocr-language" });
        let (mut pressed, mut first) = (None, None);
        let area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        let shown = crate::theme::unfaded_bars_shown(ui, area, |ui| {
            ui.set_max_width(width);
            ui.add_space(6.0);
            let (start, seen) = (ui.cursor().top(), ui.clip_rect().top() + ROW / 4.0);
            let titles = [Some("opt-ocr-here"), self.some_here.then_some("opt-ocr-others"), Some("opt-ocr-alphabets")];
            for (i, names) in groups.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
                if let Some(title) = titles[i] {
                    ui.add_space(if ui.cursor().top() > start { 12.0 } else { 0.0 });
                    // As wide as the names: the boxes go on beside it.
                    ui.scope(|ui| {
                        ui.set_max_width(room);
                        ui.label(bold(self.i18n.t(title)));
                    });
                    ui.add_space(4.0);
                }
                for named in names {
                    pressed = self.row(ui, named, i == HERE).or(pressed);
                    if first.is_none() && ui.cursor().top() > seen {
                        first = Some(i);
                    }
                }
            }
            ui.add_space(4.0);
            crate::confirm::follow_focus(ui);
        });
        let bottom = shown.inner_rect.top() + shown.content_size.y.min(shown.inner_rect.height());
        self.boxes(ui, behind, egui::Rect::from_min_max(corner, egui::pos2(corner.x + width, bottom)));
        (pressed, first)
    }

    /// The boxes of the two columns, as high as `all`: the heads and the rows seen. They are still, and
    /// the rows scroll over them: the fill is `behind` these, the edge over those cut at the bottom.
    fn boxes(&self, ui: &egui::Ui, behind: egui::layers::ShapeIdx, all: egui::Rect) {
        let card = crate::theme::card(ui.visuals());
        let drawn = |fill| {
            let boxes = self.look.boxes(all).map(|b| egui::epaint::RectShape::new(b, card.corner_radius, fill, card.stroke, egui::StrokeKind::Inside).into());
            egui::Shape::Vec(boxes.to_vec())
        };
        ui.painter().set(behind, drawn(card.fill));
        ui.painter().add(drawn(egui::Color32::TRANSPARENT));
    }

    fn heads(&self, ui: &mut egui::Ui, width: f32, names: &str) {
        let (row, _) = ui.allocate_exact_size(egui::vec2(width, ui.text_style_height(&egui::TextStyle::Body) + 10.0), egui::Sense::hover());
        let (name, columns) = self.look.split(row);
        for (i, (place, id)) in [(name, names), (columns[0], COLUMNS[0].1), (columns[1], COLUMNS[1].1)].into_iter().enumerate() {
            at(ui, place, ("head", i)).label(bold(self.i18n.t(id)));
        }
        let [fast, best] = self.look.boxes(row);
        for place in [name, fast.shrink(1.0), best.shrink(1.0)] {
            ui.painter().hline(place.x_range(), row.bottom(), ui.visuals().widgets.noninteractive.bg_stroke);
        }
        // The rows go under the line.
        ui.add_space(1.0);
    }

    /// A language: its name, the two columns, and under them what did not go as asked. `together`: among
    /// languages and alphabets, where an alphabet says that it is one.
    fn row(&self, ui: &mut egui::Ui, named: &Named, together: bool) -> Option<Press> {
        let anywhere = names::name_anywhere(self.i18n, named.code);
        let shown = if together { &anywhere } else { &named.name };
        // A long name goes on a second line, and its row is taller.
        let size = egui::vec2(ui.available_width(), ROW);
        let room = self.look.split(egui::Rect::from_min_size(egui::Pos2::ZERO, size)).0.width();
        let text = ui.painter().layout(shown.clone(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color(), room);
        let (row, _) = ui.allocate_exact_size(egui::vec2(size.x, ROW.max(text.size().y + 4.0)), egui::Sense::hover());
        let (name, columns) = self.look.split(row);
        if ui.is_rect_visible(row) {
            at(ui, name, named.code).label(text);
        }
        let mut pressed = None;
        let mut said: Vec<String> = Vec::new();
        for ((quality, head), place) in COLUMNS.into_iter().zip(columns) {
            let key = (quality, named.code);
            let flight = self.flights.iter().find(|f| f.key == key);
            let error = flight.and_then(Flight::error).map(|e| crate::addons_ui::failed_text(self.i18n, &e));
            let trouble = self.kept.get(&key).cloned().or(error);
            let who = Who { name: anywhere.clone(), quality: self.i18n.t(head).to_lowercase() };
            pressed = self.file(ui, place, key, (flight, trouble.is_some()), &who).or(pressed);
            said.extend(trouble.filter(|t| !said.contains(t)));
        }
        for text in said {
            self.trouble(ui, room, text);
            ui.add_space(4.0);
        }
        pressed
    }

    /// What did not go as asked, under the name and as wide (`room`), the boxes beside it: on eight
    /// lines at most (an error of the network may be long), whole under the pointer.
    fn trouble(&self, ui: &mut egui::Ui, room: f32, text: String) {
        ui.horizontal_top(|ui| {
            crate::theme::warning_icon(ui, WARNING);
            let room = room - WARNING - ui.spacing().item_spacing.x;
            let mut job = egui::text::LayoutJob::simple(text.clone(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color(), room);
            job.wrap.max_rows = 8;
            let lines = ui.painter().layout_job(job);
            ui.label(lines).on_hover_text(text);
        });
    }

    /// A version of a language: how large it is, or that it is here, and its button; an older one has
    /// Update and Remove, always the last; under way, the bar and Cancel. The buttons are always drawn, out of sight too:
    /// the keyboard goes through all of them.
    fn file(&self, ui: &mut egui::Ui, place: egui::Rect, key: Key, (flight, trouble): (Option<&Flight>, bool), who: &Who) -> Option<Press> {
        let said = place.with_max_x(place.left() + self.look.said);
        // The same id whatever the button is: the keyboard that pressed it is on the next one.
        let button = |ui: &mut egui::Ui, room: egui::Rect, which: &str| {
            let rect = egui::Rect::from_center_size(room.center(), egui::vec2(room.width(), BUTTON));
            let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
            ui.new_child(egui::UiBuilder::new().scope_id(ui.scope_id().with((key, which))).max_rect(rect).layout(layout))
        };
        // Made after what is on its left: the screen reader and Tab follow the screen.
        let last = |ui: &mut egui::Ui| button(ui, place.with_min_x(place.right() - self.look.button), "button");
        if let Some(f) = flight.filter(|f| f.running()) {
            self.progress(ui, said, f, who);
            return self.button(&mut last(ui), CANCEL, who).1.then_some(Press::Cancel(key));
        }
        let (state, bytes) = self.files.get(&key).copied().unwrap_or((State::Missing, 0));
        // Just arrived: here, before the disk is read again. No button, but its place keeps the keyboard.
        if flight.is_some_and(|f| f.error().is_none()) {
            let text = self.i18n.t("opt-ocr-downloaded");
            let right = last(ui);
            let r = right.interact(place, right.next_auto_id(), egui::Sense::focusable_noninteractive());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}, {}: {text}", who.name, who.quality)));
            self.said(ui, said, key, &text, trouble);
            return None;
        }
        if state == State::Ready {
            self.said(ui, said, key, &self.i18n.t("opt-ocr-downloaded"), trouble);
            return self.button(&mut last(ui), REMOVE, who).1.then_some(Press::Remove(key));
        }
        // Not in the list: nothing to download.
        if bytes == 0 {
            return None;
        }
        let size = crate::human::size(self.i18n, bytes);
        if state == State::Missing {
            self.said(ui, said, key, &size, trouble);
            return self.button(&mut last(ui), "addon-download", who).1.then_some(Press::Download(key, bytes));
        }
        let (update, pressed) = self.button(&mut button(ui, said, "older"), "addon-update", who);
        let (remove, removed) = self.button(&mut last(ui), REMOVE, who);
        if pressed {
            // Update goes: the keyboard on it goes on to Cancel, which takes the place of Remove.
            if update.has_focus() {
                remove.request_focus();
            }
            return Some(Press::Download(key, bytes));
        }
        update.on_hover_text(size);
        removed.then_some(Press::Remove(key))
    }

    /// The button `id` of a file, and whether it was pressed.
    fn button(&self, ui: &mut egui::Ui, id: &'static str, who: &Who) -> (egui::Response, bool) {
        let text = self.i18n.t(id);
        let r = ui.add(egui::Button::new(&text).wrap_mode(egui::TextWrapMode::Extend));
        let r = r.accessible_name(self.i18n.t_args("opt-ocr-button", &[("button", &text), ("language", &who.name), ("quality", &who.quality)]));
        let pressed = on_purpose(&r, id);
        (r, pressed)
    }

    /// What is on the left of a button, next to it.
    fn said(&self, ui: &mut egui::Ui, place: egui::Rect, key: Key, text: &str, trouble: bool) {
        if ui.is_rect_visible(place) {
            at(ui, place, (key, "said")).with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.weak(text);
                if trouble {
                    crate::theme::warning_icon(ui, WARNING);
                }
            });
        }
    }

    /// How far a download is: the bar of the add-ons, and their sentence under the pointer.
    fn progress(&self, ui: &mut egui::Ui, place: egui::Rect, f: &Flight, who: &Who) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        let done = f.download.done.load(Ordering::Relaxed).min(f.total);
        let part = done as f32 / f.total.max(1) as f32;
        let text = crate::addons_ui::progress_text(self.i18n, done, f.total);
        at(ui, place, (f.key, "progress")).with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(format!("{:.0}%", (part * 100.0).floor()));
            ui.add_space(4.0);
            let bar = egui::ProgressBar::new(part).desired_width(ui.available_width()).desired_height(6.0).fill(crate::theme::accent(ui.visuals()));
            ui.add(bar);
        });
        let r = ui.interact(place, ui.scope_id().with((f.key, "how far")), egui::Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}, {}: {text}", who.name, who.quality)));
        r.on_hover_text(text);
    }
}

/// How a screen reader names a file: its language, and its version as in the middle of a sentence.
struct Who {
    name: String,
    quality: String,
}

fn bold(text: String) -> egui::RichText {
    egui::RichText::new(text).family(egui::FontFamily::Name(crate::BOLD.into()))
}

/// A child of `ui` in `place`, its contents in the middle of the height: what it holds has the same id
/// whatever the filter leaves before it, so the keyboard stays on a button.
fn at(ui: &mut egui::Ui, place: egui::Rect, salt: impl std::hash::Hash + std::fmt::Debug) -> egui::Ui {
    let id = ui.scope_id().with(salt);
    ui.new_child(egui::UiBuilder::new().scope_id(id).max_rect(place).layout(egui::Layout::left_to_right(egui::Align::Center)))
}
