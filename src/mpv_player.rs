//! The player of the viewer and the slideshow: an mpv core whose frames a thread of its own
//! draws at the size the window asks, with sound, and what it says when a video cannot be
//! played. Split from `mpv.rs` on 2026-11-22.

use std::ffi::c_int;
use std::mem::ManuallyDrop;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::egui::ColorImage;
use image::RgbaImage;

use std::path::PathBuf;

pub use crate::mpv_start::Chapter;
use crate::mpv_start::{read_chapters, start_tracks, video_track};
use crate::mpv_tracks::Choice;
use crate::subtitle_files::Beside;
use crate::video_tracks::Track;
use crate::mpv::{END_FILE_REASON_ERROR, EVENT_END_FILE, EVENT_FILE_LOADED, EVENT_SHUTDOWN, FORMAT_DOUBLE, FORMAT_FLAG, FORMAT_INT64, Input, Mpv};

#[derive(Default)]
struct State {
    /// mpv has a new frame, or the size changed.
    dirty: bool,
    size: [u32; 2],
    frame: Option<ColorImage>,
    quit: bool,
    /// mpv ended the file before it was loaded: it cannot play it (#209).
    failed: bool,
    /// mpv loaded the file (`wait_loaded`): from then on mpv idle means it dropped it.
    loaded: bool,
    /// The file had a video track when loaded, not a cover image (`video_track`).
    video_track: bool,
    /// The file's chapters, read once it is loaded (#374).
    chapters: Arc<Vec<Chapter>>,
    /// The file's tracks, with the subtitle files beside it, read once it is loaded (#193).
    tracks: Arc<Vec<Track>>,
    /// The tracks are chosen and in `tracks` (`draw_loop`): subtitle files copied from then on are
    /// added at once, before into `waiting` (audit 6/12 V.2: added while the tracks were being
    /// chosen, they were written over).
    tracks_ready: bool,
    /// Subtitle files copied from a phone or a server, given before the tracks were chosen: added
    /// with them (`Player::add_subtitles`).
    waiting: Vec<(PathBuf, Beside)>,
    /// The subtitle files added to mpv as tracks, beside the video and copied: their names in the
    /// menu, and a file copied again not added twice.
    beside: Vec<(PathBuf, Beside)>,
    /// The temporary copies of those files, removed once the player is closed.
    copies: Vec<PathBuf>,
    /// Seconds of the file played with no picture yet, and the position last seen, with sound
    /// or not (`Player::sound_without_picture`, audit 27/11 V.2a).
    heard: (f64, Option<(bool, f64)>),
    /// Who asked for the frame shown at the video's own size (`Player::grab`).
    grab: Option<Grab>,
    /// The frames drawn are kept with their time, for the frames back (`video_back`).
    record: Option<Vec<(f64, ColorImage)>>,
    /// A frame is being drawn: taken from `dirty`, not yet given (`Player::idle`).
    in_draw: bool,
    /// Frames drawn, frames drawn over before the window took them, time spent drawing, the
    /// longest draw (#17, written in the log when the video closes).
    drawn: u64,
    lost: u64,
    drawing: Duration,
    longest: Duration,
}

/// Called with the frame at the video's own size, from the player's thread.
type Grab = Box<dyn FnOnce(RgbaImage) + Send>;

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    cv: Condvar,
    /// The player's thread stops here with the tracks read, not yet chosen, until the test lets
    /// it go: a copy of subtitles that comes just then (audit 6/12 V.2).
    #[cfg(test)]
    hold: Option<Hold>,
    /// A test's player with no sound output (`ao=null`, as the tests that open mpv themselves):
    /// on a computer without one (a virtual machine) a file with sound was dropped (`Player::open_silent`).
    #[cfg(test)]
    silent: bool,
}

/// Where a test holds the player's thread (`Shared::hold`): it says it is `at` the place, then
/// waits for `go` (or for the test to end).
#[cfg(test)]
struct Hold {
    at: std::sync::mpsc::Sender<()>,
    go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl Shared {
    fn change(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap());
        self.cv.notify_all();
    }
}

/// Why a video cannot be played (`Player::error`, #209).
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// mpv does not recognise the file: not a video, or damaged at its start.
    NotVideo,
    /// It opens, but it reached its end without a frame decoded.
    NoPicture,
    /// The phone or the server failed to give the bytes: their error (`id\u{1}detail`).
    Read(String),
    /// mpv loaded the file, then dropped it: with no sound output that opens, a file with sound
    /// only goes so (mpv's `AO_INIT_FAILED`, #327).
    NoSound,
    /// mpv loaded the file, then dropped it, with a video track: its picture is in a format this
    /// libmpv has no decoder for, with or without sound (audit 27/11 V.2).
    NoDecoder,
}

impl Failure {
    /// As `I18n::cannot_load` says it: a Fluent id with no detail (`id\u{1}`), or the phone's or
    /// the server's own error, already so (moved from `video.rs`).
    pub(crate) fn said(&self) -> String {
        match self {
            Failure::NotVideo => "video-not-video\u{1}".into(),
            Failure::NoPicture => "video-no-frame\u{1}".into(),
            Failure::Read(e) => e.clone(),
            Failure::NoSound => "video-no-sound\u{1}".into(),
            Failure::NoDecoder => "video-no-decoder\u{1}".into(),
        }
    }
}

/// What a video that reached its end showed: a video track (`video`), that track a cover image
/// (`cover`), a frame that reached the screen (`shown`, mpv's `vo-configured`).
struct Picture {
    video: bool,
    cover: bool,
    shown: bool,
}

/// `Player::error` from what is known: mpv ended the file before loading it (`failed`); the
/// stream's last read failed (`read`); at the end, what it `showed`. A read error says why;
/// a file that ends before loading was not recognised; a video track, not a cover, that reached
/// its end without a frame had none that decodes. Sound alone is no error.
fn judge(failed: bool, read: Option<String>, showed: Option<Picture>) -> Option<Failure> {
    match (failed, read, showed) {
        (true, Some(e), _) => Some(Failure::Read(e)),
        (true, None, _) => Some(Failure::NotVideo),
        (false, Some(e), Some(_)) => Some(Failure::Read(e)),
        (false, None, Some(p)) if p.video && !p.cover && !p.shown => Some(Failure::NoPicture),
        _ => None,
    }
}

/// Where a video was (`Player::place`), for it to start there again (#211).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub time: f64,
    pub paused: bool,
    pub at_end: bool,
}

/// How a video opens at `at`: mpv's `pause` option, and the seek given as its tracks are turned
/// on (`start_tracks`), before any frame is decoded, so that the first frame shown is already that
/// one. mpv's own `start` is lost on a file opened with no track (#173): it opened at 0:00.
/// At the end: to the end, playing, so that mpv ends there at once with the last frame kept, as
/// after playing it (paused there it was one frame before, not at its end).
fn start_options(at: Option<Place>) -> (Vec<(&'static str, String)>, Option<[String; 3]>) {
    let Some(at) = at else { return (Vec::new(), None) };
    let (seek, paused) = if at.at_end { (["seek".into(), "100".into(), "absolute-percent+exact".into()], false) } else { (["seek".into(), format!("{:.3}", at.time.max(0.0)), "absolute+exact".into()], at.paused) };
    (vec![("pause", if paused { "yes" } else { "no" }.to_string())], Some(seek))
}

/// At most this many frames kept by `Player::record` (3 s at 60 per second, a few MB each at the
/// window's size); a filling takes 1 s (`video_back::WINDOW`).
const RECORDED: usize = 180;
/// And at most this much memory, while a filling goes on.
const RECORD_BYTES: usize = 512 << 20;
/// Seconds of a file played with no picture before it is said that none decodes
/// (`Player::sound_without_picture`): a picture that decodes is there before the sound starts.
const PICTURELESS: f64 = 3.0;

/// A video playing (with sound), its frames drawn by a thread of its own at the size the
/// window asks (`set_size`).
pub struct Player {
    /// Taken out by `Drop`: the thread that closes the player has the last one (audit N08.d1).
    pub(crate) mpv: ManuallyDrop<Arc<Mpv>>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// What the player keeps of the video already played, in memory: a frame back (`,`) and a seek
/// back from there need no new read from a phone or a server, where mpv would read the stretch
/// again and a frame back only paused (Piero, 23/11/2026). mpv keeps its cache only for network
/// streams unless asked; 150 MB is a few minutes of a phone's video.
const BACK_CACHE: [(&str, &str); 3] = [("cache", "yes"), ("demuxer-seekable-cache", "yes"), ("demuxer-max-back-bytes", "150MiB")];

/// A subtitle line under way when another track is chosen, or V turns them on again, shows at once
/// (SB, #193): at a change of track mpv reads the file again from only 10 s before, so a line begun
/// earlier came only with the next one. With the index of an MKV or a WebM, which has the lines'
/// durations, it finds those under way up to 120 s back; nothing more is read when the video
/// opens, and a phone or a server reads no more than before (`demuxer-mkv-subtitle-preroll-secs`
/// would). MP4 has no such gap.
const LINES_UNDER_WAY: (&str, &str) = ("demuxer-mkv-subtitle-preroll-secs-index", "120");

/// On Linux mpv 0.41's own list for `auto-copy-safe` without its first, `vulkan-copy` (its log,
/// 29/11/2026): H.264 and HEVC videos started Vulkan at every open, for nothing on an NVIDIA card
/// (then `nvdec-copy`), and two players starting it at once could crash the system's Vulkan
/// loader (#373).
const WITHOUT_VULKAN: &str = "nvdec-copy,vaapi-copy,vdpau-copy";

/// The decoders an mpv of client API `api` may use, copied back to memory: on Linux the list
/// without Vulkan from API 2.2 (mpv 0.37, Ubuntu 24.04: it takes the list); before, mpv's own
/// `auto-copy-safe`, which has no Vulkan there: mpv 0.34 (API 1.109) takes a list without a word
/// and then tries no decoder, 0.35 (API 2.0) says "Unsupported hwdec" (containers, 29/11/2026).
/// Windows keeps mpv's list: `d3d11va-copy` first.
pub(crate) fn hwdec_for(api: (u32, u32)) -> &'static str {
    if cfg!(target_os = "linux") && api >= (2, 2) { WITHOUT_VULKAN } else { "auto-copy-safe" }
}

/// `hwdec_for` the libmpv loaded.
pub(crate) fn hwdec() -> &'static str {
    crate::mpv_load::api().map_or("auto-copy-safe", |a| hwdec_for(a.version))
}

