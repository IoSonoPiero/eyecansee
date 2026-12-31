//! Save windows: confirmation in the viewer, Transform on the grid, and the message windows.

use eframe::egui;

use crate::actions::{Act, transform_items};
use crate::navigation::Go;
use crate::{App, BOLD, confirm, encode, source, transform};

pub(crate) mod left;
pub(crate) mod saving;
mod under_way;

/// What a "Save" on the grid left out or saved, for the message once every save is done: part
/// of `App` (moved out of `main.rs` on 2026-12-15, audit A.3).
#[derive(Default)]
pub(crate) struct GridSave {
    /// Names left out of a "Save" on the grid (animated…), shown once every save is done.
    pub(crate) skipped: Vec<String>,
    /// Names left out of a "Save" on the grid as too large for the memory, shown with `skipped`.
    pub(crate) skipped_large: Vec<String>,
    /// Files a "Save" on the grid could not read or write, each with its error, shown with `skipped`.
    pub(crate) not_turned: Vec<(String, source::Error)>,
    /// Images and videos saved by a transform on the grid (how many, how many videos), for the summary once every save is done.
    pub(crate) batch_saved: Option<(transform::Op, usize, usize)>,
    /// The files that transform still has to save, each with its place: only these count.
    pub(crate) batch: Vec<(String, String)>,
}

/// What was asked while the image in the viewer had flips or turns not saved: done once the
/// question is answered (`turn_leave_window`).
#[derive(Clone, Debug)]
pub(crate) enum After {
    Go(Go),
    Close,
    Up,
    Quit,
    /// A bookmark, by its place in the list (`App::open_bookmark`).
    Bookmark(usize),
    /// Open the folder of the summary at the end of a conversion (`batch_summary`), or an address
    /// typed or chosen (`App::open_source`).
    Open(String),
    /// An address from outside: another start of EyeCanSee, the file manager (`App::open_outside`).
    Outside(String),
    /// Another page of the same TIFF, from 0 (`App::go_to_page`).
    Page(usize),
    /// Extract pages… or Remove pages… on it (`pages_page.rs`).
    Pages(crate::pages_jobs::Op),
    /// Two drawings compared meanwhile, shown in the viewer (`App::show_compared`).
    Compared(Box<crate::cad_compare::Compared>),
    /// The slideshow, from a file or from the one shown (`App::start_show`).
    Slideshow(Option<String>),
}

/// The Save of the image `path` under way, from its file being prepared to written: chosen on
/// leaving it (`App::turn_leave_window`), `after` is done once the file is written; of Ctrl+S,
/// `None`. If it is not written, the image stays, with its changes.
pub(crate) struct Leaving {
    pub(crate) after: Option<After>,
    path: String,
    /// Where the question said that the original goes: there without asking again (SAL2).
    /// `Permanent`, never without asking: of Ctrl+S, which has asked nothing yet.
    told: source::Deletion,
    /// What of it is saved.
    of: left::Of,
    /// The file is being written, no more prepared.
    pub(crate) writing: bool,
}

/// Answers to "save the changes?" before leaving the image.
#[derive(Clone, Copy)]
enum Leave {
    Save,
    SaveAs,
    Discard,
}

impl App {
    /// The image in the viewer is drawn with flips or turns that no file has: what the status bar
    /// says is changed and Save writes. Not those already in the new file of a Save as… shown
    /// until the viewer goes to it (`turn_saved_as`).
    pub(crate) fn turn_changed(&self) -> bool {
        !self.turn.is_none() && self.turn_of_viewed() && !self.turn_saved_as.as_ref().is_some_and(|s| s.turn == self.turn && self.viewed(&s.original))
    }

