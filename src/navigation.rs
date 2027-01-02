//! Moving between sources and folders: opening an address, the current folder and its listing,
//! next and previous, the sort order and the window title.

use std::borrow::Cow;

use eframe::egui;

use crate::address::without_password;
use crate::address_log::for_log;
use crate::loader::Loader;
use crate::source::{self, File};
use crate::{App, devices, settings};

/// #206: the folder to open instead of `dir` on the phone or server `base`, entered from the place
/// `from` by the row `row` of the left panel: the last one visited after entering by that row
/// (`last`: row → its address with that folder), when it is inside `dir`. Two saved servers with
/// the same login are one place but two rows: each keeps its own. `None` on the same place, on a
/// disk, or with nothing remembered there.
fn last_folder_in(last: &std::collections::HashMap<String, String>, from: &str, base: &str, row: &str, dir: &str) -> Option<String> {
    if base == from || !base.contains("://") {
        return None;
    }
    let folder = crate::source::decode(last.get(row)?.strip_prefix(base)?);
    (folder.starts_with(dir) && folder != dir).then_some(folder)
}

/// #314: the folder last visited inside the device or saved server of the panel's row `row` (its
/// address), shown under its name: that folder's address and the part after `row`. A phone or a
/// server is remembered under its row (`last`, as in `last_folder_in`); a device of this computer
/// (a USB stick) under the computer's own entries (no "://"). `None` at its root or with nothing
/// remembered there.
pub(crate) fn folder_under(last: &std::collections::HashMap<String, String>, row: &str) -> Option<(String, String)> {
    let remote = row.contains("://");
    last.iter().filter(|(k, _)| if remote { *k == row } else { !k.contains("://") }).find_map(|(_, full)| Some((full.clone(), rest_under(full, row)?))).map(|(full, rest)| (full, if remote { crate::source::decode(&rest) } else { rest }))
}

/// #314: "Close connection" on a server forgets where you were on it, so that its row no longer
/// shows that folder under it, as if still connected (Piero, 28/11), and a click opens its own
/// folder again. Every row of the same login goes: they share the connection.
pub(crate) fn forget_server(last: &mut std::collections::HashMap<String, String>, row: &str) {
    let server = origin(row);
    last.retain(|k, _| !k.contains("://") || origin(k) != server);
}

/// "scheme://user@host:port" of an address, without its folder.
fn origin(address: &str) -> &str {
    let Some(i) = address.find("://") else { return address };
    address[i + 3..].find('/').map_or(address, |j| &address[..i + 3 + j])
}

/// #314: the part of the address `full` inside the row `row` ("photos/2024" for
/// "sftp://me@nas/photos/2024/" under "sftp://me@nas/"), `None` outside it or at its root.
pub(crate) fn rest_under(full: &str, row: &str) -> Option<String> {
    let rest = full.strip_prefix(row)?.trim_end_matches('/');
    (!rest.is_empty()).then(|| rest.to_string())
}

impl App {
    /// #314: on this computer, the external disk holding the folder `dir` (its path, as in the
    /// Devices block), if any.
    pub(crate) fn disk_of(&self, dir: &str) -> Option<String> {
        let disks = self.devices.iter().filter(|d| !d.internal && d.block.is_none() && d.path.starts_with('/'));
        disks.map(|d| d.path.trim_start_matches('/')).filter(|p| dir.starts_with(*p)).max_by_key(|p| p.len()).map(|p| format!("/{p}"))
    }

    /// #314: the key of `last_dirs` for the folder `dir` of this computer: its external disk, the
    /// share of the Network block it is on (its mount point, as its row: each share its own line
    /// under it, Piero 9/12), or the computer itself ("/").
    fn local_key(&self, dir: &str) -> String {
        let share = || crate::network::mount_holding(&self.shares.network, dir).map(String::from);
        self.disk_of(dir).or_else(share).unwrap_or_else(|| "/".to_string())
    }

    /// Opens an address (path or URL). If it fails, stays on the current source. The image in the
    /// viewer with turns not saved is asked about first (audit 1.5, #198: an address typed in the
    /// bar dropped them, and the image opened next in the same place showed them).
    pub(crate) fn open_source(&mut self, ctx: &egui::Context, address: &str) {
        self.open_place(ctx, address, false);
    }

    /// A phone or a saved server from the left panel: back there from another place, it opens at
    /// the folder last visited there while EyeCanSee stays open, if that one is inside the folder
    /// of `address` (a saved server's own folder, or the root); otherwise as `open_source`. A
    /// folder gone meanwhile gives its first folder, as `listing_error` does (#206).
    pub(crate) fn open_back(&mut self, ctx: &egui::Context, address: &str) {
        self.open_place(ctx, address, true);
    }