impl Player {
    /// `repaint` is called at every new frame, from the player's thread. `volume` (0-100) and
    /// `mute` are set before the first frame plays.
    pub fn open(input: Input, volume: u32, mute: bool, repaint: impl Fn() + Send + 'static) -> Result<Player, String> {
        Player::open_at(input, volume, mute, None, repaint)
    }

    /// As `open`, from `at` (the place of the video before Save, #211).
    pub fn open_at(input: Input, volume: u32, mute: bool, at: Option<Place>, repaint: impl Fn() + Send + 'static) -> Result<Player, String> {
        Player::open_with(input, volume, mute, at, Choice::default(), repaint)
    }

    /// As `open_at`, its tracks chosen from `choice` (#193).
    pub fn open_with(input: Input, volume: u32, mute: bool, at: Option<Place>, choice: Choice, repaint: impl Fn() + Send + 'static) -> Result<Player, String> {
        Player::open_in(Arc::new(Shared::default()), input, volume, mute, at, choice, repaint)
    }

    /// As `open`, without a sound output (`Shared::silent`).
    #[cfg(test)]
    pub(crate) fn open_silent(input: Input) -> Result<Player, String> {
        let shared = Shared { silent: true, ..Default::default() };
        Player::open_in(Arc::new(shared), input, 0, true, None, Choice::default(), || {})
    }

    /// As `open_with`, with the state shared with its thread given (a test's hold, `Shared::hold`).
    fn open_in(shared: Arc<Shared>, input: Input, volume: u32, mute: bool, at: Option<Place>, choice: Choice, repaint: impl Fn() + Send + 'static) -> Result<Player, String> {
        let s = shared.clone();
        // keep-open: at the end the last frame stays, as in a player.
        // audio-client-name: the name in the system's volume control.
        // sub-auto: no subtitle files from beside the video by mpv's own rule; a DJI drone's .SRT
        // (telemetry of every frame) covered half of the picture (2026-10-27). Those that are
        // subtitles are added by name (`mpv_tracks::add_beside`, #193).
        let volume = volume.min(100).to_string();
        let mute = if mute { "yes" } else { "no" };
        let (start, seek) = start_options(at);
        // track-auto-selection=no: no track until the rotation is set (`start_tracks`, #173).
        let mut options = vec![("hwdec", hwdec()), ("track-auto-selection", "no"), ("keep-open", "yes"), ("audio-client-name", "EyeCanSee"), ("sub-auto", "no"), ("volume", volume.as_str()), ("mute", mute)];
        options.extend(BACK_CACHE);
        options.push(LINES_UNDER_WAY);
        options.extend(start.iter().map(|(k, v)| (*k, v.as_str())));
        #[cfg(test)]
        if shared.silent {
            options.push(("ao", "null"));
        }
        let mut mpv = Mpv::new(&options, move || s.change(|st| st.dirty = true))?;
        mpv.load(input)?;
        let mpv = Arc::new(mpv);
        let (m, s) = (mpv.clone(), shared.clone());
        let thread = crate::logging::spawn_named("mpv-draw", move || draw_loop(&m, &s, seek, &choice, repaint));
        Ok(Player { mpv: ManuallyDrop::new(mpv), shared, thread: Some(thread) })
    }

    /// Where the video is: its time, paused or not, at its end or not (#211).
    pub fn place(&self) -> Place {
        Place { time: self.position(), paused: self.paused(), at_end: self.ended() }
    }

    /// The frame drawn since the last call, if any.
    pub fn frame(&self) -> Option<ColorImage> {
        self.shared.state.lock().unwrap().frame.take()
    }

    /// From now on (`on`) every frame drawn is kept with its time; off, the frames kept are given
    /// back (`video_back`, #165).
    pub fn record(&self, on: bool) -> Vec<(f64, ColorImage)> {
        let mut st = self.shared.state.lock().unwrap();
        if on {
            st.record = Some(Vec::new());
            Vec::new()
        } else {
            st.record.take().unwrap_or_default()
        }
    }

    /// Nothing being drawn and nothing waiting to be: the last frame of the player is drawn.
    pub fn idle(&self) -> bool {
        let st = self.shared.state.lock().unwrap();
        !st.dirty && !st.in_draw
    }

    /// The frame drawn again (a new `record` keeps it).
    pub fn redraw(&self) {
        self.shared.change(|st| st.dirty = true);
    }

    /// A seek is under way.
    pub fn seeking(&self) -> bool {
        self.mpv.property::<c_int>("seeking", FORMAT_FLAG).unwrap_or(0) != 0
    }

    pub fn muted(&self) -> bool {
        self.mpv.property::<c_int>("mute", FORMAT_FLAG).unwrap_or(0) != 0
    }

    /// Play, not toggle: after a seek, `ended` can still read the old end.
    pub fn play(&self) {
        let _ = self.mpv.command(&["set", "pause", "no"]);
    }

    /// The time of the last frame `record` has kept, if any.
    pub fn recorded(&self) -> Option<f64> {
        self.shared.state.lock().unwrap().record.as_ref().and_then(|k| k.last()).map(|(at, _)| *at)
    }

    /// Pixels the frames are drawn at: the video fitted to the window.
    pub fn set_size(&self, size: [u32; 2]) {
        if self.shared.state.lock().unwrap().size != size {
            self.shared.change(|st| (st.size, st.dirty) = (size, true));
        }
    }

    pub fn video_size(&self) -> Option<[u32; 2]> {
        self.mpv.size()
    }

    pub fn position(&self) -> f64 {
        self.mpv.property("time-pos", FORMAT_DOUBLE).unwrap_or(0.0)
    }

    /// The length in seconds; 0 while not known, and for a length said infinite: an MKV's
    /// Duration is a float, which mpv gives as it is (audit 6/12 V.1).
    pub fn duration(&self) -> f64 {
        self.mpv.property("duration", FORMAT_DOUBLE).filter(|d: &f64| d.is_finite()).unwrap_or(0.0)
    }

    /// The file's tracks, with the subtitle files beside it (#193): none until it is loaded.
    pub fn tracks(&self) -> Arc<Vec<Track>> {
        self.shared.state.lock().unwrap().tracks.clone()
    }

    /// Subtitle files beside the video on a phone or a server, copied to this computer after it
    /// opened (#193): added as tracks, at once or once the tracks are chosen, and turned on as at
    /// opening (`choice`) when none is on; a file already added, not again. The copies go when the
    /// player closes.
    pub fn add_subtitles(&self, mut files: Vec<(PathBuf, Beside)>, choice: &Choice) {
        {
            let mut st = self.shared.state.lock().unwrap();
            st.copies.extend(files.iter().map(|(p, _)| p.clone()));
            // The same file copied again (the video opened again before the first copy came,
            // audit 6/12 V.3): added once, the copy left to go with the others.
            let st = &mut *st;
            files.retain(|(_, b)| !st.beside.iter().chain(&st.waiting).any(|(_, had)| had.name == b.name));
            if files.is_empty() {
                return;
            }
            if !st.tracks_ready {
                st.waiting.extend(files);
                return;
            }
        }
        let tracks = add_late(&self.mpv, &self.shared, files, choice);
        self.shared.change(|st| st.tracks = Arc::new(tracks));
    }

    /// The file's chapters (#374): none until it is loaded.
    pub fn chapters(&self) -> Arc<Vec<Chapter>> {
        self.shared.state.lock().unwrap().chapters.clone()
    }

