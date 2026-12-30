//! The editor: Save (a copy next to the original), Overwrite the original…, Save as… and the
//! questions before saving or closing. The file is made in the background (`edit::save`, from the
//! file read again for its format and metadata), shown in a confirmation with what it loses, then
//! sent through `kept`: on a phone or a server it is kept on the computer first, and stays there
//! with Try again, Save as… and Open the folder if sending fails. Moved from `rotate_page/save.rs`
//! on 2026-11-05.

use std::sync::Arc;

use eframe::egui;

use super::Window;
use super::pages::Page;
use super::work::{Done, Job};
use crate::actions::Act;
use crate::edit::save::{Depth, Plan};
use crate::encode::Original;
use crate::meta_strip::Keep;
use crate::kept::Send;
use crate::source::{self, Deletion};
use crate::settings::AfterSave;
use crate::replace::seen::Seen;
use crate::tiff_file::mark::{Mark, sha256};
use crate::{App, confirm};

/// Answers to "save the changes?" when closing.
#[derive(Clone, Copy)]
pub(super) enum Leave {
    Save,
    SaveAs,
    Discard,
}

/// A file the editor wrote (the copy, or the original overwritten) and the SHA-256 of what it
/// wrote: the next save writes over it only while it is still that file.
#[derive(Clone, Debug)]
pub(crate) struct Written {
    pub path: String,
    pub sha: [u8; 32],
    /// Which page of it is the one edited, of a TIFF.
    pub page: Option<Mark>,
}

impl Written {
    pub fn of(path: String, data: &[u8]) -> Written {
        Written { path, sha: sha256(data), page: None }
    }
}

/// The editor's saves of one kind (the copy, or over the original): the file written last
/// (`done`, what the next save goes over and what makes the button say Update copy), and the save
/// under way (`sending`), which takes its place only once sent (issue #86). One that failed stays
/// in `sending` without counting: Try again on a phone or a server can still send it.
#[derive(Default)]
pub(crate) struct Marks {
    pub(super) done: Option<Written>,
    sending: Option<Written>,
}

impl Marks {
    /// A save confirmed, to `path`: the file is not made yet.
    fn start(&mut self, path: String) {
        self.sending = Some(Written { path, sha: [0; 32], page: None });
    }

    /// The file of the save under way made: what it will be once sent.
    fn made(&mut self, mark: Written) {
        if self.sending.as_ref().is_some_and(|m| m.path == mark.path) {
            self.sending = Some(mark);
        }
    }

    /// The save of `path` ended (`ok`); `true` if it was this one. Only one that went well becomes
    /// the file written: a failure leaves the one before, or none.
    fn ended(&mut self, path: &str, ok: bool) -> bool {
        if !self.sending.as_ref().is_some_and(|m| m.path == path) {
            return false;
        }
        if ok {
            self.done = self.sending.take();
        }
        true
    }

    fn paths(&self) -> impl Iterator<Item = &str> {
        [&self.done, &self.sending].into_iter().flatten().map(|m| m.path.as_str())
    }
}

/// A save planned in the background: what it writes and loses (`Plan`), where it goes and how,
/// the original's bytes (kept for the next saves: they start from it, never from what was
/// written since), and what makes the file once confirmed (`make`).
pub struct Prepared {
    plan: Plan,
    doc: crate::edit::doc::Doc,
    original: Arc<Original>,
    word: String,
    taken: Vec<String>,
    pub(super) target: String,
    pub(super) send: Send,
    over: bool,
    /// The copy saved before is gone or was changed by another program: a new one is made.
    gone: bool,
    bytes: Arc<Vec<u8>>,
    /// What the file keeps of the original's metadata, chosen in the confirmation (#55).
    keep: Keep,
    /// The image has a cover box and the photo records where it was taken, in the file's format:
    /// with **All** the confirmation says so (#359).
    place: bool,
    /// The page of a TIFF of several that is edited: `bytes` and the file made have them all.
    part: Option<Page>,
    /// Where that page is in `bytes`; 0 for any other file.
    at: usize,
    /// The TIFF of several pages it goes over, as it was when this was planned: written over only
    /// while it is still that.
    seen: Option<[u8; 32]>,
    /// The file it goes over, asked again right before it is put away (`replace::seen`); `None`: a new
    /// one.
    pub(super) there: Option<Seen>,
    /// What the page edited is no more, as a Fluent id (`pages::becomes`).
    pub(super) becomes: Option<&'static str>,
}

impl Prepared {
    /// The same save planned again with the metadata kept as `keep` says, the target the same.
    pub(super) fn keeping(&self, keep: Keep, name: &str) -> Result<Prepared, source::Error> {
        let mut plan = planned((&self.doc, &self.original), (&self.bytes, self.part), (name, &self.word, &self.taken), keep)?;
        plan.name = self.plan.name.clone();
        let becomes = super::pages::becomes(&self.bytes, self.part, &plan);
        let (doc, original, word, taken, target, bytes) = (self.doc.clone(), self.original.clone(), self.word.clone(), self.taken.clone(), self.target.clone(), self.bytes.clone());
        Ok(Prepared { plan, doc, original, word, taken, target, send: self.send, over: self.over, gone: self.gone, bytes, keep, place: self.place, part: self.part, at: self.at, seen: self.seen, there: self.there.clone(), becomes })
    }

    /// The choice of the metadata is offered: the original has some, and the file's format holds it.
    fn offers_keep(&self) -> bool {
        self.original.has_meta() && self.plan.format.holds_meta()
    }
}

/// What the save writes of the file `bytes`: of the page `part` of a TIFF of several, or of its
/// picture.
fn planned((doc, original): (&crate::edit::doc::Doc, &Original), (bytes, part): (&[u8], Option<Page>), (name, word, taken): (&str, &str, &[String]), keep: Keep) -> Result<Plan, source::Error> {
    match part {
        Some(page) => page.plan((doc, original), bytes, (name, word, taken), keep),
        None => crate::edit::save::plan_keeping(doc, original, bytes, name, word, taken, keep),
    }
}

/// The save of `doc` on `original` (its file `path`, its bytes if already read): a copy (`over`
/// false) or over the original. A copy goes over the one written before (`written`) while it is
/// still that file, otherwise is a new one with the first free name; over the original, the first
/// time the original goes to a trash, the next times what was written before is replaced (while
/// it is still that), only the true original in the trash. `at`: the page of a TIFF of several that
/// `original` is, where it was in `bytes`, or in the file when it was opened (`pages::start`).
/// `opened`: what any other file was when the page read it; changed since, by anyone, it is not
/// overwritten (Piero, 24/12), nor is one changed since the last Overwrite.
pub(crate) async fn prepare(store: &crate::source::Store, (path, at): (&str, usize), (doc, original): (&crate::edit::doc::Doc, Arc<Original>), (bytes, opened): (Option<Arc<Vec<u8>>>, Option<Seen>), (word, over, written, keep): (String, bool, Option<Written>, Keep)) -> Result<Prepared, source::Error> {
    let several = original.mark.is_some_and(|m| m.several);
    let (still, there) = goes_over(store, path, (over, several), written.as_ref(), opened).await?;
    // The file as it is: at the first save, and to go over a TIFF others changed since the last.
    let now = match &bytes {
        Some(_) if !over || still || !several => None,
        _ => Some(Arc::new(crate::open_copy::read(store, path).await?)),
    };
    let taken: Vec<String> = store.names(&source::parent(path)).await?.into_iter().collect();
    let (d, o, name, (w2, t2)) = (doc.clone(), original.clone(), source::name(path).to_string(), (word.clone(), taken.clone()));
    // What the last save left there.
    let last = written.as_ref().filter(|_| over).map(|w| (w.sha, w.page));
    let made = tokio::task::spawn_blocking(move || {
        let seen = over.then(|| now.as_ref().map(|now| sha256(now)).or(last.map(|l| l.0))).flatten();
        let (b, at) = super::pages::start(o.mark, (bytes, at), now, last.map(|l| l.1), &name)?;
        let part = Page::of(&b, &name, at);
        // Of one read here, its bytes too.
        let there = there.map(|t| Seen { sha: t.sha.or(seen), ..t });
        let seen = seen.filter(|_| part.is_some() || several);
        let plan = planned((&d, &o), (&b, part), (&name, &w2, &t2), keep)?;
        let becomes = super::pages::becomes(&b, part, &plan);
        Ok::<_, source::Error>((plan, part, becomes, (b, at, seen, there)))
    });
    let (mut plan, part, becomes, (bytes, at, seen, there)) = made.await.map_err(|e| ("error-detail", e.to_string()))??;
    let (target, send, gone) = match (over, written) {
        (true, _) => (path.to_string(), if still { Send::Again } else { Send::Keeping }, false),
        (false, Some(w)) if still => (w.path, Send::Again, false),
        (false, w) => (format!("{}{}", source::parent(path), plan.name), Send::Create, w.is_some()),
    };
    if !over {
        plan.name = source::name(&target).to_string();
    }
    let place = doc.has_cover() && original.has_place(plan.format);
    Ok(Prepared { plan, doc: doc.clone(), original, word, taken, target, send, over, gone, bytes, keep, place, part, at, seen, there, becomes })
}