    fn open_place(&mut self, ctx: &egui::Context, address: &str, back: bool) {
        crate::address_log::opening(address);
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Open(address.to_string())) {
            return;
        }
        // A server while the saved ones are locked, or their master password changed in another
        // window: the master password first (they may hold its password and key; audit 8/12 T8.2).
        if crate::vault_page::remote(address) && crate::servers::needs_master() {
            self.ask_master(crate::vault_page::Then::Open(address.to_string()));
            return;
        }
        log!(told: "open source {}", for_log(address));
        self.open_now_or_later(ctx, address, back);
    }

    /// What opening `address` gave (`open_place`, at once or later): the place opens; failing, the
    /// error is said and the place open stays.
    pub(crate) fn opened(&mut self, ctx: &egui::Context, address: &str, back: bool, opened: crate::opening::Opened) {
        match opened {
            Ok(mut s) => {
                // A file that is no picture nor video: its folder, with nothing to open.
                s.start = s.start.filter(|f| crate::decode::is_media(f));
                // The files it prints are no longer those shown.
                #[cfg(feature = "print")]
                self.close_print();
                self.remember_share(address, &s);
                self.remember_seen(address, &s);
                // A phone or a server from its row: its last folder is kept under the row's address.
                let row = (back && s.base.contains("://")).then(|| without_password(address));
                if let Some(row) = &row
                    && let Some(dir) = last_folder_in(&self.last_dirs, &self.base, &s.base, row, &s.dir)
                {
                    log!("back on {row:?}: {dir:?}");
                    (s.dir, s.start, s.home) = (dir, None, false);
                }
                let other = s.base != self.base;
                if other {
                    self.leave_source();
                }
                if !self.base.is_empty() {
                    let key = if self.base == "/" { self.local_key(&self.dir) } else { self.place_key.clone().unwrap_or_else(|| self.base.clone()) };
                    self.last_dirs.insert(key, format!("{}{}", self.base, in_address(&self.base, &self.dir)));
                }
                if other || row.is_some() {
                    self.place_key = row;
                }
                // Another folder of the same server (typed in the bar): the one shown is kept, gone
                // back to if the server refuses the new one or does not find it (audit 15/12 T.2).
                let kept = (!other && crate::vault_page::remote(&s.base) && s.dir != self.dir).then(|| self.listings.remove(&self.dir).filter(Result::is_ok)).flatten();
                self.keep_seen();
                let handle = self.rt.handle().clone();
                self.loader = Some(Loader::new(handle, s.op, s.base.clone(), self.tx.clone(), ctx.clone()));
                self.base = s.base;
                self.listings.clear();
                if let Some(l) = kept {
                    self.listings.insert(self.dir.clone(), l);
                }
                // A file to select belongs to the place before.
                (self.select_after, self.grid_only) = (None, None);
                self.listing_pending.clear();
                self.relist_again.clear();
                self.deleting.read_before.clear();
                self.network_folders.loud.clear();
                self.network_folders.waiting = None;
                self.error = None;
                if !self.dup_closed_note(ctx) {
                    self.status.status_note = None;
                }
                self.set_dir(s.dir);
                // An encrypted one only asks its password (`start_found`).
                self.names.asked = s.start.clone().filter(|f| !crate::decode::is_encrypted(f));
                self.start = s.start;
                if s.home && let Some(loader) = &self.loader {
                    loader.home();
                }
                self.maintain();
            }
            // The last folder of a disk of the Devices block, gone (another stick of the same label, or removed elsewhere;
            // audit 27/11 F.12).
            Err((source::ADDRESS_MISSING, _)) if back && let Some(root) = self.root_instead(address) => self.open_source(ctx, &root),
            Err((id, detail)) => {
                log!(told: "open failed: {id}, {:?}: {}", crate::fault::recognise(&detail).map(|k| k.0), for_log(address));
                crate::address_log::log_cause(&detail);
                self.error = Some(self.i18n.error(id, &detail));
                self.address = self.display(&self.dir);
            }
        }
    }

    /// Another place opens (an address from outside, a device unplugged, a phone through its
    /// mount): the windows that act on paths of the place left close, or their action went to the
    /// new place with the same paths (audit 1.4, #197: a deletion asked on a server sent the
    /// computer's file of the same path to the trash). Save in another format stays on its image,
    /// in the place left, as from the editor; a conversion already started has its own place.
    pub(crate) fn leave_source(&mut self) {
        log!("another place: closing the windows of {:?}", without_password(&self.base));
        self.stop_delete_check();
        self.leave_pixel_order();
        self.delete_restore.delete_confirm = None;
        self.delete_restore.restore_conflict = None;
        self.delete_restore.restore_queue.clear();
        // Their ends, about the place left, are dropped (`Msg::At`, audit 27/11 F.9): nothing
        // else would end them here, and Delete and Restore would wait for them. Those given up, and
        // the one under way on a share, are kept to say their files not deleted (WIN2A, `share_wait`).
        self.drop_deletion_wait();
        let (late, place) = (std::mem::take(&mut self.deleting.late), self.deleting.place.take());
        (self.deleting, self.delete_restore.restore_busy) = (Default::default(), false);
        (self.deleting.late, self.deleting.place) = (late, place);
        self.paste_ask = None;
        (self.batch_turn, self.turn_look) = (None, None);
        self.rename = None;
        self.new_folder = None;
        self.model_export = None;
        self.page_choice.close();
        self.ocr_left();
        // Save chosen on leaving an image of the place left: it goes on there.
        self.leave_the_save();
        (self.save_ready, self.after_save, self.after_turn, self.ffmpeg_ask) = (None, None, None, None);
        // Before the counts of the place left go.
        let pages = self.convert.as_ref().and_then(|w| self.convert_page_count(w));
        self.forget_by_path();
        if let Some(w) = self.duplicates.take() {
            self.dup_closed(w);
        }
        if self.batch.as_ref().is_some_and(crate::batch_page::Window::asking) {
            self.batch = None;
        }
        if let (Some(w), Some(loader)) = (&mut self.convert, &self.loader)
            && w.place.is_none()
        {
            w.place = Some(crate::edit_page::Place { store: loader.store(), base: self.base.clone() });
            // The box of all the pages stays as it was (D430).
            w.pages = pages;
        }
    }

    /// What is known of the files of the place left by their path alone: the other place may have the
    /// same paths, for other files.
    fn forget_by_path(&mut self) {
        (self.held, self.turn_saved_as, self.preparing, self.video_place) = (None, None, None, None);
        (self.turn_steps, self.animated) = Default::default();
        self.real_names.clear();
        self.own_sizes.clear();
        self.motion.read.clear();
        (self.pano.view, self.pano.read) = Default::default();
        self.frames.place_left();
        #[cfg(feature = "pdf")]
        self.pdf.places.clear();
    }

    pub(crate) fn maintain(&mut self) {
        if self.settings.thumb_maintenance
            && let Some(loader) = &self.loader
            && self.maintained.insert(self.base.clone())
        {
            loader.maintain(self.settings.thumb_cache_mb as u64 * 1024 * 1024);
        }
    }

    /// Opens an address from outside (command line, another instance); a temporary copy made by
    /// Windows is said so in the status bar (issue #47). Turns not saved in the viewer are asked
    /// about first, as by `open_source`.
    pub(crate) fn open_outside(&mut self, ctx: &egui::Context, address: &str) {
        crate::address_log::opening(address);
        // Chosen by the user (a file opened from File Explorer, say): its share comes back to the
        // Network block if removed (R4 of 9/12).
        self.choose_share(address);
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Outside(address.to_string())) {
            return;
        }
        let address = self.outside_address(address);
        self.open_source(ctx, &address);
        if source::windows_temp_copy(&address) {
            self.note_after_open(Some(self.i18n.t("status-temp-copy")));
        }
    }

    /// Whether an address from outside waits (`hold`): the editor, the Save as page or the pages
    /// of a PDF open, which would go on with a file no longer shown behind them (#366).
    pub(crate) fn holds_outside(&self) -> bool {
        #[cfg(feature = "pdf")]
        if self.pdf_pages_shown() {
            return true;
        }
        self.editor.is_some() || self.convert.is_some()
    }

    /// The address from outside held while the editor or Save as was open (`hold`), once closed.
    pub(crate) fn open_held(&mut self, ctx: &egui::Context) {
        if let Some(address) = release(self.holds_outside(), &mut self.held_open) {
            log!(told: "editor or Save as closed: opening {}", for_log(&address));
            self.open_outside(ctx, &address);
        }
    }

    /// An address from outside (command line, the file manager): a phone file mounted by gvfs
    /// opens through the direct connection (`devices::direct_address`).
    fn outside_address(&self, address: &str) -> String {
        match devices::direct_address(address, &self.devices) {
            Some(direct) => {
                log!("{address:?} opened directly as {direct:?}");
                direct
            }
            None => address.to_string(),
        }
    }

    /// For the `mtp://<serial>/` source, the desktop's mount of the same phone.
    pub(crate) fn mounted_twin(&self) -> Option<String> {
        devices::gvfs_mount(self.base.strip_prefix("mtp://")?.trim_end_matches('/'))
    }

    /// A listing that failed because the phone could not be opened directly, while the desktop
    /// has it mounted: the same folder through that mount (slower; the storages have the same
    /// name). Held by another program ("error-device-busy") it switches quietly, as before; failed
    /// for a reason of its own ("error-use-mount") the status bar says so, with that reason.
    pub(crate) fn use_mount(&mut self, ctx: &egui::Context, dir: &str, r: &Result<source::Listing, source::Error>) -> bool {
        let Err((id @ ("error-device-busy" | "error-use-mount"), detail)) = r else { return false };
        let Some(mounted) = self.mounted_twin() else { return false };
        // The reason, the phone's own text in English, to the log only (Fable, 7/12).
        log!("phone through the desktop's mount ({id}): {detail}");
        let note = (*id == "error-use-mount").then(|| self.i18n.t("status-through-mount"));
        // The phone cannot be read directly: its turns not saved could not be saved there.
        self.turn = Default::default();
        self.open_source(ctx, &format!("{mounted}{dir}"));
        self.note_after_open(note);
        true
    }

    pub(crate) fn display(&self, dir: &str) -> String {
        #[cfg(feature = "shots")]
        return crate::shots::made_up_serial(shown(&self.base, dir));
        #[cfg(not(feature = "shots"))]
        shown(&self.base, dir)
    }

    pub(crate) fn set_dir(&mut self, dir: String) {
        log!("folder {dir:?}");
        let before = self.shown_before();
        // An opening still on its way is dropped: the user went elsewhere meanwhile.
        self.opening = None;
        self.leave_names(&dir);
        if dir != self.dir {
            self.leave_pixel_order();
        }
        self.reveal = true;
        // On this computer, the last folder of each part (the computer, each external disk) for
        // the left panel, where the parts not in use show it under their name (#314).
        if self.base == "/" {
            self.last_dirs.insert(self.local_key(&dir), format!("/{dir}"));
        }
        self.address = self.display(&dir);
        // A file to select belongs to the folder before (the same one sorted again keeps it).
        if dir != self.dir {
            (self.select_after, self.grid_only) = (None, None);
            self.names.asked = None;
            self.compare_let_go();
        }
        self.dir = dir;
        self.before_error = None;
        self.drop_images();
        self.selected = 0;
        self.cursor = false;
        self.up_selected = false;
        self.marked.clear();
        self.anchor = 0;
        self.scroll_top = true;
        self.meta = None;
        self.meta_asked = None;
        (self.retry_at, self.phone_reread) = (None, None);
        if self.viewing.take().is_some() {
            self.let_viewed_go();
        }
        // The viewer's turns and zoom belong to the image of the folder left: by position, they
        // went to the image opened next at the same place (audit 1.5, #198).
        self.turn = Default::default();
        self.zoom_of = None;
        self.start = None;
        let dir = self.dir.clone();
        let network = self.on_network_share(&dir);
        // Its share's requests watched from the first (`place_watch`).
        self.note_place(&dir, network);
        self.request_listing(&dir);
        // A folder read before is read again: its changes made meanwhile were seen only after F5,
        // as only the open folder is watched (audit 1.7). On this computer it is shown at once
        // meanwhile; on another place (a share, a phone, a server) the grid turns until the place
        // answers (Piero, 10/12 evening: not even the list of before, `share_wait`).
        if self.listings.contains_key(&dir) {
            self.relist(dir.clone());
        }
        let remote = network || !self.on_this_computer(&dir);
        self.watch(network);
        self.wait_for(before, remote);
        self.filter_entered();
    }

    pub(crate) fn go_up(&mut self) {
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Up) {
            return;
        }
        if !self.dir.is_empty() {
            let child = self.dir.clone();
            self.set_dir(source::parent(&child));
            // The folder we came up from is selected.
            if let Some(Ok(l)) = self.listings.get(&self.dir)
                && let Some(i) = l.dirs.iter().position(|d| *d == child)
            {
                self.selected = i;
                self.cursor = true;
                self.scroll_to_selected = true;
            }
        }
    }

    /// Reads the folders again. The viewer keeps the same image open, if it still exists: until
    /// the new listing arrives the old one is used, so the grid does not flash for a moment. What is
    /// marked stays (audit 30/12 N51.5), but for what the new listing no longer has (`marks_shown`).
    pub(crate) fn refresh(&mut self) {
        log!("refresh");
        self.pixels_to_read_again();
        let viewing = self.viewing;
        let path = viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone());
        let view = (self.zoom_of, self.turn, self.zoom);
        // Shown as it comes, also on a share of the network that cannot be reached, where any
        // other reading keeps the grid (`App::network_listed`).
        self.network_folders.loud.insert(self.dir.clone());
        // Only the folder open (Piero, 26/11): every listing was emptied, and the left panel read
        // again each folder it shows open, on a phone one call after the other.
        let old = self.listings.remove(&self.dir);
        let marked = std::mem::take(&mut self.marked);
        self.set_dir(self.dir.clone());
        self.marked = marked;
        if matches!(old, Some(Ok(_))) {
            self.reread_shown();
        }
        if let (Some(i), Some(path), Some(old)) = (viewing, path, old) {
            self.listings.insert(self.dir.clone(), old);
            self.viewing = Some(i);
            self.start = Some(path);
            // The same image: its zoom and turns not saved stay.
            (self.zoom_of, self.turn, self.zoom) = view;
        }
    }

    pub(crate) fn request_listing(&mut self, dir: &str) {
        if let Some(loader) = &self.loader
            && !self.listings.contains_key(dir)
            && self.listing_pending.insert(dir.to_string())
        {
            loader.list(dir.to_string());
        }
    }

    pub(crate) fn files(&self) -> &[File] {
        match self.listings.get(&self.dir) {
            Some(Ok(l)) => &l.files,
            _ => &[],
        }
    }

    /// The file `path` as the open folder's listing gives it (size and date), if there.
    pub(crate) fn listed(&self, path: &str) -> Option<File> {
        self.files().iter().find(|f| f.path == path).cloned()
    }

    /// Next, previous, first, last: same action from the keyboard and from the Go menu.
    /// In the viewer it changes image (after the last one back to the first only with `wrap_around`,
    /// otherwise it stops there), in the grid it moves the selection.
    pub(crate) fn go(&mut self, to: Go) {
        if self.viewing.is_some() && self.hold_for_turn(crate::save_dialogs::After::Go(to)) {
            return;
        }
        if let Some(current) = self.viewing {
            let set = self.viewer_set();
            if let Some(at) = set.find(current) {
                self.viewing = Some(set.get(step(at, set.len(), to, self.settings.wrap_around)));
            }
        } else {
            let n = self.items();
            if n > 0 {
                // With no selection shown, next and previous start from the first item.
                self.selected = match to {
                    Go::Next if self.cursor => (self.selected + 1).min(n - 1),
                    Go::Prev => self.selected.saturating_sub(1),
                    Go::First | Go::Next => 0,
                    Go::Last => n - 1,
                };
                self.cursor = true;
                self.scroll_to_selected = true;
            }
        }
    }

    /// Grid items: folders plus images.
    pub(crate) fn items(&self) -> usize {
        match self.listings.get(&self.dir) {
            Some(Ok(l)) => l.dirs.len() + l.files.len(),
            _ => 0,
        }
    }

    pub(crate) fn update_title(&mut self, ctx: &egui::Context) {
        let editing = self.editor.as_ref().map(|w| source::shown(&w.path));
        let viewing = self.viewing.filter(|_| editing.is_none()).map(|i| {
            let (at, total) = self.viewer_place(i);
            let counter = self.i18n.t_args("counter", &[("n", &at.to_string()), ("total", &total.to_string())]);
            (self.files().get(i).map_or("", |f| source::shown(&f.path)), counter)
        });
        let title = window_title(editing, viewing, &as_text(&self.display(&self.dir)));
        if title != self.title {
            log!("title {title:?}");
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Changes the sort order: re-sorts the listings already read and restarts from the current
    /// folder (thumbnails and selection are by position), keeping the same items marked and selected (a
    /// folder too: sorted by date the folders move as well, Piero 7/12). From
    /// the viewer, the viewer stays on its image, with its zoom and turns not saved: they went to
    /// the image sorted into its place, and Save wrote that one turned (audit 1.5, #198).
    pub(crate) fn set_sort(&mut self, by: settings::SortBy, desc: bool) {
        self.grid_shown.by_pixels = None;
        self.settings.sort_by = by;
        self.settings.sort_desc = desc;
        self.settings.save();
        let path = self.cursor.then(|| self.item_path(self.selected)).flatten();
        let viewed = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.clone());
        let view = (self.turn, self.zoom);
        for l in self.listings.values_mut().flatten() {
            l.sort_items(by, desc);
        }
        self.filter_sorted();
        let marked = std::mem::take(&mut self.marked);
        self.set_dir(self.dir.clone());
        self.marked = marked;
        if let Some(path) = path
            && let Some(Ok(l)) = self.listings.get(&self.dir)
            && let Some(i) = crate::listing::place(l, &path)
        {
            self.selected = i;
            self.cursor = true;
            self.scroll_to_selected = true;
        }
        if let Some(path) = viewed
            && let Some(i) = self.files().iter().position(|f| f.path == path)
        {
            self.viewing = Some(i);
            self.zoom_of = Some(i);
            (self.turn, self.zoom) = view;
        }
    }

    /// Images, videos or both: the folders are read again with the new filter.
    pub(crate) fn set_show(&mut self, show: settings::Show) {
        self.settings.show = show;
        self.settings.save();
        self.names.asked = None;
        self.refresh();
    }

    /// Number of subfolders of the current folder (they come before the images).
    #[cfg(test)]
    pub(crate) fn listing_dirs(&self) -> usize {
        match self.listings.get(&self.dir) {
            Some(Ok(l)) => l.dirs.len(),
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Go {
    Next,
    Prev,
    First,
    Last,
}

/// The position after `at` among `n` (`n` > 0) going `to`; `wrap`: past the end back to the start.
pub(crate) fn step(at: usize, n: usize, to: Go, wrap: bool) -> usize {
    match to {
        Go::Next if wrap => (at + 1) % n,
        Go::Prev if wrap => (at + n - 1) % n,
        Go::Next => (at + 1).min(n - 1),
        Go::Prev => at.saturating_sub(1),
        Go::First => 0,
        Go::Last => n - 1,
    }
}

/// An address typed or pasted in the bar, or in another field that takes one (Open address, the
/// other folder of Convert…, a bookmark, a server's key file).
/// Spaces around it go, and so do quotes around all of it,
/// as Windows' "Copy as path" puts them (`"C:\Photos\"`). On Windows a drive alone (`C:`) is its
/// root, as in Explorer, not the drive's current folder (the app's working folder, often System32).
/// `~` at the start is the home folder, as in a terminal and in the file managers' address bars.
pub(crate) fn typed_address(a: &str) -> String {
    let a = a.trim();
    let a = a.strip_prefix('"').and_then(|a| a.strip_suffix('"')).map_or(a, str::trim);
    let rest = (a == "~").then_some("").or_else(|| a.strip_prefix("~/")).or_else(|| a.strip_prefix("~\\"));
    if let (Some(rest), Some(home)) = (rest, std::env::home_dir()) {
        return home.join(rest).to_string_lossy().into_owned();
    }
    match a.as_bytes() {
        [d, b':'] if cfg!(windows) && d.is_ascii_alphabetic() => format!("{a}\\"),
        _ => a.to_string(),
    }
}

/// The home folder as an address, `fallback` when the system does not say which it is.
pub(crate) fn home_or(fallback: &str) -> String {
    std::env::home_dir().map_or(fallback.into(), |h| h.to_string_lossy().into_owned())
}

/// The window's title: with the editor open the name of the file edited (in applications working
/// on documents the title is the document's name, GNOME's guidelines), else in the viewer the image
/// shown and its `counter`, else the `folder`.
pub(crate) fn window_title(editing: Option<&str>, viewing: Option<(&str, String)>, folder: &str) -> String {
    match (editing, viewing) {
        (Some(name), _) => format!("{name} - EyeCanSee"),
        (None, Some((name, counter))) => format!("{name} ({counter}) - EyeCanSee"),
        (None, None) => format!("{folder} - EyeCanSee"),
    }
}

/// The folder `dir` of the source `base` as its address has it: in a server's or a phone's a "%" with two
/// hexadecimal digits after it is written "%25", or read back it would be another name ("50%20" is
/// "50 "; audit 30/12 N49.1). Everything else as it is.
fn in_address<'a>(base: &str, dir: &'a str) -> Cow<'a, str> {
    let read_back = |at: usize| dir.as_bytes().get(at + 1..at + 3).is_some_and(|d| d.iter().all(u8::is_ascii_hexdigit));
    if !base.contains("://") || !dir.match_indices('%').any(|(at, _)| read_back(at)) {
        return Cow::Borrowed(dir);
    }
    Cow::Owned(dir.char_indices().map(|(at, c)| if c == '%' && read_back(at) { "%25".to_string() } else { c.to_string() }).collect())
}

/// The address `address` (`shown`) as text to read, each name as it is: "%20" again where `in_address`
/// wrote "%2520". Never to open it.
pub(crate) fn as_text(address: &str) -> Cow<'_, str> {
    let written = |rest: &str| rest.as_bytes().get(2..4).is_some_and(|d| d.iter().all(u8::is_ascii_hexdigit));
    if !address.contains("://") || !address.contains("%25") {
        return Cow::Borrowed(address);
    }
    let mut parts = address.split("%25");
    let mut text = parts.next().unwrap_or_default().to_string();
    let mut at = text.len() + 3;
    for part in parts {
        text += if written(&address[at - 2..]) { "%" } else { "%25" };
        text += part;
        at += part.len() + 3;
    }
    Cow::Owned(text)
}