    pub fn paused(&self) -> bool {
        self.mpv.property::<c_int>("pause", FORMAT_FLAG).unwrap_or(0) != 0
    }

    /// Why the video cannot be played, once mpv has decided it cannot (#209): from mpv's own
    /// state, never a timer, so a slow phone or server only keeps the spinner longer.
    pub fn error(&self) -> Option<Failure> {
        if self.dropped() {
            // A video track there when the file was loaded: its picture did not decode.
            return Some(if self.shared.state.lock().unwrap().video_track { Failure::NoDecoder } else { Failure::NoSound });
        }
        if self.sound_without_picture() {
            return Some(Failure::NoPicture);
        }
        let read = self.mpv.stream.as_ref().and_then(|s| s.last_error());
        let failed = self.shared.state.lock().unwrap().failed;
        let ended = !failed && self.ended();
        let flag = |p: &str| self.mpv.property::<c_int>(p, FORMAT_FLAG).map(|f| f != 0);
        let picture = ended.then(|| {
            let video = self.mpv.property::<i64>("current-tracks/video/id", FORMAT_INT64).is_some();
            Picture { video, cover: flag("current-tracks/video/image") == Some(true), shown: flag("vo-configured") == Some(true) }
        });
        judge(failed, read, picture)
    }

    /// The file plays on and no picture comes (audit 27/11 V.2a): a video track, not a cover, whose
    /// frames all fail to decode, mpv plays the sound on under the spinner to the end of the file.
    /// Without sound (none in the file, or no sound output: NOAO, Windows 11 9/12) its time stays at the
    /// start while mpv runs through those frames as fast as it reads them: to the end, all of the
    /// file read, before anything was said. Said once PICTURELESS seconds of the file have played
    /// so (without sound, read for the decoder: `reader_pts`), pauses and, with sound, jumps left
    /// out (never a clock: a slow phone holds the sound too), and paused then, the message on its
    /// own. Without sound a step of any size counts, a block read at once: a good video has its
    /// first frame before its decoder reads on (16/12, measured with libmpv 0.41).
    fn sound_without_picture(&self) -> bool {
        let flag = |p: &str| self.mpv.property::<c_int>(p, FORMAT_FLAG) == Some(1);
        let id = |p: &str| self.mpv.property::<i64>(p, FORMAT_INT64).is_some();
        if flag("vo-configured") || !id("current-tracks/video/id") || flag("current-tracks/video/image") {
            return false;
        }
        let sound = id("current-tracks/audio/id");
        let playing = !flag("pause") && !flag("seeking") && !flag("paused-for-cache");
        let at = if sound { self.mpv.property::<f64>("time-pos", FORMAT_DOUBLE) } else { self.reader_pts() };
        let at = at.filter(|_| playing).map(|t| (sound, t));
        let mut st = self.shared.state.lock().unwrap();
        let before = st.heard.0;
        if let (Some((sound_was, was)), Some((_, now))) = (st.heard.1, at) && sound_was == sound && now >= was && (now - was < 1.0 || !sound) {
            st.heard.0 += now - was;
        }
        st.heard.1 = at;
        if before < PICTURELESS && st.heard.0 >= PICTURELESS {
            log!("video: {PICTURELESS} s of the file and no picture, paused (sound {sound})");
            let _ = self.mpv.command_async(&["set", "pause", "yes"]);
        }
        st.heard.0 >= PICTURELESS
    }

    /// How far into the file mpv has read for its decoders: `reader-pts` of `demuxer-cache-state`,
    /// which mpv gives only whole (a sub-property of it is not there).
    pub(crate) fn reader_pts(&self) -> Option<f64> {
        let state = self.mpv.string("demuxer-cache-state")?;
        serde_json::from_str::<serde_json::Value>(&state).ok()?.get("reader-pts")?.as_f64()
    }

    /// mpv loaded the file and then let it go (idle): with no sound output a file with sound only
    /// goes so (mpv's `AO_INIT_FAILED`, 24/11/2026), said as `Failure::NoSound` (#327). A file
    /// played to its end stays loaded (keep-open), so this is not the end of a file.
    pub(crate) fn dropped(&self) -> bool {
        self.shared.state.lock().unwrap().loaded && self.mpv.string("idle-active").as_deref() == Some("yes")
    }

    /// The phone or the server gives no data for a while (`mpv_stream::STALL`) while mpv waits
    /// for some (#209); a file on this computer never.
    pub fn stalled(&self) -> bool {
        self.mpv.stream.as_ref().is_some_and(|s| s.stalled())
    }

    /// The tracks are chosen (`open_tracks`): never for a file mpv did not load.
    pub(crate) fn tracks_ready(&self) -> bool {
        self.shared.state.lock().unwrap().tracks_ready
    }

    /// The file has no picture, only sound, whatever its name (an MP4 of a recorder): known once
    /// its tracks are read, not while it opens (#446).
    pub(crate) fn sound_only(&self) -> bool {
        self.tracks_ready() && !self.tracks().iter().any(|t| t.is(crate::video_tracks::Kind::Video))
    }

    /// Played to the end (the last frame stays, see keep-open). Not before its tracks are chosen:
    /// until then mpv has nothing to play and says it is at its end, and the slideshow could take
    /// a video just opened for over (MV1, 16/12).
    pub fn ended(&self) -> bool {
        self.tracks_ready() && self.mpv.property::<c_int>("eof-reached", FORMAT_FLAG).unwrap_or(0) != 0
    }

    /// How the playback went, in the log when the video closes (#17): frames drawn and lost on
    /// our side, mpv's own counts, the decoding.
    fn log_stats(mpv: &Mpv, shared: &Shared) {
        let st = shared.state.lock().unwrap();
        let (drawn, lost, drawing, longest) = (st.drawn, st.lost, st.drawing, st.longest);
        drop(st);
        let int = |p: &str| mpv.property::<i64>(p, FORMAT_INT64).unwrap_or(-1);
        let text = |p: &str| mpv.string(p).unwrap_or_default();
        log!(
            "video stats: {drawn} frames drawn up to {:.1} s, {lost} drawn over before shown, a draw {:.1} ms on average with its wait (longest {:.1}), mpv dropped {} (decoder {}), delayed {}, {}x{} {} at {} fps, hwdec {}",
            mpv.property::<f64>("time-pos", FORMAT_DOUBLE).unwrap_or(0.0),
            drawing.as_secs_f64() * 1000.0 / drawn.max(1) as f64,
            longest.as_secs_f64() * 1000.0,
            int("frame-drop-count"),
            int("decoder-frame-drop-count"),
            int("vo-delayed-frame-count"),
            int("width"),
            int("height"),
            text("video-codec"),
            text("container-fps"),
            text("hwdec-current"),
        );
    }

    pub fn pause(&self) {
        let _ = self.mpv.command(&["set", "pause", "yes"]);
    }

    /// The frame shown, at the video's own size (aspect ratio and the file's rotation applied, a
    /// turn not saved yet not: `video_frame::convert_frame` gives it), to
    /// `done` from the player's thread (#16). The software renderer draws it again from the frame
    /// it keeps; `done` is dropped without a call if there is no picture (an audio file).
    pub fn grab(&self, done: impl FnOnce(RgbaImage) + Send + 'static) {
        self.shared.change(|st| st.grab = Some(Box::new(done)));
    }

    /// As `grab`, without the subtitles shown (Save frame, #193): hidden for the frame, shown
    /// again once it is drawn.
    pub fn grab_without_subtitles(&self, done: impl FnOnce(RgbaImage) + Send + 'static) {
        // Hidden from this thread, waited for; shown again from the player's without waiting: a
        // command that waits there could wait on the drawing itself.
        let _ = self.mpv.command(&["set", "sub-visibility", "no"]);
        let mpv = Arc::clone(&self.mpv);
        self.grab(move |image| {
            let _ = mpv.command_async(&["set", "sub-visibility", "yes"]);
            done(image);
        });
    }

    /// Play or pause; at the end, play from the start.
    pub fn toggle(&self) {
        if self.ended() {
            let _ = self.mpv.command(&["seek", "0", "absolute"]);
            let _ = self.mpv.command(&["set", "pause", "no"]);
        } else {
            let _ = self.mpv.command(&["cycle", "pause"]);
        }
    }

    /// One frame forward or back, paused there (mpv's frame-step and frame-back-step, #165).
    pub fn frame_step(&self, forward: bool) {
        log!("video: one frame {} from {:.3} s", if forward { "forward" } else { "back" }, self.position());
        let _ = self.mpv.command(&[if forward { "frame-step" } else { "frame-back-step" }]);
    }

    /// To `seconds` from the start; `exact` false jumps to the nearest keyframe (fast, while dragging).
    pub fn seek(&self, seconds: f64, exact: bool) {
        let how = if exact { "absolute+exact" } else { "absolute+keyframes" };
        let _ = self.mpv.command(&["seek", &format!("{seconds:.3}"), how]);
    }