/// The file a save goes over: whether it is still the one this page wrote last (`written`), and what
/// it is now. Over the original (`over`), a file alone must be that one or, before any, the one
/// `opened`: an error otherwise, or when it is gone. A TIFF of `several` pages is looked at by its
/// pages (`pages::start`).
pub(super) async fn goes_over(store: &crate::source::Store, path: &str, (over, several): (bool, bool), written: Option<&Written>, opened: Option<Seen>) -> Result<(bool, Option<Seen>), source::Error> {
    if let Some(w) = written {
        let there = Seen::of(store, &w.path).await;
        if store.read(&w.path).await.is_ok_and(|b| sha256(&b) == w.sha) {
            return Ok((true, Some(there.with(w.sha))));
        }
    }
    let wanted = written.map(|w| Seen { stamp: None, sha: Some(w.sha) }).or(opened).filter(|_| !several);
    Ok((false, match wanted {
        _ if !over => None,
        Some(wanted) => Some(wanted.unchanged(store, path).await?),
        None => Some(Seen::of(store, path).await),
    }))
}

/// The file of a confirmed save: made now (the slow part), or already made by `plan`.
pub(crate) fn make(p: &Prepared, name: &str) -> Result<Vec<u8>, source::Error> {
    if let Some(data) = &p.plan.data {
        return Ok(data.clone());
    }
    if let Some(page) = p.part {
        return page.make((&p.doc, &p.original), &p.bytes, p.keep);
    }
    crate::edit::save::save_keeping(&p.doc, &p.original, &p.bytes, name, &crate::decode::usvg_options(), p.keep)
}

/// The TIFF `path` is still the file the save was planned on (`Prepared::seen`): the question may
/// have been open for long, and the pages may have changed place meanwhile.
async fn still_seen(store: &crate::source::Store, path: &str, seen: [u8; 32]) -> Result<(), source::Error> {
    if crate::save_back::pages::still(store, path, seen).await? { Ok(()) } else { Err(super::pages::changed(source::name(path))) }
}

/// How a save ended: with the image kept on this computer if it could not be sent (`kept`).
type Sent = Result<(), (source::Error, Option<Box<crate::kept::Kept>>)>;

/// A save made, waiting for its confirmation.
pub struct Ready(pub(super) Arc<Prepared>);

impl App {
    /// The copy cannot go next to the original: a temporary copy Windows made of a phone's file
    /// (issue #47), which Windows can delete. Save opens Save as… instead.
    fn copy_refused(&self, w: &Window) -> bool {
        w.place.as_ref().and_then(|p| p.store.no_overwrite(&w.path)) == Some("save-temp-copy")
    }

    /// Why Overwrite cannot write over the original, if it cannot: the places Save never writes
    /// over (gvfs, temporary copies, no renaming), a format EyeCanSee does not write back (the copy
    /// of a HEIC or a RAW is a JPEG or a PNG).
    pub(super) fn why_not_overwrite(&self, w: &Window) -> Option<String> {
        // The original still being saved (a turn saved from the viewer, sent to a phone or a
        // server): that is the reason, not its format (#376).
        let saving = w.place.as_ref().is_some_and(|p| self.saving.holds(&p.base, &w.path));
        let busy = || saving.then(|| self.i18n.t_args("edit-overwrite-busy", &[("name", &crate::save_dialogs::md(source::name(&w.path)))]));
        self.why_never_overwrite(w).or_else(busy)
    }

    /// Why this page can never write over its original (`why_not_overwrite` without a save under
    /// way): what decides the main button (issue #96), which must not change while a save is sent.
    pub(crate) fn why_never_overwrite(&self, w: &Window) -> Option<String> {
        if w.new {
            return Some(self.i18n.t("edit-new-off"));
        }
        let place = w.place.as_ref();
        if let Some(id) = place.and_then(|p| p.store.no_overwrite(&w.path)) {
            Some(self.i18n.t(id))
        } else if w.format.is_none() || !place.is_some_and(|p| crate::selection::can_change_in(&p.base, &w.path)) {
            Some(self.i18n.t_args("save-format", &[("name", &crate::save_dialogs::md(source::name(&w.path)))]))
        } else {
            None
        }
    }

    /// The main save (the button, Ctrl+S, Save… on closing) overwrites the original: chosen in the
    /// Options and possible here (issue #96). Otherwise it is Save copy.
    pub(super) fn main_overwrites(&self, w: &Window) -> bool {
        self.settings.edit_main_overwrite && self.why_never_overwrite(w).is_none()
    }

    /// The last save is still being made or sent: the next one waits for it (the button is off;
    /// Ctrl+S too, or it would find the copy not yet written and make another).
    pub(super) fn edit_sending(&self, w: &Window) -> bool {
        w.place.as_ref().is_some_and(|place| w.copy.paths().chain(w.overwritten.paths()).any(|p| self.saving.has(&place.base, p)))
    }

    /// Save (`over` false) or Overwrite: the file made in the background (`Msg::EditPrepared`),
    /// always from the original as read at the start, with the whole document.
    pub(super) fn edit_prepare(&mut self, ctx: &egui::Context, w: &mut Window, over: bool) {
        if self.edit_sending(w) {
            return;
        }
        // The original still being saved by another way (a turn saved from the viewer).
        let base = w.place.as_ref().map(|p| p.base.clone());
        if over && base.is_some_and(|base| self.told_held(&base, &w.path)) {
            return;
        }
        if !over && self.copy_refused(w) {
            w.note = Some((self.i18n.t("edit-temp-copy"), ctx.input(|i| i.time) + 8.0));
            w.save_as = true;
            return;
        }
        w.place_in_use();
        let Some(job) = w.prepare_save(over, self.i18n.t("edit-copy-word")) else { return };
        let (tx, ctx, asked) = (self.tx.clone(), ctx.clone(), w.asked);
        self.rt.spawn(async move {
            let r = job.await.map(Arc::new);
            let _ = tx.send(crate::loader::Msg::EditPrepared(asked, r));
            ctx.request_repaint();
        });
        w.preparing = true;
    }

    /// What a confirmed save of the page `asked` wrote: the next one goes over it while it is still
    /// that file. Not one opened after it, on the same path here or in another place.
    pub(crate) fn on_edit_written(&mut self, asked: u64, mark: Written, over: bool) {
        let Some(w) = self.editor.as_mut().filter(|w| w.asked == asked) else { return };
        if over { &mut w.overwritten } else { &mut w.copy }.made(mark);
    }

    pub(crate) fn on_edit_prepared(&mut self, asked: u64, r: Result<Arc<Prepared>, source::Error>) {
        // Only to the page that asked: one opened after it, on the same path here or in another
        // place, has another number (#200).
        let Some(w) = self.editor.as_mut().filter(|w| w.asked == asked && w.preparing) else { return };
        w.preparing = false;
        match r {
            Ok(p) => {
                // A later one only once confirmed (`edit_save_confirmed`): `bytes` is what the file
                // written last was made from.
                if w.bytes.is_none() {
                    (w.bytes, w.at) = (Some(p.bytes.clone()), p.at);
                }
                w.aside.yes = None;
                w.ready = Some(Ready(p));
            }
            Err(e) => {
                w.closing = false;
                let at = w.address();
                self.save_failed(at, e, Some(Act::RotateSaveAs));
            }
        }
    }

    /// A save ended (`ok`) for the file `path` of the place `base`: the page closes if it
    /// was Save… chosen on closing; a save that failed leaves it open, its changes to save again.
    pub(crate) fn edit_saved(&mut self, base: &str, path: &str, ok: bool) {
        if self.editor.as_mut().is_some_and(|w| w.placed_in(base) && w.saved_to(path, ok)) {
            self.editor = None;
            log!("edit: page closed after saving {path:?}, viewing {:?}", self.viewing);
            // "After saving: go back to the thumbnails", also when opened from the viewer (#95).
            if self.settings.edit_after_save == crate::settings::AfterSave::Thumbnails && self.viewing.is_some() {
                self.close_viewer();
            }
            self.select_saved();
        }
    }

