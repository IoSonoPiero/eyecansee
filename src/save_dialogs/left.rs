//! The picture left while its Save, chosen on leaving it or with Ctrl+S (`Leaving`), is not done yet: a phone or a
//! server may take long to give the file, and Esc, the arrows and the ✕ did nothing meanwhile. It is
//! left at once, and the save goes on by itself, over its own file, also with another place open.
//! What still has to be asked (the new file loses quality, the original would be deleted for good,
//! too large for the memory) is asked where the user is by then; the ✕ of EyeCanSee asks first
//! (`quit_jobs::Job::Save`), and waits for one being written (`Job::Write`).

use std::sync::Arc;

use eframe::egui;

use super::saving::same_place;
use super::{After, Leaving, Notice, md};
use crate::loader::{Loader, Made};
use crate::{App, frames, recycle_bin, replace, source, transform};

/// What of a file is saved: the turn, and for a TIFF the page shown.
#[derive(Clone)]
pub(super) struct Of {
    turn: transform::Turn,
    page: usize,
    /// The pages the viewer had of it (`App::pages_seen`).
    seen: Option<Arc<frames::Sequence>>,
    /// Which page changes, for the question (`App::only_this_page`).
    note: String,
}

impl Of {
    pub(super) fn is(&self, (turn, page): (transform::Turn, usize)) -> bool {
        self.turn == turn && self.page == page
    }

    pub(super) fn turned(&self, turn: transform::Turn) -> bool {
        self.turn == turn
    }
}

/// A save whose picture was left.
pub(crate) struct Left {
    /// The place of the file, which may be open no more.
    loader: Loader,
    base: String,
    path: String,
    /// Where the question on leaving said that the original goes (`Leaving::told`).
    told: source::Deletion,
    of: Of,
    state: State,
    /// Its question is open.
    asking: bool,
}

enum State {
    Preparing,
    /// To be asked about: "Save over the original", or the memory it needs.
    Ready(Made),
    TooLarge(u64),
    /// Until `Msg::Replaced`.
    Writing,
    /// Given up while it was prepared: what comes of it (`Msg::Prepared`) is thrown away. Its file
    /// is no more in `App::saving`.
    Dropped,
}

impl Left {
    fn at(&self, base: &str, path: &str) -> bool {
        self.path == path && same_place(&self.base, base)
    }

    /// Nothing of it is written yet, and something will be.
    fn unwritten(&self) -> bool {
        !matches!(self.state, State::Writing | State::Dropped)
    }
}

impl App {
    /// The turns shown are those of the save under way.
    pub(crate) fn turn_in_the_save(&self) -> bool {
        self.after_save.as_ref().is_some_and(|l| l.of.turned(self.turn))
    }

    /// Save chosen on leaving the image `path`, then `after`; `None`: Ctrl+S.
    pub(super) fn leaving(&self, after: impl Into<Option<After>>, path: String, told: source::Deletion) -> Leaving {
        let of = Of { turn: self.turn, page: self.page_on_screen(&path), seen: self.pages_seen(&path), note: self.only_this_page(&path) };
        Leaving { after: after.into(), path, told, of, writing: false }
    }

    /// The image of `after_save` is left before it is saved: the save goes on by itself.
    pub(crate) fn leave_the_save(&mut self) {
        self.let_go_of_save(None);
    }

    /// The same, but nothing is to be written: what is being prepared is given up.
    pub(super) fn drop_the_save(&mut self) {
        self.let_go_of_save(Some(State::Dropped));
    }

    fn let_go_of_save(&mut self, state: Option<State>) {
        let (Some(l), Some(loader)) = (self.after_save.take(), &self.loader) else { return };
        // Its question open: it goes on where the user is by then. Dropped, nothing more comes of it.
        let ready = self.save_ready.take_if(|r| r.0 == l.path).map(|r| State::Ready(r.2));
        let state = match ready.or_else(|| self.save_big.take_if(|b| b.0 == l.path).map(|b| State::TooLarge(b.2))) {
            Some(_) if state.is_some() => return,
            Some(asked) => {
                self.saving.begin(&self.base, l.path.clone());
                asked
            }
            // Neither prepared nor written: it waits for FFmpeg.
            None if !self.saving.has(&self.base, &l.path) => return,
            None => state.unwrap_or(if l.writing { State::Writing } else { State::Preparing }),
        };
        if matches!(state, State::Dropped) {
            self.saving.end(&self.base, &l.path);
        }
        log!("left while it is saved: {:?}, then no more {:?}", l.path, l.after);
        self.left_saves.push(Left { loader: loader.for_saves(), base: self.base.clone(), path: l.path, told: l.told, of: l.of, state, asking: false });
    }

