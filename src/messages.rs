//! What the loader and the other threads send back (`Msg`): one method per message type, called by
//! `App::receive`.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use eframe::egui;

use crate::address::{AddressForm, without_password};
use crate::address_log::for_log;
use crate::{App, devices, source, update, version};
use crate::loader::Msg;
use crate::source::Listing;
use crate::listing::Arrival;

mod read;
mod save;

/// Seconds between attempts on a phone that shows no storage (like the device check).
const RETRY_SECS: f64 = 2.0;

/// Items whose deletion is under way, for the status bar (`left`), and the folders to read again
/// once they are all told (`relist`, `App::relist_deleted`). On a share of the network, the
/// deletion waited for and those given up (`share_wait`).
#[derive(Default)]
pub(crate) struct Deleting {
    pub(crate) left: usize,
    pub(crate) relist: std::collections::BTreeSet<String>,
    pub(crate) emptying: crate::emptying::Emptying,
    /// The box with the items done and Cancel, of a deletion that copies them.
    pub(crate) shown: Option<crate::deletion_box::DeletionBox>,
    pub(crate) wait: Option<crate::share_wait::DeletionWait>,
    pub(crate) late: crate::share_wait::Late,
    /// Items deleted while a reading of their folder was on its way (`App::deleted_while_read`).
    pub(crate) read_before: crate::listing::ReadBefore,
    /// Where the last deletion started, and the name of that place then (D458): with the disk pulled out the left
    /// panel has it no more. Kept as the place is left.
    pub(crate) place: Option<(String, String)>,
}

/// A deletion done goes into `deleted`, out of the listings with those after it (audit 1.8);
/// any other message is handled after them, but those that keep them held (`keeps_deletions`).
fn held_back(deleted: &mut Vec<(String, source::Deletion)>, msg: Msg) -> Option<Msg> {
    match msg {
        Msg::Deleted(path, how, Ok(())) => {
            deleted.push((path, how));
            None
        }
        msg => Some(msg),
    }
}

/// Messages handled with the deletions still held back, which stay together: what the loader read
/// of a file, by its place in the listing of its generation, still the one in place (taking the
/// deletions out moves what it gave to the new places, and starts a new generation that drops
/// those that come after), the watcher's event, which only sets when to read the folder again, and
/// the devices plugged in, as long as the open folder stays: when its device goes, another source
/// opens, where the paths of the deletions are other items (audit 27/11 F.9), so they go first.
/// A thumbnail between two deletions, or the event of each local file deleted, rebuilt the listing
/// once more each, with the thumbnails on their way dropped and asked again (LR, 6/12: 35 times
/// for 40 local files deleted, and `many_removed_in_one_go` failing by chance).
fn keeps_deletions(app: &App, msg: &Msg) -> bool {
    match msg {
        Msg::Loaded { .. } | Msg::Meta { .. } | Msg::Info { .. } | Msg::Pixels { .. } | Msg::Mesh { .. } | Msg::Drawing { .. } | Msg::Changed | Msg::Network(_) => true,
        Msg::Devices(d) => !app.open_device_gone(d),
        _ => false,
    }
}