    /// What the copy (or the file written over the original, `over`) loses, a line each: encoded
    /// again, fewer bits, highlights cut, the video of a motion photo, a depth map (#201), the
    /// metadata a JPEG has no room for (#217).
    fn losses(&self, s: &Plan, over: bool) -> String {
        let mut ids = Vec::new();
        if s.lossy {
            ids.push(if over { "edit-over-loss-lossy" } else { "edit-loss-lossy" });
        }
        match s.depth {
            Depth::To8Bits => ids.push(if over { "edit-over-loss-8bit" } else { "edit-loss-8bit" }),
            Depth::HdrCut => ids.push(if over { "edit-over-loss-hdr" } else { "edit-loss-hdr" }),
            Depth::Kept => {}
        }
        if s.hdr_lost {
            ids.push(if over { "edit-over-loss-ultra-hdr" } else { "edit-loss-ultra-hdr" });
        }
        if s.beyond.video {
            ids.push(if over { "edit-over-loss-video" } else { "edit-loss-video" });
        }
        if s.beyond.pictures {
            ids.push(if over { "edit-over-loss-pictures" } else { "edit-loss-pictures" });
        }
        if s.beyond.other {
            ids.push(if over { "edit-over-loss-other" } else { "edit-loss-other" });
        }
        let mut text: String = ids.iter().map(|id| format!("\n\n{}", self.i18n.t(id))).collect();
        // Metadata too large for a JPEG (#217).
        if s.meta_left_out.any() {
            let id = if over { "edit-over-loss-meta" } else { "edit-loss-meta" };
            text += &format!("\n\n{}", self.i18n.t_args(id, &[("parts", &s.meta_left_out.parts(&self.i18n.t("list-and")))]));
        }
        text
    }

