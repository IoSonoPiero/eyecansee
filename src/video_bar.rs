//! The bar under a video in the viewer: play and pause, the time, the timeline, the sound. Split
//! from `video.rs` on 2026-11-30, before #374.

use eframe::egui::{self, Color32, Rect, vec2};

use crate::i18n::I18n;
use crate::mpv;
use crate::icons::Line;
use crate::video_times::{JUMP_BACK, JUMP_ON, Part, SPEEDS, Tracks, Widths, chapter_after, chapter_at, normal, parts_with, shown_chapters, speed_text, widest_times};
use crate::video_tracks::Kind;

/// Height of the bar under the video.
pub(crate) const BAR: f32 = 40.0;
/// Width of the volume slider, and the volume a key or a wheel notch adds or takes away.
const VOLUME_WIDTH: f32 = 90.0;
pub(crate) const VOLUME_STEP: i32 = 5;
/// Width of the volume written after its slider ("100 %").
const VOLUME_VALUE: f32 = 44.0;

/// What the bar shows beside the player's own state.
pub(crate) struct Bar {
    /// A frame kept is shown, or being made: the time and the timeline stay on it and the button
    /// on play, while mpv goes back and steps forward underneath (Piero, 23/11/2026).
    pub held: Option<f64>,
    /// The time left in place of the length (#374).
    pub time_left: bool,
    /// The clock time now, for the time the video ends at (#374).
    pub now: jiff::civil::Time,
    /// Full screen's button, in (`true`: at full screen, the way out) or none for an audio file,
    /// which has no picture (#374).
    pub full: Option<bool>,
}

/// What a click on the bar asked: done by the caller, by the same functions as the keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ask {
    /// Play or pause.
    Toggle,
    /// The timeline moved the video: the frames kept are no longer around it (`video_back`).
    Sought,
    /// The time left in place of the length, and back (#374).
    TimeLeft,
    /// Seconds back (less than 0) or forward (#374).
    Jump(f64),
    /// The next chapter (true) or the previous one (#374).
    Chapter(bool),
    /// This speed (#374).
    Speed(f64),
    /// Full screen in or out, as F11 (#374).
    Full,
    /// Sound off or on, as M.
    Mute,
    /// This subtitle track, or none (#193).
    Subtitle(Option<i64>),
    /// This audio track (#193).
    AudioTrack(i64),
}

