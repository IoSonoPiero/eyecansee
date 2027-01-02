//! The rows of the add-ons (#212), the same on the first-start window and in Options > Add-ons:
//! a card each, with icon, name and size, one line about it, and where it is (downloading,
//! downloaded, on the system); at its right the box to tick or the button, or a green mark when
//! there is nothing to download. Where each one is comes from `component::have`, read when the list opens and when a
//! download ends, not at every frame (it looks at the disk).

use std::sync::atomic::Ordering;

use eframe::egui;

use crate::component::{Addon, Have};
use crate::downloads::Slot;
use crate::i18n::I18n;

/// Side of the icon of a row.
const ICON: f32 = 40.0;
/// Side of the box to tick and of the green mark at the right of a row.
const MARK: f32 = 20.0;
/// Height of the button at the right of a row.
const BUTTON: f32 = 28.0;

/// Side of the triangle of a download that failed.
const WARNING: f32 = 14.0;

/// What the right of a row holds: a box to tick (the first-start window) or a button (Options).
pub(crate) enum Control<'a> {
    Tick(&'a mut bool),
    Button,
    /// The button, in a card as tall before a download as during and after it: what is under it does not
    /// move (Options > OCR).
    Steady,
}

/// What the button of a row asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// Download, or Update.
    Download,
    Cancel,
}

/// The Fluent id of Cancel, for a download.
pub(crate) const CANCEL: &str = "convert-cancel";

/// `r`, the button that now says `what` (a Fluent id), was pressed, and not by what goes on after a press
/// that changed it, nor by a click meant for the button that was there until a moment ago: Download,
/// Cancel and Remove take each other's place, also by themselves when a download ends. The second click
/// of a double one, a key held down, and any press in the first moments of a button do nothing.
pub(crate) fn on_purpose(r: &egui::Response, what: &'static str) -> bool {
    use egui::{Event, Key};
    let (id, now) = (r.id.with("what"), r.ctx.input(|i| i.time));
    let since = r.ctx.data_mut(|d| {
        let (was, since) = d.get_temp_mut_or_insert_with(id, || (what, f64::NEG_INFINITY));
        if *was != what {
            (*was, *since) = (what, now);
        }
        *since
    });
    let held = |e: &Event| matches!(e, Event::Key { key: Key::Enter | Key::Space, pressed: true, repeat: true, .. });
    // As long as egui takes a second click for a double one.
    let fresh = now - since < r.ctx.options(|o| o.input_options.max_double_click_delay);
    r.clicked() && !fresh && !r.double_clicked() && !r.triple_clicked() && !r.ctx.input(|i| i.events.iter().any(held))
}

/// The add-ons of this system and where each one is.
pub(crate) fn list() -> Vec<(Addon, Have)> {
    crate::component::addons().into_iter().map(|a| (a, crate::component::have(&a))).collect()
}

/// Something to download: missing, or an older version.
pub(crate) fn offers(have: &Have) -> bool {
    matches!(have, Have::Missing | Have::Older)
}

/// Where the download of a row is.
enum State {
    Idle,
    Running(u64),
    Done,
    Failed(String),
}

impl State {
    /// No download under way and none arrived: one can start (again, after one that failed).
    fn idle(&self) -> bool {
        matches!(self, State::Idle | State::Failed(_))
    }
}

/// A download of the row was started: under way, arrived, or failed (Piero, 22/11: after a
/// failure the card stays ticked and Done closes without asking; Download tries again).
pub(crate) fn started(dl: &Slot) -> bool {
    dl.is_some()
}

/// Something to download now: missing or older, and no download of it under way (a failed one
/// can go again). Download on the first-start page is on only while a ticked card is like this.
pub(crate) fn can_download(have: &Have, dl: &Slot) -> bool {
    offers(have) && state(dl).idle()
}

/// Where a download of Download and close is (`first_start::ended`). A slot emptied counts as
/// arrived: the video and CAD engines empty theirs only once theirs has arrived and is in use.
pub(crate) fn download(dl: &Slot) -> crate::first_start::Download {
    use crate::first_start::Download;
    match state(dl) {
        State::Running(_) => Download::Running,
        State::Failed(_) => Download::Failed,
        State::Done | State::Idle => Download::Arrived,
    }
}

