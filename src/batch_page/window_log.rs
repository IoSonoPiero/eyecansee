//! The window of Convert in the log, for the diagnosis of issue #136 (seen once: the window narrow
//! the first time on Windows, while FFmpeg tried the encoders, and the line under the encoder
//! cut). Only with the log on; nothing here changes the window.

use eframe::egui;

/// Lines written at most in a second: while the window of EyeCanSee is dragged larger or smaller
/// everything changes at every frame.
const A_SECOND: u32 = 10;

/// What the rows say of themselves while they are drawn, until `log_size` takes it.
#[derive(Clone, Copy, Default)]
struct Drawn {
    /// Of the choices, which scroll: the part in view, and the size of all of them.
    area: Option<(egui::Rect, egui::Vec2)>,
    /// Of the line under the encoder: where it is, its rows, the rectangle it is clipped to.
    encoder: Option<(egui::Rect, u32, egui::Rect)>,
}

fn drawn_id() -> egui::Id {
    egui::Id::unique("batch-ask-drawn")
}

fn keep(ctx: &egui::Context, set: impl FnOnce(&mut Drawn)) {
    if crate::logging::log_enabled() {
        ctx.data_mut(|d| set(d.get_temp_mut_or_default(drawn_id())));
    }
}

/// The choices were drawn: their part in view and the size of all of them.
pub(super) fn area(ctx: &egui::Context, inner: egui::Rect, content: egui::Vec2) {
    keep(ctx, |d| d.area = Some((inner, content)));
}

/// The line under the encoder was drawn, as the label `line` of `ui`. Its rows by its height: a
/// label does not tell them.
pub(crate) fn encoder_line(ui: &egui::Ui, line: &egui::Response) {
    let row = ui.text_style_height(&egui::TextStyle::Body).max(1.0);
    let rows = (line.rect.height() / row).round() as u32;
    keep(ui.ctx(), |d| d.encoder = Some((line.rect, rows, ui.clip_rect())));
}

/// How much of `text` is seen through `clip`, to half a point. The area that scrolls does not clip
/// across: a line too wide goes past its edge, so `clip` is narrowed to it (`Drawn::say`).
fn seen(text: egui::Rect, clip: egui::Rect) -> &'static str {
    let clip = clip.expand(0.5);
    if !clip.intersects(text) {
        "out of view"
    } else if text.left() < clip.left() || text.right() > clip.right() {
        "CUT OR PAST THE EDGE"
    } else if text.top() < clip.top() || text.bottom() > clip.bottom() {
        "partly scrolled away"
    } else {
        "whole"
    }
}

fn rect(r: egui::Rect) -> String {
    format!("[{:.0} {:.0} to {:.0} {:.0}]", r.left(), r.top(), r.right(), r.bottom())
}

impl Drawn {
    /// What is compared from one pass to the next, and what is only told with it: where things are,
    /// which changes at every step of a scroll, and how wide the choices are, whose cards narrow in the
    /// frames in which the bar comes in.
    fn say(&self) -> (String, String) {
        let Some((inner, content)) = self.area else { return ("no choices".to_string(), String::new()) };
        let (area, at) = (format!("choices {:.0} high of {:.0}", inner.height(), content.y), format!("; choices {:.0} wide at {}", content.x, rect(inner)));
        let Some((text, rows, clip)) = self.encoder else { return (format!("{area}, no encoder line"), at) };
        let line = format!("encoder line {:.0}×{:.0}, rows {rows}, {}", text.width(), text.height(), seen(text, clip.intersect(inner)));
        (format!("{area}, {line}"), format!("{at}, encoder line at {}, clipped to {}", rect(text), rect(clip)))
    }
}

/// The last line written, and how many in the second that began at `since`.
#[derive(Clone, Default)]
struct Written {
    last: String,
    since: f64,
    lines: u32,
}

impl Written {
    /// Whether `now` (seconds) is the time to write `line`: another one than the last, and not one
    /// too many in this second. `None`: it is another one, but to be written later.
    fn turn(&mut self, line: &str, now: f64) -> Option<bool> {
        if self.last == line {
            return Some(false);
        }
        if now - self.since >= 1.0 {
            (self.since, self.lines) = (now, 0);
        }
        if self.lines >= A_SECOND {
            return None;
        }
        self.lines += 1;
        self.last = line.to_string();
        Some(true)
    }
}

