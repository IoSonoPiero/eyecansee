//! The main window as eframe makes it: its id, first and least size and icon, and the graphics
//! card and the drivers wgpu draws with. How it starts (normal, maximized, as it was) stays in
//! `main`, next to the move inside the screen on Windows. Moved out of `main.rs` on 2026-12-04
//! (audit S3).

use eframe::{egui, wgpu};

use crate::settings::Graphics;
use crate::{decode, frame, render_gpu};

/// The window's id (its .desktop file is matched by it), sizes and icon.
pub(crate) fn viewport(app_id: String) -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1200.0, 800.0]).with_min_inner_size(frame::LEAST_WINDOW).with_app_id(app_id);
    // Title bar and task bar (without it, eframe puts its own). On Windows the icon of the
    // .exe file is something else: `build.rs` embeds it.
    if let Some(icon) = decode::app_icon(256) {
        viewport = viewport.with_icon(egui::IconData { rgba: icon.into_raw(), width: 256, height: 256 });
    }
    viewport
}

/// The graphics card chosen in the Options (`render_gpu::adapter_selector`), the device asked for
/// with small blocks of memory (`render_gpu::frugal`), and the drivers chosen before the window
/// (`gpu_start::before_window`; `None`: eframe's own choice).
pub(crate) fn gpu(options: &mut eframe::NativeOptions, graphics: Graphics, backends: Option<wgpu::Backends>) {
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.native_adapter_selector = Some(render_gpu::adapter_selector(graphics));
        setup.device_descriptor = render_gpu::frugal(setup.device_descriptor.clone());
        if let Some(backends) = backends {
            setup.instance_descriptor.backends = backends;
        }
    }
}