/// Play/pause, the time, the timeline, then sound off and volume, on the viewer's dark background in
/// both themes. What was asked, for the caller.
pub(crate) fn controls(ui: &mut egui::Ui, rect: Rect, player: &mpv::Player, sound: (&mut u32, &mut bool), i18n: &I18n, bar: &Bar) -> Vec<Ask> {
    let builder = egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center));
    ui.scope_builder(builder, |ui| {
        let mut asks = Vec::new();
        crate::theme::on_dark(ui);
        let (volume, mute) = sound;
        let length = player.duration();
        let pos = bar.held.unwrap_or_else(|| shown_position(player.position(), length, player.ended()));
        let speed = player.speed();
        let time = crate::video_times::time_text(pos, length, bar.time_left, speed);
        let end = crate::video_times::ends_at(bar.now, pos, length, speed).map(|t| i18n.t_args("video-ends-at", &[("time", &t.strftime("%H:%M").to_string())]));
        let shown_speed = (!normal(speed)).then(|| speed_text(speed, &i18n.t("decimal-separator")));
        let widths = widths(ui, length, &time, i18n);
        let all = player.chapters();
        let chapters = shown_chapters(&all);
        let tracks = player.tracks();
        let (subtitles, audio) = (crate::video_subs::track_names(i18n, &tracks, Kind::Sub), crate::video_subs::track_names(i18n, &tracks, Kind::Audio));
        // Subtitles only over a picture; the audio tracks when there is a choice (#193).
        let shown = Tracks { subtitles: !subtitles.is_empty() && bar.full.is_some(), audio: audio.len() > 1 };
        for part in parts_with(ui.available_width(), &widths, !chapters.is_empty(), bar.full.is_some(), shown) {
            match part {
                Part::ChapterBack if icon_button(ui, Line::ChapterBack, &i18n.t("video-chapter-back"), true) => asks.push(Ask::Chapter(false)),
                Part::Back if jump_button(ui, Line::JumpBack, JUMP_BACK, &i18n.t("video-back")) => asks.push(Ask::Jump(-JUMP_BACK)),
                Part::Play if play_button(ui, player, i18n, bar) => asks.push(Ask::Toggle),
                Part::On if jump_button(ui, Line::JumpOn, JUMP_ON, &i18n.t("video-on")) => asks.push(Ask::Jump(JUMP_ON)),
                Part::ChapterOn if icon_button(ui, Line::ChapterOn, &i18n.t("video-chapter-on"), chapter_after(chapters, pos).is_some()) => asks.push(Ask::Chapter(true)),
                Part::Time if time_label(ui, time.clone(), widths.time, i18n, bar) => asks.push(Ask::TimeLeft),
                Part::EndTime => end_label(ui, end.clone().unwrap_or_default(), widths.end.unwrap_or(0.0), bar.now),
                Part::Timeline(width) if timeline(ui, player, (pos, length), width, chapters, i18n) => asks.push(Ask::Sought),
                Part::Subtitles => asks.extend(subtitles_menu(ui, &subtitles, player.subtitle(), i18n).map(Ask::Subtitle)),
                Part::AudioTrack => asks.extend(audio_menu(ui, &audio, player.audio_track(), i18n).map(Ask::AudioTrack)),
                Part::Mute if mute_button(ui, player, *mute, i18n) => asks.push(Ask::Mute),
                Part::Volume => volume_slider(ui, player, &mut *volume, i18n),
                Part::Speed => asks.extend(speed_menu(ui, speed, shown_speed.clone(), widths.speed, i18n).map(Ask::Speed)),
                Part::Full if full_button(ui, bar.full == Some(true), i18n) => asks.push(Ask::Full),
                _ => {}
            }
        }
        asks
    })
    .inner
}

/// The light grey of the bar's icons and texts.
const LIGHT: Color32 = Color32::from_gray(225);

/// Play or pause: true when clicked.
fn play_button(ui: &mut egui::Ui, player: &mpv::Player, i18n: &I18n, bar: &Bar) -> bool {
    let paused = bar.held.is_some() || player.paused();
    let (icon, tip) = if paused { (crate::icons::Line::Play, "video-play") } else { (crate::icons::Line::Pause, "video-pause") };
    ui.add(egui::Button::image(crate::icons::line_in(ui.ctx(), icon, ICON, LIGHT))).on_hover_text(i18n.t(tip)).clicked()
}

/// A button of the bar with a line icon and its tip, `on` or greyed out: true when clicked.
fn icon_button(ui: &mut egui::Ui, icon: Line, tip: &str, on: bool) -> bool {
    let r = ui.add_enabled(on, egui::Button::image(crate::icons::line_in(ui.ctx(), icon, ICON, LIGHT)));
    r.on_hover_text(tip).on_disabled_hover_text(tip).clicked()
}

/// A jump button: the turning arrow with the seconds written inside, as Jellyfin's (drawn in the
/// icon they could not be read at its size): true when clicked.
fn jump_button(ui: &mut egui::Ui, icon: Line, seconds: f64, tip: &str) -> bool {
    let r = ui.add(egui::Button::image(crate::icons::line_in(ui.ctx(), icon, ICON, LIGHT)));
    let font = egui::FontId::new(8.5, egui::FontFamily::Name(crate::BOLD.into()));
    ui.painter().text(r.rect.center() + vec2(0.0, 0.5), egui::Align2::CENTER_CENTER, format!("{seconds}"), font, LIGHT);
    r.on_hover_text(tip).clicked()
}

