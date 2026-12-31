//! The viewer's zoom counted in the file's own pixels: 100% is one pixel of the file on one pixel
//! of the screen, also for a photo reduced to the texture limit (8192 px) and for an SVG drawn at
//! 2048 px whatever its size. The viewer paints with a scale in screen pixels per texture pixel;
//! here that scale is turned into the file's and back, without egui. Also the zoom of the
//! viewer's status bar (issue #152): the percentage typed in it and its slider, on a logarithmic
//! scale with marks on round values. And the viewer's zoom and pan after each pass (`step`) and
//! the part of the picture they show (`shown`), worked out here and read and drawn in `viewer.rs`.

/// File pixels one texture pixel stands for: 1 for most pictures, more for a photo reduced to the
/// texture limit, less for an SVG smaller than the size it is drawn at. `own` is the picture's own
/// size when it is not the texture's (`decode::own_size`); the long sides are compared, as both
/// were reduced or drawn keeping the proportions.
pub fn file_per_texture(own: Option<[u32; 2]>, texture: [usize; 2]) -> f32 {
    let texture = texture[0].max(texture[1]);
    match own {
        Some([w, h]) if w.max(h) > 0 && texture > 0 => w.max(h) as f32 / texture as f32,
        _ => 1.0,
    }
}

/// The zoom's limits, as scales in screen pixels per texture pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    /// Fitted to the window, never enlarging the texture: a small picture stays at its size, an
    /// SVG fills the window up to the 2048 px it is drawn at.
    pub fit: f32,
    /// 100%: one pixel of the file on one pixel of the screen.
    pub actual: f32,
    /// Smallest: fitted, or 100% when that is smaller (an SVG smaller than the window).
    pub low: f32,
    /// Largest: `max_zoom` percent of the file's pixels, or of the 2048 px an SVG smaller than
    /// that is drawn at (its own pixels would stop it before fitted: a 24 px icon fitted is
    /// already ~4000%); never less than fitted.
    pub max: f32,
}

/// `window_fit`: the scale at which the texture just fills the window; `per`: `file_per_texture`;
/// `max_zoom`: the Options' largest zoom, in percent of the file's pixels.
pub fn bounds(window_fit: f32, per: f32, max_zoom: u32) -> Bounds {
    let fit = window_fit.min(1.0);
    let actual = per;
    Bounds { fit, actual, low: fit.min(actual), max: (max_zoom as f32 / 100.0 * per.max(1.0)).max(fit) }
}

/// The smallest zoom below fitted, in percent of the file's pixels, as XnView MP allows (#152).
pub const LEAST_ZOOM: f32 = 0.01;
/// The fewest screen pixels the short side of a picture made smaller than fitted keeps, as GNOME's
/// viewer, Loupe (its `SMALLEST_RENDERED_PIXEL_SIZE`): a long panorama stops before it is a line.
pub const LEAST_SIDE: f32 = 16.0;

/// `b` with its smallest zoom below fitted (#152): 1% of the file's pixels, or less small when the
/// short side of the picture, `short` texture pixels, would go under `LEAST_SIDE` screen pixels;
/// never above fitted or 100%, the smallest before. A drawing keeps `bounds` as it is.
pub fn below_fit(b: Bounds, per: f32, short: f32) -> Bounds {
    let least = if short > 0.0 { (LEAST_ZOOM * per).max(LEAST_SIDE / short) } else { b.low };
    Bounds { low: b.low.min(least), ..b }
}

/// The scale a zoom asked to `target` from `scale` reaches: within the limits, and stopping at
/// fitted when zooming out from above it (then it goes on below, down to the smallest).
pub fn settle(scale: f32, target: f32, b: Bounds) -> f32 {
    let target = target.clamp(b.low, b.max);
    if scale > b.fit && target < b.fit { b.fit } else { target }
}

/// The scale a zoom typed or set with the slider reaches: only kept within the limits, as it
/// goes straight to the value and does not stop at fitted on the way.
pub fn reach(target: f32, b: Bounds) -> f32 {
    target.clamp(b.low, b.max)
}

/// The zoom the status bar shows (1 = 100%): screen pixels per pixel of the file.
pub fn of_file(scale: f32, per: f32) -> f32 {
    scale / per
}