fn state(dl: &Slot) -> State {
    let Some(d) = dl else { return State::Idle };
    match d.result.lock().unwrap().clone() {
        None => State::Running(d.done.load(Ordering::Relaxed)),
        Some(Ok(())) => State::Done,
        Some(Err(e)) => State::Failed(e),
    }
}

/// What the right of a row shows.
#[derive(Clone, Copy)]
enum Right {
    /// A box to tick, ticked or not: the whole row is clicked.
    Tick(bool),
    /// Download, Update or Cancel: the Fluent id of its text.
    Button(&'static str),
    /// Nothing to download, it is here: the green mark.
    Here,
    Nothing,
}

/// The box or the button only where there is something to download and no download under way, and
/// Cancel while it is;
/// the green mark when it is here, downloaded or on the system.
fn right(have: &Have, state: &State, control: &Control) -> Right {
    let can = offers(have) && state.idle();
    match control {
        Control::Tick(ticked) if can => Right::Tick(**ticked),
        Control::Button | Control::Steady if can => Right::Button(if *have == Have::Older { "addon-update" } else { "addon-download" }),
        Control::Button | Control::Steady if matches!(state, State::Running(_)) => Right::Button(CANCEL),
        _ if matches!(state, State::Done) || matches!((state, have), (State::Idle, Have::Downloaded | Have::OnSystem(_))) => Right::Here,
        _ => Right::Nothing,
    }
}

/// One row; what its button asked, when it was pressed.
pub(crate) fn row(ui: &mut egui::Ui, (a, have): (&Addon, &Have), dl: &Slot, i18n: &I18n, control: Control) -> Option<Pressed> {
    let state = state(dl);
    let right = right(have, &state, &control);
    let id = ui.scope_id().with(("addon", a.component.kind));
    // The whole card is the box to tick: under the pointer its edge is the accent, as a button's.
    let over = matches!(right, Right::Tick(_)) && ui.ctx().read_response(id).is_some_and(|r| r.hovered() || r.has_focus());
    let v = ui.visuals();
    let frame = match right {
        Right::Tick(true) => crate::theme::card_chosen(v),
        _ if over => crate::theme::card(v).stroke(v.widgets.hovered.bg_stroke),
        _ => crate::theme::card(v),
    };
    let button = if let Right::Button(id) = right { Some((id, i18n.t(id))) } else { None };
    let steady = matches!(control, Control::Steady);
    let room = if steady {
        // The widest it can have: the texts at its left wrap in the same way with each.
        ["addon-download", "addon-update", CANCEL].map(|id| crate::theme::hint_width(ui, &i18n.t(id))).into_iter().fold(MARK, f32::max)
    } else {
        button.as_ref().map_or(MARK, |(_, text)| crate::theme::hint_width(ui, text))
    };
    let card = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.style_mut().interaction.selectable_labels = !matches!(right, Right::Tick(_));
        ui.horizontal_top(|ui| {
            ui.add(crate::icons::image(ui.ctx(), a.icon, ICON));
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - room - 12.0);
                texts(ui, (a, have), &state, i18n, steady);
            });
        });
    });
    // At the right, in the middle of the card's height, known only now.
    let inner = card.response.rect.shrink2(frame.total_margin().sum() / 2.0);
    let at = |size: egui::Vec2| egui::Rect::from_center_size(egui::pos2(inner.right() - size.x / 2.0, inner.center().y), size);
    match (right, control) {
        (Right::Tick(ticked), Control::Tick(value)) => {
            let name = title(i18n, a);
            let response = ui.interact(card.response.rect, id, egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, ticked, &name));
            tick(ui, at(egui::Vec2::splat(MARK)), ticked);
            *value = ticked != response.clicked();
        }
        // Here (downloaded or on the system): nothing to tick. Under way the tick stays, so that a
        // download that fails leaves its card ticked, ready for Download again.
        (Right::Here, Control::Tick(value)) => *value = false,
        _ => {}
    }
    match (right, button) {
        (Right::Here, _) => here(ui, at(egui::Vec2::splat(MARK)), frame.fill),
        (_, Some((id, text))) => {
            // In a child of its own: the rows under this one stay where they are.
            let place = egui::UiBuilder::new().max_rect(at(egui::vec2(room, BUTTON))).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight));
            let button = ui.new_child(place).add(egui::Button::new(text));
            return on_purpose(&button, id).then_some(if id == CANCEL { Pressed::Cancel } else { Pressed::Download });
        }
        _ => {}
    }
    None
}