/// The widths of the parts of the bar (`video_times::parts`), the same in every frame of a video
/// of `length` (#374): the time as wide as its widest form (`widest_times`; with the time written
/// now, `time`, while the length is not known), the end time as wide as with its widest clock
/// time, the gear as wide as with its widest speed beside it. So the timeline does not grow or
/// shrink, nor the buttons after it move, when T switches the time, a speed is chosen or the time
/// reaches 10:00.
fn widths(ui: &egui::Ui, length: f64, time: &str, i18n: &I18n) -> Widths {
    let gap = ui.spacing().item_spacing.x;
    let button = ICON + 2.0 * ui.spacing().button_padding.x;
    let times = widest_times(length).into_iter().chain([time.to_owned()]);
    // The end time with each digit in all four places of "19:43": the widest of them.
    let ends = ('0'..='9').map(|d| i18n.t_args("video-ends-at", &[("time", &format!("{d}{d}:{d}{d}"))]));
    let decimal = i18n.t("decimal-separator");
    let speeds = SPEEDS.into_iter().filter(|s| !normal(*s)).map(|s| speed_text(s, &decimal));
    Widths {
        button,
        time: widest(ui, times, egui::TextStyle::Monospace),
        end: (length > 0.0).then(|| widest(ui, ends, egui::TextStyle::Body)),
        volume: VOLUME_WIDTH + gap + VOLUME_VALUE,
        speed: button + ui.spacing().icon_spacing + widest(ui, speeds, egui::TextStyle::Button),
        gap,
    }
}

/// The width of the widest of `texts` in `style`, up to a whole point.
fn widest(ui: &egui::Ui, texts: impl IntoIterator<Item = String>, style: egui::TextStyle) -> f32 {
    let font = style.resolve(ui.style());
    texts.into_iter().map(|t| ui.painter().layout_no_wrap(t, font.clone(), LIGHT).size().x).fold(0.0, f32::max).ceil()
}

/// The rest of a part's room after its widget `r`, `width` points from the widget's left edge: the
/// parts after it stay where they are, whatever it shows (#374).
fn fill(ui: &mut egui::Ui, r: &egui::Response, width: f32) {
    let rest = width - r.rect.width();
    if rest > 0.0 {
        ui.add_space(rest);
    }
}

/// Full screen, or the way out at full screen, as View > Full screen and F11: true when clicked.
fn full_button(ui: &mut egui::Ui, full: bool, i18n: &I18n) -> bool {
    let (icon, tip) = if full { (Line::LeaveFull, "video-leave-full") } else { (Line::FullScreen, "video-full") };
    icon_button(ui, icon, &i18n.t(tip), true)
}

/// The gear, with the speed written beside it when it is not the normal one, and its menu of the
/// speeds (#374), in a room `width` points wide, the gear at its left: the speed chosen, if any.
fn speed_menu(ui: &mut egui::Ui, speed: f64, shown: Option<String>, width: f32, i18n: &I18n) -> Option<f64> {
    let icon = crate::icons::line_in(ui.ctx(), Line::Settings, ICON, LIGHT);
    let button = match shown {
        Some(text) => egui::Button::image_and_text(icon, egui::RichText::new(text).color(LIGHT)),
        None => egui::Button::image(icon),
    };
    let decimal = i18n.t("decimal-separator");
    let name = |s: f64| if normal(s) { i18n.t("video-speed-normal") } else { speed_text(s, &decimal) };
    let mut chosen = None;
    let (r, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        ui.label(egui::RichText::new(i18n.t("video-speed")).strong());
        for s in SPEEDS {
            if crate::browser::chosen(&ui.radio((s - speed).abs() < 1e-6, name(s))) {
                chosen = Some(s);
            }
        }
    });
    fill(ui, &r, width);
    r.on_hover_text(i18n.t_args("video-speed-tip", &[("speed", &name(speed))]));
    chosen
}

/// The subtitles' button, crossed out while they are off, and its menu (#193): Off and each track
/// by name. The choice made, if any: `Some(None)` for Off.
fn subtitles_menu(ui: &mut egui::Ui, names: &[(i64, String)], on: Option<i64>, i18n: &I18n) -> Option<Option<i64>> {
    let icon = crate::icons::line_in(ui.ctx(), if on.is_some() { Line::Subtitles } else { Line::SubtitlesOff }, ICON, LIGHT);
    let mut chosen = None;
    let (r, _) = egui::containers::menu::MenuButton::from_button(egui::Button::image(icon)).ui(ui, |ui| {
        ui.label(egui::RichText::new(i18n.t("video-subtitles")).strong());
        if crate::browser::chosen(&ui.radio(on.is_none(), i18n.t("video-subtitles-off"))) {
            chosen = Some(None);
        }
        for (id, name) in names {
            if crate::browser::chosen(&ui.radio(on == Some(*id), name)) {
                chosen = Some(Some(*id));
            }
        }
    });
    let tip = match on.and_then(|i| names.iter().find(|(id, _)| *id == i)) {
        Some((_, name)) => i18n.t_args("video-subtitles-tip", &[("track", name)]),
        None => i18n.t("video-subtitles-tip-off"),
    };
    r.on_hover_text(tip);
    chosen
}

