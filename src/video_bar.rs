//! The bar under a video in the viewer: play and pause, the time, the timeline, the sound. Split
//! from `video.rs` on 2026-11-30, before #374.

use eframe::egui::{self, Color32, Rect, vec2};

use crate::i18n::I18n;
use crate::mpv;

/// Height of the bar under the video.
pub(crate) const BAR: f32 = 40.0;
/// Width of the volume slider, and the volume a key or a wheel notch adds or takes away.
const VOLUME_WIDTH: f32 = 90.0;
pub(crate) const VOLUME_STEP: i32 = 5;
/// Width of the volume written after its slider ("100 %").
const VOLUME_VALUE: f32 = 44.0;

/// Play/pause, time, position, then sound off and volume. On the viewer's dark background in both themes.
/// What was asked: the timeline sought, and play or pause (done by the caller, after the frames
/// kept: `video_back`). `held`: a frame kept is shown, or being made: the time and the bar stay on
/// it and the button on play, while mpv goes back and steps forward underneath (Piero, 23/11/2026).
pub(crate) fn controls(ui: &mut egui::Ui, rect: Rect, player: &mpv::Player, sound: (&mut u32, &mut bool), i18n: &I18n, held: Option<f64>) -> (bool, bool) {
    let builder = egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center));
    ui.scope_builder(builder, |ui| {
        let (mut sought, mut toggle) = (false, false);
        crate::theme::on_dark(ui);
        let light = Color32::from_gray(225);
        let paused = held.is_some() || player.paused();
        let (icon, tip) = if paused { (crate::icons::Line::Play, "video-play") } else { (crate::icons::Line::Pause, "video-pause") };
        if ui.add(egui::Button::image(crate::icons::line_in(ui.ctx(), icon, 18.0, light))).on_hover_text(i18n.t(tip)).clicked() {
            toggle = true;
        }
        let length = player.duration();
        let pos = held.unwrap_or_else(|| shown_position(player.position(), length, player.ended()));
        ui.label(egui::RichText::new(format!("{} / {}", mpv::clock(pos), mpv::clock(length))).color(light).monospace());
        // Room on the right for the sound: the button (as wide as the play one), the slider and
        // the volume.
        let sound_width = VOLUME_WIDTH + VOLUME_VALUE + 4.0 * ui.spacing().item_spacing.x + 34.0;
        ui.spacing_mut().slider_width = (ui.available_width() - sound_width).max(40.0);
        let mut at = pos;
        let r = crate::ticked::styled(ui, |ui| ui.add(egui::Slider::new(&mut at, 0.0..=length.max(0.001)).show_value(false)));
        // The part of the bar the handle's centre runs on (egui's `SliderCore::position_range`).
        let track = egui::Rangef::new(r.rect.left(), r.rect.right()).shrink(r.rect.height() / 2.5);
        let id = r.id.with("target");
        let mut target = ui.data(|d| d.get_temp::<Option<f64>>(id)).flatten();
        // With Shift held while dragging, the time moves FINE times slower than the pointer, from
        // where it was when Shift was pressed (#165).
        let fine_id = r.id.with("fine");
        let pointer = r.interact_pointer_pos().map(|p| p.x);
        if r.dragged() && ui.input(|i| i.modifiers.shift) && let Some(x) = pointer {
            let anchor = ui.data(|d| d.get_temp::<(f32, f64)>(fine_id)).unwrap_or((x, target.unwrap_or(pos)));
            at = fine(anchor, x, track.span(), length);
            ui.data_mut(|d| d.insert_temp(fine_id, anchor));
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
        // The time under the pointer, before clicking (#165).
        if let Some(p) = r.hover_pos() {
            r.on_hover_text_at_pointer(mpv::clock(time_at(p.x, track, length)));
        }
        sound_controls(ui, player, sound, i18n);
        (sought, toggle)
    })
    .inner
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

/// Sound off and volume; off, not hidden, for a video without sound (and while it loads).
fn sound_controls(ui: &mut egui::Ui, player: &mpv::Player, (volume, mute): (&mut u32, &mut bool), i18n: &I18n) {
    let audio = player.has_audio();
    let (icon, tip) = if *mute { (crate::icons::Line::Mute, "video-unmute") } else { (crate::icons::Line::Volume, "video-mute") };
    let tip = if audio { i18n.t(tip) } else { i18n.t("video-no-audio") };
    let button = ui.add_enabled(audio, egui::Button::image(crate::icons::line_in(ui.ctx(), icon, 18.0, Color32::from_gray(225))));
    if button.on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
        *mute = !*mute;
        player.set_mute(*mute);
    }
    ui.spacing_mut().slider_width = VOLUME_WIDTH;
    // A mark every 10, the volume after it; in the light grey of the bar, in both themes.
    let light = Color32::from_gray(225);
    let r = ui
        .add_enabled_ui(audio, |ui| {
            ui.visuals_mut().override_text_color = Some(light);
            let marks = crate::ticked::Marks::new(&(0..=100), Some(f64::from(VOLUME_STEP)));
            let r = crate::ticked::add(ui, egui::Slider::new(volume, 0..=100).show_value(false), &marks);
            let shown = egui::Label::new(egui::RichText::new(format!("{volume} %")).color(light).monospace());
            ui.add_sized([VOLUME_VALUE, ui.spacing().interact_size.y], shown);
            r
        })
        .inner;
    let r = r.on_hover_text(i18n.t_args("video-volume", &[("volume", &volume.to_string())])).on_disabled_hover_text(&tip);
    if r.changed() {
        player.set_volume(*volume);
    }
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
}
