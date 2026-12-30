//! Videos in the viewer: the frames of `mpv::Player`, a bar to play, pause and move along.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use eframe::egui::{self, Color32, Rect, TextureHandle, pos2, vec2};

use crate::i18n::I18n;
use crate::transform::Turn;
use crate::{App, browser, decode, mpv};

use crate::video_bar::{Ask, BAR, Bar, VOLUME_STEP, controls};

/// The video open in the viewer; dropped (and so stopped) when the viewer shows something else.
pub(crate) struct Playing {
    path: String,
    player: Result<mpv::Player, String>,
    texture: Option<TextureHandle>,
    /// Not opened because libmpv could not be loaded: opened again once it can.
    no_engine: bool,
    /// Wheel notches not yet turned into volume steps (a touchpad gives fractions).
    wheel: f32,
    /// Bytes copied and the size, while the file is copied whole before playing (a phone on Windows).
    copying: Option<(Arc<AtomicU64>, u64)>,
    /// At full screen, the bar hidden while the mouse stays still (#43).
    hide: crate::video_full::Hide,
    /// When it was opened: the spinner waits `SPIN_AFTER` before showing (`spin_in`).
    opened: std::time::Instant,
    /// The frames kept for , (`video_back`).
    back: crate::video_back::Buffer,
    /// A click waiting for a possible double click before it pauses (`video_click`, R24).
    click: crate::video_click::Click,
}

#[cfg(test)]
impl Playing {
    /// The video `path` playing with `player` (a test's, held: `mpv_player::tests::held_on`).
    pub(crate) fn with(path: String, player: mpv::Player) -> Playing {
        Playing { path, no_engine: false, player: Ok(player), texture: None, wheel: 0.0, copying: None, hide: Default::default(), opened: std::time::Instant::now(), back: Default::default(), click: Default::default() }
    }
}

/// How long a video may take to its first frame without a spinner: a quicker one does not flash
/// it (Piero, 22/11).
const SPIN_AFTER: std::time::Duration = std::time::Duration::from_millis(500);

/// How long the window may wait before it is drawn again for the time on the bar, on a file that
/// sends no frames: the time the handle takes to move one pixel of a bar `pixels` wide, for a file
/// of `length` seconds at `speed`. At most 60 times a second (a short file), at least 4 (a long
/// one, or a length not known: the seconds written still change in time).
fn bar_tick(length: f64, pixels: f64, speed: f64) -> std::time::Duration {
    let one = length / (pixels * speed);
    std::time::Duration::from_secs_f64(if one > 0.0 { one.clamp(1.0 / 60.0, 0.25) } else { 0.25 })
}

/// `None`: the spinner shows now; otherwise the time until it may, after `waited`.
fn spin_in(waited: std::time::Duration) -> Option<std::time::Duration> {
    SPIN_AFTER.checked_sub(waited).filter(|left| !left.is_zero())
}


/// Said of a video without a picture, in its place and where what works on it is off (#446).
pub(crate) const SOUND_ONLY: &str = "video-sound-only";

/// Seconds a jump with Ctrl and an arrow moves a video (issue #10).
pub(crate) const JUMP: f64 = 5.0;

/// Where a jump of `by` seconds from `at` lands: within 0 and the `length` of the video (a little
/// before its end, which would stop it), anywhere when the length is not known.
fn jumped(at: f64, by: f64, length: f64) -> f64 {
    let to = (at + by).max(0.0);
    if length > 0.0 { to.min((length - 0.1).max(0.0)) } else { to }
}