    /// The file is loaded and plays a sound track; false while loading and for a video without sound.
    pub fn has_audio(&self) -> bool {
        self.mpv.property::<i64>("current-tracks/audio/id", FORMAT_INT64).is_some()
    }

    /// 0-100, as the volume slider.
    pub fn set_volume(&self, volume: u32) {
        let _ = self.mpv.command(&["set", "volume", &volume.min(100).to_string()]);
    }

    pub fn set_mute(&self, mute: bool) {
        let _ = self.mpv.command(&["set", "mute", if mute { "yes" } else { "no" }]);
    }

    /// How fast it plays, 1 for normal (#374); mpv keeps the pitch of the voices.
    pub fn speed(&self) -> f64 {
        self.mpv.property("speed", FORMAT_DOUBLE).unwrap_or(1.0)
    }

    pub fn set_speed(&self, speed: f64) {
        log!("video: speed {speed}");
        let _ = self.mpv.command(&["set", "speed", &speed.to_string()]);
    }

}

/// Players being destroyed (`Drop for Player`), waited for at exit (`wait_closed`).
static CLOSING: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// Nothing here waits for mpv, which may be inside a read from a slow phone or server (#276):
/// the sound stops at once (a command mpv runs when it can), the stream lets its read go, and
/// the player's thread, the statistics and mpv's destruction (`Drop for Mpv`) are left to a
/// thread of their own. A new player may open meanwhile: the two are independent cores.
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.mpv.command_async(&["set", "pause", "yes"]);
        if let Some(stream) = &self.mpv.stream {
            stream.cancel();
        }
        self.shared.change(|st| st.quit = true);
        self.mpv.wake();
        // SAFETY: taken once, here, and not used after. Kept until the end of `Drop`, it could be the
        // last one, and mpv was destroyed on the window's thread (audit N08.d1).
        let mpv = unsafe { ManuallyDrop::take(&mut self.mpv) };
        let (shared, thread) = (self.shared.clone(), self.thread.take());
        let closing = crate::logging::spawn_named("mpv-close", move || {
            if let Some(t) = thread {
                let _ = t.join();
            }
            // A frame asked and never given holds mpv too (`grab_without_subtitles`).
            let asked = shared.state.lock().unwrap().grab.take();
            drop(asked);
            Player::log_stats(&mpv, &shared);
            drop(mpv);
            for copy in std::mem::take(&mut shared.state.lock().unwrap().copies) {
                let _ = std::fs::remove_file(copy);
            }
        });
        #[cfg(test)]
        tests::let_go(&closing);
        let mut all = CLOSING.lock().unwrap();
        all.retain(|t| !t.is_finished());
        all.push(closing);
    }
}

/// At exit: the players still being destroyed end first, `limit` at most (mpv's threads cut off
/// by the end of the process could crash it). True if all ended.
pub fn wait_closed(limit: Duration) -> bool {
    let start = Instant::now();
    let all = std::mem::take(&mut *CLOSING.lock().unwrap());
    let mut left = 0;
    for t in all {
        while !t.is_finished() && start.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(10));
        }
        if t.is_finished() {
            let _ = t.join();
        } else {
            left += 1;
        }
    }
    if left > 0 {
        log!("video: {left} players still closing at exit");
    }
    left == 0
}

/// Subtitle files copied from a phone or a server once the tracks were chosen (`files`): added to
/// mpv and to `Shared`'s `beside`, and on as at opening (`choice`) when none is; the tracks read
/// again, returned.
fn add_late(mpv: &Mpv, shared: &Shared, files: Vec<(PathBuf, Beside)>, choice: &Choice) -> Vec<Track> {
    crate::mpv_tracks::add_beside(mpv, &files);
    let all = {
        let mut st = shared.state.lock().unwrap();
        st.beside.extend(files);
        st.beside.clone()
    };
    let tracks = crate::mpv_tracks::read(mpv, &all);
    if mpv.property::<i64>("current-tracks/sub/id", FORMAT_INT64).is_none() && let Some(id) = crate::video_tracks::subtitle_at_open(&tracks, &choice.subtitles, choice.audio.as_deref(), &choice.app) {
        log!("video: subtitles {id} copied, on");
        let _ = mpv.command(&["set", "sid", &id.to_string()]);
    }
    tracks
}

/// Waits for the file to be loaded, as long as it takes: a phone copying a whole video first, a
/// slow server. There was a limit of 20 s, after which no frame was ever drawn (#209). False when
/// the viewer closed, or when mpv ended the file first: it cannot play it, said in `failed`, and
/// the window is woken to show it.
fn wait_loaded(mpv: &Mpv, shared: &Shared, repaint: &impl Fn()) -> bool {
    loop {
        if shared.state.lock().unwrap().quit {
            return false;
        }
        match mpv.next_event(0.5) {
            (EVENT_FILE_LOADED, _) => return true,
            (EVENT_END_FILE, end) => {
                let (reason, error) = end.unwrap_or_default();
                log!("video: ended before it was loaded, reason {reason}{}, mpv error {error}", if reason == END_FILE_REASON_ERROR { " (error)" } else { "" });
                shared.change(|st| st.failed = true);
                repaint();
                return false;
            }
            (EVENT_SHUTDOWN, _) => return false,
            _ => {}
        }
    }
}

/// The subtitle files beside the video, those copied from a phone or a server meanwhile too,
/// then the tracks chosen (#193), before the first frame.
fn open_tracks(mpv: &Mpv, shared: &Shared, seek: Option<[String; 3]>, choice: &Choice) {
    let beside = {
        let mut st = shared.state.lock().unwrap();
        let mut beside = choice.beside.clone();
        beside.extend(std::mem::take(&mut st.waiting));
        st.beside.clone_from(&beside);
        beside
    };
    crate::mpv_tracks::add_beside(mpv, &beside);
    let mut tracks = crate::mpv_tracks::read(mpv, &beside);
    #[cfg(test)]
    if let Some(hold) = &shared.hold {
        let _ = hold.at.send(());
        let _ = hold.go.lock().unwrap().recv();
    }
    start_tracks(mpv, seek);
    crate::mpv_tracks::set_at_open(mpv, &tracks, choice);
    // Copies that came meanwhile, added as `add_subtitles` does from now on (audit 6/12 V.2).
    loop {
        let late = {
            let mut st = shared.state.lock().unwrap();
            if st.waiting.is_empty() {
                (st.tracks, st.tracks_ready) = (Arc::new(tracks), true);
                break;
            }
            std::mem::take(&mut st.waiting)
        };
        tracks = add_late(mpv, shared, late, choice);
    }
    shared.cv.notify_all();
}

