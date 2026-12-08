//! File > Print… and Ctrl + P (#385, feature `print`): what is printed, the question before many
//! images, the print on a thread of its own (`print::print_pages`, one for each system) and what is
//! said at its end.

use std::sync::Arc;

use eframe::egui::{self, ColorImage};
use image::{DynamicImage, RgbaImage};

use super::{Outcome, Picture};
use crate::App;
use crate::loader::Msg;
use crate::source::{File, Store};
use crate::transform::Turn;

/// A print asked for.
pub(crate) struct Job {
    paths: Vec<String>,
    /// The viewer's turn, not saved; none in the grid, whose images print upright.
    turn: Turn,
    /// The frame or page the viewer shows of an animated image or one with pages; `None`: the
    /// file's first, as in the grid.
    frame: Option<Arc<ColorImage>>,
    /// Files chosen in the grid that are not images, said at the end.
    left_out: usize,
}

#[derive(Default)]
pub(crate) struct State {
    /// More than `MANY` images: the question before the print window.
    asking: Option<Job>,
    /// A print under way: Ctrl + P waits for it to end.
    running: bool,
    /// The files left out of the print under way.
    left_out: usize,
}

impl App {
    /// Why File > Print… is off: neither the viewer nor the grid has an image to print.
    pub(crate) fn print_off(&self) -> Option<String> {
        self.print_job().err().map(|_| self.i18n.t("print-off"))
    }

    /// How File > Print… fits what is chosen: `Some(false)` with files that are not images among
    /// the images of the grid ("*").
    pub(crate) fn print_fit(&self) -> Option<bool> {
        self.print_job().ok().map(|job| job.left_out == 0)
    }

    /// What File > Print… prints now: in the viewer the image shown, in the grid the images among
    /// the files chosen; `Err` with why nothing (a Fluent id).
    fn print_job(&self) -> Result<Job, &'static str> {
        if let Some(i) = self.viewing {
            let path = self.files().get(i).map(|f| f.path.clone()).filter(|p| super::printable(p)).ok_or("print-off")?;
            let frame = self.frame_shown(&path);
            return Ok(Job { paths: vec![path], turn: self.turn, frame, left_out: 0 });
        }
        let (paths, left_out) = super::split(&self.grid_items(None));
        if paths.is_empty() {
            return Err("print-nothing");
        }
        Ok(Job { paths, turn: Turn::default(), frame: None, left_out })
    }

    /// File > Print… and Ctrl + P: the question first above `MANY` images, then the print.
    pub(crate) fn ask_print(&mut self, ctx: &egui::Context) {
        if self.editor.is_some() {
            self.error = Some(self.i18n.t("print-off-editor"));
            return;
        }
        if self.print.running {
            log!("print: one under way already");
            return;
        }
        match self.print_job() {
            Ok(job) if super::asks(job.paths.len()) => self.print.asking = Some(job),
            Ok(job) => self.start_print(ctx, job),
            Err(id) => {
                self.status_note = Some(self.i18n.t(id));
                self.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
            }
        }
    }

    /// The question before many images (`print-many-confirm`).
    pub(crate) fn print_window(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.print.asking else { return };
        let n = job.paths.len().to_string();
        let ask = crate::confirm::Ask::question(self.i18n.t("menu-print"), self.i18n.t_args("print-many-confirm", &[("n", &n)]));
        let (yes, no) = (self.i18n.t("desktop-icon-yes"), self.i18n.t("desktop-icon-no"));
        let answer = crate::confirm::answer(ctx, &mut self.key_answer, "print-many");
        match crate::confirm::yes_no(ctx, "print-many", ask, yes, true, no, answer, false) {
            Some(true) => {
                if let Some(job) = self.print.asking.take() {
                    self.start_print(ctx, job);
                }
            }
            Some(false) => self.print.asking = None,
            None => {}
        }
    }

    /// The question of `print_window` is open.
    pub(crate) fn print_asking(&self) -> bool {
        self.print.asking.is_some()
    }

    /// The print window of the system and the print, on a thread of their own: each image read
    /// once its page is chosen, one at a time; the outcome comes as `Msg::Printed`.
    fn start_print(&mut self, ctx: &egui::Context, job: Job) {
        let Some(loader) = &self.loader else { return };
        let store = loader.store();
        let listed: Vec<Option<File>> = job.paths.iter().map(|p| self.listed(p)).collect();
        log!("print: {} images, {} left out", job.paths.len(), job.left_out);
        self.print.running = true;
        self.print.left_out = job.left_out;
        let (tx, ctx, rt) = (self.tx.clone(), ctx.clone(), self.rt.handle().clone());
        self.rt.spawn_blocking(move || {
            let name = super::doc_name(&job.paths);
            let said = |n: usize| {
                let _ = tx.send(Msg::PrintPreparing(n));
                ctx.request_repaint();
            };
            let outcome = super::print_pages(&name, job.paths.len(), said, |i| picture(&rt, &store, &job, listed.get(i).cloned().flatten(), i));
            log!("print: {outcome:?}");
            let _ = tx.send(Msg::Printed(outcome));
            ctx.request_repaint();
        });
    }

    /// The window closed and the pages being made: said until the print ends.
    pub(crate) fn on_print_preparing(&mut self, n: usize) {
        self.status_note = Some(self.i18n.t_args("status-preparing-print", &[("n", &n.to_string())]));
        self.note_until = None;
    }

    /// The print ended: how many pages went, the files left out, the images not read; an error
    /// in the error bar.
    pub(crate) fn on_printed(&mut self, ctx: &egui::Context, outcome: Outcome) {
        self.print.running = false;
        let left_out = std::mem::take(&mut self.print.left_out);
        let n = |v: usize| v.to_string();
        let mut note = Vec::new();
        match outcome {
            Outcome::Cancelled => {}
            Outcome::NoPortal => self.error = Some(self.i18n.t("print-no-portal")),
            Outcome::NoPrinter => self.error = Some(self.i18n.t("print-no-printer")),
            Outcome::Failed(detail) => self.error = Some(self.i18n.t_args("print-failed", &[("detail", &detail)])),
            Outcome::Printed { pages, unreadable } => {
                if pages > 0 {
                    note.push(self.i18n.t_args("status-printed", &[("n", &n(pages))]));
                }
                if left_out > 0 {
                    note.push(self.i18n.t_args("print-skipped", &[("n", &n(left_out))]));
                }
                if unreadable > 0 {
                    self.error = Some(self.i18n.t_args("print-unreadable", &[("n", &n(unreadable))]));
                }
            }
        }
        self.status_note = (!note.is_empty()).then(|| note.join(" "));
        self.note_until = self.status_note.is_some().then(|| ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }
}