    /// The image in the viewer has flips or turns not saved, and not being saved.
    pub(crate) fn turn_unsaved(&self) -> bool {
        self.turn_changed() && self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| !self.saving.has(&self.base, &f.path))
    }

    /// The image in the viewer is being saved, on leaving it or with Ctrl+S, and nothing is written
    /// yet: its file is still being prepared, or asked about.
    pub(crate) fn turn_leaving(&self) -> bool {
        self.after_save.as_ref().is_some_and(|l| !l.writing && (self.saving.has(&self.base, &l.path) || self.save_asked(&l.path)) && self.viewed(&l.path))
    }

    /// A question about the file prepared of `path` is open: "Save over the original", or the
    /// memory it needs.
    fn save_asked(&self, path: &str) -> bool {
        self.save_ready.as_ref().is_some_and(|r| r.0 == path) || self.save_big.as_ref().is_some_and(|b| b.0 == path)
    }

    /// Leaving the image would lose its changes: `after` waits and the question opens (`true`).
    /// Changes are never dropped without asking, as in Rotate and crop (asked by the user).
    pub(crate) fn hold_for_turn(&mut self, after: After) -> bool {
        // Being prepared, and turned again since: that save is of no use, asked again below.
        if self.turn_leaving() && self.after_save.as_ref().is_some_and(|l| !l.of.turned(self.turn)) {
            self.drop_the_save();
        }
        // The pages of the file are for once it is saved: the picture is not left.
        if self.turn_leaving() && matches!(after, After::Pages(_)) {
            log!("changes being saved: then {after:?}");
            self.after_save.iter_mut().for_each(|l| l.after = Some(after.clone()));
            return true;
        }
        // Being prepared, asked about or written: left at once, the save goes on by itself.
        if self.turn_leaving() || self.after_save.as_ref().is_some_and(|l| l.writing) {
            self.leave_the_save();
        }
        let hold = self.turn_unsaved();
        if hold {
            log!("changes not saved: asking before {after:?}");
            self.after_turn = Some(after);
        }
        hold
    }

    /// What was asked, now that the changes are saved or dropped.
    pub(crate) fn run_after(&mut self, ctx: &egui::Context, after: After) {
        // Quitting: the turn is left on screen, not taken back for the last frames.
        if matches!(after, After::Quit) {
            self.ending.quit_dropped_turn = true;
        } else {
            self.turn = Default::default();
        }
        match after {
            After::Go(to) => self.go(to),
            After::Close => self.close_viewer(),
            After::Up => self.go_up(),
            After::Quit => self.quit(ctx),
            After::Bookmark(i) => self.open_bookmark(ctx, i),
            After::Open(address) => self.open_source(ctx, &address),
            After::Outside(address) => self.open_outside(ctx, &address),
            After::Page(n) => self.turn_to_page(ctx, n),
            After::Pages(op) => self.open_pages(op, None),
            After::Compared(c) => self.show_compared(*c),
            After::Slideshow(path) => self.start_show(ctx, path),
        }
    }

    /// Save, Save as…, Don't save, or Cancel (stays on the image). It says where the original goes,
    /// so that Save saves, then does what was asked, with no other question (SAL2); `save_window`
    /// still asks when the original would be deleted for good, or the new file loses something.
    pub(crate) fn turn_leave_window(&mut self, ctx: &egui::Context) {
        let Some(after) = self.after_turn.clone() else { return };
        let Some(path) = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone()) else {
            self.after_turn = None;
            return;
        };
        let how = self.original_goes(&path).unwrap_or(source::Deletion::Permanent);
        let can_save = self.can_save();
        let text = self.leave_text(&path, how, can_save);
        let choices = vec![
            (self.i18n.t("rc-save"), can_save, Leave::Save),
            (self.i18n.t("menu-save-copy"), true, Leave::SaveAs),
            (self.i18n.t("rc-discard"), true, Leave::Discard),
        ];
        // A video turned: Save as… would save its frame (#16), not the video.
        let choices: Vec<_> = choices.into_iter().filter(|c| !(self.viewing_video() && matches!(c.2, Leave::SaveAs))).collect();
        // Esc: back to the image; Enter does nothing here (no choice is safe to guess).
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "turn-leave").filter(|yes| !yes).map(|_| None);
        let Some(answer) = confirm::choose(ctx, "turn-leave", confirm::Ask::warning(self.i18n.t("leave-title"), text), choices, self.i18n.t("delete-no"), keys, 0) else { return };
        self.after_turn = None;
        match answer {
            Some(Leave::Save) => {
                self.after_save = Some(self.leaving(after, path, how));
                self.prepare_save();
            }
            Some(Leave::SaveAs) => self.act = Some(Act::Convert(None)),
            Some(Leave::Discard) => self.run_after(ctx, after),
            None => {}
        }
    }

    /// The question of `turn_leave_window`: with where the original goes (`how`) and the page saved
    /// of a TIFF, unless it is deleted for good or the image cannot be saved over (`can_save`).
    fn leave_text(&self, path: &str, how: source::Deletion, can_save: bool) -> String {
        let id = match how {
            source::Deletion::SystemTrash if can_save => "rc-leave-trash",
            source::Deletion::TrashFolder if can_save => "rc-leave-folder",
            _ => "rc-leave",
        };
        let text = self.i18n.t_args(id, &[("name", &md(source::name(path)))]);
        if id == "rc-leave" { text } else { text + &self.only_this_page(path) }
    }

    /// Where a save over `path` sends the original.
    fn original_goes(&self, path: &str) -> Option<source::Deletion> {
        Some(self.loader.as_ref()?.deletion(path, self.settings.local_permanent, self.settings.remote_delete, crate::recycle_bin::Check::Keep))
    }

    /// Confirmation of a transform on images of the grid: they are overwritten (originals where a
    /// deletion sends them), lossy formats may lose a little quality, the others are left out.
    /// Once saved, their thumbnails are made again.
    pub(crate) fn batch_turn_window(&mut self, ctx: &egui::Context) {
        let Some((paths, op)) = self.batch_turn.clone() else { return };
        // Asked before an encryption that destroys the originals started (FFmpeg, or the files, looked at).
        if self.told_waits(ctx, &Act::Transform(op, None)) {
            self.batch_turn = None;
            return;
        }
        let Some(loader) = &self.loader else { return };
        // Images still being saved stay out: they would be turned twice.
        let (busy, paths): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| self.saving.holds(&self.base, p));
        // One folder: the reason, if any, is the same for all.
        let refused = paths.first().and_then(|p| loader.no_overwrite(p));
        let (ok, skipped): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| refused.is_none() && self.may_turn(p, op));
        if ok.is_empty() {
            self.batch_turn_none(ctx, (&skipped, &busy), refused, op);
            return;
        }
        let how = ok.first().map_or(source::Deletion::Permanent, |p| loader.deletion(p, self.settings.local_permanent, self.settings.remote_delete, crate::recycle_bin::Check::Keep));
        let label = self.op_label(op);
        let n = ok.len().to_string();
        let where_id = match how {
            source::Deletion::SystemTrash => "batch-originals-trash",
            source::Deletion::TrashFolder => "batch-originals-folder",
            source::Deletion::Permanent => "batch-originals-permanent",
        };
        // Videos are named as videos: "1 image will be changed" on a video (Piero, 2026-11-18).
        let videos = ok.iter().filter(|p| crate::decode::is_video(p)).count();
        let what = saved_what(ok.len(), videos);
        let mut text = format!("{}\n\n{}", self.i18n.t_args("batch-turn-confirm", &[("n", &n), ("what", what)]), self.i18n.t(where_id));
        if ok.iter().any(|p| matches!(encode::Format::of_file(self.real_name(p)), Some(encode::Format::Jpeg | encode::Format::Webp | encode::Format::Avif | encode::Format::Gif))) {
            text = format!("{text}\n\n{}", self.i18n.t("batch-lossy"));
        }
        if ok.iter().any(|p| crate::psd::is_psd(self.real_name(p))) {
            text = format!("{text}\n\n{}", self.i18n.t("batch-psd-flatten"));
        }
        // What is skipped among pictures: said only when there are pictures.
        if ok.len() > videos {
            text = format!("{text}\n\n{}", self.i18n.t("batch-animated"));
        }
        // From the grid no page is shown: all of them.
        if ok.iter().any(|p| encode::Format::of_file(self.real_name(p)) == Some(encode::Format::Tiff)) {
            text = format!("{text}\n\n{}", self.i18n.t("batch-pages"));
        }
        if videos > 0 {
            text = format!("{text}\n\n{}", self.i18n.t("batch-turn-videos"));
        }
        if let Some(id) = refused {
            text = format!("{text}\n\n{}", self.i18n.t(id));
        } else if !skipped.is_empty() {
            text = format!("{text}\n\n{}", self.i18n.t_args("batch-skipped", &[("n", &skipped.len().to_string())]));
        }
        let (yes, no) = (self.i18n.t("save-yes"), self.i18n.t("delete-no"));
        // Only Esc (as `answer`): Enter does not overwrite many images.
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "batch-turn").and_then(|yes| (!yes).then_some(false));
        match confirm::yes_no(ctx, "batch-turn", confirm::Ask::warning(label.clone(), text), yes, !ok.is_empty(), no, keys, true) {
            Some(true) => {
                log!("transform {op:?} on {} images, {how:?}", ok.len());
                ok.iter().for_each(|p| self.saving.begin(&self.base, p.clone()));
                ok.iter().for_each(|p| self.note_original(&self.base, p));
                self.grid_save.batch.extend(ok.iter().map(|p| (self.base.clone(), p.clone())));
                loader.replace(ok, transform::Turn::default().then(op), how);
                self.grid_save.batch_saved.get_or_insert((op, 0, 0));
                self.batch_turn = None;
            }
            Some(false) => self.batch_turn = None,
            None => {}
        }
    }

    /// The name of a transform as its menu item says it: the title of its windows.
    fn op_label(&self, op: transform::Op) -> String {
        self.i18n.t(op_id(op))
    }

    /// Not one of the images can be saved over itself: say why instead of "up to 0 images will be
    /// overwritten", and for a single image offer "Save as…", already turned. None `skipped`: they
    /// are all `busy`, still being saved, which is the reason (R25: it said that "these 0 images"
    /// had a format that cannot be written).
    fn batch_turn_none(&mut self, ctx: &egui::Context, (skipped, busy): (&[String], &[String]), refused: Option<&str>, op: transform::Op) {
        let single = (skipped.len() == 1).then(|| skipped[0].clone());
        let mut text = if let Some(id) = refused {
            self.i18n.t(id)
        } else if skipped.is_empty() {
            let name = busy.first().map_or(String::new(), |p| md(source::name(p)));
            self.i18n.t_args("batch-busy", &[("n", &busy.len().to_string()), ("name", &name)])
        } else if let Some(p) = &single {
            self.i18n.t_args("save-format", &[("name", &md(source::name(p)))])
        } else {
            self.i18n.t_args("batch-none", &[("n", &skipped.len().to_string())])
        };
        if single.is_some() {
            text = format!("{text}\n\n{}", self.i18n.t("batch-save-as-hint"));
        }
        let choices = single.iter().map(|p| (self.i18n.t("menu-save-copy"), true, p.clone())).collect();
        // Enter: Save as… (when there is one); Esc: cancel.
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "batch-turn").map(|yes| if yes { single.clone() } else { None });
        match confirm::choose(ctx, "batch-turn", confirm::Ask::question(self.op_label(op), text), choices, self.i18n.t("delete-no"), keys, 0) {
            Some(Some(path)) => {
                self.batch_turn = None;
                self.open_convert(Some(path));
                if let Some(w) = &mut self.convert {
                    w.options.turn = transform::Turn::default().then(op);
                }
            }
            Some(None) => self.batch_turn = None,
            None => {}
        }
    }

    /// "Save" overwrites only what changed and what can be written back in its own format, where
    /// renaming is possible, not in a trash, and not while that image is being saved already. What is inside the
    /// file (animated…) is looked at by `Loader::prepare`.
    pub(crate) fn can_save(&self) -> bool {
        let Some(current) = self.viewing else { return false };
        self.turn_changed()
            && self.save_ready.is_none()
            && self.files().get(current).is_some_and(|f| {
                self.loader.as_ref().is_some_and(|l| l.can_overwrite(&f.path))
                    && self.can_change(&f.path)
                    && !self.saving.holds(&self.base, &f.path)
                    && (encode::saves_back(self.real_name(&f.path)) || crate::video_turn::turned_by(&f.path, transform::Op::Cw))
                    && !source::in_trash(&f.path)
            })
    }

    /// Is `path` the image open in the viewer?
    pub(crate) fn viewed(&self, path: &str) -> bool {
        self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| f.path == path)
    }

    /// Ctrl+S: the image is turned in the background, then the confirmation opens (`Msg::Prepared`).
    pub(crate) fn ask_save(&mut self) {
        self.forget_leaving();
        self.prepare_save();
    }

    /// A Save on leaving that came to nothing, neither prepared nor written: its question is not
    /// the one of the next Save.
    fn forget_leaving(&mut self) {
        if !self.turn_leaving() {
            self.after_save.take_if(|l| !l.writing);
        }
    }

    /// What was prepared of `path`, its turn and page `of`, is no more what the viewer shows: the
    /// Save on leaving it that asked for it is dropped, not one asked for since.
    pub(crate) fn leaving_gone(&mut self, path: &str, of: (transform::Turn, usize)) {
        self.after_save.take_if(|l| !l.writing && l.path == path && l.of.is(of));
    }

    /// `ask_save`, also for the Save chosen on leaving the image (`after_save`).
    pub(crate) fn prepare_save(&mut self) {
        if let Some(why) = self.waits(&Act::Save) {
            self.forget_leaving();
            self.tell_notice(Notice { warning: true, ..Notice::new(self.i18n.t("save-not-possible"), why) });
            return;
        }
        if !self.can_save() {
            self.forget_leaving();
            // Being saved already: that is why, whatever else it is.
            let shown = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone());
            if let Some(path) = shown.filter(|p| self.turn_changed() && self.save_ready.is_none() && self.saving.holds(&self.base, p)) {
                self.tell_being_saved(&path);
                return;
            }
            // Changed but not saveable over itself: say why and offer "Save as…".
            let text = if !self.turn_changed() || self.save_ready.is_some() {
                None
            } else if let Some(id) = self.viewing.and_then(|i| self.files().get(i)).and_then(|f| self.loader.as_ref()?.no_overwrite(&f.path)) {
                Some(self.i18n.t(id))
            } else {
                self.viewing
                    .and_then(|i| self.files().get(i))
                    .filter(|f| !encode::saves_back(self.real_name(&f.path)))
                    .map(|f| self.i18n.t_args("save-format", &[("name", &md(source::name(&f.path)))]))
            };
            if let Some(text) = text {
                // Not on a video, whose Save as… saves its frame (#16).
                let save_as = (!self.viewing_video()).then_some(Act::Convert(None));
                self.tell_notice(Notice { save_as, warning: true, ..Notice::new(self.i18n.t("save-not-possible"), text) });
            }
            return;
        }
        let Some(path) = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone()) else { return };
        // A turned video is saved by FFmpeg: without one, offered first (#169).
        if crate::decode::is_video(&path) && self.ffmpeg_missing(crate::ffmpeg_ask::Then::Save) {
            return;
        }
        // Ctrl+S: left before its question, the save goes on as the one chosen on leaving.
        if self.after_save.is_none() {
            self.after_save = Some(self.leaving(None, path.clone(), source::Deletion::Permanent));
        }
        let Some(loader) = &self.loader else { return };
        log!("prepare {path:?} {:?}", self.turn);
        loader.prepare(path.clone(), self.turn, self.page_on_screen(&path), self.pages_seen(&path), false);
        self.saving.begin(&self.base, path.clone());
        self.preparing = Some(path);
    }

    /// Overwrite? The original goes where a deletion would send it (the trash, usually). What is
    /// written is the file prepared for this image and turn; if either changed, it is dropped.
    /// Not asked when the question on leaving the image said it all (`Leaving::told`).
    pub(crate) fn save_window(&mut self, ctx: &egui::Context) {
        let Some((path, turn, made)) = self.save_ready.clone() else { return };
        if !self.viewed(&path) || turn != self.turn {
            (self.save_ready, self.after_save) = (None, None);
            return;
        }
        // The same question about a picture left comes first.
        if self.left_asking() {
            return;
        }
        let Some(how) = self.original_goes(&path) else { return };
        // Looked at again: the trash may have gone, or the Options changed, since the question.
        let told = how != source::Deletion::Permanent && !made.lossy && self.after_save.as_ref().is_some_and(|l| l.path == path && l.told == how);
        let answer = if told { Some(true) } else { self.save_question(ctx, &path, how, (made.lossy, &self.only_this_page(&path))) };
        let Some(loader) = &self.loader else { return };
        match answer {
            Some(true) => {
                log!("save {path:?} {turn:?} {how:?}");
                let video = made.data.is_empty();
                self.note_original(&self.base, &path);
                loader.write_prepared(path.clone(), turn, made, how);
                if !video {
                    // Drawn as it is now until the file written is read (RF).
                    self.held = crate::held::shown(&self.full, self.viewing, &path, turn);
                }
                // Saved on the way out of the image: what was asked once it is written.
                self.after_save.iter_mut().filter(|l| l.path == path).for_each(|l| l.writing = true);
                self.saving.begin(&self.base, path);
                self.save_ready = None;
            }
            Some(false) => {
                (self.save_ready, self.after_save) = (None, None);
                self.save_not_made();
            }
            None => {}
        }
    }

    /// The confirmation of `save_window`, and its answer. `page`: which page changes (`only_this_page`).
    fn save_question(&mut self, ctx: &egui::Context, path: &str, how: source::Deletion, (lossy, page): (bool, &str)) -> Option<bool> {
        let text = format!("{}{page}", self.save_confirm_text(path, how, lossy));
        let (yes, no) = (self.i18n.t("save-yes"), self.i18n.t("delete-no"));
        // Enter and Esc arrive as `answer` (`raw_input_hook`).
        let answer = crate::confirm::answer(ctx, &mut self.key_answer, "save");
        let safe = how == source::Deletion::Permanent;
        // The triangle when the original is deleted for good (FD).
        let ask = confirm::Ask::signed(safe, self.i18n.t("save-title"), text);
        confirm::yes_no(ctx, "save", ask, yes, true, no, answer, safe)
    }

    /// The save over `path` ended: chosen on leaving the image, now what was asked; not written
    /// (`ok`), the image stays.
    pub(crate) fn leave_saved(&mut self, ctx: &egui::Context, path: &str, ok: bool) {
        let Some(l) = self.after_save.take_if(|l| l.writing && l.path == path) else { return };
        if ok
            && self.viewed(path)
            && let Some(after) = l.after
        {
            self.run_after(ctx, after);
        }
    }

    /// Overwrite `path`? Where the original goes, and whether the new file lost quality.
    pub(crate) fn save_confirm_text(&self, path: &str, how: source::Deletion, lossy: bool) -> String {
        let id = match how {
            source::Deletion::SystemTrash => "save-confirm-trash",
            source::Deletion::TrashFolder => "save-confirm-folder",
            source::Deletion::Permanent => "save-confirm-permanent",
        };
        let text = self.i18n.t_args(id, &[("name", &md(source::name(path)))]);
        // A PSD is "lossy" when it had layers, text or effects: it is flattened.
        let warning = if crate::psd::is_psd(self.real_name(path)) { "save-psd-flatten" } else { "save-lossy" };
        if lossy { format!("{text}\n\n{}", self.i18n.t(warning)) } else { text }
    }

    /// A message that needs reading (Markdown: names in bold, lists), with "Save as…" for the
    /// open image when it helps.
    pub(crate) fn notice_window(&mut self, ctx: &egui::Context) {
        let Some(Notice { title, mut text, save_as, warning, copy: mut whole, open, ended, .. }) = self.notice.clone() else { return };
        let (copy, close_label) = (self.i18n.t("menu-save-copy"), self.i18n.t("notice-close"));
        let (open_label, covered_hint, covered) = (self.i18n.t("summary-open-folder"), self.i18n.t("summary-open-covered"), self.folder_covered());
        let mut go = None;
        if save_as.is_some() {
            let hint = self.i18n.t("save-as-hint");
            text = format!("{text}\n\n{hint}");
            whole = whole.map(|w| format!("{w}\n\n{}", plain(&hint)));
        }
        // Enter and Esc arrive as `answer` (`raw_input_hook`).
        let id = "notice";
        let mut close = crate::confirm::answer(ctx, &mut self.key_answer, id) == Some(false);
        if close {
            log!("notice: closed with Esc");
        }
        let stalled = self.stall_notice.as_ref() == Some(&text);
        let (why, url) = (self.i18n.t("phone-stalled-why"), self.i18n.t("phone-stalled-url"));
        let tip = self.i18n.t("notice-copy");
        message_signed(ctx, id, (Head { title: &title, warning }.sign(), &title, ended), &text, whole.as_deref(), &tip, |ui| {
            // A stalled phone (`phone_stall`): our page on why, in the app's language.
            if stalled {
                crate::confirm::join(id, &ui.hyperlink_to(why, url));
            }
            {
                // Close highlighted; Save as… before it when it helps (#311); Open the folder
                // after it, as at the end of Convert (#356).
                let mut labels = Vec::new();
                if save_as.is_some() {
                    labels.push((copy, true));
                }
                labels.push((close_label, true));
                let at = labels.len() - 1;
                if open.is_some() {
                    labels.push((open_label, !covered));
                }
                let mut hints = vec![None; at + 1];
                hints.push(Some(covered_hint));
                if let Some(i) = crate::ask_look::buttons(ui, id, &labels, at, &hints) {
                    if i < at
                        && let Some(a) = &save_as
                    {
                        self.act = Some(a.clone());
                    }
                    if i > at {
                        go = open.clone();
                    }
                    log!("notice: closed by its buttons");
                    close = true;
                }
            }
        });
        if let Some(address) = go {
            log!("notice: Open the folder {:?}", crate::address::without_password(&address));
            self.open_folder_after_batch(ctx, address);
        }
        if close {
            self.notice = None;
            self.next_waiting();
        }
    }

    /// The message titled with the Fluent id `title` that says (`text`) where an image went, `path`:
    /// its name and its folder's, the whole path in Copy (Piero, 23/12).
    pub(crate) fn tell_saved_as(&mut self, title: &str, text: &str, path: &str) {
        let (read, slash) = (crate::navigation::as_text(path), ['/', '\\']);
        let name = read.rfind(slash).map_or(&*read, |i| &read[i..]);
        let short = path.rfind(slash).map_or_else(|| path.to_string(), |i| format!("{}{name}", self.folder_called(&path[..=i]).trim_end_matches(slash)));
        let [text, whole] = [short.as_str(), &read].map(|path| self.i18n.t_args(text, &[("path", &md(path))]));
        self.tell_notice(crate::notice_list::told(&self.i18n, self.i18n.t(title), [&text, &whole], Vec::new()));
    }

    /// A message window titled with the Fluent id `title`; behind the message open, if any
    /// (audit 27/11 A.3: it took its place).
    pub(crate) fn tell(&mut self, title: &str, text: String) {
        self.tell_notice(Notice::new(self.i18n.t(title), text));
    }
}

