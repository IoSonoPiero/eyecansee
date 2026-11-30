//! What the bar under a video works out without egui (#374): the time written (the length or the
//! time left).

use crate::mpv;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
