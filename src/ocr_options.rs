//! Options > OCR (#507): the languages of the text recognition, each in its two versions, to download,
//! update or remove: a light table, a cell to press for each version (Piero, 1/1/2027, drawing A1). A
//! field that filters while one types, those already here under a title of their own, the other languages,
//! then the alphabets under theirs; over all of them the OCR engine, while it is missing. Opening it asks
//! nothing of the network: the sizes come from the list there is (`Languages::known`). What is on the disk
//! is read in a thread, when the tab opens and again when a download or a removal ends, never while it
//! draws.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;

use crate::addons_ui::on_purpose;
use crate::component::{Addon, Download, Have};
use crate::downloads::Downloads;
use crate::i18n::I18n;
use crate::icons::Line;
use crate::ocr_langs::names::{self, Named};
use crate::ocr_langs::{Languages, Quality, Removal, State};

#[cfg(test)]
mod tests;

/// The two columns, with the id of their heads.
const COLUMNS: [(Quality, &str); 2] = [(Quality::Fast, "opt-ocr-fast"), (Quality::Best, "opt-ocr-best")];
/// Height of the heads, of a row, and of its cells.
const HEADS: f32 = 30.0;
const ROW: f32 = 34.0;
const CELL: f32 = 26.0;
/// Width of Update, at the left of a cell.
const UPDATE: f32 = 30.0;
/// Side of an icon, and of the triangle of a warning.
const ICON: f32 = 14.0;
/// Between an icon and its text, from the edge of a cell to what is in it, and between the cells.
const GAP: f32 = 4.0;
const INSIDE: f32 = 8.0;
const BETWEEN: f32 = 8.0;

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
        let page = Page { i18n, files, kept: &self.kept, flights, cell: cell_width(ui, i18n), some_here: !here.is_empty() };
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
        crate::theme::warning_icon(ui, ICON);
        crate::theme::one_line(ui, text, text);
    });
}

/// What a part of a cell shows, and asks when it is pressed.
#[derive(Clone, Copy)]
enum Shown {
    /// Not here, of these bytes: downloads it.
    Size(u64),
    /// Here: removes it.
    Here,
    /// The list has another file for it: downloads that.
    Older,
    /// Under way, the bytes that came and all of them: cancels it.
    Coming(u64, u64),
}

/// The width of a cell, whatever it shows: a warning, an arrow and the widest size.
fn cell_width(ui: &egui::Ui, i18n: &I18n) -> f32 {
    // The largest file of today is 97 MB (1/1/2027); the size of two together may be more.
    let size = ink(ui, crate::human::size(i18n, 200 << 20), egui::Color32::WHITE);
    2.0 * (INSIDE + ICON + GAP) + size.size().x
}

/// The name's place in `row`, and its two cells, `cell` wide.
fn split(row: egui::Rect, cell: f32) -> (egui::Rect, [egui::Rect; 2]) {
    let best = egui::Rect::from_min_max(egui::pos2(row.right() - cell, row.center().y - CELL / 2.0), egui::pos2(row.right(), row.center().y + CELL / 2.0));
    let fast = best.translate(egui::vec2(-cell - BETWEEN, 0.0));
    (row.with_max_x(fast.left() - BETWEEN), [fast, best])
}

