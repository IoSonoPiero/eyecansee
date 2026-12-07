//! Centred paragraphs with even lines (CAC, Fable 7/12): `Label::wrap` fills each line and sends
//! only what is left to the next, so a short sentence that just misses one line ends with a word
//! alone under it. Here the text is laid out at the full width, its lines counted, and then drawn
//! at the narrowest width that keeps that many lines: the lines come out about as long as each
//! other, each centred.

use eframe::egui;

/// The narrowest width, in whole points, at which the text has as many lines as at `full`
/// (`lines(width)`: how many it has at that width, fewer or as many on a wider one). One line, or
/// none, stays at `full`.
pub(crate) fn width(full: f32, lines: impl Fn(f32) -> usize) -> f32 {
    let want = lines(full);
    if want <= 1 || !full.is_finite() {
        return full;
    }
    // `hi` keeps `want` lines, `lo` needs more.
    let (mut lo, mut hi) = (0.0_f32, full);
    while hi - lo > 1.0 {
        let mid = ((lo + hi) / 2.0).round();
        if mid <= lo || mid >= hi {
            break;
        }
        if lines(mid) <= want { hi = mid } else { lo = mid }
    }
    hi
}

/// `text` as a centred paragraph with even lines (`width`), in the room the `ui` has.
pub(crate) fn label(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let job = text.into().into_layout_job(ui.style(), egui::FontSelection::Default, ui.text_valign());
    let lay = |ui: &egui::Ui, w: f32| {
        let mut job = (*job).clone();
        job.wrap.max_width = w;
        job.halign = egui::Align::Center;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let w = width(ui.available_width(), |w| lay(ui, w).rows.len());
    let galley = lay(ui, w);
    ui.add(egui::Label::new(galley))
}

#[cfg(test)]
mod tests {
    /// Lines of `text` wrapped at `width` letters, each word as wide as its letters and a space
    /// as one; `\n` starts a new paragraph. A word longer than the line takes a line of its own.
    fn lines(text: &str, width: f32) -> usize {
        text.split('\n')
            .map(|p| {
                let (mut n, mut used) = (1, 0.0);
                for word in p.split(' ') {
                    let w = word.chars().count() as f32;
                    if used > 0.0 && used + 1.0 + w > width {
                        (n, used) = (n + 1, w);
                    } else {
                        used += if used > 0.0 { 1.0 + w } else { w };
                    }
                }
                n
            })
            .sum()
    }

    #[test]
    fn same_lines_narrower() {
        // 39 characters on a line of 38: two lines, the second with one word, at the full width.
        let text = "aaaa bbbb cccc dddd eeee ffff gggg hhhh";
        assert_eq!(lines(text, 38.0), 2);
        let w = super::width(38.0, |w| lines(text, w));
        assert_eq!(lines(text, w), 2, "{w}");
        assert_eq!(w, 19.0, "four words on each line");
        assert!(lines(text, w - 1.0) > 2, "not the narrowest: {w}");
    }

    #[test]
    fn one_line_stays() {
        let w = super::width(200.0, |w| lines("short text", w));
        assert_eq!(w, 200.0);
    }

    /// Two paragraphs: the longer one decides, the other keeps its single line.
    #[test]
    fn two_paragraphs() {
        let text = "one two\naaaa bbbb cccc dddd eeee ffff gggg hhhh";
        let full = 38.0;
        let w = super::width(full, |w| lines(text, w));
        assert_eq!(lines(text, w), lines(text, full));
        assert_eq!(w, 19.0);
    }

    /// A width that is not a whole number, and a narrow one: never wider than asked.
    #[test]
    fn never_wider() {
        let text = "aaaa bbbb cccc dddd";
        for full in [9.5, 10.0, 14.3, 19.0, 100.0] {
            let w = super::width(full, |w| lines(text, w));
            assert!(w <= full && lines(text, w) == lines(text, full), "{full}: {w}");
        }
    }
}
