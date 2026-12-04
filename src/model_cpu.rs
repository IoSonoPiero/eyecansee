//! The 3D viewer without a graphics card EyeCanSee can use (#145): the model drawn by `render3d`
//! on the processor, in the background, again whenever the view changes (turned, zoomed, cut by
//! a section), the last picture shown meanwhile. Before, such a computer saw a still picture.

use std::sync::Arc;

use eframe::egui::{self, ColorImage, TextureHandle};

use crate::App;
use crate::model::Mesh;
use crate::model_view::background::Background;
use crate::render3d::View;

/// What a picture shows: the model, the view and the size in pixels.
type Key = (String, View, [u32; 2]);

#[derive(Default)]
pub(crate) struct CpuView {
    shown: Option<(Key, TextureHandle)>,
    job: Option<Key>,
    /// The picture drawn in the background: `None` if it could not be.
    done: Background<(Key, Option<ColorImage>)>,
    /// A view that could not be drawn: not asked for again, the last picture shown meanwhile.
    failed: Option<Key>,
}

impl App {
    /// The picture of `mesh` as `view` shows it at `size`, for the viewer: the one drawn last
    /// while the new one is drawn; `None` before the first.
    pub(crate) fn model_cpu_picture(&mut self, ctx: &egui::Context, path: &str, mesh: &Arc<Mesh>, view: View, size: [u32; 2]) -> Option<egui::TextureId> {
        let c = &mut self.model.cpu;
        if let Some((key, img)) = c.done.take() {
            c.job = None;
            match img {
                Some(img) => c.shown = Some((key, ctx.load_texture("model-cpu", img, egui::TextureOptions::LINEAR))),
                None => c.failed = Some(key),
            }
        }
        let key = (path.to_string(), view, size);
        let current = c.shown.as_ref().is_some_and(|(k, _)| *k == key);
        if !current && c.job.is_none() && c.failed.as_ref() != Some(&key) && size[0] > 0 && size[1] > 0 {
            c.job = Some(key.clone());
            let (ctx, mesh, lost) = (ctx.clone(), mesh.clone(), (key.clone(), None));
            let draw = move || {
                let img = crate::render3d::render(&mesh, &key.1, key.2[0], key.2[1], 1);
                let img = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                (key, Some(img))
            };
            // A panic while drawing: as a view that could not be drawn.
            c.done.run_or("model-render", lost, draw, move || ctx.request_repaint());
        }
        // Another model's picture is not shown while this one is drawn.
        c.shown.as_ref().filter(|(k, _)| k.0 == path).map(|(_, t)| t.id())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use eframe::egui;

    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::render3d::View;

    /// Calls `ask` until it gives a picture, for 30 seconds at most.
    fn picture(mut ask: impl FnMut() -> Option<egui::TextureId>, what: &str) -> egui::TextureId {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(t) = ask() {
                return t;
            }
            assert!(Instant::now() < end, "{what}: no picture in 30 seconds");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Audit 6.17: the picture of a model drawn on the processor comes from a thread of its own;
    /// meanwhile the one drawn last is shown, never another model's, and nothing is drawn at a
    /// size of zero or again for the view on screen.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_cpu_picture_in_the_background() {
        if own_folder("model_cpu::tests::audit_6_17_cpu_picture_in_the_background") {
            return;
        }
        let dir = folder("cpu", &["a.png"]);
        let mut h = Harness::new(&dir);
        let ctx = egui::Context::default();
        let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        let mesh = Arc::new(crate::model::parse(obj.as_bytes(), "t.obj").unwrap());
        let view = View::default();
        let mut ask = |path: &str, view: View, size: [u32; 2]| h.app.model_cpu_picture(&ctx, path, &mesh, view, size);
        // A size of zero: nothing drawn.
        assert_eq!(ask("a", view, [0, 40]), None);
        // The first picture: nothing until it is drawn.
        assert_eq!(ask("a", view, [64, 40]), None);
        let first = picture(|| ask("a", view, [64, 40]), "the first picture");
        // The view on screen: the same picture.
        assert_eq!(ask("a", view, [64, 40]), Some(first));
        // Another view: the picture drawn last meanwhile, then its own.
        let near = View { zoom: 2.0, ..view };
        assert_eq!(ask("a", near, [64, 40]), Some(first));
        let second = picture(|| ask("a", near, [64, 40]).filter(|&t| t != first), "the picture of another view");
        assert_eq!(ask("a", near, [64, 40]), Some(second));
        // Another model: not the first one's picture meanwhile.
        assert_eq!(ask("b", view, [64, 40]), None);
        let other = picture(|| ask("b", view, [64, 40]), "the picture of another model");
        assert_ne!(other, second);
        drop(ask);
        assert!(h.app.model.cpu.job.is_none());
    }

    /// Audit 6.17 (PB): a panic while drawing left the drawing under way, and the picture of the
    /// model was not drawn again until the app was closed. Now the last picture stays, the view
    /// that could not be drawn is not asked for again, and the other views are drawn.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_17_cpu_picture_after_a_panic() {
        if own_folder("model_cpu::tests::audit_6_17_cpu_picture_after_a_panic") {
            return;
        }
        let dir = folder("cpu-panic", &["a.png"]);
        let mut h = Harness::new(&dir);
        let ctx = egui::Context::default();
        let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        let mesh = Arc::new(crate::model::parse(obj.as_bytes(), "t.obj").unwrap());
        // A corner past the points: drawing it panics (a `Mesh` never has one, `model::Mesh`).
        let mut broken = crate::model::parse(obj.as_bytes(), "t.obj").unwrap();
        broken.tris.push([0, 1, u32::MAX]);
        let broken = Arc::new(broken);
        let view = View::default();
        let first = picture(|| h.app.model_cpu_picture(&ctx, "a", &mesh, view, [64, 40]), "the first picture");
        let near = View { zoom: 2.0, ..view };
        assert_eq!(h.app.model_cpu_picture(&ctx, "a", &broken, near, [64, 40]), Some(first));
        let end = Instant::now() + Duration::from_secs(30);
        while h.app.model.cpu.job.is_some() {
            assert!(Instant::now() < end, "still drawing 30 seconds after the panic");
            assert_eq!(h.app.model_cpu_picture(&ctx, "a", &broken, near, [64, 40]), Some(first));
            std::thread::sleep(Duration::from_millis(5));
        }
        // The view that could not be drawn: the last picture, not asked for again.
        assert_eq!(h.app.model_cpu_picture(&ctx, "a", &broken, near, [64, 40]), Some(first));
        assert!(h.app.model.cpu.job.is_none(), "asked for again");
        // Another view is drawn.
        let far = View { zoom: 0.5, ..view };
        let other = picture(|| h.app.model_cpu_picture(&ctx, "a", &mesh, far, [64, 40]).filter(|&t| t != first), "the picture of another view");
        assert_ne!(other, first);
    }
}
