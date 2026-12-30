//! What the bar under a video works out without egui (#374): the time written (the length or the
//! time left), the clock time the video ends at, the chapter before and after a moment, the steps
//! of the speed, and which parts of the bar fit a window, in their order.

use crate::mpv;

/// Seconds the jump buttons and J, L move a video: 10 back, 30 forward, as Jellyfin (#374).
pub(crate) const JUMP_BACK: f64 = 10.0;
pub(crate) const JUMP_ON: f64 = 30.0;

/// The speeds of the gear's menu, Jellyfin's up to 2× (#374).
pub(crate) const SPEEDS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// Further into a chapter than this, Previous chapter goes back to its start; nearer to it, to the
/// start of the one before: mpv's `chapter-seek-threshold`, 5 s, as the Previous button of the
/// music players.
pub(crate) const CHAPTER_BACK: f64 = 5.0;

/// A chapter starting less than this after the moment is not the next one: just after Next
/// chapter, mpv can read the time a frame before the chapter's start.
const CHAPTER_NEAR: f64 = 0.25;

/// The time written on the bar: "0:42 / 2:41:18", or with `left` the time left at `speed`,
/// "−2:40:36" (rounded up: it says −0:00 only at the end). The time left of a video whose length is
/// not known is its position alone.
pub(crate) fn time_text(pos: f64, length: f64, left: bool, speed: f64) -> String {
    if !left {
        return format!("{} / {}", mpv::clock(pos), mpv::clock(length));
    }
    if length <= 0.0 {
        return mpv::clock(pos);
    }
    // A thousandth taken off before rounding up: 10 − 8.999999999 is not two seconds.
    format!("−{}", mpv::clock((left_at(pos, length, speed) - 0.001).max(0.0).ceil()))
}

/// The widest times the bar can write for a video of `length` (#374): the total at the end
/// ("1:40 / 1:40"), and the time left at the start at the slowest speed ("−3:20"). The bar keeps
/// room for the wider of the two, so that neither the timeline nor the buttons after it move when
/// the time grows, T switches the form or the speed changes. Without a length nothing bounds the
/// position: the caller adds the time written now.
pub(crate) fn widest_times(length: f64) -> [String; 2] {
    [time_text(length, length, false, 1.0), time_text(0.0, length, true, SPEEDS[0])]
}

/// Seconds of the clock until the end, from `pos` at `speed`.
fn left_at(pos: f64, length: f64, speed: f64) -> f64 {
    (length - pos).max(0.0) / speed.max(0.01)
}

/// The longest time left that still has an end time: a clock time without the day says nothing
/// from a day away (audit 6/12 V.4).
const ENDS_WITHIN: f64 = 24.0 * 3600.0;

/// The time now. In the `pictures` of the guide always the same: the one shown must not depend on
/// when they are taken.
pub(crate) fn clock(pictures: bool) -> jiff::civil::Time {
    if pictures { jiff::civil::time(18, 30, 0, 0) } else { jiff::ZonedDateTime::now().time() }
}

/// The clock time the video ends at, from `now`, at `speed`; `None` while its length is not known,
/// when the time left cannot be a duration (a length, position or speed not a number or infinite:
/// a file can declare a length of 1e27 s, or an infinite one, and mpv says it as it is, audit 6/12
/// V.1, a panic before), and when 24 hours or more are left at this speed (V.4).
pub(crate) fn ends_at(now: jiff::civil::Time, pos: f64, length: f64, speed: f64) -> Option<jiff::civil::Time> {
    if length <= 0.0 || ![pos, length, speed].iter().all(|v| v.is_finite()) {
        return None;
    }
    let left = left_at(pos, length, speed);
    if left >= ENDS_WITHIN {
        return None;
    }
    Some(now.wrapping_add(jiff::SignedDuration::try_from_secs_f64(left).ok()?))
}

/// One step slower (`up` false) or faster in `SPEEDS` from `now` (the nearest of the list, for a
/// speed set otherwise); the ends stay where they are.
pub(crate) fn speed_step(now: f64, up: bool) -> f64 {
    let at = (0..SPEEDS.len()).min_by(|&a, &b| (SPEEDS[a] - now).abs().total_cmp(&(SPEEDS[b] - now).abs())).unwrap_or(2);
    let to = if up { (at + 1).min(SPEEDS.len() - 1) } else { at.saturating_sub(1) };
    SPEEDS[to]
}

/// The normal speed, 1×.
pub(crate) fn normal(speed: f64) -> bool {
    (speed - 1.0).abs() < 1e-6
}

