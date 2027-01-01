//! The editor's work done aside (audit 5.14, #295): the photo resampled after Resize, Undo or
//! Redo (`follow_size`), the part chosen copied (Copy, Cut), an image of another program pasted.
//! The frame asks, a thread of its own does it, a later frame takes the result; meanwhile the
//! status bar says which, in yellow (`working_text`). Until 0.78.0 all of it was done inside the
//! frame, the window still for that time (a photo of 20 000 pixels a side, a part of 8000, 200
//! megapixels pasted).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::{self, ColorImage};

use super::Window;
use crate::App;
use crate::edit::doc::{Area, Pixels};
use crate::edit::resize::Scale;
use crate::encode::Original;
use crate::meta_strip::Keep;
use crate::source::Error;
use super::save::Prepared;

/// A result of the work aside.
pub(super) enum Done {
    /// The photo at the size of `Scale` (`None`: the original's), its preview and the preview's
    /// halves (`mipmap`).
    Photo(Option<Scale>, Arc<Original>, ColorImage, Vec<ColorImage>),
    /// The part chosen copied: where it was, its pixels, and as the clipboard takes them; of a
    /// cut not covered yet (`Aside::cut`), the part to cover.
    Part(Area, Pixels, ColorImage, Option<Area>),
    /// The pixels of an image pasted from another program (`None`: it could not be read).
    Pasted(Option<Pixels>),
    /// The save planned again keeping the metadata as chosen (`edit_keep_changed`), from the
    /// confirmation's file it was planned for: taken only while that one is still open.
    Planned(Keep, Arc<Prepared>, Result<Arc<Prepared>, Error>),
}

/// What a job aside is for: what its loss puts back (audit 6/12 E.3).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Job {
    /// The photo resampled to this size (`follow_size`).
    Resample(Option<Scale>),
    /// The part chosen copied (`copy_part`).
    Part,
    /// An image of another program pasted.
    Paste,
    /// The save planned again with the metadata chosen in its confirmation (`edit_keep_changed`).
    Plan,
}

/// The work under way.
#[derive(Default)]
pub(super) struct Aside {
    jobs: Vec<(Job, Receiver<Done>)>,
    /// The size the photo is being resampled to.
    pub resampling: Option<Option<Scale>>,
    /// The size it could not be resampled to (`follow_size`), and whether it was said.
    pub failed: Option<(Option<Scale>, bool)>,
    /// The widths of the next objects before they were rounded (`photo_arrived`).
    pub exact: Vec<(crate::edit::geom::Kind, [super::resize::Exact; 2])>,
    /// A part is being copied (`copy_part`): a Paste meanwhile waits for it (`paste_after`), or it
    /// would paste what the clipboard held before.
    pub copying_part: bool,
    pub paste_after: bool,
    /// The part being cut, covered only once the clipboard has it (`own_source`).
    pub cut: Option<Area>,
    /// Yes pressed in the confirmation (`.0`) while its file was planned again with the metadata
    /// chosen (`edit_keep_changed`): the save goes once that plan comes (`.1`, then the
    /// confirmation of the plan), never on a plan that failed or was lost, nor after the choice
    /// changed again or No. It did nothing, and nothing said so (audit 8/12 E.2).
    pub yes: Option<(Arc<Prepared>, bool)>,
}

impl Window {
    /// `job` (a `kind` of work) done in a thread of its own; its result taken by `arrived`.
    pub(super) fn aside(&mut self, ctx: &egui::Context, name: &str, kind: Job, job: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        crate::logging::spawn_named(name, move || {
            if tx.send(job()).is_ok() {
                ctx.request_repaint();
            }
        });
        self.aside.jobs.push((kind, rx));
    }

    /// The jobs under way (tests).
    #[cfg(test)]
    pub(super) fn jobs_under_way(&self) -> usize {
        self.aside.jobs.len()
    }

    /// Some work aside is not done yet: the status bar says so.
    pub(super) fn working(&self) -> bool {
        !self.aside.jobs.is_empty()
    }

    /// The save is being planned again (`edit_keep_changed`): Yes waits for it.
    pub(super) fn planning(&self) -> bool {
        self.aside.jobs.iter().any(|(k, _)| *k == Job::Plan)
    }