/// The window drawn in `rect`, a line whenever something of it changes: its rectangle, the choices
/// that scroll in it, the line under the encoder, the screen, scale and zoom, whether egui was only
/// measuring it (`measuring`) and whether the encoders are tried yet.
pub(super) fn log_size(ctx: &egui::Context, window: egui::Rect, measuring: bool) {
    if !crate::logging::log_enabled() {
        return;
    }
    let drawn = ctx.data_mut(|d| d.remove_temp::<Drawn>(drawn_id())).unwrap_or_default();
    let screen = ctx.content_rect().size();
    let tried = (crate::ffmpeg::probed().is_some(), crate::ffmpeg::copy_probed().is_some());
    let (choices, at) = drawn.say();
    let line = format!(
        "batch: window {:.0}×{:.0} points at {}, measuring {measuring}, {choices}, screen {:.0}×{:.0}, scale {}, zoom {}, encoders tried {tried:?}",
        window.width(), window.height(), rect(window), screen.x, screen.y, ctx.pixels_per_point(), ctx.zoom_factor()
    );
    let id = egui::Id::unique("batch-ask-size");
    let now = ctx.input(|i| i.time);
    match ctx.data_mut(|d| d.get_temp_mut_or_default::<Written>(id).turn(&line, now)) {
        Some(true) => log!("{line}{at}"),
        Some(false) => {}
        // The last change of a burst is written too.
        None => ctx.request_repaint_after(std::time::Duration::from_secs(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder_with};

    /// The line under the encoder told whole, cut across, or only scrolled away.
    #[test]
    fn how_much_of_the_line_is_seen() {
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1));
        let clip = r(100.0, 100.0, 700.0, 500.0);
        assert_eq!(seen(r(120.0, 200.0, 700.4, 215.0), clip), "whole");
        assert_eq!(seen(r(120.0, 200.0, 720.0, 215.0), clip), "CUT OR PAST THE EDGE");
        assert_eq!(seen(r(120.0, 490.0, 600.0, 505.0), clip), "partly scrolled away");
        assert_eq!(seen(r(120.0, 600.0, 600.0, 615.0), clip), "out of view");
        // Clipped by nothing, but wider than the choices.
        let wide = Drawn { area: Some((clip, egui::vec2(600.0, 900.0))), encoder: Some((r(120.0, 200.0, 720.0, 215.0), 1, r(0.0, 100.0, 1270.0, 500.0))) };
        assert!(wide.say().0.ends_with("rows 1, CUT OR PAST THE EDGE"), "{:?}", wide.say());
        // Scrolled by a step: nothing to compare changes, only where the line is.
        let at = |y: f32| Drawn { area: Some((clip, egui::vec2(600.0, 900.0))), encoder: Some((r(120.0, y, 600.0, y + 30.0), 2, clip)) }.say();
        assert_eq!(at(200.0).0, at(210.0).0);
        assert_ne!(at(200.0).1, at(210.0).1);
        assert!(at(200.0).0.contains("rows 2") && at(200.0).0.contains("of 900") && at(200.0).1.contains("choices 600 wide"), "{:?}", at(200.0));
    }

    /// The same line once; of a burst, ten in a second and the last one after it.
    #[test]
    fn no_burst_in_the_log() {
        let mut w = Written::default();
        assert_eq!((w.turn("a", 5.0), w.turn("a", 5.1), w.turn("b", 5.2)), (Some(true), Some(false), Some(true)));
        let burst: Vec<_> = (0..20).map(|i| w.turn(&format!("c{i}"), 5.3)).collect();
        assert_eq!(burst.iter().filter(|t| **t == Some(true)).count(), 8);
        assert_eq!(burst[19], None, "the last one lost");
        assert_eq!((w.turn("c19", 6.1), w.turn("c19", 6.2)), (Some(true), Some(false)));
    }

    /// The window opened with the log on: its first line is the pass that measures it, 694 points
    /// wide, then no line while nothing changes nor while the choices scroll; and the line under
    /// the encoder told with its rows.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_window_in_the_log() {
        let file = std::env::temp_dir().join(format!("eyecansee-window-log-{}", std::process::id()));
        if own_folder_with("batch_page::window_log::tests::the_window_in_the_log", &[("EYECANSEE_LOG", file.as_os_str())]) {
            let _ = std::fs::remove_file(&file);
            return;
        }
        let lines = || -> Vec<String> {
            let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
            log.lines().filter(|l| l.contains("batch: window")).map(str::to_string).collect()
        };
        let mut h = Harness::new(&folder("window-log", &["a.png"]));
        // Low, so that the choices scroll.
        h.size.y = 420.0;
        h.frame(Vec::new());
        let path = h.app.files()[0].path.clone();
        h.app.open_batch(Some(path));
        for _ in 0..60 {
            h.frame(Vec::new());
        }
        let first = lines();
        assert!(first[0].contains("window 694×") && first[0].contains("measuring true"), "{first:#?}");
        assert!(first.last().unwrap().contains("measuring false") && first.last().unwrap().contains("no encoder line") && first.len() == 2, "{first:#?}");
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(640.0, 200.0))]);
        for _ in 0..30 {
            h.frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -10.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        }
        assert_eq!(lines(), first, "lines written while nothing changed but the scroll");
        // Another zoom, the same window: told.
        h.ctx.set_zoom_factor(1.25);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(lines().last().unwrap().contains("zoom 1.25"), "{:#?}", lines());

        let ctx = egui::Context::default();
        let rows = |width: f32| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(width);
                let line = ui.weak("made-up words of a line under the encoder, long enough for some rows");
                encoder_line(ui, &line);
            });
            out.textures_delta.clear();
            ctx.data_mut(|d| d.remove_temp::<Drawn>(drawn_id())).unwrap().encoder.unwrap().1
        };
        assert_eq!(rows(2000.0), 1);
        assert!(rows(120.0) > 2, "wrapped, told on {} rows", rows(120.0));
    }
}