    /// The confirmation: the copy's name, or over the original with where the original goes
    /// (always a trash, also with deleting for good chosen in the Options). After a save from the
    /// toolbar the page stays open, the document saved (Save copy must not close
    /// the image; 2026-11-06: nor Overwrite), unless the Options say otherwise
    /// (issue #95, off at first). After Save… chosen on closing it closes once the file is written
    /// (`edit_saved`, issue #79).
    pub(super) fn edit_confirm(&mut self, ctx: &egui::Context, w: &mut Window) {
        let (Some(Ready(p)), Some(place)) = (&w.ready, &w.place) else { return };
        // The grid still shows the place of the image (`Place`): what it saves is selected there.
        let (p, here) = (p.clone(), place.base == self.base);
        let how = place.store.deletion(&w.path, false, crate::settings::RemoteDelete::TrashFolder, crate::recycle_bin::Check::Keep);
        let md = crate::save_dialogs::md;
        let (text, yes) = match (p.over, p.send) {
            (true, Send::Again) => (self.i18n.t_args("edit-overwrite-again", &[("name", &md(source::name(&w.path)))]), self.i18n.t("edit-overwrite-yes")),
            (true, _) => (self.i18n.t_args(trash_id(how), &[("name", &md(source::name(&w.path)))]), self.i18n.t("edit-overwrite-yes")),
            (false, Send::Again) => (self.i18n.t_args("edit-update-confirm", &[("copy", &md(&p.plan.name))]), self.i18n.t("save-yes")),
            (false, _) => (self.i18n.t_args("edit-save-confirm", &[("name", &md(source::name(&w.path))), ("copy", &md(&p.plan.name))]), self.i18n.t("save-yes")),
        };
        let becomes = p.becomes.map_or(String::new(), |id| format!("\n\n{}", self.i18n.t(id)));
        let text = format!("{text}{}{becomes}{}", self.edit_pages_text(p.part, p.over), self.losses(&p.plan, p.over));
        let no = self.i18n.t("delete-no");
        let title = self.i18n.t(if p.over { "edit-overwrite-title" } else { "edit-save-copy" });
        // What the file keeps of the metadata (#55): chosen here, planned again when changed
        // (`edit_keep_changed`); the choice shown at once, the file planned with it once it comes.
        let mut keep = w.keep;
        let (offers, place, several) = (p.offers_keep(), p.place, p.part.is_some_and(|p| p.total > 1));
        let i18n = &self.i18n;
        let mut extra = |ui: &mut egui::Ui| {
            if offers {
                // Tab reaches the list with the buttons, Space opens it (#311).
                crate::confirm::join("edit-save", &crate::convert::meta_choice(ui, &mut keep, i18n));
                // The choice is of the page edited: the others are written as they are.
                if several && keep != Keep::All {
                    ui.label(crate::theme::alert(i18n.t("edit-pages-keep")));
                }
                // A cover box hides pixels, not where the photo was taken (#359).
                if crate::meta_strip::warn_place(true, keep, || place) {
                    ui.label(crate::theme::alert(i18n.t("edit-place-kept")));
                }
            }
        };
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "edit-save");
        let answer = confirm::yes_no_with(ctx, "edit-save", confirm::Ask::question(title, text), (yes, no), keys, &mut extra);
        if keep != w.keep {
            self.edit_keep_changed(ctx, w, keep);
            return;
        }
        // Yes pressed while the file of the choice was planned, the plan now come (audit 8/12 E.2);
        // Cancel or Esc in the frame it comes wins.
        let answer = match (&w.aside.yes, answer) {
            (Some((y, true)), None) if Arc::ptr_eq(y, &p) => Some(true),
            (_, a) => a,
        };
        match answer {
            // Yes waits for the save planned with the metadata chosen: never the file of the
            // choice before (audit 6/12 E.2); it goes once that comes (`edit_planned`).
            Some(true) if p.keep != w.keep => {
                log!("edit: Yes waits for the save planned again");
                w.aside.yes = Some((p, false));
            }
            Some(true) => {
                w.aside.yes = None;
                self.edit_save_confirmed(ctx, w, &p, how, here);
            }
            Some(false) => {
                (w.ready, w.aside.yes) = (None, None);
                w.closing = false;
            }
            None => {}
        }
    }

    /// The metadata chosen again in the confirmation (#55): the save planned again aside, the
    /// confirmation open meanwhile, its Yes waiting for it (`edit_planned`). It was planned in the
    /// frame: a photo only turned was made again there, the window still for seconds on a large
    /// PNG (audit 6/12 E.2).
    pub(super) fn edit_keep_changed(&mut self, ctx: &egui::Context, w: &mut Window, keep: Keep) {
        let Some(Ready(p)) = &w.ready else { return };
        let (p, name) = (p.clone(), source::name(&w.path).to_string());
        log!("edit: metadata {keep:?}");
        // Kept for the next saves of this page: an Update copy must not put the place back. A Yes
        // pressed for the choice before is dropped.
        (w.keep, w.aside.yes) = (keep, None);
        w.aside(ctx, "edit-plan", Job::Plan, move || {
            let r = p.keeping(keep, &name).map(Arc::new);
            Done::Planned(keep, p, r)
        });
    }

    /// The save planned again (`edit_keep_changed`) came: in the confirmation, while it is open
    /// and that is still the choice (a later one waits for its own). An error is said, the choice
    /// back to the one of the confirmation's file. Only to the confirmation it was planned from
    /// (`from`): one opened after No, for another document or Overwrite instead of a copy, was
    /// replaced by the plan of before, its Yes saving that (audit 8/12 E.1).
    pub(super) fn edit_planned(&mut self, w: &mut Window, (keep, from): (Keep, &Arc<Prepared>), r: Result<Arc<Prepared>, source::Error>) {
        let mine = w.ready.as_ref().is_some_and(|Ready(p)| Arc::ptr_eq(p, from));
        if !mine || keep != w.keep {
            return;
        }
        // A Yes pressed on the confirmation it was planned from: for its plan (`edit_confirm`).
        let yes = w.aside.yes.take().is_some_and(|(y, _)| Arc::ptr_eq(&y, from));
        match r {
            Ok(p) => {
                w.aside.yes = yes.then(|| (p.clone(), true));
                w.ready = Some(Ready(p));
            }
            Err(e) => {
                w.keep = w.planned_keep().unwrap_or(w.keep);
                let at = w.address();
                self.save_failed(at, e, Some(Act::RotateSaveAs));
            }
        }
    }

    /// Yes in the confirmation of `edit_confirm`: the file `p` sent where it goes (`how`: where an
    /// original overwritten goes; `here`: the grid still shows its place).
    fn edit_save_confirmed(&mut self, ctx: &egui::Context, w: &mut Window, p: &Arc<Prepared>, how: Deletion, here: bool) {
        let target = p.target.clone();
        // A save of that file started while the question was open, or the copy of the page before,
        // not written yet, has that name: the next Save is planned again.
        if w.place.as_ref().map(|p| p.base.clone()).is_some_and(|base| self.told_held(&base, &target)) {
            (w.ready, w.closing) = (None, false);
            return;
        }
        log!("edit: {:?} {target:?}", p.send);
        // The question may have been open for long.
        w.place_in_use();
        // Closed once written (below, or Save… on closing), over the viewer, which then shows the
        // file: its picture made with it, for the viewer to show at once, never "Loading" (RF).
        let after = self.settings.edit_after_save;
        let shown = here && self.viewing.is_some() && after != AfterSave::Thumbnails && (w.closing || after != AfterSave::Stay);
        if let Some(place) = &w.place {
            self.note_original(&place.base, &target);
        }
        let (Some(base), Some(job)) = (w.place.as_ref().map(|p| p.base.clone()), w.send_save(p.clone(), how, self.tx.clone(), shown)) else { return };
        (w.bytes, w.at) = (Some(p.bytes.clone()), p.at);
        // The viewer goes to the copy on the page edited (`frames_view`); on the original it stays there.
        if let Some(page) = p.part.filter(|_| here && !p.over && self.viewing.is_some()) {
            self.show_page_of(&target, page.at);
        }
        if p.seen.is_some() && here && self.viewing.is_some() {
            self.page_found_at(&target, p.at);
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        self.saving.begin_as(&base, target.clone(), p.send == Send::Create);
        // The file saved last (the copy, or the original overwritten) is what the grid
        // selects and the viewer shows once the editor is closed (issue #98); only if the
        // grid still shows that place.
        self.select_after = here.then(|| target.clone());
        // "After saving" other than staying: closed once the file is written, as Save… on
        // closing: the file saved selected as above, the viewer closed too for the
        // thumbnails (`edit_saved`); a save that fails leaves the page open (issue #95,
        // staying at first).
        if after != AfterSave::Stay {
            w.closing = true;
        }
        if p.gone {
            w.note = Some((self.i18n.t("edit-copy-gone"), ctx.input(|i| i.time) + 8.0));
        }
        // Where it goes, at once (the button waits while it is sent); what it wrote once
        // the file is made (`Msg::EditWritten`); the file written once sent (`edit_saved`).
        if p.over { &mut w.overwritten } else { &mut w.copy }.start(target.clone());
        self.rt.spawn(crate::save_end::under_way(async move {
            let r = job.await;
            let _ = tx.send(crate::loader::replaced(base, target, r));
            ctx.request_repaint();
        }));
        w.ready = None;
        // Saved: closing asks nothing until something changes again (the page stays
        // open after an overwrite too, user 2026-11-06). What counts as saved is the
        // document written (`p.doc`, as at the click): a change made while the save was
        // prepared stays to save (audit 5.2, #199).
        if let Some(h) = &mut w.history {
            h.push(w.doc.clone());
            h.saved(p.doc.clone());
        }
    }

    /// "Save in another format" with the result (objects too), made in the background
    /// (`Msg::Original` with its number, to it and not to the page: `convert::on_original`, #200);
    /// `true` once opened. The
    /// picture alone, but an Ultra HDR photo saved there as JPEG stays one, its gain map edited
    /// as the photo (#66): for that the file is read, if no save read it yet.
    pub(super) fn rotate_save_as(&mut self, ctx: &egui::Context, w: &Window) -> bool {
        let (Some(original), Some(Ok((_, _, size)))) = (w.photo(), &w.original) else { return false };
        let convert = w.save_as_page(self.viewing.is_some());
        let (doc, size, tx, ctx, asked) = (w.doc.clone(), *size, self.tx.clone(), ctx.clone(), convert.asked);
        let jpeg = w.format == Some(crate::encode::Format::Jpeg);
        let (store, path, bytes) = (w.place.as_ref().map(|p| p.store.in_use()).filter(|_| jpeg), w.path.clone(), w.bytes.clone());
        self.rt.spawn(async move {
            let file = match (bytes, store) {
                (Some(b), _) => Some(b),
                (None, Some(store)) => crate::open_copy::read(&store, &path).await.ok().map(Arc::new),
                (None, None) => None,
            };
            let made = tokio::task::spawn_blocking(move || {
                let o = crate::edit::save::for_save_as(&doc, &original, file, &crate::decode::usvg_options());
                let preview = crate::mipmap::Halved::of(crate::decode::preview(&o.image));
                (o, preview)
            });
            // A fault while it is made goes to the page as its error: it was left loading for
            // ever (audit 5.15); it closes, the bar says why, the editor is back.
            let r = match made.await {
                Ok((o, preview)) => Ok((Arc::new(o), preview, size)),
                Err(e) => Err(format!("{}\u{1}{}", super::RESULT_FAILED, e.try_into_panic().map_or_else(|e| e.to_string(), |p| super::fault_text(p.as_ref())))),
            };
            if tx.send(crate::loader::Msg::Original(asked, r)).is_ok() {
                ctx.request_repaint();
            }
        });
        self.convert = Some(convert);
        true
    }

    /// The question on closing with changes not saved, if open, and its answer; `false`: the page
    /// closes. Save… closes it only once the copy is written (`edit_saved`): if that fails, the
    /// page and its changes stay.
    pub(super) fn edit_leave(&mut self, ctx: &egui::Context, w: &mut Window) -> bool {
        if !w.leaving {
            return true;
        }
        match self.rotate_leave(ctx, w) {
            Some(Leave::Save) if !w.new => {
                let over = self.main_overwrites(w);
                self.edit_prepare(ctx, w, over);
                // Not when it went to Save as… (a temporary copy) or did not start.
                w.closing = w.preparing;
                true
            }
            // Save in another format over the page, which waits under it (`saving_as`).
            Some(Leave::Save | Leave::SaveAs) => {
                w.saving_as = self.rotate_save_as(ctx, w);
                true
            }
            Some(Leave::Discard) => false,
            None => true,
        }
    }

    /// Closing with changes not saved: Save (the main save: a copy, or over the original as chosen
    /// in the Options, issue #96), Save as…, Don't save, or Cancel (stays open).
    fn rotate_leave(&mut self, ctx: &egui::Context, w: &mut Window) -> Option<Leave> {
        let i18n = &self.i18n;
        // Save is the main save: it says it overwrites when that is the main button (issue #96);
        // for a new image it chooses where, as Save as… (issue #104).
        let id = if w.new {
            "edit-leave-new"
        } else if self.main_overwrites(w) {
            "edit-leave-over"
        } else {
            "edit-leave"
        };
        let text = i18n.t_args(id, &[("name", &crate::save_dialogs::md(source::name(&w.path)))]);
        // Off while a save is prepared, or while the one before is still being sent (a phone, a
        // server): Save did nothing then, and nothing said why (audit 5.15). A new image's Save
        // is Save as…, which does not wait for it.
        let off = if w.new { w.preparing.then_some("edit-off-preparing") } else { super::tools::save_off(w.preparing, self.edit_sending(w), true) };
        // The main save over an original still being saved by another way: off too.
        let busy = || self.why_not_overwrite(w).filter(|_| self.main_overwrites(w)).map(|why| crate::save_dialogs::plain(&why));
        let off = off.map(|id| i18n.t(id)).or_else(busy);
        let choices = vec![(i18n.t("rc-save"), off.is_none(), Leave::Save), (i18n.t("menu-save-copy"), true, Leave::SaveAs), (i18n.t("rc-discard"), true, Leave::Discard)];
        let hints = [off];
        // Esc: back to the page; Enter does nothing here (no choice is safe to guess).
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "rotate-leave").filter(|yes| !yes).map(|_| None);
        let answer = confirm::choose_hint(ctx, "rotate-leave", confirm::Ask::warning(i18n.t("leave-title"), text), (choices, &hints), i18n.t("delete-no"), keys, 0)?;
        w.leaving = false;
        answer
    }
}

impl Window {
    /// The metadata the file of the confirmation open was planned with.
    pub(super) fn planned_keep(&self) -> Option<Keep> {
        self.ready.as_ref().map(|Ready(p)| p.keep)
    }

    /// The phone of the image unplugged and plugged in again since the page opened: its session of now,
    /// held from here on as the one of before was (`Store::in_use`).
    fn place_in_use(&mut self) {
        if let Some(place) = &mut self.place {
            place.store = place.store.in_use();
        }
    }