    /// What the status bar says, in yellow next to its spinner, while a save is prepared or work
    /// aside is under way, the one it is about: a Fluent id, `None` when nothing is. "Preparing
    /// to save…" for any of it was wrong after Resize (Piero, 29/11/2026).
    pub(super) fn working_text(&self) -> Option<&'static str> {
        Some(match () {
            _ if self.preparing => "status-preparing",
            _ if !self.working() => return None,
            _ if self.planning() => "status-preparing",
            _ if self.aside.resampling.is_some() => "edit-working-resize",
            _ if self.aside.copying_part => "edit-working-copy",
            _ => "edit-working-paste",
        })
    }

    /// The results arrived since the last frame: the photo shown, the others returned. A job
    /// that stopped without one (a fault) is dropped with what waited for it (`lost`).
    pub(super) fn arrived(&mut self, ctx: &egui::Context) -> Vec<Done> {
        let (mut done, mut lost) = (Vec::new(), Vec::new());
        self.aside.jobs.retain(|(kind, rx)| match rx.try_recv() {
            Ok(d) => {
                done.push(d);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                lost.push(*kind);
                false
            }
        });
        lost.into_iter().for_each(|kind| self.lost(kind));
        done.into_iter()
            .filter_map(|d| match d {
                Done::Photo(scale, photo, preview, halves) => {
                    self.photo_arrived(ctx, scale, photo, (preview, halves));
                    None
                }
                d => Some(d),
            })
            .collect()
    }

    /// A job of `kind` stopped without its result: what its result would have put back, put back
    /// now, unless another job of the same kind still runs. Until 6/12/2026 only when no other
    /// work was under way: a copy lost during a resampling left every Paste of the page silent,
    /// waiting for it (audit 6/12 E.3).
    fn lost(&mut self, kind: Job) {
        log!("edit: a work aside ({kind:?}) stopped without its result");
        if self.aside.jobs.iter().any(|(k, _)| *k == kind) {
            return;
        }
        match kind {
            Job::Resample(scale) if self.aside.resampling == Some(scale) => (self.aside.resampling, self.aside.failed) = (None, Some((scale, false))),
            Job::Part => (self.aside.copying_part, self.aside.paste_after, self.aside.cut) = (false, false, None),
            // The choice of the confirmation back to the one its file was planned with.
            Job::Plan => (self.keep, self.aside.yes) = (self.planned_keep().unwrap_or(self.keep), None),
            Job::Resample(_) | Job::Paste => {}
        }
    }
}

impl App {
    /// The work aside done since the last frame (`Window::arrived`), taken in: the part copied
    /// goes to the clipboard, the image pasted becomes a patch.
    pub(super) fn edit_work(&mut self, ctx: &egui::Context, w: &mut Window) {
        for done in w.arrived(ctx) {
            match done {
                Done::Part(area, pixels, shown, cut) => self.part_copied(ctx, w, (area, pixels, shown), cut),
                Done::Pasted(pixels) => pixels.into_iter().for_each(|p| w.pasted_in(p)),
                Done::Planned(keep, from, r) => self.edit_planned(w, (keep, &from), r),
                Done::Photo(..) => {}
            }
        }
        if let Some((_, said @ false)) = &mut w.aside.failed {
            *said = true;
            self.error = Some(super::result_failed(&self.i18n, ""));
        }
    }
}