/// What the grid's flip or turn saved, for the message at the end (`$what` of "batch-done"):
/// `n` files, `videos` of them videos (#125).
pub(crate) fn saved_what(n: usize, videos: usize) -> &'static str {
    match videos {
        0 => "images",
        v if v == n => "videos",
        _ => "mixed",
    }
}

/// The Fluent id of a transform's menu item; also the key of its variants in "batch-done".
pub(crate) fn op_id(op: transform::Op) -> &'static str {
    transform_items().into_iter().find(|(o, ..)| *o == op).map_or("", |(_, l, _)| l)
}

/// A message to read (`App::notice`): what it is about, what happened, and "Save as…" for the
/// open image when that helps. A box with only "Images saved: 2." left the user wondering what
/// had happened (2026-11-10): every message has its title.
#[derive(Clone)]
pub(crate) struct Notice {
    pub(crate) title: String,
    pub(crate) text: String,
    pub(crate) save_as: Option<Act>,
    /// A warning to take in: the yellow triangle over the title (`theme::warning_icon`).
    pub(crate) warning: bool,
    /// What Copy takes when it is more than the text shows (every name of a list cut short,
    /// `notice_list`); `None`: the text.
    pub(crate) copy: Option<String>,
    /// The page of the guide that says more, when the message names it ("More in the guide
    /// (F1)."): F1 opens it while the message is up (`help_spot`). `None`: the page of what is
    /// under the message.
    pub(crate) help: Option<&'static str>,
    /// The end of a job in a corner box (a copy): another job's part joins it (#328).
    pub(crate) job: bool,
    /// A folder Open the folder opens, after Close (#356: the end of a copy into a folder that is
    /// not the one open).
    pub(crate) open: Option<String>,
    /// How a work ended (`notice_list::told`, a copy): drawn as `ended_text`, its first sentence
    /// as the others.
    pub(crate) ended: bool,
    /// What a report of more jobs says over the text, and over what Copy takes; not in the window
    /// alone (a move cancelled, `App::tell_transfer`).
    pub(crate) counted: Option<[String; 2]>,
}