/// The zoom's limits of a picture of `turned` texture pixels (sideways when turned by a quarter)
/// in a window of `window` screen pixels: `bounds`, then `below_fit` for a picture; a drawing
/// (`cad`) stops at fitted.
pub fn view_bounds(window: [f32; 2], turned: [f32; 2], per: f32, max_zoom: u32, cad: bool) -> Bounds {
    let b = bounds((window[0] / turned[0]).min(window[1] / turned[1]), per, max_zoom);
    if cad { b } else { below_fit(b, per, turned[0].min(turned[1])) }
}

/// The zoom and the pan of the open picture (`step`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// A scale in screen pixels per texture pixel; none when fitted.
    pub zoom: Option<f32>,
    /// The picture's point at the centre of the window, in texture pixels of the picture turned
    /// as shown.
    pub pan: [f32; 2],
}

/// What one pass of the viewer asks of the zoom (`step`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Input {
    /// Notches of the wheel that zoom, up positive: ×1.3 each.
    pub wheel: f32,
    /// The pinch's factor: 1 without one.
    pub pinch: f32,
    /// The + key: ×1.5.
    pub zoom_in: bool,
    /// The − key: ÷1.5.
    pub zoom_out: bool,
    /// The 0 key: fitted.
    pub fitted: bool,
    /// The 1 key: 100%.
    pub actual: bool,
    /// What the status bar asked.
    pub ask: Option<Ask>,
    /// The pointer over the picture, from the centre of the window, in screen pixels.
    pub pointer: Option<[f32; 2]>,
    /// Dragged this pass by so many screen pixels.
    pub drag: Option<[f32; 2]>,
}

impl Default for Input {
    fn default() -> Self {
        Input { wheel: 0.0, pinch: 1.0, zoom_in: false, zoom_out: false, fitted: false, actual: false, ask: None, pointer: None, drag: None }
    }
}

/// `view` after `input`, for a picture of `turned` texture pixels within `b`, `per` file pixels
/// per texture pixel (`file_per_texture`). The wheel and the pinch zoom around the pointer, the
/// keys and the status bar around the centre: the picture's point there stays there. Fitted, the
/// pan is the picture's middle; dragging moves a zoomed picture. The pan is kept within the
/// picture afterwards, where it is drawn (`shown`).
pub fn step(view: View, input: Input, turned: [f32; 2], per: f32, b: Bounds) -> View {
    let Input { wheel, pinch, ask, .. } = input;
    // The largest zoom lowered in the Options: the zoom comes down to it at once, and the steps
    // go on from there (audit 16/12, D11; it stayed above, drawn so, until the wheel or a key).
    let view = View { zoom: view.zoom.map(|z| z.min(b.max)), ..view };
    let fit = b.fit;
    let scale = view.zoom.unwrap_or(fit).clamp(b.low, b.max);
    let middle = turned.map(|side| side / 2.0);
    // The − and + of the status bar do as the keys.
    let (zoom_in, zoom_out) = (input.zoom_in || ask == Some(Ask::In), input.zoom_out || ask == Some(Ask::Out));

    let mut target = scale * 1.3f32.powf(wheel) * pinch;
    let mut anchor = input.pointer.filter(|_| wheel != 0.0 || pinch != 1.0).unwrap_or([0.0, 0.0]);
    if zoom_in || zoom_out {
        target = scale * if zoom_in { 1.5 } else { 1.0 / 1.5 };
        anchor = [0.0, 0.0];
    }
    if input.actual {
        target = b.actual;
    }
    let target = match ask {
        Some(Ask::To(asked)) => {
            anchor = [0.0, 0.0];
            reach(asked * per, b)
        }
        // Straight there too, from above fitted to below it (audit N31.2).
        _ if input.actual => reach(target, b),
        _ => settle(scale, target, b),
    };
    let mut out = view;
    if input.fitted || target == fit {
        out = View { zoom: None, pan: middle };
    } else if target != scale {
        // The picture's point under the anchor stays under it.
        let base = if view.zoom.is_some() { view.pan } else { middle };
        out = View { zoom: Some(target), pan: std::array::from_fn(|k| base[k] + anchor[k] / scale - anchor[k] / target) };
    }
    if let (Some(zoom), Some(drag)) = (out.zoom, input.drag) {
        out.pan = std::array::from_fn(|k| out.pan[k] - drag[k] / zoom);
    }
    out
}