/// The audio tracks' button and its menu (#193): the track chosen, if any.
fn audio_menu(ui: &mut egui::Ui, names: &[(i64, String)], on: Option<i64>, i18n: &I18n) -> Option<i64> {
    let icon = crate::icons::line_in(ui.ctx(), Line::AudioTrack, ICON, LIGHT);
    let mut chosen = None;
    let (r, _) = egui::containers::menu::MenuButton::from_button(egui::Button::image(icon)).ui(ui, |ui| {
        ui.label(egui::RichText::new(i18n.t("video-audio-track")).strong());
        for (id, name) in names {
            if crate::browser::chosen(&ui.radio(on == Some(*id), name)) {
                chosen = Some(*id);
            }
        }
    });
    let name = on.and_then(|i| names.iter().find(|(id, _)| *id == i)).map_or("", |(_, n)| n.as_str());
    r.on_hover_text(i18n.t_args("video-audio-track-tip", &[("track", name)]));
    chosen
}

/// Side of the icons of the bar.
const ICON: f32 = 18.0;

/// The time, "0:42 / 2:41:18" or the time left "−2:40:36", in a room `width` points wide: a click
/// switches (#374), true then.
fn time_label(ui: &mut egui::Ui, text: String, width: f32, i18n: &I18n, bar: &Bar) -> bool {
    let tip = if bar.time_left { "video-time-total" } else { "video-time-left" };
    let label = egui::Label::new(egui::RichText::new(text).color(LIGHT).monospace()).sense(egui::Sense::click()).selectable(false);
    let r = ui.add(label);
    fill(ui, &r, width);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(i18n.t(tip)).clicked()
}

/// "Ends at 19:43" (#374), in a room `width` points wide, looked at again when the minute changes:
/// a paused video sends no frames.
fn end_label(ui: &mut egui::Ui, text: String, width: f32, now: jiff::civil::Time) {
    let r = ui.label(egui::RichText::new(text).color(Color32::from_gray(190)));
    fill(ui, &r, width);
    ui.ctx().request_repaint_after(std::time::Duration::from_secs((60 - i64::from(now.second().clamp(0, 59))) as u64));
}