    /// The save of the page (`over`: over the original), prepared where its image is (`Place`),
    /// never in the place the grid shows now; `None` before the image is read.
    fn prepare_save(&self, over: bool, word: String) -> Option<impl Future<Output = Result<Prepared, source::Error>> + use<>> {
        let (Some(place), Some(original)) = (&self.place, self.photo()) else { return None };
        let (store, path, doc, at) = (place.store.clone(), self.path.clone(), self.doc.clone(), self.at);
        let (bytes, opened, written) = (self.bytes.clone(), self.opened.clone(), if over { &self.overwritten } else { &self.copy }.done.clone());
        log!("edit: prepare {path:?}, over {over}, after {written:?}");
        let keep = self.keep;
        Some(async move {
            match prepare(&store, (&path, at), (&doc, original), (bytes, opened), (word, over, written, keep)).await {
                Err(e) => Err(store.told(e).await),
                prepared => prepared,
            }
        })
    }

    /// The confirmed save `p` made and sent where the image is (`Place`): on a phone or a server
    /// through `kept`, which keeps it on this computer under the place's address if sending fails.
    /// The file made is told first (`Msg::EditWritten`); with `shown`, its picture, read as the
    /// loader reads it, while it is sent (`Msg::Held`): before the end of the save, which closes
    /// the page (`edit_saved`), so the viewer has it at once.
    fn send_save(&self, p: Arc<Prepared>, how: Deletion, tx: std::sync::mpsc::Sender<crate::loader::Msg>, shown: bool) -> Option<impl Future<Output = Sent> + use<>> {
        let crate::edit_page::Place { store, base } = self.place.clone()?;
        let (asked, path, name) = (self.asked, self.path.clone(), source::name(&self.path).to_string());
        Some(async move {
            let (target, send, over, part, seen, there) = (p.target.clone(), p.send, p.over, p.part, p.seen, p.there.clone());
            let (at, tiff) = (p.at, p.original.mark.is_some());
            let made = tokio::task::spawn_blocking(move || {
                let data = make(&p, &name)?;
                let page = if over && tiff { Mark::of(&data, at) } else { None };
                Ok((data, page))
            });
            let made = made.await.unwrap_or_else(|e| Err(("error-detail", e.to_string())));
            match made {
                Ok((data, page)) => {
                    if let Some(seen) = seen
                        && let Err(e) = still_seen(&store, &path, seen).await
                    {
                        return Err((store.told(e).await, None));
                    }
                    log!("edit: made {target:?} ({} bytes)", data.len());
                    let _ = tx.send(crate::loader::Msg::EditWritten(asked, Written { page, ..Written::of(target.clone(), &data) }, over));
                    let (bytes, name) = (data.clone(), target.clone());
                    let picture = shown.then(|| {
                        tokio::task::spawn_blocking(move || {
                            // The page edited, not the first of the file.
                            let bytes = part.map_or_else(|| bytes.clone(), |page| super::pages::first(bytes.clone(), page.at));
                            crate::decode::decode(&bytes, &name).map(crate::mipmap::Halved::of)
                        })
                    });
                    let sent = crate::kept::send(&store, &base, &target, data, how, send, there.as_ref()).await;
                    if let Some(job) = picture
                        && let Ok(Ok(halved)) = job.await
                    {
                        let _ = tx.send(crate::loader::Msg::Held(base, target, halved));
                    }
                    store.told_kept(sent).await
                }
                Err(e) => Err((e, None)),
            }
        })
    }

    /// The image is of the place `base`, whatever the grid shows now.
    pub(crate) fn placed_in(&self, base: &str) -> bool {
        self.place.as_ref().is_some_and(|p| crate::save_dialogs::saving::same_place(&p.base, base))
    }

    /// The address of the image, in its place.
    pub(super) fn address(&self) -> String {
        crate::navigation::shown(self.place.as_ref().map_or("", |p| &p.base), &self.path)
    }

    /// The file `path` of the place `base` is one this page saves.
    pub(crate) fn saves(&self, base: &str, path: &str) -> bool {
        self.placed_in(base) && self.copy.paths().chain(self.overwritten.paths()).any(|p| p == path)
    }

    /// The Save as… page for the result, saved where the image is, as the page's own saves. Over
    /// the viewer (`viewing`), the image it shows: once saved, the viewer does as after Save as…
    /// from it (`convert::viewer_after`); not a new image, which is not that one.
    pub(crate) fn save_as_page(&self, viewing: bool) -> crate::convert::Window {
        let path = self.path.clone();
        let mut convert = if self.new { crate::convert::Window::for_new_image(path) } else { crate::convert::Window::new(path) };
        convert.place = self.place.clone();
        convert.from_viewer = viewing && !self.new;
        convert.covered = self.doc.has_cover();
        convert
    }

    /// Save in another format, opened from this page, ended: `true` (its file written, `saved`)
    /// closes the page, as Save as… did before; cancelled, or still open after a save that
    /// failed, the page stays with its changes.
    pub(crate) fn save_as_ended(&mut self, saved: bool) -> bool {
        std::mem::take(&mut self.saving_as) && saved
    }

    /// The save of `path` ended (`ok`); `true`: the page closes now (Save… chosen on closing,
    /// nothing changed since). One that failed leaves something to save: closing asks again, and
    /// the next save goes where it would have gone before it (issue #86).
    fn saved_to(&mut self, path: &str, ok: bool) -> bool {
        if !(self.copy.ended(path, ok) || self.overwritten.ended(path, ok)) {
            return false;
        }
        let closing = std::mem::take(&mut self.closing);
        if !ok && let Some(h) = &mut self.history {
            h.unsaved();
        }
        ok && closing && !self.changed()
    }
}

/// The question of an overwrite by where the original goes: always a trash (`edit_confirm` asks
/// for one), never deleted for good.
fn trash_id(how: Deletion) -> &'static str {
    match how {
        Deletion::SystemTrash => "edit-overwrite-trash",
        Deletion::TrashFolder | Deletion::Permanent => "edit-overwrite-folder",
    }
}

