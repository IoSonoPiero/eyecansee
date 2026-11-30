//! What the bar under a video works out without egui (#374): the time written (the length or the
//! time left), the clock time the video ends at, and which parts of the bar fit a window, in their
//! order.

use crate::mpv;

/// Seconds the jump buttons and J, L move a video: 10 back, 30 forward, as Jellyfin (#374).
pub(crate) const JUMP_BACK: f64 = 10.0;
pub(crate) const JUMP_ON: f64 = 30.0;

/// The time written on the bar: "0:42 / 2:41:18", or with `left` the time left, "−2:40:36"
/// (rounded up: it says −0:00 only at the end). The time left of a video whose length is not known
/// is its position alone.
pub(crate) fn time_text(pos: f64, length: f64, left: bool) -> String {
    if !left {
        return format!("{} / {}", mpv::clock(pos), mpv::clock(length));
    }
    if length <= 0.0 {
        return mpv::clock(pos);
    }
    // A thousandth taken off before rounding up: 10 − 8.999999999 is not two seconds.
    format!("−{}", mpv::clock((left_at(pos, length) - 0.001).max(0.0).ceil()))
}

/// Seconds until the end, from `pos`.
fn left_at(pos: f64, length: f64) -> f64 {
    (length - pos).max(0.0)
}

/// The clock time the video ends at, from `now`; `None` while its length is not known.
pub(crate) fn ends_at(now: jiff::civil::Time, pos: f64, length: f64) -> Option<jiff::civil::Time> {
    if length <= 0.0 {
        return None;
    }
    Some(now.wrapping_add(jiff::SignedDuration::from_secs_f64(left_at(pos, length))))
}

/// The parts of the bar, in their order from left to right (#374).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Part {
    Back,
    Play,
    On,
    Time,
    EndTime,
    /// The timeline, with its width.
    Timeline(f32),
    Mute,
    Volume,
}

/// The widths of the parts, measured by the bar: a button, the time, the end time (none while the
/// length is not known), the volume's slider with its value, the space between two parts.
pub(crate) struct Widths {
    pub button: f32,
    pub time: f32,
    pub end: Option<f32>,
    pub volume: f32,
    pub gap: f32,
}

/// The narrowest the timeline gets before the end time goes, then the volume slider.
pub(crate) const TIMELINE_MIN: f32 = 40.0;

/// The parts that fit `room` points, in their order. Narrower, the timeline shrinks first down to
/// `TIMELINE_MIN`, then the end time goes, then the volume slider (the button stays).
pub(crate) fn parts(room: f32, w: &Widths) -> Vec<Part> {
    let list = |end: bool, volume: bool| {
        let mut list = vec![Part::Back, Part::Play, Part::On, Part::Time];
        if end {
            list.push(Part::EndTime);
        }
        list.extend([Part::Timeline(0.0), Part::Mute]);
        if volume {
            list.push(Part::Volume);
        }
        list
    };
    let width = |p: &Part| match p {
        Part::Time => w.time,
        Part::EndTime => w.end.unwrap_or(0.0),
        Part::Timeline(_) => 0.0,
        Part::Volume => w.volume,
        _ => w.button,
    };
    let timeline = |list: &[Part]| room - list.iter().map(width).sum::<f32>() - w.gap * (list.len() - 1) as f32;
    // What goes first when the timeline would be narrower than its least.
    let (mut end, mut volume) = (w.end.is_some(), true);
    while timeline(&list(end, volume)) < TIMELINE_MIN && (end || volume) {
        if end { end = false } else { volume = false }
    }
    let mut list = list(end, volume);
    let t = timeline(&list).max(TIMELINE_MIN);
    for p in &mut list {
        if let Part::Timeline(width) = p {
            *width = t;
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::time;

    /// #374: the time left, at the end of a video and with a length not known; the total as before.
    #[test]
    fn time_left_written() {
        assert_eq!(time_text(42.0, 9678.0, false), "0:42 / 2:41:18");
        assert_eq!(time_text(42.0, 9678.0, true), "−2:40:36");
        assert_eq!(time_text(0.0, 10.0, true), "−0:10");
        // At the end, and a hair before it: −0:01 until it is over.
        assert_eq!(time_text(10.0, 10.0, true), "−0:00");
        assert_eq!(time_text(9.958, 10.0, true), "−0:01");
        assert_eq!(time_text(12.0, 10.0, true), "−0:00");
        // The length not known yet: the position alone; the total as today.
        assert_eq!(time_text(42.0, 0.0, true), "0:42");
        assert_eq!(time_text(42.0, 0.0, false), "0:42 / 0:00");
    }

    /// #374: the clock time of the end, from the time left, and across midnight.
    #[test]
    fn end_time_from_position_and_length() {
        assert_eq!(ends_at(time(19, 0, 0, 0), 0.0, 43.0 * 60.0), Some(time(19, 43, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 600.0, 3600.0), Some(time(19, 50, 0, 0)));
        assert_eq!(ends_at(time(23, 50, 0, 0), 0.0, 1800.0), Some(time(0, 20, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 600.0, 600.0), Some(time(19, 0, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 5.0, 0.0), None);
    }

    /// #374: the order of the bar, kept as the window narrows: the timeline shrinks first, then
    /// the end time goes, then the volume slider; nothing else.
    #[test]
    fn order_kept_when_the_window_narrows() {
        use Part::*;
        let w = Widths { button: 30.0, time: 120.0, end: Some(90.0), volume: 140.0, gap: 4.0 };
        let names = |parts: &[Part]| parts.iter().map(|p| if let Timeline(_) = p { Timeline(0.0) } else { *p }).collect::<Vec<_>>();
        let timeline = |parts: &[Part]| parts.iter().find_map(|p| if let Timeline(t) = p { Some(*t) } else { None }).unwrap();
        let all = vec![Back, Play, On, Time, EndTime, Timeline(0.0), Mute, Volume];
        // Wide: all, the timeline gets the rest: 4 buttons, time, end, volume, 7 gaps = 498.
        let wide = parts(1000.0, &w);
        assert_eq!(names(&wide), all);
        assert_eq!(timeline(&wide), 1000.0 - 498.0);
        // Narrower: the timeline down to its least, all still there.
        assert_eq!(names(&parts(538.0, &w)), all);
        assert_eq!(timeline(&parts(538.0, &w)), TIMELINE_MIN);
        // Then the end time goes, then the volume slider; the order of the rest stays.
        assert_eq!(names(&parts(537.0, &w)), vec![Back, Play, On, Time, Timeline(0.0), Mute, Volume]);
        let no_volume = parts(350.0, &w);
        assert_eq!(names(&no_volume), vec![Back, Play, On, Time, Timeline(0.0), Mute]);
        // Narrower still: nothing more goes, the timeline keeps its least.
        assert_eq!(names(&parts(100.0, &w)), names(&no_volume));
        assert_eq!(timeline(&parts(100.0, &w)), TIMELINE_MIN);
        // The length not known: no end time.
        assert_eq!(names(&parts(1000.0, &Widths { end: None, ..w })), vec![Back, Play, On, Time, Timeline(0.0), Mute, Volume]);
    }
}