/// The timeline, `width` points wide, a mark at the start of each chapter: a click or a drag moves
/// the video there. True when it did.
fn timeline(ui: &mut egui::Ui, player: &mpv::Player, (pos, length): (f64, f64), width: f32, chapters: &[mpv::Chapter], i18n: &I18n) -> bool {
    let mut sought = false;
    ui.spacing_mut().slider_width = width;
    let mut at = pos;
    let r = crate::ticked::styled(ui, |ui| ui.add(egui::Slider::new(&mut at, 0.0..=length.max(0.001)).show_value(false))).accessible_name(i18n.t("video-timeline"));
    // The part of the bar the handle's centre runs on (egui's `SliderCore::position_range`).
    let track = egui::Rangef::new(r.rect.left(), r.rect.right()).shrink(r.rect.height() / 2.5);
    let id = r.id.with("target");
    let mut target = ui.data(|d| d.get_temp::<Option<f64>>(id)).flatten();
    // With Shift held while dragging, the time moves FINE times slower than the pointer, from
    // where it was when Shift was pressed (#165).
    let fine_id = r.id.with("fine");
    let pointer = crate::input_hook::dragged_to(ui, &r).map(|p| p.x);
    // As it was while the pointer moved: pressed after that in a slow frame, it starts from there in
    // the next one.
    let fine_drag = crate::input_hook::at_move(ui.ctx()).shift;
    if r.dragged() && fine_drag != ui.input(|i| i.modifiers.shift) {
        ui.ctx().request_repaint();
    }
    // Let go with Shift still held, it stays where the slow drag has come.
    let anchor = ui.data(|d| d.get_temp::<(f32, f64)>(fine_id));
    let fine_end = r.drag_stopped() && anchor.is_some() && ui.input(crate::input_hook::at_release).shift;
    if (r.dragged() && fine_drag || fine_end) && let Some(x) = pointer {
        let anchor = anchor.unwrap_or((x, target.unwrap_or(pos)));
        at = fine(anchor, x, track.span(), length);
        ui.data_mut(|d| {
            d.insert_temp(fine_id, anchor);
            if fine_end {
                d.remove::<(f32, f64)>(fine_id);
            }
        });
    } else {
        ui.data_mut(|d| d.remove::<(f32, f64)>(fine_id));
        // A click or a drag goes to the time shown under the pointer, worked out the same way
        // (`time_at`), not to egui's own reading of the bar (Piero, 23/11: "near, not it").
        if r.changed() && let Some(x) = pointer {
            at = time_at(x, track, length);
        }
    }
    for (to, exact) in timeline_seeks(&mut target, r.changed(), r.dragged(), r.drag_stopped(), at) {
        if exact {
            log!("video: timeline to {to:.3} s, exact");
        }
        player.seek(to, exact);
        sought = true;
    }
    ui.data_mut(|d| d.insert_temp(id, target));
    chapter_marks(ui, r.rect.center().y, track, length, chapters);
    // The time under the pointer, before clicking (#165), with its chapter's name (#374).
    if let Some(p) = r.hover_pos() {
        let at = time_at(p.x, track, length);
        r.on_hover_text_at_pointer(pointed(at, chapters, i18n));
    }
    sought
}

/// A short line across the timeline at the start of each chapter but the first (#374).
fn chapter_marks(ui: &egui::Ui, y: f32, track: egui::Rangef, length: f64, chapters: &[mpv::Chapter]) {
    if length <= 0.0 {
        return;
    }
    let stroke = egui::Stroke::new(2.0, Color32::from_gray(245));
    for c in chapters.iter().filter(|c| c.start > 0.0 && c.start < length) {
        let x = track.min + (c.start / length) as f32 * track.span();
        ui.painter().line_segment([egui::pos2(x, y - 5.0), egui::pos2(x, y + 5.0)], stroke);
    }
}

/// The tip of the timeline at `at`: its time, and the name of its chapter ("Chapter 3" for one
/// without a title).
fn pointed(at: f64, chapters: &[mpv::Chapter], i18n: &I18n) -> String {
    let Some(i) = chapter_at(chapters, at) else { return mpv::clock(at) };
    let name = chapters[i].title.clone().unwrap_or_else(|| i18n.t_args("video-chapter-number", &[("n", &(i + 1).to_string())]));
    i18n.t_args("video-timeline-chapter", &[("time", &mpv::clock(at)), ("chapter", &name)])
}

/// How many times slower than the pointer a drag with Shift moves the time (#165).
const FINE: f64 = 10.0;

/// The time under the pointer at `x` on a timeline whose handle runs along `track`, of `length`
/// seconds (#165).
fn time_at(x: f32, track: egui::Rangef, length: f64) -> f64 {
    let f = if track.span() > 0.0 { ((x - track.min) / track.span()).clamp(0.0, 1.0) } else { 0.0 };
    f64::from(f) * length
}

/// The time of a drag with Shift: from `anchor` (pointer and time when Shift was pressed), `FINE`
/// times slower than the pointer along a track `width` pixels long, within the video.
fn fine(anchor: (f32, f64), x: f32, width: f32, length: f64) -> f64 {
    if width <= 0.0 {
        return anchor.1;
    }
    (anchor.1 + f64::from(x - anchor.0) / f64::from(width) * length / FINE).clamp(0.0, length)
}