impl App {
    pub(crate) fn receive(&mut self, ctx: &egui::Context) {
        // The compositor took the image the viewer offered on Wayland (#430): not a message of the
        // loader's channel, it is told by the thread of the Wayland queue.
        self.copy_image_back(ctx);
        // The deletions done in a row, taken out of their listings together (audit 1.8), before
        // any other message, which comes after them as before, but those that keep them held.
        let mut deleted = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            let Some(msg) = self.of_this_source(msg).and_then(|msg| held_back(&mut deleted, msg)) else { continue };
            if !keeps_deletions(self, &msg) {
                self.on_deleted_ok(std::mem::take(&mut deleted));
            }
            match msg {
                Msg::Listed(base, dir, r) => self.on_listed(ctx, &base, dir, r),
                Msg::At(..) => {}
                Msg::Loaded { generation, index, thumb, image, halves } if generation == self.generation => self.on_loaded(ctx, index, thumb, image, halves),
                Msg::Meta { generation, index, meta } if generation == self.generation => self.on_meta(index, meta),
                Msg::Info { generation, file, info } if generation == self.generation => self.on_info(file, info),
                Msg::Pixels { of, found, sort } => self.on_pixels(&of, found, sort),
                Msg::Mesh { generation, index, mesh } if generation == self.generation => self.on_mesh(index, mesh),
                Msg::Drawing { generation, index, drawing } if generation == self.generation => self.on_drawing(index, drawing),
                Msg::Loaded { .. } | Msg::Meta { .. } | Msg::Info { .. } | Msg::Mesh { .. } | Msg::Drawing { .. } => {} // folder has changed in the meantime
                // Counted from the first event, not the last: a copy into a subfolder sends one for
                // every file, and the folder was read again only when the copy ended.
                Msg::Changed => _ = self.changed_at.get_or_insert_with(|| ctx.input(|i| i.time) + 0.3),
                Msg::Deleted(path, how, r) => self.on_deleted(path, how, r),
                Msg::Deleting(n) => self.deleting.left += n,
                Msg::Emptied(trash) => self.on_trash_emptied(&trash),
                Msg::Unseen(p, r) => self.on_unseen(&p, r),
                Msg::TrashItems(paths) => self.on_trash_items(paths),
                Msg::Restored(path, r) => self.on_restored(path, r),
                Msg::Renamed(old, r) => self.on_renamed(old, r),
                Msg::MadeFolder(path, r) => self.on_made_folder(path, r),
                Msg::PasteCheck(check, r) => self.on_paste_check(check, r),
                Msg::Pasted(gone, r) => self.on_pasted(ctx, gone, r),
                Msg::Mounted(r) => self.on_mounted(ctx, r),
                Msg::Open(address) => self.on_open(ctx, address),
                Msg::Home(base, r) => self.on_home(base, r),
                // Shown in a window only when asked from the Help menu (the window is open).
                // To the page that asked for it, the editor or Save as… (#200).
                Msg::Original(asked, r) => self.on_original(ctx, asked, r),
                Msg::EditRead(asked, bytes, seen) => self.on_edit_read(asked, bytes, seen),
                Msg::EditCopy(asked, r) => self.on_edit_copy(ctx, asked, r),
                Msg::EditOffered(n, r) => self.on_edit_offered(n, r),
                Msg::EditPicked(asked, r) => self.on_edit_picked(ctx, asked, r),
                Msg::ClipImage(r) => self.on_clip_image(ctx, r),
                Msg::ImageCopied(copied) => self.on_image_copied(ctx, copied),
                Msg::Animated(path) => _ = self.animated.insert(path),
                Msg::Paged(path, pages) => self.on_paged(&path, pages),
                Msg::TurnLooked(number, names) => self.on_turn_looked(number, names),
                Msg::RealName(path, real) => self.real_names.extend([(path, real)]),
                Msg::Frames(path, seq) => self.on_frames(path, seq),
                #[cfg(feature = "pdf")]
                Msg::Pdf(got) => self.on_pdf_read(ctx, got),
                #[cfg(feature = "print")]
                Msg::PrintPreparing(n) => self.on_print_preparing(n),
                #[cfg(feature = "print")]
                Msg::PrintCounted(job) => self.on_print_counted(ctx, *job),
                #[cfg(feature = "print")]
                Msg::Printed(outcome) => self.on_printed(ctx, outcome),
                Msg::Subtitles(path, copies) => self.on_subtitles(path, copies),
                Msg::Motion(path, video) => _ = self.motion.read.insert(path, video),
                Msg::Pano(path, pano) => self.on_pano(path, pano),
                Msg::EditPrepared(asked, r) => self.on_edit_prepared(asked, r),
                Msg::EditWritten(asked, mark, over) => self.on_edit_written(asked, mark, over),
                Msg::Held(base, path, halved) => self.on_held(ctx, &base, path, halved),
                Msg::Encoded(generation, r) => self.convert_encoded(ctx, generation, r),
                Msg::Saved(base, asked, r) => self.on_saved(ctx, &base, &asked, r),
                Msg::Exported(r) => self.on_exported(ctx, r),
                Msg::Crypt(ended) => self.on_crypt(*ended),
                Msg::OriginalsLeft(left) => self.crypt.left.found(left),
                Msg::OriginalsKept(kept) => self.on_originals_kept(&kept),
                Msg::Compared(r) => self.on_compared(r),
                Msg::Prepared(base, path, of, r) => self.on_prepared(&base, path, of, r),
                Msg::Replaced(base, path, r) => self.on_replaced(ctx, &base, path, r),
                Msg::NotReplaced(kept) => self.on_not_replaced(ctx, kept),
                Msg::Renewed(base, store) => self.on_renewed(base, store),
                Msg::KeptSaved(file, to, r) => self.on_kept_saved(&file, &to, r),
                Msg::Forgotten(paths) => self.on_forgotten(paths),
                Msg::NoNewWindow => self.error = Some(self.i18n.t("new-window-failed")),
                Msg::Purged(purged) => self.on_purged(&purged),
                Msg::PhoneLeft(said) => self.on_phone_left(ctx, &said),
                Msg::CutShort(names) => self.save_cut_told(&names),
                Msg::Update(r) => self.on_update(r),
                Msg::Devices(d) => self.on_devices(ctx, d),
                Msg::Network(shares) => self.on_network(shares),
            }
        }
        self.on_deleted_ok(deleted);
    }

    /// A new file written, `asked` for in the place `base`, or not: by Extract, the pages of a PDF or
    /// the OCR (`on_extracted`), or else by Save as… (`convert_saved`).
    fn on_saved(&mut self, ctx: &egui::Context, base: &str, asked: &str, r: Result<String, source::Error>) {
        // A new PDF opens as any other, not where and as large as one deleted that had its name
        // (PDFZOOM): here, before either of the two, so that no way of writing a file is left out.
        #[cfg(feature = "pdf")]
        if let Ok(path) = &r {
            self.pdf.places.remove(path);
        }
        if !self.on_extracted(ctx, base, asked, &r) {
            self.convert_saved(base, asked, r);
        }
    }

    /// The thumbnail cache emptied: the folder open is read again.
    fn on_purged(&mut self, purged: &str) {
        log!("{purged}");
        self.refresh();
    }

    /// `msg`, out of its `Msg::At`; `None` when it is about paths of a source left meanwhile,
    /// where they are other items (audit 27/11 F.9).
    fn of_this_source(&mut self, msg: Msg) -> Option<Msg> {
        match msg {
            Msg::At(base, m) if base != self.base => {
                self.answer_of_place_left(&base, &m);
                if !self.failed_on_place_left(&base, &m) {
                    log!("dropped, of a source left: {}", without_password(&base));
                }
                None
            }
            Msg::At(_, m) => Some(*m),
            m => Some(m),
        }
    }

    /// The error `m` of a deletion, a Restore, a Rename or a New folder on a phone or a server (on
    /// Windows a disk too), come after the home folder opened in its place: said over the sentence of
    /// that folder, while the bar shows it (`say_failed`; Piero, 27/12). Of any other place left it
    /// stays unsaid (`false`), and so does a deletion on a share out of reach, which has its own words
    /// (`share_wait`).
    fn failed_on_place_left(&mut self, base: &str, m: &Msg) -> bool {
        let share = !base.contains("://");
        let (path, (id, detail)) = match m {
            Msg::Deleted(path, _, Err(e)) if !crate::fault::cancelled(&e.1) && !(share && crate::fault::unreached(cfg!(windows), &e.1)) => (path, e),
            Msg::Restored(path, Err(e)) if e.0 != "error-exists" => (path, e),
            Msg::Renamed(path, Err(e)) | Msg::MadeFolder(path, Err(e)) => (path, e),
            _ => return false,
        };
        let at = [crate::navigation::shown(base, path)];
        if self.home_said_of(&at).is_none() {
            return false;
        }
        log!("{path:?} of the place left: ERROR {id} {detail}");
        let gone = matches!(m, Msg::Deleted(..)) && crate::fault::gone(detail);
        let failed = if gone { self.i18n.fault(crate::fault::Kind::NotFound, Some(source::shown(path))) } else { self.deletion_said(&at[0], path, id, detail) };
        self.say_failed(&at, failed);
        true
    }

    /// Why `path`, of the address `at`, was not deleted (`deletion_failed`), and with the disk pulled out during the
    /// deletion of many files how many of them were not (D458).
    fn deletion_said(&self, at: &str, path: &str, id: &str, detail: &str) -> String {
        let why = self.i18n.deletion_failed(path, id, detail);
        let Some(n) = crate::stick::how_many(detail) else { return why };
        let place = self.deleting.place.as_ref().filter(|(root, _)| crate::place_watch::under(root, at));
        let folder = place.map_or_else(|| self.folder_called(&source::parent(at)), |(_, name)| name.clone());
        format!("{why}\n{}", self.i18n.t_plain("delete-not-done-unreached", &[("n", &n.to_string()), ("name", source::name(path)), ("folder", &folder)]))
    }

    /// What an error of the listing of `dir` asks for: a confirmation, a password, another
    /// folder. `true`: the listing is dropped (another folder opens instead).
    fn listing_error(&mut self, dir: &str, r: &mut Result<Listing, source::Error>) -> bool {
        // Said in the window that asks about it: not in the bar too, nor after Cancel (Piero, 20/11).
        if let Err((id, detail)) = r
            && dir == self.dir
            && crate::error_bar::said_in_window(id, self.host_question.is_some() || crate::ftp::unknown().is_some() || crate::sftp::unknown().is_some(), self.open_address.is_some())
        {
            self.lasting_closed = Some(self.i18n.error(id, detail));
        }
        match r {
            Err(("error-device-kde" | "error-device-kde-back", _)) => self.kiod_ask = true,
            // The question about the first server refused; asked, it stays until answered.
            Err((id @ ("error-host-unknown" | "error-cert-unknown"), _)) => {
                if self.host_question.is_none() {
                    self.host_question = crate::host_question::Question::of(id);
                }
                self.host_ask = self.host_question.is_some();
            }
            // A server that refused the login: File > Open location asks for the password.
            Err((id @ ("error-login" | "error-login-ssh"), detail)) if dir == self.dir && self.open_address.is_none() => {
                self.open_address = AddressForm::for_password(&crate::navigation::shown(&self.base, &self.dir));
                if let Some(f) = &mut self.open_address {
                    f.refused = Some(self.i18n.error(id, detail));
                    f.enter_saves = crate::servers::find(&crate::navigation::shown(&self.base, &self.dir)).is_some();
                }
            }
            // A server's folder that is gone (moved, deleted, reopened at startup): the saved
            // server's folder instead, or the server's starting folder.
            Err((crate::source::NOT_FOUND, _)) if dir == self.dir && !dir.is_empty() && self.base.contains("://") => {
                let saved = crate::servers::find(&crate::navigation::shown(&self.base, &self.dir)).map(|s| s.folder.trim().trim_matches('/').to_string());
                let back = saved.filter(|f| !f.is_empty()).map(|f| format!("{f}/")).filter(|f| *f != dir);
                log!("folder {dir:?} gone: {back:?}");
                match back {
                    Some(f) => self.set_dir(f),
                    None => {
                        self.set_dir(String::new());
                        if let Some(loader) = &self.loader {
                            loader.home();
                        }
                    }
                }
                return true;
            }
            // A saved key that does not open: the server manager on that server, to fix it, with
            // the message inside it, over the fields of that server. Not in the bar too, as a
            // login refused (Piero, 21/11, the rule of 20/11): closed there while it lasts.
            Err((id, detail)) if *id == "error-key-failed" && dir == self.dir && self.server_manager.is_none() => {
                let address = crate::navigation::shown(&self.base, &self.dir);
                let problem = self.i18n.error("error-key-failed-open", detail);
                let opened = self.open_server_manager(None, |f| {
                    f.choose(f.servers.iter().position(|s| crate::servers::find(&address).is_some_and(|found| found == *s)));
                    f.key_problem = f.chosen.map(|i| (i, problem.clone()));
                });
                // The master password asked first: the message stays in the bar.
                if opened {
                    *id = "error-key-failed-open";
                    self.lasting_closed = Some(problem);
                }
            }
            _ => {}
        }
        false
    }

    fn on_listed(&mut self, ctx: &egui::Context, base: &str, dir: String, r: Result<Listing, source::Error>) {
        // From the source left: the folder of the same path ("" of two servers) of the one open
        // would take it (audit 1.2). Before anything else, as its reading being over.
        if base != self.base {
            log!("listing {dir:?} of {:?}, a source left: dropped", without_password(base));
            return;
        }
        if r.is_ok() {
            crate::address_log::opened(base, &dir);
        }
        let base = without_password(base);
        match &r {
            Ok(l) => log!("listing {dir:?} of {base:?}: {} folders, {} images", l.dirs.len(), l.files.len()),
            Err(e) => {
                log!("listing {dir:?} of {base:?}: ERROR {e:?}");
                // The reason also when the line above cannot name the place (`address_log`).
                log!(told: "listing not read: {}, {:?}", e.0, crate::fault::recognise(&e.1).map(|k| k.0));
                crate::address_log::log_cause(&e.1);
            }
        }
        self.listing_pending.remove(&dir);
        #[cfg(test)]
        crate::folder_gone::tests::LISTED.set(crate::folder_gone::tests::LISTED.get() + 1);
        let r = self.without_deleted(&dir, r);
        // The mark of this reading goes before another starts, which keeps its own: it went
        // after, and the next listing came in without the files followed (audit 1.3).
        self.relisting.remove(&dir);
        if self.relist_again.remove(&dir) {
            self.relist(dir.clone());
        }
        // A phone that said it was disconnected: a new session, the folder read again once (#40).
        if self.phone_listed(&dir, &r) {
            return;
        }
        if self.moved_to_failed(ctx, &dir, &r) {
            return;
        }
        self.listing_came(&dir);
        if self.network_listed(&dir, &r) || self.stopped_trash_listed(&dir, &r) || self.folder_gone(ctx, &dir, &r) {
            return;
        }
        let mut r = r;
        let cut_short = r.as_mut().map(|l| std::mem::take(&mut l.cut_short)).unwrap_or_default();
        if let Ok(l) = &mut r {
            // What View > Show leaves out is taken all the same: Save frame… of a video wrote
            // over the photo with its name beside it (audit 6/12 F.1, `convert_free`).
            let shown = |f: &source::File| self.settings.show.allows(&f.path) || self.names.asked.as_ref() == Some(&f.path);
            l.unseen.extend(l.files.iter().filter(|f| !shown(f)).map(|f| source::name(&f.path).to_string()));
            l.files.retain(shown);
            self.put_in_order(&dir, l);
            self.filter_arrived(&dir, l);
            #[cfg(feature = "shots")]
            if self.base.starts_with("mtp://") && !dir.is_empty() {
                crate::shots::phone_folders(&mut l.dirs);
            }
        }
        if self.listing_error(&dir, &mut r) {
            return;
        }
        if self.use_mount(ctx, &dir, &r) {
            return;
        }
        if r.is_ok() && crate::mtp::taken_from_gvfs() {
            // Something to know once, not a state: it goes after a while (Piero, 21/11/2026).
            self.status.status_note = Some(self.i18n.t("status-taken-from-gvfs"));
            self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
        }
        if dir == self.dir {
            let no_storage = match &r {
                Err((id, _)) => matches!(*id, "error-no-storage" | "error-no-device" | "error-not-ready"),
                Ok(l) => l.dirs.is_empty() && l.files.is_empty() && self.phone_root(&dir).is_some(),
            };
            self.retry_at = no_storage.then(|| ctx.input(|i| i.time) + RETRY_SECS);
        }
        let r = r.map_err(|(id, detail)| self.listing_said(&dir, id, &detail));
        let select = if self.editor.is_some() { None } else { self.select_after.as_deref() };
        match r {
            Ok(l) => match crate::listing::arrival(self.listings.get(&dir), &l, select) {
                Arrival::Swap => self.swap_listing(&dir, l),
                Arrival::Keep => log!("listing {dir:?} as before"),
                Arrival::Insert => self.insert_listing(&dir, Ok(l)),
            },
            r => self.insert_listing(&dir, r),
        }
        self.let_go_listings(ctx);
        // After the files followed: the viewer and the selection already on their file by then.
        if dir == self.dir {
            self.start_found();
            self.pixels_again();
        }
        self.save_cut_said(&dir, &cut_short);
    }

    /// The file asked to be shown at the start (`start`: an image opened, or the one in the viewer
    /// at F5) in the listing of the open folder: the viewer opens on it, and it is selected. Hidden by
    /// the filter, the filter closes.
    pub(crate) fn start_found(&mut self) {
        let Some(start) = self.start.take() else { return };
        let place = |l: &Listing| l.files.iter().position(|f| f.path == start).map(|i| (l.dirs.len(), i));
        let here = |app: &Self| app.listings.get(&app.dir).and_then(|r| r.as_ref().ok()).and_then(place);
        let mut found = here(self);
        if found.is_none() && self.whole_listing().and_then(place).is_some() {
            self.close_filter();
            found = here(self);
        }
        self.marks_shown();
        // After Refresh the image may have changed position or be gone:
        // images already loaded by position are no longer valid.
        if self.viewing.is_some() && self.viewing != found.map(|(_, i)| i) {
            self.drop_images();
        }
        self.viewing = found.map(|(_, i)| i);
        if let Some((ndirs, i)) = found {
            self.selected = ndirs + i;
            self.cursor = true;
            self.scroll_to_selected = true;
        }
        // An encrypted file asks its password, over the grid (#19), also when Show leaves it out.
        let there = || matches!(self.listings.get(&self.dir), Some(Ok(l)) if l.unseen.iter().any(|n| n == source::name(&start)));
        if crate::decode::is_encrypted(&start) && (found.is_some() || there()) {
            self.viewing = None;
            self.open_decrypt(Some(start));
        }
    }

    /// Items deleted, out of their listings together (audit 1.8: the listing was copied once for
    /// each).
    fn on_deleted_ok(&mut self, done: Vec<(String, source::Deletion)>) {
        if done.is_empty() {
            return;
        }
        // An emptied trash going away comes as one more: never below zero. The late answers of a
        // deletion given up are not counted (`share_wait`).
        let late = done.iter().filter(|(path, _)| self.came_late(path, true)).count();
        self.deleting.left = self.deleting.left.saturating_sub(done.len() - late);
        if late < done.len() {
            self.deletion_answered();
        }
        let items: Vec<(String, bool)> = done.iter().map(|(path, how)| (path.clone(), *how == source::Deletion::TrashFolder)).collect();
        let on_their_way = self.listing_pending.clone();
        self.deleted_while_read(&items, &on_their_way);
        self.remove_items(&items);
        for (path, _) in done {
            log!("deleted {path:?}");
            self.dup_deleted(&path);
            // An emptied trash, or an Android trashed file gone: its folder may have no trash left.
            self.deleting.emptying.trash.take_if(|t| *t == path);
            if source::is_trash(&path) || source::android_trashed(source::name(&path)).is_some() {
                self.deleting.relist.insert(source::parent(&path));
            }
        }
        // Read already by the window leaving the trash (`remove_items`): not twice (#437). One on
        // its way from before would show the trash again: read once more after it.
        let pending = &self.listing_pending;
        self.deleting.relist.retain(|d| on_their_way.contains(d) || !pending.contains(d));
        self.relist_deleted();
    }

    /// The folders of trashes emptied and Android's files deleted (`Deleting::relist`), read again once no
    /// deletion is left under way: one listing each, from the disk as it is then. They were read
    /// after each file, on a phone a listing per file between the deletions (AD).
    fn relist_deleted(&mut self) {
        if self.deleting.left == 0 {
            for dir in std::mem::take(&mut self.deleting.relist) {
                self.relist(dir);
            }
        }
    }

    fn on_deleted(&mut self, path: String, how: source::Deletion, r: Result<(), source::Error>) {
        match (path, how, r) {
            (path, how, Ok(())) => self.on_deleted_ok(vec![(path, how)]),
            (path, _, Err((id, detail))) => {
                log!("delete {path:?}: ERROR {id} {detail}");
                // The loader stops at the first error: the others will not come; after No to
                // Windows' question on a file too big for its Recycle Bin it goes on (#432 b), and
                // that file only stays where it is, nothing said. That of a deletion given up
                // (`share_wait`) is not of the one under way.
                let cancelled = crate::fault::cancelled(&detail);
                let (mut emptying, under_way) = (None, self.deleting.left > 0);
                let late = self.came_late(&path, false);
                if !late {
                    self.deleting.left = if cancelled { self.deleting.left.saturating_sub(1) } else { 0 };
                    self.deletion_answered();
                    emptying = self.deleting.emptying.trash.take_if(|_| under_way && !cancelled);
                    if let Some(trash) = &emptying {
                        self.read_trash_left(trash);
                    }
                    self.relist_deleted();
                }
                if cancelled || late && self.not_deleted_here(&path, &detail) {
                    return;
                }
                // A share of the network out of reach (on Windows "not found"): not the file gone.
                let folder = source::parent(&path);
                if crate::fault::unreached(cfg!(windows), &detail) && self.on_network_share(&folder) {
                    self.error = Some(self.i18n.error(source::NETWORK_UNREACHED, &self.display(&folder)));
                    return;
                }
                // Gone already (deleted by another program, and the watcher did not tell, #207):
                // said with its name, and its folder read again, which takes it from the grid.
                let gone = crate::fault::gone(&detail).then(|| self.i18n.fault(crate::fault::Kind::NotFound, Some(source::shown(&path))));
                if let Some(trash) = emptying {
                    let why = gone.unwrap_or_else(|| self.i18n.error(id, &detail));
                    return self.say_emptying_stopped(trash, &why);
                }
                if let Some(gone) = gone {
                    // Not marked any more: Delete again would ask for it first, and stop there.
                    self.marked.remove(&path);
                    self.say_failed(&[self.display(&path)], gone);
                    self.relist(source::listed_in(&path));
                    return;
                }
                let at = self.display(&path);
                let said = self.deletion_said(&at, &path, id, &detail);
                self.say_failed(&[at], said);
            }
        }
    }

    fn on_trash_items(&mut self, paths: Vec<String>) {
        // A RAW photo's sidecars go back with it (`sidecar_follow::restore`).
        let paths = crate::sidecar_follow::without_sidecars(paths);
        log!("restore all: {} items", paths.len());
        self.delete_restore.restore_queue.extend(paths);
    }

    fn on_restored(&mut self, path: String, r: Result<String, source::Error>) {
        match (path, r) {
            (path, Ok(to)) => {
                log!("restored {path:?} -> {to:?}");
                self.delete_restore.restore_busy = false;
                self.listings.retain(|k, _| !(to.ends_with('/') && k.starts_with(&to)));
                self.remove_item(&path, false);
                // Maybe in place of another.
                #[cfg(feature = "pdf")]
                self.pdf.forget_place(&to);
                self.relist(source::parent(&to));
            }
            (path, Err(("error-exists", there))) => {
                log!("restore {path:?}: name taken by {there:?}");
                self.delete_restore.restore_busy = false;
                self.delete_restore.restore_conflict = Some((path, there));
            }
            (path, Err((id, detail))) => {
                log!("restore {path:?}: ERROR {id} {detail}");
                // What it was to replace may be there under another name (`restore_over::show`).
                self.relist(source::restore_place(&path).0);
                self.delete_restore.restore_busy = false;
                self.delete_restore.restore_queue.clear();
                self.say_failed(&[self.display(&path)], self.i18n.error(id, &detail));
            }
        }
    }

    fn on_renamed(&mut self, old: String, r: Result<String, source::Error>) {
        match (old, r) {
            (old, Ok(new)) => {
                log!("renamed {old:?} -> {new:?}");
                self.renamed(&old, &new);
            }
            (old, Err((id, detail))) => {
                log!("rename {old:?}: ERROR {id} {detail}");
                self.say_failed(&[self.display(&old)], self.i18n.error(id, &detail));
            }
        }
    }

    fn on_paste_check(&mut self, check: u64, r: Result<crate::loader::PasteTaken, source::Error>) {
        // A check of a paste no longer open, or asked before the one open: not about this one.
        if self.paste_ask.is_none() || !crate::file_dialogs::paste_check_wanted(check) {
            log!("paste: the answer of an older check dropped");
            return;
        }
        match r {
            Ok((dir, conflicts, files)) => {
                log!("paste: {} names taken", conflicts.len());
                if let Some(ask) = &mut self.paste_ask {
                    (ask.dir, ask.conflicts, ask.files) = (dir, Some(conflicts), files);
                }
            }
            Err((id, detail)) => {
                log!("paste: ERROR {id} {detail}");
                let ask = self.paste_ask.take();
                let at = ask.map(|ask| ask.what.map_or_else(|| self.display(&ask.dir), |(_, to)| crate::navigation::shown(&to.base, &to.dir)));
                self.say_failed(at.as_slice(), self.i18n.error(crate::fault::tried_once(id), &detail));
            }
        }
    }

    fn on_pasted(&mut self, ctx: &egui::Context, gone: Vec<String>, r: Result<(), source::Error>) {
        if self.ending.quit_after_transfer {
            self.quit(ctx);
        }
        let Some((p, cut, base, dir)) = self.transfer.take() else { return };
        log!(
            "pasted: {} moved away, {r:?}; {} files, {} bytes, {:.1} s looking inside folders, {} links to folders left out",
            gone.len(),
            p.files.load(Ordering::Relaxed),
            p.done.load(Ordering::Relaxed),
            p.looked.lock().unwrap(),
            p.links_skipped.lock().unwrap().len()
        );
        let to = crate::navigation::shown(&base, &dir);
        self.undo_after_paste(&p);
        self.moved_away(&base, &gone);
        #[cfg(feature = "pdf")]
        self.pdf.pasted(&p.made.lock().unwrap(), r.is_err().then_some(&*dir));
        if base == self.base {
            self.remove_items(&gone.iter().map(|path| (path.clone(), false)).collect::<Vec<_>>());
            // The open folder, if inside the destination, is read again instead of dropped: dropped,
            // nothing asked for it and its spinner never ended (Downloads during a paste into home).
            let open = self.dir.clone();
            self.listings.retain(|k, _| !(k.starts_with(&dir) && *k != dir && *k != open));
            // A folder moved with links left out stays, emptied around them (#183), and so does one
            // that got something new while it moved (#194), or that holds a file not read (L17 of
            // 2026-11-21): the folders that hold them are read again, not shown as cached.
            let failed = p.failed.lock().unwrap().iter().map(|(f, _)| f.clone()).collect::<Vec<_>>();
            // The files a phone moved one by one left a folder that may have stayed.
            let links = if cut { [p.links_skipped.lock().unwrap().clone(), p.left.lock().unwrap().clone(), p.in_place.lock().unwrap().iter().cloned().collect(), failed].concat() } else { Vec::new() };
            self.reread_left(ctx, p.tops.get().map_or("", |[from, _]| from), &dir, &links);
            // (The destination, and a folder inside it, are read again just below.)
            if !open.starts_with(&dir) && links.iter().any(|l| l.starts_with(open.as_str())) {
                self.relist(open.clone());
            }
            if open != dir && open.starts_with(&dir) {
                self.relist(open);
            }
            // What the paste made in the folder open is selected, the last one (#323).
            if dir == self.dir
                && let Some(last) = p.made.lock().unwrap().last()
            {
                self.select_after = Some(last.clone());
                self.grid_only = self.select_after.clone();
            }
            self.relist(dir);
        }
        // The copy box is gone (`transfer` taken): what is left to say, in a message.
        let told = self.tell_transfer(&p, cut, &to, &r);
        if let Err((id, detail)) = r
            && id != "error-cancelled"
            && !told
        {
            // The disk that went may be the one copied from.
            let at: Vec<String> = [Some(&to), p.from.get()].into_iter().flatten().cloned().collect();
            self.say_failed(&at, self.i18n.error(id, &detail));
        }
    }

    fn on_mounted(&mut self, ctx: &egui::Context, r: Result<String, String>) {
        match r {
            Ok(path) => {
                log!("mounted at {path:?}");
                // Opened straight away: as a local folder, or reopening the disk if the source is remote.
                if self.base == "/" {
                    self.set_dir(format!("{}/", path.trim_matches('/')));
                } else {
                    self.open_source(ctx, &path);
                }
            }
            Err(e) => {
                log!("mount failed: {e}");
                self.error = Some(self.i18n.told_in("error-mount", &e));
            }
        }
    }

    /// A server opened without a folder: its starting folder, if the user is still at the top.
    fn on_home(&mut self, base: String, r: Result<String, source::Error>) {
        log!("home of {base:?}: {r:?}");
        if let Ok(dir) = r
            && base == self.base
            && self.dir.is_empty()
        {
            self.set_dir(dir);
        }
    }

    fn on_open(&mut self, ctx: &egui::Context, address: String) {
        log!(told: "handed over: {}", for_log(&address));
        if let Some(address) = crate::navigation::hold(self.holds_outside(), &mut self.held_open, address)
            && !address.is_empty()
        {
            self.open_outside(ctx, &address);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    pub(crate) fn on_forgotten(&mut self, paths: Vec<String>) {
        let paths: HashSet<String> = paths.into_iter().collect();
        let Some(Ok(l)) = self.listings.get(&self.dir) else { return };
        let gone: Vec<usize> = l.files.iter().enumerate().filter(|(_, f)| paths.contains(&f.path)).map(|(i, _)| i).collect();
        for i in gone {
            self.thumbs.remove(&i);
            self.thumb_state.generated.remove(&i);
        }
        self.thumb_state.thumb_queue_key = None;
    }

    /// The answer of the check before deleting folders, if it is still the one waited for.
    fn on_unseen(&mut self, p: &Arc<std::sync::atomic::AtomicBool>, r: Result<Option<(String, String)>, source::Error>) {
        log!("unseen: {r:?}");
        if let Some(crate::file_dialogs::DeleteCheck::Checking(now)) = &self.delete_restore.delete_check
            && Arc::ptr_eq(now, p)
        {
            self.delete_restore.delete_check = Some(crate::file_dialogs::DeleteCheck::Done(r));
        }
    }

    fn on_update(&mut self, r: Result<Option<update::Ready>, String>) {
        log!("update: {r:?}");
        let note = match &r {
            Ok(Some(ready)) => {
                let found = if ready.in_store() { "update-found-store" } else { "update-found" };
                self.i18n.t_args(found, &[("version", &ready.version)])
            }
            Ok(None) => self.i18n.t_args("update-latest", &[("version", version())]),
            Err(e) => self.i18n.t_args("update-check-failed", &[("detail", &update::error_detail(&self.i18n, e))]),
        };
        if self.update_note.is_some() {
            self.update_note = Some(crate::app_dialogs::UpdateNote { text: note, warning: r.is_err() });
        }
        if let Ok(Some(ready)) = r {
            self.update = Some(ready);
        }
    }

    /// Whether the device of the open folder is not in `d`: a phone opened directly, unplugged, or a
    /// disk, a stick or a mounted phone with one of its folders open, unplugged or unmounted.
    fn open_device_gone(&self, d: &[devices::Device]) -> bool {
        let serial = self.base.strip_prefix("mtp://").map(|s| s.trim_end_matches('/'));
        let has = |devices: &[devices::Device], s: &str| devices.iter().any(|d| d.serial.as_deref() == Some(s));
        let unplugged = serial.is_some_and(|s| has(&self.devices, s) && !has(d, s));
        // The same for a disk, a stick or a mounted phone with one of its folders open: otherwise the
        // grid stayed on the files read before.
        unplugged || self.loader.is_some() && devices::gone_under(&self.devices, d, &self.display(&self.dir))
    }

    fn on_devices(&mut self, ctx: &egui::Context, d: Vec<devices::Device>) {
        #[cfg(test)]
        crate::folder_gone::tests::DEVICES.set(crate::folder_gone::tests::DEVICES.get() + 1);
        log!("devices: {:?}", d.iter().map(|d| &d.path).collect::<Vec<_>>());
        // Open phone unplugged: it disappears altogether, back to home as at startup
        // (otherwise it stayed in the tree with the folders read before).
        let has = |devices: &[devices::Device], s: &str| devices.iter().any(|d| d.serial.as_deref() == Some(s));
        let gone = self.open_device_gone(&d);
        let name = devices::unplugged_name(&self.devices, &d, &self.base, &self.display(&self.dir));
        // The phone of a paste gone: its window, if modal, no longer holds the app (#354).
        if let Some((p, _, base, _)) = &self.transfer
            && base.strip_prefix("mtp://").map(|s| s.trim_end_matches('/')).is_some_and(|s| has(&self.devices, s) && !has(&d, s))
        {
            p.by_phone.unplugged();
        }
        // The last folder of a disk unplugged goes with it: the panel no longer shows it under a
        // disk plugged at the same place (another stick of the same label, audit 27/11 F.12). Not
        // that of a share of the Network block, which is no device.
        let share = |k: &String| self.shares.network.iter().any(|s| s.path == *k);
        self.last_dirs.retain(|k, _| !k.starts_with('/') || k == "/" || d.iter().any(|e| e.path == *k) || share(k));
        // A phone unplugged: its session is broken; whoever still holds it (the clip of a copy, a page,
        // a print) takes the new one when it goes on (`Store::in_use`), as the next opening does
        // (audit 27/11 T.3, #40).
        for s in self.devices.iter().filter_map(|e| e.serial.as_deref()).filter(|s| !has(&d, s)) {
            log!("phone {s}: unplugged, its session forgotten");
            crate::mtp::Phone::forget(s);
        }
        self.devices = d;
        if gone {
            log!("device with the open folder unplugged");
            // Gone with the device: its turns not saved cannot be saved any more (`go_home_lost`).
            // Said as any place out of reach (Piero, 10/12 evening: one phrase for all).
            let name = name.unwrap_or_else(|| self.place_name());
            self.go_home_lost(ctx, &name);
        }
    }
}

/// The error of a picture or a thumbnail as the program keeps it: `loader::with_id`'s
/// `id\u{1}detail` translated here, where the language is; a thumbnail's error that the grid
/// draws as a sign (`grid::too_large_sign`: a model beyond its cap) kept as it is, for the grid
/// to know it; a PDF's without the PDF engine (`pdf::missing`) kept too, for the grid's sign, the
/// viewer's card and the reading again once the engine arrives (`fault::load_error` says it); of
/// an engine that does not start here (`pdf::is_unsafe`) too, for the grid's tooltip;
/// a PDF's that asks a password (`pdf_password::asks`) kept too, for the window that asks it, and
/// in the grid any of a PDF that asks one (`pdf_password::locked`), for its lock (#425).
fn kept_error(i18n: &crate::i18n::I18n, e: String, thumb: bool) -> String {
    if thumb && crate::grid::too_large_sign(&e).is_some() {
        return e;
    }
    #[cfg(feature = "pdf")]
    if crate::pdf::is_missing(&e) || crate::pdf::is_unsafe(&e) || crate::pdf_password::asks(&e) || (thumb && crate::pdf_password::locked(&e)) {
        return e;
    }
    match e.split_once('\u{1}') {
        Some((id, detail)) => i18n.error(id, detail),
        None => e,
    }
}

#[cfg(test)]
mod tests {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::loader::Msg;

    /// #130: a saved key that does not open, after another window changed the master password:
    /// the password asked first, not the server manager on an empty list; the message stays.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn key_failed_after_a_master_password_changed_elsewhere() {
        if own_folder("messages::tests::key_failed_after_a_master_password_changed_elsewhere") {
            return;
        }
        let mut h = crate::server_manager::changed_elsewhere("msg-elsewhere");
        let dir = h.app.dir.clone();
        let mut r: Result<crate::source::Listing, crate::source::Error> = Err(("error-key-failed", "no key".to_string()));
        h.app.listing_error(&dir, &mut r);
        crate::server_manager::password_asked(&h);
        assert!(matches!(r, Err(("error-key-failed", _))), "said as shown in the server manager");
    }

    /// Audit 4.16: the errors of a video's still are kept as they are, untranslated, in the
    /// thumbnails and the viewer's pictures: the slideshow compares them (`mpv::CANNOT_PLAY`,
    /// `slideshow::known_unreadable`); they are said in the language where they are shown.
    #[test]
    fn still_errors_kept_as_they_are() {
        let i18n = crate::i18n::I18n::new("it");
        for e in [crate::mpv::CANNOT_PLAY, crate::mpv::STILL_TIMEOUT, crate::mpv::NO_PICTURE] {
            for thumb in [true, false] {
                assert_eq!(super::kept_error(&i18n, e.to_string(), thumb), e, "thumb {thumb}");
            }
        }
    }

    /// #323: when a paste ends in the folder open, what it made there is selected, the last one
    /// when there are several (Piero, 24/11, W2: the new "Sunset (2).jpg" had to be looked for).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_selects_what_it_made() {
        if own_folder("messages::tests::a_paste_selects_what_it_made") {
            return;
        }
        let mut h = Harness::new(&folder("paste-select", &["a.jpg", "b.jpg", "c.jpg"]));
        h.app.selected = 0;
        let made = |name: &str| format!("{}{name}", h.app.dir);
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        p.made.lock().unwrap().extend([made("c.jpg"), made("b.jpg")]);
        h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.app.tx.send(Msg::Pasted(Vec::new(), Ok(()))).unwrap();
        let b = h.app.files().iter().position(|f| f.path.ends_with("/b.jpg")).expect("b.jpg listed");
        h.until(|a| a.selected == b, "the last item made selected");
    }

    /// Audit N51.1: a paste that ends, or another file renamed, with the viewer open on a picture turned
    /// and not saved: the grid selects that file, the viewer stays where it is with the turn.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_leaves_the_viewer_where_it_is() {
        if own_folder("messages::tests::a_paste_leaves_the_viewer_where_it_is") {
            return;
        }
        let (dir, mut h) = crate::audit_family_1::turned_in_viewer("paste-viewer");
        let at = |a: &crate::App, name: &str| a.files().iter().position(|f| f.path.ends_with(name));
        std::fs::copy(dir.join("b.png"), dir.join("0 pasted.png")).unwrap();
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        p.made.lock().unwrap().push(format!("{}0 pasted.png", h.app.dir));
        h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.app.tx.send(Msg::Pasted(Vec::new(), Ok(()))).unwrap();
        h.until(|a| at(a, "/0 pasted.png").is_some_and(|i| a.selected == i), "the file pasted selected");
        assert_eq!(h.app.viewing, at(&h.app, "/a.png"), "the viewer went to the file pasted");
        assert!(h.app.turn_unsaved(), "the turn lost");
        let (old, new) = (format!("{}b.png", h.app.dir), format!("{}z.png", h.app.dir));
        std::fs::rename(dir.join("b.png"), dir.join("z.png")).unwrap();
        h.app.renamed(&old, &new);
        h.until(|a| at(a, "/z.png").is_some_and(|i| a.selected == i), "the file renamed selected");
        assert!(h.app.viewing == at(&h.app, "/a.png") && h.app.turn_unsaved(), "the viewer went to the file renamed");
        // The one shown renamed: the viewer follows it, still turned.
        let (old, new) = (format!("{}a.png", h.app.dir), format!("{}zz.png", h.app.dir));
        std::fs::rename(dir.join("a.png"), dir.join("zz.png")).unwrap();
        h.app.renamed(&old, &new);
        h.until(|a| a.listing_pending.is_empty() && at(a, "/zz.png").is_some_and(|i| a.selected == i), "the file shown renamed");
        assert!(h.app.viewing == at(&h.app, "/zz.png") && h.app.turn_unsaved(), "the viewer left the file renamed");
    }

    /// Audit 1.17: what the loader read about a file besides its picture is kept for that file
    /// (details, model, drawing, animation, frames, motion, panorama); details, models and
    /// drawings of a generation before the present one are dropped.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn what_was_read_of_a_file_is_kept() {
        if own_folder("messages::tests::what_was_read_of_a_file_is_kept") {
            return;
        }
        let mut h = Harness::new(&folder("read-of-a-file", &["a.png"]));
        let (g, path) = (h.app.generation, h.app.files()[0].path.clone());
        let file = |name: &str| crate::source::File { path: format!("{}{name}", h.app.dir), size: 1, modified: String::new() };
        let (fresh, stale) = (file("fresh.png"), file("stale.png"));
        let mesh = || std::sync::Arc::new(crate::model::parse(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n", "a.obj").unwrap());
        let drawing = || std::sync::Arc::new(crate::cad::Drawing::default());
        let info = || Some(crate::thumb_details::Info::default());
        let pano = crate::pano::Pano { lon0: 0.0, lon_span: 1.0, lat_top: 0.5, lat_span: 1.0, aspect: 2.0, first: crate::pano::View { yaw: 0.0, pitch: 0.0, fov: 1.0 } };
        for msg in [
            Msg::Info { generation: g + 1, file: stale.clone(), info: info() },
            Msg::Mesh { generation: g + 1, index: 0, mesh: mesh() },
            Msg::Drawing { generation: g + 1, index: 0, drawing: drawing() },
        ] {
            h.app.tx.send(msg).unwrap();
        }
        // What the viewer alone shows is kept while it is open (`beside_pictures_go`).
        h.app.viewing = Some(0);
        h.app.receive(&h.ctx.clone());
        assert!(!h.app.thumb_state.thumb_infos.contains_key(&crate::thumb_details::version(&stale)), "details of another generation kept");
        assert!(!h.app.model.meshes.contains_key(&path), "model of another generation kept");
        assert!(!h.app.model.cad.drawings.contains_key(&path), "drawing of another generation kept");
        for msg in [
            Msg::Info { generation: g, file: fresh.clone(), info: info() },
            Msg::Info { generation: g, file: stale.clone(), info: None },
            Msg::Mesh { generation: g, index: 0, mesh: mesh() },
            Msg::Drawing { generation: g, index: 0, drawing: drawing() },
            Msg::Animated(path.clone()),
            Msg::Frames(path.clone(), std::sync::Arc::new(crate::frames::Sequence::TooLarge)),
            Msg::Motion(path.clone(), std::sync::Arc::new(vec![1, 2, 3])),
            Msg::Pano(path.clone(), Some(pano)),
        ] {
            h.app.tx.send(msg).unwrap();
        }
        h.app.receive(&h.ctx.clone());
        assert!(h.app.thumb_state.thumb_infos.contains_key(&crate::thumb_details::version(&fresh)), "details not kept");
        assert!(!h.app.thumb_state.thumb_infos.contains_key(&crate::thumb_details::version(&stale)), "no details kept as some");
        assert!(h.app.model.meshes.contains_key(&path), "model not kept");
        assert!(h.app.model.cad.drawings.contains_key(&path), "drawing not kept");
        assert!(h.app.animated.contains(&path), "animation not kept");
        assert!(h.app.frames.read.contains_key(&path), "frames not kept");
        assert_eq!(h.app.motion.read.get(&path).map(|v| v.len()), Some(3), "motion not kept");
        assert_eq!(h.app.pano.read.get(&path), Some(&pano), "panorama not kept");
        h.app.tx.send(Msg::Pano(path.clone(), None)).unwrap();
        h.app.receive(&h.ctx.clone());
        assert!(!h.app.pano.read.contains_key(&path), "a picture no longer a panorama still one");
    }

    /// D1: a model beyond its cap shows "Too large for a thumbnail" in the grid (Piero, 23/11:
    /// it showed the warning, the error was translated before the grid could know it); the
    /// picture of the viewer still says it in words.
    #[test]
    fn thumbnail_beyond_the_cap_keeps_its_sign() {
        let i18n = crate::i18n::I18n::new("it");
        let e = crate::model_limit::OBJ.error();
        assert_eq!(crate::grid::too_large_sign(&super::kept_error(&i18n, e.clone(), true)), Some(crate::icons::Icon::Model));
        assert!(super::kept_error(&i18n, e, false).starts_with("Il modello ha più di 10 milioni di triangoli."));
    }

    /// A saved key that does not open: the server manager opens on that server with the message
    /// inside it, and the bar at the bottom is silent while that error lasts, as for a login
    /// refused (Piero, 21/11, the rule of 20/11).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn key_failed_said_in_its_window_only() {
        if own_folder("messages::tests::key_failed_said_in_its_window_only") {
            return;
        }
        let dir = folder("key-failed", &["a.jpg"]);
        let mut h = Harness::new(&dir);
        let (ctx, base, here) = (h.ctx.clone(), h.app.base.clone(), h.app.dir.clone());
        h.app.on_listed(&ctx, &base, here, Err(("error-key-failed", "nas.invalid".into())));
        h.frame(Vec::new());
        assert!(h.app.server_manager.is_some(), "the server manager opened");
        let error = h.app.folder_error();
        assert!(error.as_deref().is_some_and(|e| e.contains("nas.invalid")), "the folder's error: {error:?}");
        assert_eq!(h.app.lasting_closed, error, "the bar is silent on it");
    }

    /// Audit 1.2: a listing that comes late from the source left (a server's root "", a folder
    /// with the same path) does not take the place of the folder of the source open, nor does
    /// it end the reading of one of its folders.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn listing_of_the_source_left_dropped() {
        if own_folder("messages::tests::listing_of_the_source_left_dropped") {
            return;
        }
        let dir = folder("source-left", &["a.png"]);
        let mut h = Harness::new(&dir);
        let here = h.app.dir.clone();
        let fake = |p: &str| crate::source::Listing { files: vec![crate::source::File { path: p.into(), size: 1, modified: String::new() }], ..Default::default() };
        h.app.listing_pending.insert("other/".into());
        let old = "sftp://old.example/".to_string();
        h.app.tx.send(Msg::Listed(old.clone(), here.clone(), Ok(fake(&format!("{here}gone.png"))))).unwrap();
        h.app.tx.send(Msg::Listed(old, "other/".into(), Ok(fake("other/b.png")))).unwrap();
        h.frame(Vec::new());
        let names: Vec<_> = h.app.files().iter().map(|f| f.path.clone()).collect();
        assert_eq!(names, [format!("{here}a.png")], "the old source's listing took the place of the open folder's");
        assert!(h.app.listing_pending.contains("other/") && !h.app.listings.contains_key("other/"), "the old source's listing ended a reading of the new one");
    }

    /// Audit 2.6, scenario 1 (#282): the error of a listing that comes late from the source left,
    /// for a folder with the same path as the one open (the root "" of a phone and of a disk),
    /// does not cover the good listing of the source open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn error_of_the_source_left_dropped() {
        if own_folder("messages::tests::error_of_the_source_left_dropped") {
            return;
        }
        let dir = folder("source-left-error", &["a.png"]);
        let mut h = Harness::new(&dir);
        let here = h.app.dir.clone();
        h.app.tx.send(Msg::Listed("mtp://OLDPHONE/".into(), here.clone(), Err(("error-device-busy", "OLDPHONE".into())))).unwrap();
        h.frame(Vec::new());
        let names: Vec<_> = h.app.files().iter().map(|f| f.path.clone()).collect();
        assert_eq!(names, [format!("{here}a.png")], "the old source's error took the place of the open folder's listing");
        assert_eq!(h.app.folder_error(), None);
    }

    /// #432: Windows asked whether to delete for good a file too big for its Recycle Bin, and
    /// the user said No: the deletion is only cancelled, the file stays in the grid, and no raw
    /// error of the `trash` crate is shown. The error is made up here, as `trash` 5.4.0 writes
    /// it (`describe_item_failure`, `Display` of its `Error`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn trash_cancelled_by_windows_is_no_error() {
        if own_folder("messages::tests::trash_cancelled_by_windows_is_no_error") {
            return;
        }
        let dir = folder("trash-cancelled", &["a.png", "b.png"]);
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 2, "the folder listed");
        let a = format!("{}a.png", h.app.dir);
        let raw = r#"Error during a `trash` operation: Os { code: -2144927744, description: "windows error: C:\\Users\\x\\a.png: the operation was cancelled (0x80270000)" }"#;
        h.app.tx.send(Msg::Deleted(a.clone(), crate::source::Deletion::SystemTrash, Err(("error-detail", raw.into())))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.error, None, "the raw error of a deletion cancelled in Windows' own question");
        assert!(h.app.files().iter().any(|f| f.path == a), "the file left in the grid");
    }

    /// D458: an error of the trash that nothing says in words, in the bar in both languages, also come
    /// after the home folder opened in place of the folder: never the text of the `trash` crate, but for
    /// what Windows says.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_trash_error_without_words_in_the_bar() {
        if own_folder("messages::tests::a_trash_error_without_words_in_the_bar") {
            return;
        }
        let mut h = Harness::new(&folder("trash-unsaid", &["a.png"]));
        h.until(|app| app.files().len() == 1, "the folder listed");
        let a = format!("{}a.png", h.app.dir);
        for (lang, said) in [("en", "a.png: unexpected error"), ("it", "a.png: errore imprevisto")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            let unsaid = crate::fault::tests::trash_unsaid_texts().map(|raw| (raw, said.to_string()));
            // What Windows says of an HRESULT that is not known: shown as it came.
            let windows = crate::fault::tests::trash_hresult_texts().map(|raw| (raw.clone(), raw));
            for (raw, said) in unsaid.into_iter().chain(windows) {
                let failed = || Msg::Deleted(a.clone(), crate::source::Deletion::SystemTrash, Err(("error-detail", raw.clone())));
                h.app.error = None;
                h.app.tx.send(failed()).unwrap();
                h.frame(Vec::new());
                assert_eq!(h.app.error.as_ref(), Some(&said), "{raw}");
                h.app.error = Some("made-up home".into());
                h.app.status.home_said = Some(("made-up home".into(), "mtp://FAKE-SERIAL/".into()));
                h.app.tx.send(Msg::At("mtp://FAKE-SERIAL/".into(), Box::new(failed()))).unwrap();
                h.frame(Vec::new());
                assert_eq!(h.app.error, Some(format!("{said}\nmade-up home")), "{raw}");
                h.app.status.home_said = None;
            }
        }
    }

    /// #432 (b), Piero 11/12: with more items, No to Windows' question on one leaves the others
    /// going on: one less under way, not the end of the deletion.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn trash_cancelled_lets_the_others_go_on() {
        if own_folder("messages::tests::trash_cancelled_lets_the_others_go_on") {
            return;
        }
        let dir = folder("trash-cancelled-many", &["a.png", "b.png", "c.png"]);
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 3, "the folder listed");
        let a = format!("{}a.png", h.app.dir);
        h.app.deleting.left = 3;
        let raw = r#"Error during a `trash` operation: Os { code: -2144927744, description: "windows error: C:\\a.png: the operation was cancelled (0x80270000)" }"#;
        h.app.tx.send(Msg::Deleted(a, crate::source::Deletion::SystemTrash, Err(("error-detail", raw.into())))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.deleting.left, 2, "the deletion taken for ended");
        assert_eq!(h.app.error, None);
        h.app.deleting.left = 0;
    }

    /// #207 (choice D7): a folder deleted by another program, then sent to the trash from the
    /// grid on Windows: the message says that it is not there any more, and the folder is read
    /// again, so the folder goes from the grid. The error of the `trash` crate is made up here:
    /// on Linux the trash says it otherwise.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn trashed_folder_already_gone() {
        if own_folder("messages::tests::trashed_folder_already_gone") {
            return;
        }
        let dir = folder("trash-gone", &["a.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|app| app.listing_dirs() == 1 && !app.listing_pending.contains(&app.dir), "the subfolder listed");
        let sub = format!("{}sub/", h.app.dir);
        // Without the watcher, nor a change it told about before: on Linux it would read the
        // folder again 0.3 s after the removal. Only the message is left to ask for it.
        (h.app.watcher, h.app.changed_at) = (None, None);
        std::fs::remove_dir(dir.join("sub")).unwrap();
        let raw = r#"Error during a `trash` operation: Os { code: -2147024894, description: "windows error: Impossibile trovare il file specificato. (0x80070002)" }"#;
        h.app.marked.insert(sub.clone());
        h.app.tx.send(Msg::Deleted(sub.clone(), crate::source::Deletion::SystemTrash, Err(("error-detail", raw.into())))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.error, Some(h.app.i18n.fault(crate::fault::Kind::NotFound, Some("sub"))));
        assert!(!h.app.marked.contains(&sub), "still marked: Delete would ask for it again");
        // Read again by the message itself, in its own frame: the watcher of Linux waits 0.3 s
        // after its event, and Windows' did not tell (#207). Being read, or read already: on a
        // busy computer the loader answers while `receive` is still taking the messages, and
        // the folder is the new one when the frame ends. Asking for the reading still on its
        // way failed one run in ten under load.
        let gone = |app: &crate::App| app.listing_dirs() == 0 && app.files().len() == 1;
        assert!(h.app.listing_pending.contains(&h.app.dir) || gone(&h.app), "the folder not read again");
        h.until(gone, "the folder gone from the grid");
    }

    /// Audit 27/11 F.9 (#282): the end of a deletion asked on a server, come once another source
    /// is open, took a file of the same path out of the grid of the new one (and so a renaming,
    /// a restoring, a new folder). Here the server holds its answer until the computer's folder,
    /// with the same path as the server's, is open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_end_of_a_deletion_on_the_source_left_dropped() {
        use crate::audit_family_1::fake_ftp;
        if own_folder("messages::tests::the_end_of_a_deletion_on_the_source_left_dropped") {
            return;
        }
        let local = folder("deleted-on-the-server", &["a.png"]);
        let png = std::fs::read(local.join("a.png")).unwrap();
        let abs = local.display().to_string();
        let mut tree = fake_ftp::Tree::default();
        tree.folder(&abs, &[("a.png", &png)]);
        let (target, tree) = fake_ftp::start(tree);
        let mut h = Harness::open(&format!("ftp://tester:x@127.0.0.1:{}{abs}/", target.port));
        assert!(h.app.base.starts_with("ftp://"), "on the server: {}", h.app.base);
        let a = h.app.files()[0].path.clone();
        let held = tree.lock().unwrap();
        h.app.loader.as_ref().unwrap().delete(vec![a.clone()], crate::source::Deletion::Permanent);
        h.app.deleting.left = 1;
        h.app.tx.send(Msg::Open(format!("{abs}/"))).unwrap();
        h.until(|app| app.base == "/" && !app.files().is_empty(), "the computer's folder listed");
        drop(held);
        let wait = crate::test_wait::Wait::new();
        while !tree.lock().unwrap().log.iter().any(|l| l.starts_with("DELE")) {
            wait.check(|| format!("the server never asked to delete: {:?}", tree.lock().unwrap().log));
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Its end dropped, the deletion does not stay under way: Delete would wait for it.
        h.until(|app| app.deleting.left == 0, "the deletion of the source left no longer counted as under way");
        assert!(local.join("a.png").is_file(), "the computer's a.png deleted");
        assert!(h.app.files().iter().any(|f| f.path == a), "the computer's a.png taken out of its grid by the server's deletion");
    }

    /// Audit 27/11 T.3 (#40): photos of a phone copied (Ctrl+C: the clip holds its session), the
    /// phone unplugged and plugged again: the session of before, broken, was handed out again,
    /// and every folder said the phone was unplugged. Unplugged, the phone is forgotten: whoever
    /// still holds the old session keeps it, a new opening gets a new one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_phone_unplugged_is_opened_anew() {
        if own_folder("messages::tests::a_phone_unplugged_is_opened_anew") {
            return;
        }
        let mut h = Harness::new(&folder("phone-anew", &["a.png"]));
        let serial = "TESTPHONE0001";
        let held = crate::mtp::Phone::shared(serial);
        let phone = crate::devices::Device { name: "Phone".into(), path: format!("mtp://{serial}/"), phone: true, serial: Some(serial.into()), block: None, internal: false };
        h.app.tx.send(Msg::Devices(vec![phone])).unwrap();
        h.frame(Vec::new());
        h.app.tx.send(Msg::Devices(Vec::new())).unwrap();
        h.frame(Vec::new());
        assert!(!std::sync::Arc::ptr_eq(&held, &crate::mtp::Phone::shared(serial)), "the session of the phone unplugged handed out again");
    }

    /// AD (after R9): Android's trashed files deleted, each told in a frame of its own as from a
    /// phone. Their folder was read again after each one (on a phone, a listing per file, in the
    /// phone's turn between the deletions). It is read once, when the last one is told, from the
    /// disk as it is then (here a file come meanwhile, without the watcher).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn android_trashed_files_deleted_read_their_folder_once() {
        if own_folder("messages::tests::android_trashed_files_deleted_read_their_folder_once") {
            return;
        }
        let trashed: Vec<String> = (0..3).map(|i| format!(".trashed-1999999999-p{i}.jpg")).collect();
        let dir = folder("android-trashed-deleted", &[&["a.png"], &trashed.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat());
        let mut h = Harness::new(&dir);
        h.until(|app| !app.listing_pending.contains(&app.dir), "the folder listed");
        let here = h.app.dir.clone();
        (h.app.watcher, h.app.changed_at) = (None, None);
        let asked = |app: &crate::App| app.listing_pending.contains(&here) || app.relist_again.contains(&here);
        h.app.deleting.left = trashed.len();
        for (i, name) in trashed.iter().enumerate() {
            std::fs::remove_file(dir.join(name)).unwrap();
            if i + 1 == trashed.len() {
                std::fs::copy(dir.join("a.png"), dir.join("b.png")).unwrap();
            }
            h.app.tx.send(Msg::Deleted(format!("{here}{name}"), crate::source::Deletion::Permanent, Ok(()))).unwrap();
            h.frame(Vec::new());
            if i + 1 < trashed.len() {
                assert!(!asked(&h.app), "the folder read again after {} of {} files deleted", i + 1, trashed.len());
            }
        }
        assert_eq!(h.app.deleting.left, 0);
        h.until(|app| app.files().iter().any(|f| f.path.ends_with("/b.png")), "the folder read again at the end, as the disk is then");
    }

    /// AE (after AD): Empty trash with Android's trashed files in the folder counts one item, the
    /// trash; the loader tells each file, then the trash (first, until #437). Once the trash was told
    /// nothing was left under way, and the folder was read again after each file, as before AD.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_a_trash_with_android_files_reads_their_folder_once() {
        if own_folder("messages::tests::emptying_a_trash_with_android_files_reads_their_folder_once") {
            return;
        }
        let trashed: Vec<String> = (0..3).map(|i| format!(".trashed-1999999999-e{i}.jpg")).collect();
        let dir = folder("android-trash-emptied", &[&["a.png"], &trashed.iter().map(String::as_str).collect::<Vec<_>>()[..]].concat());
        let mut h = Harness::new(&dir);
        h.until(|app| !app.listing_pending.contains(&app.dir), "the folder listed");
        let here = h.app.dir.clone();
        (h.app.watcher, h.app.changed_at) = (None, None);
        let asked = |app: &crate::App| app.listing_pending.contains(&here) || app.relist_again.contains(&here);
        // As Empty trash: the trash counted, Android's files counted by the loader and told, then the
        // trash (#437).
        h.app.deleting.left = 1;
        h.app.tx.send(Msg::Deleting(trashed.len())).unwrap();
        for (i, name) in trashed.iter().enumerate() {
            std::fs::remove_file(dir.join(name)).unwrap();
            h.app.tx.send(Msg::Deleted(format!("{here}{name}"), crate::source::Deletion::Permanent, Ok(()))).unwrap();
            h.frame(Vec::new());
            assert!(!asked(&h.app), "the folder read again after {} of {} files deleted", i + 1, trashed.len());
        }
        assert_eq!(h.app.deleting.left, 1);
        h.app.tx.send(Msg::Deleted(format!("{here}{}/", crate::source::TRASH_DIR), crate::source::Deletion::Permanent, Ok(()))).unwrap();
        h.frame(Vec::new());
        assert!(h.app.deleting.left == 0 && h.app.listing_pending.contains(&here), "the folder not read again at the end");
        assert!(!h.app.relist_again.contains(&here), "the folder read twice");
        let strip = |app: &crate::App| app.listings.get(&here).and_then(|l| l.as_ref().ok()).is_some_and(|l| l.trash.is_some() || !l.trashed.is_empty());
        h.until(|app| !asked(app) && !strip(app), "the folder read again at the end, without its trash");
    }

    /// AD: a deletion stopped by an error after Android's trashed files deleted: the others will
    /// not come, and their folder is read then.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn android_trashed_files_deleted_then_an_error_read_their_folder() {
        if own_folder("messages::tests::android_trashed_files_deleted_then_an_error_read_their_folder") {
            return;
        }
        let trashed = [".trashed-1999999999-p0.jpg", ".trashed-1999999999-p1.jpg"];
        let dir = folder("android-trashed-error", &["a.png", trashed[0], trashed[1]]);
        let mut h = Harness::new(&dir);
        h.until(|app| !app.listing_pending.contains(&app.dir), "the folder listed");
        let here = h.app.dir.clone();
        (h.app.watcher, h.app.changed_at) = (None, None);
        h.app.deleting.left = 3;
        std::fs::remove_file(dir.join(trashed[0])).unwrap();
        h.app.tx.send(Msg::Deleted(format!("{here}{}", trashed[0]), crate::source::Deletion::Permanent, Ok(()))).unwrap();
        h.frame(Vec::new());
        assert!(!h.app.listing_pending.contains(&here) && !h.app.relist_again.contains(&here), "the folder read again before the end");
        std::fs::copy(dir.join("a.png"), dir.join("b.png")).unwrap();
        h.app.tx.send(Msg::Deleted(format!("{here}{}", trashed[1]), crate::source::Deletion::Permanent, Err(("error-detail", "refused".into())))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.deleting.left, 0);
        h.until(|app| app.files().iter().any(|f| f.path.ends_with("/b.png")), "the folder read again after the error");
    }
}