impl Notice {
    pub(crate) fn new(title: String, text: String) -> Self {
        Notice { title, text, save_as: None, warning: false, copy: None, help: None, job: false, open: None, ended: false, counted: None }
    }
}

/// The top of a message window drawn by hand (the tip at startup, the phone's copy): its title at
/// the left, in bold, after the warning triangle when `warning` (FD).
#[derive(Clone, Copy)]
pub(crate) struct Head<'a> {
    pub(crate) title: &'a str,
    pub(crate) warning: bool,
}

impl<'a> Head<'a> {
    pub(crate) fn new(title: &'a str) -> Self {
        Head { title, warning: false }
    }

    /// Its sign at the left of the window (`ask_look`): the triangle on a warning, none otherwise.
    pub(crate) fn sign(self) -> Option<crate::ask_look::Sign> {
        self.warning.then_some(crate::ask_look::Sign::Warning)
    }

    pub(crate) fn show(self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(sign) = self.sign() {
                crate::ask_look::draw_sign(ui, sign);
                ui.add_space(8.0);
            }
            crate::ask_look::heading(ui, self.title);
        });
        ui.add_space(6.0);
    }
}

/// A message window, as all of them look (issue #11; FD, 5/12: as the windows that ask,
/// `ask_look`): modal at the one width, the triangle at the left on a warning, the title, the text
/// (`notice_text`; its first paragraph in bold when an explanation follows, `message_lead`), then
/// what `below` adds (its buttons, `ask_look::row`). A text too long for the screen scrolls, between
/// the title and the buttons, which stay (`ask_look::told`). At the left of the last row of buttons, a
/// small Copy: the text without its Markdown (it could not be copied, Piero 20/11).
/// `tip`: Copy's tooltip ("notice-copy").
pub(crate) fn message(ctx: &egui::Context, id: &str, head: Head, text: &str, tip: &str, below: impl FnOnce(&mut egui::Ui)) {
    message_signed(ctx, id, (head.sign(), head.title, false), text, None, tip, below);
}

