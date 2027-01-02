//! Viewer: the image at full window, zoom and pan, its keys, the images read ahead.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Key};

use crate::navigation::Go;
use crate::actions::Act;
use crate::transform::Turn;
use crate::{App, browser, paint, zoom};
// Full screen moved to its module (R18), still reached as `crate::viewer::…`.
pub(crate) use crate::full_screen::{ahead, bare, enter_full, full_label, full_screen, full_step, toggle_full};

/// Images kept in memory around the one open in the viewer, on each side.
pub(crate) const AROUND: usize = 2;

/// The images the viewer moves among (`App::viewer_set`): the whole folder, or the marked ones
/// (positions in `files()`, in order).
pub(crate) enum Among {
    Folder(usize),
    Marked(Arc<[usize]>),
}

impl Among {
    pub(crate) fn len(&self) -> usize {
        match self {
            Among::Folder(n) => *n,
            Among::Marked(m) => m.len(),
        }
    }

    /// The `k`-th of them, as a position in `files()`.
    pub(crate) fn get(&self, k: usize) -> usize {
        match self {
            Among::Folder(_) => k,
            Among::Marked(m) => m[k],
        }
    }

    /// Where the file at `i` in `files()` is among them.
    pub(crate) fn find(&self, i: usize) -> Option<usize> {
        match self {
            Among::Folder(n) => (i < *n).then_some(i),
            Among::Marked(m) => m.binary_search(&i).ok(),
        }
    }
}

/// An Esc left full screen and has not been let go yet: it does not close EyeCanSee (#320).
// ponytail: one flag for the one window; a release missed while the window had no focus costs one
// more Esc, never a close.
static ESC_FROM_FULL: AtomicBool = AtomicBool::new(false);

/// Outside the viewer (the grid's Esc, #384): the Esc that left full screen is still held down,
/// its repeats coming as new presses; let go in this pass, it no longer is.
pub(crate) fn esc_held(ctx: &egui::Context) -> bool {
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, pressed: false, .. }))) {
        ESC_FROM_FULL.store(false, Ordering::Relaxed);
    }
    ESC_FROM_FULL.load(Ordering::Relaxed)
}

