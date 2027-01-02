//! The open folder of a disk of this computer deleted, renamed or moved by another program: the
//! first folder above still there opens, and the bar says so (Piero, 14/12). Found by a reading of
//! the folder, the one after a change on disk (`watch::reread_changed`) or F5's. Until 0.78.0 the
//! folder was read as empty and stayed open. Phones, servers and shares of the network have the
//! rule of `place_watch`; a disk unplugged or unmounted opens the home folder, as `App::on_devices`.

use eframe::egui;

use crate::App;
use crate::source::{self, Error, Listing};

/// The disk whose folder `dir` (absolute) is gone with its mount point, where the desktop mounts
/// disks (`above` is the first folder still there, as `Listing::above`): `/run/media/me/Disk/`.
/// `mount`: where what holds `above` is mounted; `above` itself, it is a disk still there
/// (`/media/Disk`, of fstab).
pub(crate) fn desktop_mount(above: &str, dir: &str, mount: Option<&str>) -> Option<String> {
    if mount.is_some_and(|m| m.trim_matches('/') == above.trim_matches('/')) {
        return None;
    }
    let names: Vec<&str> = above.split('/').filter(|n| !n.is_empty()).collect();
    let name = dir.get(above.len()..)?.split('/').next()?;
    (!cfg!(windows) && matches!(names[..], ["media", _] | ["run", "media", _])).then(|| name.to_string())
}

/// What waits for the reading of a folder of this computer (`App::folder_gone`).
#[derive(Default)]
pub(crate) struct Waiting {
    /// A file of the open folder found gone (`App::notice_gone`): told once the folder is read.
    pub(crate) file: Option<String>,
    /// The folder gone and left, with a reading still to come.
    left: Option<String>,
}

impl App {
    /// The listing `r` of `dir` came: `true` when it is the open folder, gone, and another one is
    /// opened in its place. A file that a read found gone (`notice_gone`) is told now, if its
    /// folder is there: that window would hold the folder, and says less.
    pub(crate) fn folder_gone(&mut self, ctx: &egui::Context, dir: &str, r: &Result<Listing, Error>) -> bool {
        // The one just left, read twice (F5, and a file found gone): nothing of it is kept.
        if dir != self.dir && self.gone_waiting.left.take_if(|left| left.as_str() == dir).is_some() {
            return r.as_ref().is_ok_and(|l| l.missing);
        }
        if dir != self.dir || self.place_of(dir).is_some() {
            return false;
        }
        let file = self.gone_waiting.file.take().filter(|path| source::listed_in(path) == dir);
        let missing = r.as_ref().is_ok_and(|l| l.missing);
        // There, or not read: what the undo said of it is over.
        self.files_undo.reread.take_if(|undone| !missing && undone.as_str() == dir);
        let gone = r.as_ref().is_ok_and(|l| self.leave_gone(ctx, dir, l));
        // In a trash never made, the folder of Android's trashed files is the one above.
        let there = |path: &String| !missing || r.as_ref().is_ok_and(|l| l.above.as_ref() == Some(&source::parent(path)));
        // Deleted and made again (a checkout): the file went with the old folder, or is in the new one.
        let made = |l: Option<&Listing>| l.and_then(|l| l.made);
        let before = made(self.listings.get(dir).and_then(|l| l.as_ref().ok()));
        let another = before.zip(made(r.as_ref().ok())).is_some_and(|(old, new)| old != new);
        if let Some(path) = file.filter(|path| !gone && !another && there(path)) {
            self.tell_removed(ctx, &path);
        }
        gone
    }

    /// The open folder `dir`, gone as its listing `l` says, is left: the first one above still there
    /// opens, or the home folder if its disk was unmounted. Not while EyeCanSee itself deletes or
    /// moves something, whose end says what becomes of the folder, nor under the editor or a window
    /// that asks, as an address from outside waits for them (`holds_outside`): looked at again every
    /// `watch::LOOK_EVERY`. A trash gone is an empty one.
    fn leave_gone(&mut self, ctx: &egui::Context, dir: &str, l: &Listing) -> bool {
        if let Some(disk) = self.disk_unmounted(l) {
            log!("folder {dir:?}: its disk {disk:?} unmounted");
            self.files_undo.reread = None;
            self.go_home_lost(ctx, &disk);
            return true;
        }
        let Some(above) = l.above.as_deref().filter(|_| !source::of_trash(dir) && !self.folder_held()) else { return false };
        // A device still among those shown, its mount point gone: `on_devices` says it.
        if self.disk_of(dir).is_some_and(|d| !above.starts_with(d.trim_start_matches('/'))) {
            return false;
        }
        log!("folder {dir:?} gone: {above:?} opened");
        let parent = match source::name(above) {
            "" => self.display(above),
            name => name.to_string(),
        };
        // The highest folder gone leaves the listings, with all it held, as one deleted here.
        let first = dir[above.len()..].find('/').map_or(dir.len(), |i| above.len() + i + 1);
        self.remove_item(&dir[..first], false);
        self.gone_waiting.left = self.listing_pending.contains(dir).then(|| dir.to_string());
        if self.files_undo.reread.take_if(|undone| undone.as_str() == dir).is_none() {
            self.status.status_note = Some(self.i18n.t_plain("status-folder-gone", &[("name", source::name(dir)), ("parent", &parent)]));
            self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
        }
        true
    }

    /// The disk of the open folder, whose listing `l` came, if it was unmounted: by the name shown
    /// among the devices, or that of its mount point (an internal disk, a disk image), which may
    /// still be there, empty.
    fn disk_unmounted(&self, l: &Listing) -> Option<String> {
        let shown = self.display(&self.dir);
        let was = self.watched.as_ref().and_then(|w| w.mount.as_deref()).filter(|was| crate::devices::mount_of(&shown).is_some_and(|now| now.len() < was.len()));
        let name = was.map(|was| source::name(was).to_string()).or_else(|| {
            let above = l.above.as_deref()?;
            desktop_mount(above, &self.dir, crate::devices::mount_of(&self.display(above)).as_deref())
        })?;
        Some(crate::devices::unplugged_name(&self.devices, &[], &self.base, &shown).unwrap_or(name))
    }

    /// Whether the open folder stays as it is for now, though gone (`folder_gone`).
    pub(crate) fn folder_held(&self) -> bool {
        let moving = self.transfer.as_ref().is_some_and(|(_, cut, ..)| *cut);
        !self.keys_free() || self.opening() || self.deleting.left > 0 || self.delete_restore.restore_busy || moving || self.undoing_files()
    }
}