/// `message` with any sign (`None`: no sign), the question mark of a message that offers
/// something (FFmpeg to download); Copy takes `whole` instead of the text, when it is given (a list
/// cut short); `ended`: how a work ended (`Notice::ended`).
pub(crate) fn message_signed(ctx: &egui::Context, id: &str, (sign, title, ended): (Option<crate::ask_look::Sign>, &str, bool), text: &str, whole: Option<&str>, tip: &str, below: impl FnOnce(&mut egui::Ui)) {
    crate::ask_look::modal(ctx, id, |ui| {
        crate::ask_look::told(ui, sign, title, text, 1.0, &mut |ui| if ended { ended_text(ui, text) } else { crate::ask_look::words(ui, text, crate::ask_look::message_lead(text), true) });
        below(ui);
        copy_button(ui, id, tip, || whole.map_or_else(|| plain(text), str::to_string));
    });
}

/// The small Copy at the left of the last row of a message window's buttons (they are at the
/// right): puts `text()` on the clipboard. Tab reaches it after the buttons of the window `id`
/// (#311, Piero 24/11): from the last one it goes round to it.
pub(crate) fn copy_button(ui: &mut egui::Ui, id: &str, tip: &str, text: impl FnOnce() -> String) {
    let r = ui.min_rect();
    let top = r.bottom() - (crate::ask_look::ROW + 22.0) / 2.0;
    let at = egui::Rect::from_min_size(egui::pos2(r.left(), top), egui::vec2(22.0, 22.0));
    let copy = ui.put(at, crate::icons::small(ui, crate::icons::Line::Copy)).on_hover_text(tip);
    crate::confirm::join(id, &copy);
    if copy.clicked() {
        ui.ctx().copy_text(text());
    }
}