impl App {
    /// Esc in the viewer, `close`: pressed in this pass (taken already).
    fn viewer_esc(&mut self, ctx: &egui::Context, close: bool) {
        // Esc in full screen leaves it first, with the bars back; then as the window's ✕: the
        // viewer, or EyeCanSee when the ✕ closes it (#320), never with the key held down.
        // The Esc that left full screen counts as held until it is let go: leaving full screen
        // takes the window's focus away and back (GNOME), and egui then forgets the key was down,
        // so its repeats came as new presses and closed EyeCanSee (Piero's test L4, 24/11).
        let (repeat, released) = ctx.input(|i| {
            let esc = |down: bool, rep: bool| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, pressed, repeat, .. } if *pressed == down && (!down || *repeat == rep)));
            (esc(true, true), esc(false, false))
        });
        if released {
            ESC_FROM_FULL.store(false, Ordering::Relaxed);
        }
        if close {
            let held = repeat || ESC_FROM_FULL.load(Ordering::Relaxed);
            match crate::window_close::on_esc(self.settings.close_to_grid, full_screen(ctx), held) {
                crate::window_close::Esc::LeaveFullScreen => {
                    ESC_FROM_FULL.store(true, Ordering::Relaxed);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
                crate::window_close::Esc::Viewer => self.close_viewer(),
                crate::window_close::Esc::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                crate::window_close::Esc::Nothing => {}
            }
        }
    }

    /// A double click on the viewer (#349): back to the grid, or full screen in and out, as chosen
    /// in the Options; while measuring, Measure's (`measuring`). The leaving and entering of F11.
    pub(crate) fn viewer_double_click(&mut self, ctx: &egui::Context, measuring: bool) {
        match crate::window_close::on_double_click(self.settings.double_click_full, full_screen(ctx), measuring) {
            crate::window_close::Double::Grid => self.close_viewer(),
            crate::window_close::Double::EnterFullScreen => enter_full(ctx),
            crate::window_close::Double::LeaveFullScreen => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false)),
            crate::window_close::Double::Nothing => {}
        }
    }

    /// #311 (Piero, 24/11): in the viewer a button of the bars that has the keyboard (reached with
    /// Tab) keeps only Tab, Shift+Tab, Enter and Space, and on the zoom slider ← and →; any other
    /// key, these too with Shift, Ctrl or Alt, lets it go first, so the viewer reads the key as with
    /// nothing focused: Esc, the arrows, and the own keys of a video, a panorama, a model or a
    /// drawing. So do the menus lit with Alt or F10, or two would be lit. Before the pass (`raw_input_hook`), so
    /// that egui does not move the keyboard to another button with the arrows.
    pub(crate) fn viewer_bar_keys(&mut self, ctx: &egui::Context, raw: &egui::RawInput) {
        let modal = ctx.memory(|m| m.top_modal_layer()).is_some();
        // Not with a page over the viewer (Save as, Find duplicates, Edit pages): its controls keep the keys.
        let page = self.convert.is_some() || self.page_over();
        let menus = crate::menu::keys_ui::lit_bar(ctx);
        if self.viewing.is_none() || self.editor.is_some() || page || modal || ctx.text_edit_focused() || (egui::Popup::is_any_open(ctx) && !menus) {
            return;
        }
        let Some(id) = ctx.memory(|m| m.focused()) else { return };
        // Only a button of the viewer's own bars, not a window over it (Options, New image, the guide).
        if ctx.read_response(id).is_none_or(|r| r.layer_id.order != egui::Order::Background) {
            return;
        }
        let slider = crate::zoom_bar::slider_focused(ctx);
        // The picture itself (`name_shown`) is no button: Enter and Space on it are the viewer's too (audit N44.d1).
        let button = ctx.data(|d| d.get_temp(egui::Id::unique("viewer-shown"))) != Some(id);
        let other = raw.events.iter().any(|e| match e {
            // Ctrl + C, X and V come as these, not as keys.
            egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) | egui::Event::PasteImage(_) => true,
            // Shift comes as a key too, before the Tab it goes with: alone it is no key of the viewer.
            egui::Event::Key { key, pressed: true, .. } if crate::menu::keys_ui::is_modifier(*key) => false,
            egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } => !(modifiers.is_none() || modifiers.shift_only()),
            egui::Event::Key { key, pressed: true, modifiers, .. } => modifiers.any() || !(button && matches!(key, Key::Enter | Key::Space) || slider && matches!(key, Key::ArrowLeft | Key::ArrowRight)),
            _ => false,
        });
        if other || menus {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    /// Ctrl with +, − and 0 is the zoom of what is open, a picture, a PDF, a drawing, a 3D model or the
    /// editor's picture, as Ctrl and the wheel (Piero, 2/1: they made the interface larger); egui keeps them,
    /// for the size of the interface, in the grid, under a window and on what has no zoom (a video). A window
    /// that keeps the keys to itself (`asking_keys`) keeps these from egui too, as before: nothing changes.
    pub(crate) fn ctrl_plus_of(&self, ctx: &egui::Context) {
        let open = self.editor.is_some() || self.viewing.is_some() && !self.viewing_video() && !self.playing_motion();
        let window = self.asking() || self.window_opened().is_some() || ctx.memory(|m| m.top_modal_layer().is_some());
        ctx.options_mut(|o| o.zoom_with_keyboard = !open || window);
    }

    pub(crate) fn viewer_keys(&mut self, ctx: &egui::Context) {
        // A modal window (Rename, Delete…) has the keys: its Esc closed the viewer and was taken,
        // the window stayed open over the grid (Piero, 17/11). Egui drops the text field's focus
        // on Esc before we read it, so the focus alone does not say it.
        if ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        self.model_zoom_keys(ctx);
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        self.ocr_area_keys(ctx);
        // M, and while measuring Esc, Enter, Backspace and D, A, G: taken before the keys below.
        self.measure_keys(ctx);
        // Space on an animation, Page Up and Down on pages: theirs, taken before the keys below.
        self.frames_keys(ctx);
        // Page Up and Down, Home and End, up and down on a PDF: its column of pages (PDF35).
        #[cfg(feature = "pdf")]
        self.pdf_keys(ctx);
        // Space on a Motion Photo plays its video, which then has the keys of a video.
        self.motion_keys(ctx);
        // P on a 360° panorama: the flat picture, and back.
        self.pano_keys(ctx);
        // On a video Space plays and pauses, as in a player; on one shown by its card (no engine,
        // it cannot be played) it goes to the next file, as on a picture (#446).
        let video = self.viewing_video() || self.playing_motion();
        let plays = video && !self.video_card_shown();
        // On a 3D model the arrows turn it.
        let model = self.viewed_mesh().is_some();
        // The player's keys, taken first: Ctrl and the arrows jump back and forward (issue #10), not
        // to another file, so the arrows left below are those without Ctrl.
        if video {
            self.player_keys(ctx);
        }
        let (next, prev, first, last, close, space) = ctx.input(|i| {
            let any = |keys: &[Key]| keys.iter().any(|k| i.key_pressed(*k));
            (
                (i.key_pressed(Key::ArrowRight) && !model) || i.key_pressed(Key::PageDown) || (i.key_pressed(Key::Space) && !plays),
                (i.key_pressed(Key::ArrowLeft) && !model) || any(&[Key::Backspace, Key::PageUp]),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Space) && plays,
            )
        });
        if space {
            self.toggle_video();
        }
        for (pressed, to) in [(next, Go::Next), (prev, Go::Prev), (first, Go::First), (last, Go::Last)] {
            if pressed {
                self.go(to);
            }
        }
        // Taken: the page under the viewer (Find duplicates' results) read the same Esc in the same
        // pass and closed too (Piero, 17/11).
        if close {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        }
        self.viewer_esc(ctx, close);
        // Enter goes back to the grid, as it opened the picture from there (#320): with the ✕
        // set to close EyeCanSee, Esc closes it and this is the key left for the grid. Not held
        // down, or the grid and the viewer would take turns.
        let enter = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none())));
        if enter {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            self.close_viewer();
        }
        if video {
            self.video_late_keys(ctx);
            return;
        }
        if model {
            return self.model_keys(ctx);
        }
        if let Some(current) = self.viewing {
            self.cad_keys(ctx, current);
            self.turn_undo_keys(ctx, current);
        }
        // Ctrl+R and Ctrl+Shift+R: in `global_keys`, for the grid too.
        self.save_keys(ctx);
    }

    /// On a video, after the keys of the viewer: Ctrl+S and its turns, the volume and the sound.
    fn video_late_keys(&mut self, ctx: &egui::Context) {
        // A turned video is saved as an image (issue #125): Ctrl+S and Ctrl+Shift+S before
        // the return of `viewer_keys`, which left them unread on a video.
        self.save_keys(ctx);
        // Its turns not saved yet are taken back and done again as a picture's (#167).
        if let Some(current) = self.viewing {
            self.turn_undo_keys(ctx, current);
        }
        // Up and down the volume, M sound off and on, as in the players.
        let (up, down, mute) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), plain_press(i, Key::M)));
        if up || down {
            self.video_volume(if up { 1 } else { -1 });
        }
        if mute {
            self.toggle_mute();
        }
    }

    /// The keys of a video or an audio file in the viewer, taken before those of the viewer:
    /// jumps, frames, chapters, the time left (#10, #165, #374).
    fn player_keys(&mut self, ctx: &egui::Context) {
        let jumps = ctx.input_mut(take_jumps);
        if jumps != 0 {
            self.video_jump(jumps as f64 * crate::video::JUMP);
        }
        // Shift + . and , one step faster and slower (#374, as Jellyfin): taken before . and ,
        // alone, which read them with Shift too.
        let speed = ctx.input_mut(take_speed_keys);
        if speed != 0 {
            self.video_speed_step(speed);
        }
        // . and , one frame forward and back, paused (#165, as in mpv).
        let frames = ctx.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, Key::Period) as i32 - i.count_and_consume_key(egui::Modifiers::NONE, Key::Comma) as i32);
        for _ in 0..frames.unsigned_abs() {
            self.video_frame_step(frames > 0);
        }
        // Ctrl + Page Down and Up: next and previous chapter (#374), taken before Page Down and
        // Up alone (next and previous file), which read them with Ctrl too; without chapters they
        // are left to those, and change file.
        let chapters = if self.video_has_chapters() { ctx.input_mut(|i| i.count_and_consume_key(egui::Modifiers::COMMAND, Key::PageDown) as i32 - i.count_and_consume_key(egui::Modifiers::COMMAND, Key::PageUp) as i32) } else { 0 };
        if chapters != 0 {
            self.video_chapter(chapters > 0);
        }
        // J and L, and the buttons beside Play: 10 seconds back, 30 forward (#374, as Jellyfin).
        let (back, on) = ctx.input_mut(|i| (i.count_and_consume_key(egui::Modifiers::NONE, Key::J), i.count_and_consume_key(egui::Modifiers::NONE, Key::L)));
        // Added up: a second jump in the same frame would start from the same time.
        let by = on as f64 * crate::video_times::JUMP_ON - back as f64 * crate::video_times::JUMP_BACK;
        if by != 0.0 {
            self.video_jump(by);
        }
        // T: the time left in place of the length, and back (#374).
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::T)) {
            self.toggle_time_left();
        }
        // V: subtitles off and on (#193).
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::V)) {
            self.video_subtitles_key(ctx);
        }
    }

    /// Ctrl+S and Ctrl+Shift+S: Ctrl+Shift+S only where Save as… is on (not on a video or an audio
    /// file, which it would read as a picture); Ctrl+S says itself why it cannot save.
    fn save_keys(&mut self, ctx: &egui::Context) {
        match ctx.input_mut(take_save) {
            Some(Act::Convert(_)) if self.save_as_off().is_some() => {}
            Some(act) => self.act = Some(act),
            None => {}
        }
    }

    pub(crate) fn close_viewer(&mut self) {
        log!("viewer: closed");
        if self.hold_for_turn(crate::save_dialogs::After::Close) {
            return;
        }
        if let (Some(i), Some(Ok(l))) = (self.viewing.take(), self.listings.get(&self.dir)) {
            self.selected = l.dirs.len() + i;
            self.cursor = true;
            self.scroll_to_selected = true;
        }
        self.let_viewed_go();
        // Saved, dropped or being written: not for the file opened next, nor for this one again.
        self.turn = Default::default();
        self.zoom_of = None;
        self.held = None;
    }

    /// What the viewer read of its files goes, the viewer left: by `close_viewer`, and by another
    /// folder opened with the viewer open (a folder handed over by another program, a device
    /// unplugged): a model, a drawing and what Measure made of them stayed in memory until a file
    /// was opened again (audit 16/12, D6).
    pub(crate) fn let_viewed_go(&mut self) {
        self.full.clear();
        #[cfg(feature = "pdf")]
        self.pdf.clear();
        // Opened again, a model starts from the default view, without the section left on.
        self.model.of = None;
        self.end_compare();
        self.beside_pictures_go();
        self.model.cad.keep_only(&[]);
        // Measure stays on; the index of the triangles is made again for the next model (audit M.2).
        self.model.measure.finder.forget();
        // And the grid a drawing's points snap to (audit M.3).
        self.model.measure.snapper.forget();
    }

    /// Enter and Open: with several images selected the first of them in the grid (the viewer
    /// then moves only among them), otherwise the item with the cursor.
    pub(crate) fn open_selected(&mut self) {
        match self.viewer_first_marked() {
            Some(i) => self.viewing = Some(i),
            None => self.activate(self.selected),
        }
    }

    fn viewer_first_marked(&self) -> Option<usize> {
        let marked: Vec<(usize, bool)> = self.files().iter().enumerate().filter(|(_, f)| self.marked.contains(&f.path)).map(|(i, f)| (i, crate::decode::is_encrypted(&f.path))).collect();
        marked.iter().find(|(_, sealed)| marked.len() > 1 && !sealed).map(|(i, _)| *i)
    }

    /// The viewer never shows an encrypted file (#19): one that took the place of the file shown
    /// (deleted, a page left) gives it to the next file that can be seen, or the one before.
    pub(crate) fn leave_encrypted(&mut self) {
        let Some(at) = self.viewing.filter(|i| self.files().get(*i).is_some_and(|f| crate::decode::is_encrypted(&f.path))) else { return };
        let seen = |i: &usize| !crate::decode::is_encrypted(&self.files()[*i].path);
        self.viewing = (at..self.files().len()).find(seen).or_else(|| (0..at).rev().find(seen));
    }

    /// The images the viewer moves among, as positions in `files()`: the marked ones when it
    /// shows one of them and they are more than one (as the slideshow), otherwise the folder.
    /// Asked at every frame: the marked ones are found again only when the marks or the listing
    /// change (`selection::Marked`, audit 4.11), those of a folder with encrypted files, which the
    /// viewer goes past (#19), only when its listing does (`Kinds::clear`).
    pub(crate) fn viewer_set(&self) -> Among {
        let files = self.files();
        if self.marked.len() > 1
            && self.viewing.and_then(|v| files.get(v)).is_some_and(|f| self.marked.contains(&f.path))
        {
            let marked = self.marked.positions(files, self.generation);
            if marked.len() > 1 {
                return Among::Marked(marked);
            }
        }
        let clear = self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).and_then(|l| l.kinds().clear);
        clear.map_or(Among::Folder(files.len()), Among::Marked)
    }

    /// The place of the file at `i` among those the viewer moves through, and how many they are:
    /// "2 of 3" with three marked, encrypted files not counted. For the title and the status bar.
    pub(crate) fn viewer_place(&self, i: usize) -> (usize, usize) {
        let set = self.viewer_set();
        (set.find(i).unwrap_or(0) + 1, set.len())
    }

    /// Requests the open image and its neighbours (among those it moves through), frees the
    /// distant ones.
    pub(crate) fn prefetch_full(&mut self, current: usize) {
        let set = self.viewer_set();
        let Some(at) = set.find(current) else { return };
        let open = self.files().get(current).map(|f| f.path.clone()).unwrap_or_default();
        // Read again with its pages, its picture staying meanwhile.
        let pages_missing = self.full.contains_key(&current) && self.pages_missing(&open);
        let (Some(loader), Some(Ok(listing))) = (&self.loader, self.listings.get(&self.dir)) else { return };
        let n = set.len();
        let near = |r: usize| (0..=r).flat_map(move |d| [at + d, at + n * r - d]).map(|p| set.get(p % n)).collect::<Vec<_>>();
        for i in near(AROUND) {
            // A video's still is not needed here (the player shows it) and reading it would slow
            // down the player's start on a slow disk (dashcam on USB 2: 8 s, 2026-10-27).
            if crate::decode::is_played(&listing.files[i].path) {
                continue;
            }
            // A large PDF of a phone or a server is read whole and copied: not for a neighbour,
            // only once it is shown (PV.1).
            #[cfg(feature = "pdf")]
            if i != current && !loader.pdf_ahead(&listing.files[i]) {
                continue;
            }
            // Nor a STEP, IGES or BREP model: the CAD engine may work on one for two minutes, and
            // the pictures would wait for its place in the loader (audit 24/12 C.4).
            if i != current && crate::occt::occt_name(&listing.files[i].path) {
                continue;
            }
            // A drawing whose picture is here without its drawing is read again: its drawing
            // comes first, its picture later, and closing the viewer in between dropped the one
            // and kept the other, so Measure never came on it again (#348).
            let path = &listing.files[i].path;
            let lost = crate::cad::is_cad(path) && matches!(self.full.get(&i), Some(Ok(_))) && !self.model.cad.drawings.contains_key(path) && !self.comparing(path);
            let lost = lost || (i == current && pages_missing);
            // A 3D model's picture here without its model, the same way (D317): the viewer never
            // shows that picture of a model, so it goes, and the file is read as when first opened.
            if crate::model::is_model(path) && matches!(self.full.get(&i), Some(Ok(_))) && !self.model.meshes.contains_key(path) {
                self.full.remove(&i);
            }
            // A drawing not prepared in advance, its pictures over the memory of the drawings
            // held (M15.1B): asked for again only when shown.
            let later = i != current && self.model.cad.not_ahead.contains(path);
            if (!self.full.contains_key(&i) || lost) && !later && self.pending.insert(i) {
                self.model.cad.not_ahead.remove(path);
                loader.load_full(self.generation, i, listing.files[i].path.clone(), Some(listing.files[i].clone()), crate::view_memory::Wanted::of(i == current));
            }
        }
        let keep = near(AROUND + 1);
        self.full.retain(|i, _| keep.contains(i));
        let paths: Vec<&String> = keep.iter().filter_map(|&i| listing.files.get(i)).map(|f| &f.path).collect();
        self.model.meshes.retain(|p, _| paths.contains(&p));
        self.model.cad.drawings.retain(|p, _| paths.contains(&p));
        self.model.cad.keep_only(&paths);
        #[cfg(feature = "pdf")]
        self.pdf.keep_only(&paths);
        self.motion.read.retain(|p, _| paths.contains(&p));
        self.pano.read.retain(|p, _| paths.contains(&p));
        let near: Vec<String> = paths.into_iter().cloned().collect();
        self.keep_pages(&near, &open);
        self.drawings_within(current, &keep);
    }

    /// The pictures of the drawings held near the one shown (`keep`, nearest first) within
    /// `view_memory::DRAWINGS`: the farthest let go, with their picture, never the one shown; one
    /// that comes near again is read as any neighbour (M15.1B).
    fn drawings_within(&mut self, current: usize, keep: &[usize]) {
        let files = self.files();
        let bytes = |i: usize| files.get(i).and_then(|f| self.model.cad.drawings.get(&f.path)).and_then(|d| d.memory.as_ref()).map_or(0, |c| c.bytes);
        let mut held = vec![(current, bytes(current))];
        for &i in keep {
            if held.iter().all(|&(h, _)| h != i) {
                held.push((i, bytes(i)));
            }
        }
        let gone: Vec<(usize, String)> = crate::view_memory::farther_let_go(&held, crate::view_memory::DRAWINGS).into_iter().filter_map(|i| Some((i, files.get(i)?.path.clone()))).collect();
        for (i, path) in gone {
            log!("viewer: drawing {path} let go, the pictures of the drawings held over {} MiB", crate::view_memory::DRAWINGS >> 20);
            self.model.cad.drawings.remove(&path);
            self.full.remove(&i);
        }
    }

    pub(crate) fn viewer(&mut self, ui: &mut egui::Ui, current: usize) {
        if self.viewing_video() || self.playing_motion() {
            return self.video_view(ui, current);
        }
        self.motion_done();
        self.video = None;
        self.compare_left(current);
        let mut chosen = None;
        if let Some(response) = self.model_view(ui) {
            self.name_shown(&response, current, egui::Role::Image);
            if response.double_clicked() {
                self.viewer_double_click(ui.ctx(), self.measure_in_use());
            }
            response.context_menu(|ui| {
                chosen = browser::context_menu(ui, self.viewer_menu(full_screen(ui.ctx())));
            });
            if chosen.is_some() {
                self.act = chosen;
            }
            return;
        }
        self.frames_tick(ui.ctx(), current);
        // Its picture, or the one held for it after a save until it is read (`held`).
        let held = self.held_now(current);
        let page = self.page_now(current);
        if held.is_none() && page != crate::frames_view::PageNow::Drawn {
            return self.page_card(ui, current, &page);
        }
        let shown = match (self.full.get(&current), held) {
            (_, Some((tex, turn, keep_zoom))) => Some((tex, Some((turn, keep_zoom)))),
            (Some(Ok(tex)), None) => Some((tex.clone(), None)),
            _ => None,
        };
        if let Some((tex, held)) = shown {
            let rect = ui.available_rect_before_wrap();
            let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            self.name_shown(&response, current, egui::Role::Image);
            // A PDF: its pages one under the other (PDF35).
            #[cfg(feature = "pdf")]
            let column = held.is_none() && self.pdf_column(ui, &response, current);
            #[cfg(not(feature = "pdf"))]
            let column = false;
            if !column && (held.is_some() || !self.pano_view(ui, &response, &tex, current)) {
                self.zoom_view(ui, &response, &tex, current, held);
            }
            self.frames_bar(ui, rect);
            // Ctrl+F's box on a PDF (#425); its page is in the status bar (`pdf_page`).
            #[cfg(feature = "pdf")]
            self.pdf_find_box(ui, rect);
            self.motion_bar(ui, rect);
            self.pano_bar(ui, rect);
            // On a PDF's text a double click selects a word (#425), it is not the viewer's.
            #[cfg(feature = "pdf")]
            let on_text = self.pdf_takes_double_click();
            #[cfg(not(feature = "pdf"))]
            let on_text = false;
            // While measuring a double click closes an area; not while the drawing is read (again).
            if response.double_clicked() && !on_text {
                self.viewer_double_click(ui.ctx(), self.measure_in_use());
            }
            response.context_menu(|ui| {
                chosen = browser::context_menu(ui, self.viewer_menu(full_screen(ui.ctx())));
            });
            if chosen.is_some() {
                self.act = chosen;
            }
            return;
        }
        self.viewer_card(ui, current);
        if chosen.is_some() {
            self.act = chosen;
        }
    }

    /// What shows the file at `current` (`response`), which Tab reaches: a screen reader says the
    /// file's name, it said "Unknown".
    pub(crate) fn name_shown(&self, response: &egui::Response, current: usize, role: egui::Role) {
        let name = self.files().get(current).map_or("", |f| crate::source::name(&f.path));
        response.widget_info(|| egui::WidgetInfo::labeled(role, true, name));
        response.ctx.data_mut(|d| d.insert_temp(egui::Id::unique("viewer-shown"), response.id));
    }

    /// In place of a picture not shown: a card of what it needs (an engine, the additional
    /// formats, Open anyway), the start of its error, or the wait while it is read.
    fn viewer_card(&mut self, ui: &mut egui::Ui, current: usize) {
        // Not during the wait: a PDF with its engine or a 3D model still read would be passed
        // before it is shown, where the wheel then is its own (pages, turning).
        if self.full.contains_key(&current) {
            self.card_wheel(ui);
        }
        ui.centered_and_justified(|ui| match self.full.get(&current) {
            Some(Ok(_)) => {}
            Some(Err(_)) if self.files().get(current).is_some_and(|f| crate::occt::needs_engine(&f.path)) => self.cad_engine_card(ui),
            // A PDF without the PDF engine (#396): a card with its download, where it is offered.
            #[cfg(feature = "pdf")]
            Some(Err(e)) if crate::pdf::is_missing(e) && crate::component::PDF.is_some() => self.pdf_engine_card(ui),
            // Not read for want of the additional formats (#389): a card with their download.
            Some(Err(e)) if e == crate::decode::MAGICK_MISSING && crate::magick_addon::offered().is_some() => self.magick_card(ui),
            // Not opened by its own reader, without the additional formats: its true error, and
            // their download under it as a last try.
            Some(Err(e)) if self.files().get(current).is_some_and(|f| self.magick_may_help(&f.path, e)) => {
                let error = self.viewer_error().unwrap_or_default();
                self.magick_try(ui, &error);
            }
            // Too large for the memory: a card with Open anyway (`view_memory`).
            Some(Err(e)) if let Some(need) = crate::view_memory::need_of(e) => self.big_picture_card(ui, current, need),
            // The message is in the bar (`viewer_error`): here only its start, grey, on one line.
            Some(Err(_)) => crate::error_bar::short_on_dark(ui, &self.viewer_error().unwrap_or_default()),
            None => self.loading_view(ui, current),
        });
    }

    /// The open image, fitted to the window or zoomed (as GNOME's viewer, Loupe): the wheel ×1.3 a
    /// notch around the pointer (or the next image, see `wheel_zoom`; Ctrl and the wheel always
    /// zoom), + and − ×1.5 around the centre, 0 fitted, 1 at 100%, dragging moves the zoomed image;
    /// the zoom typed, set with the slider or with − and + in the status bar (`zoom_bar`, #152). A picture
    /// goes below fitted, centred, down to `zoom::below_fit` (a drawing stops at fitted); never
    /// larger than `max_zoom`; percentages count the file's own pixels (`zoom`). `held`: a picture
    /// held for the file until it is read (`held`), its turn, and whether the zoom stays.
    fn zoom_view(&mut self, ui: &egui::Ui, response: &egui::Response, tex: &crate::mipmap::Picture, current: usize, held: Option<(Turn, bool)>) {
        let rect = response.rect;
        // A layout of a CAD drawing in place of its model, once drawn.
        let sheet = self.cad_sheet_texture(ui.ctx(), current);
        let tex = match &sheet {
            Some(t) => t,
            None if self.cad_sheet_waiting(current) => {
                egui::Spinner::new().color(egui::Color32::from_gray(220)).paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(32.0, 32.0)));
                ui.ctx().request_repaint();
                return;
            }
            None => tex,
        };
        let ppp = ui.ctx().pixels_per_point();
        if self.zoom_of != Some(current) {
            match held {
                // The same picture, saved as this file: seen as closely, at the same place.
                Some((_, true)) => self.zoom_of = Some(current),
                // Reached only once the turns were saved or dropped: leaving the image asks first (`hold_for_turn`).
                _ => (self.zoom, self.zoom_of, self.turn) = (None, Some(current), Default::default()),
            }
        }
        let turn = held.map_or(self.turn, |(turn, _)| turn);
        // Two drawings compared: N and Shift+N zoom to a change.
        if let Some((zoom, pan)) = self.compare_jump(tex.resolution_vec2(), rect, ppp) {
            (self.zoom, self.pan) = (Some(zoom), pan);
        }
        let t = paint::turned_size(tex, turn);
        // A layout of a drawing has no file pixels: its percentages stay the texture's.
        let own = if sheet.is_some() { None } else { self.files().get(current).and_then(|f| self.own_sizes.get(&f.path).copied()) };
        let per = zoom::file_per_texture(own, tex.resolution());
        let cad = self.files().get(current).is_some_and(|f| crate::cad::is_cad(&f.path));
        let bounds = zoom::view_bounds([rect.width() * ppp, rect.height() * ppp], [t.x, t.y], per, self.settings.max_zoom, cad);
        let frame = ZoomFrame { rect, ppp, turned: t, turn, per, bounds, cad };
        self.zoom_follow(ui, response, &frame);
        self.zoom_paint(ui, response, tex, current, &frame);
    }

    /// The zoom and the pan of `zoom_view` after this pass's wheel, pinch, keys, the status bar's
    /// zoom and dragging.
    fn zoom_follow(&mut self, ui: &egui::Ui, response: &egui::Response, frame: &ZoomFrame) {
        let ZoomFrame { rect, ppp, turned: t, per, bounds, .. } = *frame;
        let (wheel, next, pinch) = wheel_input(ui, response, self.settings.wheel_zoom);
        self.wheel_go(next);
        let ask = self.zoom_bar.ask.take();
        let key = |k| zoom_press(ui.ctx(), k);
        let (zoom_in, zoom_out, fitted) = (key(Key::Plus) || key(Key::Equals), key(Key::Minus), key(Key::Num0));
        let actual = !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| plain_press(i, Key::Num1));
        let pointer = response.hover_pos().map(|p| ((p - rect.center()) * ppp).into());
        // Not while an area is drawn to copy its text (`ocr_app::area`).
        let drag = crate::input_hook::drag_moved(ui, response).filter(|_| !self.ocr_area_on()).map(|d| (d * ppp).into());
        let input = zoom::Input { wheel, pinch, zoom_in, zoom_out, fitted, actual, ask, pointer, drag };
        let view = zoom::step(zoom::View { zoom: self.zoom, pan: self.pan.into() }, input, t.into(), per, bounds);
        (self.zoom, self.pan) = (view.zoom, view.pan.into());
    }

    /// The image of `zoom_view` drawn at its zoom, with what goes over it, and the zoom shown in
    /// the status bar.
    fn zoom_paint(&mut self, ui: &egui::Ui, response: &egui::Response, tex: &crate::mipmap::Picture, current: usize, frame: &ZoomFrame) {
        let ZoomFrame { rect, ppp, turned: t, turn, per, bounds, cad } = *frame;
        let fit = bounds.fit;
        let painter = ui.painter_at(rect);
        let (dest, uv) = match self.zoom {
            Some(scale) => {
                // The hand only where there is something to move: not on a picture smaller than the window.
                let larger = t * scale / ppp;
                if response.hovered() && (larger.x > rect.width() + 0.5 || larger.y > rect.height() + 0.5) {
                    ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                }
                paint::paint_zoomed(&painter, rect, tex, scale, &mut self.pan, turn)
            }
            None => {
                let dest = egui::Rect::from_center_size(rect.center(), t * fit / ppp);
                let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                paint::paint_turned(&painter, tex, dest, uv, turn);
                (dest, uv)
            }
        };
        // A CAD drawing: drawn again sharp once the view stops.
        self.cad_sharpen(ui, current, tex.resolution_vec2(), dest, uv);
        self.cad_measure(ui, response, current, dest, uv);
        self.ocr_area(ui, response, current, dest, uv);
        if cad && turn.is_none() {
            crate::cad_view::ucs_corner(&painter, rect);
        }
        self.zoom_shown = zoom::of_file(self.zoom.unwrap_or(fit), per);
        self.zoom_bar.range = [zoom::of_file(bounds.low, per), zoom::of_file(bounds.max, per)];
    }
}