/// The seeks of the timeline in one frame (`at`: the bar's value now): while dragging, to the
/// nearest keyframe (fast); when let go, exact to the point chosen, kept in `target` between
/// frames: by then the bar shows where the player is, the keyframe (#165, Piero 23/11/2026: a
/// click "goes before or after the point clicked"). A click that does not move is exact at once.
fn timeline_seeks(target: &mut Option<f64>, changed: bool, dragged: bool, stopped: bool, at: f64) -> Vec<(f64, bool)> {
    let mut seeks = Vec::new();
    if changed && dragged {
        *target = Some(at);
        seeks.push((at, false));
    } else if changed {
        *target = None;
        seeks.push((at, true));
    }
    if stopped && let Some(to) = target.take() {
        seeks.push((to, true));
    }
    seeks
}

/// Where the time and the bar stand: at the end of a video played to its end. mpv keeps the last
/// frame there, whose own time is one frame before the length: the time read 0:09 / 0:10 and the
/// bar stopped short of its end.
fn shown_position(pos: f64, length: f64, ended: bool) -> f64 {
    if ended && length > 0.0 { length } else { pos }
}

/// Sound off and on: true when clicked. Off, not hidden, for a video without sound (and while it
/// loads).
fn mute_button(ui: &mut egui::Ui, player: &mpv::Player, mute: bool, i18n: &I18n) -> bool {
    let audio = player.has_audio();
    let (icon, tip) = if mute { (crate::icons::Line::Mute, "video-unmute") } else { (crate::icons::Line::Volume, "video-mute") };
    let tip = if audio { i18n.t(tip) } else { i18n.t("video-no-audio") };
    let button = ui.add_enabled(audio, egui::Button::image(crate::icons::line_in(ui.ctx(), icon, ICON, LIGHT)));
    button.on_hover_text(&tip).on_disabled_hover_text(&tip).clicked()
}

fn volume_key() -> egui::Id {
    egui::Id::unique("video-volume-id")
}

/// The volume's slider, as drawn last.
pub(crate) fn volume_id(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.data(|d| d.get_temp(volume_key()))
}

/// The volume's slider, a mark every 10, the volume after it, in the light grey of the bar in both
/// themes; off for a video without sound. Tab and Shift+Tab pass over it: it has ↑ and ↓ (D342).
fn volume_slider(ui: &mut egui::Ui, player: &mpv::Player, volume: &mut u32, i18n: &I18n) {
    let own = volume_id(ui.ctx());
    crate::tab_order::pass_back(ui.ctx(), |id| Some(id) == own);
    let audio = player.has_audio();
    ui.spacing_mut().slider_width = VOLUME_WIDTH;
    let r = ui
        .add_enabled_ui(audio, |ui| {
            ui.visuals_mut().override_text_color = Some(LIGHT);
            let marks = crate::ticked::Marks::new(&(0..=100), Some(f64::from(VOLUME_STEP)));
            let r = crate::ticked::add(ui, egui::Slider::new(volume, 0..=100).show_value(false), &marks);
            let shown = egui::Label::new(egui::RichText::new(format!("{volume}{}", crate::human::suffix(i18n, "unit-percent"))).color(LIGHT).monospace());
            ui.add_sized([VOLUME_VALUE, ui.spacing().interact_size.y], shown);
            r
        })
        .inner;
    let r = r.on_hover_text(i18n.t_args("video-volume", &[("volume", &volume.to_string())])).on_disabled_hover_text(i18n.t("video-no-audio"));
    if r.changed() {
        player.set_volume(*volume);
    }
    ui.data_mut(|d| d.insert_temp(volume_key(), r.id));
    crate::tab_order::pass_on(&r);
    // The arrows change the volume through `viewer_keys`: a focused slider would move as well.
    if r.has_focus() {
        r.surrender_focus();
    }
}
#[cfg(test)]
mod tests {
    /// #165: the time under the pointer, and a drag with Shift ten times finer.
    #[test]
    fn timeline_time_under_pointer_and_fine_drag_165() {
        use super::{fine, time_at};
        let track = egui::Rangef::new(100.0, 1100.0);
        assert_eq!(time_at(100.0, track, 200.0), 0.0);
        assert_eq!(time_at(600.0, track, 200.0), 100.0);
        assert_eq!(time_at(1500.0, track, 200.0), 200.0);
        assert_eq!(time_at(50.0, track, 200.0), 0.0);
        // 100 pixels of a 1000-pixel track on 200 s: 20 s without Shift, 2 s with it.
        assert!((fine((500.0, 80.0), 600.0, 1000.0, 200.0) - 82.0).abs() < 1e-9);
        assert!((fine((500.0, 80.0), 400.0, 1000.0, 200.0) - 78.0).abs() < 1e-9);
        assert_eq!(fine((500.0, 1.0), 0.0, 1000.0, 200.0), 0.0);
        assert_eq!(fine((500.0, 80.0), 600.0, 0.0, 200.0), 80.0);
    }

