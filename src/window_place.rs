//! Windows: the window at start inside the free area of its screen, centred (#109).
//!
//! winit creates the window where Windows puts new windows (each start shifted from the last),
//! and egui's `centered` centres it on the whole screen, taskbar included. Here the window, still
//! hidden, is moved within the work area of the monitor Windows chose for it, and made smaller
//! if it does not fit. Everything is in physical pixels of that one monitor: the window does not
//! change monitor, so its scale (DPI) does not change and nothing is converted.
//!
//! A window opened by File > New window (#130) starts instead a step below and to the right of
//! the window it comes from, as other programs do (`cascade`): centred, it covered that window
//! exactly. Only when both are on the same monitor; otherwise it is centred as at any start.

/// A rectangle in physical pixels, as Win32 gives it (right and bottom excluded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    fn width(&self) -> i32 {
        self.right - self.left
    }

    fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// Where the whole window (title bar and borders included) of `width` × `height` goes in `work`:
/// no larger than the work area, centred in it.
pub fn fit(work: Area, width: i32, height: i32) -> Area {
    let width = width.clamp(1, work.width().max(1));
    let height = height.clamp(1, work.height().max(1));
    let left = work.left + (work.width() - width) / 2;
    let top = work.top + (work.height() - height) / 2;
    Area { left, top, right: left + width, bottom: top + height }
}

/// The step of `cascade` at 100 %, in pixels.
const STEP: f32 = 32.0;

/// The step of `cascade` in physical pixels, for a monitor at `scale` (1.5 at 150 %).
pub fn step(scale: f32) -> i32 {
    (STEP * scale).round().max(1.0) as i32
}

/// File > New window (#130): the place of the window it comes from and the step, in physical
/// pixels, as text for the new process (`new_window::PARENT`).
pub fn parent_text(from: Area, step: i32) -> String {
    format!("{},{},{},{},{step}", from.left, from.top, from.right, from.bottom)
}

/// `parent_text` read back; `None` for anything else, an empty window or no step.
pub fn parent(text: &str) -> Option<(Area, i32)> {
    let numbers: Vec<i32> = text.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    let [left, top, right, bottom, step] = numbers[..] else { return None };
    let from = Area { left, top, right, bottom };
    (from.width() > 0 && from.height() > 0 && step > 0).then_some((from, step))
}

/// Where the new window (title bar and borders included) of `width` × `height` goes in `work`:
/// `step` below and to the right of the window `from` it comes from, moved back inside `work`
/// where it would go out, and no larger than `work`. With no room below nor to the right, at
/// the top left corner of `work`, where Windows starts its own cascade again.
pub fn cascade(work: Area, from: Area, width: i32, height: i32, step: i32) -> Area {
    let width = width.clamp(1, work.width().max(1));
    let height = height.clamp(1, work.height().max(1));
    let inside = |at: i32, low: i32, high: i32, size: i32| at.min(high - size).max(low);
    let mut left = inside(from.left + step, work.left, work.right, width);
    let mut top = inside(from.top + step, work.top, work.bottom, height);
    if left <= from.left && top <= from.top {
        (left, top) = (work.left, work.top);
    }
    Area { left, top, right: left + width, bottom: top + height }
}