impl App {
    /// The viewer shows a video.
    pub(crate) fn viewing_video(&self) -> bool {
        self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| decode::is_played(&f.path))
    }

    /// A picture open in the viewer, which turns and flips: not a video, a 3D model (its own
    /// view, a turn would only show in what is saved) or a CAD drawing (turned, it lost its sharpness).
    pub(crate) fn viewing_photo(&self) -> bool {
        self.viewing.and_then(|i| self.files().get(i)).is_some_and(|f| crate::decode::is_image(&f.path))
    }

    /// The player of the video `path` open in the viewer, once it opened and has a picture (not an
    /// audio file): its frame can be saved (#16).
    pub(crate) fn player_of(&self, path: &str) -> Option<&mpv::Player> {
        let v = self.video.as_ref().filter(|v| v.path == path && !decode::is_audio(path))?;
        v.player.as_ref().ok().filter(|p| p.video_size().is_some())
    }

    /// The video shown has no picture, only sound (an MP4 of a recorder): known once its tracks are
    /// read, not while it opens (#446). Not a sound file (MP3, M4A), whose commands say their own.
    pub(crate) fn video_without_picture(&self) -> bool {
        self.viewing_video() && self.playing().is_some_and(|(path, p)| self.viewed(path) && !decode::is_audio(path) && p.sound_only())
    }

    /// The video or audio file open and its player, once it opened (#193).
    pub(crate) fn playing(&self) -> Option<(&str, &mpv::Player)> {
        let v = self.video.as_ref()?;
        Some((v.path.as_str(), v.player.as_ref().ok()?))
    }

    /// Size of the video playing, turned as it is shown, for the status bar.
    pub(crate) fn video_size(&self) -> Option<[u32; 2]> {
        self.video.as_ref()?.player.as_ref().ok()?.video_size().map(|size| turned(size, self.turn))
    }

    /// Space in the viewer of a video: from the frame kept shown, if any (`video_back`).
    pub(crate) fn toggle_video(&mut self) {
        if let Some(Playing { player: Ok(p), back, click, .. }) = &mut self.video {
            click.cancel();
            // After the seek of `leave`, `toggle` could still read the old end and start again
            // from 0:00 (Fable's review): play.
            if back.leave(p).is_some() { p.play() } else { p.toggle() }
        }
    }

    /// The video open plays or is paused, as the slideshow is (`play`), from the frame kept shown, if any.
    pub(crate) fn run_video(&mut self, play: bool) {
        if let Some(Playing { player: Ok(p), back, click, .. }) = &mut self.video {
            click.cancel();
            back.leave(p);
            if play { p.play() } else { p.pause() }
        }
    }

    /// Ctrl and an arrow, J and L and the jump buttons in the viewer of a video: `seconds` forward
    /// (or back), within the video.
    pub(crate) fn video_jump(&mut self, seconds: f64) {
        if let Some(Playing { player: Ok(p), back, .. }) = &mut self.video {
            // From the frame kept shown: right after its seek mpv still says where it was.
            let from = back.leave(p).unwrap_or_else(|| p.position());
            p.seek(jumped(from, seconds, p.duration()), true);
        }
    }

    /// The video or audio file playing has chapters (`shown_chapters`): Ctrl + Page Down and Up
    /// are theirs, else the next and previous file's (#374).
    pub(crate) fn video_has_chapters(&self) -> bool {
        matches!(&self.video, Some(Playing { player: Ok(p), .. }) if !crate::video_times::shown_chapters(&p.chapters()).is_empty())
    }

    /// Ctrl + Page Down and Up and the chapter buttons (#374): the start of the next chapter, or of
    /// the one the video is in (the one before, near its start). Nothing without chapters.
    pub(crate) fn video_chapter(&mut self, on: bool) {
        use crate::video_times::{chapter_after, chapter_before, shown_chapters};
        if let Some(Playing { player: Ok(p), back, .. }) = &mut self.video {
            let all = p.chapters();
            let chapters = shown_chapters(&all);
            if chapters.is_empty() {
                return;
            }
            let from = back.leave(p).unwrap_or_else(|| p.position());
            let to = if on { chapter_after(chapters, from) } else { Some(chapter_before(chapters, from)) };
            if let Some(to) = to {
                log!("video: {} chapter, from {from:.3} s to {to:.3} s", if on { "next" } else { "previous" });
                p.seek(to, true);
            }
        }
    }

    /// The gear's menu and Shift + . and , (`video_speed_step`), #374. A new file starts at the
    /// normal speed: each has a player of its own.
    pub(crate) fn video_speed(&mut self, speed: f64) {
        if let Some(Playing { player: Ok(p), .. }) = &self.video {
            p.set_speed(speed);
        }
    }

    /// Shift + . (`steps` more than 0) and Shift + , (less): that many steps of the speeds' list.
    pub(crate) fn video_speed_step(&mut self, steps: i32) {
        let Some(Playing { player: Ok(p), .. }) = &self.video else { return };
        let mut speed = p.speed();
        for _ in 0..steps.unsigned_abs() {
            speed = crate::video_times::speed_step(speed, steps > 0);
        }
        self.video_speed(speed);
    }

    /// . and , in the viewer of a video: one frame forward or back, paused (#165, as in mpv). The
    /// frames back come from frames kept in memory (`video_back`), . too while there are some.
    pub(crate) fn video_frame_step(&mut self, forward: bool) {
        if let Some(Playing { player: Ok(p), back, path, .. }) = &mut self.video {
            // A sound file has no frames: , and . do nothing there.
            if decode::is_audio(path) || p.video_size().is_none() {
                return;
            }
            if !forward {
                back.back(p);
            } else if !back.forward(p) {
                p.frame_step(true);
            }
        }
    }

    /// Ctrl + C, Save as… and Convert of the frame of the video `path`, paused: `grab` takes it from
    /// the player now, or once the player is back at the frame kept shown (`video_back::Buffer::grab`,
    /// the window not waiting); the time of the frame. `None` when `path` is not the video playing.
    pub(crate) fn grab_frame(&mut self, path: &str, grab: impl FnOnce(&mpv::Player) + 'static) -> Option<f64> {
        let Some(Playing { player: Ok(p), back, path: playing, .. }) = &mut self.video else { return None };
        if playing != path || decode::is_audio(path) || p.video_size().is_none() {
            return None;
        }
        p.pause();
        Some(back.grab(p, grab))
    }

    /// Each frame of the viewer and of the slideshow: the frames back are kept (`video_back`);
    /// meanwhile the status bar says so, where the passing notes are, and the note goes once the
    /// frame is there (Piero, 23/11/2026).
    fn frames_back(&mut self, ctx: &egui::Context) {
        let note = self.i18n.t("video-frame-back-busy");
        let busy = match &mut self.video {
            Some(Playing { player: Ok(player), back, path, .. }) => {
                back.pump(player);
                if back.grabbing() {
                    ctx.request_repaint_after(std::time::Duration::from_millis(10));
                }
                back.busy().then(|| path.clone())
            }
            _ => None,
        };
        if let Some(path) = busy {
            // Gone with the viewer too, if left meanwhile (`video_note_left`).
            self.status.video_note = Some((path, note.clone()));
            self.status.status_note = Some(note);
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        } else if self.status.status_note.as_ref() == Some(&note) {
            self.status.status_note = None;
        }
    }

    /// Up and down in the viewer of a video, and the wheel on it: `steps` of `VOLUME_STEP`.
    /// Nothing on a video without sound, whose controls are off.
    pub(crate) fn video_volume(&mut self, steps: i32) {
        let Some(Playing { player: Ok(p), .. }) = &self.video else { return };
        if !p.has_audio() {
            return;
        }
        let volume = (self.settings.video_volume as i32 + steps * VOLUME_STEP).clamp(0, 100) as u32;
        self.settings.video_volume = volume;
        p.set_volume(volume);
    }

    /// M in the viewer of a video.
    pub(crate) fn toggle_mute(&mut self) {
        let Some(Playing { player: Ok(p), back, .. }) = &mut self.video else { return };
        if !p.has_audio() {
            return;
        }
        self.settings.video_mute = !self.settings.video_mute;
        back.set_mute(p, self.settings.video_mute);
    }

    pub(crate) fn video_view(&mut self, ui: &mut egui::Ui, current: usize) {
        let Some((path, size)) = self.files().get(current).map(|f| (f.path.clone(), f.size)) else { return };
        if self.video.as_ref().is_none_or(|v| v.path != path) {
            self.video = None; // the old one stops before the new one starts
            let at = kept_for(self.video_place.take(), &path);
            self.video = Some(self.open_video(ui.ctx(), path, size, at));
        }
        let engine = self.engine();
        self.frames_back(ui.ctx());
        let Some(v) = &mut self.video else { return };
        if v.no_engine && engine {
            self.video = None; // the engine is there now: opened at the next frame
            ui.ctx().request_repaint();
            return;
        }
        if let Some(e) = self.video.as_ref().and_then(|v| self.video_failure(v)) {
            self.card_wheel(ui);
            match crate::component::VIDEO {
                Some(c) if !engine => self.component_ui(ui, c),
                // The message is in the bar (`viewer_error`): here only its start.
                _ => crate::error_bar::short_on_dark(ui, &e),
            }
            return;
        }
        let wait = self.video.as_ref().and_then(|v| v.copying.as_ref()).map(|(c, size)| (c.load(Ordering::Relaxed), *size)).filter(|(done, size)| done < size).map(|(done, size)| {
            let text = self.i18n.t_args("video-copying", &[("done", &self.human_size(done)), ("total", &self.human_size(size))]);
            (done as f32 / size.max(1) as f32, text)
        });
        let Some(v) = &mut self.video else { return };
        // A turn not saved yet, shown as it will be saved (#125): given to the frames as they are drawn.
        let turn = self.turn.turns_only();
        let look = Look {
            sound: (&mut self.settings.video_volume, &mut self.settings.video_mute),
            turn,
            i18n: &self.i18n,
            wait,
            bare: crate::viewer::bare(ui.ctx()),
            wait_double: self.settings.double_click_full,
            time_left: self.settings.video_time_left,
        };
        let Some((response, asks)) = draw(ui, v, look) else { return };
        self.name_shown(&response, current, egui::Role::Video);
        let Some(v) = &mut self.video else { return };
        if response.hovered() {
            v.wheel += ui.input(|i| i.events.iter().map(|e| if let egui::Event::MouseWheel { unit, delta, .. } = e { crate::viewer::notches(*unit, *delta) } else { 0.0 }).sum::<f32>());
        }
        let steps = v.wheel.trunc();
        if steps != 0.0 {
            v.wheel -= steps;
            self.video_volume(steps as i32);
        }
        // No Measure on a video or a sound: as before #349, the double click is always the viewer's.
        if response.double_clicked() {
            self.viewer_double_click(ui.ctx(), false);
        }
        let mut chosen = None;
        response.context_menu(|ui| chosen = browser::context_menu(ui, self.viewer_menu(crate::viewer::full_screen(ui.ctx()))));
        if chosen.is_some() {
            self.act = chosen;
        }
        self.video_asks(ui.ctx(), asks);
    }

    /// What the bar asked (`video_bar::Ask`), done by the same functions as the keys.
    fn video_asks(&mut self, ctx: &egui::Context, asks: Vec<Ask>) {
        for ask in asks {
            match ask {
                Ask::Toggle => self.toggle_video(),
                // The timeline went elsewhere: the frames kept are no longer around it.
                Ask::Sought => {
                    if let Some(Playing { player: Ok(p), back, .. }) = &mut self.video {
                        back.clear(p);
                    }
                }
                Ask::TimeLeft => self.toggle_time_left(),
                Ask::Jump(seconds) => self.video_jump(seconds),
                Ask::Chapter(on) => self.video_chapter(on),
                Ask::Speed(speed) => self.video_speed(speed),
                Ask::Full => self.full_screen_act(ctx),
                Ask::Mute => self.toggle_mute(),
                Ask::Subtitle(id) => self.video_subtitle(id, None),
                Ask::AudioTrack(id) => self.video_audio_track(id),
            }
        }
    }

    /// A click on the time and T: the time left in place of the length, and back; the choice is
    /// kept for the next videos and the next start (#374).
    pub(crate) fn toggle_time_left(&mut self) {
        self.settings.video_time_left = !self.settings.video_time_left;
    }

    /// The slideshow on a video: played whole at full screen (over its still, which the passage
    /// uses). Returns (a frame was painted, the video is over). One that cannot play is not over:
    /// the slideshow passes over it as over a picture that cannot be opened (`show_pass_unreadable`).
    pub(crate) fn show_video(&mut self, painter: &egui::Painter, rect: Rect, path: &str, size: u64) -> (bool, bool) {
        if self.video.as_ref().is_none_or(|v| v.path != path) {
            self.video = None;
            // Reached with the slideshow paused: it waits too, until Space (audit N10.2).
            let paused = self.show_paused();
            let kept = kept_for(self.video_place.take(), path).map(|p| mpv::Place { paused, ..p });
            let at = kept.or(paused.then_some(mpv::Place { time: 0.0, paused, at_end: false }));
            self.video = Some(self.open_video(painter.ctx(), path.to_string(), size, at));
        }
        if self.video_failed(path) {
            return (false, false);
        }
        // Without the engine: over at once, as before (the card is the viewer's).
        self.frames_back(painter.ctx());
        let Some(v) = &mut self.video else { return (false, true) };
        let Ok(player) = &v.player else { return (false, true) };
        (paint_fitted(painter, rect, player, &mut v.texture, Turn::default()), player.ended())
    }


    /// The video of a Motion Photo (`motion.rs`), played from memory under the photo's path.
    pub(crate) fn open_motion(&self, ctx: &egui::Context, path: String, video: Arc<Vec<u8>>) -> Playing {
        let ctx = ctx.clone();
        let input = mpv::Input::Stream(Arc::new(crate::motion::Video(video)));
        let player = if self.engine() {
            mpv::Player::open(input, self.settings.video_volume, self.settings.video_mute, move || ctx.request_repaint())
                .map_err(|e| self.i18n.cannot_load(crate::source::name(&path), &e))
        } else {
            Err(self.i18n.t("video-no-mpv"))
        };
        if let Err(e) = &player {
            log!("motion photo {path:?}: ERROR {e}");
        }
        Playing { path, no_engine: !self.engine(), player, texture: None, wheel: 0.0, copying: None, hide: Default::default(), opened: std::time::Instant::now(), back: Default::default(), click: Default::default() }
    }

    /// Why the video open for `path` does not play, when no card says it (the engine to
    /// download): for the bar (`viewer_error`). `None` when no video is open for it.
    pub(crate) fn video_error(&self, path: &str) -> Option<Option<String>> {
        let v = self.video.as_ref().filter(|v| v.path == path)?;
        let card = crate::component::VIDEO.is_some() && !self.engine();
        Some(self.video_failure(v).filter(|_| !card))
    }

    /// The video open for `path` cannot be played: mpv could not open it, or found it cannot
    /// play it (#209). Not without the engine (no_engine) or the loader: that is not the file's.
    pub(crate) fn video_failed(&self, path: &str) -> bool {
        self.video.as_ref().filter(|v| v.path == path).is_some_and(|v| match &v.player {
            Ok(p) => p.error().is_some(),
            Err(e) => !v.no_engine && !e.is_empty(),
        })
    }

    /// The viewer shows the video open by a card in its place, not playing (`video_view`): no
    /// engine, or it cannot be played (#446). Not a Motion Photo's video.
    pub(crate) fn video_card_shown(&self) -> bool {
        let viewed = self.viewing.and_then(|i| self.files().get(i)).map(|f| f.path.as_str());
        self.video.as_ref().is_some_and(|v| Some(v.path.as_str()) == viewed && decode::is_played(&v.path) && self.video_failure(v).is_some())
    }

    /// The path of the video open, if the slideshow passes over it as over a file that cannot be
    /// opened: it cannot be played (`video_failed`), or its phone or server gives no data for a
    /// while (Piero, 22/11: the slideshow never stops on it).
    pub(crate) fn failed_video(&self) -> Option<String> {
        let v = self.video.as_ref()?;
        let stalled = v.player.as_ref().is_ok_and(|p| p.stalled());
        (stalled || self.video_failed(&v.path)).then(|| v.path.clone())
    }

    /// Why `v` does not play, the whole message: as for a picture that cannot be opened, "Cannot
    /// open x" and why under it (#209).
    fn video_failure(&self, v: &Playing) -> Option<String> {
        match &v.player {
            Err(e) => Some(e.clone()),
            Ok(p) => p.error().map(|f| self.i18n.cannot_load(crate::source::name(&v.path), &said(&f))),
        }
    }

    /// The video open for `path` has not reached its end (it plays, it is paused, or it could
    /// not open: its card stays until another image).
    pub(crate) fn video_playing(&self, path: &str) -> bool {
        self.video.as_ref().is_some_and(|v| v.path == path && !v.player.as_ref().is_ok_and(|p| p.ended()))
    }

    /// Before the video `path` is opened again with its new rotation (Save, #211): where it is,
    /// for it to open there (`kept_for`).
    pub(crate) fn keep_place(&mut self, path: &str) {
        let place = self.video.as_ref().filter(|v| v.path == path).and_then(|v| v.player.as_ref().ok()).map(|p| p.place());
        self.video_place = place.map(|p| (path.to_string(), p));
    }

    fn open_video(&self, ctx: &egui::Context, path: String, size: u64, at: Option<mpv::Place>) -> Playing {
        let ctx = ctx.clone();
        let mut copying = None;
        let player = match &self.loader {
            _ if !self.engine() => Err(self.i18n.t("video-no-mpv")),
            // No loader yet: before the first folder, when the viewer has no file to show. Empty,
            // which `video_failed` does not take for the file's own failure.
            None => Err(String::new()),
            Some(loader) => {
                let (input, copied) = loader.video_input(&path, size);
                copying = copied.map(|c| (c, size));
                let choice = self.track_choice(&path);
                self.copy_subtitles(&path);
                mpv::Player::open_with(input, self.settings.video_volume, self.settings.video_mute, at, choice, move || ctx.request_repaint())
                    .map_err(|e| self.i18n.cannot_load(crate::source::name(&path), &e))
            }
        };
        if let Err(e) = &player {
            log!("video {path:?}: ERROR {e}");
        }
        if let Some(at) = at {
            log!("video {path:?}: opened at {:.3} s, paused {}, at the end {}", at.time, at.paused, at.at_end);
        }
        Playing { path, no_engine: !self.engine(), player, texture: None, wheel: 0.0, copying, hide: Default::default(), opened: std::time::Instant::now(), back: Default::default(), click: Default::default() }
    }
}