/// The part of a picture of `turned` texture pixels shown at `scale` around `pan` in a window of
/// `window` screen pixels: `pan` kept within the picture (a side shorter than the window stays at
/// its middle), and the corners of the part shown, in texture pixels (`paint::paint_zoomed`).
pub fn shown(window: [f32; 2], turned: [f32; 2], scale: f32, pan: [f32; 2]) -> ([f32; 2], [f32; 2], [f32; 2]) {
    let half = window.map(|side| side / scale / 2.0);
    let clamp = |c: f32, h: f32, full: f32| if full <= 2.0 * h { full / 2.0 } else { c.clamp(h, full - h) };
    let pan: [f32; 2] = std::array::from_fn(|k| clamp(pan[k], half[k], turned[k]));
    let min = std::array::from_fn(|k| (pan[k] - half[k]).max(0.0));
    let max = std::array::from_fn(|k| (pan[k] + half[k]).min(turned[k]));
    (pan, min, max)
}

/// What the zoom group of a status bar asks for (`zoom_bar::group`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    /// A zoom typed or set with the slider, of the file's pixels (1 = 100%).
    To(f32),
    /// The − and + buttons, as the − and + keys.
    Out,
    In,
}

/// What the viewer's status bar knows of the zoom and asks of it.
#[derive(Debug, Default, Clone, Copy)]
pub struct Bar {
    /// The smallest and the largest zoom of the open picture, of its file's pixels (1 = 100%),
    /// from the last pass of the viewer; the slider goes from one to the other.
    pub range: [f32; 2],
    /// What the status bar asked, for the viewer to do.
    pub ask: Option<Ask>,
}

/// The zoom typed in the status bar, of the file's pixels (`37`, `37%`, ` 37,5 % ` are 0.37 and
/// 0.375): a number not below 0, with `%` or not, `.` or `,` before the decimals. Not a number:
/// none. Out of the limits is for `reach` to bring back (0 is the smallest).
pub fn typed(text: &str) -> Option<f32> {
    let text = text.trim();
    let number = text.strip_suffix('%').unwrap_or(text).trim().replace(',', ".");
    let v: f32 = number.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v / 100.0)
}

/// A zoom as the status bar shows it: whole percentages, one decimal under 10% (1.5%, written
/// with the language's `decimal`), never 0%; `percent` is the language's sign (`unit-percent`).
pub fn percent_text(zoom: f32, decimal: &str, percent: &str) -> String {
    let p = zoom * 100.0;
    if p < 9.95 {
        let s = format!("{p:.1}");
        let s = s.strip_suffix(".0").unwrap_or(&s).replace('.', decimal);
        format!("{s}{percent}")
    } else {
        format!("{p:.0}{percent}")
    }
}