/// A message's text as it reads, without the Markdown of `notice_text`: for the clipboard.
pub(crate) fn plain(text: &str) -> String {
    let lines = text.lines().map(|l| spans(l).into_iter().map(|(run, _)| run).collect::<String>());
    lines.collect::<Vec<_>>().join("\n")
}

/// Text of a message window: paragraphs apart, `**bold**`, lines starting with "- " as a list,
/// `\` before a punctuation mark to keep it as it is (`md`). Every item of every list has its
/// bullet and its text at the same place, and the lines of an item that wraps stay under its
/// first, right of the bullet (Piero, 21/11: two lists in a window did not look alike).
pub(crate) fn notice_text(ui: &mut egui::Ui, text: &str) {
    paragraphs(ui, text, 6.0, false);
}

/// `notice_text` of how a work ended (Piero, 23/12): an empty line between its parts (half a line
/// did not show), and in bold only the lines all in bold, what was not done: the names and the
/// folders in a sentence are as the rest of it.
pub(crate) fn ended_text(ui: &mut egui::Ui, text: &str) {
    paragraphs(ui, text, empty_line(ui), true);
}

/// `text` (Markdown) with its first line in bold, all of it: what went wrong, for `ended_text`.
pub(crate) fn headed(text: &str) -> String {
    let (first, rest) = text.split_once('\n').map_or((text, None), |(first, rest)| (first, Some(rest)));
    let first = format!("**{}**", md(&plain(first)));
    rest.map_or_else(|| first.clone(), |rest| format!("{first}\n{rest}"))
}

/// What an empty line takes in `ended_text`.
pub(crate) fn empty_line(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y
}

/// The paragraphs of `text`, `gap` more than the lines apart; `heads`: in bold only a line all in
/// bold.
pub(crate) fn paragraphs(ui: &mut egui::Ui, text: &str, gap: f32, heads: bool) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let bold = egui::FontId::new(font.size, egui::FontFamily::Name(BOLD.into()));
    let mono = egui::FontId::monospace(font.size + 1.0);
    let (color, code_bg) = (ui.visuals().text_color(), ui.visuals().code.bg_color);
    let strong_color = ui.visuals().strong_text_color();
    let format = |look: Look| match look {
        Look::Plain => egui::TextFormat::simple(font.clone(), color),
        Look::Bold => egui::TextFormat::simple(bold.clone(), color),
        // What is to be compared (a server's fingerprint): apart, on a field of its own (issue #11).
        Look::Code => egui::TextFormat { font_id: mono.clone(), color: strong_color, background: code_bg, ..Default::default() },
    };
    for (i, paragraph) in text.split("\n\n").enumerate() {
        if i > 0 {
            ui.add_space(gap);
        }
        for line in paragraph.lines() {
            let mut job = egui::text::LayoutJob::default();
            let item = line.strip_prefix("- ");
            let runs = spans(item.unwrap_or(line));
            let head = item.is_none() && runs.len() == 1;
            for (run, look) in runs {
                job.append(&run, 0.0, format(if heads && !head && look == Look::Bold { Look::Plain } else { look }));
            }
            if item.is_none() {
                ui.add(egui::Label::new(job).wrap());
                continue;
            }
            // A row no taller than its text: the lines of a list as close as those of a paragraph.
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(8.0);
                ui.add(egui::Label::new(egui::text::LayoutJob::single_section("•".into(), format(Look::Plain))));
                ui.add_space(8.0);
                ui.add(egui::Label::new(job).wrap());
            });
        }
    }
}

/// `text` with its `**bold**` in the bold font, for a label or a hint of its own.
pub(crate) fn rich(ui: &egui::Ui, text: &str) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    for (run, look) in spans(text) {
        let family = if look == Look::Bold { egui::FontFamily::Name(BOLD.into()) } else { font.family.clone() };
        job.append(&run, 0.0, egui::TextFormat::simple(egui::FontId::new(font.size, family), ui.visuals().text_color()));
    }
    job
}

/// How a run of a message is shown.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    Plain,
    Bold,
    /// Between backquotes: to be compared, letter by letter.
    Code,
}

/// The runs of a line of a message: `**bold**`, `` `code` ``, `\` before a punctuation mark to
/// keep it as it is.
fn spans(line: &str) -> Vec<(String, Look)> {
    let (mut out, mut run, mut look, mut chars) = (Vec::new(), String::new(), Look::Plain, line.chars().peekable());
    let flush = |out: &mut Vec<(String, Look)>, run: &mut String, look: Look| {
        if !run.is_empty() {
            out.push((std::mem::take(run), look));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' if look != Look::Code && chars.peek().is_some_and(|n| n.is_ascii_punctuation()) => run.extend(chars.next()),
            '*' if look != Look::Code && chars.peek() == Some(&'*') => {
                chars.next();
                flush(&mut out, &mut run, look);
                look = if look == Look::Bold { Look::Plain } else { Look::Bold };
            }
            '`' => {
                flush(&mut out, &mut run, look);
                look = if look == Look::Code { Look::Plain } else { Look::Code };
            }
            c => run.push(c),
        }
    }
    flush(&mut out, &mut run, look);
    out
}

/// `s` shown as it is in Markdown: every ASCII punctuation mark escaped (a name with `*` or `_`).
pub(crate) fn md(s: &str) -> String {
    s.chars().flat_map(|c| c.is_ascii_punctuation().then_some('\\').into_iter().chain([c])).collect()
}

#[cfg(test)]
mod closing_alone_tests;
#[cfg(test)]
pub(crate) mod closing_tests;
#[cfg(test)]
mod ctrl_s_tests;
#[cfg(test)]
mod leave_tests;
#[cfg(test)]
mod left_tests;
#[cfg(test)]
mod two_places_tests;
#[cfg(test)]
mod under_way_tests;
#[cfg(test)]
mod window_gone_tests;