/// A speed written with the language's decimal separator: "1.5×", "1,5×".
pub(crate) fn speed_text(speed: f64, decimal: &str) -> String {
    format!("{speed}×").replace('.', decimal)
}

/// The chapters shown: two or more (a single one is the whole file, as Jellyfin).
pub(crate) fn shown_chapters(chapters: &[mpv::Chapter]) -> &[mpv::Chapter] {
    if chapters.len() >= 2 { chapters } else { &[] }
}

/// Where Next chapter goes from `pos`: the start of the first chapter after it; none after the last.
pub(crate) fn chapter_after(chapters: &[mpv::Chapter], pos: f64) -> Option<f64> {
    chapters.iter().map(|c| c.start).find(|&s| s > pos + CHAPTER_NEAR)
}

/// Where Previous chapter goes from `pos`: the start of the chapter it is in, or of the one before
/// it within `CHAPTER_BACK` of its start; the start of the video before the first chapter.
pub(crate) fn chapter_before(chapters: &[mpv::Chapter], pos: f64) -> f64 {
    match chapter_at(chapters, pos) {
        Some(i) if pos - chapters[i].start > CHAPTER_BACK => chapters[i].start,
        Some(i) if i > 0 => chapters[i - 1].start,
        _ => 0.0,
    }
}

/// The chapter a moment is in (the name in the timeline's tip), by its index.
pub(crate) fn chapter_at(chapters: &[mpv::Chapter], at: f64) -> Option<usize> {
    chapters.iter().rposition(|c| c.start <= at)
}

/// The parts of the bar, in their order from left to right (#374).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Part {
    ChapterBack,
    Back,
    Play,
    On,
    ChapterOn,
    Time,
    EndTime,
    /// The timeline, with its width.
    Timeline(f32),
    /// The subtitles' menu (#193).
    Subtitles,
    /// The audio tracks' menu (#193).
    AudioTrack,
    Mute,
    Volume,
    /// The gear, with the speed's menu.
    Speed,
    /// Full screen in and out.
    Full,
}

/// The widths of the parts, measured by the bar: a button, the time, the end time (none while the
/// length is not known), the volume's slider with its value, the gear (wider with the speed
/// written beside it), the space between two parts.
pub(crate) struct Widths {
    pub button: f32,
    pub time: f32,
    pub end: Option<f32>,
    pub volume: f32,
    pub speed: f32,
    pub gap: f32,
}

/// The narrowest the timeline gets before the end time goes, then the volume slider.
pub(crate) const TIMELINE_MIN: f32 = 40.0;

/// The parts that fit `room` points, in their order, the chapter buttons with `chapters`, Full
/// screen with `full` (not for an audio file, which has no picture). Narrower, the timeline shrinks
/// first down to `TIMELINE_MIN`, then the end time goes, then the volume slider (the button stays).
/// Without the buttons of the tracks: for the tests of the layout.
#[cfg(test)]
pub(crate) fn parts(room: f32, w: &Widths, chapters: bool, full: bool) -> Vec<Part> {
    parts_with(room, w, chapters, full, Tracks::default())
}

/// The buttons of the tracks (#193): Subtitles for a video with subtitles, Audio track for a file
/// with two audio tracks or more.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Tracks {
    pub subtitles: bool,
    pub audio: bool,
}