#[cfg(test)]
mod tests {
    /// While work aside is under way the status bar says which: "Preparing the save…" for any
    /// of it was wrong after Resize (Piero, 29/11/2026, P1 step 5).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_status_says_which_work() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::work::tests::the_status_says_which_work") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("work-text"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        let ctx = h.ctx.clone();
        let w = h.app.editor.as_mut().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        w.aside(&ctx, "test-work", super::Job::Paste, move || {
            let _ = rx.recv();
            super::Done::Pasted(None)
        });
        let mut said = vec![w.working_text()];
        w.aside.resampling = Some(None);
        said.push(w.working_text());
        w.aside.resampling = None;
        w.aside.copying_part = true;
        said.push(w.working_text());
        w.aside.copying_part = false;
        w.preparing = true;
        said.push(w.working_text());
        drop(tx);
        assert_eq!(said, [Some("edit-working-paste"), Some("edit-working-resize"), Some("edit-working-copy"), Some("status-preparing")]);
    }

    /// A copy of a part and a resampling that stopped without their result (a fault in their
    /// thread) while another work aside still runs: Paste pastes again, and the photo is
    /// resampled again. Paste waited for ever for the lost copy, and said nothing (audit 6/12 E.3).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_lost_work_leaves_paste_working() {
        use super::Job;
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::work::tests::a_lost_work_leaves_paste_working") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("work-lost"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        let ctx = h.ctx.clone();
        let w = h.app.editor.as_mut().unwrap();
        // Another work aside, still running.
        let (held, wait) = std::sync::mpsc::channel::<()>();
        w.aside(&ctx, "test-held", Job::Paste, move || {
            let _ = wait.recv();
            super::Done::Pasted(None)
        });
        // A copy and a resampling whose threads stopped without a result, a Paste waiting.
        (w.aside.copying_part, w.aside.paste_after, w.aside.resampling) = (true, true, Some(None));
        for kind in [Job::Part, Job::Resample(None)] {
            let (tx, rx) = std::sync::mpsc::channel();
            drop(tx);
            w.aside.jobs.push((kind, rx));
        }
        assert!(w.arrived(&ctx).is_empty());
        assert_eq!((w.jobs_under_way(), w.aside.copying_part, w.aside.paste_after, w.aside.resampling), (1, false, false, None));
        // Paste pastes the part copied before.
        let area = crate::edit::doc::Area { centre: crate::edit::doc::Pt::new(0.0, 0.0), w: 30.0, h: 20.0, rot: 0.0 };
        w.clip = Some((area, crate::edit::doc::Pixels::new(image::RgbaImage::new(30, 20))));
        h.app.edit_paste(&ctx, None);
        drop(held);
        let objects = h.app.editor.as_ref().unwrap().doc.objects.len();
        assert_eq!(objects, 1, "nothing pasted");
    }

    /// A resampling that stopped without its result is said, and not started again in every frame:
    /// it kept a core busy for ever, without a word.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_resampling_lost_is_said_once() {
        use super::Job;
        use crate::audit_family_1::{Harness, own_folder};
        use crate::edit::resize::Scale;
        if own_folder("edit_page::work::tests::a_resampling_lost_is_said_once") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("work-lost-resize"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        let scale = Some(Scale { w: 200, h: 150, filter: crate::batch::Filter::Nearest });
        let w = h.app.editor.as_mut().unwrap();
        (w.doc.scale, w.aside.resampling) = (scale, Some(scale));
        let (tx, rx) = std::sync::mpsc::channel();
        drop(tx);
        w.aside.jobs.push((Job::Resample(scale), rx));
        let said = h.app.i18n.t("edit-result-failed-alone");
        h.frame(Vec::new());
        assert_eq!(h.app.error.take(), Some(said));
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let w = h.app.editor.as_ref().unwrap();
        assert!(w.scaled.is_none() && w.jobs_under_way() == 0 && h.app.error.is_none(), "started or said again");
        // Another size, then that one again: tried again.
        h.app.editor.as_mut().unwrap().doc.scale = None;
        h.frame(Vec::new());
        h.app.editor.as_mut().unwrap().doc.scale = scale;
        h.until(|a| a.editor.as_ref().is_some_and(|w| w.scaled == scale), "resampled");
    }

    /// The plan of the metadata chosen in the confirmation stopped without its result, Yes pressed
    /// while it was made: the choice back to the confirmation's file, and its Yes dropped, never
    /// saving that file by itself (audit 8/12 E.2).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_lost_plan_drops_the_yes_waiting() {
        use crate::audit_family_1::{Harness, own_folder};
        use crate::meta_strip::Keep;
        if own_folder("edit_page::work::tests::a_lost_plan_drops_the_yes_waiting") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("work-lost-plan"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        h.app.editor.as_mut().unwrap().doc.turned(crate::transform::Op::Cw);
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
        let ctx = h.ctx.clone();
        let w = h.app.editor.as_mut().unwrap();
        let p = w.ready.as_ref().unwrap().0.clone();
        (w.keep, w.aside.yes) = (Keep::Nothing, Some((p, false)));
        let (tx, rx) = std::sync::mpsc::channel();
        drop(tx);
        w.aside.jobs.push((super::Job::Plan, rx));
        assert!(w.arrived(&ctx).is_empty());
        assert_eq!(w.keep, Keep::All);
        assert!(w.aside.yes.is_none(), "the Yes still waiting");
        h.frame(Vec::new());
        assert!(h.app.saving.is_empty());
    }
}