#[cfg(test)]
#[path = "audit.rs"]
mod audit;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::doc::{Area, Doc, Obj, Pt, Shape, Style};
    use crate::source::Store;

    fn cover(x: f32) -> Obj {
        Obj { shape: Shape::Cover(Area { centre: Pt::new(x, 0.0), w: 8.0, h: 8.0, rot: 0.0 }), style: Style::default() }
    }

    /// An animated picture is refused with the editor's own sentence, in the language of the
    /// interface (audit 5.16), not in English whatever the language.
    #[test]
    fn animated_said_in_the_language() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::new(8, 8));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let apng = crate::encode::tests::apng(&png);
        let original = Original::with_meta(img, &apng);
        let Err((id, detail)) = crate::edit::save::plan_keeping(&Doc::new(8, 8, None), &original, &apng, "a.png", "edited", &[], Keep::All) else { panic!("planned") };
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            assert_eq!(i18n.save_failed(&(id, detail.clone())), i18n.t_args("save-failed", &[("detail", &i18n.t_plain("edit-animated", &[("name", "a.png")]))]), "{lang}");
        }
        // The file made once confirmed says it the same way.
        let made = crate::edit::save::save_keeping(&Doc::new(8, 8, None), &original, &apng, "a.png", &crate::decode::usvg_options(), Keep::All);
        assert_eq!(made.err(), Some((id, detail)));
    }

    /// A folder `p` with `a.jpg` (quality 80) in a temporary place, as a store.
    fn place(name: &str) -> (std::path::PathBuf, Store, Vec<u8>) {
        let dir = std::env::temp_dir().join(format!("eyecansee-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("p")).unwrap();
        let bytes = crate::encode::jpeg_quality::tests::jpeg(80, crate::encode::Chroma::Quarter);
        std::fs::write(dir.join("p/a.jpg"), &bytes).unwrap();
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        (dir, store, bytes)
    }

    /// #359: the save of a photo that records its place knows it once the image has a cover box,
    /// whatever the metadata chosen (the confirmation decides with it); without a cover, or for a
    /// photo without a place, it does not.
    #[test]
    fn covered_photo_with_its_place() {
        let (dir, store, bytes) = place("cover-place");
        // Made-up position, in the open sea.
        let side = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="12,20.74N" exif:GPSLongitude="67,52.5E"/></rdf:RDF></x:xmpmeta>"#;
        let image = crate::decode::decode_full(&bytes, "a.jpg").unwrap();
        let with_place = Arc::new(Original::with_meta_beside(image.clone(), &bytes, "a.jpg", Some(side.as_bytes())));
        let without = Arc::new(Original::with_meta_of(image.clone(), &bytes, "a.jpg"));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut covered = Doc::new(image.width(), image.height(), None);
        covered.objects.push(cover(0.0));
        let plain = Doc::new(image.width(), image.height(), None);
        let place_of = |doc: &Doc, original: &Arc<Original>, keep: Keep| rt.block_on(prepare(&store, ("p/a.jpg", 0), (doc, original.clone()), (Some(Arc::new(bytes.clone())), None), ("edited".into(), false, None, keep))).unwrap();
        let p = place_of(&covered, &with_place, Keep::All);
        assert!(p.place && p.offers_keep());
        assert!(p.keeping(Keep::NoPlace, "a.jpg").unwrap().place, "the photo's place, not the choice");
        assert!(place_of(&covered, &with_place, Keep::NoPlace).place);
        assert!(!place_of(&plain, &with_place, Keep::All).place, "no cover");
        assert!(!place_of(&covered, &without, Keep::All).place, "no place");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The metadata chosen again in the confirmation of a photo only turned: its file made again
    /// aside, never in the frame (seconds on a large PNG), the confirmation open meanwhile; Yes
    /// waits for the plan of the choice shown, and after No a late plan does not open the
    /// confirmation again (audit 6/12 E.2).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_6_12_e2_metadata_planned_again_aside() {
        use crate::audit_family_1::{Harness, enter, own_folder};
        use crate::edit::save::PLANS;
        if own_folder("edit_page::save::tests::audit_6_12_e2_metadata_planned_again_aside") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("e2-plan"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        h.app.editor.as_mut().unwrap().doc.turned(crate::transform::Op::Cw);
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        let ready = |keep: Keep| move |app: &App| app.editor.as_ref().is_some_and(|w| w.planned_keep() == Some(keep) && !w.planning());
        let made = |h: &Harness| h.app.editor.as_ref().and_then(|w| w.ready.as_ref()).is_some_and(|r| r.0.plan.data.is_some());
        h.until(ready(Keep::All), "the confirmation");
        assert!(made(&h), "a photo only turned is made when planned");
        let ctx = h.ctx.clone();
        let change = |h: &mut Harness, keep: Keep| {
            let mut w = h.app.editor.take().unwrap();
            h.app.edit_keep_changed(&ctx, &mut w, keep);
            h.app.editor = Some(w);
        };
        PLANS.with(|n| n.set(0));
        change(&mut h, Keep::Nothing);
        assert!(h.app.editor.as_ref().unwrap().ready.is_some(), "the confirmation closed meanwhile");
        h.until(ready(Keep::Nothing), "planned without the metadata");
        assert!(!made(&h));
        change(&mut h, Keep::All);
        h.until(ready(Keep::All), "planned with all of it");
        assert!(made(&h));
        assert_eq!(PLANS.with(|n| n.get()), 0, "planned in the frame");
        // Yes while the plan of the choice shown is awaited: nothing sent.
        h.app.editor.as_mut().unwrap().keep = Keep::Nothing;
        h.key(enter());
        assert!(h.app.saving.is_empty() && h.app.editor.as_ref().unwrap().ready.is_some(), "Yes sent the file of the choice before");
        // No while it is planned: the plan that comes does not open the confirmation again.
        h.app.editor.as_mut().unwrap().keep = Keep::All;
        h.frame(Vec::new());
        assert!(h.app.saving.is_empty(), "the Yes waiting went with the choice of the file it waited on");
        change(&mut h, Keep::Nothing);
        h.app.editor.as_mut().unwrap().ready = None;
        h.until(|app| app.editor.as_ref().is_some_and(|w| !w.planning()), "the plan done");
        h.frame(Vec::new());
        assert!(h.app.editor.as_ref().unwrap().ready.is_none(), "the confirmation open again");
    }

    /// The metadata chosen again in a Save copy confirmation, then No, a box drawn and an
    /// Overwrite prepared before that plan comes, with the same choice: the plan that comes late
    /// leaves the new confirmation as it is. It took its place: Yes saved the document of before,
    /// without the box, and as a copy where Overwrite was asked (audit 8/12 E.1). The plan waits
    /// in its channel until a frame takes it: the order is the same whatever the times.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_8_12_e1_late_plan_leaves_the_new_confirmation() {
        use crate::audit_family_1::{Harness, own_folder};
        if own_folder("edit_page::save::tests::audit_8_12_e1_late_plan_leaves_the_new_confirmation") {
            return;
        }
        let mut h = Harness::new(&super::super::defects::white("e1-late-plan"));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        h.app.editor.as_mut().unwrap().doc.turned(crate::transform::Op::Cw);
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.planned_keep() == Some(Keep::All)), "the confirmation");
        let ctx = h.ctx.clone();
        let mut w = h.app.editor.take().unwrap();
        assert!(!w.ready.as_ref().unwrap().0.over, "Save copy first");
        // The choice changed: planned aside from this confirmation.
        h.app.edit_keep_changed(&ctx, &mut w, Keep::Nothing);
        // No, a box drawn, Overwrite prepared with the same choice, before any frame.
        w.ready = None;
        w.doc.objects.push(cover(0.0));
        let fresh = Arc::new(h.app.rt.block_on(w.prepare_save(true, "edited".into()).unwrap()).unwrap());
        assert_eq!(fresh.keep, w.keep, "the new confirmation with the choice of the late plan");
        w.ready = Some(Ready(fresh.clone()));
        h.app.editor = Some(w);
        h.until(|app| app.editor.as_ref().is_some_and(|w| !w.planning()), "the late plan taken");
        h.frame(Vec::new());
        let w = h.app.editor.as_ref().unwrap();
        let now = &w.ready.as_ref().expect("the new confirmation closed").0;
        assert!(Arc::ptr_eq(now, &fresh), "the late plan took the place of the new confirmation (over {}, {} objects)", now.over, now.doc.objects.len());
    }

    /// The confirmation of a photo only turned (its file, returned), its metadata chosen again
    /// (as `edit_keep_changed` leaves it, the plan held back by the test), and Yes pressed
    /// meanwhile: nothing sent yet.
    fn yes_while_planned(name: &str) -> (crate::audit_family_1::Harness, Arc<Prepared>) {
        use crate::audit_family_1::{Harness, enter};
        let mut h = Harness::new(&super::super::defects::white(name));
        super::super::defects::editor(&mut h, "a.png", super::super::Tool::Select);
        h.app.editor.as_mut().unwrap().doc.turned(crate::transform::Op::Cw);
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.planned_keep() == Some(Keep::All)), "the confirmation");
        let w = h.app.editor.as_mut().unwrap();
        w.keep = Keep::Nothing;
        let from = w.ready.as_ref().unwrap().0.clone();
        h.key(enter());
        assert!(h.app.saving.is_empty() && h.app.editor.as_ref().unwrap().ready.is_some(), "Yes sent the file of the choice before");
        (h, from)
    }

    /// The plan `r` of the confirmation `from` comes, with no metadata.
    fn plan_comes(h: &mut crate::audit_family_1::Harness, from: &Arc<Prepared>, r: Result<Arc<Prepared>, source::Error>) {
        let mut w = h.app.editor.take().unwrap();
        h.app.edit_planned(&mut w, (Keep::Nothing, from), r);
        h.app.editor = Some(w);
        h.frame(Vec::new());
        h.frame(Vec::new());
    }

    /// Yes pressed while the file of the metadata chosen is planned again: the save goes once the
    /// plan comes, with that choice. It did nothing and said nothing: the user had to see it and
    /// press again (audit 8/12 E.2).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_8_12_e2_yes_saves_once_planned() {
        if crate::audit_family_1::own_folder("edit_page::save::tests::audit_8_12_e2_yes_saves_once_planned") {
            return;
        }
        let (mut h, from) = yes_while_planned("e2-yes-waits");
        let planned = Arc::new(from.keeping(Keep::Nothing, "a.png").unwrap());
        plan_comes(&mut h, &from, Ok(planned.clone()));
        assert!(h.app.saving.has(&h.app.base, &planned.target), "Yes forgotten");
        assert!(h.app.editor.as_ref().is_none_or(|w| w.ready.is_none()), "the confirmation still open");
        h.until(|app| app.saving.is_empty(), "the copy saved");
        let saved = std::fs::read(crate::audit_family_1::guard().join("e2-yes-waits").join(&planned.plan.name)).unwrap();
        assert_eq!(saved, make(&planned, "a.png").unwrap(), "the file of the choice before");
    }

    /// The Yes pressed meanwhile never saves by itself what the user did not choose: a plan that
    /// failed (the choice back to the file's), the choice changed again, Esc when the plan comes,
    /// or No (audit 8/12 E.2).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn audit_8_12_e2_yes_waiting_dropped() {
        if crate::audit_family_1::own_folder("edit_page::save::tests::audit_8_12_e2_yes_waiting_dropped") {
            return;
        }
        // The plan failed: the confirmation stays with its file, nothing saved.
        let (mut h, from) = yes_while_planned("e2-yes-failed");
        plan_comes(&mut h, &from, Err(("error-detail", "test".into())));
        let w = h.app.editor.as_ref().unwrap();
        assert!(h.app.saving.is_empty() && w.ready.is_some() && w.keep == Keep::All, "saved after the plan failed");
        // The choice changed again after Yes: the plan of the Yes, then the one of the new choice,
        // do not save.
        let (mut h, from) = yes_while_planned("e2-yes-changed");
        let ctx = h.ctx.clone();
        let mut w = h.app.editor.take().unwrap();
        h.app.edit_keep_changed(&ctx, &mut w, Keep::NoPlace);
        h.app.editor = Some(w);
        plan_comes(&mut h, &from, Ok(Arc::new(from.keeping(Keep::Nothing, "a.png").unwrap())));
        h.until(|app| app.editor.as_ref().is_some_and(|w| !w.planning()), "the plan of the new choice");
        h.frame(Vec::new());
        assert_eq!(h.app.editor.as_ref().unwrap().planned_keep(), Some(Keep::NoPlace));
        assert!(h.app.saving.is_empty(), "saved after the choice changed again");
        // The plan come, Esc in the frame that takes it: Cancel wins over the Yes waiting.
        let (mut h, from) = yes_while_planned("e2-yes-esc");
        let mut w = h.app.editor.take().unwrap();
        h.app.edit_planned(&mut w, (Keep::Nothing, &from), Ok(Arc::new(from.keeping(Keep::Nothing, "a.png").unwrap())));
        h.app.editor = Some(w);
        h.key(egui::Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.saving.is_empty() && h.app.editor.as_ref().unwrap().ready.is_none(), "saved after Esc");
        // No after Yes: the plan that comes saves nothing.
        let (mut h, from) = yes_while_planned("e2-yes-no");
        h.key(egui::Key::Escape);
        plan_comes(&mut h, &from, Ok(Arc::new(from.keeping(Keep::Nothing, "a.png").unwrap())));
        assert!(h.app.saving.is_empty() && h.app.editor.as_ref().unwrap().ready.is_none(), "saved after No");
    }

    /// One save as the page does it: prepared, sent, and the mark of what was written.
    fn save(rt: &tokio::runtime::Runtime, store: &Store, doc: &Doc, over: bool, bytes: Option<Arc<Vec<u8>>>, written: Option<Written>) -> (Arc<Prepared>, Written) {
        let original = Arc::new(Original::with_meta_of(crate::decode::decode_full(&std::fs::read(store.local_file("p/a.jpg").unwrap()).unwrap(), "a.jpg").unwrap(), &[], "a.jpg"));
        let original = bytes.as_ref().map_or(original, |b| Arc::new(Original::with_meta_of(crate::decode::decode_full(b, "a.jpg").unwrap(), b, "a.jpg")));
        let p = Arc::new(rt.block_on(prepare(store, ("p/a.jpg", 0), (doc, original), (bytes, None), ("edited".into(), over, written, Keep::All))).unwrap());
        let data = make(&p, "a.jpg").unwrap();
        rt.block_on(crate::kept::send(store, "file:///x/", &p.target, data.clone(), Deletion::TrashFolder, p.send, p.there.as_ref())).unwrap_or_else(|e| panic!("{:?}", e.0));
        let mark = Written::of(p.target.clone(), &data);
        (p, mark)
    }

    /// The page saves where its image is (`Place`), whatever the grid opens meanwhile. As in the
    /// second launch of 2026-11-14: the image on a "server" (a folder standing for it), and the
    /// computer, which the grid opened under the page, with another file at the same path. Save
    /// copy and Overwrite go to the server, its original to the server's trash; the computer's
    /// file stays as it was (until 0.77.0 it went to the trash, replaced by the server's photo).
    #[test]
    fn saves_where_the_image_is() {
        let (server, server_store, original) = place("server");
        let (computer, ..) = place("computer");
        std::fs::write(computer.join("p/a.jpg"), b"another file of the computer").unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut w = Window::new("p/a.jpg".into(), Default::default(), super::super::Tool::Select);
        w.place = Some(crate::edit_page::Place { store: server_store, base: "sftp://u@server/".into() });
        let image = Arc::new(Original::with_meta_of(crate::decode::decode_full(&original, "a.jpg").unwrap(), &original, "a.jpg"));
        let tex = egui::Context::default().load_texture("t", egui::ColorImage::filled([1, 1], egui::Color32::WHITE), Default::default());
        w.original = Some(Ok((image, tex.into(), original.len() as u64)));
        w.doc = Doc::new(64, 48, None);
        w.doc.objects.push(cover(0.0));
        let (tx, rx) = std::sync::mpsc::channel();
        for over in [false, true] {
            let p = Arc::new(rt.block_on(w.prepare_save(over, "edited".into()).unwrap()).unwrap());
            w.bytes.get_or_insert_with(|| p.bytes.clone());
            rt.block_on(w.send_save(p, Deletion::TrashFolder, tx.clone(), false).unwrap()).unwrap_or_else(|e| panic!("{:?}", e.0));
        }
        assert_eq!(rx.try_iter().count(), 2, "both files told as made");
        assert_eq!(names(&server.join("p")), [crate::source::TRASH_DIR, "a (edited).jpg", "a.jpg"]);
        assert_ne!(std::fs::read(server.join("p/a.jpg")).unwrap(), original, "overwritten on the server");
        let trashed: Vec<Vec<u8>> = walk(&server.join("p").join(crate::source::TRASH_DIR)).iter().filter(|p| p.extension().is_some_and(|e| e == "jpg")).map(|p| std::fs::read(p).unwrap()).collect();
        assert_eq!(trashed, [original]);
        assert_eq!(names(&computer.join("p")), ["a.jpg"]);
        assert_eq!(std::fs::read(computer.join("p/a.jpg")).unwrap(), b"another file of the computer");
        std::fs::remove_dir_all(&server).unwrap();
        std::fs::remove_dir_all(&computer).unwrap();
    }

    /// Overwrite after a cover box: the file put in place of the original holds no picture of the
    /// original inside its XMP (29/12), as the copy of Save copy (`edit::save::tests::embedded`),
    /// the same file made by `make`. The picture in the XMP is a pattern made here, not a photo.
    #[test]
    fn overwrite_keeps_no_picture_in_the_xmp() {
        use base64::Engine;
        let (dir, store, photo) = place("embedded");
        let whole = base64::engine::general_purpose::STANDARD.encode(crate::encode::jpeg_quality::tests::jpeg(60, crate::encode::Chroma::Full));
        let xmp = format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:GImage=\"http://ns.google.com/photos/1.0/image/\" GImage:Mime=\"image/jpeg\" GImage:Data=\"{whole}\"/></rdf:RDF></x:xmpmeta>");
        let body = [crate::meta_write::JPEG_XMP, xmp.as_bytes()].concat();
        let bytes = [&photo[..2], &[0xFF, 0xE1][..], &((body.len() + 2) as u16).to_be_bytes(), &body, &photo[2..]].concat();
        std::fs::write(dir.join("p/a.jpg"), &bytes).unwrap();
        let mut doc = Doc::new(64, 48, None);
        doc.objects.push(cover(0.0));
        let rt = tokio::runtime::Runtime::new().unwrap();
        save(&rt, &store, &doc, true, Some(Arc::new(bytes.clone())), None);
        let now = std::fs::read(dir.join("p/a.jpg")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_ne!(now, bytes, "written over the original");
        let middle = &whole.as_bytes()[whole.len() / 2 - 24..whole.len() / 2 + 24];
        assert!(crate::binary::find(&bytes, middle).is_some(), "the file made for the test");
        assert!(crate::binary::find(&now, middle).is_none(), "GImage:Data is still in the file written over the original");
    }

    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    /// Two Save copy give one copy, updated, made from the original with all the objects; a copy
    /// deleted between them gives a new one with the first free name, said to be gone.
    #[test]
    fn copy_updated() {
        let (dir, store, original) = place("copy");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut doc = Doc::new(64, 48, None);
        doc.objects.push(cover(-10.0));
        let (first, mark) = save(&rt, &store, &doc, false, None, None);
        assert_eq!((first.send, first.target.as_str()), (Send::Create, "p/a (edited).jpg"));
        doc.objects.push(cover(10.0));
        let (second, mark) = save(&rt, &store, &doc, false, Some(first.bytes.clone()), Some(mark));
        assert_eq!((second.send, second.target.as_str(), second.gone), (Send::Again, "p/a (edited).jpg", false));
        assert_eq!(names(&dir.join("p")), ["a (edited).jpg", "a.jpg"]);
        // The copy is the original with both boxes, as one save from it makes it.
        let direct = crate::edit::save::save(&doc, &Original::with_meta_of(crate::decode::decode_full(&original, "a.jpg").unwrap(), &original, "a.jpg"), &original, "a.jpg", "edited", &[], &crate::decode::usvg_options()).unwrap();
        assert_eq!(std::fs::read(dir.join("p/a (edited).jpg")).unwrap(), direct.data);
        std::fs::remove_file(dir.join("p/a (edited).jpg")).unwrap();
        let (third, _) = save(&rt, &store, &doc, false, Some(second.bytes.clone()), Some(mark));
        assert_eq!((third.send, third.target.as_str(), third.gone), (Send::Create, "p/a (edited).jpg", true));
        // Changed by another program: a new copy beside it, the changed one left alone.
        std::fs::write(dir.join("p/a (edited).jpg"), b"changed").unwrap();
        let (fourth, _) = save(&rt, &store, &doc, false, Some(third.bytes.clone()), Some(Written::of("p/a (edited).jpg".into(), &make(&third, "a.jpg").unwrap())));
        assert_eq!((fourth.target.as_str(), fourth.gone), ("p/a (edited 2).jpg", true));
        assert_eq!(std::fs::read(dir.join("p/a (edited).jpg")).unwrap(), b"changed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two Overwrite in a row on a JPEG: the file is the original with all the changes,
    /// compressed once from it (as one save from the original makes it, at its quality 80), and
    /// in the trash only the original, once.
    #[test]
    fn overwritten_twice() {
        let (dir, store, original) = place("over");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut doc = Doc::new(64, 48, None);
        doc.objects.push(cover(-10.0));
        let (first, mark) = save(&rt, &store, &doc, true, None, None);
        assert_eq!(first.send, Send::Keeping);
        doc.objects.push(cover(10.0));
        let (second, _) = save(&rt, &store, &doc, true, Some(first.bytes.clone()), Some(mark));
        assert_eq!(second.send, Send::Again);
        let direct = crate::edit::save::save(&doc, &Original::with_meta_of(crate::decode::decode_full(&original, "a.jpg").unwrap(), &original, "a.jpg"), &original, "a.jpg", "edited", &[], &crate::decode::usvg_options()).unwrap();
        let now = std::fs::read(dir.join("p/a.jpg")).unwrap();
        assert_eq!(now, direct.data);
        assert_eq!(crate::encode::jpeg_quality::of(&now).map(|q| q.0), Some(80));
        let trash = dir.join("p").join(crate::source::TRASH_DIR);
        let trashed: Vec<Vec<u8>> = walk(&trash).iter().filter(|p| p.extension().is_some_and(|e| e == "jpg")).map(|p| std::fs::read(p).unwrap()).collect();
        assert_eq!(trashed, [original]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Save in another format cancelled, or closed after its save failed: the page stays, with its
    /// changes still to save; only a file written closes it, and only once.
    #[test]
    fn save_as_closes_only_once_saved() {
        let mut w = page(false);
        w.doc.objects.push(cover(9.0));
        assert!(w.changed());
        w.saving_as = true;
        assert!(!w.save_as_ended(false), "cancelled: the page stays");
        assert!(w.changed() && w.doc.objects.len() == 2, "the drawing and its changes kept");
        assert!(!w.saving_as);
        // A save that failed leaves Save in another format open: nothing ends; then cancelled.
        w.saving_as = true;
        assert!(!w.save_as_ended(false));
        assert!(w.changed());
        w.saving_as = true;
        assert!(w.save_as_ended(true), "the file written: the page closes");
        assert!(!w.save_as_ended(true), "once: a later save elsewhere does not close it");
    }

    /// Save as… from the editor opened from the viewer does, once saved, as from the viewer
    /// (`convert::viewer_after`); from the grid, or for a new image, not. Either way where the
    /// image is.
    #[test]
    fn save_as_page_from_the_viewer() {
        let (dir, store, _) = place("save-as-page");
        let mut w = page(false);
        w.place = Some(crate::edit_page::Place { store, base: "sftp://u@server/".into() });
        let from_viewer = w.save_as_page(true);
        assert!(from_viewer.from_viewer);
        assert_eq!(from_viewer.path, "p/a.jpg");
        assert_eq!(from_viewer.place.map(|p| p.base).as_deref(), Some("sftp://u@server/"));
        assert!(!w.save_as_page(false).from_viewer, "from the grid");
        w.new = true;
        assert!(!w.save_as_page(true).from_viewer, "a new image is not the one the viewer shows");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A page with a box drawn, its copy `p/a (edited).jpg` sent and the document marked saved
    /// (as `edit_confirm` leaves it); `closing`: Save… chosen in the question on closing.
    fn page(closing: bool) -> Window {
        let mut w = Window::new("p/a.jpg".into(), Default::default(), super::super::Tool::Select);
        let mut h = crate::edit::history::History::new(Doc::new(64, 48, None));
        w.doc.objects.push(cover(0.0));
        h.push(w.doc.clone());
        h.saved(w.doc.clone());
        (w.history, w.closing) = (Some(h), closing);
        w.copy.start("p/a (edited).jpg".into());
        w
    }

    /// Issue #79: Save… on closing closes the page once the copy is written, and only then; a save
    /// from the toolbar leaves it open; one that failed leaves it open with something to save.
    #[test]
    fn closes_after_save_on_closing() {
        let copy = "p/a (edited).jpg";
        let mut w = page(true);
        assert!(!w.saved_to("p/other.jpg", true), "another file's save");
        assert!(w.closing);
        assert!(w.saved_to(copy, true));
        let mut w = page(false);
        assert!(!w.saved_to(copy, true), "Save copy from the toolbar");
        assert!(!w.changed());
        let mut w = page(true);
        assert!(!w.saved_to(copy, false), "failed");
        assert!(w.changed() && !w.closing, "the changes stay to save");
        assert!(!w.saved_to(copy, true), "a later save from the toolbar (Try again)");
        // Changed again while the copy was being written: the page stays, closing asks.
        let mut w = page(true);
        w.doc.objects.push(cover(9.0));
        assert!(!w.saved_to(copy, true) && w.changed());
    }

    /// Issue #86: a save that failed is not the file written. Without a copy before, the next
    /// save makes a new one (the button says Save copy); after one that went well, the next updates
    /// that one. The order of the messages: the file made (`made`), then the end of sending.
    #[test]
    fn failed_save_leaves_the_mark_before() {
        let copy = "p/a (edited).jpg";
        let mut w = page(false);
        w.copy.made(Written::of(copy.into(), b"first"));
        assert!(!w.saved_to(copy, false));
        assert!(w.copy.done.is_none(), "no copy written");
        assert!(w.changed(), "the changes stay to save");
        // Try again on a phone or a server sends the same file: now it is the copy.
        assert!(!w.saved_to(copy, true));
        assert_eq!(w.copy.done.as_ref().map(|m| m.sha), Some(sha256(b"first")));
        // A second save to the same copy fails: the first stays the copy written.
        w.copy.start(copy.into());
        w.copy.made(Written::of(copy.into(), b"second"));
        assert!(!w.saved_to(copy, false));
        assert_eq!(w.copy.done.as_ref().map(|m| (m.path.as_str(), m.sha)), Some((copy, sha256(b"first"))));
        // An Overwrite that fails: nothing written over the original, the copy as it was.
        w.overwritten.start("p/a.jpg".into());
        assert!(!w.saved_to("p/a.jpg", false));
        assert!(w.overwritten.done.is_none());
        assert_eq!(w.copy.done.as_ref().map(|m| m.sha), Some(sha256(b"first")));
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(dir).map(|r| r.flat_map(|e| { let p = e.unwrap().path(); if p.is_dir() { walk(&p) } else { vec![p] } }).collect()).unwrap_or_default()
    }
}