/// Moves the window that eframe has just made (hidden until its first frame) into the work
/// area of its monitor. A maximized window is left alone: it already fills the work area, and
/// changing its restored place would mean `SetWindowPlacement`, which would show it early.
#[cfg(windows)]
pub fn place(cc: &eframe::CreationContext) {
    use eframe::egui_wgpu::wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};

    let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) else {
        return;
    };
    let hwnd = handle.hwnd.get() as HWND;
    let area = |r: RECT| Area { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    // SAFETY: `hwnd` is the live window eframe has just created, on this thread; the structures
    // are plain data, with `cbSize` set as `GetMonitorInfoW` requires.
    unsafe {
        if IsZoomed(hwnd) != 0 {
            return;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let mut rect: RECT = std::mem::zeroed();
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) == 0 || GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let (work, now) = (area(info.rcWork), area(rect));
        // File > New window (#130): below and to the right of the window it comes from, when
        // that is on this monitor (the same scale); otherwise centred.
        let from = crate::new_window::from().and_then(parent).filter(|(from, _)| {
            let r = RECT { left: from.left, top: from.top, right: from.right, bottom: from.bottom };
            MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) == monitor
        });
        let to = match from {
            Some((from, step)) => cascade(work, from, now.width(), now.height(), step),
            None => fit(work, now.width(), now.height()),
        };
        log!("window at start: {now:?} in work area {work:?}, from {from:?} -> {to:?}");
        SetWindowPos(hwnd, std::ptr::null_mut(), to.left, to.top, to.width(), to.height(), SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// File > New window (#130): where this window is, for the new one (`new_window::PARENT`).
/// `None` when it is maximized or at full screen: the new one is then centred, as at any start.
#[cfg(windows)]
pub fn here(ctx: &eframe::egui::Context) -> Option<String> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed};

    let filled = ctx.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true));
    let hwnd = crate::system_theme::caption::handle();
    if filled || hwnd.is_null() {
        return None;
    }
    // SAFETY: `hwnd` is this process's main window, alive while the app runs, on its thread;
    // RECT is plain data.
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if IsZoomed(hwnd) != 0 || GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let from = Area { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
        Some(parent_text(from, step(ctx.native_pixels_per_point().unwrap_or(1.0))))
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, cascade, fit, parent, parent_text, step};

    const fn area(left: i32, top: i32, right: i32, bottom: i32) -> Area {
        Area { left, top, right, bottom }
    }

    #[test]
    fn centred_when_it_fits() {
        // 1920 × 1080 with a 48 px taskbar at the bottom; 1200 × 800 at 100 % plus the frame.
        let work = area(0, 0, 1920, 1032);
        assert_eq!(fit(work, 1216, 839), area(352, 96, 1568, 935));
    }

    #[test]
    fn smaller_when_it_does_not_fit() {
        // The case of #109: 2048 × 1020 with the taskbar, at 150 % 1200 × 800 is 1800 × 1200.
        let work = area(0, 0, 2048, 972);
        assert_eq!(fit(work, 1822, 1245), area(113, 0, 1935, 972));
        // Too wide as well: the whole work area.
        let work = area(0, 0, 1366, 720);
        assert_eq!(fit(work, 1822, 1245), work);
    }

    #[test]
    fn taskbar_at_the_top_or_on_a_side() {
        let top = area(0, 48, 1920, 1080);
        assert_eq!(fit(top, 1216, 839), area(352, 144, 1568, 983));
        let left = area(62, 0, 1920, 1080);
        assert_eq!(fit(left, 1216, 839), area(383, 120, 1599, 959));
    }

    #[test]
    fn on_a_second_monitor() {
        // Left of the main one (negative coordinates) and above it.
        assert_eq!(fit(area(-2560, 0, 0, 1392), 1216, 839), area(-1888, 276, -672, 1115));
        assert_eq!(fit(area(0, -1440, 2560, -40), 1216, 839), area(672, -1160, 1888, -321));
    }

    #[test]
    fn never_empty() {
        assert_eq!(fit(area(10, 10, 10, 10), 1216, 839), area(10, 10, 11, 11));
        assert_eq!(fit(area(0, 0, 800, 600), 0, -5), area(399, 299, 400, 300));
    }

    /// #130, N1: the new window a step below and to the right of the one it comes from, which
    /// is centred on 1920 × 1080 at 100 % (it was put exactly over it).
    #[test]
    fn a_new_window_a_step_below_and_to_the_right() {
        let work = area(0, 0, 1920, 1032);
        let from = area(352, 96, 1568, 935);
        assert_eq!(cascade(work, from, 1216, 839, 32), area(384, 128, 1600, 967));
        // At 150 %, the step too; a smaller new window (the size of the last window closed).
        assert_eq!(cascade(work, from, 800, 600, step(1.5)), area(400, 144, 1200, 744));
    }

    /// #130, N1: a new window that would go out of the work area is moved back inside it.
    #[test]
    fn a_new_window_stays_inside_the_screen() {
        let work = area(0, 0, 1920, 1032);
        // Near the bottom right corner: as far as it can go, still below and to the right.
        assert_eq!(cascade(work, area(690, 180, 1906, 1019), 1216, 839, 32), area(704, 193, 1920, 1032));
        // At the bottom only: to the right, not lower.
        assert_eq!(cascade(work, area(100, 193, 1316, 1032), 1216, 839, 32), area(132, 193, 1348, 1032));
        // Dragged partly off the screen: inside it.
        assert_eq!(cascade(work, area(-400, -20, 816, 819), 1216, 839, 32), area(0, 12, 1216, 851));
        // Larger than the work area: made smaller, as at any start.
        assert_eq!(cascade(work, area(0, 0, 1920, 1032), 2400, 1400, 32), area(0, 0, 1920, 1032));
    }

    /// #130, N1: with no room below nor to the right, the top left corner of the work area.
    #[test]
    fn a_new_window_with_no_room_starts_again_at_the_top_left() {
        let work = area(0, 0, 1920, 1032);
        assert_eq!(cascade(work, area(704, 193, 1920, 1032), 1216, 839, 32), area(0, 0, 1216, 839));
        // On a second monitor left of the main one, with the taskbar at the top.
        let left = area(-2560, 40, 0, 1440);
        assert_eq!(cascade(left, area(-1888, 276, -672, 1115), 1216, 839, 40), area(-1848, 316, -632, 1155));
        assert_eq!(cascade(left, area(-1216, 601, 0, 1440), 1216, 839, 40), area(-2560, 40, -1344, 879));
    }

    /// #130, N1: the place of the window passed to the new process, and nothing else taken.
    #[test]
    fn the_place_of_the_window_as_text() {
        let from = area(-1888, 276, -672, 1115);
        assert_eq!(parent_text(from, 48), "-1888,276,-672,1115,48");
        assert_eq!(parent(&parent_text(from, 48)), Some((from, 48)));
        for bad in ["", "1,2,3", "1,2,3,4,5,6", "0,0,100,100,0", "10,10,10,100,32", "a,0,100,100,32", "0,0,100,100,-1"] {
            assert_eq!(parent(bad), None, "{bad:?}");
        }
        assert_eq!((step(1.0), step(1.25), step(0.0)), (32, 40, 1));
    }
}