/// The add-on's name with the version people see (`Component::shown`): "Video engine 1.1",
/// "FFmpeg 9.0", "CAD engine 2.0" (Piero, 23/11/2026).
fn title(i18n: &I18n, a: &Addon) -> String {
    format!("{} {}", i18n.t(a.name), a.component.shown)
}

/// Name and size, the line about it, and where it is; `steady`: as tall in every state (`Control::Steady`).
fn texts(ui: &mut egui::Ui, (a, have): (&Addon, &Have), state: &State, i18n: &I18n, steady: bool) {
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.horizontal(|ui| {
        let bold = egui::FontId::new(14.5, egui::FontFamily::Name(crate::BOLD.into()));
        ui.label(egui::RichText::new(title(i18n, a)).font(bold).strong());
        ui.add_space(4.0);
        ui.weak(crate::human::size(i18n, a.component.size));
    });
    ui.add(egui::Label::new(i18n.t(a.about)).wrap());
    if !steady {
        return status_line(ui, have, state, a.component.size, i18n);
    }
    // The room of what it says with no download, which may take two lines, and at least that of a line with
    // the triangle: all the others are on one.
    let font = egui::TextStyle::Body.resolve(ui.style());
    let before = idle_text(have, i18n).unwrap_or_else(|| " ".into());
    let least = ui.painter().layout(before, font, egui::Color32::WHITE, ui.available_width()).size().y.max(WARNING);
    ui.vertical(|ui| {
        ui.set_min_height(least);
        // Else a row with the triangle is as tall as one of buttons.
        ui.spacing_mut().interact_size.y = 0.0;
        status_line(ui, have, state, a.component.size, i18n);
    });
}

/// The box to tick: the accent with a white check when ticked.
pub(crate) fn tick(ui: &egui::Ui, rect: egui::Rect, ticked: bool) {
    let v = ui.visuals();
    if ticked {
        ui.painter().rect_filled(rect, 5, crate::theme::solid(v));
        check(ui.painter(), rect, egui::Color32::WHITE);
    } else {
        ui.painter().rect(rect, 5, v.extreme_bg_color, egui::Stroke::new(1.5, crate::theme::tile(v).1), egui::StrokeKind::Inside);
    }
}

/// The green mark of an add-on that is here; its check in the card's colour.
fn here(ui: &egui::Ui, rect: egui::Rect, card: egui::Color32) {
    ui.painter().circle_filled(rect.center(), rect.width() / 2.0, crate::theme::good(ui.visuals()));
    check(ui.painter(), rect, card);
}

/// A check mark in `rect` (square).
pub(crate) fn check(painter: &egui::Painter, rect: egui::Rect, colour: egui::Color32) {
    let at = |x: f32, y: f32| rect.min + egui::vec2(x, y) * rect.width();
    painter.line(vec![at(0.27, 0.52), at(0.43, 0.68), at(0.73, 0.34)], egui::Stroke::new(2.0, colour));
}

/// How far a download of an add-on is, the same form everywhere (CU4): "Downloading: x of y".
pub(crate) fn progress_text(i18n: &I18n, done: u64, total: u64) -> String {
    i18n.t_args("video-component-progress", &[("done", &crate::human::size(i18n, done)), ("total", &crate::human::size(i18n, total))])
}

