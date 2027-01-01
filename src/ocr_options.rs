//! Options > OCR (#507): the languages of the text recognition, each in its two versions, to download,
//! update or remove (Piero, 1/1/2027: `notes/bozze/finestra-ocr.md`, drawing 2). A field that filters
//! while one types, the languages, then the alphabets under their title. Opening it asks nothing of the
//! network: the sizes come from the list there is (`Languages::known`). What is on the disk is read in a
//! thread, when the tab opens and again when a download or a removal ends, never while it draws.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;

use crate::component::Download;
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
/// Between the size and its button, and between the columns.
const GAP: f32 = 8.0;
const BETWEEN: f32 = 20.0;
/// Side of the triangle of a warning.
const WARNING: f32 = 14.0;

/// A file of a language: its version and its code.
type Key = (Quality, &'static str);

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
    pub(crate) fn running(&self) -> bool {
        self.download.result.lock().unwrap().is_none()
    }

    /// Made up: one that never ends, no network reached.
    #[cfg(test)]
    pub(crate) fn forever() -> Flight {
        Flight { key: (Quality::Fast, "ita"), total: 1, download: Arc::default(), seen: false }
    }

    fn error(&self) -> Option<String> {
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
}

/// The tab, while the Options are open.
#[derive(Default)]
pub(crate) struct Tab {
    /// Inside, `None`: this system has no folder for the app's data.
    languages: Option<Option<Arc<Languages>>>,
    names: Option<Names>,
    filter: String,
    files: Option<HashMap<Key, (State, u64)>>,
    /// Why the last Remove of a file did not remove it.
    kept: HashMap<Key, String>,
    reading: Option<Receiver<Read>>,
    /// The disk is to be read again, after these removals, once the thread at work has ended.
    again: bool,
    removing: Vec<Key>,
}

impl Tab {
    /// The tab on the languages of a test.
    #[cfg(test)]
    fn with(languages: Languages) -> Self {
        Tab { languages: Some(Some(Arc::new(languages))), ..Default::default() }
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

    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, flights: &mut Vec<Flight>, i18n: &I18n) {
        let Some(languages) = self.languages.get_or_insert_with(|| Languages::here().map(Arc::new)).clone() else {
            return warning(ui, &crate::addons_ui::failed_text(i18n, &crate::fault::said("download-no-data-folder", "")));
        };
        self.follow(ui.ctx(), &languages, flights, i18n);
        let hint = i18n.t("opt-ocr-search");
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(&hint).desired_width(f32::INFINITY)).accessible_name(&hint);
        ui.add_space(4.0);
        let Some(files) = &self.files else {
            ui.spinner();
            return;
        };
        if self.names.as_ref().is_none_or(|n| n.of != i18n.code) {
            self.names = Some(Names { of: i18n.code, languages: names::languages(i18n), alphabets: names::alphabets(i18n) });
        }
        let Some(names) = &self.names else { return };
        let page = Page { i18n, files, kept: &self.kept, flights, look: Look::new(ui, i18n) };
        let found = [names::filtered(&names.languages, &self.filter), names::filtered(&names.alphabets, &self.filter)];
        match page.ui(ui, &found) {
            Some(Press::Download(key, total)) => {
                self.kept.clear();
                let ctx = ui.ctx().clone();
                flights.retain(|f| f.key != key);
                log!("options: downloading the language {key:?}");
                flights.push(Flight { key, total, download: crate::ocr_langs::start(languages, key.0, key.1, move || ctx.request_repaint()), seen: false });
            }
            Some(Press::Remove(key)) => {
                self.kept.clear();
                self.removing.push(key);
                ui.ctx().request_repaint();
            }
            None => {}
        }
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
            Some(i18n.t_args("opt-ocr-needed", &[("languages", &names.join("; "))]))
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
        let widest = |texts: [String; 3]| texts.iter().map(|t| crate::theme::hint_width(ui, t)).fold(0.0, f32::max);
        // The largest file of today is 97 MB (1/1/2027); the size of two together may be more.
        let size = crate::human::size(i18n, 200 << 20);
        Look { said: widest([i18n.t("opt-ocr-downloaded"), size, String::new()]), button: widest(["addon-download", "addon-update", "opt-resize-remove"].map(|id| i18n.t(id))) }
    }

    fn column(&self) -> f32 {
        self.said + GAP + self.button
    }

    /// The name's place in `row`, and the one of each column.
    fn split(&self, row: egui::Rect) -> (egui::Rect, [egui::Rect; 2]) {
        let best = row.with_min_x(row.right() - self.column());
        let fast = best.translate(egui::vec2(-self.column() - BETWEEN, 0.0));
        (row.with_max_x(fast.left() - GAP), [fast, best])
    }
}