/// The place kept for `path` before Save (#211): used for that path only, and once (the caller
/// takes it out whatever the path).
fn kept_for(kept: Option<(String, mpv::Place)>, path: &str) -> Option<mpv::Place> {
    kept.filter(|(p, _)| p == path).map(|(_, place)| place)
}

/// Why a video does not play, as `I18n::cannot_load` says it: a Fluent id with no detail (`id\u{1}`),
/// or the phone's or the server's own error, already so.
fn said(failure: &mpv::Failure) -> String {
    failure.said()
}

/// How `draw` shows a video, from the settings and the viewer.
struct Look<'a> {
    /// The volume and the sound off, changed by the bar.
    sound: (&'a mut u32, &'a mut bool),
    /// A turn not saved yet.
    turn: Turn,
    i18n: &'a I18n,
    /// The share and the text of the copy that comes before playing, while it lasts.
    wait: Option<(f32, String)>,
    /// At full screen: the video on the whole screen and the bar over it, shown while the mouse
    /// moves (#43).
    bare: bool,
    /// A double click goes to full screen, so the click waits for it before pausing (`video_click`, R24).
    wait_double: bool,
    /// The bar writes the time left (#374).
    time_left: bool,
}

/// The video fitted to the area (frames drawn at that size by mpv) and its bar. Click: play or
/// pause. The response of the area, for the double click, the menu and the wheel, as for images,
/// and what the bar asked.
fn draw(ui: &mut egui::Ui, v: &mut Playing, look: Look) -> Option<(egui::Response, Vec<Ask>)> {
    let Look { sound, turn, i18n, wait, bare, wait_double, time_left } = look;
    let Ok(player) = &v.player else { return None };
    let copying = wait.is_some();
    let rect = ui.available_rect_before_wrap();
    let area = if bare { rect } else { Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - BAR)) };
    let response = ui.allocate_rect(area, egui::Sense::click());
    v.back.before_paint(ui.ctx(), player, &mut v.texture);
    let (audio, sound_only) = (decode::is_audio(&v.path), player.sound_only());
    if !paint_fitted(ui.painter(), area, player, &mut v.texture, turn) && player.video_size().is_none() {
        if audio || sound_only {
            // Without a picture or a cover none ever comes: a note, not a spinner forever.
            let note = Rect::from_center_size(area.center(), vec2(160.0, 160.0));
            crate::icons::paint(ui.painter(), crate::icons::Icon::Audio, note);
            if !audio {
                // Named as a video: said why there is no picture (Piero, 22/12).
                ui.painter().text(note.center_bottom() + vec2(0.0, 16.0), egui::Align2::CENTER_TOP, i18n.t(SOUND_ONLY), egui::FontId::proportional(18.0), Color32::from_gray(220));
            }
        } else if let Some((share, text)) = wait {
            // No frames come while copying: the bar moves only if asked.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            let bar = egui::ProgressBar::new(share).text(text).desired_width(360.0);
            ui.put(Rect::from_center_size(area.center(), vec2(360.0, 24.0)), bar);
        } else if !player.stalled() {
            match spin_in(v.opened.elapsed()) {
                Some(left) => ui.ctx().request_repaint_after(left),
                // Light on the viewer's dark ground in both themes, as the spinner of a picture (Piero, 22/11).
                None => drop(ui.put(Rect::from_center_size(area.center(), vec2(32.0, 32.0)), egui::Spinner::new().color(Color32::from_gray(220)))),
            }
        }
    }
    if player.stalled() {
        stalled_note(ui, area, i18n, copying);
    }
    // Sound alone sends no frames (a cover is one): the time on the bar moves only if asked, a
    // pixel at a time (Piero, 22/12: the handle jumped). At the end mpv is paused (`keep-open`).
    if (audio || sound_only) && !player.paused() {
        let pixels = f64::from(rect.width() * ui.ctx().pixels_per_point());
        ui.ctx().request_repaint_after(bar_tick(player.duration(), pixels, player.speed()));
    }
    let delay = wait_double.then(|| ui.ctx().options(|o| o.input_options.max_double_click_delay));
    let (clicked, again) = v.click.step(ui.input(|i| i.time), response.clicked(), response.double_clicked(), delay);
    if let Some(again) = again {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(again));
    }
    if clicked {
        if v.back.leave(player).is_some() { player.play() } else { player.toggle() }
    }
    let rect_bar = Rect::from_min_max(pos2(rect.min.x, rect.max.y - BAR), rect.max);
    let mut asks = Vec::new();
    let full = (!decode::is_audio(&v.path)).then(|| crate::viewer::full_screen(ui.ctx()));
    let bar = Bar { held: v.back.held_at(), time_left, now: crate::video_times::clock(cfg!(feature = "shots")), full };
    if !bare {
        v.hide.reset();
        asks = controls(ui, rect_bar, player, sound, i18n, &bar);
    } else if let Some(opacity) = bar_shown(ui, &mut v.hide, rect_bar) {
        // Over the picture: on a dark band, fading in and out.
        ui.painter().rect_filled(rect_bar, 0.0, Color32::from_black_alpha((170.0 * opacity) as u8));
        ui.scope(|ui| {
            ui.set_opacity(opacity);
            asks = controls(ui, rect_bar, player, sound, i18n, &bar);
        });
    }
    Some((response, asks))
}