/// A download of an add-on that failed, the same sentence everywhere (CU5): the cards, the
/// viewer, Convert, FFmpeg needed.
pub(crate) fn failed_text(i18n: &I18n, e: &str) -> String {
    i18n.t_args("video-component-error", &[("error", &crate::update::error_detail(i18n, e))])
}

/// Under the line about it: the progress, the error of the last try, or where it is.
fn status_line(ui: &mut egui::Ui, have: &Have, state: &State, total: u64, i18n: &I18n) {
    let text = match state {
        State::Running(done) => return progress_line(ui, *done, total, i18n),
        State::Failed(e) => return failed_line(ui, e, i18n),
        State::Done => idle_text(&Have::Downloaded, i18n),
        State::Idle => idle_text(have, i18n),
    };
    if let Some(text) = text {
        ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
    }
}

/// Where it is, with no download; `None`: nowhere.
fn idle_text(have: &Have, i18n: &I18n) -> Option<String> {
    Some(match have {
        Have::Missing => return None,
        Have::Downloaded => i18n.t("addon-downloaded"),
        Have::Older => i18n.t("addon-older"),
        Have::OnSystem(version) => i18n.t_args("addon-on-system", &[("version", version)]),
        Have::SystemOnly => i18n.t("addon-system-only"),
    })
}

/// A download under way: the bar and how far it is, on one line (the row as tall as one that is
/// here).
fn progress_line(ui: &mut egui::Ui, done: u64, total: u64, i18n: &I18n) {
    let text = progress_text(i18n, done, total);
    let line = egui::vec2(ui.available_width(), ui.text_style_height(&egui::TextStyle::Body));
    ui.allocate_ui_with_layout(line, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.weak(text);
        ui.add_space(4.0);
        let bar = egui::ProgressBar::new(done as f32 / total as f32).desired_width(ui.available_width()).desired_height(6.0);
        ui.add(bar.fill(crate::theme::accent(ui.visuals())));
    });
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
}

/// A download that failed, on one line, so the card stays as tall as the others; the whole error
/// under the pointer (a long one, with the address, pushed the next card out of sight).
fn failed_line(ui: &mut egui::Ui, e: &str, i18n: &I18n) {
    let text = failed_text(i18n, e);
    // As every message inside a window: the bar's small triangle and the theme's text, never
    // red (Piero, 20/11).
    ui.horizontal(|ui| {
        crate::theme::warning_icon(ui, WARNING);
        crate::theme::one_line(ui, &text, &text);
    });
}

/// Options > Add-ons: the same rows, each with Download, Update or Cancel. Where they are is read when
/// the tab is first shown and again when one of their downloads ends.
#[derive(Default)]
pub(crate) struct Tab {
    rows: Option<Vec<(Addon, Have)>>,
    /// The kinds downloading at the last frame.
    running: Vec<&'static str>,
}

impl Tab {
    /// The tab with these rows, as read from the disk (the tests: four add-ons on Linux too).
    #[cfg(test)]
    pub(crate) fn with(rows: Vec<(Addon, Have)>) -> Self {
        Tab { rows: Some(rows), running: Vec::new() }
    }