/// What the zoom of the open image is measured against in this pass (`zoom_view`).
#[derive(Clone, Copy)]
struct ZoomFrame {
    rect: egui::Rect,
    /// Pixels per point.
    ppp: f32,
    /// The texture's size, sideways when turned by a quarter.
    turned: egui::Vec2,
    /// How it is drawn turned: the viewer's turn, or that of a picture held (`held`).
    turn: Turn,
    /// File pixels per texture pixel (`zoom::file_per_texture`).
    per: f32,
    bounds: zoom::Bounds,
    /// A CAD drawing: it does not go below fitted, and has its corner of the axes.
    cad: bool,
}

impl App {
    /// The wheel over a card shown in place of a file (an engine to download, an error; not the
    /// wait while it is read): set to change image, it changes file as over a picture (#446); set to
    /// zoom, it does nothing there. Also over the card's buttons, so not `wheel_input`'s
    /// `hovered`, which they take; not under a window over the viewer.
    pub(crate) fn card_wheel(&mut self, ui: &egui::Ui) {
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            let (_, next, _) = ui.input(|i| wheel_events(&i.events, self.settings.wheel_zoom));
            self.wheel_go(next);
        }
    }

    /// Notches of the wheel that change image (`wheel_input`): one image for each whole notch.
    pub(crate) fn wheel_go(&mut self, next: f32) {
        self.wheel_notches += next;
        while self.wheel_notches.abs() >= 1.0 {
            let forward = self.wheel_notches > 0.0;
            self.wheel_notches -= self.wheel_notches.signum();
            self.go(if forward { Go::Next } else { Go::Prev });
        }
    }
}

