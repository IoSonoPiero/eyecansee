//! The size of the window of Convert in the log (#136). Moved from `batch_page.rs`, unchanged.

use eframe::egui;

/// For the diagnosis of issue #136 (the window narrow the first time on Windows, while FFmpeg
/// tries the encoders): its size in the log whenever it changes, with the screen, the scale and
/// whether the encoders are tried yet.
pub(super) fn log_size(ctx: &egui::Context, rect: egui::Rect) {
    let id = egui::Id::unique("batch-ask-size");
    let size = rect.size().round();
    if ctx.data(|d| d.get_temp::<egui::Vec2>(id)) != Some(size) {
        ctx.data_mut(|d| d.insert_temp(id, size));
        let screen = ctx.content_rect().size();
        let tried = (crate::ffmpeg::probed().is_some(), crate::ffmpeg::copy_probed().is_some());
        log!("batch: window {}×{} points, screen {}×{}, scale {}, encoders tried {tried:?}", size.x, size.y, screen.x, screen.y, ctx.pixels_per_point());
    }
}