#[cfg(test)]
pub(crate) mod tests {
    /// The message at the end says what was turned (#125): pictures, videos or both, in every
    /// language and number.
    #[test]
    fn rotated_videos_said_as_videos() {
        assert_eq!((super::saved_what(2, 0), super::saved_what(1, 1), super::saved_what(3, 1)), ("images", "videos", "mixed"));
        let say = |lang: &str, n: usize, videos: usize, op: &str| {
            let args = [("n", n.to_string()), ("op", op.to_string()), ("what", super::saved_what(n, videos).to_string())];
            let i18n = crate::i18n::I18n::new(lang);
            let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
            (i18n.t_args("batch-done-title", &args), i18n.t_args("batch-done", &args))
        };
        assert_eq!(say("en", 1, 1, "tf-rotate-cw"), ("Video rotated".into(), "1 video was rotated 90° clockwise and saved over its original.".into()));
        assert_eq!(say("en", 2, 2, "tf-rotate-180").1, "2 videos were rotated 180° and saved over their originals.");
        assert_eq!(say("en", 3, 1, "tf-rotate-ccw"), ("Images and videos rotated".into(), "3 files (images and videos) were rotated 90° anticlockwise and saved over their originals.".into()));
        assert_eq!(say("en", 1, 0, "tf-flip-h"), ("Image flipped".into(), "1 image was flipped horizontally and saved over its original.".into()));
        assert_eq!(say("it", 1, 1, "tf-rotate-cw"), ("Video ruotato".into(), "1 video è stato ruotato di 90° in senso orario e salvato sopra l'originale.".into()));
        assert_eq!(say("it", 2, 2, "tf-rotate-cw").1, "2 video sono stati ruotati di 90° in senso orario e salvati sopra gli originali.");
        assert_eq!(say("it", 3, 1, "tf-rotate-cw").0, "Immagini e video ruotati");
        assert_eq!(say("it", 0, 0, "tf-rotate-cw").1, "Nessun file è stato salvato.");
        assert_eq!(say("en", 0, 0, "tf-rotate-cw").1, "No file was saved.");
        // FINOP: the title too, whatever was asked ("Images rotated" stood over "No image was saved").
        // Files, not images: nothing says whether they were videos (Piero, 27/12).
        for op in ["tf-rotate-cw", "tf-flip-h", "tf-flip-v"] {
            assert_eq!((say("it", 0, 0, op).0.as_str(), say("en", 0, 0, op).0.as_str()), ("Nessun file salvato", "No file saved"), "{op}");
        }
    }