/// The wheel and the pinch over the viewer: notches that zoom (up positive), notches that change
/// image (with `wheel_zoom` off and without Ctrl; forward positive), and the pinch's factor.
pub(crate) fn wheel_input(ui: &egui::Ui, response: &egui::Response, wheel_zoom: bool) -> (f32, f32, f32) {
    if !response.hovered() {
        return (0.0, 0.0, 1.0);
    }
    ui.input(|i| wheel_events(&i.events, wheel_zoom))
}

/// `wheel_input` over the viewer, from this pass's events.
fn wheel_events(events: &[egui::Event], wheel_zoom: bool) -> (f32, f32, f32) {
    let (mut wheel, mut next, mut pinch) = (0.0, 0.0, 1.0);
    for e in events {
        match e {
            egui::Event::MouseWheel { unit, delta, modifiers, .. } => {
                let notches = notches(*unit, *delta);
                if wheel_zoom || modifiers.command {
                    wheel += notches;
                } else {
                    next -= notches;
                }
            }
            egui::Event::Zoom(f) => pinch *= f,
            _ => {}
        }
    }
    (wheel, next, pinch)
}

/// The presses of `key` in this pass, each with Ctrl, Shift and Alt as they were at the press: at
/// the end of a slow frame (`InputState::modifiers`) they may be up already, or down for the next key.
pub(crate) fn presses(i: &egui::InputState, key: Key) -> impl Iterator<Item = egui::Modifiers> {
    i.events.iter().filter_map(move |e| match e {
        egui::Event::Key { key: k, pressed: true, modifiers, .. } if *k == key => Some(*modifiers),
        _ => None,
    })
}

/// `key` of the zoom (+, −, 0) pressed in this pass: with Ctrl, when the file takes it
/// (`App::ctrl_plus_of`); without, when no control has the keyboard. Not inside `ctx.input`.
pub(crate) fn zoom_press(ctx: &egui::Context, key: Key) -> bool {
    let (file, typing) = (!ctx.options(|o| o.zoom_with_keyboard), ctx.egui_wants_keyboard_input());
    ctx.input(|i| presses(i, key).any(|m| if m.command { file } else { !typing }))
}

/// `key` pressed in this pass without Ctrl, which with +, − and 0 may be the size of the interface.
pub(crate) fn plain_press(i: &egui::InputState, key: Key) -> bool {
    presses(i, key).any(|m| !m.command)
}

/// Notches of a wheel event, up positive: a mouse gives lines, a touchpad points. Fifty at most, and
/// none of what is no number: `wheel_go` counts them down one by one (audit V30b.d8).
pub(crate) fn notches(unit: egui::MouseWheelUnit, delta: egui::Vec2) -> f32 {
    let n = match unit {
        egui::MouseWheelUnit::Line => delta.y,
        egui::MouseWheelUnit::Point => delta.y / 50.0,
        egui::MouseWheelUnit::Page => delta.y * 3.0,
    };
    if n.is_nan() { 0.0 } else { n.clamp(-50.0, 50.0) }
}

/// Ctrl+S (Save) or Ctrl+Shift+S (Save copy) pressed this pass, taken from the input: the same
/// acts as the toolbar's buttons, for an image and for a video.
fn take_save(i: &mut egui::InputState) -> Option<Act> {
    // With Shift first: Ctrl+S would match Ctrl+Shift+S too.
    let save_copy = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::S);
    let save = i.consume_key(egui::Modifiers::COMMAND, Key::S);
    match (save, save_copy) {
        (true, _) => Some(Act::Save),
        (false, true) => Some(Act::Convert(None)),
        _ => None,
    }
}