/// What the lists are drawn from.
struct Page<'a> {
    i18n: &'a I18n,
    files: &'a HashMap<Key, (State, u64)>,
    kept: &'a HashMap<Key, String>,
    flights: &'a [Flight],
    look: Look,
}

impl Page<'_> {
    /// The heads, which stay, and the languages and alphabets `found`; what was pressed.
    fn ui(&self, ui: &mut egui::Ui, found: &[Vec<&Named>; 2]) -> Option<Press> {
        if found.iter().all(Vec::is_empty) {
            ui.weak(self.i18n.t("pdf-find-none"));
            return None;
        }
        // The rows leave the scroll bar its room also when it is not there: they stay under their heads.
        let width = ui.available_width() - egui::style::ScrollStyle::solid().allocated_width();
        self.heads(ui, width);
        let mut pressed = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        let area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        crate::theme::solid_bars(ui, area, |ui| {
            ui.set_max_width(width);
            for (i, names) in found.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
                if i == 1 {
                    ui.add_space(12.0);
                    ui.label(bold(self.i18n.t("opt-ocr-alphabets")));
                    ui.add_space(4.0);
                }
                for named in names {
                    pressed = self.row(ui, named).or(pressed);
                }
            }
            crate::confirm::follow_focus(ui);
        });
        pressed
    }

    fn heads(&self, ui: &mut egui::Ui, width: f32) {
        let (row, _) = ui.allocate_exact_size(egui::vec2(width, ui.text_style_height(&egui::TextStyle::Body) + 4.0), egui::Sense::hover());
        let (name, columns) = self.look.split(row);
        for (place, id) in [(name, "opt-ocr-language"), (columns[0], COLUMNS[0].1), (columns[1], COLUMNS[1].1)] {
            at(ui, place, id).label(bold(self.i18n.t(id)));
        }
        ui.painter().hline(row.x_range(), row.bottom(), ui.visuals().widgets.noninteractive.bg_stroke);
        ui.add_space(4.0);
    }

    /// A language: its name, the two columns, and under them what did not go as asked.
    fn row(&self, ui: &mut egui::Ui, named: &Named) -> Option<Press> {
        let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::hover());
        let (name, columns) = self.look.split(row);
        if ui.is_rect_visible(row) {
            crate::theme::one_line(&mut at(ui, name, named.code), &named.name, &named.name);
        }
        let mut pressed = None;
        let mut said: Vec<String> = Vec::new();
        for ((quality, head), place) in COLUMNS.into_iter().zip(columns) {
            let key = (quality, named.code);
            let flight = self.flights.iter().find(|f| f.key == key);
            let error = flight.and_then(Flight::error).map(|e| crate::addons_ui::failed_text(self.i18n, &e));
            let trouble = self.kept.get(&key).cloned().or(error);
            let who = Who { name: names::name_anywhere(self.i18n, named.code), quality: self.i18n.t(head).to_lowercase() };
            pressed = self.file(ui, place, key, (flight, trouble.is_some()), &who).or(pressed);
            said.extend(trouble.filter(|t| !said.contains(t)));
        }
        for text in said {
            warning(ui, &text);
            ui.add_space(4.0);
        }
        pressed
    }

    /// A version of a language: how large it is, or that it is here, and its button; under way, the bar.
    /// The button is always drawn, out of sight too: the keyboard goes through all of them.
    fn file(&self, ui: &mut egui::Ui, place: egui::Rect, key: Key, (flight, trouble): (Option<&Flight>, bool), who: &Who) -> Option<Press> {
        let size = egui::vec2(self.look.button, BUTTON);
        let rect = egui::Rect::from_min_size(egui::pos2(place.right() - size.x, place.center().y - size.y / 2.0), size);
        let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
        let mut right = ui.new_child(egui::UiBuilder::new().scope_id(ui.scope_id().with((key, "button"))).max_rect(rect).layout(layout));
        // In the place of a button that is not there: the keyboard that pressed it stays, and is on the
        // next one.
        let hold = |right: &mut egui::Ui, text: String| {
            let r = right.interact(place, right.next_auto_id(), egui::Sense::focusable_noninteractive());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}, {}: {text}", who.name, who.quality)));
            if r.has_focus() {
                right.painter().rect_stroke(place, 6, egui::Stroke::new(2.0, crate::theme::accent(right.visuals())), egui::StrokeKind::Inside);
            }
            r.on_hover_text(text);
        };
        if let Some(f) = flight.filter(|f| f.running()) {
            let text = self.progress(ui, place, f);
            hold(&mut right, text);
            return None;
        }
        let (state, bytes) = self.files.get(&key).copied().unwrap_or((State::Missing, 0));
        // Just arrived: here, before the disk is read again.
        let arrived = flight.is_some_and(|f| f.error().is_none());
        let (text, button, press) = match state {
            _ if arrived => (self.i18n.t("opt-ocr-downloaded"), None, None),
            State::Ready => (self.i18n.t("opt-ocr-downloaded"), Some("opt-resize-remove"), Some(Press::Remove(key))),
            // Not in the list: nothing to download.
            _ if bytes == 0 => return None,
            State::Older => (crate::human::size(self.i18n, bytes), Some("addon-update"), Some(Press::Download(key, bytes))),
            State::Missing => (crate::human::size(self.i18n, bytes), Some("addon-download"), Some(Press::Download(key, bytes))),
        };
        if ui.is_rect_visible(place) {
            let mut left = at(ui, place.with_max_x(place.left() + self.look.said), (key, "said"));
            if trouble {
                crate::theme::warning_icon(&mut left, WARNING);
            }
            left.weak(&text);
        }
        let Some(button) = button.map(|id| self.i18n.t(id)) else {
            hold(&mut right, text);
            return None;
        };
        let r = right.add(egui::Button::new(&button));
        let r = r.accessible_name(self.i18n.t_args("opt-ocr-button", &[("button", &button), ("language", &who.name), ("quality", &who.quality)]));
        press.filter(|_| on_purpose(&r))
    }

    /// How far a download is: the bar of the add-ons, and their sentence, given back.
    fn progress(&self, ui: &mut egui::Ui, place: egui::Rect, f: &Flight) -> String {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        let done = f.download.done.load(Ordering::Relaxed).min(f.total);
        let part = done as f32 / f.total.max(1) as f32;
        let text = crate::addons_ui::progress_text(self.i18n, done, f.total);
        let mut ui = at(ui, place, (f.key, "progress"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(format!("{:.0}%", (part * 100.0).floor()));
            ui.add_space(4.0);
            let bar = egui::ProgressBar::new(part).desired_width(ui.available_width()).desired_height(6.0).fill(crate::theme::accent(ui.visuals()));
            ui.add(bar);
        });
        text
    }
}

/// How a screen reader names a file: its language, and its version as in the middle of a sentence.
struct Who {
    name: String,
    quality: String,
}

/// `r` was pressed, and not by what goes on after a press that changed it: the second click of a double
/// one and the key held down fall on the button the first put there. After Remove it is Download, and the
/// language just removed would be fetched again; after Download it is Remove.
fn on_purpose(r: &egui::Response) -> bool {
    use egui::{Event, Key};
    let held = |e: &Event| matches!(e, Event::Key { key: Key::Enter | Key::Space, pressed: true, repeat: true, .. });
    r.clicked() && !r.double_clicked() && !r.triple_clicked() && !r.ctx.input(|i| i.events.iter().any(held))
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