    /// The file `path` of `base` prepared, or not: written, or asked about, if its picture was
    /// left. Given back when it was not.
    pub(crate) fn left_prepared(&mut self, base: &str, path: &str, of: (transform::Turn, usize), r: Result<Made, source::Error>) -> Option<Result<Made, source::Error>> {
        let it = |l: &Left| matches!(l.state, State::Preparing | State::Dropped) && l.at(base, path) && l.of.is(of);
        let Some(at) = self.left_saves.iter().position(it) else { return Some(r) };
        if matches!(self.left_saves[at].state, State::Dropped) {
            self.left_saves.remove(at);
            return None;
        }
        match r {
            Ok(made) => {
                let (how, lossy) = (self.left_goes(at), made.lossy);
                self.left_saves[at].state = State::Ready(made);
                // As `save_window`: not asked when the question on leaving said it all.
                if how != source::Deletion::Permanent && how == self.left_saves[at].told && !lossy {
                    self.write_left(at, how);
                }
            }
            Err((replace::TOO_LARGE, need)) if let Ok(need) = need.parse() => self.left_saves[at].state = State::TooLarge(need),
            Err(e) => {
                self.drop_left(at);
                self.tell_save_failed(crate::navigation::shown(base, path), e, None, self.off_screen(base, path));
            }
        }
        None
    }

    /// Where the original of a picture left goes, in its own place.
    fn left_goes(&self, at: usize) -> source::Deletion {
        let l = &self.left_saves[at];
        l.loader.deletion(&l.path, self.settings.local_permanent, self.settings.remote_delete, recycle_bin::Check::Keep)
    }

    fn write_left(&mut self, at: usize, how: source::Deletion) {
        let l = &mut self.left_saves[at];
        l.asking = false;
        let State::Ready(made) = std::mem::replace(&mut l.state, State::Writing) else { return };
        log!("save {:?} {:?} {how:?}, its picture left", l.path, l.of.turn);
        let (path, turn, video) = (l.path.clone(), l.of.turn, made.data.is_empty());
        let (here, base) = (l.base == self.base, l.base.clone());
        self.note_original(&base, &path);
        let l = &self.left_saves[at];
        l.loader.write_prepared(path.clone(), turn, made, how);
        // Asked to go where there was nothing (the last picture): still shown, as `save_window` does.
        if here && !video && self.turn == turn && self.viewed(&path) {
            self.held = crate::held::shown(&self.full, self.viewing, &path, turn);
        }
    }

    /// The write over `path` of the place `base` ended, or failed: whether it was of a picture left.
    pub(crate) fn left_written(&mut self, base: &str, path: &str) -> bool {
        let at = self.left_saves.iter().position(|l| matches!(l.state, State::Writing) && l.at(base, path));
        at.map(|at| self.left_saves.remove(at)).is_some()
    }

    fn drop_left(&mut self, at: usize) {
        let l = self.left_saves.remove(at);
        self.saving.end(&l.base, &l.path);
    }

    /// The file `path` of the place `base` is in `App::saving` for a picture left.
    pub(crate) fn left_saving(&self, base: &str, path: &str) -> bool {
        self.left_saves.iter().any(|l| l.at(base, path) && !matches!(l.state, State::Dropped))
    }

    /// The save of `path`, left, has nothing written yet.
    pub(crate) fn left_unwritten(&self, path: &str) -> bool {
        self.left_saves.iter().any(|l| l.at(&self.base, path) && l.unwritten())
    }

    /// `path` is still being saved, left or shown, from the viewer or the grid: told, as from the
    /// grid, and `true`. A turn made meanwhile would go when the file is written. Not while the
    /// picture shown is only prepared (`turn_leaving`): turned again, it is not saved. The same path
    /// of another place is another file, unless its address may lead to this one (`Saving::holds`).
    pub(crate) fn told_being_saved(&mut self, path: &str) -> bool {
        !(self.turn_leaving() && self.viewed(path)) && self.told_held(&self.base.clone(), path)
    }

    /// The file `path` of the place `base` is being saved already (`Saving::holds`): told, and `true`.
    /// Asked before anything else is written over it: both would write the same hidden file.
    pub(crate) fn told_held(&mut self, base: &str, path: &str) -> bool {
        let held = self.saving.holds(base, path);
        if held {
            self.tell_being_saved(path);
        }
        held
    }