/// The phone or the server gives no data (`mpv::Player::stalled`): said in the middle of the
/// video, on a dark band, above the copy's bar when there is one, until data comes again (#209).
fn stalled_note(ui: &egui::Ui, area: Rect, i18n: &I18n, above_bar: bool) {
    // Looked at again: the note goes as soon as data comes.
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    let painter = ui.painter();
    let galley = painter.layout(i18n.t("video-stalled"), egui::FontId::proportional(16.0), Color32::WHITE, (area.width() - 64.0).max(100.0));
    let center = area.center() - vec2(0.0, if above_bar { 30.0 + galley.size().y / 2.0 } else { 0.0 });
    let back = Rect::from_center_size(center, galley.size() + vec2(32.0, 20.0));
    painter.rect_filled(back, 8.0, Color32::from_black_alpha(190));
    painter.galley(back.min + vec2(16.0, 10.0), galley, Color32::WHITE);
}

/// At full screen, the bar's opacity, `None` once hidden, when the pointer is hidden too. Shown
/// for `HIDE_AFTER` seconds after the mouse moves, and as long as it is on the bar, a slider is
/// dragged or a menu is open.
fn bar_shown(ui: &egui::Ui, hide: &mut crate::video_full::Hide, bar: Rect) -> Option<f32> {
    let ctx = ui.ctx();
    let (now, moved, over) = ctx.input(|i| {
        let moved = i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. }));
        (i.time, moved, i.pointer.hover_pos().is_some_and(|p| bar.contains(p)))
    });
    let keep = over || ctx.dragged_id().is_some() || egui::Popup::is_any_open(ctx);
    let left = hide.shown(now, moved, keep);
    if let Some(left) = left {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    let opacity = ctx.animate_bool_with_time(egui::Id::unique("video-bar"), left.is_some(), crate::video_full::FADE);
    if left.is_none() {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
    (opacity > 0.0).then_some(opacity)
}

/// The latest frame into `texture`, painted fitted to `area` and turned by `turn`, the turn not
/// saved yet; the frames are asked at that size. False until there is a frame.
///
/// mpv draws the frames as the file has them, and the turn is given here, on the screen: at once.
/// As a filter of mpv it came about 0.6 s after "Changed, not saved" (#168).
///
/// A frame drawn for another shape is not shown: when the video's size changes (a phone's
/// portrait video as its rotation is applied on opening) the frame at hand was drawn for the old
/// one, and it was stretched into the new rectangle, a narrow picture between black bars, for a
/// quarter of a second (#162). The last frame of the right shape stays, with its own
/// proportions, until the first one drawn for the new size comes.
fn paint_fitted(painter: &egui::Painter, area: Rect, player: &mpv::Player, texture: &mut Option<TextureHandle>, turn: Turn) -> bool {
    let video = player.video_size();
    if let Some(image) = player.frame()
        && (texture.is_none() || video.is_none_or(|v| same_shape(image.resolution(), v)))
    {
        crate::mipmap::put_in(texture, painter.ctx(), "video", image);
    }
    let Some(video) = video else { return false };
    let ppp = painter.ctx().pixels_per_point();
    let room = [area.width() * ppp, area.height() * ppp];
    let (drawn, shown) = frame_sizes(turned(video, turn), room);
    player.set_size(turned(drawn, turn));
    let Some(t) = texture else { return false };
    let shown = if same_shape(t.resolution(), video) { shown } else { frame_sizes(turned(t.resolution().map(|v| v as u32), turn), room).1 };
    let shown = Rect::from_center_size(area.center(), vec2(shown[0] as f32, shown[1] as f32) / ppp);
    crate::paint::paint_frame(painter, t.id(), shown, turn);
    true
}

/// `size` after `turn`: its sides swapped by a quarter turn or three. The other way round too:
/// the size to ask the frames at, from the size they are shown at.
fn turned(size: [u32; 2], turn: Turn) -> [u32; 2] {
    if turn.sideways() { [size[1], size[0]] } else { size }
}

/// Whether a frame of `frame` pixels was drawn for a video of `video` pixels: the same
/// proportions, within the rounding of `frame_sizes` (half a pixel a side, taken twice over).
fn same_shape(frame: [usize; 2], video: [u32; 2]) -> bool {
    let [fw, fh] = frame.map(|v| v as u64);
    let [w, h] = video.map(u64::from);
    (fw * h).abs_diff(fh * w) <= w + h
}

/// The video of `video` pixels fitted to `room` pixels: the size mpv draws the frames at and the
/// size they are shown at. Never drawn larger than the video: the card enlarges the texture, mpv's
/// software renderer did it on the processor (1080p in a maximized 2560x1440 window: 88% of a core
/// before, 76% after; 116% and 81% on a laptop screen of the other card, 2026-11-09).
fn frame_sizes(video: [u32; 2], room: [f32; 2]) -> ([u32; 2], [u32; 2]) {
    let [w, h] = video.map(|v| v.max(1) as f32);
    let scale = (room[0] / w).min(room[1] / h);
    let shown = [(w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32];
    (if scale > 1.0 { video } else { shown }, shown)
}

#[cfg(test)]
#[path = "video_sound_tests.rs"]
mod sound_tests;

#[cfg(test)]
mod tests {

    /// #327: the viewer says "no sound output" for a file mpv dropped, in both languages.
    #[test]
    fn no_sound_said_in_words() {
        let id = super::said(&crate::mpv::Failure::NoSound);
        let it = crate::i18n::I18n::new("it").cannot_load("a.mp3", &id);
        assert!(it.contains("L'audio non si sente: EyeCanSee non ha trovato un'uscita audio che funziona (casse o cuffie)."), "{it}");
        let en = crate::i18n::I18n::new("en").cannot_load("a.mp3", &id);
        assert!(en.contains("The audio cannot be heard: EyeCanSee found no working audio output (speakers or headphones)."), "{en}");
    }
    /// The spinner of a video waits half a second: a video quicker to its first frame never shows it.
    #[test]
    fn spinner_after_half_a_second() {
        use std::time::Duration;
        assert_eq!(super::spin_in(Duration::ZERO), Some(Duration::from_millis(500)));
        assert_eq!(super::spin_in(Duration::from_millis(300)), Some(Duration::from_millis(200)));
        assert_eq!(super::spin_in(Duration::from_millis(500)), None);
        assert_eq!(super::spin_in(Duration::from_secs(3)), None);
    }

    /// #211: a place kept before Save is for that video only.
    #[test]
    fn place_kept_for_its_video() {
        let place = crate::mpv::Place { time: 3.0, paused: true, at_end: false };
        let kept = || Some(("a/clip.mp4".to_string(), place));
        assert_eq!(super::kept_for(kept(), "a/clip.mp4"), Some(place));
        assert_eq!(super::kept_for(kept(), "a/other.mp4"), None);
        assert_eq!(super::kept_for(None, "a/clip.mp4"), None);
    }

    /// #211: after Save of a turned video the viewer opens it again (its new rotation) where it
    /// was, paused as it was, not from 0:00 playing. Skipped without libmpv (the Windows CI).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn saved_video_stays_where_it_was() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if own_folder("video::tests::saved_video_stays_where_it_was") {
            return;
        }
        let dir = folder("saved-place", &[]);
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("clip.mp4")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.settings.video_mute = true;
        let path = h.app.files()[0].path.clone();
        h.app.viewing = Some(0);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some(), "the video open");
        let p = h.app.player_of(&path).unwrap();
        p.pause();
        p.seek(4.5, true);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| p.paused() && (p.position() - 4.5).abs() < 0.05), "paused at 4.5 s");
        // As after Save: the file replaced, opened again.
        let ctx = h.ctx.clone();
        h.app.on_replaced(&ctx, &h.app.base.clone(), path.clone(), Ok(()));
        assert!(h.app.video.is_none(), "the old player stays");
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some(), "the video open again");
        // Waited for, `PLAYER_SECS` at most (a fixed half second failed under load); what was seen is said.
        let seen = |h: &Harness| h.app.player_of(&path).map(|p| (p.position(), p.paused()));
        let there = |s: Option<(f64, bool)>| s.is_some_and(|(time, paused)| paused && (time - 4.5).abs() < 0.05);
        let start = std::time::Instant::now();
        while !there(seen(&h)) && start.elapsed() < std::time::Duration::from_secs(PLAYER_SECS) {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let (time, paused) = seen(&h).expect("the player after Save");
        println!("after Save: {time:.3} s, paused {paused}, after {:?}", start.elapsed());
        assert!(paused && (time - 4.5).abs() < 0.05, "after Save: {time:.3} s, paused {paused}, in {PLAYER_SECS} s");
    }

    /// #209: in the viewer a video mpv cannot play says why, as a picture that cannot be opened
    /// (the start in the middle, the whole message in the bar), instead of a spinner forever: one
    /// it does not recognise, one with no frame that decodes. Skipped without libmpv (the Windows CI).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn broken_video_said_in_the_viewer() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if own_folder("video::tests::broken_video_said_in_the_viewer") {
            return;
        }
        let dir = folder("broken-video", &[]);
        std::fs::write(dir.join("noise.mp4"), crate::mpv::tests::noise(20_000)).unwrap();
        std::fs::write(dir.join("no-frame.mp4"), crate::mpv::tests::header_and_noise()).unwrap();
        let mut h = Harness::new(&dir);
        h.app.settings.video_mute = true;
        for (name, id) in [("noise.mp4", "video-not-video"), ("no-frame.mp4", "video-no-frame")] {
            let i = h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
            h.app.viewing = Some(i);
            h.until_within(PLAYER_SECS, |a| a.viewer_error().is_some(), name);
            assert_eq!(h.app.viewer_error(), Some(h.app.i18n.cannot_load(name, &format!("{id}\u{1}"))));
        }
        let en = crate::i18n::I18n::new("en");
        assert_eq!(en.cannot_load("a.mp4", "video-not-video\u{1}"), "Cannot open a.mp4\nThe file is not a video, or it is damaged.");
        assert_eq!(en.cannot_load("a.mp4", "video-no-frame\u{1}"), "Cannot open a.mp4\nNo frame can be shown: the video is damaged.");
        let it = crate::i18n::I18n::new("it");
        assert_eq!(it.cannot_load("a.mp4", "video-not-video\u{1}"), "Impossibile aprire a.mp4\nIl file non è un video, o è rovinato.");
        assert_eq!(it.cannot_load("a.mp4", "video-no-frame\u{1}"), "Impossibile aprire a.mp4\nNon si può mostrare nessun fotogramma: il video è rovinato.");
    }

    /// A jump of 5 seconds back from 3 lands at 0, forward near the end stops just before it.
    #[test]
    fn jumps_stay_in_the_video() {
        assert_eq!((super::jumped(3.0, -5.0, 60.0), super::jumped(10.0, 5.0, 60.0), super::jumped(58.0, 5.0, 60.0), super::jumped(58.0, 5.0, 0.0)), (0.0, 15.0, 59.9, 63.0));
    }

    /// Larger room: drawn at the video's size, shown fitted; smaller room: drawn as shown.
    #[test]
    fn frames_never_drawn_larger_than_the_video() {
        assert_eq!(super::frame_sizes([1920, 1080], [2560.0, 1400.0]), ([1920, 1080], [2489, 1400]));
        assert_eq!(super::frame_sizes([1920, 1080], [960.0, 1000.0]), ([960, 540], [960, 540]));
        assert_eq!(super::frame_sizes([1080, 1920], [2560.0, 1400.0]), ([788, 1400], [788, 1400]));
    }

    /// A frame drawn before a turn of 90° is not one of the turned video (#162: it was stretched
    /// into the new rectangle); the frames fitted to the window are, rounding and all.
    #[test]
    fn frame_of_another_shape() {
        // The sizes of the defect: a 1280x720 video in a 1175x661 room, turned to 720x1280.
        assert!(super::same_shape([1175, 661], [1280, 720]));
        assert!(!super::same_shape([1175, 661], [720, 1280]));
        assert!(super::same_shape([372, 661], [720, 1280]));
        // Every size `frame_sizes` asks for has the shape of its video, down to one pixel.
        for video in [[1920, 1080], [1080, 1920], [720, 576], [4096, 1716], [320, 240]] {
            for room in [[2560.0, 1400.0], [960.0, 1000.0], [333.0, 77.0], [3.0, 400.0], [0.2, 0.2]] {
                let (drawn, shown) = super::frame_sizes(video, room);
                assert!(super::same_shape(drawn.map(|v| v as usize), video), "{video:?} in {room:?}: {drawn:?}");
                assert!(super::same_shape(shown.map(|v| v as usize), video), "{video:?} in {room:?}: {shown:?}");
            }
        }
        // A square video turned keeps its shape: nothing to wait for.
        assert!(super::same_shape([500, 500], [800, 800]));
    }

    /// A video turned a quarter (#168): fitted to the window turned, its frames asked as the file
    /// has them, that is with the sides the other way round.
    #[test]
    fn turned_on_the_screen() {
        use crate::transform::{Op, Turn};
        let (quarter, half) = (Turn::default().then(Op::Cw), Turn::default().then(Op::Cw).then(Op::Cw));
        assert_eq!(super::turned([1280, 720], quarter), [720, 1280]);
        assert_eq!(super::turned([1280, 720], half), [1280, 720]);
        assert_eq!(super::turned([1280, 720], Turn::default()), [1280, 720]);
        // The sizes of the viewer: a 1280x720 video in a 1175x661 room, turned a quarter.
        let (drawn, shown) = super::frame_sizes(super::turned([1280, 720], quarter), [1175.0, 661.0]);
        assert_eq!((shown, super::turned(drawn, quarter)), ([372, 661], [661, 372]));
        assert!(super::same_shape([661, 372], [1280, 720]), "the frame asked has the file's shape");
    }

    /// DC9 (audit 27/11, "M during the frame back"): while , fills the frames back the sound is
    /// off, and put back as it was at the end. M meanwhile changed the choice and the player, and
    /// the end put the player back as before: the icon said one thing, the sound did the other.
    /// A clip with sound made with ffmpeg; quiet throughout (volume 0, paused). Skipped without
    /// libmpv, ffmpeg or a sound output (mpv leaves the sound track off).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn dc9_m_during_the_frames_back_is_kept() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264", "libopus"]) {
            crate::test_skip::skip(&why);
            return;
        }
        if !crate::mpv::tests::sound_output() {
            crate::test_skip::skip("no sound output");
            return;
        }
        if own_folder("video::tests::dc9_m_during_the_frames_back_is_kept") {
            return;
        }
        let dir = folder("dc9-mute", &[]);
        let made = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=4:s=160x120:r=10", "-f", "lavfi", "-i", "sine=d=4", "-c:v", "libx264", "-c:a", "libopus"])
            .arg(dir.join("clip.mkv"))
            .status()
            .is_ok_and(|s| s.success());
        assert!(made, "ffmpeg made no video");
        let mut h = Harness::new(&dir);
        (h.app.settings.video_mute, h.app.settings.video_volume) = (true, 0);
        let path = h.app.files()[0].path.clone();
        h.app.viewing = Some(0);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| p.has_audio()), "the video open, with its sound");
        let p = h.app.player_of(&path).unwrap();
        p.pause();
        p.seek(2.0, true);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| p.paused() && !p.seeking() && (p.position() - 2.0).abs() < 0.05), "paused at 2 s");
        let filling = |a: &crate::App| matches!(&a.video, Some(super::Playing { back, .. }) if back.busy());
        h.app.video_frame_step(false);
        assert!(filling(&h.app), "the frames back being kept");
        h.app.toggle_mute();
        assert!(!h.app.settings.video_mute, "M turned the sound on");
        h.until_within(PLAYER_SECS, |a| !filling(a), "the frames back kept");
        let muted = h.app.player_of(&path).unwrap().muted();
        assert_eq!(muted, h.app.settings.video_mute, "the player's sound as the icon says");
    }

    /// Shift+Tab goes back through the bars of a video as Tab goes through them (`window_keys`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn shift_tab_goes_back_through_the_bars() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if own_folder("video::tests::shift_tab_goes_back_through_the_bars") {
            return;
        }
        let dir = folder("tab-video", &["z.png"]);
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("clip.mp4")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.settings.video_mute = true;
        let path = h.app.files()[0].path.clone();
        h.app.activate(0);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| p.position() > 0.0), "the video playing");
        h.key(eframe::egui::Key::Space);
        h.frame(Vec::new());
        crate::window_keys::both_ways(&mut h, "viewer, a video", 5);
        crate::window_keys::file_named(&mut h, "clip.mp4");
    }

    /// RF: a video turned in the viewer and saved over itself (Ctrl+S): frame by frame until the
    /// video opened again is drawn, it is never drawn as before its turn (wide). Skipped without
    /// libmpv or ffmpeg, which writes the turn.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn saved_video_never_shows_the_turn_undone() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, enter, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&[]) {
            crate::test_skip::skip(&why);
            return;
        }
        if own_folder("video::tests::saved_video_never_shows_the_turn_undone") {
            return;
        }
        let dir = folder("rf-video", &[]);
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("clip.mp4")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.settings.video_mute = true;
        h.keep_painted = true;
        let path = h.app.files()[0].path.clone();
        h.app.viewing = Some(0);
        // 800 × 534: wide.
        let wide = |h: &Harness| h.large_pictures().iter().map(|d| d.1).collect::<Vec<_>>();
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some(), "the video open");
        let start = std::time::Instant::now();
        while wide(&h) != [true] {
            assert!(start.elapsed().as_secs() < PLAYER_SECS, "the video not drawn: {:?}", h.large_pictures());
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert_eq!(wide(&h), [false], "the video not drawn turned");
        h.app.act = Some(crate::actions::Act::Save);
        h.until(|app| app.save_ready.is_some(), "the confirmation of Save");
        if h.app.loader.as_ref().unwrap().deletion(&path, h.app.settings.local_permanent, h.app.settings.remote_delete, crate::recycle_bin::Check::Keep) == crate::source::Deletion::Permanent {
            h.key(egui::Key::Tab);
        }
        h.key(enter());
        let (start, mut empty, mut after) = (std::time::Instant::now(), 0, None);
        while after.is_none_or(|n| n < 20) {
            h.frame(Vec::new());
            let drawn = wide(&h);
            assert!(!drawn.contains(&true), "the video drawn as before its turn");
            empty += usize::from(drawn.is_empty());
            if after.is_none() && h.app.saving.is_empty() && h.app.turn.is_none() && h.app.player_of(&path).is_some() && drawn == [false] {
                after = Some(0);
            }
            after = after.map(|n| n + 1);
            assert!(start.elapsed().as_secs() < PLAYER_SECS, "the video saved not drawn again");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        println!("{empty} frames without a picture");
    }

    /// C9-25 (code check of 9/12, C6): Ctrl + C after , (a frame kept shown) waited on the window's
    /// thread until the player was back at that frame, up to 3 s (about a second on a 4K video).
    /// Now Ctrl + C comes back at once, the player still going there, and the frame copied is the
    /// one shown, taken once the player has arrived. A 720p clip made with ffmpeg, one keyframe
    /// only, so that going back to a frame decodes many before it. Skipped without libmpv or ffmpeg.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn c925_ctrl_c_after_a_frame_back_does_not_wait() {
        use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&["libx264"]) {
            crate::test_skip::skip(&why);
            return;
        }
        if own_folder("video::tests::c925_ctrl_c_after_a_frame_back_does_not_wait") {
            return;
        }
        let dir = folder("c925-copy-frame-back", &[]);
        let made = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=d=4:s=1280x720:r=30", "-c:v", "libx264", "-preset", "ultrafast", "-g", "300", "-pix_fmt", "yuv420p"])
            .arg(dir.join("clip.mp4"))
            .status()
            .is_ok_and(|s| s.success());
        assert!(made, "ffmpeg made no video");
        let mut h = Harness::new(&dir);
        h.app.settings.video_mute = true;
        let path = h.app.files()[0].path.clone();
        h.app.viewing = Some(0);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some(), "the video open");
        let p = h.app.player_of(&path).unwrap();
        p.pause();
        p.seek(3.0, true);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| p.paused() && !p.seeking() && (p.position() - 3.0).abs() < 0.05), "paused at 3 s");
        let shown = |a: &crate::App| match &a.video {
            Some(super::Playing { back, .. }) if !back.busy() => back.shown_at(),
            _ => None,
        };
        h.app.video_frame_step(false);
        h.until_within(PLAYER_SECS, |a| shown(a).is_some(), "the frames back kept");
        let at = shown(&h.app).unwrap();
        let ctx = h.ctx.clone();
        let start = std::time::Instant::now();
        h.app.copy_image(&ctx);
        let took = start.elapsed();
        let p = h.app.player_of(&path).unwrap();
        let (pos, seeking) = (p.position(), p.seeking());
        println!("Ctrl + C after , at {at:.3} s: back in {took:?}, the player at {pos:.3} s, seeking {seeking}");
        assert!(seeking || (pos - at).abs() > 0.001, "the window waited {took:?} for the player to go back to {at:.3} s");
        let copied = |h: &mut Harness, at: f64| {
            let copied = h.app.i18n.t("status-frame-copied");
            h.until_within(PLAYER_SECS, |a| a.status.status_note.as_deref() == Some(copied.as_str()), "the frame copied");
            // The frame of the player now, at the frame shown, as the copy prepares it (opaque).
            let p = h.app.player_of(&path).unwrap();
            assert!(!p.seeking() && (p.position() - at).abs() <= 0.001, "the player not at {at:.3} s: {:.3} s", p.position());
            let (tx, rx) = std::sync::mpsc::channel();
            p.grab(move |i| _ = tx.send(i));
            let frame = rx.recv_timeout(std::time::Duration::from_secs(PLAYER_SECS)).expect("the frame of the player");
            let opaque = image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(frame).into_rgb8());
            let print = crate::copy_image::fingerprint_rgba(&crate::copy_image::prepared(opaque, crate::transform::Turn::default()));
            assert_eq!(h.app.copy_image.own, Some(print), "the frame copied is not the one shown");
        };
        copied(&mut h, at);
        // Audit N10.1: , and Ctrl + C at once, the frames back still being made, the picture still
        // where it was: the frame copied was one of those on the way, up to a second before.
        h.app.status.status_note = None;
        h.app.video_frame_step(false);
        assert!(matches!(&h.app.video, Some(super::Playing { back, .. }) if back.busy()), "no frames being made");
        h.app.copy_image(&ctx);
        copied(&mut h, at);
    }
}