/// Ctrl+arrows pressed this pass, taken from the input: right forward, left back. Each press by
/// its own modifiers, not by those at the end of the pass: Ctrl let go in the same pass as the
/// arrow made Ctrl+right a move to the next file (seen with keys in quick succession, 2026-11-13).
fn take_jumps(i: &mut egui::InputState) -> i32 {
    let on = i.count_and_consume_key(egui::Modifiers::COMMAND, Key::ArrowRight);
    let back = i.count_and_consume_key(egui::Modifiers::COMMAND, Key::ArrowLeft);
    on as i32 - back as i32
}

/// Shift + . and Shift + , (#374), whatever character the keyboard gives with them: steps faster
/// (more than 0) and slower. Where egui has no key for that character (> and < of the US keyboard)
/// it says Period and Comma with Shift; where it is : and ; (Italian, German keyboards) Colon and
/// Semicolon, from the keys of . and , (`physical_key`: Shift + ; of the US keyboard, also Colon,
/// is not one of them).
fn take_speed_keys(i: &mut egui::InputState) -> i32 {
    let mut steps = 0;
    i.events.retain(|e| {
        let step = match e {
            egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } if modifiers.shift && !modifiers.command && !modifiers.alt => speed_key(*key, *physical_key),
            _ => 0,
        };
        steps += step;
        step == 0
    });
    steps
}

