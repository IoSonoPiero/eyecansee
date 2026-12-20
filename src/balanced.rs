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

/// `text` with its lines broken only after a comma, a colon, a semicolon or a full stop (Piero,
/// 20/12: no line broken in the middle of a phrase), each paragraph on as few lines as fit in
/// `room` and those as even as can be; `width` is how wide a piece of text is. A paragraph that
/// fits stays whole; one with a phrase wider than the room, or whose shortest line would be a stub
/// under 30% of the longest ("You may copy," alone), is left to the usual wrap.
pub(crate) fn at_phrases(text: &str, room: f32, width: impl Fn(&str) -> f32) -> String {
    text.split('\n').map(|p| phrase_lines(p, room, &width)).collect::<Vec<_>>().join("\n")
}

/// One paragraph of `at_phrases`.
fn phrase_lines(p: &str, room: f32, width: &impl Fn(&str) -> f32) -> String {
    let pieces = phrases(p);
    // A dozen phrases at most: 2^11 ways to put them on lines.
    if width(p) <= room || pieces.len() < 2 || pieces.len() > 12 {
        return p.to_string();
    }
    // Bit i of `cuts`: a new line after phrase i. The fewest lines, then the narrowest widest one.
    let mut best: Option<(usize, f32, Vec<String>)> = None;
    for cuts in 0..1u32 << (pieces.len() - 1) {
        let mut lines = vec![pieces[0].to_string()];
        for (i, piece) in pieces[1..].iter().enumerate() {
            if cuts & (1 << i) != 0 {
                lines.push(piece.to_string());
            } else {
                let last = lines.last_mut().expect("one line at least");
                last.push(' ');
                last.push_str(piece);
            }
        }
        let widths: Vec<f32> = lines.iter().map(|l| width(l)).collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        if widest > room {
            continue;
        }
        let shortest = widths.iter().copied().fold(f32::INFINITY, f32::min);
        if shortest < widest * 0.3 {
            continue;
        }
        if best.as_ref().is_none_or(|(n, w, _)| (lines.len(), widest) < (*n, *w)) {
            best = Some((lines.len(), widest, lines));
        }
    }
    best.map_or_else(|| p.to_string(), |(_, _, lines)| lines.join("\n"))
}

/// The phrases of `p`: each ends with the punctuation before a space, which goes.
fn phrases(p: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = p.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, ',' | ':' | ';' | '.') && chars.peek().is_some_and(|(_, n)| *n == ' ') {
            out.push(&p[start..=i]);
            start = i + 2;
        }
    }
    if start < p.len() {
        out.push(&p[start..]);
    }
    out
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

    /// Every letter one wide, a space too.
    fn letters(s: &str) -> f32 {
        s.chars().count() as f32
    }

    /// Lines broken after a phrase, as few as fit and as even as can be; what fits stays whole.
    #[test]
    fn breaks_at_phrases() {
        let text = "Free software under the licence, version 3 or later.";
        assert_eq!(super::at_phrases(text, 60.0, letters), text);
        assert_eq!(super::at_phrases(text, 40.0, letters), "Free software under the licence,\nversion 3 or later.");
        // Three phrases on two lines: the break that keeps the longer line shorter.
        let text = "It has no warranty, as far as the law goes: you use it as it is.";
        assert_eq!(super::at_phrases(text, 50.0, letters), "It has no warranty, as far as the law goes:\nyou use it as it is.");
        assert_eq!(super::at_phrases(text, 30.0, letters), "It has no warranty,\nas far as the law goes:\nyou use it as it is.");
        // Each paragraph on its own; a number with a point is no end of a phrase.
        assert_eq!(super::phrases("Version 0.80, here."), ["Version 0.80,", "here."]);
        let two = format!("{text}\nVersion 0.80 here.");
        assert_eq!(super::at_phrases(&two, 50.0, letters), "It has no warranty, as far as the law goes:\nyou use it as it is.\nVersion 0.80 here.");
    }

    /// A stub of a line, or a phrase wider than the room: the paragraph is left to the usual wrap.
    #[test]
    fn no_stub_no_overflow() {
        let text = "You may copy, share and change it under the terms of this licence.";
        assert_eq!(super::at_phrases(text, 60.0, letters), text, "\"You may copy,\" alone");
        assert_eq!(super::at_phrases("One very long phrase without a stop, end", 20.0, letters), "One very long phrase without a stop, end");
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