    /// The tab; the add-on whose button was pressed, and what it asked.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, downloads: &crate::downloads::Downloads, i18n: &I18n) -> Option<(crate::component::Component, Pressed)> {
        let running: Vec<_> = crate::component::addons().iter().map(|a| a.component.kind).filter(|k| crate::downloads::running(downloads.get(k))).collect();
        if running.len() < self.running.len() {
            self.rows = None;
        }
        self.running = running;
        ui.add(egui::Label::new(i18n.t("opt-addons-text")).wrap());
        ui.add_space(8.0);
        // Where FFmpeg is (`list`) waits for the system's: looked for in the background (#398).
        let repaint = ui.ctx().clone();
        if self.rows.is_none() && !crate::ffmpeg::system_known(move || repaint.request_repaint()) {
            ui.spinner();
            return None;
        }
        let rows = self.rows.get_or_insert_with(list);
        let mut pressed = None;
        // The page is as tall as every tab's: rows past its bottom (four on Windows, #389) are
        // reached by scrolling, with a bar that shows it without the pointer over it.
        crate::theme::solid_bars(ui, egui::ScrollArea::vertical().auto_shrink([false, true]), |ui| {
            for (i, (a, have)) in rows.iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                if let Some(what) = row(ui, (a, have), downloads.get(a.component.kind), i18n, Control::Button) {
                    pressed = Some((a.component, what));
                }
            }
            crate::confirm::follow_focus(ui);
        });
        pressed
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// Each add-on shows its version next to its name (Piero, 23/11/2026).
    #[test]
    fn titles_with_their_version() {
        let it = crate::i18n::I18n::new("it");
        let titles: Vec<String> = crate::component::addons().iter().map(|a| super::title(&it, a)).collect();
        // The additional formats are an add-on on Windows only (#389).
        let mut want = vec!["Motore video 1.1", "FFmpeg 9.1", "Motore CAD 2.0"];
        if cfg!(all(windows, feature = "magick")) {
            want.push("Formati aggiuntivi 1.1");
        }
        // The PDF engine (#396): "1.0" in 0.79.0, the first version with the PDFs.
        // 1.2 adds the text read by the OCR.
        if cfg!(feature = "pdf") {
            want.push("Motore PDF 1.2");
        }
        // The OCR engine (#507).
        if crate::component::OCR.is_some() {
            want.push("Motore OCR 1.0");
        }
        assert_eq!(titles, want);
    }

    use super::*;

    /// Where a download of Download and close is, from its slot: under way, failed, arrived; a slot
    /// emptied (the engines empty theirs once theirs is in use) counts as arrived. Any slot means
    /// a download was started, a failed one too (Done then closes without asking).
    #[test]
    fn download_state_from_its_slot() {
        use crate::first_start::Download;
        let d = std::sync::Arc::new(crate::component::Download::default());
        let slot: Slot = Some(d.clone());
        assert_eq!(download(&slot), Download::Running);
        assert!(started(&slot));
        *d.result.lock().unwrap() = Some(Err("x".into()));
        assert_eq!(download(&slot), Download::Failed);
        assert!(started(&slot), "a failed download was started");
        *d.result.lock().unwrap() = Some(Ok(()));
        assert_eq!(download(&slot), Download::Arrived);
        assert_eq!(download(&None), Download::Arrived);
        assert!(!started(&None));
    }

    /// Download of the first-start page (Piero, 5/12): off while the card downloads, on again
    /// when its download failed, off when there is nothing to download.
    #[test]
    fn download_is_off_while_it_downloads() {
        let d = std::sync::Arc::new(crate::component::Download::default());
        let slot: Slot = Some(d.clone());
        assert!(can_download(&Have::Missing, &None), "not started");
        assert!(!can_download(&Have::Missing, &slot), "under way");
        *d.result.lock().unwrap() = Some(Err("x".into()));
        assert!(can_download(&Have::Missing, &slot), "failed: Download again");
        assert!(can_download(&Have::Older, &None), "an update");
        assert!(!can_download(&Have::Downloaded, &None), "already here");
    }

    pub(crate) fn frame(ctx: &egui::Context, events: Vec<egui::Event>, mut draw: impl FnMut(&mut egui::Ui)) {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| draw(ui));
        out.textures_delta.clear();
    }

    /// A headless egui with the app's fonts, and where its window draws.
    pub(crate) fn headless() -> (egui::Context, egui::Rect) {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let mut area = egui::Rect::NOTHING;
        frame(&ctx, Vec::new(), |ui| area = ui.max_rect());
        (ctx, area)
    }

    /// A click at `at` on what `draw` draws: the pointer arrives, presses and lets go, a frame
    /// each, and one more frame draws what the click left.
    pub(crate) fn click(ctx: &egui::Context, at: egui::Pos2, mut draw: impl FnMut(&mut egui::Ui)) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            frame(ctx, events, &mut draw);
        }
    }

    /// The whole card is the box to tick: a click on its text ticks it, one more unticks it; a
    /// card with nothing to download has no box, and a click there ticks nothing.
    #[test]
    fn a_click_on_the_card_ticks_it() {
        let Some(a) = crate::component::addons().into_iter().next() else { return };
        let (ctx, area) = headless();
        let (i18n, at, mut ticked) = (I18n::new("en"), area.min + egui::vec2(200.0, 30.0), false);
        let draw = |have: &Have, ticked: &mut bool| {
            click(&ctx, at, |ui| {
                row(ui, (&a, have), &None, &i18n, Control::Tick(ticked));
            });
        };
        draw(&Have::Missing, &mut ticked);
        assert!(ticked, "a click on the card");
        draw(&Have::Older, &mut ticked);
        assert!(!ticked, "a second click");
        draw(&Have::Downloaded, &mut ticked);
        assert!(!ticked, "nothing to download");
        ticked = true;
        draw(&Have::OnSystem("1".into()), &mut ticked);
        assert!(!ticked, "a tick left on a card with nothing to download");
    }

    /// The button of Options, at the right of the card: pressed where there is something to
    /// download, and the rows under it stay where they are.
    #[test]
    fn the_button_of_a_row_is_pressed() {
        let Some(a) = crate::component::addons().into_iter().next() else { return };
        let (ctx, area) = headless();
        let (i18n, at) = (I18n::new("en"), egui::pos2(area.right() - 40.0, area.top() + 33.0));
        let (mut pressed, mut under) = (false, 0.0);
        click(&ctx, at, |ui| {
            pressed |= row(ui, (&a, &Have::Missing), &None, &i18n, Control::Button).is_some();
            under = ui.cursor().top();
        });
        assert!(pressed);
        assert!(under > at.y + BUTTON / 2.0, "the next row starts under the card: {under}");
        pressed = false;
        click(&ctx, at, |ui| pressed |= row(ui, (&a, &Have::Downloaded), &None, &i18n, Control::Button).is_some());
        assert!(!pressed, "nothing to download, no button");
    }

    /// Under way a row has Cancel, with the keyboard that pressed Download on it: pressed, the download
    /// is stopped and forgotten, and Download is back. A press just after the button changed, the second
    /// click of a double one and Enter held down do nothing.
    #[test]
    fn cancel_stops_a_download() {
        use egui::{Event, Key, Modifiers};
        let Some(a) = crate::component::addons().into_iter().next() else { return };
        let (ctx, area) = headless();
        let (i18n, kind) = (I18n::new("en"), a.component.kind);
        let at = egui::pos2(area.right() - 40.0, area.top() + 33.0);
        let key = |key, pressed, repeat| vec![Event::Key { key, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }];
        let button = |pressed| vec![Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        let click = [vec![Event::PointerMoved(at)], button(true), button(false)];
        let enter = [key(Key::Enter, true, false), key(Key::Enter, false, false)];
        for presses in [&click[..], &enter[..]] {
            let mut downloads = crate::downloads::Downloads::default();
            // The frames of `events` at the time `now`; what was pressed.
            let frames = |downloads: &mut crate::downloads::Downloads, now: f64, events: &[Vec<Event>]| {
                let mut pressed = None;
                for events in events.iter().cloned().chain([Vec::new()]) {
                    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), time: Some(now), events, ..Default::default() };
                    let mut out = ctx.run_ui(input, |ui| pressed = pressed.or(row(ui, (&a, &Have::Missing), downloads.get(kind), &i18n, Control::Button)));
                    out.textures_delta.clear();
                    if pressed == Some(Pressed::Cancel) {
                        downloads.cancel(kind);
                    }
                }
                pressed
            };
            let start = ctx.input(|i| i.time) + 10.0;
            // The keyboard on Download, or nowhere.
            if presses.len() == 2 {
                frames(&mut downloads, start, &[key(Key::Tab, true, false), key(Key::Tab, false, false)]);
            }
            assert_eq!(frames(&mut downloads, start + 1.0, presses), Some(Pressed::Download));
            let d = std::sync::Arc::new(crate::component::Download::default());
            *downloads.slot(kind).unwrap() = Some(d.clone());
            assert_eq!(frames(&mut downloads, start + 2.0, &[]), None);
            assert_eq!(frames(&mut downloads, start + 2.1, presses), None, "Cancel just there");
            // egui itself tells a key held down, by its release that did not come.
            frames(&mut downloads, start + 2.2, &[key(Key::Enter, true, false)]);
            assert_eq!(frames(&mut downloads, start + 3.0, &[key(Key::Enter, true, true)]), None, "Enter held down");
            frames(&mut downloads, start + 3.0, &[key(Key::Enter, false, false)]);
            assert_eq!(frames(&mut downloads, start + 4.0, presses), Some(Pressed::Cancel));
            assert!(downloads.get(kind).is_none() && d.place().is_err(), "not stopped");
            assert_eq!(frames(&mut downloads, start + 4.1, presses), None, "Download just there");
            assert_eq!(frames(&mut downloads, start + 5.0, presses), Some(Pressed::Download));
        }
    }

    /// FQ1 (#398): Options > Add-ons read where FFmpeg is (`list`) by running `ffmpeg -decoders`
    /// on the thread of the window. It is looked for in the background (a fake `ffmpeg` that
    /// sleeps): the tab opens at once, its rows come once it is known.
    #[test]
    #[cfg(unix)]
    fn addons_tab_waits_for_no_ffmpeg() {
        use crate::audit_family_1::{Harness, folder, own_folder_with_slow_ffmpeg};
        if own_folder_with_slow_ffmpeg("addons_ui::tests::addons_tab_waits_for_no_ffmpeg") {
            return;
        }
        let mut h = Harness::new(&folder("fq1-addons", &["a.png"]));
        h.keep_painted = true;
        crate::ffmpeg::WAITED.with(|w| w.set(0));
        (h.app.options, h.app.options_tab) = (true, crate::OptTab::Addons);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(crate::ffmpeg::WAITED.with(std::cell::Cell::get), 0, "the window asked for the system's FFmpeg");
        assert!(h.visible(&h.app.i18n.t("opt-addons-text")), "the tab is not shown");
    }

    /// Piero, 9/12 (no button to download the PDF engine again in Options > PDF): a PDF engine of
    /// another version, a folder `pdf-engine-<version>` that is not the one this EyeCanSee wants,
    /// is offered the update: Update on the PDF engine's card in Options > Add-ons.
    #[test]
    #[cfg(feature = "pdf")]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_older_pdf_engine_offers_update() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("addons_ui::tests::an_older_pdf_engine_offers_update") {
            return;
        }
        let c = crate::component::PDF.unwrap();
        let old = crate::component::path(&crate::component::Component { version: "8193-0", ..c }).unwrap();
        assert_ne!(Some(old.clone()), crate::component::path(&c));
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, b"an engine of before").unwrap();
        let (a, have) = list().into_iter().find(|(a, _)| a.component.kind == c.kind).unwrap();
        assert_eq!(have, Have::Older);
        assert!(matches!(right(&have, &State::Idle, &Control::Button), Right::Button("addon-update")));
        // Options > Add-ons: Update painted once, on the PDF engine's card (the nearest title).
        let mut h = Harness::new(&folder("pdf-older-addons", &["a.png"]));
        // The window of the first grid offers the same update: closed, or Update is there twice.
        assert!(h.app.first_start.take().is_some(), "an older engine not offered at the grid");
        h.keep_painted = true;
        (h.app.options, h.app.options_tab) = (true, crate::OptTab::Addons);
        let (pdf, update) = (title(&h.app.i18n, &a), h.app.i18n.t("addon-update"));
        let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
        while !h.painted.iter().any(|(t, _)| *t == pdf) {
            wait.check(|| format!("{pdf:?} not shown: {:?}", h.painted));
            std::thread::sleep(std::time::Duration::from_millis(20));
            h.frame(Vec::new());
        }
        let found: Vec<egui::Rect> = h.painted.iter().filter(|(t, _)| *t == update).map(|(_, r)| *r).collect();
        assert_eq!(found.len(), 1, "Update once: {:?}", h.painted);
        let titles: Vec<String> = crate::component::addons().iter().map(|a| title(&h.app.i18n, a)).collect();
        let nearest = h.painted.iter().filter(|(t, _)| titles.contains(t)).min_by(|(_, x), (_, y)| (x.center().y - found[0].center().y).abs().total_cmp(&(y.center().y - found[0].center().y).abs()));
        assert_eq!(nearest.map(|(t, _)| t), Some(&pdf), "Update on another card: {:?}", h.painted);
    }
}