/// What the lists are drawn from.
struct Page<'a> {
    i18n: &'a I18n,
    files: &'a HashMap<Key, (State, u64)>,
    kept: &'a HashMap<Key, String>,
    flights: &'a [Flight],
    /// The width of a cell.
    cell: f32,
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
        ui.spacing_mut().item_spacing.y = 0.0;
        self.heads(ui, width, if alphabets { "opt-ocr-alphabet" } else { "opt-ocr-language" });
        let (mut pressed, mut first) = (None, None);
        crate::theme::solid_bars(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), |ui| {
            ui.set_max_width(width);
            let seen = ui.clip_rect().top() + ROW / 4.0;
            let titles = [Some("opt-ocr-here"), self.some_here.then_some("opt-ocr-others"), Some("opt-ocr-alphabets")];
            for (i, names) in groups.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
                if let Some(title) = titles[i] {
                    ui.add_space(12.0);
                    ui.label(bold(self.i18n.t(title)));
                    ui.add_space(2.0);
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
        (pressed, first)
    }

    /// The heads, each column's in the middle over its cells, and the line under them.
    fn heads(&self, ui: &mut egui::Ui, width: f32, names: &str) {
        let (row, _) = ui.allocate_exact_size(egui::vec2(width, HEADS), egui::Sense::hover());
        let (name, cells) = split(row, self.cell);
        at(ui, name, "head").label(bold(self.i18n.t(names)));
        for ((quality, id), cell) in COLUMNS.into_iter().zip(cells) {
            at(ui, cell, ("head", quality)).centered_and_justified(|ui| ui.label(bold(self.i18n.t(id))));
        }
        // The rows go under the line.
        ui.add_space(1.0);
        ui.painter().hline(row.x_range(), row.bottom() + 0.5, ui.visuals().widgets.inactive.bg_stroke);
    }

    /// A language: its name, its two cells, under them what did not go as asked, and a thin line.
    /// `together`: among languages and alphabets, where an alphabet says that it is one.
    fn row(&self, ui: &mut egui::Ui, named: &Named, together: bool) -> Option<Press> {
        let anywhere = names::name_anywhere(self.i18n, named.code);
        let shown = if together { &anywhere } else { &named.name };
        // A long name goes on a second line, and its row is taller.
        let size = egui::vec2(ui.available_width(), ROW);
        let room = split(egui::Rect::from_min_size(egui::Pos2::ZERO, size), self.cell).0.width();
        let text = ui.painter().layout(shown.clone(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color(), room);
        let (row, _) = ui.allocate_exact_size(egui::vec2(size.x, ROW.max(text.size().y + 8.0)), egui::Sense::hover());
        let (name, cells) = split(row, self.cell);
        if ui.is_rect_visible(row) {
            at(ui, name, named.code).label(text);
        }
        let mut pressed = None;
        let mut said: Vec<String> = Vec::new();
        for ((quality, head), cell) in COLUMNS.into_iter().zip(cells) {
            let key = (quality, named.code);
            let flight = self.flights.iter().find(|f| f.key == key);
            let error = flight.and_then(Flight::error).map(|e| crate::addons_ui::failed_text(self.i18n, &e));
            let trouble = self.kept.get(&key).cloned().or(error);
            pressed = self.file(ui, cell, key, (flight, trouble.is_some()), (&anywhere, &self.i18n.t(head))).or(pressed);
            said.extend(trouble.filter(|t| !said.contains(t)));
        }
        for text in said {
            self.trouble(ui, text);
            ui.add_space(6.0);
        }
        ui.painter().hline(row.x_range(), ui.cursor().top() - 0.5, ui.visuals().widgets.noninteractive.bg_stroke);
        pressed
    }

    /// What did not go as asked, under the name: on eight lines at most (an error of the network may be
    /// long), whole under the pointer.
    fn trouble(&self, ui: &mut egui::Ui, text: String) {
        ui.horizontal_top(|ui| {
            crate::theme::warning_icon(ui, ICON);
            let room = ui.available_width();
            let mut job = egui::text::LayoutJob::simple(text.clone(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color(), room);
            job.wrap.max_rows = 8;
            let lines = ui.painter().layout_job(job);
            ui.label(lines).on_hover_text(text);
        });
    }

    /// A version of a language, in its `cell`; `who`: the names of the two. An older one has Update on the
    /// left of the check. Always there, out of sight too: the keyboard goes through all of them.
    fn file(&self, ui: &mut egui::Ui, cell: egui::Rect, key: Key, (flight, trouble): (Option<&Flight>, bool), who: (&str, &str)) -> Option<Press> {
        // The same id whatever the cell shows: the keyboard that pressed it stays on it.
        let id = ui.scope_id().with((key, "cell"));
        if let Some(f) = flight.filter(|f| f.running()) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            let (done, total) = f.bytes();
            return self.part(ui, (cell, id), Shown::Coming(done.min(total), total), trouble, who).1.then_some(Press::Cancel(key));
        }
        let (state, bytes) = self.files.get(&key).copied().unwrap_or((State::Missing, 0));
        // Just arrived: here, before the disk is read again.
        let arrived = flight.is_some_and(|f| f.error().is_none());
        if state == State::Missing && !arrived {
            // Not in the list: nothing to download.
            return (bytes > 0 && self.part(ui, (cell, id), Shown::Size(bytes), trouble, who).1).then_some(Press::Download(key, bytes));
        }
        let (left, right) = cell.split_left_right_at_x(cell.left() + UPDATE);
        // Made before the check: the screen reader and Tab follow the screen.
        let update = (state == State::Older && !arrived).then(|| self.part(ui, (left, id.with("older")), Shown::Older, false, who));
        let here = if update.is_some() { right.with_min_x(right.left() + 2.0) } else { cell };
        let (check, removed) = self.part(ui, (here, id), Shown::Here, trouble, who);
        if let Some((update, true)) = update {
            // Update goes: the keyboard on it goes on to the whole cell.
            if update.has_focus() {
                check.request_focus();
            }
            return Some(Press::Download(key, bytes));
        }
        removed.then_some(Press::Remove(key))
    }

    /// A cell, or a part of one, to press: lit under the pointer, with a ring when it has the keyboard;
    /// and whether it was pressed.
    fn part(&self, ui: &mut egui::Ui, (rect, id): (egui::Rect, egui::Id), shown: Shown, trouble: bool, (language, quality): (&str, &str)) -> (egui::Response, bool) {
        let (what, size) = match shown {
            Shown::Size(bytes) => ("opt-ocr-download", crate::human::size(self.i18n, bytes)),
            Shown::Here => ("opt-ocr-remove", String::new()),
            Shown::Older => ("opt-ocr-update", String::new()),
            Shown::Coming(..) => ("opt-ocr-cancel", String::new()),
        };
        let mut name = self.i18n.t_args(what, &[("language", language), ("quality", quality), ("size", &size)]);
        let r = ui.interact(rect, id, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        if ui.is_rect_visible(rect) {
            let v = ui.visuals();
            let fill = match (shown, r.hovered()) {
                (Shown::Here | Shown::Older, false) => crate::theme::tile_selected(v),
                (Shown::Here | Shown::Older, true) => v.selection.bg_fill,
                (_, true) => v.widgets.hovered.weak_bg_fill,
                _ => egui::Color32::TRANSPARENT,
            };
            let ring = egui::Stroke::new(if r.has_focus() { 2.0 } else { 0.0 }, crate::theme::accent(v));
            ui.painter().rect(rect, 5, fill, ring, egui::StrokeKind::Inside);
            self.draw(ui, rect, shown, trouble);
        }
        let pressed = on_purpose(&r, what);
        if let Shown::Coming(done, total) = shown {
            let far = crate::addons_ui::progress_text(self.i18n, done, total);
            name = format!("{name}\n{far}");
            ui.ctx().accesskit_node_builder(id, |node| node.set_description(far));
        }
        (r.on_hover_text(name), pressed)
    }

    /// What a part shows, in the middle of `rect`: the warning of what did not go as asked, an icon, and
    /// the size, or before the icon how far it is.
    fn draw(&self, ui: &egui::Ui, rect: egui::Rect, shown: Shown, trouble: bool) {
        let v = ui.visuals();
        let (icon, text, colour) = match shown {
            Shown::Size(bytes) => (Line::ArrowDown, crate::human::size(self.i18n, bytes), v.hyperlink_color),
            Shown::Here => (Line::Check, String::new(), v.selection.stroke.color),
            Shown::Older => (Line::Refresh, String::new(), v.selection.stroke.color),
            Shown::Coming(done, total) => (Line::Close, format!("{}%", done * 100 / total.max(1)), v.text_color()),
        };
        let text = ink(ui, text, colour);
        let coming = matches!(shown, Shown::Coming(..));
        // The ✕ stays where it is while the numbers go on.
        let wide = if coming { ink(ui, "100%".into(), colour).size().x } else { text.size().x };
        let room = if wide > 0.0 { wide + GAP } else { 0.0 };
        let mut left = rect.center().x - (ICON + room + if trouble { ICON + GAP } else { 0.0 }) / 2.0;
        let square = |left| egui::Rect::from_min_size(egui::pos2(left, rect.center().y - ICON / 2.0), egui::Vec2::splat(ICON));
        if trouble {
            crate::theme::paint_warning(ui.painter(), square(left));
            left += ICON + GAP;
        }
        let (icon_left, text_right) = if coming { (left + room, left + wide) } else { (left, left + ICON + room) };
        crate::icons::line_in(ui.ctx(), icon, ICON, colour).paint_at(ui, square(icon_left));
        ui.painter().galley(egui::pos2(text_right - text.size().x, rect.center().y - text.size().y / 2.0), text, colour);
    }
}

/// `text` on one line, as the body is written.
fn ink(ui: &egui::Ui, text: String, colour: egui::Color32) -> Arc<egui::Galley> {
    ui.painter().layout_no_wrap(text, egui::TextStyle::Body.resolve(ui.style()), colour)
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