/// Where `zoom` is on a slider from `lo` to `hi` (0 to 1): on a logarithmic scale, so 10% to
/// 100% takes as much room as 100% to 1000%, as the zoom moves by factors.
pub fn to_slider(zoom: f32, [lo, hi]: [f32; 2]) -> f32 {
    if hi <= lo || lo <= 0.0 {
        return 0.0;
    }
    ((zoom / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

/// The zoom at `at` on a slider from `lo` to `hi`, the opposite of `to_slider`, rounded as it is
/// shown (`percent_text`): a whole percentage, a tenth of one under 10%.
pub fn from_slider(at: f32, [lo, hi]: [f32; 2]) -> f32 {
    if hi <= lo || lo <= 0.0 {
        return lo;
    }
    let zoom = lo * (hi / lo).powf(at.clamp(0.0, 1.0));
    let p = zoom * 100.0;
    let p = if p < 9.95 { (p * 10.0).round() / 10.0 } else { p.round() };
    (p / 100.0).clamp(lo, hi)
}

/// Round zooms marked on the slider, as in Windows Photos (10%, 25%, 50%, 100%, 200%, 400%…).
const MARKED: [f32; 13] = [0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];
/// No mark nearer than this to an end of the slider (of its length): it would look like the end.
const NEAR_END: f32 = 0.04;

/// The marks of the zoom slider from `lo` to `hi`, as zooms: its two ends (the smallest and the
/// largest of the Options) and the round zooms between them, not too near an end.
pub fn slider_marks(range: [f32; 2]) -> Vec<f32> {
    let [lo, hi] = range;
    if hi <= lo || lo <= 0.0 {
        return vec![lo];
    }
    let inner = MARKED.iter().copied().filter(|&z| {
        let at = (z / lo).ln() / (hi / lo).ln();
        (NEAR_END..=1.0 - NEAR_END).contains(&at)
    });
    std::iter::once(lo).chain(inner).chain(std::iter::once(hi)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4 * b.abs().max(1.0)
    }

    #[test]
    fn normal_picture_unchanged() {
        // 4000 × 3000 in a window of a third of it: as before, 100% is the texture's pixel.
        let per = file_per_texture(None, [4000, 3000]);
        assert_eq!(per, 1.0);
        let b = bounds(0.3, per, 2000);
        assert_eq!(b, Bounds { fit: 0.3, actual: 1.0, low: 0.3, max: 20.0 });
        assert!(near(of_file(b.fit, per), 0.3));
        // A small picture is not enlarged to fit.
        assert_eq!(bounds(3.0, per, 2000).fit, 1.0);
    }

    #[test]
    fn photo_beyond_texture_limit() {
        // 12000 × 8000 shown as 8192 × 5461.
        let per = file_per_texture(Some([12000, 8000]), [8192, 5461]);
        assert!(near(per, 12000.0 / 8192.0));
        let b = bounds(0.2, per, 2000);
        // Fitted is a fifth of the texture, so less of the file.
        assert!(near(of_file(b.fit, per), 0.2 * 8192.0 / 12000.0));
        // 100% enlarges the texture: 12000 screen pixels across.
        assert!(near(b.actual * 8192.0, 12000.0));
        assert!(near(of_file(b.max, per), 20.0));
        assert!(near(settle(b.fit, 1000.0, b) * 8192.0, 20.0 * 12000.0));
        assert_eq!(b.low, b.fit);
    }

    #[test]
    fn large_svg() {
        // Declares 10000 × 5000, drawn at 2048 × 1024, in a 1920 × 1080 window.
        let per = file_per_texture(Some([10000, 5000]), [2048, 1024]);
        let b = bounds((1920.0f32 / 2048.0).min(1080.0 / 1024.0), per, 2000);
        assert!(near(of_file(b.fit, per), 0.9375 * 2048.0 / 10000.0));
        assert!(near(b.actual * 2048.0, 10000.0));
        assert!(near(of_file(b.max, per), 20.0));
        assert!(near(settle(b.fit, 1000.0, b) * 2048.0, 20.0 * 10000.0));
    }

    #[test]
    fn small_svg() {
        // A 24 px icon drawn at 2048 px, in a 1920 × 1080 window: fitted it fills the height,
        // 1080 / 24 = 4500% of its pixels, beyond the 2000% of the Options.
        let per = file_per_texture(Some([24, 24]), [2048, 2048]);
        let b = bounds(1080.0 / 2048.0, per, 2000);
        assert!(near(of_file(b.fit, per), 45.0));
        // 100% is 24 screen pixels, smaller than fitted, and the zoom may go down to it.
        assert!(near(b.actual * 2048.0, 24.0));
        assert_eq!(b.low, b.actual);
        // The largest zoom counts on the 2048 px it is drawn at: 2000% of those, beyond fitted,
        // so + enlarges it further, up to 20 × 2048 screen pixels (1706667% of its own).
        assert_eq!(b.max, 20.0);
        assert!(near(settle(b.fit, b.fit * 1.5, b), b.fit * 1.5));
        assert_eq!(settle(b.fit * 15.0, b.fit * 1500.0, b), 20.0);
        assert!(near(of_file(b.max, per), 20.0 * 2048.0 / 24.0));
    }

    #[test]
    fn zooming_out_stops_at_fitted() {
        let per = file_per_texture(Some([24, 24]), [2048, 2048]);
        let b = bounds(1080.0 / 2048.0, per, 2000);
        // From above fitted: stops there; from fitted: goes on to 100%, not below.
        assert_eq!(settle(b.fit * 1.2, b.fit / 1.5, b), b.fit);
        assert!(near(settle(b.fit, b.fit / 1.5, b), b.fit / 1.5));
        assert_eq!(settle(b.actual * 1.2, b.actual / 1.5, b), b.actual);
        // A normal picture never goes below fitted.
        let normal = bounds(0.3, 1.0, 2000);
        assert_eq!(settle(0.3, 0.2, normal), 0.3);
        assert_eq!(settle(0.5, 1.0, normal), 1.0);
    }

    #[test]
    fn below_fitted() {
        // A 3000 × 2000 photo fitted at 62%: down to 1% of its pixels, 30 × 20 on screen.
        let b = below_fit(bounds(0.62, 1.0, 2000), 1.0, 2000.0);
        assert!(near(b.low, 0.01));
        assert_eq!((b.fit, b.max), (0.62, 20.0));
        // Zooming out from above stops at fitted once, then goes on below it.
        assert_eq!(settle(0.8, 0.5, b), 0.62);
        assert!(near(settle(0.62, 0.62 / 1.5, b), 0.62 / 1.5));
        assert_eq!(settle(0.011, 0.005, b), b.low);
        // A panorama 20000 × 400: its short side keeps 16 px, 4%.
        let b = below_fit(bounds(0.09, 1.0, 2000), 1.0, 400.0);
        assert!(near(b.low, 0.04));
        // A photo beyond the texture limit: 1% of the file's pixels, not of the texture's.
        let per = file_per_texture(Some([12000, 8000]), [8192, 5461]);
        let b = below_fit(bounds(0.2, per, 2000), per, 5461.0);
        assert!(near(of_file(b.low, per), 0.01));
        // A small picture (an icon of 12 px): never below what it was, 100%.
        let b = below_fit(bounds(50.0, 1.0, 2000), 1.0, 12.0);
        assert_eq!(b.low, 1.0);
        // A 24 px picture: down to 16 px, as a 24 px SVG icon drawn at 2048 px (below its 100%).
        assert!(near(below_fit(bounds(40.0, 1.0, 2000), 1.0, 24.0).low, 16.0 / 24.0));
        let per = file_per_texture(Some([24, 24]), [2048, 2048]);
        let b = below_fit(bounds(1080.0 / 2048.0, per, 2000), per, 2048.0);
        assert!(near(b.low * 2048.0, 16.0));
    }

    /// Audit N31.2: the 1 key goes to 100% from any zoom, also where fitted is above it (a 24 px icon
    /// drawn at 2048 px): it stopped at fitted on the way, and a second press was needed.
    #[test]
    fn actual_size_at_once() {
        let per = file_per_texture(Some([24, 24]), [2048, 2048]);
        let b = below_fit(bounds(1080.0 / 2048.0, per, 2000), per, 2048.0);
        for from in [Some(b.fit * 1.5), None, Some(b.low)] {
            let view = View { zoom: from, pan: [1024.0; 2] };
            assert_eq!(step(view, Input { actual: true, ..Default::default() }, [2048.0; 2], per, b).zoom, Some(b.actual), "from {from:?}");
        }
    }

    #[test]
    fn typed_zoom() {
        assert_eq!(typed("37"), Some(0.37));
        assert_eq!(typed("37%"), Some(0.37));
        assert_eq!(typed(" 37 % "), Some(0.37));
        assert_eq!(typed("37,5"), Some(0.375));
        assert_eq!(typed("2.5%"), Some(0.025));
        assert_eq!(typed("abc"), None);
        assert_eq!(typed(""), None);
        assert_eq!(typed("%"), None);
        assert_eq!(typed("-5"), None);
        assert_eq!(typed("inf"), None);
        // Out of the limits: brought to them by `reach`.
        let b = below_fit(bounds(0.62, 1.0, 2000), 1.0, 2000.0);
        assert_eq!(typed("0").map(|z| reach(z, b)), Some(b.low));
        assert_eq!(typed("99999").map(|z| reach(z, b)), Some(20.0));
        assert_eq!(typed("37").map(|z| reach(z, b)), Some(0.37));
        // Straight to the value, also from above fitted to below it.
        assert_eq!(reach(0.1, b), 0.1);
    }

    #[test]
    fn shown_percent() {
        assert_eq!(percent_text(0.37, ",", "%"), "37%");
        assert_eq!(percent_text(1.0, ".", "%"), "100%");
        assert_eq!(percent_text(20.0, ".", "%"), "2000%");
        assert_eq!(percent_text(0.015, ",", "%"), "1,5%");
        assert_eq!(percent_text(0.01, ",", "%"), "1%");
        assert_eq!(percent_text(0.0996, ".", "%"), "10%");
        assert_eq!(percent_text(0.374, ".", "%"), "37%");
    }

    #[test]
    fn slider_is_logarithmic() {
        let range = [0.01, 20.0];
        assert_eq!(to_slider(0.01, range), 0.0);
        assert_eq!(to_slider(20.0, range), 1.0);
        // 10% to 100% takes as much room as 100% to 1000%.
        let (a, b, c) = (to_slider(0.1, range), to_slider(1.0, range), to_slider(10.0, range));
        assert!(near(b - a, c - b));
        // Out of the range: at the ends.
        assert_eq!((to_slider(0.001, range), to_slider(50.0, range)), (0.0, 1.0));
        // And back, rounded as shown: whole percentages, tenths under 10%.
        for z in [0.01, 0.025, 0.37, 1.0, 4.0, 20.0] {
            assert!(near(from_slider(to_slider(z, range), range), z), "{z}");
        }
        assert_eq!(from_slider(to_slider(0.3737, range), range), 0.37);
        assert!(near(from_slider(to_slider(0.04321, range), range), 0.043));
        // Never out of the range by the rounding.
        assert_eq!(from_slider(0.0, [0.0123, 20.0]), 0.0123);
        // A range of one value (fitted is 100% and the largest): no slider to move.
        assert_eq!(to_slider(1.0, [1.0, 1.0]), 0.0);
        assert_eq!(from_slider(0.5, [1.0, 1.0]), 1.0);
    }

    #[test]
    fn slider_marks_on_round_zooms() {
        // From 1% to the 2000% of the Options: the ends and the round zooms between, 1600% too
        // near the end.
        let m = slider_marks([0.01, 20.0]);
        assert_eq!(m, vec![0.01, 0.02, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 20.0]);
        // Up to 10000%: 6400% marked.
        assert_eq!(slider_marks([0.04, 100.0]).last(), Some(&100.0));
        assert!(slider_marks([0.04, 100.0]).contains(&64.0));
        // Ends off the round zooms: marked, and in order.
        for range in [[0.0123, 20.0], [0.04, 100.0], [0.3, 1.0], [1.0, 20.0]] {
            let m = slider_marks(range);
            assert_eq!((m[0], m[m.len() - 1]), (range[0], range[1]));
            assert!(m.windows(2).all(|w| w[1] > w[0]), "{range:?}: {m:?}");
        }
    }

    // Audit 17/11 4.13: the zoom's arithmetic of the viewer, without egui (`step`).

    /// A photo of 4000 × 3000 in a window of 1000 × 1000 pixels: fitted at 0.25.
    fn photo() -> ([f32; 2], Bounds) {
        let turned = [4000.0, 3000.0];
        (turned, view_bounds([1000.0, 1000.0], turned, 1.0, 1600, false))
    }

    #[test]
    fn view_bounds_of_a_picture_and_of_a_drawing() {
        let (turned, b) = photo();
        assert!(near(b.fit, 0.25) && near(b.actual, 1.0) && near(b.max, 16.0), "{b:?}");
        // A picture goes below fitted, a drawing stops there.
        assert!(near(b.low, 0.01), "{b:?}");
        let drawing = view_bounds([1000.0, 1000.0], turned, 1.0, 1600, true);
        assert!(near(drawing.low, 0.25), "{drawing:?}");
        // The side that fills the window first counts: a tall window fits the width.
        assert!(near(view_bounds([1000.0, 4000.0], turned, 1.0, 1600, false).fit, 0.25));
        assert!(near(view_bounds([4000.0, 600.0], turned, 1.0, 1600, false).fit, 0.2));
    }

    #[test]
    fn wheel_keeps_the_point_under_the_pointer() {
        let (turned, b) = photo();
        let fitted = View { zoom: None, pan: [2000.0, 1500.0] };
        let pointer = [200.0, -100.0];
        let after = step(fitted, Input { wheel: 1.0, pointer: Some(pointer), ..Input::default() }, turned, 1.0, b);
        let zoom = after.zoom.unwrap();
        assert!(near(zoom, 0.25 * 1.3), "{after:?}");
        // The picture's point under the pointer, before and after.
        for k in 0..2 {
            assert!(near(after.pan[k] + pointer[k] / zoom, 2000.0 - 500.0 * k as f32 + pointer[k] / 0.25), "{after:?}");
        }
        // The same with a pinch, from the zoom reached.
        let pinched = step(after, Input { pinch: 2.0, pointer: Some(pointer), ..Input::default() }, turned, 1.0, b);
        assert!(near(pinched.zoom.unwrap(), zoom * 2.0), "{pinched:?}");
        for k in 0..2 {
            assert!(near(pinched.pan[k] + pointer[k] / (zoom * 2.0), after.pan[k] + pointer[k] / zoom), "{pinched:?}");
        }
    }

    #[test]
    fn keys_and_status_bar_zoom_around_the_centre() {
        let (turned, b) = photo();
        let zoomed = View { zoom: Some(0.5), pan: [1000.0, 700.0] };
        // The pointer over the picture does not count without the wheel or a pinch.
        let pointer = Some([300.0, 300.0]);
        let plus = step(zoomed, Input { zoom_in: true, pointer, ..Input::default() }, turned, 1.0, b);
        assert_eq!(plus.pan, zoomed.pan);
        assert!(near(plus.zoom.unwrap(), 0.75));
        let minus = step(zoomed, Input { zoom_out: true, pointer, ..Input::default() }, turned, 1.0, b);
        assert!(near(minus.zoom.unwrap(), 0.5 / 1.5) && minus.pan == zoomed.pan, "{minus:?}");
        // The − and + of the status bar do as the keys.
        assert_eq!(step(zoomed, Input { ask: Some(Ask::In), ..Input::default() }, turned, 1.0, b), plus);
        assert_eq!(step(zoomed, Input { ask: Some(Ask::Out), ..Input::default() }, turned, 1.0, b), minus);
        // A zoom typed counts the file's pixels, around the centre even with the wheel.
        let typed = step(zoomed, Input { ask: Some(Ask::To(0.5)), wheel: 2.0, pointer, ..Input::default() }, turned, 2.0, b);
        assert!(near(typed.zoom.unwrap(), 1.0) && typed.pan == zoomed.pan, "{typed:?}");
        // 1: 100%, from fitted, around the middle of the picture.
        let actual = step(View { zoom: None, pan: [0.0, 0.0] }, Input { actual: true, ..Input::default() }, turned, 1.0, b);
        assert_eq!(actual, View { zoom: Some(1.0), pan: [2000.0, 1500.0] });
    }

    #[test]
    fn fitted_again_and_zooming_out_stops_at_fitted() {
        let (turned, b) = photo();
        let zoomed = View { zoom: Some(0.3), pan: [100.0, 200.0] };
        let middle = View { zoom: None, pan: [2000.0, 1500.0] };
        assert_eq!(step(zoomed, Input { fitted: true, ..Input::default() }, turned, 1.0, b), middle);
        // From 0.3, ÷1.5 would be 0.2: it stops at fitted (0.25), then goes on below.
        let out = step(zoomed, Input { zoom_out: true, ..Input::default() }, turned, 1.0, b);
        assert_eq!(out, middle);
        let below = step(out, Input { zoom_out: true, ..Input::default() }, turned, 1.0, b);
        assert!(near(below.zoom.unwrap(), 0.25 / 1.5) && below.pan == middle.pan, "{below:?}");
        // Nothing asked: nothing changes.
        assert_eq!(step(zoomed, Input::default(), turned, 1.0, b), zoomed);
    }

    /// The largest zoom lowered in the Options with a picture at 800%: the zoom comes down to it
    /// at once, and the wheel and the keys go on from there (audit 16/12, D11). Until then it
    /// stayed at 800%, + did nothing and − jumped to about 133%.
    #[test]
    fn a_largest_zoom_lowered_brings_the_zoom_down_to_it() {
        let (turned, _) = photo();
        let b = view_bounds([1000.0, 1000.0], turned, 1.0, 200, false);
        let pan = [1000.0, 700.0];
        let above = View { zoom: Some(8.0), pan };
        let now = step(above, Input::default(), turned, 1.0, b);
        assert_eq!(now, View { zoom: Some(2.0), pan }, "nothing asked");
        // Up stays at the largest; down goes on from it.
        assert_eq!(step(above, Input { zoom_in: true, ..Input::default() }, turned, 1.0, b), now);
        assert_eq!(step(above, Input { wheel: 1.0, pointer: Some([200.0, -100.0]), ..Input::default() }, turned, 1.0, b), now);
        let minus = step(above, Input { zoom_out: true, ..Input::default() }, turned, 1.0, b);
        assert!(near(minus.zoom.unwrap(), 2.0 / 1.5) && minus.pan == pan, "{minus:?}");
        let wheel = step(above, Input { wheel: -1.0, ..Input::default() }, turned, 1.0, b);
        assert!(near(wheel.zoom.unwrap(), 2.0 / 1.3), "{wheel:?}");
        // The largest at fitted (never below it): fitted.
        let at_fit = Bounds { max: b.fit, ..b };
        assert_eq!(step(above, Input::default(), turned, 1.0, at_fit), View { zoom: None, pan: [2000.0, 1500.0] });
        // Only the largest: a zoom left under the smallest (a window made larger) stays as it is.
        let under = View { zoom: Some(b.low / 2.0), pan };
        assert_eq!(step(under, Input::default(), turned, 1.0, b), under);
    }

    #[test]
    fn dragging_moves_only_a_zoomed_picture() {
        let (turned, b) = photo();
        let drag = Some([40.0, -20.0]);
        let fitted = View { zoom: None, pan: [2000.0, 1500.0] };
        assert_eq!(step(fitted, Input { drag, ..Input::default() }, turned, 1.0, b), fitted);
        let zoomed = View { zoom: Some(0.5), pan: [1000.0, 700.0] };
        assert_eq!(step(zoomed, Input { drag, ..Input::default() }, turned, 1.0, b).pan, [920.0, 740.0]);
        // Zoomed and dragged in the same pass: the drag counts at the new zoom.
        let both = step(zoomed, Input { zoom_in: true, drag, ..Input::default() }, turned, 1.0, b);
        assert!(near(both.pan[0], 1000.0 - 40.0 / 0.75) && near(both.pan[1], 700.0 + 20.0 / 0.75), "{both:?}");
    }

    #[test]
    fn shown_keeps_the_pan_within_the_picture() {
        // 4000 × 3000 at 0.5 in a window of 1000 × 1000: 2000 × 2000 texture pixels shown.
        let (pan, min, max) = shown([1000.0, 1000.0], [4000.0, 3000.0], 0.5, [1500.0, 1200.0]);
        assert_eq!((pan, min, max), ([1500.0, 1200.0], [500.0, 200.0], [2500.0, 2200.0]));
        // Past an edge: back to where the picture's side meets the window's.
        let (pan, min, max) = shown([1000.0, 1000.0], [4000.0, 3000.0], 0.5, [-300.0, 2900.0]);
        assert_eq!((pan, min, max), ([1000.0, 2000.0], [0.0, 1000.0], [2000.0, 3000.0]));
    }

    #[test]
    fn shown_centres_a_side_shorter_than_the_window() {
        // At 0.25 the picture is 1000 × 750 screen pixels in a window of 1000 × 1000: across it
        // fills the window, down it stays at its middle whatever the pan.
        let (pan, min, max) = shown([1000.0, 1000.0], [4000.0, 3000.0], 0.25, [100.0, 50.0]);
        assert_eq!((pan, min, max), ([2000.0, 1500.0], [0.0, 0.0], [4000.0, 3000.0]));
    }
}