/// A folder of a source as the address bar shows it: `base` plus the folder, with `\` on Windows,
/// one separator between them also after a base without one at its end.
pub(crate) fn shown(base: &str, dir: &str) -> String {
    let sep = if base.contains("://") || !base.contains('\\') { "/" } else { "\\" };
    let between = if base.is_empty() || dir.is_empty() || base.ends_with(['/', '\\']) { "" } else { sep };
    format!("{base}{between}{}", in_address(base, dir).replace('/', sep))
}

/// An address from outside (`""`: just come forward): `Some` to open now; kept in `held` while
/// the editor or the Save as page is open (the last one if more arrive), so the grid does not
/// change place under the page (#366 for Save as). Until 0.77.0 it opened at once, and the page's saves went to the new place.
pub(crate) fn hold(editing: bool, held: &mut Option<String>, address: String) -> Option<String> {
    if editing && !address.is_empty() {
        *held = Some(address);
        None
    } else {
        Some(address)
    }
}

/// The address held by `hold`, to open now that the editor is closed.
fn release(editing: bool, held: &mut Option<String>) -> Option<String> {
    if editing { None } else { held.take() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit 16/12, D6: with a 3D model or a CAD drawing in the viewer, a folder handed over by
    /// another program (double click, Open with) opens in the grid without closing the viewer:
    /// the model, the drawing, the index of the triangles and the grid of the points stayed in
    /// memory, freed only by `close_viewer`, until a file was opened again; so did the frames of
    /// an animation, a motion photo's video, a panorama and a PDF (Piero, 16/12: the same defect).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_from_outside_lets_the_viewers_model_go() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use std::sync::Arc;
        if own_folder("navigation::tests::a_folder_from_outside_lets_the_viewers_model_go") {
            return;
        }
        let other = folder("d6-other", &["b.png"]);
        let mut h = Harness::new(&folder("d6-model", &["a.stl", "c.dxf"]));
        let (model, drawing) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
        let m = Arc::new(crate::model_measure::hills(200));
        h.app.model.meshes.insert(model.clone(), m.clone());
        h.app.model.of = Some(model);
        let d = Arc::new(crate::cad::Drawing::default());
        h.app.model.cad.drawings.insert(drawing, d.clone());
        h.app.viewing = Some(0);
        h.app.model.measure.on = true;
        h.app.model.measure.finder.wait(&m);
        h.app.model.measure.snapper.snap(&d, [0.0, 0.0], 1.0, || {});
        // The other pictures of the viewer, under made-up names: nothing reads them here.
        h.app.frames.read.insert("made-up.gif".into(), Arc::new(crate::frames::Sequence::TooLarge));
        h.app.motion.read.insert("made-up.jpg".into(), Arc::new(vec![0; 16]));
        let view = crate::pano::View { yaw: 0.0, pitch: 0.0, fov: 1.0 };
        h.app.pano.read.insert("made-up-pano.jpg".into(), crate::pano::Pano { lon0: 0.0, lon_span: 1.0, lat_top: 0.0, lat_span: 1.0, aspect: 2.0, first: view });
        let ctx = h.ctx.clone();
        #[cfg(feature = "pdf")]
        {
            let file = Arc::new(crate::pdf::OnDisk::local("made-up.pdf".into()));
            let doc = crate::pdf::Doc { file, pages: 1, sizes: vec![[300.0, 400.0]], guessed: vec![false], print: true };
            h.app.on_pdf(&ctx, crate::pdf::Got::Doc("made-up.pdf".into(), Arc::new(doc)));
        }
        let held = |a: &App| {
            let mut held = Vec::new();
            #[cfg(feature = "pdf")]
            held.extend(a.pdf.docs.keys().map(|k| format!("PDF {k}")));
            held.extend(a.model.meshes.keys().map(|k| format!("model {k}")));
            held.extend(a.model.of.iter().map(|k| format!("model's view {k}")));
            held.extend(a.model.cad.drawings.keys().map(|k| format!("drawing {k}")));
            held.extend(a.model.measure.finder.holds().then(|| "index of the triangles".to_string()));
            held.extend(a.model.measure.snapper.holds().then(|| "grid of the points".to_string()));
            held.extend(a.frames.read.keys().map(|k| format!("frames {k}")));
            held.extend(a.motion.read.keys().map(|k| format!("motion {k}")));
            held.extend(a.pano.read.keys().map(|k| format!("panorama {k}")));
            held
        };
        assert_eq!(held(&h.app).len(), 8 + usize::from(cfg!(feature = "pdf")), "nothing to let go: {:?}", held(&h.app));
        // A folder of this computer opens at once, in this frame.
        h.app.open_outside(&ctx, &other.to_string_lossy());
        assert!(h.app.viewing.is_none() && h.app.dir.contains("d6-other"), "{:?}", h.app.dir);
        assert!(held(&h.app).is_empty(), "kept with the viewer left: {:?}", held(&h.app));
        h.until(|a| a.files().first().is_some_and(|f| f.path.ends_with("b.png")), "the other folder in the grid");
    }

    /// SPZLOC: a file or a folder whose name ends with a space, opened by another program (Open with), is
    /// never the one beside it named without: `foto.png` was shown for `foto.png `. The blanks around an
    /// address that is nothing as it is still go. Not on Windows, whose paths drop them.
    #[cfg(unix)]
    #[test]
    fn spzloc_an_address_that_ends_with_a_space_is_itself() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("navigation::tests::spzloc_an_address_that_ends_with_a_space_is_itself") {
            return;
        }
        // Made-up names.
        let dir = folder("spzloc", &["foto.png", "foto.png "]);
        folder("spzloc/album", &["a.png"]);
        folder("spzloc/album ", &["b.png"]);
        let mut h = Harness::new(&folder("spzloc-start", &["z.png"]));
        let ctx = h.ctx.clone();
        let mut open = |address: &str| {
            h.app.open_outside(&ctx, &format!("{}/{address}", dir.display()));
            (h.app.dir.rsplit_once("/spzloc/").map(|(_, rest)| rest.to_string()), h.app.start.as_deref().map(|s| source::name(s).to_string()))
        };
        assert_eq!(open("album "), (Some("album /".into()), None));
        // Its ending is not one of a picture: its folder, and not the photo beside it.
        assert_eq!(open("foto.png "), (Some(String::new()), None));
        assert_eq!(open("album"), (Some("album/".into()), None));
        assert_eq!(open("foto.png \n"), (Some(String::new()), Some("foto.png".into())), "blanks that are of no name");
    }

    /// F5 reads again only the folder open (Piero, 26/11): it emptied every listing read, and the
    /// left panel read again each folder it shows open; on a phone busy with a big file all their
    /// rows spun.
    #[test]
    fn f5_reads_again_only_the_folder_open() {
        if crate::audit_family_1::own_folder("navigation::tests::f5_reads_again_only_the_folder_open") {
            return;
        }
        let dir = crate::audit_family_1::folder("f5-only", &["a.png"]);
        crate::audit_family_1::folder("f5-only/sub", &["b.png"]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|a| a.listings.contains_key(&a.dir), "the folder listed");
        let sub = format!("{}sub/", h.app.dir);
        h.app.request_listing(&sub);
        h.until(|a| a.listings.contains_key(&sub), "the other folder listed");
        h.app.refresh();
        assert!(h.app.listings.contains_key(&sub), "F5 forgot a folder that is not the one open");
        assert!(!h.app.listings.contains_key(&h.app.dir), "F5 kept the folder open as it was");
        h.until(|a| a.listings.contains_key(&a.dir), "the folder listed again");
    }

    /// Audit 30/12 N28.1 (D487) and E.1: a picture opened from outside, or from the page of the duplicates, is
    /// shown also with View > Show on the videos or a filter that hides it: the filter closes, Show stays as it is.
    /// Nothing happened, and nothing said why.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_picture_asked_for_is_shown_whatever_hides_it() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::settings::Show;
        if own_folder("navigation::tests::a_picture_asked_for_is_shown_whatever_hides_it") {
            return;
        }
        let dir = folder("asked", &["a.png", "b.png", "c.png"]);
        let other = folder("asked-other", &["d.png"]);
        std::fs::write(dir.join("made up.mp4"), "made up").unwrap();
        std::fs::write(other.join("made up.mp4"), "made up").unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 4, "the folder listed");
        let shown = |a: &crate::App, name: &str| a.viewing.and_then(|i| a.files().get(i)).is_some_and(|f| f.path.ends_with(name));
        let b = format!("{}b.png", h.app.dir);
        let ctx = h.ctx.clone();
        // From outside, then from the page of the duplicates.
        let ask = |h: &mut Harness, outside: bool| if outside { h.app.open_outside(&ctx, &dir.join("b.png").to_string_lossy()) } else { h.app.dup_view(b.clone()) };
        for outside in [true, false] {
            h.app.close_viewer();
            h.app.open_filter();
            h.frame(Vec::new());
            h.frame(vec![eframe::egui::Event::Text("a".into())]);
            h.until(|a| a.files().iter().all(|f| !f.path.ends_with("b.png")), "b.png hidden by the filter");
            ask(&mut h, outside);
            h.until(|a| shown(a, "/b.png"), "the picture hidden by the filter, in the viewer");
            assert!(h.app.names.filter.is_none(), "the filter still open");
            h.app.close_viewer();
            h.app.set_show(Show::Videos);
            h.until(|a| a.files().len() == 1, "the videos alone");
            ask(&mut h, outside);
            h.until(|a| shown(a, "/b.png"), "the picture Show leaves out, in the viewer");
            assert_eq!((h.app.settings.show, h.app.files().len()), (Show::Videos, 2), "the other pictures shown too");
            // The folder read again by itself: it stays.
            h.app.relist(h.app.dir.clone());
            h.until(|a| a.listing_pending.is_empty(), "the folder read again");
            assert!(shown(&h.app, "/b.png"), "the viewer left it");
            h.app.close_viewer();
            h.app.set_show(Show::Videos);
            h.until(|a| a.files().len() == 1, "Show chosen again: the videos alone");
            h.app.set_show(Show::All);
            h.until(|a| a.files().len() == 4, "everything");
        }
        // In another folder it goes with the folder.
        h.app.set_show(Show::Videos);
        h.app.open_outside(&ctx, &other.join("d.png").to_string_lossy());
        h.until(|a| shown(a, "/d.png"), "the picture of another folder");
        let there = h.app.dir.clone();
        h.app.set_dir(format!("{}/", dir.display()).trim_start_matches('/').to_string());
        h.until(|a| a.files().len() == 1, "the folder before");
        h.app.set_dir(there);
        h.until(|a| a.listing_pending.is_empty() && a.files().len() == 1, "Show as it is, back in the other folder");
        assert!(h.app.files()[0].path.ends_with(".mp4"));
    }

    /// Audit 30/12 N51.5 (D496): another order, F5 and View > Show keep the items marked; those no longer in the
    /// folder, or left out by Show, go.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_marks_stay_when_the_folder_is_shown_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::settings::{Show, SortBy};
        if own_folder("navigation::tests::the_marks_stay_when_the_folder_is_shown_again") {
            return;
        }
        let dir = folder("marks", &["a.png", "b.png", "c.png", "d.png"]);
        std::fs::write(dir.join("made up.mp4"), "made up").unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 5, "the folder listed");
        for name in ["b.png", "c.png", "made up.mp4"] {
            let path = format!("{}{name}", h.app.dir);
            h.app.marked.insert(path);
        }
        let marked = |h: &Harness| h.app.marked_paths().iter().map(|p| crate::source::name(p).to_string()).collect::<Vec<_>>();
        h.app.set_sort(SortBy::Name, true);
        h.until(|a| a.listing_pending.is_empty(), "the folder read again");
        assert_eq!(marked(&h), ["made up.mp4", "c.png", "b.png"], "after another order");
        std::fs::remove_file(dir.join("c.png")).unwrap();
        h.app.refresh();
        h.until(|a| a.files().len() == 4 && a.listing_pending.is_empty(), "read again with F5");
        assert_eq!(marked(&h), ["made up.mp4", "b.png"], "after F5");
        h.app.set_show(Show::Images);
        h.until(|a| a.files().len() == 3 && a.listing_pending.is_empty(), "the pictures alone");
        assert_eq!(marked(&h), ["b.png"], "after Show");
        // Not only out of sight: with nothing marked left, the item under the cursor is the selection again.
        std::fs::remove_file(dir.join("b.png")).unwrap();
        h.app.refresh();
        h.until(|a| a.files().len() == 2 && a.listing_pending.is_empty(), "read again without it");
        assert!(h.app.marked.is_empty());
    }

    /// Sorted by date the folders move too (Piero, 7/12): a folder selected stays selected in its
    /// new place, as an image does; it lost the selection, and by position it would have been
    /// another folder. The files always after the folders.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_selected_follows_the_sort_by_date() {
        use crate::settings::SortBy;
        if crate::audit_family_1::own_folder("navigation::tests::a_folder_selected_follows_the_sort_by_date") {
            return;
        }
        let dir = crate::audit_family_1::folder("sort-dirs", &["a.png"]);
        for (name, year) in [("a", 2020), ("b", 2024), ("c", 2022)] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            let at = jiff::civil::date(year, 1, 1).at(12, 0, 0, 0).to_zoned_datetime(jiff::tz::TimeZone::UTC).unwrap();
            std::fs::File::open(dir.join(name)).unwrap().set_modified(std::time::SystemTime::try_from(at.timestamp()).unwrap()).unwrap();
        }
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.app.set_sort(SortBy::Name, false);
        h.until(|a| a.files().len() == 1 && a.listing_dirs() == 3, "the folder listed");
        let names = |h: &crate::audit_family_1::Harness| (0..4).filter_map(|i| h.app.item_path(i)).map(|p| crate::source::name(&p).trim_end_matches('/').to_string()).collect::<Vec<_>>();
        assert_eq!(names(&h), ["a", "b", "c", "a.png"]);
        (h.app.selected, h.app.cursor) = (1, true);
        h.app.set_sort(SortBy::Date, false);
        assert_eq!(names(&h), ["a", "c", "b", "a.png"]);
        assert_eq!((h.app.selected, h.app.cursor), (2, true), "b/ not selected after the sort by date");
        h.app.set_sort(SortBy::Date, true);
        assert_eq!(names(&h), ["b", "c", "a", "a.png"]);
        assert_eq!((h.app.selected, h.app.cursor), (0, true), "b/ not selected in descending order");
        h.app.set_sort(SortBy::Size, true);
        assert_eq!(names(&h), ["a", "b", "c", "a.png"], "by size the folders by name again");
        assert_eq!(h.app.selected, 1);
    }

    /// #206: the folder reopened back on a place: the last one visited from the row clicked,
    /// inside its folder. Two saved servers with the same login are one place: one saved on
    /// `docs/` (or on the root) does not reopen a folder visited from the other.
    #[test]
    fn last_folder_back_on_a_place() {
        let server = "sftp://me@nas/";
        let (photos, home) = ("sftp://me@nas/photos/", "sftp://me@nas/");
        let phone = "mtp://SERIAL1234/";
        let last = std::collections::HashMap::from([(photos.to_string(), format!("{server}photos/2024/")), (phone.to_string(), phone.to_string()), ("/".to_string(), "/home/me/Pictures/".to_string())]);
        assert_eq!(last_folder_in(&last, "/", server, photos, "photos/").as_deref(), Some("photos/2024/"));
        // The row of the same server on its root, never entered: its own folder.
        assert_eq!(last_folder_in(&last, "/", server, home, ""), None);
        assert_eq!(last_folder_in(&last, "/", server, "sftp://me@nas/docs/", "docs/"), None);
        // Already there: the address as it is; nothing remembered, or the root: as before.
        assert_eq!(last_folder_in(&last, server, server, photos, "photos/"), None);
        assert_eq!(last_folder_in(&last, "/", phone, phone, ""), None);
        // A disk of the computer: as before, whatever was open there.
        assert_eq!(last_folder_in(&last, server, "/", "/", "home/me/"), None);
    }

    /// #314 and Close connection (Piero, 28/11): the folders of the server closed are forgotten,
    /// those of another server and of this computer stay.
    #[test]
    fn close_connection_forgets_the_folder() {
        let at = |k: &str, v: &str| (k.to_string(), v.to_string());
        let mut last = std::collections::HashMap::from([
            at("ftp://me@nas:21/", "ftp://me@nas:21/photos/2024/"),
            at("ftp://me@nas:21/docs/", "ftp://me@nas:21/docs/old/"),
            at("sftp://me@nas/", "sftp://me@nas/photos/"),
            at("/", "/home/me/Pictures/"),
        ]);
        forget_server(&mut last, "ftp://me@nas:21/");
        let mut left: Vec<_> = last.keys().cloned().collect();
        left.sort();
        assert_eq!(left, ["/", "sftp://me@nas/"], "the folders of the server closed still shown under it");
    }

    /// #314: under a device or a saved server of the panel, the folder last visited inside it;
    /// nothing at its root, with nothing remembered, or for another row of the same server.
    #[test]
    fn folder_under_a_row() {
        let (phone, photos, stick) = ("mtp://SERIAL1234/", "sftp://me@nas/photos/", "/run/media/me/STICK/");
        let at = |k: &str, v: &str| (k.to_string(), v.to_string());
        let last = std::collections::HashMap::from([
            at(phone, "mtp://SERIAL1234/Internal storage/DCIM/Camera/"),
            at(photos, "sftp://me@nas/photos/2024/"),
            at("/", "/run/media/me/STICK/DCIM/"),
        ]);
        let rest = |row: &str| folder_under(&last, row).map(|(_, r)| r);
        assert_eq!(folder_under(&last, phone), Some(("mtp://SERIAL1234/Internal storage/DCIM/Camera/".into(), "Internal storage/DCIM/Camera".into())));
        assert_eq!(rest(photos).as_deref(), Some("2024"));
        assert_eq!(rest(stick).as_deref(), Some("DCIM"));
        // Another row of the same server, another stick, a phone never opened: nothing.
        assert_eq!(rest("sftp://me@nas/docs/"), None);
        assert_eq!(rest("sftp://me@nas/"), None);
        assert_eq!(rest("/run/media/me/OTHER/"), None);
        assert_eq!(rest("mtp://OTHER5678/"), None);
        // At its root: nothing under the name.
        let root = std::collections::HashMap::from([at(phone, phone)]);
        assert_eq!(folder_under(&root, phone), None);
        // The folder open on a server, under the row it is in (#314, Piero 25/11).
        assert_eq!(rest_under("sftp://me@nas/photos/2024/", "sftp://me@nas/").as_deref(), Some("photos/2024"));
        assert_eq!(rest_under("sftp://me@nas/docs/", "sftp://me@nas/photos/"), None);
        assert_eq!(rest_under("sftp://me@nas/photos/", "sftp://me@nas/photos/"), None);
    }

    /// #314: on this computer an external disk keeps its last folder apart from the computer's,
    /// so the panel shows each under its own name.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn last_folder_of_each_disk() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("navigation::tests::last_folder_of_each_disk") {
            return;
        }
        let dir = folder("disk-last", &["a.png"]);
        std::fs::create_dir_all(dir.join("disk/DCIM")).unwrap();
        std::fs::create_dir_all(dir.join("home/Pictures")).unwrap();
        let mut h = Harness::new(&dir);
        let root = h.app.dir.clone();
        let disk = format!("/{root}disk/");
        h.app.devices = vec![devices::Device { name: "Disk".into(), path: disk.clone(), phone: false, serial: None, block: None, internal: false }];
        h.app.set_dir(format!("{root}home/Pictures/"));
        h.app.set_dir(format!("{root}disk/DCIM/"));
        assert_eq!(h.app.disk_of(&h.app.dir), Some(disk.clone()));
        assert_eq!(h.app.last_dirs.get(&disk), Some(&format!("/{root}disk/DCIM/")));
        assert_eq!(h.app.last_dirs.get("/"), Some(&format!("/{root}home/Pictures/")), "the computer keeps its own");
        assert_eq!(folder_under(&h.app.last_dirs, &disk).map(|(_, r)| r).as_deref(), Some("DCIM"));
    }

    /// Audit 27/11 F.12 (#314): a disk unplugged and plugged again (or another stick with the same
    /// label, so the same place) opened at the folder last visited on it even when that folder was
    /// gone: an empty grid, no error, and that folder under its name in the panel.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_disk_opens_at_its_root_when_its_last_folder_is_gone() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("navigation::tests::a_disk_opens_at_its_root_when_its_last_folder_is_gone") {
            return;
        }
        let dir = folder("disk-gone", &["a.png"]);
        std::fs::create_dir_all(dir.join("disk/DCIM")).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let mut h = Harness::new(&dir);
        let root = h.app.dir.clone();
        let disk = format!("/{root}disk/");
        let stick = devices::Device { name: "Disk".into(), path: disk.clone(), phone: false, serial: None, block: None, internal: false };
        h.app.devices = vec![stick.clone()];
        h.app.set_dir(format!("{root}disk/DCIM/"));
        h.app.set_dir(format!("{root}home/"));
        std::fs::remove_dir(dir.join("disk/DCIM")).unwrap();
        let ctx = h.ctx.clone();
        h.app.open_device(&ctx, &stick);
        // R07.1: the disk is not asked by the click, which held the window while it did not answer.
        assert_eq!(h.app.dir, format!("{root}disk/DCIM/"), "looked for by the click");
        let at_root = format!("{root}disk/");
        h.until(|a| a.dir == at_root, "the root of the disk, its last folder no longer there");
        // So from a phone, or from another disk of Windows.
        h.app.last_dirs.insert(disk.clone(), format!("{disk}DCIM/"));
        h.app.base = "mtp://MADEUP/".into();
        h.app.open_device(&ctx, &stick);
        assert_eq!((h.app.base.as_str(), &h.app.dir, &h.app.error), ("/", &at_root, &None), "from another place");
        // Unplugged: what was remembered of it goes with it.
        h.app.set_dir(format!("{root}home/"));
        h.app.tx.send(crate::loader::Msg::Devices(Vec::new())).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.last_dirs.get(&disk), None, "the last folder of a disk unplugged kept");
    }

    /// Audit 30/12 N04.d7: the last folder of a disk on the network was looked for by the click, which held the
    /// window while the share did not answer. Not looked for: opened as it is (its error says it).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_last_folder_of_a_disk_of_the_network_is_not_looked_for() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("navigation::tests::the_last_folder_of_a_disk_of_the_network_is_not_looked_for") {
            return;
        }
        let dir = folder("disk-network", &["a.png"]);
        std::fs::create_dir_all(dir.join("disk/DCIM")).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let mut h = Harness::new(&dir);
        let root = h.app.dir.clone();
        let disk = devices::Device { name: "Disk".into(), path: format!("/{root}disk/"), phone: false, serial: None, block: None, internal: false };
        h.app.devices = vec![disk.clone()];
        h.app.set_dir(format!("{root}disk/DCIM/"));
        h.app.set_dir(format!("{root}home/"));
        // Gone, so that a look at it shows: it would open the root.
        std::fs::remove_dir(dir.join("disk/DCIM")).unwrap();
        crate::watch::AS_NETWORK.set(true);
        let ctx = h.ctx.clone();
        h.app.open_device(&ctx, &disk);
        crate::watch::AS_NETWORK.set(false);
        assert_eq!(h.app.dir, format!("{root}disk/DCIM/"));
    }

    /// An address from outside while the editor is open is kept (the last one) and opened once it
    /// is closed; without the editor it opens at once, and "" (just come forward) is never kept.
    #[test]
    fn address_held_while_editing() {
        let mut held = None;
        assert_eq!(hold(true, &mut held, "/home/u/a.jpg".into()), None);
        assert_eq!(hold(true, &mut held, "/home/u/b.jpg".into()), None);
        assert_eq!(hold(true, &mut held, String::new()), Some(String::new()));
        assert_eq!(release(true, &mut held), None, "still editing");
        assert_eq!(release(false, &mut held).as_deref(), Some("/home/u/b.jpg"));
        assert_eq!(release(false, &mut held), None, "once");
        assert_eq!(hold(false, &mut held, "/home/u/c.jpg".into()).as_deref(), Some("/home/u/c.jpg"));
        assert_eq!(held, None);
    }

    #[test]
    fn typed_address_without_quotes() {
        assert_eq!(typed_address(r#" "C:\Photos\" "#), r"C:\Photos\");
        assert_eq!(typed_address(r#""/home/a b""#), "/home/a b");
        assert_eq!(typed_address("sftp://host/dir"), "sftp://host/dir");
        // Only a pair around all of it.
        assert_eq!(typed_address(r#"C:\a"b"#), r#"C:\a"b"#);
        assert_eq!(typed_address(r#""C:\Photos"#), r#""C:\Photos"#);
        // A drive alone: its root on Windows.
        assert_eq!(typed_address(r#" "d:" "#), if cfg!(windows) { r"d:\" } else { "d:" });
        assert_eq!(typed_address("C:\\"), "C:\\");
    }

    #[test]
    fn home_or_is_the_home_folder() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(home_or("."), home.to_string_lossy());
        assert_eq!(home_or("/"), home.to_string_lossy());
    }

    #[test]
    fn typed_address_home() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(typed_address(" ~/Pictures/a.jpg "), home.join("Pictures/a.jpg").to_string_lossy());
        assert_eq!(typed_address("~"), home.join("").to_string_lossy());
        assert_eq!(typed_address(r#""~/a b""#), home.join("a b").to_string_lossy());
        // Only at the start, and not another user's home.
        assert_eq!(typed_address("/tmp/~/a"), "/tmp/~/a");
        assert_eq!(typed_address("~other/a"), "~other/a");
    }

    #[test]
    fn steps() {
        // Three marked images in the viewer: positions among them.
        assert_eq!(step(2, 3, Go::Next, true), 0);
        assert_eq!(step(2, 3, Go::Next, false), 2);
        assert_eq!(step(0, 3, Go::Prev, true), 2);
        assert_eq!(step(0, 3, Go::Prev, false), 0);
        assert_eq!(step(1, 3, Go::First, false), 0);
        assert_eq!(step(1, 3, Go::Last, false), 2);
        assert_eq!(step(0, 1, Go::Next, true), 0);
    }

    /// A folder of a source as the bar shows it: one separator between the base and the folder,
    /// also after a base without one at its end (a network share opened at its root,
    /// `\\nas-prova\foto`, showed its folder as `\\nas-prova\fotoFilm\`, Windows 11, 9/12); the base
    /// alone at the root. Linux and the servers as before.
    #[test]
    fn a_folder_shown_under_its_base() {
        for base in [r"\\nas-prova\foto", r"\\nas-prova\foto\"] {
            assert_eq!(shown(base, "Film/"), r"\\nas-prova\foto\Film\", "{base}");
            assert_eq!(shown(base, "Film/Vecchi/"), r"\\nas-prova\foto\Film\Vecchi\", "{base}");
            assert_eq!(shown(base, ""), base, "the root");
        }
        assert_eq!(shown("//nas-prova/foto", "Film/"), "//nas-prova/foto/Film/");
        assert_eq!(shown(r"C:\", "Users/me/"), r"C:\Users\me\");
        assert_eq!(shown("/", "home/me/Pictures/"), "/home/me/Pictures/");
        assert_eq!(shown("/", ""), "/");
        assert_eq!(shown("sftp://me@nas-prova/", "foto/2024/"), "sftp://me@nas-prova/foto/2024/");
        assert_eq!(shown("mtp://SERIAL/", "Internal storage/DCIM/"), "mtp://SERIAL/Internal storage/DCIM/");
    }

    #[test]
    fn titles() {
        // The grid: the folder.
        assert_eq!(window_title(None, None, "/home/a/Pictures"), "/home/a/Pictures - EyeCanSee");
        // The viewer: the image and where it is among the others.
        assert_eq!(window_title(None, Some(("b.jpg", "2 of 5".into())), "/home/a/Pictures"), "b.jpg (2 of 5) - EyeCanSee");
        // The editor, opened from the grid, from the viewer or on a new image: the file edited.
        assert_eq!(window_title(Some("b.jpg"), None, "/home/a/Pictures"), "b.jpg - EyeCanSee");
        assert_eq!(window_title(Some("b.jpg"), Some(("c.jpg", "3 of 5".into())), "/home/a/Pictures"), "b.jpg - EyeCanSee");
        assert_eq!(window_title(Some("New image.png"), None, "/home/a/Pictures"), "New image.png - EyeCanSee");
    }

    /// `as_text` gives back each name as `in_address` found it.
    #[test]
    fn an_address_as_text() {
        for dir in ["Made%20up/", "100%/", "a%25b%2520/", "%25%25ff/%2", "50% off/", "%é5/"] {
            let address = shown("sftp://nas.invalid/", dir);
            assert_eq!(as_text(&address), format!("sftp://nas.invalid/{dir}"), "{address}");
        }
        assert_eq!(as_text("/made up/a%2520b"), "/made up/a%2520b", "a folder of this computer");
    }

    /// R05.3: a name with "%20" in it, on a server, is said as it is; only the address that opens it
    /// again (the bar, a bookmark) has "%2520". Made-up server and names.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_name_with_a_percent_is_said_as_it_is() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("navigation::tests::a_name_with_a_percent_is_said_as_it_is") {
            return;
        }
        let mut h = Harness::new(&folder("percent-said", &["a.png"]));
        let op = h.app.loader.as_ref().unwrap().store();
        (h.app.base, h.app.dir) = ("sftp://me@nas.invalid/".into(), "Made%20up/".into());
        let address = h.app.display("Made%20up/");
        assert_eq!(address, "sftp://me@nas.invalid/Made%2520up/", "the address to open again");
        assert_eq!(h.app.here(), address, "the bookmark's");
        let ctx = h.ctx.clone();
        h.app.update_title(&ctx);
        assert_eq!(h.app.title, "sftp://me@nas.invalid/Made%20up/ - EyeCanSee");
        assert_eq!(h.app.folder_called(&address), "Made%20up");
        h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec!["Made%20up/My%20photo.jpg".into()], cut: false, text: String::new() });
        let from = h.app.clip_from().unwrap();
        assert!(from.contains("/Made%20up") && !from.contains("%25"), "{from}");
        h.app.tell_saved_as("convert-saved-elsewhere-title", "convert-saved-elsewhere", &h.app.display("Made%20up/My%20photo.jpg"));
        let n = h.app.notice.take().unwrap();
        let text = crate::save_dialogs::plain(&n.text);
        assert!(text.contains("My%20photo.jpg") && !text.contains("%25"), "{text}");
    }
}