#[cfg(test)]
mod older_tests {
    /// CU7 (6/12, Fable's sentence): a card with an older version downloaded says that it is not
    /// used until it is updated (`component::path` looks only for the version wanted), not only
    /// that a newer one exists.
    #[test]
    fn an_older_card_says_it_is_not_used() {
        for (lang, said) in [("en", "it is not used until you update it"), ("it", "finché non la aggiorni non viene usata")] {
            let text = crate::i18n::I18n::new(lang).t("addon-older");
            assert!(text.contains(said), "{lang}: {text}");
        }
    }

}

#[cfg(test)]
mod same_words_tests {
    use crate::i18n::I18n;

    /// CU5 (6/12): a failed download says one sentence, wherever it is shown; the second one
    /// Convert and the cards used ("Download failed: …") is gone.
    #[test]
    fn one_sentence_for_a_failed_download() {
        for (lang, said) in [("en", "The download failed: "), ("it", "Scaricamento non riuscito: ")] {
            let i18n = I18n::new(lang);
            assert!(super::failed_text(&i18n, "x").starts_with(said), "{lang}");
            assert_eq!(i18n.t("batch-video-download-failed"), "batch-video-download-failed", "{lang}: the second sentence is gone");
        }
    }

    /// CU5 (6/12): what offers an add-on says "downloaded once" the same way for each: the
    /// sentences that ask for one end "downloaded once: <size>", those of an engine too old say
    /// "once (<size>)", and none of FFmpeg's names the app's data folder any more.
    #[test]
    fn downloaded_once_said_the_same_way() {
        let size = [("size", "1 MB"), ("found", "1"), ("required", "2"), ("missing", "HEVC")];
        for (lang, asks, again, folder) in [("en", "downloaded once: 1 MB.", "once (1 MB)", "data folder"), ("it", "da scaricare una volta sola: 1 MB.", "una volta sola (1 MB)", "cartella dei dati")] {
            let i18n = I18n::new(lang);
            for id in ["video-component-ask", "cad-engine-ask", "pdf-engine-ask", "magick-ask", "batch-video-need-ffmpeg"] {
                let text = i18n.t_args(id, &size);
                assert!(text.ends_with(asks), "{lang} {id}: {text}");
            }
            for id in ["video-engine-old", "video-engine-lacks", "batch-video-old-ffmpeg", "batch-video-lacks-ffmpeg", "turn-video-need-ffmpeg", "heic-need-ffmpeg"] {
                let text = i18n.t_args(id, &size);
                assert!(text.contains(again) && !text.contains(folder), "{lang} {id}: {text}");
            }
        }
    }

    /// CU3 (6/12): every button that downloads an add-on says its size, the cards in the viewer
    /// and FFmpeg's in Convert and FFmpeg needed too; the cards' own ids without it are gone.
    #[test]
    fn every_download_button_says_its_size() {
        let ids = ["video-component-button", "video-component-update-button", "batch-video-download", "batch-video-update", "magick-button", "magick-update-button", "cad-engine-button", "cad-engine-update-button", "pdf-engine-button", "pdf-engine-update-button"];
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for id in ids {
                let text = i18n.t_args(id, &[("size", "1 MB")]);
                assert!(text.ends_with("(1 MB)"), "{lang} {id}: {text}");
            }
            for gone in ["video-component-download", "video-component-update", "cad-engine-download", "cad-engine-update", "pdf-engine-download"] {
                assert_eq!(i18n.t(gone), gone, "{lang}");
            }
        }
    }
}