    /// R25 (as #376): a turn from the grid of images all still being saved said that none of
    /// "these 0 images" could be saved back, their format not writable. It says that their save is
    /// still in progress, naming the image when there is one, in both languages.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn turning_images_being_saved_says_so() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Key, Modifiers};
        if own_folder("save_dialogs::tests::turning_images_being_saved_says_so") {
            return;
        }
        let mut h = Harness::new(&folder("turn-busy", &["a.png", "b.png"]));
        h.until(|a| a.files().len() == 2, "both listed");
        h.keep_painted = true;
        let paths: Vec<String> = h.app.files().iter().map(|f| f.path.clone()).collect();
        paths.iter().for_each(|p| h.app.saving.begin(&h.app.base, p.clone()));
        for (lang, all, said) in [("en", true, "A save of these 2 files is still in progress."), ("it", true, "Il salvataggio di questi 2 file è ancora in corso."), ("en", false, "A save of a.png is still in progress."), ("it", false, "Un salvataggio di a.png è ancora in corso.")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.app.focus = crate::Focus::Grid;
            if all {
                h.app.select_all();
            } else {
                h.app.marked.clear();
                (h.app.cursor, h.app.selected) = (true, 0);
            }
            h.frame(Vec::new());
            h.key_with(Key::R, Modifiers::COMMAND);
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            assert!(h.app.batch_turn.is_some(), "{lang} {all}: no window for the turn");
            let text: String = h.painted.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n");
            assert!(text.contains(said), "{lang} {all}: not said that the save is in progress: {text}");
            h.key(Key::Escape);
            assert!(h.app.batch_turn.is_none(), "{lang} {all}: Esc did not close the window");
        }
        // Left open until the save ends, the window becomes the question of the turn.
        h.app.select_all();
        h.frame(Vec::new());
        h.key_with(Key::R, Modifiers::COMMAND);
        h.frame(Vec::new());
        h.app.saving.clear();
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let text: String = h.painted.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n");
        assert!(text.contains("Fino a 2 immagini verranno modificate e salvate sopra gli originali."), "the question of the turn not asked once saved: {text}");
    }

    /// Bold, code (a fingerprint, its stars and backslashes as they are) and escaped marks.
    #[test]
    fn message_runs() {
        use super::Look::*;
        let runs = super::spans(r"**First** key `SHA256:a*b\c` is \*ok\*");
        assert_eq!(runs, [("First".into(), Bold), (" key ".into(), Plain), (r"SHA256:a*b\c".into(), Code), (" is *ok*".into(), Plain)]);
    }

    /// The question before a turn in the grid names videos as videos ("1 image will be changed"
    /// on a video, Piero, 2026-11-18), in both languages.
    #[test]
    fn turn_question_names_videos() {
        for (lang, video, image, mixed) in [("en", "**1 video** will be rotated", "**1 image** will be changed", "images and videos"), ("it", "**1 video** verrà ruotato", "**1 immagine** verrà modificata", "immagini e video")] {
            let i18n = crate::i18n::I18n::detect(Some(lang));
            let text = |n: usize, videos: usize| i18n.t_args("batch-turn-confirm", &[("n", &n.to_string()), ("what", super::saved_what(n, videos))]);
            assert!(text(1, 1).starts_with(video), "{}", text(1, 1));
            assert!(text(1, 0).starts_with(image), "{}", text(1, 0));
            assert!(text(3, 1).contains(mixed), "{}", text(3, 1));
        }
    }

    #[test]
    fn markdown_escape() {
        assert_eq!(super::md("a_b*c.jpg"), r"a\_b\*c\.jpg");
        assert_eq!(super::md("foto è"), "foto è");
    }

    /// Where each line of text of `shapes` was drawn: its words, its left edge, and the left edge
    /// of each of its rows.
    pub(crate) fn drawn(shapes: &[eframe::egui::Shape], out: &mut Vec<(String, f32, Vec<f32>)>) {
        for s in shapes {
            match s {
                eframe::egui::Shape::Vec(v) => drawn(v, out),
                eframe::egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos.x, t.galley.rows.iter().map(|r| t.pos.x + r.rect().left()).collect())),
                _ => {}
            }
        }
    }

    /// A message with two lists drawn through egui with the app's fonts (Piero, 21/11: the two
    /// lists of a message were not indented alike): every bullet at the same place, every item's
    /// text at the same place right of it, also the rows of an item that wraps and "and N more";
    /// headings and sentences at the left edge, the heading in bold.
    #[test]
    fn lists_drawn_alike() {
        use eframe::egui;
        let long = "a-name-long-enough.gltf: with a reason that goes on and on until the line of the window ends and it has to wrap";
        let text = format!("In the folder\n\n**3 models not exported:**\n- {}\n- {}\n- and 1 more\n\n**1 model changed:**\nA sentence under it.\n- {}", super::md("b.glb"), super::md(long), super::md("c.gltf"));
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
        let mut lines = Vec::new();
        for _ in 0..3 {
            let mut out = ctx.run_ui(input.clone(), |ui| super::message(ui.ctx(), "t", super::Head { title: "Export finished", warning: true }, &text, "Copy", |_| {}));
            out.textures_delta.clear();
            lines.clear();
            drawn(&out.shapes.iter().map(|c| c.shape.clone()).collect::<Vec<_>>(), &mut lines);
        }
        let at = |words: &str| lines.iter().find(|(t, ..)| t == words).unwrap_or_else(|| panic!("{words:?} not drawn: {lines:?}")).clone();
        let bullets: Vec<f32> = lines.iter().filter(|(t, ..)| t == "•").map(|(_, x, _)| *x).collect();
        assert_eq!(bullets.len(), 4, "{lines:?}");
        assert!(bullets.iter().all(|x| *x == bullets[0]), "bullets not in line: {bullets:?}");
        let items = [at("b.glb"), at(long), at("and 1 more"), at("c.gltf")];
        assert!(items.iter().all(|(_, x, _)| *x == items[0].1 && *x > bullets[0] + 8.0), "items not in line: {items:?}");
        let rows = &items[1].2;
        assert!(rows.len() > 1 && rows.iter().all(|x| (*x - items[0].1).abs() < 0.5), "the rows of an item that wraps: {rows:?}");
        let (left, heading) = (at("In the folder").1, at("3 models not exported:").1);
        assert!(left < bullets[0] && heading == left && at("1 model changed:").1 == left && at("A sentence under it.").1 == left, "{lines:?}");
    }

    /// The end of a work drawn (Piero, 23/12: "non si leggevano bene"): an empty line between its
    /// parts, the same everywhere; in bold only what was not done, not the folder in a sentence nor
    /// a name in a list. A message that is not the end of a work keeps its names in bold, and has
    /// the empty line too.
    #[test]
    fn the_end_of_a_work_drawn() {
        use eframe::egui;
        let text = format!("3 files copied to **Trip**.\n\n5 MB in 2 s.\n\n**1 item not copied**\n- **{}**\n\nIts original stayed where it was.", super::md("trip/b.jpg"));
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::fonts());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))), ..Default::default() };
        /// The texts drawn, each with its top and whether it is all in bold.
        fn texts(shape: &egui::Shape, out: &mut Vec<(String, f32, bool)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos.y, t.galley.job.sections.iter().all(|s| s.format.font_id.family == egui::FontFamily::Name(crate::BOLD.into())))),
                _ => {}
            }
        }
        let draw = |ended: bool| {
            let mut drawn = Vec::new();
            for _ in 0..3 {
                let mut out = ctx.run_ui(input.clone(), |ui| super::message_signed(ui.ctx(), "t", (None, "Partly copied", ended), &text, None, "Copy", |_| {}));
                out.textures_delta.clear();
                drawn.clear();
                out.shapes.iter().for_each(|c| texts(&c.shape, &mut drawn));
            }
            drawn
        };
        let drawn = draw(true);
        let body = egui::TextStyle::Body.resolve(&ctx.global_style());
        let line = ctx.global_style().spacing.item_spacing.y + ctx.fonts_mut(|f| f.row_height(&body));
        let at = |words: &str| drawn.iter().find(|t| t.0 == words).unwrap_or_else(|| panic!("{words:?} not drawn: {drawn:?}")).clone();
        let words = ["3 files copied to Trip.", "5 MB in 2 s.", "1 item not copied", "trip/b.jpg", "Its original stayed where it was."];
        assert_eq!(words.map(|w| at(w).2), [false, false, true, false, false], "in bold: {drawn:?}");
        let tops = words.map(|w| at(w).1);
        let gaps = [tops[1] - tops[0], tops[2] - tops[1], tops[3] - tops[2], tops[4] - tops[3]];
        assert!((gaps[0] - 2.0 * line).abs() < 1.5 && (gaps[2] - line).abs() < 1.5 && [1, 3].iter().all(|i| (gaps[*i] - gaps[0]).abs() < 1.5), "not an empty line between the parts: {gaps:?}, a line {line}");
        let other = draw(false);
        assert!(other.iter().any(|t| t.0 == "trip/b.jpg" && t.2), "{other:?}");
    }

    /// Copy takes the text as it reads: no `**`, no `\` before a punctuation mark.
    #[test]
    fn plain_text() {
        assert_eq!(super::plain("**a.jpg** was not saved\\.\n- b"), "a.jpg was not saved.\n- b");
    }

    /// RF: a photo turned or flipped in the viewer, zoomed in, and saved over itself (Ctrl+S):
    /// frame by frame until the file written is read and drawn, the photo is never drawn as
    /// before its turn, nor "Loading" in its place; zoom and place stay.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_from_the_viewer_never_shows_the_turn_undone() {
        use crate::audit_family_1::{enter, never_undone, own_folder, turned_photo};
        use crate::transform::Op;
        if own_folder("save_dialogs::tests::save_from_the_viewer_never_shows_the_turn_undone") {
            return;
        }
        for (name, op) in [("save-over-cw", Op::Cw), ("save-over-flip", Op::FlipH), ("save-over-half", Op::Half)] {
            let (mut h, before, turned) = turned_photo(name, "a.png", op);
            // Zoomed in: the file written is seen as closely, at the same place.
            h.key(eframe::egui::Key::Plus);
            h.frame(Vec::new());
            let zoom = (h.app.zoom, h.app.pan);
            h.app.act = Some(crate::actions::Act::Save);
            h.until(|app| app.save_ready.is_some(), "the confirmation of Save");
            let path = h.app.save_ready.as_ref().map(|s| s.0.clone()).unwrap();
            // With the original deleted for good the window opens on Cancel (#311): Tab to Save first.
            if h.app.loader.as_ref().unwrap().deletion(&path, h.app.settings.local_permanent, h.app.settings.remote_delete, crate::recycle_bin::Check::Keep) == crate::source::Deletion::Permanent {
                h.key(eframe::egui::Key::Tab);
            }
            h.key(enter());
            let written = |app: &crate::App, drawn: &[crate::audit_family_1::Drawn]| app.saving.is_empty() && !app.turn_unsaved() && drawn.len() == 1 && drawn[0].0 != before.0;
            let empty = never_undone(&mut h, (before, turned), written, &format!("{op:?}"));
            let drawn = h.large_pictures();
            assert!(drawn.len() == 1 && drawn[0].1 == turned.1 && drawn[0].2 == [0, 0], "{op:?}: the file written not drawn as it is: {drawn:?}");
            assert_eq!(empty, 0, "{op:?}: \"Loading\" in place of the photo");
            assert_eq!((h.app.zoom, h.app.pan), zoom, "{op:?}: the zoom or the place in the picture changed");
        }
    }
}