/// One step faster (1), slower (-1), or not a key of the speed (0): see `take_speed_keys`.
fn speed_key(key: Key, physical: Option<Key>) -> i32 {
    match (key, physical) {
        (Key::Period, _) | (Key::Colon, Some(Key::Period) | None) => 1,
        (Key::Comma, _) | (Key::Semicolon, Some(Key::Comma) | None) => -1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers};

    /// Audit N44.d1: Space and Enter on the picture reached with Tab are the viewer's, as on a
    /// picture not reached: egui took them as a click on it, and nothing happened.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn space_on_the_picture_goes_to_the_next() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::space_on_the_picture_goes_to_the_next") {
            return;
        }
        let mut h = Harness::new(&folder("viewer-tab-space", &["a.png", "b.png"]));
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0) && a.full.contains_key(&1), "a.png shown");
        // The picture is what covers the middle of the window, not a bar.
        let middle = h.ctx.content_rect().center();
        let on_picture = |h: &Harness| h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).is_some_and(|r| r.rect.contains(middle));
        for _ in 0..60 {
            if on_picture(&h) {
                break;
            }
            h.key(Key::Tab);
            h.frame(Vec::new());
        }
        assert!(on_picture(&h), "Tab never reached the picture");
        h.key(Key::Space);
        h.frame(Vec::new());
        assert_eq!(h.app.viewing, Some(1), "Space on the picture did nothing");
    }

    /// Audit V30b.d8: one turn of the wheel, whatever the driver says of it, is so many notches at
    /// most, and one that is no number is none: `wheel_go` changed file once for each, without end
    /// for an infinite one or one so large that a notch less left it as it was.
    #[test]
    fn a_turn_of_the_wheel_is_a_few_notches() {
        use egui::MouseWheelUnit::{Line, Page, Point};
        for unit in [Line, Page, Point] {
            for delta in [f32::INFINITY, f32::NEG_INFINITY, f32::MAX, 3.0e7, 1.0e4] {
                let n = notches(unit, egui::vec2(0.0, delta));
                assert!(n.abs() <= 100.0 && n * delta >= 0.0, "{unit:?} {delta}: {n}");
            }
            assert_eq!(notches(unit, egui::vec2(0.0, f32::NAN)), 0.0, "{unit:?}");
        }
        assert_eq!([notches(Line, egui::vec2(0.0, -2.0)), notches(Point, egui::vec2(0.0, 75.0)), notches(Page, egui::vec2(0.0, 1.0))], [-2.0, 1.5, 3.0]);
    }

    /// Audit 4.11: what a frame of the viewer asks of the images it moves among (`prefetch_full`
    /// and the window's title, at every frame: 30 to 60 a second while a video plays) does not
    /// grow with the folder, 50 000 files, with none marked and with all of them marked. Each
    /// frame made a list of them twice, and with marks looked up every file among them twice.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_frame_of_the_viewer_does_not_list_the_folder_4_11() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::a_frame_of_the_viewer_does_not_list_the_folder_4_11") {
            return;
        }
        const N: usize = 50_000;
        let mut h = Harness::new(&folder("viewer-4-11", &["a.png"]));
        let dir = h.app.dir.clone();
        let files: Vec<crate::source::File> = (0..N).map(|i| crate::source::File { path: format!("{dir}f{i:05}.png"), size: 1, modified: String::new() }).collect();
        let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        h.app.listings.insert(dir, Ok(crate::source::Listing { files, ..Default::default() }));
        h.app.viewing = Some(N / 2);
        let frame = |h: &mut Harness| crate::test_alloc::peak(|| {
            h.app.prefetch_full(N / 2);
            h.app.update_title(&h.ctx);
        }).1;
        // The first frame asks for the neighbours and changes the title.
        frame(&mut h);
        let none = frame(&mut h);
        for p in paths {
            h.app.marked.insert(p);
        }
        frame(&mut h);
        let all = frame(&mut h);
        assert!(h.app.title.contains(&(N / 2 + 1).to_string()), "{}", h.app.title);
        eprintln!("a frame of the viewer among {N} files: {none} bytes with nothing marked, {all} with every file marked");
        assert!(none < 64 << 10 && all < 64 << 10, "a frame held {none} bytes with nothing marked, {all} with every file marked");
    }

    /// Audit 8/12 PV.1: a PDF of a phone or a server is read whole and copied before the engine
    /// opens it. As a neighbour of the file shown, one larger than `view_memory::ONCE` is not
    /// asked for (a smaller one is); once it is the file shown, it is.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_large_pdf_of_a_server_is_read_only_when_shown_pdf() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::a_large_pdf_of_a_server_is_read_only_when_shown_pdf") {
            return;
        }
        let mut h = Harness::new(&folder("viewer-pv1", &["a.png"]));
        let remote = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        h.app.loader = Some(crate::loader::Loader::new(h.app.rt.handle().clone(), remote, "memory://".into(), h.app.tx.clone(), h.ctx.clone()));
        let dir = h.app.dir.clone();
        let file = |name: &str, size| crate::source::File { path: format!("{dir}{name}"), size, modified: String::new() };
        let once = crate::view_memory::ONCE;
        let files = vec![file("a.png", 1), file("b.pdf", once + 1), file("c.pdf", once), file("d.png", 1), file("e.png", 1)];
        h.app.listings.insert(dir.clone(), Ok(crate::source::Listing { files, ..Default::default() }));
        h.app.full.clear();
        h.app.pending.clear();
        h.app.viewing = Some(0);
        h.app.prefetch_full(0);
        assert!(h.app.pending.contains(&0) && h.app.pending.contains(&2), "the picture shown and the small PDF: {:?}", h.app.pending);
        assert!(!h.app.pending.contains(&1), "the large PDF asked for as a neighbour");
        h.app.viewing = Some(1);
        h.app.prefetch_full(1);
        assert!(h.app.pending.contains(&1), "the large PDF not asked for when shown");
    }

    /// Audit 24/12 C.4: moving among the pictures around STEP, IGES and BREP models never starts the
    /// CAD engine (here a pretend one, which works until it is told to end), and the pictures are
    /// read; a model starts it once it is the file shown, is shown when read, and is not read again
    /// from the picture next to it.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_cad_model_is_read_only_when_shown() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        let scratch = crate::test_folders::Scratch::new("eyecansee-viewer-cad-near");
        let engine = crate::occt::tests::fake(&scratch);
        if own_folder_with("viewer::tests::a_cad_model_is_read_only_when_shown", &[("EYECANSEE_OCCT", engine.as_os_str())]) {
            return;
        }
        let names = ["a.png", "b.step", "c.png", "d.igs", "e.brep", "f.png"];
        let folder = folder("viewer-c4", &["a.png", "c.png", "f.png"]);
        let mut h = Harness::new(&folder);
        // The model is what the engine does: it notes its start, waits for `go` (20 s at most), then
        // gives a triangle. No frame of the window from here on: the grid's thumbnails start it too.
        let model = "echo started >> \"$2.seen\"\necho 'eyecansee-occt-engine 1'\n\
            n=0\nwhile [ ! -e \"$2.go\" ] && [ $n -lt 400 ]; do sleep 0.05; n=$((n+1)); done\n\
            printf 'ok 3 1 0\\n'\nhead -c 14 /dev/zero\nprintf '\\200\\077'\nhead -c 14 /dev/zero\nprintf '\\200\\077'\nhead -c 4 /dev/zero\n\
            head -c 4 /dev/zero\nprintf '\\001\\000\\000\\000\\002\\000\\000\\000'\n";
        for name in ["b.step", "d.igs", "e.brep"] {
            std::fs::write(folder.join(name), model).unwrap();
        }
        let dir = h.app.dir.clone();
        let files = names.map(|n| crate::source::File { path: format!("{dir}{n}"), size: std::fs::metadata(folder.join(n)).unwrap().len(), modified: String::new() }).to_vec();
        h.app.listings.insert(dir, Ok(crate::source::Listing { files, ..Default::default() }));
        h.app.full.clear();
        h.app.pending.clear();
        let show = |h: &mut Harness, i: usize| {
            h.app.viewing = Some(i);
            h.app.prefetch_full(i);
        };
        let read = |h: &mut Harness, i: usize| {
            let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
            while !h.app.full.contains_key(&i) {
                wait.check(|| format!("{} read, asked for: {:?}", names[i], h.app.pending));
                h.app.receive(&h.ctx.clone());
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(h.app.full[&i].is_ok(), "{}: {:?}", names[i], h.app.full[&i].as_ref().err());
        };
        let started = |i: usize| std::fs::read_to_string(folder.join(format!("{}.seen", names[i]))).map_or(0, |s| s.lines().count());
        for i in [0, 2, 5, 2] {
            show(&mut h, i);
            assert!([1, 3, 4].iter().all(|m| !h.app.pending.contains(m)), "a model asked for from {}: {:?}", names[i], h.app.pending);
            read(&mut h, i);
        }
        assert_eq!([started(1), started(3), started(4)], [0; 3], "the engine started for a model nobody opened");
        show(&mut h, 1);
        assert!(h.app.pending.contains(&1) && !h.app.pending.contains(&3), "from the model shown: {:?}", h.app.pending);
        std::fs::write(folder.join("b.step.go"), "").unwrap();
        read(&mut h, 1);
        assert!(!h.app.pending.contains(&1) && h.app.viewed_mesh().is_some(), "the model not shown once read");
        show(&mut h, 2);
        show(&mut h, 1);
        assert!(!h.app.pending.contains(&1) && h.app.viewed_mesh().is_some(), "the model read again from the picture next to it");
        assert_eq!([started(1), started(3), started(4)], [1, 0, 0]);
    }

    /// M15.1B: a drawing near the one shown not prepared in advance (its pictures over the memory
    /// of the drawings held) is never an error for the user: nothing kept for it, no message, not
    /// asked for again while it is a neighbour, asked for once it is shown; the same when the
    /// answer comes while it is shown already. The loader answers into a channel of its own: the
    /// answers are made up here.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_drawing_not_prepared_ahead_is_no_error() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::a_drawing_not_prepared_ahead_is_no_error") {
            return;
        }
        let mut h = Harness::new(&folder("viewer-m15-1b", &["a.png"]));
        let remote = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        let (void, _answers) = std::sync::mpsc::channel();
        h.app.loader = Some(crate::loader::Loader::new(h.app.rt.handle().clone(), remote, "memory://".into(), void, h.ctx.clone()));
        let dir = h.app.dir.clone();
        let files = ["a.png", "b.dxf", "c.dxf"].map(|n| crate::source::File { path: format!("{dir}{n}"), size: 1, modified: String::new() }).to_vec();
        h.app.listings.insert(dir.clone(), Ok(crate::source::Listing { files, ..Default::default() }));
        h.app.full.clear();
        h.app.pending.clear();
        h.app.viewing = Some(0);
        h.app.prefetch_full(0);
        assert!(h.app.pending.contains(&1), "the drawing near not asked for: {:?}", h.app.pending);
        let not_ahead = |h: &mut Harness| {
            let generation = h.app.generation;
            h.app.tx.send(crate::loader::Msg::Loaded { generation, index: 1, thumb: false, image: Err(crate::view_memory::NOT_AHEAD.into()), halves: Vec::new() }).unwrap();
            h.app.receive(&h.ctx.clone());
            assert!(!h.app.full.contains_key(&1), "kept for the drawing not prepared: {:?}", h.app.full.get(&1).map(|r| r.as_ref().err()));
            // Otherwise "asked for again" below would be the request of before.
            assert!(!h.app.pending.contains(&1), "still waited for once answered");
        };
        not_ahead(&mut h);
        h.app.prefetch_full(0);
        assert!(!h.app.pending.contains(&1), "the drawing not prepared asked for again as a neighbour");
        h.app.viewing = Some(1);
        h.app.prefetch_full(1);
        assert!(h.app.pending.contains(&1), "the drawing not asked for when shown");
        assert_eq!(h.app.viewer_error(), None);
        // The answer of a request made while it was a neighbour, come once it is shown.
        not_ahead(&mut h);
        assert_eq!(h.app.viewer_error(), None);
        h.app.prefetch_full(1);
        assert!(h.app.pending.contains(&1), "the drawing shown not asked for again");
    }

    /// Audit 4.11: the marked files found once are those that would be found again, after every
    /// change of the marks or of the listing: a mark taken off and put back, a file deleted,
    /// renamed, the order changed, Ctrl+A, the marks taken off.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_marked_files_kept_are_those_of_now_4_11() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::the_marked_files_kept_are_those_of_now_4_11") {
            return;
        }
        let mut h = Harness::new(&folder("among-4-11", &["a.png", "b.png", "c.png", "d.png", "e.png"]));
        h.until(|app| app.files().len() == 5, "five files");
        let same = |h: &Harness, what: &str| {
            let files = h.app.files();
            let marked: Vec<usize> = files.iter().enumerate().filter(|(_, f)| h.app.marked.contains(&f.path)).map(|(i, _)| i).collect();
            let fresh = if marked.len() > 1 && h.app.viewing.is_some_and(|v| marked.contains(&v)) { marked } else { (0..files.len()).collect() };
            let set = h.app.viewer_set();
            assert_eq!((0..set.len()).map(|k| set.get(k)).collect::<Vec<_>>(), fresh, "{what}");
        };
        let path = |h: &Harness, i: usize| h.app.files()[i].path.clone();
        for i in [0, 2, 4] {
            let p = path(&h, i);
            h.app.marked.insert(p);
        }
        h.app.viewing = Some(2);
        same(&h, "three marked");
        let c = path(&h, 2);
        h.app.marked.remove(&path(&h, 4));
        same(&h, "a mark taken off");
        h.app.marked.insert(path(&h, 3));
        same(&h, "another put on");
        h.app.remove_item(&path(&h, 0), false);
        h.app.viewing = h.app.files().iter().position(|f| f.path == c);
        same(&h, "a file marked deleted");
        h.app.set_sort(crate::settings::SortBy::Name, true);
        same(&h, "the order the other way");
        h.app.select_all();
        same(&h, "Ctrl+A");
        let d = path(&h, 0);
        h.app.renamed(&d, &format!("{d}.x"));
        same(&h, "a file renamed");
        h.app.marked.clear();
        same(&h, "no marks");
    }

    /// Audit V.2 of the 0.80.0: in a folder with encrypted files, the files the viewer moves among
    /// are found once, not at every frame, marked or not; after every change of the listing they
    /// are those of now: a file renamed into an encrypted one, the order changed, a file deleted.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_encrypted_files_are_left_out_once() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::the_encrypted_files_are_left_out_once") {
            return;
        }
        let mut h = Harness::new(&folder("among-encrypted", &["a.png", "b.png.age", "c.png", "d.png", "e.png", "f.png.age"]));
        h.until(|app| app.files().len() == 6 && app.listing_pending.is_empty(), "six files");
        // The files moved among, by name, and whether two calls give the very same list.
        let seen = |h: &Harness| {
            let (Among::Marked(a), Among::Marked(b)) = (h.app.viewer_set(), h.app.viewer_set()) else { panic!("the whole folder") };
            (a.iter().map(|&i| crate::source::name(&h.app.files()[i].path).to_string()).collect::<Vec<_>>().join(" "), Arc::ptr_eq(&a, &b))
        };
        let path = |h: &Harness, name: &str| format!("{}{name}", h.app.dir);
        h.app.viewing = Some(0);
        assert_eq!(seen(&h), ("a.png c.png d.png e.png".into(), true));
        h.app.renamed(&path(&h, "d.png"), &path(&h, "d.png.age"));
        assert_eq!(seen(&h), ("a.png c.png e.png".into(), true), "renamed into an encrypted one");
        h.app.set_sort(crate::settings::SortBy::Name, true);
        assert_eq!(seen(&h), ("e.png c.png a.png".into(), true), "the order the other way");
        h.app.remove_item(&path(&h, "c.png"), false);
        assert_eq!(seen(&h), ("e.png a.png".into(), true), "a file deleted");
        for name in ["a.png", "b.png.age", "e.png"] {
            h.app.marked.insert(path(&h, name));
        }
        h.app.viewing = h.app.files().iter().position(|f| f.path.ends_with("a.png"));
        assert_eq!(seen(&h), ("e.png a.png".into(), true), "three marked, one encrypted");
    }

    fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
    }

    #[test]
    fn jump_with_ctrl_let_go_in_the_same_pass() {
        // Ctrl+right, then Ctrl let go before the pass ends: a jump, and no arrow left to change file.
        let mut i = egui::InputState::default();
        i.events = vec![
            key(Key::ArrowRight, true, Modifiers::COMMAND),
            key(Key::ArrowRight, false, Modifiers::COMMAND),
            Event::ModifiersChanged(Modifiers::NONE),
        ];
        assert_eq!(take_jumps(&mut i), 1);
        assert!(!i.key_pressed(Key::ArrowRight));
    }

    #[test]
    fn arrow_without_ctrl_stays_for_the_next_file() {
        // The arrow before Ctrl pressed in the same pass: no jump, the arrow changes file.
        let mut i = egui::InputState::default();
        i.modifiers = Modifiers::COMMAND;
        i.events = vec![key(Key::ArrowRight, true, Modifiers::NONE), Event::ModifiersChanged(Modifiers::COMMAND)];
        assert_eq!(take_jumps(&mut i), 0);
        assert!(i.key_pressed(Key::ArrowRight));
    }

    /// #374: Shift + . and , change the speed on a US keyboard (Period and Comma with Shift) and on
    /// an Italian one (: and ; from the keys of . and ,); . and , alone stay for the frames, and
    /// Shift + ; of a US keyboard (a colon too) is not a speed key.
    #[test]
    fn speed_keys_on_us_and_italian_keyboards() {
        let shift = Modifiers::SHIFT;
        let typed = |key, physical, modifiers| Event::Key { key, physical_key: physical, pressed: true, repeat: false, modifiers };
        let mut i = egui::InputState::default();
        i.events = vec![
            typed(Key::Period, Some(Key::Period), shift),
            typed(Key::Colon, Some(Key::Period), shift),
            typed(Key::Semicolon, Some(Key::Comma), shift),
            typed(Key::Comma, Some(Key::Comma), shift),
            typed(Key::Comma, Some(Key::Comma), shift),
            typed(Key::Period, Some(Key::Period), Modifiers::NONE),
            typed(Key::Colon, Some(Key::Semicolon), shift),
        ];
        assert_eq!(take_speed_keys(&mut i), -1);
        // Left for the frames: . alone; and the US colon.
        assert_eq!(i.events.len(), 2);
        assert!(i.key_pressed(Key::Period) && i.key_pressed(Key::Colon));
    }

    #[test]
    fn jumps_count_each_press() {
        let mut i = egui::InputState::default();
        i.events = vec![
            key(Key::ArrowRight, true, Modifiers::COMMAND),
            key(Key::ArrowRight, true, Modifiers::COMMAND),
            key(Key::ArrowLeft, true, Modifiers::COMMAND),
            key(Key::ArrowLeft, true, Modifiers::COMMAND | Modifiers::SHIFT),
            key(Key::ArrowLeft, true, Modifiers::COMMAND),
        ];
        assert_eq!(take_jumps(&mut i), -1);
    }

    /// #446: the wheel over the viewer changes image only when set so and without Ctrl (down the
    /// next one, a touchpad's points counted in notches); otherwise it zooms. The same over a
    /// picture and over a card shown in place of a file (`card_wheel`).
    #[test]
    fn the_wheel_zooms_or_changes_image() {
        let wheel = |unit, y, modifiers| Event::MouseWheel { unit, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers };
        let line = |y, m| wheel(egui::MouseWheelUnit::Line, y, m);
        assert_eq!(wheel_events(&[line(-1.0, Modifiers::NONE)], false), (0.0, 1.0, 1.0), "down: the next image");
        assert_eq!(wheel_events(&[line(1.0, Modifiers::NONE)], false), (0.0, -1.0, 1.0), "up: the previous image");
        assert_eq!(wheel_events(&[wheel(egui::MouseWheelUnit::Point, -100.0, Modifiers::NONE)], false), (0.0, 2.0, 1.0), "a touchpad");
        assert_eq!(wheel_events(&[line(1.0, Modifiers::COMMAND)], false), (1.0, 0.0, 1.0), "Ctrl zooms");
        assert_eq!(wheel_events(&[line(1.0, Modifiers::NONE)], true), (1.0, 0.0, 1.0), "set to zoom");
        assert_eq!(wheel_events(&[Event::Zoom(1.5)], false), (0.0, 0.0, 1.5), "a pinch");
    }

    #[test]
    fn ctrl_s_saves_and_ctrl_shift_s_saves_a_copy() {
        let take = |modifiers| {
            let mut i = egui::InputState::default();
            i.events = vec![key(Key::S, true, modifiers)];
            take_save(&mut i).map(|a| format!("{a:?}"))
        };
        assert_eq!(take(Modifiers::COMMAND).as_deref(), Some("Save"));
        assert_eq!(take(Modifiers::COMMAND | Modifiers::SHIFT).as_deref(), Some("Convert(None)"));
        assert_eq!(take(Modifiers::NONE), None);
    }

    /// Audit 27/11 V.3 (#188): a panorama turned upside down and saved loses its Photo Sphere tags
    /// (the sky would be below), but the viewer kept the panorama read before for that path, of
    /// the same shape, and showed the file saved as a sphere upside down, also opened again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_panorama_saved_upside_down_is_shown_flat() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::a_panorama_saved_upside_down_is_shown_flat") {
            return;
        }
        let dir = folder("pano-upside-down", &["b.png"]);
        let file = dir.join("a.jpg");
        std::fs::write(&file, panorama_jpeg()).unwrap();
        assert!(crate::pano::detect(&std::fs::read(&file).unwrap()).is_some(), "the test file is no panorama");
        let mut h = Harness::new(&dir);
        h.app.activate(0);
        h.until(|app| app.sphere_shown(), "a.jpg shown as a sphere");
        for _ in 0..2 {
            h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
            h.frame(Vec::new());
        }
        h.app.act = Some(crate::actions::Act::Save);
        h.until(|app| app.save_ready.is_some(), "the confirmation of Save");
        let path = h.app.save_ready.as_ref().map(|s| s.0.clone()).unwrap();
        if h.app.loader.as_ref().unwrap().deletion(&path, h.app.settings.local_permanent, h.app.settings.remote_delete, crate::recycle_bin::Check::Keep) == crate::source::Deletion::Permanent {
            h.key(egui::Key::Tab);
        }
        h.key(crate::audit_family_1::enter());
        h.until(|app| app.saving.is_empty() && !app.turn_unsaved(), "saved");
        assert!(crate::pano::detect(&std::fs::read(&file).unwrap()).is_none(), "the panorama saved upside down kept its tags");
        // Flat, and from then on never a sphere, until the readings asked for have ended and all they
        // sent has been taken: whether it is a panorama comes with its picture (`Msg::Pano`).
        let stays_flat = |h: &mut Harness, what: &str| {
            h.until(|app| app.zoom_of == Some(0) && app.full.contains_key(&0) && !app.sphere_shown(), &format!("{what}, flat"));
            let wait = crate::test_wait::Wait::new();
            loop {
                let ended = h.app.pending.is_empty() && h.app.loader.as_ref().unwrap().full_ended();
                h.frame(Vec::new());
                assert!(!h.app.sphere_shown(), "{what}, flat and then a sphere again");
                if ended {
                    break;
                }
                wait.check(|| "the pictures read".into());
            }
        };
        stays_flat(&mut h, "the panorama saved upside down");
        h.app.close_viewer();
        h.app.activate(0);
        stays_flat(&mut h, "opened again");
    }

    /// Audit 17/11 4.13: the zoom and the pan of the viewer after the keys, the wheel and the pinch
    /// over a point off the centre, dragging, 100%, the status bar's zoom and fitted, as they are
    /// before the zoom's arithmetic left `zoom_follow` for `zoom::step`.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_zoom_and_the_pan_of_the_viewer_4_13() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::the_zoom_and_the_pan_of_the_viewer_4_13") {
            return;
        }
        let dir = folder("zoom-4-13", &[]);
        image::DynamicImage::new_rgb8(3000, 2000).save(dir.join("a.png")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0) && app.full.contains_key(&0), "a.png shown");
        h.frame(Vec::new());
        let mut seen = Vec::new();
        let mut note = |h: &Harness, what: &str| seen.push(format!("{what}: {:?} {:.3} {:.3}", h.app.zoom.map(|z| format!("{z:.5}")), h.app.pan.x, h.app.pan.y));
        note(&h, "fitted");
        h.key(Key::Plus);
        note(&h, "+");
        let at = egui::pos2(900.0, 300.0);
        h.frame(vec![Event::PointerMoved(at)]);
        let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::COMMAND };
        h.frame(vec![wheel]);
        note(&h, "wheel");
        h.frame(vec![Event::Zoom(1.2)]);
        note(&h, "pinch");
        let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.frame(vec![button(at, true)]);
        h.frame(vec![Event::PointerMoved(at + egui::vec2(-60.0, -40.0))]);
        h.frame(vec![button(at + egui::vec2(-60.0, -40.0), false)]);
        note(&h, "dragged");
        h.key(Key::Num1);
        note(&h, "1");
        h.key(Key::Minus);
        note(&h, "-");
        h.app.zoom_bar.ask = Some(crate::zoom::Ask::To(0.5));
        h.frame(Vec::new());
        note(&h, "50%");
        h.key(Key::Num0);
        note(&h, "0");
        // The point under the pointer stays under it with the wheel and the pinch; the keys, 100%
        // and the status bar zoom around the centre; at 50% the pan stops where the picture's
        // right side meets the window's (`paint::paint_zoomed`).
        let expected = [
            "fitted: None 1500.000 1000.000",
            "+: Some(\"0.52125\") 1500.000 1000.000",
            "wheel: Some(\"0.67763\") 1615.108 949.751",
            "pinch: Some(\"0.81315\") 1679.057 921.835",
            "dragged: Some(\"0.81315\") 1752.844 971.026",
            "1: Some(\"1.00000\") 1752.844 971.026",
            "-: Some(\"0.66667\") 1752.844 971.026",
            "50%: Some(\"0.50000\") 1736.000 971.026",
            "0: None 1500.000 1000.000",
        ];
        assert_eq!(seen, expected);
    }

    /// The loader's answers in the hands of the test, as from a slow disk: the app gets them when
    /// the test gives them, in the order they came.
    struct Slow {
        from: std::sync::mpsc::Receiver<crate::loader::Msg>,
        to: std::sync::mpsc::Sender<crate::loader::Msg>,
    }

    impl Slow {
        fn new(app: &mut App) -> Self {
            let (to, rx) = std::sync::mpsc::channel();
            Slow { from: std::mem::replace(&mut app.rx, rx), to }
        }

        /// The answers before the first that `is` go to the app; that one is held back, and given
        /// here.
        fn next(&self, is: impl Fn(&crate::loader::Msg) -> bool) -> crate::loader::Msg {
            loop {
                let m = self.from.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)).expect("the loader's answer waited for");
                if is(&m) {
                    return m;
                }
                self.to.send(m).unwrap();
            }
        }

        /// The model or the drawing of the file `i`, which comes before its picture.
        fn its(&self, i: usize) -> crate::loader::Msg {
            use crate::loader::Msg;
            self.next(|m| matches!(m, Msg::Mesh { index, .. } | Msg::Drawing { index, .. } if *index == i))
        }

        /// The picture of the file `i` for the viewer.
        fn picture(&self, i: usize) -> crate::loader::Msg {
            self.next(|m| matches!(m, crate::loader::Msg::Loaded { index, thumb: false, .. } if *index == i))
        }

        fn give(&self, m: crate::loader::Msg) {
            self.to.send(m).unwrap();
        }

        /// Every answer come so far goes to the app.
        fn rest(&self) {
            self.from.try_iter().for_each(|m| self.give(m));
        }
    }

    /// When the viewer is left, for `closed_before_its_picture`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Left {
        /// Between the model and its picture, which comes with the grid shown.
        BeforeItsPicture,
        /// The same, and the file is opened again before its picture comes.
        OpenedAgainBeforeIt,
        /// The same, the file read as a neighbour of the picture shown.
        AsANeighbour,
        /// Before both come.
        BeforeBoth,
    }

    /// D317, as #348 for a drawing: the loader sends a 3D model first and its picture later, and
    /// leaving the viewer in between dropped the model and kept the picture that came after: opened
    /// again, the model was that picture, flat, never read again. It is read again, once, and that
    /// picture is not shown meanwhile; a drawing is read again too, and a panorama is a sphere
    /// again. What comes with the viewer closed is not kept, picture and all (24/12). The answers
    /// of the loader are given one at a time (`Slow`), no waiting on times.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn closed_before_its_picture_a_model_is_read_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("viewer::tests::closed_before_its_picture_a_model_is_read_again") {
            return;
        }
        let cases = [Left::BeforeItsPicture, Left::OpenedAgainBeforeIt, Left::AsANeighbour, Left::BeforeBoth];
        let mut flat = Vec::new();
        for (k, (name, left)) in ["a.obj", "c.dxf", "p.jpg"].into_iter().flat_map(|n| cases.map(|c| (n, c))).enumerate() {
            // Made up: one triangle, one line.
            let dir = folder(&format!("viewer-d317-{k}"), &["b.png"]);
            std::fs::write(dir.join("a.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
            std::fs::write(dir.join("c.dxf"), "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n").unwrap();
            std::fs::write(dir.join("p.jpg"), panorama_jpeg()).unwrap();
            let mut h = Harness::new(&dir);
            h.until(|a| a.files().len() == 4, "the files listed");
            h.app.watcher = None;
            let slow = Slow::new(&mut h.app);
            let i = h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
            let path = h.app.files()[i].path.clone();
            let whole = |a: &App| a.model.meshes.contains_key(&path) || a.model.cad.drawings.contains_key(&path) || a.pano.read.contains_key(&path);
            let open = |h: &mut Harness, i: usize| {
                h.app.activate(i);
                h.frame(Vec::new());
            };
            let close = |h: &mut Harness| {
                h.key(Key::Escape);
                h.frame(Vec::new());
                assert!(h.app.viewing.is_none(), "{name}, {left:?}: Esc did not go back to the grid");
            };
            let give = |h: &mut Harness, m: crate::loader::Msg| {
                slow.give(m);
                h.frame(Vec::new());
            };
            open(&mut h, if left == Left::AsANeighbour { i.abs_diff(1) } else { i });
            assert!(h.app.pending.contains(&i), "{name}, {left:?}: not asked for: {:?}", h.app.pending);
            if left == Left::BeforeBoth {
                close(&mut h);
            }
            give(&mut h, if name == "p.jpg" { slow.next(|m| matches!(m, crate::loader::Msg::Pano(p, _) if *p == path)) } else { slow.its(i) });
            if left != Left::BeforeBoth {
                assert!(whole(&h.app), "{name}, {left:?}: what came before its picture not kept");
                close(&mut h);
            }
            if left == Left::OpenedAgainBeforeIt {
                open(&mut h, i);
            }
            // A model's picture alone, which the viewer would show as a picture: never there once
            // a frame is drawn. (A drawing's is how the drawing looks: it stays while it is read.)
            let alone = |a: &App| name == "a.obj" && a.viewing == Some(i) && !whole(a) && matches!(a.full.get(&i), Some(Ok(_)));
            give(&mut h, slow.picture(i));
            if h.app.viewing.is_none() {
                assert!(!whole(&h.app) && h.app.full.is_empty(), "{name}, {left:?}: kept with the viewer closed");
            }
            let mut seen_alone = alone(&h.app);
            open(&mut h, i);
            seen_alone |= alone(&h.app);
            // Here whole, or asked for again.
            if seen_alone || (!whole(&h.app) && !h.app.pending.contains(&i)) {
                flat.push(format!("{name}, {left:?}"));
                continue;
            }
            // Read again once, not at every picture of it that comes.
            let wait = crate::test_wait::Wait::new();
            let read = |a: &App| whole(a) && a.pending.is_empty() && matches!(a.full.get(&i), Some(Ok(_)));
            while !read(&h.app) {
                wait.check(|| format!("{name}, {left:?}: read again, asked for {:?}", h.app.pending));
                slow.rest();
                h.frame(Vec::new());
                assert!(!alone(&h.app), "{name}, {left:?}: its picture alone while it is read again");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            for _ in 0..5 {
                slow.rest();
                h.frame(Vec::new());
            }
            assert!(read(&h.app), "{name}, {left:?}: asked for again once read: {:?}", h.app.pending);
            assert_eq!(h.app.viewed_mesh().is_some(), name == "a.obj", "{name}, {left:?}: the model not shown as a model");
        }
        assert!(flat.is_empty(), "left with its picture alone, never read again: {flat:?}");
    }

    /// D317 for a STEP model, read by the CAD engine (here a pretend one): left between the model
    /// and its picture, it is not read again from the picture next to it (audit 24/12 C.4: the
    /// engine may work for two minutes), and is read again once it is the file shown.
    #[test]
    #[cfg(target_os = "linux")]
    fn closed_before_its_picture_a_cad_model_is_read_again_when_shown() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        let scratch = crate::test_folders::Scratch::new("eyecansee-viewer-cad-left");
        let engine = crate::occt::tests::fake(&scratch);
        if own_folder_with("viewer::tests::closed_before_its_picture_a_cad_model_is_read_again_when_shown", &[("EYECANSEE_OCCT", engine.as_os_str())]) {
            return;
        }
        let folder = folder("viewer-d317-cad", &["a.png"]);
        let mut h = Harness::new(&folder);
        // The model is what the engine does: it notes its start, then gives a triangle. No frame of
        // the window from here on: the grid's thumbnails start it too.
        let model = "echo started >> \"$2.seen\"\necho 'eyecansee-occt-engine 1'\n\
            printf 'ok 3 1 0\\n'\nhead -c 14 /dev/zero\nprintf '\\200\\077'\nhead -c 14 /dev/zero\nprintf '\\200\\077'\nhead -c 4 /dev/zero\n\
            head -c 4 /dev/zero\nprintf '\\001\\000\\000\\000\\002\\000\\000\\000'\n";
        std::fs::write(folder.join("b.step"), model).unwrap();
        let dir = h.app.dir.clone();
        let files = ["a.png", "b.step"].map(|n| crate::source::File { path: format!("{dir}{n}"), size: std::fs::metadata(folder.join(n)).unwrap().len(), modified: String::new() }).to_vec();
        h.app.listings.insert(dir, Ok(crate::source::Listing { files, ..Default::default() }));
        h.app.full.clear();
        h.app.pending.clear();
        let slow = Slow::new(&mut h.app);
        let show = |h: &mut Harness, i: usize| {
            h.app.viewing = Some(i);
            h.app.prefetch_full(i);
        };
        let give = |h: &mut Harness, m: crate::loader::Msg| {
            slow.give(m);
            h.app.receive(&h.ctx.clone());
        };
        let started = || std::fs::read_to_string(folder.join("b.step.seen")).map_or(0, |s| s.lines().count());
        show(&mut h, 1);
        give(&mut h, slow.its(1));
        assert!(h.app.viewed_mesh().is_some(), "the model not shown once read");
        h.app.close_viewer();
        give(&mut h, slow.picture(1));
        assert_eq!(started(), 1);
        // From the picture next to it: not read again, the engine not started.
        show(&mut h, 0);
        assert!(!h.app.pending.contains(&1), "the model asked for from the picture next to it: {:?}", h.app.pending);
        // Shown: read again, once.
        show(&mut h, 1);
        assert!(h.app.pending.contains(&1), "the model left with its picture alone not read again when shown");
        give(&mut h, slow.its(1));
        give(&mut h, slow.picture(1));
        show(&mut h, 1);
        assert!(h.app.viewed_mesh().is_some() && h.app.pending.is_empty(), "the model not shown, or asked for again: {:?}", h.app.pending);
        assert_eq!(started(), 2);
    }

    /// A JPEG of 64 × 32 whose XMP says it is a whole equirectangular panorama.
    fn panorama_jpeg() -> Vec<u8> {
        let mut plain = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 32, |_, y| image::Rgb([if y < 16 { 200 } else { 40 }, 120, 60]))).write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Jpeg).unwrap();
        let packet = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GPano="{}" GPano:ProjectionType="equirectangular"/></rdf:RDF></x:xmpmeta>"#,
            crate::pano::GPANO
        );
        let body = [b"http://ns.adobe.com/xap/1.0/\0".as_slice(), packet.as_bytes()].concat();
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(&body);
        jpeg.extend_from_slice(&plain[2..]);
        jpeg
    }
}