/// Image `i` of `job` as it is to be printed: read through `store` (`listed`: as its folder's
/// listing gives it), upright, turned as the viewer shows it; the frame or page shown in the
/// viewer in place of the file's first. `None` when it cannot be read, or is too large for the
/// memory. On the print's thread.
fn picture(rt: &tokio::runtime::Handle, store: &Store, job: &Job, listed: Option<File>, i: usize) -> Option<Picture> {
    let path = job.paths.get(i)?;
    let bytes = match rt.block_on(crate::view_memory::read(store, path, listed.as_ref(), crate::view_memory::Use::Whole, false)) {
        Ok(b) => b,
        Err(e) => {
            log!("print: {path} not read: {}", e.message(|e| format!("{e:?}")));
            return None;
        }
    };
    let image = match &job.frame {
        Some(frame) => DynamicImage::ImageRgba8(unmultiplied(frame)),
        None => match crate::decode::decode_full(&bytes, path) {
            Ok(image) => image,
            Err(e) => {
                log!("print: {path} not decoded: {e}");
                return None;
            }
        },
    };
    let original = crate::encode::Original::with_meta_of(image, &bytes, path).turned(job.turn);
    let density = original.density();
    let mut image = original.image;
    job.turn.apply(&mut image);
    Some(Picture { pixels: image.into_rgba8(), density })
}

/// The pixels of a frame of the viewer (egui's, with the colour multiplied by the alpha) as an image.
fn unmultiplied(frame: &ColorImage) -> RgbaImage {
    let [w, h] = frame.size;
    let raw = frame.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    RgbaImage::from_raw(w as u32, h as u32, raw).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use eframe::egui::Color32;

    /// A frame of the viewer back to its own colours: half transparent red stays red.
    #[test]
    fn frame_pixels_unmultiplied() {
        let frame = super::ColorImage::new([2, 1], vec![Color32::from_rgba_unmultiplied(200, 0, 0, 128), Color32::from_rgb(1, 2, 3)]);
        let px = super::unmultiplied(&frame);
        assert_eq!(px.dimensions(), (2, 1));
        let red = px.get_pixel(0, 0);
        assert!(red[0] >= 198 && red[1] == 0 && red[3] == 128, "{red:?}");
        assert_eq!(px.get_pixel(1, 0).0, [1, 2, 3, 255]);
    }
}