fn draw_loop(mpv: &Mpv, shared: &Shared, seek: Option<[String; 3]>, choice: &Choice, repaint: impl Fn()) {
    // The rotation is known once the file is loaded; a filter turns every frame from then on,
    // set before any track plays (`start_tracks`). `dwidth`/`dheight` follow the filter.
    if !wait_loaded(mpv, shared, &repaint) {
        return;
    }
    let video = video_track(mpv);
    let chapters = Arc::new(read_chapters(mpv));
    if !chapters.is_empty() {
        log!("video: {} chapters", chapters.len());
    }
    shared.change(|st| (st.loaded, st.video_track, st.chapters) = (true, video, chapters));
    open_tracks(mpv, shared, seek, choice);
    // The window is told what the file has: with sound only no frame wakes it.
    repaint();
    loop {
        let (size, grab) = {
            let mut st = shared.state.lock().unwrap();
            while !st.dirty && !st.quit && st.grab.is_none() {
                st = shared.cv.wait(st).unwrap();
            }
            if st.quit {
                return;
            }
            let dirty = std::mem::take(&mut st.dirty);
            st.in_draw = dirty && st.size[0] > 0 && st.size[1] > 0;
            (if dirty { st.size } else { [0, 0] }, st.grab.take())
        };
        // Called at every wake-up, as render.h asks, even when nothing is drawn.
        mpv.update();
        if let (Some(grab), Some(full)) = (grab, mpv.size()) {
            grab(mpv.draw(full, false));
        }
        if size[0] == 0 || size[1] == 0 {
            continue;
        }
        let start = Instant::now();
        let frame = mpv.draw_frame(size, true);
        let took = start.elapsed();
        let at = mpv.property::<f64>("time-pos", FORMAT_DOUBLE).unwrap_or(0.0);
        let mut st = shared.state.lock().unwrap();
        // The newest kept, the oldest let go beyond RECORDED frames or RECORD_BYTES: a screen in
        // 4K draws 33 MB frames (Fable's review, 23/11/2026).
        if let Some(kept) = st.record.as_mut() {
            kept.push((at, frame.clone()));
            let each = frame.pixels().len() * 4;
            while kept.len() > RECORDED || kept.len() * each > RECORD_BYTES {
                kept.remove(0);
            }
        }
        st.in_draw = false;
        st.lost += u64::from(st.frame.is_some());
        st.frame = Some(frame);
        st.drawn += 1;
        st.drawing += took;
        st.longest = st.longest.max(took);
        drop(st);
        repaint();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_wait::Wait;

    /// A stream whose reads wait until `release` (its `cancel` too) or `limit`: a phone or a
    /// server that stops answering, with no data and no error.
    struct Stuck {
        size: u64,
        limit: Duration,
        released: Mutex<bool>,
        cv: Condvar,
        reads: std::sync::atomic::AtomicUsize,
        /// When the last read returned.
        returned: Mutex<Option<Instant>>,
        /// What the reads give once released; none: an error.
        data: Vec<u8>,
    }

    impl Stuck {
        fn new(size: u64, limit: Duration) -> Arc<Stuck> {
            Self::giving(size, limit, Vec::new())
        }
        fn giving(size: u64, limit: Duration, data: Vec<u8>) -> Arc<Stuck> {
            Arc::new(Stuck { size, limit, released: Mutex::new(false), cv: Condvar::new(), reads: Default::default(), returned: Mutex::new(None), data })
        }
        fn release(&self) {
            *self.released.lock().unwrap() = true;
            self.cv.notify_all();
        }
    }

    impl crate::mpv::Reader for Stuck {
        fn size(&self) -> u64 {
            self.size
        }
        fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let r = self.cv.wait_timeout_while(self.released.lock().unwrap(), self.limit, |r| !*r).unwrap();
            drop(r);
            *self.returned.lock().unwrap() = Some(Instant::now());
            if self.data.is_empty() { Err("released".into()) } else { Ok(self.data[offset as usize..(offset + len) as usize].to_vec()) }
        }
        fn cancel(&self) {
            self.release();
        }
    }

    /// #209 (Piero, 22/11): a phone that gives no data for 20 s, then answers: said stalled after
    /// 20 s, not before; once data comes it is not, and the video loads.
    /// `cargo test stall_then_answer_live -- --ignored --nocapture`
    #[test]
    #[ignore = "lasts more than 20 s"]
    fn stall_then_answer_live() {
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
        let stuck = Stuck::giving(data.len() as u64, Duration::from_secs(3600), data);
        let player = Player::open(Input::Stream(stuck.clone()), 0, true, || {}).unwrap();
        let t = Instant::now();
        std::thread::sleep(Duration::from_secs(19));
        let at_19 = player.stalled();
        while !player.stalled() && t.elapsed() < Duration::from_secs(25) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let said_at = t.elapsed();
        stuck.release();
        let (r, wait) = (Instant::now(), Wait::new());
        while player.video_size().is_none() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("stalled at 19 s: {at_19}; said stalled after {said_at:?}; after the answer: size {:?} in {:?}, stalled {}, error {:?}", player.video_size(), r.elapsed(), player.stalled(), player.error());
        assert!(!at_19 && said_at >= Duration::from_secs(20) && said_at < Duration::from_secs(21));
        assert!(player.video_size().is_some() && !player.stalled() && player.error().is_none());
    }

    /// A player of the site's video held with its tracks read, not yet chosen (`Shared::hold`),
    /// and what lets it go.
    fn held(choice: &Choice) -> (Player, std::sync::mpsc::Sender<()>) {
        held_on(Input::File(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4").into()), choice)
    }

    /// `held`, on `video` (also the slideshow's video, TD27B).
    pub(crate) fn held_on(video: Input, choice: &Choice) -> (Player, std::sync::mpsc::Sender<()>) {
        let (at, held) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel();
        let shared = Shared { hold: Some(Hold { at, go: Mutex::new(wait) }), ..Default::default() };
        let p = Player::open_in(Arc::new(shared), video, 0, true, None, choice.clone(), || {}).unwrap();
        held.recv_timeout(Duration::from_secs(10)).expect("the tracks read");
        (p, go)
    }

    /// mpv at the end of `p` with nothing to play, as before the tracks are chosen (`eof-reached`).
    pub(crate) fn mpv_at_end(p: &Player) -> bool {
        p.mpv.property::<c_int>("eof-reached", FORMAT_FLAG) == Some(1)
    }

    /// The copy at `path` of the subtitle file "film.srt" beside a video on a phone.
    fn copied(path: &std::path::Path) -> Vec<(PathBuf, Beside)> {
        std::fs::write(path, "1\n00:00:00,000 --> 00:00:09,000\nCOPIED COPIED\n").unwrap();
        vec![(path.to_path_buf(), Beside { name: "film.srt".into(), lang: None, forced: false })]
    }

    /// The subtitle tracks of `p` and the one on, once its first frame is shown and one of its
    /// subtitle tracks has been on for 300 ms: mpv sets the track asked a moment after. Counted
    /// from when it is there, not from a fixed time after the first frame, which a busy machine
    /// missed (audit 8/12 V.3); none on, or not for long: the limit is waited, the test says so.
    fn subtitles_of(p: &Player) -> (Vec<Track>, Option<i64>) {
        let subs = || p.tracks().iter().filter(|t| t.is(crate::video_tracks::Kind::Sub)).cloned().collect::<Vec<_>>();
        let on = || p.video_size().is_some() && p.subtitle().is_some_and(|id| subs().iter().any(|t| t.id == id));
        let (wait, mut since) = (Wait::new(), None::<Instant>);
        while !wait.over() {
            if !on() {
                since = None;
            } else if since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(300) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        (subs(), p.subtitle())
    }

    /// Audit 6/12 V.2 (#193): subtitles copied from a phone that come while the player chooses its
    /// tracks (held there): in the menu with their name, and on as at opening. They were added
    /// at once, then the tracks read before were written over them and the subtitles set off.
    /// Skipped without libmpv (the Windows CI).
    #[test]
    fn subtitles_copied_while_the_tracks_are_chosen() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-v2-subs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("copy.tmp");
        let choice = Choice { app: "it".into(), ..Default::default() };
        let (p, go) = held(&choice);
        p.add_subtitles(copied(&copy), &choice);
        go.send(()).unwrap();
        let (subs, on) = subtitles_of(&p);
        drop(p);
        assert!(wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "a player still closing");
        assert!(!copy.exists(), "the copy removed");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(subs.len(), 1, "the copy in the menu: {subs:?}");
        assert_eq!(subs[0].file.as_deref(), Some("film.srt"));
        assert_eq!(on, Some(subs[0].id), "the copy on by itself");
    }

    /// Audit 6/12 V.3 (#193): a video of a phone opened again before the copy of its subtitles
    /// came: the copies of both openings reach the player, before its tracks are chosen and after.
    /// The file is in the menu once, not once for each copy; all the copies go when it closes.
    /// Skipped without libmpv (the Windows CI).
    #[test]
    fn subtitles_copied_twice_are_there_once() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-v3-subs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let copies = [0, 1, 2].map(|n| dir.join(format!("copy-{n}.tmp")));
        let choice = Choice { app: "it".into(), ..Default::default() };
        let (p, go) = held(&choice);
        p.add_subtitles(copied(&copies[0]), &choice);
        p.add_subtitles(copied(&copies[1]), &choice);
        go.send(()).unwrap();
        let before = subtitles_of(&p).0;
        p.add_subtitles(copied(&copies[2]), &choice);
        let (after, on) = subtitles_of(&p);
        drop(p);
        assert!(wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "a player still closing");
        let left: Vec<_> = copies.iter().filter(|c| c.exists()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(before.len(), 1, "two copies before the tracks were chosen: {before:?}");
        assert_eq!(after.len(), 1, "one more after: {after:?}");
        assert_eq!(on, Some(after[0].id));
        assert!(left.is_empty(), "copies left: {left:?}");
    }

    /// MV1 (16/12): a video just opened is not over. Between the file loaded and its tracks chosen
    /// (`start_tracks`) mpv has nothing to play and says it is at the end (`eof-reached`); `ended`
    /// said so too, for 2 to 7 ms after the opening at rest and as long as the player's thread is
    /// late on a busy computer: the slideshow could take the video for over and go on, a Motion
    /// Photo go back to its photo. Held there (`Shared::hold`), as a late thread, a file and a
    /// stream (a Motion Photo's, a phone's): not over, not at its end for Save; let go, it plays.
    /// Skipped without libmpv (the Windows CI).
    #[test]
    fn a_video_just_opened_is_not_over() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let bytes = Arc::new(std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap());
        let inputs = [("file", Input::File(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4").into())), ("stream", Input::Stream(Arc::new(crate::motion::Video(bytes))))];
        let mut seen = Vec::new();
        for (name, input) in inputs {
            let (p, go) = held_on(input, &Choice::default());
            // mpv at its end with nothing to play, as before the tracks are chosen.
            let at_end = || mpv_at_end(&p);
            let wait = Wait::new();
            while !at_end() && !wait.over() {
                std::thread::sleep(Duration::from_millis(5));
            }
            let held = (at_end(), p.ended(), p.place().at_end);
            go.send(()).unwrap();
            let wait = Wait::new();
            while p.video_size().is_none() && !wait.over() {
                std::thread::sleep(Duration::from_millis(10));
            }
            seen.push((name, held, p.video_size().is_some(), p.ended()));
            drop(p);
        }
        assert!(wait_closed(crate::test_wait::limit(60)), "a player still closing");
        println!("(source, (mpv at its end, ended, place at end) held, then playing, ended): {seen:?}");
        for (name, (mpv_end, ended, place_end), playing, ended_after) in seen {
            assert!(mpv_end, "{name}: mpv never at its end while held, the test shows nothing");
            assert!(!ended && !place_end, "{name}: over before its tracks were chosen");
            assert!(playing && !ended_after, "{name}: not playing once let go");
        }
    }

    /// #211: the options that open a video where it was: the time and pause; at the end, the end
    /// played to (the last frame kept, as after playing it); none for no place.
    #[test]
    fn opened_where_it_was() {
        let at = |time, paused, at_end| Some(Place { time, paused, at_end });
        let paused = |p: &str| vec![("pause", p.to_string())];
        let seek = |to: &str, how: &str| Some(["seek".to_string(), to.into(), how.into()]);
        assert_eq!(start_options(None), (vec![], None));
        assert_eq!(start_options(at(62.345678, true, false)), (paused("yes"), seek("62.346", "absolute+exact")));
        assert_eq!(start_options(at(4.5, false, false)), (paused("no"), seek("4.500", "absolute+exact")));
        assert_eq!(start_options(at(9.958, true, true)), (paused("no"), seek("100", "absolute-percent+exact")));
    }

    /// The test program ends as EyeCanSee does, with no player still being destroyed: one whose
    /// last test had just let a player go crashed in mpv, its libraries closed under it.
    pub(super) fn closed_at_exit() {
        unsafe extern "C" {
            fn atexit(at_exit: extern "C" fn()) -> std::ffi::c_int;
        }
        extern "C" fn closed() {
            wait_closed(crate::test_wait::limit(60));
        }
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: C's own function, given one that takes nothing and does not unwind.
        ONCE.call_once(|| assert_eq!(unsafe { atexit(closed) }, 0));
    }

    thread_local! {
        /// A player closed on this thread is still there, whole, until the thread that closes it is done.
        static CLOSING_FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A player is closing, its thread `closing` just started (`Drop for Player`).
    pub(super) fn let_go(closing: &JoinHandle<()>) {
        closed_at_exit();
        let wait = Wait::new();
        while CLOSING_FIRST.get() && !closing.is_finished() && !wait.over() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Audit N08.d1: mpv is destroyed by the thread that closes the player, never by the one that
    /// lets it go (the window's), also when that one is the slower of the two, and with a frame
    /// asked for (Save frame) and not given yet.
    #[test]
    fn the_window_never_destroys_mpv() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        CLOSING_FIRST.set(true);
        for ask in [false, true] {
            let before = crate::mpv::tests::DESTROYED.get();
            let player = Player::open_silent(Input::File(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4").into())).unwrap();
            if ask {
                player.grab_without_subtitles(|_| {});
            }
            drop(player);
            assert_eq!(crate::mpv::tests::DESTROYED.get(), before, "mpv destroyed here, a frame asked: {ask}");
        }
    }

    /// #211 with the real player: opened at a time, it is there, paused when asked, playing when
    /// not; at the end, at its end with its last frame. Skipped without libmpv (the Windows CI).
    #[test]
    fn player_opened_at_a_place() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let file = || Input::File(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4").into());
        // Each case waits for what it checks, within `Wait`'s limit (a fixed wait failed under
        // load); what was seen is said when it does not come.
        let reach = |p: &Player, what: &str, done: &dyn Fn(Place) -> bool| {
            let wait = Wait::new();
            let mut seen = p.place();
            while !done(seen) && !wait.over() {
                std::thread::sleep(Duration::from_millis(20));
                seen = p.place();
            }
            if !done(seen) {
                println!("{what}: not reached in time, seen {seen:?}, size {:?}, error {:?}", p.video_size(), p.error());
            }
            seen
        };
        let open = |at: Place| Player::open_at(file(), 0, true, Some(at), || {}).unwrap();
        let paused = reach(&open(Place { time: 4.5, paused: true, at_end: false }), "paused", &|p| p.paused && (p.time - 4.5).abs() < 0.05);
        let opened = Instant::now();
        let playing = reach(&open(Place { time: 4.5, paused: false, at_end: false }), "playing", &|p| !p.paused && p.time > 4.5);
        // It cannot have played for longer than since it was asked: later in the file, it was not
        // opened at 4.5 s. However late a busy computer looks.
        let latest = 4.5 + opened.elapsed().as_secs_f64() + 0.5;
        let end_player = open(Place { time: 9.958, paused: true, at_end: true });
        let end = reach(&end_player, "end", &|p| p.at_end && p.time > 9.9);
        println!("paused {paused:?}, playing {playing:?}, end {end:?}, end error {:?}", end_player.error());
        assert!(paused.paused && (paused.time - 4.5).abs() < 0.05, "{paused:?}");
        // The frames shown from the opening on, for a second after the first: all at 4.5 s, none
        // from 0:00 first.
        let p = open(Place { time: 4.5, paused: true, at_end: false });
        let (wait, mut times, mut first) = (Wait::new(), Vec::new(), None);
        while first.is_none_or(|f: Instant| f.elapsed() < Duration::from_secs(1)) && !wait.over() {
            if let Some(size) = p.video_size() {
                p.set_size(crate::mpv::fit(size, 200));
            }
            if p.frame().is_some() {
                first.get_or_insert_with(Instant::now);
                times.push(p.position());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        println!("frames at {times:?}");
        assert!(!times.is_empty() && times.iter().all(|t| (t - 4.5).abs() < 0.05), "frames at {times:?}");
        assert!(!playing.paused && playing.time > 4.5 && playing.time < latest, "{playing:?}, at {latest:.1} s at the latest");
        assert!(end.at_end && end.time > 9.9, "{end:?}");
        assert_eq!(end_player.error(), None, "at the end with its last frame: not a damaged video");
    }

    /// #173: a video whose file says to turn it is shown turned from its first frame: the size
    /// the window reads first and every frame drawn in the first second have the turned shape.
    /// The real MP4 of the site turned a quarter in its display matrix (as Save writes it), opened
    /// 12 times (a race: unturned 3 times in 8 before the fix). Skipped without libmpv (the Windows CI).
    #[test]
    fn turned_from_the_first_frame() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let original = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
        let turned = crate::mp4::turned(&original, crate::transform::Turn::default().then(crate::transform::Op::Cw)).unwrap();
        let file = std::env::temp_dir().join(format!("eyecansee-173-{}.mp4", std::process::id()));
        std::fs::write(&file, turned).unwrap();
        let wrong = lying_openings(&file, 12, true);
        let _ = std::fs::remove_file(&file);
        assert!(wrong.is_empty(), "shown unturned: {wrong:?}");
    }

    /// As `turned_from_the_first_frame`, on any video: `EYECANSEE_VIDEO=<file>
    /// EYECANSEE_VIDEO_UPRIGHT=portrait|landscape cargo test turned_from_the_first_frame_live -- --ignored --nocapture`
    #[test]
    #[ignore = "a video of your own: EYECANSEE_VIDEO"]
    fn turned_from_the_first_frame_live() {
        let file = std::path::PathBuf::from(std::env::var("EYECANSEE_VIDEO").expect("EYECANSEE_VIDEO"));
        let portrait = std::env::var("EYECANSEE_VIDEO_UPRIGHT").is_ok_and(|v| v == "portrait");
        let wrong = lying_openings(&file, 8, portrait);
        assert!(wrong.is_empty(), "shown another way: {wrong:?}");
    }

    /// #374, live: an MKV with 27 chapters: they are read, and Next chapter lands on each chapter's
    /// start, Previous on the one before. The file of `EYECANSEE_CHAPTERS`, or one made with ffmpeg
    /// from the site's video (27 chapters of 0.37 s). Needs libmpv (and ffmpeg without the variable):
    /// `cargo test chapters_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs libmpv, and FFmpeg or EYECANSEE_CHAPTERS"]
    fn chapters_live() {
        use crate::video_times::{chapter_after, chapter_before};
        let file = std::env::var("EYECANSEE_CHAPTERS").map(std::path::PathBuf::from).unwrap_or_else(|_| chaptered(27));
        let p = Player::open(Input::File(file.clone()), 0, true, || {}).unwrap();
        let wait = Wait::new();
        while p.chapters().is_empty() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let chapters = p.chapters();
        println!("{} chapters in {file:?}: {:?}", chapters.len(), chapters.iter().take(3).collect::<Vec<_>>());
        assert_eq!(chapters.len(), 27, "the chapters of {file:?}");
        p.pause();
        // Seeks one after the other, each waited for: where the player is once it is there.
        let land = |to: f64| {
            p.seek(to, true);
            let wait = Wait::new();
            while (p.seeking() || (p.position() - to).abs() > 0.05) && !wait.over() {
                std::thread::sleep(Duration::from_millis(10));
            }
            p.position()
        };
        let mut at = p.position();
        for (n, c) in chapters.iter().enumerate().skip(1).take(5) {
            let to = chapter_after(&chapters, at).expect("a next chapter");
            at = land(to);
            println!("next chapter {}: {at:.3} s, its start {:.3} s", n + 1, c.start);
            assert!((at - c.start).abs() < 0.05, "next chapter {}: at {at:.3} s, its start {:.3} s", n + 1, c.start);
        }
        // Previous, at the start of the sixth: the fifth's start (within 5 s of the sixth's start).
        let before = land(chapter_before(&chapters, at));
        println!("previous chapter: {before:.3} s, the fifth's start {:.3} s", chapters[4].start);
        assert!((before - chapters[4].start).abs() < 0.05, "previous chapter: at {before:.3} s, the fifth's start {:.3} s", chapters[4].start);
        // mpv's threads end before the test does: cut off by the end of the process, they crashed it.
        drop(p);
        assert!(wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "the player still closing");
        if std::env::var("EYECANSEE_CHAPTERS").is_err() {
            let _ = std::fs::remove_dir_all(file.parent().unwrap());
        }
    }

    /// Audit N08.2: of a file with more chapters than any book, the first ones are read; made up.
    #[test]
    fn so_many_chapters_are_read() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&[]) {
            crate::test_skip::skip(&why);
            return;
        }
        let most = crate::mpv_start::MOST_CHAPTERS as usize;
        let file = chaptered(most + 1);
        let p = Player::open_silent(Input::File(file.clone())).unwrap();
        Wait::new().until("its tracks chosen", || p.tracks_ready());
        let chapters = p.chapters();
        drop(p);
        assert!(wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "the player still closing");
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
        assert_eq!((chapters.len(), chapters[most - 1].title.as_deref()), (most, Some("Part 1000")));
    }

    /// Audit 6/12 V.1: an MKV whose Duration (a float) says infinite is a video whose length is not
    /// known, 0 as while loading: mpv gives `inf` as it is, which closed the app in the bar's end
    /// time and is no range for the timeline. One saying 1e27 s keeps it, a number. Skipped without
    /// libmpv (the Windows CI) or ffmpeg.
    #[test]
    fn length_said_infinite_is_not_known() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        if let Some(why) = crate::test_skip::ffmpeg_lacks(&[]) {
            crate::test_skip::skip(&why);
            return;
        }
        let dir = std::env::temp_dir().join(format!("eyecansee-v1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mkv = dir.join("plain.mkv");
        let video = concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4");
        let done = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-i", video, "-c", "copy"]).arg(&mkv).status().expect("ffmpeg");
        assert!(done.success(), "ffmpeg made no MKV");
        let plain = std::fs::read(&mkv).unwrap();
        // The Duration element: its ID, a size of 8, the float in milliseconds (the usual scale).
        let at = plain.windows(3).position(|w| w == [0x44, 0x89, 0x88]).expect("a Duration of 8 bytes") + 3;
        let said = |ms: f64, name: &str| {
            let mut data = plain.clone();
            data[at..at + 8].copy_from_slice(&ms.to_be_bytes());
            let file = dir.join(name);
            std::fs::write(&file, data).unwrap();
            let p = Player::open(Input::File(file), 0, true, || {}).unwrap();
            let wait = Wait::new();
            let mut raw = None;
            while raw.is_none() && !wait.over() {
                std::thread::sleep(Duration::from_millis(20));
                raw = p.mpv.property::<f64>("duration", FORMAT_DOUBLE);
            }
            let r = (raw, p.duration());
            drop(p);
            r
        };
        let infinite = said(f64::INFINITY, "infinite.mkv");
        let huge = said(1e30, "huge.mkv");
        assert!(wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "the players still closing");
        let _ = std::fs::remove_dir_all(&dir);
        println!("infinite {infinite:?}, huge {huge:?}");
        assert_eq!(infinite, (Some(f64::INFINITY), 0.0), "mpv's length and the player's");
        assert_eq!(huge, (Some(1e27), 1e27));
    }

    /// An MKV of the site's video with `n` chapters, made with ffmpeg in the temporary folder.
    fn chaptered(n: usize) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-chapters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut meta = String::from(";FFMETADATA1\n");
        for i in 0..n {
            let (start, end) = (i * 10_000 / n, (i + 1) * 10_000 / n);
            meta += &format!("[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle=Part {}\n", i + 1);
        }
        std::fs::write(dir.join("chapters.txt"), meta).unwrap();
        let out = dir.join("chapters.mkv");
        let video = concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4");
        let done = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-i", video, "-i"])
            .arg(dir.join("chapters.txt"))
            .args(["-map", "0", "-map_metadata", "1", "-map_chapters", "1", "-c", "copy"])
            .arg(&out)
            .status()
            .expect("ffmpeg");
        assert!(done.success(), "ffmpeg made no MKV");
        out
    }

    /// The openings of `file` (out of `times`) whose first size or some frame of the first second
    /// is not `portrait` (or landscape), as the window would see them. "The first second" starts
    /// at the first frame: under load an opening took more than the 5 s once allowed for its first
    /// size, and was counted as shown unturned though nothing had been shown. An opening with no
    /// size or no frame in 30 s (three times as long on the CI) fails as such.
    fn lying_openings(file: &std::path::Path, times: usize, portrait: bool) -> Vec<(usize, Option<[u32; 2]>, usize)> {
        let wrong_way = |[w, h]: [usize; 2]| if portrait { w > h } else { h > w };
        let mut wrong = Vec::new();
        for n in 0..times {
            let player = Player::open(Input::File(file.to_path_buf()), 0, true, || {}).unwrap();
            let (t, wait, mut first_size, mut first_frame, mut frames) = (Instant::now(), Wait::within(30), None, None::<Instant>, Vec::new());
            while first_frame.is_none_or(|f| f.elapsed() < Duration::from_secs(1)) && !wait.over() {
                if let Some(size) = player.video_size() {
                    first_size.get_or_insert(size);
                    player.set_size(crate::mpv::fit(size, 400));
                }
                if let Some(f) = player.frame() {
                    first_frame.get_or_insert_with(Instant::now);
                    frames.push(f.resolution());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let lying = frames.iter().filter(|f| wrong_way(**f)).count();
            println!("opening {n}: first size {first_size:?}, first frame after {:?}, {} frames, {lying} the wrong way, first {:?}", first_frame.map(|f| f - t), frames.len(), frames.first());
            assert!(first_size.is_some() && first_frame.is_some(), "opening {n}: no size or no frame in time (size {first_size:?}, error {:?})", player.error());
            if first_size.is_some_and(|[w, h]| wrong_way([w as usize, h as usize])) || lying > 0 {
                wrong.push((n, first_size, lying));
            }
        }
        // The players still closing end before the test does: alone, the process ended with an
        // NVDEC thread still decoding, and crashed after the test had passed.
        wait_closed(crate::test_wait::limit(crate::test_wait::SECS));
        wrong
    }

    /// The video, audio and subtitle tracks playing (`current-tracks/*/id`), once there is a video
    /// one: mpv chooses the others in the same step. None there within the limit fails the test.
    fn tracks_chosen(mpv: &Mpv) -> [Option<i64>; 3] {
        let playing = |k: &str| mpv.property::<i64>(&format!("current-tracks/{k}/id"), FORMAT_INT64);
        Wait::new().until("a video track chosen", || playing("video").is_some());
        ["video", "audio", "sub"].map(playing)
    }

    /// #173 (Piero, 22/11): opening every video with no track and turning them on after the
    /// rotation must choose the same tracks mpv chose by itself before: audio of several languages,
    /// subtitles default, forced, of other languages. The files are made with ffmpeg in the
    /// temporary folder. `cargo test track_choice_as_before_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs libmpv and FFmpeg"]
    fn track_choice_as_before_live() {
        let dir = std::env::temp_dir().join(format!("eyecansee-173-tracks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (lang, text) in [("en", "hello"), ("it", "ciao"), ("fr", "salut")] {
            std::fs::write(dir.join(format!("{lang}.srt")), format!("1\n00:00:00,000 --> 00:00:03,000\n{text}\n")).unwrap();
        }
        // Audio: English, Italian (default), French; subtitles: English (default), Italian
        // (forced), French. Then no default anywhere; then only a forced subtitle; then a video
        // whose first track is the default one; then silent, with subtitles.
        let cases: [(&str, &[&str]); 5] = [
            ("all", &["-disposition:a:0", "0", "-disposition:a:1", "default", "-disposition:a:2", "0", "-disposition:s:0", "default", "-disposition:s:1", "forced", "-disposition:s:2", "0"]),
            ("none-default", &["-disposition:a:0", "0", "-disposition:a:1", "0", "-disposition:a:2", "0", "-disposition:s:0", "0", "-disposition:s:1", "0", "-disposition:s:2", "0"]),
            ("forced-only", &["-disposition:a:0", "0", "-disposition:a:1", "0", "-disposition:a:2", "default", "-disposition:s:0", "0", "-disposition:s:1", "0", "-disposition:s:2", "forced"]),
            ("first-default", &["-disposition:a:0", "default", "-disposition:a:1", "0", "-disposition:a:2", "0", "-disposition:s:0", "default", "-disposition:s:1", "0", "-disposition:s:2", "0"]),
            ("silent", &["-an", "-disposition:s:0", "0", "-disposition:s:1", "default", "-disposition:s:2", "0"]),
        ];
        let mut differ = Vec::new();
        for (name, dispositions) in cases {
            let file = dir.join(format!("{name}.mkv"));
            let mut args: Vec<String> = ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=25:duration=3"].map(String::from).into();
            for f in [440, 550, 660] {
                args.extend(["-f", "lavfi", "-i", &format!("sine=f={f}:d=3")].map(String::from));
            }
            for lang in ["en", "it", "fr"] {
                args.extend(["-i".to_string(), dir.join(format!("{lang}.srt")).to_string_lossy().into_owned()]);
            }
            for i in 0..7 {
                args.extend(["-map".to_string(), i.to_string()]);
            }
            args.extend(["-c:v", "libx264", "-c:a", "libopus", "-c:s", "srt"].map(String::from));
            for (i, l) in ["eng", "ita", "fra"].iter().enumerate() {
                args.extend([format!("-metadata:s:a:{i}"), format!("language={l}"), format!("-metadata:s:s:{i}"), format!("language={l}")]);
            }
            args.extend(dispositions.iter().map(|d| d.to_string()));
            args.push(file.to_string_lossy().into_owned());
            let out = std::process::Command::new("ffmpeg").args(&args).output().expect("ffmpeg");
            assert!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
            // Before #173: mpv chose by itself, with the player's options of then.
            let options = [("hwdec", hwdec()), ("keep-open", "yes"), ("audio-client-name", "EyeCanSee"), ("sub-auto", "no"), ("volume", "0"), ("mute", "yes")];
            let mut before = Mpv::new(&options, || {}).unwrap();
            before.load(Input::File(file.clone())).unwrap();
            let before = tracks_chosen(&before);
            let player = Player::open(Input::File(file.clone()), 0, true, || {}).unwrap();
            Wait::new().until("the player's tracks set", || player.tracks_ready());
            let now = tracks_chosen(&player.mpv);
            println!("{name}: video, audio, subtitles before {before:?}, now {now:?}");
            if before != now {
                differ.push(name);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(differ.is_empty(), "other tracks chosen: {differ:?}");
    }

    /// #276: a video closed while its stream waits on a phone or server that does not answer (for
    /// an hour, longer than any wait of the tests): the window's thread is back, and the read is
    /// let go too; either would come only after that hour if it waited for the other end. Skipped
    /// without libmpv (the Windows CI).
    #[test]
    fn closed_while_a_read_waits() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let stuck = Stuck::new(10_000_000, Duration::from_secs(3600));
        let player = Player::open(Input::Stream(stuck.clone()), 0, true, || {}).unwrap();
        Wait::within(60).until("a read waiting", || stuck.reads.load(std::sync::atomic::Ordering::SeqCst) > 0);
        assert!(stuck.returned.lock().unwrap().is_none(), "the read came back before the close");
        let t = Instant::now();
        let (closed_tx, closed) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(player);
            closed_tx.send(()).unwrap();
        });
        closed.recv_timeout(crate::test_wait::limit(60)).expect("the window still waits for the close");
        Wait::within(60).until("the read let go", || stuck.returned.lock().unwrap().is_some());
        println!("closed, and the read back, in {:?}", t.elapsed());
        let t = Instant::now();
        assert!(wait_closed(crate::test_wait::limit(crate::test_wait::SECS)), "mpv not destroyed after {:?}", t.elapsed());
    }

    /// What the viewer has, with no time limit, from a stream whose first read never returns,
    /// and how long closing it takes (Esc or an arrow drop the player on the window's thread).
    /// `cargo test stuck_stream_live -- --ignored --nocapture`
    #[test]
    #[ignore = "lasts more than 30 s and only prints"]
    fn stuck_stream_live() {
        let stuck = Stuck::new(10_000_000, Duration::from_secs(3600));
        let player = Player::open(Input::Stream(stuck.clone()), 0, true, || {}).unwrap();
        for s in [1, 5, 30] {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(if s == 1 { 1 } else if s == 5 { 4 } else { 25 }) {
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("after {s} s: reads {}, size {:?}, error {:?}, stalled {}, position {:.1}, duration {:.1}", stuck.reads.load(std::sync::atomic::Ordering::Relaxed), player.video_size(), player.error(), player.stalled(), player.position(), player.duration());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let t = Instant::now();
        std::thread::spawn(move || {
            drop(player);
            tx.send(()).unwrap();
        });
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(()) => println!("closed in {:?}", t.elapsed()),
            Err(_) => {
                println!("still closing after {:?}: the window would be frozen; read released now", t.elapsed());
                stuck.release();
                rx.recv().unwrap();
                println!("closed {:?} after the start, once the read returned", t.elapsed());
            }
        }
    }

    /// #209, without mpv: what `Player::error` says from what is known.
    #[test]
    fn judged_from_mpv_state() {
        let at_end = |video, cover, shown| Some(Picture { video, cover, shown });
        let read = || Some("error-device-gone\u{1}USB".to_string());
        assert_eq!(judge(true, None, None), Some(Failure::NotVideo));
        assert_eq!(judge(true, read(), None), Some(Failure::Read(read().unwrap())));
        assert_eq!(judge(false, None, at_end(true, false, false)), Some(Failure::NoPicture));
        assert_eq!(judge(false, read(), at_end(true, false, true)), Some(Failure::Read(read().unwrap())));
        // Playing, or still loading: nothing yet, a read error included (it may come back).
        assert_eq!(judge(false, None, None), None);
        assert_eq!(judge(false, read(), None), None);
        // At the end with a frame shown, sound only, a cover: fine.
        assert_eq!(judge(false, None, at_end(true, false, true)), None);
        assert_eq!(judge(false, None, at_end(false, false, false)), None);
        assert_eq!(judge(false, None, at_end(true, true, false)), None);
    }

    /// #373: the list without Vulkan only where mpv takes it (Linux, API 2.2 on); elsewhere
    /// mpv's own list, as before.
    #[test]
    fn the_list_without_vulkan_only_where_mpv_takes_it() {
        let linux = cfg!(target_os = "linux");
        assert_eq!(hwdec_for((1, 109)), "auto-copy-safe", "mpv 0.34 takes a list and tries no decoder");
        assert_eq!(hwdec_for((2, 0)), "auto-copy-safe", "mpv 0.35: Unsupported hwdec");
        assert_eq!(hwdec_for((2, 2)), if linux { WITHOUT_VULKAN } else { "auto-copy-safe" });
        assert_eq!(hwdec_for((2, 5)), if linux { WITHOUT_VULKAN } else { "auto-copy-safe" });
        assert!(!WITHOUT_VULKAN.contains("vulkan"));
    }

    /// #373 (29/11/2026): on Linux mpv is given its decoders without Vulkan, and takes the list.
    /// With `auto-copy-safe` mpv 0.41 tried `vulkan-copy` first for every H.264 or HEVC video,
    /// and two players starting Vulkan at once could crash the system's Vulkan loader. mpv's own
    /// log says which decoders it tried. Skipped without libmpv (the Windows CI).
    #[cfg(target_os = "linux")]
    #[test]
    fn vulkan_is_not_among_the_decoders_tried() {
        if !crate::mpv::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let log = std::env::temp_dir().join(format!("eyecansee-r22-{}.log", std::process::id()));
        let video = concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"); // H.264
        let mut mpv = Mpv::new(&[("hwdec", hwdec()), ("ao", "null"), ("log-file", log.to_str().unwrap())], || {}).unwrap();
        mpv.load(Input::File(video.into())).unwrap();
        let wait = Wait::within(30);
        while mpv.string("hwdec-current").is_none() && !wait.over() {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(mpv.string("hwdec").as_deref(), Some(hwdec()), "mpv refused the list");
        drop(mpv);
        let said = std::fs::read_to_string(&log).unwrap();
        let _ = std::fs::remove_file(&log);
        assert!(said.contains("Looking at hwdec"), "mpv chose no decoder: {said}");
        let vulkan: Vec<_> = said.lines().filter(|l| l.contains("hwdec") && l.contains("vulkan")).collect();
        assert!(vulkan.is_empty(), "{vulkan:#?}");
    }
}