/// As `parts`, with the buttons of the tracks after the timeline (#193).
pub(crate) fn parts_with(room: f32, w: &Widths, chapters: bool, full: bool, tracks: Tracks) -> Vec<Part> {
    let list = |end: bool, volume: bool| {
        let mut list = Vec::new();
        if chapters {
            list.push(Part::ChapterBack);
        }
        list.extend([Part::Back, Part::Play, Part::On]);
        if chapters {
            list.push(Part::ChapterOn);
        }
        list.push(Part::Time);
        if end {
            list.push(Part::EndTime);
        }
        list.push(Part::Timeline(0.0));
        if tracks.subtitles {
            list.push(Part::Subtitles);
        }
        if tracks.audio {
            list.push(Part::AudioTrack);
        }
        list.push(Part::Mute);
        if volume {
            list.push(Part::Volume);
        }
        list.push(Part::Speed);
        if full {
            list.push(Part::Full);
        }
        list
    };
    let width = |p: &Part| match p {
        Part::Time => w.time,
        Part::EndTime => w.end.unwrap_or(0.0),
        Part::Timeline(_) => 0.0,
        Part::Volume => w.volume,
        Part::Speed => w.speed,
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

    fn chapters(starts: &[f64]) -> Vec<mpv::Chapter> {
        starts.iter().map(|&start| mpv::Chapter { start, title: None }).collect()
    }

    /// #374: the time left, at the end of a video and with a length not known; the total as before.
    #[test]
    fn time_left_written() {
        assert_eq!(time_text(42.0, 9678.0, false, 1.0), "0:42 / 2:41:18");
        assert_eq!(time_text(42.0, 9678.0, true, 1.0), "−2:40:36");
        assert_eq!(time_text(0.0, 10.0, true, 1.0), "−0:10");
        // At the end, and a hair before it: −0:01 until it is over.
        assert_eq!(time_text(10.0, 10.0, true, 1.0), "−0:00");
        assert_eq!(time_text(9.958, 10.0, true, 1.0), "−0:01");
        assert_eq!(time_text(12.0, 10.0, true, 1.0), "−0:00");
        // The length not known yet: the position alone; the total as today.
        assert_eq!(time_text(42.0, 0.0, true, 1.0), "0:42");
        assert_eq!(time_text(42.0, 0.0, false, 1.0), "0:42 / 0:00");
        // At twice the speed, half the time left; at half, twice.
        assert_eq!(time_text(0.0, 100.0, true, 2.0), "−0:50");
        assert_eq!(time_text(0.0, 100.0, true, 0.5), "−3:20");
    }

    /// #374: the widest times of a video, in both forms: the time left at half the speed is twice
    /// the length, so it can be the wider one.
    #[test]
    fn widest_times_of_a_length() {
        assert_eq!(widest_times(100.0), ["1:40 / 1:40".to_string(), "−3:20".to_string()]);
        assert_eq!(widest_times(9678.0), ["2:41:18 / 2:41:18".to_string(), "−5:22:36".to_string()]);
        // 40 minutes left at half the speed take an hour more.
        assert_eq!(widest_times(2400.0)[1], "−1:20:00");
        assert_eq!(widest_times(0.0), ["0:00 / 0:00".to_string(), "0:00".to_string()]);
    }

    /// #374: the clock time of the end, from the time left, and across midnight.
    #[test]
    fn end_time_from_position_length_and_speed() {
        assert_eq!(ends_at(time(19, 0, 0, 0), 0.0, 43.0 * 60.0, 1.0), Some(time(19, 43, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 600.0, 3600.0, 1.0), Some(time(19, 50, 0, 0)));
        assert_eq!(ends_at(time(23, 50, 0, 0), 0.0, 1800.0, 1.0), Some(time(0, 20, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 600.0, 600.0, 1.0), Some(time(19, 0, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 5.0, 0.0, 1.0), None);
        // At 2×, an hour from 10 minutes in ends in 25 minutes; at 0.5×, 10 minutes in 20.
        assert_eq!(ends_at(time(19, 0, 0, 0), 600.0, 3600.0, 2.0), Some(time(19, 25, 0, 0)));
        assert_eq!(ends_at(time(19, 0, 0, 0), 0.0, 600.0, 0.5), Some(time(19, 20, 0, 0)));
        assert_eq!(ends_at(time(23, 50, 0, 0), 0.0, 3600.0, 1.5), Some(time(0, 30, 0, 0)));
    }

    /// Audit 30/12 N33.d4: in the pictures of the guide the end is counted from 18:30, whenever they are
    /// taken.
    #[test]
    fn the_pictures_have_their_own_clock() {
        assert_eq!(ends_at(clock(true), 60.0, 660.0, 1.0), Some(time(18, 40, 0, 0)));
    }

    /// Audit 6/12 V.1: a length declared by the file enormous, infinite or not a number (an MKV's
    /// Duration is a float, mpv gives `inf` and 1e27 as they are), or a position or speed so, has
    /// no end time: no "Ends at", where before jiff panicked and the app closed as the video opened.
    #[test]
    fn no_end_time_for_lengths_past_any_clock() {
        let now = time(19, 0, 0, 0);
        for length in [f64::MAX, 1e300, 1e27, f64::INFINITY, f64::NAN, f64::NEG_INFINITY] {
            for speed in [1.0, 2.0, 0.5] {
                assert_eq!(ends_at(now, 0.0, length, speed), None, "length {length} at {speed}×");
            }
        }
        // The time left past jiff's bounds at a slow speed too.
        assert_eq!(ends_at(now, 0.0, 6e18, 0.5), None);
        // A position or a speed not a number or infinite.
        for pos in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(ends_at(now, pos, 600.0, 1.0), None, "position {pos}");
        }
        for speed in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(ends_at(now, 0.0, 600.0, speed), None, "speed {speed}");
        }
        // A position far past the end: it ends now. A speed of zero or below counts as the
        // slowest of `left_at` (0.01×, as the time written), mpv's least.
        assert_eq!(ends_at(now, -f64::MAX, 600.0, 1.0), None);
        assert_eq!(ends_at(now, 1e300, 600.0, 1.0), Some(now));
        assert_eq!(ends_at(now, 0.0, 60.0, 0.0), Some(time(20, 40, 0, 0)));
        assert_eq!(ends_at(now, 0.0, 60.0, -1.0), Some(time(20, 40, 0, 0)));
    }

    /// Audit 6/12 V.4: a clock time without the day says nothing when the end is a day or more
    /// away: no "Ends at" from 24 hours left (a length of 1e9 s, of 25 hours, or 13 hours at
    /// 0.5×); a real long video gets it back in its last day, the time left counted at its speed.
    #[test]
    fn no_end_time_a_day_or_more_away() {
        let now = time(19, 0, 0, 0);
        for length in [1e9, 1e12, 6e18, 25.0 * 3600.0, 24.0 * 3600.0] {
            assert_eq!(ends_at(now, 0.0, length, 1.0), None, "length {length}");
        }
        assert_eq!(ends_at(now, 0.0, 13.0 * 3600.0, 0.5), None);
        // Two hours end at nine; 25 hours, an hour and a minute in, end a minute before seven.
        assert_eq!(ends_at(now, 0.0, 2.0 * 3600.0, 1.0), Some(time(21, 0, 0, 0)));
        assert_eq!(ends_at(now, 3660.0, 25.0 * 3600.0, 1.0), Some(time(18, 59, 0, 0)));
        assert_eq!(ends_at(now, 0.0, 13.0 * 3600.0, 2.0), Some(time(1, 30, 0, 0)));
    }

    /// #374: the speed one step at a time, stopping at both ends of the list; written in the
    /// language's way.
    #[test]
    fn speed_steps_stop_at_the_ends() {
        assert_eq!(speed_step(1.0, true), 1.25);
        assert_eq!(speed_step(1.0, false), 0.75);
        assert_eq!(speed_step(1.75, true), 2.0);
        assert_eq!(speed_step(2.0, true), 2.0);
        assert_eq!(speed_step(0.75, false), 0.5);
        assert_eq!(speed_step(0.5, false), 0.5);
        // A speed not in the list (set elsewhere): from the nearest.
        assert_eq!(speed_step(1.1, true), 1.25);
        assert_eq!(speed_step(3.0, false), 1.75);
        assert_eq!((speed_text(1.5, "."), speed_text(0.75, ","), speed_text(2.0, ",")), ("1.5×".into(), "0,75×".into(), "2×".into()));
        assert!(normal(1.0) && !normal(1.25));
    }

    /// #374: the chapter before and after a moment, at a chapter's start, before the first, after
    /// the last; the chapter under the pointer.
    #[test]
    fn chapter_before_and_after() {
        let c = chapters(&[10.0, 100.0, 383.7]);
        // Before the first: Next goes to it, Previous to the start of the video.
        assert_eq!(chapter_after(&c, 0.0), Some(10.0));
        assert_eq!(chapter_before(&c, 3.0), 0.0);
        // At a chapter's start (as after Next, a frame before it too): the next one, and back to
        // the one before.
        assert_eq!(chapter_after(&c, 100.0), Some(383.7));
        assert_eq!(chapter_after(&c, 99.99), Some(383.7));
        assert_eq!(chapter_before(&c, 100.0), 10.0);
        // Within a chapter: back to its start; near its start, to the one before.
        assert_eq!(chapter_before(&c, 150.0), 100.0);
        assert_eq!(chapter_before(&c, 103.0), 10.0);
        // After the last: no next; back to its start.
        assert_eq!(chapter_after(&c, 400.0), None);
        assert_eq!(chapter_before(&c, 400.0), 383.7);
        // The chapter under the pointer.
        assert_eq!(chapter_at(&c, 5.0), None);
        assert_eq!(chapter_at(&c, 10.0), Some(0));
        assert_eq!(chapter_at(&c, 383.6), Some(1));
        assert_eq!(chapter_at(&c, 1000.0), Some(2));
        // Chapters shorter than 5 s (the MKV of the live test): from just inside one, the one
        // before it, never two back; further in, its own start.
        let short = chapters(&[0.0, 3.725, 7.451, 11.177]);
        assert_eq!(chapter_before(&short, 11.2), 7.451);
        assert_eq!(chapter_before(&short, 13.0), 7.451);
        assert_eq!(chapter_before(&short, 17.0), 11.177);
        assert_eq!(chapter_before(&short, 1.0), 0.0);
        // One chapter is no chapters.
        assert!(shown_chapters(&chapters(&[0.0])).is_empty());
        assert_eq!(shown_chapters(&c).len(), 3);
    }

    /// #374: the order of the bar, kept as the window narrows: the timeline shrinks first, then
    /// the end time goes, then the volume slider; nothing else.
    #[test]
    fn order_kept_when_the_window_narrows() {
        use Part::*;
        let w = Widths { button: 30.0, time: 120.0, end: Some(90.0), volume: 140.0, speed: 30.0, gap: 4.0 };
        let names = |parts: &[Part]| parts.iter().map(|p| if let Timeline(_) = p { Timeline(0.0) } else { *p }).collect::<Vec<_>>();
        let timeline = |parts: &[Part]| parts.iter().find_map(|p| if let Timeline(t) = p { Some(*t) } else { None }).unwrap();
        let all = vec![Back, Play, On, Time, EndTime, Timeline(0.0), Mute, Volume, Speed, Full];
        // Wide: all, the timeline gets the rest: 5 buttons, time, end, volume, gear, 9 gaps = 566.
        let wide = parts(1000.0, &w, false, true);
        assert_eq!(names(&wide), all);
        assert_eq!(timeline(&wide), 1000.0 - 566.0);
        // Narrower: the timeline down to its least, all still there.
        assert_eq!(names(&parts(606.0, &w, false, true)), all);
        assert_eq!(timeline(&parts(606.0, &w, false, true)), TIMELINE_MIN);
        // Then the end time goes, then the volume slider; the order of the rest stays.
        assert_eq!(names(&parts(605.0, &w, false, true)), vec![Back, Play, On, Time, Timeline(0.0), Mute, Volume, Speed, Full]);
        let no_volume = parts(350.0, &w, false, true);
        assert_eq!(names(&no_volume), vec![Back, Play, On, Time, Timeline(0.0), Mute, Speed, Full]);
        // Narrower still: nothing more goes, the timeline keeps its least.
        assert_eq!(names(&parts(100.0, &w, false, true)), names(&no_volume));
        assert_eq!(timeline(&parts(100.0, &w, false, true)), TIMELINE_MIN);
        // The length not known: no end time; an audio file: no Full screen.
        assert_eq!(names(&parts(1000.0, &Widths { end: None, ..w }, false, true)), vec![Back, Play, On, Time, Timeline(0.0), Mute, Volume, Speed, Full]);
        assert_eq!(names(&parts(1000.0, &w, false, false)), vec![Back, Play, On, Time, EndTime, Timeline(0.0), Mute, Volume, Speed]);
        // With chapters, their buttons at the ends of the jumps, kept as the rest narrows.
        assert_eq!(names(&parts(1000.0, &w, true, true)), vec![ChapterBack, Back, Play, On, ChapterOn, Time, EndTime, Timeline(0.0), Mute, Volume, Speed, Full]);
        assert_eq!(names(&parts(100.0, &w, true, true)), vec![ChapterBack, Back, Play, On, ChapterOn, Time, Timeline(0.0), Mute, Speed, Full]);
        // With subtitles and two audio tracks, their buttons after the timeline (#193), kept as the
        // rest narrows; each alone when the other is not wanted.
        let both = Tracks { subtitles: true, audio: true };
        assert_eq!(names(&parts_with(1000.0, &w, true, true, both)), vec![ChapterBack, Back, Play, On, ChapterOn, Time, EndTime, Timeline(0.0), Subtitles, AudioTrack, Mute, Volume, Speed, Full]);
        assert_eq!(names(&parts_with(100.0, &w, false, true, both)), vec![Back, Play, On, Time, Timeline(0.0), Subtitles, AudioTrack, Mute, Speed, Full]);
        assert_eq!(names(&parts_with(1000.0, &w, false, true, Tracks { subtitles: true, audio: false })), vec![Back, Play, On, Time, EndTime, Timeline(0.0), Subtitles, Mute, Volume, Speed, Full]);
        assert_eq!(names(&parts_with(1000.0, &w, false, false, Tracks { subtitles: false, audio: true })), vec![Back, Play, On, Time, EndTime, Timeline(0.0), AudioTrack, Mute, Volume, Speed]);
        // Two buttons more: the end time goes 2 × 34 points sooner.
        assert_eq!(names(&parts_with(606.0 + 68.0, &w, false, true, both)).len(), all.len() + 2);
        assert!(!parts_with(605.0 + 68.0, &w, false, true, both).contains(&EndTime));
    }
}