/// Repeating these tests in many copies at once: one test per copy (`--test-threads=1`). Each of
/// them opens inotify instances, and Linux gives a user 128 in all, a desktop at rest using more
/// than half of them: with none left the watcher does not start, and the test fails for that.
#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use crate::App;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::devices::Device;
    use crate::i18n::I18n;
    use crate::loader::Msg;
    use crate::source::{Deletion, Listing};

    thread_local! {
        /// The listings of the place open, and the lists of devices, given to the window so far.
        pub(crate) static LISTED: Cell<usize> = const { Cell::new(0) };
        pub(crate) static DEVICES: Cell<usize> = const { Cell::new(0) };
    }

    /// The app in English on the folder `at` of this run, made with the small images `names`
    /// (made-up folders and files, only in the folder of this run), listed, the first devices told.
    fn on(at: &str, names: &[&str]) -> (Harness, std::path::PathBuf) {
        let dir = folder(at, names);
        let devices = DEVICES.get();
        let mut h = Harness::start(&format!("{}/", dir.display()));
        h.app.i18n = I18n::new("en");
        h.until(|a| a.listing_pending.is_empty() && matches!(a.listings.get(&a.dir), Some(Ok(l)) if l.files.len() == names.len()), "listed");
        h.until(|_| DEVICES.get() > devices, "the first devices");
        (h, dir)
    }

    /// The open folder read again, twice, as after a change on disk: whatever a reading of it does
    /// by itself is done.
    fn read_again(h: &mut Harness) {
        for _ in 0..2 {
            let before = LISTED.get();
            h.app.tx.send(Msg::Changed).unwrap();
            h.until(|_| LISTED.get() > before, "the open folder read again");
        }
        h.frame(Vec::new());
    }

    /// Nothing tells that the folder is gone: only F5.
    fn untold(h: &mut Harness) {
        h.app.watcher = None;
        h.app.watched = None;
    }

    /// `path` as the app writes a folder of the place open.
    fn dir_of(path: &Path) -> String {
        format!("{}/", path.to_string_lossy().trim_start_matches('/'))
    }

    /// The folder `above` opens, listed, and the bar says that `name` is gone, word for word.
    fn went_up(h: &mut Harness, name: &str, above: &Path) {
        let up = dir_of(above);
        h.until(|a| a.dir == up && a.listing_pending.is_empty() && a.listings.contains_key(&up), "the folder above open");
        let parent = above.file_name().unwrap().to_string_lossy();
        assert_eq!(h.app.status.status_note.as_deref(), Some(format!("The folder {name} no longer exists: {parent} is open now.").as_str()));
        assert!(h.app.status.note_until.is_some() && h.app.error.is_none() && h.app.notice.is_none(), "said for a while, in the bar only");
        assert!(!h.app.listings.keys().any(|k| k.starts_with(&format!("{up}{name}/"))), "its listing kept");
    }

    /// The case seen by Piero (14/12): an empty folder open, deleted from a terminal.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_empty_folder_deleted_outside_is_left() {
        if own_folder("folder_gone::tests::an_empty_folder_deleted_outside_is_left") {
            return;
        }
        let (mut h, dir) = on("top/empty", &[]);
        std::fs::remove_dir(&dir).unwrap();
        went_up(&mut h, "empty", dir.parent().unwrap());
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_empty_folder_deleted_outside_is_left_with_f5() {
        if own_folder("folder_gone::tests::an_empty_folder_deleted_outside_is_left_with_f5") {
            return;
        }
        let (mut h, dir) = on("top/empty-f5", &[]);
        untold(&mut h);
        std::fs::remove_dir(&dir).unwrap();
        h.app.refresh();
        went_up(&mut h, "empty-f5", dir.parent().unwrap());
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_with_files_deleted_outside_is_left() {
        if own_folder("folder_gone::tests::a_folder_with_files_deleted_outside_is_left") {
            return;
        }
        let (mut h, dir) = on("top/full", &["a.png", "b.png"]);
        std::fs::remove_dir_all(&dir).unwrap();
        went_up(&mut h, "full", dir.parent().unwrap());
        let (mut h, dir) = on("top/full-f5", &["a.png", "b.png"]);
        untold(&mut h);
        std::fs::remove_dir_all(&dir).unwrap();
        h.app.refresh();
        went_up(&mut h, "full-f5", dir.parent().unwrap());
    }

    /// Folders above deleted with it: the first one still there opens, the name said is that of
    /// the folder that was open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_first_folder_above_still_there_opens() {
        if own_folder("folder_gone::tests::the_first_folder_above_still_there_opens") {
            return;
        }
        let (mut h, dir) = on("top/one/two/three", &["a.png"]);
        untold(&mut h);
        let top = dir.ancestors().nth(3).unwrap().to_path_buf();
        std::fs::remove_dir_all(top.join("one")).unwrap();
        h.app.refresh();
        went_up(&mut h, "three", &top);
    }

    /// Renamed or moved, it is not there any more either. A folder above it renamed (or put in the
    /// trash by the file manager) sends the folder open no event: found all the same.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_renamed_outside_is_left() {
        if own_folder("folder_gone::tests::a_folder_renamed_outside_is_left") {
            return;
        }
        let (mut h, dir) = on("top/old", &["a.png"]);
        std::fs::rename(&dir, dir.with_file_name("new")).unwrap();
        went_up(&mut h, "old", dir.parent().unwrap());
        let (mut h, dir) = on("top/above/inside", &["a.png"]);
        let above = dir.parent().unwrap();
        std::fs::rename(above, above.with_file_name("elsewhere")).unwrap();
        went_up(&mut h, "inside", above.parent().unwrap());
    }

    /// The viewer on one of its files closes, as with a file gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_viewer_closes_with_its_folder() {
        if own_folder("folder_gone::tests::the_viewer_closes_with_its_folder") {
            return;
        }
        for f5 in [false, true] {
            let (mut h, dir) = on("top/viewed", &["a.png", "b.png"]);
            h.app.activate(1);
            h.until(|a| a.zoom_of == Some(1), "b.png shown");
            if f5 {
                untold(&mut h);
            }
            std::fs::remove_dir_all(&dir).unwrap();
            if f5 {
                h.app.refresh();
            }
            went_up(&mut h, "viewed", dir.parent().unwrap());
            assert!(h.app.viewing.is_none() && !h.app.turn_unsaved(), "the viewer still open");
        }
    }

    /// A file of the folder read just then and found gone (the one in the viewer, a thumbnail): the
    /// folder above opens all the same, without the window that says a file was removed. With the
    /// folder still there, that window comes as before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_file_found_gone_with_its_folder_is_not_told() {
        if own_folder("folder_gone::tests::a_file_found_gone_with_its_folder_is_not_told") {
            return;
        }
        let (mut h, dir) = on("top/read", &["a.png", "b.png"]);
        untold(&mut h);
        let a = h.app.files()[0].path.clone();
        std::fs::remove_file(dir.join("a.png")).unwrap();
        crate::source::mark_gone(a);
        h.until(|app| app.notice.is_some() && app.files().len() == 1, "the window about the file");
        assert!(h.app.dir == dir_of(&dir) && h.app.status.status_note.is_some());
        (h.app.notice, h.app.status.status_note, h.app.status.note_until) = (None, None, None);
        let b = h.app.files()[0].path.clone();
        std::fs::remove_dir_all(&dir).unwrap();
        crate::source::mark_gone(b);
        let up = dir_of(dir.parent().unwrap());
        h.until(|app| app.notice.is_some() || app.dir == up, "read again");
        went_up(&mut h, "read", dir.parent().unwrap());
    }

    /// The editor keeps its page, and the folder does not change under it; once it is closed, the
    /// folder above opens.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_editor_stays_open_then_the_folder_above_opens() {
        if own_folder("folder_gone::tests::the_editor_stays_open_then_the_folder_above_opens") {
            return;
        }
        let (mut h, dir) = on("top/edited", &["a.png"]);
        let a = h.app.files()[0].path.clone();
        h.app.open_editor(Some(a), crate::edit_page::Tool::Select);
        h.until(|app| app.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the image in the editor");
        let here = h.app.dir.clone();
        std::fs::remove_dir_all(&dir).unwrap();
        h.until(|a| a.files().is_empty() && a.listing_pending.is_empty(), "the folder found gone");
        read_again(&mut h);
        assert!(h.app.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor closed, its changes lost");
        assert!(h.app.dir == here && h.app.status.status_note.is_none(), "the folder changed under the editor");
        h.app.editor = None;
        went_up(&mut h, "edited", dir.parent().unwrap());
    }

    /// `h`, its folder changed by EyeCanSee itself: `to` is open, and nothing says it is gone.
    fn not_told(h: &mut Harness, to: &str) {
        h.until(|a| a.dir == to && a.listing_pending.is_empty(), "the folder open after");
        read_again(h);
        assert_eq!((h.app.dir.as_str(), h.app.status.status_note.as_deref()), (to, None));
        assert!(h.app.error.is_none() && h.app.notice.is_none(), "{:?}", h.app.error);
    }

    fn missing(a: &App) -> Msg {
        Msg::Listed(a.base.clone(), a.dir.clone(), Ok(Listing { missing: true, ..Default::default() }))
    }

    /// Deleted, renamed or moved by EyeCanSee itself: as before, without a word, also when the
    /// watcher's reading finds the folder gone before the end of the operation comes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn what_eyecansee_does_itself_is_not_told() {
        if own_folder("folder_gone::tests::what_eyecansee_does_itself_is_not_told") {
            return;
        }
        let (mut h, dir) = on("own/deleted", &["a.png"]);
        let (here, up) = (h.app.dir.clone(), dir_of(dir.parent().unwrap()));
        h.app.start_delete(vec![here], Deletion::Permanent);
        not_told(&mut h, &up);

        // The folder goes first of many items: the end of the deletion still to come.
        let (mut h, dir) = on("own/deleting", &["a.png"]);
        let here = h.app.dir.clone();
        h.app.deleting.left = 1;
        std::fs::remove_dir_all(&dir).unwrap();
        h.app.tx.send(missing(&h.app)).unwrap();
        read_again(&mut h);
        assert!(h.app.dir == here && h.app.status.status_note.is_none(), "told during our own deletion");
        h.app.tx.send(Msg::Deleted(here, Deletion::Permanent, Ok(()))).unwrap();
        not_told(&mut h, &up);

        let (mut h, _) = on("own/named", &["a.png"]);
        let here = h.app.dir.clone();
        h.app.loader.as_ref().unwrap().rename(here, "renamed".into());
        not_told(&mut h, &format!("{up}renamed/"));

        // Moved: the same with a long move under way.
        folder("own/dest", &[]);
        let (mut h, dir) = on("own/moved", &["a.png"]);
        let here = h.app.dir.clone();
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p, true, h.app.base.clone(), format!("{up}dest/")));
        std::fs::rename(&dir, dir.with_file_name("dest").join("moved")).unwrap();
        read_again(&mut h);
        assert!(h.app.dir == here && h.app.status.status_note.is_none(), "told during our own move");
        h.app.tx.send(Msg::Pasted(vec![here], Ok(()))).unwrap();
        h.until(|a| a.dir == up, "the folder above");
        read_again(&mut h);
        assert_eq!(h.app.status.status_note, None);
    }

    /// Ctrl+Z of a copy, in the folder copied: it goes to the trash, the folder above opens, and
    /// the bar says what the undo did, not that the folder is gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_undo_of_the_folder_open_says_only_the_undo() {
        if own_folder("folder_gone::tests::the_undo_of_the_folder_open_says_only_the_undo") {
            return;
        }
        folder("undo/copied", &["b.png"]);
        folder("undo/dest", &[]);
        let (mut h, _) = on("undo", &[]);
        let up = h.app.dir.clone();
        let op = h.app.loader.as_ref().unwrap().store();
        h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![format!("{up}copied/")], cut: false, text: String::new() });
        h.app.paste(Some(format!("{up}dest/")));
        h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && !matches!(a.files_undo.last, crate::file_undo::Last::Nothing), "the copy done");
        h.app.set_dir(format!("{up}dest/copied/"));
        h.until(|a| a.listing_pending.is_empty() && a.files().len() == 1, "the copy open");
        let ctx = h.ctx.clone();
        h.app.undo_files(&ctx);
        h.until(|a| !a.undoing_files() && a.status.status_note.is_some(), "the undo done");
        let said = h.app.status.status_note.clone();
        let dest = format!("{up}dest/");
        h.until(|a| a.dir == dest && a.listing_pending.is_empty(), "the folder above open");
        read_again(&mut h);
        assert_eq!((&h.app.dir, &h.app.status.status_note), (&dest, &said));
    }

    /// A folder that cannot be read is there: as before, its error in the grid.
    #[test]
    #[cfg(unix)]
    fn a_folder_not_readable_is_not_gone() {
        use std::os::unix::fs::PermissionsExt;
        if own_folder("folder_gone::tests::a_folder_not_readable_is_not_gone") {
            return;
        }
        crate::test_skip::as_a_user();
        let (mut h, dir) = on("top/closed", &["a.png"]);
        let here = h.app.dir.clone();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        h.app.refresh();
        h.until(|a| a.listing_pending.is_empty(), "read again");
        read_again(&mut h);
        let failed = matches!(h.app.listings.get(&here), Some(Err(_)));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(h.app.dir == here && h.app.status.status_note.is_none(), "a folder not readable taken for gone");
        assert!(failed, "no error said");
    }

    /// A stick unplugged with one of its folders open: never the system's folder it was mounted
    /// in, and one message, that of the places out of reach, with the home folder.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_stick_unplugged_goes_home_as_before() {
        if own_folder("folder_gone::tests::a_stick_unplugged_goes_home_as_before") {
            return;
        }
        let (mut h, dir) = on("mounts/MADE-UP-STICK/photos", &["a.png"]);
        let (here, stick) = (h.app.dir.clone(), dir.parent().unwrap().to_path_buf());
        let without = h.app.devices.clone();
        h.app.devices.push(Device { name: "Made-up stick".into(), path: format!("{}/", stick.display()), phone: false, serial: None, block: None, internal: false });
        std::fs::remove_dir_all(&stick).unwrap();
        h.until(|a| a.files().is_empty() && a.listing_pending.is_empty(), "the folder found gone");
        read_again(&mut h);
        assert!(h.app.dir == here && h.app.status.status_note.is_none(), "{:?} open, {:?}", h.app.dir, h.app.status.status_note);
        h.app.tx.send(Msg::Devices(without)).unwrap();
        h.until(|a| a.dir == dir_of(&std::env::home_dir().unwrap()), "the home folder");
        assert_eq!(h.app.error, Some(h.app.i18n.t_plain("place-unreached-home", &[("place", "Made-up stick")])));
        assert_eq!(h.app.status.status_note, None, "two messages");
    }

    /// The error of a disk pulled out, as Linux gives it.
    fn eio() -> crate::source::Error {
        ("error-detail", "Input/output error (os error 5)".into())
    }

    /// The app on a folder of a made-up stick, with the devices once it is unplugged.
    fn on_a_stick() -> (Harness, std::path::PathBuf, Vec<Device>) {
        let (mut h, dir) = on("mounts/MADE-UP-STICK/photos", &["a.png"]);
        let without = h.app.devices.clone();
        h.app.devices.push(Device { name: "Made-up stick".into(), path: format!("{}/", dir.parent().unwrap().display()), phone: false, serial: None, block: None, internal: false });
        (h, dir, without)
    }

    /// The stick that holds the open folder `dir` goes, the devices `without` it: the home folder open,
    /// and what the bar says there, also some frames later (`error_leaves_with_page`).
    fn unplugged(h: &mut Harness, dir: &Path, without: Vec<Device>) -> Option<String> {
        // Its own disk, not that of the temporary folder, where the home folder of the test is too.
        h.app.watched.as_mut().unwrap().mount = Some(dir.parent().unwrap().to_string_lossy().into_owned());
        h.app.tx.send(Msg::Devices(without)).unwrap();
        h.until(|a| a.dir == dir_of(&std::env::home_dir().unwrap()), "the home folder");
        let said = h.app.error.clone();
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.error, said, "it did not stay");
        said
    }

    /// The sentence of the home folder opened in place of the made-up stick.
    fn home_said(h: &Harness) -> String {
        h.app.i18n.t_plain("place-unreached-home", &[("place", "Made-up stick")])
    }

    /// D439 (Piero, 27/12): a work on a stick pulled out failed, and a moment later the home folder
    /// opened and its sentence took the place of the error, never seen. Both are said, the work first:
    /// from the viewer too, and for each work that tells its error in the bar.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_work_failed_stays_over_the_home_sentence() {
        if own_folder("folder_gone::tests::a_work_failed_stays_over_the_home_sentence") {
            return;
        }
        for work in ["save", "save from the viewer", "save as", "kept", "delete", "delete gone", "restore", "rename", "new folder"] {
            let (mut h, dir, without) = on_a_stick();
            let (base, path) = (h.app.base.clone(), h.app.files()[0].path.clone());
            if work == "save from the viewer" {
                h.app.viewing = Some(0);
                h.frame(Vec::new());
            }
            let msg = match work {
                "save as" => Msg::Saved(base, format!("{}b.png", h.app.dir), Err(eio())),
                "kept" => Msg::KeptSaved("/made-up/kept.png".into(), dir.join("b.png"), Err(eio())),
                "delete" => Msg::Deleted(path, Deletion::Permanent, Err(eio())),
                "delete gone" => Msg::Deleted(path, Deletion::Permanent, Err((crate::source::NOT_FOUND, "NotFound (permanent) at delete => made up".into()))),
                "restore" => Msg::Restored(path, Err(eio())),
                "rename" => Msg::Renamed(path, Err(eio())),
                "new folder" => Msg::MadeFolder(format!("{}made up/", h.app.dir), Err(eio())),
                _ => Msg::Replaced(base, path, Err(eio())),
            };
            h.app.tx.send(msg).unwrap();
            h.until(|a| a.error.is_some(), work);
            let failed = h.app.error.clone().unwrap();
            if work.starts_with("save") {
                // Named, but for the one the viewer shows (SALNOM).
                let name = match work {
                    "save" => Some("a.png"),
                    "save as" => Some("b.png"),
                    _ => None,
                };
                assert_eq!(failed, h.app.i18n.save_failed_of(name, &eio()), "{work}");
            }
            let said = unplugged(&mut h, &dir, without);
            assert_eq!(said, Some(format!("{failed}\n{}", home_said(&h))), "{work}");
        }
    }

    /// The other way round: the home folder opens first, and the save fails after it. It said only
    /// the save, and no longer why the home folder was open. A second error of the stick takes the place
    /// of the first, not of that sentence; one of another place, of both, as ever.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_work_failing_after_home_keeps_the_home_sentence() {
        if own_folder("folder_gone::tests::a_work_failing_after_home_keeps_the_home_sentence") {
            return;
        }
        let (mut h, dir, without) = on_a_stick();
        let (base, path) = (h.app.base.clone(), h.app.files()[0].path.clone());
        let home = home_said(&h);
        assert_eq!(unplugged(&mut h, &dir, without), Some(home.clone()));
        h.app.tx.send(Msg::Replaced(base, path.clone(), Err(eio()))).unwrap();
        h.until(|a| a.error.as_ref() != Some(&home), "the save said");
        assert_eq!(h.app.error, Some(format!("{}\n{home}", h.app.i18n.save_failed_of(Some("a.png"), &eio()))));
        let first = h.app.error.clone();
        h.app.tx.send(Msg::Renamed(path, Err(eio()))).unwrap();
        h.until(|a| a.error != first, "the rename said");
        let renamed = h.app.i18n.error("error-detail", &eio().1);
        assert_eq!(h.app.error, Some(format!("{renamed}\n{home}")));
        h.app.tx.send(Msg::Renamed(format!("{}a.png", h.app.dir), Err(eio()))).unwrap();
        h.until(|a| a.error.as_ref() == Some(&renamed), "the rename in the home folder said alone");
    }

    /// D458 (Kubuntu, 28/12): Delete, its three ways, Restore, Rename, New folder and the names asked
    /// before a paste, each run on a stick that goes a moment after its error: the bar said the library's
    /// English, or a file not there. The folder asked for is a file, so each fails with the system's own
    /// words, whoever runs the test.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_command_on_a_stick_pulled_out_says_the_disk() {
        use crate::source::TRASH_DIR;
        use crate::stick::pretend;
        if own_folder("folder_gone::tests::a_command_on_a_stick_pulled_out_says_the_disk") {
            return;
        }
        let texts = [
            ("en", "The disk was disconnected.", "Made-up stick can't be reached: it is disconnected or not answering. The home folder is open now."),
            ("it", "Il disco è stato scollegato.", "Made-up stick non si raggiunge: è scollegato o non risponde. Ora è aperta la cartella home."),
        ];
        for (lang, gone, home) in texts {
            for work in ["system trash", "trash folder", "permanent", "restore", "rename", "new folder", "paste"] {
                for home_first in [false, true] {
                    let (mut h, dir, without) = on_a_stick();
                    h.app.i18n = I18n::new(lang);
                    pretend::on_disk(dir.parent().unwrap(), pretend::gone_from);
                    let (photo, under) = (h.app.files()[0].path.clone(), format!("{}/", h.app.files()[0].path));
                    if home_first {
                        assert_eq!(unplugged(&mut h, &dir, without.clone()).as_deref(), Some(home));
                    }
                    let loader = h.app.loader.as_ref().unwrap();
                    let delete = |how| loader.delete(vec![format!("{under}b.png")], how);
                    match work {
                        "system trash" => delete(Deletion::SystemTrash),
                        "trash folder" => delete(Deletion::TrashFolder),
                        "permanent" => delete(Deletion::Permanent),
                        "restore" => loader.restore(format!("{under}{TRASH_DIR}/b.png"), crate::source::Conflict::Ask, true),
                        "rename" => loader.rename(format!("{under}b.png"), "c.png".into()),
                        "new folder" => loader.make_folder(format!("{under}made up/")),
                        _ => {
                            h.app.clip = Some(crate::transfer::Clip { op: loader.store(), base: h.app.base.clone(), paths: vec![photo], cut: false, text: String::new() });
                            h.app.paste(Some(under));
                        }
                    }
                    let both = format!("{gone}\n{home}");
                    if home_first {
                        h.until(|a| a.error.as_deref() != Some(home), work);
                    } else {
                        h.until(|a| a.error.is_some(), work);
                        assert_eq!(h.app.error.as_deref(), Some(gone), "{lang}, {work}");
                        unplugged(&mut h, &dir, without);
                    }
                    assert_eq!(h.app.error, Some(both), "{lang}, {work}, home first: {home_first}");
                }
            }
        }
    }

    /// D458: of many files being deleted as the stick goes, the same message also says how many were not deleted, with
    /// the stick's name, whichever comes first, the error or the home folder.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_deletion_on_a_stick_pulled_out_says_how_many_are_left() {
        use crate::stick::pretend;
        if own_folder("folder_gone::tests::a_deletion_on_a_stick_pulled_out_says_how_many_are_left") {
            return;
        }
        let texts = [
            ("en", "The disk was disconnected.\n3 files were not deleted: Made-up stick could not be reached. Try again."),
            ("it", "Il disco è stato scollegato.\n3 file non sono stati eliminati: Made-up stick non si raggiungeva. Riprova."),
        ];
        // One for all the turns: the first disk of a folder is the one looked at (`on_disk`).
        let go = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        for (lang, said) in texts {
            for home_first in [false, true] {
                let (mut h, dir, without) = on_a_stick();
                h.app.i18n = I18n::new(lang);
                go.store(false, std::sync::atomic::Ordering::SeqCst);
                let told = go.clone();
                // The disk goes only when told: the error waits for it.
                pretend::on_disk(dir.parent().unwrap(), move |sys| {
                    crate::test_wait::Wait::within(60).until("the disk told to go", || told.load(std::sync::atomic::Ordering::SeqCst));
                    pretend::gone_from(sys);
                });
                let go = || go.store(true, std::sync::atomic::Ordering::SeqCst);
                // Below a file, so the system refuses the first.
                let under = format!("{}/", h.app.files()[0].path);
                h.app.start_delete(["b.png", "c.png", "d.png"].map(|n| format!("{under}{n}")).to_vec(), Deletion::Permanent);
                let home = home_said(&h);
                if home_first {
                    assert_eq!(unplugged(&mut h, &dir, without), Some(home.clone()));
                    go();
                    h.until(|a| a.error.as_ref() != Some(&home), "the error of the deletion");
                } else {
                    go();
                    h.until(|a| a.error.is_some(), "the error of the deletion");
                    assert_eq!(h.app.error.as_deref(), Some(said));
                    unplugged(&mut h, &dir, without);
                }
                assert_eq!(h.app.error, Some(format!("{said}\n{home}")), "{lang}, home first: {home_first}");
            }
        }
    }

    /// The same on a phone and on a server, whose answers come with their place (`Msg::At`) and, once
    /// it was left, were dropped without a word. Still dropped: what is no error or asks a question,
    /// what is of another place left, and all of them once the bar no longer shows that sentence.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_work_failing_on_a_phone_or_a_server_after_home() {
        if own_folder("folder_gone::tests::a_work_failing_on_a_phone_or_a_server_after_home") {
            return;
        }
        // Made-up places.
        for base in ["mtp://FAKE-SERIAL/", "sftp://demo@nas.example.com/"] {
            for case in ["delete", "delete gone", "restore", "rename", "new folder", "renamed", "restore taken", "another place", "closed"] {
                let (mut h, _) = on("place-left", &[]);
                (h.app.base, h.app.dir) = (base.into(), "DCIM/".into());
                let ctx = h.ctx.clone();
                h.app.go_home_lost(&ctx, "Made-up place");
                h.until(crate::place_watch::tests::at_home, "the home folder");
                let home = h.app.i18n.t_plain("place-unreached-home", &[("place", "Made-up place")]);
                assert_eq!(h.app.error.as_ref(), Some(&home));
                if case == "closed" {
                    h.app.error = None;
                }
                let path = "DCIM/a.png".to_string();
                let not_there = "NotFound (permanent) at delete => made up".to_string();
                let msg = match case {
                    "delete" => Msg::Deleted(path, Deletion::Permanent, Err(eio())),
                    "delete gone" => Msg::Deleted(path, Deletion::Permanent, Err((crate::source::NOT_FOUND, not_there))),
                    "restore" => Msg::Restored(path, Err(eio())),
                    "restore taken" => Msg::Restored(path, Err(("error-exists", "DCIM/a.png".into()))),
                    "new folder" => Msg::MadeFolder("DCIM/made up/".into(), Err(eio())),
                    "renamed" => Msg::Renamed(path, Ok("DCIM/b.png".into())),
                    _ => Msg::Renamed(path, Err(eio())),
                };
                let of = if case == "another place" { "mtp://FAKE-OTHER/" } else { base };
                h.app.tx.send(Msg::At(of.into(), Box::new(msg))).unwrap();
                for _ in 0..3 {
                    h.frame(Vec::new());
                }
                let failed = match case {
                    "delete" | "restore" | "rename" | "new folder" => Some(h.app.i18n.error("error-detail", &eio().1)),
                    "delete gone" => Some(h.app.i18n.fault(crate::fault::Kind::NotFound, Some("a.png"))),
                    _ => None,
                };
                let says = failed.map_or_else(|| home.clone(), |failed| format!("{failed}\n{home}"));
                assert_eq!(h.app.error, (case != "closed").then_some(says), "{base}, {case}");
            }
        }
    }

    /// A paste from the stick to another disk, its error in the bar and not in a window: it is of the
    /// stick too, whichever comes first, the error or the home folder.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_from_a_stick_pulled_out() {
        if own_folder("folder_gone::tests::a_paste_from_a_stick_pulled_out") {
            return;
        }
        for home_first in [false, true] {
            let (mut h, dir, without) = on_a_stick();
            let to = dir_of(&folder("paste-arrival", &[]));
            let op = h.app.loader.as_ref().unwrap().store();
            let clip = crate::transfer::Clip { op: op.clone(), base: h.app.base.clone(), paths: vec![h.app.files()[0].path.clone()], cut: false, text: String::new() };
            let p = crate::transfer::Progress::default();
            // The paste itself, for what it notes of its two folders; its error is made up below.
            h.app.rt.block_on(crate::transfer::run(&clip, &op, &h.app.base, &to, &Default::default(), &p)).1.unwrap();
            h.app.transfer = Some((std::sync::Arc::new(p), false, h.app.base.clone(), to));
            // No window tells its end when EyeCanSee was to close after it (`tell_transfer`).
            h.app.ending.quit_after_transfer = true;
            let failed = h.app.i18n.error("error-detail", &eio().1);
            let pasted = Msg::Pasted(Vec::new(), Err(eio()));
            if home_first {
                assert_eq!(unplugged(&mut h, &dir, without), Some(home_said(&h)));
                h.app.tx.send(pasted).unwrap();
                h.until(|a| a.transfer.is_none(), "the end of the paste");
            } else {
                h.app.tx.send(pasted).unwrap();
                h.until(|a| a.error.as_ref() == Some(&failed), "the paste said");
                unplugged(&mut h, &dir, without);
            }
            assert_eq!(h.app.error, Some(format!("{failed}\n{}", home_said(&h))), "home first: {home_first}");
        }
    }

    /// `say_failed` itself: the sentence of the home folder stays under an error of the place left, also
    /// when only one of its addresses is there, as long as the bar still shows it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_error_of_a_work_and_the_home_sentence() {
        if own_folder("folder_gone::tests::an_error_of_a_work_and_the_home_sentence") {
            return;
        }
        let (mut h, _) = on("say-failed", &[]);
        let [on_it, elsewhere] = ["/made-up/STICK/a.png", "/made-up/other/b.png"].map(String::from);
        h.app.status.home_said = Some(("made-up home".into(), "/made-up/STICK".into()));
        for (bar, at, says) in [
            (Some("made-up home"), vec![on_it.clone()], "made-up error\nmade-up home"),
            (Some("before\nmade-up home"), vec![elsewhere.clone(), on_it.clone()], "made-up error\nmade-up home"),
            (Some("made-up home"), vec![elsewhere], "made-up error"),
            (Some("another"), vec![on_it.clone()], "made-up error"),
            (None, vec![on_it], "made-up error"),
        ] {
            h.app.error = bar.map(String::from);
            h.app.say_failed(&at, "made-up error".into());
            assert_eq!(h.app.error.as_deref(), Some(says), "{bar:?}, {at:?}");
        }
    }

    /// Only the error of a work on the stick, and only while the bar shows it: not one of something
    /// else, one closed with the ✕, one another took the place of, one of a folder left meanwhile, or
    /// one of another place that came with the stick open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_error_no_longer_shown_does_not_come_back_at_home() {
        if own_folder("folder_gone::tests::an_error_no_longer_shown_does_not_come_back_at_home") {
            return;
        }
        for case in ["not of a work", "closed", "another", "folder left", "another place"] {
            let (mut h, dir, without) = on_a_stick();
            if case != "not of a work" {
                let path = if case == "another place" { "made-up/elsewhere/a.png".into() } else { h.app.files()[0].path.clone() };
                h.app.tx.send(Msg::Replaced(h.app.base.clone(), path, Err(eio()))).unwrap();
                h.until(|a| a.error.is_some(), "the save said");
                h.frame(Vec::new());
            }
            let mut open = dir.clone();
            match case {
                "another place" => {}
                "closed" => h.app.error = None,
                "folder left" => {
                    // A folder inside the open one, so that the stick is that of the others.
                    open = dir.join("inside");
                    std::fs::create_dir(&open).unwrap();
                    h.app.set_dir(dir_of(&open));
                    h.until(|a| a.error.is_none(), "the error gone with its folder");
                }
                _ => h.app.error = Some("made-up old error".into()),
            }
            let said = unplugged(&mut h, &open, without);
            assert_eq!(said, Some(home_said(&h)), "{case}");
        }
    }

    /// As `a_work_failed_stays_over_the_home_sentence`, the disk found unmounted by the reading of its
    /// folder (`leave_gone`), before the list of the devices.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_save_failed_stays_when_its_folder_is_found_gone() {
        if own_folder("folder_gone::tests::a_save_failed_stays_when_its_folder_is_found_gone") {
            return;
        }
        let (mut h, dir) = on("disks/MADE-UP-DISK/photos", &["a.png"]);
        h.app.tx.send(Msg::Replaced(h.app.base.clone(), h.app.files()[0].path.clone(), Err(eio()))).unwrap();
        h.until(|a| a.error.is_some(), "the save said");
        h.app.watched.as_mut().unwrap().mount = Some(dir.parent().unwrap().to_string_lossy().into_owned());
        std::fs::remove_dir_all(&dir).unwrap();
        h.until(|a| a.dir == dir_of(&std::env::home_dir().unwrap()), "the home folder");
        let home = h.app.i18n.t_plain("place-unreached-home", &[("place", "MADE-UP-DISK")]);
        assert_eq!(h.app.error, Some(format!("{}\n{home}", h.app.i18n.save_failed_of(Some("a.png"), &eio()))));
    }

    /// The folder of a share, gone or the share out of reach: the rule of the places
    /// (`place_watch`), also with F5.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_of_a_share_stays_with_its_own_rule() {
        if own_folder("folder_gone::tests::a_folder_of_a_share_stays_with_its_own_rule") {
            return;
        }
        crate::watch::AS_NETWORK.set(true);
        let (mut h, dir) = on("nas/photos", &["a.png"]);
        let here = h.app.dir.clone();
        std::fs::remove_dir_all(&dir).unwrap();
        h.app.refresh();
        h.until(|a| a.listing_pending.is_empty() && a.files().is_empty(), "read again");
        read_again(&mut h);
        assert!(h.app.dir == here && h.app.status.status_note.is_none(), "{:?}", h.app.status.status_note);
    }

    /// A trash deleted (or emptied) with the window on it is an empty trash: it stays open,
    /// without a word.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_trash_gone_is_an_empty_one() {
        if own_folder("folder_gone::tests::a_trash_gone_is_an_empty_one") {
            return;
        }
        let trash = format!("top/{}", crate::source::TRASH_DIR);
        let (mut h, dir) = on(&trash, &["a.png"]);
        let here = h.app.dir.clone();
        std::fs::remove_dir_all(&dir).unwrap();
        h.until(|a| a.files().is_empty() && a.listing_pending.is_empty(), "the trash read again");
        read_again(&mut h);
        // One of its files found gone by a read, before the trash was read again: not a word either.
        let (ctx, gone) = (h.ctx.clone(), Listing { missing: true, above: Some(dir_of(dir.parent().unwrap())), ..Default::default() });
        h.app.gone_waiting.file = Some(format!("{here}a.png"));
        assert!(!h.app.folder_gone(&ctx, &here, &Ok(gone)) && h.app.gone_waiting.file.is_none() && h.app.notice.is_none());
        h.app.refresh();
        read_again(&mut h);
        assert_eq!((h.app.dir.as_str(), h.app.status.status_note.as_deref()), (here.as_str(), None));
        assert!(h.app.error.is_none() && matches!(h.app.listings.get(&here), Some(Ok(_))), "{:?}", h.app.error);
    }

    /// Android's trashed files are in the folder above, but listed in its trash: one read there and
    /// found gone is told as any other.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_trashed_file_found_gone_is_told_in_the_trash() {
        if own_folder("folder_gone::tests::a_trashed_file_found_gone_is_told_in_the_trash") {
            return;
        }
        // A made-up name, as Android writes them.
        let (mut h, dir) = on("card", &[]);
        std::fs::copy(folder("made", &["a.png"]).join("a.png"), dir.join(".trashed-1-a.png")).unwrap();
        // The trash folder itself was never made, as on a card only a phone wrote to.
        h.app.set_dir(format!("{}{}/", dir_of(&dir), crate::source::TRASH_DIR));
        h.until(|a| a.listing_pending.is_empty() && a.files().len() == 1, "the trash listed");
        let path = h.app.files()[0].path.clone();
        std::fs::remove_file(dir.join(".trashed-1-a.png")).unwrap();
        crate::source::mark_gone(path);
        h.until(|a| a.notice.is_some() && a.files().is_empty(), "the window about the file");
    }

    /// An undo's reading that gives an error ends what the undo says: the folder gone later is told.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_undo_read_with_an_error_does_not_hush_the_next_time() {
        if own_folder("folder_gone::tests::an_undo_read_with_an_error_does_not_hush_the_next_time") {
            return;
        }
        let (mut h, dir) = on("top/undone", &["a.png"]);
        let (ctx, here) = (h.ctx.clone(), h.app.dir.clone());
        h.app.files_undo.reread = Some(here.clone());
        assert!(!h.app.folder_gone(&ctx, &here, &Err(("error-source", "made up".into()))));
        std::fs::remove_dir_all(&dir).unwrap();
        went_up(&mut h, "undone", dir.parent().unwrap());
    }

    /// Deleted and made again at once (a checkout): still open, and what comes into the new folder
    /// is seen without F5, as the watcher was on the old one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_made_again_at_once_stays_open() {
        if own_folder("folder_gone::tests::a_folder_made_again_at_once_stays_open") {
            return;
        }
        let (mut h, dir) = on("top/again", &["a.png"]);
        let (here, a) = (h.app.dir.clone(), h.app.files()[0].path.clone());
        let png = std::fs::read(dir.join("a.png")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        // Its thumbnail still being read then: nothing is said of a file that went with its folder.
        crate::source::mark_gone(a);
        h.until(|a| a.files().is_empty() && a.listing_pending.is_empty(), "the new folder read");
        read_again(&mut h);
        assert_eq!((h.app.dir.as_str(), h.app.status.status_note.as_deref()), (here.as_str(), None));
        std::fs::write(dir.join("new.png"), png).unwrap();
        h.until(|a| a.files().len() == 1, "the file of the new folder seen by itself");
        assert_eq!(h.app.dir, here);
    }

    /// A folder gone before it is opened with a click in the left panel: the same.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_gone_before_the_click_is_left_too() {
        if own_folder("folder_gone::tests::a_folder_gone_before_the_click_is_left_too") {
            return;
        }
        folder("tree/clicked", &["b.png"]);
        let (mut h, dir) = on("tree", &["a.png"]);
        untold(&mut h);
        std::fs::remove_dir_all(dir.join("clicked")).unwrap();
        let clicked = format!("{}clicked/", h.app.dir);
        h.app.set_dir(clicked);
        went_up(&mut h, "clicked", &dir);
    }

    /// An address typed that is not there says so, as before, and the folder open stays; the last
    /// folder gone at the start opens the home folder, without a word.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_address_not_there_and_the_start_as_before() {
        if own_folder("folder_gone::tests::an_address_not_there_and_the_start_as_before") {
            return;
        }
        let (mut h, dir) = on("typed", &["a.png"]);
        let (here, ctx) = (h.app.dir.clone(), h.ctx.clone());
        let nowhere = dir.join("made-up-folder").display().to_string();
        h.app.open_source(&ctx, &nowhere);
        h.until(|a| a.error.is_some(), "the address said not there");
        assert_eq!(h.app.error, Some(h.app.i18n.error(crate::source::ADDRESS_MISSING, &nowhere)));
        assert_eq!((h.app.dir.as_str(), h.app.status.status_note.as_deref()), (here.as_str(), None));
        let settings = crate::settings::Settings { check_updates: false, tips: false, remember_location: true, last_location: Some(nowhere), ..Default::default() };
        let app = App::new(&eframe::egui::Context::default(), settings, None);
        assert_eq!(app.dir, dir_of(&std::env::home_dir().unwrap()));
        assert!(app.error.is_none() && app.status.status_note.is_none(), "{:?}", app.error);
    }

    /// An internal disk or a disk image unmounted with one of its folders open, or the disk itself:
    /// the home folder, said as a stick unplugged (Piero, 14/12), whether its mount point goes too
    /// (as the desktop does) or stays, empty (one of fstab). A real mount, in a namespace of its own:
    /// `unshare --user --map-root-user --mount <test program> --ignored --exact <this test>`.
    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "mounts a made-up disk: run inside unshare"]
    fn a_disk_unmounted_goes_home_live() {
        crate::test_live::own_mounts();
        if own_folder("folder_gone::tests::a_disk_unmounted_goes_home_live") {
            return;
        }
        let run = |program: &str, args: &[&str]| assert!(std::process::Command::new(program).args(args).status().unwrap().success(), "{program} {args:?}: inside unshare?");
        for (inside, kept) in [("photos", false), ("photos", true), ("", true)] {
            let disk = folder("disks/MADE-UP-DISK", &[]);
            let at = disk.to_string_lossy().into_owned();
            run("mount", &["-t", "tmpfs", "made-up", &at]);
            let (mut h, _) = on(&format!("disks/MADE-UP-DISK/{inside}"), &["a.png"]);
            run("umount", &[&at]);
            if !kept {
                std::fs::remove_dir(&disk).unwrap();
            }
            h.until(|a| a.dir == dir_of(&std::env::home_dir().unwrap()), &format!("the home folder ({inside:?}, mount point kept: {kept})"));
            read_again(&mut h);
            assert_eq!(h.app.error, Some(h.app.i18n.t_plain("place-unreached-home", &[("place", "MADE-UP-DISK")])));
            assert_eq!(h.app.status.status_note, None, "two messages");
        }
        // A folder deleted on a disk mounted in /media itself (fstab): the disk opens.
        run("mount", &["-t", "tmpfs", "made-up", "/media"]);
        std::fs::create_dir("/media/MADE-UP-DISK").unwrap();
        run("mount", &["-t", "tmpfs", "made-up", "/media/MADE-UP-DISK"]);
        let (mut h, dir) = on("/media/MADE-UP-DISK/photos", &["a.png"]);
        std::fs::remove_dir_all(&dir).unwrap();
        went_up(&mut h, "photos", Path::new("/media/MADE-UP-DISK"));
    }

    /// As `a_disk_unmounted_goes_home_live`, without a mount: the disk where the folder was when it
    /// opened is no longer in the mount table.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_disk_no_longer_mounted_goes_home() {
        if own_folder("folder_gone::tests::a_disk_no_longer_mounted_goes_home") {
            return;
        }
        let (mut h, dir) = on("disks/MADE-UP-DISK/photos", &["a.png"]);
        let disk = dir.parent().unwrap().to_string_lossy().into_owned();
        h.app.watched.as_mut().unwrap().mount = Some(disk);
        std::fs::remove_dir_all(&dir).unwrap();
        h.until(|a| a.dir == dir_of(&std::env::home_dir().unwrap()), "the home folder");
        assert_eq!(h.app.error, Some(h.app.i18n.t_plain("place-unreached-home", &[("place", "MADE-UP-DISK")])));
        assert_eq!(h.app.status.status_note, None, "two messages");
    }

    /// A disk gone with its mount point: never the system's folder that held it.
    #[test]
    fn a_disk_of_the_desktop_is_known_by_its_place() {
        let here = !cfg!(windows);
        let disk = |above, dir| super::desktop_mount(above, dir, Some("/"));
        assert_eq!(disk("run/media/someone/", "run/media/someone/MADE-UP/photos/"), here.then(|| "MADE-UP".to_string()));
        assert_eq!(disk("media/someone/", "media/someone/MADE-UP/"), here.then(|| "MADE-UP".to_string()));
        assert_eq!(disk("run/media/someone/MADE-UP/", "run/media/someone/MADE-UP/photos/"), None, "the disk is there");
        assert_eq!(disk("home/someone/", "home/someone/photos/"), None);
        assert_eq!(disk("", "photos/"), None);
        // A disk of fstab is there itself, in /media: a folder of it deleted is only a folder.
        let fstab = |mount| super::desktop_mount("media/MADE-UP/", "media/MADE-UP/photos/", Some(mount));
        assert_eq!(fstab("/media/MADE-UP"), None, "the disk is there");
        assert_eq!(fstab("/"), here.then(|| "photos".to_string()), "a user's folder of /media");
    }

    /// The bar's sentence, word for word (Piero, 14/12).
    #[test]
    fn the_sentence_word_for_word() {
        let said = |lang| I18n::new(lang).t_plain("status-folder-gone", &[("name", "a_b*"), ("parent", "C:\\")]);
        assert_eq!(said("en"), "The folder a_b* no longer exists: C:\\ is open now.");
        assert_eq!(said("it"), "La cartella a_b* non c'è più: ora è aperta C:\\.");
    }
}