    /// "A save of … is still in progress."
    pub(super) fn tell_being_saved(&mut self, path: &str) {
        let text = self.i18n.t_args("batch-busy", &[("n", "1"), ("name", &md(source::name(path)))]);
        self.tell_notice(Notice::new(self.i18n.t("save-title"), text));
    }

    /// The question about a picture left is open.
    pub(crate) fn left_asking(&self) -> bool {
        self.left_saves.iter().any(|l| l.asking)
    }

    /// What still has to be asked about a picture left, one at a time, once no other window asks and
    /// the slideshow is over; over a page too, which may wait for that save (the editor on a TIFF).
    /// No: nothing is written.
    pub(crate) fn left_save_window(&mut self, ctx: &egui::Context) {
        let at = match self.left_saves.iter().position(|l| l.asking) {
            Some(at) => at,
            None => {
                let Some(at) = self.left_saves.iter().position(|l| matches!(l.state, State::Ready(_) | State::TooLarge(_))).filter(|_| self.show.is_none() && !self.asking()) else { return };
                self.left_saves[at].asking = true;
                at
            }
        };
        let how = self.left_goes(at);
        let Left { path, of, state, .. } = &self.left_saves[at];
        let answer = match state {
            State::Preparing | State::Writing | State::Dropped => return,
            State::TooLarge(need) => {
                let need = *need;
                self.big_picture_ask(ctx, need)
            }
            State::Ready(made) => {
                let (path, page, lossy) = (path.clone(), of.note.clone(), made.lossy);
                self.save_question(ctx, &path, how, (lossy, &page))
            }
        };
        match answer {
            Some(true) if matches!(self.left_saves[at].state, State::Ready(_)) => self.write_left(at, how),
            Some(true) => {
                let l = &mut self.left_saves[at];
                (l.state, l.asking) = (State::Preparing, false);
                l.loader.prepare(l.path.clone(), l.of.turn, l.of.page, l.of.seen.clone(), true);
            }
            Some(false) => {
                self.drop_left(at);
                self.save_not_made();
            }
            None => {}
        }
    }

    /// A Save from the viewer has nothing written yet, its picture shown or left (`quit_jobs`).
    pub(crate) fn save_being_prepared(&self) -> bool {
        self.turn_leaving() || self.left_saves.iter().any(Left::unwritten)
    }

    /// How many files are being saved over themselves, from whatever page and in whatever place: those
    /// of `App::saving` but the ones a Save from the viewer only prepares (`quit_jobs`).
    pub(crate) fn saves_being_written(&self) -> usize {
        self.being_written().count()
    }

    fn being_written(&self) -> impl Iterator<Item = (&str, &str)> {
        let shown = |base: &str, path: &str| self.turn_leaving() && self.place_open(base) && self.viewed(path);
        self.saving.iter().filter(move |(base, path)| !shown(base, path) && !self.left_saves.iter().any(|l| l.unwritten() && l.at(base, path)))
    }

    /// One of them goes over a file, which has an original: not the editor's copy under a new name.
    pub(crate) fn save_over_a_file(&self) -> bool {
        self.being_written().any(|(base, path)| !self.saving.is_new(base, path))
    }

    /// "Close EyeCanSee" while one is prepared: nothing of it is written, and the picture still
    /// shown is not asked
    /// about again.
    pub(crate) fn drop_saves_prepared(&mut self) {
        if self.turn_leaving() {
            self.ending.quit_dropped_turn = self.after_save.as_ref().is_some_and(|l| l.of.turned(self.turn));
            self.drop_the_save();
        }
        // Left with nowhere to go (the last picture): still shown.
        self.ending.quit_dropped_turn |= self.left_saves.iter().any(|l| l.unwritten() && l.at(&self.base, &l.path) && self.viewed(&l.path) && l.of.turned(self.turn));
        // What comes of those still prepared is thrown away; of the others nothing more comes.
        for at in (0..self.left_saves.len()).rev() {
            match self.left_saves[at].state {
                State::Preparing => {
                    let l = &mut self.left_saves[at];
                    self.saving.end(&l.base, &l.path);
                    l.state = State::Dropped;
                }
                State::Ready(_) | State::TooLarge(_) => self.drop_left(at),
                State::Writing | State::Dropped => {}
            }
        }
    }
}