    /// #165, a click on the timeline lands where clicked (Piero, 23/11/2026: "it goes before or
    /// after the point clicked"). A click almost always moves the pointer a little: it is a drag,
    /// which seeks to keyframes while held; when let go the bar already shows the keyframe the
    /// player is at, and the exact seek went there instead of to the point chosen.
    #[test]
    fn timeline_release_lands_where_chosen_165() {
        use super::timeline_seeks;
        let mut target = None;
        // Pressed and moved to 60 s: a fast seek, to the nearest keyframe (58 s).
        assert_eq!(timeline_seeks(&mut target, true, true, false, 60.0), vec![(60.0, false)]);
        // Let go: the bar shows 58 s, where the player is; the exact seek goes to 60 s.
        assert_eq!(timeline_seeks(&mut target, false, false, true, 58.0), vec![(60.0, true)]);
        // Nothing left for the next frames.
        assert_eq!(timeline_seeks(&mut target, false, false, false, 60.0), vec![]);
        // A click that does not move: exact at once, nothing more when let go.
        assert_eq!(timeline_seeks(&mut target, true, false, false, 30.0), vec![(30.0, true)]);
        assert_eq!(timeline_seeks(&mut target, false, false, false, 30.0), vec![]);
    }

    #[test]
    fn at_the_end_the_time_and_the_bar_reach_the_length() {
        use super::shown_position;
        assert_eq!(shown_position(9.958, 10.0, true), 10.0);
        assert_eq!(shown_position(4.2, 10.0, false), 4.2);
        assert_eq!(shown_position(0.0, 0.0, true), 0.0);
    }

    /// #374, #231: the widest bar (chapters, full screen, the room of a speed beside the gear, the
    /// time of a video of 11 hours) in a window at its least width (`frame::LEAST_WINDOW`),
    /// with the app's fonts, in English and Italian: with the viewer's margin and the bar's own (8
    /// points each side), its last button ends inside the window. `parts` keeps the timeline at
    /// `TIMELINE_MIN` at least, so in a narrower window the buttons after it would go past the edge.
    #[test]
    fn the_widest_bar_fits_the_least_window() {
        use super::widths;
        use crate::i18n::I18n;
        use crate::video_times::{Part, Tracks, parts_with};
        let least = crate::frame::LEAST_WINDOW[0];
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let mut right = 0.0;
            for _ in 0..2 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(least, 300.0))), ..Default::default() };
                ctx.run_ui(input, |ui| {
                    let w = widths(ui, 11.0 * 3600.0, "10:30:00 / 11:00:00", &i18n);
                    let list = parts_with(least - 32.0, &w, true, true, Tracks { subtitles: true, audio: true });
                    let width = |p: &Part| match p {
                        Part::Time => w.time,
                        Part::EndTime => w.end.unwrap_or(0.0),
                        Part::Timeline(t) => *t,
                        Part::Volume => w.volume,
                        Part::Speed => w.speed,
                        _ => w.button,
                    };
                    right = 16.0 + list.iter().map(width).sum::<f32>() + w.gap * (list.len() - 1) as f32;
                })
                .textures_delta
                .clear();
            }
            assert!(right <= least, "{lang}: the bar ends {right} points from the left, past a window {least} wide");
        }
    }

    /// The bar without a player, drawn as `controls` draws it in a window 1280 points wide, the
    /// parts that need a player by a space as wide: where the timeline is and how wide, and where
    /// the last part ends.
    fn drawn(ctx: &egui::Context, i18n: &crate::i18n::I18n, (pos, length): (f64, f64), left: bool, speed: f64, now: jiff::civil::Time) -> (egui::Rect, f32) {
        use super::{Bar, end_label, speed_menu, time_label, widths};
        use crate::video_times::{Part, ends_at, normal, parts, speed_text, time_text};
        let (mut timeline, mut right) = (egui::Rect::NOTHING, 0.0);
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 40.0))), ..Default::default() };
            ctx.run_ui(input, |ui| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 40.0));
                let builder = egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center));
                ui.scope_builder(builder, |ui| {
                    let time = time_text(pos, length, left, speed);
                    let end = ends_at(now, pos, length, speed).map(|t| i18n.t_args("video-ends-at", &[("time", &t.strftime("%H:%M").to_string())]));
                    let shown = (!normal(speed)).then(|| speed_text(speed, &i18n.t("decimal-separator")));
                    let w = widths(ui, length, &time, i18n);
                    let bar = Bar { held: None, time_left: left, now, full: Some(false) };
                    for part in parts(ui.available_width(), &w, true, true) {
                        match part {
                            Part::Time => _ = time_label(ui, time.clone(), w.time, i18n, &bar),
                            Part::EndTime => end_label(ui, end.clone().unwrap_or_default(), w.end.unwrap_or(0.0), now),
                            Part::Speed => _ = speed_menu(ui, speed, shown.clone(), w.speed, i18n),
                            Part::Timeline(t) => timeline = ui.allocate_exact_size(egui::vec2(t, 18.0), egui::Sense::hover()).0,
                            Part::Volume => _ = ui.allocate_exact_size(egui::vec2(w.volume, 18.0), egui::Sense::hover()),
                            _ => _ = ui.allocate_exact_size(egui::vec2(w.button, 18.0), egui::Sense::hover()),
                        }
                    }
                    right = ui.min_rect().right();
                });
            })
            .textures_delta
            .clear();
        }
        (timeline, right)
    }

    /// Audit 6/12 V.1: a length past any clock, infinite or not a number draws the bar, times and
    /// widths, without "Ends at" and without a panic (the end time panicked in every frame).
    #[test]
    fn a_length_past_any_clock_draws_the_bar() {
        use jiff::civil::time;
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let i18n = crate::i18n::I18n::new("en");
        for length in [1e27, 1e300, f64::MAX, f64::INFINITY, f64::NAN] {
            for left in [false, true] {
                assert!(crate::video_times::ends_at(time(19, 0, 0, 0), 42.0, length, 0.5).is_none());
                let (timeline, right) = drawn(&ctx, &i18n, (42.0, length), left, 0.5, time(19, 0, 0, 0));
                assert!(timeline.width() >= crate::video_times::TIMELINE_MIN && right > 0.0, "length {length}, time left {left}");
            }
        }
    }

    /// #374: the timeline stays where it is and as long, and the buttons after it in their place,
    /// whatever the bar writes: the total or the time left (T), every speed (the speed written
    /// beside the gear or not), the time past 10:00, the end time at any minute; in English and
    /// Italian. Before, the time "0:33 / 1:40" and "−1:07" were measured as written, and the
    /// timeline took the rest.
    #[test]
    fn the_bar_stays_still() {
        use crate::i18n::I18n;
        use crate::video_times::SPEEDS;
        use jiff::civil::time;
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for length in [100.0, 700.0, 4000.0] {
                let first = drawn(&ctx, &i18n, (0.0, length), false, 1.0, time(19, 0, 0, 0));
                for pos in [0.0, 33.0, 599.0, 600.0, length] {
                    for left in [false, true] {
                        for speed in SPEEDS {
                            for now in [time(0, 0, 0, 0), time(8, 8, 0, 0), time(11, 11, 0, 0), time(20, 8, 0, 0), time(23, 58, 0, 0)] {
                                let at = drawn(&ctx, &i18n, (pos.min(length), length), left, speed, now);
                                assert_eq!(at, first, "{lang}, a video of {length} s at {pos} s, time left {left}, speed {speed}, {now}: the timeline and the last button moved");
                            }
                        }
                    }
                }
            }
        }
    }
}
